//! Where a library's files are: a folder of the disk, or an S3 bucket read directly (a
//! remote of rclone's configuration file: plain, or under its crypt). The rest of the site
//! sees the same: a folder's entries, a file read from any place of it.
//!
//! Paths are relative to the library, `/` between the names. Nothing is ever written, and
//! nothing of a remote file is kept but a window of it while it is read.

#![forbid(unsafe_code)]

mod conf;
mod crypt;
mod s3;
pub mod stats;

use crypt::{BLOCK, Cipher, HEAD, Opened, SEALED};
use s3::S3;
use stats::{Op, Purpose};
use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub use conf::Conf;

/// A library's files, and what they are read for (the scan, unless it is said:
/// [`Store::for_`]).
#[derive(Clone)]
pub struct Store(Arc<Kind>, Purpose);

enum Kind {
    Folder(PathBuf),
    Remote(Box<Remote>),
}

struct Remote {
    /// As the configuration names it, for the log.
    name: String,
    s3: S3,
    prefix: String,
    cipher: Option<Arc<Cipher>>,
    /// What is known of the files read lately: a seek asks for its bytes at once.
    known: Mutex<HashMap<String, Meta>>,
}

/// Files remembered at once.
const KNOWN: usize = 1024;

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    /// Seconds and nanoseconds since 1970: the file's time, or when it came to the bucket.
    pub modified: Option<(u64, u32)>,
}

/// A file of a remote as it is now.
#[derive(Clone)]
struct Meta {
    /// Its size, and in the store.
    len: u64,
    stored: u64,
    etag: String,
    nonce: [u8; 24],
}

impl std::fmt::Display for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &*self.0 {
            Kind::Folder(p) => write!(f, "{}", p.display()),
            Kind::Remote(r) => write!(f, "{}", r.name),
        }
    }
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Store({self})")
    }
}

impl Store {
    pub fn folder(path: impl Into<PathBuf>) -> Self {
        Self(Arc::new(Kind::Folder(path.into())), Purpose::default())
    }

    /// The same library read for `purpose`: its requests are counted apart ([`stats`]).
    pub fn for_(&self, purpose: Purpose) -> Self {
        Self(self.0.clone(), purpose)
    }

    /// `at`: a folder's path, or `<remote>:<bucket>/<path>` of `conf`.
    pub fn parse(at: &str, conf: Option<&Conf>) -> anyhow::Result<Self> {
        // a remote's name comes before any `/`
        if !at.split('/').next().unwrap_or("").contains(':') {
            return Ok(Self::folder(at));
        }
        let conf = conf.ok_or_else(|| {
            anyhow::anyhow!("{at}: медиатека в S3, а файла rclone.conf нет (--rclone-conf)")
        })?;
        let p = conf.place(at)?;
        qlog::info!(
            "медиатека {at}: S3 {}, бакет {}{}",
            p.s3.endpoint,
            p.bucket,
            if p.cipher.is_some() {
                ", rclone crypt"
            } else {
                ""
            }
        );
        let remote = Remote {
            name: at.to_owned(),
            s3: S3::new(p.s3, p.bucket),
            prefix: p.prefix,
            cipher: p.cipher.map(Arc::new),
            known: Mutex::default(),
        };
        Ok(Self(
            Arc::new(Kind::Remote(Box::new(remote))),
            Purpose::default(),
        ))
    }

    /// The folder on the disk; `None`: a remote.
    pub fn on_disk(&self) -> Option<&Path> {
        match &*self.0 {
            Kind::Folder(p) => Some(p),
            Kind::Remote(_) => None,
        }
    }

