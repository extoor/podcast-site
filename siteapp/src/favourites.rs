//! Users' favourites: files and folders marked with a star in the site's lists, their page
//! (`/favourites/`, web/mine) and the same for the site's app in the API. What is
//! marked is kept by the catalog's lasting ids (`db::favourites`), so a renamed or moved
//! file stays marked. Only what the user may see is marked, listed and named: a file of a
//! section closed to them since is left out (its mark stays: it is back with the section).

use crate::api::{self, Json, error};
use crate::auth::{self, Auth};
use crate::db::{Kind, KnownTrack, Marked, Session};
use crate::device::{Viewer, unavailable};
use crate::private::{away, may_have};
use crate::routes::{App, section_defs};
use crate::sections::can_see;
use axum::Router;
use axum::extract::State as Shared;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bytes::Bytes;
use podscan::catalog::{Episode, Folder, SectionDef};
use serde::Deserialize;
use serde_json::{Value, json};
use sitegen::html::{COLUMNS, Renderer, Row};
use std::sync::Arc;

/// For the site's pages (the browser's session).
pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/auth/favourites", get(ids).post(mark))
        .route("/auth/favourites/list", get(list))
}

/// For the app, under the API's prefix.
pub fn api_router() -> Router<Arc<App>> {
    let at = |path: &str| format!("{}/favourites{path}", api::PREFIX);
    Router::new()
        .route(&at(""), get(api_list).post(api_mark))
        .route(&at("/ids"), get(api_ids))
}

/// A file or a folder and whether it is a favourite from now on.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    kind: Kind,
    id: String,
    on: bool,
    /// The session's token against other sites' requests (a page's only).
    #[serde(default)]
    csrf: String,
}

/// The body of a change, small.
fn body(bytes: &Bytes) -> Option<Mark> {
    (bytes.len() <= 1024)
        .then(|| serde_json::from_slice(bytes).ok())
        .flatten()
}

/// Of one user, never kept by anything between.
pub(crate) fn own(v: &Value) -> Response {
    let mut r = Json(Bytes::from(v.to_string())).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

// --- what the user may see -------------------------------------------------------------------

/// What the lists are made from: the last build, the sections as they are now, who asks.
pub(crate) struct Seen<'a> {
    app: &'a App,
    pub(crate) renderer: Arc<Renderer>,
    pub(crate) defs: crate::known::Sections,
    pub(crate) viewer: Viewer,
}

impl<'a> Seen<'a> {
    /// 503 before the first build, or while the sections are not known.
    pub(crate) fn by(app: &'a App, viewer: Viewer) -> Result<Self, StatusCode> {
        let renderer = app.pages.get().and_then(|p| p.renderer);
        Ok(Self {
            app,
            renderer: renderer.ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
            defs: section_defs(app)?,
            viewer,
        })
    }

    /// A folder, with the first of its sections the user sees.
    fn folder(&self, id: &str) -> Option<(&SectionDef, &Folder)> {
        self.renderer.folder(id).find_map(|(section, folder)| {
            let def = self.defs.iter().find(|d| d.id == section.id)?;
            can_see(def, Some(self.viewer)).then_some((def, folder))
        })
    }

    /// A file of the catalog the user may have.
    pub(crate) fn track(&self, id: &str) -> Option<(&Folder, &Episode)> {
        let (folder, e) = self.renderer.track(id)?;
        may_have(self.app, &e.path, Some(self.viewer)).ok()?;
        Some((folder, e))
    }

    fn has(&self, kind: Kind, id: &str) -> bool {
        match kind {
            Kind::Track => self.track(id).is_some(),
            Kind::Folder => self.folder(id).is_some(),
        }
    }

    /// What there is to say of a marked file.
    pub(crate) fn found(&self, t: &KnownTrack) -> Found<'_> {
        if let Some((folder, e)) = self.track(&t.id) {
            return Found::There(Some(folder), Box::new(e.clone()));
        }
        // in the catalog, but not this user's now
        if self.renderer.track(&t.id).is_some() {
            return Found::Closed;
        }
        match &t.path {
            // Audius's track that left the charts: its address works on
            Some(path) if path.starts_with("lib/audius/") => {
                match may_have(self.app, path, Some(self.viewer)) {
                    Ok(_) => Found::There(None, Box::new(kept(t, path))),
                    Err(_) => Found::Closed,
                }
            }
            _ => Found::Gone,
        }
    }
}

