//! FM1VST's fm1core ABI 6 (core-api/fm1core.h) as wasm32 lays it out: `fm1panel_t` and `fm1core_t`, with every
//! offset RemoteFM1's `rfm1_layout` check compares asserted at compile time (the table is RemoteFM1's own,
//! RFMKit/Tests/RFMKitTests/Fixtures/aout_cart.c `LAYOUT`).
//!
//! Pointers in the descriptor are 32-bit offsets into linear memory, so they are `u32` here.

use core::mem::{offset_of, size_of};

pub const LCD_W: usize = 240;
pub const LCD_H: usize = 240;
pub const NKEY: usize = 27;
pub const NBTN: usize = 14;
pub const NENC: usize = 7;
pub const NCOL: usize = 11;
pub const NLINE: usize = 4;
/// MIDI note of key 0 (F3).
pub const NOTE0: i32 = 53;
pub const FS: f64 = 44100.0;
pub const BLOCK: usize = 128;
pub const ABI: u32 = 6;

/// Button labels, FM1P_B_* order.
pub mod btn {
    pub const FX: usize = 0;
    pub const SEL: usize = 1;
    pub const ENV: usize = 2;
    pub const LFO: usize = 3;
    pub const EDIT: usize = 4;
    pub const GLO: usize = 5;
    pub const HOME: usize = 6;
    pub const SAVE: usize = 7;
    pub const ARP: usize = 8;
    pub const SEQ: usize = 9;
    pub const PLAY: usize = 10;
    pub const REC: usize = 11;
    pub const OCTDN: usize = 12;
    pub const OCTUP: usize = 13;
}

#[repr(C)]
pub struct Panel {
    // host -> core
    pub keys: u32,
    pub buttons: u32,
    pub keys_tap: u32,
    pub buttons_tap: u32,
    pub enc: [i32; NENC],
    pub master: i32,
    pub key_vel: [u8; NKEY],
    pub key_lean: [u8; NKEY],
    // core -> host
    pub led: [[u8; NLINE]; NCOL],
    pub led_play_green: u8,
    pub lcd: [u16; LCD_W * LCD_H],
    pub lcd_writes: u32,
    pub btn_id: [u8; NBTN],
    pub enc_id: [u8; NENC],
    pub enc_dir: [i8; NENC],
    pub ready: u8,
}

#[repr(C)]
pub struct Core {
    pub abi_version: u32,
    pub id: u32,
    pub name: u32,
    pub version: u32,
    pub source_url: u32,
    pub family: u32,
    pub license: u32,
    pub gated: u32,
    pub flash_size: u32,
    pub button_names: [u32; NBTN],
    pub params: u32,
    pub nparams: u32,
    pub panel: u32,
    pub keymap: u32,
    /// options .. knob_target: 20 function pointers. A host reads none of them (RFM1-FORMAT.md 2), so they stay 0.
    pub fns: [u32; 20],
    pub credits: u32,
}

/// RemoteFM1's expectation, index by index (RFM1-FORMAT.md 5).
pub const LAYOUT: [i32; 34] = [
    size_of::<Panel>() as i32,
    offset_of!(Panel, keys) as i32,
    offset_of!(Panel, buttons) as i32,
    offset_of!(Panel, keys_tap) as i32,
    offset_of!(Panel, buttons_tap) as i32,
    offset_of!(Panel, enc) as i32,
    offset_of!(Panel, master) as i32,
    offset_of!(Panel, key_vel) as i32,
    offset_of!(Panel, key_lean) as i32,
    offset_of!(Panel, led) as i32,
    offset_of!(Panel, led_play_green) as i32,
    offset_of!(Panel, lcd) as i32,
    offset_of!(Panel, lcd_writes) as i32,
    offset_of!(Panel, btn_id) as i32,
    offset_of!(Panel, enc_id) as i32,
    offset_of!(Panel, enc_dir) as i32,
    offset_of!(Panel, ready) as i32,
    size_of::<Core>() as i32,
    offset_of!(Core, abi_version) as i32,
    offset_of!(Core, id) as i32,
    offset_of!(Core, name) as i32,
    offset_of!(Core, version) as i32,
    offset_of!(Core, source_url) as i32,
    offset_of!(Core, family) as i32,
    offset_of!(Core, license) as i32,
    offset_of!(Core, gated) as i32,
    offset_of!(Core, flash_size) as i32,
    offset_of!(Core, button_names) as i32,
    offset_of!(Core, params) as i32,
    offset_of!(Core, nparams) as i32,
    offset_of!(Core, panel) as i32,
    offset_of!(Core, keymap) as i32,
    offset_of!(Core, fns) as i32,
    offset_of!(Core, credits) as i32,
];

/// The values RemoteFM1 checks against (aout_cart.c `LAYOUT`).
const EXPECTED: [i32; 34] = [
    115384, 0, 4, 8, 12, 16, 44, 48, 75, 102, 146, 148, 115348, 115352, 115366, 115373, 115380, 192, 0, 4, 8, 12, 16,
    20, 24, 28, 32, 36, 92, 96, 100, 104, 108, 188,
];

const _: () = {
    let mut i = 0;
    while i < LAYOUT.len() {
        assert!(LAYOUT[i] == EXPECTED[i], "fm1core ABI 6 layout mismatch");
        i += 1;
    }
};

/// The FM-1's factory wiring (FM1VST core-glue/common/panel.h FM1P_KEYMAP_INIT): key id at (row, column).
pub static KEYMAP: [[i8; NCOL]; 6] = [
    [-1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1],
    [5, 11, 4, 10, 3, 9, 2, 8, -1, -1, -1],
    [34, 35, 36, 37, 38, 40, 39, 13, 7, 6, 12],
    [23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33],
    [0, 1, 15, 14, 17, 16, 19, 18, 20, 21, 22],
    [-1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1],
];

/// Label -> matrix button, role -> matrix encoder (Felucca's PANEL_DEFAULT, the hardware's own; panel.h).
pub const BTN_ID: [u8; NBTN] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0, 1];
pub const ENC_ID: [u8; NENC] = [0, 1, 6, 2, 3, 4, 5];
