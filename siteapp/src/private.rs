//! Every page and playlist (`PAGES=app`): one tree on disk for all sections, open, closed
//! and hidden (the build folder's `www/` and `playlists/`); opening, closing or hiding a
//! section moves no file. The web server (Caddy or nginx) asks here for each one; a visitor
//! who may see its section gets `X-Accel-Redirect` to the file and the web server sends it
//! (ETag, gzip copies, its cache header from `X-Page-Cache`); anyone else the same 404 as for
//! a page that is not there, so a closed section is not shown to exist.
//!
//! The same for the libraries' files: the added ones (`/lib/<id>/…`) and the built-in ones
//! (`/media/…`, `/modules/…`, `/ay/…`), every request of the player's, Range included. A
//! file of a section everyone sees — `X-Accel-Redirect` to it, not counted, not logged; one
//! the visitor may have (in a section they see) — the same,
//! counted and logged; not signed in (a session ended) — 401, so the player asks to sign in
//! again; signed in without access, or no such file — 404 (a file in no section at all is
//! not sent either: the libraries hold more than the site shows). A signed link
//! (`links`: `/sig/…`, for quasar-sink) the same, as its session's user; a link not right
//! or past its time — 403, so the player asks for a new one. Audius's tracks
//! (`/lib/audius/<id>.mp3`, see `audius`) the same, then a redirect to Audius's storage
//! (or streamed on from Audius); a search's page of them is drawn here (`search`).

use crate::auth::Client;
use crate::db::Event;
use crate::device::Viewer;
use crate::routes::{App, error_page};
use crate::sections::can_see;
use crate::usage::{Exceeded, requested};
use axum::body::Body;
use axum::extract::State as Shared;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use podscan::catalog::{Access, SectionDef};
use std::sync::Arc;

/// What the web server sends when the application says so: an internal path, never a
/// public one (nginx looks its locations up again for it), under one of these prefixes:
/// `/_site/` — the build folder (`/_site/www/…`, `/_site/playlists/…`), `/_lib/` — the
/// added libraries' folder (`/_lib/<id>/…`), `/_media/`, `/_modules/`, `/_ay/` — the
/// built-in libraries, `/_error/<code>` — the site's error page
/// (`routes::error_page`). No section's path starts with `_`.
pub const ACCEL: &str = "x-accel-redirect";

/// The `Cache-Control` the web server gives a page or playlist sent on `X-Accel-Redirect`.
/// Such an answer has no `Cache-Control` of its own: nginx would keep it, and send it
/// twice with its error page if the file is not there.
pub const PAGE_CACHE: &str = "x-page-cache";

/// The signed-in visitor: their id and whether they are an administrator (`None`: not
/// signed in, or blocked — a blocked user's sessions do not count); 503 while the database
/// that would say is away.
pub async fn viewer(app: &App, headers: &HeaderMap) -> Result<Option<Viewer>, StatusCode> {
    let Some(auth) = app.auth.as_ref() else {
        return Ok(None);
    };
    let session = auth.session(headers).await.map_err(away)?;
    Ok(session.map(|(s, _)| (s.user.id, auth.is_admin(&s.user.email))))
}

