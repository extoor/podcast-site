//! What a user listened to lately and where they left it (`db::listened`): said by the players
//! (the site's, the app's) while a track plays, shown by `/recent/` (web/mine) and the app,
//! to go on from there on any of them. The user may clear it, or keep none.
//! As the favourites: by the catalog's lasting ids, only what the user may see is named.

use crate::api::{self, error};
use crate::auth;
use crate::db::{Heard, Listened};
use crate::device::{Viewer, unavailable};
use crate::favourites::{Found, Seen, asking, device, own, refused};
use crate::private::away;
use crate::routes::App;
use crate::sections::can_see;
use axum::Router;
use axum::extract::State as Shared;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;
use axum::routing::{get, post};
use bytes::Bytes;
use podscan::catalog::{Episode, Folder};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sitegen::html::{COLUMNS, Row};
use std::sync::Arc;

/// Nearer to its end than this many seconds a track is taken for heard: it starts anew.
const END: i64 = 10;

/// The longest place in a track that is taken, seconds (a week).
const LONGEST: i64 = 7 * 86_400;

/// For the site's pages (the browser's session).
pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/auth/recent", get(list).post(heard))
        .route("/auth/recent/forget", post(forget))
        .route("/auth/recent/keep", post(keep))
}

/// For the app, under the API's prefix.
pub fn api_router() -> Router<Arc<App>> {
    let at = |path: &str| format!("{}/recent{path}", api::PREFIX);
    Router::new()
        .route(&at(""), get(api_list).post(api_heard))
        .route(&at("/forget"), post(api_forget))
        .route(&at("/keep"), post(api_keep))
}

/// What a player says of the track it plays.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    id: String,
    /// Seconds from its start.
    at: i64,
    /// It came to its end.
    #[serde(default)]
    ended: bool,
    /// Said of this listening for the first time.
    #[serde(default)]
    first: bool,
    /// The list it plays from: a page of the site (the site's player), or `<section>/<folders or
    /// podcasts>/<slug>` (the app).
    #[serde(default)]
    from: String,
    #[serde(default)]
    csrf: String,
}

/// One track, or all of them (no `id`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forget {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    csrf: String,
}

/// Whether the history is kept.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keep {
    on: bool,
    #[serde(default)]
    csrf: String,
}

/// The body of a change, small.
fn body<T: DeserializeOwned>(bytes: &Bytes) -> Option<T> {
    (bytes.len() <= 2048)
        .then(|| serde_json::from_slice(bytes).ok())
        .flatten()
}

/// Notes what a player said; a file the user may not have — 404, a place that cannot be — 400.
async fn note(app: &App, viewer: Viewer, said: Said) -> Result<(), StatusCode> {
    let auth = app.auth.as_deref().ok_or(StatusCode::NOT_FOUND)?;
    if !(0..=LONGEST).contains(&said.at) || said.from.len() > 512 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let seen = Seen::by(app, viewer)?;
    let (_, e) = seen.track(&said.id).ok_or(StatusCode::NOT_FOUND)?;
    let length = e.duration_secs.and_then(|d| i64::try_from(d).ok());
    // a stream has no place to go back to
    let over = said.ended || length.is_none_or(|l| said.at >= l - END);
    let list = if said.from.starts_with('/') {
        seen.renderer.list_at(&said.from)
    } else {
        let mut p = said.from.splitn(3, '/');
        let (section, what, slug) = (p.next(), p.next(), p.next());
        (section.zip(what).zip(slug)).and_then(|((s, w), g)| seen.renderer.list(s, w, g))
    };
    // only a list that has it
    let place = list
        .filter(|(s, w, g)| seen.renderer.list_has(s, w, g, &e.path).is_some())
        .map(|(s, what, slug)| format!("{}/{what}/{slug}", s.id));
    let h = Heard {
        id: said.id,
        pos: if over { 0 } else { said.at },
        first: said.first,
        place: place.unwrap_or_default(),
    };
    let noted = auth.db.listened(viewer.0, &h, auth::now()).await;
    noted.map(|_| ()).map_err(away)
}

