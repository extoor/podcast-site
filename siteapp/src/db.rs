//! The application's own data in SQLite: users, sessions and sign-ins under way.
//! One connection behind a mutex: every query is small and local.

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::Mutex;

/// The schema, step by step: `user_version` says how many steps a database has had.
const MIGRATIONS: &[&str] = &["
CREATE TABLE users (
    id          INTEGER PRIMARY KEY,
    google_sub  TEXT NOT NULL UNIQUE,
    email       TEXT NOT NULL,
    name        TEXT NOT NULL,
    created     INTEGER NOT NULL,
    last_login  INTEGER NOT NULL,
    blocked     INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE sessions (
    token_hash  TEXT PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    csrf        TEXT NOT NULL,
    created     INTEGER NOT NULL,
    expires     INTEGER NOT NULL
);
CREATE INDEX sessions_user ON sessions(user_id);
CREATE TABLE logins (
    state       TEXT PRIMARY KEY,
    verifier    TEXT NOT NULL,
    nonce       TEXT NOT NULL,
    return_to   TEXT NOT NULL,
    expires     INTEGER NOT NULL
);
"];

/// Sign-ins under way at most (each lives ten minutes).
const MAX_LOGINS: i64 = 10_000;

pub struct Db {
    conn: Mutex<Connection>,
}

/// A signed-in user.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub created: i64,
    pub last_login: i64,
    pub blocked: bool,
}

/// A session found by its token: the user and the session's CSRF token.
#[derive(Debug, Clone)]
pub struct Session {
    pub user: User,
    pub csrf: String,
}

/// A sign-in under way (between the redirect to Google and the way back).
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    pub verifier: String,
    pub nonce: String,
    pub return_to: String,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("не удалось открыть базу {}", path.display()))?;
        Self::init(conn)
    }

    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        let done: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, step) in MIGRATIONS
            .iter()
            .enumerate()
            .skip(usize::try_from(done).unwrap_or(0))
        {
            let tx = conn.transaction()?;
            tx.execute_batch(step)
                .with_context(|| format!("миграция базы {}", i + 1))?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        Ok(f(&conn)?)
    }

    /// Stores a sign-in under way; refused (false) while too many are open: anyone may start
    /// one, so their number is bounded (expired ones are dropped first).
    pub fn add_login(&self, state: &str, login: &Login, now: i64, expires: i64) -> Result<bool> {
        self.with(|c| {
            c.execute("DELETE FROM logins WHERE expires <= ?1", params![now])?;
            let n = c.execute(
                "INSERT INTO logins (state, verifier, nonce, return_to, expires)
                 SELECT ?1, ?2, ?3, ?4, ?5 WHERE (SELECT count(*) FROM logins) < ?6",
                params![
                    state,
                    login.verifier,
                    login.nonce,
                    login.return_to,
                    expires,
                    MAX_LOGINS
                ],
            )?;
            Ok(n == 1)
        })
    }

    /// Takes a sign-in by its state (once: it is deleted), if it has not expired.
    pub fn take_login(&self, state: &str, now: i64) -> Result<Option<Login>> {
        self.with(|c| {
            let login = c
                .query_row(
                    "DELETE FROM logins WHERE state = ?1 AND expires > ?2
                     RETURNING verifier, nonce, return_to",
                    params![state, now],
                    |r| {
                        Ok(Login {
                            verifier: r.get(0)?,
                            nonce: r.get(1)?,
                            return_to: r.get(2)?,
                        })
                    },
                )
                .optional()?;
            Ok(login)
        })
    }

    /// The user of a Google account, made or updated (e-mail and name as Google gives them
    /// now); `None` if the user is blocked.
    pub fn sign_in(&self, sub: &str, email: &str, name: &str, now: i64) -> Result<Option<User>> {
        self.with(|c| {
            c.execute(
                "INSERT INTO users (google_sub, email, name, created, last_login)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT(google_sub) DO UPDATE SET
                     email = excluded.email, name = excluded.name, last_login = excluded.last_login",
                params![sub, email, name, now],
            )?;
            let user = c.query_row(
                "SELECT id, email, name, created, last_login, blocked FROM users WHERE google_sub = ?1",
                params![sub],
                user_row,
            )?;
            Ok((!user.blocked).then_some(user))
        })
    }

    pub fn add_session(
        &self,
        token_hash: &str,
        user_id: i64,
        csrf: &str,
        now: i64,
        expires: i64,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO sessions (token_hash, user_id, csrf, created, expires)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![token_hash, user_id, csrf, now, expires],
            )
        })?;
        Ok(())
    }

    /// The session of a token hash, if it is live and its user not blocked.
    pub fn session(&self, token_hash: &str, now: i64) -> Result<Option<Session>> {
        self.with(|c| {
            c.query_row(
                "SELECT u.id, u.email, u.name, u.created, u.last_login, u.blocked, s.csrf
                 FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires > ?2 AND u.blocked = 0",
                params![token_hash, now],
                |r| {
                    Ok(Session {
                        user: user_row(r)?,
                        csrf: r.get(6)?,
                    })
                },
            )
            .optional()
        })
    }

    pub fn end_session(&self, token_hash: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "DELETE FROM sessions WHERE token_hash = ?1",
                params![token_hash],
            )
        })?;
        Ok(())
    }

    /// Blocks a user (or lets them in again); blocking ends every session of theirs.
    pub fn set_blocked(&self, user_id: i64, blocked: bool) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE users SET blocked = ?2 WHERE id = ?1",
                params![user_id, blocked],
            )?;
            if blocked {
                c.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
            }
            Ok(())
        })
    }

    pub fn users(&self) -> Result<Vec<User>> {
        self.with(|c| {
            let mut q = c.prepare(
                "SELECT id, email, name, created, last_login, blocked FROM users ORDER BY last_login DESC",
            )?;
            q.query_map([], user_row)?.collect()
        })
    }

    /// Drops expired sessions and sign-ins.
    pub fn sweep(&self, now: i64) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM sessions WHERE expires <= ?1", params![now])?;
            c.execute("DELETE FROM logins WHERE expires <= ?1", params![now])?;
            Ok(())
        })
    }
}

