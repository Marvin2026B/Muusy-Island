use super::*;
use ab_glyph::{Font, FontVec, ScaleFont};
use tiny_skia::*;
struct Metrics {
    width: usize,
    height: usize,
    xmin: i32,
    ymin: i32,
    advance_width: f32,
}
fn rasterize(f: &FontVec, ch: char, size: f32) -> (Metrics, Vec<u8>) {
    let px = size * f.height_unscaled() / f.units_per_em().unwrap_or(2048.);
    let font = f.as_scaled(px);
    let id = f.glyph_id(ch);
    let mut m = Metrics {
        advance_width: font.h_advance(id),
        width: 0,
        height: 0,
        xmin: 0,
        ymin: 0,
    };
    let Some(g) = f.outline_glyph(id.with_scale(px)) else {
        return (m, vec![]);
    };
    let bb = g.px_bounds();
    m.width = bb.width() as usize;
    m.height = bb.height() as usize;
    m.xmin = bb.min.x as i32;
    m.ymin = -bb.max.y as i32;
    let mut buf = vec![0; m.width * m.height];
    g.draw(|x, y, a| buf[y as usize * m.width + x as usize] = (a * 255.) as u8);
    (m, buf)
}
use std::collections::HashMap;
pub struct Art {
    pub compact: Option<(String, Pixmap)>,
    pub fonts: Vec<FontVec>,
    runs: fallback_text::Runs,
    cache: HashMap<(usize, char, u32), (Metrics, Vec<u8>)>,
    pub cover: Pixmap,
    pub icons: Vec<Option<Pixmap>>,
}
pub fn picture(data: &[u8], size: u32, rad: f32) -> Option<Pixmap> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(4096);
    lim.max_image_height = Some(4096);
    lim.max_alloc = Some(70000000);
    r.limits(lim);
    let img = r
        .decode()
        .ok()?
        .resize_to_fill(size, size, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let mut p = Pixmap::new(size, size)?;
    for (x, y, c) in img.enumerate_pixels() {
        let d = |i: u32| (rad - 0.5 - i.min(size - 1 - i) as f32).max(0.);
        let a = (c[3] as f32 * (rad + 0.5 - d(x).hypot(d(y))).clamp(0., 1.)) as u8;
        p.pixels_mut()[(y * size + x) as usize] =
            ColorU8::from_rgba(c[0], c[1], c[2], a).premultiply()
    }
    Some(p)
}
pub fn fallback() -> Pixmap {
    Pixmap::new(1, 1).unwrap()
}
impl Art {
    pub fn new(cfg: &V) -> Self {
        let fonts = ["segoeui", "seguisb"]
            .iter()
            .map(|n| {
                FontVec::try_from_vec(
                    std::fs::read(format!(
                        r"{}\Fonts\{}.ttf",
                        std::env::var("WINDIR").unwrap(),
                        n
                    ))
                    .unwrap(),
                )
                .unwrap()
            })
            .collect();
        Self {
            compact: None,
            fonts,
            runs: Default::default(),
            cache: HashMap::new(),
            cover: fallback(),
            icons: icons(cfg),
        }
    }
}
pub fn icons(cfg: &V) -> Vec<Option<Pixmap>> {
    (0..4)
        .map(|i| unsafe { crate::os::icon(st(&cfg["apps"][i], "path")) })
        .collect()
}
fn paint(c: u32) -> Paint<'static> {
    let mut p = Paint::default();
    let [a, r, g, b] = c.to_be_bytes();
    p.set_color_rgba8(r, g, b, a);
    p
}
pub struct Canvas<'a> {
    pub p: Pixmap,
    pub art: &'a mut Art,
    pub x: f32,
    pub y: f32,
}
pub fn sprite(name: &str) -> &'static Pixmap {
    macro_rules! img {
        ($n:literal) => {{
            static CELL: std::sync::OnceLock<Pixmap> = std::sync::OnceLock::new();
            CELL.get_or_init(|| {
                Pixmap::decode_png(include_bytes!(concat!("../assets/ui/", $n, ".png"))).unwrap()
            })
        }};
    }
    match name {
        "drop" => img!("drop"),
        "armed" => img!("armed"),
        "note" => img!("note"),
        "AlignCenter" => img!("AlignCenter"),
        "AlignLeft" => img!("AlignLeft"),
        "AlignRight" => img!("AlignRight"),
        "chev" => img!("chev"),
        "custom" => img!("custom"),
        "disliked" => img!("disliked"),
        "down" => img!("down"),
        "EdgeBottom" => img!("EdgeBottom"),
        "EdgeTop" => img!("EdgeTop"),
        "enabled" => img!("enabled"),
        "gear" => img!("gear"),
        "liked" => img!("liked"),
        "next" => img!("next"),
        "pause" => img!("pause"),
        "play" => img!("play"),
        "prev" => img!("prev"),
        "queue" => img!("queue"),
        "shell328" => img!("shell328"),
        "shell352" => img!("shell352"),
        "shell384" => img!("shell384"),
        "shell396" => img!("shell396"),
        "shell420" => img!("shell420"),
        "shell456" => img!("shell456"),
        "SizeCompact" => img!("SizeCompact"),
        "SizeLarge" => img!("SizeLarge"),
        "SizeStandard" => img!("SizeStandard"),
        "tab0" => img!("tab0"),
        "tab1" => img!("tab1"),
        "tab2" => img!("tab2"),
        "TaskbarClear" => img!("TaskbarClear"),
        "TaskbarMuusy" => img!("TaskbarMuusy"),
        "TaskbarOff" => img!("TaskbarOff"),
        "up" => img!("up"),
        _ => unreachable!(),
    }
}
impl Canvas<'_> {
    fn stamp(&mut self, name: &str, x: f32, y: f32) {
        self.p.draw_pixmap(
            (self.x + x).round() as i32,
            (self.y + y).round() as i32,
            sprite(name).as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        )
    }
    fn needs_fallback(&self, s: &str, f: usize) -> bool {
        s.chars().take(240).any(|ch| {
            if ch.is_ascii() {
                return false;
            }
            let needs_shaping = matches!(ch as u32,
                0x300..=0x36f | 0x590..=0xeff | 0x1d400..=0x1d7ff |
                0xfe00..=0xfe0f | 0xff01..=0xff5e | 0x1f000..=0x1faff);
            needs_shaping || self.art.fonts[f].glyph_id(ch).0 == 0
        })
    }
    fn measure(&self, s: &str, f: usize, size: f32) -> f32 {
        if self.needs_fallback(s, f) {
            if let Some(run) = self.art.runs.get(s, f, size, 768.) {
                return run.advance;
            }
        }
        let font = &self.art.fonts[f];
        let scaled =
            font.as_scaled(size * font.height_unscaled() / font.units_per_em().unwrap_or(2048.));
        s.chars()
            .take(240)
            .map(|ch| scaled.h_advance(font.glyph_id(ch)))
            .sum()
    }
    fn small_icon(&mut self, i: usize, x: f32, y: f32, size: f32) {
        if let Some(pic) = &self.art.icons[i] {
            self.p.draw_pixmap(
                0,
                0,
                pic.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..Default::default()
                },
                Transform::from_row(size / 32., 0., 0., size / 32., self.x + x, self.y + y),
                None,
            )
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, width: f32, h: f32, r: f32, c: u32) {
        if width <= 0. || h <= 0. {
            return;
        }
        let x = x + self.x;
        let y = y + self.y;
        let r = r.min(width / 2.).min(h / 2.);
        let k = r * 0.552285;
        let a = x + width;
        let b = y + h;
        let mut path = PathBuilder::new();
        path.move_to(x + r, y);
        path.line_to(a - r, y);
        path.cubic_to(a - r + k, y, a, y + r - k, a, y + r);
        path.line_to(a, b - r);
        path.cubic_to(a, b - r + k, a - r + k, b, a - r, b);
        path.line_to(x + r, b);
        path.cubic_to(x + r - k, b, x, b - r + k, x, b - r);
        path.line_to(x, y + r);
        path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        path.close();
        self.p.fill_path(
            &path.finish().unwrap(),
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, max: f32, t: &str, font: usize, size: f32, c: u32) {
        let mut x = (x + self.x).round();
        let right = x + max;
        let base = (y + self.y).round() as i32;
        if self.art.cache.len() > 3200 {
            self.art.cache.clear()
        }
        if self.needs_fallback(t, font) {
            if let Some(run) = self.art.runs.get(t, font, size, max) {
                paint_mask(
                    &mut self.p,
                    x as i32,
                    base - run.ascent,
                    run.width,
                    &run.mask,
                    c,
                );
                return;
            }
        }
        let needs_ellipsis = self.measure(t, font, size) > max;
        let mut chars = t.chars().take(240).peekable();
        while let Some(mut ch) = chars.next() {
            let f = &self.art.fonts[font];
            let trunc =
                needs_ellipsis && chars.peek().is_some() && x + size * 0.52 + size * 0.65 > right;
            if trunc {
                ch = '…'
            }
            let (m, v) = self
                .art
                .cache
                .entry((font, ch, size.to_bits()))
                .or_insert_with(|| rasterize(f, ch, size));
            paint_mask(
                &mut self.p,
                x.round() as i32 + m.xmin,
                base - m.ymin - m.height as i32,
                m.width,
                v,
                c,
            );
            x += m.advance_width;
            if trunc || x >= right {
                break;
            }
        }
    }
}
fn paint_mask(p: &mut Pixmap, x: i32, y: i32, width: usize, mask: &[u8], color: u32) {
    let [alpha, r, g, b] = color.to_be_bytes();
    let wide = p.width() as i32;
    let high = p.height() as i32;
    let data = p.data_mut();
    for (i, &coverage) in mask.iter().enumerate() {
        if coverage == 0 {
            continue;
        }
        let px = x + (i % width) as i32;
        let py = y + (i / width) as i32;
        if px < 0 || py < 0 || px >= wide || py >= high {
            continue;
        }
        let offset = ((py * wide + px) * 4) as usize;
        let a = coverage as u32 * alpha as u32 / 255;
        for (dst, src) in data[offset..offset + 4].iter_mut().zip([r, g, b, 255]) {
            *dst = ((src as u32 * a + *dst as u32 * (255 - a) + 127) / 255) as u8
        }
    }
}
pub const WHITE: u32 = 0xf2ffffff;
pub const DIM: u32 = 0x99ffffff;
pub fn clock(n: f64) -> String {
    let t = n.max(0.) as u64;
    format!("{}:{:02}", t / 60, t % 60)
}
fn device_icon(c: &mut Canvas, kind: os::DeviceKind, x: f32, y: f32, color: u32) {
    use os::DeviceKind::*;
    let mut path = PathBuilder::new();
    match kind {
        Headphones => {
            path.move_to(1., 10.);
            path.line_to(1., 7.);
            path.cubic_to(1., -1., 13., -1., 13., 7.);
            path.line_to(13., 10.);
            c.rect(x + 0.3, y + 8., 3.8, 5.5, 1.3, color);
            c.rect(x + 9.9, y + 8., 3.8, 5.5, 1.3, color);
        }
        Mouse => {
            path.move_to(2., 6.);
            path.cubic_to(2., -1., 12., -1., 12., 6.);
            path.line_to(12., 9.);
            path.cubic_to(12., 15.5, 2., 15.5, 2., 9.);
            path.close();
            path.move_to(7., 4.);
            path.line_to(7., 6.);
        }
        Keyboard => {
            path.push_rect(Rect::from_xywh(0., 3., 15., 9.).unwrap());
            for i in 0..4 {
                c.rect(x + 2. + 3.2 * i as f32, y + 5., 1.5, 1.5, 0.3, color);
            }
            c.rect(x + 4., y + 8.5, 7., 1.2, 0.6, color);
        }
        Other => return,
    }
    let stroke = Stroke {
        width: 1.35,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    c.p.stroke_path(
        &path.finish().unwrap(),
        &paint(color),
        &stroke,
        Transform::from_translate(c.x + x, c.y + y),
        None,
    );
}
fn switch(c: &mut Canvas, x: f32, y: f32, width: f32, on: bool) {
    let h = width * 0.55;
    c.rect(
        x,
        y,
        width,
        h,
        h / 2.,
        if on { 0xff5865f2 } else { 0xff45474e },
    );
    let left = x + if on { width - h } else { 0. };
    c.rect(
        left + 2.5,
        y + 2.5,
        h - 5.,
        h - 5.,
        h / 2.,
        if on { 0xffffffff } else { 0xffd0d1d6 },
    );
}
pub fn render(a: &mut App) -> Pixmap {
    let target_time = a.seek_time(a.cursor.0);
    let (width, h) = a.dims();
    let w = width as f32;
    let h = h as f32;
    let mut c = Canvas {
        p: Pixmap::new(width + 32, h as u32 + 32).unwrap(),
        art: &mut a.art,
        x: 16.,
        y: 16.,
    };
    if a.settings && a.picker.is_none() {
        settings(&mut c, &a.draft, a.tab, a.record, &a.status);
        if a.tab == 1 {
            let enabled = a.draft["presence"] == true;
            let status = if enabled != (a.cfg["presence"] == true)
                || enabled && a.draft["discordApplicationId"] != a.cfg["discordApplicationId"]
            {
                "Änderung mit Speichern übernehmen"
            } else if !enabled {
                "Aus · Keine Musikfreigabe durch Muusy"
            } else {
                a.state["discordStatus"]
                    .as_str()
                    .unwrap_or("Warte auf Musik")
            };
            c.text(
                25.,
                469.,
                285.,
                status,
                0,
                11.,
                if status == "Bestätigt" {
                    0xff79d9a8
                } else {
                    DIM
                },
            );
        }
        return c.p;
    }
    let cacheable = a.time - a.track_at > 0.42 && !a.settings && h == 74. && !a.morph.active;
    let tag = if cacheable {
        format!(
            "{width}/{}/{}/{}/{}",
            st(&a.state, "title"),
            st(&a.state, "artist"),
            st(&a.state, "cover"),
            if Instant::now() < a.until {
                &a.status
            } else {
                ""
            }
        )
    } else {
        String::new()
    };
    let hit = cacheable && c.art.compact.as_ref().is_some_and(|(key, _)| key == &tag);
    let radius = if a.settings { 22. } else { 37. + 9. * a.open };
    let v = &a.state;
    let playing = v["playing"] == true;
    if hit {
        c.p = c.art.compact.as_ref().unwrap().1.clone()
    } else {
        if !a.settings && !a.morph.active && matches!(width, 328 | 352 | 384 | 396 | 420 | 456) {
            c.stamp(&format!("shell{width}"), w / 2. - 260., -8.);
        } else {
            shell(&mut c.p, radius);
        }
        if let Some(p) = &a.picker {
            c.text(24., 36., 350., "App auswählen", 1, 17., WHITE);
            c.rect(23., 53., 446., 36., 9., 0xff779fc6);
            c.rect(24., 54., 444., 34., 8., 0xff20252b);
            let query = &p.query;
            let (lo, hi) = a.selection;
            let prefix = query.get(..hi).unwrap_or(query);
            let mut start = 0;
            while c.measure(&prefix[start..], 0, 13.) > 386. {
                start += prefix[start..].chars().next().unwrap().len_utf8();
            }
            let left = 36. + c.measure(query.get(start..lo).unwrap_or_default(), 0, 13.);
            let right = 36. + c.measure(&prefix[start..], 0, 13.);
            if right > left {
                c.rect(left, 61., right - left, 20., 2., 0xff375a83);
            }
            if query.is_empty() {
                c.text(40., 76., 380., "App suchen …", 0, 13., DIM);
            } else {
                c.text(36., 76., 392., &query[start..], 0, 13., WHITE);
                c.text(443., 77., 22., "×", 0, 17., DIM);
            }
            if lo == hi {
                c.rect(right, 62., 1.4, 18., 0.6, 0xffa6d4ff);
            }
            let count = p.matches().count();
            let label = if count == 0 {
                String::new()
            } else {
                format!("{}–{} von {}", p.skip + 1, (p.skip + 9).min(count), count)
            };
            c.text(
                466. - c.measure(&label, 0, 11.),
                35.,
                130.,
                &label,
                0,
                11.,
                DIM,
            );
            if count == 0 {
                c.text(
                    34.,
                    139.,
                    420.,
                    if a.catalog.is_some() {
                        "Apps werden geladen …"
                    } else {
                        "Keine passende App gefunden"
                    },
                    1,
                    14.,
                    WHITE,
                );
                if a.catalog.is_none() {
                    c.text(
                        34.,
                        165.,
                        420.,
                        "Suche ändern oder unten eine Datei auswählen.",
                        0,
                        12.,
                        DIM,
                    );
                }
            }
            for (i, app) in p.visible().iter().enumerate() {
                let y = 102. + 40. * i as f32;
                if i == p.row {
                    c.rect(23., y, 446., 39., 9., 0x20ffffff);
                    c.rect(24., y + 10., 3., 19., 1.5, 0xff89caff);
                } else if a.cursor.1 >= y && a.cursor.1 < y + 40. {
                    c.rect(23., y, 446., 39., 9., 0x12ffffff);
                }
                c.text(36., y + 24., 292., st(app, "name"), 0, 13., WHITE);
                let kind = os::app_source(st(app, "path"));
                c.text(
                    456. - c.measure(kind, 0, 11.),
                    y + 24.,
                    120.,
                    kind,
                    0,
                    11.,
                    DIM,
                );
            }
            if count > 0 && Instant::now() >= a.until {
                c.text(
                    24.,
                    474.,
                    430.,
                    "↑ ↓  Auswählen      Enter  Übernehmen      Esc  Zurück",
                    0,
                    10.,
                    DIM,
                );
            }
            if Instant::now() < a.until {
                c.text(24., 474., 430., &a.status, 0, 10., DIM)
            }
            c.rect(23., 482., 155., 34., 9., 0x22ffffff);
            c.text(35., 504., 140., "Datei auswählen …", 1, 13., WHITE);
            c.text(372., 504., 100., "Abbrechen", 1, 13., WHITE);
            return c.p;
        }

        let title = st(v, "title");
        let artist = st(v, "artist");
        let age = a.time - a.track_at;
        let cover_t = (1. - (age / 0.32).clamp(0., 1.)).powi(3);
        let text_t = (1. - ((age - 0.045) / 0.32).clamp(0., 1.)).powi(3);
        let mut row = Canvas {
            p: Pixmap::new(width, 74).unwrap(),
            art: c.art,
            x: 0.,
            y: 0.,
        };
        if row.art.cover.width() == 1 {
            row.stamp("note", 14., 13.)
        } else {
            row.rect(14., 13., 50., 50., 14., 0x24ffffff);
            row.rect(15., 14., 48., 48., 13., 0xff17191c);
            row.p.draw_pixmap(
                0,
                0,
                row.art.cover.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..Default::default()
                },
                Transform::from_row(46. / 48., 0., 0., 46. / 48., 16., 15.),
                None,
            );
        }
        let z = 1. - 0.1 * cover_t;
        c.p.draw_pixmap(
            0,
            0,
            row.p.as_ref(),
            &PixmapPaint {
                opacity: 1. - 0.95 * cover_t,
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            Transform::from_row(
                z,
                0.,
                0.,
                z,
                16. + 39. * (1. - z) + 28. * cover_t * a.direction,
                16. + 38. * (1. - z),
            ),
            None,
        );
        let offset = 77. + 28. * text_t * a.direction;
        c.text(
            offset,
            36.,
            w - 161.,
            if title.is_empty() {
                "YouTube Music"
            } else {
                title
            },
            1,
            14.,
            (((242. * (1. - 0.95 * text_t)) as u32) << 24) | 0xffffff,
        );
        let sub = if Instant::now() < a.until && a.open < 0.5 {
            a.status.as_str()
        } else if artist.is_empty() {
            "Warte auf Wiedergabe"
        } else {
            artist
        };
        c.text(
            offset,
            53.,
            w - 161.,
            sub,
            0,
            11.5,
            (((153. * (1. - 0.95 * text_t)) as u32) << 24) | 0xffffff,
        );
        if cacheable {
            c.art.compact = Some((tag, c.p.clone()))
        }
    }
    let accent = accent(&c.art.cover);
    for i in 0..7 {
        let f = i as f32;
        let len = a.spectrum.bars[i] * 22.;
        c.rect(
            w - 79.3 + 5. * f,
            38. - len / 2.,
            2.3,
            len,
            1.3,
            (accent & 0xffffff) | (([128, 158, 199, 242, 199, 158, 128][i] as u32) << 24),
        );
    }
    let (sn, cs) = (a.open * std::f32::consts::PI).sin_cos();
    c.p.draw_pixmap(
        0,
        0,
        sprite("chev").as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_row(
            -cs,
            -sn,
            sn,
            -cs,
            w - 7. + 7. * (cs - sn),
            54. + 7. * (sn + cs),
        ),
        None,
    );
    if h > 90. && a.morph.fade > 0. {
        let mut back = Pixmap::new(width + 32, 358 + 32).unwrap();
        std::mem::swap(&mut c.p, &mut back);
        let x = (w - 370.) / 2.;
        let m = w / 2.;
        let pos = v["current"].as_f64().unwrap_or(0.)
            + if playing {
                bridge::now()
                    .saturating_sub(v["at"].as_u64().unwrap_or_else(bridge::now))
                    .min(15000) as f64
                    / 1000.
            } else {
                0.
            };
        let end = v["duration"].as_f64().unwrap_or(0.);
        let preview = end > 0.
            && (a.scrub.is_some()
                || ((a.cursor.1 - 79.).abs() <= 10. && (x..=x + 370.).contains(&a.cursor.0)));
        let pos = if a.scrub.is_some() {
            target_time
        } else {
            pos.min(end.max(0.))
        };
        c.rect(x, 77., 370., 4., 2., 0x1affffff);
        c.rect(
            x,
            77.,
            370. * (pos / end.max(1.)).clamp(0., 1.) as f32,
            4.,
            2.,
            accent,
        );
        if preview {
            let px = a.cursor.0.clamp(x, x + 370.);
            let t = clock(target_time);
            let tw = c.measure(&t, 0, 10.);
            let left = (px - tw / 2.).clamp(x + 60., x + 365. - tw);
            if a.scrub.is_none() {
                let current = x + 370. * (pos / end).clamp(0., 1.) as f32;
                c.rect(
                    current.min(px),
                    77.,
                    (px - current).abs(),
                    4.,
                    2.,
                    0x80a8acb2,
                );
            }
            c.rect(px - 5., 74., 10., 10., 5., accent);
            c.rect(left - 5., 56., tw + 10., 16., 5., 0xff242529);
            c.text(left, 68., tw + 2., &t, 0, 10., 0xffffffff);
        }
        c.text(x, 96., 65., &clock(pos), 0, 10., DIM);
        c.text(
            w - x - c.measure(&clock(end), 0, 10.),
            96.,
            55.,
            &clock(end),
            0,
            10.,
            DIM,
        );
        let hover_share = share_hit(a.cursor.0 - m, a.cursor.1);
        if hover_share && Instant::now() >= a.until {
            let hint = if a.cfg["presence"] == true {
                "Musik auf Discord ausblenden"
            } else {
                "Musik auf Discord zeigen"
            };
            c.text(
                m - c.measure(hint, 1, 10.) / 2.,
                96.,
                215.,
                hint,
                1,
                10.,
                0xffb8bfff,
            );
        } else if Instant::now() < a.until || st(v, "title").is_empty() {
            let status = if Instant::now() < a.until {
                a.status.as_str()
            } else {
                "Warte auf YouTube Music"
            };
            let left = m - c.measure(status, 0, 10.).min(237.) / 2.;
            c.rect(
                left - 9.,
                90.,
                5.,
                5.,
                2.5,
                if st(v, "title").is_empty() {
                    0x50ffffff
                } else {
                    0xff68e38a
                },
            );
            c.text(left + 3., 96., 237., status, 0, 10., 0x5cffffff);
        }
        for (i, key) in [
            if v["liked"] == 1 { "liked" } else { "up" },
            "prev",
            if playing { "pause" } else { "play" },
            "next",
            if v["liked"] == -1 { "disliked" } else { "down" },
        ]
        .iter()
        .enumerate()
        {
            let xx = m + [-164., -72., 0., 72., 164.][i];
            let half = if i == 0 || i == 4 { 21. } else { 26. };
            if (a.cursor.0 - xx).abs() < half && (a.cursor.1 - 129.).abs() < half {
                c.rect(
                    xx - half,
                    129. - half,
                    half * 2.,
                    half * 2.,
                    half,
                    0x1affffff,
                )
            }
            let t = a.time - a.like_at;
            if i == 0 && t < 0.9 {
                let (z, rad) = motion::like_pose(t, a.liked);
                let (sn, cs) = rad.sin_cos();
                let px = xx + 16.;
                let py = 145.;
                if a.liked && t < 0.52 {
                    let fade = if t < 0.07 {
                        t / 0.07
                    } else {
                        (0.52 - t) / 0.45
                    };
                    let radius = 13. * (0.6 + 0.9 * (1. - (1. - t / 0.52).powi(3)));
                    let ring = PathBuilder::from_circle(px, py, radius).unwrap();
                    c.p.stroke_path(
                        &ring,
                        &paint(((178. * fade) as u32) << 24 | 0x68e38a),
                        &Stroke {
                            width: 1.3,
                            ..Default::default()
                        },
                        Transform::identity(),
                        None,
                    )
                }
                c.p.draw_pixmap(
                    0,
                    0,
                    sprite(if a.liked { "liked" } else { "up" }).as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    Transform::from_row(
                        z * cs,
                        z * sn,
                        -z * sn,
                        z * cs,
                        px - 21. * z * (cs - sn),
                        py - 21. * z * (sn + cs),
                    ),
                    None,
                )
            } else {
                c.stamp(key, xx - half, 129. - half)
            }
        }
        c.stamp("queue", x, 173.);
        let mut right = x + 370.;
        for item in a.battery.iter().rev() {
            let col = if item.charging {
                0xff68e38a
            } else if item.level <= 20 {
                0xffff8285
            } else {
                0xc7ffffff
            };
            let text = format!("{}%{}", item.level, if item.charging { " +" } else { "" });
            let left = right - c.measure(&text, 0, 10.).ceil() - 43.;
            device_icon(&mut c, item.kind, left, 173., col);
            c.rect(left + 18., 176., 19., 9., 2.5, 0x55ffffff);
            c.rect(
                left + 19.5,
                177.5,
                (16. * item.level as f32 / 100.).max(1.5),
                6.,
                1.,
                col,
            );
            c.rect(left + 38., 179., 1.5, 3., 0.75, col);
            c.text(left + 43., 184., 43., &text, 0, 10., col);
            right = left - 12.;
        }
        if st(&v["queue"][0], "title").is_empty() {
            c.text(
                x + 3.,
                206.,
                320.,
                if v["bridge"] == true {
                    "Queue wird geladen …"
                } else {
                    "Keine Warteschlange verfügbar"
                },
                0,
                11.,
                DIM,
            )
        }
        for i in 0..3 {
            let q = &v["queue"][i];
            if st(q, "title").is_empty() {
                continue;
            }
            let y = 205. + 22. * i as f32;
            if (a.cursor.1 - y + 4.).abs() < 11. {
                c.rect(x, y - 15., 370., 22., 7., 0x15ffffff)
            }
            c.text(x + 5., y, 21., &(i + 1).to_string(), 0, 10., 0x66ffffff);
            c.text(x + 22., y, 218., st(q, "title"), 0, 11., WHITE);
            c.text(
                x + 365. - c.measure(st(q, "artist"), 0, 10.).min(119.),
                y,
                119.,
                st(q, "artist"),
                0,
                10.,
                DIM,
            )
        }
        let sx = m + SHARE_CENTER;
        let enabled = a.cfg["presence"] == true;
        c.rect(
            sx - 32.,
            271.,
            64.,
            48.,
            14.,
            if hover_share { 0x26ffffff } else { 0x10ffffff },
        );
        switch(&mut c, sx - 17., 278., 34., enabled);
        let label = if enabled { "Discord an" } else { "Discord aus" };
        c.text(
            sx - c.measure(label, 1, 9.) / 2.,
            311.,
            60.,
            label,
            1,
            9.,
            if enabled { 0xffbdc4ff } else { DIM },
        );
        for (i, center) in DOCK_CENTERS.iter().enumerate() {
            let xx = m + center;
            let hot = (a.cursor.0 - xx).abs() < 24. && (a.cursor.1 - 295.).abs() < 24.;
            if i == 4 {
                c.stamp("gear", xx - 24., 271.)
            } else {
                c.rect(
                    xx - 24.,
                    271.,
                    48.,
                    48.,
                    14.,
                    if c.art.icons[i].is_some() {
                        0x0fffffff
                    } else {
                        0x08ffffff
                    },
                );
                if a.cfg["apps"][i].is_object() {
                    c.small_icon(i, xx - 9.5, 278., 19.)
                } else {
                    c.text(xx - 7., 295., 26., "+", 1, 21., DIM)
                }
                let label = st(&a.cfg["apps"][i], "name");
                let label = if label.is_empty() { "Setzen" } else { label };
                c.text(
                    xx - c.measure(label, 0, 8.5).min(40.) / 2.,
                    312.,
                    40.,
                    label,
                    0,
                    8.5,
                    if c.art.icons[i].is_some() {
                        DIM
                    } else {
                        0x50ffffff
                    },
                )
            }
            if hot {
                c.rect(xx - 24., 271., 48., 48., 14., 0x18ffffff)
            }
        }
        let z = a.morph.zoom;
        let fade = a.morph.fade;
        let blur = if a.morph.opening {
            10. * (1. - fade)
        } else {
            6. * (1. - fade)
        };
        if (z - 1.).abs() > 0.001 || blur > 0.8 {
            c.p = Panel::new(c.p).sample(z, blur, 112.36);
        }
        // The shell already encodes the rounded outline. Blend only the visible rows.
        let stride = back.width() as usize * 4;
        let opacity = (255. * fade).round() as u32;
        for (dst, src) in back
            .data_mut()
            .chunks_exact_mut(stride)
            .zip(c.p.data().chunks_exact(stride))
            .skip(if preview { 68 } else { 78 })
        {
            for (a, b) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                if b[3] == 0 || a[3] < 100 {
                    continue;
                }
                let inv = 255 - (b[3] as u32 * opacity + 127) / 255;
                for k in 0..4 {
                    a[k] = ((a[k] as u32 * inv + b[k] as u32 * opacity + 127) / 255).min(255) as u8
                }
            }
        }
        c.p = back;
    }
    c.p
}
fn settings(c: &mut Canvas, v: &V, tab: usize, record: Option<usize>, status: &str) {
    // WPF control faces were exported at 96 DPI. Geometry is in DIPs relative to the inner panel.
    c.p.fill(Color::TRANSPARENT);
    let pos = st(v, "position");
    let panel = match tab {
        0 if pos == "Custom" => "custom",
        0 => "tab0",
        1 => "tab1",
        _ => "tab2",
    };
    c.stamp(panel, -14., -14.);
    let paste = |c: &mut Canvas, name: &str, x: i32, y: i32| {
        let pic = sprite(name);
        let stride = c.p.width() as usize * 4;
        for (line, row) in pic
            .data()
            .chunks_exact(pic.width() as usize * 4)
            .enumerate()
        {
            let offset = (16 + y as usize + line) * stride + (16 + x as usize) * 4;
            c.p.data_mut()[offset..offset + row.len()].copy_from_slice(row)
        }
    };
    if tab == 0 {
        if pos != "Custom" {
            if pos.starts_with("Bottom") {
                paste(c, "EdgeBottom", 336, 197)
            } else {
                paste(c, "EdgeTop", 25, 197)
            }
            if pos.ends_with("Left") {
                paste(c, "AlignLeft", 25, 271)
            } else if pos.ends_with("Right") {
                paste(c, "AlignRight", 439, 271)
            } else {
                paste(c, "AlignCenter", 232, 271)
            }
        }
        match st(v, "size") {
            "Compact" => paste(c, "SizeCompact", 25, 344),
            "Large" => paste(c, "SizeLarge", 439, 344),
            _ => paste(c, "SizeStandard", 232, 344),
        }
        match st(v, "taskbarTheme") {
            "muusy" => paste(c, "TaskbarMuusy", 232, 418),
            "clear" => paste(c, "TaskbarClear", 439, 418),
            _ => paste(c, "TaskbarOff", 25, 418),
        }
    } else if tab == 1 {
        let checked = |c: &mut Canvas, x: usize, y: usize, on: bool| {
            let p = sprite(if on { "enabled" } else { "tab1" });
            for j in 0..21 {
                let a = ((16 + y + j) * 704 + 16 + x) * 4;
                let b = ((14 + y + j) * 700 + 14 + x) * 4;
                c.p.data_mut()[a..a + 84].copy_from_slice(&p.data()[b..b + 84])
            }
        };
        for (i, key) in ["youtube", "spotify", "vlc"].iter().enumerate() {
            checked(c, 24, [180, 226, 272][i], v["sources"][key] == true)
        }
        for (i, key) in ["hotkeysEnabled", "autostart", "prismfxEnabled"]
            .iter()
            .enumerate()
        {
            checked(c, 359, 175 + 34 * i, v[key] == true)
        }
        c.text(
            36.,
            360.,
            260.,
            st(v, "discordApplicationId"),
            0,
            12.,
            if record == Some(8) { 0xff7dd9ff } else { WHITE },
        );
        c.rect(24., 395., 288., 58., 12., 0x0effffff);
        c.text(36., 418., 218., "Musik auf Discord zeigen", 1, 14., WHITE);
        c.text(
            36.,
            437.,
            218.,
            "Titel, Künstler und Hörfortschritt",
            0,
            11.,
            DIM,
        );
        switch(c, 258., 413., 40., v["presence"] == true);
        for (i, (_, value)) in rows(v, 1, record).iter().skip(4).enumerate() {
            c.text(
                556. - c.measure(value, 1, 11.).min(162.) / 2.,
                320. + 34. * i as f32,
                166.,
                value,
                1,
                11.,
                WHITE,
            )
        }
    } else {
        for i in 0..4 {
            let app = &v["apps"][i];
            let y = 196. + 76. * i as f32;
            if !app.is_object() {
                c.rect(28., y - 6., 616., 64., 8., 0xff191919);
                c.text(41., y + 33., 30., "+", 1, 22., 0xff89caff);
                c.text(84., y + 21., 304., "App hinzufügen", 1, 14., WHITE);
                c.text(
                    84.,
                    y + 45.,
                    310.,
                    "Zum Auswählen hier klicken",
                    0,
                    11.,
                    DIM,
                );
                continue;
            }
            if i > 0 {
                c.text(434., y + 48., 106., "↑  Nach oben", 0, 11., DIM)
            }
            if i < 3 {
                c.text(551., y + 48., 90., "↓  Nach unten", 0, 11., DIM)
            }
            c.small_icon(i, 35., y + 11., 28.);
            c.text(
                84.,
                y + 21.,
                304.,
                st(app, "name"),
                0,
                14.,
                if record == Some(4 + i) {
                    0xff7dd9ff
                } else {
                    WHITE
                },
            );
            c.text(
                84.,
                y + 45.,
                555.,
                os::app_source(st(app, "path")),
                0,
                11.,
                DIM,
            )
        }
    }
    if !status.is_empty() {
        c.text(25., 511., 595., status, 0, 10., 0xfff27a7a)
    }
    c.text(25., 559., 96., "Beenden", 0, 11., DIM);
}
fn rows(v: &V, tab: usize, record: Option<usize>) -> Vec<(String, String)> {
    let flag = |x: &V| if x == true { "Ein" } else { "Aus" }.to_owned();
    let mut list = vec![];
    if tab == 0 {
        for (k, l) in [
            ("size", "Größe"),
            ("position", "Position"),
            ("autostart", "Autostart"),
            ("prismfxEnabled", "PrismFX"),
            ("taskbarTheme", "Taskleiste"),
            ("presence", "Discord Rich Presence"),
        ] {
            list.push((
                l.into(),
                if v[k].is_boolean() {
                    flag(&v[k])
                } else {
                    st(v, k).into()
                },
            ))
        }
    } else if tab == 1 {
        for (k, l) in [
            ("youtube", "YouTube Music"),
            ("spotify", "Spotify"),
            ("vlc", "VLC"),
        ] {
            list.push((l.into(), flag(&v["sources"][k])))
        }
        list.push(("Tastenkürzel".into(), flag(&v["hotkeysEnabled"])));
        for (i, l) in ["Play / Pause", "Zurück", "Weiter", "Island ein-/ausblenden"]
            .iter()
            .enumerate()
        {
            let h = &v["hotkeys"][KEYS[i]];
            let mods = h["modifiers"].as_u64().unwrap_or(0);
            let key = h["key"].as_u64().unwrap_or(0);
            let mut s = String::new();
            for (n, l) in [
                (2, "Strg + "),
                (1, "Alt + "),
                (4, "Shift + "),
                (8, "Win + "),
            ] {
                if mods & n != 0 {
                    s.push_str(l)
                }
            }
            s.push_str(&match key {
                32 => "Leertaste".into(),
                37 => "←".into(),
                39 => "→".into(),
                48..=90 => (key as u8 as char).to_string(),
                _ => format!("VK {key}"),
            });
            list.push((
                l.to_string(),
                if record == Some(i) {
                    "Tasten drücken …".into()
                } else {
                    s
                },
            ))
        }
    } else {
        for i in 0..4 {
            list.push((format!("App {}", i + 1), st(&v["apps"][i], "name").into()))
        }
    }
    list
}

