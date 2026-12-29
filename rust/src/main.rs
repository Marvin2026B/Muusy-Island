#![windows_subsystem = "windows"]
use serde_json::{json, Value as V};
use std::{
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_SETLIMITTEXT, EM_SETSEL};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
mod bridge;
mod draw;
mod fallback_text;
mod media;
mod motion;
mod os;
mod rpc;
fn w(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
fn st<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
const KEYS: [&str; 4] = ["play", "previous", "next", "toggleIsland"];
const DOCK_CENTERS: [f32; 5] = [-148., -94., -40., 14., 148.];
const SHARE_CENTER: f32 = 81.;
fn share_hit(dx: f32, y: f32) -> bool {
    (dx - SHARE_CENTER).abs() < 32. && (y - 295.).abs() < 24.
}
#[test]
fn sharing_switch_is_separate_from_app_and_settings() {
    assert!(share_hit(SHARE_CENTER, 295.));
    for center in DOCK_CENTERS {
        for d in -24..=24 {
            assert!(!share_hit(center + d as f32, 295.))
        }
    }
    assert!(!share_hit(SHARE_CENTER, 246.));
}
struct Picker {
    index: usize,
    query: String,
    list: Vec<V>,
    skip: usize,
    row: usize,
}
impl Picker {
    fn matches(&self) -> impl Iterator<Item = &V> {
        let q = self.query.to_lowercase();
        self.list
            .iter()
            .filter(move |v| q.is_empty() || st(v, "name").to_lowercase().contains(&q))
    }
    fn visible(&self) -> Vec<&V> {
        self.matches().skip(self.skip).take(9).collect()
    }
    fn scroll(&mut self, delta: isize) {
        let count = self.matches().count();
        self.skip = self
            .skip
            .saturating_add_signed(delta)
            .min(count.saturating_sub(9));
        self.row = 0;
    }
    fn navigate(&mut self, delta: isize) {
        let count = self.matches().count();
        let target = (self.skip + self.row)
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1));
        self.skip = self.skip.clamp(target.saturating_sub(8), target);
        self.row = target - self.skip;
    }
}
#[test]
fn dock_navigation() {
    let mut p = Picker {
        index: 0,
        query: String::new(),
        list: (0..12)
            .map(|i| json!({"name":format!("App {i}")}))
            .collect(),
        skip: 0,
        row: 0,
    };
    for _ in 0..15 {
        p.navigate(1);
    }
    assert_eq!(p.visible()[p.row]["name"], "App 11");
    p.scroll(-3);
    assert_eq!(p.skip, 0);
    p.query = "app 1".into();
    p.scroll(3);
    assert_eq!(p.visible().len(), 3);
    p.query = "missing".into();
    p.navigate(-1);
    assert!(p.visible().is_empty());
}
// Own one DIB on the window thread. Reallocate only when physical dimensions change.
struct FrameSurface {
    size: (i32, i32),
    handles: (HDC, HBITMAP, HGDIOBJ, *mut u8),
}
impl Drop for FrameSurface {
    fn drop(&mut self) {
        let (dc, bmp, old, _) = self.handles;
        unsafe { os::free(dc, bmp, old) }
    }
}
fn copy_bgra(src: &[u8], dst: &mut [u8]) {
    for (rgba, bgra) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        bgra.copy_from_slice(&[rgba[2], rgba[1], rgba[0], rgba[3]]);
    }
}
#[test]
fn layer_channels() {
    let mut dst = [0; 8];
    copy_bgra(&[1, 2, 3, 4, 50, 60, 70, 80], &mut dst);
    assert_eq!(dst, [3, 2, 1, 4, 70, 60, 50, 80]);
}
#[derive(Clone, Copy)]
struct Drag {
    anchor: (i32, i32),
    threshold: (i32, i32),
}
impl Drag {
    fn position(self, start: (i32, i32), pt: POINT, moved: bool) -> Option<(i32, i32)> {
        let dx = pt.x - start.0;
        let dy = pt.y - start.1;
        if !moved && dx.abs() < self.threshold.0 && dy.abs() < self.threshold.1 {
            return None;
        }
        Some((self.anchor.0 + dx, self.anchor.1 + dy))
    }
}
unsafe fn drag_interrupted() -> bool {
    [VK_ESCAPE, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(|key| GetAsyncKeyState(key as i32) < 0)
}
unsafe fn primary_down() -> bool {
    let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    GetAsyncKeyState(key as i32) < 0
}
#[test]
fn drag_uses_fixed_screen_anchor() {
    let drag = Drag {
        anchor: (1258, 22),
        threshold: (5, 5),
    };
    let start = (1200, 31);
    assert_eq!(drag.position(start, POINT { x: 1203, y: 34 }, false), None);
    assert_eq!(
        drag.position(start, POINT { x: 1190, y: 48 }, false),
        Some((1248, 39))
    );
    assert_eq!(
        drag.position(start, POINT { x: 1200, y: 31 }, true),
        Some(drag.anchor)
    );
}

struct App {
    catalog: Option<Receiver<Vec<V>>>,
    installed: Vec<V>,
    frame: Option<FrameSurface>,
    wheel: i32,
    volume_request: Option<(u64, Instant)>,
    panel_cache: Option<draw::Panel>,
    picker: Option<Picker>,
    hwnd: HWND,
    search: HWND,
    selection: (usize, usize),
    draft: V,
    cfg: V,
    state: V,
    art: draw::Art,
    bus: bridge::Shared,
    owner: bool,
    tx: Sender<V>,
    rx: Receiver<media::Event>,
    bat: Receiver<Vec<os::Battery>>,
    battery: Vec<os::Battery>,
    settings: bool,
    tab: usize,
    record: Option<usize>,
    status: String,
    until: Instant,
    morph: motion::Morph,
    open: f32,
    time: f32,
    spectrum: motion::Spectrum,
    track_at: f32,
    direction: f32,
    fx_at: f32,
    like_at: f32,
    liked: bool,
    closing: bool,
    cursor: (f32, f32),
    scrub: Option<V>,
    drag: Option<Drag>,
    pos: (i32, i32),
    hidden: bool,
    meter: Option<windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation>,
    dirty: bool,
    leave: Instant,
    drop_hwnd: HWND,
    armed: bool,
    drop_at: f32,
    drop_limit: Option<i32>,
    arm_scale: f32,
    exit_at: Option<f32>,
    moved: bool,
    drag_start: (i32, i32),
    spring: (f32, f32),
    keys: bool,
    scale: f32,
}
fn flip(v: &mut V) {
    *v = json!(v != true)
}
unsafe fn area(x: i32, y: i32) -> RECT {
    let mut m: MONITORINFO = zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
        &mut m,
    );
    m.rcWork
}
impl App {
    fn widths(&self) -> (i32, i32, i32) {
        match st(&self.cfg, "size") {
            "Compact" => (328, 396, 456),
            "Large" => (384, 456, 520),
            _ => (352, 420, 480),
        }
    }
    fn dims(&self) -> (u32, u32) {
        if self.picker.is_some() {
            return (492, 532);
        }
        if self.settings {
            return (672, 592);
        }
        let (a, b, _) = self.widths();
        (
            (a as f32 + (b - a) as f32 * self.morph.x).round() as u32,
            (74. + 266. * self.morph.y).round() as u32,
        )
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    unsafe fn align(&mut self) {
        let (a, _, ww) = self.widths();
        let anchor = st(&self.cfg, "position");
        let r = area(self.pos.0, self.pos.1);
        if anchor == "Custom" {
            self.pos = (
                self.px(self.cfg["customLeft"].as_f64().unwrap_or(0.) as i32 + ww / 2),
                self.px(self.cfg["customTop"].as_f64().unwrap_or(0.) as i32 + 8),
            );
        } else {
            self.pos.0 = if anchor.ends_with("Left") {
                r.left + self.px(12 + a / 2)
            } else if anchor.ends_with("Right") {
                r.right - self.px(12 + a / 2)
            } else {
                (r.right + r.left) / 2
            };
            self.pos.1 = if anchor.starts_with("Bottom") {
                r.bottom - self.px(86)
            } else {
                r.top + self.px(12)
            }
        }
        let r = area(self.pos.0, self.pos.1);
        self.pos.0 = self
            .pos
            .0
            .clamp(r.left + self.px(a / 2), r.right - self.px(a / 2));
        self.pos.1 = self.pos.1.clamp(r.top, r.bottom - self.px(74));
        self.dirty = true;
    }
    unsafe fn origin(&self) -> (i32, i32) {
        let (width, h) = self.dims();
        self.origin_for(width, h)
    }
    unsafe fn origin_for(&self, width: u32, h: u32) -> (i32, i32) {
        let r = area(self.pos.0, self.pos.1);
        let ww = self.px(width as i32);
        let hh = self.px(h as i32);
        if self.settings {
            return ((r.left + r.right - ww) / 2, (r.top + r.bottom - hh) / 2);
        }
        let x = self.pos.0 - ww / 2;
        let y = if st(&self.cfg, "position").starts_with("Bottom") {
            self.pos.1 + self.px(74) - hh
        } else {
            self.pos.1
        };
        if self.drag.is_some() {
            (x, self.drop_limit.map_or(y, |limit| y.min(limit - hh)))
        } else {
            (
                x.clamp(r.left, (r.right - ww).max(r.left)),
                y.clamp(r.top, (r.bottom - hh).max(r.top)),
            )
        }
    }
    unsafe fn check_anchor(&mut self) {
        // Windows may reposition an idle layered window without a redraw.
        if self.drag.is_none() && !self.settings && !self.morph.active && self.scrub.is_none() {
            let mut bounds = zeroed();
            let (x, y) = self.origin();
            if GetWindowRect(self.hwnd, &mut bounds) != 0
                && (bounds.left, bounds.top) != (x - self.px(16), y - self.px(16))
            {
                self.dirty = true;
            }
        }
    }
    unsafe fn draw(&mut self) {
        let panel = self.settings && self.picker.is_none();
        let cache = panel && self.time - self.fx_at < 0.68;
        if cache && self.panel_cache.is_none() {
            self.panel_cache = Some(draw::Panel::new(draw::render(self)))
        }
        if !cache {
            self.panel_cache = None
        }
        let mut p = if let Some(cached) = &self.panel_cache {
            let (z, _, _, r) = motion::panel(self.time - self.fx_at, self.closing);
            cached.frame(z, r)
        } else {
            draw::render(self)
        };
        let (mut x, mut y) = self.origin();
        if self.moved && self.drop_limit.is_some() {
            let area = area(self.pos.0, self.pos.1);
            let center = (area.left + area.right) / 2;
            x += ((center - self.pos.0) as f32 * self.arm_scale).round() as i32;
        }
        let mut opacity = 255;
        if let Some(start) = self.exit_at {
            let remain = (1. - (self.time - start) / 0.125).max(0.).powi(3);
            opacity = (255. * remain) as u8;
            p = draw::zoomed(&p, 0.84 + 0.16 * remain, 0.)
        }
        if self.settings && self.picker.is_none() && self.time - self.fx_at < 0.62 {
            let (_, shift, alpha, _) = motion::panel(self.time - self.fx_at, self.closing);
            let cx = x + self.px(336);
            let cy = y + self.px(296);
            x += ((self.pos.0 - cx) as f32 * shift).round() as i32;
            y += ((self.pos.1 + self.px(37) - cy) as f32 * shift).round() as i32;

            opacity = (255. * alpha) as u8;
        }
        let width = self.px(p.width() as i32);
        let height = self.px(p.height() as i32);
        if self.scale != 1. {
            let mut out = tiny_skia::Pixmap::new(width as u32, height as u32).unwrap();
            let paint = tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..Default::default()
            };
            out.draw_pixmap(
                0,
                0,
                p.as_ref(),
                &paint,
                tiny_skia::Transform::from_scale(self.scale, self.scale),
                None,
            );
            p = out
        }
        if !self.settings && (self.spring.0.abs() + self.spring.1.abs() > 0.01) {
            let lift = 0.025 * self.spring.0
                - if self.moved {
                    0.085 * self.arm_scale
                } else {
                    0.
                };
            let mut layer = tiny_skia::Pixmap::new(width as u32, height as u32).unwrap();
            let transform = tiny_skia::Transform::from_row(
                1. + lift,
                0.,
                0.,
                1. + lift,
                -width as f32 * lift / 2.,
                -height as f32 * lift / 2.,
            );
            layer.draw_pixmap(
                0,
                0,
                p.as_ref(),
                &tiny_skia::PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bilinear,
                    ..Default::default()
                },
                transform,
                None,
            );
            p = layer
        }
        if self.frame.as_ref().map(|f| f.size) != Some((width, height)) {
            let frame = FrameSurface {
                size: (width, height),
                handles: os::surface(width, height),
            };
            let (dc, bmp, old, bits) = frame.handles;
            if dc.is_null() || bmp.is_null() || old.is_null() || bits.is_null() {
                self.dirty = true;
                return;
            }
            self.frame = Some(frame);
        }
        if let Some(frame) = &self.frame {
            let (dc, _, _, bits) = frame.handles;
            GdiFlush();
            // The top-down 32-bit DIB has exactly four bytes per pixel, no row padding.
            debug_assert_eq!(p.data().len(), width as usize * height as usize * 4);
            copy_bgra(
                p.data(),
                std::slice::from_raw_parts_mut(bits, p.data().len()),
            );
            let blend = BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: opacity,
                AlphaFormat: 1,
            };
            let ok = UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &POINT {
                    x: x - self.px(16),
                    y: y - self.px(16),
                },
                &SIZE {
                    cx: width,
                    cy: height,
                },
                dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
            if ok == 0 {
                self.note("Fenster konnte nicht gezeichnet werden")
            }
        }
        self.dirty = false
    }
    fn note(&mut self, msg: &str) {
        self.status = msg.into();
        self.until = Instant::now() + Duration::from_millis(1800);
        self.dirty = true
    }
    fn save(&mut self) {
        if os::save(&self.cfg).is_err() {
            self.note("Speichern fehlgeschlagen")
        }
        let _ = self.tx.send(self.cfg.clone());
        self.dirty = true
    }
    unsafe fn hotkeys(&mut self) {
        for i in 0..4 {
            UnregisterHotKey(self.hwnd, 101 + i);
        }
        self.keys = false;
        if self.cfg["hotkeysEnabled"] != true || !self.owner {
            return;
        }
        self.keys = true;
        for (i, key) in KEYS.iter().enumerate() {
            let h = &self.cfg["hotkeys"][key];
            let m = h["modifiers"].as_u64().unwrap_or(0) as u32;
            if m == 0
                || RegisterHotKey(
                    self.hwnd,
                    101 + i as i32,
                    m | MOD_NOREPEAT,
                    h["key"].as_u64().unwrap_or(0) as u32,
                ) == 0
            {
                self.keys = false;
                self.note("Tastenkürzel bereits belegt")
            }
        }
    }
    fn adjust_volume(&mut self, raw: i32) {
        self.wheel += raw;
        let delta = ((self.wheel / 120) * 2).clamp(-20, 20);
        self.wheel %= 120;
        if delta == 0 {
            return;
        }
        self.volume_request = None;
        match st(&self.state, "sourceKey") {
            "youtube" if self.state["bridge"] == true => {
                let id = self
                    .bus
                    .lock()
                    .unwrap()
                    .volume(st(&self.state, "volumePage"), delta);
                if let Some(id) = id {
                    self.volume_request = Some((id, Instant::now()));
                } else {
                    self.note("YouTube Music · Bridge 1.5.8 prüfen")
                }
            }
            key @ ("spotify" | "vlc") => {
                let label = if key == "spotify" { "Spotify" } else { "VLC" };
                match media::app_volume(key, delta) {
                    Some(n) => self.note(&format!("{label}  {n} %")),
                    None => self.note("Kein eindeutiger App-Ton"),
                }
            }
            _ => self.note("Kein steuerbarer Player"),
        }
    }
    fn check_volume(&mut self) {
        let Some((id, since)) = self.volume_request else {
            return;
        };
        let result = {
            let b = self.bus.lock().unwrap();
            let ack = &b.data["volumeAck"];
            (ack["id"].as_u64() == Some(id)).then(|| ack["value"].as_u64().filter(|v| *v <= 100))
        };
        if let Some(value) = result {
            self.volume_request = None;
            match value {
                Some(n) => self.note(&format!("YouTube Music  {n} %")),
                None => self.note("Player stumm oder nicht bereit"),
            }
        } else if since.elapsed() > Duration::from_millis(2400) {
            self.volume_request = None;
            self.note("Keine Antwort vom Player")
        }
    }
    fn toggle_discord(&mut self) {
        if !self.owner {
            self.note("Andere Island aktiv");
            return;
        }
        let enabled = self.cfg["presence"] != true;
        let id = st(&self.cfg, "discordApplicationId");
        if enabled && (!(15..=21).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit())) {
            self.note("Discord Application ID prüfen");
            return;
        }
        let mut next = self.cfg.clone();
        next["presence"] = json!(enabled);
        if os::save(&next).is_err() {
            self.note("Speichern fehlgeschlagen");
            return;
        }
        self.cfg = next;
        self.draft["presence"] = json!(enabled);
        if self.tx.send(self.cfg.clone()).is_err() {
            self.note("Gespeichert · Neustart nötig");
            return;
        }
        self.note(if enabled {
            "Discord-Freigabe an"
        } else {
            "Discord-Freigabe aus"
        });
    }
    fn action(&mut self, action: &str, token: &str) {
        self.direction = if action == "prev" { -1. } else { 1. };
        if self.state["bridge"] == true && self.owner {
            if action == "like" {
                self.like_at = self.time;
                self.liked = self.state["liked"] != 1;
                self.dirty = true
            }
            let page = st(&self.state, "volumePage");
            let mut bus = self.bus.lock().unwrap();
            if token.is_empty() && page.len() == 16 && self.state["bridgeBuild"] == "1.5.9" {
                bus.send(action, &format!("{page}:control"));
            } else {
                bus.send(action, token)
            }
            return;
        }
        if matches!(action, "queue" | "like" | "dislike") || self.state["bridge"] == true {
            self.note("Browsersteuerung belegt oder nicht verfügbar");
            return;
        }
        if st(&self.state, "sourceKey").is_empty() {
            self.note("Keine aktive Medienquelle");
            return;
        }
        let _ = self
            .tx
            .send(json!({"action":action,"sourceKey":self.state["sourceKey"]}));
    }
    unsafe fn settings(&mut self, on: bool) {
        if !on && self.settings && IsWindowVisible(self.hwnd) != 0 {
            self.closing = true;
            self.fx_at = self.time;
            self.dirty = true;
            return;
        }
        self.show_panel(on)
    }
    unsafe fn show_panel(&mut self, on: bool) {
        self.panel_cache = None;
        self.closing = false;
        self.fx_at = if on { self.time } else { -2. };
        if self.picker.take().is_some() {
            SetFocus(self.hwnd);
        }
        self.draft = self.cfg.clone();
        if !on {
            self.art.icons = draw::icons(&self.cfg)
        }
        if on && self.catalog.is_none() {
            self.catalog = Some(os::app_catalog());
        }
        self.settings = on;
        self.status = if !self.owner {
            "Browser-Bridge belegt · nur Anzeige"
        } else {
            ""
        }
        .into();
        self.record = None;
        self.open = 0.;
        self.morph = Default::default();
        self.dirty = true;
        SetWindowLongPtrW(
            self.hwnd,
            GWL_EXSTYLE,
            (WS_EX_LAYERED
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | if on { 0 } else { WS_EX_NOACTIVATE }) as isize,
        );
        if on {
            SetForegroundWindow(self.hwnd);
        }
    }
    unsafe fn sync_search(&mut self) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        let mut buf = [0u16; 97];
        let n = GetWindowTextW(self.search, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        let text = String::from_utf16_lossy(&buf[..n]);
        if p.query != text {
            p.query = text;
            p.skip = 0;
            p.row = 0;
        }
        let sel = SendMessageW(self.search, EM_GETSEL, 0, 0) as usize;
        let offset = |i: usize| {
            String::from_utf16_lossy(&buf[..i.min(n)])
                .len()
                .min(p.query.len())
        };
        self.selection = (offset(sel & 65535), offset(sel >> 16));
        self.dirty = true;
    }
    unsafe fn pick_slot(&mut self, index: usize) {
        self.picker = Some(Picker {
            index,
            query: String::new(),
            list: self.installed.clone(),
            skip: 0,
            row: 0,
        });
        self.panel_cache = None;
        self.dirty = true;
        SetWindowTextW(self.search, w("").as_ptr());
        SetForegroundWindow(self.hwnd);
        SetFocus(self.search);
        self.sync_search();
    }
    unsafe fn option(&mut self, x: f32, y: f32) {
        self.panel_cache = None;
        self.record = None;
        self.dirty = true;
        if let Some(p) = self.picker.as_ref() {
            let i = p.index;
            if (23.0..469.).contains(&x) && (53.0..89.).contains(&y) {
                SetForegroundWindow(self.hwnd);
                SetFocus(self.search);
                if x > 431. {
                    SetWindowTextW(self.search, w("").as_ptr());
                } else {
                    SendMessageW(self.search, EM_SETSEL, 0, -1);
                }
                self.sync_search();
                return;
            }
            if y > 472. && x > 310. {
                self.picker = None;
                SetFocus(self.hwnd);
                return;
            }
            let app = if y > 472. && x < 220. {
                os::pick(self.hwnd)
            } else if (102.0..462.).contains(&y) {
                p.visible()
                    .get(((y - 102.) / 40.) as usize)
                    .map(|v| (*v).clone())
            } else {
                None
            };
            if let Some(app) = app {
                if os::valid_choice(st(&app, "path")) {
                    self.draft["apps"][i] = app;
                    self.art.icons = draw::icons(&self.draft);
                    self.picker = None;
                    SetFocus(self.hwnd);
                } else {
                    self.note("App oder Verknüpfung nicht mehr verfügbar")
                }
            }
            return;
        }
        if y < 65. && x > 610. || y >= 535. && (454.0..550.).contains(&x) {
            self.settings(false);
            return;
        }
        if y >= 535. && x < 121. {
            DestroyWindow(self.hwnd);
            return;
        }
        if y >= 535. && x >= 550. {
            if self.draft["presence"] == true
                && !(15..=21).contains(&st(&self.draft, "discordApplicationId").len())
            {
                self.note("Discord Application ID prüfen");
                return;
            }
            let mut unique = std::collections::HashSet::new();
            for key in KEYS {
                if !unique.insert(self.draft["hotkeys"][key].to_string()) {
                    self.note("Tastenkürzel doppelt vergeben");
                    return;
                }
            }
            for key in ["autostart", "prismfxEnabled", "presence", "taskbarTheme"] {
                if !self.owner && self.cfg[key] != self.draft[key] {
                    self.note("Diese Einstellung ist belegt, solange die alte Island läuft.");
                    return;
                }
            }
            if self.cfg["taskbarTheme"] != self.draft["taskbarTheme"] && !theme::request(self) {
                return;
            }
            if self.cfg["autostart"] != self.draft["autostart"]
                && !os::autostart(self.draft["autostart"] == true)
            {
                self.note("Autostart der alten Island noch eingetragen oder Zugriff fehlt");
                return;
            }
            if self.cfg["prismfxEnabled"] != self.draft["prismfxEnabled"]
                && !os::prism(self.draft["prismfxEnabled"] == true)
            {
                self.note("PrismFX ist nicht installiert");
                return;
            }
            if os::save(&self.draft).is_err() {
                self.note("Einstellungen konnten nicht gespeichert werden");
                return;
            }
            self.cfg = self.draft.clone();
            let _ = self.tx.send(self.cfg.clone());
            self.settings(false);
            self.align();
            self.hotkeys();
            return;
        }
        if (68.0..116.).contains(&y) && x < 268. {
            self.tab = if x < 117. {
                0
            } else if x < 210. {
                1
            } else {
                2
            };
            return;
        }
        if !(24.0..=648.).contains(&x) {
            return;
        }
        match self.tab {
            0 if (196.0..452.).contains(&y) => {
                let row = ((y - 196.) / 73.6) as usize;
                if (y - 196.) % 73.6 > 36. {
                    return;
                }
                let col = (((x - 24.) / 208.) as usize).min(2);
                let p = st(&self.draft, "position");
                let edge = if p.starts_with("Bottom") {
                    "Bottom"
                } else {
                    "Top"
                };
                let align = if p.ends_with("Right") {
                    "Right"
                } else if p.ends_with("Left") {
                    "Left"
                } else {
                    "Center"
                };
                match row {
                    0 => {
                        self.draft["position"] = json!(format!(
                            "{}{align}",
                            if x < 336. { "Top" } else { "Bottom" }
                        ))
                    }
                    1 => {
                        self.draft["position"] =
                            json!(format!("{edge}{}", ["Left", "Center", "Right"][col]))
                    }
                    2 => self.draft["size"] = json!((["Compact", "Standard", "Large"][col])),
                    3 => self.draft["taskbarTheme"] = json!((["off", "muusy", "clear"][col])),
                    _ => {}
                }
            }
            1 => {
                if x < 320. {
                    if (338.0..374.).contains(&y) {
                        self.record = Some(8)
                    } else if (24.0..313.).contains(&x) && (395.0..453.).contains(&y) {
                        flip(&mut self.draft["presence"])
                    } else if (172.0..301.).contains(&y) {
                        let i = ((y - 172.) / 46.) as usize;
                        flip(&mut self.draft["sources"][["youtube", "spotify", "vlc"][i]])
                    }
                } else if x >= 460. && (299.0..435.).contains(&y) {
                    self.record = Some(((y - 299.) / 34.) as usize)
                } else if x > 350. && (170.0..270.).contains(&y) {
                    let i = ((y - 170.) / 34.) as usize;
                    flip(&mut self.draft[["hotkeysEnabled", "autostart", "prismfxEnabled"][i]])
                }
            }
            2 if (188.0..492.).contains(&y) => {
                let i = ((y - 188.) / 76.) as usize;
                let offset = (y - 188.) % 76.;
                if offset >= 68. || !(25.0..647.).contains(&x) {
                    return;
                }
                if !self.draft["apps"][i].is_object() {
                    self.pick_slot(i);
                } else if x >= 410. && offset >= 40. {
                    let other = match x {
                        410.0..=536.0 if i > 0 => i - 1,
                        546.0..=639.0 if i < 3 => i + 1,
                        _ => return,
                    };
                    if let Some(apps) = self.draft["apps"].as_array_mut() {
                        apps.swap(i, other)
                    }
                } else if x >= 546. {
                    self.draft["apps"][i] = V::Null;
                } else if !(74.0..410.).contains(&x) {
                    self.pick_slot(i);
                } else {
                    self.record = Some(4 + i)
                }
                self.art.icons = draw::icons(&self.draft)
            }
            _ => {}
        }
        if self.record.is_some() {
            SetForegroundWindow(self.hwnd);
            SetFocus(self.hwnd);
        }
    }
    fn seek_time(&self, x: f32) -> f64 {
        let d = self.state["duration"].as_f64().unwrap_or_default();
        let offset = x - self.dims().0 as f32 / 2. + 185.;
        (d * (offset as f64 / 370.).clamp(0., 1.)).min((d - 0.1).max(0.))
    }
    fn finish_seek(&mut self, old: V, x: f32) {
        if self.settings
            || ["sourceKey", "title", "artist", "seekToken", "duration"]
                .iter()
                .any(|k| old[*k] != self.state[*k])
        {
            return;
        }
        let seconds = self.seek_time(x);
        match st(&old, "sourceKey") {
            "youtube" if old["bridge"] == true => {
                let token = st(&old, "seekToken");
                let mut bus = self.bus.lock().unwrap();
                if !token.is_empty()
                    && bus.owner
                    && st(&bus.data, "seekToken") == token
                    && bridge::now().abs_diff(bus.data["at"].as_u64().unwrap_or_default()) < 6000
                {
                    bus.send("seek", token);
                    let cmd = bus.commands.last_mut().unwrap();
                    cmd["seconds"] = json!(seconds);
                    cmd["expiresAt"] = json!(bridge::now() + 2000);
                } else {
                    drop(bus);
                    self.note("Bridge 1.5.8 prüfen")
                }
            }
            "spotify" | "vlc" => {
                let _=self.tx.send(json!({"action":"seek","sourceKey":old["sourceKey"],"title":old["title"],"seconds":seconds}));
            }
            _ => self.note("Spulen nicht verfügbar"),
        }
    }
    unsafe fn click(&mut self, pt: POINT) {
        let (x, y) = self.cursor;
        if self.closing || self.settings && self.time - self.fx_at < 0.2 {
            return;
        }
        if self.settings {
            self.option(x, y);
            return;
        }
        let m = self.dims().0 as f32 / 2.;
        let dx = x - m;
        if self.morph.fade > 0.6 && dx.abs() <= 185. && (y - 79.).abs() <= 10. {
            if self.state["duration"].as_f64().unwrap_or_default() > 0. {
                self.scrub = Some(self.state.clone());
                SetCapture(self.hwnd);
                self.dirty = true;
            }
            return;
        }
        let transport = (y - 129.).abs() < 27.
            && [-164., -72., 0., 72., 164.]
                .iter()
                .any(|d| (dx - d).abs() < 27.);
        let queue = (189.0..255.).contains(&y) && dx.abs() < 185.;
        let dock = (y - 295.).abs() < 25. && dx.abs() < 173.;
        if !(transport || queue || dock) {
            if self.drag.is_some() || !primary_down() || drag_interrupted() {
                return;
            }
            SetCapture(self.hwnd);
            if GetCapture() != self.hwnd {
                return;
            }
            self.drop_limit = None;
            self.drag_start = (pt.x, pt.y);
            self.moved = false;
            let min = self.px(6);
            self.drag = Some(Drag {
                anchor: self.pos,
                threshold: (
                    GetSystemMetrics(SM_CXDRAG).max(min),
                    GetSystemMetrics(SM_CYDRAG).max(min),
                ),
            });
            return;
        }
        if self.morph.fade < 0.25 {
            return;
        }
        if (y - 129.).abs() < 27. {
            for (i, d) in [-164., -72., 0., 72., 164.].iter().enumerate() {
                if (dx - d).abs() < 27. {
                    self.action(["like", "prev", "play", "next", "dislike"][i], "")
                }
            }
        }
        if queue {
            let i = ((y - 189.) / 22.) as usize;
            let token = st(&self.state["queue"][i], "queueToken").to_owned();
            if !token.is_empty() {
                self.action("queue", &token)
            }
        }
        if (y - 295.).abs() < 25. {
            if share_hit(dx, y) {
                if self.morph.fade > 0.95 {
                    self.toggle_discord();
                }
                return;
            }
            let Some(i) = DOCK_CENTERS
                .iter()
                .position(|center| (dx - center).abs() < 24.)
            else {
                return;
            };
            if i == 4 {
                self.settings(true)
            } else if !os::launch(st(&self.cfg["apps"][i], "path")) {
                self.tab = 2;
                self.settings(true);
                if !self.cfg["apps"][i].is_object() {
                    self.pick_slot(i)
                } else {
                    self.note("App konnte nicht geöffnet werden. Bitte erneut auswählen.")
                }
            }
        }
    }
    unsafe fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag {
            self.pos = drag.anchor;
            self.spring = (0., 0.);
            self.end_drag();
            self.dirty = true;
        }
    }
    unsafe fn end_drag(&mut self) {
        self.drag = None;
        self.drop_limit = None;
        self.moved = false;
        self.armed = false;
        self.arm_scale = 0.;
        if GetCapture() == self.hwnd {
            ReleaseCapture();
        }
        if !self.drop_hwnd.is_null() {
            DestroyWindow(self.drop_hwnd);
            self.drop_hwnd = null_mut()
        }
    }
    unsafe fn drop_target(&mut self, pt: POINT, dt: f32) {
        let r = area(pt.x, pt.y);
        let x = (r.left + r.right) / 2;
        let y = r.bottom - self.px(54);
        let near = ((pt.x - x) as f32).hypot((pt.y - y) as f32)
            <= self.px(if self.armed { 48 } else { 42 }) as f32;
        let down = pt.y - self.drag_start.1;
        let reveal =
            down >= self.px(54) || (down >= self.px(12) && pt.y >= r.bottom - self.px(140));
        if !reveal {
            self.drop_limit = None;
            self.armed = false;
            if !self.drop_hwnd.is_null() {
                DestroyWindow(self.drop_hwnd);
                self.drop_hwnd = null_mut();
            }
            return;
        }
        self.armed = near;
        // Keep the dragged card clear of the hit area without changing the saved location.
        self.drop_limit = if (self.pos.0 - x).abs() < self.px(self.dims().0 as i32 / 2 + 50) {
            Some(y - self.px(52))
        } else {
            None
        };
        if self.drop_hwnd.is_null() {
            self.drop_at = self.time;
            self.arm_scale = 0.;
            self.drop_hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                w("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                self.hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
        }
        let t = self.time - self.drop_at;
        self.arm_scale += ((self.armed as i32) as f32 - self.arm_scale) * (1. - (-dt * 30.).exp());
        let width = self.px(88);
        let height = width;
        let mut pic = draw::drop_target(
            width as u32,
            1. - (1. - t / 0.16).max(0.).powi(3),
            self.arm_scale,
        );
        let opacity = 255. * (1. - (1. - t / 0.13).max(0.).powi(3));
        let (dc, bmp, old, bits) = os::surface(width, height);
        if !bits.is_null() {
            for b in pic.data_mut().chunks_exact_mut(4) {
                b.swap(0, 2)
            }
            std::ptr::copy_nonoverlapping(pic.data().as_ptr(), bits, pic.data().len());
            UpdateLayeredWindow(
                self.drop_hwnd,
                null_mut(),
                &POINT {
                    x: x - width / 2,
                    y: y - height / 2,
                },
                &SIZE {
                    cx: width,
                    cy: height,
                },
                dc,
                &POINT { x: 0, y: 0 },
                0,
                &BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: opacity as u8,
                    AlphaFormat: 1,
                },
                ULW_ALPHA,
            );
            ShowWindow(self.drop_hwnd, SW_SHOWNOACTIVATE);
        }
        os::free(dc, bmp, old);
    }
    unsafe fn tick(&mut self, dt: f32) {
        self.time += dt;
        if let Some(apps) = self.catalog.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.catalog = None;
            self.installed = apps;
            if let Some(p) = self.picker.as_mut() {
                p.list = self.installed.clone();
                p.skip = 0;
                p.row = 0;
                self.dirty = true;
            }
        }
        self.check_volume();
        if let Some(start) = self.exit_at {
            if self.time - start >= 0.125 {
                if DestroyWindow(self.hwnd) == 0 {
                    PostQuitMessage(0);
                }
            } else {
                self.draw()
            }
            return;
        }
        if self.closing && self.time - self.fx_at >= 0.25 {
            self.show_panel(false)
        }
        if self.settings && self.time - self.fx_at < 0.67 {
            self.dirty = true
        }
        while let Ok((state, img, owner)) = self.rx.try_recv() {
            if self.settings && self.state["discordStatus"] != state["discordStatus"] {
                self.dirty = true;
                self.panel_cache = None;
            }
            if img.is_some() {
                self.art.compact = None;
                self.dirty = true
            }
            if self.owner != owner {
                self.owner = owner;
                self.hotkeys();
                if owner && self.cfg["prismfxEnabled"] == true {
                    os::prism(true);
                }
            }
            if let Some(data) = img {
                self.art.cover = draw::picture(&data, 48, 13.).unwrap_or_else(draw::fallback)
            } else if self.state["title"] != state["title"] {
                self.art.cover = draw::fallback()
            }
            self.dirty |= self.state["title"] != state["title"]
                || self.state["artist"] != state["artist"]
                || self.state["playing"] != state["playing"]
                || self.open > 0. && self.state != state;
            if self.state["title"] != state["title"]
                && !st(&self.state, "title").is_empty()
                && !st(&state, "title").is_empty()
            {
                self.track_at = self.time;
            }
            self.state = state;
        }
        while let Ok(v) = self.bat.try_recv() {
            self.dirty |= self.battery != v;
            self.battery = v;
        }
        if self.hidden {
            return;
        }
        let mut pt = zeroed();
        if GetCursorPos(&mut pt) == 0 {
            self.cancel_drag();
            if self.dirty {
                self.draw()
            }
            return;
        }
        let mut speed = (0., 0.);
        if let Some(drag) = self.drag {
            if GetCapture() != self.hwnd || drag_interrupted() || !primary_down() {
                self.cancel_drag();
            } else if let Some(next) = drag.position(self.drag_start, pt, self.moved) {
                self.moved = true;
                speed = (1., 1.);
                self.pos = next;
                self.drop_target(pt, dt);
                self.dirty = true
            }
        }
        if self.spring.0.abs() + self.spring.1.abs() > 0.001 || speed != (0., 0.) {
            self.spring = motion::lift_step(self.spring, speed.0, dt);
            self.dirty = true
        }
        let (x, y) = self.origin();
        let old = self.cursor;
        self.cursor = (
            (pt.x - x) as f32 / self.scale,
            (pt.y - y) as f32 / self.scale,
        );
        let (width, h) = self.dims();
        let inside = self.cursor.0 >= 0.
            && self.cursor.0 < width as f32
            && self.cursor.1 >= 0.
            && self.cursor.1 < h as f32;
        if self.scrub.is_some() && GetCapture() != self.hwnd {
            self.scrub = None;
            self.dirty = true
        }
        if self.scrub.is_some() {
            self.dirty |= old != self.cursor;
        }
        if inside || self.scrub.is_some() {
            self.leave = Instant::now()
        }
        if self.settings && self.picker.is_some() && old != self.cursor {
            self.dirty = true
        }
        if !self.settings {
            // The pointer can reach a button before the opening animation does.
            let elapsed = self.leave.elapsed().as_millis();
            let ahead = !inside && self.morph.active && self.morph.opening && elapsed < 280 && {
                let w = self.widths().1;
                let (x, y) = self.origin_for(w as u32, 340);
                (x..x + self.px(w)).contains(&pt.x) && (y..y + self.px(340)).contains(&pt.y)
            };
            let target = !self.moved && (inside || elapsed < 110 || ahead);
            self.dirty |= self.morph.step(target, self.time) || inside && old != self.cursor;
            self.open = self.morph.y.clamp(0., 1.);
            let playing = self.state["playing"] == true;
            let peak = if playing {
                self.meter
                    .as_ref()
                    .and_then(|m| m.GetPeakValue().ok())
                    .unwrap_or_default()
            } else {
                0.
            };
            self.dirty |= self.spectrum.step(peak, playing, self.time, dt)
                || self.time - self.track_at < 0.43
                || self.time - self.like_at < 0.9;
        }
        if self.until < Instant::now() && !self.status.is_empty() && !self.settings {
            self.status.clear();
            self.dirty = true
        }
        if self.dirty {
            self.draw()
        }
    }
}

