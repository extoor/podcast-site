//! The server: accepts connections, reads one request line, sends one file.
//!
//! Behind a proxy that speaks the PROXY protocol (`proxy.rs`), a connection from one of
//! [`Config::proxy`]'s sources starts with its header: the client's address from it is the
//! one logged; a connection from there without one is closed.
//!
//! Read-only by construction: files are only opened for reading, nothing is executed
//! or written. Every path is resolved (symlinks included) and must stay inside its
//! root. Limits: request line length, read and write timeouts, concurrent connections.
//! A library's file is sent only if the generator listed it ([`LISTED`]): a file of a
//! section open to everyone, never one of a closed or hidden section's folders.

use crate::proxy::{self, Trusted};
use crate::selector::{self, Reject, Root, Route};
use std::collections::HashSet;
use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::fs::{self, File};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UnixStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;

/// Longest request line, bytes: a selector (≤ 255) plus whatever a client sends after
/// a tab (Gopher+ markers, search terms), which is ignored.
const MAX_LINE: usize = 1024;

/// Chunk size for sending files.
const CHUNK: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct Config {
    /// Generated menus (`build/gopher`).
    pub menus: PathBuf,
    /// Playlists (`build/gopher/playlists`: the open sections' only).
    pub playlists: PathBuf,
    /// The site application's socket (siteapp `--files-socket`): the libraries' files come
    /// from it, not from the folders below.
    pub files: Option<PathBuf>,
    /// Audio library (read-only mount).
    pub media: PathBuf,
    /// Tracker module library (`/modules/…`, read-only mount); `None`: not there.
    pub modules: Option<PathBuf>,
    /// ZX Spectrum (AY) music library (`/ay/…`, read-only mount); `None`: not there.
    pub ay: Option<PathBuf>,
    /// Concurrent connections; extra clients get an error and are disconnected.
    pub max_conns: usize,
    /// Time to receive the whole request line.
    pub read_timeout: Duration,
    /// Time allowed for each chunk to be read from disk and written to the client.
    pub io_timeout: Duration,
    /// Log the health checks ([`HEALTH`] requests, e.g. Kubernetes probes) as well;
    /// off, only their failures are logged.
    pub log_probes: bool,
    /// The libraries' files it may send (read from the menus' [`LISTED`]).
    pub listed: Arc<Listed>,
    /// The proxies whose connections start with a PROXY header (empty: none).
    pub proxy: Trusted,
    /// Time to receive a PROXY header.
    pub proxy_timeout: Duration,
}

/// The list of the libraries' files Gopher may send, in the menus' tree (the generator
/// writes it with the menus: `sitegen::site::GOPHER_FILES`): a path a line, as the catalog
/// has it (`media/…`, `modules/…`, `ay/…`) — the files of the sections open to everyone.
/// Its name starts with a dot: no selector reaches it.
pub const LISTED: &str = ".files";

/// [`LISTED`] as last read: read again when its size or modified time changes (the tree
/// is swapped whole at each build). No list (a build older than it, or none yet): no
/// library's file is sent.
#[derive(Debug, Default)]
pub struct Listed {
    last: Mutex<Option<ListRead>>,
}

/// The list's modified time and size when read, and its paths.
type ListRead = (SystemTime, u64, Arc<HashSet<String>>);

impl Listed {
    /// Whether `key` (`media/<path>` …) is on the list in `menus`.
    async fn allows(&self, menus: &Path, key: &str) -> bool {
        let path = menus.join(LISTED);
        let Ok(meta) = fs::metadata(&path).await else {
            return false;
        };
        let (Ok(at), len) = (meta.modified(), meta.len()) else {
            return false;
        };
        let known = self
            .last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|(t, n, _)| *t == at && *n == len)
            .map(|(_, _, set)| set.clone());
        let set = match known {
            Some(set) => set,
            None => {
                let Ok(text) = fs::read_to_string(&path).await else {
                    return false;
                };
                let set: Arc<HashSet<String>> = Arc::new(
                    text.lines()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect(),
                );
                *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, len, set.clone()));
                set
            }
        };
        set.contains(key)
    }
}

