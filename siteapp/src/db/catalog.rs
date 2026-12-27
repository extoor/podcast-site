//! The catalog's lasting ids: what a scan found in the libraries is paired with what the
//! database knows — by the path and the content, then by the content alone (moved, renamed),
//! then by the path alone (replaced by a better copy) —, and what is new gets an id.

use super::pool::Conn;
use super::{Db, Lock, ROWS, lock};
use anyhow::Result;
use podscan::catalog::{Folder, library_of};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use tokio_postgres::types::Json;

/// A longer path is not kept (S3 has none): an index holds no longer value.
const LONGEST: usize = 2048;

/// What became of the catalog.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Settled {
    /// Files of the scan that have an id now.
    pub files: usize,
    pub new: usize,
    /// Known ones at another place, and gone ones that came back.
    pub moved: usize,
    pub back: usize,
    /// Gone since the last time.
    pub gone: usize,
}

/// A file as the table has it, but its id.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Track {
    folder: String,
    path: Option<String>,
    print: String,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<i64>,
}

#[derive(Debug)]
struct KnownTrack {
    id: String,
    track: Track,
    gone: bool,
}

#[derive(Debug, Clone)]
struct KnownFolder {
    id: String,
    dir: String,
    title: String,
    gone: bool,
}

/// A row to change: its id and its columns as they are to be.
#[derive(Debug, Serialize)]
struct Changed<T> {
    id: String,
    #[serde(flatten)]
    to: T,
}

#[derive(Debug, Serialize)]
struct Dir {
    dir: String,
    title: String,
}

/// Where one that is gone was.
#[derive(Debug, Serialize)]
struct Left {
    path: Option<String>,
}

/// Text for the database: a NUL it refuses.
fn text(s: &str) -> String {
    s.replace('\0', "")
}

/// A folder's place: the library and the directory in it.
fn place(f: &Folder) -> Option<String> {
    let library = library_of(&f.episodes.first()?.path);
    Some(text(&format!("{library}/{}", f.dir))).filter(|d| d.len() <= LONGEST)
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The known file each of the scan's is (`files`: path and print, none twice).
fn pair(files: &[(&str, Option<&str>)], known: &[KnownTrack]) -> Vec<Option<usize>> {
    let by_path: HashMap<&str, usize> = (known.iter().enumerate())
        .filter_map(|(k, t)| Some((t.track.path.as_deref()?, k)))
        .collect();
    let mut taken = vec![false; known.len()];
    let mut out = vec![None; files.len()];
    // as it was
    for (o, (path, print)) in out.iter_mut().zip(files) {
        if let Some(&k) = by_path.get(path) {
            let was = known[k].track.print.as_str();
            if was.is_empty() || print.is_none_or(|p| p == was) {
                *o = Some(k);
                taken[k] = true;
            }
        }
    }
    // the same content elsewhere: under its old name first (copies of one file moved
    // together), else the oldest
    let mut by_print: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, t) in known.iter().enumerate() {
        if !taken[k] && !t.track.print.is_empty() {
            by_print.entry(&t.track.print).or_default().push(k);
        }
    }
    for same_name in [true, false] {
        for (o, (path, print)) in out.iter_mut().zip(files) {
            let Some(those) = print.filter(|_| o.is_none()).and_then(|p| by_print.get(p)) else {
                continue;
            };
            let found = those.iter().copied().find(|&k| {
                let was = known[k].track.path.as_deref();
                !taken[k] && (!same_name || was.is_some_and(|w| name(w) == name(path)))
            });
            if let Some(k) = found {
                *o = Some(k);
                taken[k] = true;
            }
        }
    }
    // other content at a known place, and the old one nowhere else
    for (o, (path, _)) in out.iter_mut().zip(files) {
        if o.is_none()
            && let Some(&k) = by_path.get(path)
            && !taken[k]
        {
            *o = Some(k);
            taken[k] = true;
        }
    }
    out
}

