//! The whole scan: media library → playlists (`.m3u8` and `.m3u`) and `catalog.json`.
//! Used by the `podscan` CLI and by `sitegen --scan` (one command for a container).

use crate::catalog::{
    ADDED, Catalog, Episode, FORMAT_VERSION, Folder, LIBRARIES, Section, SectionDef, kind_of,
    library_id, library_of,
};
use crate::podcasts::{self, PodcastRules};
use crate::{m3u, scan};
use anyhow::{Context, Result, bail};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use store::Store;

/// What to scan and where to write.
#[derive(Debug, Clone)]
pub struct Options {
    /// Media root (one folder per top-level directory), served under `/media/`.
    pub media: Store,
    /// The tracker module library, laid out the same way, served under `/modules/`;
    /// left out if the directory is not there (not mounted).
    pub modules: Option<Store>,
    /// The ZX Spectrum (AY) music library, the same way, served under `/ay/`.
    pub ay: Option<Store>,
    /// Added libraries of albums (`--library <id>=<dir>`), under `lib/<id>/`: only in the
    /// sections that name them.
    pub libraries: Vec<(String, Store)>,
    /// Build directory: `catalog.json` and `playlists/` go there.
    pub out: PathBuf,
    /// Podcast rules (`podcasts.toml`); a missing file is not an error.
    pub rules: PathBuf,
    /// Site base URL for the playlists, without a trailing `/`.
    pub base_url: String,
    /// The site's sections (`catalog::presets()` unless an administrator changed them).
    pub sections: Vec<SectionDef>,
    /// A library with no files left (or most of them unreadable) is taken as it is,
    /// not as a volume gone (see `scan::scan_cached`): `--allow-empty`, the admin's
    /// rescan.
    pub allow_empty: bool,
    /// Each file's print too (`scan::prints`): for the site application's database.
    pub prints: bool,
}

/// Checks a base URL: http(s), no spaces or control characters; trailing `/` dropped.
pub fn base_url(url: &str) -> Result<String> {
    let url = url.trim_end_matches('/').to_owned();
    if !(url.starts_with("https://") || url.starts_with("http://"))
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        bail!("некорректный базовый URL: {url:?}");
    }
    Ok(url)
}

/// Scans the library, writes the playlists and `catalog.json`, returns the catalog.
pub fn run(o: &Options) -> Result<Catalog> {
    assemble(o, scan_folders(o)?)
}

/// Scans the libraries: their folders, every file the site serves in them.
pub fn scan_folders(o: &Options) -> Result<Vec<Folder>> {
    let rules = PodcastRules::load(&o.rules)?;
    check_libraries(&o.libraries)?;
    let mut roots = vec![scan::Root {
        prefix: "media",
        dir: &o.media,
        artist_folders: false,
        albums: false,
    }];
    // the other libraries: their folders are artists
    for (prefix, dir, what) in [
        ("modules", &o.modules, "модулей"),
        ("ay", &o.ay, "музыки ZX Spectrum"),
    ] {
        let Some(dir) = dir else { continue };
        if present(dir)? {
            roots.push(scan::Root {
                prefix,
                dir,
                artist_folders: true,
                albums: false,
            });
        } else {
            qlog::warn!("медиатеки {what} {dir} нет, пропущено");
        }
    }
    let prefixes: Vec<String> = o
        .libraries
        .iter()
        .map(|(id, _)| format!("{ADDED}/{id}"))
        .collect();
    for ((id, dir), prefix) in o.libraries.iter().zip(&prefixes) {
        if present(dir)? {
            roots.push(scan::Root {
                prefix,
                dir,
                artist_folders: false,
                albums: true,
            });
        } else {
            qlog::warn!("медиатеки {id} {dir} нет, пропущено");
        }
    }
    // the files read last time, as they were: only new and changed ones are read now
    let path = o.out.join(CACHE);
    let rules_text = fs::read(&o.rules).unwrap_or_default();
    let stamp = format!(
        "{FORMAT_VERSION} {:016x} {}",
        fnv1a(&rules_text),
        o.base_url
    );
    let cache = scan::Cache::load(&path, &stamp);
    let had = cache.len();
    let (mut folders, mut cache, read) =
        scan::scan_cached(&roots, &o.base_url, &rules, cache, o.allow_empty)?;
    qlog::info!(
        "файлов: {}, прочитано {read} (в кэше было {had})",
        cache.len()
    );
    if o.prints {
        scan::prints(&roots, &mut folders, &mut cache);
    }
    if let Err(e) = fs::create_dir_all(&o.out)
        .map_err(anyhow::Error::from)
        .and_then(|()| cache.save(&path))
    {
        // not fatal: the next scan reads everything again
        qlog::warn!("кэш скана не записан: {e:#}");
    }
    Ok(folders)
}