pub fn accent(p: &Pixmap) -> u32 {
    let mut sum = [0f32; 3];
    let mut weight = 0.;
    for rgba in p.data().chunks_exact(4).step_by(2) {
        let max = *rgba[..3].iter().max().unwrap();
        let min = *rgba[..3].iter().min().unwrap();
        if rgba[3] < 128 || max < 40 || min > 225 {
            continue;
        }
        let w = ((max - min) as f32 / 255.).powi(2) + 0.01;
        for i in 0..3 {
            sum[i] += w * rgba[i] as f32
        }
        weight += w
    }
    if weight == 0. {
        return WHITE;
    }
    let [r, g, b] = sum.map(|x| x / weight);
    let peak = r.max(g).max(b);
    if peak - r.min(g).min(b) < 28. {
        return WHITE;
    }
    let lift = |v: f32| (235. * v / peak * 0.82 + 255. * 0.18).round() as u8;
    u32::from_be_bytes([255, lift(r), lift(g), lift(b)])
}
#[test]
fn neutral_cover() {
    let mut p = Pixmap::new(4, 4).unwrap();
    p.fill(Color::WHITE);
    assert_eq!(accent(&p), WHITE);
    p.fill(Color::from_rgba8(180, 35, 42, 255));
    assert_ne!(accent(&p), WHITE)
}
#[test]
fn times() {
    assert_eq!(clock(-1.), "0:00");
    assert_eq!(clock(187.), "3:07")
}

