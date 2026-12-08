//! The .rfm1 exports (RemoteFM1 docs/RFM1-FORMAT.md section 2), each with the meaning of the fm1core ABI 6 entry
//! point of the same name. The host calls them from one thread, one at a time, in the device clock's order:
//! `tick(ms)`, then `frame()` every 15 ms or `idle()`, then `audio()` for each 128-frame block due at 44.1 kHz.

use crate::abi::{self, Core, Panel};
use crate::alloc::Bump;
use crate::engine::Engine;
use crate::screen;
use crate::store::{FLASH, Store};
use crate::ui::{LABELS, PATCH_PAGE, Ui};
use core::cell::UnsafeCell;
use core::ptr::{addr_of_mut, read_volatile, write_volatile};

#[global_allocator]
static HEAP: Bump = Bump::new();

// The host's monotonic clock (RFM1-FORMAT.md 3: allowed; the sound and the screen must not depend on it, so only the
// CPU meter, a setting off by default, reads it).
#[link(wasm_import_module = "wasi_snapshot_preview1")]
unsafe extern "C" {
    fn clock_time_get(id: i32, precision: i64, time: *mut u64) -> i32;
}

fn now_ns() -> u64 {
    let mut t = 0u64;
    // SAFETY: the host writes 8 bytes at `t` (CLOCK_MONOTONIC, 1).
    unsafe { clock_time_get(1, 1000, &mut t) };
    t
}

/// Single-threaded state (RFM1-FORMAT.md 3: no threads; the host serialises every call).
struct Cell<T>(UnsafeCell<T>);
// SAFETY: see above.
unsafe impl<T> Sync for Cell<T> {}

static mut PANEL: Panel = unsafe { core::mem::zeroed() };
static mut CORE: Core = unsafe { core::mem::zeroed() };

struct State {
    engine: Option<Engine>,
    ui: Option<Ui>,
    meter: usize,
    frames: u64,
    buttons: u32,
    ms: u32,
    octave_shown: i32,
    /// The flash image (the host saves it), whether the host staged one to boot from, and the counter that moves
    /// on every write (flash_dirty).
    flash: [u8; FLASH],
    staged: bool,
    flash_writes: u32,
    /// The CPU meter's window: the time `audio` took, the audio's own time and the worst call, ns / %.
    busy_ns: u64,
    audio_ns: u64,
    worst: u32,
}
static STATE: Cell<State> = Cell(UnsafeCell::new(State {
    engine: None,
    ui: None,
    meter: 0,
    frames: 0,
    buttons: 0,
    ms: 0,
    octave_shown: 0,
    flash: [0xFF; FLASH],
    staged: false,
    flash_writes: 0,
    busy_ns: 0,
    audio_ns: 0,
    worst: 0,
}));

/// Strings for the descriptor, NUL-terminated.
static ID: &[u8] = b"model_dee\0";
static NAME: &[u8] = b"Things you do\0";
static VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
static SOURCE_URL: &[u8] = b"https://github.com/MaccathmhaoilIE/things-you-do\0";
static FAMILY: &[u8] = b"model_dee\0";
static LICENSE: &[u8] = b"GPL-3.0-only\0";
static CREDITS: &[u8] = b"Things you do plays the light voice of the CA-72 by Idle Foundry Ltd\n\
(https://github.com/idlefoundry/ca-72, GPL-3.0-or-later), its ca72 crate with a lighter filter\n\
choice added (vendor/ca72/MODIFIED.md) and its arpeggiator, ENTROPY and stereo placing ported.\n\
Copyright (c) 2026 Idle Foundry Ltd.\n\
\n\
The fm1core ABI layout follows FM1VST (https://github.com/Quixotic7/FM1VST, GPL-3.0-only).\n\
\n\
Moog, Minimoog and Model D are trademarks of Moog Music Inc. Neither this firmware nor the CA-72 is\n\
affiliated with or endorsed by Moog Music.\0";
/// The buttons as Things you do uses them (src/ui.rs): FX the oscillators, SEL the mixer, LFO modulation, EDIT the
/// filter; the rest keep their names (no job yet: HOME .. REC).
static BUTTONS: [&[u8]; abi::NBTN] = [
    b"OSC\0", b"MIX\0", b"ENV\0", b"MOD\0", b"FILT\0", b"GLO\0", b"HOME\0", b"SAVE\0", b"ARP\0", b"SEQ\0",
    b"PLAY\0", b"REC\0", b"OCT-\0", b"OCT+\0",
];

