//! A user's favourites: files and folders of the catalog by their lasting ids.

use super::{Db, Lock, lock};
use anyhow::Result;

/// How many files, and how many folders, a user may mark.
pub const MAX_FAVOURITES: i64 = 5000;

/// What is marked: a file or a folder of the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Track,
    Folder,
}

/// What became of a mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marked {
    Done,
    /// No such file or folder in the database.
    Unknown,
    /// The user has [`MAX_FAVOURITES`] of them.
    Full,
}

/// A user's favourites' ids, the last marked first.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Ids {
    pub tracks: Vec<String>,
    pub folders: Vec<String>,
}

/// A file as the database knows it, whether it is in the libraries or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownTrack {
    pub id: String,
    /// When it was marked, or listened to.
    pub at: i64,
    /// Its path on the site; none: another file has its place.
    pub path: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<i64>,
}

impl KnownTrack {
    /// Of a row that begins with its id, the time, path, title, artist, album, duration.
    pub(super) fn of(r: &tokio_postgres::Row) -> Result<Self> {
        Ok(Self {
            id: r.try_get(0)?,
            at: r.try_get(1)?,
            path: r.try_get(2)?,
            title: r.try_get(3)?,
            artist: r.try_get(4)?,
            album: r.try_get(5)?,
            duration: r.try_get(6)?,
        })
    }
}

/// A marked folder as the database knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavouriteFolder {
    pub id: String,
    pub added: i64,
    pub title: String,
}

