//! The libraries' files for gopherd (`--files-socket`): a Unix socket in the volume both have
//! (the build folder), so the Gopher server — a public one, on a network of its own —
//! needs neither the libraries, nor S3's keys, nor a way out.
//!
//! A connection is a file: its path as the catalog has it (`media/…`, `modules/…`, `ay/…`)
//! and a line end; back its size and a line end, then its bytes — or `-` and a line end:
//! not there, or not everyone's. Only a file that anyone may have (a section open to all).

use crate::private::{library_root, may_have, plain_file};
use crate::routes::App;
use anyhow::{Context, Result};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use store::stats::Purpose;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;

/// Files on their way at once; the next ones wait.
const AT_ONCE: usize = 64;
/// A path is no longer than a Gopher selector's line.
const LINE: u64 = 1024;
const ASK: Duration = Duration::from_secs(5);
/// How long a piece may wait for gopherd to take it (it gives a client less).
const SEND: Duration = Duration::from_secs(90);

/// Listens at `path` (a socket left there by the last run is replaced).
pub fn listen(path: &Path) -> Result<UnixListener> {
    let say = || format!("сокет файлов {}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(say)?;
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).with_context(say),
        _ => {}
    }
    UnixListener::bind(path).with_context(say)
}

pub async fn serve(listener: UnixListener, app: Arc<App>) {
    let turns = Arc::new(Semaphore::new(AT_ONCE));
    loop {
        let Ok(turn) = turns.clone().acquire_owned().await else {
            return;
        };
        match listener.accept().await {
            Ok((stream, _)) => {
                let app = app.clone();
                tokio::spawn(async move {
                    let _turn = turn;
                    if let Err(e) = answer(stream, &app).await {
                        qlog::debug!("сокет файлов: {e:#}");
                    }
                });
            }
            Err(e) => {
                qlog::error!("сокет файлов: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

async fn answer(mut stream: UnixStream, app: &App) -> Result<()> {
    let mut line = String::new();
    let mut ask = BufReader::new((&mut stream).take(LINE));
    timeout(ASK, ask.read_line(&mut line)).await??;
    let rel = line.strip_suffix('\n').unwrap_or_default().to_owned();
    let theirs = library_root(&rel).is_some_and(|r| r != "lib/") && plain_file(&rel);
    let place = Some(&rel)
        .filter(|r| theirs && may_have(app, r, None).is_ok())
        .and_then(|r| app.covers.place(r, Purpose::Play));
    let opened = match place {
        Some((store, file)) => {
            let open = move || Ok((store.len(&file)?, store.stream(&file, 0, u64::MAX)?));
            match tokio::task::spawn_blocking(open).await? {
                Ok(o) => Some(o),
                Err::<_, std::io::Error>(e) => {
                    qlog::warn!("{rel}: {e}");
                    None
                }
            }
        }
        None => None,
    };
    let Some((len, from)) = opened else {
        return Ok(stream.write_all(b"-\n").await?);
    };
    stream.write_all(format!("{len}\n").as_bytes()).await?;
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    tokio::task::spawn_blocking(move || store::pump(from, |p| tx.blocking_send(p).is_ok()));
    while let Some(piece) = rx.recv().await {
        timeout(SEND, stream.write_all(&piece?)).await??;
    }
    Ok(stream.shutdown().await?)
}
