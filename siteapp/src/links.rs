//! Signed links to the added libraries' files, for a program the visitor's player hands a
//! file to: quasar-sink on a Raspberry Pi downloads it itself, without the visitor's
//! session cookie. The player asks `POST /auth/link` (signed in, from a page of the site)
//! for a file the visitor may have, and gets
//!
//! `/sig/<session>.<until>.<signature>/lib/<id>/<path>`
//!
//! The site's app (`device`) gets the same links for its device: `d<id>` in place of the
//! session's row, signed with the device's own random key (`devices.link_key`); they die
//! with the device (revoked, signed out, its user blocked).
//!
//! `session` — the session's row (never its token or the token's hash), `until` — Unix
//! seconds (`LIFE` from now; the player asks again before), `signature` — HMAC-SHA-256 of
//! the session, the time and the file's path, keyed with the session token's hash (only
//! the database has it): no other key to keep, and a link dies with its session — signed
//! out, ended in the profile or by an administrator, the user blocked. Each request of the
//! link is checked as the visitor's own request would be (`private::library_check`): the
//! section still theirs, the limits, the file log (with the downloader's address).

use crate::auth::{constant_eq, now};
use aws_lc_rs::hmac;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;

/// Where signed links start (nginx sends them to the application).
pub const PREFIX: &str = "/sig/";

/// How long a link is good for. The player asks for a new one when less than a third is
/// left; a download that runs past it is asked again by the player.
pub const LIFE: i64 = 15 * 60;

/// Whose a link is: a browser's session (its row) or an app's device (its id).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Owner {
    Session(i64),
    Device(i64),
}

impl std::fmt::Display for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Session(row) => write!(f, "{row}"),
            Self::Device(id) => write!(f, "d{id}"),
        }
    }
}

/// The signature: 128 bits of the HMAC.
fn signature(key: &str, owner: Owner, until: i64, rel: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
    let tag = hmac::sign(
        &key,
        format!("quasar-link/1\n{owner}\n{until}\n{rel}").as_bytes(),
    );
    B64.encode(&tag.as_ref()[..16])
}

/// A link to `rel` (a file's path as the catalog has it: `lib/<id>/…`) for `owner`, signed
/// with its key (a session's token hash, a device's link key), good until `until`.
pub fn make(owner: Owner, key: &str, rel: &str, until: i64) -> String {
    format!(
        "{PREFIX}{owner}.{until}.{}/{}",
        signature(key, owner, until, rel),
        podscan::text::encode_path(rel)
    )
}

/// What a link says: whose, the time, the signature, the file's path as it came
/// (percent-encoded). `None`: not a link's shape.
pub fn parse(path: &str) -> Option<(Owner, i64, &str, &str)> {
    let rest = path.strip_prefix(PREFIX)?;
    let (head, file) = rest.split_once('/')?;
    let mut parts = head.splitn(3, '.');
    let who = parts.next()?;
    let number = |s: &str| {
        (!s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
            .filter(|n| *n > 0)
    };
    let owner = match who.strip_prefix('d') {
        Some(id) => Owner::Device(number(id)?),
        None => Owner::Session(number(who)?),
    };
    let until = parts.next()?.parse().ok()?;
    let sig = parts.next().filter(|s| s.len() == 22)?;
    Some((owner, until, sig, file))
}

/// Whether a link's signature is right and its time not past (nor further ahead than a
/// link is ever made for: a clock moved back).
pub fn valid(owner: Owner, key: &str, rel: &str, until: i64, sig: &str) -> bool {
    let t = now();
    until > t
        && until <= t + LIFE + 60
        && constant_eq(signature(key, owner, until, rel).as_bytes(), sig.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_and_checked() {
        let until = now() + LIFE;
        let s7 = Owner::Session(7);
        let link = make(s7, "hash", "lib/dsd/A b/c#1.dsf", until);
        assert!(link.starts_with(&format!("/sig/7.{until}.")));
        assert!(link.ends_with("/lib/dsd/A%20b/c%231.dsf"), "{link}");
        let (owner, u, sig, file) = parse(&link).unwrap();
        assert_eq!((owner, u, file), (s7, until, "lib/dsd/A%20b/c%231.dsf"));
        let rel = "lib/dsd/A b/c#1.dsf";
        assert!(valid(s7, "hash", rel, until, sig));
        // another session, a device of the same number, key, file or time: not this link
        assert!(!valid(Owner::Session(8), "hash", rel, until, sig));
        assert!(!valid(Owner::Device(7), "hash", rel, until, sig));
        assert!(!valid(s7, "other", rel, until, sig));
        assert!(!valid(s7, "hash", "lib/dsd/A b/c#2.dsf", until, sig));
        assert!(!valid(s7, "hash", rel, until + 1, sig));
        // past, or too far ahead
        let old = now() - 1;
        assert!(!valid(
            s7,
            "hash",
            rel,
            old,
            &signature("hash", s7, old, rel)
        ));
        let far = now() + LIFE + 3600;
        assert!(!valid(
            s7,
            "hash",
            rel,
            far,
            &signature("hash", s7, far, rel)
        ));
        // a device's link
        let d = make(Owner::Device(3), "k", rel, until);
        assert!(d.starts_with(&format!("/sig/d3.{until}.")));
        let (owner, _, sig, _) = parse(&d).unwrap();
        assert_eq!(owner, Owner::Device(3));
        assert!(valid(owner, "k", rel, until, sig));
        for bad in [
            "/sig/",
            "/sig/7.1/lib/x",
            "/sig/0.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/sig/d0.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/sig/d.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/sig/07.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/sig/+7.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/sig/x7.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/lib/x",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }
}
