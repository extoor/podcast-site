//! The user's own profile in the API (`docs/api.md`): what `/account` shows, for the site's
//! app — the nickname, the sections, the passkeys, the browsers and the apps signed in, and the same
//! changes. Every request needs the device's token and proof; every change answers with the
//! profile as it is after it. Only the user's own rows are ever read or changed.

use crate::api::{Made, error};
use crate::auth::{self, Auth, Client};
use crate::db::{Device, NickError};
use crate::device::unavailable;
use crate::routes::{App, sections_of};
use crate::ui;
use axum::Router;
use axum::extract::State as Shared;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use bytes::Bytes;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::sync::Arc;

/// The routes, under the API's prefix.
pub fn router() -> Router<Arc<App>> {
    let at = |path: &str| format!("{}/profile{path}", crate::api::PREFIX);
    Router::new()
        .route(&at(""), get(profile))
        .route(&at("/nick"), post(nick))
        .route(&at("/sections"), post(section))
        .route(&at("/passkeys/delete"), post(delete_passkey))
        .route(&at("/sessions/end"), post(end_session))
        .route(&at("/sessions/end-all"), post(end_sessions))
        .route(&at("/devices/revoke"), post(revoke_device))
}

/// The signed-in device of a request; 401 without a token, 404 on a site without sign-in.
async fn asking<'a>(
    app: &'a App,
    headers: &HeaderMap,
    method: &Method,
    uri: &Uri,
) -> Result<(&'a Auth, Device), Response> {
    match crate::device::caller(app, headers, method, uri).await? {
        Some((_, device)) => app
            .auth
            .as_deref()
            .map(|a| (a, device))
            .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found")),
        None => Err(error(StatusCode::UNAUTHORIZED, "invalid_token")),
    }
}

/// The body of a change: small, exactly the fields asked for.
fn body<T: DeserializeOwned>(bytes: &Bytes) -> Result<T, Response> {
    (bytes.len() <= 4096)
        .then(|| serde_json::from_slice(bytes).ok())
        .flatten()
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "invalid_request"))
}

/// The profile as the database has it now.
async fn answer(app: &App, auth: &Auth, device: &Device) -> Result<Response, Response> {
    let made = async {
        let id = device.user.id;
        // read again: a change may have just been made
        let user = auth
            .db
            .user(id)
            .await?
            .unwrap_or_else(|| device.user.clone());
        let passkeys: Vec<_> = auth
            .db
            .passkeys(id)
            .await?
            .into_iter()
            .map(|p| {
                json!({"id": p.id, "name": p.name, "created": p.created,
                       "used": (p.last_used > 0).then_some(p.last_used)})
            })
            .collect();
        let sessions: Vec<_> = auth
            .db
            .user_sessions(id, auth::now(), "")
            .await?
            .into_iter()
            .map(|s| {
                json!({"id": s.id, "name": ui::device(&s.agent), "ip": s.ip,
                       "created": s.created, "used": s.last_seen})
            })
            .collect();
        let devices: Vec<_> = auth
            .db
            .devices(id)
            .await?
            .into_iter()
            .map(|d| {
                json!({"id": d.id, "name": d.name, "ip": d.ip, "created": d.created,
                       "used": d.last_seen, "current": d.id == device.id})
            })
            .collect();
        let admin = auth.is_admin(&user.email);
        // the app has none of the visitor's own files (LOCAL)
        let sections: Vec<_> = sections_of(app, &user, admin)
            .into_iter()
            .filter(|d| !d.local)
            .map(|d| json!({"id": d.id, "label": d.label, "hidden": user.hidden.contains(&d.id)}))
            .collect();
        anyhow::Ok(Made::of(&json!({
            "name": user.shown_name(),
            "nick": user.nick,
            "google_name": user.name,
            "email": user.email,
            "admin": admin,
            "created": user.created,
            "sections": sections,
            "passkeys": passkeys,
            "sessions": sessions,
            "devices": devices,
        })))
    };
    let made: Made = made.await.map_err(unavailable)?;
    let mut r = crate::api::Json(made.body).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}

/// A change made: noted in the log (who and what, no values), then the profile.
async fn changed(
    app: &App,
    auth: &Auth,
    device: &Device,
    what: &str,
) -> Result<Response, Response> {
    qlog::info!(
        "профиль: #{} {} из приложения «{}»: {what}",
        device.user.id,
        device.user.shown_name(),
        device.name
    );
    answer(app, auth, device).await
}

/// `GET /api/v1/profile`.
async fn profile(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    answer(&app, auth, &device).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nick {
    nick: String,
}

/// `POST /api/v1/profile/nick` `{"nick"}` (empty: none): 400 `invalid_nick`, 409 `nick_taken`.
async fn nick(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    let n: Nick = body(&bytes)?;
    match auth.db.set_nick(device.user.id, &n.nick).await {
        Ok(Ok(())) => changed(&app, auth, &device, "ник изменён").await,
        Ok(Err(NickError::Invalid)) => Err(error(StatusCode::BAD_REQUEST, "invalid_nick")),
        Ok(Err(NickError::Taken)) => Err(error(StatusCode::CONFLICT, "nick_taken")),
        Err(e) => Err(unavailable(e)),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shown {
    id: String,
    hidden: bool,
}

/// `POST /api/v1/profile/sections` `{"id", "hidden"}`: a section out of the user's lists, or
/// back in them; 400 `invalid_request` for one that is not in the profile.
async fn section(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    let s: Shown = body(&bytes)?;
    let user = &device.user;
    let theirs = sections_of(&app, user, auth.is_admin(&user.email));
    if !theirs.iter().any(|d| d.id == s.id) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let one: &[&str] = &[&s.id];
    let (hide, show) = if s.hidden {
        (one, &[][..])
    } else {
        (&[][..], one)
    };
    auth.db
        .set_hidden(user.id, hide, show)
        .await
        .map_err(unavailable)?;
    changed(&app, auth, &device, "разделы изменены").await
}

/// A row of the user's, as the profile named it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: i64,
}

/// `POST /api/v1/profile/passkeys/delete` `{"id"}`.
async fn delete_passkey(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    let row: Row = body(&bytes)?;
    auth.db
        .delete_passkey(device.user.id, row.id)
        .await
        .map_err(unavailable)?;
    changed(&app, auth, &device, "passkey удалён").await
}

/// `POST /api/v1/profile/sessions/end` `{"id"}`: a browser signed out.
async fn end_session(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    let row: Row = body(&bytes)?;
    auth.db
        .end_user_session(device.user.id, row.id)
        .await
        .map_err(unavailable)?;
    changed(&app, auth, &device, "сеанс завершён").await
}

/// `POST /api/v1/profile/sessions/end-all`: every browser signed out; the apps stay.
async fn end_sessions(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    auth.end_sessions(&device.user, "", &Client::of(&headers))
        .await
        .map_err(unavailable)?;
    changed(&app, auth, &device, "сеансы завершены").await
}

/// `POST /api/v1/profile/devices/revoke` `{"id"}`: another app signed out; this one signs
/// out by `/auth/logout` (400 here).
async fn revoke_device(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, Response> {
    let (auth, device) = asking(&app, &headers, &method, &uri).await?;
    let row: Row = body(&bytes)?;
    if row.id == device.id {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    auth.revoke_device(&device.user, row.id, &Client::of(&headers))
        .await
        .map_err(unavailable)?;
    changed(&app, auth, &device, "приложение отозвано").await
}
