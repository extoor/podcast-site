//! The application's own data in PostgreSQL: users, sessions and sign-ins under way. All the
//! SQL of the application is in this module. Any function may fail while the server is away;
//! its callers say so (503) and never take it for "no such row".

mod catalog;
mod favourites;
mod import;
mod listened;
mod pool;

use anyhow::{Context, Result, bail};
pub use catalog::Settled;
pub use favourites::{FavouriteFolder, Ids, Kind, KnownTrack, MAX_FAVOURITES, Marked};
pub use listened::{Heard, Listened};
use podscan::catalog::SectionDef;
use pool::{Conn, Pool};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio_postgres::Row;
use tokio_postgres::error::SqlState;
use tokio_postgres::types::{IsNull, ToSql, Type, private::BytesMut, to_sql_checked};

/// The schema, step by step: `schema_version` says how many steps a database has had.
const MIGRATIONS: &[&str] = &[
    include_str!("db/schema.sql"),
    include_str!("db/catalog.sql"),
    include_str!("db/favourites.sql"),
    include_str!("db/listened.sql"),
    include_str!("db/hidden.sql"),
];

/// Rows sent at once in one statement.
const ROWS: usize = 500;

/// What a transaction holds while it counts and adds, so that no limit is passed by many at
/// once (`pg_advisory_xact_lock`).
#[derive(Clone, Copy)]
enum Lock {
    Schema = 1,
    Logins,
    Challenges,
    AppCodes,
    Passkeys,
    Devices,
    Sections,
    Catalog,
    Favourites,
    Listened,
}

/// Text from outside: PostgreSQL takes any but one with a NUL in it, which goes.
#[derive(Debug)]
struct T<'a>(&'a str);

impl ToSql for T<'_> {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut BytesMut,
    ) -> std::result::Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        if self.0.contains('\0') {
            self.0.replace('\0', "").to_sql(ty, out)
        } else {
            self.0.to_sql(ty, out)
        }
    }

    fn accepts(ty: &Type) -> bool {
        <&str as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}

/// A session not used this long ends (besides its own lifetime, `expires`).
pub const SESSION_IDLE: i64 = 7 * 24 * 3600;

/// Sign-ins under way at most (each lives ten minutes).
const MAX_LOGINS: i64 = if cfg!(test) { 300 } else { 10_000 };

/// Passkeys a user may have.
pub const MAX_PASSKEYS: i64 = 10;

/// The sign-in log keeps this many entries at most (failed sign-ins can be made by anyone)
/// and none older than `LOG_DAYS`.
const MAX_LOG: i64 = if cfg!(test) { 500 } else { 10_000 };
pub const LOG_DAYS: i64 = 180;

/// How long a track that is not a file here is known after it left the lists.
const GONE_DAYS: i64 = 90;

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
    /// The sections the user keeps out of their lists, by id (nothing to do with access).
    pub hidden: Vec<String>,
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

/// App sign-ins allowed and not taken yet, at most (each lives a minute).
const MAX_APP_CODES: i64 = if cfg!(test) { 100 } else { 1_000 };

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

/// A sign-in under way (between the redirect to Google and the way back).
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    pub verifier: String,
    pub nonce: String,
    pub return_to: String,
}

/// A user's columns (of `users u`), as `user_row` reads them.
macro_rules! user_cols {
    () => {
        "u.id, u.email, u.name, u.created, u.last_login, u.blocked, u.nick, u.hidden"
    };
}

type Read<T> = std::result::Result<T, tokio_postgres::Error>;

fn user_row(r: &Row) -> Read<User> {
    Ok(User {
        id: r.try_get(0)?,
        email: r.try_get(1)?,
        name: r.try_get(2)?,
        created: r.try_get(3)?,
        last_login: r.try_get(4)?,
        blocked: r.try_get(5)?,
        nick: r.try_get(6)?,
        hidden: r.try_get(7)?,
    })
}

/// A session and its user, as `session_row` reads them: live — not expired, not idle too
/// long, its user not blocked (`$2` now, `$3` the idle limit) — and `$1` whatever follows.
macro_rules! live_session {
    ($by:literal) => {
        concat!(
            "SELECT ",
            user_cols!(),
            ", s.csrf, s.ip, s.agent, s.last_seen, s.id, s.token_hash
             FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.expires > $2 AND s.last_seen > $2 - $3 AND NOT u.blocked AND ",
            $by
        )
    };
}

fn session_row(r: &Row) -> Read<(String, Session)> {
    Ok((
        r.try_get(13)?,
        Session {
            user: user_row(r)?,
            csrf: r.try_get(8)?,
            ip: r.try_get(9)?,
            agent: r.try_get(10)?,
            last_seen: r.try_get(11)?,
            row: r.try_get(12)?,
        },
    ))
}

/// A device and its user, as `device_row` reads them.
macro_rules! device {
    ($where:literal) => {
        concat!(
            "SELECT ",
            user_cols!(),
            ", d.id, d.name, d.jkt, d.created, d.last_seen, d.ip, d.agent, d.rotated, d.link_key
             FROM devices d JOIN users u ON u.id = d.user_id WHERE ",
            $where
        )
    };
}

