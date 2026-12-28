//! The API for the site's own app (Quasar Player, `docs/api.md`): the catalog as JSON under
//! `/api/v1/`. Everything a request may get is serialized once per build ([`Snapshot`],
//! with its ETag); a request only checks who may see the section (the same rule as the
//! pages, `sections::can_see`) and hands the bytes. Cookies are never read here: the API
//! knows a user by its own tokens only, so no page of another site can use a visitor's
//! session through it (no CSRF), and it sends no CORS headers.

use crate::routes::{App, section_defs};
use crate::sections::{can_see, listed};
use axum::Router;
use axum::extract::{Path, State as Shared};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use bytes::Bytes;
use podscan::catalog::{Catalog, Episode, Folder, Section};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sitegen::engine::Soundfont;
use sitegen::html::soundfonts_option;
use std::collections::HashMap;
use std::sync::Arc;

/// The API's major version: the path's `v1`. Additions keep it; a change that breaks a
/// client is the next one, served next to this one.
pub const VERSION: u32 = 1;

/// Where the API starts.
pub const PREFIX: &str = "/api/v1";

/// Tracks in one page of a folder or podcast; the page links the next one.
pub const PAGE: usize = 500;

/// A JSON answer made once: its bytes and its ETag.
#[derive(Debug, Clone)]
pub struct Made {
    pub body: Bytes,
    pub etag: HeaderValue,
}

impl Made {
    pub(crate) fn of(v: &Value) -> Self {
        let body = Bytes::from(serde_json::to_vec(v).unwrap_or_default());
        Self {
            etag: etag(&body),
            body,
        }
    }
}

/// A strong ETag: 128 bits of the body's SHA-256.
fn etag(body: &[u8]) -> HeaderValue {
    let d = Sha256::digest(body);
    let hex: String = d[..16].iter().map(|b| format!("{b:02x}")).collect();
    HeaderValue::from_str(&format!("\"{hex}\"")).unwrap_or(HeaderValue::from_static("\"0\""))
}

/// A section as the list of sections gives it (who sees it is decided per request).
#[derive(Debug, Clone)]
struct Listed {
    id: String,
    entry: Value,
}

/// Everything the API serves of one build.
#[derive(Debug, Default)]
pub struct Snapshot {
    /// The sections in the switcher's order.
    listed: Vec<Listed>,
    /// A section's own answer, by its id.
    sections: HashMap<String, Made>,
    /// A folder's or a podcast's pages, by section id, `folders` or `podcasts`, slug.
    pages: HashMap<(String, &'static str, String), Vec<Made>>,
    /// The tracks whose pictures are named as covers, their paths by their ids.
    covers: HashMap<String, String>,
    /// The MilkDrop presets the site serves (none: the site has no MilkDrop).
    milkdrop: Option<Made>,
    /// The SoundFonts MIDI may play on (none: it does not play).
    soundfonts: Option<Made>,
}

/// The MilkDrop presets: the one to start with, where the presets and the textures are,
/// the starter list (path under the presets, MilkDrop 1 or 2, flashing — shown only when
/// the listener asks for those).
fn milkdrop() -> Made {
    use sitegen::engine::{FIRST, PRESETS_URL, STARTER, TEXTURES_URL};
    let list: Vec<Value> = STARTER
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let path = f.next().filter(|p| !p.is_empty())?;
            let version: u8 = f.next()?.parse().ok()?;
            let flash = f.next() == Some("flash");
            Some(json!({"path": path, "version": version, "flash": flash}))
        })
        .collect();
    Made::of(&json!({
        "first": FIRST.split('\t').next(),
        "presets": PRESETS_URL,
        "textures": TEXTURES_URL,
        "list": list,
    }))
}

