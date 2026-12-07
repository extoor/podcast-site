//! Every page and playlist (`PAGES=app`): one tree on disk for all sections, open, closed
//! and hidden (the build folder's `www/` and `playlists/`); opening, closing or hiding a
//! section moves no file. Caddy asks here for each one; a visitor who may see its section
//! gets `X-Accel-Redirect` to the file and Caddy sends it (ETag, gzip copies, its cache
//! header from `X-Page-Cache`); anyone else the same 404 as for a page that is not there,
//! so a closed section is not shown to exist.
//!
//! The same for the added libraries' files (`/lib/<id>/…`, every request of the player's,
//! Range included): a file the visitor may have (in a section they see) — `X-Accel-Redirect`
//! to it under the libraries' folder; not signed in (a session ended) — 401, so the player
//! asks to sign in again; signed in without access, or no such file — 404.

use crate::auth::Client;
use crate::db::Event;
use crate::routes::{App, error_page};
use crate::sections::can_see;
use crate::usage::{Exceeded, requested};
use axum::extract::State as Shared;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use podscan::catalog::{Access, SectionDef};
use std::sync::Arc;

/// What Caddy sends when the application says so (an internal path in the build folder).
pub const ACCEL: &str = "x-accel-redirect";

/// The `Cache-Control` Caddy gives a page or playlist sent on `X-Accel-Redirect`.
pub const PAGE_CACHE: &str = "x-page-cache";

/// The signed-in visitor: their id and whether they are an administrator (`None`: not
/// signed in, or blocked — a blocked user's sessions do not count).
pub fn viewer(app: &App, headers: &HeaderMap) -> Option<(i64, bool)> {
    let auth = app.auth.as_ref()?;
    let (s, _) = auth.session(headers)?;
    Some((s.user.id, auth.is_admin(&s.user.email)))
}

/// Anything else asked of the application: a page or a playlist (or an added library's
/// file), or 404.
pub async fn handout(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return error_page(StatusCode::NOT_FOUND);
    }
    if uri.path().starts_with("/lib/") {
        let mut headers = headers;
        // none from outside: only this mark says HEAD
        headers.remove(HEAD_MARK);
        if method == Method::HEAD {
            headers.insert(HEAD_MARK, HeaderValue::from_static("1"));
        }
        return library_file(&app, uri.path(), &headers);
    }
    match page_file(&app, uri.path(), &headers) {
        Page::Send { to, open } => {
            let mut r = StatusCode::OK.into_response();
            let h = r.headers_mut();
            match HeaderValue::from_str(&to) {
                Ok(v) => h.insert(ACCEL, v),
                Err(_) => return error_page(StatusCode::NOT_FOUND),
            };
            // whose it is depends on the cookie: never in a shared cache
            h.insert(
                PAGE_CACHE,
                HeaderValue::from_static(if open {
                    "no-cache"
                } else {
                    "private, no-cache"
                }),
            );
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Page::Folder(to) => match HeaderValue::from_str(&to) {
            Ok(v) => {
                let mut r = StatusCode::PERMANENT_REDIRECT.into_response();
                r.headers_mut().insert(header::LOCATION, v);
                r
            }
            Err(_) => error_page(StatusCode::NOT_FOUND),
        },
        Page::None => error_page(StatusCode::NOT_FOUND),
    }
}

