//! The covers of the app's shelves and player: `GET /api/v1/covers/<id>`, the picture of an
//! album or a track (`podscan::picture`: the album's file next to it, else the one in its
//! tags), read from the library when asked for and kept by the app. The API names one for
//! every track that may have it: whether it has is known only once read (404).
//!
//! `GET /auth/cover/<id>` is the same for the site's own pages, by the visitor's session.
//!
//! To whoever may have the track. Not a file of the library: no limits, no log.

use crate::api::{error, snapshot};
use crate::device::Viewer;
use crate::private::{library_root, may_have};
use crate::routes::App;
use axum::extract::{Path, State as Shared};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use podscan::catalog::{Episode, Folder};
use podscan::picture::{self, Picture};
use std::sync::Arc;
use store::Store;
use store::stats::Purpose;
use tokio::sync::Semaphore;

/// Pictures read at once: each is in memory whole, `picture::MAX` at most.
const AT_ONCE: usize = 3;

/// The libraries, by the path they have on the site, and who reads their pictures now.
pub struct Covers {
    roots: Vec<(String, Store)>,
    reading: Semaphore,
}

impl Covers {
    /// `scan`: what the site is built from; `None`: no libraries here, no covers.
    pub fn of(scan: Option<&podscan::build::Options>) -> Self {
        let roots = scan.map_or_else(Vec::new, |o| {
            [
                ("media", Some(&o.media)),
                ("modules", o.modules.as_ref()),
                ("ay", o.ay.as_ref()),
            ]
            .into_iter()
            .filter_map(|(id, dir)| Some((format!("{id}/"), dir?.clone())))
            .chain(
                o.libraries
                    .iter()
                    .map(|(id, dir)| (format!("lib/{id}/"), dir.clone())),
            )
            .collect()
        });
        Self::at(roots)
    }

    /// The libraries by their paths on the site (`media/`).
    pub fn at(roots: Vec<(String, Store)>) -> Self {
        Self {
            roots,
            reading: Semaphore::new(AT_ONCE),
        }
    }

    /// The library a file of the catalog is in, to be read for `purpose`, and its path there.
    pub fn place(&self, rel: &str, purpose: Purpose) -> Option<(Store, String)> {
        let (prefix, root) = self.roots.iter().find(|(p, _)| rel.starts_with(p))?;
        Some((root.for_(purpose), rel[prefix.len()..].to_owned()))
    }

    async fn read(&self, rel: &str) -> Option<Picture> {
        let (root, file) = self.place(rel, Purpose::Cover)?;
        let _turn = self.reading.acquire().await.ok()?;
        let got = tokio::task::spawn_blocking(move || picture::of(&root, &file)).await;
        match got {
            Ok(Ok(p)) => p,
            Ok(Err(e)) => {
                qlog::warn!("обложка: {rel}: {e:#}");
                None
            }
            Err(e) => {
                qlog::error!("обложка: {rel}: {e}");
                None
            }
        }
    }
}

/// The track whose picture stands for `e` of `folder`: in a library of albums the album's
/// first, one picture for all; else its own. `None`: tracks of its kind have none.
pub fn stands_for<'a>(folder: &'a Folder, e: &'a Episode) -> Option<&'a Episode> {
    // the radio's stations are streams, not files
    let has = |e: &&Episode| {
        !e.path.starts_with("lib/live/")
            && podscan::catalog::kind_of(&e.path).is_some_and(picture::kind_has)
    };
    let own = Some(e).filter(has)?;
    if e.path.starts_with("lib/") && e.cover.is_none() {
        folder.episodes.iter().find(has)
    } else {
        Some(own)
    }
}

/// `GET /api/v1/covers/<id>`: the picture, or 404 (none, not theirs, not there: the same).
pub async fn get(
    Shared(app): Shared<Arc<App>>,
    Path(id): Path<String>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let viewer = match crate::device::viewer(&app, &headers, &method, &uri).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    picture_of(app, id, viewer).await
}

/// `GET /auth/cover/<id>`: the same for a page of the site, by its visitor's session (what
/// another player plays on a quasar-sink is told by its number alone).
pub async fn page(
    Shared(app): Shared<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    match crate::private::viewer(&app, &headers).await {
        Ok(v) => picture_of(app, id, v).await,
        Err(s) => error(s, "unavailable"),
    }
}

async fn picture_of(app: Arc<App>, id: String, viewer: Option<Viewer>) -> Response {
    let none = || error(StatusCode::NOT_FOUND, "not_found");
    let rel = match snapshot(&app) {
        Ok(s) => s.cover(&id).map(str::to_owned),
        Err(r) => return r,
    };
    let Some(rel) = rel.filter(|r| library_root(r).is_some() && may_have(&app, r, viewer).is_ok())
    else {
        return none();
    };
    // Audius's: a picture of theirs, not of the file
    if let Some(id) = rel
        .strip_prefix("lib/audius/")
        .and_then(|f| f.strip_suffix(".mp3"))
    {
        let Some(au) = app.audius.clone() else {
            return none();
        };
        let r = au.cover(id.to_owned()).await;
        return if r.status().is_success() { r } else { none() };
    }
    let Some(p) = app.covers.read(&rel).await else {
        return none();
    };
    let mut r = p.bytes.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(p.mime));
    // whose it is depends on who asks; the same picture for a day
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    r
}
