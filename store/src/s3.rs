//! An S3 bucket, reading only: a folder's listing (ListObjectsV2) and a range of an object
//! (GET), signed by AWS Signature Version 4. The keys never get into an error or the log.

use crate::conf::S3Conf;
use crate::stats::{self, End, Meter, Meters, Op, Purpose};
use anyhow::{Context, Result, bail};
use hmac::{Hmac, KeyInit, Mac};
use quick_xml::events::Event;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::http::{Response, StatusCode};

/// Tries of a request that failed for a reason that may pass, and the wait before the next.
const TRIES: u32 = 3;
const WAIT: Duration = Duration::from_millis(250);
/// A listing's page is at most a thousand names; so many pages are a folder no one keeps.
const PAGES: usize = 200;
/// A page's XML, at most.
const PAGE_MAX: u64 = 8 << 20;

pub struct S3 {
    agent: ureq::Agent,
    conf: S3Conf,
    /// What is signed as the host, and the address it is asked at.
    host: String,
    base: String,
    bucket: String,
    /// The signing key of a day.
    day: Mutex<Option<(String, [u8; 32])>>,
    meters: Arc<Meters>,
}

/// An object of a listing.
pub struct Object {
    pub key: String,
    pub size: u64,
    /// When it came to the store, Unix seconds.
    pub modified: u64,
}

/// A range of an object, on its way.
pub struct Piece {
    pub body: ureq::BodyReader<'static>,
    /// The whole object's size.
    pub total: u64,
    pub etag: String,
}

impl S3 {
    pub fn new(conf: S3Conf, bucket: String) -> Self {
        let meters = stats::remote(&conf.name);
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            // of a body as a whole: one that stalls ends, its reader goes on from there
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .max_idle_connections_per_host(16)
            .build()
            .into();
        let (scheme, host) = conf.endpoint.split_once("://").unwrap_or(("https", ""));
        // a port that goes without saying is not in the Host header either
        let host = host
            .strip_suffix(if scheme == "https" { ":443" } else { ":80" })
            .unwrap_or(host);
        let host = if conf.path_style {
            host.to_owned()
        } else {
            format!("{bucket}.{host}")
        };
        Self {
            base: format!("{scheme}://{host}"),
            host,
            agent,
            conf,
            bucket,
            day: Mutex::new(None),
            meters,
        }
    }

    pub fn meter(&self, purpose: Purpose, op: Op) -> &Meter {
        self.meters.of(purpose, op)
    }

    /// What is right under `prefix` (it ends with `/`, or is empty): the objects, then the
    /// folders (their whole prefixes, with the `/`).
    pub fn list(&self, prefix: &str, purpose: Purpose) -> Result<(Vec<Object>, Vec<String>)> {
        let meter = self.meter(purpose, Op::List);
        let (mut objects, mut folders) = (Vec::new(), Vec::new());
        let mut next: Option<String> = None;
        for _ in 0..PAGES {
            // the names in the query in their order: it is signed so
            let mut query = String::new();
            if let Some(t) = &next {
                let _ = write!(query, "continuation-token={}&", encode(t, false));
            }
            let _ = write!(
                query,
                "delimiter=%2F&encoding-type=url&list-type=2&prefix={}",
                encode(prefix, false)
            );
            let mut res = self.ask("", &query, &[], meter)?;
            if res.status() != StatusCode::OK {
                bail!("S3: список папки: {}", why(&mut res));
            }
            let started = Instant::now();
            let xml = res
                .body_mut()
                .with_config()
                .limit(PAGE_MAX)
                .read_to_vec()
                .context("S3: список папки")?;
            meter.read(xml.len(), started.elapsed());
            next = page(&xml, &mut objects, &mut folders)?;
            if next.is_none() {
                return Ok((objects, folders));
            }
        }
        bail!("S3: в папке больше {} имён", PAGES * 1000)
    }