fn device_row(r: &Row) -> Read<Device> {
    Ok(Device {
        user: user_row(r)?,
        id: r.try_get(8)?,
        name: r.try_get(9)?,
        jkt: r.try_get(10)?,
        created: r.try_get(11)?,
        last_seen: r.try_get(12)?,
        ip: r.try_get(13)?,
        agent: r.try_get(14)?,
    })
}

/// A passkey's columns (of `passkeys p`), from the `n`th on.
macro_rules! passkey_cols {
    () => {
        "p.id, p.user_id, p.cred_id, p.public_key, p.alg, p.sign_count, p.name, p.created, p.last_used"
    };
}

fn passkey_row(r: &Row, n: usize) -> Read<Passkey> {
    let count: i64 = r.try_get(n + 5)?;
    Ok(Passkey {
        id: r.try_get(n)?,
        user_id: r.try_get(n + 1)?,
        cred_id: r.try_get(n + 2)?,
        public_key: r.try_get(n + 3)?,
        alg: r.try_get(n + 4)?,
        sign_count: u32::try_from(count).unwrap_or(u32::MAX),
        name: r.try_get(n + 6)?,
        created: r.try_get(n + 7)?,
        last_used: r.try_get(n + 8)?,
    })
}

/// Every row read.
fn each<T>(rows: &[Row], f: impl Fn(&Row) -> Read<T>) -> Result<Vec<T>> {
    Ok(rows.iter().map(f).collect::<Read<_>>()?)
}

/// The row read, if there is one.
fn maybe<T>(row: Option<Row>, f: impl Fn(&Row) -> Read<T>) -> Result<Option<T>> {
    Ok(row.as_ref().map(f).transpose()?)
}

pub struct Db {
    pool: Pool,
    /// The SQLite file its data is taken over from, once.
    old: Option<PathBuf>,
    /// [`prepare`](Self::prepare) has done its work: till then nothing is read or written.
    ready: AtomicBool,
}

impl Db {
    /// The database at `url`, over TLS with the server's certificate checked against `ca`
    /// ([`Pool::new`]); nothing asked of it yet. `old`: the application's SQLite file of
    /// before, taken over when the new database is empty.
    pub fn new(url: &str, ca: Option<&Path>, old: Option<PathBuf>) -> Result<Self> {
        Ok(Self {
            pool: Pool::new(url, ca, "")?,
            old,
            ready: AtomicBool::new(false),
        })
    }

    /// Where it is, for the log (nothing secret).
    pub fn place(&self) -> String {
        self.pool.place()
    }

    /// Brings the schema up to date and takes the old database's data over. Until it has
    /// worked once, everything else fails. A database a newer program made is refused (this
    /// one would not know its tables).
    pub async fn prepare(&self) -> Result<()> {
        let mut c = self.pool.get().await?;
        c.begin().await?;
        lock(&mut c, Lock::Schema).await?;
        c.batch("CREATE TABLE IF NOT EXISTS schema_version (version bigint NOT NULL)")
            .await?;
        let done: i64 = c
            .one("SELECT coalesce(max(version), 0) FROM schema_version", &[])
            .await?
            .try_get(0)?;
        let known = MIGRATIONS.len() as i64;
        if done > known {
            bail!(
                "база новее программы: версия схемы {done}, эта программа знает до {known}; \
                 запустите программу новее или восстановите базу из копии"
            );
        }
        for (i, step) in (1..).zip(MIGRATIONS).skip(usize::try_from(done)?) {
            c.batch(step)
                .await
                .with_context(|| format!("миграция базы {i}"))?;
        }
        if done < known {
            c.run("DELETE FROM schema_version", &[]).await?;
            c.run(
                "INSERT INTO schema_version (version) VALUES ($1)",
                &[&known],
            )
            .await?;
            qlog::info!("База: схема {done} → {known}");
        }
        if let Some(old) = &self.old {
            import::take_over(&mut c, old)
                .await
                .with_context(|| format!("перенос базы SQLite {}", old.display()))?;
        }
        c.commit().await?;
        self.ready.store(true, Ordering::Release);
        Ok(())
    }

    async fn conn(&self) -> Result<Conn> {
        if !self.ready.load(Ordering::Acquire) {
            bail!("база ещё не готова");
        }
        self.pool.get().await
    }