/// A track's id by its path alone, 64 bits of its SHA-256: what every track had before the
/// database gave lasting ones, and has until it does. Where a track is asked for by its id
/// this one is good too.
pub fn path_id(path: &str) -> String {
    let d = Sha256::digest(path.as_bytes());
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// A track's id: the lasting one, if it is known.
fn track_id(e: &Episode) -> String {
    e.id.clone().unwrap_or_else(|| path_id(&e.path))
}

/// What the format of a track is, whatever the file: codec, rate, bits, channels, bitrate.
fn format(e: &Episode) -> Value {
    if let Some(l) = &e.lossless {
        json!({"codec": l.format, "rate": l.sample_rate_hz, "bits": l.bits, "channels": l.channels})
    } else if let Some(s) = &e.stream {
        json!({"codec": s.format, "rate": s.sample_rate_hz, "channels": s.channels,
               "bitrate": s.bitrate_kbps, "detail": s.detail})
    } else if let Some(m) = &e.module {
        json!({"codec": m.format, "channels": m.channels})
    } else if let Some(a) = &e.audio {
        let channels = if a.channel_mode == "Mono" { 1 } else { 2 };
        json!({"codec": format!("{} Layer {}", a.version, a.layer), "rate": a.sample_rate_hz,
               "channels": channels, "bitrate": a.bitrate_kbps, "vbr": a.vbr})
    } else {
        Value::Null
    }
}

/// The address of a cover (`covers`), by the id of the track it is of.
fn cover_url(id: &str) -> String {
    format!("{PREFIX}/covers/{id}")
}

/// Tracks' covers: their ids by the tracks' paths.
type CoverIds<'a> = HashMap<&'a str, String>;

fn track(e: &Episode, covers: &CoverIds) -> Value {
    json!({
        "id": track_id(e),
        "title": e.title,
        "artist": e.artist,
        "album": e.album,
        "podcast": e.podcast,
        "date": e.date,
        "duration": e.duration_secs,
        "size": e.size,
        "kind": podscan::catalog::kind_of(&e.path),
        "format": format(e),
        "path": format!("/{}", e.path),
        "cover": covers.get(e.path.as_str()).map(|id| cover_url(id)),
    })
}

/// The covers of a folder's tracks, as [`Snapshot::add`] names them.
fn covers_of(f: &Folder) -> CoverIds<'_> {
    (f.episodes.iter())
        .filter_map(|e| Some((e.path.as_str(), track_id(crate::covers::stands_for(f, e)?))))
        .collect()
}

/// A track outside a folder's pages (a favourite), as they give it; `folder`: where it is, if
/// it is in the catalog.
pub(crate) fn track_alone(folder: Option<&Folder>, e: &Episode) -> Value {
    let of = folder.and_then(|f| crate::covers::stands_for(f, e));
    let covers = of.map(|of| (e.path.as_str(), track_id(of)));
    track(e, &covers.into_iter().collect())
}

/// A folder outside its section's answer (a favourite), as that gives it.
pub(crate) fn folder_alone(f: &Folder) -> Value {
    folder_entry(f, &covers_of(f))
}

/// A list of tracks in pages of [`PAGE`], each with the address of the next.
fn paged(base: &str, tracks: &[&Episode], covers: &CoverIds) -> Vec<Made> {
    let chunks: Vec<&[&Episode]> = if tracks.is_empty() {
        vec![&[]]
    } else {
        tracks.chunks(PAGE).collect()
    };
    let n = chunks.len();
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let next = (i + 1 < n).then(|| format!("{base}/{}", i + 1));
            Made::of(&json!({
                "total": tracks.len(),
                "tracks": c.iter().map(|e| track(e, covers)).collect::<Vec<_>>(),
                "next": next,
            }))
        })
        .collect()
}

fn folder_entry(f: &Folder, covers: &CoverIds) -> Value {
    json!({
        "id": f.id,
        "slug": f.slug,
        "title": f.title,
        "group": f.group,
        "tracks": f.episodes.len(),
        "duration": f.total_duration_secs,
        "cover": first_cover(f.episodes.iter().map(|e| e.path.as_str()), covers),
        "added": last_added(f.episodes.iter()),
    })
}

/// When the newest file of a folder or a podcast came (Unix seconds).
fn last_added<'a>(tracks: impl Iterator<Item = &'a Episode>) -> Option<u64> {
    tracks.filter_map(|e| e.added).max()
}

