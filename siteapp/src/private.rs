//! Every page and playlist (`PAGES=app`): one tree on disk for all sections, open, closed
//! and hidden (the build folder's `www/` and `playlists/`); opening, closing or hiding a
//! section moves no file. The web server (Caddy or nginx) asks here for each one; a visitor
//! who may see its section gets `X-Accel-Redirect` to the file and the web server sends it
//! (ETag, gzip copies, its cache header from `X-Page-Cache`); anyone else the same 404 as for
//! a page that is not there, so a closed section is not shown to exist.
//!
//! The same for the added libraries' files (`/lib/<id>/…`, every request of the player's,
//! Range included): a file the visitor may have (in a section they see) — `X-Accel-Redirect`
//! to it under the libraries' folder; not signed in (a session ended) — 401, so the player
//! asks to sign in again; signed in without access, or no such file — 404. A signed link
//! (`links`: `/sig/…`, for quasar-sink) the same, as its session's user; a link not right
//! or past its time — 403, so the player asks for a new one. Audius's tracks
//! (`/lib/audius/<id>.mp3`, see `audius`) the same, then a redirect to Audius's storage
//! (or streamed on from Audius); a search's page of them is drawn here (`search`).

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

/// What the web server sends when the application says so: an internal path, never a
/// public one (nginx looks its locations up again for it), under one of these prefixes:
/// `/_site/` — the build folder (`/_site/www/…`, `/_site/playlists/…`), `/_lib/` — the
/// added libraries' folder (`/_lib/<id>/…`), `/_error/<code>` — the site's error page
/// (`routes::error_page`). No section's path starts with `_`.
pub const ACCEL: &str = "x-accel-redirect";