    /// Stores a sign-in under way; refused (false) while too many are open: anyone may start
    /// one, so their number is bounded (expired ones are dropped first).
    pub async fn add_login(
        &self,
        state: &str,
        login: &Login,
        now: i64,
        expires: i64,
    ) -> Result<bool> {
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Logins).await?;
        c.run("DELETE FROM logins WHERE expires <= $1", &[&now])
            .await?;
        let n = c.one("SELECT count(*) FROM logins", &[]).await?;
        if n.try_get::<_, i64>(0)? >= MAX_LOGINS {
            c.commit().await?;
            return Ok(false);
        }
        c.run(
            "INSERT INTO logins (state, verifier, nonce, return_to, expires)
             VALUES ($1, $2, $3, $4, $5)",
            &[
                &T(state),
                &T(&login.verifier),
                &T(&login.nonce),
                &T(&login.return_to),
                &expires,
            ],
        )
        .await?;
        c.commit().await?;
        Ok(true)
    }

    /// Where a sign-in under way is to end; it stays.
    pub async fn login_return(&self, state: &str, now: i64) -> Result<Option<String>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                "SELECT return_to FROM logins WHERE state = $1 AND expires > $2",
                &[&T(state), &now],
            )
            .await?;
        maybe(row, |r| r.try_get(0))
    }

    /// Takes a sign-in by its state (once: it is deleted), if it has not expired.
    pub async fn take_login(&self, state: &str, now: i64) -> Result<Option<Login>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                "DELETE FROM logins WHERE state = $1 AND expires > $2
                 RETURNING verifier, nonce, return_to",
                &[&T(state), &now],
            )
            .await?;
        maybe(row, |r| {
            Ok(Login {
                verifier: r.try_get(0)?,
                nonce: r.try_get(1)?,
                return_to: r.try_get(2)?,
            })
        })
    }

    /// The user of a Google account, made or updated (e-mail and name as Google gives them
    /// now); the caller checks `blocked`.
    pub async fn sign_in(&self, sub: &str, email: &str, name: &str, now: i64) -> Result<User> {
        let mut c = self.conn().await?;
        let row = c
            .one(
                concat!(
                    "INSERT INTO users AS u (google_sub, email, name, created, last_login)
                     VALUES ($1, $2, $3, $4, $4)
                     ON CONFLICT (google_sub) DO UPDATE SET
                         email = excluded.email, name = excluded.name,
                         last_login = excluded.last_login
                     RETURNING ",
                    user_cols!()
                ),
                &[&T(sub), &T(email), &T(name), &now],
            )
            .await?;
        Ok(user_row(&row)?)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn add_session(
        &self,
        token_hash: &str,
        user_id: i64,
        csrf: &str,
        now: i64,
        expires: i64,
        ip: &str,
        agent: &str,
    ) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "INSERT INTO sessions (token_hash, user_id, csrf, created, expires, ip, agent, last_seen)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $4)",
            &[
                &T(token_hash),
                &user_id,
                &T(csrf),
                &now,
                &expires,
                &T(ip),
                &T(agent),
            ],
        )
        .await?;
        Ok(())
    }

    /// The session of a token hash, if it is live (not past its lifetime, used within
    /// `SESSION_IDLE`) and its user not blocked.
    pub async fn session(&self, token_hash: &str, now: i64) -> Result<Option<Session>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                live_session!("s.token_hash = $1"),
                &[&T(token_hash), &now, &SESSION_IDLE],
            )
            .await?;
        maybe(row, |r| session_row(r).map(|(_, s)| s))
    }

    /// A session by its row (a signed link names it), live, its user not blocked; with
    /// its token's hash (what the link is signed with).
    pub async fn session_by_row(&self, row: i64, now: i64) -> Result<Option<(String, Session)>> {
        let mut c = self.conn().await?;
        let row = c
            .first(live_session!("s.id = $1"), &[&row, &now, &SESSION_IDLE])
            .await?;
        maybe(row, session_row)
    }

    /// A session used now, from this address and browser.
    pub async fn touch_session(
        &self,
        token_hash: &str,
        now: i64,
        ip: &str,
        agent: &str,
    ) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "UPDATE sessions SET last_seen = $2, ip = $3, agent = $4 WHERE token_hash = $1",
            &[&T(token_hash), &now, &T(ip), &T(agent)],
        )
        .await?;
        Ok(())
    }

    /// A user's live sessions, the most recently used first; `current`: the asking
    /// browser's (its token's hash).
    pub async fn user_sessions(
        &self,
        user_id: i64,
        now: i64,
        current: &str,
    ) -> Result<Vec<SessionInfo>> {
        let mut c = self.conn().await?;
        let rows = c
            .all(
                "SELECT id, created, last_seen, ip, agent, token_hash = $4 FROM sessions
                 WHERE user_id = $1 AND expires > $2 AND last_seen > $2 - $3
                 ORDER BY last_seen DESC, id DESC",
                &[&user_id, &now, &SESSION_IDLE, &T(current)],
            )
            .await?;
        each(&rows, |r| {
            Ok(SessionInfo {
                id: r.try_get(0)?,
                created: r.try_get(1)?,
                last_seen: r.try_get(2)?,
                ip: r.try_get(3)?,
                agent: r.try_get(4)?,
                current: r.try_get(5)?,
            })
        })
    }

    /// Ends a session of a user, by its row (another user's: nothing).
    pub async fn end_user_session(&self, user_id: i64, id: i64) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "DELETE FROM sessions WHERE user_id = $1 AND id = $2",
            &[&user_id, &id],
        )
        .await?;
        Ok(())
    }

    /// Ends a user's sessions but the one of `keep` (a token's hash; empty: all of them).
    pub async fn end_sessions(&self, user_id: i64, keep: &str) -> Result<u64> {
        let mut c = self.conn().await?;
        c.run(
            "DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2",
            &[&user_id, &T(keep)],
        )
        .await
    }

    pub async fn end_session(&self, token_hash: &str) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "DELETE FROM sessions WHERE token_hash = $1",
            &[&T(token_hash)],
        )
        .await?;
        Ok(())
    }

    /// Blocks a user (or lets them in again); blocking ends every session of theirs.
    pub async fn set_blocked(&self, user_id: i64, blocked: bool) -> Result<()> {
        let mut c = self.conn().await?;
        c.begin().await?;
        c.run(
            "UPDATE users SET blocked = $2 WHERE id = $1",
            &[&user_id, &blocked],
        )
        .await?;
        if blocked {
            c.run("DELETE FROM sessions WHERE user_id = $1", &[&user_id])
                .await?;
        }
        c.commit().await
    }

    /// Sets a user's nickname (`clean_nick` first; empty clears it).
    pub async fn set_nick(
        &self,
        user_id: i64,
        raw: &str,
    ) -> Result<std::result::Result<(), NickError>> {
        let Some(nick) = clean_nick(raw) else {
            return Ok(Err(NickError::Invalid));
        };
        let mut c = self.conn().await?;
        let set = c
            .run(
                "UPDATE users SET nick = $2, nick_key = $3 WHERE id = $1",
                &[&user_id, &T(&nick), &T(&nick.to_lowercase())],
            )
            .await;
        match set {
            Ok(_) => Ok(Ok(())),
            Err(e) if taken(&e) => Ok(Err(NickError::Taken)),
            Err(e) => Err(e),
        }
    }

    /// Takes sections out of the user's lists and brings others back; the rest stay as they are.
    pub async fn set_hidden(&self, user_id: i64, hide: &[&str], show: &[&str]) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "UPDATE users SET hidden = ARRAY(
                 SELECT DISTINCT id FROM unnest(hidden || $2::text[]) AS t (id)
                 WHERE id <> ALL ($3::text[]) ORDER BY id)
             WHERE id = $1",
            &[&user_id, &hide, &show],
        )
        .await?;
        Ok(())
    }

    /// The site's sections, in order; the presets until an administrator saves a list.
    pub async fn sections(&self) -> Result<Vec<SectionDef>> {
        let mut c = self.conn().await?;
        let rows = c.all("SELECT def FROM sections ORDER BY pos", &[]).await?;
        if rows.is_empty() {
            return Ok(podscan::catalog::presets());
        }
        rows.iter()
            .map(|r| serde_json::from_str(r.try_get(0)?).context("раздел в базе не читается"))
            .collect()
    }

    /// Replaces the list of sections (checked by the caller: `check_sections`).
    pub async fn set_sections(&self, defs: &[SectionDef]) -> Result<()> {
        let rows: Vec<String> = defs
            .iter()
            .map(serde_json::to_string)
            .collect::<std::result::Result<_, _>>()?;
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Sections).await?;
        c.run("DELETE FROM sections", &[]).await?;
        c.run(
            "INSERT INTO sections (pos, def)
             SELECT n, def FROM unnest($1::text[]) WITH ORDINALITY AS t (def, n)",
            &[&rows],
        )
        .await?;
        c.commit().await
    }

    pub async fn users(&self) -> Result<Vec<User>> {
        let mut c = self.conn().await?;
        let rows = c
            .all(
                concat!(
                    "SELECT ",
                    user_cols!(),
                    " FROM users u ORDER BY u.last_login DESC, u.id"
                ),
                &[],
            )
            .await?;
        each(&rows, user_row)
    }

    /// A setting an administrator made (`None`: not made, the program's default).
    pub async fn setting(&self, key: &str) -> Result<Option<String>> {
        let mut c = self.conn().await?;
        let row = c
            .first("SELECT value FROM settings WHERE key = $1", &[&T(key)])
            .await?;
        maybe(row, |r| r.try_get(0))
    }

    /// Makes a setting (`None`: back to the program's default).
    pub async fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        self.set_settings(&[(key, value)]).await
    }

    /// Makes several settings, all or none.
    pub async fn set_settings(&self, all: &[(&str, Option<&str>)]) -> Result<()> {
        let mut c = self.conn().await?;
        c.begin().await?;
        for (key, value) in all {
            match value {
                Some(v) => {
                    c.run(
                        "INSERT INTO settings (key, value) VALUES ($1, $2)
                         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                        &[&T(key), &T(v)],
                    )
                    .await?
                }
                None => {
                    c.run("DELETE FROM settings WHERE key = $1", &[&T(key)])
                        .await?
                }
            };
        }
        c.commit().await
    }

    /// A user's own limits: files an hour, GB a day (`None`: the site's).
    pub async fn user_limits(&self, id: i64) -> Result<(Option<i64>, Option<i64>)> {
        Ok(self.limits(id, ["", ""]).await?.0)
    }

    /// A user's own limits and the two settings the site's are kept under: asked together,
    /// with every request for a file.
    #[allow(clippy::type_complexity)]
    pub async fn limits(
        &self,
        id: i64,
        keys: [&str; 2],
    ) -> Result<((Option<i64>, Option<i64>), [Option<String>; 2])> {
        let mut c = self.conn().await?;
        let r = c
            .one(
                "SELECT (SELECT limit_files FROM users WHERE id = $1),
                        (SELECT limit_gb FROM users WHERE id = $1),
                        (SELECT value FROM settings WHERE key = $2),
                        (SELECT value FROM settings WHERE key = $3)",
                &[&id, &T(keys[0]), &T(keys[1])],
            )
            .await?;
        Ok((
            (r.try_get(0)?, r.try_get(1)?),
            [r.try_get(2)?, r.try_get(3)?],
        ))
    }

    /// Sets a user's own limits (`None`: the site's).
    pub async fn set_user_limits(
        &self,
        id: i64,
        files: Option<i64>,
        gb: Option<i64>,
    ) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "UPDATE users SET limit_files = $2, limit_gb = $3 WHERE id = $1",
            &[&id, &files, &gb],
        )
        .await?;
        Ok(())
    }

    /// Adds an entry to the sign-in log (and drops the oldest past `MAX_LOG`).
    pub async fn log(&self, e: &LogEntry) -> Result<()> {
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        let mut c = self.conn().await?;
        c.run(
            "INSERT INTO login_log (time, user_id, email, event, detail, ip, agent)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
            &[
                &e.time,
                &e.user_id,
                &T(&cut(&e.email, 320)),
                &e.event.as_str(),
                &T(&cut(&e.detail, 200)),
                &T(&cut(&e.ip, 64)),
                &T(&cut(&e.agent, 400)),
            ],
        )
        .await?;
        c.run(
            "DELETE FROM login_log WHERE id <= (SELECT max(id) FROM login_log) - $1",
            &[&MAX_LOG],
        )
        .await?;
        Ok(())
    }

    /// The sign-in log, newest first: all of it, or one user's.
    pub async fn log_entries(&self, user_id: Option<i64>, limit: i64) -> Result<Vec<LogEntry>> {
        macro_rules! entries {
            ($where:literal) => {
                concat!(
                    "SELECT id, time, user_id, email, event, detail, ip, agent FROM login_log ",
                    $where,
                    " ORDER BY id DESC LIMIT $1"
                )
            };
        }
        let mut c = self.conn().await?;
        let rows = match &user_id {
            Some(u) => c.all(entries!("WHERE user_id = $2"), &[&limit, u]).await?,
            None => c.all(entries!(""), &[&limit]).await?,
        };
        each(&rows, |r| {
            Ok(LogEntry {
                id: r.try_get(0)?,
                time: r.try_get(1)?,
                user_id: r.try_get(2)?,
                email: r.try_get(3)?,
                event: Event::parse(r.try_get(4)?),
                detail: r.try_get(5)?,
                ip: r.try_get(6)?,
                agent: r.try_get(7)?,
            })
        })
    }

    /// The user handle of a user's passkeys, made (16 random bytes) the first time.
    pub async fn webauthn_id(&self, user_id: i64) -> Result<Vec<u8>> {
        let mut fresh = vec![0u8; 16];
        getrandom::fill(&mut fresh).map_err(|e| anyhow::anyhow!("нет случайных чисел: {e}"))?;
        let mut c = self.conn().await?;
        let row = c
            .one(
                "UPDATE users SET webauthn_id = coalesce(webauthn_id, $2) WHERE id = $1
                 RETURNING webauthn_id",
                &[&user_id, &fresh],
            )
            .await?;
        Ok(row.try_get(0)?)
    }

    /// A user's passkeys, the newest first.
    pub async fn passkeys(&self, user_id: i64) -> Result<Vec<Passkey>> {
        let mut c = self.conn().await?;
        let rows = c
            .all(
                concat!(
                    "SELECT ",
                    passkey_cols!(),
                    " FROM passkeys p WHERE p.user_id = $1 ORDER BY p.id DESC"
                ),
                &[&user_id],
            )
            .await?;
        each(&rows, |r| passkey_row(r, 0))
    }

    /// The passkey of a credential ID with its user and the user's handle.
    #[allow(clippy::type_complexity)]
    pub async fn passkey(
        &self,
        cred_id: &[u8],
    ) -> Result<Option<(Passkey, User, Option<Vec<u8>>)>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                concat!(
                    "SELECT ",
                    user_cols!(),
                    ", u.webauthn_id, ",
                    passkey_cols!(),
                    " FROM passkeys p JOIN users u ON u.id = p.user_id WHERE p.cred_id = $1"
                ),
                &[&cred_id],
            )
            .await?;
        maybe(row, |r| {
            Ok((passkey_row(r, 9)?, user_row(r)?, r.try_get(8)?))
        })
    }

    /// Adds a passkey; false when the user has `MAX_PASSKEYS` already or the credential is
    /// someone's.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_passkey(
        &self,
        user_id: i64,
        cred_id: &[u8],
        public_key: &[u8],
        alg: i64,
        sign_count: u32,
        name: &str,
        now: i64,
    ) -> Result<bool> {
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Passkeys).await?;
        let n = c
            .one(
                "SELECT count(*) FROM passkeys WHERE user_id = $1",
                &[&user_id],
            )
            .await?;
        let added = n.try_get::<_, i64>(0)? < MAX_PASSKEYS
            && c.run(
                "INSERT INTO passkeys (user_id, cred_id, public_key, alg, sign_count, name, created)
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (cred_id) DO NOTHING",
                &[
                    &user_id,
                    &cred_id,
                    &public_key,
                    &alg,
                    &i64::from(sign_count),
                    &T(name),
                    &now,
                ],
            )
            .await?
                == 1;
        c.commit().await?;
        Ok(added)
    }

    /// A sign-in with a passkey: its counter and time, the user's last sign-in.
    pub async fn passkey_used(
        &self,
        id: i64,
        user_id: i64,
        sign_count: u32,
        now: i64,
    ) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "WITH used AS (UPDATE passkeys SET sign_count = $3, last_used = $4 WHERE id = $1)
             UPDATE users SET last_login = $4 WHERE id = $2",
            &[&id, &user_id, &i64::from(sign_count), &now],
        )
        .await?;
        Ok(())
    }

    /// Deletes a passkey of a user (only theirs).
    pub async fn delete_passkey(&self, user_id: i64, id: i64) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "DELETE FROM passkeys WHERE id = $1 AND user_id = $2",
            &[&id, &user_id],
        )
        .await?;
        Ok(())
    }

    /// Stores a challenge under way; refused (false) while too many are open, as sign-ins.
    pub async fn add_challenge(
        &self,
        id: &str,
        challenge: &str,
        user_id: Option<i64>,
        now: i64,
        expires: i64,
    ) -> Result<bool> {
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Challenges).await?;
        c.run("DELETE FROM challenges WHERE expires <= $1", &[&now])
            .await?;
        let n = c.one("SELECT count(*) FROM challenges", &[]).await?;
        if n.try_get::<_, i64>(0)? >= MAX_LOGINS {
            c.commit().await?;
            return Ok(false);
        }
        c.run(
            "INSERT INTO challenges (id, challenge, user_id, expires) VALUES ($1, $2, $3, $4)",
            &[&T(id), &T(challenge), &user_id, &expires],
        )
        .await?;
        c.commit().await?;
        Ok(true)
    }

    /// Takes a challenge by its id (once), if it has not expired: the challenge and whose.
    pub async fn take_challenge(
        &self,
        id: &str,
        now: i64,
    ) -> Result<Option<(String, Option<i64>)>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                "DELETE FROM challenges WHERE id = $1 AND expires > $2 RETURNING challenge, user_id",
                &[&T(id), &now],
            )
            .await?;
        maybe(row, |r| Ok((r.try_get(0)?, r.try_get(1)?)))
    }

    /// A request for a file of the added libraries: counted in its hour's row.
    pub async fn file_used(
        &self,
        user_id: i64,
        now: i64,
        path: &str,
        ip: &str,
        agent: &str,
        bytes: u64,
    ) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "INSERT INTO file_log AS f (user_id, hour, path, ip, agent, bytes, requests)
             VALUES ($1, $2, $3, $4, $5, $6, 1)
             ON CONFLICT (user_id, hour, path) DO UPDATE SET
                 bytes = f.bytes + excluded.bytes, requests = f.requests + 1,
                 ip = excluded.ip, agent = excluded.agent",
            &[
                &user_id,
                &(now / 3600),
                &T(path),
                &T(ip),
                &T(agent),
                &i64::try_from(bytes)?,
            ],
        )
        .await?;
        Ok(())
    }

    /// A user's files since `since`: how many different ones, how many bytes, and the
    /// latest rows (newest first, at most `limit`).
    pub async fn file_usage(
        &self,
        user_id: i64,
        since: i64,
        limit: i64,
    ) -> Result<(i64, i64, Vec<FileUse>)> {
        let mut c = self.conn().await?;
        let sums = c
            .one(
                "SELECT count(DISTINCT path), coalesce(sum(bytes), 0)::bigint FROM file_log
                 WHERE user_id = $1 AND hour >= $2",
                &[&user_id, &(since / 3600)],
            )
            .await?;
        let rows = c
            .all(
                "SELECT hour, path, ip, agent, bytes FROM file_log WHERE user_id = $1
                 ORDER BY hour DESC, id DESC LIMIT $2",
                &[&user_id, &limit],
            )
            .await?;
        let files = each(&rows, |r| {
            Ok(FileUse {
                hour: r.try_get(0)?,
                path: r.try_get(1)?,
                ip: r.try_get(2)?,
                agent: r.try_get(3)?,
                bytes: r.try_get(4)?,
            })
        })?;
        Ok((sums.try_get(0)?, sums.try_get(1)?, files))
    }

    /// A user by id.
    pub async fn user(&self, id: i64) -> Result<Option<User>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                concat!("SELECT ", user_cols!(), " FROM users u WHERE u.id = $1"),
                &[&id],
            )
            .await?;
        maybe(row, user_row)
    }

    /// Stores an app sign-in the user allowed: refused (false) while too many are open.
    pub async fn add_app_code(
        &self,
        code_hash: &str,
        user_id: i64,
        challenge: &str,
        now: i64,
        expires: i64,
    ) -> Result<bool> {
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::AppCodes).await?;
        c.run("DELETE FROM app_codes WHERE expires <= $1", &[&now])
            .await?;
        let n = c.one("SELECT count(*) FROM app_codes", &[]).await?;
        if n.try_get::<_, i64>(0)? >= MAX_APP_CODES {
            c.commit().await?;
            return Ok(false);
        }
        c.run(
            "INSERT INTO app_codes (code_hash, user_id, challenge, expires) VALUES ($1, $2, $3, $4)",
            &[&T(code_hash), &user_id, &T(challenge), &expires],
        )
        .await?;
        c.commit().await?;
        Ok(true)
    }

    /// Takes an app sign-in by its code's hash (once), if not expired: the user and the
    /// PKCE challenge.
    pub async fn take_app_code(&self, code_hash: &str, now: i64) -> Result<Option<(i64, String)>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                "DELETE FROM app_codes WHERE code_hash = $1 AND expires > $2
                 RETURNING user_id, challenge",
                &[&T(code_hash), &now],
            )
            .await?;
        maybe(row, |r| Ok((r.try_get(0)?, r.try_get(1)?)))
    }

    /// A device signed in: a phone with the same key had signed in before (another account,
    /// or again) — that one is replaced; past `MAX_DEVICES` the user's least used goes.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_device(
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
        let mut c = self.conn().await?;
        c.begin().await?;
        lock(&mut c, Lock::Devices).await?;
        c.run("DELETE FROM devices WHERE jkt = $1", &[&T(jkt)])
            .await?;
        c.run(
            "DELETE FROM devices WHERE id IN (SELECT id FROM devices WHERE user_id = $1
             ORDER BY last_seen DESC, id DESC OFFSET $2)",
            &[&user_id, &(MAX_DEVICES - 1)],
        )
        .await?;
        let row = c
            .one(
                "INSERT INTO devices (user_id, name, jkt, point, link_key, access_hash, access_until,
                     refresh_hash, refresh_until, created, last_seen, ip, agent)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, $11, $12) RETURNING id",
                &[
                    &user_id,
                    &T(name),
                    &T(jkt),
                    &point,
                    &T(link_key),
                    &T(&t.access_hash),
                    &t.access_until,
                    &T(&t.refresh_hash),
                    &t.refresh_until,
                    &now,
                    &T(ip),
                    &T(agent),
                ],
            )
            .await?;
        c.commit().await?;
        Ok(row.try_get(0)?)
    }

    /// The device of a live access token, its user not blocked.
    pub async fn device_by_access(&self, access_hash: &str, now: i64) -> Result<Option<Device>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                device!("d.access_hash = $1 AND d.access_until > $2 AND NOT u.blocked"),
                &[&T(access_hash), &now],
            )
            .await?;
        maybe(row, device_row)
    }

    /// A device by id with its links' key: live (its refresh token not past), its user not
    /// blocked — what a signed link of it needs.
    pub async fn device_for_link(&self, id: i64, now: i64) -> Result<Option<(String, Device)>> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                device!("d.id = $1 AND d.refresh_until > $2 AND NOT u.blocked"),
                &[&id, &now],
            )
            .await?;
        maybe(row, |r| Ok((r.try_get(16)?, device_row(r)?)))
    }

    /// What a refresh token is (live, its user not blocked).
    pub async fn device_by_refresh(&self, hash: &str, now: i64) -> Result<Refresh> {
        let mut c = self.conn().await?;
        let row = c
            .first(
                device!("d.refresh_hash = $1 AND d.refresh_until > $2 AND NOT u.blocked"),
                &[&T(hash), &now],
            )
            .await?;
        if let Some(d) = maybe(row, device_row)? {
            return Ok(Refresh::Current(d));
        }
        let row = c
            .first(
                device!(
                    "d.prev_hash = $1 AND d.prev_hash <> '' AND d.refresh_until > $2
                     AND NOT u.blocked"
                ),
                &[&T(hash), &now],
            )
            .await?;
        let previous = maybe(row, |r| Ok((device_row(r)?, r.try_get::<_, i64>(15)?)))?;
        Ok(previous.map_or(Refresh::Unknown, |(d, at)| Refresh::Previous(d, at)))
    }

    /// A device's tokens replaced: `prev` is the refresh token it was asked with.
    pub async fn rotate_device(&self, id: i64, t: &Tokens, prev: &str, now: i64) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "UPDATE devices SET access_hash = $2, access_until = $3, refresh_hash = $4,
                 refresh_until = $5, prev_hash = $6, rotated = $7, last_seen = $7
             WHERE id = $1",
            &[
                &id,
                &T(&t.access_hash),
                &t.access_until,
                &T(&t.refresh_hash),
                &t.refresh_until,
                &T(prev),
                &now,
            ],
        )
        .await?;
        Ok(())
    }

    /// A device used now, from this address and app.
    pub async fn touch_device(&self, id: i64, now: i64, ip: &str, agent: &str) -> Result<()> {
        let mut c = self.conn().await?;
        c.run(
            "UPDATE devices SET last_seen = $2, ip = $3, agent = $4 WHERE id = $1",
            &[&id, &now, &T(ip), &T(agent)],
        )
        .await?;
        Ok(())
    }

    /// A user's devices, the latest used first.
    pub async fn devices(&self, user_id: i64) -> Result<Vec<Device>> {
        let mut c = self.conn().await?;
        let rows = c
            .all(
                device!("d.user_id = $1 ORDER BY d.last_seen DESC, d.id DESC"),
                &[&user_id],
            )
            .await?;
        each(&rows, device_row)
    }

    /// Revokes a device (`user_id`: only if it is theirs; `None`: any, the app's own sign-out
    /// or a theft found).
    pub async fn revoke_device(&self, id: i64, user_id: Option<i64>) -> Result<bool> {
        let mut c = self.conn().await?;
        let n = match &user_id {
            Some(u) => {
                c.run(
                    "DELETE FROM devices WHERE id = $1 AND user_id = $2",
                    &[&id, u],
                )
                .await?
            }
            None => c.run("DELETE FROM devices WHERE id = $1", &[&id]).await?,
        };
        Ok(n == 1)
    }

    /// Drops what has expired — sessions, sign-ins, codes, devices —, the logs' entries past
    /// `LOG_DAYS` and what has long left the lists of others (Audius's; a file of the libraries is
    /// known for ever: it may come back).
    pub async fn sweep(&self, now: i64) -> Result<()> {
        let old = now - LOG_DAYS * 86_400;
        let long_gone = now - GONE_DAYS * 86_400;
        let mut c = self.conn().await?;
        for (sql, before) in [
            ("DELETE FROM file_log WHERE hour < $1", old / 3600),
            ("DELETE FROM login_log WHERE time < $1", old),
            ("DELETE FROM sessions WHERE expires <= $1", now),
            ("DELETE FROM logins WHERE expires <= $1", now),
            ("DELETE FROM challenges WHERE expires <= $1", now),
            ("DELETE FROM app_codes WHERE expires <= $1", now),
            ("DELETE FROM devices WHERE refresh_until <= $1", now),
            (
                "DELETE FROM tracks t WHERE gone < $1 AND print = ''
                 AND NOT EXISTS (SELECT 1 FROM favourite_tracks f WHERE f.item = t.id)",
                long_gone,
            ),
            (
                "DELETE FROM folders f WHERE gone < $1
                 AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.folder = f.id)
                 AND NOT EXISTS (SELECT 1 FROM favourite_folders m WHERE m.item = f.id)",
                long_gone,
            ),
        ] {
            c.run(sql, &[&before]).await?;
        }
        Ok(())
    }
}

