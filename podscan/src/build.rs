//! The whole scan: media library → playlists (`.m3u8` and `.m3u`) and `catalog.json`.
//! Used by the `podscan` CLI and by `sitegen --scan` (one command for a container).

use crate::catalog::{Catalog, Episode, FORMAT_VERSION, Folder, SECTIONS, Section, section_of};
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
    let folders = scan::scan(&roots, &o.base_url, &rules)?;
    let catalog = Catalog {
        format_version: FORMAT_VERSION,
        generated_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        base_url: o.base_url.clone(),
        sections: sections(folders),
    };

    let mut playlists: Vec<(String, String)> = Vec::new();
    for section in &catalog.sections {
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
    // also of one that has no episodes any more).
    let mut keep: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    for (_, path) in SECTIONS {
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

/// Splits the scanned folders by kind of file into the site's sections: a folder
/// with MP3 and modules is in both, with the files of each. A section without
/// episodes is left out, except the MP3 one (the site's root).
fn sections(folders: Vec<Folder>) -> Vec<Section> {
    let mut out = Vec::new();
    for &(id, path) in SECTIONS {
        let mut mine: Vec<Folder> = folders
            .iter()
            .filter_map(|f| {
                let episodes: Vec<Episode> = f
                    .episodes
                    .iter()
                    .filter(|e| section_of(&e.path) == Some(id))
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
        if mine.is_empty() && id != "mp3" {
            continue;
        }
        // Tracker modules and ZX music have no podcasts (shows): only folders.
        let podcasts = if id != "mp3" {
            for ep in mine.iter_mut().flat_map(|f| &mut f.episodes) {
                ep.podcast = None;
            }
            Vec::new()
        } else {
            let mut podcasts = podcasts::group(&mut mine);
            for p in &mut podcasts {
                p.playlist = format!("playlists/{path}podcast/{}.m3u8", p.slug);
            }
            podcasts
        };
        out.push(Section {
            id: id.to_owned(),
            path: path.to_owned(),
            all_playlist: format!("playlists/{path}all.m3u8"),
            folders: mine,
            podcasts,
        });
    }
    out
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
        let s = sections(vec![
            folder("mixed", &["mixed/a.mp3", "mixed/b.XM", "mixed/c.mod"]),
            folder("music", &["music/d.it"]),
        ]);
        let ids: Vec<&str> = s.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["mp3", "trackers"]);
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
        let s = sections(vec![folder("f", &["f/a.mp3"])]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id, "mp3");
        // the MP3 section stays even when empty: the site's root
        assert_eq!(sections(vec![folder("f", &["f/a.xm"])])[0].id, "mp3");
    }
}
