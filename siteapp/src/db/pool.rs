//! Connections to PostgreSQL: a few, kept open, each lent to one caller at a time. Every wait
//! is bounded, and while the server is away the callers are told so at once instead of
//! waiting for it one after another: the site's open sections do without the database.

use anyhow::{Context, Result, bail};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::task;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;
use tokio_postgres::config::{Host, SslMode, TargetSessionAttrs};
use tokio_postgres::tls::{ChannelBinding, MakeTlsConnect, TlsConnect, TlsStream};
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, NoTls, Row, Statement};

/// Connections at most: the queries are small, a handful serves thousands a second.
const SIZE: usize = 4;
/// How long a caller waits for a free connection, for a new one, for an answer.
const TURN: Duration = Duration::from_secs(2);
const CONNECT: Duration = Duration::from_secs(2);
/// The whole of opening one: TLS and signing in too; and a sign of life of an old one.
const OPEN: Duration = Duration::from_secs(3);
const ALIVE: Duration = Duration::from_secs(1);
const ANSWER: Duration = Duration::from_secs(4);
/// After a connection failed: nobody tries again for this long.
const REST: Duration = Duration::from_secs(2);
/// A connection idle for longer is asked whether it still lives (a server that moved to
/// another node leaves the old ones hanging).
const IDLE: Duration = Duration::from_secs(5);
/// The server's own limits, a little under `ANSWER`: it gives up first, its locks go.
const LIMITS: &str = "-c statement_timeout=3000 -c lock_timeout=2000 \
                      -c idle_in_transaction_session_timeout=10000";