    /// The object's bytes from `from` on, `len` of them at most; of the version `etag`
    /// only, if it is given (`InvalidData`: there is another one now).
    pub fn get(
        &self,
        key: &str,
        from: u64,
        len: u64,
        etag: Option<&str>,
        purpose: Purpose,
    ) -> io::Result<Piece> {
        let meter = self.meter(purpose, Op::Get);
        let range = format!("bytes={from}-{}", from.saturating_add(len.max(1)) - 1);
        let mut more = vec![("range", range.as_str())];
        if let Some(t) = etag {
            more.push(("if-match", t));
        }
        let mut res = self.ask(key, "", &more, meter).map_err(io::Error::other)?;
        let head = |k: &str| res.headers().get(k).and_then(|v| v.to_str().ok());
        // `bytes 0-31/4096`; of an empty object — `bytes */0`
        let said = head("content-range")
            .and_then(|v| v.strip_prefix("bytes "))
            .and_then(|v| v.split_once('/'));
        let total = said.and_then(|(_, t)| t.parse().ok());
        let start = said
            .and_then(|(r, _)| r.split_once('-'))
            .and_then(|(a, _)| a.parse::<u64>().ok());
        let etag = head("etag").unwrap_or_default().to_owned();
        let kind = match res.status() {
            StatusCode::PARTIAL_CONTENT => match (total, start) {
                (Some(total), Some(start)) if start == from => {
                    let body = res.into_body().into_with_config().limit(u64::MAX).reader();
                    return Ok(Piece { body, total, etag });
                }
                _ => return Err(io::Error::other("S3: ответ не с того места")),
            },
            StatusCode::RANGE_NOT_SATISFIABLE => {
                // past its end: nothing there, but how long it is, is known
                return Ok(Piece {
                    body: ureq::Body::builder().data("").into_reader(),
                    total: total.unwrap_or(0),
                    etag,
                });
            }
            StatusCode::NOT_FOUND => io::ErrorKind::NotFound,
            StatusCode::FORBIDDEN => io::ErrorKind::PermissionDenied,
            StatusCode::PRECONDITION_FAILED => io::ErrorKind::InvalidData,
            _ => io::ErrorKind::Other,
        };
        Err(io::Error::new(kind, format!("S3: {}", why(&mut res))))
    }

    /// A signed GET of the bucket (`key` empty) or of an object, tried again when the server
    /// is not there or not well.
    fn ask(
        &self,
        key: &str,
        query: &str,
        more: &[(&str, &str)],
        meter: &Meter,
    ) -> Result<Response<ureq::Body>> {
        let mut path = String::new();
        if self.conf.path_style {
            let _ = write!(path, "/{}", encode(&self.bucket, true));
        }
        if !key.is_empty() || path.is_empty() {
            let _ = write!(path, "/{}", encode(key, true));
        }
        let url = match query {
            "" => format!("{}{path}", self.base),
            q => format!("{}{path}?{q}", self.base),
        };
        let mut wait = WAIT;
        for left in (0..TRIES).rev() {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let (time, auth) = self.sign(&path, query, now);
            let mut req = self
                .agent
                .get(&url)
                .header("x-amz-date", &time)
                .header("x-amz-content-sha256", EMPTY)
                .header("authorization", &auth)
                // the bytes as they are: their count is what was asked for
                .header("accept-encoding", "identity");
            for (k, v) in more {
                req = req.header(*k, *v);
            }
            // to the answer's head: its first byte
            let started = Instant::now();
            let answer = req.call();
            meter.asked(
                started.elapsed(),
                match &answer {
                    Ok(r) if ill(r.status()) => End::Failed,
                    Ok(r) if r.status().is_success() => End::Ok,
                    Ok(_) => End::Refused,
                    Err(_) => End::Failed,
                },
            );
            match answer {
                Ok(r) if left > 0 && ill(r.status()) => {
                    qlog::debug!("S3: ответ {}, ещё раз", r.status());
                }
                Ok(r) => return Ok(r),
                Err(e) if left > 0 => qlog::debug!("S3: {e}, ещё раз"),
                Err(e) => bail!("S3 не отвечает: {e}"),
            }
            meter.again();
            std::thread::sleep(wait);
            wait *= 4;
        }
        bail!("S3 не отвечает")
    }