fn user_row(r: &rusqlite::Row) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        email: r.get(1)?,
        name: r.get(2)?,
        created: r.get(3)?,
        last_login: r.get(4)?,
        blocked: r.get(5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn users_sessions_logins() {
        let db = Db::memory().unwrap();
        let login = Login {
            verifier: "v".into(),
            nonce: "n".into(),
            return_to: "/".into(),
        };
        assert!(db.add_login("s1", &login, 0, 100).unwrap());
        assert_eq!(db.take_login("s1", 200).unwrap(), None, "expired");
        assert!(db.add_login("s2", &login, 0, 100).unwrap());
        assert_eq!(db.take_login("s2", 50).unwrap(), Some(login));
        assert_eq!(db.take_login("s2", 50).unwrap(), None, "only once");

        let u = db
            .sign_in("sub", "a@example.org", "A", 10)
            .unwrap()
            .unwrap();
        let again = db
            .sign_in("sub", "b@example.org", "B", 20)
            .unwrap()
            .unwrap();
        assert_eq!(u.id, again.id);
        assert_eq!(
            (again.email.as_str(), again.created, again.last_login),
            ("b@example.org", 10, 20)
        );

        db.add_session("h", u.id, "c", 20, 100).unwrap();
        assert_eq!(db.session("h", 50).unwrap().unwrap().user.id, u.id);
        assert!(db.session("h", 100).unwrap().is_none(), "expired");
        db.set_blocked(u.id, true).unwrap();
        assert!(
            db.session("h", 50).unwrap().is_none(),
            "blocking ends sessions"
        );
        assert!(
            db.sign_in("sub", "b@example.org", "B", 30)
                .unwrap()
                .is_none()
        );
        db.set_blocked(u.id, false).unwrap();
        assert!(
            db.sign_in("sub", "b@example.org", "B", 30)
                .unwrap()
                .is_some()
        );
        db.add_session("h2", u.id, "c", 30, 100).unwrap();
        db.end_session("h2").unwrap();
        assert!(db.session("h2", 50).unwrap().is_none());
        assert_eq!(db.users().unwrap().len(), 1);
    }
}
