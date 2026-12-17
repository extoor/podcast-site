//! The site's documentation (`/docs/`): the Markdown of `docs/user/` — GitHub shows the
//! same files as they are — drawn as pages in the site's look. Built into the program, so a
//! build needs nothing but itself; no page of the site links here (the address is given).
//!
//! A source in the repository's style: the language switcher on its first line (the page
//! has its own: dropped), one `#` title (the page's), links to its neighbours (`player.md`,
//! `player.ru.md#…` — the page of that name, in the visitor's language), to other files of
//! the repository (to GitHub) or anywhere by `https://`. No raw HTML (shown as text), no
//! pictures (the build fails: the site draws only with characters).

use anyhow::{Context, Result, bail};
use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A page of the documentation: its path under `/docs/` (`""` for the contents,
/// `player/`) and its source in each of the site's languages (the order of
/// `html::LANGS`: English, Ukrainian, Russian).
pub struct Doc {
    pub path: &'static str,
    pub source: [&'static str; 3],
}

macro_rules! doc {
    ($path:literal, $file:literal) => {
        Doc {
            path: $path,
            source: [
                include_str!(concat!("../../docs/user/", $file, ".md")),
                include_str!(concat!("../../docs/user/", $file, ".uk.md")),
                include_str!(concat!("../../docs/user/", $file, ".ru.md")),
            ],
        }
    };
}

/// The pages, the contents first.
pub const DOCS: [Doc; 4] = [
    doc!("", "README"),
    doc!("quasar-sink/", "quasar-sink"),
    doc!("player/", "player"),
    doc!("site/", "site"),
];

/// The triangles the site draws even (`tri`).
const TRIANGLES: [char; 6] = ['◄', '►', '◀', '▶', '▲', '▼'];

/// Where the repository's other files are seen (a link out of `docs/user/`).
const REPO: &str = "https://github.com/extoor/podcast-site/blob/main/";

/// A page drawn: its title (the `#` heading's text) and its body's HTML, the headings one
/// level down (the title an `<h2>`, as the site's other pages), each with the anchor GitHub
/// gives it (links with `#…` work in both places).
pub struct Drawn {
    pub title: String,
    pub html: String,
}

/// Draws a source; `tri` turns the triangles of escaped text into the site's even ones.
pub fn draw(source: &str, tri: impl Fn(&str) -> String) -> Result<Drawn> {
    let source = without_switcher(source);
    let mut events: Vec<Event> = Parser::new_ext(source, Options::ENABLE_TABLES).collect();
    let mut title = None;
    let mut taken: Vec<String> = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
            Event::Start(Tag::Heading { level, .. }) => {
                let level = *level;
                let text = heading_text(&events[i + 1..]);
                if level == HeadingLevel::H1 {
                    if title.is_some() {
                        bail!("в странице документации больше одного заголовка «#»");
                    }
                    title = Some(text.clone());
                }
                let id = anchor(&text, &mut taken);
                events[i] = Event::Start(Tag::Heading {
                    level: down(level),
                    id: Some(CowStr::from(id)),
                    classes: Vec::new(),
                    attrs: Vec::new(),
                });
            }
            Event::End(TagEnd::Heading(level)) => {
                events[i] = Event::End(TagEnd::Heading(down(*level)));
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let to = link(dest_url)?;
                events[i] = Event::Start(Tag::Link {
                    link_type: *link_type,
                    dest_url: CowStr::from(to),
                    title: title.clone(),
                    id: id.clone(),
                });
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                bail!("картинка {dest_url} в документации: сайт рисует только символами");
            }
            // raw HTML is shown as the text it is
            Event::Html(h) | Event::InlineHtml(h) => {
                events[i] = Event::Html(CowStr::from(tri(&esc(h))));
            }
            Event::Text(t) if t.contains(TRIANGLES) => {
                events[i] = Event::Html(CowStr::from(tri(&esc(t))));
            }
            Event::Code(t) if t.contains(TRIANGLES) => {
                events[i] = Event::Html(CowStr::from(format!("<code>{}</code>", tri(&esc(t)))));
            }
            _ => {}
        }
        i += 1;
    }
    let title = title.context("у страницы документации нет заголовка «#»")?;
    let mut html = String::with_capacity(source.len() * 3 / 2);
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    Ok(Drawn { title, html })
}

/// The source without its first line if that is the language switcher
/// (`**English** | [Українська](…) | [Русский](…)`) and the blank line after it.
fn without_switcher(source: &str) -> &str {
    let (first, rest) = source.split_once('\n').unwrap_or((source, ""));
    if first.contains("[English](") || first.starts_with("**English**") {
        rest.trim_start_matches(['\n', '\r'])
    } else {
        source
    }
}

/// A heading's plain text: its text and code up to its end.
fn heading_text(events: &[Event]) -> String {
    let mut text = String::new();
    for e in events {
        match e {
            Event::End(TagEnd::Heading(_)) => break,
            Event::Text(t) | Event::Code(t) => text.push_str(t),
            _ => {}
        }
    }
    text
}