/// The cover of a folder or a podcast: its first track's that may have one.
fn first_cover<'a>(paths: impl Iterator<Item = &'a str>, covers: &CoverIds) -> Option<String> {
    let mut paths = paths;
    paths.find_map(|p| covers.get(p)).map(|id| cover_url(id))
}

impl Snapshot {
    /// The path of the track whose picture a cover is.
    pub fn cover(&self, id: &str) -> Option<&str> {
        self.covers.get(id).map(String::as_str)
    }

    /// The API's view of a build; `milkdrop`: the site serves MilkDrop's presets; `soundfonts`:
    /// those its player offers.
    pub fn of(catalog: &Catalog, milkdrop: bool, soundfonts: &[Soundfont]) -> Self {
        let mut s = Self {
            milkdrop: milkdrop.then(self::milkdrop),
            soundfonts: (!soundfonts.is_empty())
                .then(|| Made::of(&json!({ "list": soundfonts_option(soundfonts) }))),
            ..Self::default()
        };
        for sec in catalog.sections.iter().filter(|s| !s.local) {
            s.add(sec);
        }
        s
    }

    fn add(&mut self, sec: &Section) {
        let base = format!("{PREFIX}/sections/{}", sec.id);
        let by_path: HashMap<&str, &Episode> = sec
            .folders
            .iter()
            .flat_map(|f| &f.episodes)
            .map(|e| (e.path.as_str(), e))
            .collect();
        let mut covers = CoverIds::new();
        for f in &sec.folders {
            covers.extend(covers_of(f));
            for e in &f.episodes {
                if let Some(of) = crate::covers::stands_for(f, e) {
                    // by any of its tracks; an address a phone has kept from before the
                    // lasting ids is good too
                    for id in [path_id(&e.path), track_id(e)] {
                        self.covers.entry(id).or_insert_with(|| of.path.clone());
                    }
                }
            }
        }
        let mut kinds: Vec<&'static str> = by_path
            .keys()
            .filter_map(|p| podscan::catalog::kind_of(p))
            .collect();
        kinds.sort_by_key(|k| podscan::catalog::KINDS.iter().position(|x| x == k));
        kinds.dedup();
        for f in &sec.folders {
            let url = format!("{base}/folders/{}", f.slug);
            let tracks: Vec<&Episode> = f.episodes.iter().collect();
            self.pages.insert(
                (sec.id.clone(), "folders", f.slug.clone()),
                paged(&url, &tracks, &covers),
            );
        }
        for p in &sec.podcasts {
            let url = format!("{base}/podcasts/{}", p.slug);
            let tracks: Vec<&Episode> = p
                .episodes
                .iter()
                .filter_map(|path| by_path.get(path.as_str()).copied())
                .collect();
            self.pages.insert(
                (sec.id.clone(), "podcasts", p.slug.clone()),
                paged(&url, &tracks, &covers),
            );
        }
        let podcasts: Vec<Value> = sec
            .podcasts
            .iter()
            .map(|p| {
                json!({"slug": p.slug, "title": p.name, "tracks": p.episodes.len(),
                       "duration": p.total_duration_secs,
                       "cover": first_cover(p.episodes.iter().map(String::as_str), &covers),
                       "added": last_added(p.episodes.iter().filter_map(|e| by_path.get(e.as_str()).copied()))})
            })
            .collect();
        self.sections.insert(
            sec.id.clone(),
            Made::of(&json!({
                "id": sec.id,
                "label": sec.label,
                "banner": sec.banner,
                "kinds": kinds,
                "search": sec.search,
                "folders": sec.folders.iter().map(|f| folder_entry(f, &covers)).collect::<Vec<_>>(),
                "podcasts": podcasts,
            })),
        );
        self.listed.push(Listed {
            id: sec.id.clone(),
            entry: json!({
                "id": sec.id,
                "label": sec.label,
                "banner": sec.banner,
                "kinds": kinds,
                "search": sec.search,
                "folders": sec.folders.len(),
                "tracks": by_path.len(),
            }),
        });
    }
}

