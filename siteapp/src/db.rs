//! The application's own data in SQLite: users, sessions and sign-ins under way.
//! One connection behind a mutex: every query is small and local.

use anyhow::{Context, Result, bail};
use podscan::catalog::SectionDef;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The schema, step by step: `user_version` says how many steps a database has had.
const MIGRATIONS: &[&str] = &[
    "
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
",
    "
CREATE TABLE login_log (
    id          INTEGER PRIMARY KEY,
    time        INTEGER NOT NULL,
    user_id     INTEGER REFERENCES users(id) ON DELETE SET NULL,
    email       TEXT NOT NULL DEFAULT '',
    event       TEXT NOT NULL,
    detail      TEXT NOT NULL DEFAULT '',
    ip          TEXT NOT NULL DEFAULT '',
    agent       TEXT NOT NULL DEFAULT ''
);
CREATE INDEX login_log_user ON login_log(user_id, id);
",
    "
ALTER TABLE users ADD COLUMN nick TEXT NOT NULL DEFAULT '';
-- the nickname in lower case (Unicode, by the application: NOCASE folds ASCII only)
ALTER TABLE users ADD COLUMN nick_key TEXT NOT NULL DEFAULT '';
CREATE UNIQUE INDEX users_nick ON users(nick_key) WHERE nick_key <> '';
",
    "
-- the site's sections, in the switcher's order: each one's definition as JSON
-- (podscan::catalog::SectionDef); empty: the presets
CREATE TABLE sections (
    pos         INTEGER PRIMARY KEY,
    def         TEXT NOT NULL
);
",
    "
-- passkeys (WebAuthn), added to an account after a Google sign-in. The user handle the
-- authenticators keep: random, made with the first passkey (never the e-mail).
ALTER TABLE users ADD COLUMN webauthn_id BLOB;
CREATE UNIQUE INDEX users_webauthn ON users(webauthn_id) WHERE webauthn_id IS NOT NULL;
CREATE TABLE passkeys (
    id          INTEGER PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    cred_id     BLOB NOT NULL UNIQUE,
    -- DER SubjectPublicKeyInfo and its COSE algorithm (-7 ES256, -8 EdDSA, -257 RS256)
    public_key  BLOB NOT NULL,
    alg         INTEGER NOT NULL,
    sign_count  INTEGER NOT NULL DEFAULT 0,
    name        TEXT NOT NULL DEFAULT '',
    created     INTEGER NOT NULL,
    last_used   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX passkeys_user ON passkeys(user_id);
-- a ceremony under way: the challenge, by the id in the browser's cookie; user_id: whose
-- passkey is being added (none: a sign-in)
CREATE TABLE challenges (
    id          TEXT PRIMARY KEY,
    challenge   TEXT NOT NULL,
    user_id     INTEGER REFERENCES users(id) ON DELETE CASCADE,
    expires     INTEGER NOT NULL
);
",
    "
-- where a session is used from (the last request), and when: the profile lists them, a
-- session unused for SESSION_IDLE ends
ALTER TABLE sessions ADD COLUMN ip TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN agent TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN last_seen INTEGER NOT NULL DEFAULT 0;
UPDATE sessions SET last_seen = created;
",
    "
-- the added libraries' files a user took, by the hour: from where, how much
CREATE TABLE file_log (
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    hour        INTEGER NOT NULL,
    path        TEXT NOT NULL,
    ip          TEXT NOT NULL DEFAULT '',
    agent       TEXT NOT NULL DEFAULT '',
    bytes       INTEGER NOT NULL DEFAULT 0,
    requests    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, hour, path)
);
CREATE INDEX file_log_hour ON file_log(hour);
",
    "
-- the site's settings an administrator changes (absent: the program's defaults)
CREATE TABLE settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL
);
-- a user's own limits on the added libraries' files (NULL: the site's)
ALTER TABLE users ADD COLUMN limit_files INTEGER;
ALTER TABLE users ADD COLUMN limit_gb INTEGER;
",
    "
-- the site's app (Quasar Player) on a user's phone: its key (DPoP, the thumbprint and the
-- public point), its tokens' hashes; deleting the row revokes it
CREATE TABLE devices (
    id              INTEGER PRIMARY KEY,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    jkt             TEXT NOT NULL UNIQUE,
    point           BLOB NOT NULL,
    -- the key its signed links to files are made with (random, never sent)
    link_key        TEXT NOT NULL,
    access_hash     TEXT NOT NULL UNIQUE,
    access_until    INTEGER NOT NULL,
    refresh_hash    TEXT NOT NULL UNIQUE,
    refresh_until   INTEGER NOT NULL,
    -- the refresh token just replaced and when: used again soon (an answer lost on the way)
    -- it gets a new pair, later it revokes the device
    prev_hash       TEXT NOT NULL DEFAULT '',
    rotated         INTEGER NOT NULL DEFAULT 0,
    created         INTEGER NOT NULL,
    last_seen       INTEGER NOT NULL,
    ip              TEXT NOT NULL DEFAULT '',
    agent           TEXT NOT NULL DEFAULT ''
);
CREATE INDEX devices_user ON devices(user_id);
CREATE INDEX devices_prev ON devices(prev_hash) WHERE prev_hash <> '';
-- an app's sign-in allowed in the browser: the code's hash (good once), whose, the PKCE
-- challenge it must answer
CREATE TABLE app_codes (
    code_hash   TEXT PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    challenge   TEXT NOT NULL,
    expires     INTEGER NOT NULL
);
",
];

/// `<file>.<suffix>` beside `path`.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{suffix}"));
    path.with_file_name(name)
}

/// A consistent copy of the database to `to` (through a temporary file: `VACUUM INTO`
/// writes only a new file, and a half-written copy never takes the old one's place).
fn copy(conn: &Connection, to: &Path) -> Result<()> {
    let tmp = beside(to, "tmp");
    let _ = std::fs::remove_file(&tmp);
    let target = tmp.to_str().context("путь копии базы — не UTF-8")?;
    conn.execute("VACUUM INTO ?1", [target])?;
    std::fs::rename(&tmp, to)?;
    Ok(())
}