    /// What is in a folder (`dir` empty: the library itself), in no order. Neither links nor
    /// devices; names not of UTF-8, or not of the crypt, are left out with a word in the log.
    /// Of a remote a folder that is not there is an empty one: a bucket has none.
    pub fn entries(&self, dir: &str) -> io::Result<Vec<Entry>> {
        safe(dir, true)?;
        match &*self.0 {
            Kind::Folder(root) => {
                let mut out = Vec::new();
                for e in root.join(dir).read_dir()? {
                    let e = e?;
                    let name = match e.file_name().into_string() {
                        Ok(n) => n,
                        Err(n) => {
                            qlog::warn!("{dir}: пропущено не-UTF-8 имя: {n:?}");
                            continue;
                        }
                    };
                    // it does not follow links
                    let kind = e.file_type()?;
                    if !kind.is_dir() && !kind.is_file() {
                        continue;
                    }
                    let m = e.metadata()?;
                    let modified = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| (d.as_secs(), d.subsec_nanos()));
                    out.push(Entry {
                        name,
                        folder: kind.is_dir(),
                        size: m.len(),
                        modified,
                    });
                }
                Ok(out)
            }
            Kind::Remote(r) => r.entries(dir, self.1),
        }
    }

    /// A file, to be read from any place of it.
    pub fn open(&self, file: &str) -> io::Result<File> {
        safe(file, false)?;
        match &*self.0 {
            Kind::Folder(root) => {
                let f = std::fs::File::open(root.join(file))?;
                let len = f.metadata()?.len();
                Ok(File(Source::Disk(f), len))
            }
            Kind::Remote(_) => {
                let far = Far::open(self.clone(), file)?;
                let len = far.meta.len;
                Ok(File(Source::Far(far), len))
            }
        }
    }

    /// The whole of a small file; one larger than `most` is an error.
    pub fn read(&self, file: &str, most: u64) -> io::Result<Vec<u8>> {
        let f = self.open(file)?;
        if f.len() > most {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!("файл больше {most} байт"),
            ));
        }
        let mut out = Vec::with_capacity(f.len() as usize);
        f.take(most).read_to_end(&mut out)?;
        Ok(out)
    }

    /// A file's size now.
    pub fn len(&self, file: &str) -> io::Result<u64> {
        safe(file, false)?;
        match &*self.0 {
            Kind::Folder(root) => {
                let m = std::fs::symlink_metadata(root.join(file))?;
                if m.is_file() {
                    Ok(m.len())
                } else {
                    Err(io::ErrorKind::NotFound.into())
                }
            }
            Kind::Remote(r) => Ok(r.meta(file, self.1)?.len),
        }
    }

    /// The bytes of a file from `from` on, `len` of them at most, as they come: a stream to
    /// a listener holds a block of it, whatever its length.
    pub fn stream(&self, file: &str, from: u64, len: u64) -> io::Result<Box<dyn Read + Send>> {
        safe(file, false)?;
        match &*self.0 {
            Kind::Folder(root) => {
                let mut f = std::fs::File::open(root.join(file))?;
                f.seek(SeekFrom::Start(from))?;
                Ok(Box::new(f.take(len)))
            }
            Kind::Remote(r) => {
                for again in [true, false] {
                    let meta = r.meta(file, self.1)?;
                    match self.pull(file, &meta, from, len) {
                        // another version since it was read last: as it is now
                        Err(e) if again && e.kind() == io::ErrorKind::InvalidData => {
                            r.forget(file);
                        }
                        got => return got,
                    }
                }
                Err(io::ErrorKind::InvalidData.into())
            }
        }
    }

    /// [`Store::stream`] of a remote's file as `meta` knows it.
    fn pull(
        &self,
        file: &str,
        meta: &Meta,
        from: u64,
        len: u64,
    ) -> io::Result<Box<dyn Read + Send>> {
        let Kind::Remote(r) = &*self.0 else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let len = len.min(meta.len.saturating_sub(from));
        if len == 0 {
            return Ok(Box::new(io::empty()));
        }
        let key = r.key(file);
        let Some(cipher) = &r.cipher else {
            return Ok(Box::new(Pull::new(
                self.clone(),
                key,
                meta,
                from,
                from + len,
            )?));
        };
        // whole blocks, from the one with the first byte to the one with the last
        let (first, last) = (from / BLOCK as u64, (from + len - 1) / BLOCK as u64);
        let at = |n: u64| (HEAD as u64 + n * SEALED as u64).min(meta.stored);
        let raw = Pull::new(self.clone(), key, meta, at(first), at(last + 1))?;
        let mut text = Opened::new(raw, cipher.clone(), meta.nonce, first);
        let skip = from - first * BLOCK as u64;
        if io::copy(&mut (&mut text).take(skip), &mut io::sink())? != skip {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(Box::new(text.take(len)))
    }
}

/// Reads `from` to its end, a piece at a time, handing each on while `to` takes them (a
/// listener gone: `false`). For a thread that may block; the pieces wait for the listener.
pub fn pump(mut from: impl Read, mut to: impl FnMut(io::Result<Vec<u8>>) -> bool) {
    loop {
        let mut piece = vec![0; BLOCK];
        match from.read(&mut piece) {
            Ok(0) => return,
            Ok(n) => {
                piece.truncate(n);
                if !to(Ok(piece)) {
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                to(Err(e));
                return;
            }
        }
    }
}

/// A path inside the library: no `..`, nothing hidden behind an empty name.
fn safe(path: &str, empty: bool) -> io::Result<()> {
    let ok = if path.is_empty() {
        empty
    } else {
        path.split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.contains('\0'))
    };
    if ok {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "не путь медиатеки",
        ))
    }
}