/// A folder of the scan: its place, its title, the known folders its files were in.
struct Here<'a> {
    dir: String,
    title: String,
    from: Vec<&'a str>,
}

/// The known folder each of the scan's is: the one of the same place, else one that is there
/// no more and that most of its files come from (of several such, the one with the most).
fn pair_folders(here: &[Here], known: &[KnownFolder]) -> Vec<Option<usize>> {
    let by_dir: HashMap<&str, usize> = (known.iter().enumerate())
        .map(|(k, f)| (f.dir.as_str(), k))
        .collect();
    let by_id: HashMap<&str, usize> = (known.iter().enumerate())
        .map(|(k, f)| (f.id.as_str(), k))
        .collect();
    let mut out: Vec<Option<usize>> = (here.iter())
        .map(|h| by_dir.get(h.dir.as_str()).copied())
        .collect();
    let mut taken: HashSet<usize> = out.iter().copied().flatten().collect();
    let mut moved = Vec::new();
    for (n, h) in here.iter().enumerate().filter(|(n, _)| out[*n].is_none()) {
        let mut votes: HashMap<usize, usize> = HashMap::new();
        for k in h.from.iter().filter_map(|id| by_id.get(id)) {
            *votes.entry(*k).or_default() += 1;
        }
        // (one with more than half of them is one)
        if let Some((k, v)) = votes.into_iter().find(|(_, v)| v * 2 > h.from.len()) {
            moved.push((v, n, k));
        }
    }
    moved.sort_by_key(|&(v, n, _)| (std::cmp::Reverse(v), n));
    for (_, n, k) in moved {
        if taken.insert(k) {
            out[n] = Some(k);
        }
    }
    out
}

async fn known(c: &mut Conn) -> Result<(Vec<KnownFolder>, Vec<KnownTrack>)> {
    let folders = c
        .all(
            "SELECT id::text, dir, title, gone IS NOT NULL FROM folders ORDER BY id",
            &[],
        )
        .await?;
    let tracks = c
        .all(
            "SELECT id::text, folder::text, path, print, title, artist, album, duration,
                    gone IS NOT NULL
             FROM tracks WHERE owner IS NULL ORDER BY id",
            &[],
        )
        .await?;
    let folders = super::each(&folders, |r| {
        Ok(KnownFolder {
            id: r.try_get(0)?,
            dir: r.try_get(1)?,
            title: r.try_get(2)?,
            gone: r.try_get(3)?,
        })
    })?;
    let tracks = super::each(&tracks, |r| {
        Ok(KnownTrack {
            id: r.try_get(0)?,
            track: Track {
                folder: r.try_get(1)?,
                path: r.try_get(2)?,
                print: r.try_get(3)?,
                title: r.try_get(4)?,
                artist: r.try_get(5)?,
                album: r.try_get(6)?,
                duration: r.try_get(7)?,
            },
            gone: r.try_get(8)?,
        })
    })?;
    Ok((folders, tracks))
}

/// Sends `rows` a piece at a time to a statement that takes them as a JSON list.
async fn send<T: Serialize + std::fmt::Debug + Sync>(
    c: &mut Conn,
    sql: &'static str,
    rows: &[T],
) -> Result<()> {
    for piece in rows.chunks(ROWS) {
        c.run(sql, &[&Json(piece)]).await?;
    }
    Ok(())
}

/// Adds `rows`: the ids they got, by what the statement returns with each.
async fn add<T: Serialize + std::fmt::Debug + Sync>(
    c: &mut Conn,
    sql: &'static str,
    rows: &[T],
    ids: &mut HashMap<String, String>,
) -> Result<()> {
    for piece in rows.chunks(ROWS) {
        for r in c.all(sql, &[&Json(piece)]).await? {
            ids.insert(r.try_get(0)?, r.try_get(1)?);
        }
    }
    Ok(())
}

