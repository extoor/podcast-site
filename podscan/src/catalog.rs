//! Catalog model: the contents of `build/catalog.json`.

use serde::{Deserialize, Serialize};

/// Current `catalog.json` format version. Bump on incompatible changes.
pub const FORMAT_VERSION: u32 = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub format_version: u32,
    /// Generation time, Unix seconds.
    pub generated_at: u64,
    /// Site base URL without a trailing `/`, e.g. `https://example.org`.
    pub base_url: String,
    /// Sections of the site, in the order of their definitions ([`SectionDef`]): the
    /// shown ones with episodes (the root always, so a site has one) and the local one.
    pub sections: Vec<Section>,
}

/// The kinds of files: a section takes some of them (see [`kind_of`]).
pub const KINDS: &[&str] = &[
    "mp3", "trackers", "zx", "flac", "dsd", "wav", "ogg", "aac", "vgm", "midi",
];

/// The built-in libraries (scan roots), by the prefix of their paths on the site. Others
/// are given at the start (`--library <id>=<dir>`): their files are under `lib/<id>/`,
/// and only a section that names them takes them.
pub const LIBRARIES: &[&str] = &["media", "modules", "ay"];

/// The site's prefix of an added library's files: `lib/<id>/…`.
pub const ADDED: &str = "lib";

/// The library of a file by its path on the site: `media` of `media/KissFM/a.mp3`, `<id>`
/// of `lib/<id>/…`.
pub fn library_of(path: &str) -> &str {
    let mut seg = path.split('/');
    match seg.next() {
        Some(ADDED) => seg.next().unwrap_or_default(),
        first => first.unwrap_or_default(),
    }
}

/// Whether `id` can name a library: `[a-z0-9-]`, at most 32; an added one may not be a
/// built-in one's.
pub fn library_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Path segments a section cannot have: the site's own folders and the languages'.
const RESERVED: &[&str] = &[
    "favourites",
    "recent",
    "dir",
    "podcast",
    "ru",
    "ua",
    "uk",
    "en",
    "fonts",
    "player",
    "playlists",
    "media",
    "modules",
    "ay",
    "lib",
    "soundfonts",
    "auth",
    "admin",
    "account",
    "health",
    "lang",
    "docs",
    "sig",
    "milkdrop",
    "api",
    "app",
];

/// A section of the site as an administrator defines it: where it lives, how it looks
/// and what it takes from the libraries. The presets ([`presets`]) are the site's sections
/// before they were made editable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionDef {
    /// `[a-z0-9-]`, unique.
    pub id: String,
    /// `""` (the site's root) or one segment and `/`: `trackers/`.
    pub path: String,
    /// In the switcher (`MP3 | TRACKER`).
    pub label: String,
    /// The banner's two lines (the pixel font: `banner::CHARSET`); the page title too.
    pub banner: [String; 2],
    /// The visitor's own music (a folder of their computer, web only): no sources.
    #[serde(default)]
    pub local: bool,
    /// The kinds of files it takes ([`KINDS`]).
    #[serde(default)]
    pub kinds: Vec<String>,
    /// From these libraries (by id: [`LIBRARIES`] or an added one); empty: the built-in
    /// ones (an added library is only in a section that names it).
    #[serde(default)]
    pub libraries: Vec<String>,
    /// Only these folders (`<library>/<directory>`); empty: all.
    #[serde(default)]
    pub folders: Vec<String>,
    /// Episodes grouped by podcast (shows), besides the folders.
    #[serde(default)]
    pub podcasts: bool,
    /// Shown on the site; a hidden one has no pages, menus or playlists.
    #[serde(default = "shown")]
    pub visible: bool,
    /// Who sees it (and its files): everyone, signed-in visitors, or `users` only (the
    /// administrators too only when ticked). The root is everyone's.
    #[serde(default)]
    pub access: Access,
    /// With [`Access::Users`]: the users (ids of the site application's database).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<i64>,
}

fn shown() -> bool {
    true
}

/// Who sees a section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// Everyone: static pages, the switcher, Gopher.
    #[default]
    All,
    /// Signed-in visitors (not blocked).
    SignedIn,
    /// The section's `users` (administrators too: only when ticked).
    Users,
    /// The site's administrators, all of them.
    Admins,
}