pub fn soften(p: &mut Pixmap, r: f32) {
    if r <= 0.3 {
        return;
    }
    let (w, h) = (p.width(), p.height());
    let buf = image::RgbaImage::from_raw(w, h, p.data().to_vec()).unwrap();
    let blurred = image::imageops::fast_blur(&buf, (r * 0.30).max(0.5));
    // Keep fine text stable while the WPF radius settles below two pixels.
    let mix = ((r - 0.3) / 2.8).clamp(0., 1.);
    let weight = (mix * mix * 256.) as u32;
    for (v, b) in p.data_mut().iter_mut().zip(blurred.as_raw()) {
        *v = (((*v as u32) * (256 - weight) + *b as u32 * weight + 128) >> 8) as u8;
    }
}
pub fn zoomed(p: &Pixmap, z: f32, blur: f32) -> Pixmap {
    let mut out = Pixmap::new(p.width(), p.height()).unwrap();
    let transform = Transform::from_row(
        z,
        0.,
        0.,
        z,
        p.width() as f32 * (1. - z) / 2.,
        p.height() as f32 * (1. - z) / 2.,
    );
    out.draw_pixmap(
        0,
        0,
        p.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        },
        transform,
        None,
    );
    if blur > 0.3 {
        soften(&mut out, blur)
    }
    out
}

