//! rclone's configuration file: the remotes a library may be read from. Of a remote only
//! what reading needs is taken; what would be read wrong (another kind of remote, a crypt
//! made in another way) is refused, not guessed.

use crate::crypt::{Cipher, Names};
use anyhow::{Context, Result, bail};
use base64::Engine;
use std::collections::BTreeMap;
use std::path::Path;

/// The file's sections: a remote's name and its settings. Never printed: it has the keys.
pub struct Conf(BTreeMap<String, BTreeMap<String, String>>);

/// How an S3 server is reached.
pub struct S3Conf {
    /// The remote's name.
    pub name: String,
    /// `https://host[:port]` or `http://…`, no path.
    pub endpoint: String,
    pub region: String,
    pub key: String,
    pub secret: String,
    /// `host/bucket/key`, not `bucket.host/key`.
    pub path_style: bool,
}

/// A remote's path resolved: the bucket, the prefix in it, and the cipher over it.
pub struct Place {
    pub s3: S3Conf,
    pub bucket: String,
    /// No `/` at its ends; empty: the whole bucket.
    pub prefix: String,
    pub cipher: Option<Cipher>,
}

impl Conf {
    /// The file at `path`, or every file of a folder (several Secrets mounted in one: a
    /// remote's name must be in one of them only); `None`: none given.
    pub fn load(path: Option<&Path>) -> Result<Option<Self>> {
        let Some(path) = path else { return Ok(None) };
        let read = |p: &Path| -> Result<Self> {
            let text = std::fs::read_to_string(p)
                .with_context(|| format!("не удалось прочитать {}", p.display()))?;
            Self::parse(&text).with_context(|| p.display().to_string())
        };
        if !path.is_dir() {
            return read(path).map(Some);
        }
        let mut all = Self(BTreeMap::new());
        for e in path.read_dir()? {
            let e = e?;
            // (a Secret's volume keeps its versions in `..` folders)
            if e.file_name().as_encoded_bytes().starts_with(b".") || !e.path().is_file() {
                continue;
            }
            for (name, r) in read(&e.path())?.0 {
                if all.0.insert(name.clone(), r).is_some() {
                    bail!("{}: remote {name:?} есть в двух файлах", path.display());
                }
            }
        }
        Ok(Some(all))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut all = BTreeMap::new();
        let mut at: Option<String> = None;
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(['#', ';']) {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                all.entry(name.trim().to_owned())
                    .or_insert_with(BTreeMap::new);
                at = Some(name.trim().to_owned());
                continue;
            }
            // the line itself may hold a key: only its number is said
            let Some((k, v)) = line.split_once('=') else {
                bail!("rclone.conf: строка {} не «ключ = значение»", n + 1);
            };
            let Some(remote) = at.as_ref().and_then(|a| all.get_mut(a)) else {
                bail!("rclone.conf: строка {} вне раздела", n + 1);
            };
            remote.insert(k.trim().to_owned(), v.trim().to_owned());
        }
        Ok(Self(all))
    }

    /// `remote:path`: an S3 remote, or a crypt over one.
    pub fn place(&self, at: &str) -> Result<Place> {
        let (name, path) = at
            .split_once(':')
            .with_context(|| format!("{at:?}: нужно <remote>:<путь>"))?;
        let r = self.remote(name)?;
        let path = path.trim_matches('/');
        if path.split('/').any(|s| s == "." || s == "..") {
            bail!("{at:?}: путь с . или ..");
        }
        match r.get("type").map(String::as_str) {
            Some("s3") => self.s3(name, r, path),
            Some("crypt") => {
                let cipher = cipher(name, r)?;
                let under = r
                    .get("remote")
                    .with_context(|| format!("remote {name}: нет remote"))?;
                let (base, dir) = under
                    .split_once(':')
                    .with_context(|| format!("remote {name}: remote — не <remote>:<путь>"))?;
                let b = self.remote(base)?;
                if b.get("type").map(String::as_str) != Some("s3") {
                    bail!("remote {name}: под crypt — только s3");
                }
                let dir = dir.trim_matches('/');
                let inner = cipher.path(path);
                let whole = match (dir.is_empty(), inner.is_empty()) {
                    (_, true) => dir.to_owned(),
                    (true, _) => inner,
                    _ => format!("{dir}/{inner}"),
                };
                let mut p = self.s3(base, b, &whole)?;
                p.cipher = Some(cipher);
                Ok(p)
            }
            t => bail!("remote {name}: тип {t:?} не поддерживается (s3 или crypt над s3)"),
        }
    }

    fn remote(&self, name: &str) -> Result<&BTreeMap<String, String>> {
        self.0
            .get(name)
            .with_context(|| format!("rclone.conf: нет remote {name:?}"))
    }

    fn s3(&self, name: &str, r: &BTreeMap<String, String>, path: &str) -> Result<Place> {
        let get = |k: &str| r.get(k).filter(|v| !v.is_empty());
        let need = |k: &str| {
            get(k)
                .cloned()
                .with_context(|| format!("remote {name}: нет {k}"))
        };
        let (bucket, prefix) = path.split_once('/').unwrap_or((path, ""));
        if bucket.is_empty() {
            bail!("remote {name}: в пути нет бакета");
        }
        let endpoint = need("endpoint")?;
        let endpoint = endpoint.trim_end_matches('/');
        // as rclone: no scheme means https
        let endpoint = if endpoint.contains("://") {
            endpoint.to_owned()
        } else {
            format!("https://{endpoint}")
        };
        let host = endpoint
            .strip_prefix("https://")
            .or_else(|| endpoint.strip_prefix("http://"))
            .with_context(|| format!("remote {name}: endpoint — http:// или https://"))?;
        if host.is_empty() || host.contains(['/', '@', '?', '#']) {
            bail!("remote {name}: endpoint — только схема, хост и порт");
        }
        if get("session_token").is_some() || get("sse_customer_key").is_some() {
            bail!("remote {name}: session_token и sse_customer_key не поддерживаются");
        }
        Ok(Place {
            s3: S3Conf {
                name: name.to_owned(),
                endpoint,
                region: get("region").cloned().unwrap_or("us-east-1".into()),
                key: need("access_key_id")?,
                secret: need("secret_access_key")?,
                path_style: get("force_path_style").is_none_or(|v| v != "false"),
            },
            bucket: bucket.to_owned(),
            prefix: prefix.trim_matches('/').to_owned(),
            cipher: None,
        })
    }
}

