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
use podscan::catalog::{AudioInfo, Catalog, Episode, LosslessInfo, ModuleInfo, Section};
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
  /* a phone's browser enlarges no text of its own (the banner and lists are drawn in columns) */
  -webkit-text-size-adjust: 100%; text-size-adjust: 100%;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--fg);
  font: 15px/1.6 "JetBrains Mono", "DejaVu Sans Mono", Menlo, Consolas, "JetBrains Mono Box", monospace; }
main { max-width: 52rem; margin: 0 auto; padding: 2rem 1rem 4rem; }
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
.banner .ol1 { transform: translate(-.15ch, -.2lh); opacity: .9; }
.banner .ol2 { transform: translate(.25ch, .15lh); opacity: .55; }
.banner .fill { position: relative; }
/* a computer: lines a little taller than the blocks, a seam between the rows of bricks
   too (a phone's lines, rounded up at its small size, leave one already) */
@media (min-width: 40.01rem) { .banner pre { line-height: 1.2; } }
/* the section switcher under the banner, in the headings' pixel font */
.sections { font: 12px/1.6 "Press Start 2P", monospace; text-align: center; color: var(--dim);
  margin: -1rem 0 2rem; }
.sections .cur { color: var(--hi); }
.sections.pending { visibility: hidden; }
.sections .sep { white-space: pre; }

h2 { font: 12px/1.6 "Press Start 2P", monospace; color: var(--hi); margin: 2.5rem 0 1rem; }
h2::after { content: ""; display: block; margin-top: .6rem; border-top: 3px double var(--dim); }

/* error pages: the code as the banner, the title and a line in the headings' pixel font */
.err { text-align: center; }
.err p { font: 10px/2 "Press Start 2P", monospace; margin: 1.5rem 0; }
.err .home { margin-top: 2.5rem; }
/* the whole rainbow over a few digits */
.err .banner pre { background-size: calc(var(--w) * 1ch + 1ch) 100%; }
/* the arrow: the pixel font has none */
.err .arr { font: 14px "JetBrains Mono Box", "JetBrains Mono", monospace; vertical-align: -1px; }
ul, ol { list-style: none; padding: 0; margin: 0; }
li { display: flex; white-space: nowrap; gap: 0; }
ul li::before { content: "► "; color: var(--dim); white-space: pre; }
li:hover::before, li:hover .num, li:focus-within::before, li:focus-within .num { color: var(--hi); }
.keys { color: var(--dim); }
.num { color: var(--dim); white-space: pre; }
.dots { color: var(--dim); overflow: hidden; flex: 1; min-width: 1ch; padding: 0 .5ch; }
.dots::before { content: "................................................................................................................................................"; }
/* a folder's count of files: unpadded, three columns wide to the right (a phone: one
   space after the dots, as before an episode's columns) */
.n { color: var(--fg); white-space: pre; display: inline-block; min-width: 3ch; text-align: right; }
.meta { color: var(--dim); white-space: pre; padding-left: 1ch; }
/* the columns of an episode's line, three apart (a phone: one) */
/* each as wide as its longest value on the page (--w-*, set on the list), on a computer
   at least as wide as always (10, 7, 4, 6): the date to the left, the rest to the right */
.meta > span + span { margin-left: 3ch; }
.meta > span { display: inline-block; text-align: right; }
.meta > .m-date { min-width: max(var(--w-date, 0ch), 10ch); text-align: left; }
.meta > .m-dur { min-width: max(var(--w-dur, 0ch), 7ch); }
.meta > .m-col { min-width: max(var(--w-col, 0ch), 4ch); }
.meta > .m-size { min-width: max(var(--w-size, 0ch), 6ch); }
.artist { color: var(--fg); }
a { color: var(--link); text-decoration: none; overflow: hidden; text-overflow: ellipsis; }
a:hover, a:focus-visible { background: var(--link); color: var(--bg); outline: none; }
a.m3u { color: var(--dim); margin-left: 1ch; flex: none; }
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
/* a section's search: a text field between brackets, the button a link */
.search { display: flex; align-items: baseline; margin: 0 0 1rem; white-space: pre; }
.search .brk { color: var(--dim); }
.search input { font: inherit; color: var(--fg); background: none; border: 0; padding: 0 .5ch;
  flex: 0 1 40ch; min-width: 10ch; outline: none; border-bottom: 1px dashed var(--dim); }
.search input:focus { border-bottom-color: var(--link); }
.search + p { color: var(--dim); }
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
   format) and the size, one apart; the language switcher under the back link if need be */