impl Db {
    /// Brings the catalog in the database to what a scan of the libraries found (all of them,
    /// whole) and gives the folders and files their ids. All of it or nothing: when it fails
    /// `folders` are as they were.
    pub async fn settle_catalog(&self, folders: &mut [Folder], now: i64) -> Result<Settled> {
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Catalog).await?;
        let (known_folders, known_tracks) = known(&mut c).await?;

        // the files, each once (Audius has one track in several folders), and the folders
        let mut seen = HashSet::new();
        let mut files = Vec::new();
        let mut here: Vec<Here> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for f in folders.iter() {
            let Some(dir) = place(f) else { continue };
            let n = *at.entry(dir.clone()).or_insert_with(|| {
                here.push(Here {
                    dir,
                    title: text(&f.title),
                    from: Vec::new(),
                });
                here.len() - 1
            });
            for e in &f.episodes {
                if e.path.len() <= LONGEST && !e.path.contains('\0') && seen.insert(&e.path) {
                    files.push((n, e));
                }
            }
        }
        let there: Vec<(&str, Option<&str>)> = (files.iter())
            .map(|(_, e)| (e.path.as_str(), e.print.as_deref()))
            .collect();
        let pairs = pair(&there, &known_tracks);
        for ((n, _), k) in files.iter().zip(&pairs) {
            if let Some(k) = k {
                here[*n].from.push(&known_tracks[*k].track.folder);
            }
        }

        // the folders first: the files name them
        let mut ids: Vec<String> = Vec::with_capacity(here.len());
        let (mut new, mut changed) = (Vec::new(), Vec::new());
        let mut stay = HashSet::new();
        let folder_pairs = pair_folders(&here, &known_folders);
        for (h, k) in here.into_iter().zip(folder_pairs) {
            let to = Dir {
                dir: h.dir,
                title: h.title,
            };
            let Some(k) = k else {
                ids.push(String::new());
                new.push(to);
                continue;
            };
            let was = &known_folders[k];
            stay.insert(k);
            ids.push(was.id.clone());
            if was.gone || was.dir != to.dir || was.title != to.title {
                changed.push(Changed {
                    id: was.id.clone(),
                    to,
                });
            }
        }
        send(
            &mut c,
            "UPDATE folders f SET dir = n.dir, title = n.title, gone = NULL
             FROM json_populate_recordset(NULL::folders, $1) n WHERE f.id = n.id",
            &changed,
        )
        .await?;
        let mut made = HashMap::new();
        add(
            &mut c,
            "INSERT INTO folders (dir, title)
             SELECT dir, title FROM json_populate_recordset(NULL::folders, $1)
             RETURNING dir, id::text",
            &new,
            &mut made,
        )
        .await?;
        for (dir, id) in made {
            ids[at[&dir]] = id;
        }
        let left: Vec<&str> = (known_folders.iter().enumerate())
            .filter(|(k, f)| !f.gone && !stay.contains(k))
            .map(|(_, f)| f.id.as_str())
            .collect();
        for piece in left.chunks(ROWS) {
            c.run(
                "UPDATE folders SET gone = $2 WHERE id = ANY ($1::text[]::uuid[])",
                &[&piece, &now],
            )
            .await?;
        }

