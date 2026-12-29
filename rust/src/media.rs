use super::*;
use std::sync::mpsc::{self, Receiver, Sender};
use windows::{
    Media::Control::*,
    Storage::Streams::*,
    Win32::{
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
};
type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Session = GlobalSystemMediaTransportControlsSession;
pub fn init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}
unsafe fn device() -> windows::core::Result<IMMDevice> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    e.GetDefaultAudioEndpoint(eRender, eMultimedia)
}

fn matches_player(key: &str, path: &str) -> bool {
    let exe = path.rsplit('\\').next().unwrap_or("");
    match key {
        "spotify" => exe.eq_ignore_ascii_case("Spotify.exe"),
        "vlc" => exe.eq_ignore_ascii_case("vlc.exe"),
        _ => false,
    }
}
fn process_matches(key: &str, pid: u32) -> bool {
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return false;
        }
        let mut buf = [0u16; 2048];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc);
        ok != 0 && matches_player(key, &String::from_utf16_lossy(&buf[..len as usize]))
    }
}
pub fn app_volume(key: &str, delta: i32) -> Option<i32> {
    use windows::core::Interface;
    if !matches!(key, "spotify" | "vlc") {
        return None;
    }
    unsafe {
        let e: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let endpoints = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        let mut found = None;
        for j in 0..endpoints.GetCount().ok()? {
            let Ok(dev) = endpoints.Item(j) else { continue };
            let Ok(manager) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(list) = manager.GetSessionEnumerator() else {
                continue;
            };
            for i in 0..list.GetCount().ok()? {
                let Ok(session) = list.GetSession(i) else {
                    continue;
                };
                if session.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let Ok(info) = session.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if !process_matches(key, info.GetProcessId().unwrap_or(0)) {
                    continue;
                }
                if found.is_some() {
                    return None;
                }
                found = Some(session.cast::<ISimpleAudioVolume>().ok()?);
            }
        }
        let v = found?;
        if v.GetMute().ok()?.as_bool() {
            return None;
        }
        let old = v.GetMasterVolume().ok()?;
        let next = (old + delta as f32 / 100.).clamp(0., 1.);
        v.SetMasterVolume(next, null()).ok()?;
        Some((v.GetMasterVolume().ok()? * 100.).round() as i32)
    }
}
#[test]
fn volume_targets() {
    assert!(matches_player("spotify", r"C:\Spotify.exe"));
    assert!(matches_player("vlc", "VLC.EXE"));
    assert!(!matches_player("youtube", "firefox.exe"));
    assert!(!matches_player("spotify", "OtherSpotify.exe"));
    assert!(!matches_player("vlc", "Discord.exe"));
}
pub fn meter() -> Option<IAudioMeterInformation> {
    unsafe { device().ok()?.Activate(CLSCTX_ALL, None).ok() }
}
fn session(m: &Manager, settings: &V, requested: &str) -> Option<(Session, String, bool)> {
    let sessions = m.GetSessions().ok()?;
    let mut best = None;
    let current = m
        .GetCurrentSession()
        .and_then(|s| s.SourceAppUserModelId())
        .map(|s| s.to_string().to_lowercase())
        .unwrap_or_default();
    let mut score = 0;
    for i in 0..sessions.Size().ok()? {
        let Ok(s) = sessions.GetAt(i) else { continue };
        let id = s.SourceAppUserModelId().ok()?.to_string().to_lowercase();
        let key = if id.contains("spotify") {
            "spotify"
        } else if id.contains("vlc") || id.contains("videolan") {
            "vlc"
        } else if ["firefox", "chrome", "opera", "msedge", "308046b0af4a39cb"]
            .iter()
            .any(|x| id.contains(x))
        {
            "youtube"
        } else {
            continue;
        };
        if settings["sources"][key] == false || (!requested.is_empty() && key != requested) {
            continue;
        }
        let playing = s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).ok()
            == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        let priority = 1 + 2 * playing as i32 + (current == id) as i32;
        if priority > score {
            score = priority;
            best = Some((s, key.to_string(), playing));
            if score == 4 {
                break;
            }
        }
    }
    best
}
fn thumbnail(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    let stream = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 3000000 {
        return None;
    }
    let r = DataReader::CreateDataReader(&stream).ok()?;
    let n = r.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut data = vec![0; n as usize];
    r.ReadBytes(&mut data).ok()?;
    Some(data)
}
fn snapshot(
    s: Session,
    key: String,
    playing: bool,
    old: &str,
) -> windows::core::Result<(V, Option<Vec<u8>>)> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let title = p.Title()?.to_string();
    let artist = p.Artist()?.to_string();
    let t = s.GetTimelineProperties()?;
    let time = t.Position()?.Duration as f64 / 1e7;
    let duration = t.EndTime()?.Duration as f64 / 1e7;
    let image = if title != old { thumbnail(&p) } else { None };
    Ok((
        json!({"title":title,"artist":artist,"playing":playing,"sourceKey":key,"current":time,"duration":duration,"at":bridge::now()}),
        image,
    ))
}
pub type Event = (V, Option<Vec<u8>>, bool);
pub fn start(bus: bridge::Shared, mut cfg: V) -> (Sender<V>, Receiver<Event>) {
    let (send, recv) = mpsc::channel::<V>();
    let (tx, rx) = mpsc::sync_channel(2);
    bus.lock().unwrap().media_wake = Some(send.clone());
    // Keep at most one outstanding cover and one latest request.
    let pending = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let (request, requests) = mpsc::sync_channel(1);
    let (result, results) = mpsc::sync_channel(1);
    let shared = bus.clone();
    let wanted = pending.clone();
    std::thread::spawn(move || {
        while requests.recv().is_ok() {
            let url = wanted.lock().unwrap().clone();
            if let Some(bytes) = cover(&url) {
                if *wanted.lock().unwrap() == url {
                    if result.send((url, bytes)).is_err() {
                        break;
                    }
                    shared.lock().unwrap().wake_media();
                }
            }
        }
    });
    std::thread::spawn(move || {
        init();
        let mut clock = Clock::default();
        let mut manager = None;
        let mut old = String::new();
        let mut last_cover = String::new();
        let mut rpc = crate::rpc::Presence::default();
        let check_rpc = std::env::args().any(|a| a == "--check-discord");
        let mut last_status = "";
        loop {
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|r| r.join()).ok()
            }
            let (owner, data) = {
                let b = bus.lock().unwrap();
                (b.owner, b.data.clone())
            };
            let fresh = cfg["sources"]["youtube"] != false
                && bridge::now().saturating_sub(data["at"].as_u64().unwrap_or(0)) < 15000
                && !st(&data, "title").is_empty();
            let mut state = V::Null;
            let mut image = None;
            if !(fresh && data["playing"] == true) {
                if let Some((s, k, p)) = manager.as_ref().and_then(|m| session(m, &cfg, "")) {
                    if p || !fresh {
                        if let Ok((info, art)) = snapshot(s, k, p, &old) {
                            state = info;
                            image = art
                        }
                    }
                }
            }
            if fresh && state.is_null() {
                state = data;
                state["bridge"] = json!(true);
                let url = st(&state, "cover");
                if url != last_cover {
                    last_cover = url.into();
                    *pending.lock().unwrap() = last_cover.clone();
                    let _ = request.try_send(());
                }
            } else {
                last_cover.clear()
            }
            while let Ok((url, bytes)) = results.try_recv() {
                if state["bridge"] == true && url == last_cover {
                    image = Some(bytes)
                }
            }
            if state["bridge"] != true {
                clock.update(&mut state)
            } else {
                clock = Clock::default()
            }
            old = st(&state, "title").into();
            if owner && cfg["presence"] == true {
                rpc.update(&state, st(&cfg, "discordApplicationId"))
            } else {
                rpc.clear()
            }
            if owner && cfg["presence"] == true {
                let status = rpc.status();
                if check_rpc && last_status != status {
                    let _ = std::fs::write(
                        os::dir().join("discord-check.txt"),
                        format!("{} {} {}", std::process::id(), bridge::now(), status),
                    );
                    last_status = status;
                }
                if state.is_object() {
                    state["discordStatus"] = json!(status);
                }
            }
            if tx.send((state, image, owner)).is_err() {
                break;
            }
            match recv.recv_timeout(Duration::from_millis(650)) {
                Ok(V::Null) => bus.lock().unwrap().wake_pending = false,
                Ok(v) if v["sources"].is_object() => {
                    if v["presence"] != true {
                        rpc.clear();
                    }
                    cfg = v;
                }
                Ok(v) => {
                    let key = st(&v, "sourceKey");
                    if key.is_empty() {
                        continue;
                    }
                    if let Some((s, _, _)) = manager.as_ref().and_then(|m| session(m, &cfg, key)) {
                        let result = match st(&v, "action") {
                            "seek" => {
                                let Some(seconds) = v["seconds"].as_f64() else {
                                    continue;
                                };
                                if !s
                                    .TryGetMediaPropertiesAsync()
                                    .and_then(|op| op.join())
                                    .and_then(|p| p.Title())
                                    .is_ok_and(|t| t == st(&v, "title"))
                                {
                                    continue;
                                }
                                s.TryChangePlaybackPositionAsync((seconds * 1e7) as i64)
                            }
                            "play" => s.TryTogglePlayPauseAsync(),
                            "prev" => s.TrySkipPreviousAsync(),
                            "next" => s.TrySkipNextAsync(),
                            _ => continue,
                        };
                        let _ = result.and_then(|a| a.join());
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
    });
    (send, rx)
}
fn allowed(url: &str) -> Option<(&str, String)> {
    if url.len() > 4096 || url.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    let (h, p) = url.strip_prefix("https://")?.split_once('/')?;
    if !h
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        || !["googleusercontent.com", "ggpht.com", "ytimg.com"]
            .iter()
            .any(|d| h == *d || h.ends_with(&format!(".{d}")))
    {
        return None;
    }
    Some((h, format!("/{p}")))
}
fn cover(url: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let (host, path) = allowed(url)?;
    struct Handle(*mut std::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    unsafe {
        let a = Handle(WinHttpOpen(w("Muusy/2").as_ptr(), 1, null(), null(), 0));
        if a.0.is_null() {
            return None;
        }
        WinHttpSetTimeouts(a.0, 1200, 1200, 1200, 1200);
        let c = Handle(WinHttpConnect(a.0, w(host).as_ptr(), 443, 0));
        if c.0.is_null() {
            return None;
        }
        let r = Handle(WinHttpOpenRequest(
            c.0,
            w("GET").as_ptr(),
            w(&path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if r.0.is_null() {
            return None;
        }
        let policy = 0u32;
        if WinHttpSetOption(
            r.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return None;
        }
        let mut bytes = Vec::new();
        let mut buf = [0u8; 16384];
        let mut n = 0;
        while bytes.len() < 3000000 {
            if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), 16384, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                return Some(bytes);
            }
            bytes.extend_from_slice(&buf[..n as usize])
        }
        None
    }
}
#[test]
fn covers() {
    assert!(allowed("https://lh3.googleusercontent.com/a").is_some());
    assert!(allowed("https://evil.com@lh3.googleusercontent.com/a").is_none());
    assert!(allowed("http://127.0.0.1/a").is_none())
}

// Some GSMTC clients leave Position unchanged between track and seek events.
#[derive(Default)]
struct Clock {
    track: String,
    last: f64,
    base: f64,
    stamp: u64,
    playing: bool,
}
impl Clock {
    fn update(&mut self, v: &mut V) {
        if !v.is_object() {
            *self = Default::default();
            return;
        }
        let key = format!(
            "{}\n{}\n{}",
            st(v, "sourceKey"),
            st(v, "title"),
            st(v, "artist")
        );
        let pos = v["current"].as_f64().unwrap_or_default().max(0.);
        let now = v["at"].as_u64().unwrap_or_default();
        let playing = v["playing"] == true;
        let expected = self.base + now.saturating_sub(self.stamp) as f64 / 1000.;
        let seek = (pos - self.last).abs() > 0.01
            && (pos - expected).abs() > 2.
            && (pos > 0. || expected < 4.);
        let current = if self.track != key || !playing || !self.playing || seek {
            pos
        } else {
            expected
        };
        let length = v["duration"].as_f64().unwrap_or_default();
        self.base = if length > 0. {
            current.min(length)
        } else {
            current
        };
        self.last = pos;
        self.track = key;
        self.stamp = now;
        self.playing = playing;
        v["current"] = json!(self.base)
    }
}
#[test]
fn extrapolates_and_seeks() {
    let mut clock = Clock::default();
    let mut state = json!({"title":"track","current":1,"playing":true,"at":1000});
    clock.update(&mut state);
    state["at"] = json!(3500);
    clock.update(&mut state);
    assert_eq!(state["current"], 3.5);
    state["current"] = json!(72.);
    clock.update(&mut state);
    assert_eq!(state["current"], 72.);
    state["playing"] = json!(false);
    state["at"] = json!(6000);
    clock.update(&mut state);
    assert_eq!(state["current"], 72.);
}
