//! End-to-end tests: a real server on a random port, fixture directories with
//! a secret file outside the roots and symlinks pointing at it.

use gopherd::proxy::Trusted;
use gopherd::server::{self, Config};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

struct Fixture {
    dir: PathBuf,
    addr: std::net::SocketAddr,
    _stop: oneshot::Sender<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

async fn start(name: &str, max_conns: usize) -> Fixture {
    start_behind(name, max_conns, "").await
}

/// The site application's socket: `Show/ep 1.mp3` whole, `Artist/song.mod` cut, no other.
async fn application(path: &Path) {
    let socket = tokio::net::UnixListener::bind(path).unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = socket.accept().await {
            let mut b = [0u8; 200];
            let n = s.read(&mut b).await.unwrap();
            let out: &[u8] = match &b[..n] {
                b"media/Show/ep 1.mp3\n" => b"6\nFROMS3",
                b"modules/Artist/song.mod\n" => b"100\nCUT",
                _ => b"-\n",
            };
            s.write_all(out).await.unwrap();
        }
    });
}

/// A server whose PROXY sources are `proxy` (CIDR blocks; the tests connect from
/// 127.0.0.1).
async fn start_behind(name: &str, max_conns: usize, proxy: &str) -> Fixture {
    start_with(name, max_conns, proxy, false).await
}