/// A list a track goes on in.
struct Place {
    section: String,
    what: &'static str,
    slug: String,
    title: String,
    /// Its page on the site.
    page: String,
}

impl Seen<'_> {
    /// Where to go on with a track: the list it was played from, if it is there for the user and has
    /// it still, else its folder in the first section they see it in.
    fn place(&self, said: &str, folder: Option<&Folder>, e: &Episode) -> Option<Place> {
        let r = &self.renderer;
        let mut p = said.splitn(3, '/');
        let said = (p.next().zip(p.next()).zip(p.next()))
            .and_then(|((s, w), g)| r.list(s, w, g))
            .map(|(s, w, g)| (s, w, g.to_owned()));
        let own = (folder.and_then(|f| f.id.as_deref()).into_iter())
            .flat_map(|id| r.folder(id))
            .map(|(s, f)| (s, "folders", f.slug.clone()));
        said.into_iter().chain(own).find_map(|(s, what, slug)| {
            let def = self.defs.iter().find(|d| d.id == s.id)?;
            if !can_see(def, Some(self.viewer)) {
                return None;
            }
            let title = r.list_has(s, what, &slug, &e.path)?;
            let at = if what == "folders" { "dir" } else { "podcast" };
            Some(Place {
                section: s.id.clone(),
                what,
                page: format!("/{}{at}/{slug}/", s.path),
                slug,
                title,
            })
        })
    }

    /// A line of the site's page.
    fn line(&self, l: &Listened) -> Option<Value> {
        let mut v = match self.found(&l.track) {
            Found::There(folder, e) => {
                let mut v = json!(Row::of(&e));
                v["page"] = json!(self.place(&l.place, folder, &e).map(|p| p.page));
                v["left"] = json!(l.pos);
                v
            }
            Found::Gone => json!({"id": l.track.id, "title": l.track.title,
                "artist": l.track.artist.as_deref().unwrap_or_default(), "gone": true}),
            Found::Closed => return None,
        };
        v["at"] = json!(l.track.at);
        Some(v)
    }

    /// What the user was in the middle of, for the site's pages to offer; none: the last
    /// track was heard to its end.
    pub(crate) fn unfinished(&self, last: &[Listened]) -> Option<Value> {
        let l = last.first().filter(|l| l.pos > 0)?;
        let v = self.line(l)?;
        v["page"].is_string().then_some(v)
    }
}

// --- the site's pages ------------------------------------------------------------------------

