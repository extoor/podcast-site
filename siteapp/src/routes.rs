//! The application's routes: the pages (everything else), and with sign-in configured
//! `/auth/…` and the admin pages `/admin…`.

use crate::auth::{self, Auth};
use crate::db::Session;
use crate::ui::{self, esc};
use crate::{Pages, State};
use axum::Router;
use axum::extract::{Form, Query, State as Shared};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use std::sync::Arc;

/// Everything the routes share.
pub struct App {
    pub pages: State,
    /// Sign-in, if configured (the OAuth client and the public origin are known).
    pub auth: Option<Arc<Auth>>,
}

pub fn router(app: Arc<App>) -> Router {
    let mut r = Router::new();
    if app.auth.is_some() {
        r = r
            .route("/auth/google", get(login))
            .route("/auth/google/callback", get(callback))
            .route("/auth/logout", post(logout))
            .route("/admin", get(admin))
            .route("/admin/time.js", get(time_js))
            .route("/admin/users/block", post(block));
    }
    r.fallback(page).with_state(app)
}

async fn page(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    crate::respond(&app.pages, &method, &uri, &headers)
}

/// A response of the application's own pages: never cached (they depend on who asks).
fn own(status: StatusCode, html: String) -> Response {
    let mut r = (status, html).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn see_other(to: &str, cookies: &[HeaderValue]) -> Response {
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

fn fonts(app: &App) -> Option<String> {
    app.pages
        .get()
        .and_then(|p: Arc<Pages>| p.fonts_css.clone())
}

fn message(app: &App, status: StatusCode, title: &str, text: &str) -> Response {
    let body = format!(r#"<p>{}</p><p><a href="/">◄ на главную</a></p>"#, esc(text));
    own(status, ui::page(title, fonts(app).as_deref(), &body))
}

fn not_found() -> Response {
    let mut r = (StatusCode::NOT_FOUND, "404 Not Found").into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

#[derive(Deserialize)]
struct LoginQuery {
    #[serde(rename = "return")]
    return_to: Option<String>,
}

async fn login(Shared(app): Shared<Arc<App>>, Query(q): Query<LoginQuery>) -> Response {
    let Some(auth) = app.auth.clone() else {
        return not_found();
    };
    let to = q.return_to.unwrap_or_else(|| "/".into());
    match tokio::task::spawn_blocking(move || auth.start(&to)).await {
        Ok(Ok((url, cookie))) => see_other(&url, &[cookie]),
        Ok(Err(e)) => {
            eprintln!("вход: {e:#}");
            message(
                &app,
                StatusCode::SERVICE_UNAVAILABLE,
                "Вход",
                "Вход сейчас недоступен, попробуйте позже.",
            )
        }
        Err(_) => message(
            &app,
            StatusCode::INTERNAL_SERVER_ERROR,
            "Вход",
            "Ошибка сервера.",
        ),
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
    if let Some(e) = q.error {
        eprintln!("вход: Google вернул ошибку {e:?}");
        return message(&app, StatusCode::BAD_REQUEST, "Вход", "Вход отменён.");
    }
    let (Some(code), Some(state)) = (q.code, q.state) else {
        return message(&app, StatusCode::BAD_REQUEST, "Вход", "Неполный ответ.");
    };
    match tokio::task::spawn_blocking(move || auth.finish(&headers, &code, &state)).await {
        Ok(Ok((cookies, to))) => see_other(&to, &cookies),
        Ok(Err(e)) => {
            eprintln!("вход не удался: {e:#}");
            message(
                &app,
                StatusCode::BAD_REQUEST,
                "Вход",
                "Войти не удалось. Начните вход заново.",
            )
        }
        Err(_) => message(
            &app,
            StatusCode::INTERNAL_SERVER_ERROR,
            "Вход",
            "Ошибка сервера.",
        ),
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
    match auth.session(&headers) {
        Some((s, hash)) if auth.form_ok(&headers, &s, &f.csrf) => {
            if let Err(e) = auth.db.end_session(&hash) {
                eprintln!("выход: {e:#}");
            }
            see_other("/", &[auth.clear_session()])
        }
        // no session (or a form from elsewhere): nothing to end
        _ => see_other("/", &[]),
    }
}

/// The signed-in administrator, or the response for anyone else: sign in first, or a 404
/// for a user who is not one (the admin pages are not shown to exist).
fn admin_session(
    app: &App,
    headers: &HeaderMap,
    here: &str,
) -> Result<(Arc<Auth>, Session), Response> {
    let Some(auth) = app.auth.clone() else {
        return Err(not_found());
    };
    match auth.session(headers) {
        Some((s, _)) if auth.is_admin(&s.user.email) => Ok((auth, s)),
        Some(_) => Err(not_found()),
        None => Err(see_other(
            &format!("/auth/google?return={}", auth::encode(here)),
            &[],
        )),
    }
}

async fn admin(Shared(app): Shared<Arc<App>>, headers: HeaderMap) -> Response {
    let (auth, s) = match admin_session(&app, &headers, "/admin") {
        Ok(v) => v,
        Err(r) => return r,
    };
    let users = match auth.db.users() {
        Ok(u) => u,
        Err(e) => {
            eprintln!("админка: {e:#}");
            return message(
                &app,
                StatusCode::INTERNAL_SERVER_ERROR,
                "Админка",
                "Ошибка базы.",
            );
        }
    };
    let mut rows = String::new();
    for u in &users {
        let role = if auth.is_admin(&u.email) {
            "админ"
        } else {
            ""
        };
        let state = if u.blocked {
            r#"<span class="bad">заблокирован</span>"#
        } else {
            ""
        };
        let action = if u.id == s.user.id {
            String::new()
        } else if u.blocked {
            ui::button(
                "/admin/users/block",
                &s.csrf,
                &[("id", &u.id.to_string()), ("blocked", "0")],
                "разблокировать",
            )
        } else {
            ui::button(
                "/admin/users/block",
                &s.csrf,
                &[("id", &u.id.to_string()), ("blocked", "1")],
                "заблокировать",
            )
        };
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td class=\"muted\">{}</td><td class=\"muted\">{}</td><td>{role}{state}</td><td>{action}</td></tr>\n",
            esc(&u.email),
            esc(&u.name),
            ui::time(u.created),
            ui::time(u.last_login),
        ));
    }
    let body = format!(
        r#"<div class="bar"><span><a href="/">◄ на сайт</a></span><span>{} {}</span></div>
<p>Пользователи: {}. Время — в часовом поясе браузера.</p>
<table>
<tr><th>E-mail</th><th>Имя</th><th>Первый вход</th><th>Последний вход</th><th></th><th></th></tr>
{rows}</table>"#,
        esc(&s.user.email),
        ui::button("/auth/logout", &s.csrf, &[], "выйти"),
        users.len(),
    );
    own(
        StatusCode::OK,
        ui::page("Админка", fonts(&app).as_deref(), &body),
    )
}

/// The local-time script of the application's pages (not secret: no session needed).
async fn time_js() -> Response {
    let mut r = ui::TIME_JS.into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/javascript; charset=utf-8"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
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
    let (auth, s) = match admin_session(&app, &headers, "/admin") {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !auth.form_ok(&headers, &s, &f.csrf) {
        return message(
            &app,
            StatusCode::FORBIDDEN,
            "Админка",
            "Форма устарела: откройте страницу заново.",
        );
    }
    if f.id != s.user.id
        && let Err(e) = auth.db.set_blocked(f.id, f.blocked != 0)
    {
        eprintln!("админка: {e:#}");
    }
    see_other("/admin", &[])
}
