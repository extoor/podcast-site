//! Walking the media library and reading ID3 tags.
//!
//! Files are not read in full: `id3` reads only the tag header at the start
//! of the file (over rclone that is a few kilobytes, not the whole file).

use crate::catalog::{Episode, Folder};
use crate::filename;
use crate::lossless;
use crate::mpeg;
use crate::podcasts::{PodcastRules, normalize};
use crate::stream;
use crate::text::{clean, encode_path, slugify, unique_slug};
use crate::tracker;
use anyhow::{Context, Result};
use id3::TagLike;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

/// What a scan learned of each file it read, for the next one: a file of the same size
/// and time of change is not read again (through rclone, reading is the scan's cost).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Cache {
    /// What the entries were made with (the format, base URL, podcast rules): another
    /// stamp and they are no good.
    pub stamp: String,
    files: HashMap<String, Cached>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Cached {
    size: u64,
    /// Seconds and nanoseconds since 1970.
    mtime: (u64, u32),
    episode: Episode,
    album_artist: Option<String>,
    /// The title's tail parsed from the file name (`match_tagged_siblings`).
    tail: Option<String>,
}

impl Cache {
    /// The cache at `path` if it was made with `stamp`; else (none, broken, another
    /// stamp) an empty one: everything is read.
    pub fn load(path: &Path, stamp: &str) -> Cache {
        let cache = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
            .filter(|c| c.stamp == stamp);
        cache.unwrap_or_else(|| Cache {
            stamp: stamp.to_owned(),
            files: HashMap::new(),
        })
    }

    /// Writes it whole (a temporary file renamed: a broken write leaves the old one).
    pub fn save(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)
            .with_context(|| format!("не удалось записать {}", tmp.display()))?;
        fs::rename(&tmp, path)
            .with_context(|| format!("не удалось записать {}", path.display()))?;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// How a scan goes, for whoever watches it (siteapp logs it while scanning): the
/// library, the files so far, the file being read and since when. A file read for long
/// (a stalled network mount) shows here: the scan itself cannot tell.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// The library being scanned (`media`, `lib/<id>` …); empty: no scan.
    pub library: String,
    /// Files of the library met so far, and of them read (not from the cache).
    pub files: usize,
    pub read: usize,
    /// Of those read, the ones that could not be (an error of the file system, not of the
    /// format): many of them, and the library's volume is likely broken.
    pub failed: usize,
    /// The file being read (its path in the library), and since when.
    pub current: String,
    pub since: Option<std::time::Instant>,
}

/// The scan in progress: see [`Progress`].
pub static PROGRESS: std::sync::Mutex<Progress> = std::sync::Mutex::new(Progress {
    library: String::new(),
    files: 0,
    read: 0,
    failed: 0,
    current: String::new(),
    since: None,
});

/// The state of the scan now.
pub fn progress() -> Progress {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_progress(f: impl FnOnce(&mut Progress)) {
    f(&mut PROGRESS.lock().unwrap_or_else(|e| e.into_inner()));
}

/// The files of one scan: the last scan's cache, the new one, the parsed tails.
struct Files {
    old: HashMap<String, Cached>,
    new: HashMap<String, Cached>,
    tails: HashMap<String, String>,
    read: usize,
    /// Files met (audio, read or from the cache).
    met: usize,
    /// Files of the folder being scanned read ahead of their turn ([`read_ahead`]).
    ahead: HashMap<String, Ahead>,
}

/// A file of a folder: its path, name, site path, size, time of change.
type ListedFile = (PathBuf, String, String, u64, Option<(u64, u32)>);

/// A file read ahead of its turn: what [`episode`] gave, the tails it parsed, how many
/// reads failed (counted on its own thread).
struct Ahead {
    got: Option<(Episode, Option<String>)>,
    tails: HashMap<String, String>,
    failed: usize,
}

/// How many files a folder reads at once. Through rclone a file is a few requests of a
/// fifth of a second each, mostly waiting: a library's first scan (thousands of albums)
/// took an hour one by one.
const READ_AHEAD: usize = 8;

/// Read ahead only the formats read in pieces (a header, the tags): kilobytes each.
/// Those read whole (modules, VGM, MIDI, AY music) go one by one: a big module takes
/// tens of megabytes to parse, eight at once would not fit the application's memory.
fn read_in_pieces(name: &str) -> bool {
    !tracker::is_module(name)
        && matches!(
            crate::catalog::kind_of(name),
            Some("mp3" | "flac" | "dsd" | "wav" | "ogg" | "aac")
        )
}

/// Reads the files of a folder that the cache does not have as they are now, several at
/// once, before the folder takes them in order ([`cached_episode`] finds them here).
/// `list`: path, name, site path, size, time of change.
fn read_ahead(files: &mut Files, list: &[ListedFile], base_url: &str, rules: &PodcastRules) {
    let todo: Vec<_> = list
        .iter()
        .filter(|(_, name, rel, size, mtime)| {
            read_in_pieces(name)
                && !files
                    .old
                    .get(rel)
                    .is_some_and(|c| c.size == *size && Some(c.mtime) == *mtime)
        })
        .collect();
    if todo.len() < 2 {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(todo.len()));
    std::thread::scope(|scope| {
        for _ in 0..READ_AHEAD.min(todo.len()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((file, name, rel, size, _)) = todo.get(i) else {
                        break;
                    };
                    let before = FAILED.get();
                    let mut tails = HashMap::new();
                    let got = episode(file, name, rel, *size, base_url, rules, &mut tails);
                    let failed = FAILED.get() - before;
                    done.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((rel.clone(), Ahead { got, tails, failed }));
                }
            });
        }
    });
    files
        .ahead
        .extend(done.into_inner().unwrap_or_else(|e| e.into_inner()));
}

thread_local! {
    /// Files that could not be read, on this thread (a scan runs on one): counted apart
    /// from [`PROGRESS`], which another scan at the same time (a test) would reset.
    static FAILED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What one library's scan met: for [`check_root`].
struct Count {
    files: usize,
    read: usize,
    failed: usize,
}

/// Characters of a path that a link encodes (`%23` …) and a strict Ingress rejects.
const REJECTED: [char; 5] = ['#', '?', '%', ';', '\\'];

/// A file's time of change, if the file system has one.
fn mtime(m: &fs::Metadata) -> Option<(u64, u32)> {
    let d = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((d.as_secs(), d.subsec_nanos()))
}

/// A media library: the site path it is served under (`media`, `modules`) and its
/// directory.
pub struct Root<'a> {
    pub prefix: &'a str,
    pub dir: &'a Path,
    /// Its folders are artists (`HOFFMAN/`): an episode without an artist gets the
    /// folder's name.
    pub artist_folders: bool,
    /// A library of albums (see [`scan_albums`]) rather than of folders.
    pub albums: bool,
}

/// Scans the libraries: every top-level directory of each is a folder (slugs are
/// unique across all of them). Hidden entries and symlinks are skipped. Folders
/// without audio are left out.
pub fn scan(roots: &[Root], base_url: &str, rules: &PodcastRules) -> Result<Vec<Folder>> {
    scan_cached(roots, base_url, rules, Cache::default(), true).map(|(f, _, _)| f)
}

