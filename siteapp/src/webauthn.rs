//! Passkey routes: sign-in (`/auth/passkey/options`, `/auth/passkey/login`), adding one to
//! the signed-in account (`/auth/passkey/register/options`, `/auth/passkey/register`) and
//! deleting one (`/account/passkeys/delete`). The checks themselves: `crate::passkey`.
//!
//! Every request must come from a page of the site (`Origin`); adding and deleting also
//! need the session's CSRF token. The challenge lives in the database, bound to the
//! browser by the `passkey` cookie, and is taken once.

use crate::auth::{self, Auth, Client, random};
use crate::db::Event;
use crate::passkey::{self, ALGORITHMS, CHALLENGE_TTL, Expect};
use crate::routes::{App, broken, error_page, not_found, see_other};
use crate::ui;
use anyhow::Context;
use axum::Json;
use axum::extract::{Form, State as Shared};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

/// The longest credential ID, client data, authenticator data, signature, key (bytes).
const MAX_ID: usize = 1023;
const MAX_FIELD: usize = 16 * 1024;

/// A JSON answer, never cached; `cookies` set with it.
fn answer(status: StatusCode, body: serde_json::Value, cookies: &[HeaderValue]) -> Response {
    let mut r = (status, Json(body)).into_response();
    let h = r.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for c in cookies {
        h.append(header::SET_COOKIE, c.clone());
    }
    r
}

/// Sign-in on, the request from the site's pages: the sign-in settings.
fn origin_checked(app: &App, headers: &HeaderMap) -> Result<Arc<Auth>, Response> {
    let Some(auth) = app.auth.clone() else {
        return Err(not_found());
    };
    if !auth.same_origin(headers) {
        return Err(answer(
            StatusCode::FORBIDDEN,
            json!({ "error": "origin" }),
            &[],
        ));
    }
    Ok(auth)
}

/// A new challenge, stored and bound to the browser: the challenge and the cookie.
async fn challenge(auth: &Auth, user: Option<i64>) -> anyhow::Result<(String, HeaderValue)> {
    let (id, challenge) = (random(24)?, random(32)?);
    let t = auth::now();
    anyhow::ensure!(
        auth.db
            .add_challenge(&id, &challenge, user, t, t + CHALLENGE_TTL)
            .await?,
        "слишком много начатых входов"
    );
    Ok((challenge, auth.passkey_cookie(&id, CHALLENGE_TTL)))
}

/// The challenge of the browser's cookie, taken (once).
async fn take_challenge(auth: &Auth, headers: &HeaderMap) -> anyhow::Result<(String, Option<i64>)> {
    let taken = match auth::cookie(headers, &auth.cookie_name("passkey")) {
        Some(id) => auth.db.take_challenge(&id, auth::now()).await?,
        None => None,
    };
    taken.context("вызов не найден или устарел")
}

/// `POST /auth/passkey/options`: a challenge for `navigator.credentials.get` (any passkey
/// of the site: the browser offers those it has, or a phone by QR code).
pub async fn login_options(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Response {
    let auth = match origin_checked(&app, &headers) {
        Ok(a) => a,
        Err(r) => return r,
    };
    match challenge(&auth, None).await {
        Ok((c, cookie)) => answer(
            StatusCode::OK,
            json!({ "challenge": c, "rpId": passkey::rp_id(&auth.origin) }),
            &[cookie],
        ),
        Err(e) => {
            qlog::error!("passkey: {e:#}");
            answer(StatusCode::SERVICE_UNAVAILABLE, json!({}), &[])
        }
    }
}

/// What `navigator.credentials.get` gave, base64url.
#[derive(Deserialize)]
pub struct Assertion {
    id: String,
    #[serde(rename = "clientDataJSON")]
    client_data: String,
    #[serde(rename = "authenticatorData")]
    auth_data: String,
    signature: String,
    #[serde(rename = "userHandle")]
    user_handle: Option<String>,
    /// The page's language (`<html lang>`), for the message.
    lang: Option<String>,
}

/// `POST /auth/passkey/login`: checks the assertion, opens a session. A blocked account:
/// 403 (the page then shows the site's error page, `/auth/blocked`).
pub async fn login(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Json(a): Json<Assertion>,
) -> Response {
    let auth = match origin_checked(&app, &headers) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, a.lang.as_deref());
    let clear = auth.passkey_cookie("", 0);
    let result = sign_in(&auth, &headers, &a).await;
    let client = Client::of(&headers);
    match result {
        Ok(Outcome::In(user, session, name)) => {
            auth.log(Event::In, Some(&user), &format!("passkey {name}"), &client)
                .await;
            answer(StatusCode::OK, json!({ "ok": true }), &[session, clear])
        }
        Ok(Outcome::Blocked(user)) => {
            auth.log(Event::Blocked, Some(&user), "passkey", &client)
                .await;
            answer(StatusCode::FORBIDDEN, json!({ "blocked": true }), &[clear])
        }
        Ok(Outcome::Unknown) => answer(
            StatusCode::BAD_REQUEST,
            json!({ "error": t.pk.unknown }),
            &[clear],
        ),
        Err(e) => {
            auth.log(Event::Failed, None, &format!("passkey: {e:#}"), &client)
                .await;
            answer(
                StatusCode::BAD_REQUEST,
                json!({ "error": t.pk.sign_in_failed }),
                &[clear],
            )
        }
    }
}

