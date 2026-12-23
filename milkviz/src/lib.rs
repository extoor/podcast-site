//! milkviz: plays MilkDrop presets (`.milk`) for the text player's visualizer panel.
//! The engine and the sound analysis follow MilkDrop 2's own source (Nullsoft,
//! BSD-3-Clause; its notice is in `engine.rs` and `sound.rs`); the expression language is
//! written from its description. No code of projectM (LGPL) is taken: its renders are only
//! a reference to check against.
//!
//! - [`eel`]: the expression language of the presets' equations;
//! - [`preset`]: a `.milk` file read into its values, equations and shaders;
//! - [`sound`]: the waveform, spectrum and loudness of bass, mid and treble;
//! - [`engine`]: a preset run frame by frame into what to draw;
//! - [`hlsl`]: MilkDrop 2's pixel shaders translated into GLSL ES 3.00;
//! - [`md2`]: what the shaders read each frame, the composite grid, the noise textures;
//! - [`stage`]: a preset playing and changing into another, whoever draws it;
//! - [`passes`]: the shaders of our own passes, the same for every preset;
//! - `wasm` (only on wasm32): the interface for the page. Nothing else is unsafe.

#![deny(unsafe_code)]

pub mod blend;
pub mod eel;
pub mod engine;
pub mod hlsl;
pub mod md2;
pub mod passes;
pub mod preset;
pub mod sound;
pub mod stage;
#[cfg(target_arch = "wasm32")]
mod wasm;