/// One level down: `#` an `<h2>` (the site's heading), `##` an `<h3>` … `<h6>`.
fn down(level: HeadingLevel) -> HeadingLevel {
    match level {
        HeadingLevel::H1 => HeadingLevel::H2,
        HeadingLevel::H2 => HeadingLevel::H3,
        HeadingLevel::H3 => HeadingLevel::H4,
        HeadingLevel::H4 => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}

/// The anchor GitHub gives a heading: lower case, letters, digits, `-` and `_` kept, a
/// space a `-`, the rest dropped; a repeated one gets `-1`, `-2` …
fn anchor(text: &str, taken: &mut Vec<String>) -> String {
    let base: String = text
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect();
    let mut id = base.clone();
    let mut n = 0;
    while taken.contains(&id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    taken.push(id.clone());
    id
}

/// Where a link of a source goes on the site: a page of the documentation (`x.md`,
/// `x.uk.md` → `/docs/x/`; `README` → `/docs/`), another file of the repository → GitHub,
/// an anchor, `https://` and `mailto:` as they are; anything else fails the build.
fn link(to: &str) -> Result<String> {
    if to.starts_with("https://") || to.starts_with("mailto:") || to.starts_with('#') {
        return Ok(to.to_owned());
    }
    let (file, anchor) = match to.split_once('#') {
        Some((f, a)) => (f, format!("#{a}")),
        None => (to, String::new()),
    };
    if file.contains(':') || file.starts_with('/') {
        bail!(
            "ссылка {to} в документации: только https://, соседние страницы или файлы репозитория"
        );
    }
    if !file.contains('/')
        && let Some(name) = file.strip_suffix(".md")
    {
        let name = name
            .strip_suffix(".uk")
            .or_else(|| name.strip_suffix(".ru"))
            .unwrap_or(name);
        let page = DOCS
            .iter()
            .find(|d| {
                let p = d.path.trim_end_matches('/');
                if p.is_empty() {
                    name == "README"
                } else {
                    name == p
                }
            })
            .with_context(|| format!("ссылка {to} в документации: такой страницы нет"))?;
        return Ok(format!("/docs/{}{anchor}", page.path));
    }
    // a file of the repository: from docs/user/
    let mut at = vec!["docs", "user"];
    for part in file.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if at.pop().is_none() {
                    bail!("ссылка {to} в документации ведёт за репозиторий");
                }
            }
            p => at.push(p),
        }
    }
    Ok(format!("{REPO}{}{anchor}", at.join("/")))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_draws_in_every_language() {
        for d in &DOCS {
            for s in d.source {
                let page = draw(s, str::to_owned).unwrap();
                assert!(!page.title.is_empty());
                assert!(page.html.starts_with("<h2 id="), "{}", d.path);
            }
        }
    }

    #[test]
    fn links_go_where_the_reader_is() {
        assert_eq!(link("player.md").unwrap(), "/docs/player/");
        assert_eq!(link("player.ru.md#keys").unwrap(), "/docs/player/#keys");
        assert_eq!(link("README.uk.md").unwrap(), "/docs/");
        assert_eq!(link("#here").unwrap(), "#here");
        assert_eq!(
            link("../../web/textplayer/README.md").unwrap(),
            "https://github.com/extoor/podcast-site/blob/main/web/textplayer/README.md"
        );
        assert!(link("nothing.md").is_err());
        assert!(link("javascript:alert(1)").is_err());
        assert!(link("http://example.org/").is_err());
        assert!(link("/etc/passwd").is_err());
        assert!(link("../../../x").is_err());
    }

    #[test]
    fn as_github_anchors() {
        let mut t = Vec::new();
        assert_eq!(anchor("Keys: the player's", &mut t), "keys-the-players");
        assert_eq!(anchor("Клавіші плеєра", &mut t), "клавіші-плеєра");
        assert_eq!(anchor("Keys: the player's", &mut t), "keys-the-players-1");
    }

    #[test]
    fn no_raw_html_no_pictures() {
        let p = draw("# T\n\n<script>x</script>\n\nA <b>b</b> ◄\n", str::to_owned).unwrap();
        assert!(
            !p.html.contains("<script>") && !p.html.contains("<b>"),
            "{}",
            p.html
        );
        assert!(draw("# T\n\n![a](a.png)\n", str::to_owned).is_err());
        assert!(draw("no title\n", str::to_owned).is_err());
    }

    #[test]
    fn the_switcher_line_goes() {
        let p = draw(
            "**English** | [Українська](README.uk.md) | [Русский](README.ru.md)\n\n# Title\n",
            str::to_owned,
        )
        .unwrap();
        assert_eq!(p.title, "Title");
        assert!(!p.html.contains("Українська"));
    }
}
