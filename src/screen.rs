//! The 240 x 240 screen: RGB565, big-endian as the panel sends it (fm1core.h `lcd`). Drawing primitives and the
//! page view: a header with the page's name, four rows for K1..K4 (name, value, a bar or the choices), a footer with
//! the octave and a level meter.

use crate::abi::{LCD_H, LCD_W};
use crate::font::{CELL_W, glyph, width};
use crate::params::{Kind, PAGES, PARAMS};
use crate::store::SLOTS;
use crate::ui::{Msg, NPAGES, PATCH_PAGE, Ui, VOICES_PAGE};

pub const BG: u16 = 0x18E3;
pub const AMBER: u16 = 0xFD20;
pub const INK: u16 = 0x0000;
pub const WHITE: u16 = 0xFFFF;
pub const GREY: u16 = 0xA534;
pub const TRACK: u16 = 0x39E7;

const ROW_Y: usize = 46;
const ROW_H: usize = 43;
const METER: (usize, usize, usize, usize) = (132, 222, 232, 234);

#[inline]
fn be(rgb: u16) -> u16 {
    rgb.swap_bytes()
}

pub fn fill(lcd: &mut [u16], x0: usize, y0: usize, x1: usize, y1: usize, rgb: u16) {
    let c = be(rgb);
    let (x0, x1) = (x0.min(LCD_W), x1.min(LCD_W));
    for y in y0.min(LCD_H)..y1.min(LCD_H) {
        lcd[y * LCD_W + x0..y * LCD_W + x1].fill(c);
    }
}

/// `text` with its top-left at (x, y), `scale` pixels a font pixel; clipped to the screen.
pub fn text(lcd: &mut [u16], x: usize, y: usize, scale: usize, s: &[u8], rgb: u16) {
    let c = be(rgb);
    for (i, &ch) in s.iter().enumerate() {
        let g = glyph(ch);
        for (r, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                let px = x + (i * CELL_W + col) * scale;
                let py = y + r * scale;
                for dy in 0..scale {
                    let yy = py + dy;
                    if yy >= LCD_H {
                        break;
                    }
                    for dx in 0..scale {
                        let xx = px + dx;
                        if xx < LCD_W {
                            lcd[yy * LCD_W + xx] = c;
                        }
                    }
                }
            }
        }
    }
}

/// The whole page: what a page change, a turned knob, a load or a save redraws.
pub fn page(lcd: &mut [u16], ui: &Ui, octave: i32) {
    let page = ui.page;
    let name = match page {
        PATCH_PAGE => "PATCHES",
        VOICES_PAGE => "SETUP",
        _ => PAGES[page].name,
    };
    fill(lcd, 0, 0, LCD_W, LCD_H, BG);
    fill(lcd, 0, 0, LCD_W, 36, AMBER);
    text(lcd, 8, 8, 3, name.as_bytes(), INK);
    // (the page's number, out of NPAGES: two digits beside a title of up to ten letters)
    let num = two(page + 1);
    let _ = NPAGES;
    text(lcd, LCD_W - 8 - width(&num, 2), 12, 2, &num, INK);
    if page == PATCH_PAGE {
        slots(lcd, ui);
    } else {
        params(lcd, ui, page);
    }
    fill(lcd, 0, 216, LCD_W, 217, TRACK);
    if page == PATCH_PAGE {
        status(lcd, ui.msg);
        return;
    }
    if ui.store.meter {
        cpu(lcd, ui.cpu);
    } else {
        let oct = [b'O', b'C', b'T', b' ', if octave < 0 { b'-' } else { b'+' }, b'0' + octave.unsigned_abs() as u8];
        text(lcd, 8, 222, 2, &oct, GREY);
    }
    let k = two(ui.store.current + 1);
    let slot = [k[0], k[1], if ui.store.edited() { b'*' } else { b' ' }];
    text(lcd, 88, 222, 2, &slot, if ui.store.edited() { AMBER } else { GREY });
    fill(lcd, METER.0, METER.1, METER.2, METER.3, TRACK);
}

fn two(n: usize) -> [u8; 2] {
    [b'0' + (n / 10 % 10) as u8, b'0' + (n % 10) as u8]
}

