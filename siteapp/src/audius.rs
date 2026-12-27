//! Audius (audius.co, an open music platform) as one more library of the site, `audius`:
//! its charts become folders of the catalog at every scan (`--audius <app name>`), their
//! tracks `lib/audius/<id>.mp3`. The player asks this site for them: a request is checked
//! as any added library's file is (`private::handout`: the section, the limits, the log),
//! then sent on to where Audius keeps the track's bytes (`302` to its storage's signed
//! address, [`DIRECT`]): the visitor's browser fetches the media itself, from its own
//! address, not every visitor's through this server's one (the catalog, the search, the
//! checks stay here). Storage elsewhere (not allowed by the pages' CSP, nginx's
//! `MEDIA_SOURCES`): this module streams the track on, the visitor's Range passed on (a
//! seek), nothing kept.
//!
//! The folders, each under its group's heading on the section's page: the charts
//! (`GET /v1/tracks/trending`, its underground one), a chart a genre (`?genre=`), the
//! week's trending playlists (`/v1/playlists/trending`, their tracks), the charts' first
//! artists (`/v1/users/<id>/tracks`, the most played). The section's page has a search
//! too (`/v1/tracks/search`): its results are a page drawn when asked for
//! (`<section>search/<words>/`), not kept. `GET /v1/tracks/<id>/stream?no_redirect=true`
//! tells where a track's bytes are (a signed address of a content node, which sends on
//! to its storage). Every call carries the application's name (`app_name`), as Audius
//! asks.

use anyhow::{Context, Result, bail};
use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use podscan::catalog::{Episode, Folder};
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll};
use std::time::{Duration, Instant};

/// The library's id: its tracks are `lib/audius/<id>.mp3` on the site.
pub const LIBRARY: &str = "audius";

/// Audius's API.
const API: &str = "https://api.audius.co/v1";

/// The charts: slug, title, the API's path, its `time`.
const CHARTS: &[(&str, &str, &str, &str)] = &[
    (
        "audius-trending-week",
        "Trending: week",
        "/tracks/trending",
        "week",
    ),
    (
        "audius-trending-month",
        "Trending: month",
        "/tracks/trending",
        "month",
    ),
    (
        "audius-trending-all",
        "Trending: all time",
        "/tracks/trending",
        "allTime",
    ),
    (
        "audius-underground",
        "Underground trending",
        "/tracks/trending/underground",
        "",
    ),
];

/// The genres with a chart of their own (Audius's names).
const GENRES: &[&str] = &[
    "Electronic",
    "Hip-Hop/Rap",
    "Pop",
    "Rock",
    "Alternative",
    "Ambient",
    "Lo-Fi",
    "House",
    "Techno",
    "Drum & Bass",
    "Dubstep",
    "Trap",
    "Jazz",
    "R&B/Soul",
    "Experimental",
    "Soundtrack",
    "World",
    "Classical",
];

/// The folder groups (`Folder::group`; the site has their headings).
const CHARTS_GROUP: &str = "charts";
const GENRES_GROUP: &str = "genres";
const PLAYLISTS_GROUP: &str = "playlists";
const ARTISTS_GROUP: &str = "artists";

/// Tracks a chart gives at most (the API's own limit).
const PER_FEED: usize = 100;

/// Tracks of a genre's chart, of an artist.
const PER_GENRE: usize = 50;
const PER_ARTIST: usize = 50;

/// Trending playlists, and the tracks of one at most.
const PLAYLISTS: usize = 20;
const PER_PLAYLIST: usize = 200;

/// Artists: the first ones of the week's chart and the underground one.
const ARTISTS: usize = 20;

/// Tracks a search finds at most; its words at most (characters).
const PER_SEARCH: usize = 50;
pub const SEARCH_MAX: usize = 100;

/// Requests to Audius at a time during a scan.
const AT_ONCE: usize = 8;

/// How long a track's stream address is used again (it is signed with a time).
const ADDRESS_TTL: Duration = Duration::from_secs(60);

/// The storage a browser is sent to for a track's bytes (a host ending so; it allows any
/// page's script to read them, Range too): the same as nginx's `MEDIA_SOURCES`.
const DIRECT: &[&str] = &[".r2.cloudflarestorage.com"];

/// Bytes read from Audius and handed on at a time.
const PIECE: usize = 64 << 10;

