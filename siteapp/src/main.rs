//! siteapp: serves the site's pages from memory and rebuilds the site in the background
//! (on start, every `--rescan` and on SIGHUP), writing the same files sitegen writes
//! (catalog, playlists, Gopher menus, the web's own files) for Caddy and gopherd. With a
//! Google OAuth client it also signs people in and serves the admin pages.

#![forbid(unsafe_code)]

use anyhow::{Context, Result, bail};
use axum::Router;
use axum::extract::State as Shared;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use siteapp::Pages;
use siteapp::auth::{Auth, Google};
use siteapp::db::Db;
use siteapp::routes::{self, App as AppState};
use sitegen::site::{self, Settings};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;

const APP_HELP: &str = "\
  --listen <АДРЕС>      адрес страниц сайта (по умолчанию 127.0.0.1:8082)
  --health <АДРЕС>      адрес проверок: GET /health — 200, когда страницы готовы,
                        иначе 503 (по умолчанию 127.0.0.1:8083)
  --rescan <ЧАСЫ>       пересобирать сайт каждые столько часов, можно дробью
                        (по умолчанию 6; 0 — только при запуске и по SIGHUP)
  --public-url <URL>    адрес сайта снаружи, https://<домен> (по умолчанию
                        $SITE_PUBLIC_URL): обратный адрес входа Google
  --db <ФАЙЛ>           база приложения, SQLite (по умолчанию <сборка>/siteapp.db)

Вход через Google включается, когда заданы --public-url, $GOOGLE_CLIENT_ID и
$GOOGLE_CLIENT_SECRET; $SITE_ADMINS — e-mail администраторов через запятую.";

struct App {
    listen: SocketAddr,
    health: SocketAddr,
    rescan: Option<Duration>,
    public_url: Option<String>,
    db: Option<PathBuf>,
}