/// The sections the site starts with: MP3 podcasts at the root, tracker modules, ZX
/// Spectrum music, the visitor's own music.
pub fn presets() -> Vec<SectionDef> {
    let def = |id: &str, path: &str, label: &str, banner: [&str; 2], kinds: &[&str]| SectionDef {
        id: id.into(),
        path: path.into(),
        label: label.into(),
        banner: banner.map(str::to_owned),
        local: kinds.is_empty(),
        kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
        libraries: Vec::new(),
        folders: Vec::new(),
        podcasts: id == "mp3",
        visible: true,
        access: Access::All,
        users: Vec::new(),
    };
    vec![
        def("mp3", "", "MP3", ["KISS FM", "PODCASTS"], &["mp3"]),
        def(
            "trackers",
            "trackers/",
            "TRACKER",
            ["TRACKER", "MUSIC"],
            &["trackers"],
        ),
        def("zx", "zx/", "ZX", ["ZX", "SPECTRUM"], &["zx"]),
        def("local", "local/", "LOCAL", ["LOCAL", "MUSIC"], &[]),
    ]
}

impl SectionDef {
    /// What is wrong with it on its own (the banner's letters are checked by the site's
    /// generator, which has the font), in Russian for the admin pages' log; `Ok` if fine.
    pub fn check(&self) -> Result<(), &'static str> {
        let slug = |s: &str| {
            !s.is_empty()
                && s.len() <= 32
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        // `new`: the admin pages' form of a new section (`/admin/sections/new`)
        if !slug(&self.id) || self.id == "new" {
            return Err("id");
        }
        if !self.path.is_empty() {
            let Some(seg) = self.path.strip_suffix('/') else {
                return Err("path");
            };
            if !slug(seg) || RESERVED.contains(&seg) {
                return Err("path");
            }
        }
        let label = self.label.trim();
        if label.is_empty()
            || label.chars().count() > 16
            || label
                .chars()
                .any(|c| c.is_control() || c == '<' || c == '>' || c == '&')
        {
            return Err("label");
        }
        if self
            .banner
            .iter()
            .any(|l| l.trim().is_empty() || l.chars().count() > 12)
        {
            return Err("banner");
        }
        if self.local {
            if self.path.is_empty() {
                return Err("path");
            }
            return Ok(());
        }
        if self.kinds.is_empty() || self.kinds.iter().any(|k| !KINDS.contains(&k.as_str())) {
            return Err("kinds");
        }
        if self.libraries.iter().any(|l| !library_id(l)) {
            return Err("libraries");
        }
        if self.folders.iter().any(|f| {
            f.split_once('/').is_none_or(|(lib, dir)| {
                !library_id(lib) || dir.is_empty() || dir.chars().any(char::is_control)
            })
        }) {
            return Err("folders");
        }
        Ok(())
    }
}

/// What is wrong with a whole list of sections: each one's own check, ids and paths
/// unique, one root (`""`) that is shown; the error names the section (its id).
pub fn check_sections(defs: &[SectionDef]) -> Result<(), (String, &'static str)> {
    for (i, d) in defs.iter().enumerate() {
        d.check().map_err(|e| (d.id.clone(), e))?;
        if defs[..i].iter().any(|o| o.id == d.id) {
            return Err((d.id.clone(), "id-taken"));
        }
        if defs[..i].iter().any(|o| o.path == d.path) {
            return Err((d.id.clone(), "path-taken"));
        }
    }
    match defs.iter().find(|d| d.path.is_empty()) {
        Some(root) if root.visible && root.access == Access::All => Ok(()),
        Some(root) => Err((root.id.clone(), "root-hidden")),
        None => Err((String::new(), "no-root")),
    }
}

/// The kind of a media file, by its name (`None`: not a file the site serves).
pub fn kind_of(name: &str) -> Option<&'static str> {
    if crate::tracker::is_zx(name) {
        Some("zx")
    } else if crate::tracker::is_module(name) {
        Some("trackers")
    } else {
        let ext = std::path::Path::new(name).extension()?.to_str()?;
        [
            ("mp3", "mp3"),
            ("flac", "flac"),
            ("dsf", "dsd"),
            ("dff", "dsd"),
            ("wav", "wav"),
            ("ogg", "ogg"),
            ("oga", "ogg"),
            ("opus", "ogg"),
            ("aac", "aac"),
            ("m4a", "aac"),
            ("m4b", "aac"),
            ("mp4", "aac"),
            // a live AAC stream (DAB+ radio, siteapp's `live`)
            ("loas", "aac"),
            ("vgm", "vgm"),
            ("vgz", "vgm"),
            ("mid", "midi"),
            ("midi", "midi"),
        ]
        .into_iter()
        .find(|(e, _)| ext.eq_ignore_ascii_case(e))
        .map(|(_, kind)| kind)
    }
}