/// `GET /auth/recent`: `{"on", "columns", "tracks"}` — as the favourites' list, each with `at`
/// (when), `left` (seconds from its start, 0: from the start) and `page` (the list it goes on in).
async fn list(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Result<Response, StatusCode> {
    let (auth, _, viewer) = asking(&app, &headers).await?;
    let on = auth.db.keeps_history(viewer.0).await.map_err(away)?;
    let all = auth.db.recent(viewer.0, i64::MAX).await.map_err(away)?;
    let seen = Seen::by(&app, viewer)?;
    let tracks: Vec<Value> = all.iter().filter_map(|l| seen.line(l)).collect();
    Ok(own(
        &json!({"on": on, "columns": COLUMNS, "tracks": tracks}),
    ))
}

/// `POST /auth/recent` `{"id", "at", "ended", "first", "from", "csrf"}`: 204.
async fn heard(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<StatusCode, StatusCode> {
    let (auth, session, viewer) = asking(&app, &headers).await?;
    let said: Said = body(&bytes).ok_or(StatusCode::BAD_REQUEST)?;
    if !auth.form_ok(&headers, &session, &said.csrf) {
        return Err(StatusCode::FORBIDDEN);
    }
    note(&app, viewer, said).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /auth/recent/forget` `{"id", "csrf"}` (no `id`: all): 204.
async fn forget(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<StatusCode, StatusCode> {
    let (auth, session, viewer) = asking(&app, &headers).await?;
    let f: Forget = body(&bytes).ok_or(StatusCode::BAD_REQUEST)?;
    if !auth.form_ok(&headers, &session, &f.csrf) {
        return Err(StatusCode::FORBIDDEN);
    }
    let done = auth.db.forget(viewer.0, f.id.as_deref()).await;
    done.map(|()| StatusCode::NO_CONTENT).map_err(away)
}

/// `POST /auth/recent/keep` `{"on", "csrf"}`: 204; off — what was kept goes.
async fn keep(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<StatusCode, StatusCode> {
    let (auth, session, viewer) = asking(&app, &headers).await?;
    let k: Keep = body(&bytes).ok_or(StatusCode::BAD_REQUEST)?;
    if !auth.form_ok(&headers, &session, &k.csrf) {
        return Err(StatusCode::FORBIDDEN);
    }
    let done = auth.db.set_history(viewer.0, k.on).await;
    done.map(|()| StatusCode::NO_CONTENT).map_err(away)
}

// --- the app ---------------------------------------------------------------------------------

fn bad() -> Response {
    error(StatusCode::BAD_REQUEST, "invalid_request")
}

/// `GET /api/v1/recent`: `{"on", "tracks"}`, each as the catalog gives it, with `listened`
/// (when), `left` and `place` (`section`, `what`, `slug`, `title` of the list to go on in).
async fn api_list(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let (auth, viewer) = device(&app, &headers, &method, &uri).await?;
    let on = auth.db.keeps_history(viewer.0).await.map_err(unavailable)?;
    let all = auth.db.recent(viewer.0, i64::MAX).await;
    let all = all.map_err(unavailable)?;
    let seen = Seen::by(&app, viewer).map_err(refused)?;
    let tracks: Vec<Value> = all
        .iter()
        .filter_map(|l| {
            let mut v = match seen.found(&l.track) {
                Found::There(folder, e) => {
                    let mut v = api::track_alone(folder, &e);
                    let place = seen.place(&l.place, folder, &e);
                    v["place"] = json!(place.map(|p| json!({"section": p.section,
                        "what": p.what, "slug": p.slug, "title": p.title})));
                    v["left"] = json!(l.pos);
                    v
                }
                Found::Gone => json!({"id": l.track.id, "title": l.track.title,
                    "artist": l.track.artist, "gone": true}),
                Found::Closed => return None,
            };
            v["listened"] = json!(l.track.at);
            Some(v)
        })
        .collect();
    Ok(own(&json!({"on": on, "tracks": tracks})))
}

/// `POST /api/v1/recent` `{"id", "at", "ended", "first", "from"}`: 204.
async fn api_heard(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<StatusCode, Response> {
    let (_, viewer) = device(&app, &headers, &method, &uri).await?;
    let said = body(&bytes).ok_or_else(bad)?;
    match note(&app, viewer, said).await {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(StatusCode::BAD_REQUEST) => Err(bad()),
        Err(status) => Err(refused(status)),
    }
}

/// `POST /api/v1/recent/forget` `{"id"}` (no `id`: all): 204.
async fn api_forget(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<StatusCode, Response> {
    let (auth, viewer) = device(&app, &headers, &method, &uri).await?;
    let f: Forget = body(&bytes).ok_or_else(bad)?;
    let done = auth.db.forget(viewer.0, f.id.as_deref()).await;
    done.map(|()| StatusCode::NO_CONTENT).map_err(unavailable)
}

/// `POST /api/v1/recent/keep` `{"on"}`: 204.
async fn api_keep(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<StatusCode, Response> {
    let (auth, viewer) = device(&app, &headers, &method, &uri).await?;
    let k: Keep = body(&bytes).ok_or_else(bad)?;
    let done = auth.db.set_history(viewer.0, k.on).await;
    done.map(|()| StatusCode::NO_CONTENT).map_err(unavailable)
}