        // the files
        let mut done = Settled {
            files: files.len(),
            ..Settled::default()
        };
        let mut track_ids: HashMap<String, String> = HashMap::with_capacity(files.len());
        let (mut new, mut changed) = (Vec::new(), Vec::new());
        let mut stay = HashSet::new();
        for ((n, e), k) in files.iter().zip(&pairs) {
            let was = k.map(|k| &known_tracks[k]);
            let to = Track {
                folder: ids[*n].clone(),
                path: Some(e.path.clone()),
                // not taken this time: as it was
                print: (e.print.clone())
                    .or_else(|| was.map(|w| w.track.print.clone()))
                    .unwrap_or_default(),
                title: text(&e.title),
                artist: e.artist.as_deref().map(text),
                album: e.album.as_deref().map(text),
                duration: e.duration_secs.and_then(|d| i64::try_from(d).ok()),
            };
            let Some(was) = was else {
                new.push(to);
                continue;
            };
            stay.insert(was.id.as_str());
            track_ids.insert(e.path.clone(), was.id.clone());
            done.moved += usize::from(was.track.path != to.path);
            done.back += usize::from(was.gone);
            if was.gone || was.track != to {
                changed.push(Changed {
                    id: was.id.clone(),
                    to,
                });
            }
        }
        done.new = new.len();
        // those gone, and where they were unless another file is there now
        let mut left = Vec::new();
        for t in known_tracks
            .iter()
            .filter(|t| !stay.contains(t.id.as_str()))
        {
            let path = (t.track.path.clone()).filter(|p| !seen.contains(p));
            done.gone += usize::from(!t.gone);
            if !t.gone || path != t.track.path {
                left.push(Changed {
                    id: t.id.clone(),
                    to: Left { path },
                });
            }
        }
        for piece in left.chunks(ROWS) {
            c.run(
                "UPDATE tracks t SET path = n.path, gone = coalesce(t.gone, $2)
                 FROM json_populate_recordset(NULL::tracks, $1) n WHERE t.id = n.id",
                &[&Json(piece), &now],
            )
            .await?;
        }
        send(
            &mut c,
            "UPDATE tracks t SET folder = n.folder, path = n.path, print = n.print,
                    title = n.title, artist = n.artist, album = n.album,
                    duration = n.duration, gone = NULL
             FROM json_populate_recordset(NULL::tracks, $1) n WHERE t.id = n.id",
            &changed,
        )
        .await?;
        add(
            &mut c,
            "INSERT INTO tracks (folder, path, print, title, artist, album, duration)
             SELECT folder, path, print, title, artist, album, duration
             FROM json_populate_recordset(NULL::tracks, $1)
             RETURNING path, id::text",
            &new,
            &mut track_ids,
        )
        .await?;
        c.commit().await?;

        let mut named = HashSet::new();
        for f in folders {
            // two of one place (Audius may have such): the id is the first one's
            f.id = place(f)
                .and_then(|dir| at.get(&dir))
                .filter(|n| named.insert(**n))
                .map(|n| ids[*n].clone());
            for e in &mut f.episodes {
                e.id = track_ids.get(&e.path).cloned();
            }
        }
        Ok(done)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::testing::{fresh, open, schema};
    use super::*;
    use podscan::catalog::Episode;

    /// A folder of `media`: its files as `name` or `name=content`.
    pub fn folder(dir: &str, files: &[&str]) -> Folder {
        let episodes = files.iter().map(|f| {
            let (name, print) = f.split_once('=').map_or((*f, None), |(n, p)| (n, Some(p)));
            episode(&format!("media/{dir}/{name}"), print)
        });
        Folder {
            slug: dir.to_lowercase(),
            title: dir.into(),
            dir: dir.into(),
            playlist: String::new(),
            total_duration_secs: 0,
            episodes: episodes.collect(),
            group: None,
            id: None,
        }
    }

    fn episode(path: &str, print: Option<&str>) -> Episode {
        Episode {
            title: "t".into(),
            artist: None,
            album: None,
            podcast: None,
            duration_secs: Some(1),
            date: None,
            audio: None,
            module: None,
            lossless: None,
            stream: None,
            size: 1,
            path: path.into(),
            url: String::new(),
            tagged: false,
            cover: None,
            added: None,
            id: None,
            print: print.map(str::to_owned),
        }
    }

    /// Settles the folders: what became of them, the files' ids in their order.
    async fn settle(db: &Db, mut folders: Vec<Folder>, now: i64) -> (Settled, Vec<String>) {
        let s = db.settle_catalog(&mut folders, now).await.unwrap();
        let ids = (folders.iter().flat_map(|f| &f.episodes))
            .map(|e| e.id.clone().unwrap())
            .collect();
        (s, ids)
    }