/// A session not used this long ends (besides its own lifetime, `expires`).
pub const SESSION_IDLE: i64 = 7 * 24 * 3600;

/// Sign-ins under way at most (each lives ten minutes).
const MAX_LOGINS: i64 = 10_000;

/// Passkeys a user may have.
pub const MAX_PASSKEYS: i64 = 10;

/// The sign-in log keeps this many entries at most (failed sign-ins can be made by anyone)
/// and none older than `LOG_DAYS`.
const MAX_LOG: i64 = 10_000;
pub const LOG_DAYS: i64 = 180;

/// What happened, in the sign-in log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// Signed in.
    In,
    /// A blocked user tried to sign in.
    Blocked,
    /// A sign-in that did not finish (cancelled, stale, refused by Google…).
    Failed,
    /// Signed out.
    Out,
    /// A session used from another address or browser than before (stolen?).
    Moved,
    /// A user went past a limit of the added libraries (files an hour, bytes a day).
    Limit,
}

impl Event {
    pub fn as_str(self) -> &'static str {
        match self {
            Event::In => "in",
            Event::Blocked => "blocked",
            Event::Failed => "failed",
            Event::Out => "out",
            Event::Moved => "moved",
            Event::Limit => "limit",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "in" => Event::In,
            "blocked" => Event::Blocked,
            "out" => Event::Out,
            "moved" => Event::Moved,
            "limit" => Event::Limit,
            _ => Event::Failed,
        }
    }
}

/// An entry of the sign-in log.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub id: i64,
    pub time: i64,
    pub user_id: Option<i64>,
    pub email: String,
    pub event: Event,
    /// Why a sign-in failed (for the administrator; empty otherwise).
    pub detail: String,
    pub ip: String,
    /// The browser's User-Agent.
    pub agent: String,
}

pub struct Db {
    conn: Mutex<Connection>,
    /// The file (none: in memory): its copies go beside it.
    path: Option<PathBuf>,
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
    /// The nickname the user (or an administrator) chose; empty: none.
    pub nick: String,
}

impl User {
    /// The name to show: the nickname, else the name Google gave, else the e-mail's local part.
    pub fn shown_name(&self) -> &str {
        [self.nick.trim(), self.name.trim()]
            .into_iter()
            .find(|v| !v.is_empty())
            .unwrap_or_else(|| self.email.split('@').next().unwrap_or_default())
    }
}

/// A nickname as typed, checked: trimmed, inner spaces collapsed, 2–32 characters, letters,
/// digits, spaces and `._-` only (no look-alike punctuation, no markup); empty clears it.
pub fn clean_nick(raw: &str) -> Option<String> {
    let nick = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = nick.chars().count();
    let ok = nick.is_empty()
        || ((2..=32).contains(&n)
            && nick
                .chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || "._-".contains(c)));
    ok.then_some(nick)
}

/// Why a nickname was not set.
#[derive(Debug, PartialEq)]
pub enum NickError {
    /// Not a nickname (see `clean_nick`).
    Invalid,
    /// Someone else has it (case ignored, in any script).
    Taken,
}

/// A session found by its token: the user and the session's CSRF token.
#[derive(Debug, Clone)]
pub struct Session {
    pub user: User,
    pub csrf: String,
    /// Where it was used from last (`Client`), and when.
    pub ip: String,
    pub agent: String,
    pub last_seen: i64,
    /// Its row: names it in a signed link (`links`), never the token's hash.
    pub row: i64,
}

/// A session and its user, as `session_row` reads them.
const SESSION_SELECT: &str =
    "SELECT u.id, u.email, u.name, u.created, u.last_login, u.blocked, u.nick, s.csrf,
            s.ip, s.agent, s.last_seen, s.rowid, s.token_hash
     FROM sessions s JOIN users u ON u.id = s.user_id";
/// Not expired, not idle too long, its user not blocked (`?2` now, `?3` the idle limit).
const SESSION_LIVE: &str = "AND s.expires > ?2 AND s.last_seen > ?2 - ?3 AND u.blocked = 0";

fn session_row(r: &rusqlite::Row) -> rusqlite::Result<(String, Session)> {
    Ok((
        r.get(12)?,
        Session {
            user: user_row(r)?,
            csrf: r.get(7)?,
            ip: r.get(8)?,
            agent: r.get(9)?,
            last_seen: r.get(10)?,
            row: r.get(11)?,
        },
    ))
}

/// The site's app on a phone (`device`): its user and where it was used from last.
#[derive(Debug, Clone)]
pub struct Device {
    pub id: i64,
    pub user: User,
    pub name: String,
    /// Its key's thumbprint (RFC 7638): every request's proof must be signed with it.
    pub jkt: String,
    pub created: i64,
    pub last_seen: i64,
    pub ip: String,
    pub agent: String,
}

/// A device's new tokens' hashes and how long each lives.
#[derive(Debug, Clone)]
pub struct Tokens {
    pub access_hash: String,
    pub access_until: i64,
    pub refresh_hash: String,
    pub refresh_until: i64,
}

/// What a refresh token is: the device's current one, the one it just replaced (and when),
/// or none.
#[derive(Debug)]
pub enum Refresh {
    Current(Device),
    Previous(Device, i64),
    Unknown,
}

/// A device and its user, as `device_row` reads them (blocked users are left out by the
/// queries).
const DEVICE_SELECT: &str =
    "SELECT u.id, u.email, u.name, u.created, u.last_login, u.blocked, u.nick,
            d.id, d.name, d.jkt, d.created, d.last_seen, d.ip, d.agent, d.rotated, d.link_key
     FROM devices d JOIN users u ON u.id = d.user_id";

fn device_row(r: &rusqlite::Row) -> rusqlite::Result<Device> {
    Ok(Device {
        user: user_row(r)?,
        id: r.get(7)?,
        name: r.get(8)?,
        jkt: r.get(9)?,
        created: r.get(10)?,
        last_seen: r.get(11)?,
        ip: r.get(12)?,
        agent: r.get(13)?,
    })
}

/// App sign-ins allowed and not taken yet, at most (each lives a minute).
const MAX_APP_CODES: i64 = 1_000;

/// Devices a user may have.
pub const MAX_DEVICES: i64 = 20;

