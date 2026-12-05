//! The whole scan: media library → playlists (`.m3u8` and `.m3u`) and `catalog.json`.
//! Used by the `podscan` CLI and by `sitegen --scan` (one command for a container).

use crate::catalog::{Catalog, Episode, FORMAT_VERSION, Folder, Section, SectionDef, kind_of};
use crate::podcasts::{self, PodcastRules};
use crate::{m3u, scan};
use anyhow::{Context, Result, bail};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What to scan and where to write.
#[derive(Debug, Clone)]
pub struct Options {
    /// Media root (one folder per top-level directory), served under `/media/`.
    pub media: PathBuf,
    /// The tracker module library, laid out the same way, served under `/modules/`;
    /// left out if the directory is not there (not mounted).
    pub modules: Option<PathBuf>,
    /// The ZX Spectrum (AY) music library, the same way, served under `/ay/`.
    pub ay: Option<PathBuf>,
    /// Build directory: `catalog.json` and `playlists/` go there.
    pub out: PathBuf,
    /// Podcast rules (`podcasts.toml`); a missing file is not an error.
    pub rules: PathBuf,
    /// Site base URL for the playlists, without a trailing `/`.
    pub base_url: String,
    /// The site's sections (`catalog::presets()` unless an administrator changed them).
    pub sections: Vec<SectionDef>,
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
    let mut roots = vec![scan::Root {
        prefix: "media",
        dir: &o.media,
        artist_folders: false,
    }];
    // the other libraries: their folders are artists
    for (prefix, dir, what) in [
        ("modules", &o.modules, "модулей"),
        ("ay", &o.ay, "музыки ZX Spectrum"),
    ] {
        let Some(dir) = dir else { continue };
        if dir.is_dir() {
            roots.push(scan::Root {
                prefix,
                dir,
                artist_folders: true,
            });
        } else {
            eprintln!("медиатеки {what} {} нет, пропущено", dir.display());
        }
    }
    scan::scan(&roots, &o.base_url, &rules)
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

    let mut playlists: Vec<(String, String)> = Vec::new();
    for section in catalog.sections.iter().filter(|s| !s.local) {
        let all_episodes = || section.folders.iter().flat_map(|p| &p.episodes);
        let by_path: HashMap<&str, _> = all_episodes().map(|e| (e.path.as_str(), e)).collect();
        playlists.push((
            section.all_playlist.clone(),
            m3u::render("Все эпизоды", all_episodes()),
        ));
        for p in &section.folders {
            playlists.push((p.playlist.clone(), m3u::render(&p.title, &p.episodes)));
        }
        for a in &section.podcasts {
            let title = a.name.as_deref().unwrap_or("Без подкаста");
            // Paths come from this same section, so all of them are found.
            let eps = a
                .episodes
                .iter()
                .filter_map(|path| by_path.get(path.as_str()).copied());
            playlists.push((a.playlist.clone(), m3u::render(title, eps)));
        }
    }

    // Write playlists and remove stale ones in each directory (of every section,
    // also of one that has no episodes any more); a section gone takes its folder along.
    let mut keep: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let paths: Vec<&str> = o
        .sections
        .iter()
        .filter(|d| !d.local)
        .map(|d| d.path.as_str())
        .collect();
    remove_gone_sections(&o.out.join("playlists"), &paths)?;
    for path in &paths {
        for sub in ["", "dir", "podcast"] {
            let dir = o.out.join(format!("playlists/{path}{sub}"));
            fs::create_dir_all(&dir)
                .with_context(|| format!("не удалось создать {}", dir.display()))?;
            keep.insert(dir, HashSet::new());
        }
    }
    // Every playlist twice: `.m3u8` (the web) and `.m3u` (Gopher), the same text; each
    // with a gzip copy for the web (Caddy sends it as it is).
    for (rel, text) in &playlists {
        let gz = crate::gz::gzip(text.as_bytes());
        for rel in [rel.clone(), m3u::m3u_path(rel)] {
            let path = o.out.join(&rel);
            write_atomic(&path, text.as_bytes())?;
            let mut names = vec![rel.clone()];
            if let Some(gz) = &gz {
                write_atomic(&o.out.join(format!("{rel}.gz")), gz)?;
                names.push(format!("{rel}.gz"));
            }
            for name in names {
                let path = o.out.join(name);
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

/// The library of a folder: the first segment of its files' paths on the site.
fn library(f: &Folder) -> &str {
    f.episodes
        .first()
        .and_then(|e| e.path.split('/').next())
        .unwrap_or_default()
}

/// Splits the scanned folders into the shown sections (`defs`, in their order): each takes
/// the files of its kinds from its libraries and folders, so a folder can be in several. A
/// section without episodes is left out, except the root (`""`); the local one has none.
fn sections(folders: Vec<Folder>, defs: &[SectionDef]) -> Vec<Section> {
    let mut out = Vec::new();
    for d in defs.iter().filter(|d| d.visible) {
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
        };
        if d.local {
            out.push(section(Vec::new(), Vec::new()));
            continue;
        }
        let mut mine: Vec<Folder> = folders
            .iter()
            .filter(|f| {
                let lib = library(f);
                (d.libraries.is_empty() || d.libraries.iter().any(|l| l == lib))
                    && (d.folders.is_empty()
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
            eprintln!("удалены плейлисты раздела, которого нет: {name}/");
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
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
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
            eprintln!("удалён устаревший плейлист: {name}");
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
            size: 1,
            url: String::new(),
            path: path.to_owned(),
            tagged: false,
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
        }
    }

    #[test]
    fn folders_split_by_kind() {
        let s = sections(
            vec![
                folder("mixed", &["mixed/a.mp3", "mixed/b.XM", "mixed/c.mod"]),
                folder("music", &["music/d.it"]),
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
        let s = sections(vec![folder("f", &["f/a.mp3"])], &presets());
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].id, "mp3");
        // the MP3 section stays even when empty: the site's root
        assert_eq!(
            sections(vec![folder("f", &["f/a.xm"])], &presets())[0].id,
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
        });
        assert_eq!(check_sections(&defs), Ok(()));
        let s = sections(folders, &defs);
        let ids: Vec<&str> = s.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["mp3", "trackers", "local", "kiss-all"]);
        let kiss = &s[3];
        assert_eq!((kiss.folders.len(), kiss.folders[0].episodes.len()), (1, 2));
        assert_eq!(kiss.folders[0].playlist, "playlists/kiss/dir/kiss.m3u8");
        assert!(kiss.podcasts.is_empty());
        assert_eq!(s[1].folders.len(), 2, "trackers: from both libraries");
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
        defs[1].kinds = vec!["wav".into()];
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
}