/// The database did not answer: 503, so nobody is taken for signed out or not allowed.
pub(crate) fn away(e: anyhow::Error) -> StatusCode {
    qlog::debug!("база: {e:#}");
    StatusCode::SERVICE_UNAVAILABLE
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
        return match audius_seen(&app, &headers).await {
            Ok(()) => au.cover(id.to_owned()).await,
            Err(code) => error_page(code),
        };
    }
    // how a radio station comes in and what it says (the player's signal indicator, asked
    // every few seconds while it plays), `<SId>.json`, and the picture it shows now,
    // `<SId>/<name>`: to whoever may have the station's stream (not a file: no limits,
    // no log)
    if let Some(live) = app.live.clone()
        && let Some((id, picture)) = uri
            .path()
            .strip_prefix("/lib/live/")
            .and_then(|f| match f.strip_suffix(".json") {
                Some(id) => Some((id, None)),
                None => f.split_once('/').map(|(id, name)| (id, Some(name))),
            })
            .filter(|(id, _)| crate::live::valid_id(id))
    {
        if let Err(code) = visitor_may(&app, &format!("lib/live/{id}.loas"), &headers).await {
            return error_page(code);
        }
        return match picture {
            Some(name) => live.picture(id.to_owned(), name.to_owned()).await,
            None => live.reception(id.to_owned()).await,
        };
    }
    let signed = uri.path().starts_with(crate::links::PREFIX);
    if signed || library_root(uri.path().trim_start_matches('/')).is_some() {
        let mut headers = headers;
        // none from outside: only this mark says HEAD
        headers.remove(HEAD_MARK);
        if method == Method::HEAD {
            headers.insert(HEAD_MARK, HeaderValue::from_static("1"));
        }
        let checked = if signed {
            signed_check(&app, uri.path(), &headers).await
        } else {
            library_check(&app, uri.path(), &headers).await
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
        // the radio's stations: radiod's stream passed on (see `live`)
        if let Some(live) = app.live.clone()
            && let Some(id) = rel
                .strip_prefix("lib/live/")
                .and_then(|f| f.strip_suffix(".loas"))
        {
            return live.stream(id.to_owned(), method == Method::HEAD).await;
        }
        return send_library(&app, &rel, &headers).await;
    }
    if let Some(r) = search(&app, uri.path(), &headers).await {
        return r;
    }
    if is_front(uri.path())
        && let Some(to) = instead_of_root(&app, &headers).await
    {
        return crate::routes::see_other(&to, &[]);
    }
    let page = page_file(&app, uri.path(), &headers).await;
    match page.unwrap_or_else(Page::Not) {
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
        Page::Not(code) => error_page(code),
    }
}

/// Whether the visitor may have a library's file (its path as the catalog has it), counted
/// and logged if it is not everyone's; else the error page of why not.
async fn library_check(app: &App, path: &str, headers: &HeaderMap) -> Result<String, Response> {
    let Some(rel) = decode(path.trim_start_matches('/')).filter(|p| plain_file(p)) else {
        return Err(error_page(StatusCode::NOT_FOUND));
    };
    // everyone's: nobody is asked who they are, so it is there without the database too
    if may_have(app, &rel, None).is_ok() {
        return Ok(rel);
    }
    let viewer = viewer(app, headers).await.map_err(error_page)?;
    library_allow(app, rel, viewer, headers).await
}

/// Whether the visitor may have a file, as [`may_have`] says; who they are is asked only if
/// it is not everyone's.
async fn visitor_may(app: &App, rel: &str, headers: &HeaderMap) -> Result<(), StatusCode> {
    match may_have(app, rel, None) {
        Err(StatusCode::UNAUTHORIZED) => {
            let viewer = viewer(app, headers).await?;
            may_have(app, rel, viewer).map(|_| ())
        }
        r => r.map(|_| ()),
    }
}

/// Whether the visitor sees a section with Audius's tracks; else why not, as [`may_have`].
async fn audius_seen(app: &App, headers: &HeaderMap) -> Result<(), StatusCode> {
    let defs = crate::routes::section_defs(app)?;
    let ids = audius_sections(&defs);
    let seen = |v| defs.iter().any(|d| ids.contains(&d.id) && can_see(d, v));
    if seen(None) {
        return Ok(());
    }
    match viewer(app, headers).await? {
        None => Err(StatusCode::UNAUTHORIZED),
        v if seen(v) => Ok(()),
        _ => Err(StatusCode::NOT_FOUND),
    }
}