/// Whether an id is one the database gives (a UUID as PostgreSQL writes it): the statements
/// below take no other.
pub fn is_id(id: &str) -> bool {
    id.len() == 36
        && (id.bytes().enumerate()).all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

impl Db {
    /// Marks a file or a folder; marked already — as it was.
    pub async fn add_favourite(&self, user: i64, kind: Kind, id: &str, now: i64) -> Result<Marked> {
        if !is_id(id) {
            return Ok(Marked::Unknown);
        }
        let (count, add, there) = match kind {
            Kind::Track => (
                "SELECT count(*) FROM favourite_tracks WHERE user_id = $1",
                "INSERT INTO favourite_tracks (user_id, item, added)
                 SELECT $1, id, $3 FROM tracks WHERE id = $2::text::uuid ON CONFLICT DO NOTHING",
                "SELECT EXISTS (SELECT 1 FROM favourite_tracks
                 WHERE user_id = $1 AND item = $2::text::uuid)",
            ),
            Kind::Folder => (
                "SELECT count(*) FROM favourite_folders WHERE user_id = $1",
                "INSERT INTO favourite_folders (user_id, item, added)
                 SELECT $1, id, $3 FROM folders WHERE id = $2::text::uuid ON CONFLICT DO NOTHING",
                "SELECT EXISTS (SELECT 1 FROM favourite_folders
                 WHERE user_id = $1 AND item = $2::text::uuid)",
            ),
        };
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Favourites).await?;
        let marked = if c.one(there, &[&user, &id]).await?.try_get(0)? {
            Marked::Done
        } else if c.one(count, &[&user]).await?.try_get::<_, i64>(0)? >= MAX_FAVOURITES {
            Marked::Full
        } else if c.run(add, &[&user, &id, &now]).await? > 0 {
            Marked::Done
        } else {
            Marked::Unknown
        };
        c.commit().await?;
        Ok(marked)
    }

    /// Takes a mark off; none there — nothing.
    pub async fn remove_favourite(&self, user: i64, kind: Kind, id: &str) -> Result<()> {
        if is_id(id) {
            let sql = match kind {
                Kind::Track => {
                    "DELETE FROM favourite_tracks WHERE user_id = $1 AND item = $2::text::uuid"
                }
                Kind::Folder => {
                    "DELETE FROM favourite_folders WHERE user_id = $1 AND item = $2::text::uuid"
                }
            };
            self.conn().await?.run(sql, &[&user, &id]).await?;
        }
        Ok(())
    }

    /// What the user marked, the ids alone.
    pub async fn favourite_ids(&self, user: i64) -> Result<Ids> {
        let mut c = self.conn().await?;
        let mut ids = Ids::default();
        for r in c
            .all(
                "SELECT true, item::text, added FROM favourite_tracks WHERE user_id = $1
                 UNION ALL
                 SELECT false, item::text, added FROM favourite_folders WHERE user_id = $1
                 ORDER BY 3 DESC, 2 DESC",
                &[&user],
            )
            .await?
        {
            let list = if r.try_get(0)? {
                &mut ids.tracks
            } else {
                &mut ids.folders
            };
            list.push(r.try_get(1)?);
        }
        Ok(ids)
    }

    /// What the user marked, with what the database knows of each; the last marked first.
    pub async fn favourites(&self, user: i64) -> Result<(Vec<KnownTrack>, Vec<FavouriteFolder>)> {
        let mut c = self.conn().await?;
        let tracks = c
            .all(
                "SELECT t.id::text, f.added, t.path, t.title, t.artist, t.album, t.duration
                 FROM favourite_tracks f JOIN tracks t ON t.id = f.item
                 WHERE f.user_id = $1 ORDER BY f.added DESC, f.item DESC",
                &[&user],
            )
            .await?
            .iter()
            .map(KnownTrack::of)
            .collect::<Result<_>>()?;
        let folders = c
            .all(
                "SELECT d.id::text, f.added, d.title
                 FROM favourite_folders f JOIN folders d ON d.id = f.item
                 WHERE f.user_id = $1 ORDER BY f.added DESC, f.item DESC",
                &[&user],
            )
            .await?
            .iter()
            .map(|r| {
                Ok(FavouriteFolder {
                    id: r.try_get(0)?,
                    added: r.try_get(1)?,
                    title: r.try_get(2)?,
                })
            })
            .collect::<Result<_>>()?;
        Ok((tracks, folders))
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::tests::folder;
    use super::super::testing::fresh;
    use super::*;
    use podscan::catalog::Folder;

    const DAY: i64 = 86_400;

    async fn user(db: &Db, sub: &str) -> i64 {
        let mail = format!("{sub}@example.org");
        db.sign_in(sub, &mail, sub, 10).await.unwrap().id
    }

    /// Puts the folders in the catalog: their ids, their files' ids.
    async fn settle(db: &Db, mut all: Vec<Folder>, now: i64) -> (Vec<String>, Vec<String>) {
        db.settle_catalog(&mut all, now).await.unwrap();
        let files = all.iter().flat_map(|f| &f.episodes);
        (
            all.iter().map(|f| f.id.clone().unwrap()).collect(),
            files.map(|e| e.id.clone().unwrap()).collect(),
        )
    }

    #[tokio::test]
    async fn marks_are_a_users_own() {
        let db = fresh().await;
        let (a, b) = (user(&db, "a").await, user(&db, "b").await);
        let (d, t) = settle(&db, vec![folder("A", &["1=a", "2=b"])], 1).await;
        for (kind, id, at) in [
            (Kind::Track, &t[0], 5),
            (Kind::Track, &t[1], 6),
            // again: the same mark, its time too
            (Kind::Track, &t[0], 7),
            (Kind::Folder, &d[0], 8),
        ] {
            let done = db.add_favourite(a, kind, id, at).await.unwrap();
            assert_eq!(done, Marked::Done);
        }
        let ids = db.favourite_ids(a).await.unwrap();
        assert_eq!(ids.tracks, [t[1].clone(), t[0].clone()]);
        assert_eq!(ids.folders, [d[0].clone()]);
        assert_eq!(db.favourite_ids(b).await.unwrap(), Ids::default());
        // another's mark is not taken off, a missing one is no error
        db.remove_favourite(b, Kind::Track, &t[0]).await.unwrap();
        assert_eq!(db.favourite_ids(a).await.unwrap().tracks.len(), 2);
        db.remove_favourite(a, Kind::Track, &t[0]).await.unwrap();
        db.remove_favourite(a, Kind::Track, &t[0]).await.unwrap();
        assert_eq!(db.favourite_ids(a).await.unwrap().tracks, [t[1].clone()]);
        let (tracks, folders) = db.favourites(a).await.unwrap();
        assert_eq!(tracks[0].path.as_deref(), Some("media/A/2"));
        assert_eq!((tracks[0].at, folders[0].added), (6, 8));
        assert_eq!(folders[0].title, "A");
    }

    #[tokio::test]
    async fn only_what_is_in_the_catalog() {
        let db = fresh().await;
        let a = user(&db, "a").await;
        let (d, t) = settle(&db, vec![folder("A", &["1=a"])], 1).await;
        let nobody = "01234567-89ab-7def-8123-456789abcdef";
        for (kind, id) in [
            (Kind::Track, nobody),
            // a folder is not a file
            (Kind::Track, &d[0]),
            (Kind::Folder, &t[0]),
            // the path's hash of a file without a lasting id; anything at all
            (Kind::Track, "0123456789abcdef"),
            (Kind::Track, ""),
            (Kind::Track, "'; DROP TABLE users; --\0"),
        ] {
            let got = db.add_favourite(a, kind, id, 5).await.unwrap();
            assert_eq!(got, Marked::Unknown, "{id}");
            db.remove_favourite(a, kind, id).await.unwrap();
        }
        assert_eq!(db.favourite_ids(a).await.unwrap(), Ids::default());
    }

    /// What is somebody's favourite is never forgotten, and is itself when it comes back.
    #[tokio::test]
    async fn stays_when_the_file_is_gone() {
        let db = fresh().await;
        let a = user(&db, "a").await;
        // files without a print (Audius's): forgotten once long gone
        let all = || vec![folder("A", &["1", "2"]), folder("B", &["3"])];
        let (d, t) = settle(&db, all(), 1).await;
        let marks = [(Kind::Track, &t[0]), (Kind::Folder, &d[1])];
        for (kind, id) in marks {
            db.add_favourite(a, kind, id, 5).await.unwrap();
        }
        settle(&db, vec![], 10).await;
        db.sweep(10 + 400 * DAY).await.unwrap();
        let (tracks, folders) = db.favourites(a).await.unwrap();
        assert_eq!(
            (tracks[0].id.as_str(), folders[0].id.as_str()),
            (&*t[0], &*d[1])
        );
        let (d2, t2) = settle(&db, all(), 11 + 400 * DAY).await;
        assert_eq!((&t2[0], &d2[1]), (&t[0], &d[1]));
        // nobody's was forgotten
        assert_ne!(t2[1], t[1]);
        // not a favourite any more: goes like the rest
        for (kind, id) in marks {
            db.remove_favourite(a, kind, id).await.unwrap();
        }
        settle(&db, vec![], 12 + 400 * DAY).await;
        db.sweep(13 + 800 * DAY).await.unwrap();
        let (d3, t3) = settle(&db, all(), 14 + 800 * DAY).await;
        assert!(t3[0] != t[0] && d3[1] != d[1]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_more_than_the_limit() {
        let db = std::sync::Arc::new(fresh().await);
        let a = user(&db, "a").await;
        let names: Vec<String> = (0..MAX_FAVOURITES + 3)
            .map(|i| format!("{i}=p{i}"))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (_, t) = settle(&db, vec![folder("A", &names)], 1).await;
        let mut c = db.conn().await.unwrap();
        c.run(
            "INSERT INTO favourite_tracks (user_id, item, added)
             SELECT $1, id, 1 FROM tracks WHERE path NOT IN
             ('media/A/0', 'media/A/1', 'media/A/2', 'media/A/3')",
            &[&a],
        )
        .await
        .unwrap();
        drop(c);
        // one place left, four at once
        let all = t.iter().take(4).cloned().map(|id| {
            let db = db.clone();
            tokio::spawn(async move { db.add_favourite(a, Kind::Track, &id, 5).await.unwrap() })
        });
        let mut got = Vec::new();
        for one in all.collect::<Vec<_>>() {
            got.push(one.await.unwrap());
        }
        let done = got.iter().filter(|m| **m == Marked::Done).count();
        let full = got.iter().filter(|m| **m == Marked::Full).count();
        assert_eq!((done, full), (1, 3));
        // one marked already is not one more
        let again = db.add_favourite(a, Kind::Track, &t[9], 5).await.unwrap();
        assert_eq!(again, Marked::Done);
    }
}