/// Whether a library's folder is there: not there (no such path: the library is not
/// mounted, it is left out) is not an error, but a path that cannot be looked at is (a
/// broken mount answers "transport endpoint is not connected"): the scan stops, rather
/// than build the site without that library. One in S3 is there: the scan itself finds
/// what is in it.
fn present(library: &Store) -> Result<bool> {
    let Some(dir) = library.on_disk() else {
        return Ok(true);
    };
    match fs::metadata(dir) {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(anyhow::Error::from(e).context(format!(
            "медиатека {library} недоступна (том не смонтирован?): сайт остаётся прежним"
        ))),
    }
}

/// The scan's cache in the build folder (the files read, for the next scan).
pub const CACHE: &str = "scan-cache.json";

/// FNV-1a, 64 bits: a cheap fingerprint (of the podcast rules).
fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| {
        (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Checks the added libraries: ids `[a-z0-9-]`, unique, none a built-in one's.
pub fn check_libraries(libraries: &[(String, Store)]) -> Result<()> {
    for (i, (id, _)) in libraries.iter().enumerate() {
        if !library_id(id) || LIBRARIES.contains(&id.as_str()) {
            bail!("некорректный id медиатеки: {id:?} (a–z, 0–9, -; не media, modules, ay)");
        }
        if libraries[..i].iter().any(|(o, _)| o == id) {
            bail!("медиатека {id:?} задана дважды");
        }
    }
    Ok(())
}

/// Where the libraries are, as the command line and the environment say it: a folder, or
/// `<remote>:<bucket>/<path>` of rclone's configuration file — S3, read directly.
pub struct Sources {
    media: String,
    modules: String,
    ay: String,
    added: Vec<String>,
    conf: Option<PathBuf>,
}

/// The parameters of [`Sources`], for the programs' help.
pub const SOURCES_HELP: &str = "\
  --media <МЕСТО>       медиатека подкастов (по умолчанию /media/podcasts); МЕСТО —
                        папка или <remote>:<бакет>/<путь> из rclone.conf: S3 напрямую,
                        и зашифрованный rclone crypt
  --modules <МЕСТО>     медиатека трекерных модулей, ссылки /modules/… (по умолчанию
                        /media/trackers; папки нет — пропускается)
  --ay <МЕСТО>          медиатека музыки ZX Spectrum (AY), ссылки /ay/… (по
                        умолчанию /media/ay; папки нет — пропускается)
  --library <ID>=<МЕСТО>
                        ещё медиатека альбомов, ссылки /lib/<ID>/… (можно несколько
                        раз; по умолчанию — строки ID=МЕСТО из $LIBRARIES); её файлы
                        только в разделах, где она указана
  --rclone-conf <ФАЙЛ>  rclone.conf с remote'ами медиатек в S3 (по умолчанию
                        $RCLONE_CONF): только чтение, в нём ключи";

impl Default for Sources {
    fn default() -> Self {
        Self {
            media: "/media/podcasts".into(),
            modules: "/media/trackers".into(),
            ay: "/media/ay".into(),
            added: Vec::new(),
            conf: std::env::var_os("RCLONE_CONF")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        }
    }
}

/// The libraries opened: `media`, `modules`, `ay`, the added ones by their ids.
pub type Libraries = (Store, Store, Store, Vec<(String, Store)>);

impl Sources {
    /// Takes a parameter if it is one of these.
    pub fn option(&mut self, name: &str, value: impl FnOnce() -> Result<String>) -> Result<bool> {
        match name {
            "--media" => self.media = value()?,
            "--modules" => self.modules = value()?,
            "--ay" => self.ay = value()?,
            "--library" => self.added.push(value()?),
            "--rclone-conf" => self.conf = Some(value()?.into()),
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn open(self) -> Result<Libraries> {
        let conf = store::Conf::load(self.conf.as_deref())?;
        let open = |at: &str| Store::parse(at, conf.as_ref());
        let mut added = self.added;
        if added.is_empty() {
            // a line each: a path may have spaces
            let env = std::env::var("LIBRARIES").unwrap_or_default();
            added = env
                .lines()
                .map(|l| l.trim().to_owned())
                .filter(|l| !l.is_empty())
                .collect();
        }
        let added = added
            .iter()
            .map(|v| {
                let (id, at) = parse_library(v)?;
                Ok((id.to_owned(), open(at)?))
            })
            .collect::<Result<Vec<_>>>()?;
        check_libraries(&added)?;
        Ok((
            open(&self.media)?,
            open(&self.modules)?,
            open(&self.ay)?,
            added,
        ))
    }
}

/// `<id>=<place>` of `--library`.
fn parse_library(v: &str) -> Result<(&str, &str)> {
    v.split_once('=')
        .filter(|(id, d)| library_id(id) && !d.is_empty())
        .with_context(|| format!("медиатека — <id>=<место> (id: a–z, 0–9, -), не {v:?}"))
}

/// The catalog from scanned folders and the sections (`o.sections`): writes the playlists
/// and `catalog.json`, removes those of sections no longer there. Cheap: no file is read,
/// so a changed section is on the site at once.
pub fn assemble(o: &Options, folders: Vec<Folder>) -> Result<Catalog> {
    let catalog = Catalog {
        format_version: FORMAT_VERSION,
        generated_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        base_url: o.base_url.clone(),
        sections: sections(folders, &o.sections),
    };

    // Every section's playlists in one tree, whoever may see them: opening, closing or
    // hiding a section moves nothing (the site application checks each request). The
    // private part of older builds goes.
    let old = o.out.join("private");
    if old.exists() {
        fs::remove_dir_all(&old)
            .with_context(|| format!("не удалось удалить {}", old.display()))?;
    }
    let playlists = playlists(&catalog);
    let mut keep: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let paths: Vec<&str> = o
        .sections
        .iter()
        .filter(|d| !d.local)
        .map(|d| d.path.as_str())
        .collect();
    let at = &o.out;
    remove_gone_sections(&at.join("playlists"), &paths)?;
    for path in &paths {
        for sub in ["", "dir", "podcast"] {
            let dir = at.join(format!("playlists/{path}{sub}"));
            fs::create_dir_all(&dir)
                .with_context(|| format!("не удалось создать {}", dir.display()))?;
            keep.insert(dir, HashSet::new());
        }
    }
    // Every playlist twice: `.m3u8` (the web) and `.m3u` (Gopher), the same text; each
    // with a gzip copy for the web (nginx sends it as it is).
    for (rel, text) in &playlists {
        let gz = crate::gz::gzip(text.as_bytes());
        for rel in [rel.clone(), m3u::m3u_path(rel)] {
            let path = at.join(&rel);
            write_atomic(&path, text.as_bytes())?;
            let mut names = vec![rel.clone()];
            if let Some(gz) = &gz {
                write_atomic(&at.join(format!("{rel}.gz")), gz)?;
                names.push(format!("{rel}.gz"));
            }
            for name in names {
                let path = at.join(name);
                if let (Some(dir), Some(name)) =
                    (path.parent(), path.file_name().and_then(|n| n.to_str()))
                {
                    keep.entry(dir.to_path_buf())
                        .or_default()
                        .insert(name.to_owned());
                }
            }
        }
    }
    for (dir, names) in &keep {
        remove_stale(dir, names)?;
    }

    let json = serde_json::to_vec_pretty(&catalog)?;
    write_atomic(&o.out.join("catalog.json"), &json)?;

    Ok(catalog)
}

/// The library of a folder, by its files' paths on the site ([`library_of`]).
fn library(f: &Folder) -> &str {
    f.episodes
        .first()
        .map(|e| library_of(&e.path))
        .unwrap_or_default()
}

/// Splits the scanned folders into the sections (`defs`, in their order; hidden ones too,
/// so showing one again is only a switch): each takes the files of its kinds from its
/// libraries and folders, so a folder can be in several. A section without episodes is left
/// out, except the root (`""`); the local one has none.
fn sections(folders: Vec<Folder>, defs: &[SectionDef]) -> Vec<Section> {
    let mut out = Vec::new();
    for d in defs {
        let path = d.path.as_str();
        let section = |folders, podcasts| Section {
            id: d.id.clone(),
            label: d.label.clone(),
            banner: d.banner.clone(),
            local: d.local,
            path: path.to_owned(),
            all_playlist: format!("playlists/{path}all.m3u8"),
            folders,
            podcasts,
            access: d.access,
            visible: d.visible,
            search: false,
        };
        if d.local {
            out.push(section(Vec::new(), Vec::new()));
            continue;
        }
        let mut mine: Vec<Folder> = folders
            .iter()
            .filter(|f| {
                let lib = library(f);
                // an added library only where it is named
                (if d.libraries.is_empty() {
                    LIBRARIES.contains(&lib)
                } else {
                    d.libraries.iter().any(|l| l == lib)
                }) && (d.folders.is_empty()
                    || d.folders.iter().any(|k| *k == format!("{lib}/{}", f.dir)))
            })
            .filter_map(|f| {
                let episodes: Vec<Episode> = f
                    .episodes
                    .iter()
                    .filter(|e| kind_of(&e.path).is_some_and(|k| d.kinds.iter().any(|x| x == k)))
                    .cloned()
                    .collect();
                (!episodes.is_empty()).then(|| Folder {
                    playlist: format!("playlists/{path}dir/{}.m3u8", f.slug),
                    total_duration_secs: episodes.iter().filter_map(|e| e.duration_secs).sum(),
                    episodes,
                    ..f.clone()
                })
            })
            .collect();
        if mine.is_empty() && !path.is_empty() {
            continue;
        }
        // A section without podcasts (shows) has only folders.
        let podcasts = if d.podcasts {
            let mut podcasts = podcasts::group(&mut mine);
            for p in &mut podcasts {
                p.playlist = format!("playlists/{path}podcast/{}.m3u8", p.slug);
            }
            podcasts
        } else {
            for ep in mine.iter_mut().flat_map(|f| &mut f.episodes) {
                ep.podcast = None;
            }
            Vec::new()
        };
        out.push(section(mine, podcasts));
    }
    out
}

/// Every playlist of the catalog's sections (the local one has none): its path
/// (`playlists/…m3u8`) and text.
pub fn playlists(catalog: &Catalog) -> Vec<(String, String)> {
    catalog
        .sections
        .iter()
        .flat_map(section_playlists)
        .collect()
}

/// A section's playlists (none for the local one): path (`playlists/…m3u8`) and text.
pub fn section_playlists(section: &Section) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if section.local {
        return out;
    }
    let all_episodes = || section.folders.iter().flat_map(|p| &p.episodes);
    let by_path: HashMap<&str, _> = all_episodes().map(|e| (e.path.as_str(), e)).collect();
    out.push((
        section.all_playlist.clone(),
        m3u::render("Все эпизоды", all_episodes()),
    ));
    for p in &section.folders {
        out.push((p.playlist.clone(), m3u::render(&p.title, &p.episodes)));
    }
    for a in &section.podcasts {
        let title = a.name.as_deref().unwrap_or("Без подкаста");
        // Paths come from this same section, so all of them are found.
        let eps = a
            .episodes
            .iter()
            .filter_map(|path| by_path.get(path.as_str()).copied());
        out.push((a.playlist.clone(), m3u::render(title, eps)));
    }
    out
}

/// Removes the playlist folders of sections no longer there: a subfolder of `playlists/`
/// that is neither a section's (`paths`) nor the root's own (`dir`, `podcast`).
fn remove_gone_sections(dir: &Path, paths: &[&str]) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let root_own = paths.contains(&"") && (name == "dir" || name == "podcast");
        if entry.file_type()?.is_dir() && !root_own && !paths.contains(&format!("{name}/").as_str())
        {
            fs::remove_dir_all(entry.path())
                .with_context(|| format!("не удалось удалить {}", entry.path().display()))?;
            qlog::info!("удалены плейлисты раздела, которого нет: {name}/");
        }
    }
    Ok(())
}

