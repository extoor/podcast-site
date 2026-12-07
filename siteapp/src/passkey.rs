//! Passkeys (WebAuthn level 2): the checks the server makes, without a WebAuthn library.
//!
//! - Registration (`navigator.credentials.create`): attestation `none` (the site trusts no
//!   maker of authenticators), the public key from the browser's `getPublicKey()` (DER
//!   SubjectPublicKeyInfo) with its COSE algorithm, so no CBOR is read; the client data
//!   (type, challenge, origin) and the authenticator data (RP ID hash, user present,
//!   attested credential data with the same credential ID) are checked.
//! - Sign-in (`navigator.credentials.get`): the same checks of the client and
//!   authenticator data, then the signature over `authenticatorData ‖ SHA-256(clientData)`
//!   with the stored key (aws-lc-rs: ES256, Ed25519, RS256), and the signature counter
//!   must grow unless the authenticator keeps none (synced passkeys: always 0).
//!
//! Challenges are 32 random bytes, used once and for five minutes (`Db::take_challenge`),
//! bound to the browser that asked by a cookie.

use anyhow::{Result, bail, ensure};
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_ASN1, ED25519, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use sha2::{Digest, Sha256};

/// COSE algorithm identifiers the site takes (in the order it asks for them).
pub const ES256: i64 = -7;
pub const EDDSA: i64 = -8;
pub const RS256: i64 = -257;
pub const ALGORITHMS: [i64; 3] = [ES256, EDDSA, RS256];

/// How long a challenge lives.
pub const CHALLENGE_TTL: i64 = 300;

/// Authenticator data flags.
const UP: u8 = 0x01;
const AT: u8 = 0x40;

/// What a ceremony is checked against: the site's origin and RP ID, the challenge issued.
pub struct Expect<'a> {
    pub origin: &'a str,
    pub rp_id: &'a str,
    /// The challenge as issued, base64url.
    pub challenge: &'a str,
}

/// The RP ID: the host of the site's origin (no scheme, no port).
pub fn rp_id(origin: &str) -> String {
    let host = origin.split("://").nth(1).unwrap_or(origin);
    let host = host.split('/').next().unwrap_or(host);
    // a port goes; an IPv6 literal keeps its colons (WebAuthn takes no IP address anyway)
    match host.strip_prefix('[').and_then(|h| h.split_once(']')) {
        Some((ip, _)) => format!("[{ip}]"),
        None => host.split(':').next().unwrap_or(host).to_owned(),
    }
}

/// `clientDataJSON`: the ceremony's type, the challenge, the origin; never cross-origin.
fn check_client_data(raw: &[u8], kind: &str, e: &Expect) -> Result<()> {
    let c: serde_json::Value =
        serde_json::from_slice(raw).map_err(|_| anyhow::anyhow!("clientDataJSON не JSON"))?;
    let s = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("");
    ensure!(s("type") == kind, "clientDataJSON: не тот тип");
    ensure!(
        !e.challenge.is_empty() && s("challenge") == e.challenge,
        "clientDataJSON: чужой вызов"
    );
    ensure!(s("origin") == e.origin, "clientDataJSON: чужой источник");
    ensure!(
        c.get("crossOrigin").and_then(|v| v.as_bool()) != Some(true),
        "clientDataJSON: из чужого фрейма"
    );
    Ok(())
}

/// The authenticator data's head: the RP ID hash and "user present"; the flags and the
/// signature counter.
fn check_auth_data(data: &[u8], e: &Expect) -> Result<(u8, u32)> {
    ensure!(data.len() >= 37, "authenticatorData: коротко");
    ensure!(
        data[..32] == Sha256::digest(e.rp_id.as_bytes())[..],
        "authenticatorData: чужой RP ID"
    );
    let flags = data[32];
    ensure!(
        flags & UP != 0,
        "authenticatorData: без присутствия пользователя"
    );
    let count = u32::from_be_bytes([data[33], data[34], data[35], data[36]]);
    Ok((flags, count))
}

/// A new passkey: everything the browser sent checked. Returns the signature counter.
#[allow(clippy::too_many_arguments)]
pub fn check_registration(
    e: &Expect,
    client_data: &[u8],
    auth_data: &[u8],
    cred_id: &[u8],
    spki: &[u8],
    alg: i64,
) -> Result<u32> {
    check_client_data(client_data, "webauthn.create", e)?;
    let (flags, count) = check_auth_data(auth_data, e)?;
    ensure!(flags & AT != 0, "authenticatorData: нет данных ключа");
    // attested credential data: AAGUID (16), the ID's length (2), the ID
    let rest = &auth_data[37..];
    ensure!(rest.len() >= 18, "authenticatorData: коротко");
    let n = usize::from(u16::from_be_bytes([rest[16], rest[17]]));
    ensure!(
        (16..=1023).contains(&n) && rest.len() >= 18 + n,
        "authenticatorData: длина ID"
    );
    ensure!(
        &rest[18..18 + n] == cred_id,
        "authenticatorData: не тот ID ключа"
    );
    key_bytes(spki, alg)?;
    Ok(count)
}

