//! The site's app (Quasar Player) signs in the way OAuth 2.0 asks of native apps (RFC 8252):
//! in the phone's browser, on this site, with PKCE (RFC 7636), and its tokens are bound to
//! a key of the phone (DPoP, RFC 9449, `dpop`).
//!
//! 1. The app opens `/app/allow/<app id>/<challenge>/<state>` in a browser tab: a page of its
//!    own (`signin`). The visitor signs in there with Google or a passkey, or goes on as who
//!    the browser is signed in as (a form of this site, with the session's CSRF token).
//! 2. The page then goes to `<app id>:/signed-in/<code>/<state>` (a private-use
//!    scheme, RFC 8252 §7.1: the app's own id, from [`APPS`]); the code lives a minute and
//!    is good once, and only with the PKCE verifier the app kept.
//! 3. `POST /api/v1/auth/token` with the code, the verifier and a DPoP proof: the device is
//!    stored (its user, its key, a name) and gets an access token (`ACCESS_LIFE`) and a
//!    refresh token (`REFRESH_LIFE`, from its last use). Each API request then carries the
//!    access token and a proof signed by the same key; a refresh replaces both tokens.
//!
//! Tokens are random (32 bytes); the database keeps only their SHA-256. A device is revoked
//! from the profile, by the app's own sign-out, when its user is blocked (refused at once),
//! or when a refresh token is used again after it was replaced (`GRACE`): a stolen one.

use crate::auth::{self, Auth, Client, sha256_hex};
use crate::db::{Device, Event, Refresh, Tokens};
use crate::dpop;
use crate::routes::{App, back, message, see_other};
use crate::signin::{self, Wrong};
use crate::ui::{self, esc};
use axum::extract::{Form, Path, State as Shared};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The app's ids (its Android package names): the only schemes a sign-in returns to.
pub const APPS: &[(&str, bool)] = &[
    ("io.github.extoor.quasar", false),
    ("io.github.extoor.quasar.beta", true),
];

/// How long an access token lives.
pub const ACCESS_LIFE: i64 = 10 * 60;
/// How long a refresh token lives after its last use.
pub const REFRESH_LIFE: i64 = 30 * 24 * 3600;
/// How long an allowed sign-in waits for the app.
pub const CODE_LIFE: i64 = 60;
/// A refresh token just replaced, used again within this time (the answer with the new
/// pair was lost): a new pair; later — the device is revoked.
pub const GRACE: i64 = 60;

/// Requests one device may make in a minute (the API; the files go by signed links).
const PER_MINUTE: u32 = 600;

/// The app's id, if it is one of ours: with whether it is the beta build.
fn app_of(id: &str) -> Option<(&'static str, bool)> {
    APPS.iter().find(|(a, _)| *a == id).copied()
}