/// The selector of health checks (`gopherd --check`): served as the root menu, so a
/// check passes only once the site is built, but kept out of the log. Only from the
/// loopback address (the probes run `gopherd --check 127.0.0.1:70` inside the pod): for
/// anyone else it is an ordinary path, which doesn't exist.
pub const HEALTH: &str = "/health";

/// A health check: the [`HEALTH`] selector from the loopback address.
fn is_probe(selector: &str, peer: IpAddr) -> bool {
    selector == HEALTH && peer.to_canonical().is_loopback()
}

impl Config {
    /// Resolves the roots once, so that every request is checked against real paths.
    pub fn canonicalize(mut self) -> io::Result<Self> {
        self.menus = std::fs::canonicalize(&self.menus)?;
        self.playlists = std::fs::canonicalize(&self.playlists)?;
        if self.files.is_none() {
            self.media = std::fs::canonicalize(&self.media)?;
        }
        // the module library is optional: a missing one serves nothing
        self.modules = self.modules.and_then(|m| std::fs::canonicalize(m).ok());
        self.ay = self.ay.and_then(|m| std::fs::canonicalize(m).ok());
        Ok(self)
    }

    fn root(&self, root: Root) -> Option<&Path> {
        match root {
            Root::Menus => Some(&self.menus),
            Root::Playlists => Some(&self.playlists),
            Root::Media => Some(&self.media),
            Root::Modules => self.modules.as_deref(),
            Root::Ay => self.ay.as_deref(),
        }
    }
}

/// Connections being told "server busy" at the same time, beyond `max_conns`.
const REJECT_SLOTS: usize = 64;

/// How long a "server busy" reply may take.
const REJECT_TIME: Duration = Duration::from_secs(1);

/// Tells a client the server is busy. Closing a socket with an unread request makes
/// TCP send a reset, which can destroy the reply, so: write, end the sending side,
/// then drain whatever the client sent until it closes (bounded by the caller).
async fn reject(mut stream: TcpStream) -> io::Result<()> {
    stream
        .write_all(error_menu("Сервер перегружен, попробуйте позже").as_bytes())
        .await?;
    stream.shutdown().await?;
    let mut sink = [0u8; 512];
    while stream.read(&mut sink).await? > 0 {}
    Ok(())
}

/// Gopher error menu (type 3).
fn error_menu(msg: &str) -> String {
    format!("3{msg}\t\terror.host\t1\r\n.\r\n")
}