/// A sign-in with a stored passkey. Returns the new signature counter.
#[allow(clippy::too_many_arguments)]
pub fn check_assertion(
    e: &Expect,
    client_data: &[u8],
    auth_data: &[u8],
    signature: &[u8],
    spki: &[u8],
    alg: i64,
    stored_count: u32,
) -> Result<u32> {
    check_client_data(client_data, "webauthn.get", e)?;
    let (_, count) = check_auth_data(auth_data, e)?;
    let mut signed = auth_data.to_vec();
    signed.extend_from_slice(&Sha256::digest(client_data));
    let key = key_bytes(spki, alg)?;
    let verify = |a: &'static dyn aws_lc_rs::signature::VerificationAlgorithm| {
        UnparsedPublicKey::new(a, key)
            .verify(&signed, signature)
            .map_err(|_| anyhow::anyhow!("подпись не сходится"))
    };
    match alg {
        ES256 => verify(&ECDSA_P256_SHA256_ASN1)?,
        EDDSA => verify(&ED25519)?,
        RS256 => verify(&RSA_PKCS1_2048_8192_SHA256)?,
        _ => bail!("алгоритм {alg} не поддерживается"),
    }
    // a counter that does not grow: a cloned authenticator (0 and 0: one that keeps none)
    ensure!(
        (count == 0 && stored_count == 0) || count > stored_count,
        "счётчик подписей не растёт: ключ мог быть скопирован"
    );
    Ok(count)
}

/// The key inside a SubjectPublicKeyInfo, in the form aws-lc-rs takes for the algorithm:
/// the uncompressed P-256 point, the 32 bytes of Ed25519, the PKCS#1 RSAPublicKey.
fn key_bytes(spki: &[u8], alg: i64) -> Result<&[u8]> {
    const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const ED25519_OID: &[u8] = &[0x2b, 0x65, 0x70];
    const RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    let bad = || anyhow::anyhow!("ключ: не SubjectPublicKeyInfo");
    let (seq, rest) = der(spki, 0x30).ok_or_else(bad)?;
    ensure!(rest.is_empty(), "ключ: лишнее после ключа");
    let (algo, rest) = der(seq, 0x30).ok_or_else(bad)?;
    let (bits, rest) = der(rest, 0x03).ok_or_else(bad)?;
    ensure!(rest.is_empty(), "ключ: лишнее после ключа");
    let (oid, params) = der(algo, 0x06).ok_or_else(bad)?;
    let (&unused, key) = bits.split_first().ok_or_else(bad)?;
    ensure!(unused == 0, "ключ: неполный байт");
    let ok = match alg {
        ES256 => {
            oid == EC
                && der(params, 0x06).map(|(c, _)| c) == Some(P256)
                && key.len() == 65
                && key[0] == 4
        }
        EDDSA => oid == ED25519_OID && key.len() == 32,
        RS256 => oid == RSA && key.len() >= 256 + 10,
        _ => false,
    };
    ensure!(ok, "ключ не того алгоритма ({alg})");
    Ok(key)
}

/// One DER element of the tag at the start: its contents and what follows.
fn der(b: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (&t, b) = b.split_first()?;
    if t != tag {
        return None;
    }
    let (&l, mut b) = b.split_first()?;
    let len = if l < 0x80 {
        usize::from(l)
    } else {
        let n = usize::from(l & 0x7f);
        if n == 0 || n > 2 || b.len() < n {
            return None;
        }
        let len = b[..n]
            .iter()
            .fold(0usize, |a, &x| (a << 8) | usize::from(x));
        b = &b[n..];
        len
    };
    (b.len() >= len).then(|| b.split_at(len))
}

