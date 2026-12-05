//! The site as an application: the pages sitegen renders are kept in memory and served
//! from there; the library is rescanned in the background and the new pages swapped in
//! whole. Caddy stays in front (audio, fonts, the player's engine, playlists from the
//! build folder) and hands the page requests here.
//!
//! The first step towards the dynamic site: the pages are still the same for everyone,
//! but they come from a running program that can later know who is asking.

#![forbid(unsafe_code)]

pub mod auth;
pub mod db;
pub mod routes;
pub mod ui;

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// One page, ready to send.
pub struct Page {
    html: Arc<[u8]>,
    gz: Option<Arc<[u8]>>,
    /// Hash of the contents: the entity tag (`"<hash>"`, the gzip copy `"<hash>-gz"`).
    hash: String,
}

/// All pages of one build: path under the web root (`podcast/zebra/index.html`) → page.
#[derive(Default)]
pub struct Pages {
    map: HashMap<String, Page>,
    /// The site's font stylesheet (`fonts/fonts.<hash>.css`), for the application's own
    /// pages.
    pub fonts_css: Option<String>,
}

impl Pages {
    /// From a built site: its HTML pages and their gzip copies.
    pub fn new(site: &sitegen::site::Site) -> Self {
        let gz: HashMap<&str, &Vec<u8>> = site
            .www
            .iter()
            .filter_map(|(p, b)| p.strip_suffix(".gz").map(|p| (p, b)))
            .collect();
        let map = site
            .pages
            .iter()
            .map(|(path, text)| {
                let page = Page {
                    html: Arc::from(text.as_bytes()),
                    gz: gz.get(path.as_str()).map(|b| Arc::from(b.as_slice())),
                    hash: format!("{:016x}", fnv1a(text.as_bytes())),
                };
                (path.clone(), page)
            })
            .collect();
        let fonts_css = site
            .www
            .iter()
            .map(|(p, _)| p)
            .find(|p| p.starts_with("fonts/") && p.ends_with(".css"))
            .cloned();
        Self { map, fonts_css }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// What the server shares: the pages of the latest build (none before the first one).
#[derive(Default)]
pub struct State {
    pages: RwLock<Option<Arc<Pages>>>,
}

impl State {
    /// Swaps in the pages of a new build; requests already answering keep the old ones.
    pub fn set(&self, pages: Pages) {
        // a poisoned lock only means a panic elsewhere while holding it: the value is
        // a whole Arc either way
        *self.pages.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(pages));
    }

    pub fn get(&self) -> Option<Arc<Pages>> {
        self.pages.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Answers a page request.
pub fn respond(state: &State, method: &Method, uri: &Uri, headers: &HeaderMap) -> Response {
    if method != Method::GET && method != Method::HEAD {
        let mut r = plain(StatusCode::METHOD_NOT_ALLOWED, "405 Method Not Allowed");
        r.headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return r;
    }
    let Some(pages) = state.get() else {
        return plain(StatusCode::SERVICE_UNAVAILABLE, "503 Service Unavailable");
    };
    let path = uri.path();
    let Some(rel) = path.strip_prefix('/') else {
        return not_found();
    };
    let key = if rel.is_empty() || rel.ends_with('/') {
        format!("{rel}index.html")
    } else {
        // a folder without its slash: where the page is (relative links need the slash)
        if pages.map.contains_key(&format!("{rel}/index.html")) {
            let to = match uri.query() {
                Some(q) => format!("{path}/?{q}"),
                None => format!("{path}/"),
            };
            return redirect(&to);
        }
        return not_found();
    };
    let Some(page) = pages.map.get(&key) else {
        return not_found();
    };
    let gzip = page.gz.is_some() && accepts_gzip(headers);
    let etag = if gzip {
        format!("\"{}-gz\"", page.hash)
    } else {
        format!("\"{}\"", page.hash)
    };
    let mut r = if matches(headers, &etag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let bytes = if gzip {
            page.gz.clone().unwrap_or_else(|| page.html.clone())
        } else {
            page.html.clone()
        };
        let len = bytes.len();
        let body = if method == Method::HEAD {
            Body::empty()
        } else {
            Body::from(bytes.to_vec())
        };
        let mut r = Response::new(body);
        r.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        r.headers_mut()
            .insert(header::CONTENT_LENGTH, HeaderValue::from(len));
        if gzip {
            r.headers_mut()
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        }
        r
    };
    let h = r.headers_mut();
    // rebuilt with the catalog: checked on every visit (a 304 when unchanged)
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    r
}

/// Whether the client takes gzip (`Accept-Encoding`, not refused with `q=0`).
fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|item| {
            let mut parts = item.split(';').map(str::trim);
            let coding = parts.next().unwrap_or("");
            let refused = parts.any(|p| {
                p.strip_prefix("q=")
                    .and_then(|q| q.parse::<f32>().ok())
                    .is_some_and(|q| q <= 0.0)
            });
            coding.eq_ignore_ascii_case("gzip") && !refused
        })
}

/// Whether `If-None-Match` names this entity tag (weakly: `W/` ignored, as RFC 9110 asks
/// for this header) or is `*`.
fn matches(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .any(|t| t == "*" || t.trim_start_matches("W/") == etag)
}

fn plain(status: StatusCode, text: &'static str) -> Response {
    let mut r = (status, text).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn not_found() -> Response {
    plain(StatusCode::NOT_FOUND, "404 Not Found")
}

fn redirect(to: &str) -> Response {
    let mut r = StatusCode::PERMANENT_REDIRECT.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        r.headers_mut().insert(header::LOCATION, v);
    }
    r
}

/// FNV-1a, 64 bits: a hash that stays the same across builds and restarts (so an entity
/// tag from yesterday still matches today's identical page).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        let mut map = HashMap::new();
        for (path, text) in [
            ("index.html", "root"),
            ("podcast/zebra/index.html", "zebra"),
        ] {
            map.insert(
                path.to_owned(),
                Page {
                    html: Arc::from(text.as_bytes()),
                    gz: (path == "index.html").then(|| Arc::from(&b"GZ"[..])),
                    hash: format!("{:016x}", fnv1a(text.as_bytes())),
                },
            );
        }
        let s = State::default();
        s.set(Pages {
            map,
            fonts_css: None,
        });
        s
    }

    fn get(s: &State, path: &str, headers: &[(&str, &str)]) -> Response {
        let mut h = HeaderMap::new();
        for (k, v) in headers {
            h.append(
                header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        respond(s, &Method::GET, &path.parse().unwrap(), &h)
    }

    fn header(r: &Response, name: header::HeaderName) -> &str {
        r.headers().get(name).map_or("", |v| v.to_str().unwrap())
    }

    #[test]
    fn pages_and_folders() {
        let s = state();
        let r = get(&s, "/", &[]);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(header(&r, header::CACHE_CONTROL), "no-cache");
        assert_eq!(header(&r, header::CONTENT_TYPE), "text/html; charset=utf-8");
        assert_eq!(get(&s, "/podcast/zebra/", &[]).status(), StatusCode::OK);
        let r = get(&s, "/podcast/zebra?x=1", &[]);
        assert_eq!(r.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(header(&r, header::LOCATION), "/podcast/zebra/?x=1");
        for missing in [
            "/podcast/",
            "/podcast/zebra/index.html",
            "/../index.html",
            "/podcast/../index.html",
            "/nope",
        ] {
            let r = get(&s, missing, &[]);
            assert_eq!(r.status(), StatusCode::NOT_FOUND, "{missing}");
            assert_eq!(header(&r, header::CACHE_CONTROL), "no-store");
        }
        let post = respond(&s, &Method::POST, &"/".parse().unwrap(), &HeaderMap::new());
        assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
        let empty = State::default();
        assert_eq!(
            get(&empty, "/", &[]).status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn gzip_and_entity_tags() {
        let s = state();
        let plain = get(&s, "/", &[]);
        let tag = header(&plain, header::ETAG).to_owned();
        assert!(header(&plain, header::CONTENT_ENCODING).is_empty());
        let gz = get(&s, "/", &[("accept-encoding", "br, gzip;q=0.8")]);
        assert_eq!(header(&gz, header::CONTENT_ENCODING), "gzip");
        let gz_tag = header(&gz, header::ETAG).to_owned();
        assert_ne!(tag, gz_tag, "another body, another tag");
        assert!(
            header(
                &get(&s, "/", &[("accept-encoding", "gzip;q=0")]),
                header::CONTENT_ENCODING
            )
            .is_empty()
        );
        // no copy: plain even when gzip is welcome
        let z = get(&s, "/podcast/zebra/", &[("accept-encoding", "gzip")]);
        assert!(header(&z, header::CONTENT_ENCODING).is_empty());

        let r = get(&s, "/", &[("if-none-match", &tag)]);
        assert_eq!(r.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(header(&r, header::ETAG), tag);
        let weak = format!("\"x\", W/{gz_tag}");
        let r = get(
            &s,
            "/",
            &[("if-none-match", &weak), ("accept-encoding", "gzip")],
        );
        assert_eq!(r.status(), StatusCode::NOT_MODIFIED);
        // the plain tag does not stand for the gzip body
        let r = get(
            &s,
            "/",
            &[("if-none-match", &tag), ("accept-encoding", "gzip")],
        );
        assert_eq!(r.status(), StatusCode::OK);
    }
}