pub struct Audius {
    app_name: String,
    agent: ureq::Agent,
    /// Where each track's bytes were found lately.
    addresses: Mutex<HashMap<String, (String, Instant)>>,
    /// Where each track's storage was found lately (`None`: not one of [`DIRECT`]).
    storage: Mutex<HashMap<String, (Option<String>, Instant)>>,
    /// Each track's picture's addresses, as its lists gave them: its node's, then its
    /// mirrors' (at most [`ARTWORKS`] tracks).
    artwork: Mutex<HashMap<String, Vec<String>>>,
    /// The pictures fetched lately: their bytes and type (at most [`COVERS`]).
    covers: Mutex<HashMap<String, (bytes::Bytes, &'static str, Instant)>>,
}

/// The size of a track's picture the site gives: the biggest (the player scales it down
/// to the size it shows it at, never up).
const ARTWORK_SIZE: &str = "1000x1000";

/// Pictures' addresses kept, pictures kept (each some 50–300 KB), a picture at most.
const ARTWORKS: usize = 50_000;
const COVERS: usize = 256;
const COVER_BYTES: u64 = 2 << 20;

#[derive(Deserialize)]
struct Tracks {
    data: Vec<Track>,
}

#[derive(Deserialize)]
struct Track {
    id: String,
    title: String,
    /// Its picture's addresses by size (`150x150`, `480x480`, `1000x1000`, `mirrors`).
    #[serde(default)]
    artwork: Option<HashMap<String, serde_json::Value>>,
    #[serde(default)]
    duration: Option<u64>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    genre: Option<String>,
    #[serde(default)]
    user: Option<User>,
    #[serde(default)]
    is_delete: bool,
    #[serde(default)]
    is_streamable: Option<bool>,
    #[serde(default)]
    is_available: Option<bool>,
    /// Gated (paid, for followers): not for everyone, left out.
    #[serde(default)]
    stream_conditions: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct User {
    #[serde(default)]
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct Playlists {
    data: Vec<Playlist>,
}

#[derive(Deserialize)]
struct Playlist {
    id: String,
    playlist_name: String,
}

/// A folder to fetch: its slug, title, group, the API's path and query.
struct Job {
    slug: String,
    title: String,
    group: &'static str,
    path: String,
    query: Vec<(&'static str, String)>,
}

#[derive(Deserialize)]
struct Address {
    data: String,
}

/// An app name Audius gets: letters, digits, `-`, `_`, `.`, at most 64.
pub fn valid_app_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// A track's id as Audius gives it (a short hash): letters and digits, at most 16.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 16 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Audius {
    pub fn new(app_name: &str) -> Result<Self> {
        if !valid_app_name(app_name) {
            bail!("некорректное имя приложения Audius: {app_name:?}");
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .https_only(true)
            .user_agent("siteapp")
            .build()
            .into();
        Ok(Self {
            app_name: app_name.to_owned(),
            agent,
            addresses: Mutex::default(),
            storage: Mutex::default(),
            artwork: Mutex::default(),
            covers: Mutex::default(),
        })
    }

    /// The charts, genres, playlists and artists as folders of the catalog (`base_url`:
    /// the site's, for the playlists' links). One that fails is left out (said so); none
    /// at all: an error.
    pub fn folders(&self, base_url: &str) -> Result<Vec<Folder>> {
        let started = Instant::now();
        let mut jobs: Vec<Job> = CHARTS
            .iter()
            .map(|(slug, title, path, time)| Job {
                slug: (*slug).to_owned(),
                title: (*title).to_owned(),
                group: CHARTS_GROUP,
                path: (*path).to_owned(),
                query: if time.is_empty() {
                    vec![("limit", PER_FEED.to_string())]
                } else {
                    vec![
                        ("time", (*time).to_owned()),
                        ("limit", PER_FEED.to_string()),
                    ]
                },
            })
            .collect();
        jobs.extend(GENRES.iter().map(|g| Job {
            slug: format!("audius-genre-{}", podscan::text::slugify(g)),
            title: (*g).to_owned(),
            group: GENRES_GROUP,
            path: "/tracks/trending".to_owned(),
            query: vec![
                ("genre", (*g).to_owned()),
                ("time", "week".to_owned()),
                ("limit", PER_GENRE.to_string()),
            ],
        }));
        match self.playlists() {
            Ok(list) => jobs.extend(list.into_iter().map(|p| Job {
                slug: format!("audius-playlist-{}", id_slug(&p.id)),
                title: p.playlist_name.trim().to_owned(),
                group: PLAYLISTS_GROUP,
                path: format!("/playlists/{}/tracks", p.id),
                query: Vec::new(),
            })),
            Err(e) => qlog::warn!("Audius: плейлисты: {e:#}"),
        }
        let mut results = run(&jobs, |j| self.tracks(&j.path, &j.query));
        // the artists: the first ones of the week's chart, then of the underground one
        let mut artists: Vec<(String, String)> = Vec::new();
        for i in [0, 3] {
            if let Some(Ok(tracks)) = results.get(i) {
                for u in tracks.iter().filter_map(|t| t.user.as_ref()) {
                    if artists.len() < ARTISTS
                        && valid_id(&u.id)
                        && !artists.iter().any(|(id, _)| *id == u.id)
                    {
                        artists.push((u.id.clone(), u.name.trim().to_owned()));
                    }
                }
            }
        }
        let more: Vec<Job> = artists
            .into_iter()
            .map(|(id, name)| Job {
                slug: format!("audius-artist-{}", id_slug(&id)),
                title: name,
                group: ARTISTS_GROUP,
                path: format!("/users/{id}/tracks"),
                query: vec![
                    ("sort", "plays".to_owned()),
                    ("limit", PER_ARTIST.to_string()),
                ],
            })
            .collect();
        results.extend(run(&more, |j| self.tracks(&j.path, &j.query)));
        jobs.extend(more);
        let mut out = Vec::new();
        let mut failed = 0;
        for (job, res) in jobs.iter().zip(results) {
            match res {
                Ok(tracks) if !tracks.is_empty() => {
                    let mut f = folder(&job.slug, &job.title, &tracks, base_url);
                    f.group = Some(job.group.to_owned());
                    out.push(f);
                }
                Ok(_) => {}
                Err(e) => {
                    qlog::warn!("Audius: {}: {e:#}", job.title);
                    failed += 1;
                }
            }
        }
        if out.is_empty() && failed > 0 {
            bail!("Audius не ответил");
        }
        qlog::info!(
            "скан {LIBRARY}: подборок {}, треков {} за {:.1} с",
            out.len(),
            out.iter().map(|f| f.episodes.len()).sum::<usize>(),
            started.elapsed().as_secs_f64()
        );
        Ok(out)
    }

    /// The tracks a search finds (`term`: the words, at most [`SEARCH_MAX`] characters),
    /// as episodes (none playable: none).
    pub fn search(&self, term: &str) -> Result<Vec<Episode>> {
        let tracks = self.tracks(
            "/tracks/search",
            &[
                ("query", term.to_owned()),
                ("limit", PER_SEARCH.to_string()),
            ],
        )?;
        Ok(folder("audius-search", "", &tracks, "").episodes)
    }

    /// The week's trending playlists (not albums: those are an artist's).
    fn playlists(&self) -> Result<Vec<Playlist>> {
        let mut res = self
            .get("/playlists/trending")
            .query("time", "week")
            .query("limit", PLAYLISTS.to_string())
            .call()
            .context("запрос")?;
        if res.status() != 200 {
            bail!("ответ {}", res.status());
        }
        let list: Playlists = res
            .body_mut()
            .with_config()
            .limit(16 << 20)
            .read_json()
            .context("ответ не JSON")?;
        Ok(list
            .data
            .into_iter()
            .filter(|p| valid_id(&p.id) && !p.playlist_name.trim().is_empty())
            .collect())
    }

    /// A request to the API (`path` after `/v1`), with the application's name.
    fn get(&self, path: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.agent
            .get(format!("{API}{path}"))
            .query("app_name", &self.app_name)
    }

    /// The tracks an API's list gives (only those anyone may play), at most
    /// [`PER_PLAYLIST`].
    fn tracks(&self, path: &str, query: &[(&str, String)]) -> Result<Vec<Track>> {
        let mut req = self.get(path);
        for (k, v) in query {
            req = req.query(*k, v);
        }
        let mut res = req.call().context("запрос")?;
        if res.status() != 200 {
            bail!("ответ {}", res.status());
        }
        let tracks: Tracks = res
            .body_mut()
            .with_config()
            .limit(16 << 20)
            .read_json()
            .context("ответ не JSON")?;
        Ok(tracks
            .data
            .into_iter()
            .filter(|t| {
                valid_id(&t.id)
                    && !t.is_delete
                    && t.is_streamable != Some(false)
                    && t.is_available != Some(false)
                    && t.stream_conditions
                        .as_ref()
                        .is_none_or(serde_json::Value::is_null)
            })
            .take(PER_PLAYLIST)
            .inspect(|t| self.keep_artwork(t))
            .collect())
    }

    /// A track's picture's address kept for its cover (`cover`).
    fn keep_artwork(&self, t: &Track) {
        let Some(url) = artwork_of(t) else { return };
        let mut known = self.artwork.lock().unwrap_or_else(|e| e.into_inner());
        if known.len() >= ARTWORKS {
            known.clear();
        }
        known.insert(t.id.clone(), url);
    }

    /// A track's picture (`lib/audius/<id>.jpg`): fetched from Audius by the application
    /// (its address is on any of Audius's content nodes: no page's CSP could name them
    /// all), kept a while; the visitor's browser gets it from this site.
    pub async fn cover(self: Arc<Self>, id: String) -> Response {
        if !valid_id(&id) {
            return crate::routes::error_page(StatusCode::NOT_FOUND);
        }
        let got = tokio::task::spawn_blocking(move || self.picture(&id)).await;
        match got {
            Ok(Ok((bytes, kind))) => {
                let mut r = (StatusCode::OK, Body::from(bytes)).into_response();
                let h = r.headers_mut();
                h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
                // whose it is depends on the cookie; the same picture for a day
                h.insert(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, max-age=86400"),
                );
                r
            }
            Ok(Err(e)) => {
                if e.downcast_ref::<Gone>().is_none() {
                    qlog::error!("Audius: картинка: {e:#}");
                }
                crate::routes::error_page(StatusCode::NOT_FOUND)
            }
            Err(_) => crate::routes::error_page(StatusCode::NOT_FOUND),
        }
    }

    fn picture(&self, id: &str) -> Result<(bytes::Bytes, &'static str)> {
        if let Some((b, kind, _)) = self
            .covers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
        {
            return Ok((b.clone(), kind));
        }
        let known = self
            .artwork
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned();
        let urls = match known {
            Some(u) => u,
            // not in a list lately: the track's own page of the API
            None => {
                let mut res = self.get(&format!("/tracks/{id}")).call().context("трек")?;
                if res.status() != 200 {
                    bail!(Gone);
                }
                #[derive(Deserialize)]
                struct One {
                    data: Track,
                }
                let one: One = res
                    .body_mut()
                    .with_config()
                    .limit(1 << 20)
                    .read_json()
                    .context("трек: не JSON")?;
                artwork_of(&one.data).ok_or(Gone)?
            }
        };
        // the node, else its mirrors (a node may be down), each given a few seconds
        let mut last = anyhow::anyhow!("картинка: нет адреса");
        let mut got = None;
        for url in urls.iter().take(4) {
            match self
                .agent
                .get(url)
                .config()
                .timeout_connect(Some(Duration::from_secs(3)))
                .timeout_global(Some(Duration::from_secs(10)))
                .build()
                .call()
            {
                Ok(r) if r.status() == 200 => {
                    got = Some(r);
                    break;
                }
                Ok(r) => last = anyhow::anyhow!("картинка: ответ {}", r.status()),
                Err(e) => last = anyhow::Error::new(e).context("картинка"),
            }
        }
        let Some(mut res) = got else {
            return Err(last);
        };
        let kind = match res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
        {
            "image/jpeg" => "image/jpeg",
            "image/png" => "image/png",
            "image/webp" => "image/webp",
            other => bail!("картинка: тип {other:?}"),
        };
        let bytes = bytes::Bytes::from(
            res.body_mut()
                .with_config()
                .limit(COVER_BYTES)
                .read_to_vec()
                .context("картинка")?,
        );
        let now = Instant::now();
        let mut kept = self.covers.lock().unwrap_or_else(|e| e.into_inner());
        if kept.len() >= COVERS {
            // the oldest half goes
            let mut at: Vec<Instant> = kept.values().map(|(_, _, t)| *t).collect();
            at.sort();
            let cut = at[at.len() / 2];
            kept.retain(|_, (_, _, t)| *t > cut);
        }
        kept.insert(id.to_owned(), (bytes.clone(), kind, now));
        Ok((bytes, kind))
    }

    /// Where a track's bytes are now: asked of the API (once a minute a track).
    fn address(&self, id: &str) -> Result<String> {
        let now = Instant::now();
        {
            let mut known = self.addresses.lock().unwrap_or_else(|e| e.into_inner());
            known.retain(|_, (_, at)| now.duration_since(*at) < ADDRESS_TTL);
            if let Some((a, _)) = known.get(id) {
                return Ok(a.clone());
            }
        }
        let mut res = self
            .get(&format!("/tracks/{id}/stream"))
            .query("no_redirect", "true")
            .call()
            .context("запрос адреса")?;
        if res.status() == 404 {
            bail!(Gone);
        }
        if res.status() != 200 {
            bail!("адрес: ответ {}", res.status());
        }
        let a: Address = res
            .body_mut()
            .with_config()
            .limit(64 << 10)
            .read_json()
            .context("адрес: не JSON")?;
        if !a.data.starts_with("https://") {
            bail!("адрес не https");
        }
        self.addresses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_owned(), (a.data.clone(), now));
        Ok(a.data)
    }

    /// The signed address of a track's bytes in a storage of [`DIRECT`] (the content
    /// node's redirect, not followed), once a minute a track; `None`: another one.
    fn direct(&self, id: &str) -> Result<Option<String>> {
        let now = Instant::now();
        {
            let mut known = self.storage.lock().unwrap_or_else(|e| e.into_inner());
            known.retain(|_, (_, at)| now.duration_since(*at) < ADDRESS_TTL);
            if let Some((a, _)) = known.get(id) {
                return Ok(a.clone());
            }
        }
        let node = self.address(id)?;
        let res = self
            .agent
            .get(&node)
            .config()
            .max_redirects(0)
            .build()
            .header("Range", "bytes=0-0")
            .call()
            .context("узел")?;
        if res.status() == 404 {
            bail!(Gone);
        }
        let to = res
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .filter(|_| res.status().is_redirection())
            .filter(|l| direct_host(l))
            .map(str::to_owned);
        self.storage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_owned(), (to.clone(), now));
        Ok(to)
    }

    /// The track `id` (from `lib/audius/<id>.mp3`): a redirect to its storage, the
    /// browser fetches it from there ([`DIRECT`]); else streamed on (`Self::stream`).
    pub async fn send(self: Arc<Self>, id: String, range: Option<String>, head: bool) -> Response {
        if !valid_id(&id) {
            return crate::routes::error_page(StatusCode::NOT_FOUND);
        }
        let me = self.clone();
        let asked = id.clone();
        match tokio::task::spawn_blocking(move || me.direct(&asked)).await {
            Ok(Ok(Some(to))) => {
                if let Ok(v) = HeaderValue::from_str(&to) {
                    let mut r = StatusCode::FOUND.into_response();
                    let h = r.headers_mut();
                    h.insert(header::LOCATION, v);
                    // signed for minutes, whose it is depends on the cookie
                    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    return r;
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) if e.downcast_ref::<Gone>().is_some() => {
                return crate::routes::error_page(StatusCode::NOT_FOUND);
            }
            // the node did not answer: the stream tries again (another node may)
            Ok(Err(e)) => qlog::error!("Audius: трек {id}: {e:#}"),
            Err(_) => {}
        }
        self.stream(id, range, head).await
    }

    /// The track `id` (from `lib/audius/<id>.mp3`) streamed from Audius: the visitor's
    /// `range` passed on, its status, length and range passed back; `head`: no bytes.
    pub async fn stream(
        self: Arc<Self>,
        id: String,
        range: Option<String>,
        head: bool,
    ) -> Response {
        if !valid_id(&id) {
            return crate::routes::error_page(StatusCode::NOT_FOUND);
        }
        let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(4);
        let (start_tx, start_rx) = tokio::sync::oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let res = (|| -> Result<ureq::http::Response<ureq::Body>> {
                let address = self.address(&id)?;
                let mut req = self.agent.get(&address);
                if let Some(r) = &range {
                    req = req.header("Range", r);
                }
                req.call().context("поток")
            })();
            let res = match res {
                Ok(r) => r,
                Err(e) => {
                    let _ = start_tx.send(Err(e));
                    return;
                }
            };
            let status = res.status().as_u16();
            let keep = |name: &str| {
                res.headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned)
            };
            let head_of = Head {
                status,
                length: keep("content-length"),
                range: keep("content-range"),
            };
            let ok = matches!(status, 200 | 206);
            if start_tx.send(Ok(head_of)).is_err() || head || !ok {
                return;
            }
            let mut body = res.into_body();
            let mut reader = body.as_reader();
            let mut buf = vec![0; PIECE];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let piece = bytes::Bytes::copy_from_slice(&buf[..n]);
                        // the visitor went away: stop reading
                        if tx.blocking_send(Ok(piece)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.blocking_send(Err(e));
                        break;
                    }
                }
            }
        });
        let head_of = match start_rx.await {
            Ok(Ok(h)) => h,
            Ok(Err(e)) => {
                let gone = e.downcast_ref::<Gone>().is_some();
                qlog::warn!(
                    "Audius: трек {}: {e:#}",
                    if gone {
                        "нет"
                    } else {
                        "не получен"
                    }
                );
                return crate::routes::error_page(if gone {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::BAD_GATEWAY
                });
            }
            Err(_) => return crate::routes::error_page(StatusCode::BAD_GATEWAY),
        };
        let status = match head_of.status {
            200 => StatusCode::OK,
            206 => StatusCode::PARTIAL_CONTENT,
            416 => StatusCode::RANGE_NOT_SATISFIABLE,
            404 | 410 => return crate::routes::error_page(StatusCode::NOT_FOUND),
            s => {
                qlog::error!("Audius: поток: ответ {s}");
                return crate::routes::error_page(StatusCode::BAD_GATEWAY);
            }
        };
        let body = if head || status == StatusCode::RANGE_NOT_SATISFIABLE {
            Body::empty()
        } else {
            Body::from_stream(Pieces(rx))
        };
        let mut r = (status, body).into_response();
        let h = r.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
        h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        // music: never into the browser's cache (and whose it is depends on the cookie)
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        for (name, v) in [
            (header::CONTENT_LENGTH, head_of.length),
            (header::CONTENT_RANGE, head_of.range),
        ] {
            if let Some(v) = v.and_then(|v| HeaderValue::from_str(&v).ok()) {
                h.insert(name, v);
            }
        }
        r
    }
}