pub(crate) enum Found<'a> {
    /// It plays: the file, its folder if it is in one.
    There(Option<&'a Folder>, Box<Episode>),
    /// Not in the libraries any more.
    Gone,
    /// Of a section the user does not see: nothing is said.
    Closed,
}

/// A file as the database remembers it.
fn kept(t: &KnownTrack, path: &str) -> Episode {
    Episode {
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        podcast: None,
        duration_secs: t.duration.and_then(|d| u64::try_from(d).ok()),
        date: None,
        audio: None,
        module: None,
        lossless: None,
        stream: None,
        size: 0,
        path: path.to_owned(),
        url: String::new(),
        tagged: true,
        cover: path.strip_suffix(".mp3").map(|p| format!("{p}.jpg")),
        added: None,
        id: Some(t.id.clone()),
        print: None,
    }
}

/// Marks or unmarks for a user: whether it is a favourite now, or why not. A mark is taken
/// off whatever it is on: a file may be gone.
async fn change(app: &App, auth: &Auth, viewer: Viewer, m: &Mark) -> Result<bool, StatusCode> {
    let user = viewer.0;
    if !m.on {
        let done = auth.db.remove_favourite(user, m.kind, &m.id).await;
        return done.map(|()| false).map_err(away);
    }
    if !Seen::by(app, viewer)?.has(m.kind, &m.id) {
        return Err(StatusCode::NOT_FOUND);
    }
    let done = auth.db.add_favourite(user, m.kind, &m.id, auth::now());
    match done.await.map_err(away)? {
        Marked::Done => Ok(true),
        Marked::Unknown => Err(StatusCode::NOT_FOUND),
        Marked::Full => Err(StatusCode::CONFLICT),
    }
}

// --- the site's pages ------------------------------------------------------------------------

/// Whose the browser's session is; 401 signed out, 404 on a site without sign-in.
pub(crate) async fn asking<'a>(
    app: &'a App,
    headers: &HeaderMap,
) -> Result<(&'a Auth, Session, Viewer), StatusCode> {
    let auth = app.auth.as_deref().ok_or(StatusCode::NOT_FOUND)?;
    let session = auth.session(headers).await.map_err(away)?;
    let (session, _) = session.ok_or(StatusCode::UNAUTHORIZED)?;
    let viewer = (session.user.id, auth.is_admin(&session.user.email));
    Ok((auth, session, viewer))
}