/// A settings row on the VOICES page: its name, value and choices.
const DIGITS: [u8; 10] = *b"0123456789";

fn setting(lcd: &mut [u16], k: usize, name: &[u8], value: &[u8], choice: usize, count: usize) {
    let y = ROW_Y + k * ROW_H;
    let kn = [b'K', b'1' + k as u8];
    text(lcd, 8, y + 3, 1, &kn, GREY);
    text(lcd, 24, y, 2, name, GREY);
    text(lcd, LCD_W - 8 - width(value, 2), y, 2, value, WHITE);
    let (x0, x1, by) = (24, LCD_W - 8, y + 21);
    let seg = (x1 - x0 + 3) / count;
    for c in 0..count {
        let sx = x0 + c * seg;
        fill(lcd, sx, by, sx + seg - 3, by + 6, if c == choice { AMBER } else { TRACK });
    }
}

fn params(lcd: &mut [u16], ui: &Ui, page: usize) {
    if page == VOICES_PAGE {
        let v = ui.store.voices.clamp(1, 10);
        let digits: &[u8] = if v == 10 { b"10" } else { core::slice::from_ref(&DIGITS[usize::from(v)]) };
        setting(lcd, 0, b"MAX VOICES", digits, usize::from(v - 1), 10);
        let q = ui.store.quality.index();
        setting(lcd, 1, b"QUALITY", crate::engine::Quality::NAMES[q].as_bytes(), q, 3);
        let on = ui.store.meter;
        setting(lcd, 2, b"CPU METER", if on { b"ON" } else { b"OFF" }, usize::from(on), 2);
        return;
    }
    let pg = &PAGES[page];
    for k in 0..pg.count {
        let i = pg.first + k;
        let p = &PARAMS[i];
        let v = ui.patch().v[i];
        let y = ROW_Y + k * ROW_H;
        let kn = [b'K', b'1' + k as u8];
        text(lcd, 8, y + 3, 1, &kn, GREY);
        text(lcd, 24, y, 2, p.name.as_bytes(), GREY);
        let mut b = [0u8; 12];
        let len = p.text(v, &mut b);
        text(lcd, LCD_W - 8 - width(&b[..len], 2), y, 2, &b[..len], WHITE);
        let (x0, x1, by) = (24, LCD_W - 8, y + 21);
        match p.kind {
            Kind::Dial { lo, .. } if lo < 0.0 => {
                // (a bipolar knob: its bar from the centre)
                let mid = (x0 + x1) / 2;
                let at = x0 + ((x1 - x0) as f32 * p.frac(v)) as usize;
                fill(lcd, x0, by, x1, by + 6, TRACK);
                fill(lcd, mid.min(at), by, mid.max(at).max(mid.min(at) + 1), by + 6, AMBER);
                fill(lcd, mid, by - 2, mid + 1, by + 8, GREY);
            }
            Kind::Fade | Kind::Freq(_) => {
                let mid = (x0 + x1) / 2;
                let at = x0 + ((x1 - x0) as f32 * p.frac(v)) as usize;
                fill(lcd, x0, by, x1, by + 6, TRACK);
                fill(lcd, mid.min(at), by, mid.max(at).max(mid.min(at) + 1), by + 6, AMBER);
                fill(lcd, mid, by - 2, mid + 1, by + 8, GREY);
            }
            Kind::Dial { .. } | Kind::Rate => {
                let w = ((x1 - x0) as f32 * p.frac(v)) as usize;
                fill(lcd, x0, by, x1, by + 6, TRACK);
                fill(lcd, x0, by, x0 + w, by + 6, AMBER);
            }
            Kind::List(names) => {
                let count = names.len();
                let seg = (x1 - x0 + 3) / count;
                for c in 0..count {
                    let sx = x0 + c * seg;
                    let col = if c == usize::from(v) { AMBER } else { TRACK };
                    fill(lcd, sx, by, sx + seg - 3, by + 6, col);
                }
            }
        }
    }
}