/// base64url (padding or not) to bytes, with a limit.
pub fn unb64(s: &str, max: usize) -> Result<Vec<u8>> {
    let s = s.trim_end_matches('=');
    ensure!(s.len() <= max * 4 / 3 + 4, "слишком длинное значение");
    B64.decode(s).map_err(|_| anyhow::anyhow!("не base64url"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{
        ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, Ed25519KeyPair, KeyPair,
    };

    const ORIGIN: &str = "https://fm.example.org";

    fn expect(challenge: &str) -> Expect<'_> {
        Expect {
            origin: ORIGIN,
            rp_id: "fm.example.org",
            challenge,
        }
    }

    fn client(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
        serde_json::json!({ "type": kind, "challenge": challenge, "origin": origin })
            .to_string()
            .into_bytes()
    }

    fn auth(rp: &str, flags: u8, count: u32, cred: Option<&[u8]>) -> Vec<u8> {
        let mut a = Sha256::digest(rp.as_bytes()).to_vec();
        a.push(flags);
        a.extend_from_slice(&count.to_be_bytes());
        if let Some(id) = cred {
            a.extend_from_slice(&[0; 16]);
            a.extend_from_slice(&(id.len() as u16).to_be_bytes());
            a.extend_from_slice(id);
            a.extend_from_slice(&[0xa5]); // the COSE key would follow (not read)
        }
        a
    }

    fn p256_spki(point: &[u8]) -> Vec<u8> {
        let mut s = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        s.extend_from_slice(point);
        s
    }

    fn ed_spki(key: &[u8]) -> Vec<u8> {
        let mut s = vec![
            0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
        ];
        s.extend_from_slice(key);
        s
    }

    #[test]
    fn rp_id_is_the_host() {
        assert_eq!(rp_id("https://fm.example.org"), "fm.example.org");
        assert_eq!(rp_id("http://localhost:8080"), "localhost");
        assert_eq!(rp_id("https://[::1]:8443"), "[::1]");
    }

    #[test]
    fn registration() {
        let id = [7u8; 32];
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref()).unwrap();
        let spki = p256_spki(pair.public_key().as_ref());
        let cd = client("webauthn.create", "abc", ORIGIN);
        let ad = auth("fm.example.org", UP | AT, 0, Some(&id));
        assert!(check_registration(&expect("abc"), &cd, &ad, &id, &spki, ES256).is_ok());
        // another challenge, origin, type, RP, credential, algorithm: refused
        assert!(check_registration(&expect("abd"), &cd, &ad, &id, &spki, ES256).is_err());
        let evil = client("webauthn.create", "abc", "https://evil.example");
        assert!(check_registration(&expect("abc"), &evil, &ad, &id, &spki, ES256).is_err());
        let get = client("webauthn.get", "abc", ORIGIN);
        assert!(check_registration(&expect("abc"), &get, &ad, &id, &spki, ES256).is_err());
        let other_rp = auth("example.org", UP | AT, 0, Some(&id));
        assert!(check_registration(&expect("abc"), &cd, &other_rp, &id, &spki, ES256).is_err());
        assert!(check_registration(&expect("abc"), &cd, &ad, &[8; 32], &spki, ES256).is_err());
        assert!(check_registration(&expect("abc"), &cd, &ad, &id, &spki, EDDSA).is_err());
        let absent = auth("fm.example.org", AT, 0, Some(&id));
        assert!(check_registration(&expect("abc"), &cd, &absent, &id, &spki, ES256).is_err());
        // an empty challenge is never a match
        let none = client("webauthn.create", "", ORIGIN);
        assert!(check_registration(&expect(""), &none, &ad, &id, &spki, ES256).is_err());
    }

    #[test]
    fn sign_in_es256() {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref()).unwrap();
        let spki = p256_spki(pair.public_key().as_ref());
        let cd = client("webauthn.get", "xyz", ORIGIN);
        let ad = auth("fm.example.org", UP, 5, None);
        let mut msg = ad.clone();
        msg.extend_from_slice(&Sha256::digest(&cd));
        let sig = pair.sign(&rng, &msg).unwrap();
        let e = expect("xyz");
        assert_eq!(
            check_assertion(&e, &cd, &ad, sig.as_ref(), &spki, ES256, 4).unwrap(),
            5
        );
        // the counter must grow
        assert!(check_assertion(&e, &cd, &ad, sig.as_ref(), &spki, ES256, 5).is_err());
        // a changed byte anywhere: refused
        let mut bad = sig.as_ref().to_vec();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(check_assertion(&e, &cd, &ad, &bad, &spki, ES256, 0).is_err());
        let mut ad2 = ad.clone();
        ad2[33] = 9;
        assert!(check_assertion(&e, &cd, &ad2, sig.as_ref(), &spki, ES256, 0).is_err());
        let cd2 = client("webauthn.get", "xyz", "https://fm.example.org:444");
        assert!(check_assertion(&e, &cd2, &ad, sig.as_ref(), &spki, ES256, 0).is_err());
    }

    #[test]
    fn sign_in_ed25519_without_a_counter() {
        let rng = SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let spki = ed_spki(pair.public_key().as_ref());
        let cd = client("webauthn.get", "q", ORIGIN);
        let ad = auth("fm.example.org", UP, 0, None);
        let mut msg = ad.clone();
        msg.extend_from_slice(&Sha256::digest(&cd));
        let sig = pair.sign(&msg);
        let e = expect("q");
        assert_eq!(
            check_assertion(&e, &cd, &ad, sig.as_ref(), &spki, EDDSA, 0).unwrap(),
            0
        );
        // the key under another algorithm: refused
        assert!(check_assertion(&e, &cd, &ad, sig.as_ref(), &spki, ES256, 0).is_err());
    }

    #[test]
    fn der_lengths() {
        assert_eq!(
            der(&[0x04, 0x02, 1, 2, 3], 0x04),
            Some((&[1u8, 2][..], &[3u8][..]))
        );
        assert_eq!(der(&[0x04, 0x05, 1], 0x04), None);
        assert_eq!(
            der(&[0x04, 0x81, 0x01, 9], 0x04),
            Some((&[9u8][..], &[][..]))
        );
        assert_eq!(der(&[0x04, 0x80], 0x04), None);
        assert_eq!(der(&[0x05, 0x00], 0x04), None);
    }
}