fn cipher(name: &str, r: &BTreeMap<String, String>) -> Result<Cipher> {
    let is = |k: &str, default: &str| -> String {
        r.get(k)
            .filter(|v| !v.is_empty())
            .cloned()
            .unwrap_or(default.into())
    };
    for (k, default) in [
        ("filename_encoding", "base32"),
        ("no_data_encryption", "false"),
        ("pass_bad_blocks", "false"),
    ] {
        if is(k, default) != default {
            bail!("remote {name}: {k} = {} не поддерживается", is(k, default));
        }
    }
    let names = match (
        is("filename_encryption", "standard").as_str(),
        is("directory_name_encryption", "true").as_str(),
    ) {
        ("standard", "true") => Names::Encrypted,
        ("off", _) => Names::Plain {
            suffix: match is("suffix", ".bin").as_str() {
                "none" => String::new(),
                s if s.starts_with('.') => s.to_owned(),
                s => format!(".{s}"),
            },
        },
        (f, d) => bail!(
            "remote {name}: filename_encryption = {f} с directory_name_encryption = {d} не поддерживается"
        ),
    };
    let secret = |k: &str| -> Result<Vec<u8>> {
        r.get(k).filter(|v| !v.is_empty()).map_or_else(
            || Ok(Vec::new()),
            |v| reveal(v).with_context(|| format!("remote {name}: {k} не читается")),
        )
    };
    let password = secret("password")?;
    if password.is_empty() {
        bail!("remote {name}: нет password");
    }
    Cipher::new(&password, &secret("password2")?, names)
}

