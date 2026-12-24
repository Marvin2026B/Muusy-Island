use super::*;
use std::{
    fs::{File, OpenOptions},
    io::Write,
};
#[derive(Default)]
pub struct Presence {
    pipe: Option<File>,
    last: String,
    retry: u64,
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
impl Presence {
    pub fn update(&mut self, state: &V, id: &str) {
        let now = bridge::now();
        if st(state, "title").is_empty() || id.len() < 10 || !id.bytes().all(|b| b.is_ascii_digit())
        {
            self.pipe = None;
            self.last.clear();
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
                        break;
                    }
                }
            }
        }
        if let Some(f) = &mut self.pipe {
            if key == self.last && now < self.retry + 45000 {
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
            if frame(f,1,json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":act},"nonce":now.to_string()})).is_err(){self.pipe=None;self.last.clear()}else{self.last=key}
            self.retry = now + 4000;
        }
    }
}