/// The API's routes, under [`PREFIX`].
pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route(PREFIX, get(about))
        .route(&format!("{PREFIX}/"), get(about))
        .route(&format!("{PREFIX}/auth/token"), post(crate::device::token))
        .route(
            &format!("{PREFIX}/auth/logout"),
            post(crate::device::logout),
        )
        .route(&format!("{PREFIX}/covers/{{id}}"), get(crate::covers::get))
        .route(&format!("{PREFIX}/me"), get(me))
        .merge(crate::profile::router())
        .merge(crate::favourites::api_router())
        .merge(crate::recent::api_router())
        .route(&format!("{PREFIX}/links"), post(links))
        .route(&format!("{PREFIX}/sections"), get(sections))
        .route(&format!("{PREFIX}/milkdrop"), get(milkdrop_list))
        .route(&format!("{PREFIX}/player"), get(player))
        .route(&format!("{PREFIX}/soundfonts"), get(soundfonts))
        .route(&format!("{PREFIX}/live/{{id}}"), get(live))
        .route(&format!("{PREFIX}/live/{{id}}/{{name}}"), get(live_picture))
        .route(&format!("{PREFIX}/sections/{{id}}"), get(section))
        .route(
            &format!("{PREFIX}/sections/{{id}}/{{what}}/{{slug}}"),
            get(first_page),
        )
        .route(
            &format!("{PREFIX}/sections/{{id}}/{{what}}/{{slug}}/{{page}}"),
            get(page),
        )
        // anything else under the API: its own 404, not the site's error page
        .route(
            &format!("{PREFIX}/{{*rest}}"),
            axum::routing::any(|| async { error(StatusCode::NOT_FOUND, "not_found") }),
        )
}

/// An error: its status and a code, never what went wrong inside.
pub fn error(status: StatusCode, code: &'static str) -> Response {
    let mut r = (
        status,
        Json(Bytes::from(format!("{{\"error\":\"{code}\"}}"))),
    )
        .into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Bytes sent as JSON.
pub(crate) struct Json(pub(crate) Bytes);

impl IntoResponse for Json {
    fn into_response(self) -> Response {
        let mut r = self.0.into_response();
        r.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        r
    }
}

/// A made answer, or 304 when the client has it.
fn send(made: &Made, headers: &HeaderMap) -> Response {
    let fresh = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == made.etag));
    let mut r = if fresh {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        Json(made.body.clone()).into_response()
    };
    let h = r.headers_mut();
    h.insert(header::ETAG, made.etag.clone());
    // whose it is depends on the token: never in a shared cache
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    r
}

/// The build's snapshot, or 503 before the first build.
pub(crate) fn snapshot(app: &App) -> Result<Arc<Snapshot>, Response> {
    app.pages
        .get()
        .and_then(|p| p.api)
        .ok_or_else(|| error(StatusCode::SERVICE_UNAVAILABLE, "not_ready"))
}

/// Whether the viewer may see a section of the build (a missing one is the same no).
fn visible(app: &App, id: &str, viewer: Option<(i64, bool)>) -> Result<bool, Response> {
    let defs = section_defs(app).map_err(unknown)?;
    Ok(defs.iter().any(|d| d.id == id && can_see(d, viewer)))
}

/// The sections are not known yet (a start without the database).
fn unknown(status: StatusCode) -> Response {
    error(status, "not_ready")
}

/// `GET /api/v1/`: what this is — the app checks it before anything else.
async fn about() -> Response {
    let made = Made::of(&json!({
        "service": "quasar",
        "api": VERSION,
        "version": env!("CARGO_PKG_VERSION"),
        "rev": sitegen::COMMIT,
    }));
    Json(made.body).into_response()
}

