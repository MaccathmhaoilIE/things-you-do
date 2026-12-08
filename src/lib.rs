//! Things you do: the CA-72's light voice as an FM-1 firmware for RemoteFM1 (.rfm1, format version 1,
//! fm1core ABI 6). M4: one voice, its keys and MIDI, 36 parameters on 9 pages of four knobs, the page on the screen, 16 patch slots in the flash.
//!
//! The DSP is Idle Foundry's CA-72 (`ca72` crate, GPL-3.0-or-later), used unmodified. The exports follow
//! RemoteFM1's docs/RFM1-FORMAT.md; the descriptor's layout is FM1VST's core-api/fm1core.h (GPL-3.0-only).

pub mod abi;
pub mod arp;
pub mod character;
pub mod engine;
pub mod factory;
pub mod font;
pub mod lfo;
pub mod params;
pub mod place;
pub mod screen;
pub mod store;
pub mod ui;

#[cfg(target_arch = "wasm32")]
mod alloc;
#[cfg(target_arch = "wasm32")]
mod exports;

pub const ID: &str = "model_dee";
pub const NAME: &str = "Things you do";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