    async fn folder_ids(db: &Db, mut folders: Vec<Folder>) -> Vec<Option<String>> {
        db.settle_catalog(&mut folders, 1).await.unwrap();
        folders.into_iter().map(|f| f.id).collect()
    }

    /// A number the database says, for what the ids alone do not show.
    async fn count(db: &Db, sql: &'static str) -> i64 {
        let mut c = db.conn().await.unwrap();
        c.one(sql, &[]).await.unwrap().try_get(0).unwrap()
    }

    #[tokio::test]
    async fn ids_stay_when_nothing_changes() {
        let schema = schema();
        let db = open(&schema, None).await.unwrap();
        let all = || vec![folder("A", &["1=a", "2=b"]), folder("B", &["1=c"])];
        let (s, first) = settle(&db, all(), 1).await;
        assert_eq!((s.files, s.new, s.gone), (3, 3, 0));
        assert_eq!(first.iter().collect::<HashSet<_>>().len(), 3);
        assert!(
            first
                .iter()
                .all(|i| i.len() == 36 && i.as_bytes()[14] == b'7')
        );
        // another start of the program too
        let db = open(&schema, None).await.unwrap();
        let (s, second) = settle(&db, all(), 2).await;
        assert_eq!(first, second);
        let still = Settled {
            files: 3,
            ..Default::default()
        };
        assert_eq!(s, still);
        // no print this time (a file that could not be read): the same, its print kept
        let (_, third) = settle(&db, vec![folder("A", &["1", "2"]), folder("B", &["1"])], 3).await;
        assert_eq!(first, third);
        let (_, moved) = settle(&db, vec![folder("C", &["1=a", "2=b", "3=c"])], 4).await;
        assert_eq!(first, moved);
    }