    /// The `x-amz-date` and `Authorization` of a GET at `now`.
    fn sign(&self, path: &str, query: &str, now: u64) -> (String, String) {
        let time = stamp(now);
        let day = &time[..8];
        let signed = "host;x-amz-content-sha256;x-amz-date";
        let request = format!(
            "GET\n{path}\n{query}\nhost:{}\nx-amz-content-sha256:{EMPTY}\nx-amz-date:{time}\n\n{signed}\n{EMPTY}",
            self.host
        );
        let scope = format!("{day}/{}/s3/aws4_request", self.conf.region);
        let text = format!(
            "AWS4-HMAC-SHA256\n{time}\n{scope}\n{}",
            hex(&Sha256::digest(request.as_bytes()))
        );
        let key = {
            let mut g = self.day.lock().unwrap_or_else(|e| e.into_inner());
            match g.as_ref().filter(|(d, _)| d == day) {
                Some((_, k)) => *k,
                None => {
                    let first = format!("AWS4{}", self.conf.secret);
                    let k = [day, &self.conf.region, "s3", "aws4_request"]
                        .iter()
                        .fold(None, |k: Option<[u8; 32]>, part| {
                            let by = k.as_ref().map_or(first.as_bytes(), |k| k);
                            Some(hmac(by, part.as_bytes()))
                        })
                        .unwrap_or_default();
                    *g = Some((day.to_owned(), k));
                    k
                }
            }
        };
        let sum = hex(&hmac(&key, text.as_bytes()));
        let auth = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={sum}",
            self.conf.key
        );
        (time, auth)
    }
}

/// The server is not well, or asked too much: worth another try.
fn ill(status: StatusCode) -> bool {
    status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS
}

/// SHA-256 of no body.
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn hmac(key: &[u8], text: &[u8]) -> [u8; 32] {
    // a key of any length is right for it
    let Ok(mut m) = Hmac::<Sha256>::new_from_slice(key) else {
        unreachable!()
    };
    m.update(text);
    m.finalize().into_bytes().into()
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::with_capacity(64), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

/// `20261223T084200Z`.
fn stamp(now: u64) -> String {
    let (days, secs) = (now / 86_400, now % 86_400);
    // the days since 0000-03-01 (Howard Hinnant's civil_from_days)
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// `2026-12-23T08:42:00.000Z` as Unix seconds.
fn unstamp(s: &str) -> Option<u64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<u64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, min, sec) = (n(11..13)?, n(14..16)?, n(17..19)?);
    let y = if m <= 2 { y.checked_sub(1)? } else { y };
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d.checked_sub(1)?;
    let days = y / 400 * 146_097 + (y % 400) * 365 + y % 400 / 4 - y % 400 / 100 + doy;
    Some(days.checked_sub(719_468)? * 86_400 + h * 3600 + min * 60 + sec)
}

/// Percent-encoding as the signature wants it: all but letters, digits and `-._~`; the `/`
/// of a path stays.
fn encode(s: &str, path: bool) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b.into());
            }
            b'/' if path => out.push('/'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// A name of the listing (`encoding-type=url`: `+` is a space).
fn decode(s: &str) -> Result<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut it = s.bytes();
    while let Some(b) = it.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let two = [it.next().unwrap_or(0), it.next().unwrap_or(0)];
                std::str::from_utf8(&two)
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                    .context("S3: имя в списке не разобрано")?
            }
            b => b,
        });
    }
    String::from_utf8(out).context("S3: имя в списке не UTF-8")
}

/// Why not: the status and the code of the answer, no more of it.
fn why(res: &mut Response<ureq::Body>) -> String {
    let status = res.status();
    let body = res
        .body_mut()
        .with_config()
        .limit(16 << 10)
        .read_to_string()
        .unwrap_or_default();
    let code = body
        .split_once("<Code>")
        .and_then(|(_, r)| r.split_once("</Code>"))
        .map(|(c, _)| c)
        .filter(|c| c.len() <= 64 && c.bytes().all(|b| b.is_ascii_alphanumeric()));
    code.map_or_else(|| status.to_string(), |c| format!("{status} {c}"))
}