// A fixed panel is painted once. The small mip levels keep the entrance soft
// without running a full-window convolution for every frame.
pub struct Panel(Vec<Pixmap>);
impl Panel {
    pub fn new(p: Pixmap) -> Self {
        let mut levels = vec![p];
        for _ in 0..4 {
            let p = levels.last().unwrap();
            let (w, h) = (p.width() as usize, p.height() as usize);
            let mut small = Pixmap::new((w / 2) as u32, (h / 2) as u32).unwrap();
            let src = p.data();
            for (y, line) in small.data_mut().chunks_exact_mut(w / 2 * 4).enumerate() {
                let a = &src[y * 8 * w..];
                let b = &a[4 * w..];
                for (x, dst) in line.chunks_exact_mut(4).enumerate() {
                    let i = x * 8;
                    for k in 0..4 {
                        dst[k] = ((a[i + k] as u16
                            + a[i + k + 4] as u16
                            + b[i + k] as u16
                            + b[i + k + 4] as u16
                            + 2)
                            / 4) as u8
                    }
                }
            }
            levels.push(small);
        }
        Self(levels)
    }
    pub fn frame(&self, z: f32, r: f32) -> Pixmap {
        self.sample(z, r, self.0[0].height() as f32 / 2.)
    }
    fn sample(&self, z: f32, r: f32, anchor: f32) -> Pixmap {
        let p = &self.0[0];
        if (z - 1.).abs() < 0.0007 && r < 0.3 {
            return p.clone();
        }
        let index =
            ((r / z.max(0.16) * 0.66).max(1.).log2().round() as usize).min(self.0.len() - 1);
        let src = &self.0[index];
        let (w, h) = (p.width() as usize, p.height() as usize);
        let mut out = Pixmap::new(w as u32, h as u32).unwrap();
        let sw = src.width() as usize;
        let sh = src.height() as usize;
        let axis = |n: usize, m: usize, center: f32| {
            let scale = m as f32 / (z * n as f32);
            let mut coords = Vec::with_capacity(n);
            for i in 0..n {
                let f = (i as f32 + 0.5 - center) * scale + m as f32 * center / n as f32 - 0.5;
                if f < 0. || f >= (m - 1) as f32 {
                    continue;
                }
                coords.push((i, f as usize, ((f - f.floor()) * 256.) as u64))
            }
            coords
        };
        let xs = axis(w, sw, w as f32 / 2.);
        let input = src.data();
        // Four 16-bit lanes hold premultiplied RGBA. A fixed-point lerp stays below 65536.
        #[inline(always)]
        fn unpack(p: u32) -> u64 {
            let a = p as u64;
            let b = (a | (a << 16)) & 0x0000ffff0000ffff;
            (b | (b << 8)) & 0x00ff00ff00ff00ff
        }
        #[inline(always)]
        fn lerp(a: u64, b: u64, f: u64) -> u64 {
            ((a * (256 - f) + b * f + 0x0080008000800080) >> 8) & 0x00ff00ff00ff00ff
        }
        for (y, j, v) in axis(h, sh, anchor) {
            let row = &mut out.data_mut()[y * w * 4..][..w * 4];
            for &(x, i, u) in &xs {
                // axis excludes the last source row and column, so the four reads fit.
                let a = &input[(j * sw + i) * 4..];
                let read =
                    |n: usize| unpack(u32::from_le_bytes(a[n * 4..n * 4 + 4].try_into().unwrap()));
                let pixel = lerp(
                    lerp(read(0), read(1), u),
                    lerp(read(sw), read(sw + 1), u),
                    v,
                );
                let b = (pixel | (pixel >> 8)) & 0x0000ffff0000ffff;
                let packed = (b | (b >> 16)) as u32;
                row[4 * x..4 * x + 4].copy_from_slice(&packed.to_le_bytes());
            }
        }
        out
    }
}

