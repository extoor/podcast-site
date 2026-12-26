//! Live radio as one more library of the site, `live`: the DAB+ stations radiod receives
//! (`radiod serve`, `--live http://<host>:<port>`). At every scan its `/stations` becomes a
//! folder of the catalog (the ensemble), each DAB+ station an episode `lib/live/<SId>.loas`
//! with no length. The player asks this site for a station: the request is checked as any
//! added library's file is (`private::handout`: the section, the limits, the log), then
//! radiod's stream is passed on as it comes (radiod is inside the cluster, reachable only
//! from here; nothing kept).
//!
//! radiod is spoken to in plain HTTP/1.0 over a socket of its own: inside the cluster, one
//! address, a JSON list and a stream — a client library would bring nothing but weight.

use anyhow::{Context, Result, bail};
use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use podscan::catalog::{Episode, Folder, StreamInfo};
use serde::Deserialize;
use std::io::{Read, Write};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The library's id: its stations are `lib/live/<SId>.loas` on the site.
pub const LIBRARY: &str = "live";

/// The section made for it on the first scan: its banner and its name in the switcher.
pub const BANNER: [&str; 2] = ["QUASAR", "LIVE"];

/// How long radiod may take to connect and to answer.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The most of `/stations` read, and of a stream's head.
const LIST_MAX: u64 = 1 << 20;
const HEAD_MAX: usize = 8 << 10;
/// Bytes read from radiod and handed on at a time (a superframe of 64 kbit/s is ~1 KB).
const PIECE: usize = 16 << 10;

pub struct Live {
    /// radiod's `host:port`.
    addr: String,
}

#[derive(Deserialize)]
struct Stations {
    channel: String,
    #[serde(default)]
    ensemble: Ensemble,
    stations: Vec<Station>,
}

#[derive(Deserialize, Default)]
struct Ensemble {
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize)]
struct Station {
    id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    dab_plus: bool,
    #[serde(default)]
    kbps: Option<u32>,
    #[serde(default)]
    format: Option<Format>,
}

#[derive(Deserialize)]
struct Format {
    rate: u32,
    sbr: bool,
    ps: bool,
    stereo: bool,
}

/// A station's id as radiod gives it: 4 or 8 hexadecimal digits.
pub fn valid_id(id: &str) -> bool {
    matches!(id.len(), 4 | 8) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A picture's name as radiod gives it, 16 hexadecimal digits and `.jpg` or `.png`: its
/// type and the bytes such a file begins with.
fn picture_kind(name: &str) -> Option<(&'static str, &'static [u8])> {
    let (hash, kind) = name.split_once('.')?;
    let ok = hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit());
    match kind {
        "jpg" if ok => Some(("image/jpeg", b"\xff\xd8\xff")),
        "png" if ok => Some(("image/png", b"\x89PNG\r\n\x1a\n")),
        _ => None,
    }
}

impl Live {
    /// `url`: `http://<host>:<port>` (or just `<host>:<port>`), no path.
    pub fn new(url: &str) -> Result<Self> {
        let addr = url.strip_prefix("http://").unwrap_or(url);
        let addr = addr.strip_suffix('/').unwrap_or(addr);
        let (host, port) = addr
            .rsplit_once(':')
            .with_context(|| format!("radiod {url:?}: нужен http://<хост>:<порт>"))?;
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
            || port.parse::<u16>().map_or(true, |p| p == 0)
        {
            bail!("radiod {url:?}: нужен http://<хост>:<порт>");
        }
        Ok(Self {
            addr: addr.to_owned(),
        })
    }

    /// The ensemble's stations as a folder of the catalog (`base_url`: the site's, for the
    /// playlist's links). No DAB+ station (radiod has not read the ensemble yet): none.
    pub fn folders(&self, base_url: &str) -> Result<Vec<Folder>> {
        let body = self.get("/stations")?;
        let list: Stations = serde_json::from_slice(&body).context("radiod: /stations")?;
        Ok(folder(&list, base_url).into_iter().collect())
    }

    /// A GET of radiod's `path`: its body (status 200, at most [`LIST_MAX`]).
    fn get(&self, path: &str) -> Result<Vec<u8>> {
        let (status, body) = self.ask(path)?;
        if status != 200 {
            bail!("radiod {path}: ответ {status}");
        }
        Ok(body)
    }

