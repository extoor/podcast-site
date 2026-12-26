//! What the application relies on in its database, whatever the database is: only the public
//! functions of `Db`, no SQL. `fresh` is the one place that says which database is tested.

use super::*;
use std::sync::Barrier;
use std::thread;

/// An empty database, its schema up to date.
fn fresh() -> Db {
    Db::memory().unwrap()
}

const DAY: i64 = 86_400;

fn user(db: &Db, sub: &str) -> User {
    db.sign_in(sub, &format!("{sub}@example.org"), sub, 10)
        .unwrap()
}

fn login() -> Login {
    Login {
        verifier: "v".into(),
        nonce: "n".into(),
        return_to: "/zx/".into(),
    }
}

/// A device's tokens, their hashes told apart by `n`; both live until `until`.
fn tokens(n: &str, until: i64) -> Tokens {
    Tokens {
        access_hash: format!("access-{n}"),
        access_until: until,
        refresh_hash: format!("refresh-{n}"),
        refresh_until: until,
    }
}

fn device(db: &Db, user: i64, n: &str, until: i64, now: i64) -> i64 {
    let (jkt, link) = (format!("jkt-{n}"), format!("link-{n}"));
    db.add_device(
        user,
        n,
        &jkt,
        b"point",
        &link,
        &tokens(n, until),
        now,
        "192.0.2.1",
        "app",
    )
    .unwrap()
}

fn entry(time: i64, user_id: Option<i64>) -> LogEntry {
    LogEntry {
        id: 0,
        time,
        user_id,
        email: "a@example.org".into(),
        event: Event::In,
        detail: String::new(),
        ip: String::new(),
        agent: String::new(),
    }
}

/// `n` threads at once, each running `f` with its number: how many said yes.
fn at_once(n: usize, f: impl Fn(usize) -> bool + Sync) -> usize {
    let (start, f) = (&Barrier::new(n), &f);
    thread::scope(|s| {
        let all: Vec<_> = (0..n)
            .map(|i| {
                s.spawn(move || {
                    start.wait();
                    f(i)
                })
            })
            .collect();
        all.into_iter()
            .map(|t| usize::from(t.join().expect("a thread's queries")))
            .sum()
    })
}

#[test]
fn a_new_database_is_empty() {
    let db = fresh();
    assert!(db.users().unwrap().is_empty());
    assert_eq!(db.user(1).unwrap(), None);
    assert_eq!(db.sections().unwrap(), podscan::catalog::presets());
    assert!(db.log_entries(None, 10).unwrap().is_empty());
    assert!(db.session("h", 0).unwrap().is_none());
    assert_eq!(db.take_login("s", 0).unwrap(), None);
    assert_eq!(db.setting("k").unwrap(), None);
    db.sweep(0).unwrap();
    db.backup().unwrap();
}

#[test]
fn a_sign_in_under_way() {
    let db = fresh();
    assert!(db.add_login("s", &login(), 0, 100).unwrap());
    assert_eq!(db.login_return("s", 99).unwrap().as_deref(), Some("/zx/"));
    assert_eq!(db.login_return("s", 100).unwrap(), None, "expired");
    assert_eq!(db.login_return("other", 50).unwrap(), None);
    assert_eq!(
        db.take_login("s", 99).unwrap(),
        Some(login()),
        "asked for, it stayed"
    );
    assert_eq!(db.login_return("s", 50).unwrap(), None, "taken");
}

#[test]
fn sign_ins_under_way_are_bounded() {
    let db = fresh();
    for i in 0..MAX_LOGINS {
        assert!(db.add_login(&i.to_string(), &login(), 0, 100).unwrap());
    }
    assert!(!db.add_login("more", &login(), 50, 200).unwrap());
    assert!(
        db.add_login("later", &login(), 100, 200).unwrap(),
        "the expired ones make room"
    );
}

#[test]
fn challenges_are_bounded() {
    let db = fresh();
    for i in 0..MAX_LOGINS {
        assert!(db.add_challenge(&i.to_string(), "c", None, 0, 100).unwrap());
    }
    assert!(!db.add_challenge("more", "c", None, 50, 200).unwrap());
    assert!(db.add_challenge("later", "c", None, 100, 200).unwrap());
}