mod theme;
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_DISPLAYCHANGE | WM_DEVICECHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            if msg != WM_SETTINGCHANGE || wp == SPI_SETWORKAREA as usize {
                PostMessageW(h, WM_APP + 7, msg as usize, 0);
            }
            0
        }
        WM_CANCELMODE | WM_ACTIVATEAPP if wp == 0 => {
            PostMessageW(h, WM_APP + 8, 0, 0);
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_NCHITTEST => HTCLIENT as isize,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
unsafe fn run() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--theme" {
        std::process::exit(if theme::apply(&args[2]) { 0 } else { 1 })
    }
    let preview = args.iter().any(|a| a == "--preview");
    let simulate = args.iter().any(|a| a == "--benchmark");
    let panel_test = args.iter().any(|a| a == "--panel");
    let timing = args.iter().any(|a| a == "--timing");
    let smoke = timing || simulate || args.iter().any(|a| a == "--smoke");
    let _guard = CreateMutexW(null(), 0, w("Local\\MuusyIslandRust2").as_ptr());
    if GetLastError() == ERROR_ALREADY_EXISTS && !preview && !smoke {
        return;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    media::init();
    let class = w("MuusyRust2");
    let instance = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..zeroed()
    };
    RegisterClassW(&wc);
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(),
        w("Muusy Island 2.0").as_ptr(),
        WS_POPUP,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return;
    }
    // Keep native keyboard editing and IME handling outside the layered bitmap.
    let search = CreateWindowExW(
        0,
        w("EDIT").as_ptr(),
        w("").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
        -600,
        -100,
        440,
        28,
        hwnd,
        null_mut(),
        instance,
        null(),
    );
    if search.is_null() {
        return;
    }
    SendMessageW(search, EM_SETLIMITTEXT, 96, 0);
    let cfg = os::config();
    let bus = if preview || smoke {
        Default::default()
    } else {
        bridge::start()
    };
    let (tx, rx) = media::start(bus.clone(), cfg.clone());
    let (sender, bat) = std::sync::mpsc::channel();
    let (refresh_battery, wake_battery) = std::sync::mpsc::sync_channel(1);
    if !preview {
        std::thread::spawn(move || loop {
            if sender.send(os::battery()).is_err() {
                break;
            }
            match wake_battery.recv_timeout(Duration::from_secs(60)) {
                Ok(()) => {
                    std::thread::sleep(Duration::from_secs(2));
                    let _ = wake_battery.try_recv();
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
        });
    }
    let mut a = App {
        catalog: None,
        installed: Vec::new(),
        frame: None,
        wheel: 0,
        volume_request: None,
        panel_cache: None,
        picker: None,
        hwnd,
        search,
        selection: (0, 0),
        draft: cfg.clone(),
        art: draw::Art::new(&cfg),
        cfg,
        state: V::Null,
        bus,
        tx,
        rx,
        bat,
        battery: Vec::new(),
        owner: false,
        settings: false,
        tab: 0,
        record: None,
        status: String::new(),
        until: Instant::now(),
        morph: Default::default(),
        open: 0.,
        time: 0.,
        spectrum: Default::default(),
        track_at: -1.,
        direction: 1.,
        fx_at: -2.,
        like_at: -2.,
        liked: false,
        closing: false,
        cursor: (-1., -1.),
        scrub: None,
        drag: None,
        pos: (0, 0),
        hidden: false,
        meter: media::meter(),
        dirty: true,
        leave: Instant::now() - Duration::from_secs(1),
        drop_hwnd: null_mut(),
        armed: false,
        drop_at: 0.,
        drop_limit: None,
        arm_scale: 0.,
        exit_at: None,
        moved: false,
        drag_start: (0, 0),
        spring: (0., 0.),
        keys: false,
        scale: GetDpiForWindow(hwnd) as f32 / 96.,
    };
    a.align();
    if preview && args.iter().any(|arg| arg == "--check-position") {
        // Exercise the real layered window privately. Never show, activate or save it.
        let original = a.cfg.clone();
        let anchor = a.pos;
        a.draw();
        let bounds = || {
            let mut r: RECT = zeroed();
            assert_ne!(GetWindowRect(hwnd, &mut r), 0);
            (r.left, r.top)
        };
        let expected = bounds();
        assert_eq!(expected, (a.origin().0 - a.px(16), a.origin().1 - a.px(16)));
        for delta in [17, -23, 41] {
            assert_ne!(
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    expected.0 + delta,
                    expected.1 + delta,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
                ),
                0
            );
            assert_ne!(bounds(), expected);
            a.check_anchor();
            assert!(a.dirty);
            a.draw();
            assert_eq!(bounds(), expected);
            a.drag = Some(Drag {
                anchor,
                threshold: (6, 6),
            });
            a.moved = true;
            a.pos = (anchor.0 + delta, anchor.1 + delta);
            a.draw();
            a.cancel_drag();
            a.draw();
            assert_eq!(a.pos, anchor);
            assert_eq!(bounds(), expected);
            assert_eq!(a.cfg, original);
        }
        std::fs::write("position-test.txt",format!("anchor={anchor:?} window={expected:?} 3 external moves and 3 cancelled drags restored")).unwrap();
        return;
    }
    if preview {
        // Exercise settings state transitions without writing preferences.
        a.settings = true;
        a.tab = 0;
        a.option(529., 372.);
        assert_eq!(a.draft["size"], "Large");
        a.option(628., 32.);
        assert_eq!(a.draft, a.cfg);
        a.status.clear();
        a.until = Instant::now();
        a.state = json!({"title":"The One That Got Away (Hardstyle)","artist":"prodArvee","current":107,"duration":188,"playing":true,"liked":1,"queue":[{"title":"Break the Rules","artist":"Hardstyle"},{"title":"You Don't Know Me","artist":"Hoshikuma Minami"},{"title":"The One That Got Away","artist":"prodArvee"}]});
        if args.iter().any(|arg| arg == "--check-fonts") {
            a.state["title"] = json!("𝐭𝐫𝐞𝐢𝐭 - 𝐋'𝐚𝐦𝐨𝐮𝐫 𝐓𝐨𝐮𝐣𝐨𝐮𝐫𝐬 𝐇𝐚𝐫𝐝𝐭𝐞𝐤𝐤");
            a.state["artist"] = json!("東京 · 서울 · 北京");
            a.state["queue"] = json!([{"title":"𝐭𝐫𝐞𝐢𝐭 - 𝐋'𝐚𝐦𝐨𝐮𝐫 𝐓𝐨𝐮𝐣𝐨𝐮𝐫𝐬 𝐇𝐚𝐫𝐝𝐭𝐞𝐤𝐤 (𝐒𝐔𝐏𝐄𝐑 𝐒𝐋𝐎𝐖𝐄𝐃)","artist":"Empty"},{"title":"東京の夜 · 서울 · 中文 · 🎵","artist":"Österreich"},{"title":"مرحبا بالعالم · नमस्ते","artist":"音楽"}]);
        }
        if args.iter().any(|arg| arg == "--check-battery") {
            a.battery = os::battery();
            std::fs::write("battery.txt", format!("{:?}", a.battery)).unwrap();
        }
        a.cfg["size"] = json!("Compact");
        a.art.cover =
            draw::picture(include_bytes!("../assets/muusy-island-icon.ico"), 48, 13.).unwrap();
        draw::drop_target(88, 1., 0.)
            .save_png("drop-idle.png")
            .unwrap();
        draw::drop_target(88, 1., 1.)
            .save_png("drop-active.png")
            .unwrap();
        a.spectrum.bars = [0.28, 0.38, 0.52, 0.68, 0.44, 0.62, 0.48];
        a.morph.zoom = 1.;
        let panel = draw::Panel::new({
            a.settings = true;
            let img = draw::render(&mut a);
            a.settings = false;
            img
        });
        for ms in [50, 120, 210, 310, 480] {
            let (z, _, _, blur) = motion::panel(ms as f32 / 1000., false);
            panel
                .frame(z, blur)
                .save_png(format!("panel-{ms}.png"))
                .unwrap();
        }
        for (i, n) in ["compact", "expanded", "settings", "playback", "apps"]
            .iter()
            .enumerate()
        {
            a.open = if i == 0 { 0. } else { 1. };
            a.morph.x = a.open;
            a.morph.y = a.open;
            a.morph.fade = a.open;
            a.settings = i >= 2;
            a.tab = i.saturating_sub(2);
            if i == 1 || i == 3 {
                let saved = a.cfg["presence"].clone();
                let draft = a.draft["presence"].clone();
                for on in [true, false] {
                    a.cfg["presence"] = json!(on);
                    a.draft["presence"] = json!(on);
                    draw::render(&mut a)
                        .save_png(format!("switch-{n}-{on}.png"))
                        .unwrap();
                }
                a.cfg["presence"] = saved;
                a.draft["presence"] = draft;
            }
            if i == 4 {
                a.draft["apps"] = json!([null,{"name":"Discord","path":"Discord.lnk"},{"name":"Explorer","path":"explorer.exe"},{"name":"Notepad","path":"notepad.exe"}]);
                a.art.icons = vec![None; 4];
                a.option(460., 188. + 76. + 52.);
                assert_eq!(a.draft["apps"][0]["name"], "Discord");
                a.option(584., 188. + 52.);
                assert!(a.draft["apps"][0].is_null());
                a.option(180., 210.);
                a.option(80., 70.);
                for ch in "Codez".encode_utf16() {
                    SendMessageW(a.search, WM_CHAR, ch as usize, 0);
                }
                SendMessageW(a.search, WM_CHAR, 8, 0);
                SendMessageW(a.search, WM_CHAR, 120, 0);
                a.sync_search();
                assert_eq!(a.picker.as_ref().unwrap().query, "Codex");
                a.option(447., 70.);
                assert!(a.picker.as_ref().unwrap().query.is_empty());
                assert_eq!(a.picker.take().unwrap().index, 0);
            }
            if i == 1 {
                for (offset, label) in [(-185., "start"), (20., "middle"), (185., "end")] {
                    a.cursor = (a.dims().0 as f32 / 2. + offset, 79.);
                    draw::render(&mut a)
                        .save_png(format!("seek-{label}.png"))
                        .unwrap();
                }
                a.cursor = (-1., -1.);
            }
            draw::render(&mut a).save_png(format!("{n}.png")).unwrap()
        }
        a.picker = Some(Picker {
            index: 0,
            query: "co".into(),
            list: vec![
                json!({"name":"Codex","path":"shell:AppsFolder\\Example.App_x!App"}),
                json!({"name":"Control Panel","path":"Panel.lnk"}),
            ],
            row: 0,
            skip: 0,
        });
        a.selection = (2, 2);
        draw::render(&mut a).save_png("picker.png").unwrap();
        a.picker = None;
        a.settings = false;
        a.morph = Default::default();
        a.open = 0.;
        let compact = draw::render(&mut a);
        let mut pair = tiny_skia::Pixmap::new(800, 216).unwrap();
        pair.fill(tiny_skia::Color::from_rgba8(36, 37, 42, 255));
        for (cx, focus) in [(200, 0.), (600, 1.)] {
            let lift = 1.025 - 0.085 * focus;
            let paint = tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..Default::default()
            };
            pair.draw_pixmap(
                0,
                0,
                compact.as_ref(),
                &paint,
                tiny_skia::Transform::from_row(
                    lift,
                    0.,
                    0.,
                    lift,
                    cx as f32 - 180. * lift,
                    66. - 53. * lift,
                ),
                None,
            );
            pair.draw_pixmap(
                cx - 44,
                118,
                draw::drop_target(88, 1., focus).as_ref(),
                &Default::default(),
                tiny_skia::Transform::identity(),
                None,
            );
        }
        pair.save_png("drag-compare.png").unwrap();
        a.morph.x = 1.;
        a.morph.y = 1.;
        a.morph.zoom = 1.;
        a.morph.fade = 1.;
        a.open = 1.;
        a.time = 2.;
        a.track_at = 1.84;
        a.like_at = 1.86;
        a.liked = true;
        draw::render(&mut a).save_png("track-change.png").unwrap();
        a.time = 0.;
        a.track_at = -1.;
        a.like_at = -2.;
        a.morph = Default::default();
        let mut trace = String::new();
        for (open, base) in [(true, 0.), (false, 1.)] {
            for ms in (0..=700).step_by(10) {
                let t = base + ms as f32 / 1000.;
                a.morph.step(open, t);
                a.open = a.morph.y.clamp(0., 1.);
                let (w, h) = a.dims();
                trace += &format!("{open},{ms},{w},{h},{},{}\n", a.morph.fade, a.morph.zoom);
                if args.iter().any(|a| a == "--frames")
                    || [0, 70, 120, 180, 250, 320, 450, 650].contains(&ms)
                {
                    draw::render(&mut a)
                        .save_png(format!("motion-{open}-{ms}.png"))
                        .unwrap()
                }
            }
        }
        std::fs::write("motion.csv", trace).unwrap();
        return;
    }
    if smoke {
        a.pos = (0, 0);
    }
    a.draw();
    if !smoke {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    let start = Instant::now();
    let mut last = start;
    let mut refresh = start;
    let mut next_topmost = start;
    let mut samples = String::new();
    let mut next_frame = start;
    let mut msg: MSG = zeroed();
    loop {
        let now = Instant::now();
        if simulate {
            let mut b = a.bus.lock().unwrap();
            b.data = json!({"at":bridge::now(),"sourceKey":"youtube","playing":true,"title":"Testsignal","artist":"Muusy","duration":180,"current":start.elapsed().as_secs_f64()});
        }
        if smoke && start.elapsed().as_secs() >= 15 {
            std::fs::write("smoke.txt",format!("draw_error={} owner={} playing={} source={} title_present={} battery={} scale={}",!a.status.is_empty(),a.owner,a.state["playing"],st(&a.state,"sourceKey"),!st(&a.state,"title").is_empty(),!a.battery.is_empty(),a.scale)).unwrap();
            break;
        }
        // WS_EX_TOPMOST alone can lose its position to a later overlay.
        // Match the original Island's cadence without activating the window.
        if now >= next_topmost {
            next_topmost = now + Duration::from_millis(350);
            if !smoke
                && !a.hidden
                && a.drag.is_none()
                && a.exit_at.is_none()
                && IsWindowVisible(hwnd) != 0
                && IsIconic(hwnd) == 0
                && GetLastActivePopup(hwnd) == hwnd
            {
                a.check_anchor();
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
        if refresh.elapsed().as_secs() >= 8 {
            a.meter = media::meter();
            if !a.keys && a.owner && a.cfg["hotkeysEnabled"] == true {
                a.hotkeys()
            }
            refresh = now;
        }
        if now >= next_frame {
            let dt = now.duration_since(last).as_secs_f32();
            if timing {
                use std::fmt::Write;
                a.time = start.elapsed().as_secs_f32();
                if a.time >= 4.5 {
                    std::fs::write("frames.csv", samples).unwrap();
                    return;
                }
                let t = a.time % 1.5;
                a.state = json!({"title":"Muusy Island","artist":"Frame timing","playing":true,"duration":212,"current":102,"queue":[{"title":"Test song","artist":"Artist"}]});
                a.morph.step(t < 0.82, a.time);
                a.open = a.morph.y.clamp(0., 1.);
                if panel_test {
                    a.settings = true;
                    a.closing = t >= 0.82;
                    a.fx_at = a.time - if a.closing { t - 0.82 } else { t };
                }
                a.draw();
                writeln!(
                    samples,
                    "{},{},{}",
                    a.time,
                    dt * 1000.,
                    now.elapsed().as_secs_f32() * 1000.
                )
                .unwrap();
            } else {
                a.tick(dt.min(0.1));
            }
            last = now;
            let delay = if a.hidden {
                300
            } else if a.exit_at.is_some()
                || a.scrub.is_some()
                || a.drag.is_some()
                || a.morph.active
                || (timing && panel_test)
                || a.time - a.like_at < 0.9
                || a.time - a.fx_at < 0.67
                || a.time - a.track_at < 0.43
                || a.spring.0 > 0.001
                || !a.settings && a.state["playing"] == true && (a.open > 0. || timing)
            {
                15
            } else if !a.settings && a.state["playing"] == true {
                16
            } else {
                55
            };
            if delay == 15 && DwmFlush() == 0 && now.elapsed() >= Duration::from_millis(1) {
                next_frame = Instant::now();
            } else {
                next_frame = now + Duration::from_millis(delay);
            }
        }
        let delay = next_frame
            .saturating_duration_since(Instant::now())
            .as_micros()
            .div_ceil(1000) as u32;
        MsgWaitForMultipleObjectsEx(0, null(), delay, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                return;
            }
            if msg.hwnd == search && a.picker.is_some() {
                if msg.message == WM_KEYDOWN
                    && msg.wParam == 65
                    && GetKeyState(VK_CONTROL as i32) < 0
                {
                    SendMessageW(search, EM_SETSEL, 0, -1);
                    a.sync_search();
                    continue;
                }
                if !((msg.message == WM_KEYDOWN && matches!(msg.wParam, 13 | 27 | 38 | 40))
                    || msg.message == WM_MOUSEWHEEL)
                {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if matches!(
                        msg.message,
                        WM_CHAR | WM_KEYDOWN | WM_IME_COMPOSITION | WM_PASTE | WM_CUT | WM_CLEAR
                    ) {
                        a.sync_search();
                        next_frame = Instant::now();
                    }
                    continue;
                }
            }
            if msg.hwnd == hwnd || msg.hwnd == search {
                match msg.message {
                    WM_MOUSEMOVE
                        if !a.morph.active
                            && !a.settings
                            && (a.open == 0. || a.state["playing"] != true) =>
                    {
                        next_frame = next_frame.min(last + Duration::from_millis(8));
                    }
                    WM_LBUTTONDOWN => {
                        // MSG.pt is the screen position when Windows queued the event.
                        let pt = msg.pt;
                        let (x, y) = a.origin();
                        a.cursor = ((pt.x - x) as f32 / a.scale, (pt.y - y) as f32 / a.scale);
                        next_frame = Instant::now();
                        last = next_frame;
                        a.click(pt);
                        continue;
                    }
                    WM_RBUTTONUP => {
                        a.cancel_drag();
                        a.settings(!a.settings);
                        next_frame = Instant::now();
                        last = next_frame;
                        continue;
                    }
                    WM_MOUSEWHEEL => {
                        if let Some(p) = a.picker.as_mut() {
                            p.scroll(if (msg.wParam >> 16) as i16 > 0 { -3 } else { 3 });
                            a.dirty = true;
                            continue;
                        }
                        if !a.settings {
                            a.adjust_volume((msg.wParam >> 16) as i16 as i32);
                            next_frame = Instant::now();
                        }
                        continue;
                    }
                    WM_LBUTTONUP if a.scrub.is_some() => {
                        let old = a.scrub.take().unwrap();
                        let mut pt = POINT {
                            x: msg.lParam as i16 as i32,
                            y: 0,
                        };
                        if GetCapture() == hwnd {
                            ReleaseCapture();
                            if ClientToScreen(hwnd, &mut pt) != 0 {
                                a.finish_seek(old, (pt.x - a.origin().0) as f32 / a.scale);
                            }
                        }
                        a.dirty = true;
                        next_frame = Instant::now();
                        continue;
                    }
                    WM_LBUTTONUP if a.drag.is_some() => {
                        let pt = msg.pt;
                        let drag = a.drag.unwrap();
                        // A release alone must never start a move or write settings.
                        if !a.moved || GetCapture() != hwnd || drag_interrupted() {
                            a.cancel_drag();
                            next_frame = Instant::now();
                            continue;
                        }
                        let Some(next) = drag.position(a.drag_start, pt, false) else {
                            a.cancel_drag();
                            continue;
                        };
                        a.pos = next;
                        a.drop_target(pt, 0.);
                        let close = a.armed;
                        let visible_y = a.origin().1;
                        if close {
                            let r = area(pt.x, pt.y);
                            a.pos.0 += (((r.left + r.right) / 2 - a.pos.0) as f32 * a.arm_scale)
                                .round() as i32;
                            a.pos.1 = if st(&a.cfg, "position").starts_with("Bottom") {
                                visible_y + a.px(a.dims().1 as i32 - 74)
                            } else {
                                visible_y
                            };
                            a.spring = (0., 0.);
                        }
                        a.end_drag();
                        if close {
                            a.exit_at = Some(a.time);
                            continue;
                        }
                        a.pos.1 = visible_y;
                        a.cfg["position"] = json!("Custom");
                        a.cfg["customLeft"] =
                            json!((a.pos.0 as f32 / a.scale) as i32 - a.widths().2 / 2);
                        a.cfg["customTop"] = json!((a.pos.1 as f32 / a.scale) as i32 - 8);
                        a.align();
                        a.save();
                        continue;
                    }
                    WM_KEYDOWN | WM_SYSKEYDOWN if a.settings => {
                        a.panel_cache = None;
                        let k = msg.wParam as u32;
                        if k == 27 {
                            if a.picker.take().is_none() {
                                a.settings(false)
                            } else {
                                SetFocus(hwnd);
                            }
                            a.dirty = true;
                            continue;
                        }
                        if let Some(p) = a.picker.as_mut() {
                            match k {
                                38 | 40 => p.navigate(if k == 38 { -1 } else { 1 }),
                                13 => {
                                    let y = 122. + 40. * p.row as f32;
                                    a.option(100., y);
                                }
                                _ => {
                                    TranslateMessage(&msg);
                                }
                            }
                            a.dirty = true;
                            continue;
                        }
                        if let Some(i) = a.record {
                            if i >= 4 {
                                if k == 13 {
                                    a.record = None;
                                    continue;
                                }
                                TranslateMessage(&msg);
                                continue;
                            }
                            if !(16..=18).contains(&k) && k != 91 && k != 92 {
                                let mut mods = 0;
                                for (vk, m) in
                                    [(VK_CONTROL, 2), (VK_MENU, 1), (VK_SHIFT, 4), (VK_LWIN, 8)]
                                {
                                    if GetKeyState(vk as i32) < 0 {
                                        mods |= m
                                    }
                                }
                                if mods > 0 {
                                    a.draft["hotkeys"][KEYS[i]] = json!({"modifiers":mods,"key":k});
                                    a.record = None;
                                    a.dirty = true
                                } else {
                                    a.note("Bitte mit Strg, Alt oder Shift kombinieren")
                                }
                            }
                        }
                        continue;
                    }
                    WM_CHAR if a.settings => {
                        a.panel_cache = None;
                        if a.picker.is_some() {
                            SendMessageW(search, WM_CHAR, msg.wParam, msg.lParam);
                            a.sync_search();
                            continue;
                        }
                        if let Some(i) = a.record.filter(|i| *i >= 4) {
                            let v = if i == 8 {
                                &mut a.draft["discordApplicationId"]
                            } else {
                                &mut a.draft["apps"][i - 4]["name"]
                            };
                            let mut s = v.as_str().unwrap_or("").to_string();
                            if msg.wParam == 8 {
                                s.pop();
                            } else if let Some(ch) = char::from_u32(msg.wParam as u32) {
                                if !ch.is_control()
                                    && s.len() < 64
                                    && (i != 8 || ch.is_ascii_digit())
                                {
                                    s.push(ch)
                                }
                            }
                            *v = json!(s);
                            a.dirty = true
                        }
                        continue;
                    }
                    WM_HOTKEY => {
                        a.cancel_drag();
                        if (101..104).contains(&msg.wParam) {
                            a.action(["play", "prev", "next"][msg.wParam - 101], "")
                        } else {
                            a.hidden = !a.hidden;
                            next_topmost = Instant::now();
                            ShowWindow(hwnd, if a.hidden { SW_HIDE } else { SW_SHOWNOACTIVATE });
                            a.dirty = true
                        }
                        continue;
                    }
                    n if n == WM_APP + 8 => {
                        a.cancel_drag();
                        continue;
                    }
                    n if n == WM_APP + 7 => {
                        if msg.wParam == WM_DEVICECHANGE as usize {
                            let _ = refresh_battery.try_send(());
                            a.meter = media::meter();
                            continue;
                        }
                        a.cancel_drag();
                        a.scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
                        a.align();
                        continue;
                    }
                    _ => {}
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmFlush() -> i32;
}
fn main() {
    unsafe { run() }
}
