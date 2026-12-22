//! podscan: scans the podcast library and builds `catalog.json` and M3U8 playlists.
//!
//! The catalog model ([`catalog`]) is public: the page generator uses it.

#![forbid(unsafe_code)]

pub mod build;
pub mod catalog;
pub mod filename;
pub mod gz;
pub mod lossless;
pub mod m3u;
pub mod mpeg;
pub mod picture;
pub mod podcasts;
pub mod scan;
pub mod stream;
pub mod text;
pub mod tracker;