impl Remote {
    fn under(&self, inner: &str) -> String {
        match (self.prefix.is_empty(), inner.is_empty()) {
            (_, true) => self.prefix.clone(),
            (true, _) => inner.to_owned(),
            _ => format!("{}/{inner}", self.prefix),
        }
    }

    fn key(&self, file: &str) -> String {
        match &self.cipher {
            Some(c) => self.under(&c.file(file)),
            None => self.under(file),
        }
    }

    fn entries(&self, dir: &str, purpose: Purpose) -> io::Result<Vec<Entry>> {
        let inner = self.cipher.as_ref().map_or(dir.to_owned(), |c| c.path(dir));
        let mut prefix = self.under(&inner);
        if !prefix.is_empty() {
            prefix.push('/');
        }
        let (objects, folders) = self
            .s3
            .list(&prefix, purpose)
            .map_err(|e| io::Error::other(format!("{}: {e:#}", self.name)))?;
        let mut out = Vec::with_capacity(objects.len() + folders.len());
        let name = |key: &str, folder: bool| -> Option<String> {
            let raw = key.strip_prefix(&prefix)?.trim_end_matches('/');
            // the folder's own mark, a key with nothing after it
            if raw.is_empty() {
                return None;
            }
            let name = match &self.cipher {
                Some(c) => c.open_name(raw, folder),
                None => Some(raw.to_owned()),
            };
            // a name that would be a path is no name of a file
            let name = name.filter(|n| !n.contains('/') && safe(n, false).is_ok());
            if name.is_none() {
                qlog::warn!("{}: {dir}: пропущено чужое имя", self.name);
            }
            name
        };
        for f in &folders {
            out.extend(name(f, true).map(|name| Entry {
                name,
                folder: true,
                size: 0,
                modified: None,
            }));
        }
        for o in &objects {
            let Some(name) = name(&o.key, false) else {
                continue;
            };
            let size = match self.cipher {
                Some(_) => match crypt::text_size(o.size) {
                    Some(n) => n,
                    None => {
                        qlog::warn!("{}: {dir}/{name}: файл обрезан, пропущен", self.name);
                        continue;
                    }
                },
                None => o.size,
            };
            out.push(Entry {
                name,
                folder: false,
                size,
                modified: Some((o.modified, 0)),
            });
        }
        Ok(out)
    }

    /// The first bytes of a file as they are in the store (`n` of them at most), and what
    /// they and the answer tell of it.
    fn first(&self, file: &str, n: u64, purpose: Purpose) -> io::Result<(Meta, Vec<u8>)> {
        let most = n.max(HEAD as u64);
        let p = self.s3.get(&self.key(file), 0, most, None, purpose)?;
        let mut head = Vec::with_capacity(n.min(p.total) as usize);
        let want = most.min(p.total);
        let started = Instant::now();
        p.body.take(want).read_to_end(&mut head)?;
        let meter = self.s3.meter(purpose, Op::Get);
        meter.read(head.len(), started.elapsed());
        if (head.len() as u64) < want {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let (len, nonce) = match &self.cipher {
            None => (p.total, [0; 24]),
            Some(_) => {
                let bad = || io::Error::new(io::ErrorKind::InvalidData, "файл crypt обрезан");
                let nonce = Cipher::nonce(head.get(..HEAD).ok_or_else(bad)?)?;
                (crypt::text_size(p.total).ok_or_else(bad)?, nonce)
            }
        };
        let meta = Meta {
            len,
            stored: p.total,
            etag: p.etag,
            nonce,
        };
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        if known.len() >= KNOWN {
            known.clear();
        }
        known.insert(file.to_owned(), meta.clone());
        Ok((meta, head))
    }

    fn meta(&self, file: &str, purpose: Purpose) -> io::Result<Meta> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = known.get(file) {
            return Ok(m.clone());
        }
        drop(known);
        Ok(self.first(file, HEAD as u64, purpose)?.0)
    }

    fn forget(&self, file: &str) {
        self.known
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(file);
    }
}

/// The bytes of an object from `at` to `end` as they are in the store: a connection that
/// breaks or stalls is made again from where it was, to the same version of the object.
struct Pull {
    store: Store,
    key: String,
    etag: String,
    at: u64,
    end: u64,
    body: Option<ureq::BodyReader<'static>>,
    /// Breaks in a row with nothing read between them.
    broken: u32,
}

/// So many of them, and it is given up.
const BROKEN: u32 = 3;

