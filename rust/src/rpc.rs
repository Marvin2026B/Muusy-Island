use super::*;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
};
#[derive(Default)]
pub struct Presence {
    pipe: Option<File>,
    last: String,
    retry: u64,
    app_id: String,
    ready: bool,
    pending: Option<String>,
    deadline: u64,
    confirmed: bool,
}
fn frame(f: &mut File, op: u32, v: V) -> std::io::Result<()> {
    let data = v.to_string();
    f.write_all(
        &[
            &op.to_le_bytes()[..],
            &(data.len() as u32).to_le_bytes(),
            data.as_bytes(),
        ]
        .concat(),
    )
}
// Never wait for Discord on the player thread. Read only complete frames.
fn incoming(f: &mut File) -> io::Result<Option<(u32, V)>> {
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    let mut head = [0u8; 8];
    let (mut copied, mut available) = (0, 0);
    if unsafe {
        PeekNamedPipe(
            f.as_raw_handle(),
            head.as_mut_ptr().cast(),
            8,
            &mut copied,
            &mut available,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if copied < 8 {
        return Ok(None);
    }
    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap());
    if len > 65536 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if available < 8 + len {
        return Ok(None);
    }
    let mut packet = vec![0; 8 + len as usize];
    f.read_exact(&mut packet)?;
    Ok(Some((op, serde_json::from_slice(&packet[8..])?)))
}
fn clear_message(pid: u32, now: u64) -> V {
    json!({"cmd":"SET_ACTIVITY","args":{"pid":pid,"activity":null},"nonce":format!("off-{now}")})
}
impl Presence {
    pub fn clear(&mut self) {
        if self.ready && !self.last.is_empty() {
            if let Some(pipe) = self.pipe.as_mut() {
                // Closing our IPC connection also clears presence if Discord disconnected.
                let _ = frame(pipe, 1, clear_message(std::process::id(), bridge::now()));
            }
        }
        *self = Self::default();
    }

    pub fn status(&self) -> &'static str {
        if self.confirmed {
            "Bestätigt"
        } else if self.pipe.is_some() {
            "Verbinde …"
        } else if self.retry > 0 {
            "Nicht verbunden"
        } else {
            "Warte auf Musik"
        }
    }
    fn failed(&mut self, now: u64) {
        *self = Self {
            retry: now + 5000,
            ..Self::default()
        };
    }
    fn reply(&mut self, op: u32, v: &V) -> io::Result<()> {
        match op {
            2 => return Err(io::ErrorKind::ConnectionAborted.into()),
            1 if v["evt"] == "ERROR" => return Err(io::ErrorKind::InvalidData.into()),
            1 if v["evt"] == "READY" && !self.ready => {
                self.ready = true;
                self.deadline = 0;
            }
            1 if v["cmd"] == "SET_ACTIVITY"
                && self.pending.is_some()
                && self.pending.as_deref() == v["nonce"].as_str() =>
            {
                self.pending = None;
                self.deadline = 0;
                self.confirmed = true;
            }
            _ => {}
        }
        Ok(())
    }
    fn receive(&mut self, now: u64) -> io::Result<()> {
        for _ in 0..8 {
            let Some(f) = self.pipe.as_mut() else { break };
            let Some((op, v)) = incoming(f)? else { break };
            if op == 3 {
                frame(f, 4, v)?;
            } else {
                self.reply(op, &v)?;
            }
        }
        if self.deadline != 0 && now > self.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }
    pub fn update(&mut self, state: &V, id: &str) {
        let now = bridge::now();
        if st(state, "title").is_empty()
            || !(15..=21).contains(&id.len())
            || !id.bytes().all(|b| b.is_ascii_digit())
        {
            self.clear();
            return;
        }
        if self.pipe.is_some() && self.app_id != id {
            self.clear()
        }
        if self.receive(now).is_err() {
            self.failed(now);
            return;
        }
        let title: String = st(state, "title").chars().take(100).collect();
        let artist: String = st(state, "artist").chars().take(100).collect();
        let (source, logo) = match st(state, "sourceKey") {
            "spotify" => ("Spotify", "spotify-logo-spotify-symbol-3"),
            "vlc" => ("VLC", ""),
            _ => ("YouTube Music", "youtube-music-icon-free-png"),
        };
        let playing = state["playing"] == true;
        let key = format!("{id}/{source}/{title}/{artist}/{playing}");
        if key != self.last {
            self.confirmed = false;
        }
        if self.retry > now {
            return;
        }
        if self.pipe.is_none() {
            self.retry = now + 12000;
            for i in 0..10 {
                if let Ok(mut f) = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                {
                    if frame(&mut f, 0, json!({"v":1,"client_id":id})).is_ok() {
                        self.pipe = Some(f);
                        self.app_id = id.to_owned();
                        self.deadline = now + 8000;
                        self.retry = 0;
                        break;
                    }
                }
            }
        }
        if !self.ready || self.pending.is_some() {
            return;
        }
        if let Some(f) = &mut self.pipe {
            if self.confirmed && key == self.last && now < self.retry + 45000 {
                return;
            }
            let mut act = json!({"name":source,"type":2,"details":title,"state":if artist.is_empty(){source}else{&artist}});
            if !logo.is_empty() {
                act["assets"] = json!({"large_image":logo,"large_text":source})
            }
            if playing {
                let start =
                    (now / 1000).saturating_sub(state["current"].as_f64().unwrap_or(0.) as u64);
                act["timestamps"] = json!({"start":start});
                if let Some(n) = state["duration"].as_f64().filter(|n| *n > 0.) {
                    act["timestamps"]["end"] = json!(start + n as u64)
                }
            } else {
                act["state"] = json!(format!("{} · Pausiert", artist))
            }
            let nonce = now.to_string();
            if frame(f,1,json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":act},"nonce":nonce})).is_err(){
                self.failed(now);return;
            }
            self.confirmed = false;
            self.pending = Some(nonce);
            self.deadline = now + 8000;
            self.last = key;
            self.retry = now + 4000;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_matching_activity_ack_confirms() {
        let mut rpc = Presence::default();
        rpc.reply(1, &json!({"evt":"READY"})).unwrap();
        assert!(rpc.ready && !rpc.confirmed);
        rpc.pending = Some("current".into());
        rpc.reply(1, &json!({"cmd":"SET_ACTIVITY","nonce":"previous"}))
            .unwrap();
        assert!(!rpc.confirmed);
        rpc.reply(1, &json!({"cmd":"SET_ACTIVITY","nonce":"current"}))
            .unwrap();
        assert!(rpc.confirmed && rpc.pending.is_none());
        rpc.failed(100);
        assert!(!rpc.ready && !rpc.confirmed && rpc.retry > 100);
    }
    #[test]
    fn discord_rejection_or_timeout_cannot_confirm() {
        let mut rpc = Presence {
            pending: Some("1".into()),
            deadline: 100,
            ..Default::default()
        };
        assert!(rpc
            .reply(1, &json!({"cmd":"SET_ACTIVITY","evt":"ERROR","nonce":"1"}))
            .is_err());
        assert!(!rpc.confirmed);
        assert!(rpc.receive(101).is_err());
        assert!(rpc.reply(2, &V::Null).is_err());
    }
}

#[test]
fn clearing_targets_only_this_app_and_resets_pending_activity() {
    let msg = clear_message(123, 456);
    assert_eq!(msg["cmd"], "SET_ACTIVITY");
    assert_eq!(msg["args"], json!({"pid":123,"activity":null}));
    let mut rpc = Presence {
        confirmed: true,
        ready: true,
        pending: Some("old".into()),
        last: "song".into(),
        ..Default::default()
    };
    rpc.clear();
    assert!(!rpc.confirmed && !rpc.ready && rpc.pending.is_none() && rpc.last.is_empty());
}