/// Holds `what` till the transaction ends; of this database's this schema's only.
async fn lock(c: &mut Conn, what: Lock) -> Result<()> {
    c.all(
        "SELECT pg_advisory_xact_lock(hashtext(current_schema()), $1)",
        &[&(what as i32)],
    )
    .await?;
    Ok(())
}

/// Whether a statement was refused for a value someone has already.
fn taken(e: &anyhow::Error) -> bool {
    e.downcast_ref::<tokio_postgres::Error>()
        .and_then(tokio_postgres::Error::code)
        == Some(&SqlState::UNIQUE_VIOLATION)
}

/// An empty database of its own for a test, on the server of `utils/postgres.sh`.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A schema nobody has used, its name: whose (the process), then anything.
    pub fn schema() -> String {
        let mut id = [0u8; 8];
        getrandom::fill(&mut id).unwrap();
        let run = std::process::id();
        format!("t_{run}_{:016x}", u64::from_ne_bytes(id))
    }

    /// The schemas of the runs that are over go, once a run: the server's memory is small.
    async fn tidy(c: &mut Conn) -> Result<()> {
        static ONCE: AtomicBool = AtomicBool::new(false);
        if ONCE.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        let all = c
            .all(
                "SELECT nspname::text, split_part(nspname, '_', 2) FROM pg_namespace
                 WHERE nspname ~ '^t_[0-9]+_'",
                &[],
            )
            .await?;
        for r in all {
            let (name, run): (String, String) = (r.try_get(0)?, r.try_get(1)?);
            if Path::new("/proc").join(run).exists() {
                continue;
            }
            c.batch(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
                .await?;
        }
        Ok(())
    }

    /// The tables in `schema`, made if they are not there; `old`: see [`Db::new`].
    pub async fn open(schema: &str, old: Option<PathBuf>) -> Result<Db> {
        let db = unprepared(schema, old).await?;
        db.prepare().await?;
        Ok(db)
    }

    /// A database not asked for anything yet, `schema` there for it.
    pub async fn unprepared(schema: &str, old: Option<PathBuf>) -> Result<Db> {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let url = env("TEST_DATABASE_URL").context("TEST_DATABASE_URL: .cargo/config.toml")?;
        let ca = env("TEST_DATABASE_CA").map(PathBuf::from);
        let pool = |options: &str| Pool::new(&url, ca.as_deref(), options);
        let mut c = pool("")?
            .get()
            .await
            .context("нет PostgreSQL для тестов: запустите utils/postgres.sh")?;
        tidy(&mut c).await?;
        c.batch(&format!("CREATE SCHEMA IF NOT EXISTS {schema}"))
            .await?;
        Ok(Db {
            pool: pool(&format!("-c search_path={schema}"))?,
            old,
            ready: AtomicBool::new(false),
        })
    }

    pub async fn fresh() -> Db {
        open(&schema(), None).await.unwrap()
    }

    /// A database whose server does not answer.
    pub fn away() -> Db {
        let mut db = Db::new(
            "postgresql://nobody@127.0.0.1:1/none?sslmode=disable",
            None,
            None,
        )
        .unwrap();
        *db.ready.get_mut() = true;
        db
    }
}

#[cfg(test)]
mod contract;

#[cfg(test)]
mod tests;