#[test]
fn users_are_found_and_ordered() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    assert_eq!(db.user(a.id).unwrap(), Some(a.clone()));
    assert_eq!(db.user(b.id + 1000).unwrap(), None);
    db.sign_in("a", "a@example.org", "A", 30).unwrap();
    db.sign_in("b", "b@example.org", "B", 20).unwrap();
    let ids = |db: &Db| db.users().unwrap().iter().map(|u| u.id).collect::<Vec<_>>();
    assert_eq!(ids(&db), [a.id, b.id], "the latest sign-in first");
    // a passkey's sign-in counts as one
    assert!(db.add_passkey(b.id, b"c", b"k", -7, 0, "", 5).unwrap());
    let key = db.passkeys(b.id).unwrap()[0].id;
    db.passkey_used(key, b.id, 1, 40).unwrap();
    assert_eq!(ids(&db), [b.id, a.id]);
    assert_eq!(db.user(b.id).unwrap().unwrap().last_login, 40);
}

#[test]
fn a_nickname_is_kept_and_freed() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    assert_eq!(db.set_nick(a.id, "Їжак").unwrap(), Ok(()));
    assert_eq!(db.set_nick(a.id, "їжак").unwrap(), Ok(()), "one's own");
    assert_eq!(db.set_nick(b.id, "ЇЖАК").unwrap(), Err(NickError::Taken));
    assert_eq!(db.user(b.id).unwrap().unwrap().nick, "", "nothing changed");
    // refused, the database goes on: a failed statement must not spoil the next one
    assert_eq!(db.set_nick(b.id, "Vega").unwrap(), Ok(()));
    // none is no nickname: any number of users has it
    assert_eq!(db.set_nick(a.id, "").unwrap(), Ok(()));
    assert_eq!(db.set_nick(b.id, "").unwrap(), Ok(()));
    assert_eq!(db.set_nick(b.id, "Їжак").unwrap(), Ok(()), "freed");
}

#[test]
fn limits_and_settings() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    assert_eq!(db.user_limits(a.id).unwrap(), (None, None));
    db.set_user_limits(a.id, Some(0), Some(50)).unwrap();
    assert_eq!(db.user_limits(a.id).unwrap(), (Some(0), Some(50)));
    assert_eq!(db.user_limits(b.id).unwrap(), (None, None), "only theirs");
    db.set_user_limits(a.id, None, Some(7)).unwrap();
    assert_eq!(db.user_limits(a.id).unwrap(), (None, Some(7)));
    assert_eq!(db.user_limits(a.id + 1000).unwrap(), (None, None));

    db.set_setting("k", Some("1")).unwrap();
    db.set_setting("k", Some("{\"a\": \"ї\"}")).unwrap();
    db.set_setting("other", Some("")).unwrap();
    assert_eq!(db.setting("k").unwrap().as_deref(), Some("{\"a\": \"ї\"}"));
    assert_eq!(db.setting("other").unwrap().as_deref(), Some(""));
    db.set_setting("k", None).unwrap();
    db.set_setting("k", None).unwrap();
    assert_eq!(db.setting("k").unwrap(), None);
}

#[test]
fn sections_are_replaced_whole() {
    let db = fresh();
    let all = podscan::catalog::presets();
    db.set_sections(&all).unwrap();
    db.set_sections(&all[..1]).unwrap();
    assert_eq!(db.sections().unwrap(), all[..1]);
    let mut back = all.clone();
    back.reverse();
    db.set_sections(&back).unwrap();
    assert_eq!(db.sections().unwrap(), back, "in the order given");
}

#[test]
fn sessions_of_a_user() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    for (token, whose) in [("a1", a.id), ("a2", a.id), ("b1", b.id)] {
        db.add_session(token, whose, "csrf", 20, 1000, "192.0.2.1", "Firefox")
            .unwrap();
    }
    assert!(
        db.add_session("a1", b.id, "csrf", 20, 1000, "", "")
            .is_err(),
        "a token is one session's"
    );
    let s = db.session("a1", 30).unwrap().unwrap();
    assert_eq!(
        (s.user.id, s.csrf.as_str(), s.ip.as_str(), s.agent.as_str()),
        (a.id, "csrf", "192.0.2.1", "Firefox")
    );
    assert_eq!(s.last_seen, 20);
    db.touch_session("a1", 40, "192.0.2.9", "Chrome").unwrap();
    let list = db.user_sessions(a.id, 50, "a2").unwrap();
    let seen: Vec<_> = list
        .iter()
        .map(|s| (s.last_seen, s.created, s.current))
        .collect();
    assert_eq!(seen, [(40, 20, false), (20, 20, true)], "the latest first");
    assert_eq!(list[0].id, s.row, "the list and the link name it alike");
    db.end_user_session(a.id, s.row).unwrap();
    assert!(db.session("a1", 50).unwrap().is_none());
    assert!(db.session_by_row(s.row, 50).unwrap().is_none());
    // a row's number given again: the link is signed with the hash of the one it was made by
    let last = db.session("b1", 50).unwrap().unwrap().row;
    db.end_session("b1").unwrap();
    db.add_session("b2", b.id, "csrf", 50, 1000, "", "")
        .unwrap();
    if let Some((hash, _)) = db.session_by_row(last, 60).unwrap() {
        assert_eq!(hash, "b2");
    }
    db.set_blocked(b.id, true).unwrap();
    db.set_blocked(b.id, false).unwrap();
    assert!(db.session("b2", 60).unwrap().is_none(), "blocked: ended");
    assert!(db.session("a2", 60).unwrap().is_some(), "others' stay");
}

