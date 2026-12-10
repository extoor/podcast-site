//! The site's fonts, served by the site itself (no CDN): Press Start 2P (the headings),
//! JetBrains Mono (the text), Noto Sans Symbols 2 (the box-drawing, Braille and other
//! symbols the fonts above lack; JetBrains Mono's own box drawing and blocks as the family
//! "JetBrains Mono Box", for systems without a monospace font that has them), as Google
//! Fonts gives them; and the banner's characters of DejaVu Sans Mono, its full block made
//! a little smaller than the cell, so the letters are laid of bricks in every browser
//! (`dejavu-sans-mono-banner.ttf`, under the Bitstream Vera license,
//! `sitegen/fonts/LICENSE-dejavu.txt`): split by Unicode ranges, so
//! a browser downloads only the parts a page needs. All three are under the SIL Open
//! Font License 1.1 (`sitegen/fonts/OFL-*.txt`).
//!
//! The files get names made from their contents (`fonts/<name>.<hash>.woff2`, see
//! `engine::content_name`), the stylesheet too (`fonts/fonts.<hash>.css`): nginx sends
//! them as `immutable`.

use std::sync::OnceLock;

use crate::engine::content_name;

/// The stylesheet: `url(<name>)` is one of `FILES`.
const CSS: &str = include_str!("../fonts/fonts.css");

/// The font files by name, with their extension.
const FILES: &[(&str, &str, &[u8])] = &[
    (
        "dejavu-sans-mono-banner",
        "ttf",
        include_bytes!("../fonts/dejavu-sans-mono-banner.ttf"),
    ),
    (
        "jetbrains-mono-box",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-box.woff2"),
    ),
    (
        "jetbrains-mono-cyrillic",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-cyrillic.woff2"),
    ),
    (
        "jetbrains-mono-cyrillic-ext",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-cyrillic-ext.woff2"),
    ),
    (
        "jetbrains-mono-greek",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-greek.woff2"),
    ),
    (
        "jetbrains-mono-latin",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-latin.woff2"),
    ),
    (
        "jetbrains-mono-latin-ext",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-latin-ext.woff2"),
    ),
    (
        "jetbrains-mono-vietnamese",
        "woff2",
        include_bytes!("../fonts/jetbrains-mono-vietnamese.woff2"),
    ),
    (
        "noto-sans-symbols-2-braille",
        "woff2",
        include_bytes!("../fonts/noto-sans-symbols-2-braille.woff2"),
    ),
    (
        "noto-sans-symbols-2-latin",
        "woff2",
        include_bytes!("../fonts/noto-sans-symbols-2-latin.woff2"),
    ),
    (
        "noto-sans-symbols-2-latin-ext",
        "woff2",
        include_bytes!("../fonts/noto-sans-symbols-2-latin-ext.woff2"),
    ),
    (
        "noto-sans-symbols-2-math",
        "woff2",
        include_bytes!("../fonts/noto-sans-symbols-2-math.woff2"),
    ),
    (
        "noto-sans-symbols-2-mayan-numerals",
        "woff2",
        include_bytes!("../fonts/noto-sans-symbols-2-mayan-numerals.woff2"),
    ),
    (
        "noto-sans-symbols-2-symbols",
        "woff2",
        include_bytes!("../fonts/noto-sans-symbols-2-symbols.woff2"),
    ),
    (
        "press-start-2p-cyrillic",
        "woff2",
        include_bytes!("../fonts/press-start-2p-cyrillic.woff2"),
    ),
    (
        "press-start-2p-cyrillic-ext",
        "woff2",
        include_bytes!("../fonts/press-start-2p-cyrillic-ext.woff2"),
    ),
    (
        "press-start-2p-greek",
        "woff2",
        include_bytes!("../fonts/press-start-2p-greek.woff2"),
    ),
    (
        "press-start-2p-latin",
        "woff2",
        include_bytes!("../fonts/press-start-2p-latin.woff2"),
    ),
    (
        "press-start-2p-latin-ext",
        "woff2",
        include_bytes!("../fonts/press-start-2p-latin-ext.woff2"),
    ),
];

struct Fonts {
    css_url: String,
    files: Vec<(String, Vec<u8>)>,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut css = CSS.to_owned();
        let mut files = Vec::with_capacity(FILES.len() + 1);
        for (name, ext, bytes) in FILES {
            let path = content_name("fonts", name, ext, bytes);
            css = css.replace(&format!("url({name})"), &format!("url(/{path})"));
            files.push((path, bytes.to_vec()));
        }
        let path = content_name("fonts", "fonts", "css", css.as_bytes());
        files.push((path.clone(), css.into_bytes()));
        Fonts {
            css_url: format!("/{path}"),
            files,
        }
    })
}

/// The stylesheet's URL, for the pages.
pub fn stylesheet_url() -> &'static str {
    &fonts().css_url
}

/// The font files and the stylesheet: path relative to the www root, contents.
pub fn files() -> Vec<(String, Vec<u8>)> {
    fonts().files.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_font_of_the_stylesheet_is_a_file() {
        let files = files();
        let (_, css) = files.last().unwrap();
        let css = std::str::from_utf8(css).unwrap();
        assert_eq!(css.matches("@font-face").count(), 26);
        // every url() points at a file of the site, none at another host
        for url in css.split("url(").skip(1) {
            let path = &url[..url.find(')').unwrap()];
            assert!(
                path.starts_with("/fonts/") && (path.ends_with(".woff2") || path.ends_with(".ttf")),
                "{path}"
            );
            assert!(files.iter().any(|(p, _)| format!("/{p}") == path), "{path}");
        }
        assert!(!css.contains("https://"));
        assert!(
            stylesheet_url().starts_with("/fonts/fonts.") && stylesheet_url().ends_with(".css")
        );
        for (path, bytes) in &files[..files.len() - 1] {
            let magic: &[u8] = if path.ends_with(".ttf") {
                &[0, 1, 0, 0]
            } else {
                b"wOF2"
            };
            assert_eq!(&bytes[..4], magic, "{path}");
        }
    }
}