fn parse() -> Result<Option<(Settings, App)>> {
    let usage = format!(
        "Использование: siteapp [ПАРАМЕТРЫ]\n\n\
         Сайт как приложение: страницы из памяти, медиатека пересканируется фоном\n\
         (при запуске, по расписанию и по SIGHUP). Файлы сборки — как у sitegen.\n\n\
         Параметры:\n{APP_HELP}\n\nПараметры сборки (как у sitegen):\n{}\n  -h, --help            эта справка",
        site::OPTIONS_HELP
    );
    let mut listen = "127.0.0.1:8082".to_owned();
    let mut health = "127.0.0.1:8083".to_owned();
    let mut rescan = "6".to_owned();
    let mut public_url = std::env::var("SITE_PUBLIC_URL")
        .ok()
        .filter(|v| !v.is_empty());
    let mut db = None;
    let settings = Settings::parse(std::env::args().skip(1), &usage, &mut |arg, value| {
        match arg {
            "--listen" => listen = value()?,
            "--health" => health = value()?,
            "--rescan" => rescan = value()?,
            "--public-url" => public_url = Some(value()?),
            "--db" => db = Some(PathBuf::from(value()?)),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    let Some(settings) = settings else {
        return Ok(None);
    };
    let addr = |name: &str, v: &str| -> Result<SocketAddr> {
        v.parse()
            .with_context(|| format!("некорректный {name}: {v:?}"))
    };
    let hours: f64 = rescan
        .parse()
        .ok()
        .filter(|h: &f64| h.is_finite() && *h >= 0.0 && *h <= 24.0 * 365.0)
        .with_context(|| format!("некорректный --rescan: {rescan:?}"))?;
    let app = App {
        listen: addr("--listen", &listen)?,
        health: addr("--health", &health)?,
        rescan: (hours > 0.0).then(|| Duration::from_secs_f64(hours * 3600.0)),
        public_url: public_url.map(|u| origin(&u)).transpose()?,
        db,
    };
    if app.listen == app.health {
        bail!("--listen и --health должны различаться");
    }
    Ok(Some((settings, app)))
}

#[tokio::main]
async fn main() -> Result<()> {
    let Some((settings, app)) = parse()? else {
        return Ok(());
    };
    let auth = sign_in(&app, &settings)?;
    let settings = Arc::new(settings);
    let shared = Arc::new(AppState {
        pages: Default::default(),
        auth,
    });
    let rebuild = Arc::new(Notify::new());

    let pages = TcpListener::bind(app.listen)
        .await
        .with_context(|| format!("не удалось открыть {}", app.listen))?;
    let health = TcpListener::bind(app.health)
        .await
        .with_context(|| format!("не удалось открыть {}", app.health))?;
    println!(
        "siteapp: страницы — {}, проверки — {}",
        app.listen, app.health
    );

    tokio::spawn(builder(
        settings,
        shared.clone(),
        rebuild.clone(),
        app.rescan,
    ));
    tokio::spawn(on_hangup(rebuild));
    if let Some(auth) = shared.auth.clone() {
        tokio::spawn(sweep(auth));
    }

    let site = routes::router(shared.clone());
    let checks = Router::new()
        .route("/health", axum::routing::get(ready))
        .with_state(shared);
    let checks = axum::serve(health, checks).with_graceful_shutdown(stop());
    let site = axum::serve(pages, site).with_graceful_shutdown(stop());
    let (a, b) = tokio::join!(site, checks);
    a.context("сервер страниц")?;
    b.context("сервер проверок")?;
    Ok(())
}

async fn ready(Shared(app): Shared<Arc<AppState>>) -> Response {
    match app.pages.get() {
        Some(p) if !p.is_empty() => (StatusCode::OK, "ok").into_response(),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "нет страниц").into_response(),
    }
}

/// Sign-in from the settings: on when the public URL and the Google client are known.
fn sign_in(app: &App, settings: &Settings) -> Result<Option<Arc<Auth>>> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (Some(origin), Some(client_id), Some(client_secret)) = (
        app.public_url.clone(),
        env("GOOGLE_CLIENT_ID"),
        env("GOOGLE_CLIENT_SECRET"),
    ) else {
        println!("Вход выключен: нет --public-url, $GOOGLE_CLIENT_ID или $GOOGLE_CLIENT_SECRET");
        return Ok(None);
    };
    let path = app
        .db
        .clone()
        .unwrap_or_else(|| settings.build.join("siteapp.db"));
    let db = Db::open(&path)?;
    let admins: Vec<String> = env("SITE_ADMINS")
        .unwrap_or_default()
        .split(',')
        .map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    println!(
        "Вход через Google: {origin}, база {}, администраторов {}",
        path.display(),
        admins.len()
    );
    Ok(Some(Arc::new(Auth {
        db,
        google: Google {
            client_id: client_id.trim().to_owned(),
            client_secret: client_secret.trim().to_owned(),
        },
        origin,
        admins,
    })))
}

/// `scheme://host[:port]` of a URL (http or https, nothing after the host).
fn origin(url: &str) -> Result<String> {
    let u = url.trim().trim_end_matches('/');
    let rest = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .with_context(|| format!("--public-url: нужен http:// или https://: {url:?}"))?;
    if rest.is_empty()
        || !rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
    {
        bail!("--public-url: только схема и хост: {url:?}");
    }
    Ok(u.to_ascii_lowercase())
}

/// Builds the site now, then again every `every` and whenever asked (SIGHUP). With
/// `--scan`, the first round renders the last scan's catalog first (if there is one), so
/// the pages are up in a moment rather than after the whole scan.
async fn builder(
    settings: Arc<Settings>,
    app: Arc<AppState>,
    rebuild: Arc<Notify>,
    every: Option<Duration>,
) {
    if settings.scan.is_some() {
        let s = settings.clone();
        let quick = tokio::task::spawn_blocking(move || {
            let catalog = site::read_catalog(&s.build.join("catalog.json"))?;
            site::render(catalog, &s)
        })
        .await;
        if let Ok(Ok(built)) = quick {
            app.pages.set(Pages::new(&built));
            println!("Страницы из прошлого скана: {}", built.pages.len());
        }
    }
    loop {
        let s = settings.clone();
        let result = tokio::task::spawn_blocking(move || -> Result<_> {
            let built = site::build(&s)?;
            site::write(&s, &built)?;
            Ok(built)
        })
        .await;
        match result {
            Ok(Ok(built)) => {
                app.pages.set(Pages::new(&built));
                println!(
                    "Готово: меню Gopher {}, страниц HTML {}",
                    built.menus.len(),
                    built.pages.len()
                );
            }
            Ok(Err(e)) => eprintln!("ошибка сборки: {e:#}"),
            Err(e) => eprintln!("ошибка сборки: {e}"),
        }
        match every {
            Some(d) => {
                tokio::select! {
                    _ = tokio::time::sleep(d) => {}
                    _ = rebuild.notified() => {}
                }
            }
            None => rebuild.notified().await,
        }
    }
}

/// Drops expired sessions and sign-ins, hourly.
async fn sweep(auth: Arc<Auth>) {
    loop {
        tokio::time::sleep(Duration::from_secs(3600)).await;
        let a = auth.clone();
        if let Ok(Err(e)) =
            tokio::task::spawn_blocking(move || a.db.sweep(siteapp::auth::now())).await
        {
            eprintln!("очистка базы: {e:#}");
        }
    }
}

/// SIGHUP: rebuild now.
async fn on_hangup(rebuild: Arc<Notify>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut hup) = signal(SignalKind::hangup()) else {
            eprintln!("SIGHUP недоступен: пересборка только по расписанию");
            return;
        };
        while hup.recv().await.is_some() {
            println!("SIGHUP: пересборка");
            rebuild.notify_one();
        }
    }
    #[cfg(not(unix))]
    let _ = rebuild;
}

/// Resolves on SIGTERM (Kubernetes) or Ctrl+C.
async fn stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = term.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