/// A page of a listing into the two lists; the token of the next one.
fn page(
    xml: &[u8],
    objects: &mut Vec<Object>,
    folders: &mut Vec<String>,
) -> Result<Option<String>> {
    let mut r = quick_xml::Reader::from_reader(xml);
    let (mut path, mut text) = (Vec::<String>::new(), String::new());
    let (mut key, mut size, mut modified) = (None, None, None);
    let (mut next, mut more, mut seen) = (None, false, false);
    loop {
        match r.read_event().context("S3: список не XML")? {
            Event::Eof => break,
            Event::Start(e) => {
                path.push(e.local_name().as_ref().to_owned());
                text.clear();
            }
            Event::Text(t) => text.push_str(&t),
            Event::GeneralRef(e) => {
                if let Some(c) = e.resolve_char_ref().ok().flatten() {
                    text.push(c);
                } else {
                    text.push_str(
                        quick_xml::escape::resolve_predefined_entity(&e)
                            .context("S3: список: неизвестная сущность")?,
                    );
                }
            }
            Event::End(_) => {
                let at: Vec<&str> = path.iter().skip(1).map(String::as_str).collect();
                match at[..] {
                    ["Contents", "Key"] => key = Some(decode(&text)?),
                    ["Contents", "Size"] => size = text.parse().ok(),
                    ["Contents", "LastModified"] => modified = unstamp(&text),
                    ["Contents"] => objects.push(Object {
                        key: key.take().context("S3: объект без имени")?,
                        size: size.take().context("S3: объект без размера")?,
                        modified: modified.take().unwrap_or(0),
                    }),
                    ["CommonPrefixes", "Prefix"] => folders.push(decode(&text)?),
                    ["NextContinuationToken"] => next = Some(text.clone()),
                    ["IsTruncated"] => more = text == "true",
                    [] => seen = true,
                    _ => {}
                }
                path.pop();
                text.clear();
            }
            _ => {}
        }
    }
    if !seen {
        bail!("S3: список обрезан");
    }
    match (more, next) {
        (false, _) => Ok(None),
        (true, Some(t)) => Ok(Some(t)),
        // half a folder is not a folder: the scan must not take it for one
        (true, None) => bail!("S3: список без продолжения"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(stamp(1_440_938_160), "20150830T123600Z");
        assert_eq!(stamp(1_709_164_800), "20240229T000000Z");
        assert_eq!(unstamp("2024-02-29T00:00:00.000Z"), Some(1_709_164_800));
        assert_eq!(unstamp("2015-08-30T12:36:00Z"), Some(1_440_938_160));
        assert_eq!(unstamp("yesterday"), None);
    }

    /// The example of Amazon's documentation: «GET Bucket (List Objects)».
    #[test]
    fn a_known_signature() {
        let s3 = S3::new(
            S3Conf {
                name: "test".into(),
                endpoint: "https://s3.amazonaws.com".into(),
                region: "us-east-1".into(),
                key: "AKIAIOSFODNN7EXAMPLE".into(),
                secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
                path_style: false,
            },
            "examplebucket".into(),
        );
        let (time, auth) = s3.sign("/", "max-keys=2&prefix=J", 1_369_353_600);
        assert_eq!(time, "20130524T000000Z");
        assert!(
            auth.ends_with(
                "Signature=34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"
            ),
            "{auth}"
        );
    }

    #[test]
    fn a_listing() {
        let xml = br#"<?xml version="1.0"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>b</Name><Prefix>a%2F</Prefix><IsTruncated>true</IsTruncated><NextContinuationToken>t/1=&amp;</NextContinuationToken>
        <Contents><Key>a/%D0%AF+%26%2B.flac</Key><LastModified>2024-02-29T00:00:00.000Z</LastModified><Size>5</Size></Contents>
        <CommonPrefixes><Prefix>a/b%23/</Prefix></CommonPrefixes></ListBucketResult>"#;
        let (mut o, mut f) = (vec![], vec![]);
        let next = page(xml, &mut o, &mut f).unwrap();
        assert_eq!(next.as_deref(), Some("t/1=&"));
        assert_eq!((o[0].key.as_str(), o[0].size), ("a/Я &+.flac", 5));
        assert_eq!(o[0].modified, 1_709_164_800);
        assert_eq!(f, ["a/b#/"]);
        // cut, or truncated with nothing to go on by: an error, not a shorter folder
        assert!(page(&xml[..xml.len() - 30], &mut vec![], &mut vec![]).is_err());
        let half = b"<L><IsTruncated>true</IsTruncated></L>";
        assert!(page(half, &mut vec![], &mut vec![]).is_err());
    }
}
