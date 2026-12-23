//! gopherd CLI.

#![forbid(unsafe_code)]

// One allocator everywhere, not the libc's: the static musl the image links (from Zig)
// held 2.5 times the memory of glibc or dlmalloc on a scan of tracker modules, and the
// application ran out of its pod's limit.
#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

use anyhow::{Context, Result, bail};
use gopherd::proxy::Trusted;
use gopherd::server::{self, Config};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

const USAGE: &str = "\
Использование: gopherd [ПАРАМЕТРЫ]

Параметры:
  --listen <АДРЕС:ПОРТ>  где слушать (по умолчанию 127.0.0.1:7070)
  --build <ПАПКА>        каталог сборки: меню в gopher/, плейлисты в gopher/playlists/
                         (по умолчанию build)
  --media <ПАПКА>        корень медиа (по умолчанию /media/podcasts)
  --ay <ПАПКА>           медиатека музыки ZX Spectrum (AY), селекторы /ay/…
                         (по умолчанию /media/ay; нет папки — не отдаётся)
  --modules <ПАПКА>      медиатека трекерных модулей, селекторы /modules/…
                         (по умолчанию /media/trackers; нет папки — не отдаётся)
  --files <СОКЕТ>        файлы медиатек — у приложения сайта (siteapp --files-socket),
                         а не из папок: медиатеки и ключи S3 ему не нужны
  --max-conns <N>        одновременных соединений (по умолчанию 256)
  --log-probes           писать в лог и проверки (`--check`, пробы Kubernetes):
                         без него в лог попадают только их ошибки
  --proxy-from <CIDR,…>  прокси с протоколом PROXY (v1, v2): соединение с этих адресов
                         обязано начинаться с его заголовка, в лог идёт адрес клиента
                         из него; можно повторять (по умолчанию — ни одного)
  --log-level <УРОВЕНЬ>  debug, info, warn, error (по умолчанию info)
  --check <АДРЕС:ПОРТ>   проверить работающий сервер и выйти: код 0, если он отдал
                         корневое меню (для проб Kubernetes и HEALTHCHECK; селектор
                         /health — сервер отдаёт корневое меню и не пишет его в лог)
  --version              версия
  -h, --help             эта справка";

/// Health check: asks `addr` for the health selector, which the server answers with the
/// root menu (and doesn't log). The server is healthy only if a real menu comes back
/// (ends with ".\r\n", not an error line), within the time limit.
fn check(addr: &str) -> Result<()> {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    let limit = Duration::from_secs(3);
    let target = addr
        .to_socket_addrs()
        .with_context(|| format!("некорректный адрес: {addr}"))?
        .next()
        .with_context(|| format!("адрес не найден: {addr}"))?;
    let mut s = TcpStream::connect_timeout(&target, limit)
        .with_context(|| format!("нет соединения с {addr}"))?;
    s.set_read_timeout(Some(limit))?;
    s.set_write_timeout(Some(limit))?;
    s.write_all(format!("{}\r\n", server::HEALTH).as_bytes())?;
    let mut menu = Vec::new();
    s.take(1 << 20).read_to_end(&mut menu)?;
    if menu.starts_with(b"3") || !menu.ends_with(b".\r\n") {
        bail!("{addr} ответил не меню ({} байт)", menu.len());
    }
    Ok(())
}

fn parse_args() -> Result<Option<(String, Config)>> {
    let mut listen = "127.0.0.1:7070".to_owned();
    let mut build = std::path::PathBuf::from("build");
    let mut media = std::path::PathBuf::from("/media/podcasts");
    let mut modules = std::path::PathBuf::from("/media/trackers");
    let mut ay = std::path::PathBuf::from("/media/ay");
    let mut files = None;
    let mut max_conns = 256usize;
    let mut log_probes = false;
    let mut proxy = Trusted::default();

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().with_context(|| format!("{name}: нужно значение"));
        match arg.as_str() {
            "--listen" => listen = value("--listen")?,
            "--build" => build = value("--build")?.into(),
            "--media" => media = value("--media")?.into(),
            "--modules" => modules = value("--modules")?.into(),
            "--ay" => ay = value("--ay")?.into(),
            "--files" => files = Some(value("--files")?.into()),
            "--check" => {
                let addr = value("--check")?;
                check(&addr)?;
                println!("ок: {addr}");
                return Ok(None);
            }
            "--max-conns" => {
                let v = value("--max-conns")?;
                max_conns = v
                    .parse()
                    .ok()
                    .filter(|&n| n > 0)
                    .with_context(|| format!("некорректный --max-conns: {v:?}"))?;
            }
            "--log-probes" => log_probes = true,
            "--proxy-from" => {
                let v = value("--proxy-from")?;
                proxy.extend(Trusted::parse(&v).map_err(|e| anyhow::anyhow!("--proxy-from: {e}"))?);
            }
            "--log-level" => {
                let v = value("--log-level")?;
                qlog::set_level(v.parse().map_err(anyhow::Error::msg)?);
            }
            "--version" => {
                println!("gopherd {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            other => bail!("неизвестный параметр: {other}\n\n{USAGE}"),
        }
    }
    let cfg = Config {
        menus: build.join("gopher"),
        // Gopher's own: only the open sections' (the web's tree has every section's)
        playlists: build.join("gopher").join("playlists"),
        files,
        media,
        modules: Some(modules),
        ay: Some(ay),
        max_conns,
        read_timeout: Duration::from_secs(10),
        io_timeout: Duration::from_secs(60),
        log_probes,
        listed: Default::default(),
        proxy,
        proxy_timeout: Duration::from_secs(5),
    };
    Ok(Some((listen, cfg)))
}

#[tokio::main]
async fn main() -> Result<()> {
    let Some((listen, cfg)) = parse_args()? else {
        return Ok(());
    };
    let cfg = cfg
        .canonicalize()
        .context("не найдены каталоги меню, плейлистов или медиа")?;
    let listener = TcpListener::bind(&listen)
        .await
        .with_context(|| format!("не удалось слушать {listen}"))?;
    let dir =
        |p: Option<&std::path::Path>| p.map_or("нет".to_owned(), |p| p.display().to_string());
    let from = match &cfg.files {
        Some(s) => format!("файлы медиатек — у приложения сайта ({})", s.display()),
        None => format!(
            "медиа {}, модули {}, ZX {}",
            cfg.media.display(),
            dir(cfg.modules.as_deref()),
            dir(cfg.ay.as_deref())
        ),
    };
    qlog::info!(
        "gopherd {} слушает {listen}: меню {}, плейлисты {}, {from}",
        env!("CARGO_PKG_VERSION"),
        cfg.menus.display(),
        cfg.playlists.display(),
    );
    if !cfg.proxy.is_empty() {
        qlog::info!("протокол PROXY: от {}", cfg.proxy);
    }
    server::serve(listener, Arc::new(cfg), shutdown_signal()).await;
    qlog::info!("gopherd остановлен");
    Ok(())
}

/// Ctrl-C or SIGTERM (how containers are stopped).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
}