/// `GET /api/v1/me`: the signed-in user; 401 without a token.
async fn me(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let ((_, admin), device) = match crate::device::caller(&app, &headers, &method, &uri).await {
        Ok(Some(v)) => v,
        Ok(None) => return error(StatusCode::UNAUTHORIZED, "invalid_token"),
        Err(r) => return r,
    };
    let name = device.user.shown_name();
    let mut r = Json(Bytes::from(
        json!({"name": name, "admin": admin}).to_string(),
    ))
    .into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Files a request may ask links for.
pub const MAX_LINKS: usize = 32;

/// `POST /api/v1/links` `{"paths": ["/lib/…", …]}` (signed in): a signed link to each file
/// the user may have, `{"links": [{"path", "url", "until"}]}`; a file not theirs (or not
/// there) has no `url`. The engine reads files by these links, in pieces, and asks again
/// before `until`.
async fn links(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (viewer, device) = match crate::device::caller(&app, &headers, &method, &uri).await {
        Ok(Some(v)) => v,
        Ok(None) => return error(StatusCode::UNAUTHORIZED, "invalid_token"),
        Err(r) => return r,
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ask {
        paths: Vec<String>,
    }
    let Some(ask) = (body.len() <= 64 * 1024)
        .then(|| serde_json::from_slice::<Ask>(&body).ok())
        .flatten()
        .filter(|a| !a.paths.is_empty() && a.paths.len() <= MAX_LINKS)
    else {
        return error(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(auth) = app.auth.as_ref() else {
        return error(StatusCode::NOT_FOUND, "not_found");
    };
    if let Err(status) = section_defs(&app) {
        return unknown(status);
    }
    let found = auth.db.device_for_link(device.id, crate::auth::now()).await;
    let key = match found {
        Ok(Some((key, _))) => key,
        Ok(None) => return error(StatusCode::UNAUTHORIZED, "invalid_token"),
        Err(e) => return crate::device::unavailable(e),
    };
    let until = crate::auth::now() + crate::links::LIFE;
    let owner = crate::links::Owner::Device(device.id);
    let out: Vec<Value> = ask
        .paths
        .iter()
        .map(|p| {
            let rel = (p.len() <= 2048)
                .then(|| crate::private::decode(p.trim_start_matches('/')))
                .flatten()
                .filter(|r| {
                    crate::private::library_root(r).is_some()
                        && crate::private::plain_file(r)
                        && crate::private::may_have(&app, r, Some(viewer)).is_ok()
                });
            match rel {
                Some(rel) => json!({"path": p, "url": crate::links::make(owner, &key, &rel, until),
                                    "until": until}),
                None => json!({"path": p}),
            }
        })
        .collect();
    let mut r = Json(Bytes::from(json!({ "links": out }).to_string())).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// `GET /api/v1/milkdrop`: the presets the app's visualizer starts with; 404 when the site
/// has no MilkDrop.
async fn milkdrop_list(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = crate::device::viewer(&app, &headers, &method, &uri).await {
        return r;
    }
    match snapshot(&app).map(|s| s.milkdrop.clone()) {
        Ok(Some(made)) => send(&made, &headers),
        Ok(None) => error(StatusCode::NOT_FOUND, "not_found"),
        Err(r) => r,
    }
}

/// `GET /api/v1/soundfonts`: what MIDI may play on, the first by itself; 404 when the site
/// has none (MIDI does not play). The files are open to everyone, like the site's own.
async fn soundfonts(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = crate::device::viewer(&app, &headers, &method, &uri).await {
        return r;
    }
    match snapshot(&app).map(|s| s.soundfonts.clone()) {
        Ok(Some(made)) => send(&made, &headers),
        Ok(None) => error(StatusCode::NOT_FOUND, "not_found"),
        Err(r) => r,
    }
}

/// `GET /api/v1/player`: how the player buffers, by kind of file (the admin pages').
async fn player(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = crate::device::viewer(&app, &headers, &method, &uri).await {
        return r;
    }
    send(&Made::of(&json!(*crate::player::load(&app))), &headers)
}

/// `GET /api/v1/live/<station>`: how a live station comes in (level 0–5, SNR, errors) and
/// what it says (its text; its picture's address, beside this one) — to whoever may have
/// its stream; asked every few seconds while it plays.
async fn live(
    Shared(app): Shared<Arc<App>>,
    Path(id): Path<String>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match station(&app, &id, &method, &uri, &headers).await {
        Ok(live) => said(live.reception(id).await),
        Err(r) => r,
    }
}

/// `GET /api/v1/live/<station>/<picture>`: the picture the station shows now, as `live`
/// names it; one gone by — 404.
async fn live_picture(
    Shared(app): Shared<Arc<App>>,
    Path((id, name)): Path<(String, String)>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match station(&app, &id, &method, &uri, &headers).await {
        Ok(live) => said(live.picture(id, name).await),
        Err(r) => r,
    }
}

/// The radio, for whoever may have station `id`.
async fn station(
    app: &App,
    id: &str,
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
) -> Result<Arc<crate::live::Live>, Response> {
    let viewer = crate::device::viewer(app, headers, method, uri).await?;
    let live = app
        .live
        .clone()
        .filter(|_| crate::live::valid_id(id))
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    match crate::private::may_have(app, &format!("lib/live/{id}.loas"), viewer) {
        Ok(_) => Ok(live),
        Err(StatusCode::UNAUTHORIZED) => Err(error(StatusCode::UNAUTHORIZED, "invalid_token")),
        Err(s @ StatusCode::SERVICE_UNAVAILABLE) => Err(unknown(s)),
        Err(_) => Err(error(StatusCode::NOT_FOUND, "not_found")),
    }
}

/// radiod's answer; its errors are the API's own.
fn said(r: Response) -> Response {
    match r.status() {
        StatusCode::OK => r,
        StatusCode::NOT_FOUND => error(StatusCode::NOT_FOUND, "not_found"),
        _ => error(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
}

/// `GET /api/v1/sections`: the sections this user sees, in the switcher's order, less those
/// they have hidden from themselves (the profile has them all).
async fn sections(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let (viewer, hidden) = match crate::device::caller(&app, &headers, &method, &uri).await {
        Ok(Some((v, device))) => (Some(v), device.user.hidden),
        Ok(None) => (None, Vec::new()),
        Err(r) => return r,
    };
    let snap = match snapshot(&app) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let defs = match section_defs(&app) {
        Ok(d) => d,
        Err(status) => return unknown(status),
    };
    let list: Vec<&Value> = snap
        .listed
        .iter()
        .filter(|l| {
            defs.iter()
                .any(|d| d.id == l.id && listed(d, viewer, &hidden))
        })
        .map(|l| &l.entry)
        .collect();
    send(&Made::of(&json!({ "sections": list })), &headers)
}

/// `GET /api/v1/sections/<id>`: a section, its folders and podcasts.
async fn section(
    Shared(app): Shared<Arc<App>>,
    Path(id): Path<String>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let viewer = match crate::device::viewer(&app, &headers, &method, &uri).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let snap = match snapshot(&app) {
        Ok(s) => s,
        Err(r) => return r,
    };
    match (snap.sections.get(&id), visible(&app, &id, viewer)) {
        (_, Err(r)) => r,
        (Some(made), Ok(true)) => send(made, &headers),
        _ => error(StatusCode::NOT_FOUND, "not_found"),
    }
}

async fn first_page(
    Shared(app): Shared<Arc<App>>,
    Path((id, what, slug)): Path<(String, String, String)>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match crate::device::viewer(&app, &headers, &method, &uri).await {
        Ok(viewer) => tracks(&app, viewer, id, what, slug, 0, &headers),
        Err(r) => r,
    }
}

async fn page(
    Shared(app): Shared<Arc<App>>,
    Path((id, what, slug, page)): Path<(String, String, String, String)>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let viewer = match crate::device::viewer(&app, &headers, &method, &uri).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    // a page number as the server writes them: no sign, no leading zero
    match page.parse::<usize>() {
        Ok(n) if n > 0 && page == n.to_string() => {
            tracks(&app, viewer, id, what, slug, n, &headers)
        }
        _ => error(StatusCode::NOT_FOUND, "not_found"),
    }
}

/// `GET /api/v1/sections/<id>/{folders|podcasts}/<slug>[/<page>]`: a page of tracks.
fn tracks(
    app: &App,
    viewer: Option<(i64, bool)>,
    id: String,
    what: String,
    slug: String,
    n: usize,
    headers: &HeaderMap,
) -> Response {
    let snap = match snapshot(app) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let what = match what.as_str() {
        "folders" => "folders",
        "podcasts" => "podcasts",
        _ => return error(StatusCode::NOT_FOUND, "not_found"),
    };
    match visible(app, &id, viewer) {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::NOT_FOUND, "not_found"),
        Err(r) => return r,
    }
    match snap.pages.get(&(id, what, slug)).and_then(|p| p.get(n)) {
        Some(made) => send(made, headers),
        None => error(StatusCode::NOT_FOUND, "not_found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_by_the_path() {
        // what the phones have kept: never another
        assert_eq!(path_id("media/a.mp3"), "57eb7eff408e8c48");
        assert_ne!(path_id("media/a.mp3"), path_id("media/b.mp3"));
    }

    /// The lasting id where it is known, the path's where it is not; a cover is found by both.
    #[test]
    fn lasting_ids() {
        let catalog: Catalog = serde_json::from_value(json!({
            "format_version": podscan::catalog::FORMAT_VERSION, "generated_at": 1, "base_url": "",
            "sections": [{
                "id": "mp3", "label": "", "banner": ["", ""], "path": "", "all_playlist": "",
                "podcasts": [],
                "folders": [{
                    "slug": "f", "title": "F", "dir": "F", "playlist": "", "total_duration_secs": 0,
                    "id": "folder-id",
                    "episodes": [
                        {"title": "a", "size": 1, "path": "media/F/a.mp3", "url": "", "tagged": true, "id": "lasting"},
                        {"title": "b", "size": 1, "path": "media/F/b.mp3", "url": "", "tagged": true},
                    ],
                }],
            }],
        }))
        .unwrap();
        let s = Snapshot::of(&catalog, false, &[]);
        let read = |m: &Made| serde_json::from_slice::<Value>(&m.body).unwrap();
        let page = read(&s.pages[&("mp3".to_owned(), "folders", "f".to_owned())][0]);
        let (a, b) = (&page["tracks"][0], &page["tracks"][1]);
        assert_eq!(
            (&a["id"], &a["cover"]),
            (&json!("lasting"), &json!("/api/v1/covers/lasting"))
        );
        assert_eq!(b["id"], path_id("media/F/b.mp3"));
        assert_eq!(read(&s.sections["mp3"])["folders"][0]["id"], "folder-id");
        for id in ["lasting", &path_id("media/F/a.mp3")] {
            assert_eq!(s.cover(id), Some("media/F/a.mp3"));
        }
        assert_eq!(s.cover(&path_id("media/F/b.mp3")), Some("media/F/b.mp3"));
    }

    #[test]
    fn pages_link_the_next() {
        let e = Episode {
            title: "t".into(),
            artist: None,
            album: None,
            podcast: None,
            duration_secs: Some(1),
            date: None,
            audio: None,
            module: None,
            lossless: None,
            stream: None,
            size: 1,
            path: "media/x/a.mp3".into(),
            url: String::new(),
            tagged: false,
            cover: None,
            added: None,
            id: None,
            print: None,
        };
        let many: Vec<&Episode> = std::iter::repeat_n(&e, PAGE * 2 + 1).collect();
        let pages = paged("/api/v1/sections/mp3/folders/x", &many, &CoverIds::new());
        assert_eq!(pages.len(), 3);
        let first: Value = serde_json::from_slice(&pages[0].body).unwrap();
        assert_eq!(first["next"], "/api/v1/sections/mp3/folders/x/1");
        assert_eq!(first["total"], PAGE * 2 + 1);
        assert_eq!(first["tracks"].as_array().unwrap().len(), PAGE);
        let last: Value = serde_json::from_slice(&pages[2].body).unwrap();
        assert!(last["next"].is_null());
        assert_eq!(last["tracks"][0]["path"], "/media/x/a.mp3");
        assert_eq!(last["tracks"][0]["kind"], "mp3");
        // when a folder came: its newest file, whatever the others know
        let at = |added| Episode { added, ..e.clone() };
        assert_eq!(
            last_added([at(Some(5)), at(None), at(Some(9))].iter()),
            Some(9)
        );
        assert_eq!(last_added([at(None)].iter()), None);
        // one empty page for an empty list
        assert_eq!(paged("/x", &[], &CoverIds::new()).len(), 1);
    }
}
