//! HTML pages from the catalog: the index and a page per podcast (podcast) and
//! per folder, in the text-only retro style.
//!
//! A page holds only its own data and the calls of its scripts: the styles, the player
//! (`web/textplayer`), keyboard navigation (`web/keynav`) and the fonts are files of the
//! site with a hash in the name (`assets`, `fonts`); nothing comes from elsewhere.
//! Links are root-relative (`/media/…`, `/playlists/…`), so the pages work on any host.

use crate::banner;
use crate::engine::Engine;
use crate::gopher::Server;
use anyhow::{Context, Result};
use podscan::catalog::{
    AudioInfo, Catalog, Episode, Folder, LosslessInfo, ModuleInfo, Section, StreamInfo,
};
use podscan::text::encode_path;
use std::collections::HashMap;
use std::fmt::Write;

/// A section of the site as the pages show it (see `podscan::catalog::SectionDef`).
#[derive(Debug, Clone, Copy)]
pub struct Sec<'a> {
    /// `mp3` or `trackers`.
    pub id: &'a str,
    /// Where its pages live within a language: `""` or `trackers/`.
    pub path: &'a str,
}

/// A section as the switcher and the titles need it.
struct SecLook {
    id: String,
    path: String,
    label: String,
    /// Everyone's ([`Section::public`]): in every page's switcher; a closed or hidden one
    /// only in its own pages' (the account script adds it for those who may see it).
    open: bool,
    /// The banner's lines, as one line: the pages' titles.
    title: String,
}

/// The MP3 section, the site's root.
pub const MP3: Sec<'static> = Sec {
    id: "mp3",
    path: "",
};

pub(crate) const CSS: &str = r#"
:root {
  --bg: #000; --fg: #c8c8c8; --dim: #5a5a5a; --link: #6ef0ff; --hi: #fff35c;
  --rainbow: linear-gradient(90deg, #ff3b30, #ff9a3c, #fff35c, #8dff5c, #5cffc8, #5cd8ff, #3b6bff, #1a2cff);
  color-scheme: dark;
  /* the player's font: the system's monospace, else ours (Android has none of the first) */
  --tp-font: "DejaVu Sans Mono", Menlo, Consolas, "Liberation Mono", "JetBrains Mono", "JetBrains Mono Box", monospace;
  /* the player folded into the bar at the bottom: as wide as the column of text (main's
     52rem less its padding) and in its size */
  --tp-mini-width: min(50rem, calc(100vw - 2rem)); --tp-mini-font-size: 15px;
  /* a phone's browser enlarges no text of its own (the banner and lists are drawn in columns) */
  -webkit-text-size-adjust: 100%; text-size-adjust: 100%;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--fg);
  font: 15px/1.6 "JetBrains Mono", "DejaVu Sans Mono", Menlo, Consolas, "JetBrains Mono Box", monospace; }
main { max-width: 52rem; margin: 0 auto; padding: 2rem 1rem 4rem; }
/* its text a whole number of columns wide (50rem was 88.9 of them): the lists' dots end on a
   whole dot, right-aligned with the rule and the language switch (a phone: the dots are
   right-aligned instead, below) */
main { max-width: calc(round(down, 50rem, 1ch) + 2rem); }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }

/* banner: three text layers, fill on top of two outline copies */
.banners { display: grid; justify-items: center; gap: .6em; margin-bottom: 2.5rem;
  font-size: min(10px, calc((100vw - 2rem) / 80)); }
.banner { position: relative; width: calc(var(--w) * 1ch + 1ch); }
/* left-aligned whatever is around: the lines end at their last block (no trailing
   spaces), so centred lines would each shift by their own length */
.banner pre { margin: 0; font: inherit; line-height: normal; text-align: left;
  font-family: "DejaVu Sans Mono Banner", "DejaVu Sans Mono", Menlo, Consolas, "Liberation Mono", "JetBrains Mono Box", monospace;
  background: var(--rainbow); background-size: calc(126ch) 100%;
  -webkit-background-clip: text; background-clip: text; color: transparent; }
.banner .ol { position: absolute; left: 0; top: 0; }
.banner .ol1 { transform: translate(var(--o1x, -.15ch), var(--o1y, -.2lh)); opacity: .9; }
.banner .ol2 { transform: translate(var(--o2x, .25ch), var(--o2y, .15lh)); opacity: .55; }
/* fitted by the site's script to the screen's pixels (snap() in site.js): each brick a whole
   number of them, each line too, the banner on a pixel; so the seams between the bricks are
   all alike at any zoom (at 125% the bricks were 7.5 pixels: seams light and dark by turns) */
.banners.snap .banner pre { line-height: var(--blh); }
.banner .fill { position: relative; }
/* a computer: lines a little taller than the blocks, a seam between the rows of bricks
   too (a phone's lines, rounded up at its small size, leave one already) */
@media (min-width: 40.01rem) { .banner pre { line-height: 1.2; } }
/* the section switcher under the banner, in the headings' pixel font */
.sections { font: 12px/1.6 "Press Start 2P", monospace; color: var(--dim); margin: -1rem -1rem 2rem;
  display: flex; flex-wrap: wrap; justify-content: center; row-gap: .5rem; }
.sections[hidden] { display: none; }
.sections a, .sections .cur { margin: 0 1.5ch; white-space: nowrap; }
.sections .cur { color: var(--hi); }
.sections.pending { visibility: hidden; }
/* more sections than a line holds (a phone): they go on in the next one. A separator takes no
   width, it stands in the middle between its neighbours' margins, so each line is centred by
   its sections; the one left at a line's end is hidden by the site's script (seps()). The
   outer margins lie on the page's own (its padding, 1rem) */
.sections .sep { width: 0; display: flex; justify-content: center; white-space: pre; }
.sections .sep.end { visibility: hidden; }

h2 { font: 12px/1.6 "Press Start 2P", monospace; color: var(--hi); margin: 2.5rem 0 1rem; }
h2::after { content: ""; display: block; margin-top: .6rem; border-top: 3px double var(--dim); }

/* error pages: the code as the banner, the title and a line in the headings' pixel font */
.err { text-align: center; }
.err p { font: 10px/2 "Press Start 2P", monospace; margin: 1.5rem 0; }
.err .home { margin-top: 2.5rem; }
/* the whole rainbow over a few digits */
.err .banner pre { background-size: calc(var(--w) * 1ch + 1ch) 100%; }
/* the arrow: the pixel font has none */
.err .arr { font-size: 14px; }
/* the triangles: the solid ◀ ▶ ▲ ▼ of our own font (the system's ◄ ► are long and flat),
   narrowed to an even (equilateral) triangle, as the player's play mark; a cell wide */
.tri, .lf-tri, ul li::before { display: inline-block; width: 1ch; text-align: center; font-weight: normal;
  font-family: "JetBrains Mono Box", "JetBrains Mono", monospace; }
.tri, .lf-tri { line-height: 0; }
.tri-h, .lf-tri-h, ul li::before { transform: scaleX(.866); }
.tri-v, .lf-tri-v { transform: scaleY(.866); }
ul, ol { list-style: none; padding: 0; margin: 0; }
li { display: flex; white-space: nowrap; gap: 0; }
ul li::before { content: "▶"; color: var(--dim); margin-right: 1ch; }
li:hover::before, li:hover .num, li:focus-within::before, li:focus-within .num { color: var(--hi); }
.keys { color: var(--dim); }
.num { color: var(--dim); white-space: pre; }
/* The dots between a name and its columns: they wrap at any dot and only the first line shows,
   pushed to the right, so whole dots end right at the columns' space (a clipped line would
   end with a piece of a dot, a different one on each width) */
.dots { color: var(--dim); flex: 1; min-width: 1ch; height: 1lh; margin-left: .5ch; overflow: hidden;
  white-space: normal; line-break: anywhere; text-align: right; }
.dots::before { content: "................................................................................................................................................"; }
/* The columns, the same on a phone: one space after the dots, two between the columns, each as
   wide as its longest value in this list (--w-*, set on the list); one without a value in the
   whole list takes no place, its spaces neither. The first one shown may be any of them: each
   has its two spaces before it, and the row of them is drawn one back over the dots' side.
   The date to the left, the rest to the right. */
.n, .meta > span { display: inline-block; text-align: right; }
.n { color: var(--fg); margin-left: 1ch; min-width: var(--w-n, 0ch); }
.meta { color: var(--dim); white-space: pre; }
li .meta:not(:empty) { margin-left: -1ch; }
.lead .meta { padding-left: 1ch; }
.meta > .m-date { margin-left: min(2ch, 2 * var(--w-date, 0ch)); min-width: var(--w-date, 0ch); text-align: left; }
.meta > .m-dur { margin-left: min(2ch, 2 * var(--w-dur, 0ch)); min-width: var(--w-dur, 0ch); }
.meta > .m-col { margin-left: min(2ch, 2 * var(--w-col, 0ch)); min-width: var(--w-col, 0ch); }
.meta > .m-size { margin-left: min(2ch, 2 * var(--w-size, 0ch)); min-width: var(--w-size, 0ch); }
/* a favourite's star: the last column, two spaces after the one before it (in em: a ch is
   another in the star's font); a finger's reach around it */
.fav { font: inherit; color: var(--dim); background: none; border: 0; padding: 0; cursor: pointer; flex: none;
  font-family: "Noto Sans Symbols 2", "JetBrains Mono", monospace; line-height: 0; width: 1em; margin-left: 1.2em;
  display: inline-flex; align-items: center; justify-content: flex-end; position: relative; top: .08em; }
.fav::after { content: ""; position: absolute; inset: -.2em -.6em -.2em -.9em; }
.fav[aria-pressed="true"], .acct-btn .st { color: var(--hi); }
.fav:hover, .fav:focus-visible { color: var(--link); outline: none; }
.fav.named { width: auto; margin: 0; line-height: inherit; white-space: pre; display: inline; top: 0; }
.lead[data-folder] .meta { margin-right: 2ch; }
/* the user's own pages, one beside the other */
.tabs { color: var(--dim); }
.tabs .cur { color: var(--hi); }
.tabs .sep { white-space: pre; }
/* a track to go on with, over a section's lists: its name gives way */
.go-on { display: flex; gap: 1ch; align-items: baseline; margin: 0 0 1rem; white-space: nowrap; color: var(--fg); }
.go-on .what { overflow: hidden; text-overflow: ellipsis; }
.go-on .at { color: var(--dim); flex: 1; }
.go-on .lf-btn { flex: none; }
/* under the list of what was listened to */
.fav-foot { display: flex; flex-wrap: wrap; gap: 0 3ch; margin: 1.5rem 0 0; }
/* over the favourites' tracks: the filter, the order */
.fav-bar { display: flex; justify-content: space-between; align-items: baseline; gap: 2ch; margin: 0 0 1rem; }
.fav-bar .search { flex: 0 1 40ch; min-width: 0; margin: 0; }
.fav-bar .search input { flex: 1; }
.fav.named .txt { font-family: "JetBrains Mono", monospace; }
.acct-btn .st { font-family: "Noto Sans Symbols 2", "JetBrains Mono", monospace; line-height: 0; }
.acct-btn:hover .st { color: inherit; }
li .meta.note { margin-left: 1ch; }
.gone { color: var(--dim); text-decoration: line-through; overflow: hidden; text-overflow: ellipsis; }
.lang .acct-btn { color: var(--link); }
.lang .acct-btn.cur { color: var(--hi); background: none; }
.search input::placeholder { color: var(--dim); }
.artist { color: var(--fg); }
a:hover .artist, a:focus-visible .artist { color: inherit; }
a { color: var(--link); text-decoration: none; overflow: hidden; text-overflow: ellipsis; }
a:hover, a:focus-visible { background: var(--link); color: var(--bg); outline: none; }
a.m3u { color: var(--dim); margin-left: 2ch; flex: none; }
a.m3u:hover { color: var(--bg); background: var(--dim); }
/* the local section: buttons as links, the subfolders' headings, the drop target */
.lf-btn { font: inherit; color: var(--link); background: none; border: 0; padding: 0; cursor: pointer; }
.lf-btn:hover, .lf-btn:focus-visible { background: var(--link); color: var(--bg); outline: none; }
.lf-note { color: var(--dim); margin: 0 0 1rem; white-space: normal; }
.lf-note + ol { margin-top: 1.5rem; }
ol.episodes li.dir { display: block; }
ol.episodes ol { padding-left: 2ch; }
a.lf-dir { color: var(--hi); }
a.lf-dir:hover, a.lf-dir:focus-visible { background: var(--hi); color: var(--bg); }
.lf-drop body { outline: 2px dashed var(--link); outline-offset: -8px; }
.nav { color: var(--dim); margin: 0 0 1rem; }
.navrow { display: flex; justify-content: space-between; align-items: baseline; gap: 2ch; margin: 0 0 1rem; }
.navrow .nav, .navrow .lead { margin: 0; }
.lang { color: var(--dim); white-space: nowrap; }
.lang .cur { color: var(--hi); }
.lang .sep { white-space: pre; }
/* the account buttons left of the languages (with sign-in) */
.navr { display: flex; flex-wrap: wrap; justify-content: flex-end; align-items: baseline; gap: 0 2ch; }
.acct { white-space: nowrap; position: relative; }
.acct > a { margin-right: 1ch; }
.acct-btn { font: inherit; color: var(--link); background: none; border: 0; padding: 0; cursor: pointer; white-space: pre; }
/* the account menu: over the page under its button (nothing moves), a text frame */
.acct-menu { position: absolute; right: 0; top: calc(100% + .2rem); z-index: 20; display: flex;
  flex-direction: column; background: var(--bg); color: var(--dim); line-height: normal;
  /* the frame's lines from the font whose metrics give the line its height: they meet */
  font-family: "JetBrains Mono Box", "JetBrains Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace;
  box-shadow: 0 .4rem 1.2rem rgba(0, 0, 0, .7); }
.acct-line { white-space: pre; }
/* a sign-in way's mark, two columns wide whatever font draws it (the frame stays put) */
.acct-ic { display: inline-flex; align-items: center; justify-content: center; width: 2ch; height: 1lh;
  overflow: hidden; vertical-align: bottom; }
/* a bigger glyph of another font must not make its row taller: the frame's │ would break */
.acct-ic.ic-k span { font-family: "Noto Sans Symbols 2", "JetBrains Mono Box", sans-serif; font-size: 1.25em; line-height: 1;
  transform: translateY(.16em); }