/// One line about the catalog for the log.
pub fn summary(catalog: &Catalog) -> String {
    let episodes = || catalog.episodes();
    let podcasts = || catalog.sections.iter().flat_map(|s| &s.podcasts);
    let no_podcast: usize = podcasts()
        .filter(|a| a.name.is_none())
        .map(|a| a.episodes.len())
        .sum();
    let sections: Vec<String> = catalog
        .sections
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s.id,
                s.folders.iter().map(|f| f.episodes.len()).sum::<usize>()
            )
        })
        .collect();
    format!(
        "разделов {} ({}), папок {}, подкастов {} (без подкаста: {no_podcast}), эпизодов {} (без тега названия: {}, без длительности: {})",
        catalog.sections.len(),
        sections.join(", "),
        catalog
            .sections
            .iter()
            .map(|s| s.folders.len())
            .sum::<usize>(),
        podcasts().filter(|a| a.name.is_some()).count(),
        episodes().count(),
        episodes().filter(|e| !e.tagged).count(),
        episodes().filter(|e| e.duration_secs.is_none()).count(),
    )
}

/// Writes to a temporary file next to `path` and renames it, so readers (servers)
/// never see a half-written file.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, data).with_context(|| format!("не удалось записать {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("не удалось переименовать в {}", path.display()))
}