// Evaluate one rounded outline per row and mirror the corner coverage.
fn shell(dst: &mut Pixmap, r: f32) {
    let w = dst.width() as usize;
    let h = dst.height() as usize;
    let r = r.min((h - 32) as f32 / 2.);
    for (y, line) in dst.data_mut().chunks_exact_mut(w * 4).enumerate() {
        let dy = (r + 15.5 - y.min(h - 1 - y) as f32).max(0.);
        let center = (r + 16.).ceil() as usize;
        let pixel = |x: usize| {
            let dx = (r + 15.5 - x as f32).max(0.);
            let dist = (dx * dx + dy * dy).sqrt() - r;
            let edge = (0.5 - dist).clamp(0., 1.);
            let border = (1. - (dist + 0.5).abs()).max(0.) * 31.;
            let shadow = (1. - dist.max(0.) / 15.).max(0.).powi(2) * 44.;
            [
                (7. * edge + border) as u8,
                (8. * edge + border) as u8,
                (11. * edge + border) as u8,
                (edge * 224. + shadow * (1. - edge)) as u8,
            ]
        };
        let flat = pixel(center);
        for p in line[4 * center..4 * (w - center)].chunks_exact_mut(4) {
            p.copy_from_slice(&flat)
        }
        for x in 0..center {
            let c = pixel(x);
            line[x * 4..x * 4 + 4].copy_from_slice(&c);
            line[(w - x - 1) * 4..(w - x) * 4].copy_from_slice(&c)
        }
    }
}
#[test]
fn scaled_panel_preserves_pixel_channels() {
    let mut p = Pixmap::new(192, 144).unwrap();
    p.fill(Color::from_rgba8(32, 121, 239, 255));
    let panel = Panel::new(p.clone());
    for z in [0.16, 0.84, 1., 1.02] {
        let result = panel.frame(z, 8.);
        assert_eq!(result.pixel(96, 72), p.pixel(96, 72));
    }
    assert_eq!(panel.frame(1., 0.).data(), p.data());
}
#[test]
fn shell_extremes() {
    for width in [327, 328, 352, 384, 396, 420, 456, 460, 492] {
        for height in [70, 74, 120, 290, 340, 355, 532] {
            let mut img = Pixmap::new(width + 32, height + 32).unwrap();
            shell(&mut img, 39.);
            assert!(img.pixel(width / 2, height / 2).unwrap().alpha() > 200)
        }
    }
}