/// `asked`: the libraries' files from the application's socket.
async fn start_with(name: &str, max_conns: usize, proxy: &str, asked: bool) -> Fixture {
    let dir = std::env::temp_dir().join(format!("gopherd-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (menus, playlists, media) = (dir.join("gopher"), dir.join("playlists"), dir.join("media"));
    write(&menus.join("gophermap"), "iroot\t\th\t1\r\n.\r\n");
    write(
        &menus.join("podcast/x/gophermap"),
        "ipodcast x\t\th\t1\r\n.\r\n",
    );
    write(&playlists.join("all.m3u8"), "#EXTM3U\n");
    write(&media.join("Show/ep 1.mp3"), "MP3DATA");
    let modules = dir.join("modules");
    write(&modules.join("Artist/song.mod"), "MODDATA");
    write(&media.join("Closed/x.mp3"), "CLOSED");
    write(&dir.join("secret.txt"), "SECRET");
    // the open sections' files (sitegen's list): not Closed/x.mp3; the links are listed,
    // their check is the path's
    write(
        &menus.join(".files"),
        "media/Show/ep 1.mp3\nmedia/Show/link.mp3\nmodules/Artist/song.mod\n",
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(dir.join("secret.txt"), media.join("Show/link.mp3")).unwrap();
        symlink(&dir, media.join("escape")).unwrap();
        symlink(&dir, modules.join("escape")).unwrap();
        symlink(dir.join("secret.txt"), menus.join("podcast/x/evil")).unwrap();
        std::fs::create_dir_all(menus.join("podcast/y")).unwrap();
        symlink(dir.join("secret.txt"), menus.join("podcast/y/gophermap")).unwrap();
    }

    let files = asked.then(|| dir.join("files.sock"));
    if let Some(path) = &files {
        application(path).await;
    }
    let cfg = Config {
        menus,
        playlists,
        files,
        media,
        modules: Some(modules),
        ay: None,
        max_conns,
        read_timeout: Duration::from_millis(300),
        io_timeout: Duration::from_secs(2),
        log_probes: false,
        listed: Default::default(),
        proxy: Trusted::parse(proxy).unwrap(),
        proxy_timeout: Duration::from_millis(300),
    }
    .canonicalize()
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(server::serve(listener, Arc::new(cfg), async {
        let _ = stopped.await;
    }));
    Fixture {
        dir,
        addr,
        _stop: stop,
    }
}

async fn get(f: &Fixture, request: &[u8]) -> String {
    let mut s = TcpStream::connect(f.addr).await.unwrap();
    s.write_all(request).await.unwrap();
    let mut out = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

const NOT_FOUND: &str = "3Не найдено\t\terror.host\t1\r\n.\r\n";
const BAD: &str = "3Неверный запрос\t\terror.host\t1\r\n.\r\n";

#[tokio::test]
async fn health_selector_is_the_root_menu() {
    let f = start("health", 8).await;
    assert_eq!(get(&f, b"/health\r\n").await, get(&f, b"\r\n").await);
    assert!(get(&f, b"/health\r\n").await.starts_with("iroot"));
    // only the exact selector: below it is an ordinary (missing) path
    assert_eq!(get(&f, b"/health/x\r\n").await, NOT_FOUND);
}

#[tokio::test]
async fn serves_menus_playlists_media() {
    let f = start("ok", 8).await;
    assert_eq!(get(&f, b"\r\n").await, "iroot\t\th\t1\r\n.\r\n");
    assert_eq!(get(&f, b"/\r\n").await, "iroot\t\th\t1\r\n.\r\n");
    assert_eq!(
        get(&f, b"/podcast/x/\r\n").await,
        "ipodcast x\t\th\t1\r\n.\r\n"
    );
    assert_eq!(
        get(&f, b"/podcast/x\n").await,
        "ipodcast x\t\th\t1\r\n.\r\n"
    );
    assert_eq!(get(&f, b"/playlists/all.m3u8\r\n").await, "#EXTM3U\n");
    assert_eq!(get(&f, b"/media/Show/ep 1.mp3\r\n").await, "MP3DATA");
    // Gopher+ marker after a tab is ignored
    assert_eq!(get(&f, b"/media/Show/ep 1.mp3\t+\r\n").await, "MP3DATA");
    assert_eq!(get(&f, b"/modules/Artist/song.mod\r\n").await, "MODDATA");
}

#[tokio::test]
async fn library_files_from_the_application() {
    let f = start_with("asked", 8, "", true).await;
    assert_eq!(get(&f, b"/media/Show/ep 1.mp3\r\n").await, "FROMS3");
    // ends where it broke
    assert_eq!(get(&f, b"/modules/Artist/song.mod\r\n").await, "CUT");
    // on the list, but the application has none; not on it: not even asked
    assert_eq!(get(&f, b"/media/Show/link.mp3\r\n").await, NOT_FOUND);
    assert_eq!(get(&f, b"/media/Closed/x.mp3\r\n").await, NOT_FOUND);
    // the menus are the disk's
    assert_eq!(get(&f, b"/\r\n").await, "iroot\t\th\t1\r\n.\r\n");
    // the application away
    std::fs::remove_file(f.dir.join("files.sock")).unwrap();
    assert_eq!(get(&f, b"/media/Show/ep 1.mp3\r\n").await, NOT_FOUND);
}

#[tokio::test]
async fn modules_stay_in_their_root() {
    let f = start("mods", 8).await;
    for req in [
        &b"/modules/escape/secret.txt\r\n"[..],
        b"/modules/../secret.txt\r\n",
        b"/modules/Artist/../../secret.txt\r\n",
        b"/modules/Show/ep 1.mp3\r\n",
    ] {
        let got = get(&f, req).await;
        assert!(got == BAD || got == NOT_FOUND, "{req:?} → {got:?}");
    }
}

#[tokio::test]
async fn not_found() {
    let f = start("nf", 8).await;
    assert_eq!(get(&f, b"/podcast/nope/\r\n").await, NOT_FOUND);
    assert_eq!(get(&f, b"/media/Show/nope.mp3\r\n").await, NOT_FOUND);
    // a media directory is not a file
    assert_eq!(get(&f, b"/media/Show\r\n").await, NOT_FOUND);
}

/// A library's file not on the generator's list (a closed or hidden section's folder):
/// as if it were not there; the list itself is no selector's.
#[tokio::test]
async fn only_listed_files() {
    let f = start("listed", 8).await;
    assert_eq!(get(&f, b"/media/Closed/x.mp3\r\n").await, NOT_FOUND);
    assert!(!get(&f, b"/.files\r\n").await.contains("media/"));
    // the list gone (a build older than it): no library's file
    std::fs::remove_file(f.dir.join("gopher/.files")).unwrap();
    assert_eq!(get(&f, b"/media/Show/ep 1.mp3\r\n").await, NOT_FOUND);
}

#[tokio::test]
async fn traversal_is_rejected() {
    let f = start("trav", 8).await;
    for req in [
        &b"/../secret.txt\r\n"[..],
        b"/media/../secret.txt\r\n",
        b"/media/../../../../etc/passwd\r\n",
        b"..\r\n",
        b"/media/Show/%2e%2e/x\r\n",
        b"/a\x00b\r\n",
        b"/media/Show\\..\\..\\secret.txt\r\n",
    ] {
        let got = get(&f, req).await;
        assert!(got == BAD || got == NOT_FOUND, "{req:?} → {got:?}");
        assert!(!got.contains("SECRET"));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_outside_root_are_rejected() {
    let f = start("sym", 8).await;
    for req in [
        &b"/media/Show/link.mp3\r\n"[..],
        b"/media/escape/secret.txt\r\n",
        b"/podcast/x/evil\r\n",
        b"/podcast/y/\r\n",
    ] {
        assert_eq!(get(&f, req).await, NOT_FOUND, "{req:?}");
    }
}

#[tokio::test]
async fn long_request_is_rejected() {
    let f = start("long", 8).await;
    let mut long = vec![b'/'];
    long.extend(std::iter::repeat_n(b'a', 300));
    long.extend(b"\r\n");
    assert_eq!(get(&f, &long).await, BAD);
    // endless line without a line end: cut off, not buffered forever
    let big = vec![b'a'; 100_000];
    assert_eq!(get(&f, &big).await, BAD);
}

#[tokio::test]
async fn silent_client_is_dropped() {
    let f = start("slow", 8).await;
    let mut s = TcpStream::connect(f.addr).await.unwrap();
    let mut out = Vec::new();
    // read_timeout is 300 ms: the server closes the connection without a reply
    let n = tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut out))
        .await
        .expect("server did not close a silent connection");
    assert_eq!(n.unwrap(), 0);
}

#[tokio::test]
async fn connection_limit() {
    let f = start("limit", 1).await;
    // occupy the only slot
    let _busy = TcpStream::connect(f.addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let got = get(&f, b"/\r\n").await;
    assert!(got.starts_with("3Сервер перегружен"), "{got:?}");
}

/// A PROXY version 2 header: TCP over IPv4, 192.0.2.7:40000 to 198.51.100.1:70.
fn proxy_v2(command: u8) -> Vec<u8> {
    let mut h = b"\r\n\r\n\0\r\nQUIT\n".to_vec();
    h.extend([0x20 | command, 0x11, 0, 12, 192, 0, 2, 7, 198, 51, 100, 1]);
    h.extend(40000u16.to_be_bytes());
    h.extend(70u16.to_be_bytes());
    h
}

fn with(header: &[u8], request: &[u8]) -> Vec<u8> {
    [header, request].concat()
}

#[tokio::test]
async fn proxy_header_from_a_trusted_source() {
    let f = start_behind("proxy", 8, "127.0.0.0/8").await;
    let root = "iroot\t\th\t1\r\n.\r\n";
    // version 2, PROXY and LOCAL; the request right after it, in the same packet
    assert_eq!(get(&f, &with(&proxy_v2(1), b"/\r\n")).await, root);
    assert_eq!(get(&f, &with(&proxy_v2(0), b"/\r\n")).await, root);
    assert_eq!(
        get(&f, &with(&proxy_v2(1), b"/media/Show/ep 1.mp3\r\n")).await,
        "MP3DATA"
    );
    // version 1, TCP4, TCP6, UNKNOWN; the request in the same read as the line
    for v1 in [
        &b"PROXY TCP4 192.0.2.7 198.51.100.1 40000 70\r\n"[..],
        b"PROXY TCP6 2001:db8::7 2001:db8::1 40000 70\r\n",
        b"PROXY UNKNOWN\r\n",
    ] {
        assert_eq!(
            get(&f, &with(v1, b"/podcast/x/\r\n")).await,
            "ipodcast x\t\th\t1\r\n.\r\n"
        );
    }
    // the header and the request in separate packets
    let mut s = TcpStream::connect(f.addr).await.unwrap();
    s.write_all(&proxy_v2(1)[..7]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    s.write_all(&proxy_v2(1)[7..]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    s.write_all(b"/\r\n").await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    assert_eq!(String::from_utf8_lossy(&out), root);
}

/// What comes back before the server closes (a reset — it closed with the client's bytes
/// unread — is the same as nothing).
async fn answer(f: &Fixture, request: &[u8]) -> Vec<u8> {
    let mut s = TcpStream::connect(f.addr).await.unwrap();
    let _ = s.write_all(request).await;
    let mut out = Vec::new();
    match tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out)).await {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset),
        Err(_) => panic!("not closed in 5 s"),
    }
    out
}

/// From a trusted source a connection without a good header is closed with no answer.
#[tokio::test]
async fn trusted_source_without_a_header_is_closed() {
    let f = start_behind("proxy-bad", 8, "127.0.0.1/32").await;
    let cut = proxy_v2(1);
    let mut huge = b"\r\n\r\n\0\r\nQUIT\n\x21\x11\xff\xff".to_vec();
    huge.extend([0u8; 600]);
    let mut long_v1 = b"PROXY UNKNOWN ".to_vec();
    long_v1.extend([b'x'; 200]);
    long_v1.extend(b"\r\n/\r\n");
    for req in [
        &b"/\r\n"[..],
        b"\r\n",
        b"PROXY TCP4 192.0.2.7\r\n/\r\n",
        b"PROXY TCP4 2001:db8::7 198.51.100.1 1 70\r\n/\r\n",
        &huge,
        &long_v1,
        // cut short: the rest never comes, the header's time runs out
        &cut[..cut.len() - 3],
        b"PROXY TCP4 192.0.2.7 198.51.100.1 40000 70",
    ] {
        let started = std::time::Instant::now();
        assert!(
            answer(&f, req).await.is_empty(),
            "{}",
            String::from_utf8_lossy(req)
        );
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}

/// A slow header: the connection is closed once its time (300 ms here) is up, even while
/// bytes keep coming.
#[tokio::test]
async fn slow_proxy_header_times_out() {
    let f = start_behind("proxy-slow", 8, "127.0.0.1/32").await;
    let mut s = TcpStream::connect(f.addr).await.unwrap();
    let started = std::time::Instant::now();
    let header = b"PROXY TCP4 192.0.2.7 198.51.100.1 40000 70\r\n/\r\n";
    let mut closed = false;
    for b in header {
        if s.write_all(&[*b]).await.is_err() {
            closed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out).await;
    assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
    assert!(closed || started.elapsed() >= Duration::from_millis(300));
}

/// From anyone else a header is not looked for: its bytes are the request.
#[tokio::test]
async fn untrusted_source_header_is_a_request() {
    let f = start_behind("proxy-untrusted", 8, "192.0.2.0/24").await;
    assert_eq!(get(&f, b"/\r\n").await, "iroot\t\th\t1\r\n.\r\n");
    assert_eq!(
        get(&f, b"PROXY TCP4 192.0.2.7 198.51.100.1 40000 70\r\n/\r\n").await,
        BAD
    );
    // version 2 starts with an empty line: the root menu, the rest unread
    assert_eq!(
        get(&f, &with(&proxy_v2(1), b"/media/Show/ep 1.mp3\r\n")).await,
        "iroot\t\th\t1\r\n.\r\n"
    );
}