/// Removes playlists of folders that are no longer in the catalog.
fn remove_stale(dir: &Path, keep: &HashSet<String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let playlist = [".m3u8", ".m3u", ".m3u8.gz", ".m3u.gz"]
            .iter()
            .any(|e| name.ends_with(e));
        if playlist && !keep.contains(name) {
            fs::remove_file(entry.path())
                .with_context(|| format!("не удалось удалить {}", entry.path().display()))?;
            qlog::info!("удалён устаревший плейлист: {name}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{check_sections, presets};

    fn ep(path: &str) -> Episode {
        Episode {
            title: path.to_owned(),
            artist: None,
            album: None,
            podcast: None,
            duration_secs: Some(60),
            date: None,
            audio: None,
            module: None,
            lossless: None,
            stream: None,
            size: 1,
            url: String::new(),
            path: path.to_owned(),
            tagged: false,
            cover: None,
            added: None,
            id: None,
            print: None,
        }
    }

    fn folder(slug: &str, paths: &[&str]) -> Folder {
        Folder {
            slug: slug.to_owned(),
            title: slug.to_owned(),
            dir: slug.to_owned(),
            playlist: String::new(),
            total_duration_secs: 0,
            episodes: paths.iter().map(|p| ep(p)).collect(),
            group: None,
            id: None,
        }
    }

    #[test]
    fn folders_split_by_kind() {
        let s = sections(
            vec![
                folder(
                    "mixed",
                    &["media/mixed/a.mp3", "media/mixed/b.XM", "media/mixed/c.mod"],
                ),
                folder("music", &["modules/music/d.it"]),
            ],
            &presets(),
        );
        let ids: Vec<&str> = s.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["mp3", "trackers", "local"]);
        assert!(s[2].local && s[2].folders.is_empty());
        assert_eq!(s[0].folders.len(), 1);
        assert_eq!(s[0].folders[0].episodes.len(), 1);
        assert_eq!(s[0].folders[0].playlist, "playlists/dir/mixed.m3u8");
        assert_eq!(s[0].all_playlist, "playlists/all.m3u8");
        let t = &s[1];
        assert_eq!(t.path, "trackers/");
        assert_eq!(t.folders.len(), 2);
        assert_eq!(t.folders[0].episodes.len(), 2);
        assert_eq!(t.folders[0].total_duration_secs, 120);
        assert_eq!(t.folders[0].playlist, "playlists/trackers/dir/mixed.m3u8");
        assert!(t.podcasts.is_empty(), "no podcasts among modules");
        assert_eq!(
            s[0].podcasts[0].playlist,
            "playlists/podcast/bez-podkasta.m3u8"
        );
        assert_eq!(t.all_playlist, "playlists/trackers/all.m3u8");
    }

    #[test]
    fn no_modules_no_trackers_section() {
        let s = sections(vec![folder("f", &["media/f/a.mp3"])], &presets());
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].id, "mp3");
        // the MP3 section stays even when empty: the site's root
        assert_eq!(
            sections(vec![folder("f", &["media/f/a.xm"])], &presets())[0].id,
            "mp3"
        );
    }

    #[test]
    fn sections_by_definition() {
        let lib = |l: &str, slug: &str, files: &[&str]| {
            let paths: Vec<String> = files.iter().map(|f| format!("{l}/{slug}/{f}")).collect();
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            folder(slug, &paths)
        };
        let folders = vec![
            lib("media", "kiss", &["a.mp3", "b.xm"]),
            lib("media", "other", &["c.mp3"]),
            lib("modules", "hoffman", &["d.mod", "e.pt3"]),
        ];
        let mut defs = presets();
        defs[2].visible = false; // ZX hidden
        defs.push(SectionDef {
            id: "kiss-all".into(),
            path: "kiss/".into(),
            label: "KISS".into(),
            banner: ["KISS".into(), "ALL".into()],
            local: false,
            kinds: vec!["mp3".into(), "trackers".into()],
            libraries: vec!["media".into()],
            folders: vec!["media/kiss".into()],
            podcasts: false,
            visible: true,
            access: Default::default(),
            users: Vec::new(),
        });
        assert_eq!(check_sections(&defs), Ok(()));
        let s = sections(folders, &defs);
        let ids: Vec<&str> = s.iter().map(|s| s.id.as_str()).collect();
        // the hidden one built too, marked
        assert_eq!(ids, ["mp3", "trackers", "zx", "local", "kiss-all"]);
        assert!(!s[2].visible && s[1].visible);
        let kiss = &s[4];
        assert_eq!((kiss.folders.len(), kiss.folders[0].episodes.len()), (1, 2));
        assert_eq!(kiss.folders[0].playlist, "playlists/kiss/dir/kiss.m3u8");
        assert!(kiss.podcasts.is_empty());
        assert_eq!(s[1].folders.len(), 2, "trackers: from both libraries");
    }

    /// An added library: only in a section that names it, never in the presets.
    #[test]
    fn added_libraries_only_where_named() {
        let folders = vec![
            folder("kiss", &["media/kiss/a.mp3"]),
            folder(
                "album",
                &["lib/hi/Band/Album/a.flac", "lib/hi/Band/Album/b.mp3"],
            ),
        ];
        let mut defs = presets();
        defs.push(SectionDef {
            id: "hi".into(),
            path: "hi/".into(),
            label: "HI".into(),
            banner: ["HI".into(), "RES".into()],
            local: false,
            kinds: vec!["flac".into(), "mp3".into()],
            libraries: vec!["hi".into()],
            folders: vec![],
            podcasts: false,
            visible: true,
            access: Default::default(),
            users: Vec::new(),
        });
        assert_eq!(check_sections(&defs), Ok(()));
        let s = sections(folders, &defs);
        let hi = s.iter().find(|s| s.id == "hi").unwrap();
        assert_eq!((hi.folders.len(), hi.folders[0].episodes.len()), (1, 2));
        let mp3 = &s[0];
        assert_eq!(mp3.folders.len(), 1);
        assert_eq!(
            mp3.folders[0].slug, "kiss",
            "the MP3 of an added library stays out"
        );
    }

    /// Closing or hiding a section moves none of its playlists: one tree for all; the
    /// private part of an older build goes.
    #[test]
    fn closing_a_section_moves_nothing() {
        let out = std::env::temp_dir().join(format!("podscan-private-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(out.join("private/playlists/trackers")).unwrap();
        let mut defs = presets();
        defs[1].access = crate::catalog::Access::Users;
        defs[2].visible = false;
        let o = Options {
            media: Store::folder(out.join("none")),
            modules: None,
            ay: None,
            libraries: Vec::new(),
            out: out.clone(),
            rules: out.join("none.toml"),
            base_url: "http://x".into(),
            sections: presets(),
            allow_empty: false,
            prints: false,
        };
        let folders = || {
            vec![
                folder("kiss", &["media/kiss/a.mp3"]),
                folder("hoff", &["modules/hoff/b.xm"]),
                folder("zx", &["ay/zx/c.pt3"]),
            ]
        };
        assemble(&o, folders()).unwrap();
        let hoff = out.join("playlists/trackers/dir/hoff.m3u8");
        let zx = out.join("playlists/zx/dir/zx.m3u8");
        assert!(hoff.exists() && zx.exists());
        let o = Options {
            sections: defs,
            allow_empty: false,
            ..o
        };
        let c = assemble(&o, folders()).unwrap();
        assert!(!c.sections[1].public() && !c.sections[2].public());
        assert!(!c.sections[2].visible, "a hidden section is built too");
        assert!(hoff.exists() && zx.exists());
        assert!(out.join("playlists/trackers/all.m3u").exists());
        assert!(out.join("playlists/dir/kiss.m3u8").exists());
        assert!(
            !out.join("private").exists(),
            "the old private part is gone"
        );
        fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn library_options() {
        assert_eq!(parse_library("hi=/x/y").unwrap(), ("hi", "/x/y"));
        for bad in ["hi", "=/x", "Hi=/x", "hi="] {
            assert!(parse_library(bad).is_err(), "{bad}");
        }
        let l = |id: &str| (id.to_owned(), Store::folder("/x"));
        assert!(check_libraries(&[l("a"), l("b")]).is_ok());
        assert!(check_libraries(&[l("a"), l("a")]).is_err());
        assert!(check_libraries(&[l("media")]).is_err());
    }

    #[test]
    fn section_checks() {
        let mut defs = presets();
        assert_eq!(check_sections(&defs), Ok(()));
        defs[1].path = "dir/".into();
        assert_eq!(check_sections(&defs), Err(("trackers".into(), "path")));
        defs[1].path = "zx/".into();
        assert_eq!(check_sections(&defs), Err(("zx".into(), "path-taken")));
        defs[1].path = "trackers/".into();
        defs[0].visible = false;
        assert_eq!(check_sections(&defs), Err(("mp3".into(), "root-hidden")));
        defs[0].visible = true;
        defs[0].access = crate::catalog::Access::SignedIn;
        assert_eq!(check_sections(&defs), Err(("mp3".into(), "root-hidden")));
        defs[0].access = crate::catalog::Access::All;
        defs[1].kinds = vec!["webm".into()];
        assert_eq!(check_sections(&defs), Err(("trackers".into(), "kinds")));
        defs[1].kinds = vec!["trackers".into()];
        defs[1].label = "<b>".into();
        assert_eq!(check_sections(&defs), Err(("trackers".into(), "label")));
        defs[1].label = "TRACKER".into();
        defs.remove(0);
        assert_eq!(check_sections(&defs), Err((String::new(), "no-root")));
    }

    #[test]
    fn gone_sections_lose_their_playlists() {
        let dir = std::env::temp_dir().join(format!("podscan-gone-{}", std::process::id()));
        for d in ["dir", "podcast", "trackers/dir", "old/dir"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        remove_gone_sections(&dir, &["", "trackers/"]).unwrap();
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["dir", "podcast", "trackers"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A library not there is left out; one that cannot be looked at stops the scan.
    #[test]
    fn a_library_not_there_or_not_reachable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("podscan-present-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("locked/lib")).unwrap();
        assert!(present(&Store::folder(&dir)).unwrap());
        assert!(!present(&Store::folder(dir.join("none"))).unwrap());
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
        // root reads it anyway: the check means nothing then
        let as_root = fs::metadata(dir.join("locked/lib")).is_ok();
        if !as_root {
            assert!(present(&Store::folder(dir.join("locked/lib"))).is_err());
        }
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