/// [`scan`], reading only the files `cache` does not have as they are now; returns the
/// cache of this scan (the files it found, not those gone) and how many files it read.
/// A library that looks gone against the cache stops it (see [`check_root`]) unless
/// `allow_empty`.
pub fn scan_cached(
    roots: &[Root],
    base_url: &str,
    rules: &PodcastRules,
    cache: Cache,
    allow_empty: bool,
) -> Result<(Vec<Folder>, Cache, usize)> {
    // how many files each library had in the last scan
    let had: Vec<usize> = roots
        .iter()
        .map(|r| {
            let start = format!("{}/", r.prefix);
            cache.files.keys().filter(|k| k.starts_with(&start)).count()
        })
        .collect();
    let mut used_slugs = HashSet::new();
    let mut folders = Vec::new();
    let mut files = Files {
        old: cache.files,
        new: HashMap::new(),
        tails: HashMap::new(),
        read: 0,
        met: 0,
        ahead: HashMap::new(),
    };
    for (root, &had) in roots.iter().zip(&had) {
        let started = std::time::Instant::now();
        qlog::info!("скан {}: {}", root.prefix, root.dir.display());
        set_progress(|p| {
            *p = Progress {
                library: root.prefix.to_owned(),
                ..Progress::default()
            }
        });
        let before = (files.met, files.read, FAILED.get());
        let done = scan_root(
            root,
            base_url,
            rules,
            &mut used_slugs,
            &mut folders,
            &mut files,
        );
        let p = progress();
        set_progress(|p| *p = Progress::default());
        done?;
        let count = Count {
            files: files.met - before.0,
            read: files.read - before.1,
            failed: FAILED.get() - before.2,
        };
        check_root(root.prefix, &count, had, allow_empty)?;
        qlog::info!(
            "скан {}: файлов {}, прочитано {} за {:.1} с",
            root.prefix,
            p.files,
            p.read,
            started.elapsed().as_secs_f64()
        );
    }
    unify_artist_spelling(&mut folders);
    match_tagged_siblings(&mut folders, &files.tails);
    unify_within_podcasts(&mut folders, rules);
    let cache = Cache {
        stamp: cache.stamp,
        files: files.new,
    };
    Ok((folders, cache, files.read))
}

fn scan_root(
    root: &Root,
    base_url: &str,
    rules: &PodcastRules,
    used_slugs: &mut HashSet<String>,
    folders: &mut Vec<Folder>,
    scanned: &mut Files,
) -> Result<()> {
    if root.albums {
        return scan_albums(root, base_url, rules, used_slugs, folders, scanned);
    }
    let mut dirs = Vec::new();
    for entry in fs::read_dir(root.dir)
        .with_context(|| format!("не удалось прочитать {}", root.dir.display()))?
    {
        let entry = entry?;
        // file_type() does not follow symlinks.
        if !entry.file_type()?.is_dir() {
            continue;
        }
        match entry.file_name().into_string() {
            Ok(name) if !name.starts_with('.') => dirs.push(name),
            Ok(_) => {}
            Err(name) => warn(&format!("пропущена папка с не-UTF-8 именем: {name:?}")),
        }
    }
    dirs.sort();

    for dir in dirs {
        let path = root.dir.join(&dir);
        // A folder of folders and no files (a collection of disks, say): each of its
        // folders is a folder of the site, under its own name; not an artist.
        let (files, subdirs) = entries(&path)?;
        if !files && !subdirs.is_empty() {
            for sub in subdirs {
                let rel_dir = format!("{dir}/{sub}");
                add_folder(
                    root, &rel_dir, &sub, None, base_url, rules, used_slugs, folders, scanned,
                )?;
            }
            continue;
        }
        let artist = if root.artist_folders {
            clean(&dir)
        } else {
            None
        };
        add_folder(
            root, &dir, &dir, artist, base_url, rules, used_slugs, folders, scanned,
        )?;
    }
    Ok(())
}

/// Whether a directory holds files (not hidden), and its folders (sorted).
fn entries(path: &Path) -> Result<(bool, Vec<String>)> {
    let mut files = false;
    let mut dirs = Vec::new();
    for entry in
        fs::read_dir(path).with_context(|| format!("не удалось прочитать {}", path.display()))?
    {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let ft = entry.file_type()?;
        if ft.is_dir() {
            dirs.push(name);
        } else if ft.is_file() {
            files = true;
        }
    }
    dirs.sort();
    Ok((files, dirs))
}

/// Folders nested at most this deep under a library of albums.
const ALBUM_DEPTH: usize = 4;