/// One section of the site: the episodes it takes (see [`SectionDef`]), with their own
/// folders, podcasts and playlists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    /// Its definition's id.
    pub id: String,
    /// In the switcher.
    pub label: String,
    /// The banner's two lines.
    pub banner: [String; 2],
    /// The visitor's own music (web only): no folders, no playlists, not in Gopher.
    #[serde(default)]
    pub local: bool,
    /// Where its pages, menus and playlists live, relative to the root: `""` or
    /// `trackers/`.
    pub path: String,
    /// Playlist with all its episodes: `playlists/<path>all.m3u8`.
    pub all_playlist: String,
    /// Folders (top-level directories of the media root) with files of this kind.
    pub folders: Vec<Folder>,
    /// Podcasts (shows) sorted by name; the "no podcast" group comes last. Empty in a
    /// section without podcasts (`SectionDef::podcasts`): only folders.
    pub podcasts: Vec<Podcast>,
    /// Who sees it ([`SectionDef::access`]): its pages and playlists are in the same
    /// tree as everyone's (the site application checks each request); not in Gopher.
    #[serde(default)]
    pub access: Access,
    /// Shown ([`SectionDef::visible`]): a hidden one is built too (showing it again is only
    /// a switch), but nobody gets it, and it is in no switcher and not in Gopher.
    #[serde(default = "shown")]
    pub visible: bool,
    /// Its index page has a search box: a search of the site application's own (Audius's
    /// tracks), its results a page `<path>search/<words>/` drawn when asked for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub search: bool,
}

impl Section {
    /// Everyone's: in Gopher, in every page's switcher.
    pub fn public(&self) -> bool {
        self.access == Access::All && self.visible
    }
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
    /// The heading it is listed under on its section's page (folders of one group
    /// together, groups in the order they first come); none: under "Folders".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Its lasting id in the site application's database, whatever becomes of its name and
    /// place (siteapp's `db::catalog`); none: not known there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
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
    /// A FLAC, DSD or WAV stream (see `podscan::lossless`, `podscan::stream`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lossless: Option<LosslessInfo>,
    /// Another stream the player's engine plays: Ogg (Vorbis, Opus), AAC, VGM, MIDI (see
    /// `podscan::stream`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<StreamInfo>,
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
    /// A picture of it served by the site (its path, as `path`), for a file without one
    /// of its own (Audius's tracks); the player shows it beside the analyzer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// When its file came to the library: the file's own time (Unix seconds); none for what
    /// is not a file of the libraries (Audius, the radio).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<u64>,
    /// Its lasting id, as [`Folder::id`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// What its content is told by wherever it is moved (`scan::prints`); none: not asked
    /// for, or not a file of the libraries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print: Option<String>,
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

/// A FLAC or DSD stream (see `podscan::lossless`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LosslessInfo {
    /// `FLAC`, `DSD64`, `DSD128` …
    pub format: String,
    pub sample_rate_hz: u32,
    /// Bits per sample (1 for DSD).
    pub bits: u32,
    pub channels: u32,
}

/// An Ogg, AAC, VGM or MIDI file (see `podscan::stream`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamInfo {
    /// `Vorbis`, `Opus`, `AAC`, `HE-AAC`, `VGM`, `MIDI`.
    pub format: String,
    /// Hz; 0 for VGM and MIDI (synthesised).
    pub sample_rate_hz: u32,
    /// 0 for VGM and MIDI.
    pub channels: u32,
    /// Over the file, kbit/s; 0 for VGM and MIDI.
    pub bitrate_kbps: u32,
    /// What else the format says: VGM's chip (`YMF262 (OPL3)`), MIDI's file format
    /// (`SMF 1, 16 tracks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// A tracker module (see `podscan::tracker`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleInfo {
    /// `MOD`, `XM`, `S3M` or `IT`.
    pub format: String,
    pub channels: u32,
}