/// The 16 slots as a list, eight at a time around K1's: number and name, the one loaded in amber, K1's marked.
fn slots(lcd: &mut [u16], ui: &Ui) {
    const ROWS: usize = 8;
    let top = ui.cursor.saturating_sub(3).min(SLOTS - ROWS);
    for r in 0..ROWS {
        let k = top + r;
        let y = 42 + r * 21;
        let loaded = k == ui.store.current;
        if loaded {
            fill(lcd, 14, y, LCD_W - 6, y + 20, AMBER);
        }
        let ink = if loaded { INK } else if k == ui.cursor { WHITE } else { GREY };
        if k == ui.cursor {
            text(lcd, 2, y + 3, 2, b">", if loaded { AMBER } else { WHITE });
        }
        let n = two(k + 1);
        text(lcd, 18, y + 3, 2, &n, ink);
        match &ui.store.slots[k] {
            Some(p) => text(lcd, 54, y + 3, 2, p.name(), ink),
            None => text(lcd, 54, y + 3, 2, b"-", TRACK),
        }
        if loaded && ui.store.edited() {
            text(lcd, LCD_W - 18, y + 3, 2, b"*", INK);
        }
    }
    if top > 0 {
        fill(lcd, LCD_W - 4, 42, LCD_W - 2, 52, GREY);
    }
    if top + ROWS < SLOTS {
        fill(lcd, LCD_W - 4, 200, LCD_W - 2, 210, GREY);
    }
}

/// The PATCHES page's line: what PRESETS and SAVE do, or what they just did.
fn status(lcd: &mut [u16], msg: Msg) {
    let mut b = [0u8; 20];
    let mut n = 0;
    let mut put = |s: &[u8]| {
        for &c in s {
            if n < b.len() {
                b[n] = c;
                n += 1;
            }
        }
    };
    let col = match msg {
        Msg::Armed(k) => {
            put(b"SAVE TO ");
            put(&two(k + 1));
            put(b"? SAVE");
            AMBER
        }
        Msg::Saved(k) => {
            put(b"SAVED TO ");
            put(&two(k + 1));
            WHITE
        }
        Msg::Loaded(k) => {
            put(b"LOADED ");
            put(&two(k + 1));
            WHITE
        }
        Msg::Factory => {
            put(b"FACTORY BANK BACK");
            WHITE
        }
        Msg::FactoryArmed => {
            put(b"FACTORY BANK? HOME");
            AMBER
        }
        Msg::NoneStored => {
            put(b"NOTHING STORED");
            GREY
        }
        Msg::None => {
            put(b"PRESETS LOADS");
            GREY
        }
    };
    text(lcd, 8, 222, 2, &b[..n], col);
}

/// The CPU meter (the footer's left, in place of the octave): the audio's average and peak share of its time over
/// the last quarter second, %, as `C45 P61` (`!!` from 100); red from 90.
pub fn cpu(lcd: &mut [u16], (avg, peak): (u32, u32)) {
    fill(lcd, 0, 218, 86, LCD_H, BG);
    let num = |x: u32| if x >= 100 { [b'!', b'!'] } else { [b'0' + (x / 10) as u8, b'0' + (x % 10) as u8] };
    let col = |x: u32| if x >= 90 { 0xF800 } else { WHITE };
    let (a, p) = (num(avg), num(peak));
    text(lcd, 2, 222, 2, &[b'C', a[0], a[1]], col(avg));
    text(lcd, 44, 222, 2, &[b'P', p[0], p[1]], col(peak));
}

/// The meter at `level` (0..1 of full scale); `was` is the width drawn last. Returns the new width.
pub fn meter(lcd: &mut [u16], level: f32, was: usize) -> usize {
    let span = METER.2 - METER.0;
    let w = ((level.clamp(0.0, 1.0) * span as f32) as usize).min(span);
    let col = if level >= 0.98 { 0xF800 } else { AMBER };
    if w > was || level >= 0.98 {
        fill(lcd, METER.0 + was.min(w), METER.1, METER.0 + w, METER.3, col);
    }
    if w < was {
        fill(lcd, METER.0 + w, METER.1, METER.0 + was, METER.3, TRACK);
    }
    w
}