/// A signed link (`links`): its file, as its session's user may have it (counted and
/// logged as theirs, with the address of whoever downloads); a link not right, past its
/// time or of a session that ended — 403.
async fn signed_check(app: &App, path: &str, headers: &HeaderMap) -> Result<String, Response> {
    use crate::links::Owner;
    let refused = || error_page(StatusCode::FORBIDDEN);
    let (owner, until, sig, file) = crate::links::parse(path).ok_or_else(refused)?;
    let rel = decode(file)
        .filter(|p| plain_file(p))
        .ok_or_else(|| error_page(StatusCode::NOT_FOUND))?;
    let auth = app.auth.as_ref().ok_or_else(refused)?;
    let now = crate::auth::now();
    let found =
        match owner {
            Owner::Session(row) => (auth.db.session_by_row(row, now).await)
                .map(|found| found.map(|(k, s)| (k, s.user))),
            Owner::Device(id) => (auth.db.device_for_link(id, now).await)
                .map(|found| found.map(|(k, d)| (k, d.user))),
        };
    let (key, user) = match found {
        Ok(found) => found.ok_or_else(refused)?,
        // the link cannot be checked now; everyone's file needs none
        Err(_) if may_have(app, &rel, None).is_ok() => return Ok(rel),
        Err(e) => return Err(error_page(away(e))),
    };
    if !crate::links::valid(owner, &key, &rel, until, sig) {
        return Err(refused());
    }
    let viewer = Some((user.id, auth.is_admin(&user.email)));
    library_allow(app, rel, viewer, headers).await
}