/// base64url of 43 characters: an S256 PKCE challenge (and the shape of a verifier's
/// shortest form).
fn challenge_shape(s: &str) -> bool {
    s.len() == 43
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The app's state: 16 to 64 characters of base64url.
fn state_shape(s: &str) -> bool {
    (16..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A PKCE verifier (RFC 7636 §4.1): 43–128 of `[A-Za-z0-9-._~]`.
fn verifier_shape(s: &str) -> bool {
    (43..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
}

/// The S256 challenge of a verifier.
fn s256(verifier: &str) -> String {
    use base64::Engine as _;
    use sha2::Digest as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()))
}

/// A device's name as the app gives it: printable, trimmed, up to 64 characters.
fn clean_name(raw: &str) -> String {
    let name: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        "Android".into()
    } else {
        name
    }
}

/// What the device part shares: the proofs seen lately, the requests of each device.
#[derive(Default)]
pub struct Devices {
    pub seen: dpop::Seen,
    rate: Mutex<HashMap<i64, (i64, u32)>>,
}

impl Devices {
    /// Whether a device may make one more request this minute.
    fn allowed(&self, id: i64, now: i64) -> bool {
        let mut rate = self.rate.lock().unwrap_or_else(|e| e.into_inner());
        let minute = now / 60;
        if rate.len() > 10_000 {
            rate.retain(|_, (m, _)| *m == minute);
        }
        let (m, n) = rate.entry(id).or_insert((minute, 0));
        if *m != minute {
            (*m, *n) = (minute, 0);
        }
        *n += 1;
        *n <= PER_MINUTE
    }
}

/// An API error (`api::error`), with the DPoP challenge where a token or proof failed.
fn refused(status: StatusCode, code: &'static str) -> Response {
    let mut r = crate::api::error(status, code);
    if status == StatusCode::UNAUTHORIZED {
        let v = format!(r#"DPoP algs="ES256", error="{code}""#);
        if let Ok(v) = HeaderValue::from_str(&v) {
            r.headers_mut().insert(header::WWW_AUTHENTICATE, v);
        }
    }
    r
}

/// The database did not answer: 503, asked again later with the same token.
pub(crate) fn unavailable(e: anyhow::Error) -> Response {
    crate::api::error(crate::private::away(e), "unavailable")
}

/// A new pair of tokens: the values for the app, the hashes for the database.
fn new_tokens(now: i64) -> anyhow::Result<(String, String, Tokens)> {
    let access = auth::random(32)?;
    let refresh = auth::random(32)?;
    let t = Tokens {
        access_hash: sha256_hex(&access),
        access_until: now + ACCESS_LIFE,
        refresh_hash: sha256_hex(&refresh),
        refresh_until: now + REFRESH_LIFE,
    };
    Ok((access, refresh, t))
}

fn tokens_answer(access: &str, refresh: &str, t: &Tokens) -> Response {
    let mut r = axum::Json(json!({
        "token_type": "DPoP",
        "access": access,
        "access_until": t.access_until,
        "refresh": refresh,
        "refresh_until": t.refresh_until,
    }))
    .into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// The proof of a request, checked: method and URL as the public site has them.
fn proof(
    auth: &Auth,
    devices: &Devices,
    headers: &HeaderMap,
    method: &Method,
    uri: &Uri,
    token: Option<&str>,
) -> Result<dpop::Proof, Response> {
    let bad = || refused(StatusCode::UNAUTHORIZED, "invalid_dpop_proof");
    let mut all = headers.get_all("dpop").iter();
    let (Some(p), None) = (all.next(), all.next()) else {
        return Err(bad());
    };
    let p = p.to_str().map_err(|_| bad())?;
    let htu = format!("{}{}", auth.origin, uri.path());
    dpop::check(p, method.as_str(), &htu, token, auth::now(), &devices.seen).map_err(|e| {
        qlog::debug!(
            "приложение: доказательство DPoP не принято ({e:?}), {}",
            uri.path()
        );
        bad()
    })
}

/// Who asks the API: the device's user (id, administrator), or `None` without a token (the
/// open sections only). A token that does not hold — 401, never the open sections instead;
/// one that cannot be checked now — 503, so the app stays signed in.
pub async fn viewer(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    uri: &Uri,
) -> Result<Option<Viewer>, Response> {
    Ok(caller(app, headers, method, uri).await?.map(|(v, _)| v))
}

/// A signed-in viewer: the user's id and whether an administrator.
pub type Viewer = (i64, bool);

/// [`viewer`] with the device.
pub async fn caller(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    uri: &Uri,
) -> Result<Option<(Viewer, Device)>, Response> {
    let Some(value) = headers.get(header::AUTHORIZATION) else {
        return Ok(None);
    };
    let (Some(auth), Some(devices)) = (app.auth.as_ref(), app.devices.as_ref()) else {
        return Err(refused(StatusCode::UNAUTHORIZED, "invalid_token"));
    };
    let token = value
        .to_str()
        .ok()
        .and_then(|v| v.strip_prefix("DPoP "))
        .filter(|t| !t.is_empty() && t.len() <= 64)
        .ok_or_else(|| refused(StatusCode::UNAUTHORIZED, "invalid_token"))?;
    let now = auth::now();
    let device = auth
        .db
        .device_by_access(&sha256_hex(token), now)
        .await
        .map_err(unavailable)?
        .ok_or_else(|| refused(StatusCode::UNAUTHORIZED, "invalid_token"))?;
    let p = proof(auth, devices, headers, method, uri, Some(token))?;
    if p.jkt != device.jkt {
        qlog::warn!(
            "приложение: токен устройства {} пришёл с чужим ключом",
            device.id
        );
        return Err(refused(StatusCode::UNAUTHORIZED, "invalid_token"));
    }
    if !devices.allowed(device.id, now) {
        let mut r = crate::api::error(StatusCode::TOO_MANY_REQUESTS, "slow_down");
        r.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
        return Err(r);
    }
    seen(auth, &device, headers, now).await;
    Ok(Some((
        (device.user.id, auth.is_admin(&device.user.email)),
        device,
    )))
}

/// A device used now: its address and app noted (not on every request: once a minute).
async fn seen(auth: &Auth, device: &Device, headers: &HeaderMap, now: i64) {
    let c = Client::of(headers);
    if (now - device.last_seen >= 60 || c.ip != device.ip || c.agent != device.agent)
        && let Err(e) = auth.db.touch_device(device.id, now, &c.ip, &c.agent).await
    {
        qlog::error!("приложение: устройства: {e:#}");
    }
}

/// A sign-in the app asks for: its build, the PKCE challenge, its state.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    id: &'static str,
    pub beta: bool,
    challenge: String,
    state: String,
}

/// What a sign-in at Google begun on the app's page comes back to (`auth::Login`): not a
/// path, so no page of the site can ask for it by its own address.
const AFTER: &str = "app:";

impl Asked {
    fn of(id: &str, challenge: &str, state: &str) -> Option<Self> {
        let (id, beta) = app_of(id)?;
        (challenge_shape(challenge) && state_shape(state)).then(|| Self {
            id,
            beta,
            challenge: challenge.to_owned(),
            state: state.to_owned(),
        })
    }

    /// The sign-in a stored return names, if it is the app's.
    pub fn after(return_to: &str) -> Option<Self> {
        let mut parts = return_to.strip_prefix(AFTER)?.split('/');
        let asked = Self::of(parts.next()?, parts.next()?, parts.next()?)?;
        parts.next().is_none().then_some(asked)
    }

    /// The address of its page.
    pub fn path(&self) -> String {
        format!("/app/allow/{}/{}/{}", self.id, self.challenge, self.state)
    }

    /// The hidden fields of the page's forms.
    pub fn fields(&self) -> [(&'static str, &str); 3] {
        [
            ("app", self.id),
            ("challenge", &self.challenge),
            ("state", &self.state),
        ]
    }

    /// The way back to the app, by its own scheme: `signed-in` with a code, or `cancelled`.
    pub fn back(&self, how: &str, code: Option<&str>) -> String {
        let code = code.map(|c| format!("{c}/")).unwrap_or_default();
        format!("{}:/{how}/{code}{}", self.id, self.state)
    }
}

/// The app's sign-in page, for whoever the browser is signed in as.
pub async fn page(app: &App, headers: &HeaderMap, asked: &Asked, wrong: Option<Wrong>) -> Response {
    let Some(auth) = app.auth.as_ref() else {
        return crate::routes::not_found();
    };
    let (t, _) = ui::language(headers, None);
    let (session, wrong) = match auth.session(headers).await {
        Ok(s) => (s.map(|(s, _)| s), wrong),
        Err(e) => {
            qlog::warn!("приложение: вход: {e:#}");
            (None, Some(Wrong::Busy))
        }
    };
    let who = session.as_ref().map(|s| signin::Who {
        name: s.user.shown_name(),
        email: &s.user.email,
        csrf: &s.csrf,
    });
    signin::ask(t, crate::routes::fonts(app).as_deref(), asked, who, wrong)
}

/// `GET /app/allow/<app id>/<challenge>/<state>`: the app's sign-in page.
pub async fn ask(
    Shared(app): Shared<Arc<App>>,
    Path((id, challenge, state)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    match Asked::of(&id, &challenge, &state) {
        Some(asked) => page(&app, &headers, &asked, None).await,
        None => crate::routes::not_found(),
    }
}

#[derive(Deserialize)]
pub struct AllowForm {
    #[serde(default)]
    csrf: String,
    app: String,
    challenge: String,
    state: String,
}

/// `POST /app/google`: the visitor signs in with Google on the app's page, and with that
/// lets the app in. From this site's page only: another site cannot start it.
pub async fn google(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<AllowForm>,
) -> Response {
    let (Some(auth), Some(asked)) = (app.auth.clone(), Asked::of(&f.app, &f.challenge, &f.state))
    else {
        return crate::routes::not_found();
    };
    if !auth.same_origin(&headers) {
        return page(&app, &headers, &asked, Some(Wrong::Failed)).await;
    }
    let to = format!("{AFTER}{}/{}/{}", asked.id, asked.challenge, asked.state);
    match auth.start_for(to).await {
        Ok((url, cookie)) => see_other(&url, &[cookie]),
        Err(e) => {
            qlog::error!("приложение: вход: {e:#}");
            page(&app, &headers, &asked, Some(Wrong::Busy)).await
        }
    }
}

/// `POST /app/allow`: the visitor signed in on the site lets the app in.
pub async fn allow(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<AllowForm>,
) -> Response {
    let (Some(auth), Some(asked)) = (app.auth.clone(), Asked::of(&f.app, &f.challenge, &f.state))
    else {
        return crate::routes::not_found();
    };
    match auth.session(&headers).await {
        Ok(Some((s, _))) if auth.form_ok(&headers, &s, &f.csrf) => {
            finished(&app, &headers, &asked, s.user.id).await
        }
        // a page left open: another session since, or none — the page again, as it is now
        _ => page(&app, &headers, &asked, Some(Wrong::Failed)).await,
    }
}

/// The user let the app in: the page that goes back to it with a code.
pub async fn finished(app: &App, headers: &HeaderMap, asked: &Asked, user: i64) -> Response {
    let Some(auth) = app.auth.as_ref() else {
        return crate::routes::not_found();
    };
    let now = auth::now();
    let made = async {
        let code = auth::random(32)?;
        let kept = (auth.db)
            .add_app_code(
                &sha256_hex(&code),
                user,
                &asked.challenge,
                now,
                now + CODE_LIFE,
            )
            .await?;
        anyhow::ensure!(kept, "слишком много разрешённых входов");
        Ok(code)
    };
    match made.await {
        Ok(code) => {
            let (t, _) = ui::language(headers, None);
            signin::done(t, crate::routes::fonts(app).as_deref(), asked, &code)
        }
        Err(e) => {
            qlog::error!("приложение: {e:#}");
            page(app, headers, asked, Some(Wrong::Busy)).await
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "grant", rename_all = "lowercase", deny_unknown_fields)]
enum Grant {
    Code {
        code: String,
        verifier: String,
        #[serde(default)]
        device: String,
    },
    Refresh {
        refresh: String,
    },
}

/// Bodies of the token endpoint at most.
const MAX_BODY: usize = 16 * 1024;

/// `POST /api/v1/auth/token`: a code for the first pair, a refresh token for the next.
pub async fn token(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let (Some(auth), Some(devices)) = (app.auth.clone(), app.devices.clone()) else {
        return crate::api::error(StatusCode::NOT_FOUND, "not_found");
    };
    if body.len() > MAX_BODY {
        return crate::api::error(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
    }
    let Ok(grant) = serde_json::from_slice::<Grant>(&body) else {
        return crate::api::error(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let p = match proof(&auth, &devices, &headers, &method, &uri, None) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let now = auth::now();
    let client = Client::of(&headers);
    let invalid = || crate::api::error(StatusCode::BAD_REQUEST, "invalid_grant");
    let failed = |e: anyhow::Error| {
        qlog::error!("приложение: {e:#}");
        crate::api::error(StatusCode::SERVICE_UNAVAILABLE, "unavailable")
    };
    match grant {
        Grant::Code {
            code,
            verifier,
            device,
        } => {
            if code.len() > 64 || !verifier_shape(&verifier) {
                return invalid();
            }
            let taken = match auth.db.take_app_code(&sha256_hex(&code), now).await {
                Ok(t) => t,
                Err(e) => return failed(e),
            };
            let Some((user_id, challenge)) = taken else {
                return invalid();
            };
            if !auth::constant_eq(s256(&verifier).as_bytes(), challenge.as_bytes()) {
                qlog::warn!("приложение: код входа с чужим PKCE ({})", client.ip);
                return invalid();
            }
            let user = match auth.db.user(user_id).await {
                Ok(Some(u)) if !u.blocked => u,
                Ok(_) => return invalid(),
                Err(e) => return failed(e),
            };
            let (access, refresh, t) = match new_tokens(now) {
                Ok(v) => v,
                Err(e) => return failed(e),
            };
            let name = clean_name(&device);
            let link_key = match auth::random(32) {
                Ok(k) => k,
                Err(e) => return failed(e),
            };
            let added = (auth.db)
                .add_device(
                    user.id,
                    &name,
                    &p.jkt,
                    &p.point,
                    &link_key,
                    &t,
                    now,
                    &client.ip,
                    &client.agent,
                )
                .await;
            let id = match added {
                Ok(id) => id,
                Err(e) => return failed(e),
            };
            qlog::info!("приложение: вошло устройство {id} пользователя {}", user.id);
            auth.log(
                Event::In,
                Some(&user),
                &format!("приложение: {name}"),
                &client,
            )
            .await;
            tokens_answer(&access, &refresh, &t)
        }
        Grant::Refresh { refresh } => {
            if refresh.len() > 64 {
                return invalid();
            }
            let hash = sha256_hex(&refresh);
            let device = match auth.db.device_by_refresh(&hash, now).await {
                Ok(Refresh::Current(d)) => d,
                Ok(Refresh::Previous(d, at)) if now - at <= GRACE && d.jkt == p.jkt => d,
                Ok(Refresh::Previous(d, _)) => {
                    // a replaced refresh token again, later or with another key: taken
                    // from the app — the device goes
                    if let Err(e) = auth.db.revoke_device(d.id, None).await {
                        return failed(e);
                    }
                    qlog::warn!(
                        "приложение: старый токен обновления устройства {} — устройство отозвано",
                        d.id
                    );
                    auth.log(
                        Event::Failed,
                        Some(&d.user),
                        &format!("приложение: {} — повтор токена, отозвано", d.name),
                        &client,
                    )
                    .await;
                    return invalid();
                }
                Ok(Refresh::Unknown) => return invalid(),
                Err(e) => return failed(e),
            };
            if device.jkt != p.jkt {
                qlog::warn!(
                    "приложение: токен обновления устройства {} с чужим ключом",
                    device.id
                );
                return invalid();
            }
            let (access, new_refresh, t) = match new_tokens(now) {
                Ok(v) => v,
                Err(e) => return failed(e),
            };
            if let Err(e) = auth.db.rotate_device(device.id, &t, &hash, now).await {
                return failed(e);
            }
            seen(&auth, &device, &headers, now).await;
            qlog::debug!("приложение: устройство {} обновило токены", device.id);
            tokens_answer(&access, &new_refresh, &t)
        }
    }
}

/// `POST /api/v1/auth/logout`: the app signs its device out.
pub async fn logout(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let (Some(auth), Some(devices)) = (app.auth.clone(), app.devices.clone()) else {
        return crate::api::error(StatusCode::NOT_FOUND, "not_found");
    };
    let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("DPoP "))
        .filter(|t| t.len() <= 64)
    else {
        return refused(StatusCode::UNAUTHORIZED, "invalid_token");
    };
    let now = auth::now();
    let device = match auth.db.device_by_access(&sha256_hex(token), now).await {
        Ok(Some(d)) => d,
        Ok(None) => return refused(StatusCode::UNAUTHORIZED, "invalid_token"),
        Err(e) => return unavailable(e),
    };
    match proof(&auth, &devices, &headers, &method, &uri, Some(token)) {
        Ok(p) if p.jkt == device.jkt => {}
        Ok(_) => return refused(StatusCode::UNAUTHORIZED, "invalid_token"),
        Err(r) => return r,
    }
    if let Err(e) = auth.db.revoke_device(device.id, None).await {
        return unavailable(e);
    }
    qlog::info!("приложение: устройство {} вышло", device.id);
    auth.log(
        Event::Out,
        Some(&device.user),
        &format!("приложение: {}", device.name),
        &Client::of(&headers),
    )
    .await;
    StatusCode::NO_CONTENT.into_response()
}

/// The profile's list of the user's apps, each with a button to revoke it.
pub async fn list(
    auth: &Auth,
    user_id: i64,
    csrf: &str,
    t: &ui::Text,
    m: Option<&str>,
) -> anyhow::Result<String> {
    let a = &t.app;
    let mut rows = String::new();
    if m == Some("app-revoked") {
        rows.push_str(&format!(r#"<p class="ok">{}</p>"#, esc(a.revoked)));
    }
    let list = auth.db.devices(user_id).await?;
    for d in &list {
        rows.push_str(&format!(
            r#"<div class="pk"><span class="pk-name">{}</span><span class="dim">{}</span><span class="dim">{} {}</span><span class="dim">{} {}</span>{}</div>"#,
            esc(&d.name),
            esc(if d.ip.is_empty() { "?" } else { &d.ip }),
            esc(t.sess_since),
            ui::time(d.created),
            esc(t.sess_used),
            ui::time(d.last_seen),
            ui::button(
                "/account/apps/revoke",
                csrf,
                &[("id", &d.id.to_string())],
                a.revoke,
                "link danger",
                ""
            )
            .replacen("<form ", &format!(r#"<form data-confirm="{}" "#, esc(a.revoke_confirm)), 1),
        ));
    }
    if list.is_empty() {
        rows.push_str(&format!(r#"<p class="dim">{}</p>"#, esc(a.devices_none)));
    }
    Ok(rows)
}

#[derive(Deserialize)]
pub struct RevokeForm {
    csrf: String,
    id: i64,
}

/// `POST /account/apps/revoke`: the user signs one of their apps out.
pub async fn revoke(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<RevokeForm>,
) -> Response {
    let (auth, s) = match crate::routes::user_session(&app, &headers, "/account").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.profile, t.stale_form);
    }
    let client = Client::of(&headers);
    if let Err(e) = auth.revoke_device(&s.user, f.id, &client).await {
        return crate::routes::broken(&app, &headers, e);
    }
    back("/account", "app-revoked")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        // RFC 7636 appendix B
        assert_eq!(s256(v), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(verifier_shape(v) && challenge_shape(&s256(v)));
        assert!(!verifier_shape("short") && !verifier_shape(&"a".repeat(129)));
        assert!(!verifier_shape(&format!("{v}/")));
        assert!(!challenge_shape(
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-c="
        ));
        assert!(
            state_shape("abcdefghijklmnop")
                && !state_shape("short")
                && !state_shape("a b c d e f g h i j")
        );
        assert_eq!(
            app_of("io.github.extoor.quasar.beta"),
            Some(("io.github.extoor.quasar.beta", true))
        );
        assert!(app_of("com.example.evil").is_none() && app_of("javascript").is_none());
        assert_eq!(clean_name("  Pixel\n  8\u{7}  "), "Pixel 8");
        assert_eq!(clean_name(""), "Android");
        assert_eq!(clean_name(&"x".repeat(100)).len(), 64);
    }

    #[test]
    fn rate() {
        let d = Devices::default();
        assert!((0..PER_MINUTE).all(|_| d.allowed(1, 120)));
        assert!(!d.allowed(1, 120));
        assert!(d.allowed(2, 120));
        assert!(d.allowed(1, 180));
    }
}

/// The page's form to Google goes through a redirect, which Chrome checks as well.
#[cfg(test)]
#[test]
fn nginx_lets_the_sign_in_go_to_google() {
    let conf = include_str!("../../nginx/nginx.conf");
    let csp = conf
        .lines()
        .find(|l| l.trim_start().starts_with(r#""~^/app/""#))
        .expect("nginx.conf: no CSP for /app/");
    let form = csp.split("form-action ").nth(1).unwrap();
    assert_eq!(
        form.split(';').next(),
        Some("'self' https://accounts.google.com")
    );
    assert!(auth::AUTH_URL.starts_with("https://accounts.google.com/"));
}

/// The whole way of the app through a running server: sign-in in the browser, the token
/// endpoint, the API with and without tokens, and every refusal.
#[cfg(test)]
mod flow {
    use super::*;
    use crate::auth::Google;
    use crate::db::Db;
    use crate::dpop::tests::Phone;
    use podscan::catalog::{Access, Catalog};

    const ORIGIN: &str = "https://example.org";
    const BETA: &str = "io.github.extoor.quasar.beta";

    struct Site {
        base: String,
        app: Arc<App>,
        agent: ureq::Agent,
    }

    struct Answer {
        status: u16,
        headers: HeaderMap,
        body: String,
    }

    /// Two libraries with a picture in the folder of each.
    fn pictures() -> Vec<(String, store::Store)> {
        static AT: std::sync::LazyLock<std::path::PathBuf> = std::sync::LazyLock::new(|| {
            let root = std::env::temp_dir().join(format!("siteapp-covers-{}", std::process::id()));
            for lib in ["media", "ay"] {
                std::fs::create_dir_all(root.join(lib).join("f")).unwrap();
                let png = [b"\x89PNG", lib.as_bytes()].concat();
                std::fs::write(root.join(lib).join("f/cover.png"), png).unwrap();
            }
            root
        });
        ["media", "ay"]
            .map(|l| (format!("{l}/"), store::Store::folder(AT.join(l))))
            .into()
    }

    /// Two sections, a folder of two files in each; the second one is for the signed in.
    fn catalog() -> Catalog {
        let track = |path: &str| {
            json!({"title": "t", "size": 1, "path": path, "url": "", "tagged": true,
                   "duration_secs": 60})
        };
        let section = |id: &str, path: &str, file: &str| {
            json!({"id": id, "label": id, "banner": ["A", "B"], "path": path,
                   "all_playlist": "", "podcasts": [],
                   "folders": [{"slug": "f", "title": "F", "dir": "f", "playlist": "",
                                "total_duration_secs": 60,
                                "episodes": [track(file), track(&format!("{file}.mp3"))]}]})
        };
        serde_json::from_value(json!({
            "format_version": 5, "generated_at": 0, "base_url": "",
            "sections": [section("mp3", "", "media/f/a.mp3"),
                         section("zx", "zx/", "ay/f/b.pt3")]
        }))
        .unwrap()
    }

    impl Site {
        async fn start() -> Self {
            Self::with(crate::db::testing::fresh().await).await
        }

        async fn with(db: Db) -> Self {
            let mut defs = podscan::catalog::presets();
            defs.iter_mut().find(|d| d.id == "zx").unwrap().access = Access::SignedIn;
            let auth = Arc::new(Auth {
                db,
                known: crate::known::Known::new(
                    std::env::temp_dir()
                        .join(format!("siteapp-flow-{}.json", auth::random(9).unwrap())),
                ),
                google: Google {
                    client_id: "cid".into(),
                    client_secret: "secret".into(),
                },
                origin: ORIGIN.into(),
                admins: vec![],
            });
            auth.known.set_sections(defs);
            let catalog = catalog();
            let app = Arc::new(App {
                pages: Default::default(),
                build: std::env::temp_dir(),
                limits: Default::default(),
                usage: Default::default(),
                auth: Some(auth),
                devices: Some(Default::default()),
                covers: crate::covers::Covers::at(pictures()),
                audius: None,
                live: None,
                prometheus: None,
                live_missing: Default::default(),
                rescan: Default::default(),
                rescan_as_is: Default::default(),
                resplit: Default::default(),
                library: Default::default(),
                last: Default::default(),
            });
            let files: HashMap<String, (Vec<Arc<str>>, u64)> = [
                ("media/f/a.mp3".to_owned(), (vec![Arc::from("mp3")], 1)),
                ("ay/f/b.pt3".to_owned(), (vec![Arc::from("zx")], 1)),
                ("ay/f/b.pt3.mp3".to_owned(), (vec![Arc::from("zx")], 1)),
            ]
            .into();
            app.pages.set(crate::Published {
                sections: vec!["mp3".into(), "zx".into()],
                files: Arc::new(files),
                api: Some(Arc::new(crate::api::Snapshot::of(
                    &catalog,
                    true,
                    &sitegen::engine::Soundfont::parse_list("A.sf2=Font A").unwrap(),
                ))),
                ..Default::default()
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let router = crate::routes::router(app.clone());
            tokio::spawn(async move { axum::serve(listener, router).await });
            let agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .max_redirects(0)
                .build()
                .into();
            Self { base, app, agent }
        }

        /// The catalog with its lasting ids, put up as the builder does.
        async fn publish(&self, catalog: &mut Catalog, now: i64) {
            let mut folders: Vec<_> = (catalog.sections.iter())
                .flat_map(|s| s.folders.clone())
                .collect();
            for (f, s) in folders.iter_mut().zip(&catalog.sections) {
                f.dir = s.id.clone();
            }
            let done = self.auth().db.settle_catalog(&mut folders, now).await;
            done.unwrap();
            for (s, f) in catalog.sections.iter_mut().zip(folders) {
                s.folders = vec![f];
            }
            let files = (catalog.sections.iter())
                .flat_map(|s| {
                    let id: Arc<str> = Arc::from(s.id.as_str());
                    let all = s.folders.iter().flat_map(|f| &f.episodes);
                    all.map(move |e| (e.path.clone(), (vec![id.clone()], 1)))
                })
                .collect();
            let gopher = sitegen::gopher::Server {
                host: "example.org".into(),
                port: 70,
            };
            let renderer = sitegen::html::Renderer::new(catalog.clone(), &gopher, None);
            self.app.pages.set(crate::Published {
                sections: vec!["mp3".into(), "zx".into()],
                files: Arc::new(files),
                renderer: Some(Arc::new(renderer.unwrap())),
                ..Default::default()
            });
        }

        /// Someone signed in: the cookie, the token of the session.
        async fn sign_in(&self, who: &str) -> (String, String) {
            let (db, mail) = (&self.auth().db, format!("{who}@example.org"));
            let user = db.sign_in(who, &mail, who, auth::now()).await.unwrap();
            let set = (self.auth().open_session(user.id, &Client::default()).await).unwrap();
            let cookie = set.to_str().unwrap().split(';').next().unwrap().to_owned();
            let me = self
                .call("GET", "/auth/me", &[("cookie", cookie.clone())], "")
                .await;
            let me: serde_json::Value = serde_json::from_str(&me.body).unwrap();
            (cookie, me["csrf"].as_str().unwrap().to_owned())
        }

        fn auth(&self) -> &Auth {
            self.app.auth.as_ref().unwrap()
        }

        async fn call(
            &self,
            method: &str,
            path: &str,
            headers: &[(&str, String)],
            body: &str,
        ) -> Answer {
            let (agent, url) = (self.agent.clone(), format!("{}{path}", self.base));
            let (method, body) = (method.to_owned(), body.to_owned());
            let headers: Vec<(String, String)> = headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect();
            tokio::task::spawn_blocking(move || {
                let mut res = if method == "GET" {
                    let mut r = agent.get(&url);
                    for (k, v) in &headers {
                        r = r.header(k, v);
                    }
                    r.call().unwrap()
                } else {
                    let mut r = agent.post(&url);
                    for (k, v) in &headers {
                        r = r.header(k, v);
                    }
                    r.send(body.as_bytes()).unwrap()
                };
                Answer {
                    status: res.status().as_u16(),
                    headers: res.headers().clone(),
                    body: res.body_mut().read_to_string().unwrap_or_default(),
                }
            })
            .await
            .unwrap()
        }

        /// An API request of a device: its token and a fresh proof of `phone`.
        async fn api(&self, phone: &Phone, path: &str, token: &str) -> Answer {
            let proof = phone.proof(
                "GET",
                &format!("{ORIGIN}{path}"),
                Some(token),
                auth::now(),
                &auth::random(9).unwrap(),
            );
            self.call(
                "GET",
                path,
                &[("authorization", format!("DPoP {token}")), ("dpop", proof)],
                "",
            )
            .await
        }

        /// A change asked for by a device: a POST with its token and a fresh proof.
        async fn change(
            &self,
            phone: &Phone,
            path: &str,
            token: &str,
            body: &serde_json::Value,
        ) -> Answer {
            let proof = phone.proof(
                "POST",
                &format!("{ORIGIN}{path}"),
                Some(token),
                auth::now(),
                &auth::random(9).unwrap(),
            );
            self.call(
                "POST",
                path,
                &[("authorization", format!("DPoP {token}")), ("dpop", proof)],
                &body.to_string(),
            )
            .await
        }

        /// The browser part: a signed-in user allows the app; the code it returns with.
        async fn allow(&self, cookie: &str, challenge: &str, state: &str) -> String {
            let page = self
                .call(
                    "GET",
                    &format!("/app/allow/{BETA}/{challenge}/{state}"),
                    &[("cookie", cookie.into())],
                    "",
                )
                .await;
            assert_eq!(page.status, 200);
            let csrf = page
                .body
                .split(r#"name="csrf" value=""#)
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            let form = format!("csrf={csrf}&app={BETA}&challenge={challenge}&state={state}");
            let ok = self
                .call(
                    "POST",
                    "/app/allow",
                    &[
                        ("cookie", cookie.into()),
                        ("origin", ORIGIN.into()),
                        ("content-type", "application/x-www-form-urlencoded".into()),
                    ],
                    &form,
                )
                .await;
            assert_eq!(ok.status, 200);
            assert_eq!(ok.headers[header::REFERRER_POLICY], "no-referrer");
            assert_eq!(ok.headers[header::CACHE_CONTROL], "no-store");
            let to = ok
                .body
                .split(&format!(r#"href="{BETA}:/signed-in/"#))
                .nth(1)
                .unwrap();
            let (code, rest) = to.split_once('/').unwrap();
            assert!(rest.starts_with(&format!("{state}\"")));
            code.to_owned()
        }

        async fn token(&self, phone: &Phone, body: serde_json::Value) -> Answer {
            let proof = phone.proof(
                "POST",
                &format!("{ORIGIN}/api/v1/auth/token"),
                None,
                auth::now(),
                &auth::random(9).unwrap(),
            );
            self.call(
                "POST",
                "/api/v1/auth/token",
                &[("dpop", proof), ("content-type", "application/json".into())],
                &body.to_string(),
            )
            .await
        }
    }

    fn ids(a: &Answer) -> Vec<String> {
        let v: serde_json::Value = serde_json::from_str(&a.body).unwrap();
        v["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn google_begun_on_the_apps_page_ends_there() {
        let site = Site::start().await;
        let (challenge, state) = (s256("v"), "abcdefghijklmnopqrst");
        let form = format!("csrf=&app={BETA}&challenge={challenge}&state={state}");
        let post = |origin: &str| {
            [
                ("origin", origin.to_owned()),
                (
                    "content-type",
                    "application/x-www-form-urlencoded".to_owned(),
                ),
            ]
        };
        // from another site: not begun
        let evil = site
            .call("POST", "/app/google", &post("https://evil.example"), &form)
            .await;
        assert_eq!(evil.status, 400);
        assert!(!evil.headers.contains_key(header::SET_COOKIE));

        let go = site.call("POST", "/app/google", &post(ORIGIN), &form).await;
        assert_eq!(go.status, 303);
        let to = go.headers[header::LOCATION].to_str().unwrap();
        assert!(to.starts_with(auth::AUTH_URL));
        let login = to
            .split("&state=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        let cookie = go.headers[header::SET_COOKIE].to_str().unwrap();
        let cookie = cookie.split(';').next().unwrap().to_owned();

        // given up at Google: the app's page again, said so; not the site's message page
        let path = format!("/auth/google/callback?error=access_denied&state={login}");
        let no = site
            .call("GET", &path, &[("cookie", cookie.clone())], "")
            .await;
        assert_eq!(no.status, 200);
        assert!(no.body.contains(r#"action="/app/google""#));
        assert!(no.body.contains(ui::TEXTS[0].app.cancelled));
        // another browser (no cookie) learns nothing of it
        let other = site.call("GET", &path, &[], "").await;
        assert!(!other.body.contains("/app/google"));
    }

    #[test]
    fn where_a_sign_in_ends() {
        let (c, s) = (s256("v"), "abcdefghijklmnopqrst");
        let asked = Asked::of(BETA, &c, s).unwrap();
        assert_eq!(
            Asked::after(&format!("app:{BETA}/{c}/{s}")),
            Some(asked.clone())
        );
        for no in [
            asked.path(),
            format!("app:com.evil/{c}/{s}"),
            format!("app:{BETA}/{c}/{s}/x"),
            format!("app:{BETA}/{c}"),
        ] {
            assert_eq!(Asked::after(&no), None, "{no}");
        }
        // a page of the site cannot ask for it: `start` keeps paths only
        assert_eq!(auth::local_path(&format!("app:{BETA}/{c}/{s}")), "/");
        assert_eq!(
            asked.back("signed-in", Some("code")),
            format!("{BETA}:/signed-in/code/{s}")
        );
        assert_eq!(
            asked.back("cancelled", None),
            format!("{BETA}:/cancelled/{s}")
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_app_signs_in_and_is_refused_when_it_should_be() {
        let site = Site::start().await;
        // without a token: the open sections only, the closed one is not there
        let anon = site.call("GET", "/api/v1/sections", &[], "").await;
        assert_eq!(ids(&anon), ["mp3"]);
        let md = site.call("GET", "/api/v1/milkdrop", &[], "").await;
        let md: serde_json::Value = serde_json::from_str(&md.body).unwrap();
        assert_eq!(
            md["list"].as_array().unwrap().len(),
            sitegen::engine::STARTER.lines().count()
        );
        assert_eq!(
            md["first"],
            "quasar/extoor + Claude - spectrum cubes glow.milk"
        );
        assert_eq!(
            site.call("GET", "/api/v1/player", &[], "").await.status,
            200
        );
        let fonts = site.call("GET", "/api/v1/soundfonts", &[], "").await;
        assert_eq!(
            fonts.body,
            r#"{"list":[{"id":"A","name":"Font A","url":"/soundfonts/A.sf2"}]}"#
        );
        assert_eq!(
            site.call("GET", "/api/v1/live/1234", &[], "").await.status,
            404
        );
        assert_eq!(
            site.call("GET", "/api/v1/sections/zx", &[], "")
                .await
                .status,
            404
        );
        assert_eq!(
            site.call("GET", "/api/v1/sections/zx/folders/f", &[], "")
                .await
                .status,
            404
        );
        assert_eq!(site.call("GET", "/api/v1/me", &[], "").await.status, 401);
        // a cookie of the site is not a token
        let user = site
            .auth()
            .db
            .sign_in("sub", "u@example.org", "U", auth::now())
            .await
            .unwrap();
        let set = site
            .auth()
            .open_session(user.id, &Client::default())
            .await
            .unwrap();
        let cookie = set.to_str().unwrap().split(';').next().unwrap().to_owned();
        let with_cookie = site
            .call("GET", "/api/v1/sections", &[("cookie", cookie.clone())], "")
            .await;
        assert_eq!(ids(&with_cookie), ["mp3"]);
        // a made-up token: refused, not taken as no token
        let bad = site
            .call(
                "GET",
                "/api/v1/sections",
                &[("authorization", "DPoP nonsense".into())],
                "",
            )
            .await;
        assert_eq!(bad.status, 401);
        assert!(
            bad.headers[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains("invalid_token")
        );

        // the browser: not signed in — the page offers to
        let verifier = auth::random(48).unwrap();
        let challenge = s256(&verifier);
        let state = auth::random(16).unwrap();
        let first = site
            .call(
                "GET",
                &format!("/app/allow/{BETA}/{challenge}/{state}"),
                &[],
                "",
            )
            .await;
        assert_eq!(first.status, 200);
        assert!(first.body.contains(r#"action="/app/google""#));
        assert!(first.body.contains(r#"id="passkey""#));
        // on its own: no way into the site's pages or the admin pages but the languages'
        for part in first.body.split("href=\"").skip(1) {
            assert!(
                [
                    "/player/icon",
                    "/favicon",
                    "/icon",
                    "/lang/",
                    &format!("{BETA}:/cancelled/{state}\"")
                ]
                .iter()
                .any(|p| part.starts_with(p)),
                "{}",
                part.split('"').next().unwrap()
            );
        }
        // a scheme that is not ours, a bad challenge: nothing
        for p in [
            format!("/app/allow/com.evil/{challenge}/{state}"),
            format!("/app/allow/{BETA}/short/{state}"),
        ] {
            assert_eq!(
                site.call("GET", &p, &[("cookie", cookie.clone())], "")
                    .await
                    .status,
                404,
                "{p}"
            );
        }
        // a form from another site
        let page = site
            .call(
                "GET",
                &format!("/app/allow/{BETA}/{challenge}/{state}"),
                &[("cookie", cookie.clone())],
                "",
            )
            .await;
        // signed in to the site already: «continue as», and a passkey as well
        assert!(page.body.contains(r#"class="who""#) && page.body.contains(r#"id="passkey""#));
        let csrf = page
            .body
            .split(r#"name="csrf" value=""#)
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let forged = site
            .call(
                "POST",
                "/app/allow",
                &[
                    ("cookie", cookie.clone()),
                    ("origin", "https://evil.example".into()),
                    ("content-type", "application/x-www-form-urlencoded".into()),
                ],
                &format!("csrf={csrf}&app={BETA}&challenge={challenge}&state={state}"),
            )
            .await;
        assert_eq!(forged.status, 400);
        assert!(!forged.body.contains("signed-in/"));

        let phone = Phone::new();
        // a code with the wrong verifier: refused, and the code is gone
        let code = site.allow(&cookie, &challenge, &state).await;
        let wrong = site
            .token(
                &phone,
                json!({"grant": "code", "code": code, "verifier": auth::random(48).unwrap()}),
            )
            .await;
        assert_eq!(
            (wrong.status, wrong.body.as_str()),
            (400, r#"{"error":"invalid_grant"}"#)
        );
        let again = site
            .token(
                &phone,
                json!({"grant": "code", "code": code, "verifier": verifier}),
            )
            .await;
        assert_eq!(again.status, 400);
        // without a proof: refused
        let code = site.allow(&cookie, &challenge, &state).await;
        let no_proof = site
            .call(
                "POST",
                "/api/v1/auth/token",
                &[],
                &json!({"grant": "code", "code": code, "verifier": verifier}).to_string(),
            )
            .await;
        assert_eq!(no_proof.status, 401);
        // that code is still good: the proof failed before it was taken
        let ok = site
            .token(
                &phone,
                json!({"grant": "code", "code": code, "verifier": verifier, "device": "Pixel"}),
            )
            .await;
        assert_eq!(ok.status, 200, "{}", ok.body);
        let t: serde_json::Value = serde_json::from_str(&ok.body).unwrap();
        let (access, refresh) = (
            t["access"].as_str().unwrap().to_owned(),
            t["refresh"].as_str().unwrap().to_owned(),
        );
        assert_eq!(
            site.auth().db.devices(user.id).await.unwrap()[0].name,
            "Pixel"
        );

        // with the token and its key: the closed section too
        let mine = site.api(&phone, "/api/v1/sections", &access).await;
        assert_eq!(ids(&mine), ["mp3", "zx"]);
        assert_eq!(
            site.api(&phone, "/api/v1/sections/zx/folders/f", &access)
                .await
                .status,
            200
        );
        assert_eq!(
            site.api(&phone, "/api/v1/me", &access).await.body,
            r#"{"admin":false,"name":"U"}"#
        );
        // covers: the closed section's only to who sees it, the module has none to name
        let page: serde_json::Value = serde_json::from_str(
            &site
                .api(&phone, "/api/v1/sections/zx/folders/f", &access)
                .await
                .body,
        )
        .unwrap();
        assert!(page["tracks"][0]["cover"].is_null());
        let closed = page["tracks"][1]["cover"].as_str().unwrap().to_owned();
        let got = site.api(&phone, &closed, &access).await;
        assert_eq!(got.status, 200);
        assert_eq!(got.headers[header::CONTENT_TYPE], "image/png");
        // the closed library's own, not the other's
        assert_eq!(got.headers[header::CONTENT_LENGTH], "6");
        assert_eq!(site.call("GET", &closed, &[], "").await.status, 404);
        let open = site.call("GET", "/api/v1/sections/mp3", &[], "").await.body;
        let open: serde_json::Value = serde_json::from_str(&open).unwrap();
        let open = open["folders"][0]["cover"].as_str().unwrap().to_owned();
        let got = site.call("GET", &open, &[], "").await;
        assert_eq!(got.status, 200);
        assert!(
            got.headers[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .starts_with("private")
        );
        // for the site's own pages by the visitor's session, and by the number of any track
        let theirs = closed.rsplit('/').next().unwrap();
        let at = format!("/auth/cover/{theirs}");
        assert_eq!(site.call("GET", &at, &[], "").await.status, 404);
        let mine = ("cookie", cookie.clone());
        let got = site.call("GET", &at, &[mine], "").await;
        assert_eq!(got.status, 200);
        assert_eq!(got.headers[header::CONTENT_LENGTH], "6");
        let any = format!("/auth/cover/{}", open.rsplit('/').next().unwrap());
        assert_eq!(site.call("GET", &any, &[], "").await.status, 200);
        for no in ["/api/v1/covers/0000000000000000", "/api/v1/covers/..%2f"] {
            assert_eq!(site.call("GET", no, &[], "").await.status, 404);
        }
        // the profile: what the site's page shows, and its changes — the user's own only
        let get = site.api(&phone, "/api/v1/profile", &access).await;
        assert_eq!(get.headers[header::CACHE_CONTROL], "no-store");
        let p: serde_json::Value = serde_json::from_str(&get.body).unwrap();
        assert_eq!(p["email"], "u@example.org");
        assert_eq!((&p["nick"], &p["name"]), (&json!(""), &json!("U")));
        assert_eq!(p["devices"][0]["current"], true);
        assert_eq!(p["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(
            site.call("GET", "/api/v1/profile", &[], "").await.status,
            401
        );
        let other = site
            .auth()
            .db
            .sign_in("sub2", "v@example.org", "V", auth::now())
            .await
            .unwrap();
        site.auth()
            .open_session(other.id, &Client::default())
            .await
            .unwrap();
        site.auth()
            .db
            .set_nick(other.id, "Vega")
            .await
            .unwrap()
            .unwrap();
        let foreign = site
            .auth()
            .db
            .user_sessions(other.id, auth::now(), "")
            .await
            .unwrap()[0]
            .id;
        let mine = p["sessions"][0]["id"].as_i64().unwrap();
        let this = p["devices"][0]["id"].as_i64().unwrap();
        for (path, body, status, what) in [
            ("nick", json!({"nick": "Quasar"}), 200, "nick"),
            ("nick", json!({"nick": "vega"}), 409, "nick_taken"),
            ("nick", json!({"nick": "<b>"}), 400, "invalid_nick"),
            (
                "nick",
                json!({"nick": "x", "id": 1}),
                400,
                "invalid_request",
            ),
            ("sessions/end", json!({"id": foreign}), 200, "sessions"),
            ("sessions/end", json!({}), 400, "invalid_request"),
            (
                "devices/revoke",
                json!({"id": this}),
                400,
                "invalid_request",
            ),
            ("passkeys/delete", json!({"id": 1}), 200, "passkeys"),
            // a section hidden twice is hidden once; one the user does not see, no word of
            (
                "sections",
                json!({"id": "zx", "hidden": true}),
                200,
                r#""hidden":true"#,
            ),
            (
                "sections",
                json!({"id": "zx", "hidden": true}),
                200,
                r#""hidden":true"#,
            ),
            (
                "sections",
                json!({"id": "none", "hidden": true}),
                400,
                "invalid_request",
            ),
        ] {
            let a = site
                .change(&phone, &format!("/api/v1/profile/{path}"), &access, &body)
                .await;
            assert_eq!(a.status, status, "{path} {body}: {}", a.body);
            assert!(a.body.contains(what), "{path} {body}: {}", a.body);
        }
        // out of the lists alone: it opens as before, and everyone else has it
        assert_eq!(
            ids(&site.api(&phone, "/api/v1/sections", &access).await),
            ["mp3"]
        );
        let zx = site.api(&phone, "/api/v1/sections/zx", &access).await;
        assert_eq!(zx.status, 200);
        assert_eq!(
            site.auth()
                .db
                .user(other.id)
                .await
                .unwrap()
                .unwrap()
                .hidden
                .len(),
            0
        );
        let back = json!({"id": "zx", "hidden": false});
        let p = site
            .change(&phone, "/api/v1/profile/sections", &access, &back)
            .await;
        let p: serde_json::Value = serde_json::from_str(&p.body).unwrap();
        assert_eq!(p["sections"][1]["hidden"], false);
        assert_eq!(
            ids(&site.api(&phone, "/api/v1/sections", &access).await),
            ["mp3", "zx"]
        );
        let left = async |u: i64| {
            site.auth()
                .db
                .user_sessions(u, auth::now(), "")
                .await
                .unwrap()
                .len()
        };
        assert_eq!((left(user.id).await, left(other.id).await), (1, 1));
        assert_eq!(
            site.auth().db.user(user.id).await.unwrap().unwrap().nick,
            "Quasar"
        );
        let a = site
            .change(
                &phone,
                "/api/v1/profile/sessions/end",
                &access,
                &json!({"id": mine}),
            )
            .await;
        assert!(a.body.contains(r#""sessions":[]"#), "{}", a.body);
        site.auth()
            .open_session(user.id, &Client::default())
            .await
            .unwrap();
        let a = site
            .change(
                &phone,
                "/api/v1/profile/sessions/end-all",
                &access,
                &json!({}),
            )
            .await;
        assert_eq!(a.status, 200);
        assert_eq!((left(user.id).await, left(other.id).await), (0, 1));
        // the browser's cookie died with its session: a new one for what follows
        let set = site
            .auth()
            .open_session(user.id, &Client::default())
            .await
            .unwrap();
        let cookie = set.to_str().unwrap().split(';').next().unwrap().to_owned();
        // links to files: the closed section's too, signed for this device; not a file of
        // the site — no link
        let proof = phone.proof(
            "POST",
            &format!("{ORIGIN}/api/v1/links"),
            Some(&access),
            auth::now(),
            "l1",
        );
        let asked = site
            .call(
                "POST",
                "/api/v1/links",
                &[("authorization", format!("DPoP {access}")), ("dpop", proof)],
                r#"{"paths": ["/ay/f/b.pt3", "/media/f/a.mp3", "/ay/f/nope.pt3", "/../etc/passwd"]}"#,
            )
            .await;
        assert_eq!(asked.status, 200, "{}", asked.body);
        let l: serde_json::Value = serde_json::from_str(&asked.body).unwrap();
        let url = l["links"][0]["url"].as_str().unwrap().to_owned();
        assert!(url.starts_with("/sig/d"), "{url}");
        assert!(l["links"][1]["url"].is_string());
        assert!(l["links"][2]["url"].is_null() && l["links"][3]["url"].is_null());
        let got = site.call("GET", &url, &[], "").await;
        assert_eq!(got.status, 200);
        assert_eq!(got.headers["x-accel-redirect"], "/_ay/f/b.pt3");
        // a link changed: refused
        let forged = url.replace("/ay/f/b.pt3", "/ay/f/c.pt3");
        assert_eq!(site.call("GET", &forged, &[], "").await.status, 403);
        // without a token no links
        assert_eq!(
            site.call(
                "POST",
                "/api/v1/links",
                &[],
                r#"{"paths": ["/media/f/a.mp3"]}"#
            )
            .await
            .status,
            401
        );
        // the token with another phone's proof, or with none, or a proof used twice
        let thief = Phone::new();
        assert_eq!(
            site.api(&thief, "/api/v1/sections", &access).await.status,
            401
        );
        let alone = site
            .call(
                "GET",
                "/api/v1/sections",
                &[("authorization", format!("DPoP {access}"))],
                "",
            )
            .await;
        assert_eq!(alone.status, 401);
        let proof = phone.proof(
            "GET",
            &format!("{ORIGIN}/api/v1/sections"),
            Some(&access),
            auth::now(),
            "once",
        );
        let h = [("authorization", format!("DPoP {access}")), ("dpop", proof)];
        assert_eq!(
            site.call("GET", "/api/v1/sections", &h, "").await.status,
            200
        );
        assert_eq!(
            site.call("GET", "/api/v1/sections", &h, "").await.status,
            401
        );
        // a proof for another address
        let other = phone.proof(
            "GET",
            &format!("{ORIGIN}/api/v1/me"),
            Some(&access),
            auth::now(),
            "x",
        );
        let h = [("authorization", format!("DPoP {access}")), ("dpop", other)];
        assert_eq!(
            site.call("GET", "/api/v1/sections", &h, "").await.status,
            401
        );
        // past its time the access token is dead
        let hash = sha256_hex(&access);
        assert!(
            site.auth()
                .db
                .device_by_access(&hash, auth::now() + ACCESS_LIFE + 1)
                .await
                .unwrap()
                .is_none()
        );

        // a refresh: a new pair, the old access token dead
        let r1 = site
            .token(&phone, json!({"grant": "refresh", "refresh": refresh}))
            .await;
        assert_eq!(r1.status, 200);
        let t1: serde_json::Value = serde_json::from_str(&r1.body).unwrap();
        let access1 = t1["access"].as_str().unwrap().to_owned();
        assert_eq!(
            site.api(&phone, "/api/v1/sections", &access).await.status,
            401
        );
        assert_eq!(
            site.api(&phone, "/api/v1/sections", &access1).await.status,
            200
        );
        // another phone with the refresh token: refused
        let stolen = site
            .token(
                &thief,
                json!({"grant": "refresh", "refresh": t1["refresh"]}),
            )
            .await;
        assert_eq!(stolen.status, 400);
        // the replaced one again at once with the same key (an answer lost): a new pair
        let lost = site
            .token(&phone, json!({"grant": "refresh", "refresh": refresh}))
            .await;
        assert_eq!(lost.status, 200);
        let t2: serde_json::Value = serde_json::from_str(&lost.body).unwrap();
        // the pair given before is gone with it
        assert_eq!(
            site.token(
                &phone,
                json!({"grant": "refresh", "refresh": t1["refresh"]})
            )
            .await
            .status,
            400
        );
        // the replaced one with another key: a theft — the device is revoked
        let theft = site
            .token(&thief, json!({"grant": "refresh", "refresh": refresh}))
            .await;
        assert_eq!(theft.status, 400);
        assert_eq!(
            site.api(&phone, "/api/v1/sections", t2["access"].as_str().unwrap())
                .await
                .status,
            401
        );
        assert!(site.auth().db.devices(user.id).await.unwrap().is_empty());
        // and its links with it
        assert_eq!(site.call("GET", &url, &[], "").await.status, 403);

        // signed in again; a blocked user's app is refused at once
        let code = site.allow(&cookie, &challenge, &state).await;
        let ok = site
            .token(
                &phone,
                json!({"grant": "code", "code": code, "verifier": verifier}),
            )
            .await;
        let t: serde_json::Value = serde_json::from_str(&ok.body).unwrap();
        let access = t["access"].as_str().unwrap().to_owned();
        site.auth().db.set_blocked(user.id, true).await.unwrap();
        assert_eq!(
            site.api(&phone, "/api/v1/sections", &access).await.status,
            401
        );
        let r = site
            .token(&phone, json!({"grant": "refresh", "refresh": t["refresh"]}))
            .await;
        assert_eq!(r.status, 400);
        site.auth().db.set_blocked(user.id, false).await.unwrap();
        assert_eq!(
            site.api(&phone, "/api/v1/sections", &access).await.status,
            200
        );

        // the app signs out: its tokens are dead
        let proof = phone.proof(
            "POST",
            &format!("{ORIGIN}/api/v1/auth/logout"),
            Some(&access),
            auth::now(),
            "out",
        );
        let out = site
            .call(
                "POST",
                "/api/v1/auth/logout",
                &[("authorization", format!("DPoP {access}")), ("dpop", proof)],
                "",
            )
            .await;
        assert_eq!(out.status, 204);
        assert_eq!(
            site.api(&phone, "/api/v1/sections", &access).await.status,
            401
        );
        // junk bodies
        for body in [
            "",
            "{}",
            r#"{"grant":"password"}"#,
            r#"{"grant":"refresh","refresh":"x","extra":1}"#,
        ] {
            assert_eq!(
                site.token(&phone, serde_json::from_str(body).unwrap_or(json!(null)))
                    .await
                    .status,
                400,
                "{body}"
            );
        }
    }

    /// The database away: everything open works for everyone, signed in or not; whatever
    /// depends on who asks says «not now» (503), never «signed out» or «not there».
    #[tokio::test(flavor = "multi_thread")]
    async fn the_open_part_works_without_the_database() {
        let site = Site::with(crate::db::testing::away()).await;
        let started = std::time::Instant::now();
        let session = || ("cookie", "__Host-session=x; __Host-login=s".to_owned());
        let token = || ("authorization", "DPoP x".to_owned());
        for (path, nobody, visitor) in [
            ("/", 200, 200),
            ("/media/f/a.mp3", 200, 200),
            ("/auth/player", 200, 200),
            ("/auth/me", 401, 503),
            // a closed section
            ("/zx/", 404, 503),
            ("/playlists/zx/all.m3u8", 404, 503),
            ("/ay/f/b.pt3", 401, 503),
            ("/account", 303, 503),
            ("/admin", 303, 503),
            ("/auth/google/callback?code=c&state=s", 400, 503),
        ] {
            let a = site.call("GET", path, &[], "").await;
            assert_eq!(a.status, nobody, "{path}: {}", a.body);
            let a = site.call("GET", path, &[session()], "").await;
            assert_eq!(a.status, visitor, "{path}, signed in: {}", a.body);
        }
        let me = site.call("GET", "/auth/me", &[session()], "").await;
        assert_eq!(ids(&me), ["mp3"]);
        assert!(!me.body.contains("csrf"));
        assert_eq!(site.call("GET", "/auth/google", &[], "").await.status, 503);
        let bad = format!("/sig/7.{}.{}", auth::now() + 60, "a".repeat(22));
        for (file, status) in [("media/f/a.mp3", 200), ("ay/f/b.pt3", 503)] {
            let a = site.call("GET", &format!("{bad}/{file}"), &[], "").await;
            assert_eq!(a.status, status, "{file}");
        }
        // the app: no token — the open sections; with one — not «sign in again»
        let a = site.call("GET", "/api/v1/sections", &[], "").await;
        assert_eq!((a.status, ids(&a)), (200, vec!["mp3".to_owned()]));
        for path in ["/api/v1/sections", "/api/v1/me", "/api/v1/profile"] {
            let a = site.call("GET", path, &[token()], "").await;
            assert_eq!(a.status, 503, "{path}");
            assert!(a.body.contains("unavailable"), "{}", a.body);
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "answered at once, not after waiting for the database each time"
        );
    }

    /// Nobody knows yet which sections are closed: none is shown.
    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_is_shown_before_the_sections_are_known() {
        let site = Site::with(crate::db::testing::away()).await;
        site.auth().known.forget();
        for path in [
            "/",
            "/zx/",
            "/media/f/a.mp3",
            "/ay/f/b.pt3",
            "/api/v1/sections",
        ] {
            assert_eq!(site.call("GET", path, &[], "").await.status, 503, "{path}");
        }
        let me = site.call("GET", "/auth/me", &[], "").await;
        assert!(ids(&me).is_empty());
    }

    /// A section closed by someone whose browser is gone at once: closed for the pages too.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_of_sections_is_finished() {
        let site = Site::start().await;
        let auth = site.app.auth.clone().unwrap();
        let mut defs = auth.known.sections().unwrap().to_vec();
        let zx = defs.iter().position(|d| d.id == "zx").unwrap();
        for access in [Access::Admins, Access::All, Access::Users] {
            defs[zx].access = access;
            // polled once, then dropped, as the server does
            let ask = auth.set_sections(defs.clone());
            let _ = tokio::time::timeout(std::time::Duration::ZERO, ask).await;
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            assert_eq!(*auth.known.sections().unwrap(), defs);
            assert_eq!(auth.db.sections().await.unwrap(), defs);
        }
    }

    /// Sections a user hides from themselves on the site: out of their menu, open by address, and
    /// the front page is another one; nothing changes for the others.
    #[tokio::test(flavor = "multi_thread")]
    async fn sections_hidden_by_a_user() {
        let site = Site::start().await;
        let (cookie, csrf) = site.sign_in("u").await;
        let (other, _) = site.sign_in("other").await;
        let get = async |cookie: &str, path: &str, from: &str| {
            let mut h = vec![("cookie", cookie.to_owned())];
            if !from.is_empty() {
                h.push(("referer", format!("{ORIGIN}{from}")));
            }
            site.call("GET", path, &h, "").await
        };
        let save = async |origin: &str, fields: &str| {
            let headers = [
                ("cookie", cookie.clone()),
                ("origin", origin.into()),
                ("content-type", "application/x-www-form-urlencoded".into()),
            ];
            let body = format!("csrf={csrf}&{fields}");
            site.call("POST", "/account/sections", &headers, &body)
                .await
                .status
        };
        let menu = async |cookie: &str| ids(&get(cookie, "/auth/me", "").await);
        let page = get(&cookie, "/account", "").await.body;
        assert_eq!(page.matches(r#"name="show""#).count(), 2);
        assert_eq!(page.matches(r#"" checked> "#).count(), 2);

        assert_eq!(save("https://evil.example", "of=mp3").await, 403);
        assert_eq!(menu(&cookie).await, ["mp3", "zx"]);
        // only what the form offered: zx, not in it, is not taken for unticked
        assert_eq!(save(ORIGIN, "of=mp3&of=none&show=x").await, 303);
        assert_eq!(menu(&cookie).await, ["zx"]);
        assert_eq!(menu(&other).await, ["mp3", "zx"]);
        let page = get(&cookie, "/account", "").await.body;
        assert_eq!(page.matches(r#"" checked> "#).count(), 1);

        // its section is the front page's: the first one left instead
        let front = get(&cookie, "/", "").await;
        assert_eq!(
            (front.status, front.headers[header::LOCATION].as_bytes()),
            (303, &b"/zx/"[..])
        );
        assert_eq!(get(&cookie, "/", "/account").await.status, 303);
        // as nginx asks for it, by the visitor's language
        assert_eq!(get(&cookie, "/ru/", "").await.status, 303);
        assert_eq!(get(&cookie, "/", "/dir/f/").await.status, 200, "the way up");
        assert_eq!(get(&cookie, "/dir/f/", "").await.status, 200);
        assert_eq!(get(&other, "/", "").await.status, 200);
        assert_eq!(get("", "/", "").await.status, 200);

        // all of them: no loop, the front page as it is
        assert_eq!(save(ORIGIN, "of=mp3&of=zx").await, 303);
        assert!(menu(&cookie).await.is_empty());
        assert_eq!(get(&cookie, "/", "").await.status, 200);
        assert_eq!(get(&cookie, "/zx/", "").await.status, 200);
        assert_eq!(save(ORIGIN, "of=mp3&of=zx&show=mp3&show=zx").await, 303);
        assert_eq!(menu(&cookie).await, ["mp3", "zx"]);
    }

    /// Favourites in the browser and on the phone: only the user's own, only what they see,
    /// whatever becomes of the files.
    #[tokio::test(flavor = "multi_thread")]
    async fn favourites_of_a_user() {
        let site = Site::start().await;
        let mut all = catalog();
        for (i, e) in (all.sections.iter_mut())
            .flat_map(|s| &mut s.folders[0].episodes)
            .enumerate()
        {
            e.print = Some(format!("print {i}"));
            e.title = format!("title {i}");
        }
        let (cookie, csrf) = site.sign_in("u").await;
        let (other, _) = site.sign_in("other").await;
        let get = async |cookie: &str, path: &str| {
            let a = site
                .call("GET", path, &[("cookie", cookie.into())], "")
                .await;
            let v: serde_json::Value = serde_json::from_str(&a.body).unwrap_or_default();
            (a.status, v)
        };
        let post = async |origin: &str, csrf: &str, kind: &str, id: &str, on: bool| {
            let body = json!({"kind": kind, "id": id, "on": on, "csrf": csrf});
            let headers = [("cookie", cookie.clone()), ("origin", origin.into())];
            let to = "/auth/favourites";
            site.call("POST", to, &headers, &body.to_string())
                .await
                .status
        };
        // before the first build nothing can be marked: not "no such file"
        assert_eq!(
            post(ORIGIN, &csrf, "track", "x", true).await,
            503,
            "no build"
        );
        site.publish(&mut all, 1).await;
        let id = |s: usize, e: usize| all.sections[s].folders[0].episodes[e].id.clone().unwrap();
        let folder = |s: usize| all.sections[s].folders[0].id.clone().unwrap();
        let (open, closed) = (id(0, 0), id(1, 1));

        // signed out, another site's page, without the session's token: nothing
        assert_eq!(get("", "/auth/favourites").await.0, 401);
        assert_eq!(get("", "/auth/favourites/list").await.0, 401);
        assert_eq!(
            post("https://evil.example", &csrf, "track", &open, true).await,
            403
        );
        assert_eq!(post(ORIGIN, "", "track", &open, true).await, 403);
        assert_eq!(post(ORIGIN, "wrong", "track", &open, true).await, 403);
        assert_eq!(post(ORIGIN, &csrf, "playlist", &open, true).await, 400);
        // an old id, a folder as a file, anything
        for what in ["0123456789abcdef", &folder(0), "", "'"] {
            assert_eq!(post(ORIGIN, &csrf, "track", what, true).await, 404);
        }
        for (kind, what) in [
            ("track", &open),
            ("track", &closed),
            ("folder", &folder(1)),
            ("folder", &folder(0)),
        ] {
            assert_eq!(post(ORIGIN, &csrf, kind, what, true).await, 200);
        }
        let (_, ids) = get(&cookie, "/auth/favourites").await;
        assert_eq!(ids["tracks"].as_array().unwrap().len(), 2);
        assert_eq!(get(&other, "/auth/favourites").await.1["tracks"], json!([]));
        let (status, list) = get(&cookie, "/auth/favourites/list").await;
        assert_eq!(
            (status, &list["columns"]),
            (200, &json!(["date", "dur", "col", "size"]))
        );
        let row = |list: &serde_json::Value, id: &str| {
            let all = list["tracks"].as_array().unwrap();
            all.iter().find(|t| t["id"] == *id).cloned()
        };
        let t = row(&list, &open).unwrap();
        assert_eq!(
            (&t["href"], &t["title"]),
            (&json!("/media/f/a.mp3"), &json!("title 0"))
        );
        assert_eq!(t["columns"], json!(["", "0:01:00", "", "1 KB"]));
        let mut hrefs: Vec<_> = (list["folders"].as_array().unwrap().iter())
            .map(|f| f["href"].as_str().unwrap().to_owned())
            .collect();
        hrefs.sort();
        assert_eq!(hrefs, ["/dir/f/", "/zx/dir/f/"]);

        // the phone: the same ones
        let phone = Phone::new();
        let (verifier, state) = ("v".repeat(43), "abcdefghijklmnopqrst");
        let code = site.allow(&cookie, &s256(&verifier), state).await;
        let grant = json!({"grant": "code", "code": code, "verifier": verifier, "device": "P"});
        let got = site.token(&phone, grant).await;
        let got: serde_json::Value = serde_json::from_str(&got.body).unwrap();
        let access = got["access"].as_str().unwrap();
        let at = "/api/v1/favourites";
        assert_eq!(site.call("GET", at, &[], "").await.status, 401);
        // the browser's cookie is nobody to the API
        let by_cookie = site
            .call("GET", at, &[("cookie", cookie.clone())], "")
            .await;
        assert_eq!(by_cookie.status, 401);
        let a = site.api(&phone, at, access).await;
        let a: serde_json::Value = serde_json::from_str(&a.body).unwrap();
        let t = row(&a, &closed).unwrap();
        assert_eq!(t["path"], "/ay/f/b.pt3.mp3");
        assert!(t["marked"].as_i64().unwrap() > 0 && t["cover"].is_string());
        assert_eq!(a["folders"][0]["slug"], "f");
        let off = json!({"kind": "folder", "id": folder(0), "on": false});
        let done = site.change(&phone, at, access, &off).await;
        assert_eq!((done.status, done.body.as_str()), (200, r#"{"on":false}"#));
        let bad = json!({"kind": "track", "id": "none", "on": true});
        let no = site.change(&phone, at, access, &bad).await;
        assert_eq!(
            (no.status, no.body.as_str()),
            (404, r#"{"error":"not_found"}"#)
        );
        let a = site.api(&phone, "/api/v1/favourites/ids", access).await;
        let a: serde_json::Value = serde_json::from_str(&a.body).unwrap();
        assert_eq!(a["folders"], json!([folder(1)]));

        // the section closed to the user: not marked, listed or named; its marks stay
        let mut defs = podscan::catalog::presets();
        defs.iter_mut().find(|d| d.id == "zx").unwrap().access = Access::Admins;
        site.auth().known.set_sections(defs.clone());
        let (_, list) = get(&cookie, "/auth/favourites/list").await;
        assert!(row(&list, &closed).is_none() && list["folders"] == json!([]));
        assert_eq!(post(ORIGIN, &csrf, "track", &id(1, 0), true).await, 404);
        assert!(!list.to_string().contains("title 3"));
        defs.iter_mut().find(|d| d.id == "zx").unwrap().access = Access::All;
        site.auth().known.set_sections(defs);

        // renamed: the same favourite at its new place; another gone: named, does not play
        let mut now = all.clone();
        now.sections[0].folders[0].episodes[0].path = "media/f/new name.mp3".into();
        now.sections[1].folders[0].episodes.pop();
        site.publish(&mut now, 2).await;
        let (_, list) = get(&cookie, "/auth/favourites/list").await;
        assert_eq!(
            row(&list, &open).unwrap()["href"],
            "/media/f/new%20name.mp3"
        );
        let gone = row(&list, &closed).unwrap();
        assert_eq!(gone["gone"], true);
        assert_eq!(gone["title"], "title 3");
        assert!(gone.get("href").is_none());
        // one that is gone can still be taken off, not marked again
        assert_eq!(post(ORIGIN, &csrf, "track", &closed, false).await, 200);
        assert_eq!(post(ORIGIN, &csrf, "track", &closed, true).await, 404);
        let (_, list) = get(&cookie, "/auth/favourites/list").await;
        assert_eq!(list["tracks"].as_array().unwrap().len(), 1);
    }

    /// What a user listened to: said by the page's player, gone on with in the app; theirs alone.
    #[tokio::test(flavor = "multi_thread")]
    async fn listening_goes_on_elsewhere() {
        let site = Site::start().await;
        let mut all = catalog();
        for (i, e) in (all.sections.iter_mut())
            .flat_map(|s| &mut s.folders[0].episodes)
            .enumerate()
        {
            e.print = Some(format!("print {i}"));
            e.title = format!("title {i}");
        }
        site.publish(&mut all, 1).await;
        let id = |s: usize, e: usize| all.sections[s].folders[0].episodes[e].id.clone().unwrap();
        let (cookie, csrf) = site.sign_in("u").await;
        let (other, _) = site.sign_in("other").await;
        let get = async |cookie: &str, path: &str| {
            let a = site
                .call("GET", path, &[("cookie", cookie.into())], "")
                .await;
            let v: serde_json::Value = serde_json::from_str(&a.body).unwrap_or_default();
            (a.status, v)
        };
        let post = async |path: &str, origin: &str, mut body: serde_json::Value| {
            if body.get("csrf").is_none() {
                body["csrf"] = json!(csrf);
            }
            let headers = [("cookie", cookie.clone()), ("origin", origin.into())];
            (site.call("POST", path, &headers, &body.to_string()).await).status
        };
        let at = "/auth/recent";
        assert_eq!(get("", at).await.0, 401);
        let said = json!({"id": id(1, 0), "at": 31, "first": true, "from": "/zx/dir/f/"});
        assert_eq!(post(at, "https://evil.example", said.clone()).await, 403);
        assert_eq!(post(at, ORIGIN, said).await, 204);
        for bad in [
            json!({"id": id(1, 0), "at": -1}),
            json!({"id": id(1, 0), "at": 8 * 86_400}),
            json!({"id": id(1, 0)}),
            json!({"id": id(1, 0), "at": 1, "more": 1}),
        ] {
            assert_eq!(post(at, ORIGIN, bad).await, 400);
        }
        assert_eq!(post(at, ORIGIN, json!({"id": "none", "at": 1})).await, 404);
        let (_, list) = get(&cookie, at).await;
        assert_eq!(
            (&list["on"], list["tracks"].as_array().unwrap().len()),
            (&json!(true), 1)
        );
        let t = &list["tracks"][0];
        assert_eq!((&t["left"], &t["page"]), (&json!(31), &json!("/zx/dir/f/")));
        assert_eq!(get(&other, at).await.1["tracks"], json!([]));
        // offered on every page while it is not finished
        let (_, marks) = get(&cookie, "/auth/favourites").await;
        assert_eq!(marks["last"]["title"], "title 2");

        // the app: the same place, the list by its name
        let phone = Phone::new();
        let verifier = "v".repeat(43);
        let code = (site.allow(&cookie, &s256(&verifier), "abcdefghijklmnopqrst")).await;
        let grant = json!({"grant": "code", "code": code, "verifier": verifier, "device": "P"});
        let got = site.token(&phone, grant).await;
        let got: serde_json::Value = serde_json::from_str(&got.body).unwrap();
        let access = got["access"].as_str().unwrap();
        let api = "/api/v1/recent";
        let a = site.api(&phone, api, access).await;
        let a: serde_json::Value = serde_json::from_str(&a.body).unwrap();
        let place = json!({"section": "zx", "what": "folders", "slug": "f", "title": "F"});
        assert_eq!(
            (&a["tracks"][0]["place"], &a["tracks"][0]["left"]),
            (&place, &json!(31))
        );
        // it goes on to the end there: nothing to offer any more
        let on = json!({"id": id(1, 0), "at": 55, "from": "zx/folders/f"});
        assert_eq!(site.change(&phone, api, access, &on).await.status, 204);
        let (_, marks) = get(&cookie, "/auth/favourites").await;
        assert_eq!(marks["last"], json!(null));
        // a list that has not the track: its own folder
        let odd = json!({"id": id(0, 0), "at": 20, "first": true, "from": "zx/folders/f"});
        assert_eq!(site.change(&phone, api, access, &odd).await.status, 204);
        let (_, list) = get(&cookie, at).await;
        // (both of one second: in either order)
        let row = |id: String| {
            let all = list["tracks"].as_array().unwrap();
            all.iter().find(|t| t["id"] == *id).cloned().unwrap()
        };
        assert_eq!(row(id(0, 0))["page"], "/dir/f/");
        assert_eq!(row(id(1, 0))["left"], 0);

        // the section closed since: neither listed nor offered nor noted
        let mut defs = podscan::catalog::presets();
        defs.iter_mut().find(|d| d.id == "zx").unwrap().access = Access::Admins;
        site.auth().known.set_sections(defs);
        let (_, list) = get(&cookie, at).await;
        assert_eq!(list["tracks"].as_array().unwrap().len(), 1);
        assert_eq!(
            post(at, ORIGIN, json!({"id": id(1, 0), "at": 5})).await,
            404
        );
        // one forgotten, then none kept
        let forget = "/auth/recent/forget";
        assert_eq!(post(forget, ORIGIN, json!({"csrf": "x"})).await, 403);
        assert_eq!(post(forget, ORIGIN, json!({"id": id(0, 0)})).await, 204);
        assert_eq!(get(&cookie, at).await.1["tracks"], json!([]));
        assert_eq!(
            post("/auth/recent/keep", ORIGIN, json!({"on": false})).await,
            204
        );
        let said = json!({"id": id(0, 0), "at": 31, "first": true});
        assert_eq!(post(at, ORIGIN, said).await, 204);
        let (_, list) = get(&cookie, at).await;
        assert_eq!((&list["on"], &list["tracks"]), (&json!(false), &json!([])));
    }
}