/// What rclone's configuration hides its passwords with: AES-CTR by a key that is in its
/// source for everyone — against a glance, not a secret.
const HIDE: [u8; 32] = [
    0x9c, 0x93, 0x5b, 0x48, 0x73, 0x0a, 0x55, 0x4d, 0x6b, 0xfd, 0x7c, 0x63, 0xc8, 0x86, 0xa9, 0x2b,
    0xd3, 0x90, 0x19, 0x8e, 0xb8, 0x12, 0x8a, 0xfb, 0xf4, 0xde, 0x16, 0x2b, 0x8b, 0x95, 0xf6, 0x38,
];

/// A password as `rclone obscure` wrote it: 16 bytes of the counter, then the text.
fn reveal(v: &str) -> Result<Vec<u8>> {
    let all = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(v)
        .ok()
        .context("не base64")?;
    let (iv, text) = all.split_first_chunk::<16>().context("короче счётчика")?;
    Ok(crate::crypt::ctr(&HIDE, *iv, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The word as `rclone obscure potato` writes it.
    const POTATO: &str = "E54NMOS7sjcLTQlCehWnddISUEOgYg";

    const S3: &str = "[s]\ntype = s3\nprovider = Minio\nendpoint = http://127.0.0.1:9000\naccess_key_id = a\nsecret_access_key = b\n";

    #[test]
    fn places() {
        let c = Conf::parse(S3).unwrap();
        let p = c.place("s:music/A B/").unwrap();
        assert_eq!((p.bucket.as_str(), p.prefix.as_str()), ("music", "A B"));
        assert_eq!(p.s3.endpoint, "http://127.0.0.1:9000");
        assert!(p.s3.path_style && p.cipher.is_none());
        for bad in ["s:", "s:/", "x:music", "music", "s:music/../other"] {
            assert!(c.place(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_folder_of_files() {
        let dir = std::env::temp_dir().join(format!("store-conf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("..data")).unwrap();
        std::fs::write(dir.join("one.conf"), S3).unwrap();
        std::fs::write(dir.join("two.conf"), S3.replace("[s]", "[t]")).unwrap();
        let c = Conf::load(Some(&dir)).unwrap().unwrap();
        assert!(c.place("s:a").is_ok() && c.place("t:a").is_ok());
        std::fs::write(dir.join("three.conf"), S3).unwrap();
        assert!(Conf::load(Some(&dir)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(Conf::load(Some(&dir)).is_err());
        assert!(Conf::load(None).unwrap().is_none());
    }

    #[test]
    fn a_password_of_rclone() {
        assert_eq!(reveal(POTATO).unwrap(), b"potato");
    }

    #[test]
    fn what_is_not_read_right_is_refused() {
        let with = |more: &str| {
            Conf::parse(&format!("{S3}[c]\ntype = crypt\nremote = s:b/d\n{more}"))
                .unwrap()
                .place("c:")
                .map(|p| p.prefix)
        };
        let pass = &format!("password = {POTATO}\n");
        assert!(with("").is_err());
        assert!(with("password = ***\n").is_err());
        assert!(with(&format!("{pass}filename_encoding = base64\n")).is_err());
        assert!(with(&format!("{pass}filename_encryption = obfuscate\n")).is_err());
        assert!(with(&format!("{pass}directory_name_encryption = false\n")).is_err());
        assert!(with(&format!("{pass}no_data_encryption = true\n")).is_err());
        assert_eq!(with(pass).unwrap(), "d");
        // an error never says the line it is about
        let e = Conf::parse("[a]\nsecret").err().unwrap().to_string();
        assert!(!e.contains("secret"), "{e}");
    }
}
