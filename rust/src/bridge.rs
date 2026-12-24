use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::SystemTime,
};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
#[derive(Default)]
pub struct Bus {
    pub owner: bool,
    pub media_wake: Option<std::sync::mpsc::Sender<V>>,
    pub wake_pending: bool,
    pub last_state_start: Option<Instant>,
    pub data: V,
    pub commands: Vec<V>,
    listeners: Vec<std::sync::mpsc::SyncSender<()>>,
}
pub type Shared = Arc<Mutex<Bus>>;
impl Bus {
    pub fn wake_media(&mut self) {
        if !self.wake_pending {
            self.wake_pending = self
                .media_wake
                .as_ref()
                .is_some_and(|tx| tx.send(V::Null).is_ok());
        }
    }
    pub fn send(&mut self, action: &str, token: &str) {
        self.enqueue(action, token, None);
    }
    pub fn volume(&mut self, page: &str, delta: i32) -> Option<u64> {
        if !self.owner
            || page.len() != 16
            || !page.bytes().all(|c| c.is_ascii_hexdigit())
            || st(&self.data, "volumePage") != page
            || now().abs_diff(self.data["at"].as_u64()?) > 6000
            || delta == 0
            || !(-20..=20).contains(&delta)
        {
            return None;
        }
        Some(self.enqueue("volume", &format!("{page}:volume"), Some(delta)))
    }
    fn enqueue(&mut self, action: &str, token: &str, delta: Option<i32>) -> u64 {
        let id = now().max(
            self.commands
                .last()
                .and_then(|v| v["id"].as_u64())
                .unwrap_or(0)
                + 1,
        );
        let mut command =
            json!({"action":action,"id":id,"queueToken":token,"expiresAt":now()+20000});
        if let Some(step) = delta {
            command["delta"] = json!(step);
            command["expiresAt"] = json!(now() + 2000);
        }
        if token.ends_with(":control") {
            command["expiresAt"] = json!(now() + 2500);
        }
        self.commands.push(command);
        // Merge wakeups. The durable cursor still handles delivery and deduplication.
        self.listeners.retain(|tx| {
            !matches!(
                tx.try_send(()),
                Err(std::sync::mpsc::TrySendError::Disconnected(_))
            )
        });
        if self.commands.len() > 20 {
            self.commands.remove(0);
        }
        id
    }
}
fn valid_origin(s: &str) -> bool {
    [
        "chrome-extension://",
        "moz-extension://",
        "opera-extension://",
    ]
    .iter()
    .any(|p| {
        s.strip_prefix(p).is_some_and(|id| {
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    })
}
fn handle(mut stream: TcpStream, b: &Shared) -> Option<()> {
    let timeout = Some(Duration::from_millis(650));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    let mut buf = Vec::new();
    let mut tmp = [0; 4096];
    let start = Instant::now();
    let pos = loop {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 || buf.len() > 16384 || start.elapsed().as_secs() > 1 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let head = String::from_utf8(buf[..pos].to_vec()).ok()?;
    let get = |key: &str| {
        head.lines()
            .filter_map(|s| s.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim())
            .unwrap_or("")
    };
    let mut parts = head.split_whitespace();
    let method = parts.next()?;
    let path = parts.next()?;
    let origin = get("origin");
    if get("host") != "127.0.0.1:8765" || (!origin.is_empty() && !valid_origin(origin)) {
        return None;
    }
    if path == "/events" {
        if method != "GET"
            || !valid_origin(origin)
            || pos != buf.len()
            || !get("upgrade").eq_ignore_ascii_case("websocket")
            || !get("connection")
                .split(',')
                .any(|v| v.trim().eq_ignore_ascii_case("upgrade"))
            || get("sec-websocket-version") != "13"
            || get("sec-websocket-key").len() != 24
            || !matches!(get("sec-websocket-protocol"), "muusy.v1" | "muusy.v2")
        {
            return None;
        }
        return subscribe(
            stream,
            b,
            get("sec-websocket-key"),
            get("sec-websocket-protocol") == "muusy.v2",
        );
    }
    let cors = if valid_origin(origin) {
        format!("Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Headers: Content-Type, X-YMDI-Bridge, X-YMDI-Body-Chars\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\n")
    } else {
        String::new()
    };
    let out = if method == "OPTIONS" && !cors.is_empty() {
        json!({})
    } else {
        if get("x-ymdi-bridge") != "1.5" {
            return None;
        }
        match (method, path) {
            ("GET", "/state") => b.lock().ok()?.data.clone(),
            ("GET", p) if p.starts_with("/commands?after=") => {
                let after = p[16..].split('&').next()?.parse::<u64>().ok()?;
                let mut guard = b.lock().ok()?;
                guard
                    .commands
                    .retain(|v| v["expiresAt"].as_u64().unwrap_or(0) > now());
                json!(guard
                    .commands
                    .iter()
                    .filter(|v| v["id"].as_u64().unwrap_or(0) > after)
                    .collect::<Vec<_>>())
            }
            ("POST", "/state") => {
                let len = get("content-length").parse::<usize>().ok()?;
                if len > 131072 {
                    return None;
                }
                while buf.len() < pos + len {
                    let n = stream.read(&mut tmp).ok()?;
                    if n == 0 || start.elapsed().as_secs() > 1 {
                        return None;
                    }
                    buf.extend_from_slice(&tmp[..n])
                }
                let mut v: V = serde_json::from_slice(&buf[pos..pos + len]).ok()?;
                if v["title"].is_string() {
                    v["sourceKey"] = json!("youtube");
                    v["at"] = json!(now());
                    let mut bus = b.lock().ok()?;
                    if bus.last_state_start.is_none_or(|last| last <= start) {
                        bus.last_state_start = Some(start);
                        bus.data = v;
                        bus.wake_media();
                    }
                }
                json!({"ok":true})
            }
            _ => return None,
        }
    }
    .to_string();
    write!(stream,"HTTP/1.1 200 OK\r\n{cors}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{out}",out.len()).ok()
}
pub fn start() -> Shared {
    let shared = Shared::default();
    let b = shared.clone();
    std::thread::spawn(move || loop {
        let addr = "127.0.0.1:8765";
        if let Ok(listener) = TcpListener::bind(addr) {
            b.lock().unwrap().owner = true;
            // Bound concurrency so an idle speculative connection cannot stall other requests.
            let (tx, rx) = std::sync::mpsc::sync_channel::<TcpStream>(16);
            let rx = Arc::new(Mutex::new(rx));
            for _ in 0..3 {
                let (rx, b) = (rx.clone(), b.clone());
                std::thread::spawn(move || loop {
                    let socket = rx.lock().unwrap().recv();
                    let Ok(s) = socket else { break };
                    handle(s, &b);
                });
            }
            for s in listener.incoming().flatten() {
                let _ = tx.try_send(s);
            }
        } else if let Ok(mut s) = TcpStream::connect(addr) {
            let _ = s.set_read_timeout(Some(Duration::from_millis(450)));
            let _=s.write_all(b"GET /state HTTP/1.1\r\nHost: 127.0.0.1:8765\r\nX-YMDI-Bridge: 1.5\r\nConnection: close\r\n\r\n");
            let mut res = String::new();
            let _ = s.take(160000).read_to_string(&mut res);
            if let Some((_, body)) = res.split_once("\r\n\r\n") {
                if let Ok(v) = serde_json::from_str(body) {
                    b.lock().unwrap().data = v
                }
            }
        }
        std::thread::sleep(Duration::from_millis(900));
    });
    shared
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origins() {
        assert!(!valid_origin("https://music.youtube.com"));
        assert!(!valid_origin("moz-extension://x\r\n"));
        assert!(valid_origin("moz-extension://abcd-1234"))
    }
    #[test]
    fn bounded() {
        let mut b = Bus::default();
        for _ in 0..50 {
            b.send("play", "")
        }
        assert_eq!(b.commands.len(), 20);
        assert!(b
            .commands
            .windows(2)
            .all(|p| p[0]["id"].as_u64() < p[1]["id"].as_u64()))
    }
}

#[test]
fn isolated_protocol() {
    let shared = Shared::default();
    let request = |raw: &str| {
        let sock = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = TcpStream::connect(sock.local_addr().unwrap()).unwrap();
        let (s, _) = sock.accept().unwrap();
        c.write_all(raw.as_bytes()).unwrap();
        c.shutdown(std::net::Shutdown::Write).unwrap();
        handle(s, &shared);
        let mut result = String::new();
        let _ = c.read_to_string(&mut result);
        result
    };
    let headers =
        "Host: 127.0.0.1:8765\r\nX-YMDI-Bridge: 1.5\r\nOrigin: moz-extension://abc-123\r\n";
    let data = r#"{"title":"Test","artist":"Muusy","playing":true}"#;
    assert!(request(&format!(
        "POST /state HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{data}",
        data.len()
    ))
    .contains("200 OK"));
    assert!(request(&format!("GET /state HTTP/1.1\r\n{headers}\r\n")).contains("Muusy"));
    assert!(request("GET /state HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n").is_empty());
    assert!(request(&format!(
        "GET /state HTTP/1.1\r\n{}\r\n",
        headers.replace("moz-extension", "https")
    ))
    .is_empty());
    shared.lock().unwrap().send("queue", "abcd:2");
    let id = shared.lock().unwrap().commands[0]["id"].as_u64().unwrap();
    assert!(
        request(&format!("GET /commands?after=0 HTTP/1.1\r\n{headers}\r\n")).contains("abcd:2")
    );
    assert!(request(&format!(
        "GET /commands?after={id} HTTP/1.1\r\n{headers}\r\n"
    ))
    .ends_with("[]"));
}

// Only a notification travels over this connection, never metadata or a browser action.
fn subscribe(mut stream: TcpStream, b: &Shared, key: &str, direct: bool) -> Option<()> {
    use std::sync::mpsc::{sync_channel, RecvTimeoutError};
    use tungstenite::{
        protocol::{Role, WebSocketConfig},
        Message, WebSocket,
    };
    let (tx, rx) = sync_channel(1);
    {
        let mut bus = b.lock().ok()?;
        if bus.listeners.len() >= 8 {
            bus.listeners.retain(|s| {
                !matches!(
                    s.try_send(()),
                    Err(std::sync::mpsc::TrySendError::Disconnected(_))
                )
            });
        }
        if bus.listeners.len() >= 8 {
            return None;
        }
        bus.listeners.push(tx);
    }
    stream.set_nodelay(true).ok()?;
    let weak = Arc::downgrade(b);
    let protocol = if direct { "muusy.v2" } else { "muusy.v1" };
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    write!(stream,"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Protocol: {protocol}\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").ok()?;
    std::thread::Builder::new()
        .name("muusy-events".into())
        .spawn(move || {
            let config = WebSocketConfig {
                max_message_size: Some(128),
                max_frame_size: Some(128),
                ..Default::default()
            };
            let mut ws = WebSocket::from_raw_socket(stream, Role::Server, Some(config));
            if ws.send(Message::Text("ready".into())).is_err() {
                return;
            }
            let mut sent = 0;
            let mut heartbeat = Instant::now();
            loop {
                let wait = Duration::from_secs(12).saturating_sub(heartbeat.elapsed());
                match rx.recv_timeout(wait) {
                    Ok(()) => {
                        let payload = if direct {
                            let Some(shared) = weak.upgrade() else { break };
                            let batch: Vec<_> = shared
                                .lock()
                                .unwrap()
                                .commands
                                .iter()
                                .filter(|v| {
                                    v["id"].as_u64().unwrap_or_default() > sent
                                        && v["expiresAt"].as_u64().unwrap_or_default() > now()
                                })
                                .cloned()
                                .collect();
                            let Some(last) = batch.last() else { continue };
                            sent = last["id"].as_u64().unwrap_or_default();
                            json!({"commands":batch}).to_string()
                        } else {
                            "changed".into()
                        };
                        if ws.send(Message::Text(payload)).is_err() {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if ws.send(Message::Ping(vec![])).is_err()
                            || !matches!(ws.read(), Ok(Message::Pong(_)))
                        {
                            break;
                        }
                        if ws.send(Message::Text("alive".into())).is_err() {
                            break;
                        }
                        heartbeat = Instant::now();
                    }
                }
            }
        })
        .ok()?;
    Some(())
}

#[test]
fn websocket_wake_and_reconnect() {
    use tungstenite::{client::IntoClientRequest, Message};
    let bus = Shared::default();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let b = bus.clone();
    let join = std::thread::spawn(move || {
        for _ in 0..4 {
            handle(l.accept().unwrap().0, &b);
        }
    });
    let connect = |origin: &str, protocol: &str| {
        let mut req = "ws://127.0.0.1:8765/events".into_client_request().unwrap();
        req.headers_mut().insert("origin", origin.parse().unwrap());
        req.headers_mut()
            .insert("sec-websocket-protocol", protocol.parse().unwrap());
        let stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        tungstenite::client(req, stream)
    };
    assert!(connect("https://music.youtube.com", "muusy.v1").is_err());
    for i in 1..=2 {
        let (mut ws, _) = connect("moz-extension://abc-123", "muusy.v1").unwrap();
        assert_eq!(ws.read().unwrap(), Message::Text("ready".into()));
        let start = Instant::now();
        bus.lock().unwrap().send("next", "");
        assert_eq!(ws.read().unwrap(), Message::Text("changed".into()));
        println!("wake {:?}", start.elapsed());
        assert_eq!(bus.lock().unwrap().commands.len(), i);
    }
    let (mut ws, _) = connect("moz-extension://abc-123", "muusy.v2").unwrap();
    assert_eq!(ws.read().unwrap(), Message::Text("ready".into()));
    bus.lock().unwrap().send("prev", "abcdef0123456789:control");
    let payload: V = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(
        payload["commands"].as_array().unwrap().last().unwrap()["action"],
        "prev"
    );
    join.join().unwrap()
}

#[test]
fn volume_scope() {
    let page = "0123456789abcdef";
    let mut b = Bus {
        owner: true,
        data: json!({"volumePage":page,"at":now()}),
        ..Default::default()
    };
    assert!(b.volume("aaaaaaaaaaaaaaaa", 2).is_none());
    assert!(b.volume(page, 21).is_none());
    let id = b.volume(page, -2).unwrap();
    assert_eq!(b.commands[0]["id"], id);
    assert_eq!(b.commands[0]["delta"], -2);
    b.data["at"] = json!(0);
    assert!(b.volume(page, 2).is_none());
    assert_eq!(b.commands.len(), 1);
}