/// A track Audius does not have (any more).
#[derive(Debug)]
struct Gone;

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("трека нет")
    }
}

impl std::error::Error for Gone {}

/// What Audius answered, before its bytes.
struct Head {
    status: u16,
    length: Option<String>,
    range: Option<String>,
}

/// The pieces read from Audius (or radiod, `live`), as a body's stream.
pub(crate) struct Pieces(pub(crate) tokio::sync::mpsc::Receiver<std::io::Result<bytes::Bytes>>);

impl futures_core::Stream for Pieces {
    type Item = std::io::Result<bytes::Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

/// An address in a storage of [`DIRECT`]: `https://`, its host (no user, no port)
/// ending so.
fn direct_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.contains(['@', ':', '\\'])
        && DIRECT
            .iter()
            .any(|d| host.len() > d.len() && host.ends_with(d))
}

/// Each job's result, [`AT_ONCE`] at a time, in the jobs' order.
fn run<T: Send>(jobs: &[Job], f: impl Fn(&Job) -> Result<T> + Sync) -> Vec<Result<T>> {
    let mut out = Vec::with_capacity(jobs.len());
    for chunk in jobs.chunks(AT_ONCE) {
        std::thread::scope(|s| {
            let handles: Vec<_> = chunk.iter().map(|j| s.spawn(|| f(j))).collect();
            for h in handles {
                out.push(
                    h.join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("сбой потока"))),
                );
            }
        });
    }
    out
}