#[test]
fn passkeys_of_a_user() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    // any bytes: a zero, an invalid UTF-8
    let (cred, key) = ([0u8, 255, 1], [0u8, 159, 146, 150]);
    assert!(
        db.add_passkey(a.id, &cred, &key, -257, u32::MAX, "Мак", 20)
            .unwrap()
    );
    assert!(db.add_passkey(a.id, b"2", b"k", -8, 0, "", 21).unwrap());
    let all = db.passkeys(a.id).unwrap();
    assert_eq!(
        all.iter().map(|p| p.created).collect::<Vec<_>>(),
        [21, 20],
        "the newest first"
    );
    let p = &all[1];
    assert_eq!((&p.cred_id[..], &p.public_key[..]), (&cred[..], &key[..]));
    assert_eq!((p.alg, p.sign_count, p.last_used), (-257, u32::MAX, 0));
    assert_eq!((p.user_id, p.name.as_str()), (a.id, "Мак"));
    let (found, owner, handle) = db.passkey(&cred).unwrap().unwrap();
    assert_eq!((&found, owner.id, handle), (p, a.id, None), "no handle yet");
    assert!(db.passkeys(b.id).unwrap().is_empty());
}

#[test]
fn an_apps_sign_in_code() {
    let db = fresh();
    let a = user(&db, "a");
    assert!(db.add_app_code("h", a.id, "pkce", 0, 60).unwrap());
    assert_eq!(db.take_app_code("other", 10).unwrap(), None);
    assert_eq!(db.take_app_code("h", 60).unwrap(), None, "expired");
    assert_eq!(
        db.take_app_code("h", 59).unwrap(),
        Some((a.id, "pkce".into()))
    );
    assert_eq!(db.take_app_code("h", 59).unwrap(), None, "only once");
    for i in 0..MAX_APP_CODES {
        assert!(db.add_app_code(&i.to_string(), a.id, "p", 0, 60).unwrap());
    }
    assert!(!db.add_app_code("more", a.id, "p", 30, 90).unwrap());
    assert!(db.add_app_code("later", a.id, "p", 60, 120).unwrap());
}

#[test]
fn a_device_and_its_tokens() {
    let db = fresh();
    let a = user(&db, "a");
    let id = device(&db, a.id, "pixel", 100, 20);
    let d = db.device_by_access("access-pixel", 99).unwrap().unwrap();
    assert_eq!((d.id, d.user.id, d.name.as_str()), (id, a.id, "pixel"));
    assert_eq!((d.jkt.as_str(), d.ip.as_str()), ("jkt-pixel", "192.0.2.1"));
    assert_eq!((d.created, d.last_seen, d.agent.as_str()), (20, 20, "app"));
    assert!(db.device_by_access("access-pixel", 100).unwrap().is_none());
    assert!(db.device_by_access("refresh-pixel", 50).unwrap().is_none());
    let (key, d) = db.device_for_link(id, 99).unwrap().unwrap();
    assert_eq!((key.as_str(), d.id), ("link-pixel", id));
    assert!(db.device_for_link(id, 100).unwrap().is_none());

    // new tokens: the old refresh token is known as the previous one, the old access is not
    db.rotate_device(id, &tokens("new", 200), "refresh-pixel", 50)
        .unwrap();
    assert!(db.device_by_access("access-pixel", 60).unwrap().is_none());
    assert!(db.device_by_access("access-new", 150).unwrap().is_some());
    assert!(matches!(
        db.device_by_refresh("refresh-new", 150).unwrap(),
        Refresh::Current(d) if d.id == id && d.last_seen == 50
    ));
    assert!(matches!(
        db.device_by_refresh("refresh-pixel", 150).unwrap(),
        Refresh::Previous(d, 50) if d.id == id
    ));
    for (hash, now) in [("refresh-new", 200), ("refresh-pixel", 200), ("", 60)] {
        let r = db.device_by_refresh(hash, now).unwrap();
        assert!(matches!(r, Refresh::Unknown), "{hash:?} at {now}: {r:?}");
    }
    db.touch_device(id, 70, "192.0.2.7", "app 2").unwrap();
    let d = &db.devices(a.id).unwrap()[0];
    assert_eq!(
        (d.last_seen, d.ip.as_str(), d.agent.as_str()),
        (70, "192.0.2.7", "app 2")
    );

    // a blocked user's device opens nothing; let in again, it goes on
    db.set_blocked(a.id, true).unwrap();
    assert!(db.device_by_access("access-new", 80).unwrap().is_none());
    assert!(db.device_for_link(id, 80).unwrap().is_none());
    let r = db.device_by_refresh("refresh-new", 80).unwrap();
    assert!(matches!(r, Refresh::Unknown));
    db.set_blocked(a.id, false).unwrap();
    assert!(db.device_by_access("access-new", 80).unwrap().is_some());
}

