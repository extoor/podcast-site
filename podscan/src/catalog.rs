//! Catalog model: the contents of `build/catalog.json`.

use serde::{Deserialize, Serialize};

/// Current `catalog.json` format version. Bump on incompatible changes.
pub const FORMAT_VERSION: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub format_version: u32,
    /// Generation time, Unix seconds.
    pub generated_at: u64,
    /// Site base URL without a trailing `/`, e.g. `https://example.org`.
    pub base_url: String,
    /// Sections of the site by kind of file, in [`SECTIONS`] order; only those with
    /// episodes (the MP3 one always, so a site has a root).
    pub sections: Vec<Section>,
}

/// The kinds of files the site has a section for: id and where its pages and
/// playlists live (`""`: the site's root). The order is the switcher's.
pub const SECTIONS: &[(&str, &str)] = &[("mp3", ""), ("trackers", "trackers/"), ("zx", "zx/")];

/// The section of a media file, by its name (`None`: not a file the site serves).
pub fn section_of(name: &str) -> Option<&'static str> {
    if crate::tracker::is_zx(name) {
        Some("zx")
    } else if crate::tracker::is_module(name) {
        Some("trackers")
    } else if std::path::Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
    {
        Some("mp3")
    } else {
        None
    }
}

/// One section of the site: the episodes of one kind (MP3, tracker modules), with
/// their own folders, podcasts and playlists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    /// `mp3`, `trackers` or `zx` (see [`SECTIONS`]).
    pub id: String,
    /// Where its pages, menus and playlists live, relative to the root: `""` or
    /// `trackers/`.
    pub path: String,
    /// Playlist with all its episodes: `playlists/<path>all.m3u8`.
    pub all_playlist: String,
    /// Folders (top-level directories of the media root) with files of this kind.
    pub folders: Vec<Folder>,
    /// Podcasts (shows) sorted by name; the "no podcast" group comes last. Empty in the
    /// trackers and ZX sections: modules have only folders.
    pub podcasts: Vec<Podcast>,
}

impl Catalog {
    /// Every episode of every section.
    pub fn episodes(&self) -> impl Iterator<Item = &Episode> {
        self.sections
            .iter()
            .flat_map(|s| &s.folders)
            .flat_map(|f| &f.episodes)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Podcast {
    /// ASCII identifier: `[a-z0-9-]+`, unique among podcasts.
    pub slug: String,
    /// Podcast name; `None` for episodes without a podcast.
    pub name: Option<String>,
    /// `playlists/<section path>podcast/<slug>.m3u8`.
    pub playlist: String,
    pub total_duration_secs: u64,
    /// Episode paths (`Episode::path`) in playlist order.
    pub episodes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    /// ASCII identifier: `[a-z0-9-]+`, unique within the catalog.
    pub slug: String,
    /// Display name (directory name).
    pub title: String,
    /// Directory name relative to the media root.
    pub dir: String,
    /// Playlist path relative to the build directory:
    /// `playlists/<section path>dir/<slug>.m3u8`.
    pub playlist: String,
    /// Total duration of episodes with a known duration, seconds.
    pub total_duration_secs: u64,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Episode {
    /// Title: from the TIT2 tag, otherwise from the file name (see `podscan::filename`).
    pub title: String,
    /// Artist: from the TPE1 tag, otherwise (if there is no title tag) from the file name.
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Podcast after applying the `podcasts.toml` rules (see `podscan::podcasts`).
    pub podcast: Option<String>,
    /// Duration: from the MPEG stream (Xing/VBRI frame count or CBR size), otherwise
    /// from the TLEN tag if plausible; `None` if unknown.
    pub duration_secs: Option<u64>,
    /// Release date `YYYY-MM-DD` from the file name (see `podscan::filename::date`).
    #[serde(default)]
    pub date: Option<String>,
    /// MPEG stream info from the first frame; `None` if no frame was found.
    #[serde(default)]
    pub audio: Option<AudioInfo>,
    /// Tracker module info (MOD, XM, S3M, IT); `None` for MP3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<ModuleInfo>,
    /// File size in bytes.
    pub size: u64,
    /// Path on the site, without the leading `/`: the library's prefix, the folder and
    /// the file (`media/KissFM/a.mp3`, `modules/HOFFMAN/b.mod`).
    pub path: String,
    /// Full URL for download/streaming.
    pub url: String,
    /// `true` if the title comes from a tag; `false` if title and artist
    /// were parsed from the file name.
    pub tagged: bool,
}

/// MPEG audio stream parameters (see `podscan::mpeg`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioInfo {
    /// `MPEG-1`, `MPEG-2` or `MPEG-2.5`.
    pub version: String,
    /// Layer: 1, 2 or 3.
    pub layer: u8,
    /// Bitrate, kbit/s; for VBR the average over the file.
    pub bitrate_kbps: u32,
    pub vbr: bool,
    pub sample_rate_hz: u32,
    /// `Stereo`, `Joint Stereo`, `Dual Channel` or `Mono`.
    pub channel_mode: String,
}

/// A tracker module (see `podscan::tracker`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleInfo {
    /// `MOD`, `XM`, `S3M` or `IT`.
    pub format: String,
    pub channels: u32,
}
