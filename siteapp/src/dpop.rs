//! DPoP proofs (RFC 9449): the app signs every request with a key that never leaves its
//! phone (Android Keystore), so a token taken from it is of no use elsewhere. Only ES256
//! (P-256): what the Keystore makes in hardware.
//!
//! A proof is a JWT: the header names the key (`jwk`, public parts only), the body says
//! which request it is for (`htm`, `htu`), when (`iat`), a unique `jti` (a proof is good
//! once) and, with a token, the token's hash (`ath`). The key is known by its thumbprint
//! (RFC 7638): a device keeps the same one for its life.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

/// How far a proof's time may be from the server's (the phone's clock is not exact).
pub const SKEW: i64 = 60;

/// A proof's size at most (a P-256 key and a short body: well under 1 KB).
const MAX_PROOF: usize = 2048;

/// Proofs remembered at most (each for `2 * SKEW`); more at once — refused.
const MAX_SEEN: usize = 100_000;

/// Why a proof is not taken (said to the client only as `invalid_dpop_proof`).
#[derive(Debug, PartialEq)]
pub enum Refused {
    Shape,
    Key,
    Signature,
    Request,
    Time,
    Token,
    Replayed,
    Busy,
}

/// A proof that held: the key's thumbprint and its public point (uncompressed).
#[derive(Debug)]
pub struct Proof {
    pub jkt: String,
    pub point: Vec<u8>,
}

#[derive(Deserialize)]
struct Header {
    typ: String,
    alg: String,
    jwk: Jwk,
}

#[derive(Deserialize)]
struct Jwk {
    kty: String,
    crv: String,
    x: String,
    y: String,
    /// A private part must never come: a proof with one is refused.
    d: Option<String>,
}

#[derive(Deserialize)]
struct Claims {
    htm: String,
    htu: String,
    iat: i64,
    jti: String,
    ath: Option<String>,
}

/// The thumbprint of a P-256 key (RFC 7638: the required members, sorted, no spaces).
pub fn thumbprint(x: &str, y: &str) -> String {
    let canon = format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#);
    B64.encode(Sha256::digest(canon.as_bytes()))
}

/// The `ath` of a token: its SHA-256, base64url.
pub fn token_hash(token: &str) -> String {
    B64.encode(Sha256::digest(token.as_bytes()))
}

/// The proofs seen lately, so that none is taken twice.
#[derive(Default)]
pub struct Seen {
    ids: Mutex<HashMap<String, i64>>,
}

impl Seen {
    /// Whether `id` is new (and now remembered until `until`).
    fn first(&self, id: String, now: i64, until: i64) -> Result<(), Refused> {
        let mut ids = self.ids.lock().unwrap_or_else(|e| e.into_inner());
        if ids.len() >= MAX_SEEN {
            ids.retain(|_, u| *u > now);
            if ids.len() >= MAX_SEEN {
                return Err(Refused::Busy);
            }
        }
        match ids.get(&id) {
            Some(u) if *u > now => Err(Refused::Replayed),
            _ => {
                ids.insert(id, until);
                Ok(())
            }
        }
    }
}

