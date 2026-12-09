//! milkviz: plays MilkDrop presets (`.milk`) for the text player's visualizer panel.
//! Written from the descriptions of the preset format and its expression language, checked
//! against reference renders; no code of other players is taken.
//!
//! - [`eel`]: the expression language of the presets' equations;
//! - [`preset`]: a `.milk` file read into its values, equations and shaders.

#![forbid(unsafe_code)]

pub mod eel;
pub mod preset;