/// An added library's file: `X-Accel-Redirect` (`/<id>/<path>` under the libraries'
/// folder) and its type, or the error page of why not.
fn library_file(app: &App, path: &str, headers: &HeaderMap) -> Response {
    let Some(rel) = decode(path.trim_start_matches('/')).filter(|p| plain_file(p)) else {
        return error_page(StatusCode::NOT_FOUND);
    };
    let viewer = viewer(app, headers);
    let (sections, size) = app
        .pages
        .get()
        .and_then(|p| p.files.get(&rel).cloned())
        .unwrap_or_default();
    let defs = app
        .auth
        .as_ref()
        .and_then(|a| a.db.sections().ok())
        .unwrap_or_default();
    let mine = defs
        .iter()
        .filter(|d| sections.contains(&d.id))
        .any(|d| can_see(d, viewer));
    if !mine {
        // not signed in: whatever the path, the same answer (a closed file is not told
        // from a missing one); signed in: not theirs or not there
        let status = if viewer.is_none() {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::NOT_FOUND
        };
        return error_page(status);
    }
    let Some(inside) = rel.strip_prefix("lib/") else {
        return error_page(StatusCode::NOT_FOUND);
    };
    // how much: limited (not the administrators) and logged
    if let (Some((user, admin)), Some(auth)) = (viewer, app.auth.as_ref()) {
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
        let bytes = if method_head(headers) {
            0
        } else {
            requested(range, size)
        };
        let client = Client::of(headers);
        let now = crate::auth::now();
        if !admin
            && let Err((what, log)) =
                app.usage
                    .take(app.limits.of(&auth.db, user), user, &rel, bytes, now)
        {
            if log {
                let detail = match what {
                    Exceeded::Files => "файлов в час",
                    Exceeded::Bytes => "байт в сутки",
                };
                let u = auth
                    .db
                    .users()
                    .ok()
                    .and_then(|u| u.into_iter().find(|u| u.id == user));
                auth.log(Event::Limit, u.as_ref(), detail, &client);
            }
            return error_page(StatusCode::TOO_MANY_REQUESTS);
        }
        if let Err(e) = auth
            .db
            .file_used(user, now, &rel, &client.ip, &client.agent, bytes)
        {
            eprintln!("журнал файлов: {e:#}");
        }
    }
    let mut r = StatusCode::OK.into_response();
    let h = r.headers_mut();
    let to = format!("/{}", podscan::text::encode_path(inside));
    let Ok(to) = HeaderValue::from_str(&to) else {
        return error_page(StatusCode::NOT_FOUND);
    };
    h.insert(ACCEL, to);
    h.insert(
        "x-content-type",
        HeaderValue::from_static(content_type(&rel)),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// A HEAD request (Caddy passes the method on): nothing fetched. The method is not among
/// the headers; `handout` keeps GET and HEAD only and marks HEAD for this.
fn method_head(headers: &HeaderMap) -> bool {
    headers.contains_key(HEAD_MARK)
}

/// Set by `handout` on a HEAD request's headers.
const HEAD_MARK: &str = "x-siteapp-head";

/// The type a library's file is sent with: none sniffed from its contents (a "file" that
/// is HTML would become a page of this site).
fn content_type(path: &str) -> &'static str {
    let ext = path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}

/// A path's percent-encoding undone (UTF-8 only; a broken escape: none).
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A library file's path as the catalog has it: no empty, `.`-led or `..` segment, no
/// control characters or backslashes.
fn plain_file(p: &str) -> bool {
    p.split('/').all(|s| !s.is_empty() && !s.starts_with('.'))
        && !p.chars().any(|c| c.is_control() || c == '\\')
}

/// What a page or playlist request gets.
enum Page {
    /// The file (`/www/…`, `/playlists/…` in the build folder; Caddy finds out whether it
    /// is there); `open`: everyone's (else whose it is depends on the cookie).
    Send {
        to: String,
        open: bool,
    },
    /// A folder named without its `/`: there (any such path, so nothing is told).
    Folder(String),
    None,
}

/// What `path` gets: its file if the visitor may see its section (the root's, and
/// anything outside a section, everyone may), else nothing.
fn page_file(app: &App, path: &str, headers: &HeaderMap) -> Page {
    let Some((kind, rel)) = file_of(path) else {
        return Page::None;
    };
    // a folder without its slash (no dot in the last part): the same path with it
    if kind == "www"
        && !path.ends_with('/')
        && !rel.rsplit('/').next().unwrap_or_default().contains('.')
    {
        return Page::Folder(format!("{path}/"));
    }
    let defs = crate::routes::section_defs(app);
    let open = match section_of(&defs, kind, &rel) {
        None => true,
        Some(d) if d.access == Access::All && d.visible => true,
        Some(d) if can_see(d, viewer(app, headers)) => false,
        Some(_) => return Page::None,
    };
    Page::Send {
        to: format!("/{kind}/{rel}"),
        open,
    }
}

/// The part of the build folder (`www`, `playlists`) and the file in it a request path
/// names: a page's folder means its `index.html`. Only plain paths: segments of letters,
/// digits and `._-`, none starting with a dot; anything encoded, `..`, `//`: none.
fn file_of(path: &str) -> Option<(&'static str, String)> {
    let path = path.strip_prefix('/')?;
    let (kind, rest) = match path.strip_prefix("playlists/") {
        Some(rest) => ("playlists", rest.to_owned()),
        None if path.is_empty() || path.ends_with('/') => ("www", format!("{path}index.html")),
        None => ("www", path.to_owned()),
    };
    let plain = rest.split('/').all(|s| {
        !s.is_empty()
            && !s.starts_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    });
    plain.then_some((kind, rest))
}

/// The section a file is in: its path in front (after the language's directory, for a
/// page), the longest; never the root (it is everyone's).
fn section_of<'a>(defs: &'a [SectionDef], kind: &str, rel: &str) -> Option<&'a SectionDef> {
    let rest = if kind == "www" {
        sitegen::html::LANGS
            .iter()
            .skip(1)
            .find_map(|l| {
                let dir = format!("{}/", l.prefix.trim_start_matches('/'));
                rel.strip_prefix(dir.as_str())
            })
            .unwrap_or(rel)
    } else {
        rel
    };
    defs.iter()
        .filter(|d| !d.path.is_empty() && rest.starts_with(d.path.as_str()))
        .max_by_key(|d| d.path.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_only() {
        assert_eq!(
            file_of("/hi/dir/x/"),
            Some(("www", "hi/dir/x/index.html".into()))
        );
        assert_eq!(
            file_of("/ru/hi/index.html.gz"),
            Some(("www", "ru/hi/index.html.gz".into()))
        );
        assert_eq!(
            file_of("/playlists/hi/all.m3u8"),
            Some(("playlists", "hi/all.m3u8".into()))
        );
        for bad in [
            "/hi/../x/",
            "/hi//x/",
            "/hi/%2e%2e/",
            "/hi/.git/",
            "/playlists/",
            "/playlists/hi/../../www/x",
            "hi/",
            "/hi/x y/",
            "/hi/x\\y/",
        ] {
            assert_eq!(file_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn library_paths() {
        assert_eq!(
            decode("lib/hi/A%20B/%D0%AF.flac").as_deref(),
            Some("lib/hi/A B/Я.flac")
        );
        assert_eq!(decode("lib/%2"), None);
        assert_eq!(decode("lib/%zz"), None);
        assert_eq!(decode("lib/%FF"), None, "not UTF-8");
        for bad in [
            "lib/hi/../x.flac",
            "lib//x.flac",
            "lib/hi/.x.flac",
            "lib/hi/a\\b.flac",
            "lib/hi/a\nb.flac",
        ] {
            assert!(!plain_file(bad), "{bad:?}");
        }
        assert!(plain_file("lib/hi/A B/01 - x (live).flac"));
        assert_eq!(content_type("lib/x/a.FLAC"), "audio/flac");
        assert_eq!(content_type("lib/x/a.dsf"), "application/octet-stream");
    }

    #[test]
    fn the_section_of_a_file() {
        let mut defs = podscan::catalog::presets();
        defs[1].access = Access::Users;
        let id = |kind, rel| section_of(&defs, kind, rel).map(|d| d.id.as_str());
        assert_eq!(id("www", "trackers/dir/x/index.html"), Some("trackers"));
        assert_eq!(id("www", "ua/trackers/index.html"), Some("trackers"));
        assert_eq!(id("playlists", "trackers/all.m3u8"), Some("trackers"));
        assert_eq!(id("www", "dir/x/index.html"), None, "the root's");
        assert_eq!(id("www", "trackersx/index.html"), None);
    }
}