/// A user's file of the added libraries within an hour.
#[derive(Debug, Clone, PartialEq)]
pub struct FileUse {
    /// Unix hours.
    pub hour: i64,
    pub path: String,
    pub ip: String,
    pub agent: String,
    pub bytes: i64,
}

/// A session as the profile lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    /// Its row: names it in forms (never the token's hash).
    pub id: i64,
    pub created: i64,
    pub last_seen: i64,
    pub ip: String,
    pub agent: String,
    /// The session of the browser asking.
    pub current: bool,
}

/// A passkey of a user.
#[derive(Debug, Clone, PartialEq)]
pub struct Passkey {
    pub id: i64,
    pub user_id: i64,
    pub cred_id: Vec<u8>,
    pub public_key: Vec<u8>,
    pub alg: i64,
    pub sign_count: u32,
    pub name: String,
    pub created: i64,
    pub last_used: i64,
}

fn passkey_row(r: &rusqlite::Row) -> rusqlite::Result<Passkey> {
    Ok(Passkey {
        id: r.get(0)?,
        user_id: r.get(1)?,
        cred_id: r.get(2)?,
        public_key: r.get(3)?,
        alg: r.get(4)?,
        sign_count: r.get(5)?,
        name: r.get(6)?,
        created: r.get(7)?,
        last_used: r.get(8)?,
    })
}

const PASSKEY_COLS: &str =
    "p.id, p.user_id, p.cred_id, p.public_key, p.alg, p.sign_count, p.name, p.created, p.last_used";

/// A sign-in under way (between the redirect to Google and the way back).
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    pub verifier: String,
    pub nonce: String,
    pub return_to: String,
}