#[test]
fn devices_of_a_user() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    let first = device(&db, a.id, "one", 1000, 20);
    let second = device(&db, a.id, "two", 1000, 30);
    let ids = |whose| {
        let all = db.devices(whose).unwrap();
        all.iter().map(|d| d.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(a.id), [second, first], "the latest used first");
    assert!(!db.revoke_device(first, Some(b.id)).unwrap(), "not theirs");
    assert!(db.revoke_device(first, Some(a.id)).unwrap());
    assert!(!db.revoke_device(first, Some(a.id)).unwrap(), "gone");
    assert!(db.revoke_device(second, None).unwrap());

    // the same phone (its key) signs in to another account: it is that account's now
    device(&db, a.id, "phone", 1000, 40);
    let again = db
        .add_device(
            b.id,
            "phone",
            "jkt-phone",
            b"point",
            "link",
            &tokens("again", 1000),
            50,
            "",
            "",
        )
        .unwrap();
    assert_eq!((ids(a.id), ids(b.id)), (vec![], vec![again]));

    // past the limit the least used one goes, not the oldest
    db.revoke_device(again, None).unwrap();
    let all: Vec<_> = (0..MAX_DEVICES)
        .map(|i| device(&db, a.id, &i.to_string(), 1000, 100 + i))
        .collect();
    db.touch_device(all[0], 500, "", "").unwrap();
    let last = device(&db, a.id, "last", 1000, 600);
    let left = ids(a.id);
    assert_eq!(left.len() as i64, MAX_DEVICES);
    assert_eq!(left[..2], [last, all[0]]);
    assert!(!left.contains(&all[1]));
}

#[test]
fn files_are_counted_by_the_hour() {
    let db = fresh();
    let (a, b) = (user(&db, "a"), user(&db, "b"));
    let hour = 3600;
    db.file_used(a.id, 5 * hour, "x/1.flac", "192.0.2.1", "A", 100)
        .unwrap();
    db.file_used(a.id, 5 * hour + 9, "x/1.flac", "192.0.2.2", "B", 11)
        .unwrap();
    db.file_used(a.id, 5 * hour, "x/2 ї.flac", "", "", 1)
        .unwrap();
    db.file_used(a.id, 6 * hour, "x/1.flac", "", "", 1 << 40)
        .unwrap();
    db.file_used(b.id, 6 * hour, "x/3.flac", "", "", 7).unwrap();
    let (n, bytes, rows) = db.file_usage(a.id, 5 * hour + 1800, 10).unwrap();
    assert_eq!((n, bytes), (2, 112 + (1 << 40)), "the whole hour counts");
    let rows: Vec<_> = rows
        .iter()
        .map(|r| (r.hour, r.path.as_str(), r.bytes))
        .collect();
    assert_eq!(
        rows,
        [
            (6, "x/1.flac", 1 << 40),
            (5, "x/2 ї.flac", 1),
            (5, "x/1.flac", 111)
        ],
        "the newest first"
    );
    let (n, bytes, rows) = db.file_usage(a.id, 6 * hour, 1).unwrap();
    assert_eq!((n, bytes, rows.len()), (1, 1 << 40, 1));
    let (_, _, rows) = db.file_usage(a.id, 0, 10).unwrap();
    let first = rows.last().unwrap();
    assert_eq!(
        (first.ip.as_str(), first.agent.as_str()),
        ("192.0.2.2", "B")
    );
    let (n, bytes, rows) = db.file_usage(a.id + 1000, 0, 10).unwrap();
    assert_eq!((n, bytes, rows.len()), (0, 0, 0));
}