/// The `Cache-Control` the web server gives a page or playlist sent on `X-Accel-Redirect`.
/// Such an answer has no `Cache-Control` of its own: nginx would keep it, and send it
/// twice with its error page if the file is not there.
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
    // an Audius track's picture: to whoever sees a section with Audius's tracks (not a
    // file: no limits, no log)
    if let Some(au) = app.audius.clone()
        && let Some(id) = uri
            .path()
            .strip_prefix("/lib/audius/")
            .and_then(|f| f.strip_suffix(".jpg"))
    {
        let defs = crate::routes::section_defs(&app);
        let ids = audius_sections(&defs);
        let viewer = viewer(&app, &headers);
        if !defs
            .iter()
            .filter(|d| ids.contains(&d.id))
            .any(|d| can_see(d, viewer))
        {
            return error_page(if viewer.is_none() {
                StatusCode::UNAUTHORIZED
            } else {
                StatusCode::NOT_FOUND
            });
        }
        return au.cover(id.to_owned()).await;
    }
    let signed = uri.path().starts_with(crate::links::PREFIX);
    if signed || uri.path().starts_with("/lib/") {
        let mut headers = headers;
        // none from outside: only this mark says HEAD
        headers.remove(HEAD_MARK);
        if method == Method::HEAD {
            headers.insert(HEAD_MARK, HeaderValue::from_static("1"));
        }
        let checked = if signed {
            signed_check(&app, uri.path(), &headers)
        } else {
            library_check(&app, uri.path(), &headers)
        };
        let rel = match checked {
            Ok(rel) => rel,
            Err(r) => return r,
        };
        // Audius's tracks: streamed on from there (see `audius`)
        if let Some(au) = app.audius.clone()
            && let Some(id) = rel
                .strip_prefix("lib/audius/")
                .and_then(|f| f.strip_suffix(".mp3"))
        {
            let range = headers
                .get(header::RANGE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            return au.send(id.to_owned(), range, method == Method::HEAD).await;
        }
        return library_file(&rel);
    }
    if let Some(r) = search(&app, uri.path(), &headers).await {
        return r;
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

/// Whether the visitor may have an added library's file (its path as the catalog has it),
/// counted and logged if so; else the error page of why not.
fn library_check(app: &App, path: &str, headers: &HeaderMap) -> Result<String, Response> {
    let Some(rel) = decode(path.trim_start_matches('/')).filter(|p| plain_file(p)) else {
        return Err(error_page(StatusCode::NOT_FOUND));
    };
    let viewer = viewer(app, headers);
    library_allow(app, rel, viewer, headers)
}

/// A signed link (`links`): its file, as its session's user may have it (counted and
/// logged as theirs, with the address of whoever downloads); a link not right, past its
/// time or of a session that ended — 403.
fn signed_check(app: &App, path: &str, headers: &HeaderMap) -> Result<String, Response> {
    let refused = || error_page(StatusCode::FORBIDDEN);
    let (row, until, sig, file) = crate::links::parse(path).ok_or_else(refused)?;
    let rel = decode(file)
        .filter(|p| plain_file(p))
        .ok_or_else(|| error_page(StatusCode::NOT_FOUND))?;
    let auth = app.auth.as_ref().ok_or_else(refused)?;
    let (key, session) = auth
        .db
        .session_by_row(row, crate::auth::now())
        .ok()
        .flatten()
        .ok_or_else(refused)?;
    if !crate::links::valid(row, &key, &rel, until, sig) {
        return Err(refused());
    }
    let viewer = Some((session.user.id, auth.is_admin(&session.user.email)));
    library_allow(app, rel, viewer, headers)
}

/// `POST /auth/link` (`{"path": "/lib/…"}`, from a page of the site, signed in): a signed
/// link to a file the visitor may have — `{"url": "/sig/…", "until": <Unix seconds>}`; not
/// signed in — 401 (the player hands the file's own address), not theirs — 404.
pub async fn mint(Shared(app): Shared<Arc<App>>, headers: HeaderMap, body: String) -> Response {
    let Some(auth) = app.auth.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !auth.same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some((session, key)) = auth.session(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    #[derive(serde::Deserialize)]
    struct Ask {
        path: String,
    }
    let rel = serde_json::from_str::<Ask>(&body)
        .ok()
        .filter(|a| a.path.len() <= 2048)
        .and_then(|a| decode(a.path.trim_start_matches('/')))
        .filter(|p| p.starts_with("lib/") && plain_file(p));
    let viewer = Some((session.user.id, auth.is_admin(&session.user.email)));
    let Some(rel) = rel.filter(|r| may_have(&app, r, viewer).is_ok()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let until = crate::auth::now() + crate::links::LIFE;
    let url = crate::links::make(session.row, &key, &rel, until);
    let mut r = serde_json::json!({ "url": url, "until": until })
        .to_string()
        .into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Whether `viewer` may have the file `rel` (in a section they see); its size if so,
/// else the status of why not (401 not signed in, 404 not theirs or not there).
fn may_have(app: &App, rel: &str, viewer: Option<(i64, bool)>) -> Result<u64, StatusCode> {
    let (mut sections, size) = app
        .pages
        .get()
        .and_then(|p| p.files.get(rel).cloned())
        .unwrap_or_default();
    let defs = app
        .auth
        .as_ref()
        .and_then(|a| a.db.sections().ok())
        .unwrap_or_default();
    // an Audius track not in the catalog (a search found it): Audius's sections'
    if sections.is_empty() && app.audius.is_some() && rel.starts_with("lib/audius/") {
        sections = audius_sections(&defs);
    }
    let mine = defs
        .iter()
        .filter(|d| sections.contains(&d.id))
        .any(|d| can_see(d, viewer));
    if !mine {
        // not signed in: whatever the path, the same answer (a closed file is not told
        // from a missing one); signed in: not theirs or not there
        return Err(if viewer.is_none() {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::NOT_FOUND
        });
    }
    if !rel.starts_with("lib/") {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(size)
}

/// `may_have`, then counted (not the administrators: their files are logged only) and
/// logged; the file's path, or the error page of why not.
fn library_allow(
    app: &App,
    rel: String,
    viewer: Option<(i64, bool)>,
    headers: &HeaderMap,
) -> Result<String, Response> {
    let size = may_have(app, &rel, viewer).map_err(error_page)?;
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
            return Err(error_page(StatusCode::TOO_MANY_REQUESTS));
        }
        if let Err(e) = auth
            .db
            .file_used(user, now, &rel, &client.ip, &client.agent, bytes)
        {
            qlog::error!("журнал файлов: {e:#}");
        }
    }
    Ok(rel)
}

/// The sections with Audius's tracks in them.
fn audius_sections(defs: &[SectionDef]) -> Vec<String> {
    defs.iter()
        .filter(|d| d.libraries.iter().any(|l| l == crate::audius::LIBRARY))
        .map(|d| d.id.clone())
        .collect()
}

/// A search's page (`/<section>search/<words>/`, the language's folder in front if
/// nginx put it there): drawn for a visitor who may see the section, with what Audius
/// finds; `None`: not a search's path (or not this visitor's: the 404 of any page).
async fn search(app: &Arc<App>, path: &str, headers: &HeaderMap) -> Option<Response> {
    let au = app.audius.clone()?;
    let rest = path.strip_prefix('/')?.strip_suffix('/')?;
    let (at, words) = rest.rsplit_once("/search/")?;
    let at = format!("{at}/search/");
    let renderer = app.pages.get()?.renderer?;
    let (section, _) = renderer.search_section(&at)?;
    let defs = crate::routes::section_defs(app);
    let def = defs.iter().find(|d| d.id == section.id)?;
    if !can_see(def, viewer(app, headers)) {
        return Some(error_page(StatusCode::NOT_FOUND));
    }
    // the words as the page's script made them: no slash, dot or `% # ? ;` in them
    let term = decode(words)
        .map(|w| w.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|w| {
            !w.is_empty()
                && w.chars().count() <= crate::audius::SEARCH_MAX
                && !w.chars().any(|c| {
                    c.is_control() || matches!(c, '/' | '\\' | '.' | '%' | '#' | '?' | ';')
                })
        });
    let Some(term) = term else {
        return Some(error_page(StatusCode::NOT_FOUND));
    };
    let asked = term.clone();
    let found = match tokio::task::spawn_blocking(move || au.search(&asked)).await {
        Ok(Ok(found)) => found,
        Ok(Err(e)) => {
            qlog::error!("Audius: поиск: {e:#}");
            return Some(error_page(StatusCode::BAD_GATEWAY));
        }
        Err(_) => return Some(error_page(StatusCode::BAD_GATEWAY)),
    };
    let page = renderer.search_page(&at, &term, &found)?;
    let mut r = axum::response::Html(page).into_response();
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    Some(r)
}

/// An added library's file the visitor may have: `X-Accel-Redirect` (`/_lib/<id>/<path>`:
/// under the libraries' folder) and its type (`Content-Type`, nginx keeps it;
/// `X-Content-Type` for Caddy). The web server marks it `private, no-cache` (whose it is
/// depends on the cookie).
fn library_file(rel: &str) -> Response {
    let Some(inside) = rel.strip_prefix("lib/") else {
        return error_page(StatusCode::NOT_FOUND);
    };
    let mut r = StatusCode::OK.into_response();
    let h = r.headers_mut();
    let to = format!("/_lib/{}", podscan::text::encode_path(inside));
    let Ok(to) = HeaderValue::from_str(&to) else {
        return error_page(StatusCode::NOT_FOUND);
    };
    h.insert(ACCEL, to);
    let kind = HeaderValue::from_static(content_type(rel));
    h.insert("x-content-type", kind.clone());
    h.insert(header::CONTENT_TYPE, kind);
    r
}

/// A HEAD request (nginx passes the method on): nothing fetched. The method is not among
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
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" | "m4b" | "mp4" => "audio/mp4",
        "aac" => "audio/aac",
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
    /// The file (`/_site/www/…`, `/_site/playlists/…`: in the build folder; the web
    /// server finds out whether it is there); `open`: everyone's (else whose it is
    /// depends on the cookie).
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
        to: format!("/_site/{kind}/{rel}"),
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

    /// The internal paths the web server gets: never a public one (nginx looks its
    /// locations up again), each under its own prefix; errors as `/_error/<code>`.
    #[test]
    fn internal_paths() {
        let r = library_file("lib/hi/A B/Я.flac");
        let h = r.headers();
        assert_eq!(h[ACCEL], "/_lib/hi/A%20B/%D0%AF.flac");
        assert_eq!(h[header::CONTENT_TYPE], "audio/flac");
        assert_eq!(h["x-content-type"], "audio/flac");
        assert!(h.get(header::CACHE_CONTROL).is_none(), "the web server's");
        let r = error_page(StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(r.headers()[ACCEL], "/_error/429");
        assert_eq!(r.headers()["x-error-page"], "1");
        assert!(r.headers().get(header::CACHE_CONTROL).is_none());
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
        assert_eq!(content_type("lib/x/a.Opus"), "audio/ogg");
        assert_eq!(content_type("lib/x/a.mid"), "application/octet-stream");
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
