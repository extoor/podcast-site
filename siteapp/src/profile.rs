//! The user's own profile in the API (`docs/api.md`): what `/account` shows, for the site's
//! app — the nickname, the passkeys, the browsers and the apps signed in, and the same
//! changes. Every request needs the device's token and proof; every change answers with the
//! profile as it is after it. Only the user's own rows are ever read or changed.

use crate::api::{Made, error};
use crate::auth::{self, Auth, Client};
use crate::db::{Device, NickError};
use crate::routes::App;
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
        .route(&at("/passkeys/delete"), post(delete_passkey))
        .route(&at("/sessions/end"), post(end_session))
        .route(&at("/sessions/end-all"), post(end_sessions))
        .route(&at("/devices/revoke"), post(revoke_device))
}

/// The signed-in device of a request; 401 without a token, 404 on a site without sign-in.
fn asking<'a>(
    app: &'a App,
    headers: &HeaderMap,
    method: &Method,
    uri: &Uri,
) -> Result<(&'a Auth, Device), Response> {
    match crate::device::caller(app, headers, method, uri)? {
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

fn broken(e: anyhow::Error) -> Response {
    qlog::error!("профиль: {e:#}");
    error(StatusCode::INTERNAL_SERVER_ERROR, "unavailable")
}

/// The profile as the database has it now.
fn answer(auth: &Auth, device: &Device) -> Response {
    let made = (|| {
        let id = device.user.id;
        // read again: a change may have just been made
        let user = auth.db.user(id)?.unwrap_or_else(|| device.user.clone());
        let passkeys: Vec<_> = auth
            .db
            .passkeys(id)?
            .into_iter()
            .map(|p| {
                json!({"id": p.id, "name": p.name, "created": p.created,
                       "used": (p.last_used > 0).then_some(p.last_used)})
            })
            .collect();
        let sessions: Vec<_> = auth
            .db
            .user_sessions(id, auth::now(), "")?
            .into_iter()
            .map(|s| {
                json!({"id": s.id, "name": ui::device(&s.agent), "ip": s.ip,
                       "created": s.created, "used": s.last_seen})
            })
            .collect();
        let devices: Vec<_> = auth
            .db
            .devices(id)?
            .into_iter()
            .map(|d| {
                json!({"id": d.id, "name": d.name, "ip": d.ip, "created": d.created,
                       "used": d.last_seen, "current": d.id == device.id})
            })
            .collect();
        anyhow::Ok(Made::of(&json!({
            "name": user.shown_name(),
            "nick": user.nick,
            "google_name": user.name,
            "email": user.email,
            "admin": auth.is_admin(&user.email),
            "created": user.created,
            "passkeys": passkeys,
            "sessions": sessions,
            "devices": devices,
        })))
    })();
    match made {
        Ok(m) => {
            let mut r = crate::api::Json(m.body).into_response();
            r.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Err(e) => broken(e),
    }
}

/// A change made: noted in the log (who and what, no values), then the profile.
fn changed(auth: &Auth, device: &Device, what: &str) -> Response {
    qlog::info!(
        "профиль: #{} {} из приложения «{}»: {what}",
        device.user.id,
        device.user.shown_name(),
        device.name
    );
    answer(auth, device)
}

/// `GET /api/v1/profile`.
async fn profile(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match asking(&app, &headers, &method, &uri) {
        Ok((auth, device)) => answer(auth, &device),
        Err(r) => r,
    }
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
) -> Response {
    let done = asking(&app, &headers, &method, &uri).and_then(|(auth, device)| {
        let n: Nick = body(&bytes)?;
        match auth.db.set_nick(device.user.id, &n.nick) {
            Ok(Ok(())) => Ok(changed(auth, &device, "ник изменён")),
            Ok(Err(NickError::Invalid)) => Err(error(StatusCode::BAD_REQUEST, "invalid_nick")),
            Ok(Err(NickError::Taken)) => Err(error(StatusCode::CONFLICT, "nick_taken")),
            Err(e) => Err(broken(e)),
        }
    });
    done.unwrap_or_else(|r| r)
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
) -> Response {
    let done = asking(&app, &headers, &method, &uri).and_then(|(auth, device)| {
        let row: Row = body(&bytes)?;
        auth.db
            .delete_passkey(device.user.id, row.id)
            .map_err(broken)?;
        Ok(changed(auth, &device, "passkey удалён"))
    });
    done.unwrap_or_else(|r| r)
}

/// `POST /api/v1/profile/sessions/end` `{"id"}`: a browser signed out.
async fn end_session(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let done = asking(&app, &headers, &method, &uri).and_then(|(auth, device)| {
        let row: Row = body(&bytes)?;
        auth.db
            .end_user_session(device.user.id, row.id)
            .map_err(broken)?;
        Ok(changed(auth, &device, "сеанс завершён"))
    });
    done.unwrap_or_else(|r| r)
}

/// `POST /api/v1/profile/sessions/end-all`: every browser signed out; the apps stay.
async fn end_sessions(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let done = asking(&app, &headers, &method, &uri).and_then(|(auth, device)| {
        auth.end_sessions(&device.user, "", &Client::of(&headers))
            .map_err(broken)?;
        Ok(changed(auth, &device, "сеансы завершены"))
    });
    done.unwrap_or_else(|r| r)
}

/// `POST /api/v1/profile/devices/revoke` `{"id"}`: another app signed out; this one signs
/// out by `/auth/logout` (400 here).
async fn revoke_device(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let done = asking(&app, &headers, &method, &uri).and_then(|(auth, device)| {
        let row: Row = body(&bytes)?;
        if row.id == device.id {
            return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
        }
        auth.revoke_device(&device.user, row.id, &Client::of(&headers))
            .map_err(broken)?;
        Ok(changed(auth, &device, "приложение отозвано"))
    });
    done.unwrap_or_else(|r| r)
}