enum Outcome {
    In(crate::db::User, HeaderValue, String),
    Blocked(crate::db::User),
    /// No such passkey here (deleted, or made for another site with the same name).
    Unknown,
}

async fn sign_in(auth: &Auth, headers: &HeaderMap, a: &Assertion) -> anyhow::Result<Outcome> {
    let (challenge, whose) = take_challenge(auth, headers).await?;
    anyhow::ensure!(whose.is_none(), "вызов не для входа");
    let cred = passkey::unb64(&a.id, MAX_ID)?;
    let Some((key, user, handle)) = auth.db.passkey(&cred).await? else {
        return Ok(Outcome::Unknown);
    };
    if let Some(h) = &a.user_handle {
        anyhow::ensure!(
            handle.as_deref() == Some(&passkey::unb64(h, 64)?[..]),
            "userHandle не того пользователя"
        );
    }
    let rp = passkey::rp_id(&auth.origin);
    let count = passkey::check_assertion(
        &Expect {
            origin: &auth.origin,
            rp_id: &rp,
            challenge: &challenge,
        },
        &passkey::unb64(&a.client_data, MAX_FIELD)?,
        &passkey::unb64(&a.auth_data, MAX_FIELD)?,
        &passkey::unb64(&a.signature, MAX_FIELD)?,
        &key.public_key,
        key.alg,
        key.sign_count,
    )?;
    if user.blocked {
        return Ok(Outcome::Blocked(user));
    }
    auth.db
        .passkey_used(key.id, user.id, count, auth::now())
        .await?;
    let session = auth.open_session(user.id, &Client::of(headers)).await?;
    Ok(Outcome::In(user, session, key.name))
}

#[derive(Deserialize)]
pub struct CsrfJson {
    csrf: String,
}

/// `POST /auth/passkey/register/options`: what `navigator.credentials.create` needs to
/// add a passkey to the signed-in account (a discoverable one, so no e-mail is typed).
pub async fn register_options(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Json(f): Json<CsrfJson>,
) -> Response {
    let auth = match origin_checked(&app, &headers) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let s = match auth.session(&headers).await {
        Ok(Some((s, _))) => s,
        Ok(None) => return answer(StatusCode::UNAUTHORIZED, json!({}), &[]),
        Err(e) => return answer(crate::private::away(e), json!({}), &[]),
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        return answer(StatusCode::FORBIDDEN, json!({}), &[]);
    }
    let u = &s.user;
    let made = async {
        let handle = auth.db.webauthn_id(u.id).await?;
        let have: Vec<String> = auth
            .db
            .passkeys(u.id)
            .await?
            .iter()
            .map(|p| B64.encode(&p.cred_id))
            .collect();
        let (c, cookie) = challenge(&auth, Some(u.id)).await?;
        anyhow::Ok((handle, have, c, cookie))
    };
    match made.await {
        Ok((handle, have, c, cookie)) => answer(
            StatusCode::OK,
            json!({
                "challenge": c,
                "rp": { "id": passkey::rp_id(&auth.origin), "name": "Quasar Radio" },
                "user": { "id": B64.encode(handle), "name": u.email, "displayName": u.shown_name() },
                "algorithms": ALGORITHMS,
                "exclude": have,
            }),
            &[cookie],
        ),
        Err(e) => {
            qlog::error!("passkey: {e:#}");
            answer(StatusCode::SERVICE_UNAVAILABLE, json!({}), &[])
        }
    }
}

/// What `navigator.credentials.create` gave, base64url, and the CSRF token.
#[derive(Deserialize)]
pub struct Attestation {
    csrf: String,
    id: String,
    #[serde(rename = "clientDataJSON")]
    client_data: String,
    #[serde(rename = "authenticatorData")]
    auth_data: String,
    #[serde(rename = "publicKey")]
    public_key: String,
    alg: i64,
}

