//! Closed sections' pages and playlists: written apart (the build folder's `private/`), with
//! no route of their own. Caddy asks here for any page or playlist it does not have; a
//! visitor who may see the section gets `X-Accel-Redirect` to the file and Caddy sends it
//! (ETag, gzip copies); anyone else the same 404 as for a page that is not there, so a
//! closed section is not shown to exist.

use crate::routes::{App, error_page};
use crate::sections::can_see;
use axum::extract::State as Shared;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use podscan::catalog::{Access, PRIVATE, SectionDef};
use std::sync::Arc;

/// What Caddy sends when the application says so (an internal path under `private/`).
pub const ACCEL: &str = "x-accel-redirect";

/// The signed-in visitor: their id and whether they are an administrator (`None`: not
/// signed in, or blocked — a blocked user's sessions do not count).
pub fn viewer(app: &App, headers: &HeaderMap) -> Option<(i64, bool)> {
    let auth = app.auth.as_ref()?;
    let (s, _) = auth.session(headers)?;
    Some((s.user.id, auth.is_admin(&s.user.email)))
}

/// Anything else asked of the application: a closed section's page or playlist, or 404.
pub async fn handout(
    Shared(app): Shared<Arc<App>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return error_page(StatusCode::NOT_FOUND);
    }
    match closed_file(&app, uri.path(), &headers) {
        Some(to) => {
            let mut r = StatusCode::OK.into_response();
            let h = r.headers_mut();
            match HeaderValue::from_str(&to) {
                Ok(v) => h.insert(ACCEL, v),
                Err(_) => return error_page(StatusCode::NOT_FOUND),
            };
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        None => error_page(StatusCode::NOT_FOUND),
    }
}

/// The internal path (`/www/…`, `/playlists/…` under `private/`) of `path` if it is a
/// closed section's file the visitor may see and it is there.
fn closed_file(app: &App, path: &str, headers: &HeaderMap) -> Option<String> {
    let (kind, rel) = file_of(path)?;
    let auth = app.auth.as_ref()?;
    let defs = auth.db.sections().ok()?;
    let d = section_of(&defs, kind, &rel)?;
    if d.access == Access::All || !can_see(d, viewer(app, headers)) {
        return None;
    }
    let file = app.build.join(PRIVATE).join(kind).join(&rel);
    // a file of its own (not a link, not a folder)
    let meta = std::fs::symlink_metadata(&file).ok()?;
    meta.is_file().then(|| format!("/{kind}/{rel}"))
}

/// The part of the build folder (`www`, `playlists`) and the file in it a request path
/// names: a page's folder means its `index.html`. Only plain paths: segments of letters,
/// digits and `._-`, none starting with a dot; anything encoded, `..`, `//`: none.
fn file_of(path: &str) -> Option<(&'static str, String)> {
    let path = path.strip_prefix('/')?;
    let (kind, rest) = match path.strip_prefix("playlists/") {
        Some(rest) => ("playlists", rest.to_owned()),
        None if path.is_empty() || path.ends_with('/') => ("www", format!("{path}index.html")),
        None => ("www", path.to_owned()),
    };
    let plain = rest.split('/').all(|s| {
        !s.is_empty()
            && !s.starts_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    });
    plain.then_some((kind, rest))
}

/// The closed section a file is in: its path in front (after the language's directory, for
/// a page), the longest; never the root (it is everyone's).
fn section_of<'a>(defs: &'a [SectionDef], kind: &str, rel: &str) -> Option<&'a SectionDef> {
    let rest = if kind == "www" {
        sitegen::html::LANGS
            .iter()
            .skip(1)
            .find_map(|l| {
                let dir = format!("{}/", l.prefix.trim_start_matches('/'));
                rel.strip_prefix(dir.as_str())
            })
            .unwrap_or(rel)
    } else {
        rel
    };
    defs.iter()
        .filter(|d| !d.path.is_empty() && rest.starts_with(d.path.as_str()))
        .max_by_key(|d| d.path.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_only() {
        assert_eq!(
            file_of("/hi/dir/x/"),
            Some(("www", "hi/dir/x/index.html".into()))
        );
        assert_eq!(
            file_of("/ru/hi/index.html.gz"),
            Some(("www", "ru/hi/index.html.gz".into()))
        );
        assert_eq!(
            file_of("/playlists/hi/all.m3u8"),
            Some(("playlists", "hi/all.m3u8".into()))
        );
        for bad in [
            "/hi/../x/",
            "/hi//x/",
            "/hi/%2e%2e/",
            "/hi/.git/",
            "/playlists/",
            "/playlists/hi/../../www/x",
            "hi/",
            "/hi/x y/",
            "/hi/x\\y/",
        ] {
            assert_eq!(file_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_closed_section_of_a_file() {
        let mut defs = podscan::catalog::presets();
        defs[1].access = Access::Users;
        let id = |kind, rel| section_of(&defs, kind, rel).map(|d| d.id.as_str());
        assert_eq!(id("www", "trackers/dir/x/index.html"), Some("trackers"));
        assert_eq!(id("www", "ua/trackers/index.html"), Some("trackers"));
        assert_eq!(id("playlists", "trackers/all.m3u8"), Some("trackers"));
        assert_eq!(id("www", "dir/x/index.html"), None, "the root's");
        assert_eq!(id("www", "trackersx/index.html"), None);
    }
}