pub type Params<'a> = &'a [&'a (dyn ToSql + Sync)];

struct Shared {
    config: tokio_postgres::Config,
    /// The authority the server's certificate must be signed by; none: no TLS.
    ca: Option<PathBuf>,
    idle: Mutex<Vec<(Kept, Instant)>>,
    /// When the server was found away; none: it answers.
    away: Mutex<Option<Instant>>,
    /// It has been asked before: the first try of a pod just started may come before the
    /// network lets it out, and is no fault yet.
    asked: AtomicBool,
}

impl Shared {
    /// See [`Pool::place`].
    fn place(&self) -> String {
        let c = &self.config;
        let hosts: Vec<String> = (c.get_hosts().iter())
            .map(|h| match h {
                Host::Tcp(h) => h.clone(),
                #[cfg(unix)]
                Host::Unix(p) => p.display().to_string(),
            })
            .collect();
        format!(
            "{}/{}{}",
            hosts.join(","),
            c.get_dbname().unwrap_or_default(),
            if self.ca.is_some() {
                ""
            } else {
                " (без TLS)"
            }
        )
    }

    /// The server does not answer: said once, not by every request that needs it; the
    /// connections to it are of no use.
    fn gone(&self, why: &str) {
        lock(&self.idle).clear();
        if lock(&self.away).replace(Instant::now()).is_none() {
            let said = format!("база недоступна: {}: {why}", self.place());
            if self.asked.load(Relaxed) {
                qlog::error!("{said}");
            } else {
                qlog::warn!("{said}");
            }
        }
    }
}

struct Kept {
    client: Client,
    /// The statements prepared on this connection.
    known: HashMap<&'static str, Statement>,
}

#[derive(Clone)]
pub struct Pool {
    shared: Arc<Shared>,
    turns: Arc<Semaphore>,
}

impl Pool {
    /// The server at `url` (`postgresql://user:password@host:port/database`), nothing asked
    /// of it yet. TLS with the server's certificate checked against `ca` (a PEM file), the
    /// host's name included; only `sslmode=disable` in the URL does without it. `options`:
    /// more of the server's settings for the sessions (`-c name=value`).
    pub fn new(url: &str, ca: Option<&Path>, options: &str) -> Result<Self> {
        // the error names the part that is wrong, never its value
        let mut config: tokio_postgres::Config = url.trim().parse().context("адрес базы")?;
        if config.get_hosts().is_empty() || config.get_dbname().is_none() {
            bail!("адрес базы: нужны сервер и имя базы");
        }
        let ca = match (config.get_ssl_mode(), ca) {
            (SslMode::Disable, _) => None,
            (_, Some(ca)) => {
                Tls::trusting(ca)?;
                Some(ca.to_owned())
            }
            (_, None) => {
                bail!("адрес базы: нужен сертификат её центра (для TLS) или явное sslmode=disable")
            }
        };
        if ca.is_some() {
            config.ssl_mode(SslMode::Require);
        }
        let options = [config.get_options().unwrap_or_default(), LIMITS, options].join(" ");
        config
            .options(options.trim())
            .application_name("siteapp")
            .connect_timeout(CONNECT)
            .keepalives_idle(Duration::from_secs(30))
            .keepalives_interval(Duration::from_secs(5))
            .keepalives_retries(3)
            .tcp_user_timeout(Duration::from_secs(10))
            // a copy of the server that only reads is of no use here
            .target_session_attrs(TargetSessionAttrs::ReadWrite);
        Ok(Self {
            shared: Arc::new(Shared {
                config,
                ca,
                idle: Mutex::default(),
                away: Mutex::default(),
                asked: AtomicBool::new(false),
            }),
            turns: Arc::new(Semaphore::new(SIZE)),
        })
    }

    /// Where the database is, for the log: the server and the database, nothing secret.
    pub fn place(&self) -> String {
        self.shared.place()
    }

    /// A connection, when one is free: an open one, else a new one.
    pub async fn get(&self) -> Result<Conn> {
        let s = &self.shared;
        // away: one of the callers looks whether it is back, the others do not wait for it
        if let Some(at) = &mut *lock(&s.away) {
            if at.elapsed() < REST {
                bail!("база недоступна");
            }
            *at = Instant::now();
        }
        let turn = timeout(TURN, self.turns.clone().acquire_owned())
            .await
            .context("все соединения с базой заняты")??;
        loop {
            let Some((kept, since)) = lock(&s.idle).pop() else {
                break;
            };
            let alive = !kept.client.is_closed()
                && (since.elapsed() < IDLE
                    || matches!(
                        timeout(ALIVE, kept.client.check_connection()).await,
                        Ok(Ok(()))
                    ));
            if alive {
                return Ok(self.lend(kept, turn));
            }
        }
        let opened = timeout(OPEN, self.connect()).await;
        match opened {
            Ok(Ok(client)) => {
                s.asked.store(true, Relaxed);
                let known = HashMap::new();
                Ok(self.lend(Kept { client, known }, turn))
            }
            failed => {
                let e = match failed {
                    Ok(Err(e)) => e,
                    _ => anyhow::anyhow!("не ответила вовремя"),
                };
                s.gone(&format!("{e:#}"));
                s.asked.store(true, Relaxed);
                Err(e.context("база недоступна"))
            }
        }
    }

    fn lend(&self, kept: Kept, turn: OwnedSemaphorePermit) -> Conn {
        if lock(&self.shared.away).take().is_some() {
            qlog::info!("база снова отвечает: {}", self.place());
        }
        Conn {
            kept: Some(kept),
            to: self.shared.clone(),
            spoiled: false,
            begun: false,
            _turn: turn,
        }
    }

    async fn connect(&self) -> Result<Client> {
        let c = &self.shared.config;
        Ok(match &self.shared.ca {
            // the file is read again each time: the authority is renewed every few months
            Some(ca) => {
                let (client, connection) = c.connect(Tls::trusting(ca)?).await?;
                tokio::spawn(ends(connection));
                client
            }
            None => {
                let (client, connection) = c.connect(NoTls).await?;
                tokio::spawn(ends(connection));
                client
            }
        })
    }
}

/// A connection's own work, till it ends.
async fn ends(connection: impl Future<Output = Result<(), tokio_postgres::Error>>) {
    if let Err(e) = connection.await {
        qlog::debug!("соединение с базой: {e}");
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A connection lent. It goes back to the pool when dropped, unless something went wrong on
/// it or a transaction was left open (its caller gone half way): then it is closed, and the
/// server undoes what was not committed.
pub struct Conn {
    kept: Option<Kept>,
    to: Arc<Shared>,
    spoiled: bool,
    begun: bool,
    _turn: OwnedSemaphorePermit,
}

impl Conn {
    fn kept(&mut self) -> &mut Kept {
        self.kept.as_mut().expect("a lent connection")
    }

    /// An answer that came, or what went wrong; the connection is not used again unless the
    /// server only refused the row (a value taken already).
    fn settle<T>(
        &mut self,
        r: Result<Result<T, tokio_postgres::Error>, tokio::time::error::Elapsed>,
    ) -> Result<T> {
        match r {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => {
                self.spoiled |= e.code().is_none_or(|c| !c.code().starts_with("23"));
                Err(anyhow::Error::from(e).context("запрос к базе"))
            }
            // (a query that is only slow is stopped by the server itself, sooner)
            Err(_) => {
                self.spoiled = true;
                self.to.gone("не ответила вовремя");
                bail!("база не ответила вовремя")
            }
        }
    }

    async fn prepared(&mut self, sql: &'static str) -> Result<Statement> {
        if let Some(s) = self.kept().known.get(sql) {
            return Ok(s.clone());
        }
        let r = timeout(ANSWER, self.kept().client.prepare(sql)).await;
        let s = self.settle(r)?;
        self.kept().known.insert(sql, s.clone());
        Ok(s)
    }

    pub async fn all(&mut self, sql: &'static str, params: Params<'_>) -> Result<Vec<Row>> {
        let s = self.prepared(sql).await?;
        let r = timeout(ANSWER, self.kept().client.query(&s, params)).await;
        self.settle(r)
    }

    /// The first row, if there is one.
    pub async fn first(&mut self, sql: &'static str, params: Params<'_>) -> Result<Option<Row>> {
        Ok(self.all(sql, params).await?.into_iter().next())
    }

    /// The row there always is (a count, a row just made).
    pub async fn one(&mut self, sql: &'static str, params: Params<'_>) -> Result<Row> {
        self.first(sql, params).await?.context("база: нет строки")
    }

    /// How many rows it changed.
    pub async fn run(&mut self, sql: &'static str, params: Params<'_>) -> Result<u64> {
        let s = self.prepared(sql).await?;
        let r = timeout(ANSWER, self.kept().client.execute(&s, params)).await;
        self.settle(r)
    }

    /// Several statements with no values in them (the schema).
    pub async fn batch(&mut self, sql: &str) -> Result<()> {
        let r = timeout(ANSWER, self.kept().client.batch_execute(sql)).await;
        self.settle(r)
    }

    /// Begins a transaction: undone unless [`commit`](Self::commit)ted.
    pub async fn begin(&mut self) -> Result<()> {
        self.begun = true;
        self.batch("BEGIN").await
    }

    pub async fn commit(&mut self) -> Result<()> {
        self.batch("COMMIT").await?;
        self.begun = false;
        Ok(())
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        if let Some(k) = self.kept.take()
            && !self.spoiled
            && !self.begun
            && !k.client.is_closed()
        {
            lock(&self.to.idle).push((k, Instant::now()));
        }
    }
}

/// TLS 1.3 to a server whose certificate the given authority signed.
#[derive(Clone)]
struct Tls(Arc<rustls::ClientConfig>);

impl Tls {
    fn trusting(ca: &Path) -> Result<Self> {
        let say = || format!("сертификат центра базы {}", ca.display());
        let mut roots = rustls::RootCertStore::empty();
        for cert in CertificateDer::pem_file_iter(ca).with_context(say)? {
            roots.add(cert.with_context(say)?).with_context(say)?;
        }
        if roots.is_empty() {
            bail!("{}: пуст", say());
        }
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self(Arc::new(config)))
    }
}

struct Handshake {
    config: Arc<rustls::ClientConfig>,
    host: ServerName<'static>,
}

struct Secured<S>(tokio_rustls::client::TlsStream<S>);

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> MakeTlsConnect<S> for Tls {
    type Stream = Secured<S>;
    type TlsConnect = Handshake;
    type Error = rustls::pki_types::InvalidDnsNameError;

    fn make_tls_connect(&mut self, host: &str) -> Result<Handshake, Self::Error> {
        Ok(Handshake {
            config: self.0.clone(),
            host: ServerName::try_from(host.to_owned())?,
        })
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> TlsConnect<S> for Handshake {
    type Stream = Secured<S>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = io::Result<Secured<S>>> + Send>>;

    fn connect(self, stream: S) -> Self::Future {
        let tls = tokio_rustls::TlsConnector::from(self.config);
        Box::pin(async move { tls.connect(self.host, stream).await.map(Secured) })
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> TlsStream for Secured<S> {
    /// None: the certificate is checked, nobody stands in between.
    fn channel_binding(&self) -> ChannelBinding {
        ChannelBinding::none()
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for Secured<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> task::Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for Secured<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
        buf: &[u8],
    ) -> task::Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
    ) -> task::Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
    ) -> task::Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}