@media (max-width: 40rem) {
  body { font-size: 13px; }
  main { padding-top: 1.5rem; }
  .navrow { flex-wrap: wrap; row-gap: .5rem; }
  .meta > .m-date, .meta > .m-dur { display: none; }
  /* the first shown column: no gap of its own (the date and duration before it are
     hidden), just the one space after the dots, as before a folder's count */
  .meta > .m-col { min-width: var(--w-col, 0ch); text-align: left; margin-left: 0; }
  .meta > .m-size { min-width: var(--w-size, 0ch); }
  .meta > span + span { margin-left: 1ch; }
  /* one space between the dots and the columns */
  /* the dots end on a whole dot at the column (cut at the name's end instead) */
  ol.episodes .dots, ul .dots { padding: 0; margin-left: 1ch; direction: rtl; }
  .n { min-width: 0; padding-left: 1ch; }
}
"#;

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

/// Cookie that keeps the language picked in the switcher.
const LANG_COOKIE: &str = "lang";

/// The language switcher's script. A page's URL is the same in every language: the web
/// server serves the page of the language in the cookie (else the browser's). A click on
/// the switcher sets the cookie and loads the page again; a page of another language than
/// the cookie's (from the back-forward cache, or the cookie changed in another tab) loads
/// again too, once: a server that does not pick by the cookie must not loop.
fn remember_lang(lang: &Lang) -> String {
    format!(
        "<script>(function(){{var k=\"{LANG_COOKIE}\",me=\"{code}\",s=sessionStorage;\
         function want(){{var m=document.cookie.match(/(?:^|; ){LANG_COOKIE}=([a-z]+)/);return m&&m[1]}}\
         function check(){{var w=want();if(!w||w===me)return;\
         try{{if(s.getItem(\"lang_reload\")===w+location.pathname)return;s.setItem(\"lang_reload\",w+location.pathname)}}catch(e){{return}}\
         location.reload()}}\
         check();addEventListener(\"pageshow\",function(e){{if(e.persisted)check()}});\
         document.addEventListener(\"click\",function(e){{\
         var a=e.target.closest&&e.target.closest(\".lang a[hreflang]\");if(!a)return;e.preventDefault();\
         document.cookie=k+\"=\"+a.hreflang+\"; path=/; max-age=31536000; SameSite=Lax\";\
         try{{s.removeItem(\"lang_reload\")}}catch(e){{}}location.reload()}});}})();</script>",
        code = lang.code
    )
}

/// The account button in the nav row, drawn from `/auth/me` of the site application (the
/// pages are the same for everyone): signed out — `[☺ sign in]`; signed in — `[☺ name ▾]`,
/// which drops a menu over the page (nothing moves), framed in box-drawing characters like
/// the player: profile, admin (administrators), sign out (text only: a symbol from another
/// font would break the frame's columns). Keys: L — sign in or the menu,
/// ↑↓ in it, Enter, Esc; G — the admin pages. Without the application (a static site: 404)
/// or without JS: nothing.
fn account_script(lang: &Lang) -> String {
    let [sign_in, profile, admin, sign_out, google, passkey, failed] = lang.account;
    // JSON inside a script: "<" would let a "</script" through
    let text = serde_json::json!({
        "in": sign_in, "profile": profile, "admin": admin, "out": sign_out,
        "google": google, "passkey": passkey, "failed": failed,
        // the player's file: its message window shows what went wrong
        "player": crate::assets::assets().textplayer.url,
    })
    .to_string()
    .replace('<', "\\u003c");
    // no "</script" can come in: the script is fixed, the texts have "<" escaped
    format!("<script>{}</script>", ACCOUNT_JS.replace("__TEXT__", &text))
}