impl Db {
    /// Opens the database at `path` (made if missing) and brings its schema up to date.
    /// A database a newer program made is refused (this one would not know its tables);
    /// before a schema change the database is copied beside it (`<file>.v<N>.bak`).
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("не удалось открыть базу {}", path.display()))?;
        Self::init(conn, Some(path.to_owned()))
    }

    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, None)
    }

    /// The database at `from` copied to `to` (consistent, its WAL included), unless `to`
    /// is there: a database moved to a volume of its own takes the old one along.
    pub fn adopt(from: &Path, to: &Path) -> Result<bool> {
        if to.exists() || !from.is_file() || from == to {
            return Ok(false);
        }
        let conn = Connection::open(from)
            .with_context(|| format!("не удалось открыть базу {}", from.display()))?;
        copy(&conn, to).with_context(|| format!("копия базы в {}", to.display()))?;
        Ok(true)
    }

    /// The database copied to `<file>.daily.bak` (replacing the last one).
    pub fn backup(&self) -> Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        copy(&conn, &beside(path, "daily.bak"))
    }

    fn init(mut conn: Connection, path: Option<PathBuf>) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        let done: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let known = MIGRATIONS.len() as i64;
        if done > known {
            bail!(
                "база новее программы: версия схемы {done}, эта программа знает до {known}; \
                 запустите программу новее или верните копию базы (*.bak рядом с ней)"
            );
        }
        if done > 0
            && done < known
            && let Some(p) = &path
        {
            let to = beside(p, &format!("v{done}.bak"));
            copy(&conn, &to)
                .with_context(|| format!("копия базы перед миграцией: {}", to.display()))?;
            qlog::info!(
                "База: копия перед миграцией {done} → {known}: {}",
                to.display()
            );
        }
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
            path,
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

    /// Where a sign-in under way is to end; it stays.
    pub fn login_return(&self, state: &str, now: i64) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row(
                "SELECT return_to FROM logins WHERE state = ?1 AND expires > ?2",
                params![state, now],
                |r| r.get(0),
            )
            .optional()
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
    /// now); the caller checks `blocked`.
    pub fn sign_in(&self, sub: &str, email: &str, name: &str, now: i64) -> Result<User> {
        self.with(|c| {
            c.execute(
                "INSERT INTO users (google_sub, email, name, created, last_login)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT(google_sub) DO UPDATE SET
                     email = excluded.email, name = excluded.name, last_login = excluded.last_login",
                params![sub, email, name, now],
            )?;
            c.query_row(
                "SELECT id, email, name, created, last_login, blocked, nick FROM users WHERE google_sub = ?1",
                params![sub],
                user_row,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_session(
        &self,
        token_hash: &str,
        user_id: i64,
        csrf: &str,
        now: i64,
        expires: i64,
        ip: &str,
        agent: &str,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO sessions (token_hash, user_id, csrf, created, expires, ip, agent, last_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?4)",
                params![token_hash, user_id, csrf, now, expires, ip, agent],
            )
        })?;
        Ok(())
    }

    /// The session of a token hash, if it is live (not past its lifetime, used within
    /// `SESSION_IDLE`) and its user not blocked.
    pub fn session(&self, token_hash: &str, now: i64) -> Result<Option<Session>> {
        self.with(|c| {
            c.query_row(
                &format!("{SESSION_SELECT} WHERE s.token_hash = ?1 {SESSION_LIVE}"),
                params![token_hash, now, SESSION_IDLE],
                |r| session_row(r).map(|(_, s)| s),
            )
            .optional()
        })
    }

    /// A session by its row (a signed link names it), live, its user not blocked; with
    /// its token's hash (what the link is signed with).
    pub fn session_by_row(&self, row: i64, now: i64) -> Result<Option<(String, Session)>> {
        self.with(|c| {
            c.query_row(
                &format!("{SESSION_SELECT} WHERE s.rowid = ?1 {SESSION_LIVE}"),
                params![row, now, SESSION_IDLE],
                session_row,
            )
            .optional()
        })
    }

    /// A session used now, from this address and browser.
    pub fn touch_session(&self, token_hash: &str, now: i64, ip: &str, agent: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE sessions SET last_seen = ?2, ip = ?3, agent = ?4 WHERE token_hash = ?1",
                params![token_hash, now, ip, agent],
            )
        })?;
        Ok(())
    }

    /// A user's live sessions, the most recently used first; `current`: the asking
    /// browser's (its token's hash).
    pub fn user_sessions(&self, user_id: i64, now: i64, current: &str) -> Result<Vec<SessionInfo>> {
        self.with(|c| {
            let mut q = c.prepare(
                "SELECT rowid, created, last_seen, ip, agent, token_hash = ?4 FROM sessions
                 WHERE user_id = ?1 AND expires > ?2 AND last_seen > ?2 - ?3
                 ORDER BY last_seen DESC",
            )?;
            q.query_map(params![user_id, now, SESSION_IDLE, current], |r| {
                Ok(SessionInfo {
                    id: r.get(0)?,
                    created: r.get(1)?,
                    last_seen: r.get(2)?,
                    ip: r.get(3)?,
                    agent: r.get(4)?,
                    current: r.get(5)?,
                })
            })?
            .collect()
        })
    }

    /// Ends a session of a user, by its row (another user's: nothing).
    pub fn end_user_session(&self, user_id: i64, id: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND rowid = ?2",
                params![user_id, id],
            )
        })?;
        Ok(())
    }

    /// Ends a user's sessions but the one of `keep` (a token's hash; empty: all of them).
    pub fn end_sessions(&self, user_id: i64, keep: &str) -> Result<usize> {
        self.with(|c| {
            c.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
                params![user_id, keep],
            )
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

    /// Sets a user's nickname (`clean_nick` first; empty clears it).
    pub fn set_nick(&self, user_id: i64, raw: &str) -> Result<std::result::Result<(), NickError>> {
        let Some(nick) = clean_nick(raw) else {
            return Ok(Err(NickError::Invalid));
        };
        self.with(|c| {
            match c.execute(
                "UPDATE users SET nick = ?2, nick_key = ?3 WHERE id = ?1",
                params![user_id, nick, nick.to_lowercase()],
            ) {
                Ok(_) => Ok(Ok(())),
                Err(rusqlite::Error::SqliteFailure(e, _))
                    if e.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    Ok(Err(NickError::Taken))
                }
                Err(e) => Err(e),
            }
        })
    }

    /// The site's sections, in order; the presets until an administrator saves a list.
    pub fn sections(&self) -> Result<Vec<SectionDef>> {
        let defs: Vec<String> = self.with(|c| {
            let mut q = c.prepare("SELECT def FROM sections ORDER BY pos")?;
            q.query_map([], |r| r.get(0))?.collect()
        })?;
        if defs.is_empty() {
            return Ok(podscan::catalog::presets());
        }
        defs.iter()
            .map(|d| serde_json::from_str(d).context("раздел в базе не читается"))
            .collect()
    }

    /// Replaces the list of sections (checked by the caller: `check_sections`).
    pub fn set_sections(&self, defs: &[SectionDef]) -> Result<()> {
        let rows: Vec<String> = defs
            .iter()
            .map(serde_json::to_string)
            .collect::<std::result::Result<_, _>>()?;
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM sections", [])?;
        for (i, def) in rows.iter().enumerate() {
            tx.execute(
                "INSERT INTO sections (pos, def) VALUES (?1, ?2)",
                params![i as i64, def],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn users(&self) -> Result<Vec<User>> {
        self.with(|c| {
            let mut q = c.prepare(
                "SELECT id, email, name, created, last_login, blocked, nick FROM users ORDER BY last_login DESC",
            )?;
            q.query_map([], user_row)?.collect()
        })
    }

    /// A setting an administrator made (`None`: not made, the program's default).
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
        })
    }

    /// Makes a setting (`None`: back to the program's default).
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        self.with(|c| {
            match value {
                Some(v) => c.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, v],
                )?,
                None => c.execute("DELETE FROM settings WHERE key = ?1", [key])?,
            };
            Ok(())
        })
    }

    /// A user's own limits: files an hour, GB a day (`None`: the site's).
    pub fn user_limits(&self, id: i64) -> Result<(Option<i64>, Option<i64>)> {
        self.with(|c| {
            c.query_row(
                "SELECT limit_files, limit_gb FROM users WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map(Option::unwrap_or_default)
        })
    }

    /// Sets a user's own limits (`None`: the site's).
    pub fn set_user_limits(&self, id: i64, files: Option<i64>, gb: Option<i64>) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE users SET limit_files = ?2, limit_gb = ?3 WHERE id = ?1",
                params![id, files, gb],
            )?;
            Ok(())
        })
    }

    /// Adds an entry to the sign-in log (and drops the oldest past `MAX_LOG`).
    pub fn log(&self, e: &LogEntry) -> Result<()> {
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        self.with(|c| {
            c.execute(
                "INSERT INTO login_log (time, user_id, email, event, detail, ip, agent)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    e.time,
                    e.user_id,
                    cut(&e.email, 320),
                    e.event.as_str(),
                    cut(&e.detail, 200),
                    cut(&e.ip, 64),
                    cut(&e.agent, 400)
                ],
            )?;
            c.execute(
                "DELETE FROM login_log WHERE id <= (SELECT max(id) FROM login_log) - ?1",
                params![MAX_LOG],
            )?;
            Ok(())
        })
    }

    /// The sign-in log, newest first: all of it, or one user's.
    pub fn log_entries(&self, user_id: Option<i64>, limit: i64) -> Result<Vec<LogEntry>> {
        self.with(|c| {
            let mut q = c.prepare(
                "SELECT id, time, user_id, email, event, detail, ip, agent FROM login_log
                 WHERE ?1 IS NULL OR user_id = ?1 ORDER BY id DESC LIMIT ?2",
            )?;
            q.query_map(params![user_id, limit], |r| {
                Ok(LogEntry {
                    id: r.get(0)?,
                    time: r.get(1)?,
                    user_id: r.get(2)?,
                    email: r.get(3)?,
                    event: Event::parse(&r.get::<_, String>(4)?),
                    detail: r.get(5)?,
                    ip: r.get(6)?,
                    agent: r.get(7)?,
                })
            })?
            .collect()
        })
    }

    /// The user handle of a user's passkeys, made (16 random bytes) the first time.
    pub fn webauthn_id(&self, user_id: i64) -> Result<Vec<u8>> {
        let mut fresh = vec![0u8; 16];
        getrandom::fill(&mut fresh).map_err(|e| anyhow::anyhow!("нет случайных чисел: {e}"))?;
        self.with(|c| {
            c.execute(
                "UPDATE users SET webauthn_id = ?2 WHERE id = ?1 AND webauthn_id IS NULL",
                params![user_id, fresh],
            )?;
            c.query_row(
                "SELECT webauthn_id FROM users WHERE id = ?1",
                params![user_id],
                |r| r.get(0),
            )
        })
    }

    /// A user's passkeys, the newest first.
    pub fn passkeys(&self, user_id: i64) -> Result<Vec<Passkey>> {
        self.with(|c| {
            let mut q = c.prepare(&format!(
                "SELECT {PASSKEY_COLS} FROM passkeys p WHERE p.user_id = ?1 ORDER BY p.id DESC"
            ))?;
            q.query_map(params![user_id], passkey_row)?.collect()
        })
    }

    /// The passkey of a credential ID with its user and the user's handle.
    #[allow(clippy::type_complexity)]
    pub fn passkey(&self, cred_id: &[u8]) -> Result<Option<(Passkey, User, Option<Vec<u8>>)>> {
        self.with(|c| {
            c.query_row(
                &format!(
                    "SELECT {PASSKEY_COLS}, u.id, u.email, u.name, u.created, u.last_login, u.blocked, u.nick,
                            u.webauthn_id
                     FROM passkeys p JOIN users u ON u.id = p.user_id WHERE p.cred_id = ?1"
                ),
                params![cred_id],
                |r| {
                    let user = User {
                        id: r.get(9)?,
                        email: r.get(10)?,
                        name: r.get(11)?,
                        created: r.get(12)?,
                        last_login: r.get(13)?,
                        blocked: r.get(14)?,
                        nick: r.get(15)?,
                    };
                    Ok((passkey_row(r)?, user, r.get(16)?))
                },
            )
            .optional()
        })
    }

    /// Adds a passkey; false when the user has `MAX_PASSKEYS` already or the credential is
    /// someone's.
    #[allow(clippy::too_many_arguments)]
    pub fn add_passkey(
        &self,
        user_id: i64,
        cred_id: &[u8],
        public_key: &[u8],
        alg: i64,
        sign_count: u32,
        name: &str,
        now: i64,
    ) -> Result<bool> {
        self.with(|c| {
            let n = c.execute(
                "INSERT OR IGNORE INTO passkeys (user_id, cred_id, public_key, alg, sign_count, name, created)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
                 WHERE (SELECT count(*) FROM passkeys WHERE user_id = ?1) < ?8",
                params![user_id, cred_id, public_key, alg, sign_count, name, now, MAX_PASSKEYS],
            )?;
            Ok(n == 1)
        })
    }

    /// A sign-in with a passkey: its counter and time, the user's last sign-in.
    pub fn passkey_used(&self, id: i64, user_id: i64, sign_count: u32, now: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE passkeys SET sign_count = ?2, last_used = ?3 WHERE id = ?1",
                params![id, sign_count, now],
            )?;
            c.execute(
                "UPDATE users SET last_login = ?2 WHERE id = ?1",
                params![user_id, now],
            )
        })?;
        Ok(())
    }

    /// Deletes a passkey of a user (only theirs).
    pub fn delete_passkey(&self, user_id: i64, id: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "DELETE FROM passkeys WHERE id = ?1 AND user_id = ?2",
                params![id, user_id],
            )
        })?;
        Ok(())
    }

    /// Stores a challenge under way; refused (false) while too many are open, as sign-ins.
    pub fn add_challenge(
        &self,
        id: &str,
        challenge: &str,
        user_id: Option<i64>,
        now: i64,
        expires: i64,
    ) -> Result<bool> {
        self.with(|c| {
            c.execute("DELETE FROM challenges WHERE expires <= ?1", params![now])?;
            let n = c.execute(
                "INSERT INTO challenges (id, challenge, user_id, expires)
                 SELECT ?1, ?2, ?3, ?4 WHERE (SELECT count(*) FROM challenges) < ?5",
                params![id, challenge, user_id, expires, MAX_LOGINS],
            )?;
            Ok(n == 1)
        })
    }

    /// Takes a challenge by its id (once), if it has not expired: the challenge and whose.
    pub fn take_challenge(&self, id: &str, now: i64) -> Result<Option<(String, Option<i64>)>> {
        self.with(|c| {
            c.query_row(
                "DELETE FROM challenges WHERE id = ?1 AND expires > ?2 RETURNING challenge, user_id",
                params![id, now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        })
    }

    /// A request for a file of the added libraries: counted in its hour's row.
    pub fn file_used(
        &self,
        user_id: i64,
        now: i64,
        path: &str,
        ip: &str,
        agent: &str,
        bytes: u64,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO file_log (user_id, hour, path, ip, agent, bytes, requests)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)
                 ON CONFLICT (user_id, hour, path) DO UPDATE SET
                   bytes = bytes + excluded.bytes, requests = requests + 1,
                   ip = excluded.ip, agent = excluded.agent",
                params![user_id, now / 3600, path, ip, agent, bytes as i64],
            )
        })?;
        Ok(())
    }

    /// A user's files since `since`: how many different ones, how many bytes, and the
    /// latest rows (newest first, at most `limit`).
    pub fn file_usage(
        &self,
        user_id: i64,
        since: i64,
        limit: i64,
    ) -> Result<(i64, i64, Vec<FileUse>)> {
        self.with(|c| {
            let (n, bytes) = c.query_row(
                "SELECT count(DISTINCT path), coalesce(sum(bytes), 0) FROM file_log
                 WHERE user_id = ?1 AND hour >= ?2",
                params![user_id, since / 3600],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let mut q = c.prepare(
                "SELECT hour, path, ip, agent, bytes FROM file_log WHERE user_id = ?1
                 ORDER BY hour DESC, rowid DESC LIMIT ?2",
            )?;
            let rows = q
                .query_map(params![user_id, limit], |r| {
                    Ok(FileUse {
                        hour: r.get(0)?,
                        path: r.get(1)?,
                        ip: r.get(2)?,
                        agent: r.get(3)?,
                        bytes: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            Ok((n, bytes, rows))
        })
    }

    /// A user by id.
    pub fn user(&self, id: i64) -> Result<Option<User>> {
        self.with(|c| {
            c.query_row(
                "SELECT id, email, name, created, last_login, blocked, nick FROM users WHERE id = ?1",
                params![id],
                user_row,
            )
            .optional()
        })
    }

    /// Stores an app sign-in the user allowed: refused (false) while too many are open.
    pub fn add_app_code(
        &self,
        code_hash: &str,
        user_id: i64,
        challenge: &str,
        now: i64,
        expires: i64,
    ) -> Result<bool> {
        self.with(|c| {
            c.execute("DELETE FROM app_codes WHERE expires <= ?1", params![now])?;
            let n = c.execute(
                "INSERT INTO app_codes (code_hash, user_id, challenge, expires)
                 SELECT ?1, ?2, ?3, ?4 WHERE (SELECT count(*) FROM app_codes) < ?5",
                params![code_hash, user_id, challenge, expires, MAX_APP_CODES],
            )?;
            Ok(n == 1)
        })
    }

    /// Takes an app sign-in by its code's hash (once), if not expired: the user and the
    /// PKCE challenge.
    pub fn take_app_code(&self, code_hash: &str, now: i64) -> Result<Option<(i64, String)>> {
        self.with(|c| {
            c.query_row(
                "DELETE FROM app_codes WHERE code_hash = ?1 AND expires > ?2
                 RETURNING user_id, challenge",
                params![code_hash, now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        })
    }

    /// A device signed in: a phone with the same key had signed in before (another account,
    /// or again) — that one is replaced; past `MAX_DEVICES` the user's least used goes.
    #[allow(clippy::too_many_arguments)]
    pub fn add_device(
        &self,
        user_id: i64,
        name: &str,
        jkt: &str,
        point: &[u8],
        link_key: &str,
        t: &Tokens,
        now: i64,
        ip: &str,
        agent: &str,
    ) -> Result<i64> {
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            tx.execute("DELETE FROM devices WHERE jkt = ?1", params![jkt])?;
            tx.execute(
                "DELETE FROM devices WHERE id IN (SELECT id FROM devices WHERE user_id = ?1
                 ORDER BY last_seen DESC LIMIT -1 OFFSET ?2)",
                params![user_id, MAX_DEVICES - 1],
            )?;
            tx.execute(
                "INSERT INTO devices (user_id, name, jkt, point, link_key, access_hash, access_until,
                     refresh_hash, refresh_until, created, last_seen, ip, agent)
                 VALUES (?1, ?2, ?3, ?4, ?12, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11)",
                params![
                    user_id,
                    name,
                    jkt,
                    point,
                    t.access_hash,
                    t.access_until,
                    t.refresh_hash,
                    t.refresh_until,
                    now,
                    ip,
                    agent,
                    link_key
                ],
            )?;
            let id = tx.last_insert_rowid();
            tx.commit()?;
            Ok(id)
        })
    }

    /// The device of a live access token, its user not blocked.
    pub fn device_by_access(&self, access_hash: &str, now: i64) -> Result<Option<Device>> {
        self.with(|c| {
            c.query_row(
                &format!(
                    "{DEVICE_SELECT} WHERE d.access_hash = ?1 AND d.access_until > ?2 AND u.blocked = 0"
                ),
                params![access_hash, now],
                device_row,
            )
            .optional()
        })
    }

    /// A device by id with its links' key: live (its refresh token not past), its user not
    /// blocked — what a signed link of it needs.
    pub fn device_for_link(&self, id: i64, now: i64) -> Result<Option<(String, Device)>> {
        self.with(|c| {
            c.query_row(
                &format!(
                    "{DEVICE_SELECT} WHERE d.id = ?1 AND d.refresh_until > ?2 AND u.blocked = 0"
                ),
                params![id, now],
                |r| Ok((r.get(15)?, device_row(r)?)),
            )
            .optional()
        })
    }

    /// What a refresh token is (live, its user not blocked).
    pub fn device_by_refresh(&self, hash: &str, now: i64) -> Result<Refresh> {
        self.with(|c| {
            let live = "AND d.refresh_until > ?2 AND u.blocked = 0";
            if let Some(d) = c
                .query_row(
                    &format!("{DEVICE_SELECT} WHERE d.refresh_hash = ?1 {live}"),
                    params![hash, now],
                    device_row,
                )
                .optional()?
            {
                return Ok(Refresh::Current(d));
            }
            Ok(c.query_row(
                &format!("{DEVICE_SELECT} WHERE d.prev_hash = ?1 {live}"),
                params![hash, now],
                |r| Ok((device_row(r)?, r.get::<_, i64>(14)?)),
            )
            .optional()?
            .map_or(Refresh::Unknown, |(d, at)| Refresh::Previous(d, at)))
        })
    }

    /// A device's tokens replaced: `prev` is the refresh token it was asked with.
    pub fn rotate_device(&self, id: i64, t: &Tokens, prev: &str, now: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE devices SET access_hash = ?2, access_until = ?3, refresh_hash = ?4,
                     refresh_until = ?5, prev_hash = ?6, rotated = ?7, last_seen = ?7
                 WHERE id = ?1",
                params![
                    id,
                    t.access_hash,
                    t.access_until,
                    t.refresh_hash,
                    t.refresh_until,
                    prev,
                    now
                ],
            )
        })?;
        Ok(())
    }

    /// A device used now, from this address and app.
    pub fn touch_device(&self, id: i64, now: i64, ip: &str, agent: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE devices SET last_seen = ?2, ip = ?3, agent = ?4 WHERE id = ?1",
                params![id, now, ip, agent],
            )
        })?;
        Ok(())
    }

    /// A user's devices, the latest used first.
    pub fn devices(&self, user_id: i64) -> Result<Vec<Device>> {
        self.with(|c| {
            c.prepare(&format!(
                "{DEVICE_SELECT} WHERE d.user_id = ?1 ORDER BY d.last_seen DESC"
            ))?
            .query_map(params![user_id], device_row)?
            .collect()
        })
    }

    /// Revokes a device (`user_id`: only if it is theirs; `None`: any, the app's own sign-out
    /// or a theft found).
    pub fn revoke_device(&self, id: i64, user_id: Option<i64>) -> Result<bool> {
        self.with(|c| {
            let n = match user_id {
                Some(u) => c.execute(
                    "DELETE FROM devices WHERE id = ?1 AND user_id = ?2",
                    params![id, u],
                )?,
                None => c.execute("DELETE FROM devices WHERE id = ?1", params![id])?,
            };
            Ok(n == 1)
        })
    }

    /// Drops what has expired — sessions, sign-ins, codes, devices — and the logs' entries past
    /// `LOG_DAYS`.
    pub fn sweep(&self, now: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "DELETE FROM file_log WHERE hour < ?1",
                params![(now - LOG_DAYS * 86_400) / 3600],
            )?;
            c.execute("DELETE FROM sessions WHERE expires <= ?1", params![now])?;
            c.execute("DELETE FROM logins WHERE expires <= ?1", params![now])?;
            c.execute("DELETE FROM challenges WHERE expires <= ?1", params![now])?;
            c.execute("DELETE FROM app_codes WHERE expires <= ?1", params![now])?;
            c.execute(
                "DELETE FROM devices WHERE refresh_until <= ?1",
                params![now],
            )?;
            c.execute(
                "DELETE FROM login_log WHERE time < ?1",
                params![now - LOG_DAYS * 86_400],
            )?;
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
        nick: r.get(6)?,
    })
}

