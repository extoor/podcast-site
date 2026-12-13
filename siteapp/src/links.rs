//! Signed links to the added libraries' files, for a program the visitor's player hands a
//! file to: quasar-sink on a Raspberry Pi downloads it itself, without the visitor's
//! session cookie. The player asks `POST /auth/link` (signed in, from a page of the site)
//! for a file the visitor may have, and gets
//!
//! `/sig/<session>.<until>.<signature>/lib/<id>/<path>`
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

/// The signature: 128 bits of the HMAC.
fn signature(key: &str, row: i64, until: i64, rel: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
    let tag = hmac::sign(
        &key,
        format!("quasar-link/1\n{row}\n{until}\n{rel}").as_bytes(),
    );
    B64.encode(&tag.as_ref()[..16])
}

/// A link to `rel` (a file's path as the catalog has it: `lib/<id>/…`) for the session
/// `row` (its token's hash `key`), good until `until`.
pub fn make(row: i64, key: &str, rel: &str, until: i64) -> String {
    format!(
        "{PREFIX}{row}.{until}.{}/{}",
        signature(key, row, until, rel),
        podscan::text::encode_path(rel)
    )
}

/// What a link says: the session's row, the time, the signature, the file's path as it
/// came (percent-encoded). `None`: not a link's shape.
pub fn parse(path: &str) -> Option<(i64, i64, &str, &str)> {
    let rest = path.strip_prefix(PREFIX)?;
    let (head, file) = rest.split_once('/')?;
    let mut parts = head.splitn(3, '.');
    let row = parts.next()?.parse().ok().filter(|r| *r > 0)?;
    let until = parts.next()?.parse().ok()?;
    let sig = parts.next().filter(|s| s.len() == 22)?;
    Some((row, until, sig, file))
}

/// Whether a link's signature is right and its time not past (nor further ahead than a
/// link is ever made for: a clock moved back).
pub fn valid(row: i64, key: &str, rel: &str, until: i64, sig: &str) -> bool {
    let t = now();
    until > t
        && until <= t + LIFE + 60
        && constant_eq(signature(key, row, until, rel).as_bytes(), sig.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_and_checked() {
        let until = now() + LIFE;
        let link = make(7, "hash", "lib/dsd/A b/c#1.dsf", until);
        assert!(link.starts_with(&format!("/sig/7.{until}.")));
        assert!(link.ends_with("/lib/dsd/A%20b/c%231.dsf"), "{link}");
        let (row, u, sig, file) = parse(&link).unwrap();
        assert_eq!((row, u, file), (7, until, "lib/dsd/A%20b/c%231.dsf"));
        let rel = "lib/dsd/A b/c#1.dsf";
        assert!(valid(7, "hash", rel, until, sig));
        // another session, key, file or time: not this link
        assert!(!valid(8, "hash", rel, until, sig));
        assert!(!valid(7, "other", rel, until, sig));
        assert!(!valid(7, "hash", "lib/dsd/A b/c#2.dsf", until, sig));
        assert!(!valid(7, "hash", rel, until + 1, sig));
        // past, or too far ahead
        let old = now() - 1;
        assert!(!valid(7, "hash", rel, old, &signature("hash", 7, old, rel)));
        let far = now() + LIFE + 3600;
        assert!(!valid(7, "hash", rel, far, &signature("hash", 7, far, rel)));
        for bad in [
            "/sig/",
            "/sig/7.1/lib/x",
            "/sig/0.1.aaaaaaaaaaaaaaaaaaaaaa/lib/x",
            "/lib/x",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }
}