/// An Audius id as a slug's part (`[a-z0-9-]`, still one per id): a capital letter is
/// `-` and the letter.
fn id_slug(id: &str) -> String {
    let mut out = String::with_capacity(id.len() * 2);
    for c in id.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A track's picture's addresses (https), of the size the site gives: its node's, then
/// the same path on each of its mirrors.
fn artwork_of(t: &Track) -> Option<Vec<String>> {
    let art = t.artwork.as_ref()?;
    let first = art
        .get(ARTWORK_SIZE)?
        .as_str()
        .filter(|u| u.starts_with("https://"))?;
    // the path after the host: `/content/<cid>/480x480.jpg`
    let path = &first["https://".len()..];
    let path = &path[path.find('/')?..];
    let mut out = vec![first.to_owned()];
    for m in art
        .get("mirrors")
        .and_then(|m| m.as_array())
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str())
    {
        let host = m.strip_prefix("https://").unwrap_or_default();
        if !host.is_empty() && !host.contains(['/', '@', '?', '#', '\\']) {
            out.push(format!("https://{host}{path}"));
        }
    }
    Some(out)
}

/// A chart as a folder: its tracks in their order, the artist the Audius user's name.
fn folder(slug: &str, title: &str, tracks: &[Track], base_url: &str) -> Folder {
    let episodes: Vec<Episode> = tracks
        .iter()
        .map(|t| {
            let path = format!("{}/{LIBRARY}/{}.mp3", podscan::catalog::ADDED, t.id);
            Episode {
                title: t.title.trim().to_owned(),
                artist: t.user.as_ref().map(|u| u.name.trim().to_owned()),
                album: t.genre.clone().filter(|g| !g.is_empty()),
                podcast: None,
                duration_secs: t.duration.filter(|d| *d > 0),
                date: t
                    .release_date
                    .as_deref()
                    .and_then(|d| d.get(..10))
                    .filter(|d| d.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
                    .map(str::to_owned),
                audio: None,
                module: None,
                lossless: None,
                stream: None,
                // not known before the stream: the player learns it from the bytes
                size: 0,
                url: format!("{base_url}/{path}"),
                path,
                tagged: true,
                // its picture, from this site (`cover`)
                cover: artwork_of(t)
                    .map(|_| format!("{}/{LIBRARY}/{}.jpg", podscan::catalog::ADDED, t.id)),
                added: None,
                id: None,
                print: None,
            }
        })
        .collect();
    Folder {
        slug: slug.to_owned(),
        title: title.to_owned(),
        dir: title.to_owned(),
        playlist: format!("playlists/dir/{slug}.m3u8"),
        total_duration_secs: episodes.iter().filter_map(|e| e.duration_secs).sum(),
        episodes,
        group: None,
        id: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_ids() {
        assert!(valid_app_name("quasar-radio"));
        assert!(!valid_app_name("a b"));
        assert!(!valid_app_name("x&y=1"));
        assert!(valid_id("ZRRBr6"));
        assert!(!valid_id("../x"));
        assert!(!valid_id(""));
        assert_eq!(id_slug("oEEWwjJ"), "o-e-e-wwj-j");
        assert_ne!(id_slug("aB"), id_slug("ab"));
        assert!(direct_host(
            "https://validator.x1.r2.cloudflarestorage.com/a/b.mp3?X-Amz-Signature=1"
        ));
        assert!(!direct_host("https://r2.cloudflarestorage.com.evil.org/x"));
        assert!(!direct_host("https://evil.org/.r2.cloudflarestorage.com"));
        assert!(!direct_host("https://a@b.r2.cloudflarestorage.com/x"));
        assert!(!direct_host("http://b.r2.cloudflarestorage.com/x"));
        assert!(!direct_host("https://.r2.cloudflarestorage.com/x"));
    }

    #[test]
    fn a_chart_as_a_folder() {
        let t: Tracks = serde_json::from_str(
            r#"{"data":[{"id":"ZRRBr6","title":" A ","duration":114,"genre":"Dubstep",
            "release_date":"2026-12-04T18:17:22Z","user":{"name":"B"}}]}"#,
        )
        .unwrap();
        let f = folder("audius-x", "X", &t.data, "https://example.org");
        let e = &f.episodes[0];
        assert_eq!(e.path, "lib/audius/ZRRBr6.mp3");
        assert_eq!(e.url, "https://example.org/lib/audius/ZRRBr6.mp3");
        assert_eq!((e.title.as_str(), e.artist.as_deref()), ("A", Some("B")));
        assert_eq!(e.date.as_deref(), Some("2026-12-04"));
        assert_eq!(f.total_duration_secs, 114);
        assert_eq!(podscan::catalog::library_of(&e.path), LIBRARY);
        assert_eq!(e.cover, None);
        let t: Track = serde_json::from_str(
            r#"{"id":"Ab1","title":"X","artwork":{"1000x1000":"https://n1.example.org/content/c1/1000x1000.jpg",
            "mirrors":["https://m1.example.org","https://evil@x.org","http://m2.example.org"]}}"#,
        )
        .unwrap();
        assert_eq!(
            artwork_of(&t).unwrap(),
            [
                "https://n1.example.org/content/c1/1000x1000.jpg",
                "https://m1.example.org/content/c1/1000x1000.jpg"
            ]
        );
        let f = folder("audius-x", "X", &[t], "");
        assert_eq!(f.episodes[0].cover.as_deref(), Some("lib/audius/Ab1.jpg"));
    }
}
