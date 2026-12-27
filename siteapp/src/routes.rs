//! The application's routes: with sign-in configured `/auth/…`, the admin pages `/admin…`
//! and the profile `/account…`; anything else is 404 (the site's pages are files).

use crate::State;
use crate::auth::{self, Auth, Client};
use crate::db::{Event, LOG_DAYS, LogEntry, NickError, Session, User};
use crate::device::Asked;
use crate::known::Sections;
use crate::signin::Wrong;
use crate::ui::{self, Page, Tab, Text, esc};
use crate::usage::{self, Limits};
use axum::Router;
use axum::extract::{Form, Path, Query, State as Shared};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use podscan::catalog::{KINDS, SectionDef};
use serde::Deserialize;
use std::sync::{Arc, LazyLock};

/// Everything the routes share.
pub struct App {
    pub pages: State,
    /// The build folder: the pages under its `www/`, the playlists under `playlists/`.
    pub build: std::path::PathBuf,
    /// How much of the added libraries a user may take, and what they took lately.
    pub limits: crate::usage::Limits,
    pub usage: crate::usage::Usage,
    /// Sign-in, if configured (the OAuth client and the public origin are known).
    pub auth: Option<Arc<Auth>>,
    /// The site's app on phones (with sign-in): proofs seen, requests per device.
    pub devices: Option<Arc<crate::device::Devices>>,
    /// The libraries on the disk, for the pictures of their albums and tracks.
    pub covers: crate::covers::Covers,
    /// Audius as a library (`--audius`): its charts in the scan, its tracks streamed on.
    pub audius: Option<Arc<crate::audius::Audius>>,
    /// The DAB+ radio as a library (`--live`): its stations in the scan, streamed on.
    pub live: Option<Arc<crate::live::Live>>,
    /// Where the history of the S3 servers' work is, for the administrators' page.
    pub prometheus: Option<Arc<crate::storage::Prometheus>>,
    /// The last full scan had no stations from radiod: the next one comes soon.
    pub live_missing: std::sync::atomic::AtomicBool,
    /// Asks the builder to scan the libraries again (the admin pages' button).
    pub rescan: Arc<tokio::sync::Notify>,
    /// The next scan takes the libraries as they are, an empty one too (the admin's
    /// button: an administrator means it); else an empty library stops the scan.
    pub rescan_as_is: std::sync::atomic::AtomicBool,
    /// Tells the builder the sections changed: split the scanned folders again.
    pub resplit: Arc<tokio::sync::Notify>,
    /// What the last scan found, for the admin pages.
    pub library: std::sync::RwLock<Library>,
    /// The sections and the catalog last put up: a change of who sees a section only
    /// (access, users, shown) rewrites Gopher's menus from it, no page.
    pub last: std::sync::Mutex<Option<(Sections, podscan::catalog::Catalog)>>,
}

/// The site's sections as the database has them (kept in memory: `known`), else the presets
/// (no sign-in: nothing closed). Not known yet: 503, never the presets, which are open.
pub fn section_defs(app: &App) -> Result<Sections, StatusCode> {
    match &app.auth {
        Some(auth) => (auth.known.sections()).ok_or(StatusCode::SERVICE_UNAVAILABLE),
        None => {
            static PRESETS: LazyLock<Sections> =
                LazyLock::new(|| Arc::new(podscan::catalog::presets()));
            Ok(PRESETS.clone())
        }
    }
}

/// The libraries as the last scan found them.
#[derive(Debug, Clone, Default)]
pub struct Library {
    /// Folders: `<library>/<directory>`, its name, its files by kind (`KINDS` order).
    pub folders: Vec<(String, String, [usize; KINDS.len()])>,
    /// The ids of the added libraries (`--library`), besides `LIBRARIES`.
    pub added: Vec<String>,
    /// When the last scan finished (Unix seconds; 0: none yet).
    pub scanned: i64,
    /// A scan is under way.
    pub scanning: bool,
    /// Why the last scan failed (the site kept the build before it); `None`: it did not.
    pub failed: Option<String>,
}

pub fn router(app: Arc<App>) -> Router {
    // for every page's script, with or without sign-in: the sections it may show, the
    // player's download settings
    let mut r = Router::new()
        .route("/auth/me", get(me))
        .route("/auth/player", get(crate::player::json))
        .route("/auth/cover/{id}", get(crate::covers::page));
    if app.auth.is_some() {
        r = r
            .route("/auth/google", get(login))
            .route("/auth/google/callback", get(callback))
            .route("/auth/logout", post(logout))
            .route("/auth/link", post(crate::private::mint))
            .route("/auth/blocked", get(crate::webauthn::blocked))
            .route(
                "/auth/passkey/options",
                post(crate::webauthn::login_options),
            )
            .route("/auth/passkey/login", post(crate::webauthn::login))
            .route(
                "/auth/passkey/register/options",
                post(crate::webauthn::register_options),
            )
            .route("/auth/passkey/register", post(crate::webauthn::register))
            .route("/account/passkeys/delete", post(crate::webauthn::delete))
            .route("/admin", get(admin))
            .route("/admin/users/{id}", get(admin))
            .route("/admin/log", get(admin_log))
            .route("/admin/log/{id}", get(admin_log))
            .route(ui::admin_js_url(), get(admin_js))
            .route("/admin/users/block", post(block))
            .route("/admin/users/nick", post(admin_nick))
            .route("/admin/sections", get(crate::sections::page))
            .route("/admin/sections/{id}", get(crate::sections::page))
            .route("/admin/sections/save", post(crate::sections::save))
            .route("/admin/sections/move", post(crate::sections::move_one))
            .route("/admin/sections/delete", post(crate::sections::delete))
            .route("/admin/rescan", post(crate::sections::rescan))
            .route(
                "/app/allow/{app}/{challenge}/{state}",
                get(crate::device::ask),
            )
            .route("/app/allow", post(crate::device::allow))
            .route("/app/google", post(crate::device::google))
            .route(crate::signin::script_url(), get(crate::signin::script))
            .route("/account/apps/revoke", post(crate::device::revoke))
            .route("/account", get(account))
            .route("/account/nick", post(account_nick))
            .route("/account/sections", post(account_sections))
            .route("/account/sessions/end", post(end_session))
            .route("/account/sessions/others", post(end_others))
            .route("/admin/users/sessions", post(admin_end_sessions))
            .route("/admin/users/limits", post(user_limits))
            .route("/admin/limits", post(site_limits))
            .route("/admin/storage", get(crate::storage::page))
            .route("/admin/storage/{span}/{purpose}", get(crate::storage::page))
            .route(
                "/admin/storage/data/{span}/{purpose}",
                get(crate::storage::data),
            )
            .route(&crate::storage::assets()[0].0, get(crate::storage::js))
            .route(&crate::storage::assets()[1].0, get(crate::storage::css))
            .route("/admin/player", get(crate::player::page))
            .route("/admin/player/{kind}", get(crate::player::page))
            .route("/admin/player/save", post(crate::player::save));
    }
    if app.auth.is_some() {
        r = r
            .merge(crate::favourites::router())
            .merge(crate::recent::router());
    }
    r.merge(crate::api::router())
        .fallback(crate::private::handout)
        .layer(axum::middleware::from_fn_with_state(app.clone(), journal))
        .layer(axum::middleware::from_fn(flash_seen))
        .with_state(app)
}