    #[tokio::test]
    async fn a_moved_file_is_the_same() {
        let db = fresh().await;
        let (_, a) = settle(&db, vec![folder("A", &["1=a", "2=b", "3=c"])], 1).await;
        // renamed, moved to another folder; new ones beside
        let now = vec![folder("A", &["0=z", "one=a", "3=c"]), folder("B", &["2=b"])];
        let (s, b) = settle(&db, now, 2).await;
        assert_eq!([&b[1], &b[3], &b[2]], [&a[0], &a[1], &a[2]]);
        assert_eq!((s.new, s.moved, s.gone), (1, 2, 0));
        // the names changed places among themselves
        let now = vec![folder("A", &["0=c", "one=z", "3=a"]), folder("B", &["2=b"])];
        let (s, c) = settle(&db, now, 3).await;
        assert_eq!([&c[0], &c[1], &c[2]], [&b[2], &b[0], &b[1]]);
        assert_eq!((s.new, s.moved, s.gone), (0, 3, 0));
        // all moved up by one: the first is gone, not what came to its place
        let (s, d) = settle(&db, vec![folder("A", &["0=z", "one=a"])], 4).await;
        assert_eq!([&d[0], &d[1]], [&b[0], &b[1]]);
        assert_eq!((s.new, s.moved, s.gone), (0, 2, 2));
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM tracks WHERE gone = 4 AND path IS NULL"
            )
            .await,
            1
        );
    }

    #[tokio::test]
    async fn another_copy_at_the_same_place_is_the_same() {
        let db = fresh().await;
        let (_, a) = settle(&db, vec![folder("A", &["1=a", "2=b"])], 1).await;
        let (s, b) = settle(&db, vec![folder("A", &["1=better", "2=b"])], 2).await;
        assert_eq!(a, b);
        assert_eq!((s.new, s.moved), (0, 0));
        // and by its new content from then on
        let (_, c) = settle(&db, vec![folder("A", &["x=better", "y=b"])], 3).await;
        assert_eq!(a, c);
    }

    #[tokio::test]
    async fn what_comes_back_is_itself() {
        let db = fresh().await;
        let (_, a) = settle(&db, vec![folder("A", &["1=a", "2=b", "3=c"])], 1).await;
        let (s, _) = settle(&db, vec![folder("A", &["1=a"])], 2).await;
        assert_eq!(s.gone, 2);
        // gone is said once
        let (s, _) = settle(&db, vec![folder("A", &["1=a"])], 3).await;
        assert_eq!(s.gone, 0);
        assert_eq!(count(&db, "SELECT max(gone) FROM tracks").await, 2);
        // a year later the sweep has left them alone; one in its place, one elsewhere
        db.sweep(400 * 86_400).await.unwrap();
        let (s, b) = settle(
            &db,
            vec![folder("A", &["1=a", "2=b"]), folder("B", &["x=c"])],
            4,
        )
        .await;
        assert_eq!(a, b);
        assert_eq!((s.new, s.back, s.moved, s.gone), (0, 2, 1, 0));
        assert_eq!(
            count(&db, "SELECT count(*) FROM tracks WHERE gone IS NOT NULL").await,
            0
        );
        // nothing at all in the libraries (an administrator said so), and everything again
        let (s, _) = settle(&db, vec![], 5).await;
        assert_eq!(s.gone, 3);
        let (s, c) = settle(
            &db,
            vec![folder("A", &["1=a", "2=b"]), folder("B", &["x=c"])],
            6,
        )
        .await;
        assert_eq!((a, 3), (c, s.back));
    }

    /// Copies of one file are files of their own, and moved together they keep their names.
    #[tokio::test]
    async fn copies_are_told_by_their_names() {
        let db = fresh().await;
        let (_, a) = settle(&db, vec![folder("A", &["1=x", "2=x", "3=x"])], 1).await;
        assert_eq!(a.iter().collect::<HashSet<_>>().len(), 3);
        // the order of the scan is another one
        let (_, b) = settle(&db, vec![folder("B", &["3=x", "0=x", "1=x"])], 2).await;
        assert_eq!([&b[0], &b[1], &b[2]], [&a[2], &a[1], &a[0]]);
        // a copy made: the old one stays what it is
        let (s, c) = settle(&db, vec![folder("B", &["0=x", "1=x", "3=x", "4=x"])], 3).await;
        assert_eq!(s.new, 1);
        assert_eq!([&c[0], &c[1], &c[2]], [&b[1], &b[2], &b[0]]);
    }

    #[tokio::test]
    async fn a_folder_is_known_by_its_files() {
        let db = fresh().await;
        let a = folder_ids(
            &db,
            vec![folder("A", &["1=a", "2=b", "3=c"]), folder("B", &["1=d"])],
        )
        .await;
        assert_ne!(a[0], a[1]);
        // renamed, with a file more; most of it in one place, the rest in another
        let b = folder_ids(
            &db,
            vec![
                folder("Few", &["3=c"]),
                folder("Most", &["1=a", "2=b", "4=e"]),
                folder("B", &["1=d"]),
            ],
        )
        .await;
        assert_eq!([&b[1], &b[2]], [&a[0], &a[1]]);
        assert!(b[0] != a[0] && b[0].is_some());
        // gone and back under its name; a folder that is there is not taken for another
        folder_ids(&db, vec![folder("B", &["1=d"])]).await;
        let c = folder_ids(
            &db,
            vec![
                folder("Most", &["1=a"]),
                folder("B", &["9=z"]),
                folder("D", &["1=d"]),
            ],
        )
        .await;
        assert_eq!([&c[0], &c[1]], [&a[0], &a[1]]);
        assert!(!a.contains(&c[2]));
    }

    /// Audius: a track in several lists, no prints; long out of them, it is forgotten.
    #[tokio::test]
    async fn tracks_of_others() {
        let db = fresh().await;
        let list = |dir: &str, ids: &[&str]| Folder {
            episodes: (ids.iter())
                .map(|i| episode(&format!("lib/audius/{i}.mp3"), None))
                .collect(),
            ..folder(dir, &[])
        };
        let both = || {
            vec![
                list("Week", &["a", "b"]),
                list("Month", &["b", "a", "c"]),
                list("Week", &["d"]),
            ]
        };
        let mut got = both();
        let s = db.settle_catalog(&mut got, 1).await.unwrap();
        assert_eq!((s.files, s.new), (4, 4));
        assert_eq!(got[0].episodes[0].id, got[1].episodes[1].id);
        assert!(got.iter().flat_map(|f| &f.episodes).all(|e| e.id.is_some()));
        assert!(got[0].id.is_some() && got[1].id.is_some());
        assert_eq!(
            got[2].id, None,
            "two lists of one name: the first has the id"
        );
        let (_, first) = settle(&db, both(), 2).await;
        settle(&db, vec![list("Week", &["a"])], 3).await;
        let day = 86_400;
        db.sweep(3 + GONE * day).await.unwrap();
        let (s, _) = settle(&db, both(), 4).await;
        assert_eq!((s.new, s.back), (0, 3));
        settle(&db, vec![list("Week", &["a"])], 5).await;
        db.sweep(6 + GONE * day).await.unwrap();
        assert_eq!(count(&db, "SELECT count(*) FROM tracks").await, 1);
        assert_eq!(count(&db, "SELECT count(*) FROM folders").await, 1);
        let (s, last) = settle(&db, both(), 7).await;
        assert_eq!((s.new, &last[0]), (3, &first[0]));
    }
    const GONE: i64 = super::super::GONE_DAYS;

    /// Text no index or JSON takes does not stop the rest.
    #[tokio::test]
    async fn odd_text() {
        let db = fresh().await;
        let mut f = folder("A\"\\ї", &["1=a", "2=b"]);
        f.episodes[0].title = "a\0b\u{1}\"\\\u{1f3b5}".into();
        f.episodes[1].path = "media/".to_owned() + &"x".repeat(LONGEST);
        let mut got = vec![f.clone()];
        let s = db.settle_catalog(&mut got, 1).await.unwrap();
        assert_eq!(s.files, 1);
        assert!(got[0].id.is_some() && got[0].episodes[0].id.is_some());
        assert_eq!(got[0].episodes[1].id, None);
        let s = db.settle_catalog(&mut [f], 2).await.unwrap();
        assert_eq!((s.new, s.moved, s.gone), (0, 0, 0));
        let same = "SELECT count(*) FROM tracks WHERE title = E'ab\\x01\"\\\\\u{1f3b5}'";
        assert_eq!(count(&db, same).await, 1);
    }

    /// The program and its next version at once; and one that fails half way.
    #[tokio::test(flavor = "multi_thread")]
    async fn all_or_nothing() {
        let db = std::sync::Arc::new(fresh().await);
        let all = || vec![folder("A", &["1=a", "2=b", "3=c"])];
        let two = (0..6).map(|_| {
            let db = db.clone();
            tokio::spawn(async move { settle(&db, all(), 1).await.1 })
        });
        let mut got = Vec::new();
        for t in two.collect::<Vec<_>>() {
            got.push(t.await.unwrap());
        }
        assert!(got.iter().all(|g| *g == got[0]));
        assert_eq!(count(&db, "SELECT count(*) FROM tracks").await, 3);
        // the last step refused
        let mut c = db.conn().await.unwrap();
        c.batch("ALTER TABLE tracks ADD CHECK (path <> 'media/B/bad')")
            .await
            .unwrap();
        drop(c);
        let mut more = vec![folder("B", &["1=a", "bad=y"])];
        assert!(db.settle_catalog(&mut more, 2).await.is_err());
        assert!(more[0].id.is_none() && more[0].episodes[0].id.is_none());
        assert_eq!(count(&db, "SELECT count(*) FROM folders").await, 1);
        assert_eq!(settle(&db, all(), 3).await.0.moved, 0);
    }
}