/// `POST /auth/link` (`{"path": "/lib/…"}`, or a built-in library's file, from a page of
/// the site, signed in): a signed link to a file the visitor may have — `{"url": "/sig/…", "until": <Unix seconds>}`; not
/// signed in — 401 (the player hands the file's own address), not theirs — 404.
pub async fn mint(Shared(app): Shared<Arc<App>>, headers: HeaderMap, body: String) -> Response {
    let Some(auth) = app.auth.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !auth.same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (session, key) = match auth.session(&headers).await {
        Ok(Some(s)) => s,
        Ok(None) => return StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => return away(e).into_response(),
    };
    #[derive(serde::Deserialize)]
    struct Ask {
        path: String,
    }
    let rel = serde_json::from_str::<Ask>(&body)
        .ok()
        .filter(|a| a.path.len() <= 2048)
        .and_then(|a| decode(a.path.trim_start_matches('/')))
        .filter(|p| library_root(p).is_some() && plain_file(p));
    let viewer = Some((session.user.id, auth.is_admin(&session.user.email)));
    let Some(rel) = rel.filter(|r| may_have(&app, r, viewer).is_ok()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let until = crate::auth::now() + crate::links::LIFE;
    let url = crate::links::make(crate::links::Owner::Session(session.row), &key, &rel, until);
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

/// Whether `viewer` may have the file `rel` (in a section they see); its size and whether
/// everyone may (a section open to all has it) if so, else the status of why not (401 not
/// signed in, 404 not theirs or not there, 503 the sections are not known yet).
pub(crate) fn may_have(
    app: &App,
    rel: &str,
    viewer: Option<Viewer>,
) -> Result<(u64, bool), StatusCode> {
    library_root(rel).ok_or(StatusCode::NOT_FOUND)?;
    let pages = app.pages.get();
    let (sections, size) = pages
        .as_ref()
        .and_then(|p| p.files.get(rel))
        .map(|(s, n)| (s.as_slice(), *n))
        .unwrap_or_default();
    let defs = crate::routes::section_defs(app)?;
    let has = |d: &&SectionDef| sections.iter().any(|s| **s == *d.id);
    // an Audius track not in the catalog (a search found it): Audius's sections'
    let found = if sections.is_empty() && app.audius.is_some() && rel.starts_with("lib/audius/") {
        audius_sections(&defs)
    } else {
        Vec::new()
    };
    let theirs: Vec<&SectionDef> = defs
        .iter()
        .filter(|d| has(d) || found.contains(&d.id))
        .collect();
    let open = theirs.iter().any(|d| can_see(d, None));
    let mine = open || theirs.iter().any(|d| can_see(d, viewer));
    if !mine {
        // not signed in: whatever the path, the same answer (a closed file is not told
        // from a missing one); signed in: not theirs or not there
        return Err(if viewer.is_none() {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::NOT_FOUND
        });
    }
    Ok((size, open))
}

/// The library a file's path (as the catalog has it, no leading `/`) is in: the added
/// ones (`lib/`) or a built-in one; none — not a library's file.
pub(crate) fn library_root(rel: &str) -> Option<&'static str> {
    ["lib/", "media/", "modules/", "ay/"]
        .into_iter()
        .find(|r| rel.starts_with(r))
}

/// `may_have`, then counted (not the administrators: their files are logged only) and
/// logged, unless everyone may have it; the file's path, or the error page of why not.
async fn library_allow(
    app: &App,
    rel: String,
    viewer: Option<Viewer>,
    headers: &HeaderMap,
) -> Result<String, Response> {
    let (size, open) = may_have(app, &rel, viewer).map_err(error_page)?;
    // how much: limited (not the administrators) and logged; everyone's file — neither
    if !open && let (Some((user, admin)), Some(auth)) = (viewer, app.auth.as_ref()) {
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
        let bytes = if method_head(headers) {
            0
        } else {
            requested(range, size)
        };
        let client = Client::of(headers);
        let now = crate::auth::now();
        // the limits not known: no file, rather than any number of them
        let over = if admin {
            None
        } else {
            let limits = (app.limits.of(&auth.db, user).await).map_err(|e| error_page(away(e)))?;
            app.usage.take(limits, user, &rel, bytes, now).err()
        };
        if let Some((what, log)) = over {
            if log {
                let detail = match what {
                    Exceeded::Files => "файлов в час",
                    Exceeded::Bytes => "байт в сутки",
                };
                let u = auth.db.user(user).await.ok().flatten();
                auth.log(Event::Limit, u.as_ref(), detail, &client).await;
            }
            return Err(error_page(StatusCode::TOO_MANY_REQUESTS));
        }
        if let Err(e) = auth
            .db
            .file_used(user, now, &rel, &client.ip, &client.agent, bytes)
            .await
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
    let defs = match crate::routes::section_defs(app) {
        Ok(d) => d,
        Err(code) => return Some(error_page(code)),
    };
    let def = defs.iter().find(|d| d.id == section.id)?;
    if !can_see(def, None) {
        match viewer(app, headers).await {
            Ok(v) if can_see(def, v) => {}
            Ok(_) => return Some(error_page(StatusCode::NOT_FOUND)),
            Err(code) => return Some(error_page(code)),
        }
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

/// A library's file the visitor may have. One on the disk is sent by the web server
/// ([`library_file`]); one in S3 from here, as it comes: nothing of it is kept but the
/// piece on its way. Whole or a range of it (a seek; several at once are not known to the
/// players: the whole file then), never into a cache.
async fn send_library(app: &App, rel: &str, headers: &HeaderMap) -> Response {
    let (store, file) = match app.covers.place(rel, store::stats::Purpose::Play) {
        Some((s, f)) if s.on_disk().is_none() => (s, f),
        _ => return library_file(rel),
    };
    let ask = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let head = method_head(headers);
    let opened = tokio::task::spawn_blocking(move || {
        let len = store.len(&file)?;
        let part = part_of(ask.as_deref(), len);
        let (from, n) = match part {
            Part::Whole => (0, len),
            Part::Range(a, b) => (a, b - a + 1),
            Part::Past => (0, 0),
        };
        let body = if head || n == 0 {
            None
        } else {
            Some(store.stream(&file, from, n)?)
        };
        Ok::<_, std::io::Error>((len, part, n, body))
    });
    let (len, part, n, body) = match opened.await {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => {
            use std::io::ErrorKind::{NotFound, PermissionDenied};
            // (a bucket whose listing is closed to the key answers 403 for a file not there)
            let gone = matches!(e.kind(), NotFound | PermissionDenied);
            qlog::warn!("{rel}: {e}");
            return error_page(if gone {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_GATEWAY
            });
        }
        Err(e) => {
            qlog::error!("{rel}: {e}");
            return error_page(StatusCode::BAD_GATEWAY);
        }
    };
    let body = match body {
        Some(from) => {
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            tokio::task::spawn_blocking(move || {
                store::pump(from, |p| tx.blocking_send(p.map(Into::into)).is_ok());
            });
            Body::from_stream(crate::audius::Pieces(rx))
        }
        None => Body::empty(),
    };
    let mut r = body.into_response();
    let (status, range) = match part {
        Part::Whole => (StatusCode::OK, None),
        Part::Range(a, b) => (
            StatusCode::PARTIAL_CONTENT,
            Some(format!("bytes {a}-{b}/{len}")),
        ),
        Part::Past => (
            StatusCode::RANGE_NOT_SATISFIABLE,
            Some(format!("bytes */{len}")),
        ),
    };
    *r.status_mut() = status;
    let h = r.headers_mut();
    if let Some(v) = range.and_then(|v| HeaderValue::from_str(&v).ok()) {
        h.insert(header::CONTENT_RANGE, v);
    }
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(n));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(rel)),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// What of a file of `len` bytes a request's `Range` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Whole,
    /// The first byte and the last.
    Range(u64, u64),
    /// Nothing of it is in the file.
    Past,
}

fn part_of(range: Option<&str>, len: u64) -> Part {
    let one = range
        .and_then(|r| r.trim().strip_prefix("bytes="))
        .filter(|r| !r.contains(','))
        .and_then(|r| r.split_once('-'));
    let Some((a, b)) = one else {
        return Part::Whole;
    };
    // digits only: `parse` would take a `+` too
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    match (a.trim(), b.trim()) {
        ("", n) => match number(n) {
            Some(0) => Part::Past,
            Some(_) if len == 0 => Part::Past,
            Some(n) => Part::Range(len.saturating_sub(n), len - 1),
            None => Part::Whole,
        },
        (a, b) => {
            let last = if b.is_empty() {
                Some(u64::MAX)
            } else {
                number(b)
            };
            match (number(a), last) {
                (Some(a), Some(b)) if a > b => Part::Whole,
                (Some(a), Some(_)) if a >= len => Part::Past,
                (Some(a), Some(b)) => Part::Range(a, b.min(len - 1)),
                _ => Part::Whole,
            }
        }
    }
}

/// An added library's file the visitor may have: `X-Accel-Redirect` (`/_lib/<id>/<path>`:
/// under its library's internal prefix: `/_lib/`, `/_media/`, `/_modules/`, `/_ay/`) and its
/// type (`Content-Type`, nginx keeps it; `X-Content-Type` for Caddy). The web server sends
/// it `no-store`: music never goes into the browser's cache.
fn library_file(rel: &str) -> Response {
    let Some(root) = library_root(rel) else {
        return error_page(StatusCode::NOT_FOUND);
    };
    let inside = &rel[root.len()..];
    let mut r = StatusCode::OK.into_response();
    let h = r.headers_mut();
    let to = format!("/_{root}{}", podscan::text::encode_path(inside));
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
        // a tracker module, AY music and the like: never sniffed as anything else
        _ => "application/octet-stream",
    }
}

/// A path's percent-encoding undone (UTF-8 only; a broken escape: none).
pub(crate) fn decode(s: &str) -> Option<String> {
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
pub(crate) fn plain_file(p: &str) -> bool {
    p.split('/').all(|s| !s.is_empty() && !s.starts_with('.'))
        && !p.chars().any(|c| c.is_control() || c == '\\')
}

/// What a page or playlist request gets.
enum Page {
    /// The file (`/_site/www/…`, `/_site/playlists/…`: in the build folder; the web
    /// server finds out whether it is there); `open`: everyone's (else whose it is
    /// depends on the cookie).
    Send { to: String, open: bool },
    /// A folder named without its `/`: there (any such path, so nothing is told).
    Folder(String),
    /// No such page, or not theirs (404); not known now (503).
    Not(StatusCode),
}

/// What `path` gets: its file if the visitor may see its section (the root's, and
/// anything outside a section, everyone may), else nothing.
async fn page_file(app: &App, path: &str, headers: &HeaderMap) -> Result<Page, StatusCode> {
    let Some((kind, rel)) = file_of(path) else {
        return Err(StatusCode::NOT_FOUND);
    };
    // a folder without its slash (no dot in the last part): the same path with it
    if kind == "www"
        && !path.ends_with('/')
        && !rel.rsplit('/').next().unwrap_or_default().contains('.')
    {
        return Ok(Page::Folder(format!("{path}/")));
    }
    let defs = crate::routes::section_defs(app)?;
    let open = match section_of(&defs, kind, &rel) {
        None => true,
        Some(d) if d.access == Access::All && d.visible => true,
        Some(d) if can_see(d, viewer(app, headers).await?) => false,
        Some(_) => return Err(StatusCode::NOT_FOUND),
    };
    Ok(Page::Send {
        to: format!("/_site/{kind}/{rel}"),
        open,
    })
}

/// The site's front page, in any language: nginx asks for the language's own folder.
fn is_front(path: &str) -> bool {
    sitegen::html::LANGS
        .iter()
        .any(|l| path.strip_prefix(l.prefix) == Some("/"))
}

/// Where the site's front page leads a user who has hidden its section from themselves: to the
/// first section of their list; `None`: the front page itself — also for one who comes to it
/// from that section's own pages (their way up), and while the database is away.
async fn instead_of_root(app: &App, headers: &HeaderMap) -> Option<String> {
    let auth = app.auth.as_ref()?;
    let (s, _) = auth.session(headers).await.ok()??;
    if s.user.hidden.is_empty() {
        return None;
    }
    let all = crate::routes::sections_of(app, &s.user, auth.is_admin(&s.user.email));
    let hidden = |d: &SectionDef| s.user.hidden.contains(&d.id);
    all.iter()
        .find(|d| d.path.is_empty())
        .filter(|d| hidden(d))?;
    let from = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix(auth.origin.trim_end_matches('/')))
        .unwrap_or_default();
    if ["/dir/", "/podcast/"].iter().any(|p| from.starts_with(p)) {
        return None;
    }
    let first = all.iter().find(|d| !hidden(d))?;
    Some(format!("/{}", first.path))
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
    fn ranges() {
        use Part::{Past, Range, Whole};
        for (ask, want) in [
            (None, Whole),
            (Some("bytes=0-99"), Range(0, 9)),
            (Some("bytes=3-"), Range(3, 9)),
            (Some("bytes=3-3"), Range(3, 3)),
            (Some("bytes=-4"), Range(6, 9)),
            (Some("bytes=-40"), Range(0, 9)),
            (Some("bytes=10-"), Past),
            (Some("bytes=-0"), Past),
            (Some("bytes=5-3"), Whole),
            (Some("bytes=+1-3"), Whole),
            (Some("bytes=0-1,3-4"), Whole),
            (Some("items=0-1"), Whole),
        ] {
            assert_eq!(part_of(ask, 10), want, "{ask:?}");
        }
        assert_eq!(part_of(Some("bytes=0-"), 0), Past);
        assert_eq!(part_of(Some("bytes=-5"), 0), Past);
    }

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
        let r = library_file("media/KissFM/a b.mp3");
        assert_eq!(r.headers()[ACCEL], "/_media/KissFM/a%20b.mp3");
        assert_eq!(r.headers()[header::CONTENT_TYPE], "audio/mpeg");
        assert_eq!(
            library_file("modules/X/a.xm").headers()[ACCEL],
            "/_modules/X/a.xm"
        );
        assert_eq!(library_file("ay/X/a.pt3").headers()[ACCEL], "/_ay/X/a.pt3");
        assert_eq!(
            library_file("www/index.html").status(),
            StatusCode::NOT_FOUND
        );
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

    /// The libraries' files the application answers for: the added and the built-in ones,
    /// nothing else of the site.
    #[test]
    fn library_roots() {
        for (rel, root) in [
            ("lib/hi/a.flac", Some("lib/")),
            ("media/KissFM/a.mp3", Some("media/")),
            ("modules/X/a.xm", Some("modules/")),
            ("ay/X/a.pt3", Some("ay/")),
            ("mediax/a.mp3", None),
            ("www/index.html", None),
            ("playlists/all.m3u8", None),
            ("player/textplayer.js", None),
        ] {
            assert_eq!(library_root(rel), root, "{rel}");
        }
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