/// Every change made in the admin pages or the profile (a POST under /admin or /account)
/// goes into the log: who (the user's id and nickname or name), what (the path) and how
/// it ended (the page it leads back to and its note: `/admin/sections/dsd saved`, or the
/// status).
async fn journal(
    Shared(app): Shared<Arc<App>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let path = req.uri().path().to_owned();
    let watched = req.method() == axum::http::Method::POST
        && (path.starts_with("/admin") || path.starts_with("/account"));
    // who, asked before the handler: a form may end the session
    let who = match &app.auth {
        Some(auth) if watched => match auth.session(&req.headers().clone()).await {
            Ok(Some((s, _))) => format!("#{} {}", s.user.id, s.user.shown_name()),
            Ok(None) => "не вошёл".to_owned(),
            Err(_) => "неизвестно кто".to_owned(),
        },
        _ => String::new(),
    };
    let res = next.run(req).await;
    if watched {
        let h = res.headers();
        let note = h
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|c| c.to_str().ok()?.strip_prefix(FLASH)?.strip_prefix('='))
            .filter_map(|c| c.split(';').next())
            .find(|m| !m.is_empty());
        let end = match (h.get(header::LOCATION).and_then(|l| l.to_str().ok()), note) {
            (Some(to), Some(m)) => format!("{to} {m}"),
            (Some(to), None) => to.to_owned(),
            _ => res.status().as_u16().to_string(),
        };
        qlog::info!("админка: {who}: {path} → {end}");
    }
    res
}

/// An error answered with the site's error page of its code: the web server puts it in
/// place of this answer — Caddy by `X-Error-Page` (a 404 always), nginx by
/// `X-Accel-Redirect` to `/_error/<code>`, a location answering with that code.
pub(crate) fn error_page(status: StatusCode) -> Response {
    let mut r = (status, status.to_string()).into_response();
    let h = r.headers_mut();
    // the web server answers with its page, never kept (no-store: its own, so nginx,
    // which keeps this answer's headers, does not send it twice)
    h.insert("x-error-page", HeaderValue::from_static("1"));
    if let Ok(to) = HeaderValue::from_str(&format!("/_error/{}", status.as_u16())) {
        h.insert(crate::private::ACCEL, to);
    }
    r
}

/// A response of the application's own pages: never cached (they depend on who asks);
/// `cookie`: the language picked, to keep.
pub(crate) fn own(status: StatusCode, html: String, cookie: Option<HeaderValue>) -> Response {
    let mut r = (status, html).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(c) = cookie {
        h.append(header::SET_COOKIE, c);
    }
    r
}