/// The host's scratch (option strings, audio buffers): a small bump area of its own, never given back.
static SCRATCH: Cell<([u8; 1 << 16], usize)> = Cell(UnsafeCell::new(([0; 1 << 16], 0)));

fn state() -> &'static mut State {
    // SAFETY: single-threaded; no export re-enters another.
    unsafe { &mut *STATE.0.get() }
}

fn panel() -> *mut Panel {
    addr_of_mut!(PANEL)
}

fn ptr(p: *const u8) -> u32 {
    p as usize as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_version() -> i32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_get(abi_version: i32) -> i32 {
    if abi_version != abi::ABI as i32 {
        return 0;
    }
    // SAFETY: single-threaded; the descriptor is static and outlives the instance.
    unsafe {
        let c = &mut *addr_of_mut!(CORE);
        c.abi_version = abi::ABI;
        c.id = ptr(ID.as_ptr());
        c.name = ptr(NAME.as_ptr());
        c.version = ptr(VERSION.as_ptr());
        c.source_url = ptr(SOURCE_URL.as_ptr());
        c.family = ptr(FAMILY.as_ptr());
        c.license = ptr(LICENSE.as_ptr());
        c.gated = 0;
        c.flash_size = FLASH as u32;
        for (i, b) in BUTTONS.iter().enumerate() {
            c.button_names[i] = ptr(b.as_ptr());
        }
        c.params = 0;
        c.nparams = 0;
        c.panel = panel() as usize as u32;
        c.keymap = ptr(abi::KEYMAP.as_ptr() as *const u8);
        c.credits = ptr(CREDITS.as_ptr());
        addr_of_mut!(CORE) as usize as i32
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_layout(i: i32) -> i32 {
    abi::LAYOUT.get(i as usize).copied().unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_alloc(n: i32) -> i32 {
    // SAFETY: single-threaded.
    unsafe {
        let s = &mut *SCRATCH.0.get();
        let at = s.1.next_multiple_of(16);
        if n < 0 || at + n as usize > s.0.len() {
            return 0;
        }
        s.1 = at + n as usize;
        s.0.as_mut_ptr().add(at) as usize as i32
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_free(_p: i32) {}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_options(_path: i32, _no_flash: i32, _save: i32, _headless: i32) {}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_boot_options(_fail: i32, _reason: i32, _stage: i32) -> i32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_init(_demo: i32) {
    let s = state();
    // The staged image (a saved state), else a fresh unit; either way the image then holds a valid record.
    let mut store = if s.staged { Store::decode(&s.flash) } else { None }.unwrap_or_default();
    // (Timing builds only: VOICES and QUALITY set when built, MD_TEST_VOICES=n MD_TEST_LITE=1.)
    if let Some(v) = option_env!("MD_TEST_VOICES") {
        store.voices = v.parse().unwrap_or(1);
        store.edit.v[crate::params::id::PLAY] = 1;
        store.edit.v[crate::params::id::VOICES] = 8;
    }
    if option_env!("MD_TEST_E0").is_some() {
        store.edit.v[crate::params::id::ENTROPY] = 0;
    }
    if let Some(q) = option_env!("MD_TEST_LITE") {
        store.quality = crate::engine::Quality::from_index(q.parse().unwrap_or(0));
    }
    store.encode(&mut s.flash);
    let mut e = Engine::new();
    e.set_patch(&store.edit);
    let (n, q) = store.voicing();
    e.set_quality(q);
    e.set_voices(n);
    s.engine = Some(e);
    s.ui = Some(Ui::new(store));
    // SAFETY: single-threaded; the host writes the panel only between calls.
    unsafe {
        let p = &mut *panel();
        p.btn_id = abi::BTN_ID;
        p.enc_id = abi::ENC_ID;
        p.enc_dir = [1; abi::NENC];
        redraw(s, p);
        write_volatile(&mut p.lcd_writes, read_volatile(&p.lcd_writes).wrapping_add(1));
    }
}

/// The panel's input, as of this call: keys, buttons, knobs, MASTER.
fn input() {
    let s = state();
    let (Some(e), Some(u)) = (s.engine.as_mut(), s.ui.as_mut()) else { return };
    // SAFETY: single-threaded; volatile because the host writes these between calls.
    unsafe {
        let p = &mut *panel();
        let keys = read_volatile(&p.keys);
        write_volatile(&mut p.keys_tap, 0);
        let buttons = read_volatile(&p.buttons);
        let tapped = read_volatile(&p.buttons_tap);
        write_volatile(&mut p.buttons_tap, 0);
        let pressed = (buttons & !s.buttons) | tapped;
        s.buttons = buttons;
        for (label, &m) in abi::BTN_ID.iter().enumerate() {
            if pressed >> m & 1 == 0 {
                continue;
            }
            match label {
                abi::btn::OCTDN => e.octave(-1),
                abi::btn::OCTUP => e.octave(1),
                _ => u.button(label),
            }
        }
        // the knobs by role: SELECT, ALGO, PRESETS, K1..K4 (taken: zeroed)
        let mut d = [0i32; abi::NENC];
        for (role, &m) in abi::ENC_ID.iter().enumerate() {
            let m = usize::from(m);
            d[role] = read_volatile(&p.enc[m]) * i32::from(read_volatile(&p.enc_dir[role]).signum());
        }
        for i in 0..abi::NENC {
            write_volatile(&mut p.enc[i], 0);
        }
        u.tick(s.ms);
        u.select(d[0]);
        u.algo(d[1]);
        u.presets(d[2]);
        for k in 0..4 {
            u.knob(k, d[3 + k], s.ms);
        }
        if u.patch_dirty {
            e.set_patch(u.patch());
            u.patch_dirty = false;
            u.voices_dirty = true;
        }
        if u.voices_dirty {
            let (n, q) = u.store.voicing();
            e.set_quality(q);
            e.set_voices(n);
            u.voices_dirty = false;
        }
        if u.flash_write {
            u.flash_write = false;
            u.store.encode(&mut s.flash);
            s.flash_writes = s.flash_writes.wrapping_add(1);
        }
        let master = read_volatile(&p.master);
        e.master = if master <= 0 { 1.0 } else { master.min(1023) as f32 / 1023.0 };
        e.keys(keys);
        if e.octave_now() != s.octave_shown {
            u.screen_dirty = true;
        }
    }
}

/// The page, whole (a page change, a turned knob, the octave), and the meter from nothing.
fn redraw(s: &mut State, p: &mut Panel) {
    let (Some(e), Some(u)) = (s.engine.as_ref(), s.ui.as_mut()) else { return };
    screen::page(&mut p.lcd, u, e.octave_now());
    s.octave_shown = e.octave_now();
    s.meter = 0;
    u.screen_dirty = false;
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_tick(ms: i32) {
    state().ms = ms as u32;
    input();
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_frame() {
    input();
    let s = state();
    let level = s.engine.as_ref().map_or(0.0, |e| e.peak);
    // SAFETY: single-threaded.
    unsafe {
        let p = &mut *panel();
        let mut drawn = false;
        if s.ui.as_ref().is_some_and(|u| u.screen_dirty) {
            redraw(s, p);
            drawn = true;
        }
        if let Some(u) = s.ui.as_mut() {
            if u.cpu_dirty && u.store.meter && u.page != PATCH_PAGE && !drawn {
                screen::cpu(&mut p.lcd, u.cpu);
                drawn = true;
            }
            u.cpu_dirty = false;
        }
        let on_patches = s.ui.as_ref().is_some_and(|u| u.page == PATCH_PAGE);
        let w = if on_patches { s.meter } else { screen::meter(&mut p.lcd, level, s.meter) };
        if w != s.meter || drawn {
            s.meter = w;
            write_volatile(&mut p.lcd_writes, read_volatile(&p.lcd_writes).wrapping_add(1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_idle() {
    input();
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_audio(out: i32, frames: i32) {
    if out == 0 || frames <= 0 {
        return;
    }
    // SAFETY: the host gives `frames` stereo int16 frames at `out`, inside this module's memory.
    let buf = unsafe { core::slice::from_raw_parts_mut(out as usize as *mut i16, 2 * frames as usize) };
    let s = state();
    let meter = s.ui.as_ref().is_some_and(|u| u.store.meter);
    let t0 = if meter { now_ns() } else { 0 };
    match s.engine.as_mut() {
        Some(e) => {
            for block in buf.chunks_mut(2 * abi::BLOCK) {
                e.render(block);
            }
        }
        None => buf.fill(0),
    }
    s.frames += frames as u64;
    if meter {
        let busy = now_ns().saturating_sub(t0);
        let own = frames as u64 * 1_000_000_000 / 44_100;
        s.busy_ns += busy;
        s.audio_ns += own;
        s.worst = s.worst.max((busy * 100 / own.max(1)) as u32);
        if s.audio_ns >= 250_000_000 {
            let avg = (s.busy_ns * 100 / s.audio_ns) as u32;
            if let Some(u) = s.ui.as_mut() {
                let reading = (avg.min(100), s.worst.min(100));
                if reading != u.cpu {
                    u.cpu = reading;
                    u.cpu_dirty = true;
                }
            }
            (s.busy_ns, s.audio_ns, s.worst) = (0, 0, 0);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_midi_in(pkt: i32) -> i32 {
    if let Some(e) = state().engine.as_mut() {
        e.midi(pkt as u32);
    }
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_midi_out_take(_pkt: i32) -> i32 {
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_halted() -> i32 {
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_shutdown() {
    rfm1_flash_sync();
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_flash_stage(bytes: i32, n: i32) -> i32 {
    let s = state();
    s.flash.fill(0xFF);
    if bytes != 0 && n > 0 {
        let n = (n as usize).min(FLASH);
        // SAFETY: the host gives n bytes at `bytes`, inside this module's memory.
        let src = unsafe { core::slice::from_raw_parts(bytes as usize as *const u8, n) };
        s.flash[..n].copy_from_slice(src);
    }
    s.staged = true;
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_flash() -> i32 {
    state().flash.as_ptr() as usize as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_flash_dirty() -> i32 {
    state().flash_writes as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_flash_sync() -> i32 {
    let s = state();
    if let Some(u) = s.ui.as_mut() {
        u.keep_now();
        if u.flash_write {
            u.flash_write = false;
            u.store.encode(&mut s.flash);
            s.flash_writes = s.flash_writes.wrapping_add(1);
        }
    }
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_stats(shed: i32, cpu: i32) {
    // SAFETY: the host passes two u32 slots inside this module's memory (or 0).
    unsafe {
        if shed != 0 {
            write_volatile(shed as usize as *mut u32, 0);
        }
        if cpu != 0 {
            let pct = state().ui.as_ref().map_or(0, |u| u.cpu.0);
            write_volatile(cpu as usize as *mut u32, pct);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rfm1_ui_info(buf: i32, n: i32) {
    if buf == 0 || n <= 0 {
        return;
    }
    let s = state();
    let mut text = [0u8; 128];
    let mut w = Writer { b: &mut text, at: 0 };
    let _ = core::fmt::write(
        &mut w,
        format_args!(
            "page {} slot {}{} patch {:08x} voices {}{} cpu {}/{}; heap {} KiB",
            s.ui.as_ref().map_or(0, |u| u.page + 1),
            s.ui.as_ref().map_or(0, |u| u.store.current + 1),
            if s.ui.as_ref().is_some_and(|u| u.store.edited()) { "*" } else { "" },
            s.ui.as_ref().map_or(0, |u| crate::store::crc32(&patch_bytes(&u.store.edit))),
            s.engine.as_ref().map_or(0, |e| e.voices()),
            s.engine.as_ref().map_or("", |e| [" full", " lite", " eco"][e.quality().index()]),
            s.ui.as_ref().map_or(0, |u| u.cpu.0),
            s.ui.as_ref().map_or(0, |u| u.cpu.1),
            HEAP.peak() / 1024
        ),
    );
    let len = w.at.min(n as usize - 1);
    // SAFETY: the host gives n bytes at buf inside this module's memory.
    unsafe {
        core::ptr::copy_nonoverlapping(text.as_ptr(), buf as usize as *mut u8, len);
        write_volatile((buf as usize as *mut u8).add(len), 0);
    }
}

struct Writer<'a> {
    b: &'a mut [u8],
    at: usize,
}

impl core::fmt::Write for Writer<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.b.len() - self.at);
        self.b[self.at..self.at + n].copy_from_slice(&s.as_bytes()[..n]);
        self.at += n;
        Ok(())
    }
}

/// Live labels (FM1VST docs/DYNAMIC-LABELS.md): moves whenever a label changed; 0 = none yet.
#[unsafe(no_mangle)]
pub extern "C" fn rfm1_labels_epoch() -> i32 {
    state().ui.as_ref().map_or(0, |u| u.labels_epoch as i32)
}

/// Slot `which`'s label (a C string in this module's memory), or 0 = not given (the host's own name).
#[unsafe(no_mangle)]
pub extern "C" fn rfm1_label(which: i32) -> i32 {
    let Some(u) = state().ui.as_ref() else { return 0 };
    if which < 0 || which as usize >= LABELS || u.labels[which as usize][0] == 0 {
        return 0;
    }
    u.labels[which as usize].as_ptr() as usize as i32
}

fn patch_bytes(p: &crate::params::Patch) -> [u8; 2 * crate::params::N] {
    let mut b = [0u8; 2 * crate::params::N];
    for (i, v) in p.v.iter().enumerate() {
        b[2 * i..2 * i + 2].copy_from_slice(&v.to_le_bytes());
    }
    b
}
