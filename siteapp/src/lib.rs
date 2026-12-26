//! The site as an application: it scans the libraries, writes the site (Gopher menus, pages,
//! playlists, the site's own files) into the build folder, rescans in the background and
//! swaps the new files in whole; sections come from its database and the admin pages. nginx
//! serves the files and hands only the application's own pages here (sign-in, the admin
//! pages, the profile).

#![forbid(unsafe_code)]

pub mod api;
pub mod audius;
pub mod auth;
pub mod catalog;
pub mod covers;
pub mod db;
pub mod device;
pub mod dpop;
pub mod favourites;
pub mod files;
pub mod known;
pub mod links;
pub mod live;
pub mod passkey;
pub mod player;
pub mod private;
pub mod profile;
pub mod recent;
pub mod routes;
pub mod sections;
pub mod signin;
pub mod storage;
pub mod ui;
pub mod usage;
pub mod webauthn;

use std::sync::RwLock;

/// What the last build wrote.
#[derive(Clone, Default)]
pub struct Published {
    /// Pages written.
    pub pages: usize,
    /// The site's font stylesheet (`fonts/fonts.<hash>.css`), for the application's own
    /// pages.
    pub fonts_css: Option<String>,
    /// The player's script (`player/textplayer.<hash>.js`): its message window shows the
    /// application's pages' errors.
    pub player_js: Option<String>,
    /// The sections that have pages (ids, the switcher's order).
    pub sections: Vec<String>,
    /// The libraries' files (`lib/<id>/…`, `media/…`, `modules/…`, `ay/…`, as the catalog
    /// has them): the sections each one is in (who may have it; ids shared) and its size.
    #[allow(clippy::type_complexity)]
    pub files: std::sync::Arc<std::collections::HashMap<String, (Vec<std::sync::Arc<str>>, u64)>>,
    /// What drew the pages: a search's page is drawn with it when asked for.
    pub renderer: Option<std::sync::Arc<sitegen::html::Renderer>>,
    /// The API's answers of this build (`api`).
    pub api: Option<std::sync::Arc<api::Snapshot>>,
}

/// What the server shares: the last build (none before the first one).
#[derive(Default)]
pub struct State {
    published: RwLock<Option<Published>>,
}

impl State {
    pub fn set(&self, p: Published) {
        // a poisoned lock only means a panic elsewhere while holding it: the value is
        // whole either way
        *self.published.write().unwrap_or_else(|e| e.into_inner()) = Some(p);
    }

    pub fn get(&self) -> Option<Published> {
        self.published
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
