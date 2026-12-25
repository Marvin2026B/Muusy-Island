use super::*;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use windows_sys::Win32::Globalization::{NormalizationKC, NormalizeString};

/// Simplify only decorative mathematical letters and numbers. Never alter media metadata.
pub fn readable(ch: char) -> char {
    if !matches!(ch as u32, 0x1d400..=0x1d7ff | 0xff01..=0xff5e) {
        return ch;
    }
    let mut input = [0u16; 2];
    let input = ch.encode_utf16(&mut input);
    let mut out = [0u16; 4];
    let n = unsafe {
        NormalizeString(
            NormalizationKC,
            input.as_ptr(),
            input.len() as i32,
            out.as_mut_ptr(),
            4,
        )
    };
    if n == 1 {
        char::from_u32(out[0] as u32).unwrap_or(ch)
    } else {
        ch
    }
}

pub struct Run {
    text: String,
    size: i32,
    weight: i32,
    limit: i32,
    pub advance: f32,
    pub width: usize,
    pub ascent: i32,
    pub mask: Vec<u8>,
}

#[derive(Default)]
pub struct Runs(RefCell<VecDeque<Rc<Run>>>);

impl Runs {
    // Complex scripts need shaping across letters, so cache whole lines, not single glyphs.
    pub fn get(&self, text: &str, font: usize, size: f32, max: f32) -> Option<Rc<Run>> {
        let size = (size * 2.).round() as i32;
        let bold = text
            .chars()
            .take(240)
            .any(|ch| matches!(ch as u32,0x1d400..=0x1d433|0x1d5d4..=0x1d607|0x1d7ce..=0x1d7d7));
        let weight = if font == 0 && !bold { 400 } else { 600 };
        let limit = (max.ceil() as i32).clamp(1, 768);
        let text = &text[..text.char_indices().nth(240).map_or(text.len(), |(i, _)| i)];
        let mut cache = self.0.borrow_mut();
        if let Some(run) = cache
            .iter()
            .find(|r| r.text == text && r.size == size && r.weight == weight && r.limit == limit)
        {
            return Some(run.clone());
        }
        let run = Rc::new(unsafe { render(text, size, weight, limit) }?);
        if cache.len() >= 48 {
            cache.pop_front();
        }
        cache.push_back(run.clone());
        Some(run)
    }
}

unsafe fn render(text: &str, size: i32, weight: i32, limit: i32) -> Option<Run> {
    let line: Vec<u16> = text
        .chars()
        .map(readable)
        .collect::<String>()
        .encode_utf16()
        .collect();
    let width = 2 * limit;
    let height = 2 * size;
    let (dc, bmp, old, bits) = os::surface(width, height);
    if bits.is_null() || dc.is_null() || old.is_null() {
        os::free(dc, bmp, old);
        return None;
    }
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        ANTIALIASED_QUALITY as u32,
        0,
        w("Segoe UI").as_ptr(),
    );
    if font.is_null() {
        os::free(dc, bmp, old);
        return None;
    }
    let previous = SelectObject(dc, font);
    let mut tm: TEXTMETRICW = zeroed();
    GetTextMetricsW(dc, &mut tm);
    SetBkColor(dc, 0);
    SetTextColor(dc, 0xffffff);
    let flags = DT_SINGLELINE | DT_NOPREFIX;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    DrawTextW(
        dc,
        line.as_ptr(),
        line.len() as i32,
        &mut rect,
        flags | DT_CALCRECT,
    );
    let advance = rect.right as f32 / 2.;
    rect.right = width;
    rect.bottom = height;
    let stride = width as usize * 4;
    std::ptr::write_bytes(bits, 0, stride * height as usize);
    let ok = DrawTextW(
        dc,
        line.as_ptr(),
        line.len() as i32,
        &mut rect,
        flags | DT_END_ELLIPSIS,
    );
    GdiFlush();
    let pixels = std::slice::from_raw_parts(bits, stride * height as usize);
    let mut mask = Vec::with_capacity((width * height / 4) as usize);
    for y in (0..height as usize).step_by(2) {
        for x in (0..stride).step_by(8) {
            let i = y * stride + x;
            let sum = pixels[i] as u16
                + pixels[i + 4] as u16
                + pixels[i + stride] as u16
                + pixels[i + stride + 4] as u16;
            mask.push((sum / 4) as u8);
        }
    }
    SelectObject(dc, previous);
    DeleteObject(font);
    os::free(dc, bmp, old);
    (ok != 0).then(|| Run {
        text: text.into(),
        size,
        weight,
        limit,
        advance,
        width: limit as usize,
        ascent: (tm.tmAscent + 1) / 2,
        mask,
    })
}

#[test]
fn decorative_titles() {
    assert_eq!(
        "𝐭𝐫𝐞𝐢𝐭 - 𝐋'𝐚𝐦𝐨𝐮𝐫 𝟚"
            .chars()
            .map(readable)
            .collect::<String>(),
        "treit - L'amour 2"
    );
    assert_eq!(
        "東京 · عربي · Grüße"
            .chars()
            .map(readable)
            .collect::<String>(),
        "東京 · عربي · Grüße"
    );
}

#[test]
fn title_uses_readable_glyphs_and_reuses_mask() {
    let runs = Runs::default();
    let title = "𝐭𝐫𝐞𝐢𝐭 - 𝐋'𝐚𝐦𝐨𝐮𝐫";
    let first = runs.get(title, 0, 11., 218.).unwrap();
    let normal = runs.get("treit - L'amour", 1, 11., 218.).unwrap();
    assert!(first.mask.iter().any(|a| *a > 0));
    assert_eq!(first.mask, normal.mask);
    assert_eq!(first.advance, normal.advance);
    assert!(Rc::ptr_eq(&first, &runs.get(title, 0, 11., 218.).unwrap()));
}