/// `GET /auth/favourites`: the ids, for the stars of a page, and `last` — the track the user
/// was in the middle of (as `/auth/recent` gives it), or `null`: asked for on every page, once.
async fn ids(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Result<Response, StatusCode> {
    let (auth, _, viewer) = asking(&app, &headers).await?;
    let ids = auth.db.favourite_ids(viewer.0).await.map_err(away)?;
    let last = auth.db.recent(viewer.0, 1).await.map_err(away)?;
    let last = Seen::by(&app, viewer)
        .ok()
        .and_then(|s| s.unfinished(&last));
    Ok(own(
        &json!({"tracks": ids.tracks, "folders": ids.folders, "last": last}),
    ))
}

/// `POST /auth/favourites` `{"kind": "track"|"folder", "id", "on", "csrf"}`: `{"on"}`; 404 —
/// not there or not theirs, 409 — as many as there may be.
async fn mark(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, StatusCode> {
    let (auth, session, viewer) = asking(&app, &headers).await?;
    let m = body(&bytes).ok_or(StatusCode::BAD_REQUEST)?;
    if !auth.form_ok(&headers, &session, &m.csrf) {
        return Err(StatusCode::FORBIDDEN);
    }
    let on = change(&app, auth, viewer, &m).await?;
    Ok(own(&json!({ "on": on })))
}

/// `GET /auth/favourites/list`: the page's data: `columns` (their names), `tracks` (a line of
/// a list each, `sitegen::html::Row`; one that is gone: `gone` and its name only), `folders`.
async fn list(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Result<Response, StatusCode> {
    let (auth, _, viewer) = asking(&app, &headers).await?;
    let (tracks, folders) = auth.db.favourites(viewer.0).await.map_err(away)?;
    let seen = Seen::by(&app, viewer)?;
    let tracks: Vec<Value> = tracks
        .iter()
        .filter_map(|t| match seen.found(t) {
            Found::There(_, e) => Some(json!(Row::of(&e))),
            Found::Gone => Some(json!({"id": t.id, "title": t.title,
                "artist": t.artist.as_deref().unwrap_or_default(), "gone": true})),
            Found::Closed => None,
        })
        .collect();
    let folders: Vec<Value> = folders
        .iter()
        .filter_map(|f| {
            let (def, folder) = seen.folder(&f.id)?;
            Some(
                json!({"id": f.id, "title": folder.title, "section": def.label,
                "href": format!("/{}dir/{}/", def.path, folder.slug),
                "tracks": folder.episodes.len()}),
            )
        })
        .collect();
    Ok(own(
        &json!({"columns": COLUMNS, "tracks": tracks, "folders": folders}),
    ))
}

// --- the app ---------------------------------------------------------------------------------

/// The signed-in device's user; 401 without a token.
pub(crate) async fn device<'a>(
    app: &'a App,
    headers: &HeaderMap,
    method: &Method,
    uri: &Uri,
) -> Result<(&'a Auth, Viewer), Response> {
    let caller = crate::device::caller(app, headers, method, uri).await?;
    let (viewer, _) = caller.ok_or_else(|| error(StatusCode::UNAUTHORIZED, "invalid_token"))?;
    let auth = app.auth.as_deref();
    Ok((
        auth.ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?,
        viewer,
    ))
}

/// The API's own answer to a refusal.
pub(crate) fn refused(status: StatusCode) -> Response {
    match status {
        StatusCode::NOT_FOUND => error(status, "not_found"),
        StatusCode::CONFLICT => error(status, "too_many"),
        _ => error(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
}

/// `GET /api/v1/favourites/ids`.
async fn api_ids(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let (auth, viewer) = device(&app, &headers, &method, &uri).await?;
    let ids = auth.db.favourite_ids(viewer.0).await.map_err(unavailable)?;
    Ok(own(&json!(ids)))
}

/// `POST /api/v1/favourites` `{"kind", "id", "on"}`.
async fn api_mark(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, Response> {
    let (auth, viewer) = device(&app, &headers, &method, &uri).await?;
    let m = body(&bytes).ok_or_else(|| error(StatusCode::BAD_REQUEST, "invalid_request"))?;
    let on = change(&app, auth, viewer, &m).await.map_err(refused)?;
    Ok(own(&json!({ "on": on })))
}

/// `GET /api/v1/favourites`: the tracks and the folders as the catalog's answers give them,
/// each with `marked` (when); one that is gone has its `id`, `title`, `artist` and `gone`.
async fn api_list(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let (auth, viewer) = device(&app, &headers, &method, &uri).await?;
    let (tracks, folders) = auth.db.favourites(viewer.0).await.map_err(unavailable)?;
    let seen = Seen::by(&app, viewer).map_err(refused)?;
    let marked = |mut v: Value, at: i64| {
        v["marked"] = json!(at);
        v
    };
    let tracks: Vec<Value> = tracks
        .iter()
        .filter_map(|t| match seen.found(t) {
            Found::There(folder, e) => Some(marked(api::track_alone(folder, &e), t.at)),
            Found::Gone => {
                let v = json!({"id": t.id, "title": t.title, "artist": t.artist, "gone": true});
                Some(marked(v, t.at))
            }
            Found::Closed => None,
        })
        .collect();
    let folders: Vec<Value> = folders
        .iter()
        .filter_map(|f| {
            let (def, folder) = seen.folder(&f.id)?;
            let mut v = api::folder_alone(folder);
            v["section"] = json!(def.id);
            Some(marked(v, f.added))
        })
        .collect();
    Ok(own(&json!({"tracks": tracks, "folders": folders})))
}