// Draw directly at the monitor's pixel density, including fractional scaling.
pub fn drop_target(size: u32, enter: f32, focus: f32) -> Pixmap {
    let mut p = Pixmap::new(size, size).unwrap();
    let center = size as f32 * 0.5;
    let unit = size as f32 / 88.;
    let radius = (24. + 5. * focus) * unit * (0.78 + 0.22 * enter);
    let mix = |a: u32, b: u32| {
        let mut c = a.to_be_bytes();
        for (ch, to) in c.iter_mut().zip(b.to_be_bytes()) {
            *ch = (*ch as f32 + (to as f32 - *ch as f32) * focus).round() as u8
        }
        paint(u32::from_be_bytes(c))
    };
    for i in 1..=10 {
        let circle =
            PathBuilder::from_circle(center, center + 2. * unit, radius + i as f32 * unit).unwrap();
        p.fill_path(
            &circle,
            &paint((11 - i) << 24),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    let disk = PathBuilder::from_circle(center, center, radius).unwrap();
    p.fill_path(
        &disk,
        &mix(0xf8121317, 0xffd8394c),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    p.stroke_path(
        &disk,
        &mix(0x35ffffff, 0x68ffffff),
        &Stroke {
            width: unit,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
    let d = unit * (5.6 + 0.85 * focus);
    let mut mark = PathBuilder::new();
    for sign in [-1., 1.] {
        mark.move_to(center - d, center - sign * d);
        mark.line_to(center + d, center + sign * d)
    }
    p.stroke_path(
        &mark.finish().unwrap(),
        &mix(0xeadedfe4, 0xffffffff),
        &Stroke {
            width: unit * (1.9 + 0.35 * focus),
            line_cap: LineCap::Round,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
    p
}