pub(crate) fn see_other(to: &str, cookies: &[HeaderValue]) -> Response {
    let mut r = StatusCode::SEE_OTHER.into_response();
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(to) {
        h.insert(header::LOCATION, v);
    }
    for c in cookies {
        h.append(header::SET_COOKIE, c.clone());
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// The note a page shows once after a form (saved, why not): a cookie the redirect sets
/// and the next page reads, not a query in the address (the site's URLs have none).
pub(crate) const FLASH: &str = "__Host-flash";

/// Back to `to` with the note `m` (letters, digits, `-`, `_`).
pub(crate) fn back(to: &str, m: &str) -> Response {
    let c = format!("{FLASH}={m}; Path=/; Max-Age=60; Secure; HttpOnly; SameSite=Strict");
    see_other(
        to,
        &HeaderValue::from_str(&c).into_iter().collect::<Vec<_>>(),
    )
}

/// The note this request brings (see [`back`]); anything else in the cookie is none.
pub(crate) fn flash(headers: &HeaderMap) -> Option<String> {
    auth::cookie(headers, FLASH).filter(|m| {
        !m.is_empty()
            && m.len() <= 32
            && m.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

/// A page shown with a note clears it: once, not again on a reload.
async fn flash_seen(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let had =
        req.method() == axum::http::Method::GET && auth::cookie(req.headers(), FLASH).is_some();
    let mut res = next.run(req).await;
    if had && !res.status().is_redirection() {
        let c = format!("{FLASH}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Strict");
        if let Ok(v) = HeaderValue::from_str(&c) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    res
}

/// Where sign-in comes back to: the page that sent the visitor there (its `Referer`, of
/// this site: only the path is kept, and `auth::local_path` checks it again), else the
/// page that asked for it (`SIGN_IN_BACK`, set with the redirect), else the site's root.
fn return_path(app: &App, headers: &HeaderMap) -> String {
    if let Some(back) = auth::cookie(headers, BACK) {
        return back;
    }
    let Some(auth) = app.auth.as_ref() else {
        return "/".to_owned();
    };
    let base = auth.origin.trim_end_matches('/');
    headers
        .get(header::REFERER)
        .and_then(|r| r.to_str().ok())
        .and_then(|r| r.strip_prefix(base))
        // not a step of the sign-in itself («sign in again» on its page of a failure)
        .filter(|p| p.starts_with('/') && !p.starts_with("/auth/"))
        .map(|p| p.split(['?', '#']).next().unwrap_or("/").to_owned())
        .unwrap_or_else(|| "/".to_owned())
}

/// The page an admin or profile page sends a visitor who is not signed in to sign in
/// from: kept for the sign-in (a cookie, not the URL), ten minutes.
const BACK: &str = "__Host-back";

fn sign_in_first(here: &str) -> Response {
    // a path of the admin pages: plain characters, as a cookie value takes them
    let here = if here
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"/._~%-".contains(&b))
    {
        here
    } else {
        "/"
    };
    let c = format!("{BACK}={here}; Path=/; Max-Age=600; Secure; HttpOnly; SameSite=Lax");
    see_other(
        "/auth/google",
        &HeaderValue::from_str(&c).into_iter().collect::<Vec<_>>(),
    )
}

pub(crate) fn fonts(app: &App) -> Option<String> {
    app.pages.get().and_then(|p| p.fonts_css)
}

/// A page with one message (sign-in went wrong and the like).
pub(crate) fn message(
    app: &App,
    t: &'static Text,
    status: StatusCode,
    title: &str,
    text: &str,
) -> Response {
    let inner = format!(
        r#"<p>{}</p><div class="actions"><a href="/">{}</a><a href="/auth/google">{}</a></div>"#,
        esc(text),
        esc(t.to_site),
        esc(t.sign_in_again)
    );
    let body = ui::frame("focus", &esc(title), &inner);
    let fonts = fonts(app);
    let html = Page {
        t,
        title,
        fonts_css: fonts.as_deref(),
        tab: None,
        admin: false,
        user: None,
        here: "/admin",
        single: true,
        body: &body,
        keys: &[("Q", t.to_site.trim_start_matches("◄ "), "/")],
    }
    .render();
    own(status, html, None)
}

/// The page of a request the database could not answer: 503, what still works said.
pub(crate) fn broken(app: &App, headers: &HeaderMap, e: anyhow::Error) -> Response {
    qlog::warn!("база: {e:#}");
    let (t, _) = ui::language(headers, None);
    let status = StatusCode::SERVICE_UNAVAILABLE;
    message(app, t, status, t.admin, t.db_down)
}

pub(crate) fn not_found() -> Response {
    let mut r = (StatusCode::NOT_FOUND, "404 Not Found").into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn login(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Response {
    let Some(auth) = app.auth.clone() else {
        return not_found();
    };
    let (t, _) = ui::language(&headers, None);
    let to = return_path(&app, &headers);
    match auth.start(&to).await {
        Ok((url, cookie)) => {
            let gone = format!("{BACK}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax");
            let mut cookies = vec![cookie];
            cookies.extend(HeaderValue::from_str(&gone).ok());
            see_other(&url, &cookies)
        }
        Err(e) => {
            qlog::error!("вход: {e:#}");
            message(
                &app,
                t,
                StatusCode::SERVICE_UNAVAILABLE,
                t.sign_in,
                t.unavailable,
            )
        }
    }
}

#[derive(Deserialize)]
struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn callback(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Query(q): Query<Callback>,
) -> Response {
    let Some(auth) = app.auth.clone() else {
        return not_found();
    };
    let (t, _) = ui::language(&headers, None);
    // begun on the app's page: it ends there too, or in the app
    let to = match q.state.as_deref() {
        Some(s) => match auth.returns_to(&headers, s).await {
            Ok(to) => to,
            Err(e) => return broken(&app, &headers, e),
        },
        None => None,
    };
    let asked = to.and_then(|to| Asked::after(&to));
    if let Some(e) = q.error {
        qlog::error!("вход: Google вернул ошибку {e:?}");
        let detail = format!("Google: {}", e.chars().take(60).collect::<String>());
        auth.log(Event::Failed, None, &detail, &Client::of(&headers))
            .await;
        if let Some(asked) = &asked {
            return crate::device::page(&app, &headers, asked, Some(Wrong::Cancelled)).await;
        }
        return message(&app, t, StatusCode::BAD_REQUEST, t.sign_in, t.cancelled);
    }
    let (Some(code), Some(state)) = (q.code, q.state) else {
        return message(&app, t, StatusCode::BAD_REQUEST, t.sign_in, t.incomplete);
    };
    let result = auth.finish(&headers, &code, &state).await;
    if let Some(asked) = &asked {
        let wrong = match result {
            Ok((cookies, _, user)) => {
                let mut r = crate::device::finished(&app, &headers, asked, user.id).await;
                for c in cookies {
                    r.headers_mut().append(header::SET_COOKIE, c);
                }
                return r;
            }
            Err(e) if e.is::<auth::Blocked>() => Wrong::Blocked,
            Err(e) => {
                qlog::error!("приложение: вход не удался: {e:#}");
                Wrong::Failed
            }
        };
        return crate::device::page(&app, &headers, asked, Some(wrong)).await;
    }
    match result {
        Ok((cookies, to, _)) => see_other(&to, &cookies),
        // blocked: the site's error page (the web server draws it, X-Error-Page), not a retry
        Err(e) if e.is::<auth::Blocked>() => error_page(StatusCode::FORBIDDEN),
        Err(e) => {
            qlog::error!("вход не удался: {e:#}");
            message(&app, t, StatusCode::BAD_REQUEST, t.sign_in, t.failed)
        }
    }
}

#[derive(Deserialize)]
struct CsrfForm {
    csrf: String,
}

async fn logout(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<CsrfForm>,
) -> Response {
    let Some(auth) = &app.auth else {
        return not_found();
    };
    match auth.session(&headers).await {
        Ok(Some((s, hash))) if auth.form_ok(&headers, &s, &f.csrf) => {
            if let Err(e) = auth.db.end_session(&hash).await {
                qlog::error!("выход: {e:#}");
            }
            auth.log(Event::Out, Some(&s.user), "", &Client::of(&headers))
                .await;
            see_other("/", &[auth.clear_session()])
        }
        Err(e) => broken(&app, &headers, e),
        // no session (or a form from elsewhere): nothing to end
        _ => see_other("/", &[]),
    }
}

/// Who is signed in, for the site's pages (they are the same for everyone, so a script of
/// theirs asks): `{"name", "admin", "csrf"}` (the CSRF token for signing out from the
/// page), or 401; 503 while the database is away (the open sections, no account buttons).
/// Only the site's own pages can read it (no CORS); never cached.
async fn me(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Response {
    // the sections this visitor sees (the closed ones they may too) less those they have
    // hidden from themselves: the page's script
    // draws the switcher with them; signed out — the open ones (401); no sign-in at all —
    // the open ones and 404 (no account buttons)
    let built = app.pages.get().map(|p| p.sections).unwrap_or_default();
    let defs = section_defs(&app).unwrap_or_default();
    let sections = |viewer, hidden: &[String]| -> Vec<serde_json::Value> {
        defs.iter()
            .filter(|d| built.contains(&d.id))
            .filter(|d| crate::sections::listed(d, viewer, hidden))
            .map(|d| serde_json::json!({"id": d.id, "label": d.label, "path": d.path}))
            .collect()
    };
    let (status, body) = match &app.auth {
        None => (
            StatusCode::NOT_FOUND,
            serde_json::json!({ "sections": sections(None, &[]) }),
        ),
        Some(auth) => match auth.session(&headers).await {
            Ok(Some((s, _))) => {
                let u = &s.user;
                let admin = auth.is_admin(&u.email);
                (
                    StatusCode::OK,
                    serde_json::json!({
                        "name": u.shown_name(),
                        "admin": admin,
                        "csrf": s.csrf,
                        "sections": sections(Some((u.id, admin)), &u.hidden),
                    }),
                )
            }
            Ok(None) => (
                StatusCode::UNAUTHORIZED,
                serde_json::json!({ "sections": sections(None, &[]) }),
            ),
            Err(e) => (
                crate::private::away(e),
                serde_json::json!({ "sections": sections(None, &[]) }),
            ),
        },
    };
    let mut r = (status, body.to_string()).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// The signed-in administrator, or the response for anyone else: sign in first, or a 404
/// for a user who is not one (the admin pages are not shown to exist).
pub(crate) async fn admin_session(
    app: &App,
    headers: &HeaderMap,
    here: &str,
) -> Result<(Arc<Auth>, Session), Response> {
    let Some(auth) = app.auth.clone() else {
        return Err(not_found());
    };
    match auth.session(headers).await {
        Ok(Some((s, _))) if auth.is_admin(&s.user.email) => Ok((auth, s)),
        Ok(Some(_)) => Err(not_found()),
        Ok(None) => Err(sign_in_first(here)),
        Err(e) => Err(broken(app, headers, e)),
    }
}

/// Anyone signed in (the profile), or the way to sign in first.
pub(crate) async fn user_session(
    app: &App,
    headers: &HeaderMap,
    here: &str,
) -> Result<(Arc<Auth>, Session), Response> {
    let Some(auth) = app.auth.clone() else {
        return Err(not_found());
    };
    match auth.session(headers).await {
        Ok(Some((s, _))) => Ok((auth, s)),
        Ok(None) => Err(sign_in_first(here)),
        Err(e) => Err(broken(app, headers, e)),
    }
}

/// The note after a form was sent ([`flash`]): saved, or why not.
fn notice(t: &Text, m: Option<&str>) -> String {
    match m {
        Some("saved") => format!(r#"<p class="ok">{}</p>"#, esc(t.saved)),
        Some("taken") => format!(r#"<p class="bad">{}</p>"#, esc(t.nick_taken)),
        Some("invalid") => format!(r#"<p class="bad">{}</p>"#, esc(t.nick_invalid)),
        Some("ended") => format!(r#"<p class="ok">{}</p>"#, esc(t.sessions_ended)),
        _ => String::new(),
    }
}

/// The note to come back with after setting a nickname.
fn nick_note(r: std::result::Result<(), NickError>) -> &'static str {
    match r {
        Ok(()) => "saved",
        Err(NickError::Taken) => "taken",
        Err(NickError::Invalid) => "invalid",
    }
}

/// An admin page: the frame around `body`, with the menu on `tab`.
pub(crate) struct AdminPage<'a> {
    pub(crate) t: &'static Text,
    pub(crate) s: &'a Session,
    pub(crate) tab: Tab,
    /// The admin menu (else only the profile).
    pub(crate) admin: bool,
    pub(crate) here: &'a str,
    pub(crate) body: String,
    pub(crate) keys: &'a [ui::Key<'a>],
    pub(crate) cookie: Option<HeaderValue>,
}

impl AdminPage<'_> {
    pub(crate) fn respond(self, app: &App) -> Response {
        let out = ui::button(
            "/auth/logout",
            &self.s.csrf,
            &[],
            self.t.sign_out,
            "link",
            "",
        );
        let fonts = fonts(app);
        let html = Page {
            t: self.t,
            title: self.t.admin,
            fonts_css: fonts.as_deref(),
            tab: Some(self.tab),
            admin: self.admin,
            user: Some((&self.s.user.email, out)),
            here: self.here,
            single: false,
            body: &self.body,
            keys: self.keys,
        }
        .render();
        own(StatusCode::OK, html, self.cookie)
    }
}

/// The mark of a log entry: ✓ signed in, ✗ refused (blocked), ! failed, ◄ signed out.
fn event_mark(e: Event) -> &'static str {
    match e {
        Event::In => r#"<span class="mark ok">✓</span>"#,
        Event::Blocked => r#"<span class="mark bad">✗</span>"#,
        Event::Failed => r#"<span class="mark gold">!</span>"#,
        Event::Out => r#"<span class="mark"><span class="tri tri-h">◀</span></span>"#,
        Event::Moved => r#"<span class="mark gold">⇄</span>"#,
        Event::Limit => r#"<span class="mark bad">≥</span>"#,
    }
}

fn event_name(t: &Text, e: Event) -> &'static str {
    match e {
        Event::In => t.ev_in,
        Event::Blocked => t.ev_blocked,
        Event::Failed => t.ev_failed,
        Event::Out => t.ev_out,
        Event::Moved => t.ev_moved,
        Event::Limit => t.ev_limit,
    }
}

/// What an admin page shows: the user or log entry picked (in its path), the note after
/// a form ([`flash`]).
struct AdminQuery {
    /// The selected user.
    u: Option<i64>,
    /// The selected log entry.
    e: Option<i64>,
    /// After a form: how it went.
    m: Option<String>,
}

async fn admin(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    id: Option<Path<i64>>,
) -> Response {
    let q = AdminQuery {
        u: id.map(|Path(u)| u),
        e: None,
        m: flash(&headers),
    };
    let here = match q.u {
        Some(u) => format!("/admin/users/{u}"),
        None => "/admin".to_owned(),
    };
    let (auth, s) = match admin_session(&app, &headers, &here).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let users = match auth.db.users().await {
        Ok(u) => u,
        Err(e) => return broken(&app, &headers, e),
    };
    let at =
        q.u.and_then(|id| users.iter().position(|u| u.id == id))
            .unwrap_or(0);

    // the list: a selection bar, a mark at the end (★ admin, ✗ blocked, ● the rest)
    let mut list = String::new();
    for (i, u) in users.iter().enumerate() {
        let mark = if u.blocked {
            r#"<span class="mark bad">✗</span>"#
        } else if auth.is_admin(&u.email) {
            r#"<span class="mark gold">★</span>"#
        } else {
            r#"<span class="mark ok">●</span>"#
        };
        list.push_str(&format!(
            r#"<a class="row{}" href="/admin/users/{}"><span>· {}</span>{mark}</a>"#,
            if i == at { " sel" } else { "" },
            u.id,
            esc(&u.email),
        ));
    }
    if users.is_empty() {
        list.push_str(&format!(r#"<p class="dim">{}</p>"#, esc(t.nobody)));
    }
    let list = ui::frame(
        "list focus",
        &format!(
            "{} {}/{}",
            esc(t.users),
            if users.is_empty() { 0 } else { at + 1 },
            users.len()
        ),
        &list,
    );

    // the selected user's details, actions and recent sign-ins
    let (details, recent) = match users.get(at) {
        Some(u) => {
            let role = if auth.is_admin(&u.email) {
                format!(
                    r#"<span class="gold">{}</span> <span class="dim">(SITE_ADMINS)</span>"#,
                    esc(t.administrator)
                )
            } else {
                esc(t.user)
            };
            let status = if u.blocked {
                format!(r#"<span class="bad">{}</span>"#, esc(t.blocked))
            } else {
                format!(r#"<span class="ok">{}</span>"#, esc(t.active))
            };
            let id = u.id.to_string();
            let action = if u.id == s.user.id {
                format!(r#"<span class="dim">{}</span>"#, esc(t.you))
            } else if u.blocked {
                ui::button(
                    "/admin/users/block",
                    &s.csrf,
                    &[("id", &id), ("blocked", "0")],
                    t.unblock,
                    "",
                    "b",
                )
            } else {
                ui::button(
                    "/admin/users/block",
                    &s.csrf,
                    &[("id", &id), ("blocked", "1")],
                    t.block,
                    "danger",
                    "b",
                )
            };
            let action = if u.id == s.user.id {
                action
            } else {
                format!(
                    "{action}{}",
                    ui::button(
                        "/admin/users/sessions",
                        &s.csrf,
                        &[("id", &id)],
                        t.end_all,
                        "danger",
                        ""
                    )
                )
            };
            let nick = format!(
                "{}{}",
                ui::nick_form("/admin/users/nick", &s.csrf, &[("id", &id)], t, &u.nick),
                notice(t, q.m.as_deref())
            );
            let details = format!(
                r#"<dl class="kv">
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{nick}</dd>
<dt>{}</dt><dd>{role}</dd>
<dt>{}</dt><dd>{status}</dd>
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{}</dd>
</dl>
<div class="actions">{action}</div>"#,
                esc(t.email),
                esc(&u.email),
                esc(t.google_name),
                esc(&u.name),
                esc(t.nick),
                esc(t.role),
                esc(t.status),
                esc(t.first),
                ui::time(u.created),
                esc(t.last),
                ui::time(u.last_login),
            );
            let entries = match auth.db.log_entries(Some(u.id), 5).await {
                Ok(e) => e,
                Err(e) => return broken(&app, &headers, e),
            };
            let mut recent = String::new();
            if entries.is_empty() {
                recent.push_str(&format!(r#"<p class="dim">{}</p>"#, esc(t.empty)));
            } else {
                recent.push_str(r#"<div class="entries">"#);
                for e in &entries {
                    recent.push_str(&format!(
                        r#"<a href="/admin/log/{}">{}</a><span>{} {}</span><span class="dim">{}</span>"#,
                        e.id,
                        ui::time(e.time),
                        event_mark(e.event),
                        esc(event_name(t, e.event)),
                        esc(&e.ip),
                    ));
                }
                recent.push_str("</div>");
            }
            recent.push_str(&format!(
                r#"<div class="actions"><a href="/admin/log">{}</a></div>"#,
                ui::tri(&esc(t.all_entries))
            ));
            (details, recent)
        }
        None => (
            format!(r#"<p class="dim">{}</p>"#, esc(t.select)),
            String::new(),
        ),
    };
    let notes = format!(
        r#"<div class="legend-line"><span><span class="gold">★</span> {}</span><span><span class="ok">●</span> {}</span><span><span class="bad">✗</span> {}</span></div>
<p class="dim">{}</p>"#,
        esc(t.administrator),
        esc(t.active),
        esc(t.blocked),
        esc(t.users_note)
    );
    let mut side = ui::frame("", &esc(t.details), &details);
    if !recent.is_empty() {
        side.push_str(&ui::frame("", &esc(t.recent), &recent));
    }
    if let Some(u) = users.get(at) {
        let taken = files_taken(&auth, t, u.id).await;
        let limits = limits_of(&app, &auth, t, &s, u, q.m.as_deref()).await;
        let (taken, limits) = match (taken, limits) {
            (Ok(f), Ok(l)) => (f, l),
            (Err(e), _) | (_, Err(e)) => return broken(&app, &headers, e),
        };
        side.push_str(&ui::frame("", &esc(t.files_day), &taken));
        side.push_str(&ui::frame("", &esc(t.limits), &limits));
    }
    let back = users.get(at).map(|u| u.id);
    match site_limits_frame(&app, &auth, t, &s, back, q.m.as_deref()).await {
        Ok(limits) => side.push_str(&ui::frame("", &esc(t.limits_site), &limits)),
        Err(e) => return broken(&app, &headers, e),
    }
    side.push_str(&ui::frame("", &esc(t.legend), &notes));
    AdminPage {
        t,
        s: &s,
        tab: Tab::Users,
        admin: true,
        here: &here,
        body: format!(r#"{list}<div class="side">{side}</div>"#),
        keys: &[
            ("↑↓", t.key_select, ""),
            ("Enter", t.key_fields, "press:enter"),
            ("Esc", t.key_back, "press:escape"),
            ("B", t.key_block, "press:b"),
            (ui::MENU, t.key_menu, ""),
            ("Q", t.to_site.trim_start_matches("◄ "), "/"),
        ],
        cookie: None,
    }
    .respond(&app)
}

/// How many log entries the log page lists.
const LOG_PAGE: i64 = 500;

async fn admin_log(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    id: Option<Path<i64>>,
) -> Response {
    let q = AdminQuery {
        u: None,
        e: id.map(|Path(e)| e),
        m: flash(&headers),
    };
    let here = match q.e {
        Some(e) => format!("/admin/log/{e}"),
        None => "/admin/log".to_owned(),
    };
    let (auth, s) = match admin_session(&app, &headers, &here).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let entries: Vec<LogEntry> = match auth.db.log_entries(None, LOG_PAGE).await {
        Ok(e) => e,
        Err(e) => return broken(&app, &headers, e),
    };
    let at =
        q.e.and_then(|id| entries.iter().position(|e| e.id == id))
            .unwrap_or(0);

    let mut list = String::new();
    for (i, e) in entries.iter().enumerate() {
        // the user, or for a sign-in that found none, where it came from
        let who = [&e.email, &e.ip]
            .into_iter()
            .find(|v| !v.is_empty())
            .map_or("—", |v| v.as_str());
        list.push_str(&format!(
            r#"<a class="row{}" href="/admin/log/{}"><span>{} {}</span>{}</a>"#,
            if i == at { " sel" } else { "" },
            e.id,
            ui::time(e.time),
            esc(who),
            event_mark(e.event),
        ));
    }
    if entries.is_empty() {
        list.push_str(&format!(r#"<p class="dim">{}</p>"#, esc(t.empty)));
    }
    let list = ui::frame(
        "list focus",
        &format!(
            "{} {}/{}",
            esc(t.log),
            if entries.is_empty() { 0 } else { at + 1 },
            entries.len()
        ),
        &list,
    );
    let or_dash = |v: &str| {
        if v.is_empty() {
            "—".to_owned()
        } else {
            esc(v)
        }
    };
    let details = match entries.get(at) {
        Some(e) => {
            let user = match e.user_id {
                Some(id) => format!(r#"<a href="/admin/users/{id}">{}</a>"#, esc(&e.email)),
                None => r#"<span class="dim">—</span>"#.to_owned(),
            };
            let why = if e.detail.is_empty() {
                String::new()
            } else {
                format!("<dt>{}</dt><dd>{}</dd>", esc(t.why), esc(&e.detail))
            };
            format!(
                r#"<dl class="kv">
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{} {}</dd>
<dt>{}</dt><dd>{user}</dd>
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{}</dd>
{why}</dl>"#,
                esc(t.time),
                ui::time(e.time),
                esc(t.event),
                event_mark(e.event),
                esc(event_name(t, e.event)),
                esc(t.user),
                esc(t.ip),
                or_dash(&e.ip),
                esc(t.browser),
                or_dash(&e.agent),
            )
        }
        None => format!(r#"<p class="dim">{}</p>"#, esc(t.select)),
    };
    let notes = format!(
        r#"<div class="legend-line"><span><span class="ok">✓</span> {}</span><span><span class="bad">✗</span> {}</span><span><span class="gold">!</span> {}</span><span><span class="tri tri-h">◀</span> {}</span></div>
<p class="dim">{}</p>"#,
        esc(t.ev_in),
        esc(t.ev_blocked),
        esc(t.ev_failed),
        esc(t.ev_out),
        esc(&t.log_note.replace("{days}", &LOG_DAYS.to_string()))
    );
    AdminPage {
        t,
        s: &s,
        tab: Tab::Log,
        admin: true,
        here: &here,
        body: format!(
            r#"{list}<div class="side">{}{}</div>"#,
            ui::frame("", &esc(t.details), &details),
            ui::frame("", &esc(t.legend), &notes),
        ),
        keys: &[
            ("↑↓", t.key_select, ""),
            ("Enter", t.key_fields, "press:enter"),
            ("Esc", t.key_back, "press:escape"),
            (ui::MENU, t.key_menu, ""),
            ("Q", t.to_site.trim_start_matches("◄ "), "/"),
        ],
        cookie: None,
    }
    .respond(&app)
}

/// The script of the application's pages (not secret: no session needed); its name changes
/// with it, so it is kept for a year.
async fn admin_js() -> Response {
    script(ui::ADMIN_JS)
}

/// A script with the hash of its contents in its name: kept for a year.
pub(crate) fn script(text: &'static str) -> Response {
    let mut r = text.into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/javascript; charset=utf-8"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    r
}

#[derive(Deserialize)]
struct BlockForm {
    csrf: String,
    id: i64,
    blocked: u8,
}

async fn block(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<BlockForm>,
) -> Response {
    let (auth, s) = match admin_session(&app, &headers, "/admin").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.admin, t.stale_form);
    }
    if f.id != s.user.id
        && let Err(e) = auth.db.set_blocked(f.id, f.blocked != 0).await
    {
        return broken(&app, &headers, e);
    }
    see_other(&format!("/admin/users/{}", f.id), &[])
}

/// The admin card's closed files of a user: the last day's count and bytes, the latest
/// ones (hour, file, how much, from where).
async fn files_taken(auth: &Auth, t: &Text, user: i64) -> anyhow::Result<String> {
    let (n, bytes, rows) = (auth.db).file_usage(user, auth::now() - 86_400, 8).await?;
    let gb = format!("{:.1}", bytes as f64 / f64::from(1u32 << 30));
    let mut out = format!(
        "<p>{}</p>",
        esc(&t
            .files_summary
            .replace("{n}", &n.to_string())
            .replace("{gb}", &gb))
    );
    if rows.is_empty() {
        out.push_str(&format!(r#"<p class="dim">{}</p>"#, esc(t.files_none)));
        return Ok(out);
    }
    // a row: the hour, the album and the file (cut to the frame, the whole path on
    // hover), the size; under it where from
    out.push_str(r#"<div class="files">"#);
    for r in &rows {
        let name: Vec<&str> = r.path.rsplit('/').take(2).collect();
        let name = name.into_iter().rev().collect::<Vec<_>>().join(" / ");
        out.push_str(&format!(
            r#"<span>{}</span><span class="name" title="{}">{}</span><span class="size dim">{}</span><span class="from dim">{} · {}</span>"#,
            ui::time(r.hour * 3600),
            esc(&r.path),
            esc(&name),
            // nothing went through the site (a redirect to the storage): no size
            if r.bytes > 0 {
                format!("{:.0} MB", r.bytes as f64 / 1e6)
            } else {
                String::new()
            },
            esc(&r.ip),
            esc(&ui::device(&r.agent)),
        ));
    }
    out.push_str("</div>");
    Ok(out)
}

/// A limit as a field shows it: files an hour; bytes a day in GB.
fn limit_texts(l: Limits) -> [String; 2] {
    [
        l.files_per_hour.to_string(),
        (l.bytes_per_day >> 30).to_string(),
    ]
}

/// How a limits form went ([`flash`]: `<prefix>saved`, `<prefix>bad`).
fn limits_notice(t: &Text, m: Option<&str>, prefix: &str) -> String {
    match m.and_then(|m| m.strip_prefix(prefix)) {
        Some("saved") => format!(r#"<p class="ok">{}</p>"#, esc(t.saved)),
        Some("bad") => format!(r#"<p class="bad">{}</p>"#, esc(t.limits_bad)),
        _ => String::new(),
    }
}

/// The admin card's limits of a user: their own (empty: the site's, shown as placeholders).
async fn limits_of(
    app: &App,
    auth: &Auth,
    t: &Text,
    s: &Session,
    u: &User,
    m: Option<&str>,
) -> anyhow::Result<String> {
    if auth.is_admin(&u.email) {
        return Ok(format!(r#"<p class="dim">{}</p>"#, esc(t.limits_admin)));
    }
    let site = app.limits.site(&auth.db).await?;
    let (files, gb) = auth.db.user_limits(u.id).await?;
    let own = [
        files.map(|v| v.to_string()).unwrap_or_default(),
        gb.map(|v| v.to_string()).unwrap_or_default(),
    ];
    let shown = limit_texts(site);
    let id = u.id.to_string();
    Ok(format!(
        r#"{}<p class="dim">{}</p>{}"#,
        ui::limits_form(
            "/admin/users/limits",
            &s.csrf,
            &[("id", &id)],
            t,
            [&own[0], &own[1]],
            [&shown[0], &shown[1]],
        ),
        esc(&t
            .limits_user_hint
            .replace("{files}", &shown[0])
            .replace("{gb}", &shown[1])),
        limits_notice(t, m, "lim_")
    ))
}

/// Everyone's limits (empty: the program's, its options).
async fn site_limits_frame(
    app: &App,
    auth: &Auth,
    t: &Text,
    s: &Session,
    back: Option<i64>,
    m: Option<&str>,
) -> anyhow::Result<String> {
    let (_, own) = (auth.db.limits(0, [usage::FILES_KEY, usage::GB_KEY])).await?;
    let own = own.map(Option::unwrap_or_default);
    let shown = limit_texts(app.limits);
    let back = back.map(|u| u.to_string()).unwrap_or_default();
    Ok(format!(
        r#"{}<p class="dim">{}</p>{}"#,
        ui::limits_form(
            "/admin/limits",
            &s.csrf,
            &[("u", &back)],
            t,
            [&own[0], &own[1]],
            [&shown[0], &shown[1]],
        ),
        esc(&t
            .limits_site_hint
            .replace("{files}", &shown[0])
            .replace("{gb}", &shown[1])),
        limits_notice(t, m, "site_")
    ))
}

/// A limit as typed: empty — none set; a whole number up to `usage::MAX_SETTING`; else
/// not taken.
fn limit_value(s: &str) -> Result<Option<i64>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if s.len() > 7 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    match s.parse::<i64>() {
        Ok(v) if v <= usage::MAX_SETTING => Ok(Some(v)),
        _ => Err(()),
    }
}

#[derive(Deserialize)]
struct LimitsForm {
    csrf: String,
    #[serde(default)]
    files: String,
    #[serde(default)]
    gb: String,
    /// The user: whose limits (/admin/users/limits), whose card to come back to (/admin/limits).
    id: Option<i64>,
    u: Option<String>,
}

/// An administrator sets a user's own limits.
async fn user_limits(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<LimitsForm>,
) -> Response {
    let (auth, s) = match admin_session(&app, &headers, "/admin").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(id) = f.id else {
        return see_other("/admin", &[]);
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.admin, t.stale_form);
    }
    let m = match (limit_value(&f.files), limit_value(&f.gb)) {
        (Ok(files), Ok(gb)) => match auth.db.set_user_limits(id, files, gb).await {
            Ok(()) => "lim_saved",
            Err(e) => {
                qlog::error!("лимиты пользователя: {e:#}");
                "lim_bad"
            }
        },
        _ => "lim_bad",
    };
    back(&format!("/admin/users/{id}"), m)
}

/// An administrator sets everyone's limits.
async fn site_limits(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<LimitsForm>,
) -> Response {
    let (auth, s) = match admin_session(&app, &headers, "/admin").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.admin, t.stale_form);
    }
    let to =
        f.u.as_deref()
            .and_then(|u| u.parse::<i64>().ok())
            .map_or_else(|| "/admin".to_owned(), |u| format!("/admin/users/{u}"));
    let m = match (limit_value(&f.files), limit_value(&f.gb)) {
        (Ok(files), Ok(gb)) => {
            let (files, gb) = (files.map(|v| v.to_string()), gb.map(|v| v.to_string()));
            let both = [
                (usage::FILES_KEY, files.as_deref()),
                (usage::GB_KEY, gb.as_deref()),
            ];
            match auth.db.set_settings(&both).await {
                Ok(()) => "site_saved",
                Err(e) => {
                    qlog::error!("лимиты для всех: {e:#}");
                    "site_bad"
                }
            }
        }
        _ => "site_bad",
    };
    back(&to, m)
}

/// The profile's sessions: each one's browser, address, sign-in and last use; end one (not
/// this browser's: that is «sign out»), end all the others.
async fn sessions_list(
    auth: &Auth,
    s: &Session,
    headers: &HeaderMap,
    t: &Text,
    m: Option<&str>,
) -> anyhow::Result<String> {
    let current = auth.session_hash(headers).unwrap_or_default();
    let list = (auth.db)
        .user_sessions(s.user.id, auth::now(), &current)
        .await?;
    let mut rows = String::new();
    if m == Some("ended") {
        rows.push_str(&format!(r#"<p class="ok">{}</p>"#, esc(t.sessions_ended)));
    }
    for x in &list {
        let end = if x.current {
            format!(r#"<span class="gold">{}</span>"#, esc(t.this_device))
        } else {
            ui::button(
                "/account/sessions/end",
                &s.csrf,
                &[("id", &x.id.to_string())],
                t.end_session,
                "link danger",
                "",
            )
        };
        rows.push_str(&format!(
            r#"<div class="pk"><span class="pk-name">{}</span><span class="dim">{}</span><span class="dim">{} {}</span><span class="dim">{} {}</span>{end}</div>"#,
            esc(&ui::device(&x.agent)),
            esc(if x.ip.is_empty() { "?" } else { &x.ip }),
            esc(t.sess_since),
            ui::time(x.created),
            esc(t.sess_used),
            ui::time(x.last_seen),
        ));
    }
    let others = if list.iter().any(|x| !x.current) {
        format!(
            r#"<div class="actions">{}</div>"#,
            ui::button(
                "/account/sessions/others",
                &s.csrf,
                &[],
                t.end_others,
                "danger",
                ""
            )
        )
    } else {
        String::new()
    };
    Ok(format!(
        r#"{rows}{others}<p class="note">{}</p>"#,
        esc(t.sessions_note)
    ))
}

#[derive(Deserialize)]
struct SessionForm {
    csrf: String,
    id: i64,
}

/// Ends one of the user's own sessions (another browser's).
async fn end_session(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<SessionForm>,
) -> Response {
    let (auth, s) = match user_session(&app, &headers, "/account").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.profile, t.stale_form);
    }
    if let Err(e) = auth.db.end_user_session(s.user.id, f.id).await {
        return broken(&app, &headers, e);
    }
    back("/account", "ended")
}

/// Ends all the user's sessions but this browser's.
async fn end_others(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<CsrfForm>,
) -> Response {
    let (auth, s) = match user_session(&app, &headers, "/account").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.profile, t.stale_form);
    }
    let keep = auth.session_hash(&headers).unwrap_or_default();
    let client = Client::of(&headers);
    if let Err(e) = auth.end_sessions(&s.user, &keep, &client).await {
        return broken(&app, &headers, e);
    }
    back("/account", "ended")
}

#[derive(Deserialize)]
struct UserForm {
    csrf: String,
    id: i64,
}

/// An administrator ends all sessions of a user (not their own: that is «sign out»).
async fn admin_end_sessions(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<UserForm>,
) -> Response {
    let (auth, s) = match admin_session(&app, &headers, "/admin").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.admin, t.stale_form);
    }
    if f.id != s.user.id {
        match auth.db.end_sessions(f.id, "").await {
            Ok(n) if n > 0 => {
                let user = auth.db.user(f.id).await.ok().flatten();
                auth.log(
                    Event::Out,
                    user.as_ref(),
                    &format!("сессии завершил администратор: {n}"),
                    &Client::of(&headers),
                )
                .await;
            }
            Ok(_) => {}
            Err(e) => return broken(&app, &headers, e),
        }
    }
    back(&format!("/admin/users/{}", f.id), "ended")
}

#[derive(Deserialize)]
struct NickForm {
    csrf: String,
    nick: String,
    /// The user (an administrator's form); none: one's own.
    id: Option<i64>,
}

/// An administrator sets a user's nickname.
async fn admin_nick(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<NickForm>,
) -> Response {
    let (auth, s) = match admin_session(&app, &headers, "/admin").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(id) = f.id else {
        return see_other("/admin", &[]);
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.admin, t.stale_form);
    }
    match auth.db.set_nick(id, &f.nick).await {
        Ok(r) => back(&format!("/admin/users/{id}"), nick_note(r)),
        Err(e) => broken(&app, &headers, e),
    }
}

/// The signed-in user's own page: the nickname.
async fn account(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Response {
    let m = flash(&headers);
    let here = "/account".to_owned();
    let (auth, s) = match user_session(&app, &headers, &here).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let u = &s.user;
    let inner = format!(
        r#"<dl class="kv">
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{}</dd>
<dt>{}</dt><dd>{}{}<p class="note">{}</p></dd>
<dt>{}</dt><dd>{}</dd>
</dl>"#,
        esc(t.email),
        esc(&u.email),
        esc(t.google_name),
        esc(&u.name),
        esc(t.nick),
        ui::nick_form("/account/nick", &s.csrf, &[], t, &u.nick),
        notice(t, m.as_deref()),
        esc(t.nick_hint),
        esc(t.first),
        ui::time(u.created),
    );
    let keys_list = match auth.db.passkeys(u.id).await {
        Ok(k) => k,
        Err(e) => return broken(&app, &headers, e),
    };
    let sessions = sessions_list(&auth, &s, &headers, t, m.as_deref()).await;
    let devices = crate::device::list(&auth, u.id, &s.csrf, t, m.as_deref()).await;
    let (sessions, devices) = match (sessions, devices) {
        (Ok(s), Ok(d)) => (s, d),
        (Err(e), _) | (_, Err(e)) => return broken(&app, &headers, e),
    };
    let mut rows = String::new();
    for p in &keys_list {
        let used = if p.last_used > 0 {
            ui::time(p.last_used)
        } else {
            esc(t.pk.never)
        };
        rows.push_str(&format!(
            r#"<div class="pk"><span class="pk-name">{}</span><span class="dim">{} {}</span><span class="dim">{} {used}</span><form method="post" action="/account/passkeys/delete" data-confirm="{}"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="id" value="{}"><button type="submit" class="link danger">{}</button></form></div>"#,
            esc(&p.name),
            esc(t.pk.added_on),
            ui::time(p.created),
            esc(t.pk.used),
            esc(t.pk.confirm),
            esc(&s.csrf),
            p.id,
            esc(t.pk.delete),
        ));
    }
    if keys_list.is_empty() {
        rows = format!(r#"<p class="dim">{}</p>"#, esc(t.pk.none));
    }
    let pk_note = match m.as_deref() {
        Some("pk-added") => format!(r#"<p class="ok">{}</p>"#, esc(t.pk.added)),
        Some("pk-deleted") => format!(r#"<p class="ok">{}</p>"#, esc(t.pk.deleted)),
        _ => String::new(),
    };
    let passkeys = format!(
        r#"{pk_note}{rows}<div class="actions"><button type="button" data-passkey-add data-key="p" data-csrf="{}" data-unsupported="{}" data-player="{}" data-title="{}" data-failed="{}" data-exists="{}" hidden>{}</button></div><p class="bad msg" data-passkey-msg hidden></p><p class="note">{}</p>"#,
        esc(&s.csrf),
        esc(t.pk.unsupported),
        app.pages
            .get()
            .and_then(|p| p.player_js)
            .map(|p| esc(&format!("/{p}")))
            .unwrap_or_default(),
        esc(t.pk.title),
        esc(t.pk.failed),
        esc(t.pk.exists),
        esc(t.pk.add),
        esc(t.pk.hint),
    );
    let body = format!(
        "{}{}{}{}",
        ui::frame("focus", &esc(t.profile), &inner),
        shown_sections(&app, &auth, &s, t, m.as_deref()),
        ui::frame("", &esc(t.pk.title), &passkeys),
        ui::frame("", &esc(t.sessions), &sessions)
    ) + &ui::frame("", &esc(t.app.devices), &devices);
    let admin = auth.is_admin(&u.email);
    let keys: &[ui::Key] = &[
        ("↑↓", t.key_fields, ""),
        ("P", "passkey", "press:p"),
        (ui::MENU, t.key_menu, ""),
        ("Q", t.to_site.trim_start_matches("◄ "), "/"),
    ];
    let out = ui::button("/auth/logout", &s.csrf, &[], t.sign_out, "link", "");
    let fonts = fonts(&app);
    let html = Page {
        t,
        title: t.profile,
        fonts_css: fonts.as_deref(),
        tab: Some(Tab::Profile),
        admin,
        user: Some((&u.email, out)),
        here: "/account",
        single: true,
        body: &body,
        keys: if admin { keys } else { &keys[1..] },
    }
    .render();
    own(StatusCode::OK, html, None)
}

/// The sections of the last build a signed-in user may see, in the site's order.
pub(crate) fn sections_of(app: &App, user: &User, admin: bool) -> Vec<SectionDef> {
    let built = app.pages.get().map(|p| p.sections).unwrap_or_default();
    let defs = section_defs(app).unwrap_or_default();
    defs.iter()
        .filter(|d| built.contains(&d.id))
        .filter(|d| crate::sections::can_see(d, Some((user.id, admin))))
        .cloned()
        .collect()
}

/// The profile's sections: which of them the user wants in the lists; nothing to choose from —
/// no pane.
fn shown_sections(app: &App, auth: &Auth, s: &Session, t: &Text, m: Option<&str>) -> String {
    let all = sections_of(app, &s.user, auth.is_admin(&s.user.email));
    if all.is_empty() {
        return String::new();
    }
    let ticks: String = all
        .iter()
        .map(|d| {
            let id = esc(&d.id);
            let on = if s.user.hidden.contains(&d.id) { "" } else { " checked" };
            // `of`: offered, so one added since is not taken for unticked
            format!(
                r#"<label><input type="hidden" name="of" value="{id}"><input type="checkbox" name="show" value="{id}"{on}> {}</label>"#,
                esc(&d.label)
            )
        })
        .collect();
    let note = match m {
        Some("sections") => format!(r#"<p class="ok">{}</p>"#, esc(t.saved)),
        _ => String::new(),
    };
    let inner = format!(
        r#"<form method="post" action="/account/sections" data-watch><input type="hidden" name="csrf" value="{}"><div class="checks">{ticks}</div>{note}<div class="actions"><button type="submit">{}</button></div><p class="note">{}</p></form>"#,
        esc(&s.csrf),
        esc(t.save),
        esc(t.sections_own)
    );
    ui::frame("", &esc(t.sections), &inner)
}

/// A user chooses which sections stand in their lists.
async fn account_sections(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let (auth, s) = match user_session(&app, &headers, "/account").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let all = |key: &str| -> Vec<&str> {
        let of = fields.iter().filter(|(k, _)| k == key);
        of.map(|(_, v)| v.as_str()).collect()
    };
    let csrf = all("csrf").first().copied().unwrap_or_default().to_owned();
    if !auth.form_ok(&headers, &s, &csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.profile, t.stale_form);
    }
    let (of, ticked) = (all("of"), all("show"));
    let theirs = sections_of(&app, &s.user, auth.is_admin(&s.user.email));
    let (show, hide): (Vec<&str>, Vec<&str>) = theirs
        .iter()
        .map(|d| d.id.as_str())
        .filter(|id| of.contains(id))
        .partition(|id| ticked.contains(id));
    match auth.db.set_hidden(s.user.id, &hide, &show).await {
        Ok(()) => back("/account", "sections"),
        Err(e) => broken(&app, &headers, e),
    }
}

/// A user sets their own nickname.
async fn account_nick(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<NickForm>,
) -> Response {
    let (auth, s) = match user_session(&app, &headers, "/account").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        let (t, _) = ui::language(&headers, None);
        return message(&app, t, StatusCode::FORBIDDEN, t.profile, t.stale_form);
    }
    match auth.db.set_nick(s.user.id, &f.nick).await {
        Ok(r) => back("/account", nick_note(r)),
        Err(e) => broken(&app, &headers, e),
    }
}