/// `POST /auth/passkey/register`: checks the new passkey and keeps it.
pub async fn register(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Json(a): Json<Attestation>,
) -> Response {
    let auth = match origin_checked(&app, &headers) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let s = match auth.session(&headers).await {
        Ok(Some((s, _))) => s,
        Ok(None) => return answer(StatusCode::UNAUTHORIZED, json!({}), &[]),
        Err(e) => return answer(crate::private::away(e), json!({}), &[]),
    };
    if !auth.form_ok(&headers, &s, &a.csrf) {
        return answer(StatusCode::FORBIDDEN, json!({}), &[]);
    }
    let clear = auth.passkey_cookie("", 0);
    let user = s.user.id;
    let name = device_name(&Client::of(&headers).agent);
    let result = async {
        let (challenge, whose) = take_challenge(&auth, &headers).await?;
        anyhow::ensure!(whose == Some(user), "вызов другого пользователя");
        let cred = passkey::unb64(&a.id, MAX_ID)?;
        let spki = passkey::unb64(&a.public_key, MAX_FIELD)?;
        let rp = passkey::rp_id(&auth.origin);
        let count = passkey::check_registration(
            &Expect {
                origin: &auth.origin,
                rp_id: &rp,
                challenge: &challenge,
            },
            &passkey::unb64(&a.client_data, MAX_FIELD)?,
            &passkey::unb64(&a.auth_data, MAX_FIELD)?,
            &cred,
            &spki,
            a.alg,
        )?;
        auth.db
            .add_passkey(user, &cred, &spki, a.alg, count, &name, auth::now())
            .await
    };
    match result.await {
        // the profile, loaded next by the page, says it was added (its note, see `back`)
        Ok(true) => {
            let note = format!(
                "{}=pk-added; Path=/; Max-Age=60; Secure; HttpOnly; SameSite=Strict",
                crate::routes::FLASH
            );
            let mut cookies = vec![clear];
            cookies.extend(HeaderValue::from_str(&note).ok());
            answer(StatusCode::OK, json!({ "ok": true }), &cookies)
        }
        Ok(false) => answer(
            StatusCode::CONFLICT,
            json!({ "error": t.pk.limit }),
            &[clear],
        ),
        Err(e) => {
            qlog::error!("passkey не добавлен: {e:#}");
            answer(
                StatusCode::BAD_REQUEST,
                json!({ "error": t.pk.failed }),
                &[clear],
            )
        }
    }
}

#[derive(Deserialize)]
pub struct DeleteForm {
    csrf: String,
    id: i64,
}

/// `POST /account/passkeys/delete`: one of the user's own passkeys.
pub async fn delete(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<DeleteForm>,
) -> Response {
    let Some(auth) = app.auth.clone() else {
        return not_found();
    };
    let s = match auth.session(&headers).await {
        Ok(Some((s, _))) => s,
        Ok(None) => return see_other("/auth/google", &[]),
        Err(e) => return broken(&app, &headers, e),
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        return error_page(StatusCode::FORBIDDEN);
    }
    if let Err(e) = auth.db.delete_passkey(s.user.id, f.id).await {
        return broken(&app, &headers, e);
    }
    crate::routes::back("/account", "pk-deleted")
}

/// `GET /auth/blocked`: where the page goes when a blocked account signs in with a passkey.
pub async fn blocked() -> Response {
    error_page(StatusCode::FORBIDDEN)
}

/// A name for a new passkey from the browser it was made in: `Chrome · macOS`.
pub fn device_name(agent: &str) -> String {
    let has = |s: &str| agent.contains(s);
    let browser = if has("Edg/") {
        "Edge"
    } else if has("OPR/") {
        "Opera"
    } else if has("Firefox/") {
        "Firefox"
    } else if has("Chrome/") || has("CriOS/") {
        "Chrome"
    } else if has("Safari/") {
        "Safari"
    } else {
        ""
    };
    let system = if has("iPhone") {
        "iPhone"
    } else if has("iPad") {
        "iPad"
    } else if has("Android") {
        "Android"
    } else if has("Mac OS X") || has("Macintosh") {
        "macOS"
    } else if has("Windows") {
        "Windows"
    } else if has("Linux") {
        "Linux"
    } else {
        ""
    };
    match (browser, system) {
        ("", "") => "passkey".to_owned(),
        (b, "") => b.to_owned(),
        ("", s) => s.to_owned(),
        (b, s) => format!("{b} · {s}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names() {
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";
        assert_eq!(device_name(mac), "Chrome · macOS");
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
        assert_eq!(device_name(iphone), "Safari · iPhone");
        assert_eq!(device_name(""), "passkey");
    }
}