const ACCOUNT_JS: &str = r#"(function(){
var T=__TEXT__,d=document,el=d.getElementById("acct");if(!el||!window.fetch)return;
var me=null,menu=null;
function paused(){return!!d.querySelector(".tp-overlay:not([hidden])")||d.documentElement.hasAttribute("data-tp-detached")}
function google(){location.href="/auth/google"}
function b64(b){var s="",a=new Uint8Array(b);for(var i=0;i<a.length;i++)s+=String.fromCharCode(a[i]);
return btoa(s).replace(/\+/g,"-").replace(/\//g,"_").replace(/=+$/,"")}
function unb64(s){var r=atob(s.replace(/-/g,"+").replace(/_/g,"/")),a=new Uint8Array(r.length);
for(var i=0;i<r.length;i++)a[i]=r.charCodeAt(i);return a}
function post(u,body){return fetch(u,{method:"POST",credentials:"same-origin",headers:{"Content-Type":"application/json"},body:body?JSON.stringify(body):"{}"})}
function passkey(){close(false);
post("/auth/passkey/options").then(function(r){if(!r.ok)throw 0;return r.json()}).then(function(o){
return navigator.credentials.get({publicKey:{challenge:unb64(o.challenge),rpId:o.rpId,userVerification:"preferred",timeout:120000}})})
.then(function(c){var r=c.response;return post("/auth/passkey/login",{id:b64(c.rawId),clientDataJSON:b64(r.clientDataJSON),
authenticatorData:b64(r.authenticatorData),signature:b64(r.signature),userHandle:r.userHandle?b64(r.userHandle):null,lang:d.documentElement.lang})})
.then(function(r){if(r.ok){location.reload();return}
if(r.status==403){location.href="/auth/blocked";return}
return r.json().catch(function(){return{}}).then(function(j){fail(j.error||T.failed)})},
function(e){if(e&&(e.name=="NotAllowedError"||e.name=="AbortError"))return;
if(window.console)console.warn("passkey",e);fail(T.failed+(e&&e.name?" ("+e.name+")":""))})}
function fail(text){var show=function(){TextPlayer.message({title:T.passkey,text:text,ok:"OK"})};
if(window.TextPlayer&&TextPlayer.message){show();return}
var sc=d.createElement("script");sc.src=T.player;sc.onload=show;sc.onerror=function(){alert(text)};d.head.append(sc)}
var canPasskey=!!(window.PublicKeyCredential&&navigator.credentials);
function go(u){location.href=u}
function logout(){var back=function(){location.reload()};
fetch("/auth/logout",{method:"POST",credentials:"same-origin",redirect:"manual",
headers:{"Content-Type":"application/x-www-form-urlencoded"},body:"csrf="+encodeURIComponent(me.csrf)}).then(back,back)}
function btn(text,fn){var b=d.createElement("button");b.type="button";b.className="acct-btn";
b.textContent=text;b.onclick=fn;return b}
function line(t){var s=d.createElement("span");s.className="acct-line";s.textContent=t;return s}
function close(focus){if(!menu)return;menu.remove();menu=null;draw();if(focus)el.querySelector("button").focus({preventScroll:true})}
function open(){var items;
if(me){items=[[T.profile,function(){go("/account")}]];
if(me.admin)items.push([T.admin,function(){go("/admin")}]);
items.push([T.out,logout])}
else{items=[[T.google,google,"G","ic-g"]];if(canPasskey)items.push([T.passkey,passkey,"\ud83d\udddd\ufe0e","ic-k"])}
var w=0,ic=items.some(function(i){return i[2]});items.forEach(function(i){w=Math.max(w,i[0].length+(ic?3:0))});
menu=d.createElement("span");menu.className="acct-menu";menu.setAttribute("role","menu");
var rule=new Array(w+3).join("─");
menu.append(line("┌"+rule+"┐"));
items.forEach(function(i){var row=d.createElement("span");row.className="acct-line";
var b=btn(" "+i[0]+new Array(w-i[0].length+2).join(" "),i[1]);b.setAttribute("role","menuitem");
if(ic){var g=d.createElement("span"),m=d.createElement("span");g.className="acct-ic "+(i[3]||"");m.textContent=i[2]||"";g.append(m);g.setAttribute("aria-hidden","true");
b.textContent=" "+i[0]+new Array(w-i[0].length-3+2).join(" ");b.prepend(" ",g)}
row.append("│",b,"│");menu.append(row)});
menu.append(line("└"+rule+"┘"));
el.append(menu);draw();menu.querySelector("button").focus({preventScroll:true})}
function toggle(){if(menu)close(true);else open()}
function draw(){var b=el.querySelector(":scope > button");
if(!b){b=btn("",toggle);b.title="L";el.prepend(b)}
b.textContent="[☺ "+(me?(me.name.length>24?me.name.slice(0,23)+"…":me.name):T["in"])+(menu?" ▴]":" ▾]");
b.setAttribute("aria-haspopup","menu");b.setAttribute("aria-expanded",menu?"true":"false");
el.hidden=false}
function sections(list){var nav=d.querySelector("nav.sections");if(!nav||!list||!list.length)return;
var cur=nav.getAttribute("data-cur");nav.textContent="";
list.forEach(function(s,i){if(i){var p=d.createElement("span");p.className="sep";p.textContent=" | ";nav.append(p)}
var a;if(s.id==cur){a=d.createElement("span");a.className="cur";a.setAttribute("aria-current","true")}
else{a=d.createElement("a");a.href="/"+s.path}a.textContent=s.label;nav.append(a)});
nav.hidden=list.length<2;nav.classList.remove("pending")}
function keep(list){try{sessionStorage.setItem("sections",JSON.stringify(list||[]))}catch(e){}}
try{var nav0=d.querySelector("nav.sections"),kept=JSON.parse(sessionStorage.getItem("sections")||"null");
if(nav0&&kept&&kept.some(function(s){return s.id==nav0.getAttribute("data-cur")}))sections(kept)}catch(e){}
fetch("/auth/me",{credentials:"same-origin",cache:"no-store"}).then(function(r){
if(r.status==200)return r.json().then(function(j){me=j;draw();keep(j.sections);sections(j.sections)});
if(r.status==401)return r.json().then(function(j){draw();keep(j.sections);sections(j.sections)},function(){draw()})}).catch(function(){});
d.addEventListener("click",function(e){if(menu&&e.composedPath().indexOf(el)<0)close(false)});
d.addEventListener("keydown",function(e){
if(el.hidden||e.ctrlKey||e.metaKey||e.altKey||e.defaultPrevented||paused())return;
if(menu){var bs=[].slice.call(menu.querySelectorAll("button")),i=bs.indexOf(d.activeElement);
if(e.key=="Escape"||e.code=="KeyL"){e.preventDefault();e.stopPropagation();close(true);return}
if(e.key=="ArrowDown"||e.key=="ArrowUp"){e.preventDefault();e.stopPropagation();
i=e.key=="ArrowDown"?Math.min(bs.length-1,i+1):Math.max(0,i<0?0:i-1);bs[i].focus({preventScroll:true});return}
if(e.key=="Backspace"){e.preventDefault();e.stopPropagation();close(true);return}
return}
var t=e.target;if(t&&(t.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)))return;
if(e.code=="KeyL"){e.preventDefault();open()}
else if(e.code=="KeyG"&&me&&me.admin){e.preventDefault();go("/admin")}},true)})();"#;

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
        (None, None, None) => String::new(),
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
        account: [
            "sign in",
            "profile",
            "admin",
            "sign out",
            "Google",
            "Passkey",
            "passkey: did not work",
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
        account: [
            "увійти",
            "профіль",
            "адмінка",
            "вийти",
            "Google",
            "Passkey",
            "passkey: не вийшло",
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
        account: [
            "войти",
            "профиль",
            "админка",
            "выйти",
            "Google",
            "Passkey",
            "passkey: не получилось",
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

/// The player's SoundFont list as a script literal: `[{ id, name, url }]`. File names
/// are checked by `Soundfont::parse`; titles go through JSON, and `<` becomes `\u003c`
/// so no title can close the script element.
/// The player's `plugins` option: MilkDrop, its files and where the presets are.
fn plugins_js(m: &crate::engine::Milkdrop) -> String {
    use crate::engine::{FIRST, PRESETS_URL, TEXTURES_URL};
    let config = serde_json::json!({
        "script": m.script_url,
        "wasm": m.wasm_url,
        "presets": PRESETS_URL,
        "list": m.list_url,
        "textures": TEXTURES_URL,
        "first": FIRST,
    });
    // as a script's text: `</` must not close the element
    format!(
        ", plugins: {{ milkdrop: {} }}",
        config.to_string().replace("</", "<\\/")
    )
}

fn soundfonts_json(list: &[crate::engine::Soundfont]) -> String {
    let v: Vec<serde_json::Value> = list
        .iter()
        .map(|f| {
            serde_json::json!({
                "id": f.file.trim_end_matches(".sf2"),
                "name": f.title,
                "url": format!("/soundfonts/{}", f.file),
            })
        })
        .collect();
    serde_json::Value::from(v)
        .to_string()
        .replace('<', "\\u003c")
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
}

impl Renderer {
    pub fn new(catalog: Catalog, gopher: &Server, engine: Option<&Engine>) -> Result<Self> {
        let mut layout = Layout::new(gopher)?;
        if let Some(e) = engine {
            // URLs made by sitegen itself (content names): nothing to escape
            layout.engine = format!(
                r#", engine: {{ wasm: "{}", worklet: "{}", silence: "{}", soundfonts: {} }}"#,
                e.wasm_url,
                e.worklet_url,
                e.silence_url,
                soundfonts_json(&e.soundfonts)
            );
            if let Some(m) = &e.milkdrop {
                layout.engine.push_str(&plugins_js(m));
            }
        }
        layout.built = built_time(catalog.generated_at);
        layout.set_sections(&catalog.sections)?;
        let mut episodes = HashMap::new();
        for (si, s) in catalog.sections.iter().enumerate() {
            for (fi, f) in s.folders.iter().enumerate() {
                for (ei, e) in f.episodes.iter().enumerate() {
                    episodes.entry(e.path.clone()).or_insert((si, fi, ei));
                }
            }
        }
        Ok(Self {
            catalog,
            layout,
            episodes,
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
        }
        out
    }

    /// The page at `path` under the web root (`podcast/zebra/index.html`), or `None` if
    /// the site has no such page.
    pub fn render(&self, path: &str) -> Option<String> {
        let (lang, section, sub) = self.locate(path.strip_suffix("index.html")?)?;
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
            return Some(
                self.layout
                    .episode_page(lang, sec, name, Some(&p.playlist), &eps, ""),
            );
        }
        if let Some(slug) = sub.strip_prefix("dir/").and_then(|s| s.strip_suffix('/')) {
            let f = section.folders.iter().find(|f| f.slug == slug)?;
            let eps: Vec<&Episode> = f.episodes.iter().collect();
            return Some(self.layout.episode_page(
                lang,
                sec,
                &f.title,
                Some(&f.playlist),
                &eps,
                "",
            ));
        }
        None
    }

    /// A page's language, section and the rest of its path (`podcast/x/`) from its path
    /// under the web root without `index.html` (`ru/trackers/podcast/x/`).
    fn locate<'a>(&self, rest: &'a str) -> Option<(&'static Lang, &Section, &'a str)> {
        // the language: its directory ("ru/"), else the main one at the root
        let (lang, rest) = LANGS
            .iter()
            .skip(1)
            .find_map(|l| rest.strip_prefix(&lang_dir(l)).map(|r| (l, r)))
            .unwrap_or((&LANGS[0], rest));
        // the section: the longest path in front (the root's, "", last)
        let section = self
            .catalog
            .sections
            .iter()
            .filter(|s| rest.starts_with(s.path.as_str()))
            .max_by_key(|s| s.path.len())?;
        Some((lang, section, &rest[section.path.len()..]))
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
    /// settings from `/auth/player`.
    pub fn drawn_switcher(&mut self, on: bool) {
        self.layout.drawn_switcher = on;
        // and the player's download settings from it too (the admin pages, "Player"): a
        // change needs no page written
        const BUFFERING: &str = r#", buffering: "/auth/player""#;
        if on && !self.layout.engine.is_empty() && !self.layout.engine.ends_with(BUFFERING) {
            self.layout.engine.push_str(BUFFERING);
        }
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
            let _ = write!(body, "<h2>{}</h2><ul>", esc(lang.podcasts));
            for p in &section.podcasts {
                let name = p.name.as_deref().unwrap_or(lang.no_podcast);
                let href = format!("/{at}podcast/{}/", p.slug);
                list_row(&mut body, &href, name, p.episodes.len(), &p.playlist);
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
            let _ = write!(body, "<h2>{}</h2><ul>", esc(&heading.to_uppercase()));
            for p in section.folders.iter().filter(|f| f.group.as_deref() == g) {
                let href = format!("/{at}dir/{}/", p.slug);
                list_row(&mut body, &href, &p.title, p.episodes.len(), &p.playlist);
            }
            body.push_str("</ul>");
        }
        body.push_str(&layout.keynav);
        body.push_str(r#"<script>KeyNav.attach({ items: "ul li > a:first-child" });</script>"#);
        layout.page(lang, sec, &layout.title(sec.id), &body)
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
<p class="home"><a href="/"><span class="arr">◄</span> {back}</a></p>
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
fn lang_dir(lang: &Lang) -> String {
    let dir = lang.prefix.trim_start_matches('/');
    if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    }
}

/// A row of the index: link, dots, episode count, playlist.
fn list_row(out: &mut String, href: &str, name: &str, n: usize, playlist: &str) {
    let _ = write!(
        out,
        r#"<li><a href="{}">{}</a><span class="dots"></span><span class="n">{n}</span><a class="m3u" href="/{}" download>[m3u]</a></li>"#,
        esc(href),
        esc(name),
        esc(playlist)
    );
}

/// A section's search box (`at`: the section's path; `term`: the words searched for):
/// the page of the words is `/<at>search/<words>/`, made by the script (a form would put
/// them in a query; none of the site's addresses has one); characters a path cannot have
/// plainly (slashes, `% # ? ;` and dots) become spaces.
fn search_form(lang: &Lang, at: &str, term: &str) -> String {
    format!(
        r#"<form class="search" data-at="/{at}search/"><span class="brk">[</span><input name="q" value="{term}" maxlength="100" autocomplete="off" spellcheck="false" aria-label="{label}"><span class="brk">]</span> <button class="lf-btn">[{find}]</button></form><script>document.querySelectorAll("form.search").forEach(f=>f.addEventListener("submit",e=>{{e.preventDefault();const q=f.q.value.replace(/[\/\\%#?;.]/g," ").replace(/\s+/g," ").trim();if(q)location.href=f.dataset.at+encodeURIComponent(q)+"/"}}))</script>"#,
        at = esc(at),
        term = esc(term),
        label = esc(lang.search[0]),
        find = esc(lang.search[1]),
    )
}

/// The catalog's build time, right under the version: UTC in the page (shown as is
/// without JS), turned into the browser's local time by a script, in the same
/// `DD.MM.YYYY` as the episode dates. Nothing for an unknown time (0).
fn built_time(unix: u64) -> String {
    if unix == 0 {
        return String::new();
    }
    let (y, m, d) = qlog::civil_date(unix / 86_400);
    let (h, min) = (unix % 86_400 / 3600, unix % 3600 / 60);
    format!(
        "<time class=\"built\" datetime=\"{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:00Z\">\
         {d:02}.{m:02}.{y:04} {h:02}:{min:02} UTC</time>\
         <script>document.querySelectorAll(\"time.built\").forEach(function(t){{\
         var d=new Date(t.dateTime),p=function(n){{return(n<10?\"0\":\"\")+n}};\
         if(!isNaN(d))t.textContent=p(d.getDate())+\".\"+p(d.getMonth()+1)+\".\"+d.getFullYear()+\
         \" \"+p(d.getHours())+\":\"+p(d.getMinutes())}})</script>"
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
    /// The engine option of `TextPlayer.attach` (`, engine: {...}`), or nothing.
    engine: String,
    /// The switcher drawn by the account script alone (`Renderer::drawn_switcher`).
    drawn_switcher: bool,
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
            engine: String::new(),
            drawn_switcher: false,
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
    fn page(&self, lang: &Lang, sec: Sec, title: &str, body: &str) -> String {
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
        let account = account_script(lang);
        let remember = remember_lang(lang);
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
             <span class=\"ver\">rev {}</span></div>\n\
             <div class=\"frow\"><span>░▒▓ {}: {} ▓▒░</span>{label}</div>\n\
             <div class=\"frow\"><span>&gt; {}<span class=\"blink\">█</span></span>{time}</div></footer>",
            esc(lang.keys),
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
{remember}
<link rel="stylesheet" href="{fonts}">
<link rel="icon" href="{favicon}" sizes="16x16 32x32 48x48">
<link rel="icon" type="image/png" href="{icon_192}" sizes="192x192">
<link rel="apple-touch-icon" href="{apple_touch}">
<link rel="stylesheet" href="{css}">
</head>
<body>
<main>
{banner}{switcher}{body}
{footer}
</main>
{account}
</body>
</html>
"#,
            code = lang.code,
            title = esc(title),
            banner = self
                .banners
                .iter()
                .find(|(id, _)| *id == sec.id)
                .map_or("", |(_, b)| b.as_str()),
            switcher = self.switcher(sec),
        )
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
        // the texts as JSON, inside a script: a "<" never closes it
        let text = serde_json::to_string(&text)?.replace('<', "\\u003c");
        let _ = write!(
            body,
            r##"<script>LocalFiles.attach({{ list: "ol.episodes", pick: "#lf-pick", other: "#lf-other", close: "#lf-close", hints: ".lf-note", status: "#lf-status", text: {text}, player: {{ lang: "{}", artwork: "{}"{} }} }});</script>"##,
            lang.code,
            crate::icon::urls().icon_192,
            self.engine
        );
        body.push_str(&self.keynav);
        // the tracks and the folders' headers (keynav opens and closes those: → ←)
        body.push_str(
            r#"<script>KeyNav.attach({ items: "ol.episodes a[data-file], ol.episodes a.lf-dir", back: "/" });</script>"#,
        );
        Ok(self.page(lang, sec, &self.title(sec.id), &body))
    }

    /// A list of episodes played by the text-mode player.
    fn episode_page(
        &self,
        lang: &Lang,
        sec: Sec,
        title: &str,
        playlist: Option<&str>,
        episodes: &[&Episode],
        // under the heading, before the list (a search's form, its "nothing found")
        above: &str,
    ) -> String {
        let width = episodes.len().to_string().len();
        let home = format!("/{}", sec.path);
        // the date column only on a page that has dates (modules have none): else the names
        // and their dots run on up to the duration
        let dated = episodes.iter().any(|e| e.date.is_some());
        // and the size column only on a page that knows sizes (a stream's tracks have none)
        let sized = episodes.iter().any(|e| e.size > 0);
        // Each episode's columns, unpadded: date, duration (up to 9:59:59), bitrate (`192k`;
        // for VBR the average; a module: its format; FLAC: `24/96`; DSD: `DSD128`), size (up to 999 MB; under 1 MB in
        // KB). Each is a span of its own (`m-date`, `m-dur`, `m-col`, `m-size`), as wide as
        // the column's longest value on the page (`--w-*`, below): a missing value keeps
        // its column blank, so the columns line up; a phone shows only the last two.
        let metas: Vec<Vec<(&str, String)>> = episodes
            .iter()
            .map(|ep| {
                let mut m = Vec::with_capacity(4);
                if dated {
                    m.push((
                        "date",
                        ep.date.as_deref().map(crate::show_date).unwrap_or_default(),
                    ));
                }
                m.push(("dur", ep.duration_secs.map(duration).unwrap_or_default()));
                m.push((
                    "col",
                    match (&ep.audio, &ep.module, &ep.lossless) {
                        (Some(a), _, _) => format!("{}k", a.bitrate_kbps),
                        (None, Some(m), _) => format_column(m),
                        (None, None, Some(l)) => lossless_column(l),
                        (None, None, None) => String::new(),
                    },
                ));
                if sized {
                    m.push((
                        "size",
                        if ep.size == 0 {
                            String::new()
                        } else if ep.size < 1_000_000 {
                            format!("{} KB", ((ep.size + 500) / 1000).clamp(1, 999))
                        } else {
                            format!("{} MB", (ep.size + 500_000) / 1_000_000)
                        },
                    ));
                }
                m
            })
            .collect();
        let widths = ["date", "dur", "col", "size"]
            .iter()
            .map(|c| {
                let w = metas
                    .iter()
                    .flatten()
                    .filter(|(k, _)| k == c)
                    .map(|(_, v)| v.chars().count())
                    .max()
                    .unwrap_or(0);
                format!("--w-{c}:{w}ch;")
            })
            .collect::<String>();
        let mut body = format!(
            r#"<div class="navrow"><p class="nav"><a href="{}">{}</a></p><!--nav--></div><h2>{}</h2>{above}"#,
            esc(&home),
            esc(lang.back),
            esc(&title.to_uppercase()),
        );
        if let Some(playlist) = playlist {
            let _ = write!(
                body,
                r#"<p class="lead">♫ <a href="/{}" download>{}</a> <span class="meta">({})</span></p>"#,
                esc(playlist),
                esc(lang.download),
                episodes.len()
            );
        }
        let _ = write!(body, r#"<ol class="episodes" style="{widths}">"#);
        for (i, (ep, meta)) in episodes.iter().zip(&metas).enumerate() {
            let file = ep.path.rsplit('/').next().unwrap_or(&ep.path);
            let artist = ep
                .artist
                .as_deref()
                .map(|a| format!(r#"<span class="artist">{} — </span>"#, esc(a)))
                .unwrap_or_default();
            let _ = write!(
                body,
                r#"<li><span class="num">{num:0width$}. </span><a href="{href}" title="{path}" data-file="{file}" data-title="{t}" data-artist="{a}" data-podcast="{prog}" data-date="{date}" data-size="{size}" data-duration="{secs}" data-format="{fmt}"{cover}>{artist}{t}</a><span class="dots"></span><span class="meta">{meta}</span></li>"#,
                num = i + 1,
                href = esc(&media_url(ep)),
                path = esc(&ep.path),
                file = esc(file),
                t = esc(&ep.title),
                a = esc(ep.artist.as_deref().unwrap_or("")),
                prog = esc(ep.podcast.as_deref().unwrap_or("")),
                date = esc(&ep.date.as_deref().map(crate::show_date).unwrap_or_default()),
                size = ep.size,
                secs = ep.duration_secs.map(|d| d.to_string()).unwrap_or_default(),
                fmt = esc(&format_line(ep)),
                // a picture of the site's for a file without its own (Audius's tracks)
                cover = ep
                    .cover
                    .as_deref()
                    .map(|c| format!(r#" data-cover="/{}""#, esc(&encode_path(c))))
                    .unwrap_or_default(),
                meta = meta
                    .iter()
                    .map(|(c, m)| format!(r#"<span class="m-{c}">{}</span>"#, esc(m)))
                    .collect::<String>(),
            );
        }
        body.push_str("</ol>");
        body.push_str(&self.textplayer);
        // the player's help in the page's language: the same code as <html lang>
        let _ = write!(
            body,
            // artwork: the site's icon in the system's "now playing" (media keys)
            r#"<script>TextPlayer.attach({{ links: "ol.episodes a[data-file]", lang: "{}", artwork: "{}"{} }});</script>"#,
            lang.code,
            crate::icon::urls().icon_192,
            self.engine
        );
        body.push_str(&self.keynav);
        let _ = write!(
            body,
            r#"<script>KeyNav.attach({{ items: "ol.episodes a[data-file]", back: "{}" }});</script>"#,
            esc(&home)
        );
        let full = format!("{title} — {}", self.title(sec.id));
        self.page(lang, sec, &full, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soundfont_list_is_safe_in_a_script() {
        let list = [crate::engine::Soundfont {
            file: "GeneralUser-GS.sf2".into(),
            title: "A \"B\" </script>".into(),
        }];
        let js = soundfonts_json(&list);
        assert_eq!(
            js,
            r#"[{"id":"GeneralUser-GS","name":"A \"B\" \u003c/script>","url":"/soundfonts/GeneralUser-GS.sf2"}]"#
        );
        assert_eq!(soundfonts_json(&[]), "[]");
        let m = crate::engine::Milkdrop {
            script_url: "/player/milkviz.1.js".into(),
            wasm_url: "/player/milkviz.2.wasm".into(),
            list_url: "/player/milkdrop.3.txt".into(),
        };
        let js = plugins_js(&m);
        assert!(js.starts_with(", plugins: { milkdrop: {"), "{js}");
        assert!(js.contains(r#""presets":"/milkdrop/presets/""#), "{js}");
        assert!(
            js.contains(r#""first":"quasar/extoor + Claude - spectrum cubes glow.milk\t2""#),
            "{js}"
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
            let page = layout.episode_page(l, MP3, "x", Some("playlists/x.m3u8"), &[], "");
            assert!(page.contains(&format!(r#"<html lang="{}">"#, l.code)));
            assert!(
                page.contains(&format!(r#"lang: "{}","#, l.code)),
                "{}",
                l.code
            );
            // and the player has its help in that language: the keys', About and the
            // analyzer modes' (HELP, ABOUT and VIZ_HELP in textplayer.js)
            assert_eq!(
                crate::assets::TEXTPLAYER_JS
                    .matches(&format!("\n    {}: {{\n      title:", l.code))
                    .count(),
                3,
                "textplayer.js lacks its help, About or its analyzer help in {}",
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
            size: 0,
            url: String::new(),
            path: format!("lib/audius/{id}.mp3"),
            tagged: true,
            cover: Some(format!("lib/audius/{id}.jpg")),
        };
        let folder = |slug: &str, group: Option<&str>| podscan::catalog::Folder {
            slug: slug.into(),
            title: slug.to_uppercase(),
            dir: slug.into(),
            playlist: format!("playlists/au/dir/{slug}.m3u8"),
            total_duration_secs: 60,
            episodes: vec![ep(slug)],
            group: group.map(str::to_owned),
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
            assert!(page.contains("LocalFiles.attach({ list:"));
            assert!(page.contains(&format!(r#"lang: "{}""#, l.code)));
            assert!(page.contains(&esc(l.local.open)));
            assert!(page.contains(".pt3, .ts"), "the formats, {}", l.code);
            // every script closed
            assert_eq!(
                page.matches("<script").count(),
                page.matches("</script>").count()
            );
        }
        // the language switcher stays on the same URL: only the cookie changes
        let page = layout.local_page(&LANGS[2], local).unwrap();
        assert!(page.contains(r#"href="/lang/uk""#) && page.contains(r#"href="/lang/en""#));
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

    #[test]
    fn language_is_remembered() {
        let page = Layout::new(&Server {
            host: "example.org".into(),
            port: 70,
        })
        .unwrap()
        .page(&LANGS[2], MP3, "t", "<!--nav-->");
        // one URL for every language: the switcher sets the cookie (`/lang/<code>` without JS)
        assert!(page.contains(r#"me="ru""#));
        assert!(page.contains("document.cookie=k+"));
        assert!(page.contains(r#"<a href="/lang/en" hreflang="en" lang="en">"#));
        assert!(!page.contains("/ru/") && !page.contains("/ua/"));
        assert!(!page.contains(r#"rel="alternate""#));
    }

    #[test]
    fn account_buttons() {
        let page = Layout::new(&Server {
            host: "example.org".into(),
            port: 70,
        })
        .unwrap()
        .page(&LANGS[2], MP3, "t", "<!--nav-->");
        assert!(page.contains(r#"<span class="acct" id="acct" hidden></span><nav class="lang""#));
        assert!(page.contains(
            r#"var T={"admin":"админка","failed":"passkey: не получилось","google":"Google","in":"войти","out":"выйти","passkey":"Passkey","player":"/player/textplayer."#
        ));
        assert!(page.contains(r#".js","profile":"профиль"}"#));
        let js = account_script(&LANGS[0]);
        assert!(js.ends_with("</script>") && js.matches("</script").count() == 1);
    }

    #[test]
    fn build_time() {
        assert_eq!(qlog::civil_date(0), (1970, 1, 1));
        assert_eq!(qlog::civil_date(11_016), (2000, 2, 29));
        assert_eq!(qlog::civil_date(20_785), (2026, 11, 28));
        let t = built_time(1_795_865_100);
        assert!(
            t.contains(r#"datetime="2026-11-28T11:25:00Z">28.11.2026 11:25 UTC</time>"#),
            "{t}"
        );
        assert!(t.ends_with("</script>") && t.matches("</script").count() == 1);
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