/// Accepts connections until `shutdown` completes.
pub async fn serve(listener: TcpListener, cfg: Arc<Config>, shutdown: impl Future<Output = ()>) {
    let slots = Arc::new(Semaphore::new(cfg.max_conns));
    // Rejecting a client politely also takes a task; cap those as well.
    let reject_slots = Arc::new(Semaphore::new(REJECT_SLOTS));
    tokio::pin!(shutdown);
    loop {
        let (stream, peer) = tokio::select! {
            () = &mut shutdown => break,
            accepted = listener.accept() => match accepted {
                Ok(a) => a,
                Err(e) => {
                    // e.g. too many open files: back off instead of spinning
                    qlog::error!("ошибка accept: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
            qlog::warn!("{peer} отклонено: лимит соединений");
            // If even the reject slots are taken, the connection is just dropped.
            if let Ok(permit) = Arc::clone(&reject_slots).try_acquire_owned() {
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = timeout(REJECT_TIME, reject(stream)).await;
                });
            }
            continue;
        };
        let cfg = Arc::clone(&cfg);
        tokio::spawn(async move {
            let _permit = permit;
            handle(stream, &cfg, peer).await;
        });
    }
}

/// The client's address: from a PROXY header if `peer` is a trusted proxy (none: no
/// header or a broken one — the connection is to be closed), else `peer`; and the bytes of
/// the request read with the header.
async fn client_of(
    stream: &mut TcpStream,
    cfg: &Config,
    peer: SocketAddr,
) -> Option<(SocketAddr, Vec<u8>)> {
    if !cfg.proxy.contains(peer.ip()) {
        return Some((peer, Vec::new()));
    }
    match timeout(cfg.proxy_timeout, proxy::read(stream)).await {
        Ok(Ok(h)) => {
            let client = h.client.unwrap_or(peer);
            qlog::debug!("PROXY: peer={peer} client={client}");
            Some((client, h.rest))
        }
        Ok(Err(e)) => {
            let e = match e.kind() {
                io::ErrorKind::UnexpectedEof => "соединение закрыто до конца заголовка".to_owned(),
                _ => e.to_string(),
            };
            qlog::warn!("{peer} закрыто, PROXY: {e}");
            None
        }
        Err(_) => {
            qlog::warn!(
                "{peer} закрыто, PROXY: заголовок не пришёл за {} с",
                cfg.proxy_timeout.as_secs()
            );
            None
        }
    }
}

async fn handle(mut stream: TcpStream, cfg: &Config, peer: SocketAddr) {
    let Some((client, first)) = client_of(&mut stream, cfg, peer).await else {
        return;
    };
    let line = match timeout(cfg.read_timeout, read_line(&mut stream, first)).await {
        Ok(Ok(Some(line))) => line,
        Ok(Ok(None)) => return, // closed without a request
        Ok(Err(e)) => {
            qlog::warn!("{client} ошибка чтения: {e}");
            return;
        }
        Err(_) => {
            qlog::warn!("{client} таймаут запроса");
            return;
        }
    };
    let shown = String::from_utf8_lossy(selector::selector(&line).unwrap_or(&line)).into_owned();
    // the probes come from inside the pod, never through the proxy
    let probe = is_probe(&shown, peer.ip());

    let route = match line.len().le(&MAX_LINE).then(|| selector::selector(&line)) {
        Some(Ok(_)) if probe => selector::route(b""),
        Some(Ok(sel)) => selector::route(sel),
        _ => Err(Reject::TooLong),
    };
    let result = match route {
        Ok(route) => match resolve(cfg, &route).await {
            Some(Found::Disk(path)) => send_file(&mut stream, &path, cfg.io_timeout).await,
            Some(Found::Asked(socket, rel)) => {
                send_asked(&mut stream, &socket, &rel, cfg.io_timeout).await
            }
            None => send_error(&mut stream, "Не найдено", cfg.io_timeout)
                .await
                .map(|_| 0),
        },
        Err(_) => send_error(&mut stream, "Неверный запрос", cfg.io_timeout)
            .await
            .map(|_| 0),
    };
    match result {
        Ok(_) if probe && !cfg.log_probes => {}
        Ok(bytes) => qlog::info!("{client} {shown:?} {bytes}"),
        Err(e) => qlog::warn!("{client} {shown:?} прервано: {e}"),
    }
    let _ = timeout(cfg.io_timeout, stream.shutdown()).await;
}

/// Reads up to the first line end, after `buf` (the bytes of it read already). `None` if
/// the client closed the connection first. A line longer than [`MAX_LINE`] is returned cut
/// (and then rejected as too long).
async fn read_line(stream: &mut TcpStream, mut buf: Vec<u8>) -> io::Result<Option<Vec<u8>>> {
    let mut chunk = [0u8; 512];
    loop {
        if let Some(end) = buf.iter().position(|&b| b == b'\n') {
            buf.truncate(end);
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            return Ok(Some(buf));
        }
        if buf.len() > MAX_LINE {
            return Ok(Some(buf));
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(if buf.is_empty() { None } else { Some(buf) });
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

/// A file to send: of the disk, or asked of the site application's socket.
enum Found {
    Disk(PathBuf),
    Asked(PathBuf, String),
}

/// The file to send for a route, or `None` (not found or not allowed).
/// The real path, after resolving symlinks, must be inside the route's root.
async fn resolve(cfg: &Config, route: &Route) -> Option<Found> {
    // a library's file: only one of the open sections' (what the menus link to)
    let library = match route.root {
        Root::Media => Some("media"),
        Root::Modules => Some("modules"),
        Root::Ay => Some("ay"),
        Root::Menus | Root::Playlists => None,
    };
    if let Some(lib) = library {
        let rel = route.rel.to_str()?;
        let key = format!("{lib}/{rel}");
        if !cfg.listed.allows(&cfg.menus, &key).await {
            return None;
        }
        if let Some(socket) = &cfg.files {
            return Some(Found::Asked(socket.clone(), key));
        }
    }
    let root = cfg.root(route.root)?;
    let path = inside(root, &root.join(&route.rel)).await?;
    let meta = fs::metadata(&path).await.ok()?;
    if meta.is_file() {
        return Some(Found::Disk(path));
    }
    if meta.is_dir() && route.root == Root::Menus {
        let map = inside(root, &path.join("gophermap")).await?;
        return fs::metadata(&map)
            .await
            .ok()?
            .is_file()
            .then_some(Found::Disk(map));
    }
    None
}

async fn inside(root: &Path, path: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(path).await.ok()?;
    real.starts_with(root).then_some(real)
}

async fn send_file(stream: &mut TcpStream, path: &Path, io_timeout: Duration) -> io::Result<u64> {
    let mut file = File::open(path).await?;
    let mut buf = vec![0u8; CHUNK];
    let mut sent = 0u64;
    loop {
        let n = timeout(io_timeout, file.read(&mut buf))
            .await
            .map_err(|_| timed_out())??;
        if n == 0 {
            return Ok(sent);
        }
        timeout(io_timeout, stream.write_all(&buf[..n]))
            .await
            .map_err(|_| timed_out())??;
        sent += n as u64;
    }
}

/// A library's file from the site application (its `files.rs`): its path and a line end
/// there, its size and a line end back (`-`: none), then the bytes.
async fn send_asked(
    stream: &mut TcpStream,
    socket: &Path,
    rel: &str,
    io_timeout: Duration,
) -> io::Result<u64> {
    let ask = async {
        let mut from =
            tokio::io::BufReader::with_capacity(CHUNK, UnixStream::connect(socket).await?);
        from.write_all(format!("{rel}\n").as_bytes()).await?;
        let mut line = String::new();
        // a number of 20 digits at most
        (&mut from).take(24).read_line(&mut line).await?;
        Ok::<_, io::Error>((line.trim_end().parse::<u64>().ok(), from))
    };
    let (len, mut from) = match timeout(io_timeout, ask)
        .await
        .map_err(|_| timed_out())
        .flatten()
    {
        Ok((Some(len), from)) => (len, from),
        got => {
            if let Err(e) = got {
                qlog::error!(
                    "приложение сайта не отдаёт файлы ({}): {e}",
                    socket.display()
                );
            }
            send_error(stream, "Не найдено", io_timeout).await?;
            return Ok(0);
        }
    };
    let mut buf = vec![0u8; CHUNK];
    let mut sent = 0u64;
    while sent < len {
        let n = timeout(io_timeout, from.read(&mut buf))
            .await
            .map_err(|_| timed_out())??;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("отдано {sent} байт из {len}"),
            ));
        }
        timeout(io_timeout, stream.write_all(&buf[..n]))
            .await
            .map_err(|_| timed_out())??;
        sent += n as u64;
    }
    Ok(sent)
}

async fn send_error(stream: &mut TcpStream, msg: &str, io_timeout: Duration) -> io::Result<()> {
    timeout(io_timeout, stream.write_all(error_menu(msg).as_bytes()))
        .await
        .map_err(|_| timed_out())?
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "таймаут")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_only_from_loopback() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(is_probe(HEALTH, ip("127.0.0.1")));
        assert!(is_probe(HEALTH, ip("::1")));
        assert!(is_probe(HEALTH, ip("::ffff:127.0.0.1")));
        assert!(!is_probe(HEALTH, ip("192.0.2.7")));
        assert!(!is_probe(HEALTH, ip("10.0.0.1")));
        assert!(!is_probe("/", ip("127.0.0.1")));
        assert!(!is_probe("/health/", ip("127.0.0.1")));
    }
}