impl Pull {
    fn new(store: Store, key: String, meta: &Meta, at: u64, end: u64) -> io::Result<Self> {
        let mut p = Self {
            store,
            key,
            etag: meta.etag.clone(),
            at,
            end,
            body: None,
            broken: 0,
        };
        p.connect()?;
        Ok(p)
    }

    fn connect(&mut self) -> io::Result<()> {
        let Kind::Remote(r) = &*self.store.0 else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let etag = Some(self.etag.as_str()).filter(|t| !t.is_empty());
        let len = self.end - self.at;
        let p = r.s3.get(&self.key, self.at, len, etag, self.store.1)?;
        self.body = Some(p.body);
        Ok(())
    }
}

impl Read for Pull {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = usize::try_from(self.end - self.at).unwrap_or(usize::MAX);
        if left == 0 || out.is_empty() {
            return Ok(0);
        }
        let most = out.len().min(left);
        loop {
            if self.body.is_none() {
                self.connect()?;
            }
            let Some(body) = &mut self.body else {
                return Err(io::ErrorKind::NotConnected.into());
            };
            let started = Instant::now();
            let got = body.read(&mut out[..most]);
            let Kind::Remote(r) = &*self.store.0 else {
                return Err(io::ErrorKind::Unsupported.into());
            };
            let meter = r.s3.meter(self.store.1, Op::Get);
            meter.read(got.as_ref().map_or(0, |n| *n), started.elapsed());
            match got {
                Ok(n) if n > 0 => {
                    self.at += n as u64;
                    self.broken = 0;
                    if self.at == self.end {
                        // read to its end: the connection serves the next one
                        self.body = None;
                    }
                    return Ok(n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                got => {
                    self.body = None;
                    self.broken += 1;
                    if self.broken > BROKEN {
                        return got.and(Err(io::ErrorKind::UnexpectedEof.into()));
                    }
                    meter.again();
                    qlog::debug!("S3: чтение прервано на {}, продолжаю", self.at);
                }
            }
        }
    }
}

/// A file open for reading.
pub struct File(Source, u64);

enum Source {
    Disk(std::fs::File),
    Far(Far),
}

impl File {
    pub fn len(&self) -> u64 {
        self.1
    }

    pub fn is_empty(&self) -> bool {
        self.1 == 0
    }
}

impl Read for File {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match &mut self.0 {
            Source::Disk(f) => f.read(out),
            Source::Far(f) => f.read(out),
        }
    }
}

impl Seek for File {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        match &mut self.0 {
            Source::Disk(f) => f.seek(to),
            Source::Far(f) => f.seek(to),
        }
    }
}

/// A remote's file, a window of it at a time: the first is small (most files are opened for
/// what their beginning says), those after it grow while it is read on.
struct Far {
    store: Store,
    file: String,
    meta: Meta,
    at: u64,
    start: u64,
    window: Vec<u8>,
    /// How much is asked for next.
    next: u64,
}

const WINDOW: u64 = BLOCK as u64;
const WINDOW_MAX: u64 = 1 << 20;

impl Far {
    fn open(store: Store, file: &str) -> io::Result<Self> {
        let Kind::Remote(r) = &*store.0 else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let (meta, window) = match &r.cipher {
            None => r.first(file, WINDOW, store.1)?,
            Some(c) => {
                let (meta, raw) = r.first(file, (HEAD + SEALED) as u64, store.1)?;
                let mut text = Vec::with_capacity(BLOCK);
                Opened::new(&raw[HEAD..], c.clone(), meta.nonce, 0).read_to_end(&mut text)?;
                (meta, text)
            }
        };
        Ok(Self {
            file: file.to_owned(),
            meta,
            at: 0,
            start: 0,
            window,
            next: WINDOW * 4,
            store,
        })
    }
}

impl Read for Far {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.meta.len || out.is_empty() {
            return Ok(0);
        }
        let end = self.start + self.window.len() as u64;
        if !(self.start..end).contains(&self.at) {
            let on = self.at == end;
            let n = if on { self.next } else { WINDOW };
            self.next = (n * 4).min(WINDOW_MAX);
            let mut from = self.store.pull(&self.file, &self.meta, self.at, n)?;
            self.window.clear();
            self.start = self.at;
            from.read_to_end(&mut self.window)?;
            if self.window.is_empty() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        let here = (self.at - self.start) as usize;
        let n = out.len().min(self.window.len() - here);
        out[..n].copy_from_slice(&self.window[here..here + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Far {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
            SeekFrom::End(n) => self.meta.len.checked_add_signed(n),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