.acct-menu .acct-btn { color: var(--fg); }
.acct-btn:hover, .acct-btn:focus-visible { background: var(--link); color: var(--bg); outline: none; }
.lead { margin: 0 0 .5rem; }
/* the quasar-sink hint: one line over the page, warm (noticed, not alarming), closed for good */
.sink-hint { max-width: 52rem; margin: 0 auto; padding: .5rem 1rem 0; }
.sink-hint p { margin: 0; padding: .3rem 1ch; color: #ffc46b; background: rgba(255, 170, 60, .08);
  display: flex; align-items: baseline; gap: 1ch; }
.sink-hint .txt { flex: 1; }
.sink-hint a, .sink-hint button { white-space: nowrap; }
.sink-hint button { font: inherit; color: var(--dim); background: none; border: 0; padding: 0; cursor: pointer; }
.sink-hint button:hover, .sink-hint button:focus-visible { color: var(--bg); background: var(--link); outline: none; }
/* a section's search: a text field between brackets, the button a link */
.search { display: flex; align-items: baseline; margin: 0 0 1rem; white-space: pre; }
.search .brk { color: var(--dim); }
.search input { font: inherit; color: var(--fg); background: none; border: 0; padding: 0 .5ch;
  flex: 0 1 40ch; min-width: 10ch; outline: none; border-bottom: 1px dashed var(--dim); }
.search input:focus { border-bottom-color: var(--link); }
.search + p { color: var(--dim); }
/* the documentation (/docs/): Markdown's prose; its lists without the site's one-line rows */
.nav .sep { white-space: pre; }
.doc { overflow-wrap: break-word; }
.doc h2, .doc h3 { text-transform: uppercase; }
.doc h3 { font: 10px/1.8 "Press Start 2P", monospace; color: var(--hi); margin: 2.2rem 0 .8rem; }
.doc h4, .doc h5, .doc h6 { font-size: inherit; color: var(--hi); margin: 1.6rem 0 .5rem; }
.doc p { margin: 0 0 1rem; }
.doc ul, .doc ol { margin: 0 0 1rem; }
.doc li ul, .doc li ol, .doc li p { margin: .2rem 0; }
.doc li { display: block; position: relative; white-space: normal; padding-left: 2ch; margin: 0 0 .3rem; }
.doc ul > li::before { position: absolute; left: 0; margin: 0; }
.doc ol { counter-reset: n; }
.doc ol > li { counter-increment: n; padding-left: 4ch; }
.doc ol > li::before { content: counter(n) "."; position: absolute; left: 0; color: var(--dim); }
.doc code { color: var(--hi); }
.doc pre { margin: 0 0 1rem; padding: .5rem 1ch; overflow-x: auto; background: rgba(255, 255, 255, .05); }
.doc pre code { color: var(--fg); }
.doc blockquote { margin: 0 0 1rem; padding-left: 2ch; border-left: 3px double var(--dim); color: var(--dim); }
.doc table { display: block; overflow-x: auto; border-collapse: collapse; margin: 0 0 1rem; }
.doc th, .doc td { padding: .1rem 1ch; text-align: left; vertical-align: top; border-bottom: 1px dashed var(--dim); }
.doc th { color: var(--hi); font-weight: normal; }
.doc td:first-child { white-space: nowrap; }
.doc hr { border: 0; border-top: 3px double var(--dim); margin: 2rem 0; }
footer { margin-top: 3rem; color: var(--dim); font-size: 13px; }
/* key hints left, the version right, on one row */
.frow { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 0 2ch; }
.ver, .ver a { color: var(--dim); }
.frow .ver { margin-left: auto; }
.blink { animation: blink 1s steps(1) infinite; }
@keyframes blink { 50% { opacity: 0; } }
li.tp-playing .num { color: var(--hi); }
li.tp-playing a { background: var(--link); color: var(--bg); }
/* a phone: an episode on one line, of its columns only the bitrate (a module: its
   format) and the size; the language switcher under the back link if need be */
@media (max-width: 40rem) {
  :root { --tp-mini-font-size: 13px; }
  body { font-size: 13px; }
  main { padding-top: 1.5rem; }
  .navrow { flex-wrap: wrap; row-gap: .5rem; }
  .meta > .m-date, .meta > .m-dur { display: none; }
  .meta > .m-col { text-align: left; }
  /* of what was listened to — where it was left, not what the file is */
  .heard .meta > .m-dur { display: inline-block; }
  .heard .meta > .m-col, .heard .meta > .m-size { display: none; }
}
"#;

