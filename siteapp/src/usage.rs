//! How much of the added libraries a user takes: at most so many files an hour and so many
//! bytes a day (a stolen session should not carry the collection away in a night). Counted
//! in memory, by the byte ranges the player asks for; the administrators are not limited.
//! The program's limits (its options) are the defaults: an administrator sets the site's
//! in the admin pages (the `settings` table), and a user's own over those.

use crate::db::Db;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Mutex;

/// The limits; 0: none.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Different files a user may start within an hour.
    pub files_per_hour: usize,
    /// Bytes a user may fetch within a day.
    pub bytes_per_day: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            files_per_hour: 60,
            bytes_per_day: 100 << 30,
        }
    }
}

/// The settings keys of the site's limits: files an hour, GB a day.
pub const FILES_KEY: &str = "limit_files";
pub const GB_KEY: &str = "limit_gb";

/// The most a limit may be set to (files an hour, GB a day): past it is no limit, `0`.
pub const MAX_SETTING: i64 = 1_000_000;

impl Limits {
    /// The site's limits: the administrator's settings over these (the program's).
    pub async fn site(self, db: &Db) -> Result<Self> {
        Ok(self.set(db.limits(0, [FILES_KEY, GB_KEY]).await?.1))
    }

    fn set(self, [files, gb]: [Option<String>; 2]) -> Self {
        let number = |v: Option<String>| v.and_then(|v| v.parse::<i64>().ok());
        self.with(number(files), number(gb))
    }

    /// `user`'s limits: their own over the site's.
    pub async fn of(self, db: &Db, user: i64) -> Result<Self> {
        let ((files, gb), site) = db.limits(user, [FILES_KEY, GB_KEY]).await?;
        Ok(self.set(site).with(files, gb))
    }

    /// These with the limits given (files an hour, GB a day; `None`: kept) over them.
    fn with(self, files: Option<i64>, gb: Option<i64>) -> Self {
        let fit = |v: i64| v.clamp(0, MAX_SETTING);
        Self {
            files_per_hour: files.map_or(self.files_per_hour, |f| {
                usize::try_from(fit(f)).unwrap_or(0)
            }),
            bytes_per_day: gb.map_or(self.bytes_per_day, |g| {
                u64::try_from(fit(g)).unwrap_or(0) << 30
            }),
        }
    }
}

/// Which limit a request would go past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exceeded {
    Files,
    Bytes,
}

#[derive(Default)]
struct Recent {
    /// The files started within the last hour: when, which.
    files: Vec<(i64, String)>,
    /// The bytes fetched within the last day, by the minute.
    bytes: Vec<(i64, u64)>,
    /// When the user was last told off in the log (once an hour); never: none.
    logged: Option<i64>,
}

/// Every user's recent use.
#[derive(Default)]
pub struct Usage {
    users: Mutex<HashMap<i64, Recent>>,
}

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

impl Usage {
    /// Counts `bytes` of `path` for `user` at `now` if the limits allow it; else which one
    /// it would go past (nothing counted) and whether to log it (first time this hour).
    pub fn take(
        &self,
        limits: Limits,
        user: i64,
        path: &str,
        bytes: u64,
        now: i64,
    ) -> std::result::Result<(), (Exceeded, bool)> {
        let mut users = self.users.lock().unwrap_or_else(|e| e.into_inner());
        let r = users.entry(user).or_default();
        r.files.retain(|(t, _)| *t > now - HOUR);
        r.bytes.retain(|(t, _)| *t > now - DAY);
        let new_file = !r.files.iter().any(|(_, p)| p == path);
        let total: u64 = r.bytes.iter().map(|(_, b)| b).sum();
        let over =
            if limits.files_per_hour > 0 && new_file && r.files.len() >= limits.files_per_hour {
                Some(Exceeded::Files)
            } else if limits.bytes_per_day > 0 && total.saturating_add(bytes) > limits.bytes_per_day
            {
                Some(Exceeded::Bytes)
            } else {
                None
            };
        if let Some(e) = over {
            let log = r.logged.is_none_or(|t| t <= now - HOUR);
            if log {
                r.logged = Some(now);
            }
            return Err((e, log));
        }
        if new_file {
            r.files.push((now, path.to_owned()));
        }
        let minute = now - now.rem_euclid(60);
        match r.bytes.last_mut() {
            Some((t, b)) if *t == minute => *b = b.saturating_add(bytes),
            _ => r.bytes.push((minute, bytes)),
        }
        Ok(())
    }