/// A library of albums. A directory with files in it is an album, one folder of the
/// site; its disc folders (`CD1`, `Disc 2`) are part of it. A directory with folders only
/// groups albums: at the top it is their artist (`Artist/Album/`). The folder's title is
/// "artist — album" from the tags (the album artist, else the group, else the artist
/// all tracks share), else the directory's name.
fn scan_albums(
    root: &Root,
    base_url: &str,
    rules: &PodcastRules,
    used_slugs: &mut HashSet<String>,
    folders: &mut Vec<Folder>,
    files: &mut Files,
) -> Result<()> {
    let (_, dirs) = entries(root.dir)?;
    for dir in dirs {
        album_or_group(
            root, &dir, None, 1, base_url, rules, used_slugs, folders, files,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn album_or_group(
    root: &Root,
    dir: &str,
    group: Option<&str>,
    depth: usize,
    base_url: &str,
    rules: &PodcastRules,
    used_slugs: &mut HashSet<String>,
    folders: &mut Vec<Folder>,
    scanned: &mut Files,
) -> Result<()> {
    let (files, subdirs) = entries(&root.dir.join(dir))?;
    let mut discs: Vec<&String> = subdirs
        .iter()
        .filter(|d| disc_number(d).is_some())
        .collect();
    if files || (!discs.is_empty() && discs.len() == subdirs.len()) {
        discs.sort_by_key(|d| disc_number(d));
        for other in subdirs.iter().filter(|d| disc_number(d).is_none()) {
            warn(&format!(
                "{}/{dir}/{other}: не диск альбома, пропущено",
                root.prefix
            ));
        }
        return add_album(
            root, dir, &discs, group, base_url, rules, used_slugs, folders, scanned,
        );
    }
    if depth >= ALBUM_DEPTH {
        warn(&format!(
            "{}/{dir}: слишком глубоко, пропущено",
            root.prefix
        ));
        return Ok(());
    }
    // the top directory of a group is its albums' artist
    let name = dir.rsplit('/').next().unwrap_or(dir);
    let group = group.map(str::to_owned).or_else(|| clean(name));
    for sub in &subdirs {
        album_or_group(
            root,
            &format!("{dir}/{sub}"),
            group.as_deref(),
            depth + 1,
            base_url,
            rules,
            used_slugs,
            folders,
            scanned,
        )?;
    }
    Ok(())
}

/// The number of a disc folder: `CD1`, `CD 02`, `Disc 3`, `Disk-4` (any case).
pub(crate) fn disc_number(name: &str) -> Option<u32> {
    let n = name.trim().to_ascii_lowercase();
    let rest = ["cd", "disc", "disk"]
        .iter()
        .find_map(|p| n.strip_prefix(p))?
        .trim_start_matches([' ', '-', '_', '.']);
    (!rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        .then(|| rest.parse().ok())
        .flatten()
}

/// One album: the files of its directory, then of its discs (in their order).
#[allow(clippy::too_many_arguments)]
fn add_album(
    root: &Root,
    dir: &str,
    discs: &[&String],
    group: Option<&str>,
    base_url: &str,
    rules: &PodcastRules,
    used_slugs: &mut HashSet<String>,
    folders: &mut Vec<Folder>,
    scanned: &mut Files,
) -> Result<()> {
    let mut episodes = Vec::new();
    let mut album_artists = Vec::new();
    // tails parsed from file names are for podcasts, not albums: kept apart
    let tails = std::mem::take(&mut scanned.tails);
    let parts = std::iter::once(String::new()).chain(discs.iter().map(|d| format!("/{d}")));
    for part in parts {
        let sub = format!("{dir}{part}");
        let path = root.dir.join(&sub);
        let mut files = Vec::new();
        for entry in fs::read_dir(&path)
            .with_context(|| format!("не удалось прочитать {}", path.display()))?
        {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !name.starts_with('.') && entry.file_type()?.is_file() && is_audio(&name) {
                let m = entry.metadata()?;
                files.push((name, m.len(), mtime(&m)));
            }
        }
        files.sort();
        let list: Vec<_> = files
            .into_iter()
            .map(|(name, size, mtime)| {
                let rel = format!("{}/{sub}/{name}", root.prefix);
                (path.join(&name), name, rel, size, mtime)
            })
            .collect();
        read_ahead(scanned, &list, base_url, rules);
        for (file, name, rel, size, mtime) in list {
            if let Some((mut ep, album_artist)) =
                cached_episode(scanned, &file, &name, &rel, size, mtime, base_url, rules)
            {
                // an album has no podcast, whatever its file names say
                ep.podcast = None;
                album_artists.extend(album_artist);
                episodes.push(ep);
            }
        }
    }
    scanned.tails = tails;
    if episodes.is_empty() {
        warn(&format!(
            "{}/{dir}: нет аудиофайлов, пропущено",
            root.prefix
        ));
        return Ok(());
    }
    let name = dir.rsplit('/').next().unwrap_or(dir);
    let album = most_common(episodes.iter().filter_map(|e| e.album.clone())).map(|(a, _)| a);
    let artist = most_common(album_artists.into_iter())
        .map(|(a, _)| a)
        .or_else(|| group.map(str::to_owned))
        .or_else(|| {
            // one artist on every track
            let first = episodes[0].artist.as_ref()?;
            episodes
                .iter()
                .all(|e| e.artist.as_ref() == Some(first))
                .then(|| first.clone())
        });
    let title = match (artist, album) {
        (Some(artist), Some(album)) => format!("{artist} — {album}"),
        (None, Some(album)) => album,
        _ => clean(name).unwrap_or_else(|| name.to_owned()),
    };
    let slug = unique_slug(&slugify(&title), used_slugs);
    let total_duration_secs = episodes.iter().filter_map(|e| e.duration_secs).sum();
    folders.push(Folder {
        title,
        playlist: format!("playlists/dir/{slug}.m3u8"),
        slug,
        dir: dir.to_owned(),
        total_duration_secs,
        episodes,
        group: None,
    });
    Ok(())
}

/// Scans one folder (`dir`, relative to the library) into the site's folder `title`;
/// `artist`: for its episodes without one.
#[allow(clippy::too_many_arguments)]
fn add_folder(
    root: &Root,
    dir: &str,
    title: &str,
    artist: Option<String>,
    base_url: &str,
    rules: &PodcastRules,
    used_slugs: &mut HashSet<String>,
    folders: &mut Vec<Folder>,
    files: &mut Files,
) -> Result<()> {
    let rel = format!("{}/{dir}", root.prefix);
    let mut episodes = scan_folder(&root.dir.join(dir), &rel, base_url, rules, files)?;
    if let Some(artist) = artist {
        for ep in episodes.iter_mut().filter(|e| e.artist.is_none()) {
            ep.artist = Some(artist.clone());
        }
    }
    if episodes.is_empty() {
        warn(&format!("{rel}: нет аудиофайлов, пропущено"));
        return Ok(());
    }
    let slug = unique_slug(&slugify(title), used_slugs);
    let total_duration_secs = episodes.iter().filter_map(|e| e.duration_secs).sum();
    folders.push(Folder {
        title: clean(title).unwrap_or_else(|| slug.clone()),
        playlist: format!("playlists/dir/{slug}.m3u8"),
        slug,
        dir: dir.to_owned(),
        total_duration_secs,
        episodes,
        group: None,
    });
    Ok(())
}

/// An artist parsed from a file name is lowercase and has no
/// punctuation (`mrsunny`, `mordax bastards`). If the same artist (ignoring
/// case and punctuation) appears in the tags of other files, use the tag spelling
/// (`Mr.Sunny`, `MORDAX Bastards`), the first one seen.
fn unify_artist_spelling(folders: &mut [Folder]) {
    let mut spelling: HashMap<String, String> = HashMap::new();
    for ep in folders
        .iter()
        .flat_map(|p| &p.episodes)
        .filter(|e| e.tagged)
    {
        if let Some(a) = &ep.artist {
            spelling.entry(normalize(a)).or_insert_with(|| a.clone());
        }
    }
    for ep in folders
        .iter_mut()
        .flat_map(|p| &mut p.episodes)
        .filter(|e| !e.tagged)
    {
        if let Some(a) = &mut ep.artist
            && let Some(s) = spelling.get(&normalize(a))
        {
            a.clone_from(s);
        }
    }
}

/// Makes untagged episodes look like tagged episodes of the same podcast.
///
/// A title parsed from a file name is `<podcast> <tail>` (`tails` maps an episode
/// path to its tail). If tagged episodes of the podcast start their titles with only
/// the last words of the podcast name (or none of it), the parsed title is cut the
/// same way: with tags like `Top 2014 Mega Podcast #1` for podcast `Kiss FM Top`,
/// `Kiss FM Top 2016 Mega Podcast 100` becomes `Top 2016 Mega Podcast 100`.
/// A parsed title that is just the podcast name (no tail) gets the tagged title
/// shared by several episodes, if any (`BOGOF` for `Buy One Get One Free`).
/// An untagged episode without an artist gets the most common tagged artist.
/// Podcasts without tagged episodes are left as is.
fn match_tagged_siblings(folders: &mut [Folder], tails: &HashMap<String, String>) {
    struct Style {
        /// Podcast words that start a title.
        kept: Vec<String>,
        /// A title shared by several tagged episodes.
        common_title: Option<String>,
        artist: Option<String>,
    }
    // normalized podcast → style of its tagged episodes
    let mut styles: HashMap<String, Style> = HashMap::new();
    let mut tagged: HashMap<String, (String, Vec<&Episode>)> = HashMap::new();
    for ep in folders
        .iter()
        .flat_map(|p| &p.episodes)
        .filter(|e| e.tagged)
    {
        if let Some(podcast) = &ep.podcast {
            tagged
                .entry(normalize(podcast))
                .or_insert_with(|| (podcast.clone(), Vec::new()))
                .1
                .push(ep);
        }
    }
    for (key, (podcast, eps)) in tagged {
        let words: Vec<&str> = podcast.split_whitespace().collect();
        let skip = most_common(eps.iter().map(|e| {
            let title = normalize(&e.title);
            (0..words.len())
                .find(|&i| title.starts_with(&normalize(&words[i..].concat())))
                .unwrap_or(words.len())
        }))
        .map_or(0, |(skip, _)| skip);
        let style = Style {
            kept: words[skip..].iter().map(|w| (*w).to_owned()).collect(),
            common_title: most_common(eps.iter().map(|e| e.title.clone()))
                .filter(|(_, n)| *n >= 2)
                .map(|(t, _)| t),
            artist: most_common(eps.iter().filter_map(|e| e.artist.clone())).map(|(a, _)| a),
        };
        styles.insert(key, style);
    }

    for ep in folders
        .iter_mut()
        .flat_map(|p| &mut p.episodes)
        .filter(|e| !e.tagged)
    {
        let Some(podcast) = ep.podcast.as_deref() else {
            continue;
        };
        let Some(style) = styles.get(&normalize(podcast)) else {
            continue;
        };
        if let Some(tail) = tails.get(&ep.path) {
            ep.title = style
                .kept
                .iter()
                .map(String::as_str)
                .chain([tail.as_str()])
                .collect::<Vec<_>>()
                .join(" ");
        } else if normalize(&ep.title) == normalize(podcast)
            && let Some(t) = &style.common_title
        {
            ep.title.clone_from(t);
        }
        if ep.artist.is_none() {
            ep.artist.clone_from(&style.artist);
        }
    }
}

/// Makes the episodes of one podcast agree with each other (tags of the same show
/// are often written differently):
/// 1. artist renames from the rules (`[[artist]]`: typos such as "Mordax Dastards");
/// 2. an artist / title split in the wrong place ("MORDAX" + "Bastards ZEBRA") is
///    replaced by the most common pair when both read the same as one text;
/// 3. artists and titles that differ only in case or punctuation take the most common
///    spelling ("Mordax Bastards" → "MORDAX Bastards", "Zebra" → "ZEBRA").
fn unify_within_podcasts(folders: &mut [Folder], rules: &PodcastRules) {
    for ep in folders.iter_mut().flat_map(|f| &mut f.episodes) {
        if let Some(a) = ep.artist.as_deref().and_then(|a| rules.artist(a)) {
            ep.artist = Some(a.to_owned());
        }
    }

    // normalized podcast → the episodes' (artist, title)
    let mut groups: HashMap<String, Vec<(Option<String>, String)>> = HashMap::new();
    for ep in folders.iter().flat_map(|f| &f.episodes) {
        if let Some(p) = &ep.podcast {
            groups
                .entry(normalize(p))
                .or_default()
                .push((ep.artist.clone(), ep.title.clone()));
        }
    }
    let joined =
        |a: &Option<String>, t: &str| normalize(&format!("{} {t}", a.as_deref().unwrap_or("")));
    let mut common_pair: HashMap<String, (Option<String>, String)> = HashMap::new();
    let mut spelling: HashMap<(String, String), String> = HashMap::new(); // (podcast, normalized) → text
    for (key, pairs) in &groups {
        if let Some((pair, n)) = most_common(pairs.iter().cloned())
            && n >= 2
        {
            common_pair.insert(key.clone(), pair);
        }
    }
    for ep in folders.iter_mut().flat_map(|f| &mut f.episodes) {
        let Some(key) = ep.podcast.as_deref().map(normalize) else {
            continue;
        };
        if let Some((a, t)) = common_pair.get(&key)
            && (ep.artist.as_ref(), &ep.title) != (a.as_ref(), t)
            && joined(&ep.artist, &ep.title) == joined(a, t)
        {
            ep.artist.clone_from(a);
            ep.title.clone_from(t);
        }
    }
    // spellings, counted after the repairs above
    let mut texts: HashMap<String, Vec<String>> = HashMap::new();
    for ep in folders.iter().flat_map(|f| &f.episodes) {
        if let Some(key) = ep.podcast.as_deref().map(normalize) {
            let v = texts.entry(key).or_default();
            v.extend(ep.artist.clone());
            v.push(ep.title.clone());
        }
    }
    for (key, words) in texts {
        let mut by_norm: HashMap<String, Vec<String>> = HashMap::new();
        for w in words {
            by_norm.entry(normalize(&w)).or_default().push(w);
        }
        for (norm, variants) in by_norm {
            if let Some((best, _)) = most_common(variants.into_iter()) {
                spelling.insert((key.clone(), norm), best);
            }
        }
    }
    for ep in folders.iter_mut().flat_map(|f| &mut f.episodes) {
        let Some(key) = ep.podcast.as_deref().map(normalize) else {
            continue;
        };
        if let Some(a) = &mut ep.artist
            && let Some(s) = spelling.get(&(key.clone(), normalize(a)))
        {
            a.clone_from(s);
        }
        if let Some(s) = spelling.get(&(key, normalize(&ep.title))) {
            ep.title.clone_from(s);
        }
    }
}

/// The most frequent item and its count; on a tie, the one seen first.
fn most_common<T: PartialEq>(items: impl Iterator<Item = T>) -> Option<(T, usize)> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for item in items {
        match counts.iter_mut().find(|(x, _)| *x == item) {
            Some((_, n)) => *n += 1,
            None => counts.push((item, 1)),
        }
    }
    let max = counts.iter().map(|(_, n)| *n).max()?;
    counts.into_iter().find(|(_, n)| *n == max)
}

fn scan_folder(
    path: &Path,
    dir: &str,
    base_url: &str,
    rules: &PodcastRules,
    scanned: &mut Files,
) -> Result<Vec<Episode>> {
    let mut files = Vec::new();
    let mut skipped = 0usize;
    for entry in
        fs::read_dir(path).with_context(|| format!("не удалось прочитать {}", path.display()))?
    {
        let entry = entry?;
        let ft = entry.file_type()?;
        let name = match entry.file_name().into_string() {
            Ok(n) => n,
            Err(n) => {
                warn(&format!("{dir}: пропущен файл с не-UTF-8 именем: {n:?}"));
                continue;
            }
        };
        if name.starts_with('.') {
            continue;
        }
        if ft.is_dir() {
            warn(&format!(
                "{dir}/{name}: вложенные папки не поддерживаются, пропущено"
            ));
            continue;
        }
        if !ft.is_file() || !is_audio(&name) {
            skipped += 1;
            continue;
        }
        let m = entry.metadata()?;
        files.push((name, m.len(), mtime(&m)));
    }
    if skipped > 0 {
        warn(&format!("{dir}: пропущено не-аудио: {skipped}"));
    }
    files.sort();

    let list: Vec<_> = files
        .into_iter()
        .map(|(name, size, mtime)| {
            let rel = format!("{dir}/{name}");
            (path.join(&name), name, rel, size, mtime)
        })
        .collect();
    read_ahead(scanned, &list, base_url, rules);
    let mut episodes = Vec::with_capacity(list.len());
    for (file, name, rel, size, mtime) in list {
        if let Some((ep, _)) =
            cached_episode(scanned, &file, &name, &rel, size, mtime, base_url, rules)
        {
            episodes.push(ep);
        }
    }
    Ok(episodes)
}

/// [`episode`], from the last scan's cache if the file is as it was then (size and time of
/// change); what it reads goes into the new cache. A file that failed is not kept: the
/// next scan tries it again. When the file came is asked of the file each time, not kept in
/// the cache's episode: an older cache serves as it is.
#[allow(clippy::too_many_arguments)]
fn cached_episode(
    files: &mut Files,
    file: &Path,
    name: &str,
    rel: &str,
    size: u64,
    mtime: Option<(u64, u32)>,
    base_url: &str,
    rules: &PodcastRules,
) -> Option<(Episode, Option<String>)> {
    if rel.contains(REJECTED) {
        warn(&format!(
            "{rel}: в пути # ? % ; или \\ — в ссылке они кодируются (%23 …), \
             такие пути Ingress отклоняет (400): на сайте файл не сыграет"
        ));
    }
    set_progress(|p| p.files += 1);
    files.met += 1;
    if let Some(c) = files
        .old
        .remove(rel)
        .filter(|c| c.size == size && Some(c.mtime) == mtime)
    {
        if let Some(tail) = &c.tail {
            files.tails.insert(rel.to_owned(), tail.clone());
        }
        let mut got = (c.episode.clone(), c.album_artist.clone());
        got.0.added = mtime.map(|m| m.0);
        files.new.insert(rel.to_owned(), c);
        return Some(got);
    }
    files.read += 1;
    set_progress(|p| {
        p.read += 1;
        rel.clone_into(&mut p.current);
        p.since = Some(std::time::Instant::now());
    });
    let got = match files.ahead.remove(rel) {
        Some(a) => {
            files.tails.extend(a.tails);
            FAILED.set(FAILED.get() + a.failed);
            a.got
        }
        None => episode(file, name, rel, size, base_url, rules, &mut files.tails),
    };
    set_progress(|p| p.since = None);
    let mut got = got?;
    if let Some(mtime) = mtime {
        let c = Cached {
            size,
            mtime,
            episode: got.0.clone(),
            album_artist: got.1.clone(),
            tail: files.tails.get(rel).cloned(),
        };
        files.new.insert(rel.to_owned(), c);
        got.0.added = Some(mtime.0);
    }
    Some(got)
}

/// A file as an episode, by its kind: a tracker module, FLAC or DSF, MP3. With it, the
/// album artist its tags name (FLAC, DSF). `None`: it could not be read (said why).
fn episode(
    file: &Path,
    name: &str,
    rel: &str,
    size: u64,
    base_url: &str,
    rules: &PodcastRules,
    tails: &mut HashMap<String, String>,
) -> Option<(Episode, Option<String>)> {
    if tracker::is_module(name) {
        return module_episode(file, name, rel, size, base_url, rules).map(|e| (e, None));
    }
    match crate::catalog::kind_of(name) {
        Some(kind @ ("flac" | "dsd")) => lossless_episode(file, kind, name, rel, size, base_url),
        Some(kind @ ("wav" | "ogg" | "aac" | "vgm" | "midi")) => {
            stream_episode(file, kind, name, rel, size, base_url)
        }
        _ => mp3_episode(file, name, rel, size, base_url, rules, tails).map(|e| (e, None)),
    }
}

/// An MP3 file as an episode: its ID3 tag, its first MPEG frame.
fn mp3_episode(
    file: &Path,
    name: &str,
    rel: &str,
    size: u64,
    base_url: &str,
    rules: &PodcastRules,
    tails: &mut HashMap<String, String>,
) -> Option<Episode> {
    let head = match mpeg::Head::read(file) {
        Ok(h) => h,
        Err(e) => {
            failed_read(rel, &e);
            return None;
        }
    };
    let tag = if head.tag_too_big {
        warn(&format!(
            "{rel}: ID3-тег больше {} МБ, теги не читаются",
            mpeg::MAX_TAG >> 20
        ));
        None
    } else {
        read_tag(&head.bytes, rel)
    };
    let probe = head.probe(size);
    if probe.is_none() {
        warn(&format!("{rel}: не найден MPEG-заголовок"));
    }
    let tag_artist = tag.as_ref().and_then(|t| t.artist()).and_then(clean);
    // A title tag without an artist tag is not trusted: such tags hold station
    // codes ("2015-075 PARTYFON RADIO"); the file name then gives both.
    let tag_title = tag
        .as_ref()
        .and_then(|t| t.title())
        .and_then(clean)
        .filter(|_| tag_artist.is_some());
    let album = tag.as_ref().and_then(|t| t.album()).and_then(clean);
    let podcast = rules.resolve(name, album.as_deref());
    let tagged = tag_title.is_some();
    // No title tag: artist and title come from the file name.
    // An artist from the tag, if present, wins over the parsed one.
    let (title, artist) = match tag_title {
        Some(t) => (t, tag_artist),
        None => {
            let parsed = filename::parse(stem(name), podcast.as_deref(), rules);
            let title = clean(&parsed.title).unwrap_or_else(|| name.to_owned());
            if let Some(tail) = parsed.tail.as_deref().and_then(clean) {
                tails.insert(rel.to_owned(), tail);
            }
            (
                title,
                tag_artist.or(parsed.artist.as_deref().and_then(clean)),
            )
        }
    };
    Some(Episode {
        title,
        artist,
        podcast,
        album,
        duration_secs: probe.as_ref().and_then(|p| p.duration_secs).or_else(|| {
            tag.as_ref()
                .and_then(|t| t.duration())
                .and_then(|ms| plausible_duration(ms, size))
        }),
        audio: probe.map(|p| p.info),
        module: None,
        date: filename::date(stem(name)),
        size,
        url: format!("{base_url}/{}", encode_path(rel)),
        path: rel.to_owned(),
        tagged,
        cover: None,
        added: None,
        lossless: None,
        stream: None,
    })
}

/// A FLAC or DSF file as an episode: title, artist and album from its tags (else the
/// file name is the title); no podcast. With it, the album artist of the tags.
fn lossless_episode(
    file: &Path,
    kind: &str,
    name: &str,
    rel: &str,
    size: u64,
    base_url: &str,
) -> Option<(Episode, Option<String>)> {
    let probe = fs::File::open(file)
        .map_err(anyhow::Error::from)
        .and_then(|f| {
            let mut f = std::io::BufReader::with_capacity(16 << 10, f);
            if kind == "flac" {
                lossless::flac(&mut f)
            } else if name.to_ascii_lowercase().ends_with(".dff") {
                lossless::dff(&mut f)
            } else {
                lossless::dsf(&mut f)
            }
        });
    let p = match probe {
        Ok(p) => p,
        Err(e) => {
            failed_read(rel, &format!("{e:#}"));
            return None;
        }
    };
    let title = p.tags.title.as_deref().and_then(clean);
    let tagged = title.is_some();
    let episode = Episode {
        title: title.unwrap_or_else(|| clean(stem(name)).unwrap_or_else(|| name.to_owned())),
        artist: p.tags.artist.as_deref().and_then(clean),
        album: p.tags.album.as_deref().and_then(clean),
        podcast: None,
        duration_secs: p.duration_secs,
        date: None,
        audio: None,
        module: None,
        lossless: Some(p.info),
        stream: None,
        size,
        url: format!("{base_url}/{}", encode_path(rel)),
        path: rel.to_owned(),
        tagged,
        cover: None,
        added: None,
    };
    Some((episode, p.tags.album_artist.as_deref().and_then(clean)))
}

/// A WAV, Ogg, AAC, VGM or MIDI file as an episode (see [`stream`]): as a FLAC file,
/// title, artist and album from its tags, else the file name is the title.
fn stream_episode(
    file: &Path,
    kind: &str,
    name: &str,
    rel: &str,
    size: u64,
    base_url: &str,
) -> Option<(Episode, Option<String>)> {
    let synth = matches!(kind, "vgm" | "midi");
    if synth && size > stream::MAX_SYNTH {
        warn(&format!(
            "{rel}: больше {} МБ, пропущено",
            stream::MAX_SYNTH >> 20
        ));
        return None;
    }
    let probe = (|| -> anyhow::Result<stream::Probe> {
        if synth {
            let bytes = fs::read(file)?;
            return match kind {
                "midi" => stream::midi(&bytes),
                _ if bytes.starts_with(&[0x1f, 0x8b]) => stream::vgm(&stream::gunzip(&bytes)?),
                _ => stream::vgm(&bytes),
            };
        }
        let mut f = std::io::BufReader::with_capacity(16 << 10, fs::File::open(file)?);
        match kind {
            "wav" => stream::wav(&mut f, size),
            "ogg" => stream::ogg(&mut f, size),
            _ => stream::aac(&mut f, size),
        }
    })();
    let p = match probe {
        Ok(p) => p,
        Err(e) => {
            failed_read(rel, &format!("{e:#}"));
            return None;
        }
    };
    let title = p.tags.title.as_deref().and_then(clean);
    let tagged = title.is_some();
    let episode = Episode {
        title: title.unwrap_or_else(|| clean(stem(name)).unwrap_or_else(|| name.to_owned())),
        artist: p.tags.artist.as_deref().and_then(clean),
        album: p.tags.album.as_deref().and_then(clean),
        podcast: None,
        duration_secs: p.duration_secs,
        date: None,
        audio: None,
        module: None,
        lossless: p.lossless,
        stream: p.stream,
        size,
        url: format!("{base_url}/{}", encode_path(rel)),
        path: rel.to_owned(),
        tagged,
        cover: None,
        added: None,
    };
    Some((episode, p.tags.album_artist.as_deref().and_then(clean)))
}

/// A tracker module as an episode. The title is the song name from the module's
/// header; without one (or with one that is the file name again), artist and title
/// come from the file name as for an untagged MP3. The podcast: from the file name
/// rules only (a module has no album).
fn module_episode(
    file: &Path,
    name: &str,
    rel: &str,
    size: u64,
    base_url: &str,
    rules: &PodcastRules,
) -> Option<Episode> {
    if size > tracker::MAX_SIZE {
        warn(&format!(
            "{rel}: больше {} МБ, пропущено",
            tracker::MAX_SIZE >> 20
        ));
        return None;
    }
    let bytes = match fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            failed_read(rel, &e);
            return None;
        }
    };
    let Some(probe) = tracker::probe(&bytes, name) else {
        warn(&format!("{rel}: не трекерный модуль, пропущено"));
        return None;
    };
    let podcast = rules.resolve(name, None);
    let song = clean(&probe.name).filter(|t| normalize(t) != normalize(stem(name)));
    let author = probe.author.as_deref().and_then(clean);
    let (title, artist, tagged) = match song {
        Some(t) => (t, author, true),
        None => {
            let parsed = filename::parse(stem(name), podcast.as_deref(), rules);
            let title = clean(&parsed.title).unwrap_or_else(|| name.to_owned());
            let artist = parsed.artist.as_deref().and_then(clean).or(author);
            (title, artist, false)
        }
    };
    Some(Episode {
        title,
        artist,
        album: None,
        podcast,
        duration_secs: probe.duration_secs,
        date: filename::date(stem(name)),
        audio: None,
        module: Some(probe.info),
        size,
        url: format!("{base_url}/{}", encode_path(rel)),
        path: rel.to_owned(),
        tagged,
        cover: None,
        added: None,
        lossless: None,
        stream: None,
    })
}

/// Reads the ID3v2 tag. For a partially corrupted tag, takes whatever could be read.
fn read_tag(head: &[u8], rel: &str) -> Option<id3::Tag> {
    match id3::Tag::read_from2(std::io::Cursor::new(head)) {
        Ok(tag) => Some(tag),
        Err(e) if matches!(e.kind, id3::ErrorKind::NoTag) => None,
        Err(e) => {
            warn(&format!("{rel}: ошибка чтения тега: {e}"));
            e.partial_tag
        }
    }
}

/// Plausible range of the average bitrate, kbit/s, used to check TLEN.
const BITRATE_KBPS: std::ops::RangeInclusive<u64> = 24..=512;

/// Converts TLEN (milliseconds) to seconds, dropping obviously wrong
/// values: some encoders write a garbage constant into TLEN
/// (e.g. 97392000 ms ≈ 27 h). We check that the average bitrate
/// computed from the file size is plausible.
fn plausible_duration(ms: u32, size: u64) -> Option<u64> {
    let secs = (u64::from(ms) + 500) / 1000;
    if secs == 0 {
        return None;
    }
    let kbps = size * 8 / secs / 1000;
    BITRATE_KBPS.contains(&kbps).then_some(secs)
}

fn is_audio(name: &str) -> bool {
    crate::catalog::kind_of(name).is_some()
}

fn stem(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

fn warn(msg: &str) {
    qlog::warn!("{msg}");
}

/// A file that could not be read: said, and counted (see [`check_root`]).
fn failed_read(rel: &str, e: &dyn std::fmt::Display) {
    warn(&format!("{rel}: не удалось прочитать, пропущено: {e}"));
    set_progress(|p| p.failed += 1);
    FAILED.set(FAILED.get() + 1);
}

/// Fewer unreadable files than this in a library are just broken files.
const FAILED_FEW: usize = 3;

/// A library after its scan, against the last one: none of its files found though the
/// last scan had some, or most of those read failing, is a volume that is not there (an
/// rclone mount whose remote is down lists nothing or fails every read), not a library
/// emptied. The scan stops then: the last build and its cache stay as they are (a build
/// from it would take the library's pages off the site). `allow_empty`: an administrator
/// asked for this scan and means it.
fn check_root(prefix: &str, p: &Count, had: usize, allow_empty: bool) -> Result<()> {
    if allow_empty {
        return Ok(());
    }
    if p.files == 0 && had > 0 {
        anyhow::bail!(
            "медиатека {prefix}: файлов нет, а в прошлый раз было {had} — том не смонтирован \
             или недоступен? Сайт остаётся прежним; если медиатеку опустошили намеренно — \
             «Пересканировать» в админке (или --allow-empty)"
        );
    }
    if p.failed >= FAILED_FEW && p.failed * 2 > p.read {
        anyhow::bail!(
            "медиатека {prefix}: не прочитано {} файлов из {} — том недоступен? Сайт \
             остаётся прежним",
            p.failed,
            p.read
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_sanity() {
        // 2 hours at 128 kbit/s ≈ 115 MB is plausible.
        assert_eq!(plausible_duration(7_200_000, 115_200_000), Some(7200));
        // Garbage TLEN from real files: 27 h for 82 MB (~7 kbit/s).
        assert_eq!(plausible_duration(97_392_000, 82_000_000), None);
        assert_eq!(plausible_duration(0, 1000), None);
    }

    fn ep(path: &str, podcast: &str, title: &str, artist: Option<&str>, tagged: bool) -> Episode {
        Episode {
            title: title.to_owned(),
            artist: artist.map(str::to_owned),
            album: None,
            podcast: Some(podcast.to_owned()),
            duration_secs: None,
            audio: None,
            module: None,
            lossless: None,
            stream: None,
            date: None,
            size: 0,
            path: path.to_owned(),
            url: String::new(),
            tagged,
            cover: None,
            added: None,
        }
    }

    fn folder(episodes: Vec<Episode>) -> Vec<Folder> {
        vec![Folder {
            slug: "p".into(),
            title: "P".into(),
            dir: "P".into(),
            playlist: String::new(),
            total_duration_secs: 0,
            episodes,
            group: None,
        }]
    }

    #[test]
    fn untagged_titles_follow_tagged_siblings() {
        let mut p = folder(vec![
            ep(
                "a",
                "Kiss FM Top",
                "Top 2014 Mega Podcast #1",
                Some("KISSFM"),
                true,
            ),
            ep(
                "b",
                "Kiss FM Top",
                "Top 2014 Mega Podcast #2",
                Some("KISSFM"),
                true,
            ),
            ep(
                "c",
                "Kiss FM Top",
                "Kiss FM Top 2016 Mega Podcast 100",
                None,
                false,
            ),
            // No tagged siblings: left as is.
            ep(
                "d",
                "Kiss FM Dance Marafon",
                "Kiss FM Dance Marafon 2003",
                None,
                false,
            ),
            // An artist parsed from the file name is kept.
            ep(
                "e",
                "Kiss FM Top",
                "Kiss FM Top 2017",
                Some("Someone"),
                false,
            ),
        ]);
        let tails = [("c", "2016 Mega Podcast 100"), ("d", "2003"), ("e", "2017")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into();
        match_tagged_siblings(&mut p, &tails);
        let got: Vec<_> = p[0].episodes[2..]
            .iter()
            .map(|e| (e.artist.as_deref(), e.title.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Some("KISSFM"), "Top 2016 Mega Podcast 100"),
                (None, "Kiss FM Dance Marafon 2003"),
                (Some("Someone"), "Top 2017"),
            ]
        );
    }

    #[test]
    fn bare_podcast_title_takes_common_tagged_title() {
        let bogof = "Buy One Get One Free";
        let mut p = folder(vec![
            ep("a", bogof, "BOGOF", Some(bogof), true),
            ep("b", bogof, "BOGOF", Some(bogof), true),
            ep("c", bogof, bogof, None, false),
            ep("d", bogof, bogof, Some("Jalsomino Ml Key"), false),
        ]);
        match_tagged_siblings(&mut p, &HashMap::new());
        let got: Vec<_> = p[0].episodes[2..]
            .iter()
            .map(|e| (e.artist.as_deref(), e.title.as_str()))
            .collect();
        assert_eq!(
            got,
            [(Some(bogof), "BOGOF"), (Some("Jalsomino Ml Key"), "BOGOF")]
        );
    }

    #[test]
    fn episodes_of_a_podcast_agree() {
        let z = "Zebra";
        let mut p = folder(vec![
            ep("a", z, "ZEBRA", Some("MORDAX Bastards"), true),
            ep("b", z, "ZEBRA", Some("MORDAX Bastards"), true),
            ep("c", z, "Bastards ZEBRA", Some("MORDAX"), true),
            ep("d", z, "Zebra", Some("Mordax Bastards"), true),
            ep("e", z, "Zebra", Some("Mordax Dastards"), true),
            ep("f", z, "ZEBRA Mix Show", Some("MORDAX Bastards"), true),
        ]);
        let rules = PodcastRules::parse(
            "[[artist]]\nname = \"MORDAX Bastards\"\ntags = [\"Mordax Dastards\"]",
        )
        .unwrap();
        unify_within_podcasts(&mut p, &rules);
        let got: Vec<_> = p[0]
            .episodes
            .iter()
            .map(|e| format!("{} — {}", e.artist.as_deref().unwrap_or(""), e.title))
            .collect();
        let zebra = "MORDAX Bastards — ZEBRA";
        assert_eq!(
            got,
            [
                zebra,
                zebra,
                zebra,
                zebra,
                zebra,
                "MORDAX Bastards — ZEBRA Mix Show"
            ]
        );
    }

    #[test]
    fn full_podcast_name_in_tags_is_kept() {
        let mut p = folder(vec![
            ep(
                "a",
                "Preview",
                "Preview Radioshow 19",
                Some("Dj Lutique"),
                true,
            ),
            ep(
                "b",
                "Preview",
                "Preview Radioshow 20",
                Some("Dj Lutique"),
                false,
            ),
        ]);
        let tails = [("b".to_owned(), "Radioshow 20".to_owned())].into();
        match_tagged_siblings(&mut p, &tails);
        assert_eq!(p[0].episodes[1].title, "Preview Radioshow 20");
    }

    /// A folder of folders (a collection): each of them a folder of the site, not an
    /// artist; a folder with files: one folder, its name the artist (in such a library).
    #[test]
    fn folders_of_folders() {
        let dir = std::env::temp_dir().join(format!("podscan-nested-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for f in ["Coll/Disk1/a.mp3", "Coll/Disk2/b.mp3", "Artist/c.mp3"] {
            let p = dir.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, [0u8; 64]).unwrap();
        }
        let root = Root {
            prefix: "ay",
            dir: &dir,
            artist_folders: true,
            albums: false,
        };
        let rules = PodcastRules::default();
        let folders = scan(&[root], "http://x", &rules).unwrap();
        let got: Vec<(&str, &str)> = folders
            .iter()
            .map(|f| (f.title.as_str(), f.dir.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("Artist", "Artist"),
                ("Disk1", "Coll/Disk1"),
                ("Disk2", "Coll/Disk2")
            ]
        );
        assert_eq!(folders[0].episodes[0].artist.as_deref(), Some("Artist"));
        assert_eq!(folders[1].episodes[0].path, "ay/Coll/Disk1/a.mp3");
        assert_ne!(folders[1].episodes[0].artist.as_deref(), Some("Disk1"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// An album library: albums at the top or under an artist, discs merged into their
    /// album in order, the title "artist — album" from the tags.
    #[test]
    fn albums_and_their_discs() {
        use crate::lossless::tests::flac_file;
        let dir = std::env::temp_dir().join(format!("podscan-albums-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let files: [(&str, &[&str]); 6] = [
            (
                "Band/Live/CD2/01.flac",
                &["TITLE=Encore", "ARTIST=Band", "ALBUM=Live"],
            ),
            (
                "Band/Live/CD1/01.flac",
                &["TITLE=Intro", "ARTIST=Band", "ALBUM=Live"],
            ),
            (
                "Band/Live/CD10/01.flac",
                &["TITLE=Last", "ARTIST=Band", "ALBUM=Live"],
            ),
            (
                "Mix/01.flac",
                &["TITLE=A", "ARTIST=X", "ALBUM=Mixes", "ALBUMARTIST=Various"],
            ),
            (
                "Mix/02.flac",
                &["TITLE=B", "ARTIST=Y", "ALBUM=Mixes", "ALBUMARTIST=Various"],
            ),
            ("Untagged Album/01 Song.flac", &[]),
        ];
        for (f, tags) in files {
            let p = dir.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, flac_file(10, tags)).unwrap();
        }
        fs::write(dir.join("Mix/cover.jpg"), b"x").unwrap();
        let root = Root {
            prefix: "lib/x",
            dir: &dir,
            artist_folders: false,
            albums: true,
        };
        let folders = scan(&[root], "http://x", &PodcastRules::default()).unwrap();
        let got: Vec<(&str, &str, usize)> = folders
            .iter()
            .map(|f| (f.title.as_str(), f.dir.as_str(), f.episodes.len()))
            .collect();
        assert_eq!(
            got,
            [
                ("Band — Live", "Band/Live", 3),
                ("Various — Mixes", "Mix", 2),
                ("Untagged Album", "Untagged Album", 1),
            ]
        );
        let live: Vec<&str> = folders[0]
            .episodes
            .iter()
            .map(|e| e.title.as_str())
            .collect();
        assert_eq!(live, ["Intro", "Encore", "Last"]);
        assert_eq!(folders[0].episodes[0].path, "lib/x/Band/Live/CD1/01.flac");
        assert_eq!(folders[0].total_duration_secs, 30);
        let l = folders[0].episodes[0].lossless.as_ref().unwrap();
        assert_eq!(
            (l.format.as_str(), l.sample_rate_hz, l.bits),
            ("FLAC", 44_100, 16)
        );
        assert!(
            folders
                .iter()
                .flat_map(|f| &f.episodes)
                .all(|e| e.podcast.is_none())
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The second scan reads nothing; a changed file is read again, a removed one leaves
    /// the cache; the result is the same as without the cache.
    #[test]
    fn the_cache_reads_only_changes() {
        use crate::lossless::tests::flac_file;
        let dir = std::env::temp_dir().join(format!("podscan-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (f, t) in [("A/B/1.flac", "TITLE=One"), ("A/B/2.flac", "TITLE=Two")] {
            let p = dir.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, flac_file(10, &[t, "ARTIST=A", "ALBUM=B"])).unwrap();
        }
        let root = || Root {
            prefix: "lib/x",
            dir: &dir,
            artist_folders: false,
            albums: true,
        };
        let rules = PodcastRules::default();
        let run = |cache| scan_cached(&[root()], "http://x", &rules, cache, false).unwrap();
        let (first, cache, read) = run(Cache::load(&dir.join("none"), "s"));
        assert_eq!((read, cache.len()), (2, 2));
        let file = dir.join("cache.json");
        cache.save(&file).unwrap();
        let (second, cache, read) = run(Cache::load(&file, "s"));
        assert_eq!((read, cache.len()), (0, 2));
        // when it came: known from the cache as from the file
        assert!(second[0].episodes.iter().all(|e| e.added.is_some()));
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        assert_eq!(
            Cache::load(&file, "other").len(),
            0,
            "another stamp: read all"
        );
        fs::write(dir.join("A/B/2.flac"), flac_file(20, &["TITLE=Two!"])).unwrap();
        fs::remove_file(dir.join("A/B/1.flac")).unwrap();
        let (third, cache, read) = run(cache);
        assert_eq!((read, cache.len()), (1, 1));
        assert_eq!(third[0].episodes[0].title, "Two!");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A library with no files left, though the last scan had some, stops the scan (a
    /// volume gone), unless an administrator asked; one that never had any does not.
    #[test]
    fn an_emptied_library_stops_the_scan() {
        use crate::lossless::tests::flac_file;
        let dir = std::env::temp_dir().join(format!("podscan-emptied-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("A/B/1.flac");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, flac_file(10, &["TITLE=One", "ARTIST=A", "ALBUM=B"])).unwrap();
        let root = || Root {
            prefix: "lib/x",
            dir: &dir,
            artist_folders: false,
            albums: true,
        };
        let rules = PodcastRules::default();
        let new = || Cache::load(&dir.join("none"), "s");
        let (_, cache, _) = scan_cached(&[root()], "http://x", &rules, new(), false).unwrap();
        assert_eq!(cache.len(), 1);
        let file = dir.join("cache.json");
        cache.save(&file).unwrap();
        fs::remove_dir_all(dir.join("A")).unwrap();
        let e = scan_cached(
            &[root()],
            "http://x",
            &rules,
            Cache::load(&file, "s"),
            false,
        )
        .unwrap_err();
        assert!(format!("{e:#}").contains("в прошлый раз было 1"), "{e:#}");
        let (folders, cache, _) =
            scan_cached(&[root()], "http://x", &rules, Cache::load(&file, "s"), true).unwrap();
        assert_eq!(
            (folders.len(), cache.len()),
            (0, 0),
            "asked for: taken as it is"
        );
        // an empty library that was empty before: nothing to say
        scan_cached(&[root()], "http://x", &rules, new(), false).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_files_stop_the_scan() {
        let count = |files, read, failed| Count {
            files,
            read,
            failed,
        };
        // a broken file or two is just that
        assert!(check_root("m", &count(10, 4, 2), 10, false).is_ok());
        // most of those read failing: the volume
        assert!(check_root("m", &count(10, 4, 3), 10, false).is_err());
        assert!(check_root("m", &count(100, 100, 40), 100, false).is_ok());
        assert!(check_root("m", &count(100, 100, 60), 100, false).is_err());
        assert!(check_root("m", &count(100, 100, 60), 100, true).is_ok());
        assert!(check_root("m", &count(0, 0, 0), 0, false).is_ok());
        assert!(check_root("m", &count(0, 0, 0), 5, false).is_err());
    }

    #[test]
    fn disc_folders() {
        for (name, n) in [
            ("CD1", 1),
            ("cd 02", 2),
            ("Disc 3", 3),
            ("Disk-4", 4),
            ("CD_10", 10),
        ] {
            assert_eq!(disc_number(name), Some(n), "{name}");
        }
        for name in ["CD", "Disco 1", "Live", "CD1 bonus", "1"] {
            assert_eq!(disc_number(name), None, "{name}");
        }
    }

    #[test]
    fn audio_ext() {
        assert!(is_audio("x.MP3"));
        assert!(!is_audio("index.html"));
        assert!(!is_audio("mp3"));
    }
}
