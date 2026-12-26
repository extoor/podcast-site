//! The data of the SQLite file the application had before PostgreSQL, taken over once: when
//! the new database has nobody in it. The file is only read: it stays as it was, the way back.

use super::pool::Conn;
use anyhow::{Context, Result, ensure};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value};
use std::fmt::Write;
use std::path::Path;
use tokio::sync::mpsc;

/// The settings row that says it is done (and when, Unix seconds).
const DONE: &str = "moved_from_sqlite";

/// The schema the old program left (its `user_version`).
const VERSION: i64 = 9;

/// Rows sent at once.
const ROWS: usize = 500;

/// A table: its name, its columns, what adds them from a JSON list. The order: a table comes
/// after those its rows point to. Sign-ins under way (minutes old at most) are left behind.
struct Table {
    name: &'static str,
    /// The rows as the new table has them.
    select: &'static str,
    insert: &'static str,
    count: &'static str,
}

macro_rules! table {
    ($name:literal, $cols:literal) => {
        table!($name, $cols, $cols)
    };
    ($name:literal, $cols:literal, $from:literal) => {
        Table {
            name: $name,
            select: concat!("SELECT ", $from, " FROM ", $name),
            insert: concat!(
                "INSERT INTO ",
                $name,
                " (",
                $cols,
                ") SELECT ",
                $cols,
                " FROM json_populate_recordset(NULL::",
                $name,
                ", $1)"
            ),
            count: concat!("SELECT count(*) FROM ", $name),
        }
    };
}

const TABLES: &[Table] = &[
    table!(
        "users",
        "id, google_sub, email, name, created, last_login, blocked, nick, nick_key, webauthn_id, limit_files, limit_gb"
    ),
    table!(
        "sessions",
        "id, token_hash, user_id, csrf, created, expires, ip, agent, last_seen",
        "rowid AS id, token_hash, user_id, csrf, created, expires, ip, agent, last_seen"
    ),
    table!(
        "login_log",
        "id, time, user_id, email, event, detail, ip, agent"
    ),
    table!("sections", "pos, def"),
    table!(
        "passkeys",
        "id, user_id, cred_id, public_key, alg, sign_count, name, created, last_used"
    ),
    table!(
        "file_log",
        "id, user_id, hour, path, ip, agent, bytes, requests",
        "rowid AS id, user_id, hour, path, ip, agent, bytes, requests"
    ),
    table!("settings", "key, value"),
    table!(
        "devices",
        "id, user_id, name, jkt, point, link_key, access_hash, access_until, refresh_hash, refresh_until, prev_hash, rotated, created, last_seen, ip, agent"
    ),
];

/// The next ids given go on after those taken over.
const IDS: &str = "SELECT setval(pg_get_serial_sequence(t, 'id'), n + 1, false) FROM (
    SELECT 'users' AS t, coalesce(max(id), 0) AS n FROM users
    UNION ALL SELECT 'sessions', coalesce(max(id), 0) FROM sessions
    UNION ALL SELECT 'login_log', coalesce(max(id), 0) FROM login_log
    UNION ALL SELECT 'passkeys', coalesce(max(id), 0) FROM passkeys
    UNION ALL SELECT 'file_log', coalesce(max(id), 0) FROM file_log
    UNION ALL SELECT 'devices', coalesce(max(id), 0) FROM devices) AS last";

/// Takes the file's data over, inside the caller's transaction: all of it or nothing.
pub async fn take_over(c: &mut Conn, old: &Path) -> Result<()> {
    if c.first("SELECT 1 FROM settings WHERE key = $1", &[&DONE])
        .await?
        .is_some()
    {
        return Ok(());
    }
    if !old.try_exists()? {
        qlog::info!("База: прежней базы SQLite нет: {}", old.display());
        return Ok(());
    }
    let someone: bool = c
        .one("SELECT EXISTS (SELECT 1 FROM users)", &[])
        .await?
        .try_get(0)?;
    if someone {
        qlog::warn!(
            "База: в PostgreSQL уже есть пользователи, база SQLite {} не переносится",
            old.display()
        );
        return Ok(());
    }
    // read piece by piece: the file is never whole in memory
    let (tx, mut rx) = mpsc::channel(2);
    let from = old.to_owned();
    let reading = tokio::task::spawn_blocking(move || read(&from, &tx));
    let mut taken = [0u64; TABLES.len()];
    while let Some((n, rows)) = rx.recv().await {
        let rows: Vec<Map<String, Value>> = rows;
        let list = Value::Array(rows.into_iter().map(Value::Object).collect());
        let table: &Table = &TABLES[n];
        taken[n] += c
            .run(table.insert, &[&tokio_postgres::types::Json(&list)])
            .await
            .with_context(|| format!("таблица {}", table.name))?;
    }
    let there = reading.await??;
    let mut said = String::new();
    for ((t, taken), there) in TABLES.iter().zip(taken).zip(there) {
        let kept: i64 = c.one(t.count, &[]).await?.try_get(0)?;
        ensure!(
            taken == there && u64::try_from(kept)? == there,
            "таблица {}: в SQLite строк {there}, перенесено {taken}, в базе {kept}",
            t.name
        );
        let _ = write!(said, " {} {there},", t.name);
    }
    c.all(IDS, &[]).await?;
    c.run(
        "INSERT INTO settings (key, value) VALUES ($1, $2)",
        &[&DONE, &crate::auth::now().to_string()],
    )
    .await?;
    qlog::info!(
        "База перенесена из SQLite {}:{}; файл остался как был",
        old.display(),
        said.trim_end_matches(',')
    );
    Ok(())
}

type Piece = (usize, Vec<Map<String, Value>>);

/// Every table's rows, in pieces; how many each has.
fn read(from: &Path, to: &mpsc::Sender<Piece>) -> Result<Vec<u64>> {
    // not read-only: what the last program left in its write-ahead log is taken in first
    let db = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    ensure!(
        version == VERSION,
        "версия схемы {version}, а нужна {VERSION}: сначала запустите на ней siteapp 0.9"
    );
    let mut there = Vec::new();
    for (n, table) in TABLES.iter().enumerate() {
        let mut q = db.prepare(table.select)?;
        let cols: Vec<String> = q.column_names().map(str::to_owned).collect();
        let mut rows = q.query([])?;
        let mut piece = Vec::with_capacity(ROWS);
        let mut count = 0;
        let send = |piece| {
            to.blocking_send((n, piece))
                .map_err(|_| anyhow::anyhow!("перенос прерван"))
        };
        while let Some(r) = rows.next()? {
            let mut row = Map::new();
            for (i, col) in cols.iter().enumerate() {
                row.insert(col.clone(), value(r.get_ref(i)?));
            }
            piece.push(row);
            count += 1;
            if piece.len() == ROWS {
                send(std::mem::replace(&mut piece, Vec::with_capacity(ROWS)))?;
            }
        }
        if !piece.is_empty() {
            send(piece)?;
        }
        there.push(count);
    }
    Ok(there)
}

/// A value as PostgreSQL reads it from JSON: bytes as `\x…`, text without NUL.
fn value(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => n.into(),
        ValueRef::Real(x) => x.into(),
        ValueRef::Text(t) => String::from_utf8_lossy(t).replace('\0', "").into(),
        ValueRef::Blob(b) => {
            let mut s = String::with_capacity(2 + b.len() * 2);
            s.push_str("\\x");
            for b in b {
                let _ = write!(s, "{b:02x}");
            }
            s.into()
        }
    }
}