    /// Forgets users idle for a day (their counts are all past).
    pub fn sweep(&self, now: i64) {
        let mut users = self.users.lock().unwrap_or_else(|e| e.into_inner());
        users.retain(|_, r| {
            r.bytes.iter().any(|(t, _)| *t > now - DAY)
                || r.files.iter().any(|(t, _)| *t > now - HOUR)
        });
    }
}

/// The bytes a request asks for of a file of `size`: its `Range` (`bytes=a-b`, `a-`, `-n`,
/// several), else the whole file; a range the server would not take counts as the file.
pub fn requested(range: Option<&str>, size: u64) -> u64 {
    let Some(spec) = range.and_then(|r| r.trim().strip_prefix("bytes=")) else {
        return size;
    };
    let mut total = 0u64;
    for part in spec.split(',') {
        let part = part.trim();
        let Some((a, b)) = part.split_once('-') else {
            return size;
        };
        let n = match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
            (Some(a), Some(b)) if a <= b => b.min(size.saturating_sub(1)).saturating_sub(a) + 1,
            (Some(a), None) if b.is_empty() => size.saturating_sub(a),
            (None, Some(n)) if a.is_empty() => n.min(size),
            _ => return size,
        };
        total = total.saturating_add(n);
    }
    total.min(size.saturating_mul(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(requested(None, 1000), 1000);
        assert_eq!(requested(Some("bytes=0-99"), 1000), 100);
        assert_eq!(requested(Some("bytes=900-"), 1000), 100);
        assert_eq!(requested(Some("bytes=-10"), 1000), 10);
        assert_eq!(requested(Some("bytes=0-9, 20-29"), 1000), 20);
        assert_eq!(requested(Some("bytes=990-5000"), 1000), 10);
        assert_eq!(requested(Some("bytes=x-y"), 1000), 1000);
        assert_eq!(requested(Some("items=0-9"), 1000), 1000);
    }

    #[test]
    fn limits() {
        let u = Usage::default();
        let l = Limits {
            files_per_hour: 2,
            bytes_per_day: 1000,
        };
        assert_eq!(u.take(l, 1, "a", 100, 0), Ok(()));
        assert_eq!(u.take(l, 1, "b", 100, 10), Ok(()));
        // the same files again: no new file
        assert_eq!(u.take(l, 1, "a", 100, 20), Ok(()));
        assert_eq!(u.take(l, 1, "c", 100, 30), Err((Exceeded::Files, true)));
        assert_eq!(
            u.take(l, 1, "c", 100, 40),
            Err((Exceeded::Files, false)),
            "logged once"
        );
        assert_eq!(u.take(l, 2, "c", 100, 40), Ok(()), "another user");
        // an hour on, the files are past; the bytes are not
        assert_eq!(u.take(l, 1, "c", 600, HOUR + 31), Ok(()));
        assert_eq!(
            u.take(l, 1, "c", 200, HOUR + 32),
            Err((Exceeded::Bytes, true))
        );
        assert_eq!(u.take(l, 1, "c", 100, DAY + 100), Ok(()), "a day on");
        let none = Limits {
            files_per_hour: 0,
            bytes_per_day: 0,
        };
        for i in 0..100 {
            assert_eq!(u.take(none, 3, &i.to_string(), 1 << 40, 0), Ok(()));
        }
        u.sweep(3 * DAY);
        assert!(u.users.lock().unwrap().is_empty());
    }
}
