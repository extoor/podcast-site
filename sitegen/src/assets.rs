//! The pages' own scripts and styles as files of the site: the player (`web/textplayer`),
//! keyboard navigation (`web/keynav`), the local folder (`web/localfiles`) and the site's
//! stylesheet. Their names carry a hash of the contents (`player/<name>.<hash>.<ext>`), so
//! the browser keeps them for a year and a page is a few kilobytes of its own.

use crate::engine::content_name;
use std::sync::OnceLock;

pub(crate) const TEXTPLAYER_JS: &str = include_str!("../../web/textplayer/textplayer.js");
const KEYNAV_JS: &str = include_str!("../../web/keynav/keynav.js");
const LOCALFILES_JS: &str = include_str!("../../web/localfiles/localfiles.js");

/// One of the files: its URL and contents.
pub struct Asset {
    pub url: String,
    bytes: &'static [u8],
}

pub struct Assets {
    pub textplayer: Asset,
    pub keynav: Asset,
    pub localfiles: Asset,
    pub css: Asset,
}

fn asset(stem: &str, ext: &str, text: &'static str) -> Asset {
    Asset {
        url: format!("/{}", content_name("player", stem, ext, text.as_bytes())),
        bytes: text.as_bytes(),
    }
}

/// The files, named once.
pub fn assets() -> &'static Assets {
    static ASSETS: OnceLock<Assets> = OnceLock::new();
    ASSETS.get_or_init(|| Assets {
        textplayer: asset("textplayer", "js", TEXTPLAYER_JS),
        keynav: asset("keynav", "js", KEYNAV_JS),
        localfiles: asset("localfiles", "js", LOCALFILES_JS),
        css: asset("site", "css", crate::html::CSS),
    })
}

/// The files: path relative to the www root, contents.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let a = assets();
    [&a.textplayer, &a.keynav, &a.localfiles, &a.css]
        .iter()
        .map(|f| (f.url[1..].to_owned(), f.bytes.to_vec()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_by_their_contents() {
        let a = assets();
        assert!(a.textplayer.url.starts_with("/player/textplayer."));
        assert!(a.css.url.ends_with(".css"));
        let files = files();
        assert_eq!(files.len(), 4);
        assert!(
            files
                .iter()
                .all(|(p, b)| p.starts_with("player/") && !b.is_empty())
        );
    }
}