/// The triangles of escaped text (◄ ► ▲ ▼) as the page draws them: the solid ◀ ▶ ▲ ▼ of
/// its own font, narrowed to an even triangle (`.tri` in the CSS). Text only, not attributes.
fn tri(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    for c in html.chars() {
        let (glyph, dir) = match c {
            '◄' | '◀' => ('◀', 'h'),
            '►' | '▶' => ('▶', 'h'),
            '▲' | '▼' => (c, 'v'),
            c => {
                out.push(c);
                continue;
            }
        };
        let _ = write!(out, r#"<span class="tri tri-{dir}">{glyph}</span>"#);
    }
    out
}

/// Escapes text for HTML content and attribute values.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A script of the site's own: a file under `/player/`.
fn script_tag(url: &str) -> String {
    format!(r#"<script src="{}"></script>"#, esc(url))
}

/// The page's data block, read by the site's script (`site.js`): the modules it starts
/// with their options (`attach`: name, options) and the account button's texts. JSON in a
/// non-script `<script>`: the CSP lets no inline script run, and this one is never run;
/// a `<` is escaped, so nothing in it closes the element.
fn page_data(lang: &Lang, attach: &[(&str, serde_json::Value)], favourites: bool) -> String {
    let [sign_in, profile, admin, sign_out, google, passkey, failed] = lang.account;
    let sink = lang.sink;
    let data = serde_json::json!({
        "attach": attach.iter().map(|(m, o)| serde_json::json!([m, o])).collect::<Vec<_>>(),
        "account": {
            "in": sign_in, "profile": profile, "admin": admin, "out": sign_out,
            "google": google, "passkey": passkey, "failed": failed,
            // the player's file: its message window shows what went wrong
            "player": crate::assets::assets().textplayer.url,
            "sink": sink,
            // the stars in the lists, the menu's item (null: the site has no favourites)
            "favourites": favourites.then_some(&lang.favourites),
        },
    });
    format!(
        r#"<script type="application/json" id="page-data">{}</script>"#,
        data.to_string().replace('<', "\\u003c")
    )
}

/// `MPEG-1 Layer III  192 kbps CBR  44.1 kHz  Stereo` — the player's stream line.
fn audio_line(a: &AudioInfo) -> String {
    let layer = match a.layer {
        1 => "I".to_owned(),
        2 => "II".to_owned(),
        3 => "III".to_owned(),
        n => n.to_string(),
    };
    let khz = f64::from(a.sample_rate_hz) / 1000.0;
    let mode = if a.vbr { "VBR" } else { "CBR" };
    format!(
        "{} Layer {layer}  {} kbps {mode}  {khz} kHz  {}",
        a.version, a.bitrate_kbps, a.channel_mode
    )
}

/// `XM module  24 channels` — the player's stream line for a tracker module.
fn module_line(m: &ModuleInfo) -> String {
    match m.format.as_str() {
        "PT3" | "PT2" | "PT1" | "STC" | "STP" | "ST3" | "SQT" | "ASC" => {
            format!("{} (AY)  {} channels", m.format, m.channels)
        }
        "TFC" => format!("TFC TurboFM (2 YM2203)  {} channels", m.channels),
        "SAA" => format!("E-Tracker (SAA1099)  {} channels", m.channels),
        "PT3 TS" | "SQT TS" => format!(
            "{} TurboSound ({} AY)  {} channels",
            &m.format[..3],
            m.channels / 3,
            m.channels
        ),
        f => format!("{f} module  {} channels", m.channels),
    }
}

/// `FLAC  24 bit  96 kHz  Stereo`, `DSD128 (DSF)  5.6448 MHz  Stereo` — the player's
/// stream line for a lossless file.
fn lossless_line(l: &LosslessInfo) -> String {
    let channels = match l.channels {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        n => format!("{n} channels"),
    };
    if l.format.starts_with("DSD") {
        let mhz = f64::from(l.sample_rate_hz) / 1e6;
        format!("{} (DSF)  {mhz} MHz  {channels}", l.format)
    } else {
        let khz = f64::from(l.sample_rate_hz) / 1000.0;
        format!("{}  {} bit  {khz} kHz  {channels}", l.format, l.bits)
    }
}

/// A lossless file in the list's narrow column: `24/96` (bits / kHz), `DSD128`.
fn lossless_column(l: &LosslessInfo) -> String {
    if l.format.starts_with("DSD") {
        l.format.clone()
    } else {
        let khz = f64::from(l.sample_rate_hz) / 1000.0;
        format!("{}/{khz}", l.bits)
    }
}

/// `Opus  128 kbit/s  48 kHz  Stereo`, `VGM  YMF262 (OPL3)`, `MIDI  SMF 1, 16 tr.` — the
/// player's stream line for another stream.
fn stream_line(s: &StreamInfo) -> String {
    if s.sample_rate_hz == 0 {
        return match &s.detail {
            Some(d) => format!("{}  {d}", s.format),
            None => s.format.clone(),
        };
    }
    let mut line = s.format.clone();
    if s.bitrate_kbps > 0 {
        line += &format!("  {} kbit/s", s.bitrate_kbps);
    }
    line += &format!("  {} kHz", f64::from(s.sample_rate_hz) / 1000.0);
    match s.channels {
        0 => {} // a program config element says: not read here
        1 => line += "  Mono",
        2 => line += "  Stereo",
        n => line += &format!("  {n} channels"),
    }
    line
}

/// Another stream in the list's narrow column: its bitrate (`128k`), or its format.
fn stream_column(s: &StreamInfo) -> String {
    match s.bitrate_kbps {
        0 => s.format.clone(),
        k => format!("{k}k"),
    }
}

/// A module's format in the list's narrow column: `MOD`, `XM`, `PT3`, `TS` (TurboSound).
fn format_column(m: &ModuleInfo) -> String {
    if m.format == "PT3 TS" {
        "TS".to_owned()
    } else if let Some(f) = m.format.strip_suffix(" TS") {
        // TurboSound of another format (SQT): its name, it says more than "TS"
        f.to_owned()
    } else {
        m.format.clone()
    }
}

/// The player's stream line of an episode (blank if nothing is known).
fn format_line(ep: &Episode) -> String {
    match (&ep.audio, &ep.module, &ep.lossless) {
        (Some(a), _, _) => audio_line(a),
        (None, Some(m), _) => module_line(m),
        (None, None, Some(l)) => lossless_line(l),
        (None, None, None) => ep.stream.as_ref().map(stream_line).unwrap_or_default(),
    }
}

fn duration(secs: u64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

fn media_url(ep: &Episode) -> String {
    format!("/{}", encode_path(&ep.path))
}

/// A language of the site: where its pages live and every text they show.
pub struct Lang {
    /// `lang` attribute and the switcher label.
    pub code: &'static str,
    pub label: &'static str,
    /// The directory its pages are written in: "" for the main language, "/ru" etc. for the
    /// others. Not in the URLs: those are the same in every language, and the web server
    /// serves this directory's page by the language cookie (or the browser's language).
    pub prefix: &'static str,
    all_playlist: &'static str,
    podcasts: &'static str,
    folders: &'static str,
    no_podcast: &'static str,
    /// A section's search (`Section::search`): its heading, the button, nothing found.
    search: [&'static str; 3],
    /// The headings of known folder groups (`Folder::group`): the group, its heading;
    /// any other group is shown as it is.
    groups: [(&'static str, &'static str); 4],
    back: &'static str,
    download: &'static str,
    keys: &'static str,
    gopher: &'static str,
    players: &'static str,
    /// Before the catalog's build time in the footer.
    built: &'static str,
    /// The local section (`local/`): its heading, the note under it, the buttons (`{name}`:
    /// the folder), the progress (`{n}` of `{of}`), the count, nothing found, no access.
    local: LocalText,
    /// The account menu in the nav row (with sign-in): sign in, the profile, the admin
    /// pages, sign out; the ways to sign in (Google, a passkey) and a failed passkey.
    account: [&'static str; 7],
    /// A user's favourites (`/favourites/`, with sign-in and the page's script).
    favourites: FavouritesText,
    /// The strip over the page about quasar-sink (a desktop visitor without the extension,
    /// the player not connected to it): its text, "how to install", the guide's address,
    /// "close", "connect", its text when quasar-sink is here but this site not allowed yet,
    /// connected, not allowed, no answer, the browser blocking the site from this computer.
    sink: [&'static str; 10],
    /// The documentation's pages (`/docs/`, `docs`): the link back to the site, the link
    /// to the contents, the end of each page's title, the footer's link to them.
    docs: [&'static str; 4],
    /// The error pages (`error_pages`): the link home, then each code's title and the line
    /// under it, in the order of `ERROR_CODES`.
    errors: (
        &'static str,
        [(&'static str, &'static str); ERROR_CODES.len()],
    ),
}

/// The HTTP errors with a page of their own (`errors/<lang>/<code>.html`); nginx answers
/// the others with a line of text.
pub const ERROR_CODES: [u16; 17] = [
    400, 401, 403, 404, 405, 408, 410, 413, 414, 416, 429, 431, 500, 501, 502, 503, 504,
];

/// The texts of the favourites: the stars in the site's lists and their page
/// (`web/mine`, which names them the same).
#[derive(serde::Serialize)]
pub struct FavouritesText {
    /// The page's heading and the menu's item.
    title: &'static str,
    /// What a star does, and beside a folder's playlist how it stands.
    add: &'static str,
    remove: &'static str,
    marked: &'static str,
    /// As many as a user may have; the change did not reach the site.
    full: &'static str,
    failed: &'static str,
    folders: &'static str,
    tracks: &'static str,
    /// The filter's label; the two orders.
    filter: &'static str,
    newest: &'static str,
    by_name: &'static str,
    /// Nothing marked yet, nothing found, not signed in (and the link), no answer.
    empty: &'static str,
    none: &'static str,
    sign_in: &'static str,
    sign_in_link: &'static str,
    away: &'static str,
    /// A file that left the library.
    gone: &'static str,
    /// What was listened to lately: its page's heading, nothing there yet, going on with a
    /// track (over a section's lists), its × there.
    recent: &'static str,
    recent_empty: &'static str,
    go_on: &'static str,
    close: &'static str,
    /// Under that list: clear it, keep none from now on, it is off, turn it on again.
    clear: &'static str,
    keep_off: &'static str,
    is_off: &'static str,
    keep_on: &'static str,
}

/// The texts of the local section in a language (see `Lang::local`).
pub struct LocalText {
    title: &'static str,
    note: &'static str,
    /// The formats it plays, under the note.
    formats: &'static str,
    open: &'static str,
    reopen: &'static str,
    other: &'static str,
    /// Closes the folder (and forgets it).
    close: &'static str,
    reading: &'static str,
    found: &'static str,
    none: &'static str,
    denied: &'static str,
}

/// English is the main language (the site root); Ukrainian and Russian under /ua, /ru.
/// The order here is the order of the language switcher.
pub const LANGS: [Lang; 3] = [
    Lang {
        code: "en",
        label: "EN",
        prefix: "",
        all_playlist: "All episodes in one playlist [m3u]",
        podcasts: "PODCASTS",
        folders: "FOLDERS",
        no_podcast: "No podcast",
        search: ["SEARCH", "find", "Nothing found."],
        groups: [
            ("charts", "CHARTS"),
            ("genres", "GENRES"),
            ("playlists", "PLAYLISTS"),
            ("artists", "ARTISTS"),
        ],
        back: "◄ all podcasts",
        download: "Download the playlist [m3u]",
        keys: "[↑↓] select  [Enter] open / play  [Backspace] back",
        gopher: "also over Gopher",
        players: "M3U playlists open in VLC, foobar2000, mpv",
        built: "catalog built",
        favourites: FavouritesText {
            title: "favourites",
            add: "add to favourites",
            remove: "remove from favourites",
            marked: "in favourites",
            full: "No more room: 5000 favourites at most",
            failed: "Not saved: the site did not answer. Try again",
            folders: "Folders",
            tracks: "Tracks",
            filter: "filter",
            newest: "newest",
            by_name: "by name",
            empty: "Nothing here yet: the ☆ at the end of a line in any list marks a track or a folder.",
            none: "Nothing found.",
            sign_in: "Favourites are kept in your account:",
            sign_in_link: "sign in",
            away: "The site did not answer. Try again in a minute.",
            gone: "no longer in the library",
            recent: "recent",
            recent_empty: "Nothing here yet: what you listen to for half a minute comes here, with the place you left it at.",
            go_on: "go on",
            close: "close",
            clear: "clear the history",
            keep_off: "keep no history",
            is_off: "The history is off: nothing you listen to is kept.",
            keep_on: "turn it on",
        },
        account: [
            "sign in",
            "profile",
            "admin",
            "sign out",
            "Google",
            "Passkey",
            "passkey: did not work",
        ],
        docs: ["◄ to the site", "contents", "Quasar Radio docs", "docs"],
        sink: [
            "Bit-perfect sound straight to your DAC, DSD too: quasar-sink (the browser extension is optional)",
            "how to install",
            "/docs/quasar-sink/",
            "close",
            "connect",
            "quasar-sink is on this computer, but this site isn't connected to it yet",
            "quasar-sink is connected: the music plays on its DAC (Options › Output)",
            "quasar-sink: this site was not allowed",
            "quasar-sink did not answer: is it running, 0.16.0 or newer? Or the browser hasn't let this site reach apps on this computer (the icon left of the address)",
            "The browser blocks this site from apps on this computer: the icon left of the address › allow apps on this device, then connect again",
        ],
        errors: (
            "◄ home",
            [
                (
                    "BAD REQUEST",
                    "The server could not make sense of the request.",
                ),
                ("SIGN IN", "This page is for signed-in visitors only."),
                ("FORBIDDEN", "Access here is closed."),
                (
                    "NOT FOUND",
                    "No such page or file. It may have moved, or never was.",
                ),
                (
                    "NOT ALLOWED",
                    "This page does not take requests of this kind.",
                ),
                (
                    "TOO SLOW",
                    "The request took too long to arrive. Try again.",
                ),
                ("GONE", "It was here once, and is gone for good."),
                ("TOO LARGE", "The request is larger than the server takes."),
                (
                    "ADDRESS TOO LONG",
                    "The address is longer than the server takes.",
                ),
                (
                    "OUT OF RANGE",
                    "The part of the file asked for is not in it.",
                ),
                (
                    "TOO MANY",
                    "Too many requests at once. Wait a little and try again.",
                ),
                (
                    "HEADERS TOO LARGE",
                    "The request's headers are too large: clearing this site's cookies may help.",
                ),
                (
                    "SERVER ERROR",
                    "Something broke on our side. Try again a little later.",
                ),
                ("NOT DONE", "The server cannot do this yet."),
                (
                    "BAD GATEWAY",
                    "A part of the site behind this one did not answer properly.",
                ),
                (
                    "UNAVAILABLE",
                    "The site is being rebuilt or is down for a moment. Try again in a minute.",
                ),
                (
                    "TIMED OUT",
                    "A part of the site behind this one took too long to answer.",
                ),
            ],
        ),
        local: LocalText {
            title: "YOUR MUSIC",
            note: "A folder of your computer, played right here: the files stay on it, nothing is uploaded. Pick a folder or drop it on the page; Chrome and Edge remember it for the next visit.",
            formats: "Formats: MP3 (.mp3), FLAC (.flac), WAV (.wav), DSD (.dsf, .dff), Ogg Vorbis and Opus (.ogg, .oga, .opus), AAC (.aac, .m4a, .m4b, .mp4); tracker modules MOD, XM, S3M, IT (.mod, .xm, .s3m, .it); ZX Spectrum AY music: Pro Tracker 3 with TurboSound (.pt3, .ts), Pro Tracker 2 (.pt2), Pro Tracker 1 (.pt1), Sound Tracker (.stc, its KSA compilation .st3, version 1.x .st1), Sound Tracker Pro (.stp), SQ-Tracker with TurboSound (.sqt), ASC Sound Master (.asc, .as0), PSG register dumps (.psg), Project AY files with their own player (.ay), register dumps YM (.ym), VTX (.vtx), AYC (.ayc); ZX Spectrum TurboFM music (.tfc); SAM Coupé E-Tracker music on the SAA1099 (.saa); VGM for the OPL chips: OPL, OPL2, OPL3 (.vgm, .vgz).",
            open: "[ Open a folder ]",
            reopen: "[ Open {name} ]",
            other: "[ Another folder ]",
            close: "[ Close the folder ]",
            reading: "reading {n} of {of}…",
            found: "{n} tracks",
            none: "No music in this folder (MP3, FLAC, WAV, DSF, DFF, OGG, MOD, XM, S3M, IT, PT3, PT2, PT1, STC, STP, ST3, SQT, ASC, AS0, ST1, PSG, AY, YM, VTX, AYC, TFC, SAA).",
            denied: "The browser did not let the page read the folder.",
        },
    },
    Lang {
        code: "uk", // ISO 639-1 for Ukrainian (UA is the country)
        label: "UA",
        prefix: "/ua",
        all_playlist: "Усі епізоди одним плейлистом [m3u]",
        podcasts: "ПОДКАСТИ",
        folders: "ПАПКИ",
        no_podcast: "Без подкасту",
        search: ["ПОШУК", "знайти", "Нічого не знайдено."],
        groups: [
            ("charts", "ЧАРТИ"),
            ("genres", "ЖАНРИ"),
            ("playlists", "ПЛЕЙЛИСТИ"),
            ("artists", "ВИКОНАВЦІ"),
        ],
        back: "◄ усі подкасти",
        download: "Завантажити плейлист [m3u]",
        keys: "[↑↓] вибір  [Enter] відкрити / грати  [Backspace] назад",
        gopher: "також через Gopher",
        players: "плейлисти M3U відкриваються у VLC, foobar2000, mpv",
        built: "каталог зібрано",
        favourites: FavouritesText {
            title: "обране",
            add: "додати в обране",
            remove: "прибрати з обраного",
            marked: "в обраному",
            full: "Місця більше немає: в обраному щонайбільше 5000",
            failed: "Не збережено: сайт не відповів. Спробуйте ще раз",
            folders: "Папки",
            tracks: "Треки",
            filter: "фільтр",
            newest: "нові",
            by_name: "за назвою",
            empty: "Тут поки порожньо: ☆ наприкінці рядка в будь-якому списку додає трек або папку.",
            none: "Нічого не знайдено.",
            sign_in: "Обране зберігається у вашому акаунті:",
            sign_in_link: "увійти",
            away: "Сайт не відповів. Спробуйте за хвилину.",
            gone: "вже немає в медіатеці",
            recent: "нещодавнє",
            recent_empty: "Тут поки порожньо: сюди потрапляє те, що ви слухали пів хвилини, разом із місцем, де зупинилися.",
            go_on: "продовжити",
            close: "закрити",
            clear: "очистити історію",
            keep_off: "не вести історію",
            is_off: "Історію вимкнено: те, що ви слухаєте, не зберігається.",
            keep_on: "увімкнути",
        },
        account: [
            "увійти",
            "профіль",
            "адмінка",
            "вийти",
            "Google",
            "Passkey",
            "passkey: не вийшло",
        ],
        docs: ["◄ на сайт", "зміст", "довідка Quasar Radio", "довідка"],
        sink: [
            "Звук просто на ЦАП, біт у біт, і DSD: quasar-sink (розширення для браузера — за бажанням)",
            "як поставити",
            "/docs/quasar-sink/",
            "закрити",
            "підключити",
            "quasar-sink є на цьому комп'ютері, але цей сайт до нього ще не підключено",
            "quasar-sink підключено: музика грає на його ЦАП (Налаштування › Вихід)",
            "quasar-sink: цей сайт не дозволено",
            "quasar-sink не відповів: чи він запущений, 0.16.0 або новіший? Або браузер не дозволив сайту доступ до застосунків цього комп'ютера (значок ліворуч від адреси)",
            "Браузер не пускає цей сайт до застосунків цього комп'ютера: значок ліворуч від адреси › дозволити застосунки на пристрої, потім підключіть знову",
        ],
        errors: (
            "◄ на головну",
            [
                ("ПОГАНИЙ ЗАПИТ", "Сервер не зрозумів запит."),
                ("УВІЙДІТЬ", "Ця сторінка — лише для тих, хто увійшов."),
                ("ЗАБОРОНЕНО", "Доступ сюди закрито."),
                (
                    "НЕ ЗНАЙДЕНО",
                    "Такої сторінки чи файлу немає. Можливо, переїхали, а може, й не було.",
                ),
                ("НЕ ДОЗВОЛЕНО", "Ця сторінка не приймає таких запитів."),
                ("ЗАДОВГО", "Запит ішов надто довго. Спробуйте ще раз."),
                ("ЗНИКЛО", "Колись було тут, а тепер зникло назавжди."),
                ("ЗАВЕЛИКИЙ", "Запит більший, ніж приймає сервер."),
                ("ЗАДОВГА АДРЕСА", "Адреса довша, ніж приймає сервер."),
                ("ПОЗА ФАЙЛОМ", "Запитаної частини у файлі немає."),
                (
                    "ЗАБАГАТО",
                    "Забагато запитів одразу. Зачекайте трохи й спробуйте знову.",
                ),
                (
                    "ЗАВЕЛИКІ ЗАГОЛОВКИ",
                    "Заголовки запиту завеликі: може допомогти очищення cookie цього сайту.",
                ),
                (
                    "ПОМИЛКА СЕРВЕРА",
                    "У нас щось зламалося. Спробуйте трохи пізніше.",
                ),
                ("НЕ ВМІЄ", "Сервер поки цього не вміє."),
                (
                    "ПОГАНИЙ ШЛЮЗ",
                    "Частина сайту за цим сервером відповіла неправильно.",
                ),
                (
                    "НЕДОСТУПНО",
                    "Сайт перезбирається або ненадовго недоступний. Спробуйте за хвилину.",
                ),
                (
                    "НЕМАЄ ВІДПОВІДІ",
                    "Частина сайту за цим сервером не відповіла вчасно.",
                ),
            ],
        ),
        local: LocalText {
            title: "ВАША МУЗИКА",
            note: "Тека вашого комп'ютера грає просто тут: файли лишаються на ньому, нічого не завантажується. Виберіть теку або перетягніть її на сторінку; Chrome і Edge запам'ятовують її до наступного візиту.",
            formats: "Формати: MP3 (.mp3), FLAC (.flac), WAV (.wav), DSD (.dsf, .dff), Ogg Vorbis і Opus (.ogg, .oga, .opus), AAC (.aac, .m4a, .m4b, .mp4); трекерні модулі MOD, XM, S3M, IT (.mod, .xm, .s3m, .it); AY-музика ZX Spectrum: Pro Tracker 3 з TurboSound (.pt3, .ts), Pro Tracker 2 (.pt2), Pro Tracker 1 (.pt1), Sound Tracker (.stc, компіляція KSA .st3, версія 1.x .st1), Sound Tracker Pro (.stp), SQ-Tracker з TurboSound (.sqt), ASC Sound Master (.asc, .as0), дампи регістрів PSG (.psg), файли Project AY з власним плеєром (.ay), дампи регістрів YM (.ym), VTX (.vtx), AYC (.ayc); музика TurboFM для ZX Spectrum (.tfc); музика E-Tracker для SAM Coupé на SAA1099 (.saa); VGM для чипів OPL: OPL, OPL2, OPL3 (.vgm, .vgz).",
            open: "[ Відкрити теку ]",
            reopen: "[ Відкрити {name} ]",
            other: "[ Інша тека ]",
            close: "[ Закрити теку ]",
            reading: "читаю {n} з {of}…",
            found: "треків: {n}",
            none: "У цій теці немає музики (MP3, FLAC, WAV, DSF, DFF, OGG, MOD, XM, S3M, IT, PT3, PT2, PT1, STC, STP, ST3, SQT, ASC, AS0, ST1, PSG, AY, YM, VTX, AYC, TFC, SAA).",
            denied: "Браузер не дав сторінці прочитати теку.",
        },
    },
    Lang {
        code: "ru",
        label: "RU",
        prefix: "/ru",
        all_playlist: "Все эпизоды одним плейлистом [m3u]",
        podcasts: "ПОДКАСТЫ",
        folders: "ПАПКИ",
        no_podcast: "Без подкаста",
        search: ["ПОИСК", "найти", "Ничего не найдено."],
        groups: [
            ("charts", "ЧАРТЫ"),
            ("genres", "ЖАНРЫ"),
            ("playlists", "ПЛЕЙЛИСТЫ"),
            ("artists", "ИСПОЛНИТЕЛИ"),
        ],
        back: "◄ все подкасты",
        download: "Скачать плейлист [m3u]",
        keys: "[↑↓] выбор  [Enter] открыть / играть  [Backspace] назад",
        gopher: "также по Gopher",
        players: "плейлисты M3U открываются в VLC, foobar2000, mpv",
        built: "каталог собран",
        favourites: FavouritesText {
            title: "избранное",
            add: "добавить в избранное",
            remove: "убрать из избранного",
            marked: "в избранном",
            full: "Места больше нет: в избранном не больше 5000",
            failed: "Не сохранено: сайт не ответил. Попробуйте ещё раз",
            folders: "Папки",
            tracks: "Треки",
            filter: "фильтр",
            newest: "новые",
            by_name: "по названию",
            empty: "Здесь пока пусто: ☆ в конце строки любого списка добавляет трек или папку.",
            none: "Ничего не найдено.",
            sign_in: "Избранное хранится в вашем аккаунте:",
            sign_in_link: "войти",
            away: "Сайт не ответил. Попробуйте через минуту.",
            gone: "больше нет в медиатеке",
            recent: "недавнее",
            recent_empty: "Здесь пока пусто: сюда попадает то, что вы слушали полминуты, вместе с местом, где остановились.",
            go_on: "продолжить",
            close: "закрыть",
            clear: "очистить историю",
            keep_off: "не вести историю",
            is_off: "История выключена: то, что вы слушаете, не сохраняется.",
            keep_on: "включить",
        },
        account: [
            "войти",
            "профиль",
            "админка",
            "выйти",
            "Google",
            "Passkey",
            "passkey: не получилось",
        ],
        docs: ["◄ на сайт", "содержание", "справка Quasar Radio", "справка"],
        sink: [
            "Звук прямо на ЦАП, бит в бит, и DSD: quasar-sink (расширение для браузера — по желанию)",
            "как поставить",
            "/docs/quasar-sink/",
            "закрыть",
            "подключить",
            "quasar-sink есть на этом компьютере, но этот сайт к нему ещё не подключён",
            "quasar-sink подключён: музыка играет на его ЦАП (Настройки › Выход)",
            "quasar-sink: этот сайт не разрешён",
            "quasar-sink не ответил: он запущен, версии 0.16.0 или новее? Или браузер не разрешил сайту доступ к приложениям этого компьютера (значок слева от адреса)",
            "Браузер не пускает этот сайт к приложениям этого компьютера: значок слева от адреса › разрешить приложения на устройстве, потом подключите снова",
        ],
        errors: (
            "◄ на главную",
            [
                ("ПЛОХОЙ ЗАПРОС", "Сервер не понял запрос."),
                ("ВОЙДИТЕ", "Эта страница — только для вошедших."),
                ("ЗАПРЕЩЕНО", "Доступ сюда закрыт."),
                (
                    "НЕ НАЙДЕНО",
                    "Такой страницы или файла нет. Может, переехали, а может, и не было.",
                ),
                ("НЕ РАЗРЕШЕНО", "Эта страница не принимает таких запросов."),
                (
                    "СЛИШКОМ ДОЛГО",
                    "Запрос шёл слишком долго. Попробуйте ещё раз.",
                ),
                ("ИСЧЕЗЛО", "Когда-то было здесь, а теперь исчезло насовсем."),
                ("СЛИШКОМ БОЛЬШОЙ", "Запрос больше, чем принимает сервер."),
                ("ДЛИННЫЙ АДРЕС", "Адрес длиннее, чем принимает сервер."),
                ("ВНЕ ФАЙЛА", "Запрошенной части в файле нет."),
                (
                    "СЛИШКОМ ЧАСТО",
                    "Слишком много запросов сразу. Подождите немного и попробуйте снова.",
                ),
                (
                    "БОЛЬШИЕ ЗАГОЛОВКИ",
                    "Заголовки запроса слишком большие: может помочь очистка cookie этого сайта.",
                ),
                (
                    "ОШИБКА СЕРВЕРА",
                    "У нас что-то сломалось. Попробуйте чуть позже.",
                ),
                ("НЕ УМЕЕТ", "Сервер пока этого не умеет."),
                (
                    "ПЛОХОЙ ШЛЮЗ",
                    "Часть сайта за этим сервером ответила неправильно.",
                ),
                (
                    "НЕДОСТУПНО",
                    "Сайт пересобирается или ненадолго недоступен. Попробуйте через минуту.",
                ),
                (
                    "НЕТ ОТВЕТА",
                    "Часть сайта за этим сервером не ответила вовремя.",
                ),
            ],
        ),
        local: LocalText {
            title: "ВАША МУЗЫКА",
            note: "Папка вашего компьютера играет прямо здесь: файлы остаются на нём, ничего не загружается. Выберите папку или перетащите её на страницу; Chrome и Edge запоминают её до следующего визита.",
            formats: "Форматы: MP3 (.mp3), FLAC (.flac), WAV (.wav), DSD (.dsf, .dff), Ogg Vorbis и Opus (.ogg, .oga, .opus), AAC (.aac, .m4a, .m4b, .mp4); трекерные модули MOD, XM, S3M, IT (.mod, .xm, .s3m, .it); AY-музыка ZX Spectrum: Pro Tracker 3 с TurboSound (.pt3, .ts), Pro Tracker 2 (.pt2), Pro Tracker 1 (.pt1), Sound Tracker (.stc, компиляция KSA .st3, версия 1.x .st1), Sound Tracker Pro (.stp), SQ-Tracker с TurboSound (.sqt), ASC Sound Master (.asc, .as0), дампы регистров PSG (.psg), файлы Project AY со своим плеером (.ay), дампы регистров YM (.ym), VTX (.vtx), AYC (.ayc); музыка TurboFM для ZX Spectrum (.tfc); музыка E-Tracker для SAM Coupé на SAA1099 (.saa); VGM для чипов OPL: OPL, OPL2, OPL3 (.vgm, .vgz).",
            open: "[ Открыть папку ]",
            reopen: "[ Открыть {name} ]",
            other: "[ Другая папка ]",
            close: "[ Закрыть папку ]",
            reading: "читаю {n} из {of}…",
            found: "треков: {n}",
            none: "В этой папке нет музыки (MP3, FLAC, WAV, DSF, DFF, OGG, MOD, XM, S3M, IT, PT3, PT2, PT1, STC, STP, ST3, SQT, ASC, AS0, ST1, PSG, AY, YM, VTX, AYC, TFC, SAA).",
            denied: "Браузер не дал странице прочитать папку.",
        },
    },
];

/// The player's `plugins` option: MilkDrop, its files and where the presets are.
fn plugins_option(m: &crate::engine::Milkdrop) -> serde_json::Value {
    use crate::engine::{FIRST, PRESETS_URL, TEXTURES_URL};
    serde_json::json!({
        "milkdrop": {
            "script": m.script_url,
            "wasm": m.wasm_url,
            "presets": PRESETS_URL,
            "list": m.list_url,
            "textures": TEXTURES_URL,
            "first": FIRST,
        }
    })
}

/// The player's SoundFont list, the site's and the app's: `[{ id, name, url }]`. File names are checked by
/// `Soundfont::parse`; the page's data block escapes every `<` (`page_data`).
pub fn soundfonts_option(list: &[crate::engine::Soundfont]) -> serde_json::Value {
    list.iter()
        .map(|f| {
            serde_json::json!({
                "id": f.file.trim_end_matches(".sf2"),
                "name": f.title,
                "url": format!("/soundfonts/{}", f.file),
            })
        })
        .collect()
}

/// Pages: path relative to the www root → contents.
pub type Files = Vec<(String, String)>;

/// Builds all pages in every language. `gopher` is shown in the footer.
/// `engine`: the player's WebAssembly engine, if the site has it (see `engine`).
pub fn pages(catalog: &Catalog, gopher: &Server, engine: Option<&Engine>) -> Result<Files> {
    let r = Renderer::new(catalog.clone(), gopher, engine)?;
    r.paths()
        .into_iter()
        .map(|p| {
            let page = r
                .render(&p)
                .with_context(|| format!("страница {p} не нарисовалась"))?;
            Ok((p, page))
        })
        .collect()
}

/// The site's pages from its data: one template (these functions) and a catalog. A page
/// is drawn when asked for by its path, so the site application keeps only the data and
/// the pages asked for; sitegen asks for all of them (`paths`). The banners are drawn
/// once, when the renderer is made.
pub struct Renderer {
    catalog: Catalog,
    layout: Layout,
    /// Episode path → (section, folder, episode) in the catalog.
    episodes: HashMap<String, (usize, usize, usize)>,
    /// The same by a track's lasting id (`lasting_key`), for the favourites; a folder's →
    /// every (section, folder) it is in.
    tracks: HashMap<u128, (u32, u32, u32)>,
    folders: HashMap<u128, Vec<(u32, u32)>>,
}

/// A lasting id as a number: its 32 hexadecimal digits.
fn lasting_key(id: &str) -> Option<u128> {
    (id.len() == 36).then(|| u128::from_str_radix(&id.replace('-', ""), 16).ok())?
}

/// The user's own pages: where each is, what web/mine calls it, the banner's second line.
const MINE: [(&str, &str, &str); 2] = [
    ("favourites/", "favourites", "STARS"),
    ("recent/", "recent", "RECENT"),
];

impl Renderer {
    pub fn new(catalog: Catalog, gopher: &Server, engine: Option<&Engine>) -> Result<Self> {
        let mut layout = Layout::new(gopher)?;
        if let Some(e) = engine {
            layout.player.insert(
                "engine".into(),
                serde_json::json!({
                    "wasm": e.wasm_url,
                    "worklet": e.worklet_url,
                    "silence": e.silence_url,
                    "soundfonts": soundfonts_option(&e.soundfonts),
                }),
            );
            if let Some(m) = &e.milkdrop {
                layout.player.insert("plugins".into(), plugins_option(m));
            }
        }
        layout.built = built_time(catalog.generated_at);
        layout.set_sections(&catalog.sections)?;
        let mut episodes = HashMap::new();
        let (mut tracks, mut folders) = (HashMap::new(), HashMap::<u128, Vec<_>>::new());
        for (si, s) in catalog.sections.iter().enumerate() {
            for (fi, f) in s.folders.iter().enumerate() {
                if let Some(id) = f.id.as_deref().and_then(lasting_key) {
                    folders.entry(id).or_default().push((si as u32, fi as u32));
                }
                for (ei, e) in f.episodes.iter().enumerate() {
                    if let Some(id) = e.id.as_deref().and_then(lasting_key) {
                        let at = (si as u32, fi as u32, ei as u32);
                        tracks.entry(id).or_insert(at);
                    }
                    episodes.entry(e.path.clone()).or_insert((si, fi, ei));
                }
            }
        }
        Ok(Self {
            catalog,
            layout,
            episodes,
            tracks,
            folders,
        })
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Every page's path under the web root (`ru/trackers/dir/x/index.html`).
    pub fn paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        for lang in &LANGS {
            let dir = lang_dir(lang);
            for section in &self.catalog.sections {
                let at = &section.path;
                out.push(format!("{dir}{at}index.html"));
                if section.local {
                    continue;
                }
                for p in &section.podcasts {
                    out.push(format!("{dir}{at}podcast/{}/index.html", p.slug));
                }
                for f in &section.folders {
                    out.push(format!("{dir}{at}dir/{}/index.html", f.slug));
                }
            }
            if self.layout.mine.is_some() {
                out.extend(MINE.map(|(at, ..)| format!("{dir}{at}index.html")));
            }
            for d in &crate::docs::DOCS {
                out.push(format!("{dir}docs/{}index.html", d.path));
            }
        }
        out
    }

    /// The page at `path` under the web root (`podcast/zebra/index.html`), or `None` if
    /// the site has no such page.
    pub fn render(&self, path: &str) -> Option<String> {
        let rest = path.strip_suffix("index.html")?;
        let (li, at) = lang_of(rest);
        if let Some(sub) = at.strip_prefix("docs/") {
            let doc = crate::docs::DOCS.iter().find(|d| d.path == sub)?;
            let lang = &LANGS[li];
            let drawn = crate::docs::draw(doc.source[li], tri).ok()?;
            return Some(self.layout.docs_page(lang, sub, &drawn));
        }
        if let Some(i) = MINE.iter().position(|(path, ..)| *path == at) {
            return self.layout.my_page(&LANGS[li], i);
        }
        let (lang, section, sub) = self.locate(rest)?;
        let sec = Sec {
            id: &section.id,
            path: &section.path,
        };
        if sub.is_empty() {
            return if section.local {
                self.layout.local_page(lang, sec).ok()
            } else {
                Some(self.index_page(lang, section))
            };
        }
        if section.local {
            return None;
        }
        if let Some(slug) = sub
            .strip_prefix("podcast/")
            .and_then(|s| s.strip_suffix('/'))
        {
            let p = section.podcasts.iter().find(|p| p.slug == slug)?;
            let name = p.name.as_deref().unwrap_or(lang.no_podcast);
            let eps: Vec<&Episode> = p
                .episodes
                .iter()
                .filter_map(|path| self.episode(path))
                .collect();
            return Some(self.layout.episode_page(
                lang,
                sec,
                name,
                Some((&p.playlist, None)),
                &eps,
                "",
            ));
        }
        if let Some(slug) = sub.strip_prefix("dir/").and_then(|s| s.strip_suffix('/')) {
            let f = section.folders.iter().find(|f| f.slug == slug)?;
            let eps: Vec<&Episode> = f.episodes.iter().collect();
            return Some(self.layout.episode_page(
                lang,
                sec,
                &f.title,
                Some((&f.playlist, f.id.as_deref())),
                &eps,
                "",
            ));
        }
        None
    }

    /// A page's language, section and the rest of its path (`podcast/x/`) from its path
    /// under the web root without `index.html` (`ru/trackers/podcast/x/`).
    fn locate<'a>(&self, rest: &'a str) -> Option<(&'static Lang, &Section, &'a str)> {
        let (li, rest) = lang_of(rest);
        let lang = &LANGS[li];
        // the section: the longest path in front (the root's, "", last)
        let section = self
            .catalog
            .sections
            .iter()
            .filter(|s| rest.starts_with(s.path.as_str()))
            .max_by_key(|s| s.path.len())?;
        Some((lang, section, &rest[section.path.len()..]))
    }

    /// The list of tracks at an address of the site (`/trackers/dir/x/`, no language in it):
    /// its section, `folders` or `podcasts`, its slug.
    pub fn list_at(&self, address: &str) -> Option<(&Section, &'static str, &str)> {
        let (_, section, sub) = self.locate(address.strip_prefix('/')?)?;
        let (what, slug) = [("dir/", "folders"), ("podcast/", "podcasts")]
            .into_iter()
            .find_map(|(at, what)| Some((what, sub.strip_prefix(at)?.strip_suffix('/')?)))?;
        self.list(&section.id, what, slug)
    }

    /// The same by its section, what it is and its slug, if there is one.
    pub fn list(
        &self,
        section: &str,
        what: &str,
        slug: &str,
    ) -> Option<(&Section, &'static str, &str)> {
        let s = self.catalog.sections.iter().find(|s| s.id == section)?;
        match what {
            "folders" => {
                let f = s.folders.iter().find(|f| f.slug == slug)?;
                Some((s, "folders", &f.slug))
            }
            "podcasts" => {
                let p = s.podcasts.iter().find(|p| p.slug == slug)?;
                Some((s, "podcasts", &p.slug))
            }
            _ => None,
        }
    }

    /// Whether a list has the file; its title.
    pub fn list_has(
        &self,
        section: &Section,
        what: &str,
        slug: &str,
        path: &str,
    ) -> Option<String> {
        if what == "podcasts" {
            let p = section.podcasts.iter().find(|p| p.slug == slug)?;
            let title = p.name.clone().unwrap_or_default();
            p.episodes.iter().any(|e| e == path).then_some(title)
        } else {
            let f = section.folders.iter().find(|f| f.slug == slug)?;
            (f.episodes.iter().any(|e| e.path == path)).then(|| f.title.clone())
        }
    }

    /// The section a search page is in (`ru/audius/search/` — the page's path under the
    /// web root up to `search/`, the words after it left out) and that page's language,
    /// if the section has a search (`Section::search`).
    pub fn search_section(&self, path: &str) -> Option<(&Section, &'static str)> {
        let (lang, section, sub) = self.locate(path)?;
        (section.search && sub == "search/").then_some((section, lang.code))
    }

    /// A search's results page (`path` as for [`Self::search_section`]): the form with
    /// `term` in it, the episodes found (none: "nothing found"), no playlist.
    pub fn search_page(&self, path: &str, term: &str, found: &[Episode]) -> Option<String> {
        let (lang, section, sub) = self.locate(path)?;
        if !section.search || sub != "search/" {
            return None;
        }
        let sec = Sec {
            id: &section.id,
            path: &section.path,
        };
        let mut above = search_form(lang, &section.path, term);
        if found.is_empty() {
            let _ = write!(above, "<p>{}</p>", esc(lang.search[2]));
        }
        let eps: Vec<&Episode> = found.iter().collect();
        let title = format!("{}: {term}", lang.search[0]);
        Some(
            self.layout
                .episode_page(lang, sec, &title, None, &eps, &above),
        )
    }

    /// `true` (the site application): the section switcher is drawn by the page's script
    /// from `/auth/me` (who sees which section), the page has only the current one:
    /// opening, closing, hiding a section changes no page; the player takes its download
    /// settings from `/auth/player`, quasar-sink's signed links from `/auth/link`.
    pub fn drawn_switcher(&mut self, on: bool) {
        self.layout.drawn_switcher = on;
        // and the player's download settings from it too (the admin pages, "Player"): a
        // change needs no page written
        if on && self.layout.player.contains_key("engine") {
            self.layout
                .player
                .insert("buffering".into(), "/auth/player".into());
            // quasar-sink downloads a closed section's file by a link the application signs
            self.layout
                .player
                .insert("signer".into(), "/auth/link".into());
            // a track refused and its page gone too (the section closed to the visitor):
            // the player closes and goes home
            self.layout.player.insert("home".into(), "/".into());
        }
    }

    /// What a user has of their own, the favourites and the history: the lists' stars, their pages
    /// (`MINE`) with those pages' script's address. Only with the site application: it keeps them.
    pub fn mine(&mut self, script: &str) -> Result<()> {
        let banners = MINE
            .iter()
            .map(|(.., line)| Layout::banner(&["QUASAR".to_owned(), (*line).to_owned()]))
            .collect::<Result<_>>()?;
        self.layout.mine = Some((script_tag(script), banners));
        Ok(())
    }

    /// A file by its lasting id, with its folder.
    pub fn track(&self, id: &str) -> Option<(&Folder, &Episode)> {
        let &(s, f, e) = self.tracks.get(&lasting_key(id)?)?;
        let folder = &self.catalog.sections[s as usize].folders[f as usize];
        Some((folder, &folder.episodes[e as usize]))
    }

    /// A folder by its lasting id, in every section it is in, the switcher's order.
    pub fn folder(&self, id: &str) -> impl Iterator<Item = (&Section, &Folder)> {
        let at = lasting_key(id).and_then(|k| self.folders.get(&k));
        at.into_iter().flatten().map(|&(s, f)| {
            let section = &self.catalog.sections[s as usize];
            (section, &section.folders[f as usize])
        })
    }

    fn episode(&self, path: &str) -> Option<&Episode> {
        let &(s, f, e) = self.episodes.get(path)?;
        Some(&self.catalog.sections[s].folders[f].episodes[e])
    }

    /// A section's index: its podcasts (if it has them) and folders.
    fn index_page(&self, lang: &Lang, section: &Section) -> String {
        let layout = &self.layout;
        let sec = Sec {
            id: &section.id,
            path: &section.path,
        };
        let at = sec.path;
        let count: usize = section.folders.iter().map(|f| f.episodes.len()).sum();
        // The playlist of all episodes shares the row with the language switcher.
        let mut body = String::new();
        let _ = write!(
            body,
            r#"<div class="navrow"><p class="lead">♫ <a href="/{}" download>{}</a> <span class="meta">({count})</span></p><!--nav--></div>"#,
            esc(&section.all_playlist),
            esc(lang.all_playlist),
        );
        // a section without podcasts (trackers) lists only its folders
        if !section.podcasts.is_empty() {
            let counts = section.podcasts.iter().map(|p| p.episodes.len());
            let _ = write!(body, "<h2>{}</h2>{}", esc(lang.podcasts), list_open(counts));
            for p in &section.podcasts {
                let name = p.name.as_deref().unwrap_or(lang.no_podcast);
                let href = format!("/{at}podcast/{}/", p.slug);
                list_row(&mut body, &href, name, p.episodes.len(), &p.playlist, None);
            }
            body.push_str("</ul>");
        }
        if section.search {
            let _ = write!(body, "<h2>{}</h2>", esc(lang.search[0]));
            body.push_str(&search_form(lang, at, ""));
        }
        // folders without a group under "Folders" first, then each group under its own
        // heading, in the order the groups first come
        let mut groups: Vec<Option<&str>> = Vec::new();
        for f in &section.folders {
            let g = f.group.as_deref();
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        groups.sort_by_key(|g| g.is_some());
        for g in groups {
            let heading = match g {
                None => lang.folders,
                Some(g) => lang
                    .groups
                    .iter()
                    .find(|(k, _)| *k == g)
                    .map_or(g, |(_, h)| *h),
            };
            let folders = || section.folders.iter().filter(|f| f.group.as_deref() == g);
            let counts = folders().map(|f| f.episodes.len());
            let _ = write!(
                body,
                "<h2>{}</h2>{}",
                esc(&heading.to_uppercase()),
                list_open(counts)
            );
            for p in folders() {
                let href = format!("/{at}dir/{}/", p.slug);
                let id = p.id.as_deref();
                list_row(
                    &mut body,
                    &href,
                    &p.title,
                    p.episodes.len(),
                    &p.playlist,
                    id,
                );
            }
            body.push_str("</ul>");
        }
        body.push_str(&layout.keynav);
        let keynav = serde_json::json!({ "items": "ul li > a:first-child" });
        layout.page(
            lang,
            sec,
            &layout.title(sec.id),
            &body,
            &[("KeyNav", keynav)],
        )
    }
}

/// The error pages: `errors/<lang>/<code>.html` for every code of `ERROR_CODES` in every
/// language (`lang` the code of `<html lang>`, as the language cookie keeps it). The code
/// is the banner; no scripts, so a page works whatever went wrong.
pub fn error_pages() -> Result<Vec<(String, String)>> {
    let fonts = crate::fonts::stylesheet_url();
    let css = &crate::assets::assets().css.url;
    let crate::icon::Urls { favicon, .. } = crate::icon::urls();
    let mut pages = Vec::new();
    for code in ERROR_CODES {
        let banner = Layout::banner(&[code.to_string()])?;
        for lang in &LANGS {
            let i = ERROR_CODES.iter().position(|c| *c == code).unwrap_or(0);
            let (title, text) = lang.errors.1[i];
            let page = format!(
                r#"<!doctype html>
<html lang="{lang_code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow, noarchive, nosnippet, noimageindex">
<title>{code} {title}</title>
<link rel="stylesheet" href="{fonts}">
<link rel="icon" href="{favicon}" sizes="16x16 32x32 48x48">
<link rel="stylesheet" href="{css}">
</head>
<body>
<main class="err">
{banner}<h2>{title}</h2>
<p>{text}</p>
<p class="home"><a href="/"><span class="arr tri tri-h">◀</span> {back}</a></p>
</main>
</body>
</html>
"#,
                lang_code = lang.code,
                title = esc(title),
                text = esc(text),
                back = esc(lang.errors.0.trim_start_matches("◄ ")),
            );
            pages.push((format!("errors/{}/{code}.html", lang.code), page));
        }
    }
    Ok(pages)
}

/// The directory of a language's pages: "" (the main one) or "ru/".
/// A path's language (its index in `LANGS`: by its directory, "ru/", else the main one at
/// the root) and the rest of it.
fn lang_of(path: &str) -> (usize, &str) {
    LANGS
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, l)| path.strip_prefix(&lang_dir(l)).map(|r| (i, r)))
        .unwrap_or((0, path))
}

fn lang_dir(lang: &Lang) -> String {
    let dir = lang.prefix.trim_start_matches('/');
    if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    }
}

/// The start of an index list: its column of counts as wide as the longest of them.
fn list_open(counts: impl Iterator<Item = usize>) -> String {
    let w = counts.max().unwrap_or(0).to_string().len();
    format!(r#"<ul style="--w-n:{w}ch">"#)
}

/// An episode's columns in a list, in their order.
pub const COLUMNS: [&str; 4] = ["date", "dur", "col", "size"];

/// An episode's line in a list: what the page, the player and the favourites' page
/// (web/mine) show of it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Row {
    /// The lasting id; none yet: it cannot be marked.
    pub id: Option<String>,
    /// The file's address, its path on the site, its name.
    pub href: String,
    pub path: String,
    pub file: String,
    pub title: String,
    pub artist: String,
    pub podcast: String,
    /// Bytes; 0: not known.
    pub size: u64,
    /// Seconds.
    pub duration: Option<u64>,
    /// The player's line about the format.
    pub format: String,
    /// A picture of the site's for a file without its own (Audius's tracks).
    pub cover: Option<String>,
    /// [`COLUMNS`], unpadded, empty where there is nothing to say: date, duration (up to
    /// 9:59:59), bitrate (`192k`; for VBR the average; a module: its format; FLAC: `24/96`;
    /// DSD: `DSD128`), size (up to 999 MB; under 1 MB in KB).
    pub columns: [String; 4],
}

impl Row {
    pub fn of(ep: &Episode) -> Self {
        Self {
            id: ep.id.clone(),
            href: media_url(ep),
            path: ep.path.clone(),
            file: ep.path.rsplit('/').next().unwrap_or(&ep.path).to_owned(),
            title: ep.title.clone(),
            artist: ep.artist.clone().unwrap_or_default(),
            podcast: ep.podcast.clone().unwrap_or_default(),
            size: ep.size,
            duration: ep.duration_secs,
            format: format_line(ep),
            cover: ep.cover.as_deref().map(|c| format!("/{}", encode_path(c))),
            columns: [
                ep.date.as_deref().map(crate::show_date).unwrap_or_default(),
                ep.duration_secs.map(duration).unwrap_or_default(),
                match (&ep.audio, &ep.module, &ep.lossless) {
                    (Some(a), _, _) => format!("{}k", a.bitrate_kbps),
                    (None, Some(m), _) => format_column(m),
                    (None, None, Some(l)) => lossless_column(l),
                    (None, None, None) => ep.stream.as_ref().map(stream_column).unwrap_or_default(),
                },
                if ep.size == 0 {
                    String::new()
                } else if ep.size < 1_000_000 {
                    format!("{} KB", ((ep.size + 500) / 1000).clamp(1, 999))
                } else {
                    format!("{} MB", (ep.size + 500_000) / 1_000_000)
                },
            ],
        }
    }
}

/// The attribute with the lasting id of a file or a folder (what a star marks); one without
/// such an id yet has none.
fn lasting(kind: &str, id: Option<&str>) -> String {
    id.map(|id| format!(r#" data-{kind}="{}""#, esc(id)))
        .unwrap_or_default()
}

/// A row of the index: link, dots, episode count, playlist.
fn list_row(
    out: &mut String,
    href: &str,
    name: &str,
    n: usize,
    playlist: &str,
    folder: Option<&str>,
) {
    let _ = write!(
        out,
        r#"<li{}><a href="{}">{}</a><span class="dots"></span><span class="n">{n}</span><a class="m3u" href="/{}" download>[m3u]</a></li>"#,
        lasting("folder", folder),
        esc(href),
        esc(name),
        esc(playlist)
    );
}

/// A section's search box (`at`: the section's path; `term`: the words searched for):
/// the page of the words is `/<at>search/<words>/`, made by `site.js` (a form would put
/// them in a query; none of the site's addresses has one); characters a path cannot have
/// plainly (slashes, `% # ? ;` and dots) become spaces.
fn search_form(lang: &Lang, at: &str, term: &str) -> String {
    format!(
        r#"<form class="search" data-at="/{at}search/"><span class="brk">[</span><input name="q" value="{term}" maxlength="100" autocomplete="off" spellcheck="false" aria-label="{label}"><span class="brk">]</span> <button class="lf-btn">[{find}]</button></form>"#,
        at = esc(at),
        term = esc(term),
        label = esc(lang.search[0]),
        find = esc(lang.search[1]),
    )
}

/// The catalog's build time, right under the version: UTC in the page (shown as is
/// without JS), turned into the browser's local time by `site.js`, in the same
/// `DD.MM.YYYY` as the episode dates. Nothing for an unknown time (0).
fn built_time(unix: u64) -> String {
    if unix == 0 {
        return String::new();
    }
    let (y, m, d) = qlog::civil_date(unix / 86_400);
    let (h, min) = (unix % 86_400 / 3600, unix % 3600 / 60);
    format!(
        "<time class=\"built\" datetime=\"{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:00Z\">\
         {d:02}.{m:02}.{y:04} {h:02}:{min:02} UTC</time>"
    )
}

/// `rev <commit>` in the footer: a link to the commit when it is a clean one.
fn version() -> String {
    match crate::commit_url(crate::COMMIT) {
        Some(url) => format!(r#"<a href="{}">{}</a>"#, esc(&url), esc(crate::COMMIT)),
        None => esc(crate::COMMIT),
    }
}

/// The parts every page shares, whatever its language.
struct Layout {
    /// Each section's banner (`Layout::banner`), by section id.
    banners: Vec<(String, String)>,
    /// The sections the site has, for the switcher (one: no switcher) and the titles.
    sections: Vec<SecLook>,
    gopher: String,
    textplayer: String,
    keynav: String,
    localfiles: String,
    /// When the catalog was built (`built_time`), after the version in the footer.
    built: String,
    /// The player's options for the whole site (`engine`, `plugins`, `buffering`), added
    /// to each page's own in `TextPlayer.attach` and `LocalFiles.attach`.
    player: serde_json::Map<String, serde_json::Value>,
    /// The switcher drawn by the account script alone (`Renderer::drawn_switcher`).
    drawn_switcher: bool,
    /// The documentation's banner (`docs_page`).
    docs_banner: String,
    /// The user's own pages: their script's tag, each one's banner (`Renderer::mine`).
    mine: Option<(String, Vec<String>)>,
}

impl Layout {
    fn new(gopher: &Server) -> Result<Self> {
        Ok(Self {
            banners: Vec::new(),
            sections: Vec::new(),
            // 70 is the default port of gopher:// URLs: leave it out of the link
            gopher: match gopher.port {
                70 => format!("gopher://{}/", esc(&gopher.host)),
                port => format!("gopher://{}:{port}/", esc(&gopher.host)),
            },
            textplayer: script_tag(&crate::assets::assets().textplayer.url),
            keynav: script_tag(&crate::assets::assets().keynav.url),
            localfiles: script_tag(&crate::assets::assets().localfiles.url),
            built: String::new(),
            player: serde_json::Map::new(),
            drawn_switcher: false,
            docs_banner: Self::banner(&["QUASAR".to_owned(), "DOCS".to_owned()])?,
            mine: None,
        })
    }

    /// The sections of the catalog: their labels, titles and banners.
    fn set_sections(&mut self, sections: &[Section]) -> Result<()> {
        self.sections = sections
            .iter()
            .map(|s| SecLook {
                id: s.id.clone(),
                path: s.path.clone(),
                label: s.label.clone(),
                open: s.public(),
                title: s.banner.join(" "),
            })
            .collect();
        self.banners = sections
            .iter()
            .map(|s| Self::banner(&s.banner).map(|b| (s.id.clone(), b)))
            .collect::<Result<_>>()?;
        Ok(())
    }

    /// A section's title (its banner's lines), by id.
    fn title(&self, id: &str) -> String {
        self.sections
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.title.clone())
            .unwrap_or_default()
    }

    /// A section's banner: its two lines in the pixel font, colored.
    fn banner(lines: &[String]) -> Result<String> {
        let mut banner = format!(r#"<h1 class="sr">{}</h1>"#, esc(&lines.join(" ")));
        banner.push_str("\n<div class=\"banners\">\n");
        for text in lines {
            let bm = banner::bitmap(text)?;
            let width = 2 * bm.first().map_or(0, Vec::len);
            let (fill, ol) = (banner::fill_layer(&bm), banner::outline_layer(&bm));
            let _ = writeln!(
                banner,
                r#"<div class="banner" style="--w:{width}"><pre class="ol ol2" aria-hidden="true">{ol}</pre><pre class="ol ol1" aria-hidden="true">{ol}</pre><pre class="fill" aria-hidden="true">{fill}</pre></div>"#
            );
        }
        banner.push_str("</div>\n");
        Ok(banner)
    }

    /// The section switcher under the banner (`MP3 | TRACKER`): to the other sections'
    /// index. The open sections and this one; the account script redraws it with the
    /// sections the visitor may see (`data-cur`). Hidden with a single section. Drawn by
    /// the script alone (`drawn_switcher`): only this one in the page, unseen (`pending`)
    /// but taking its line.
    fn switcher(&self, sec: Sec) -> String {
        let shown: Vec<&SecLook> = self
            .sections
            .iter()
            .filter(|s| (s.open && !self.drawn_switcher) || s.id == sec.id)
            // of no section (the favourites): any one, only to keep the line
            .chain(self.sections.iter().filter(|_| sec.id.is_empty()).take(1))
            .collect();
        // drawn by the script: its line is kept (unseen, only this section) until the
        // script fills it, so nothing under the banner moves when it does
        let pending = self.drawn_switcher && self.sections.len() > 1;
        let mut out = format!(
            r#"<nav class="sections{}" aria-label="Section" data-cur="{}"{}>"#,
            if pending { " pending" } else { "" },
            esc(sec.id),
            if shown.len() < 2 && !pending {
                " hidden"
            } else {
                ""
            }
        );
        if shown.len() < 2 && !pending {
            out.push_str("</nav>\n");
            return out;
        }
        for (i, s) in shown.into_iter().enumerate() {
            if i > 0 {
                out.push_str(r#"<span class="sep"> | </span>"#);
            }
            let (path, label) = (&s.path, esc(&s.label));
            if s.id == sec.id {
                let _ = write!(
                    out,
                    r#"<span class="cur" aria-current="true">{label}</span>"#
                );
            } else {
                let _ = write!(out, r#"<a href="/{}">{label}</a>"#, esc(path));
            }
        }
        out.push_str("</nav>\n");
        out
    }

    /// A whole page of section `sec`. Its URL is the same in every language: the language
    /// switcher sets the language cookie and loads it again (`/lang/<code>` without
    /// scripts: the web server sets the cookie and comes back to the page it came from).
    fn page(
        &self,
        lang: &Lang,
        sec: Sec,
        title: &str,
        body: &str,
        attach: &[(&str, serde_json::Value)],
    ) -> String {
        let banner = self
            .banners
            .iter()
            .find(|(id, _)| *id == sec.id)
            .map_or("", |(_, b)| b.as_str());
        let top = format!("{banner}{}", self.switcher(sec));
        self.shell(lang, title, &top, body, attach, lang.keys)
    }

    /// A whole page: `top` (the banner and what goes under it), `body` (its nav row's
    /// `<!--nav-->` gets the account buttons and the languages), the footer with `keys`.
    fn shell(
        &self,
        lang: &Lang,
        title: &str,
        top: &str,
        body: &str,
        attach: &[(&str, serde_json::Value)],
        keys: &str,
    ) -> String {
        // the account buttons (drawn by `account_script` when sign-in is there), languages
        let mut switch = String::from(
            r#"<span class="navr"><span class="acct" id="acct" hidden></span><nav class="lang" aria-label="Language">"#,
        );
        for (i, l) in LANGS.iter().enumerate() {
            if i > 0 {
                switch.push_str(r#"<span class="sep"> | </span>"#);
            }
            if l.code == lang.code {
                let _ = write!(
                    switch,
                    r#"<span class="cur" aria-current="true">{}</span>"#,
                    l.label
                );
            } else {
                let _ = write!(
                    switch,
                    r#"<a href="/lang/{}" hreflang="{}" lang="{}">{}</a>"#,
                    l.code, l.code, l.code, l.label
                );
            }
        }
        switch.push_str("</nav></span>");
        let data = page_data(lang, attach, self.mine.is_some());
        let site = &crate::assets::assets().site.url;
        let fonts = crate::fonts::stylesheet_url();
        let css = &crate::assets::assets().css.url;
        let crate::icon::Urls {
            favicon,
            icon_192,
            apple_touch,
        } = crate::icon::urls();
        // The nav row under the banner: "◄ all podcasts" (sub-pages) left, languages right.
        let body = body.replacen("<!--nav-->", &switch, 1);
        // Rows with a right column: keys | rev, Gopher | "catalog built", players | the time.
        let (label, time) = if self.built.is_empty() {
            (String::new(), String::new())
        } else {
            (
                format!("<span class=\"ver\">{}</span>", esc(lang.built)),
                format!("<span class=\"ver\">{}</span>", self.built),
            )
        };
        let footer = format!(
            "<footer><div class=\"frow\"><span class=\"keys\">{}</span>\
             <span class=\"ver\"><a href=\"/docs/\">{}</a> · rev {}</span></div>\n\
             <div class=\"frow\"><span>░▒▓ {}: {} ▓▒░</span>{label}</div>\n\
             <div class=\"frow\"><span>&gt; {}<span class=\"blink\">█</span></span>{time}</div></footer>",
            esc(keys),
            esc(lang.docs[3]),
            version(),
            esc(lang.gopher),
            self.gopher,
            esc(lang.players)
        );
        format!(
            r#"<!doctype html>
<html lang="{code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow, noarchive, nosnippet, noimageindex">
<title>{title}</title>
<script src="{site}"></script>
<link rel="stylesheet" href="{fonts}">
<link rel="icon" href="{favicon}" sizes="16x16 32x32 48x48">
<link rel="icon" type="image/png" href="{icon_192}" sizes="192x192">
<link rel="apple-touch-icon" href="{apple_touch}">
<link rel="stylesheet" href="{css}">
</head>
<body>
{data}
<main>
{top}{body}
{footer}
</main>
</body>
</html>
"#,
            code = lang.code,
            title = esc(title),
        )
    }

    /// A page of the documentation (`crate::docs`): its banner, the links back to the site
    /// and (but on the contents) to the contents, the page drawn from its Markdown.
    fn docs_page(&self, lang: &Lang, path: &str, doc: &crate::docs::Drawn) -> String {
        let [site, contents, name, _] = lang.docs;
        let mut nav = format!(r#"<a href="/">{}</a>"#, tri(&esc(site)));
        if !path.is_empty() {
            let _ = write!(
                nav,
                r#"<span class="sep"> · </span><a href="/docs/">{}</a>"#,
                esc(contents)
            );
        }
        let body = format!(
            r#"<div class="navrow"><p class="nav">{nav}</p><!--nav--></div><article class="doc">{}</article>"#,
            doc.html
        );
        let title = format!("{} — {name}", doc.title);
        self.shell(lang, &title, &self.docs_banner, &body, &[], "")
    }

    /// The player's options: its help in the page's language (the same code as `<html
    /// lang>`), the site's icon as the artwork of the system's "now playing" (media keys),
    /// and the site's own (`player`).
    fn player_options(&self, lang: &Lang) -> serde_json::Map<String, serde_json::Value> {
        let mut o = serde_json::Map::new();
        o.insert("lang".into(), lang.code.into());
        o.insert("artwork".into(), crate::icon::urls().icon_192.into());
        o.extend(self.player.clone());
        o
    }

    /// A page of the user's own (`MINE`): the same for everyone, filled by its script
    /// (web/mine) with what the application says to whoever asks.
    fn my_page(&self, lang: &Lang, page: usize) -> Option<String> {
        let (script, banners) = self.mine.as_ref()?;
        let t = &lang.favourites;
        let titles = [t.title, t.recent];
        let mut body = format!(
            r#"<div class="navrow"><p class="nav"><a href="/">{}</a></p><!--nav--></div><p class="lead tabs">"#,
            tri(&esc(lang.back)),
        );
        for (i, (at, ..)) in MINE.iter().enumerate() {
            if i > 0 {
                body.push_str(r#"<span class="sep"> | </span>"#);
            }
            let _ = if i == page {
                write!(
                    body,
                    r#"<span class="cur" aria-current="page">{}</span>"#,
                    esc(titles[i])
                )
            } else {
                write!(body, r#"<a href="/{at}">{}</a>"#, esc(titles[i]))
            };
        }
        body.push_str(r#"</p><div id="mine"></div>"#);
        body.push_str(&self.textplayer);
        body.push_str(script);
        body.push_str(&self.keynav);
        let options = serde_json::json!({
            "root": "#mine", "view": MINE[page].1, "text": t, "player": self.player_options(lang),
        });
        let keynav = serde_json::json!({ "items": "#mine li a[href]", "back": "/" });
        let attach = [("Mine", options), ("KeyNav", keynav)];
        // in no section: the switcher shows none as the current one
        let top = format!(
            "{}{}",
            banners[page],
            self.switcher(Sec { id: "", path: "" })
        );
        let title = format!("{} — Quasar Radio", titles[page]);
        Some(self.shell(lang, &title, &top, &body, &attach, lang.keys))
    }

    /// The local section: a folder of the visitor's computer, listed and played in the
    /// browser (web/localfiles); the list is built there.
    fn local_page(&self, lang: &Lang, sec: Sec) -> Result<String> {
        let t = &lang.local;
        let text = serde_json::json!({
            "open": t.open, "reopen": t.reopen, "other": t.other, "reading": t.reading,
            "found": t.found, "none": t.none, "denied": t.denied,
        });
        let mut body = format!(
            r#"<div class="navrow"><p class="lead">♫ <button type="button" id="lf-pick" class="lf-btn">{}</button> <button type="button" id="lf-other" class="lf-btn" hidden>{}</button> <button type="button" id="lf-close" class="lf-btn" hidden>{}</button> <span class="meta" id="lf-status"></span></p><!--nav--></div><h2>{}</h2><p class="lf-note">{}</p><p class="lf-note">{}</p><ol class="episodes"></ol>"#,
            esc(t.open),
            esc(t.other),
            esc(t.close),
            esc(t.title),
            esc(t.note),
            esc(t.formats),
        );
        body.push_str(&self.textplayer);
        body.push_str(&self.localfiles);
        body.push_str(&self.keynav);
        let files = serde_json::json!({
            "list": "ol.episodes", "pick": "#lf-pick", "other": "#lf-other",
            "close": "#lf-close", "hints": ".lf-note", "status": "#lf-status",
            "text": text, "player": self.player_options(lang),
        });
        // the tracks and the folders' headers (keynav opens and closes those: → ←)
        let keynav = serde_json::json!({
            "items": "ol.episodes a[data-file], ol.episodes a.lf-dir", "back": "/",
        });
        let attach = [("LocalFiles", files), ("KeyNav", keynav)];
        Ok(self.page(lang, sec, &self.title(sec.id), &body, &attach))
    }

    /// A list of episodes played by the text-mode player.
    fn episode_page(
        &self,
        lang: &Lang,
        sec: Sec,
        title: &str,
        // its playlist, and the folder's lasting id (a podcast has none)
        playlist: Option<(&str, Option<&str>)>,
        episodes: &[&Episode],
        // under the heading, before the list (a search's form, its "nothing found")
        above: &str,
    ) -> String {
        let width = episodes.len().to_string().len();
        let home = format!("/{}", sec.path);
        // Each column is a span of its own (`m-date`, `m-dur`, `m-col`, `m-size`), as wide as
        // the column's longest value in the list (`--w-*`, below): a missing value keeps its
        // place, so the columns line up; a column nobody has a value in is left out (modules
        // have no dates, radio stations neither a length nor a size), and the names and their
        // dots run on up to the next one. A phone shows only the last two.
        let rows: Vec<Row> = episodes.iter().map(|e| Row::of(e)).collect();
        let columns: Vec<(usize, &str, usize)> = COLUMNS
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                let longest = rows.iter().map(|r| r.columns[i].chars().count()).max();
                (i, name, longest.unwrap_or(0))
            })
            .filter(|(_, _, w)| *w > 0)
            .collect();
        let widths = columns
            .iter()
            .map(|(_, name, w)| format!("--w-{name}:{w}ch;"))
            .collect::<String>();
        let mut body = format!(
            r#"<div class="navrow"><p class="nav"><a href="{}">{}</a></p><!--nav--></div><h2>{}</h2>{above}"#,
            esc(&home),
            tri(&esc(lang.back)),
            esc(&title.to_uppercase()),
        );
        if let Some((playlist, folder)) = playlist {
            let _ = write!(
                body,
                r#"<p class="lead"{}>♫ <a href="/{}" download>{}</a> <span class="meta">({})</span></p>"#,
                lasting("folder", folder),
                esc(playlist),
                esc(lang.download),
                episodes.len()
            );
        }
        let _ = write!(body, r#"<ol class="episodes" style="{widths}">"#);
        for (i, row) in rows.iter().enumerate() {
            let artist = if row.artist.is_empty() {
                String::new()
            } else {
                format!(r#"<span class="artist">{} — </span>"#, esc(&row.artist))
            };
            let _ = write!(
                body,
                r#"<li><span class="num">{num:0width$}. </span><a href="{href}" title="{path}" data-file="{file}" data-title="{t}" data-artist="{a}" data-podcast="{prog}" data-date="{date}" data-size="{size}" data-duration="{secs}" data-format="{fmt}"{cover}{id}>{artist}{t}</a><span class="dots"></span><span class="meta">{meta}</span></li>"#,
                num = i + 1,
                href = esc(&row.href),
                path = esc(&row.path),
                file = esc(&row.file),
                t = esc(&row.title),
                a = esc(&row.artist),
                prog = esc(&row.podcast),
                date = esc(&row.columns[0]),
                size = row.size,
                secs = row.duration.map(|d| d.to_string()).unwrap_or_default(),
                fmt = esc(&row.format),
                cover = row
                    .cover
                    .as_deref()
                    .map(|c| format!(r#" data-cover="{}""#, esc(c)))
                    .unwrap_or_default(),
                id = lasting("track", row.id.as_deref()),
                meta = columns
                    .iter()
                    .map(|(i, c, _)| format!(
                        r#"<span class="m-{c}">{}</span>"#,
                        esc(&row.columns[*i])
                    ))
                    .collect::<String>(),
            );
        }
        body.push_str("</ol>");
        body.push_str(&self.textplayer);
        body.push_str(&self.keynav);
        let mut player = self.player_options(lang);
        player.insert("links".into(), "ol.episodes a[data-file]".into());
        let keynav = serde_json::json!({ "items": "ol.episodes a[data-file]", "back": home });
        let attach = [("TextPlayer", player.into()), ("KeyNav", keynav)];
        let full = format!("{title} — {}", self.title(sec.id));
        self.page(lang, sec, &full, &body, &attach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_data_is_safe_in_a_page() {
        let list = [crate::engine::Soundfont {
            file: "GeneralUser-GS.sf2".into(),
            title: "A \"B\" </script><!--".into(),
        }];
        assert_eq!(
            soundfonts_option(&list).to_string(),
            r#"[{"id":"GeneralUser-GS","name":"A \"B\" </script><!--","url":"/soundfonts/GeneralUser-GS.sf2"}]"#
        );
        assert_eq!(soundfonts_option(&[]).to_string(), "[]");
        let m = crate::engine::Milkdrop {
            script_url: "/player/milkviz.1.js".into(),
            wasm_url: "/player/milkviz.2.wasm".into(),
            list_url: "/player/milkdrop.3.txt".into(),
        };
        let js = plugins_option(&m).to_string();
        assert!(js.starts_with(r#"{"milkdrop":{"#), "{js}");
        assert!(js.contains(r#""presets":"/milkdrop/presets/""#), "{js}");
        assert!(
            js.contains(r#""first":"quasar/extoor + Claude - spectrum cubes glow.milk\t2""#),
            "{js}"
        );
        // in the page: no "<" at all, so nothing closes the data block or opens a comment
        let data = page_data(
            &LANGS[0],
            &[(
                "TextPlayer",
                serde_json::json!({ "soundfonts": soundfonts_option(&list) }),
            )],
            false,
        );
        let inner = data
            .strip_prefix(r#"<script type="application/json" id="page-data">"#)
            .and_then(|d| d.strip_suffix("</script>"))
            .unwrap();
        assert!(!inner.contains('<'), "{inner}");
        let v: serde_json::Value = serde_json::from_str(inner).unwrap();
        assert_eq!(
            v["attach"][0][1]["soundfonts"][0]["name"],
            "A \"B\" </script><!--"
        );
    }

    #[test]
    fn gopher_link_port() {
        let link = |port| {
            let server = Server {
                host: "example.org".into(),
                port,
            };
            Layout::new(&server).map(|l| l.gopher)
        };
        assert_eq!(link(70).unwrap(), "gopher://example.org/");
        assert_eq!(link(7070).unwrap(), "gopher://example.org:7070/");
    }

    #[test]
    fn player_language_follows_the_page() {
        let layout = Layout::new(&Server {
            host: "example.org".into(),
            port: 70,
        })
        .unwrap();
        for l in &LANGS {
            let page = layout.episode_page(l, MP3, "x", Some(("playlists/x.m3u8", None)), &[], "");
            assert!(page.contains(&format!(r#"<html lang="{}">"#, l.code)));
            only_script_files(&page);
            assert!(
                page.contains(&format!(r#""lang":"{}""#, l.code)),
                "{}",
                l.code
            );
            // and the player has its help in that language: the keys', About, the debug
            // panel's and the analyzer modes' (HELP, ABOUT, DEBUG and VIZ_HELP in textplayer.js)
            assert_eq!(
                crate::assets::TEXTPLAYER_JS
                    .matches(&format!("\n    {}: {{\n      title:", l.code))
                    .count(),
                4,
                "textplayer.js lacks its help, About, debug or its analyzer help in {}",
                l.code
            );
        }
    }

    /// A closed section: its pages with everyone's, not in the other pages' switcher (the
    /// account script adds it), in its own; not in Gopher, its playlists neither. Drawn by
    /// the script alone: no page shows another section.
    #[test]
    fn closed_sections() {
        let server = Server {
            host: "example.org".into(),
            port: 70,
        };
        let mut defs = podscan::catalog::presets();
        defs[1].access = podscan::catalog::Access::Users;
        let sections: Vec<Section> = defs[..3]
            .iter()
            .map(|d| Section {
                id: d.id.clone(),
                label: d.label.clone(),
                banner: d.banner.clone(),
                local: d.local,
                path: d.path.clone(),
                all_playlist: format!("playlists/{}all.m3u8", d.path),
                folders: Vec::new(),
                podcasts: Vec::new(),
                access: d.access,
                visible: d.visible,
                search: false,
            })
            .collect();
        let catalog = Catalog {
            format_version: podscan::catalog::FORMAT_VERSION,
            generated_at: 0,
            base_url: "http://x".into(),
            sections,
        };
        let mut r = Renderer::new(catalog.clone(), &server, None).unwrap();
        let paths = r.paths();
        for p in [
            "index.html",
            "trackers/index.html",
            "ru/trackers/index.html",
        ] {
            assert!(paths.iter().any(|x| x == p), "{p}");
        }
        let root = r.render("index.html").unwrap();
        assert!(root.contains(r#">ZX</a>"#) && !root.contains(">TRACKER<"));
        assert!(root.contains(r#"data-cur="mp3""#));
        let own = r.render("trackers/index.html").unwrap();
        assert!(own.contains(r#"<span class="cur" aria-current="true">TRACKER</span>"#));
        let s = crate::site::Settings {
            build: "build".into(),
            server: server.clone(),
            scan: None,
            engine: None,
            soundfonts: Vec::new(),
            mine: None,
            milkdrop: None,
            app: true,
        };
        let menus = crate::site::gopher_files(&catalog, &s).unwrap();
        assert!(
            menus
                .iter()
                .all(|(p, t)| !p.contains("trackers/") && !t.contains("TRACKER"))
        );
        assert!(menus.iter().any(|(p, _)| p == "playlists/zx/all.m3u"));
        // gopherd's list of the files it may send is there (empty: no folders here)
        assert!(
            menus
                .iter()
                .any(|(p, t)| p == crate::site::GOPHER_FILES && t.is_empty())
        );
        // drawn by the script: the page has only its own section, unseen but in its line
        // (nothing moves when the script fills it)
        r.drawn_switcher(true);
        let root = r.render("index.html").unwrap();
        assert!(!root.contains(r#">ZX</a>"#));
        assert!(
            root.contains(r#"<nav class="sections pending" aria-label="Section" data-cur="mp3">"#)
        );
        assert!(root.contains(r#"aria-current="true">MP3</span>"#));
    }

    /// A section with a search (Audius's): its folders under their groups' headings, the
    /// search box; a search's page drawn when asked for; no size column without sizes.
    #[test]
    fn groups_and_search() {
        let server = Server {
            host: "example.org".into(),
            port: 70,
        };
        let ep = |id: &str| Episode {
            title: format!("T{id}"),
            artist: Some("A".into()),
            album: None,
            podcast: None,
            duration_secs: Some(60),
            date: None,
            audio: None,
            module: None,
            lossless: None,
            stream: None,
            size: 0,
            url: String::new(),
            path: format!("lib/audius/{id}.mp3"),
            tagged: true,
            cover: Some(format!("lib/audius/{id}.jpg")),
            added: None,
            id: None,
            print: None,
        };
        let folder = |slug: &str, group: Option<&str>| podscan::catalog::Folder {
            slug: slug.into(),
            title: slug.to_uppercase(),
            dir: slug.into(),
            playlist: format!("playlists/au/dir/{slug}.m3u8"),
            total_duration_secs: 60,
            episodes: vec![ep(slug)],
            group: group.map(str::to_owned),
            id: None,
        };
        let defs = podscan::catalog::presets();
        let mut root = Section {
            id: defs[0].id.clone(),
            label: defs[0].label.clone(),
            banner: defs[0].banner.clone(),
            local: false,
            path: String::new(),
            all_playlist: "playlists/all.m3u8".into(),
            folders: vec![folder("plain", None)],
            podcasts: Vec::new(),
            access: defs[0].access,
            visible: true,
            search: false,
        };
        let au = Section {
            id: "au".into(),
            label: "AU".into(),
            banner: ["AU".into(), "X".into()],
            path: "au/".into(),
            all_playlist: "playlists/au/all.m3u8".into(),
            folders: vec![
                folder("g1", Some("genres")),
                folder("c1", Some("charts")),
                folder("g2", Some("genres")),
                folder("x1", Some("other")),
            ],
            search: true,
            ..root.clone()
        };
        root.folders[0].episodes[0].size = 2_000_000;
        let catalog = Catalog {
            format_version: podscan::catalog::FORMAT_VERSION,
            generated_at: 0,
            base_url: "http://x".into(),
            sections: vec![root, au],
        };
        let r = Renderer::new(catalog, &server, None).unwrap();
        let page = r.render("ru/au/index.html").unwrap();
        let at = |t: &str| page.find(t).unwrap_or_else(|| panic!("{t}"));
        // the groups in the order they first come, each folder under its own
        assert!(at("<h2>ПОИСК</h2>") < at("<h2>ЖАНРЫ</h2>"));
        assert!(at("<h2>ЖАНРЫ</h2>") < at(">G1<") && at(">G2<") < at("<h2>ЧАРТЫ</h2>"));
        assert!(at("<h2>ЧАРТЫ</h2>") < at(">C1<") && at(">C1<") < at("<h2>OTHER</h2>"));
        assert!(page.contains(r#"data-at="/au/search/""#));
        // a section without a search has none, its folders under "Folders"
        let plain = r.render("index.html").unwrap();
        assert!(!plain.contains("form class=\"search\"") && plain.contains("<h2>FOLDERS</h2>"));
        // sizes: a column only on a page that knows them
        let with = r.render("dir/plain/index.html").unwrap();
        assert!(with.contains(r#"<span class="m-size">2 MB</span>"#));
        let without = r.render("au/dir/g1/index.html").unwrap();
        assert!(!without.contains("m-size"));
        // each column as wide as its longest value, one nobody has a value in left out
        assert!(with.contains(r#"style="--w-dur:7ch;--w-size:4ch;""#));
        assert!(!with.contains("m-date") && !with.contains("m-col"));
        // the counts of each list of folders: by its own longest
        assert!(plain.contains(r#"<ul style="--w-n:1ch">"#));
        assert_eq!(
            list_open([7, 291, 12].into_iter()),
            r#"<ul style="--w-n:3ch">"#
        );
        assert!(without.contains(r#" data-cover="/lib/audius/g1.jpg""#));
        // the search's page: in the section's language, only where there is a search
        assert_eq!(
            r.search_section("ru/au/search/")
                .map(|(s, l)| (s.id.as_str(), l)),
            Some(("au", "ru"))
        );
        assert!(r.search_section("search/").is_none());
        let found = r.search_page("au/search/", "a <b>", &[ep("z")]).unwrap();
        assert!(found.contains("SEARCH: A &lt;B&gt;") && found.contains(r#"value="a &lt;b&gt;""#));
        assert!(found.contains(r#"href="/lib/audius/z.mp3""#) && !found.contains("download>"));
        let none = r.search_page("au/search/", "q", &[]).unwrap();
        assert!(none.contains("<p>Nothing found.</p>"));
    }

    #[test]
    fn local_page() {
        let mut layout = Layout::new(&Server {
            host: "example.org".into(),
            port: 70,
        })
        .unwrap();
        let defs = podscan::catalog::presets();
        let sections: Vec<Section> = [&defs[0], &defs[3]]
            .into_iter()
            .map(|d| Section {
                id: d.id.clone(),
                label: d.label.clone(),
                banner: d.banner.clone(),
                local: d.local,
                path: d.path.clone(),
                all_playlist: String::new(),
                folders: Vec::new(),
                podcasts: Vec::new(),
                access: d.access,
                visible: d.visible,
                search: false,
            })
            .collect();
        layout.set_sections(&sections).unwrap();
        let local = Sec {
            id: "local",
            path: "local/",
        };
        for l in &LANGS {
            let page = layout.local_page(l, local).unwrap();
            // its banner, the switcher showing it, the list built by LocalFiles
            assert!(
                page.contains(r#"<h1 class="sr">LOCAL MUSIC</h1>"#),
                "{}",
                l.code
            );
            assert!(page.contains(r#"<span class="cur" aria-current="true">LOCAL</span>"#));
            assert!(page.contains(r#"<ol class="episodes"></ol>"#));
            assert!(page.contains(r##""attach":[["LocalFiles",{"close":"#lf-close","##));
            assert!(page.contains(&format!(r#""lang":"{}""#, l.code)));
            assert!(page.contains(&esc(l.local.open)));
            assert!(page.contains(".pt3, .ts"), "the formats, {}", l.code);
            only_script_files(&page);
        }
        // the language switcher stays on the same URL: only the cookie changes
        let page = layout.local_page(&LANGS[2], local).unwrap();
        assert!(page.contains(r#"href="/lang/uk""#) && page.contains(r#"href="/lang/en""#));
    }

    /// The ids a star marks, the favourites' page in every language, a file found by its id.
    #[test]
    fn favourites() {
        let (track, folder) = (
            "01a2b325-9fef-77cc-ace5-502d71b985e2",
            "01a2b325-9fef-77cc-ace5-502d71b985e3",
        );
        let episode = |path: &str, id: Option<&str>| serde_json::json!({"title": "<t>", "size": 1, "path": path, "url": "", "tagged": true, "id": id});
        let catalog: Catalog = serde_json::from_value(serde_json::json!({
            "format_version": 5, "generated_at": 0, "base_url": "",
            "sections": [{"id": "mp3", "label": "MP3", "banner": ["A", "B"], "path": "",
                "all_playlist": "", "podcasts": [],
                "folders": [{"slug": "f", "title": "F", "dir": "f", "playlist": "p", "id": folder,
                    "total_duration_secs": 0,
                    "episodes": [episode("media/f/a.mp3", Some(track)), episode("media/f/b.mp3", None)]}]}]
        }))
        .unwrap();
        let server = Server {
            host: "example.org".into(),
            port: 70,
        };
        let mut r = Renderer::new(catalog, &server, None).unwrap();
        // the site has none until it is given the page's script
        assert!(!r.paths().iter().any(|p| p.contains("favourites/")));
        assert!(r.render("favourites/index.html").is_none());
        r.mine("/player/mine.1.js").unwrap();
        for l in &LANGS {
            assert!(
                r.paths()
                    .contains(&format!("{}recent/index.html", lang_dir(l)))
            );
            let path = format!("{}favourites/index.html", lang_dir(l));
            assert!(r.paths().contains(&path));
            let page = r.render(&path).unwrap();
            assert!(page.contains(r#"<script src="/player/mine.1.js"></script>"#));
            assert!(page.contains(&format!(r#""title":"{}""#, l.favourites.title)));
            // of no section: its switcher keeps the line, says no current one
            assert!(page.contains(r#"data-cur="""#));
            only_script_files(&page);
        }
        let list = r.render("dir/f/index.html").unwrap();
        assert_eq!(list.matches("data-track=").count(), 1);
        assert!(list.contains(&format!(r#" data-track="{track}">"#)));
        assert!(list.contains(&format!(r#"<p class="lead" data-folder="{folder}">"#)));
        let index = r.render("index.html").unwrap();
        assert!(index.contains(&format!(r#"<li data-folder="{folder}">"#)));
        let (f, e) = r.track(track).unwrap();
        assert_eq!((f.slug.as_str(), e.path.as_str()), ("f", "media/f/a.mp3"));
        assert_eq!(r.folder(folder).count(), 1);
        let (s, what, slug) = r.list_at("/dir/f/").unwrap();
        assert_eq!((s.id.as_str(), what, slug), ("mp3", "folders", "f"));
        assert_eq!(
            r.list_has(s, what, slug, "media/f/b.mp3").as_deref(),
            Some("F")
        );
        assert!(r.list_has(s, what, slug, "media/f/c.mp3").is_none());
        for no in [
            "/dir/g/",
            "/dir/f",
            "dir/f/",
            "/",
            "/recent/",
            "/podcast/f/",
            "/../dir/f/",
        ] {
            assert!(r.list_at(no).is_none(), "{no}");
        }
        for no in [folder, "", "x", "01a2b3259fef77ccace5502d71b985e2"] {
            assert!(r.track(no).is_none(), "{no}");
        }
    }

    #[test]
    fn error_pages_everywhere() {
        let pages = error_pages().unwrap();
        assert_eq!(pages.len(), ERROR_CODES.len() * LANGS.len());
        for l in &LANGS {
            let page = &pages
                .iter()
                .find(|(p, _)| *p == format!("errors/{}/404.html", l.code))
                .unwrap()
                .1;
            assert!(page.contains(&esc(l.errors.1[3].0)), "{}", l.code);
            assert!(page.contains(r#"<a href="/">"#));
            assert!(!page.contains("<script"));
            for (title, text) in l.errors.1 {
                assert!(!title.is_empty() && !text.is_empty(), "{}", l.code);
            }
        }
    }

    #[test]
    fn languages_complete() {
        for l in &LANGS {
            for t in [
                l.all_playlist,
                l.podcasts,
                l.folders,
                l.no_podcast,
                l.back,
                l.download,
                l.keys,
                l.gopher,
                l.players,
                l.built,
                l.account[0],
                l.account[1],
                l.account[2],
                l.account[3],
            ] {
                assert!(!t.trim().is_empty(), "{}", l.code);
            }
        }
        assert_eq!(LANGS[0].prefix, "", "the main language is at the root");
    }

    /// The page's CSP lets no inline script run: every `<script>` of a page is a file of
    /// the site's or the data block.
    fn only_script_files(page: &str) {
        for tag in page.split("<script").skip(1) {
            let open = &tag[..tag.find('>').unwrap()];
            assert!(
                open.starts_with(r#" src="/player/"#)
                    || open == r#" type="application/json" id="page-data""#,
                "an inline script: <script{open}>"
            );
        }
        assert_eq!(
            page.matches("<script").count(),
            page.matches("</script>").count()
        );
        assert!(!page.contains(" onclick=") && !page.contains("javascript:"));
    }

    #[test]
    fn language_is_remembered() {
        let page = Layout::new(&Server {
            host: "example.org".into(),
            port: 70,
        })
        .unwrap()
        .page(&LANGS[2], MP3, "t", "<!--nav-->", &[]);
        // one URL for every language: the switcher sets the cookie (`/lang/<code>` without
        // JS), the site's script in <head> checks it before the page is drawn
        assert!(page.contains(r#"<html lang="ru">"#));
        let head = &page[..page.find("</head>").unwrap()];
        assert!(head.contains(&format!(
            r#"<script src="{}"></script>"#,
            crate::assets::assets().site.url
        )));
        assert!(SITE_JS_FOR_TESTS.contains("d.cookie = LANG + \"=\" + a.hreflang"));
        assert!(page.contains(r#"<a href="/lang/en" hreflang="en" lang="en">"#));
        assert!(!page.contains("/ru/") && !page.contains("/ua/"));
        assert!(!page.contains(r#"rel="alternate""#));
        only_script_files(&page);
    }

    const SITE_JS_FOR_TESTS: &str = include_str!("site.js");

    #[test]
    fn account_buttons() {
        let page = Layout::new(&Server {
            host: "example.org".into(),
            port: 70,
        })
        .unwrap()
        .page(&LANGS[2], MP3, "t", "<!--nav-->", &[]);
        assert!(page.contains(r#"<span class="acct" id="acct" hidden></span><nav class="lang""#));
        assert!(page.contains(
            r#""account":{"admin":"админка","failed":"passkey: не получилось","favourites":null,"google":"Google","in":"войти","out":"выйти","passkey":"Passkey","player":"/player/textplayer."#
        ));
        assert!(page.contains(r#".js","profile":"профиль","sink":["Звук прямо на ЦАП"#));
        assert!(page.contains(r#""/docs/quasar-sink/","закрыть","подключить","#));
        // the footer's link to the docs
        assert!(page.contains(r#"<a href="/docs/">справка</a> · rev "#));
        only_script_files(&page);
    }

    #[test]
    fn build_time() {
        assert_eq!(qlog::civil_date(0), (1970, 1, 1));
        assert_eq!(qlog::civil_date(11_016), (2000, 2, 29));
        assert_eq!(qlog::civil_date(20_785), (2026, 11, 28));
        let t = built_time(1_795_865_100);
        assert_eq!(
            t,
            r#"<time class="built" datetime="2026-11-28T11:25:00Z">28.11.2026 11:25 UTC</time>"#
        );
        assert_eq!(built_time(0), "");
    }

    #[test]
    fn escaping() {
        assert_eq!(
            esc(r#"<img src=x onerror="a('b')">&"#),
            "&lt;img src=x onerror=&quot;a(&#39;b&#39;)&quot;&gt;&amp;"
        );
    }

    #[test]
    fn lossless_lines() {
        let l = |format: &str, rate: u32, bits: u32| LosslessInfo {
            format: format.into(),
            sample_rate_hz: rate,
            bits,
            channels: 2,
        };
        let flac = l("FLAC", 96_000, 24);
        assert_eq!(lossless_line(&flac), "FLAC  24 bit  96 kHz  Stereo");
        assert_eq!(lossless_column(&flac), "24/96");
        assert_eq!(lossless_column(&l("FLAC", 44_100, 16)), "16/44.1");
        let dsd = l("DSD128", 5_644_800, 1);
        assert_eq!(lossless_line(&dsd), "DSD128 (DSF)  5.6448 MHz  Stereo");
        assert_eq!(lossless_column(&dsd), "DSD128");
        let s = |format: &str, rate, kbps, detail: Option<&str>| StreamInfo {
            format: format.into(),
            sample_rate_hz: rate,
            channels: 2,
            bitrate_kbps: kbps,
            detail: detail.map(Into::into),
        };
        let opus = s("Opus", 48_000, 128, None);
        assert_eq!(
            super::stream_line(&opus),
            "Opus  128 kbit/s  48 kHz  Stereo"
        );
        assert_eq!(super::stream_column(&opus), "128k");
        let vgm = s("VGM", 0, 0, Some("YMF262 (OPL3)"));
        assert_eq!(super::stream_line(&vgm), "VGM  YMF262 (OPL3)");
        assert_eq!(super::stream_column(&vgm), "VGM");
    }

    #[test]
    fn stream_line() {
        let a = AudioInfo {
            version: "MPEG-1".into(),
            layer: 3,
            bitrate_kbps: 192,
            vbr: false,
            sample_rate_hz: 44100,
            channel_mode: "Joint Stereo".into(),
        };
        assert_eq!(
            audio_line(&a),
            "MPEG-1 Layer III  192 kbps CBR  44.1 kHz  Joint Stereo"
        );
        let m = ModuleInfo {
            format: "XM".into(),
            channels: 24,
        };
        assert_eq!(module_line(&m), "XM module  24 channels");
        let m = ModuleInfo {
            format: "SQT TS".into(),
            channels: 6,
        };
        assert_eq!(module_line(&m), "SQT TurboSound (2 AY)  6 channels");
        assert_eq!(format_column(&m), "SQT");
        let m = ModuleInfo {
            format: "TFC".into(),
            channels: 6,
        };
        assert_eq!(module_line(&m), "TFC TurboFM (2 YM2203)  6 channels");
        assert_eq!(format_column(&m), "TFC");
        let m = ModuleInfo {
            format: "SAA".into(),
            channels: 6,
        };
        assert_eq!(module_line(&m), "E-Tracker (SAA1099)  6 channels");
        assert_eq!(format_column(&m), "SAA");
    }

    /// nginx (nginx/) gives every code of ERROR_CODES its page, and the site application's
    /// error answers (`X-Accel-Redirect: /_error/<code>`) a location of their own: the
    /// lists there are written out, so they are checked against this one.
    #[test]
    fn nginx_knows_every_error_page() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../nginx/");
        let errors = std::fs::read_to_string(format!("{dir}errors.conf")).unwrap();
        let app = std::fs::read_to_string(format!("{dir}app-errors.conf")).unwrap();
        for code in ERROR_CODES {
            for line in [
                format!("error_page {code} /_errors/{code};"),
                format!("location = /_errors/{code} {{"),
                format!("try_files /errors/$lang/{code}.html @text_{code};"),
                format!("return {code} \"{code} "),
            ] {
                assert!(errors.contains(&line), "errors.conf: {line}");
            }
            assert!(
                app.contains(&format!("location = /_error/{code} {{")),
                "app-errors.conf: {code}"
            );
            assert!(
                app.contains(&format!("return {code};")),
                "app-errors.conf: {code}"
            );
        }
        let count = |s: &str, what: &str| s.matches(what).count();
        assert_eq!(count(&errors, "error_page "), ERROR_CODES.len());
        assert_eq!(count(&app, "location = /_error/"), ERROR_CODES.len());
    }
}
