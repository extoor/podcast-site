//! Walking the media library and reading ID3 tags.
//!
//! Files are not read in full: `id3` reads only the tag header at the start
//! of the file (over rclone that is a few kilobytes, not the whole file).

use crate::catalog::{Episode, Folder};
use crate::filename;
use crate::lossless;
use crate::mpeg;
use crate::podcasts::{PodcastRules, normalize};
use crate::text::{clean, encode_path, slugify, unique_slug};
use crate::tracker;
use anyhow::{Context, Result};
use id3::TagLike;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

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
    let mut used_slugs = HashSet::new();
    let mut folders = Vec::new();
    let mut tails = HashMap::new();
    for root in roots {
        scan_root(
            root,
            base_url,
            rules,
            &mut used_slugs,
            &mut folders,
            &mut tails,
        )?;
    }
    unify_artist_spelling(&mut folders);
    match_tagged_siblings(&mut folders, &tails);
    unify_within_podcasts(&mut folders, rules);
    Ok(folders)
}

fn scan_root(
    root: &Root,
    base_url: &str,
    rules: &PodcastRules,
    used_slugs: &mut HashSet<String>,
    folders: &mut Vec<Folder>,
    tails: &mut HashMap<String, String>,
) -> Result<()> {
    if root.albums {
        return scan_albums(root, base_url, rules, used_slugs, folders);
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
                    root, &rel_dir, &sub, None, base_url, rules, used_slugs, folders, tails,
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
            root, &dir, &dir, artist, base_url, rules, used_slugs, folders, tails,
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
) -> Result<()> {
    let (_, dirs) = entries(root.dir)?;
    for dir in dirs {
        album_or_group(root, &dir, None, 1, base_url, rules, used_slugs, folders)?;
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
            root, dir, &discs, group, base_url, rules, used_slugs, folders,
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
        )?;
    }
    Ok(())
}

/// The number of a disc folder: `CD1`, `CD 02`, `Disc 3`, `Disk-4` (any case).
fn disc_number(name: &str) -> Option<u32> {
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
) -> Result<()> {
    let mut episodes = Vec::new();
    let mut album_artists = Vec::new();
    let mut tails = HashMap::new();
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
                files.push((name, entry.metadata()?.len()));
            }
        }
        files.sort();
        for (name, size) in files {
            let rel = format!("{}/{sub}/{name}", root.prefix);
            if let Some((mut ep, album_artist)) = episode(
                &path.join(&name),
                &name,
                &rel,
                size,
                base_url,
                rules,
                &mut tails,
            ) {
                // an album has no podcast, whatever its file names say
                ep.podcast = None;
                album_artists.extend(album_artist);
                episodes.push(ep);
            }
        }
    }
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
    tails: &mut HashMap<String, String>,
) -> Result<()> {
    let rel = format!("{}/{dir}", root.prefix);
    let mut episodes = scan_folder(&root.dir.join(dir), &rel, base_url, rules, tails)?;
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
    tails: &mut HashMap<String, String>,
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
        let size = entry.metadata()?.len();
        files.push((name, size));
    }
    if skipped > 0 {
        warn(&format!("{dir}: пропущено не-аудио: {skipped}"));
    }
    files.sort();

    let mut episodes = Vec::with_capacity(files.len());
    for (name, size) in files {
        let rel = format!("{dir}/{name}");
        if let Some((ep, _)) = episode(&path.join(&name), &name, &rel, size, base_url, rules, tails)
        {
            episodes.push(ep);
        }
    }
    Ok(episodes)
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
            warn(&format!("{rel}: не удалось прочитать, пропущено: {e}"));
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
        lossless: None,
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
            } else {
                lossless::dsf(&mut f)
            }
        });
    let p = match probe {
        Ok(p) => p,
        Err(e) => {
            warn(&format!("{rel}: не удалось прочитать, пропущено: {e:#}"));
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
        size,
        url: format!("{base_url}/{}", encode_path(rel)),
        path: rel.to_owned(),
        tagged,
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
            warn(&format!("{rel}: не удалось прочитать, пропущено: {e}"));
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
        lossless: None,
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
    eprintln!("предупреждение: {msg}");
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
            date: None,
            size: 0,
            path: path.to_owned(),
            url: String::new(),
            tagged,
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