#[test]
fn the_log_is_bounded() {
    let db = fresh();
    let a = user(&db, "a");
    for i in 0..MAX_LOG + 5 {
        db.log(&entry(i, (i % 2 == 0).then_some(a.id))).unwrap();
    }
    let all = db.log_entries(None, MAX_LOG * 2).unwrap();
    assert_eq!(all.len() as i64, MAX_LOG);
    assert_eq!((all[0].time, all.last().unwrap().time), (MAX_LOG + 4, 5));
    let theirs = db.log_entries(Some(a.id), 3).unwrap();
    assert_eq!(theirs.len(), 3);
    assert!(theirs.iter().all(|e| e.user_id == Some(a.id)));
}

#[test]
fn every_event_comes_back() {
    let db = fresh();
    let all = [
        Event::In,
        Event::Blocked,
        Event::Failed,
        Event::Out,
        Event::Moved,
        Event::Limit,
    ];
    for event in all {
        let e = LogEntry {
            event,
            detail: "ї".repeat(300),
            ..entry(1, None)
        };
        db.log(&e).unwrap();
    }
    let got = db.log_entries(None, 10).unwrap();
    assert!(got.iter().map(|e| e.event).eq(all.into_iter().rev()));
    assert_eq!(got[0].detail, "ї".repeat(200), "cut by letters");
}

/// The hourly sweep: what has expired goes, what is live stays.
#[test]
fn the_sweep() {
    let db = fresh();
    let a = user(&db, "a");
    let now = 2 * LOG_DAYS * DAY;
    for (n, until) in [("old", now), ("live", now + 1)] {
        db.add_session(n, a.id, "c", now - 1, until, "", "")
            .unwrap();
        assert!(db.add_login(n, &login(), 0, until).unwrap());
        assert!(db.add_challenge(n, "c", None, 0, until).unwrap());
        assert!(db.add_app_code(n, a.id, "p", 0, until).unwrap());
        device(&db, a.id, n, until, now - 1);
    }
    let old = now - LOG_DAYS * DAY;
    db.log(&entry(old - 1, None)).unwrap();
    db.log(&entry(old, None)).unwrap();
    db.file_used(a.id, old - 1, "old", "", "", 1).unwrap();
    db.file_used(a.id, old, "live", "", "", 1).unwrap();
    db.sweep(now).unwrap();
    // asked about a moment before: only the rows themselves can be missing
    let then = now - 1;
    assert!(db.session("old", then).unwrap().is_none());
    assert!(db.session("live", then).unwrap().is_some());
    assert!(db.take_login("old", then).unwrap().is_none());
    assert!(db.take_login("live", then).unwrap().is_some());
    assert!(db.take_challenge("old", then).unwrap().is_none());
    assert!(db.take_challenge("live", then).unwrap().is_some());
    assert!(db.take_app_code("old", then).unwrap().is_none());
    assert!(db.take_app_code("live", then).unwrap().is_some());
    let names: Vec<_> = db.devices(a.id).unwrap();
    assert_eq!(names.len(), 1);
    assert_eq!(names[0].name, "live");
    assert_eq!(db.log_entries(None, 10).unwrap().len(), 1);
    let (_, _, rows) = db.file_usage(a.id, 0, 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, "live");
    assert_eq!(db.users().unwrap().len(), 1);
}