/// Checks a proof for a request: method `htm`, URL `htu` (scheme, host and path, no query),
/// the time `now` and, if the request carries a token, that token. Good once.
pub fn check(
    proof: &str,
    htm: &str,
    htu: &str,
    token: Option<&str>,
    now: i64,
    seen: &Seen,
) -> Result<Proof, Refused> {
    if proof.len() > MAX_PROOF {
        return Err(Refused::Shape);
    }
    let mut parts = proof.split('.');
    let (Some(h), Some(c), Some(s), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Refused::Shape);
    };
    let json = |p: &str| B64.decode(p).map_err(|_| Refused::Shape);
    let header: Header = serde_json::from_slice(&json(h)?).map_err(|_| Refused::Shape)?;
    let claims: Claims = serde_json::from_slice(&json(c)?).map_err(|_| Refused::Shape)?;
    let sig = json(s)?;
    let k = &header.jwk;
    if header.typ != "dpop+jwt" || header.alg != "ES256" {
        return Err(Refused::Shape);
    }
    if k.kty != "EC" || k.crv != "P-256" || k.d.is_some() {
        return Err(Refused::Key);
    }
    let (x, y) = (
        B64.decode(&k.x).map_err(|_| Refused::Key)?,
        B64.decode(&k.y).map_err(|_| Refused::Key)?,
    );
    if x.len() != 32 || y.len() != 32 {
        return Err(Refused::Key);
    }
    let mut point = Vec::with_capacity(65);
    point.push(4);
    point.extend_from_slice(&x);
    point.extend_from_slice(&y);
    // the signed part: header and body as they came
    let signed = &proof[..h.len() + 1 + c.len()];
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &point)
        .verify(signed.as_bytes(), &sig)
        .map_err(|_| Refused::Signature)?;
    if claims.htm != htm || claims.htu != htu {
        return Err(Refused::Request);
    }
    if (claims.iat - now).abs() > SKEW {
        return Err(Refused::Time);
    }
    match (token, claims.ath.as_deref()) {
        (None, None) => {}
        (Some(t), Some(a)) if crate::auth::constant_eq(token_hash(t).as_bytes(), a.as_bytes()) => {}
        _ => return Err(Refused::Token),
    }
    if claims.jti.is_empty() || claims.jti.len() > 64 {
        return Err(Refused::Shape);
    }
    let jkt = thumbprint(&k.x, &k.y);
    seen.first(format!("{jkt} {}", claims.jti), now, now + 2 * SKEW)?;
    Ok(Proof { jkt, point })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};

    /// A phone's key, for tests.
    pub struct Phone(EcdsaKeyPair);

    impl Default for Phone {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Phone {
        pub fn new() -> Self {
            let rng = SystemRandom::new();
            let pkcs8 =
                EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
            Self(
                EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref()).unwrap(),
            )
        }

        fn xy(&self) -> (String, String) {
            let p = self.0.public_key().as_ref();
            (B64.encode(&p[1..33]), B64.encode(&p[33..65]))
        }

        pub fn jkt(&self) -> String {
            let (x, y) = self.xy();
            thumbprint(&x, &y)
        }

        /// A proof with these header and body members.
        pub fn sign_raw(&self, header: serde_json::Value, claims: serde_json::Value) -> String {
            let head = B64.encode(header.to_string());
            let body = B64.encode(claims.to_string());
            let input = format!("{head}.{body}");
            let sig = self.0.sign(&SystemRandom::new(), input.as_bytes()).unwrap();
            format!("{input}.{}", B64.encode(sig.as_ref()))
        }

        pub fn proof(
            &self,
            htm: &str,
            htu: &str,
            token: Option<&str>,
            iat: i64,
            jti: &str,
        ) -> String {
            let (x, y) = self.xy();
            let mut claims = serde_json::json!({"htm": htm, "htu": htu, "iat": iat, "jti": jti});
            if let Some(t) = token {
                claims["ath"] = token_hash(t).into();
            }
            self.sign_raw(
                serde_json::json!({"typ": "dpop+jwt", "alg": "ES256",
                                   "jwk": {"kty": "EC", "crv": "P-256", "x": x, "y": y}}),
                claims,
            )
        }
    }

    const URL: &str = "https://example.org/api/v1/sections";

    #[test]
    fn a_good_proof_once() {
        let phone = Phone::new();
        let seen = Seen::default();
        let p = phone.proof("GET", URL, None, 1000, "a");
        let ok = check(&p, "GET", URL, None, 1000, &seen).unwrap();
        assert_eq!(ok.jkt, phone.jkt());
        assert_eq!(ok.point.len(), 65);
        assert_eq!(
            check(&p, "GET", URL, None, 1000, &seen).unwrap_err(),
            Refused::Replayed
        );
        // the same id later, past its memory: the time refuses it anyway
        assert_eq!(
            check(&p, "GET", URL, None, 1000 + 3 * SKEW, &seen).unwrap_err(),
            Refused::Time
        );
    }

    #[test]
    fn the_wrong_request_time_or_token() {
        let phone = Phone::new();
        let seen = Seen::default();
        let p = |jti: &str| phone.proof("GET", URL, None, 1000, jti);
        assert_eq!(
            check(&p("1"), "POST", URL, None, 1000, &seen).unwrap_err(),
            Refused::Request
        );
        assert_eq!(
            check(
                &p("2"),
                "GET",
                "https://example.org/api/v1/me",
                None,
                1000,
                &seen
            )
            .unwrap_err(),
            Refused::Request
        );
        assert_eq!(
            check(&p("3"), "GET", URL, None, 1000 + SKEW + 1, &seen).unwrap_err(),
            Refused::Time
        );
        assert_eq!(
            check(&p("4"), "GET", URL, Some("tok"), 1000, &seen).unwrap_err(),
            Refused::Token
        );
        let t = phone.proof("GET", URL, Some("tok"), 1000, "5");
        assert!(check(&t, "GET", URL, Some("tok"), 1000, &seen).is_ok());
        let t = phone.proof("GET", URL, Some("tok"), 1000, "6");
        assert_eq!(
            check(&t, "GET", URL, Some("other"), 1000, &seen).unwrap_err(),
            Refused::Token
        );
        assert_eq!(
            check(&t, "GET", URL, None, 1000, &seen).unwrap_err(),
            Refused::Token
        );
    }

    #[test]
    fn a_forged_or_odd_proof() {
        let phone = Phone::new();
        let other = Phone::new();
        let seen = Seen::default();
        // another key's signature under this key's header
        let good = phone.proof("GET", URL, None, 1000, "x");
        let bad = other.proof("GET", URL, None, 1000, "x");
        let (head, rest) = good.split_once('.').unwrap();
        let (body, _) = rest.split_once('.').unwrap();
        let sig = bad.rsplit_once('.').unwrap().1;
        let forged = format!("{head}.{body}.{sig}");
        assert_eq!(
            check(&forged, "GET", URL, None, 1000, &seen).unwrap_err(),
            Refused::Signature
        );
        // a body changed after signing
        let changed_body = B64.encode(
            r#"{"htm":"GET","htu":"https://example.org/api/v1/sections","iat":1000,"jti":"y"}"#,
        );
        let tampered = format!("{head}.{changed_body}.{}", good.rsplit_once('.').unwrap().1);
        assert_eq!(
            check(&tampered, "GET", URL, None, 1000, &seen).unwrap_err(),
            Refused::Signature
        );
        let (x, y) = phone.xy();
        let claims = serde_json::json!({"htm": "GET", "htu": URL, "iat": 1000, "jti": "z"});
        for header in [
            serde_json::json!({"typ": "JWT", "alg": "ES256", "jwk": {"kty": "EC", "crv": "P-256", "x": x, "y": y}}),
            serde_json::json!({"typ": "dpop+jwt", "alg": "none", "jwk": {"kty": "EC", "crv": "P-256", "x": x, "y": y}}),
            serde_json::json!({"typ": "dpop+jwt", "alg": "HS256", "jwk": {"kty": "EC", "crv": "P-256", "x": x, "y": y}}),
        ] {
            let p = phone.sign_raw(header, claims.clone());
            assert_eq!(
                check(&p, "GET", URL, None, 1000, &seen).unwrap_err(),
                Refused::Shape
            );
        }
        let p = phone.sign_raw(
            serde_json::json!({"typ": "dpop+jwt", "alg": "ES256",
                               "jwk": {"kty": "EC", "crv": "P-256", "x": x, "y": y, "d": "secret"}}),
            claims,
        );
        assert_eq!(
            check(&p, "GET", URL, None, 1000, &seen).unwrap_err(),
            Refused::Key
        );
        for junk in ["", "a.b", "a.b.c.d", "!!.!!.!!", &"a".repeat(MAX_PROOF + 1)] {
            assert_eq!(
                check(junk, "GET", URL, None, 1000, &seen).unwrap_err(),
                Refused::Shape,
                "{junk:.20}"
            );
        }
    }

    #[test]
    fn thumbprint_of_rfc_7638_shape() {
        // RFC 7638 §3.1 is RSA; the EC form is the same rule: 43 characters of base64url
        assert_eq!(thumbprint("x", "y").len(), 43);
        assert_ne!(thumbprint("x", "y"), thumbprint("y", "x"));
    }
}
