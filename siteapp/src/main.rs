//! siteapp: builds the site in the background (on start, every `--rescan`, on SIGHUP and
//! from the admin pages) with the sections of its database, writing the same files sitegen
//! writes (catalog, playlists, Gopher menus, pages, the web's own files) for nginx and
//! gopherd. With a
//! Google OAuth client it also signs people in and serves the admin pages.

#![forbid(unsafe_code)]

// One allocator everywhere, not the libc's: the static musl the image links (from Zig)
// held 2.5 times the memory of glibc or dlmalloc on a scan of tracker modules, and the
// application ran out of its pod's limit.
#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

use anyhow::{Context, Result, bail};
use axum::Router;
use axum::extract::State as Shared;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use podscan::build;
use podscan::catalog::{Catalog, Folder, KINDS, SectionDef};
use siteapp::Published;
use siteapp::auth::{Auth, Google};
use siteapp::db::Db;
use siteapp::known::{Known, Sections};
use siteapp::routes::{self, App as AppState, section_defs};
use sitegen::site::{self, Settings};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::time::Instant;

const APP_HELP: &str = "\
  --listen <АДРЕС>      адрес страниц сайта (по умолчанию 127.0.0.1:8082)
  --health <АДРЕС>      адрес проверок: GET /health — 200, когда страницы готовы,
                        иначе 503 (по умолчанию 127.0.0.1:8083)
  --rescan <ЧАСЫ>       пересобирать сайт каждые столько часов, можно дробью
                        (по умолчанию 6; 0 — только при запуске и по SIGHUP)
  --public-url <URL>    адрес сайта снаружи, https://<домен> (по умолчанию
                        $SITE_PUBLIC_URL): обратный адрес входа Google
  --db <ФАЙЛ>           прежняя база приложения, SQLite (по умолчанию <сборка>/siteapp.db):
                        её данные один раз переносятся в PostgreSQL, сам файл не меняется
  --limit-files <N>     файлов добавленных медиатек на пользователя в час
                        (по умолчанию 60; 0 — без лимита; администраторы — без лимита;
                        в админке — свои для всех и для каждого пользователя)
  --limit-gb <N>        гигабайт добавленных медиатек на пользователя в сутки
                        (по умолчанию 100; 0 — без лимита; так же в админке)
  --audius <ИМЯ>        Audius медиатекой audius: его подборки (тренды) — папки при
                        каждом скане, треки — через приложение; ИМЯ — имя приложения
                        для API Audius (по умолчанию $AUDIUS_APP_NAME; пусто — выкл.)
  --files-socket <ФАЙЛ> сокет, у которого gopherd (--files) берёт файлы медиатек
                        открытых разделов: ему не нужны ни медиатеки, ни ключи S3
  --live <URL>          радио DAB+ медиатекой live: станции radiod (http://<хост>:<порт>)
                        — папка при каждом скане, поток — через приложение
                        (по умолчанию $LIVE_URL; пусто — выкл.)
  --prometheus <URL>    Prometheus, который собирает /metrics этого сайта (адрес проверок):
                        по нему — графики страницы «Хранилища» в админке
                        (по умолчанию $PROMETHEUS_URL; пусто — без графиков)
  --metrics-namespace <ИМЯ>
                        пространство имён, в котором Prometheus видит этот сайт
                        (по умолчанию $METRICS_NAMESPACE; пусто — все ряды — его)

Вход через Google включается, когда заданы --public-url, $GOOGLE_CLIENT_ID и
$GOOGLE_CLIENT_SECRET; $SITE_ADMINS — e-mail администраторов через запятую. Ему нужна база
PostgreSQL: $DATABASE_URL — postgresql://<имя>:<пароль>@<сервер>:<порт>/<база>, $DATABASE_CA —
файл с сертификатом центра, которым подписан сертификат сервера (соединение — по TLS; без него —
только с явным ?sslmode=disable в адресе). Пока база недоступна, открытые разделы работают.";

struct App {
    limits: siteapp::usage::Limits,
    listen: SocketAddr,
    health: SocketAddr,
    rescan: Option<Duration>,
    public_url: Option<String>,
    db: Option<PathBuf>,
    audius: Option<String>,
    live: Option<String>,
    /// Prometheus' address, and the namespace its series of this site are of.
    prometheus: Option<String>,
    namespace: String,
    files: Option<PathBuf>,
}

fn parse() -> Result<Option<(Settings, App)>> {
    let usage = format!(
        "Использование: siteapp [ПАРАМЕТРЫ]\n\n\
         Сайт как приложение: разделы из базы и админки, медиатека пересканируется\n\
         фоном (при запуске, по расписанию, по SIGHUP и из админки). Файлы сборки — как у sitegen.\n\n\
         Параметры:\n{APP_HELP}\n\nПараметры сборки (как у sitegen):\n{}\n  -h, --help            эта справка",
        site::options_help()
    );
    let mut listen = "127.0.0.1:8082".to_owned();
    let mut health = "127.0.0.1:8083".to_owned();
    let mut rescan = "6".to_owned();
    let mut public_url = std::env::var("SITE_PUBLIC_URL")
        .ok()
        .filter(|v| !v.is_empty());
    let mut db = None;
    let mut limit_files = "60".to_owned();
    let mut limit_gb = "100".to_owned();
    let mut audius = std::env::var("AUDIUS_APP_NAME")
        .ok()
        .filter(|v| !v.is_empty());
    let mut files = None;
    let mut live = std::env::var("LIVE_URL").ok().filter(|v| !v.is_empty());
    let mut prometheus = std::env::var("PROMETHEUS_URL")
        .ok()
        .filter(|v| !v.is_empty());
    let mut namespace = std::env::var("METRICS_NAMESPACE").unwrap_or_default();
    let settings = Settings::parse(std::env::args().skip(1), &usage, &mut |arg, value| {
        match arg {
            "--listen" => listen = value()?,
            "--health" => health = value()?,
            "--rescan" => rescan = value()?,
            "--public-url" => public_url = Some(value()?),
            "--files-socket" => files = Some(PathBuf::from(value()?)),
            "--db" => db = Some(PathBuf::from(value()?)),
            "--limit-files" => limit_files = value()?,
            "--limit-gb" => limit_gb = value()?,
            "--audius" => audius = Some(value()?).filter(|v| !v.is_empty()),
            "--live" => live = Some(value()?).filter(|v| !v.is_empty()),
            "--prometheus" => prometheus = Some(value()?).filter(|v| !v.is_empty()),
            "--metrics-namespace" => namespace = value()?,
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
    let limits = siteapp::usage::Limits {
        files_per_hour: limit_files
            .parse()
            .with_context(|| format!("некорректный --limit-files: {limit_files:?}"))?,
        bytes_per_day: limit_gb
            .parse::<u64>()
            .ok()
            .filter(|g| *g < 1 << 30)
            .with_context(|| format!("некорректный --limit-gb: {limit_gb:?}"))?
            << 30,
    };
    let app = App {
        limits,
        listen: addr("--listen", &listen)?,
        health: addr("--health", &health)?,
        rescan: (hours > 0.0).then(|| Duration::from_secs_f64(hours * 3600.0)),
        public_url: public_url.map(|u| origin(&u)).transpose()?,
        db,
        audius,
        live,
        prometheus,
        namespace,
        files,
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
    // told when the sections change: split the scanned folders again
    let resplit = Arc::new(Notify::new());
    let auth = sign_in(&app, &settings)?;
    if let Some(auth) = &auth {
        tokio::spawn(database(auth.clone(), resplit.clone()));
    }
    let audius = match &app.audius {
        Some(name) => {
            let ids = settings.scan.iter().flat_map(|o| &o.libraries);
            if ids
                .into_iter()
                .any(|(id, _)| id == siteapp::audius::LIBRARY)
            {
                bail!("медиатека {} занята Audius", siteapp::audius::LIBRARY);
            }
            if settings.scan.is_none() {
                bail!("--audius — только со сканом (--scan)");
            }
            qlog::info!("Audius: медиатека {}", siteapp::audius::LIBRARY);
            Some(Arc::new(siteapp::audius::Audius::new(name)?))
        }
        None => None,
    };
    let live = match &app.live {
        Some(url) => {
            let ids = settings.scan.iter().flat_map(|o| &o.libraries);
            if ids.into_iter().any(|(id, _)| id == siteapp::live::LIBRARY) {
                bail!("медиатека {} занята радио", siteapp::live::LIBRARY);
            }
            if settings.scan.is_none() {
                bail!("--live — только со сканом (--scan)");
            }
            let live = siteapp::live::Live::new(url)?;
            qlog::info!("радио: медиатека {}, radiod {url}", siteapp::live::LIBRARY);
            Some(Arc::new(live))
        }
        None => None,
    };
    let prometheus = match &app.prometheus {
        Some(url) => {
            let p = siteapp::storage::Prometheus::new(url, &app.namespace)?;
            qlog::info!("история хранилищ: Prometheus {url}");
            Some(Arc::new(p))
        }
        None => None,
    };
    // every page and playlist handed out by this application (it checks who sees what)
    let mut settings = settings;
    settings.app = true;
    // favourites are kept for users: none without sign-in
    settings.mine = settings.mine.filter(|_| auth.is_some());
    let settings = Arc::new(settings);
    let rebuild = Arc::new(Notify::new());
    let shared = Arc::new(AppState {
        pages: Default::default(),
        build: settings.build.clone(),
        limits: app.limits,
        usage: Default::default(),
        devices: auth.is_some().then(Default::default),
        auth,
        covers: siteapp::covers::Covers::of(settings.scan.as_ref()),
        audius: audius.clone(),
        live: live.clone(),
        rescan: rebuild.clone(),
        rescan_as_is: Default::default(),
        prometheus,
        live_missing: Default::default(),
        resplit,
        library: std::sync::RwLock::new(siteapp::routes::Library {
            added: (settings.scan.iter())
                .flat_map(|o| o.libraries.iter().map(|(id, _)| id.clone()))
                .chain(
                    audius
                        .is_some()
                        .then(|| siteapp::audius::LIBRARY.to_owned()),
                )
                .chain(live.is_some().then(|| siteapp::live::LIBRARY.to_owned()))
                .collect(),
            ..Default::default()
        }),
        last: Default::default(),
    });

    let pages = TcpListener::bind(app.listen)
        .await
        .with_context(|| format!("не удалось открыть {}", app.listen))?;
    let health = TcpListener::bind(app.health)
        .await
        .with_context(|| format!("не удалось открыть {}", app.health))?;
    qlog::info!(
        "siteapp {}: страницы — {}, проверки — {}",
        env!("CARGO_PKG_VERSION"),
        app.listen,
        app.health
    );

    tokio::spawn(builder(
        settings,
        shared.clone(),
        rebuild.clone(),
        app.rescan,
    ));
    tokio::spawn(on_hangup(rebuild));
    tokio::spawn(scan_watch());
    if let Some(auth) = shared.auth.clone() {
        tokio::spawn(sweep(auth, shared.clone()));
    }

    if let Some(path) = &app.files {
        let socket = siteapp::files::listen(path)?;
        qlog::info!("файлы для gopherd: {}", path.display());
        tokio::spawn(siteapp::files::serve(socket, shared.clone()));
    }

    let site = routes::router(shared.clone());
    let checks = Router::new()
        .route("/health", axum::routing::get(ready))
        .route("/metrics", axum::routing::get(siteapp::storage::metrics))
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
        Some(p) if p.pages > 0 => (StatusCode::OK, "ok").into_response(),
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
        qlog::warn!("Вход выключен: нет --public-url, $GOOGLE_CLIENT_ID или $GOOGLE_CLIENT_SECRET");
        return Ok(None);
    };
    let url = env("DATABASE_URL").context("для входа нужна база PostgreSQL: $DATABASE_URL")?;
    let ca = env("DATABASE_CA").map(PathBuf::from);
    let old = (app.db.clone()).unwrap_or_else(|| settings.build.join("siteapp.db"));
    let db = Db::new(&url, ca.as_deref(), Some(old))?;
    let admins: Vec<String> = env("SITE_ADMINS")
        .unwrap_or_default()
        .split(',')
        .map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    qlog::info!(
        "Вход через Google: {origin}, база {}, администраторов {}",
        db.place(),
        admins.len()
    );
    Ok(Some(Arc::new(Auth {
        db,
        known: Known::new(settings.build.join("sections.json")),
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

/// The catalog with who sees each section as the sections say now (`catalog.json` of an
/// earlier scan may be older than a change in the admin pages).
fn with_access(mut catalog: Catalog, defs: &[SectionDef], audius: bool) -> Catalog {
    for s in &mut catalog.sections {
        if let Some(d) = defs.iter().find(|d| d.id == s.id) {
            s.access = d.access;
            s.visible = d.visible;
            // Audius's tracks in it: a search of them on its page
            s.search = audius && d.libraries.iter().any(|l| l == siteapp::audius::LIBRARY);
        }
    }
    catalog
}

/// The sections as they are but for who sees them (access, users, shown).
fn same_but_access(a: &[SectionDef], b: &[SectionDef]) -> bool {
    let plain = |d: &SectionDef| SectionDef {
        access: Default::default(),
        users: Vec::new(),
        visible: true,
        ..d.clone()
    };
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| plain(a) == plain(b))
}

/// The sections, which the builder has waited for.
fn known_defs(app: &AppState) -> Result<Sections> {
    section_defs(app).map_err(|_| anyhow::anyhow!("разделы ещё не известны"))
}

/// A change of who sees the sections only: Gopher's menus and playlists again (the open
/// sections are its own), the web's files as they are (the application checks every
/// request). `None`: the sections changed otherwise, or nothing is up yet.
fn reaccess(settings: &Settings, app: &AppState) -> Option<Result<()>> {
    let defs = match known_defs(app) {
        Ok(d) => d,
        Err(e) => return Some(Err(e)),
    };
    let mut last = app.last.lock().unwrap_or_else(|e| e.into_inner());
    let (old, catalog) = last.as_ref()?;
    if !same_but_access(old, &defs) {
        return None;
    }
    let catalog = with_access(catalog.clone(), &defs, app.audius.is_some());
    let done =
        site::gopher_files(&catalog, settings).and_then(|m| site::write_gopher(settings, &m));
    if done.is_ok() {
        *last = Some((defs, catalog));
    }
    Some(done)
}

/// Puts the site of a catalog in place: the Gopher menus, the pages and the site's own
/// files in the build folder.
fn publish(settings: &Settings, app: &AppState, catalog: Catalog) -> Result<usize> {
    let defs = known_defs(app)?;
    let built = site::render(with_access(catalog, &defs, app.audius.is_some()), settings)?;
    site::write(settings, &built)?;
    let fonts_css = built
        .www
        .iter()
        .map(|(p, _)| p)
        .find(|p| p.starts_with("fonts/") && p.ends_with(".css"))
        .cloned();
    let player_js = built
        .www
        .iter()
        .map(|(p, _)| p)
        .find(|p| p.starts_with("player/textplayer.") && p.ends_with(".js"))
        .cloned();
    let pages = built.pages.len();
    app.pages.set(Published {
        pages,
        fonts_css,
        player_js,
        sections: built
            .catalog
            .sections
            .iter()
            .map(|s| s.id.clone())
            .collect(),
        files: Arc::new(library_files(&built.catalog)),
        renderer: Some(Arc::new(built.renderer)),
        api: Some(Arc::new(siteapp::api::Snapshot::of(
            &built.catalog,
            settings.engine.is_some() && settings.milkdrop.is_some(),
            &settings.soundfonts,
        ))),
    });
    *app.last.lock().unwrap_or_else(|e| e.into_inner()) = Some((defs, built.catalog));
    Ok(pages)
}

/// The libraries' files (the added ones and the built-in ones: every episode's file) and
/// the sections each one is in (a section's id once, shared by its files).
#[allow(clippy::type_complexity)]
fn library_files(
    catalog: &podscan::catalog::Catalog,
) -> std::collections::HashMap<String, (Vec<Arc<str>>, u64)> {
    let mut files: std::collections::HashMap<String, (Vec<Arc<str>>, u64)> = Default::default();
    for s in &catalog.sections {
        let id: Arc<str> = Arc::from(s.id.as_str());
        for e in s.folders.iter().flat_map(|f| &f.episodes) {
            let (ids, size) = files.entry(e.path.clone()).or_default();
            *size = e.size;
            if !ids.contains(&id) {
                ids.push(id.clone());
            }
        }
    }
    files
}

/// The added libraries and the kinds of files a scan found in each ([`KINDS`] order).
fn library_kinds(libraries: &[String], folders: &[Folder]) -> Vec<(String, Vec<String>)> {
    libraries
        .iter()
        .map(|id| {
            let kinds = KINDS
                .iter()
                .filter(|k| {
                    folders.iter().flat_map(|f| &f.episodes).any(|e| {
                        podscan::catalog::library_of(&e.path) == id
                            && podscan::catalog::kind_of(&e.path) == Some(**k)
                    })
                })
                .map(|k| (*k).to_owned())
                .collect();
            (id.clone(), kinds)
        })
        .collect()
}

/// What the admin pages show of a scan: the folders and their files by kind.
fn library_of(folders: &[Folder]) -> Vec<(String, String, [usize; KINDS.len()])> {
    folders
        .iter()
        .map(|f| {
            let lib = f
                .episodes
                .first()
                .map(|e| podscan::catalog::library_of(&e.path))
                .unwrap_or_default();
            let mut kinds = [0; KINDS.len()];
            for e in &f.episodes {
                if let Some(i) = podscan::catalog::kind_of(&e.path)
                    .and_then(|k| KINDS.iter().position(|x| *x == k))
                {
                    kinds[i] += 1;
                }
            }
            (format!("{lib}/{}", f.dir), f.title.clone(), kinds)
        })
        .collect()
}

/// After a full scan that failed: the next one.
const RETRY: Duration = Duration::from_secs(600);
/// After a full scan without the radio's stations (see `live`): the next one (a scan
/// with nothing new to read takes seconds).
const LIVE_RETRY: Duration = Duration::from_secs(120);

/// How a full scan ended, for when the next one is due.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ended {
    Well,
    /// Failed: the site keeps its last build meanwhile.
    Failed,
    /// Without the radio's stations.
    NoStations,
}

/// The next scan by the clock and why; `None`: only when asked (`--rescan 0`, all well).
/// Counted from the last full scan alone: a build without one (a section changed) must not
/// put it off, or a site whose sections are changed often would never scan.
fn next_scan(
    now: Instant,
    every: Option<Duration>,
    ended: Ended,
) -> Option<(Instant, &'static str)> {
    let soon = |retry: Duration| Some(every.map_or(retry, |d| d.min(retry)));
    let (pause, why) = match ended {
        Ended::Well => (every, "по расписанию"),
        Ended::Failed => (soon(RETRY), "повтор после ошибки скана"),
        Ended::NoStations => (soon(LIVE_RETRY), "повтор: станции радио"),
    };
    Some((now + pause?, why))
}

/// Builds the site now, then again every `every` and whenever asked: a scan of the
/// libraries on start, on schedule, on SIGHUP and from the admin pages (`rebuild`); a new
/// split into sections when they change (`resplit`), from the folders of the last scan,
/// without reading a file. With `--scan`, the first round puts up the last scan's catalog
/// first (if there is one), so the pages are up in a moment rather than after the scan.
async fn builder(
    settings: Arc<Settings>,
    app: Arc<AppState>,
    rebuild: Arc<Notify>,
    every: Option<Duration>,
) {
    // a build with sections made up would put closed ones among Gopher's open menus
    if let Some(auth) = &app.auth {
        auth.known.wait().await;
    }
    if settings.scan.is_some() {
        let (s, a) = (settings.clone(), app.clone());
        let quick = tokio::task::spawn_blocking(move || {
            let catalog = site::read_catalog(&s.build.join("catalog.json"))?;
            publish(&s, &a, catalog)
        })
        .await;
        if let Ok(Ok(n)) = quick {
            qlog::info!("Страницы из прошлого скана: {n}");
        }
    }
    // the folders of the last scan (none yet: a change of sections scans)
    let mut folders: Option<Scanned> = None;
    // the ids of its files came after it: the catalog is written again
    let mut renumbered = false;
    let mut scan = true;
    let mut why = "запуск";
    let mut next = None;
    loop {
        let (s, a, known) = (settings.clone(), app.clone(), folders.clone());
        let full = scan || known.is_none();
        let started = std::time::Instant::now();
        qlog::info!(
            "Сборка ({why}): {}",
            if full {
                "скан медиатек"
            } else {
                "разделы из прошлого скана"
            }
        );
        if full {
            a.library
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .scanning = true;
        }
        let result = tokio::task::spawn_blocking(move || -> Result<_> {
            // who sees a section changed, nothing else: no page is written
            if !full
                && !renumbered
                && let Some(done) = reaccess(&s, &a)
            {
                done?;
                return Ok((None, None));
            }
            let Some(o) = &s.scan else {
                // no scan: the catalog as it is
                let catalog = site::read_catalog(&s.build.join("catalog.json"))?;
                let n = publish(&s, &a, catalog)?;
                return Ok((None, Some(n)));
            };
            let mut o = o.clone();
            o.sections = known_defs(&a)?.to_vec();
            // by them the database knows a file that has moved
            o.prints = a.auth.is_some();
            // the admin's button: an empty library is meant (see Options::allow_empty)
            if full {
                o.allow_empty |= a
                    .rescan_as_is
                    .swap(false, std::sync::atomic::Ordering::Relaxed);
            }
            let (scanned, settled) = match known {
                Some(f) if !full => f,
                _ => {
                    let mut f = build::scan_folders(&o)?;
                    // Audius: its charts as of now, those that do not answer as they were
                    if let Some(au) = &a.audius {
                        match au.folders(&o.base_url, &s.build) {
                            Ok(more) => f.extend(more),
                            Err(e) => qlog::error!("Audius: {e:#}"),
                        }
                    }
                    // the radio: its stations as of now (radiod not answering, or not
                    // through the ensemble yet: none this time, asked again soon)
                    if let Some(live) = &a.live {
                        match live.folders(&o.base_url) {
                            Ok(more) if !more.is_empty() => f.extend(more),
                            Ok(_) => {
                                qlog::warn!("радио: у radiod ещё нет станций");
                                a.live_missing
                                    .store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                            Err(e) => {
                                qlog::error!("радио: {e:#}");
                                a.live_missing
                                    .store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                    let settle = siteapp::catalog::settle(&a, &mut f);
                    let settled = tokio::runtime::Handle::current().block_on(settle);
                    (Arc::new(f), settled)
                }
            };
            // a new added library: a section of its own, closed, once
            if full && let Some(auth) = &a.auth {
                let mut ids: Vec<_> = o.libraries.iter().map(|(id, _)| id.clone()).collect();
                if a.audius.is_some() {
                    ids.push(siteapp::audius::LIBRARY.to_owned());
                }
                if a.live.is_some() {
                    ids.push(siteapp::live::LIBRARY.to_owned());
                }
                let found = library_kinds(&ids, &scanned);
                let add = siteapp::sections::add_library_sections(auth, o.sections, &found);
                o.sections = tokio::runtime::Handle::current().block_on(add);
            }
            let catalog = build::assemble(&o, scanned.as_ref().clone())?;
            if full {
                qlog::info!("Скан: {}", build::summary(&catalog));
            }
            let n = publish(&s, &a, catalog)?;
            Ok((Some((scanned, settled)), Some(n)))
        })
        .await;
        {
            let mut lib = app.library.write().unwrap_or_else(|e| e.into_inner());
            lib.scanning = false;
            match &result {
                Ok(Ok((Some((f, _)), _))) if full => {
                    lib.folders = library_of(f);
                    lib.scanned = siteapp::auth::now();
                    lib.failed = None;
                }
                Ok(Err(e)) if full => lib.failed = Some(format!("{e:#}")),
                Err(e) if full => lib.failed = Some(e.to_string()),
                _ => {}
            }
        }
        let failed = !matches!(result, Ok(Ok(_)));
        match result {
            Ok(Ok((scanned, n))) => {
                if scanned.is_some() {
                    folders = scanned;
                }
                let took = started.elapsed().as_secs_f64();
                match n {
                    Some(n) => qlog::info!("Готово за {took:.1} с: страниц HTML {n}"),
                    None => qlog::info!(
                        "Доступ к разделам ({took:.1} с): страницы те же, меню Gopher обновлено"
                    ),
                }
            }
            Ok(Err(e)) => qlog::error!("ошибка сборки: {e:#}"),
            Err(e) => qlog::error!("ошибка сборки: {e}"),
        }
        let resplit = app.resplit.clone();
        if full {
            // the radio had no stations: radiod just started, or did not answer
            let no_stations = app
                .live_missing
                .swap(false, std::sync::atomic::Ordering::Relaxed);
            let ended = if failed {
                Ended::Failed
            } else if no_stations {
                Ended::NoStations
            } else {
                Ended::Well
            };
            next = next_scan(Instant::now(), every, ended);
        }
        let again = async {
            match next {
                Some((at, why)) => {
                    tokio::time::sleep_until(at).await;
                    why
                }
                None => std::future::pending().await,
            }
        };
        renumbered = false;
        (scan, why) = tokio::select! {
            why = again => (true, why),
            _ = rebuild.notified() => (true, "по запросу: админка или SIGHUP"),
            _ = resplit.notified() => (false, "разделы изменены"),
            f = ids_again(&app, folders.clone()) => {
                folders = Some(f);
                renumbered = true;
                (false, "база снова отвечает: номера файлов")
            }
        };
    }
}

/// The folders of the last scan, and whether the database has given them their ids.
type Scanned = (Arc<Vec<Folder>>, bool);

/// The database was away when the last scan ended: asks it for the ids again till it answers.
/// Nothing to ask for: never ends.
async fn ids_again(app: &AppState, scanned: Option<Scanned>) -> Scanned {
    const PAUSE: Duration = Duration::from_secs(60);
    let Some((folders, false)) = scanned else {
        return std::future::pending().await;
    };
    loop {
        tokio::time::sleep(PAUSE).await;
        let mut f = folders.as_ref().clone();
        if siteapp::catalog::settle(app, &mut f).await {
            return (Arc::new(f), true);
        }
    }
}

/// Makes the database ready, trying till it is. While it is away the site goes on with the
/// sections of the last run; told apart when the database has them, `resplit`.
async fn database(auth: Arc<Auth>, resplit: Arc<Notify>) {
    let mut pause = Duration::from_secs(2);
    let mut first = true;
    // the first try may come before the network lets a new pod out: a fault only if it lasts
    let say = |first: bool, what: String| {
        if first {
            qlog::warn!("{what}");
        } else {
            qlog::error!("{what}");
        }
    };
    loop {
        let before = auth.known.sections();
        match auth.prepare().await {
            Ok(()) => {
                qlog::info!("База готова: {}", auth.db.place());
                if before.is_some() && before != auth.known.sections() {
                    resplit.notify_one();
                }
                return;
            }
            Err(e) => say(
                first,
                format!("база: {e:#}; повтор через {} с", pause.as_secs()),
            ),
        }
        if before.is_none() {
            match auth.known.recall() {
                Ok(()) => qlog::warn!("разделы — прошлого запуска, вход пока недоступен"),
                Err(e) => say(
                    first,
                    format!("разделы неизвестны, страниц пока нет: {e:#}"),
                ),
            }
        }
        first = false;
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(Duration::from_secs(30));
    }
}

/// Drops expired sessions and sign-ins, hourly; forgets idle users' counts; reads what every
/// page needs again, so memory never differs from the database for long.
async fn sweep(auth: Arc<Auth>, app: Arc<AppState>) {
    loop {
        tokio::time::sleep(Duration::from_secs(3600)).await;
        app.usage.sweep(siteapp::auth::now());
        if let Err(e) = auth.db.sweep(siteapp::auth::now()).await {
            qlog::error!("очистка базы: {e:#}");
            continue;
        }
        let before = auth.known.sections();
        match auth.reread().await {
            Ok(()) if before != auth.known.sections() => app.resplit.notify_one(),
            Ok(()) => {}
            Err(e) => qlog::error!("разделы: {e:#}"),
        }
    }
}

/// While a scan goes on: a line every `STILL_EVERY` with where it is, and the file being
/// read if that takes long (a stalled network mount shows here, the scan cannot tell).
async fn scan_watch() {
    const STILL_EVERY: Duration = Duration::from_secs(30);
    const SLOW: Duration = Duration::from_secs(10);
    let mut tick = tokio::time::interval(STILL_EVERY);
    tick.tick().await;
    loop {
        tick.tick().await;
        let p = podscan::scan::progress();
        if p.library.is_empty() {
            continue;
        }
        let mut line = format!(
            "скан идёт: {}: файлов {}, прочитано {}",
            p.library, p.files, p.read
        );
        if let Some(t) = p.since.map(|t| t.elapsed()).filter(|t| *t >= SLOW) {
            line += &format!("; {} читается уже {} с", p.current, t.as_secs());
        }
        qlog::info!("{line}");
    }
}

/// SIGHUP: rebuild now.
async fn on_hangup(rebuild: Arc<Notify>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut hup) = signal(SignalKind::hangup()) else {
            qlog::warn!("SIGHUP недоступен: пересборка только по расписанию");
            return;
        };
        while hup.recv().await.is_some() {
            qlog::info!("SIGHUP: пересборка");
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

#[cfg(test)]
mod tests {
    use super::*;

    const HOURS: Duration = Duration::from_secs(6 * 3600);

    #[test]
    fn the_next_scan_is_counted_from_the_last_one() {
        let now = Instant::now();
        let after = |every, ended| next_scan(now, every, ended).map(|(at, _)| at - now);
        assert_eq!(after(Some(HOURS), Ended::Well), Some(HOURS));
        assert_eq!(after(Some(HOURS), Ended::Failed), Some(RETRY));
        assert_eq!(after(Some(HOURS), Ended::NoStations), Some(LIVE_RETRY));
        // more often than the retries: as often as asked
        let minute = Duration::from_secs(60);
        assert_eq!(after(Some(minute), Ended::Failed), Some(minute));
        // no schedule: only what went wrong is tried again
        assert_eq!(after(None, Ended::Well), None);
        assert_eq!(after(None, Ended::Failed), Some(RETRY));
    }
}