/// Text from outside with a NUL in it (a form can carry one) and what looks like SQL: kept
/// or cleaned, never an error of the database.
#[test]
fn any_text_is_taken() {
    let db = fresh();
    let a = user(&db, "a");
    let odd = "a\0b'); DROP TABLE users; -- \u{202e}😀";
    let same = |s: &str| s.replace('\0', "") == odd.replace('\0', "");
    let e = LogEntry {
        detail: odd.into(),
        agent: odd.into(),
        ..entry(1, None)
    };
    db.log(&e).unwrap();
    assert!(same(&db.log_entries(None, 1).unwrap()[0].detail));
    assert!(db.add_passkey(a.id, b"c", b"k", -7, 0, odd, 1).unwrap());
    assert!(same(&db.passkeys(a.id).unwrap()[0].name));
    device(&db, a.id, odd, 100, 1);
    assert!(same(&db.devices(a.id).unwrap()[0].name));
    db.add_session("h", a.id, "c", 1, 100, "", odd).unwrap();
    assert!(same(&db.session("h", 2).unwrap().unwrap().agent));
    db.file_used(a.id, 1, odd, "", odd, 1).unwrap();
    assert!(same(&db.file_usage(a.id, 0, 1).unwrap().2[0].path));
    db.set_setting("k", Some(odd)).unwrap();
    assert!(same(&db.setting("k").unwrap().unwrap()));
    // asked for by what a stranger sends: nothing is found, nothing breaks
    assert!(db.session(odd, 2).unwrap().is_none());
    assert_eq!(db.take_login(odd, 2).unwrap(), None);
    assert_eq!(db.login_return(odd, 2).unwrap(), None);
    assert_eq!(db.take_challenge(odd, 2).unwrap(), None);
    assert!(db.device_by_access(odd, 2).unwrap().is_none());
    let u = db.sign_in(odd, odd, odd, 5).unwrap();
    assert_eq!(db.sign_in(odd, odd, odd, 6).unwrap().id, u.id);
}

/// Many requests at once: what is good once is given once, and no limit is passed.
#[test]
fn at_the_same_moment() {
    const N: usize = 16;
    let db = fresh();
    let a = user(&db, "a");
    assert!(db.add_login("s", &login(), 0, 100).unwrap());
    assert!(db.add_challenge("c", "x", None, 0, 100).unwrap());
    assert!(db.add_app_code("h", a.id, "p", 0, 100).unwrap());
    assert_eq!(at_once(N, |_| db.take_login("s", 1).unwrap().is_some()), 1);
    let once = at_once(N, |_| db.take_challenge("c", 1).unwrap().is_some());
    assert_eq!(once, 1);
    let once = at_once(N, |_| db.take_app_code("h", 1).unwrap().is_some());
    assert_eq!(once, 1);

    let added = at_once(N, |i| {
        db.add_passkey(a.id, &[i as u8], b"k", -7, 0, "", 1)
            .unwrap()
    });
    assert_eq!(added as i64, MAX_PASSKEYS);
    assert_eq!(db.passkeys(a.id).unwrap().len(), added);

    for i in 0..MAX_LOGINS - 5 {
        assert!(db.add_login(&i.to_string(), &login(), 0, 100).unwrap());
    }
    let room = at_once(N, |i| {
        db.add_login(&format!("t{i}"), &login(), 0, 100).unwrap()
    });
    assert_eq!(room, 5);

    // one Google account, first seen by many requests: one user
    let new = at_once(N, |_| {
        db.sign_in("new", "n@example.org", "N", 5).unwrap().id > 0
    });
    assert_eq!((new, db.users().unwrap().len()), (N, 2));
    let handles = std::sync::Mutex::new(std::collections::HashSet::new());
    at_once(N, |_| {
        let id = db.webauthn_id(a.id).unwrap();
        handles.lock().unwrap().insert(id)
    });
    assert_eq!(handles.into_inner().unwrap().len(), 1, "one handle");

    // a nickname two want
    let b = user(&db, "b");
    let won = at_once(2, |i| db.set_nick([a.id, b.id][i], "Vega").unwrap().is_ok());
    assert_eq!(won, 1);

    // the counts of one file from many requests add up
    at_once(N, |_| {
        db.file_used(a.id, 7200, "f", "", "", 10).unwrap();
        true
    });
    let (n, bytes, _) = db.file_usage(a.id, 0, 10).unwrap();
    assert_eq!((n, bytes), (1, 10 * N as i64));

    // phones signing in together: never past the limit
    at_once(N * 2, |i| {
        device(&db, a.id, &format!("p{i}"), 100, 10 + i as i64) > 0
    });
    assert_eq!(db.devices(a.id).unwrap().len() as i64, MAX_DEVICES);

    // the sections saved by two administrators: one list or the other, never a mix
    let all = podscan::catalog::presets();
    let (one, two) = (all[..2].to_vec(), all[1..].to_vec());
    at_once(2, |i| {
        db.set_sections([&one, &two][i]).unwrap();
        true
    });
    let got = db.sections().unwrap();
    assert!(got == one || got == two);
}