    /// A GET of radiod's `path`: its status and body (at most [`LIST_MAX`]).
    fn ask(&self, path: &str) -> Result<(u16, Vec<u8>)> {
        use std::net::{TcpStream, ToSocketAddrs};
        let to = (self.addr.to_socket_addrs())
            .with_context(|| format!("radiod {}", self.addr))?
            .next()
            .with_context(|| format!("radiod {}: адрес не найден", self.addr))?;
        let mut s = TcpStream::connect_timeout(&to, TIMEOUT)
            .with_context(|| format!("radiod {}", self.addr))?;
        s.set_read_timeout(Some(TIMEOUT))?;
        s.set_write_timeout(Some(TIMEOUT))?;
        write!(s, "GET {path} HTTP/1.0\r\nHost: radiod\r\n\r\n")?;
        let mut all = Vec::new();
        s.take(LIST_MAX + HEAD_MAX as u64).read_to_end(&mut all)?;
        let (status, at) = head(&all).with_context(|| format!("radiod {path}: не HTTP"))?;
        Ok((status, all.split_off(at)))
    }

    /// Station `id` live (`lib/live/<id>.loas`), radiod's stream passed on as it comes;
    /// `head`: no bytes.
    pub async fn stream(&self, id: String, head_only: bool) -> Response {
        if !valid_id(&id) {
            return crate::routes::error_page(StatusCode::NOT_FOUND);
        }
        let opened = tokio::time::timeout(TIMEOUT, self.open(&id)).await;
        let (sock, rest) = match opened {
            Ok(Ok(Open::Stream(sock, rest))) => (sock, rest),
            Ok(Ok(Open::Status(404))) => return crate::routes::error_page(StatusCode::NOT_FOUND),
            // full, or the receiver not ready: the player tries again
            Ok(Ok(Open::Status(503))) => {
                return crate::routes::error_page(StatusCode::SERVICE_UNAVAILABLE);
            }
            Ok(Ok(Open::Status(s))) => {
                qlog::error!("radiod: станция {id}: ответ {s}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
            Ok(Err(e)) => {
                qlog::error!("radiod: станция {id}: {e:#}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
            Err(_) => {
                qlog::error!(
                    "radiod: станция {id}: нет ответа за {} с",
                    TIMEOUT.as_secs()
                );
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
        };
        let body = if head_only {
            Body::empty()
        } else {
            let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(8);
            tokio::spawn(pass_on(sock, rest, tx));
            Body::from_stream(crate::audius::Pieces(rx))
        };
        let mut r = (StatusCode::OK, body).into_response();
        let h = r.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/aac"));
        // live: never cached, never kept by nginx until a buffer fills
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        h.insert("x-accel-buffering", HeaderValue::from_static("no"));
        r
    }

    /// How station `id` comes in now (`lib/live/<id>.json`): radiod's `<id>.json` — the
    /// bars of the player's signal indicator, sync, SNR, the errors of the last seconds —
    /// and what it says (its text, its picture's address beside this one), read again here (only a JSON object passes) and never cached.
    pub async fn reception(self: std::sync::Arc<Self>, id: String) -> Response {
        if !valid_id(&id) {
            return crate::routes::error_page(StatusCode::NOT_FOUND);
        }
        let asked = tokio::task::spawn_blocking(move || self.ask(&format!("/stations/{id}.json")));
        let body = match asked.await {
            Ok(Ok((200, b))) => b,
            Ok(Ok((404, _))) => return crate::routes::error_page(StatusCode::NOT_FOUND),
            Ok(Ok((status, _))) => {
                qlog::warn!("radiod: приём: ответ {status}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
            Ok(Err(e)) => {
                qlog::warn!("radiod: приём: {e:#}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
            Err(e) => {
                qlog::error!("radiod: приём: {e}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
        };
        let Some(v) = serde_json::from_slice::<serde_json::Value>(&body)
            .ok()
            .filter(serde_json::Value::is_object)
        else {
            qlog::warn!("radiod: приём: ответ не JSON-объект");
            return crate::routes::error_page(StatusCode::BAD_GATEWAY);
        };
        let mut r = (StatusCode::OK, v.to_string()).into_response();
        let h = r.headers_mut();
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        r
    }

    /// The picture station `id` shows now, by the name `<id>.json` gave it: radiod's,
    /// passed only as what it is — a JPEG or PNG of its extension. Its name is of its
    /// bytes: kept by the browser for good.
    pub async fn picture(self: std::sync::Arc<Self>, id: String, name: String) -> Response {
        let Some((mime, magic)) = valid_id(&id).then(|| picture_kind(&name)).flatten() else {
            return crate::routes::error_page(StatusCode::NOT_FOUND);
        };
        let asked =
            tokio::task::spawn_blocking(move || self.ask(&format!("/stations/{id}/{name}")));
        let body = match asked.await {
            Ok(Ok((200, b))) if b.starts_with(magic) => b,
            Ok(Ok((404, _))) => return crate::routes::error_page(StatusCode::NOT_FOUND),
            Ok(Ok((status, _))) => {
                qlog::warn!("radiod: картинка: ответ {status}, не картинка");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
            Ok(Err(e)) => {
                qlog::warn!("radiod: картинка: {e:#}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
            Err(e) => {
                qlog::error!("radiod: картинка: {e}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
        };
        let mut r = (StatusCode::OK, body).into_response();
        let h = r.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=86400, immutable"),
        );
        r
    }

    async fn open(&self, id: &str) -> Result<Open> {
        let mut sock = tokio::net::TcpStream::connect(&self.addr)
            .await
            .with_context(|| format!("radiod {}", self.addr))?;
        sock.set_nodelay(true)?;
        sock.write_all(
            format!("GET /stations/{id}.loas HTTP/1.0\r\nHost: radiod\r\n\r\n").as_bytes(),
        )
        .await?;
        let mut got = Vec::with_capacity(1024);
        let mut buf = [0u8; 1024];
        loop {
            let n = sock.read(&mut buf).await?;
            if n == 0 {
                bail!("закрыл соединение до ответа");
            }
            got.extend_from_slice(&buf[..n]);
            if let Some((status, at)) = head(&got) {
                return Ok(if status == 200 {
                    Open::Stream(sock, got.split_off(at))
                } else {
                    Open::Status(status)
                });
            }
            if got.len() > HEAD_MAX {
                bail!("слишком длинный заголовок ответа");
            }
        }
    }
}

enum Open {
    Stream(tokio::net::TcpStream, Vec<u8>),
    Status(u16),
}

/// The status of an HTTP response and where its body starts, once its head is complete.
fn head(b: &[u8]) -> Option<(u16, usize)> {
    let end = b.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let line = std::str::from_utf8(&b[..b[..end].iter().position(|&c| c == b'\r')?]).ok()?;
    let mut parts = line.split(' ');
    if !parts.next()?.starts_with("HTTP/1.") {
        return None;
    }
    Some((parts.next()?.parse().ok()?, end))
}

/// radiod's bytes to the visitor, until either goes away.
async fn pass_on(
    mut sock: tokio::net::TcpStream,
    first: Vec<u8>,
    tx: tokio::sync::mpsc::Sender<std::io::Result<bytes::Bytes>>,
) {
    if !first.is_empty() && tx.send(Ok(first.into())).await.is_err() {
        return;
    }
    let mut buf = vec![0u8; PIECE];
    loop {
        tokio::select! {
            // the visitor went away: radiod's socket closes, it lets the station go
            _ = tx.closed() => return,
            got = sock.read(&mut buf) => match got {
                Ok(0) => return,
                Ok(n) => {
                    if tx.send(Ok(bytes::Bytes::copy_from_slice(&buf[..n]))).await.is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            },
        }
    }
}

/// The ensemble as a folder: its DAB+ stations in the order of their ids.
fn folder(list: &Stations, base_url: &str) -> Option<Folder> {
    let ensemble = list
        .ensemble
        .label
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .unwrap_or("DAB+");
    let episodes: Vec<Episode> = list
        .stations
        .iter()
        .filter(|s| s.dab_plus && valid_id(&s.id))
        .map(|s| {
            let path = format!("{}/{LIBRARY}/{}.loas", podscan::catalog::ADDED, s.id);
            let format = s.format.as_ref();
            Episode {
                title: s
                    .label
                    .as_deref()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .unwrap_or(&s.id)
                    .to_owned(),
                artist: Some(ensemble.to_owned()),
                album: None,
                podcast: None,
                duration_secs: None,
                date: None,
                audio: None,
                module: None,
                lossless: None,
                // the audio's format is known once radiod has decoded the station (not at
                // its scan): until then the list says "DAB+", the channel and the rate
                stream: Some(match format {
                    Some(f) => StreamInfo {
                        format: if f.ps {
                            "HE-AAC v2"
                        } else if f.sbr {
                            "HE-AAC"
                        } else {
                            "AAC"
                        }
                        .to_owned(),
                        sample_rate_hz: f.rate,
                        channels: if f.stereo { 2 } else { 1 },
                        bitrate_kbps: s.kbps.unwrap_or(0),
                        detail: Some(format!("DAB+ {}", list.channel)),
                    },
                    None => StreamInfo {
                        format: "DAB+".to_owned(),
                        sample_rate_hz: 0,
                        channels: 0,
                        bitrate_kbps: s.kbps.unwrap_or(0),
                        detail: Some(match s.kbps {
                            Some(k) => format!("{}  {k} kbit/s", list.channel),
                            None => list.channel.clone(),
                        }),
                    },
                }),
                size: 0,
                url: format!("{base_url}/{path}"),
                path,
                tagged: true,
                cover: None,
                added: None,
                id: None,
                print: None,
            }
        })
        .collect();
    if episodes.is_empty() {
        return None;
    }
    let slug = format!("live-{}", list.channel.to_ascii_lowercase());
    Some(Folder {
        playlist: format!("playlists/dir/{slug}.m3u8"),
        slug,
        title: ensemble.to_owned(),
        dir: ensemble.to_owned(),
        total_duration_secs: 0,
        episodes,
        group: None,
        id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_ids() {
        assert_eq!(Live::new("http://radiod:8090").unwrap().addr, "radiod:8090");
        assert_eq!(
            Live::new("radiod.ns.svc:8090/").unwrap().addr,
            "radiod.ns.svc:8090"
        );
        for bad in [
            "http://radiod",
            "https://x:1",
            "a b:1",
            "x:0",
            "x:70000",
            "x@y:1",
            ":1",
        ] {
            assert!(Live::new(bad).is_err(), "{bad}");
        }
        assert!(valid_id("6007") && valid_id("E0D26007"));
        assert!(!valid_id("600") && !valid_id("../x") && !valid_id("60G7"));
    }

    #[test]
    fn pictures_by_their_names() {
        assert_eq!(picture_kind("0123456789abcdef.png").unwrap().0, "image/png");
        assert_eq!(
            picture_kind("0123456789abcdef.jpg").unwrap().0,
            "image/jpeg"
        );
        for no in [
            "0123456789abcdef.svg",
            "0123.png",
            "0123456789abcde/.png",
            "x",
            "",
        ] {
            assert!(picture_kind(no).is_none(), "{no}");
        }
    }

    #[test]
    fn heads() {
        assert_eq!(head(b"HTTP/1.1 200 OK\r\nA: b\r\n\r\nxy"), Some((200, 25)));
        assert_eq!(
            head(b"HTTP/1.0 503 Service Unavailable\r\n\r\n"),
            Some((503, 36))
        );
        assert_eq!(head(b"HTTP/1.1 200 OK\r\nA: b\r\n"), None);
        assert_eq!(head(b"SSH-2.0\r\n\r\n"), None);
    }

    #[test]
    fn the_ensemble_as_a_folder() {
        let list: Stations = serde_json::from_str(
            r#"{"channel":"11D","ensemble":{"id":"6200","label":"Mux "},"stations":[
            {"id":"6007","label":"Radio A ","dab_plus":true,"kbps":64,
             "format":{"rate":48000,"sbr":true,"ps":false,"stereo":true,"text":"x"},"listeners":0},
            {"id":"6008","label":null,"dab_plus":true,"kbps":null,"format":null,"listeners":0},
            {"id":"6009","label":"Old","dab_plus":false,"kbps":128,"format":null,"listeners":0}],
            "receiver":{}}"#,
        )
        .unwrap();
        let f = folder(&list, "https://example.org").unwrap();
        assert_eq!((f.slug.as_str(), f.title.as_str()), ("live-11d", "Mux"));
        assert_eq!(f.episodes.len(), 2);
        let e = &f.episodes[0];
        assert_eq!(e.path, "lib/live/6007.loas");
        assert_eq!(e.url, "https://example.org/lib/live/6007.loas");
        assert_eq!(
            (e.title.as_str(), e.artist.as_deref()),
            ("Radio A", Some("Mux"))
        );
        let s = e.stream.as_ref().unwrap();
        assert_eq!(
            (
                s.format.as_str(),
                s.sample_rate_hz,
                s.channels,
                s.bitrate_kbps
            ),
            ("HE-AAC", 48000, 2, 64)
        );
        assert_eq!(f.episodes[1].title, "6008");
        let s = f.episodes[1].stream.as_ref().unwrap();
        assert_eq!(
            (s.format.as_str(), s.detail.as_deref()),
            ("DAB+", Some("11D"))
        );
        assert_eq!(podscan::catalog::library_of(&e.path), LIBRARY);
        assert_eq!(podscan::catalog::kind_of(&e.path), Some("aac"));
        let none: Stations =
            serde_json::from_str(r#"{"channel":"11D","stations":[],"receiver":{}}"#).unwrap();
        assert!(folder(&none, "").is_none());
    }
}