#[cfg(test)]
mod contract;

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test's files, under the system's temporary folder.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("siteapp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Every past schema, with a user and a session in it, comes up to date: nothing lost,
    /// a copy of it beside it.
    #[test]
    fn migrations_from_every_version() {
        let dir = scratch("migrate");
        for from in 1..MIGRATIONS.len() {
            let path = dir.join(format!("v{from}.db"));
            {
                let c = Connection::open(&path).unwrap();
                for step in &MIGRATIONS[..from] {
                    c.execute_batch(step).unwrap();
                }
                c.pragma_update(None, "user_version", from as i64).unwrap();
                c.execute(
                    "INSERT INTO users (id, google_sub, email, name, created, last_login) VALUES (7, 's', 'a@example.org', 'A', 1, 2)",
                    [],
                )
                .unwrap();
                c.execute(
                    "INSERT INTO sessions (token_hash, user_id, csrf, created, expires) VALUES ('h', 7, 'c', 1, 9999999999)",
                    [],
                )
                .unwrap();
            }
            let db = Db::open(&path).unwrap();
            let users = db.users().unwrap();
            assert_eq!(users.len(), 1, "from {from}");
            assert_eq!(users[0].email, "a@example.org");
            assert_eq!(db.user_limits(7).unwrap(), (None, None));
            let n: i64 = db
                .with(|c| c.query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)))
                .unwrap();
            assert_eq!(n, 1, "from {from}");
            let v: i64 = db
                .with(|c| c.pragma_query_value(None, "user_version", |r| r.get(0)))
                .unwrap();
            assert_eq!(v, MIGRATIONS.len() as i64);
            // the copy made before: the old schema, the user in it
            let bak = Connection::open(dir.join(format!("v{from}.db.v{from}.bak"))).unwrap();
            let v: i64 = bak
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(v, from as i64);
            // up to date: opened again, no new copy, nothing changes
            drop(db);
            Db::open(&path).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_newer_database_is_refused() {
        let dir = scratch("newer");
        let path = dir.join("site.db");
        drop(Db::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1)
            .unwrap();
        let e = Db::open(&path).err().expect("refused");
        assert!(format!("{e:#}").contains("новее программы"), "{e:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adopt_and_backup() {
        let dir = scratch("adopt");
        let (old, new) = (dir.join("build.db"), dir.join("data.db"));
        assert!(!Db::adopt(&old, &new).unwrap(), "nothing to take");
        {
            let db = Db::open(&old).unwrap();
            db.set_setting("limit_files", Some("5")).unwrap();
        }
        assert!(Db::adopt(&old, &new).unwrap());
        assert!(!Db::adopt(&old, &new).unwrap(), "taken once");
        let db = Db::open(&new).unwrap();
        assert_eq!(db.setting("limit_files").unwrap().as_deref(), Some("5"));
        db.backup().unwrap();
        db.backup().unwrap();
        let bak = Db::open(&dir.join("data.db.daily.bak")).unwrap();
        assert_eq!(bak.setting("limit_files").unwrap().as_deref(), Some("5"));
        let _ = std::fs::remove_dir_all(&dir);
    }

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

        let u = db.sign_in("sub", "a@example.org", "A", 10).unwrap();
        let again = db.sign_in("sub", "b@example.org", "B", 20).unwrap();
        assert_eq!(u.id, again.id);
        assert_eq!(
            (again.email.as_str(), again.created, again.last_login),
            ("b@example.org", 10, 20)
        );

        db.add_session("h", u.id, "c", 20, 100, "", "").unwrap();
        assert_eq!(db.session("h", 50).unwrap().unwrap().user.id, u.id);
        // by its row (a signed link), with the hash it signs with; the same rules
        let row = db.session("h", 50).unwrap().unwrap().row;
        let (key, s) = db.session_by_row(row, 50).unwrap().unwrap();
        assert_eq!((key.as_str(), s.user.id), ("h", u.id));
        assert!(db.session_by_row(row + 1, 50).unwrap().is_none());
        assert!(db.session_by_row(row, 100).unwrap().is_none(), "expired");
        assert!(db.session("h", 100).unwrap().is_none(), "expired");
        db.set_blocked(u.id, true).unwrap();
        assert!(
            db.session("h", 50).unwrap().is_none(),
            "blocking ends sessions"
        );
        assert!(db.session_by_row(row, 50).unwrap().is_none(), "and links");
        assert!(db.sign_in("sub", "b@example.org", "B", 30).unwrap().blocked);
        db.set_blocked(u.id, false).unwrap();
        assert!(!db.sign_in("sub", "b@example.org", "B", 30).unwrap().blocked);
        db.add_session("h2", u.id, "c", 30, 100, "", "").unwrap();
        db.end_session("h2").unwrap();
        assert!(db.session("h2", 50).unwrap().is_none());

        // a session unused for SESSION_IDLE ends; one in use goes on
        let far = 10 * SESSION_IDLE;
        db.add_session("i1", u.id, "c", 0, far, "192.0.2.1", "A")
            .unwrap();
        db.add_session("i2", u.id, "c", 0, far, "192.0.2.2", "B")
            .unwrap();
        db.touch_session("i2", SESSION_IDLE - 10, "192.0.2.3", "B")
            .unwrap();
        assert!(
            db.session("i1", SESSION_IDLE + 5).unwrap().is_none(),
            "idle"
        );
        let s = db.session("i2", SESSION_IDLE + 5).unwrap().unwrap();
        assert_eq!(
            (s.ip.as_str(), s.last_seen),
            ("192.0.2.3", SESSION_IDLE - 10)
        );
        let list = db.user_sessions(u.id, SESSION_IDLE + 5, "i2").unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].current);
        // another user's session is not ended by its row
        let id = db.user_sessions(u.id, 1, "").unwrap()[0].id;
        db.end_user_session(u.id + 1000, id).unwrap();
        assert_eq!(db.user_sessions(u.id, 1, "").unwrap().len(), 2);
        db.add_session("i3", u.id, "c", 0, far, "", "").unwrap();
        assert_eq!(db.end_sessions(u.id, "i3").unwrap(), 2, "all but this one");
        assert!(db.session("i3", 5).unwrap().is_some());
        db.end_sessions(u.id, "").unwrap();
        assert!(db.session("i3", 5).unwrap().is_none());
        assert_eq!(db.users().unwrap().len(), 1);

        let other = db.sign_in("sub2", "c@example.org", "", 30).unwrap();
        assert_eq!(other.shown_name(), "c");
        assert_eq!(db.set_nick(u.id, "  Zebra   Fan ").unwrap(), Ok(()));
        assert_eq!(
            db.set_nick(other.id, "zebra fan").unwrap(),
            Err(NickError::Taken)
        );
        assert_eq!(
            db.set_nick(other.id, "<b>").unwrap(),
            Err(NickError::Invalid)
        );
        assert_eq!(db.set_nick(other.id, "x").unwrap(), Err(NickError::Invalid));
        assert_eq!(db.set_nick(other.id, "Андрій_1").unwrap(), Ok(()));
        assert_eq!(
            db.set_nick(u.id, "андрій_1").unwrap(),
            Err(NickError::Taken),
            "Unicode case"
        );
        let me = db.sign_in("sub", "b@example.org", "B", 40).unwrap();
        assert_eq!(
            (me.nick.as_str(), me.shown_name()),
            ("Zebra Fan", "Zebra Fan")
        );
        assert_eq!(db.set_nick(u.id, "").unwrap(), Ok(()), "cleared");
        assert_eq!(
            db.sign_in("sub", "b@example.org", "B", 40)
                .unwrap()
                .shown_name(),
            "B"
        );
        assert_eq!(db.users().unwrap().len(), 2);

        assert_eq!(db.sections().unwrap(), podscan::catalog::presets());
        let mut defs = podscan::catalog::presets();
        defs.swap(1, 2);
        defs[3].visible = false;
        db.set_sections(&defs).unwrap();
        assert_eq!(db.sections().unwrap(), defs);

        let entry = |time, user_id, event| LogEntry {
            id: 0,
            time,
            user_id,
            email: "b@example.org".into(),
            event,
            detail: String::new(),
            ip: "192.0.2.1".into(),
            agent: "x".repeat(1000),
        };
        db.log(&entry(10, Some(u.id), Event::In)).unwrap();
        db.log(&entry(20, None, Event::Failed)).unwrap();
        let all = db.log_entries(None, 10).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].event, all[1].event), (Event::Failed, Event::In));
        assert_eq!(all[1].agent.len(), 400, "cut");
        assert_eq!(db.log_entries(Some(u.id), 10).unwrap().len(), 1);
        db.sweep(10 + LOG_DAYS * 86_400 + 5).unwrap();
        assert_eq!(db.log_entries(None, 10).unwrap().len(), 1, "old ones go");
    }

    #[test]
    fn passkeys_and_challenges() {
        let db = Db::memory().unwrap();
        let u = db.sign_in("sub", "a@example.org", "A", 10).unwrap();
        let v = db.sign_in("sub2", "b@example.org", "B", 10).unwrap();
        let h = db.webauthn_id(u.id).unwrap();
        assert_eq!(h.len(), 16);
        assert_eq!(db.webauthn_id(u.id).unwrap(), h, "made once");
        assert_ne!(db.webauthn_id(v.id).unwrap(), h);

        assert!(db.add_passkey(u.id, b"c1", b"k", -7, 0, "Mac", 20).unwrap());
        assert!(
            !db.add_passkey(v.id, b"c1", b"k", -7, 0, "x", 20).unwrap(),
            "someone else's credential"
        );
        let (p, owner, handle) = db.passkey(b"c1").unwrap().unwrap();
        assert_eq!((owner.id, handle.as_deref()), (u.id, Some(&h[..])));
        db.passkey_used(p.id, u.id, 3, 40).unwrap();
        let p = &db.passkeys(u.id).unwrap()[0];
        assert_eq!((p.sign_count, p.last_used), (3, 40));
        db.delete_passkey(v.id, p.id).unwrap();
        assert_eq!(
            db.passkeys(u.id).unwrap().len(),
            1,
            "only the owner deletes"
        );
        db.delete_passkey(u.id, p.id).unwrap();
        assert!(db.passkey(b"c1").unwrap().is_none());
        for i in 0..MAX_PASSKEYS {
            assert!(
                db.add_passkey(u.id, &[i as u8], b"k", -7, 0, "", 20)
                    .unwrap()
            );
        }
        assert!(!db.add_passkey(u.id, b"more", b"k", -7, 0, "", 20).unwrap());

        assert!(db.add_challenge("i", "ch", Some(u.id), 0, 100).unwrap());
        assert_eq!(db.take_challenge("i", 200).unwrap(), None, "expired");
        assert!(db.add_challenge("j", "ch", None, 0, 100).unwrap());
        assert_eq!(
            db.take_challenge("j", 50).unwrap(),
            Some(("ch".into(), None))
        );
        assert_eq!(db.take_challenge("j", 50).unwrap(), None, "only once");
    }
}
