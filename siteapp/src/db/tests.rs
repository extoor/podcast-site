//! What the contract does not say: the schema, the data taken over from SQLite, a server
//! that is away, and the rules of users and passkeys step by step.

use super::testing::{away, fresh, open, schema, unprepared};
use super::*;
use std::time::{Duration, Instant};

#[tokio::test(flavor = "multi_thread")]
async fn users_sessions_logins() {
    let db = fresh().await;
    let login = Login {
        verifier: "v".into(),
        nonce: "n".into(),
        return_to: "/".into(),
    };
    assert!(db.add_login("s1", &login, 0, 100).await.unwrap());
    assert_eq!(db.take_login("s1", 200).await.unwrap(), None, "expired");
    assert!(db.add_login("s2", &login, 0, 100).await.unwrap());
    assert_eq!(db.take_login("s2", 50).await.unwrap(), Some(login));
    assert_eq!(db.take_login("s2", 50).await.unwrap(), None, "only once");

    let u = db.sign_in("sub", "a@example.org", "A", 10).await.unwrap();
    let again = db.sign_in("sub", "b@example.org", "B", 20).await.unwrap();
    assert_eq!(u.id, again.id);
    assert_eq!(
        (again.email.as_str(), again.created, again.last_login),
        ("b@example.org", 10, 20)
    );

    db.add_session("h", u.id, "c", 20, 100, "", "")
        .await
        .unwrap();
    assert_eq!(db.session("h", 50).await.unwrap().unwrap().user.id, u.id);
    // by its row (a signed link), with the hash it signs with; the same rules
    let row = db.session("h", 50).await.unwrap().unwrap().row;
    let (key, s) = db.session_by_row(row, 50).await.unwrap().unwrap();
    assert_eq!((key.as_str(), s.user.id), ("h", u.id));
    assert!(db.session_by_row(row + 1, 50).await.unwrap().is_none());
    assert!(
        db.session_by_row(row, 100).await.unwrap().is_none(),
        "expired"
    );
    assert!(db.session("h", 100).await.unwrap().is_none(), "expired");
    db.set_blocked(u.id, true).await.unwrap();
    assert!(
        db.session("h", 50).await.unwrap().is_none(),
        "blocking ends sessions"
    );
    assert!(
        db.session_by_row(row, 50).await.unwrap().is_none(),
        "and links"
    );
    assert!(
        db.sign_in("sub", "b@example.org", "B", 30)
            .await
            .unwrap()
            .blocked
    );
    db.set_blocked(u.id, false).await.unwrap();
    assert!(
        !db.sign_in("sub", "b@example.org", "B", 30)
            .await
            .unwrap()
            .blocked
    );
    db.add_session("h2", u.id, "c", 30, 100, "", "")
        .await
        .unwrap();
    db.end_session("h2").await.unwrap();
    assert!(db.session("h2", 50).await.unwrap().is_none());

    // a session unused for SESSION_IDLE ends; one in use goes on
    let far = 10 * SESSION_IDLE;
    db.add_session("i1", u.id, "c", 0, far, "192.0.2.1", "A")
        .await
        .unwrap();
    db.add_session("i2", u.id, "c", 0, far, "192.0.2.2", "B")
        .await
        .unwrap();
    db.touch_session("i2", SESSION_IDLE - 10, "192.0.2.3", "B")
        .await
        .unwrap();
    assert!(
        db.session("i1", SESSION_IDLE + 5).await.unwrap().is_none(),
        "idle"
    );
    let s = db.session("i2", SESSION_IDLE + 5).await.unwrap().unwrap();
    assert_eq!(
        (s.ip.as_str(), s.last_seen),
        ("192.0.2.3", SESSION_IDLE - 10)
    );
    let list = db
        .user_sessions(u.id, SESSION_IDLE + 5, "i2")
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].current);
    // another user's session is not ended by its row
    let id = db.user_sessions(u.id, 1, "").await.unwrap()[0].id;
    db.end_user_session(u.id + 1000, id).await.unwrap();
    assert_eq!(db.user_sessions(u.id, 1, "").await.unwrap().len(), 2);
    db.add_session("i3", u.id, "c", 0, far, "", "")
        .await
        .unwrap();
    assert_eq!(
        db.end_sessions(u.id, "i3").await.unwrap(),
        2,
        "all but this one"
    );
    assert!(db.session("i3", 5).await.unwrap().is_some());
    db.end_sessions(u.id, "").await.unwrap();
    assert!(db.session("i3", 5).await.unwrap().is_none());
    assert_eq!(db.users().await.unwrap().len(), 1);

    let other = db.sign_in("sub2", "c@example.org", "", 30).await.unwrap();
    assert_eq!(other.shown_name(), "c");
    assert_eq!(db.set_nick(u.id, "  Zebra   Fan ").await.unwrap(), Ok(()));
    assert_eq!(
        db.set_nick(other.id, "zebra fan").await.unwrap(),
        Err(NickError::Taken)
    );
    assert_eq!(
        db.set_nick(other.id, "<b>").await.unwrap(),
        Err(NickError::Invalid)
    );
    assert_eq!(
        db.set_nick(other.id, "x").await.unwrap(),
        Err(NickError::Invalid)
    );
    assert_eq!(db.set_nick(other.id, "Андрій_1").await.unwrap(), Ok(()));
    assert_eq!(
        db.set_nick(u.id, "андрій_1").await.unwrap(),
        Err(NickError::Taken),
        "Unicode case"
    );
    let me = db.sign_in("sub", "b@example.org", "B", 40).await.unwrap();
    assert_eq!(
        (me.nick.as_str(), me.shown_name()),
        ("Zebra Fan", "Zebra Fan")
    );
    assert_eq!(db.set_nick(u.id, "").await.unwrap(), Ok(()), "cleared");
    assert_eq!(
        db.sign_in("sub", "b@example.org", "B", 40)
            .await
            .unwrap()
            .shown_name(),
        "B"
    );
    assert_eq!(db.users().await.unwrap().len(), 2);

    assert_eq!(db.sections().await.unwrap(), podscan::catalog::presets());
    let mut defs = podscan::catalog::presets();
    defs.swap(1, 2);
    defs[3].visible = false;
    db.set_sections(&defs).await.unwrap();
    assert_eq!(db.sections().await.unwrap(), defs);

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
    db.log(&entry(10, Some(u.id), Event::In)).await.unwrap();
    db.log(&entry(20, None, Event::Failed)).await.unwrap();
    let all = db.log_entries(None, 10).await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].event, all[1].event), (Event::Failed, Event::In));
    assert_eq!(all[1].agent.len(), 400, "cut");
    assert_eq!(db.log_entries(Some(u.id), 10).await.unwrap().len(), 1);
    db.sweep(10 + LOG_DAYS * 86_400 + 5).await.unwrap();
    assert_eq!(
        db.log_entries(None, 10).await.unwrap().len(),
        1,
        "old ones go"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn passkeys_and_challenges() {
    let db = fresh().await;
    let u = db.sign_in("sub", "a@example.org", "A", 10).await.unwrap();
    let v = db.sign_in("sub2", "b@example.org", "B", 10).await.unwrap();
    let h = db.webauthn_id(u.id).await.unwrap();
    assert_eq!(h.len(), 16);
    assert_eq!(db.webauthn_id(u.id).await.unwrap(), h, "made once");
    assert_ne!(db.webauthn_id(v.id).await.unwrap(), h);

    assert!(
        db.add_passkey(u.id, b"c1", b"k", -7, 0, "Mac", 20)
            .await
            .unwrap()
    );
    assert!(
        !db.add_passkey(v.id, b"c1", b"k", -7, 0, "x", 20)
            .await
            .unwrap(),
        "someone else's credential"
    );
    let (p, owner, handle) = db.passkey(b"c1").await.unwrap().unwrap();
    assert_eq!((owner.id, handle.as_deref()), (u.id, Some(&h[..])));
    db.passkey_used(p.id, u.id, 3, 40).await.unwrap();
    let p = &db.passkeys(u.id).await.unwrap()[0];
    assert_eq!((p.sign_count, p.last_used), (3, 40));
    db.delete_passkey(v.id, p.id).await.unwrap();
    assert_eq!(
        db.passkeys(u.id).await.unwrap().len(),
        1,
        "only the owner deletes"
    );
    db.delete_passkey(u.id, p.id).await.unwrap();
    assert!(db.passkey(b"c1").await.unwrap().is_none());
    for i in 0..MAX_PASSKEYS {
        assert!(
            db.add_passkey(u.id, &[i as u8], b"k", -7, 0, "", 20)
                .await
                .unwrap()
        );
    }
    assert!(
        !db.add_passkey(u.id, b"more", b"k", -7, 0, "", 20)
            .await
            .unwrap()
    );

    assert!(
        db.add_challenge("i", "ch", Some(u.id), 0, 100)
            .await
            .unwrap()
    );
    assert_eq!(db.take_challenge("i", 200).await.unwrap(), None, "expired");
    assert!(db.add_challenge("j", "ch", None, 0, 100).await.unwrap());
    assert_eq!(
        db.take_challenge("j", 50).await.unwrap(),
        Some(("ch".into(), None))
    );
    assert_eq!(db.take_challenge("j", 50).await.unwrap(), None, "only once");
}

/// The tables are there once: opened again, nothing is lost; a newer program's are refused.
#[tokio::test(flavor = "multi_thread")]
async fn the_schema_is_kept() {
    let name = schema();
    let db = open(&name, None).await.unwrap();
    db.sign_in("s", "a@example.org", "A", 1).await.unwrap();
    db.prepare().await.unwrap();
    let again = open(&name, None).await.unwrap();
    assert_eq!(again.users().await.unwrap().len(), 1);
    let mut c = again.conn().await.unwrap();
    c.batch("UPDATE schema_version SET version = version + 1")
        .await
        .unwrap();
    let e = open(&name, None).await.err().expect("refused");
    assert!(format!("{e:#}").contains("новее программы"), "{e:#}");
}

/// Two programs starting on an empty database: one makes the tables, the other waits.
#[tokio::test(flavor = "multi_thread")]
async fn two_start_at_once() {
    let name = schema();
    let a = unprepared(&name, None).await.unwrap();
    let b = unprepared(&name, None).await.unwrap();
    let (x, y) = tokio::join!(a.prepare(), b.prepare());
    x.unwrap();
    y.unwrap();
    a.users().await.unwrap();
    b.users().await.unwrap();
}

/// A folder of its own for a test's files, under the system's temporary folder.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("siteapp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The old database with one of everything in it, and gaps between the ids.
fn sqlite(path: &Path) -> rusqlite::Connection {
    let c = rusqlite::Connection::open(path).unwrap();
    // as the old program left it: what was written last is still in the log beside the file
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
    c.execute_batch(include_str!("sqlite_v9.sql")).unwrap();
    c.execute_batch(
        r#"
INSERT INTO users (id, google_sub, email, name, created, last_login, blocked, nick, nick_key, webauthn_id, limit_files, limit_gb) VALUES
  (3, 's3', 'a@example.org', 'Їжак "x" \ y', 1, 20, 0, 'Vega', 'vega', x'00FF10', 0, NULL),
  (7, 's7', 'b@example.org', 'B', 2, 10, 1, '', '', NULL, NULL, 50);
INSERT INTO sessions (rowid, token_hash, user_id, csrf, created, expires, ip, agent, last_seen) VALUES
  (12, 'h12', 3, 'c', 1, 9999999999, '192.0.2.1', 'Firefox', 5000000000);
INSERT INTO passkeys VALUES (4, 3, x'000102FF', x'009F92', -7, 4294967295, 'Мак', 5, 6);
INSERT INTO devices VALUES (9, 3, 'Pixel', 'jkt', x'04AA', 'link', 'acc', 9999999999, 'ref', 9999999999, 'prev', 7, 5, 6, '192.0.2.2', 'app');
INSERT INTO settings VALUES ('limit_files', '5'), ('odd', 'a' || char(0) || 'b');
INSERT INTO logins VALUES ('state', 'v', 'n', '/', 9999999999);
INSERT INTO file_log (rowid, user_id, hour, path, ip, agent, bytes, requests) VALUES
  (2, 3, 100, 'lib/x/2.flac', '', '', 5000000000, 2), (1, 3, 100, 'lib/x/1 ї.flac', '', '', 1, 1);
"#,
    )
    .unwrap();
    let mut defs = podscan::catalog::presets();
    defs[1].access = podscan::catalog::Access::Users;
    defs[1].users = vec![3];
    for (i, d) in defs.iter().enumerate() {
        let def = serde_json::to_string(d).unwrap();
        c.execute("INSERT INTO sections VALUES (?1, ?2)", (i as i64, def))
            .unwrap();
    }
    // more than one piece
    for i in 0..1234 {
        c.execute(
            "INSERT INTO login_log (id, time, user_id, event) VALUES (?1, ?2, ?3, 'moved')",
            (i + 10, i, (i % 2 == 0).then_some(3)),
        )
        .unwrap();
    }
    c
}

/// Everything of the old database is in the new one, under the same ids (signed links and
/// the app's devices name them), once; the file is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn the_old_database_is_taken_over() {
    let dir = scratch("import");
    let file = dir.join("siteapp.db");
    let still_open = sqlite(&file);
    let name = schema();
    let db = open(&name, Some(file.clone())).await.unwrap();

    let users = db.users().await.unwrap();
    assert_eq!(users.iter().map(|u| u.id).collect::<Vec<_>>(), [3, 7]);
    assert_eq!(users[0].name, "Їжак \"x\" \\ y");
    assert_eq!((users[0].blocked, users[1].blocked), (false, true));
    assert_eq!(db.user_limits(3).await.unwrap(), (Some(0), None));
    assert_eq!(db.user_limits(7).await.unwrap(), (None, Some(50)));
    assert_eq!(
        db.set_nick(7, "VEGA").await.unwrap(),
        Err(NickError::Taken),
        "the names' keys too"
    );
    let (hash, s) = db.session_by_row(12, 5_000_000_001).await.unwrap().unwrap();
    assert_eq!((hash.as_str(), s.user.id, s.csrf.as_str()), ("h12", 3, "c"));
    let (p, u, handle) = db.passkey(&[0, 1, 2, 255]).await.unwrap().unwrap();
    assert_eq!((p.id, u.id, p.sign_count, p.alg), (4, 3, u32::MAX, -7));
    assert_eq!(
        (p.public_key, p.name.as_str()),
        (vec![0, 0x9f, 0x92], "Мак")
    );
    assert_eq!(handle.as_deref(), Some(&[0u8, 0xff, 0x10][..]));
    assert_eq!(db.webauthn_id(3).await.unwrap(), [0, 0xff, 0x10], "kept");
    let (key, d) = db.device_for_link(9, 1).await.unwrap().unwrap();
    assert_eq!((key.as_str(), d.name.as_str()), ("link", "Pixel"));
    assert!(matches!(
        db.device_by_refresh("prev", 1).await.unwrap(),
        Refresh::Previous(d, 7) if d.id == 9
    ));
    assert_eq!(db.setting("odd").await.unwrap().as_deref(), Some("ab"));
    let defs = db.sections().await.unwrap();
    assert_eq!(defs[1].users, [3]);
    assert_eq!(defs.len(), podscan::catalog::presets().len());
    let (n, bytes, files) = db.file_usage(3, 0, 10).await.unwrap();
    assert_eq!((n, bytes), (2, 5_000_000_001));
    assert_eq!(files[0].path, "lib/x/2.flac", "in their order");
    let log = db.log_entries(None, 10_000).await.unwrap();
    assert_eq!((log.len(), log[0].id), (1234, 1243));
    assert_eq!(log[0].event, Event::Moved);
    assert_eq!(
        db.take_login("state", 1).await.unwrap(),
        None,
        "left behind"
    );

    // new rows go on after the old ones
    assert_eq!(
        db.sign_in("new", "n@example.org", "N", 1).await.unwrap().id,
        8
    );
    db.add_session("h", 3, "c", 1, 100, "", "").await.unwrap();
    assert_eq!(db.session("h", 2).await.unwrap().unwrap().row, 13);
    // once: what the old file says later is of no interest
    still_open.execute("DELETE FROM users", []).unwrap();
    let again = open(&name, Some(file.clone())).await.unwrap();
    assert_eq!(again.users().await.unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An import that cannot be whole is not made at all, and the database is not used empty.
#[tokio::test(flavor = "multi_thread")]
async fn a_broken_import_changes_nothing() {
    let dir = scratch("broken");
    let file = dir.join("siteapp.db");
    // no such user
    let c = sqlite(&file);
    c.execute_batch(
        "PRAGMA foreign_keys = off;
         INSERT INTO passkeys (user_id, cred_id, public_key, alg, created) VALUES (99, x'01', x'02', -7, 1)",
    )
    .unwrap();
    let name = schema();
    let e = open(&name, Some(file.clone()))
        .await
        .err()
        .expect("refused");
    assert!(format!("{e:#}").contains("passkeys"), "{e:#}");
    c.execute("DELETE FROM passkeys WHERE user_id = 99", [])
        .unwrap();
    let db = open(&name, Some(file.clone())).await.unwrap();
    assert_eq!(db.users().await.unwrap().len(), 2, "whole at the next try");
    // an older schema: the old program first
    c.pragma_update(None, "user_version", 8).unwrap();
    let e = open(&schema(), Some(file.clone())).await.err().unwrap();
    assert!(format!("{e:#}").contains("siteapp 0.9"), "{e:#}");
    // no file at all: a new site
    let db = open(&schema(), Some(dir.join("none.db"))).await.unwrap();
    assert!(db.users().await.unwrap().is_empty());
    // people there already: they stay, nobody is added
    let name = schema();
    let db = open(&name, None).await.unwrap();
    db.sign_in("s", "a@example.org", "A", 1).await.unwrap();
    c.pragma_update(None, "user_version", 9).unwrap();
    let db = open(&name, Some(file)).await.unwrap();
    assert_eq!(db.users().await.unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server that is away: an error at once, not a wait for each request.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_is_away() {
    let db = away();
    let started = Instant::now();
    for _ in 0..100 {
        assert!(db.session("h", 1).await.is_err());
    }
    assert!(started.elapsed() < Duration::from_secs(2));
}

/// Connections the server closed (a restart, another node): the next request opens anew.
#[tokio::test(flavor = "multi_thread")]
async fn closed_connections_are_replaced() {
    let db = fresh().await;
    let mut ids = Vec::new();
    {
        let (mut a, mut b) = (db.conn().await.unwrap(), db.conn().await.unwrap());
        for c in [&mut a, &mut b] {
            let r = c.one("SELECT pg_backend_pid()", &[]).await.unwrap();
            ids.push(r.get::<_, i32>(0));
        }
    }
    let other = fresh().await;
    let mut c = other.conn().await.unwrap();
    for id in ids {
        c.all("SELECT pg_terminate_backend($1)", &[&id])
            .await
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    db.users().await.unwrap();
}

/// A caller gone half way (its browser left): what it did is undone, its locks go, the
/// connection it had is not given to another.
#[tokio::test(flavor = "multi_thread")]
async fn a_transaction_left_half_way() {
    let db = fresh().await;
    for _ in 0..2 * 4 {
        let mut c = db.conn().await.unwrap();
        c.begin().await.unwrap();
        lock(&mut c, Lock::Logins).await.unwrap();
        c.run("DELETE FROM users", &[]).await.unwrap();
        c.run(
            "INSERT INTO settings (key, value) VALUES ('half', 'x')",
            &[],
        )
        .await
        .unwrap();
    }
    assert_eq!(db.setting("half").await.unwrap(), None);
    let login = Login {
        verifier: "v".into(),
        nonce: "n".into(),
        return_to: "/".into(),
    };
    assert!(db.add_login("s", &login, 0, 100).await.unwrap());
}

/// A query that takes too long is given up, and the next one is answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_query_is_given_up() {
    let db = fresh().await;
    let started = Instant::now();
    let mut c = db.conn().await.unwrap();
    assert!(c.all("SELECT pg_sleep(60)::text", &[]).await.is_err());
    drop(c);
    assert!(started.elapsed() < Duration::from_secs(5));
    db.users().await.unwrap();
}

/// Only the server whose certificate the given authority signed, under its own name.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_right_server() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let ca = PathBuf::from(std::env::var("TEST_DATABASE_CA").unwrap());
    let get = async |url: &str, ca: &Path| {
        let p = Pool::new(url, Some(ca), "").unwrap();
        p.get().await.map(|_| ()).map_err(|e| format!("{e:#}"))
    };
    get(&url, &ca).await.unwrap();
    // another name of the same server
    let e = get(&url.replace("localhost", "127.0.0.1"), &ca).await;
    assert!(e.is_err(), "{e:?}");
    // another authority
    let e = get(&url, &ca.with_file_name("other.crt")).await;
    assert!(e.is_err(), "{e:?}");
    let dir = scratch("ca");
    // the authority renewed while the program runs: its file is read again
    let renewed = dir.join("ca.crt");
    std::fs::copy(ca.with_file_name("other.crt"), &renewed).unwrap();
    let p = Pool::new(&url, Some(&renewed), "").unwrap();
    assert!(p.get().await.is_err());
    std::fs::copy(&ca, &renewed).unwrap();
    tokio::time::sleep(Duration::from_millis(2100)).await;
    p.get().await.unwrap();
    let empty = dir.join("empty.crt");
    std::fs::write(&empty, "").unwrap();
    assert!(Pool::new(&url, Some(&empty), "").is_err(), "none at all");
    // TLS is not left out by itself
    assert!(Pool::new(&url, None, "").is_err());
    let _ = std::fs::remove_dir_all(&dir);
    // what is wrong with an address is said without its password
    for bad in [
        "postgresql://u:hunter2@h:port/db",
        "postgresql://u:hunter2@h/db?sslmode=none",
        "hunter2",
    ] {
        let e = Pool::new(bad, Some(&ca), "").err().expect(bad);
        assert!(!format!("{e:#}").contains("hunter2"), "{e:#}");
    }
}
