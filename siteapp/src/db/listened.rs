//! What a user listened to lately: a file once, the last ones only.

use super::favourites::{KnownTrack, is_id};
use super::{Db, Lock, T, lock};
use anyhow::Result;

/// The last files of a user that are kept.
pub const MAX_LISTENED: i64 = 500;

/// A file being listened to, as the player says it.
#[derive(Debug, Clone, Default)]
pub struct Heard {
    pub id: String,
    /// Seconds from its start; 0: to its end.
    pub pos: i64,
    /// It was just put on (not said of this listening yet).
    pub first: bool,
    /// The list it plays from (`listened.place`); empty: not known.
    pub place: String,
}

/// A file listened to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listened {
    pub track: KnownTrack,
    pub pos: i64,
    pub times: i64,
    pub place: String,
}

impl Db {
    /// Whether the user's listening is kept.
    pub async fn keeps_history(&self, user: i64) -> Result<bool> {
        let mut c = self.conn().await?;
        let sql = "SELECT history FROM users WHERE id = $1";
        Ok(match c.all(sql, &[&user]).await?.first() {
            Some(r) => r.try_get(0)?,
            None => false,
        })
    }

    /// Keeps the user's listening from now on, or not; not — what was kept goes.
    pub async fn set_history(&self, user: i64, on: bool) -> Result<()> {
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Listened).await?;
        c.run("UPDATE users SET history = $2 WHERE id = $1", &[&user, &on])
            .await?;
        if !on {
            c.run("DELETE FROM listened WHERE user_id = $1", &[&user])
                .await?;
        }
        c.commit().await
    }

    /// Notes what the user listens to; nothing for one who keeps no history, or for a file that
    /// is not in the catalog. Past [`MAX_LISTENED`] the oldest goes.
    pub async fn listened(&self, user: i64, h: &Heard, now: i64) -> Result<bool> {
        if !is_id(&h.id) {
            return Ok(false);
        }
        let mut c = self.conn().await?;
        c.begin().await?;
        // against a history just turned off, and for the count
        lock(&mut c, Lock::Listened).await?;
        let noted = c
            .run(
                "INSERT INTO listened AS l (user_id, item, at, pos, place)
                 SELECT u.id, t.id, $3, $4, $6 FROM users u, tracks t
                 WHERE u.id = $1 AND u.history AND t.id = $2::text::uuid
                 ON CONFLICT (user_id, item) DO UPDATE SET at = EXCLUDED.at, pos = EXCLUDED.pos,
                     times = l.times + $5,
                     place = CASE WHEN EXCLUDED.place = '' THEN l.place ELSE EXCLUDED.place END",
                &[
                    &user,
                    &h.id,
                    &now,
                    &h.pos,
                    &i64::from(h.first),
                    &T(&h.place),
                ],
            )
            .await?
            > 0;
        if noted && h.first {
            c.run(
                "DELETE FROM listened WHERE user_id = $1 AND item IN
                 (SELECT item FROM listened WHERE user_id = $1
                  ORDER BY at DESC, item DESC OFFSET $2)",
                &[&user, &MAX_LISTENED],
            )
            .await?;
        }
        c.commit().await?;
        Ok(noted)
    }

    /// What the user listened to, the last first, [`MAX_LISTENED`] at most (`only`: so many).
    pub async fn recent(&self, user: i64, only: i64) -> Result<Vec<Listened>> {
        let mut c = self.conn().await?;
        c.all(
            "SELECT t.id::text, l.at, t.path, t.title, t.artist, t.album, t.duration,
                    l.pos, l.times, l.place
             FROM listened l JOIN tracks t ON t.id = l.item
             WHERE l.user_id = $1 ORDER BY l.at DESC, l.item DESC LIMIT $2",
            &[&user, &only.clamp(1, MAX_LISTENED)],
        )
        .await?
        .iter()
        .map(|r| {
            Ok(Listened {
                track: KnownTrack::of(r)?,
                pos: r.try_get(7)?,
                times: r.try_get(8)?,
                place: r.try_get(9)?,
            })
        })
        .collect()
    }

    /// Forgets one file, or all of them (`None`).
    pub async fn forget(&self, user: i64, id: Option<&str>) -> Result<()> {
        let mut c = self.conn().await?;
        match id {
            Some(id) if is_id(id) => {
                let sql = "DELETE FROM listened WHERE user_id = $1 AND item = $2::text::uuid";
                c.run(sql, &[&user, &id]).await?;
            }
            Some(_) => {}
            None => {
                c.run("DELETE FROM listened WHERE user_id = $1", &[&user])
                    .await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::tests::folder;
    use super::super::testing::fresh;
    use super::*;

    async fn made(files: &[&str]) -> (Db, i64, Vec<String>) {
        let db = fresh().await;
        let u = db.sign_in("a", "a@example.org", "a", 10).await.unwrap().id;
        let mut all = [folder("A", files)];
        db.settle_catalog(&mut all, 1).await.unwrap();
        let ids = all[0].episodes.iter().map(|e| e.id.clone().unwrap());
        (db, u, ids.collect())
    }

    fn heard(id: &str, pos: i64, first: bool, place: &str) -> Heard {
        Heard {
            id: id.into(),
            pos,
            first,
            place: place.into(),
        }
    }

    #[tokio::test]
    async fn a_file_once_with_its_last_place() {
        let (db, u, t) = made(&["1=a", "2=b"]).await;
        let other = db.sign_in("b", "b@example.org", "b", 10).await.unwrap().id;
        for (h, at) in [
            (heard(&t[0], 30, true, "mp3/folders/a"), 100),
            (heard(&t[0], 90, false, ""), 160),
            (heard(&t[1], 40, true, ""), 200),
            // again another day, from another list, to its end
            (heard(&t[0], 50, true, "mp3/podcasts/z"), 300),
            (heard(&t[0], 0, false, "mp3/podcasts/z"), 400),
        ] {
            assert!(db.listened(u, &h, at).await.unwrap());
        }
        let all = db.recent(u, 10).await.unwrap();
        let seen: Vec<_> = (all.iter())
            .map(|l| {
                (
                    l.track.id.as_str(),
                    l.track.at,
                    l.pos,
                    l.times,
                    l.place.as_str(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (t[0].as_str(), 400, 0, 2, "mp3/podcasts/z"),
                (t[1].as_str(), 200, 40, 1, "")
            ]
        );
        assert_eq!(db.recent(u, 1).await.unwrap().len(), 1);
        assert!(db.recent(other, 10).await.unwrap().is_empty());
        db.forget(other, None).await.unwrap();
        db.forget(u, Some(&t[0])).await.unwrap();
        db.forget(u, Some("'")).await.unwrap();
        assert_eq!(db.recent(u, 10).await.unwrap()[0].track.id, t[1]);
        // none such
        for id in [
            "01234567-89ab-7def-8123-456789abcdef",
            "0123456789abcdef",
            "",
        ] {
            assert!(!db.listened(u, &heard(id, 1, true, ""), 500).await.unwrap());
        }
        assert!(
            !db.listened(999, &heard(&t[0], 1, true, ""), 500)
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn a_history_turned_off_keeps_nothing() {
        let (db, u, t) = made(&["1=a"]).await;
        assert!(db.keeps_history(u).await.unwrap());
        db.listened(u, &heard(&t[0], 30, true, ""), 1)
            .await
            .unwrap();
        db.set_history(u, false).await.unwrap();
        assert!(!db.keeps_history(u).await.unwrap() && db.recent(u, 10).await.unwrap().is_empty());
        assert!(
            !db.listened(u, &heard(&t[0], 60, false, ""), 2)
                .await
                .unwrap()
        );
        assert!(db.recent(u, 10).await.unwrap().is_empty());
        db.set_history(u, true).await.unwrap();
        assert!(
            db.listened(u, &heard(&t[0], 90, false, ""), 3)
                .await
                .unwrap()
        );
        assert_eq!(db.recent(u, 10).await.unwrap()[0].times, 1);
        assert!(!db.keeps_history(999).await.unwrap());
    }

    #[tokio::test]
    async fn the_oldest_goes() {
        let names: Vec<String> = (0..MAX_LISTENED + 2).map(|i| format!("{i}=p{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (db, u, t) = made(&names).await;
        let mut c = db.conn().await.unwrap();
        c.run(
            "INSERT INTO listened (user_id, item, at)
             SELECT $1, id, 10 FROM tracks WHERE path NOT IN ('media/A/0', 'media/A/1')",
            &[&u],
        )
        .await
        .unwrap();
        drop(c);
        db.listened(u, &heard(&t[0], 5, true, ""), 20)
            .await
            .unwrap();
        let all = db.recent(u, MAX_LISTENED * 2).await.unwrap();
        assert_eq!(all.len() as i64, MAX_LISTENED);
        assert_eq!(all[0].track.id, t[0]);
    }
}
