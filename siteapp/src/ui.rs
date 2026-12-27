//! The application's own pages (sign-in result, the admin pages): server-rendered HTML in
//! the look of a text-mode program (panes in frames, a status line, a line of keys) with
//! today's controls; one small script of their own (local time, keys), none inline.

/// The triangles of escaped text (◄ ► ▲ ▼) as the pages draw them: the solid ◀ ▶ ▲ ▼ of
/// the font's box part, narrowed to an even triangle (`.tri` in the CSS), as the site and
/// the player do. Element content only, not attributes.
pub fn tri(html: &str) -> String {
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
        out.push_str(&format!(r#"<span class="tri tri-{dir}">{glyph}</span>"#));
    }
    out
}

/// Text for HTML (element content and quoted attribute values).
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Where [`ADMIN_JS`] is served: `/admin/admin.<hash>.js`, named once.
pub fn admin_js_url() -> &'static str {
    static URL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        format!(
            "/{}",
            sitegen::engine::content_name("admin", "admin", "js", ADMIN_JS.as_bytes())
        )
    });
    &URL
}

/// The script of the application's pages, served as `/admin/admin.<hash>.js` (they allow
/// only their own script files, no inline ones; the hash of the contents in the name, so a
/// browser keeps it for a year and takes a new one at once, see [`admin_js_url`]):
/// - the ways back to the site (`a[href="/"]`: the title, «◄ to the site», Q) lead to the
///   page the site was left from (its script keeps it in the tab: sessionStorage `back`),
///   where what played goes on;
/// - every `<time datetime>` in the browser's time zone (the visitor's computer's), as
///   `ДД.ММ.ГГГГ ЧЧ:ММ`, the zone's name as its title;
/// - keys, as in a text-mode program: ↑↓ move through the list (`.row`), Home/End to its
///   ends; Enter goes into the fields of the page (↑↓ then move between them, Space and
///   ←→ change them, Esc goes back to the list); a digit opens that item of the menu
///   (`[data-menu]`), Q goes back to the site (`a.back`); B, S (and Ctrl+S), N, R, P, Del
///   and Shift+↑↓ press the page's element with that `data-key`; / opens a folded list
///   and its find field; the keys in the bottom line can be clicked too (`[data-k]`);
/// - a folded list (`details[data-filter]`): its find field filters the lines, the
///   number ticked in its summary follows the boxes;
/// - a form with `data-watch` changed and not saved: the browser asks before leaving;
/// - a form with `data-confirm` asks before it is sent;
/// - a page of two columns gets a bar between them (`.split`): dragged, or ←→ on it
///   (Shift — by tenths), it moves the border (15–75% of the width), a double click puts it
///   back; the place is kept in the browser (`localStorage`, `admin_split`).
pub const ADMIN_JS: &str = r#"(function(){
var d=document,p=function(n){return(n<10?'0':'')+n};
try{var back=JSON.parse(sessionStorage.getItem('back')||'null');back=back&&back.page;
if(typeof back=='string'&&/^\/[A-Za-z0-9._~%\/-]*$/.test(back)&&!/^\/(admin|account|auth|lang|sig)(\/|$)/.test(back))
d.querySelectorAll('a[href="/"]').forEach(function(a){a.setAttribute('href',back)})}catch(e){}
d.querySelectorAll('time[datetime]').forEach(function(t){
var x=new Date(t.dateTime);if(isNaN(x))return;
t.textContent=p(x.getDate())+'.'+p(x.getMonth()+1)+'.'+x.getFullYear()+' '+p(x.getHours())+':'+p(x.getMinutes());
try{t.title=Intl.DateTimeFormat().resolvedOptions().timeZone}catch(e){}});
var rows=[].slice.call(d.querySelectorAll('.row'));
var at=rows.findIndex(function(r){return r.classList.contains('sel')});
var dirty=false;
function go(a){if(a)location.href=a.href}
function typing(el){var tag=(el&&el.tagName||'').toLowerCase(),ty=(el&&el.type||'').toLowerCase();
return tag=='textarea'||tag=='select'||tag=='input'&&!/^(checkbox|radio|button|submit|reset)$/.test(ty)}
function shown(el){return !el.hidden&&el.getClientRects().length>0}
function fields(){return [].slice.call(d.querySelectorAll('main input:not([type=hidden]),main button,main summary,main textarea,main select,main a:not(.row)'))
.filter(function(el){return !el.disabled&&!el.closest('.pane.list')&&shown(el)})}
function inField(){var a=d.activeElement;return a&&a!==d.body&&a.closest&&a.closest('main')&&!a.classList.contains('row')}
function pane(el){d.querySelectorAll('.pane.on').forEach(function(p){p.classList.remove('on')});
var p=el&&el.closest&&el.closest('.pane');if(p)p.classList.add('on')}
function step(n){var f=fields();if(!f.length)return;var i=f.indexOf(d.activeElement);
i=i<0?(n>0?0:f.length-1):Math.max(0,Math.min(f.length-1,i+n));f[i].focus();
if(f[i].scrollIntoView)f[i].scrollIntoView({block:'nearest'})}
function find(){var a=d.activeElement,det=a&&a.closest&&a.closest('details[data-filter]')||[].filter.call(d.querySelectorAll('details[data-filter]'),shown)[0];
if(!det)return false;det.open=true;var i=det.querySelector('input.find');if(i){i.hidden=false;i.focus();i.select()}return true}
function act(k){var el=d.querySelector('[data-key="'+k+'"]');if(!el)return false;
if(el.tagName=='A')go(el);else el.click();return true}
function press(k){var to=-1,field=inField();
if(k=='escape'){var a=d.activeElement;
if(a&&a.classList&&a.classList.contains('find')&&a.value){a.value='';filter(a);return true}
if(field){a.blur();pane(rows[at]||rows[0]);return true}return false}
if(k=='enter'&&!field){var f=fields(),m=f.filter(function(el){return el.closest('.pane.focus')})[0]||f[0];if(m){m.focus();m.scrollIntoView&&m.scrollIntoView({block:'nearest'})}return true}
if(k=='/'){return find()}
if(k=='shift-up'||k=='shift-down'||k=='s'||k=='del'||k=='n'||k=='r'||k=='p'||k=='b'){if(k=='s')dirty=false;return act(k)}
if(field||!rows.length){if(k=='down'){step(1);return true}if(k=='up'){step(-1);return true}}
if(k=='down'&&rows.length)to=Math.min(rows.length-1,at+1);
else if(k=='up'&&rows.length)to=Math.max(0,at-1);
else if(k=='home'&&rows.length)to=0;
else if(k=='end'&&rows.length)to=rows.length-1;
else if(k=='q'){go(d.querySelector('a.back'));return true}
else if(/^[1-9]$/.test(k)){go(d.querySelector('a[data-menu="'+k+'"]'));return true}
else return false;
if(to!=at&&to>=0)go(rows[to]);return true}
var names={ArrowDown:'down',ArrowUp:'up',Home:'home',End:'end',Escape:'escape',Enter:'enter',Delete:'del','/':'/'};
var codes={Slash:'/'};
d.addEventListener('keydown',function(e){
if(e.altKey)return;var t=e.target;
// Ctrl+S (Cmd+S): save, in a field too
if((e.ctrlKey||e.metaKey)&&(e.key=='s'||e.key=='S')){if(act('s')){dirty=false;e.preventDefault()}return}
if(e.ctrlKey||e.metaKey)return;
var k=names[e.key]||codes[e.code]||(e.code&&e.code.indexOf('Key')==0?e.code.slice(3).toLowerCase():/^Digit/.test(e.code)?e.code.slice(5):'');
if(e.shiftKey){if(k=='up'||k=='down')k='shift-'+k;else if(k!='/')return}
if(typing(t)){
// in a field: Esc leaves it, ↑↓ go to the next field; Enter in a find field does not send the form
if(t.classList.contains('find')&&k=='enter'){e.preventDefault();return}
if(k!='escape'&&k!='up'&&k!='down')return}
// Enter and Space on a link, a button or a box: their own
if(k=='enter'&&inField())return;
if(press(k))e.preventDefault()});
d.addEventListener('focusin',function(e){pane(e.target)});
d.addEventListener('click',function(e){var b=e.target.closest&&e.target.closest('[data-k]');if(b){e.preventDefault();press(b.getAttribute('data-k'))}});
// the find fields: only the lines with the text (a library's header goes with its lines)
function filter(i){var q=i.value.trim().toLowerCase(),det=i.closest('details');
det.querySelectorAll('label').forEach(function(l){l.hidden=!!q&&l.textContent.toLowerCase().indexOf(q)<0});
det.querySelectorAll('.list').forEach(function(l){var h=l.previousElementSibling,any=[].some.call(l.querySelectorAll('label'),function(x){return !x.hidden});
l.hidden=!any;if(h&&h.classList.contains('lib-h'))h.hidden=!any})}
d.querySelectorAll('details[data-filter]').forEach(function(det){var i=det.querySelector('input.find'),n=det.querySelector('[data-picked]');
if(i){i.hidden=false;i.addEventListener('input',function(){filter(i)})}
det.addEventListener('change',function(){if(n)n.textContent=det.querySelectorAll('input[type=checkbox]:checked').length})});
// a form with changes not saved: the browser asks before leaving the page
d.querySelectorAll('form[data-watch]').forEach(function(f){
f.addEventListener('input',function(e){if(e.target.name)dirty=true});
f.addEventListener('change',function(e){if(e.target.name)dirty=true});
f.addEventListener('submit',function(){dirty=false})});
// the site's pages draw their menu from what the tab remembers first: not the one before this change
d.querySelectorAll('form[action="/account/sections"]').forEach(function(f){f.addEventListener('submit',function(){try{sessionStorage.removeItem('sections')}catch(e){}})});
addEventListener('beforeunload',function(e){if(dirty){e.preventDefault();e.returnValue=''}});
d.addEventListener('submit',function(e){var m=e.target.getAttribute('data-confirm');if(m&&!confirm(m))e.preventDefault()});
var add=d.querySelector('[data-passkey-add]'),msg=d.querySelector('[data-passkey-msg]');
function say(t){if(msg){msg.textContent=t;msg.hidden=!t}}
function b64(b){var s='',a=new Uint8Array(b);for(var i=0;i<a.length;i++)s+=String.fromCharCode(a[i]);
return btoa(s).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'')}
function unb64(s){s=s.replace(/-/g,'+').replace(/_/g,'/');var r=atob(s),a=new Uint8Array(r.length);
for(var i=0;i<r.length;i++)a[i]=r.charCodeAt(i);return a}
function post(u,body){return fetch(u,{method:'POST',credentials:'same-origin',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})
.then(function(r){return r.json().catch(function(){return{}}).then(function(j){if(!r.ok)throw new Error(j.error||'');return j})})}
if(add){var csrf=add.getAttribute('data-csrf');
var can=window.PublicKeyCredential&&navigator.credentials&&window.AuthenticatorAttestationResponse&&AuthenticatorAttestationResponse.prototype.getPublicKey;
if(!can)say(add.getAttribute('data-unsupported'));else add.hidden=false;
add.addEventListener('click',function(){say('');add.disabled=true;
post('/auth/passkey/register/options',{csrf:csrf}).then(function(o){
return navigator.credentials.create({publicKey:{challenge:unb64(o.challenge),rp:o.rp,
user:{id:unb64(o.user.id),name:o.user.name,displayName:o.user.displayName},
pubKeyCredParams:o.algorithms.map(function(a){return{type:'public-key',alg:a}}),
excludeCredentials:o.exclude.map(function(id){return{type:'public-key',id:unb64(id)}}),
authenticatorSelection:{residentKey:'required',requireResidentKey:true,userVerification:'preferred'},
attestation:'none',timeout:120000}})}).then(function(c){var r=c.response;
return post('/auth/passkey/register',{csrf:csrf,id:b64(c.rawId),clientDataJSON:b64(r.clientDataJSON),
authenticatorData:b64(r.getAuthenticatorData()),publicKey:b64(r.getPublicKey()),alg:r.getPublicKeyAlgorithm()})})
.then(function(){location.href='/account'},function(e){add.disabled=false;
if(e&&(e.name=='NotAllowedError'||e.name=='AbortError'))return;
fail(e&&e.name=='InvalidStateError'?add.getAttribute('data-exists'):e&&e.name&&e.name!='Error'?add.getAttribute('data-failed')+' ('+e.name+')':e&&e.message||add.getAttribute('data-failed'))})})}
function fail(t){var show=function(){TextPlayer.message({title:add.getAttribute('data-title'),text:t,ok:'OK'})},
src=add.getAttribute('data-player');if(window.TextPlayer&&TextPlayer.message){show();return}
if(!src){say(t);return}var sc=d.createElement('script');sc.src=src;sc.onload=show;sc.onerror=function(){say(t)};d.head.append(sc)}
var main=d.querySelector('main:not(.single)');
if(main&&main.children.length==2){var bar=d.createElement('div'),KEY='admin_split',grab=0;
bar.className='split';bar.tabIndex=0;bar.setAttribute('role','separator');bar.setAttribute('aria-orientation','vertical');
main.insertBefore(bar,main.children[1]);main.classList.add('split2');
var width=function(){var cs=getComputedStyle(main),r=main.getBoundingClientRect(),l=parseFloat(cs.paddingLeft)||0;
return{left:r.left+l,w:r.width-l-(parseFloat(cs.paddingRight)||0)}},
now=function(){var g=width();return g.w>0?main.firstElementChild.getBoundingClientRect().width/g.w:.38},
set=function(f,keep){f=Math.max(.15,Math.min(.75,f));main.style.setProperty('--left',(f*100).toFixed(2)+'%');
bar.setAttribute('aria-valuenow',Math.round(f*100));if(keep)try{localStorage.setItem(KEY,String(f))}catch(e){}};
var saved=NaN;try{saved=parseFloat(localStorage.getItem(KEY))}catch(e){}if(saved>0)set(saved);
bar.addEventListener('pointerdown',function(e){if(e.button)return;e.preventDefault();
grab=e.clientX-bar.getBoundingClientRect().left;bar.setPointerCapture(e.pointerId);bar.classList.add('drag');d.body.classList.add('dragging')});
bar.addEventListener('pointermove',function(e){if(!bar.hasPointerCapture(e.pointerId))return;var g=width();set((e.clientX-grab-g.left)/g.w)});
var drop=function(e){if(!bar.classList.contains('drag'))return;bar.classList.remove('drag');d.body.classList.remove('dragging');set(now(),true)};
bar.addEventListener('pointerup',drop);bar.addEventListener('lostpointercapture',drop);
bar.addEventListener('dblclick',function(){main.style.removeProperty('--left');bar.removeAttribute('aria-valuenow');try{localStorage.removeItem(KEY)}catch(e){}});
bar.addEventListener('keydown',function(e){var n=e.key=='ArrowLeft'?-1:e.key=='ArrowRight'?1:0;if(!n)return;
e.preventDefault();e.stopPropagation();set(now()+n*(e.shiftKey?.1:.02),true)})}
})();
"#;

/// A moment for a page: UTC in `<time datetime>` (shown as `… UTC` without JS), turned
/// into the browser's time zone by `ADMIN_JS`.
/// A browser's User-Agent in a few words: `Chrome · Android` (`?` when unknown).
pub fn device(agent: &str) -> String {
    let has = |s: &str| agent.contains(s);
    let browser = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        "Edge"
    } else if has("OPR/") || has("Opera") {
        "Opera"
    } else if has("YaBrowser/") {
        "Yandex"
    } else if has("Firefox/") || has("FxiOS/") {
        "Firefox"
    } else if has("Chrome/") || has("CriOS/") {
        "Chrome"
    } else if has("Safari/") {
        "Safari"
    } else {
        ""
    };
    let os = if has("Android") {
        "Android"
    } else if has("iPhone") || has("iPad") || has("iPod") {
        "iOS"
    } else if has("Windows") {
        "Windows"
    } else if has("CrOS") {
        "ChromeOS"
    } else if has("Macintosh") || has("Mac OS X") {
        "macOS"
    } else if has("Linux") {
        "Linux"
    } else {
        ""
    };
    match (browser, os) {
        ("", "") => "?".to_owned(),
        (b, "") => b.to_owned(),
        ("", o) => o.to_owned(),
        (b, o) => format!("{b} · {o}"),
    }
}

pub fn time(t: i64) -> String {
    let s = when(t);
    let (date, hm) = s.split_once(' ').unwrap_or((&s, ""));
    let mut d = date.split('.');
    let (dd, mm, yy) = (
        d.next().unwrap_or(""),
        d.next().unwrap_or(""),
        d.next().unwrap_or(""),
    );
    format!(r#"<time datetime="{yy}-{mm}-{dd}T{hm}:00Z">{s} UTC</time>"#)
}

/// A date and time (UTC) from Unix seconds: `ДД.ММ.ГГГГ ЧЧ:ММ`.
pub fn when(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{d:02}.{m:02}.{y:04} {:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60
    )
}

/// A tab of the admin pages' menu.
#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Users,
    Log,
    Sections,
    /// The player's download settings.
    Player,
    /// How the S3 servers do.
    Storage,
    /// The signed-in user's own page (everyone signed in).
    Profile,
}

/// The keys of the administrators' menu, for the bottom line.
pub const MENU: &str = "1-6";

/// A key of the bottom line: the key, what it does, and what a click does: a link (`/…`),
/// the same as the key (`press:<k>`, see `ADMIN_JS`), or nothing (`""`).
pub type Key<'a> = (&'a str, &'a str, &'a str);

/// A whole page in the look of a text-mode program.
pub struct Page<'a> {
    pub t: &'static Text,
    pub title: &'a str,
    pub fonts_css: Option<&'a str>,
    /// The menu line: the tab shown (`None`: only the way back to the site).
    pub tab: Option<Tab>,
    /// The menu has the admin pages (else only the profile).
    pub admin: bool,
    /// The signed-in user's e-mail and the sign-out button, right of the status line.
    pub user: Option<(&'a str, String)>,
    /// This page's address without `lang` (the language switcher keeps it).
    pub here: &'a str,
    /// One pane in the middle instead of a list and its details.
    pub single: bool,
    pub body: &'a str,
    pub keys: &'a [Key<'a>],
}

impl Page<'_> {
    /// The page: a status line on top (the program, the user, the languages), the menu
    /// line, the panes, the line of keys at the bottom.
    pub fn render(&self) -> String {
        let t = self.t;
        let fonts = self
            .fonts_css
            .map(|href| format!(r#"<link rel="stylesheet" href="/{}">"#, esc(href)))
            .unwrap_or_default();
        let keys: String = self
            .keys
            .iter()
            .map(|(k, what, act)| {
                let inner = format!("<kbd>{}</kbd>{}", esc(k), esc(what));
                if let Some(key) = act.strip_prefix("press:") {
                    format!(
                        r#"<button type="button" class="key" data-k="{}">{inner}</button>"#,
                        esc(key)
                    )
                } else if act.starts_with('/') {
                    format!(r#"<a class="key" href="{}">{inner}</a>"#, esc(act))
                } else {
                    format!(r#"<span class="key">{inner}</span>"#)
                }
            })
            .collect();
        let langs: String = TEXTS
            .iter()
            .map(|l| {
                if l.code == t.code {
                    format!(
                        r#"<span class="cur" aria-current="true">{}</span>"#,
                        l.label
                    )
                } else {
                    // the web server keeps the language in the cookie and comes back
                    // to this page (`/lang/<code><page>`: no query in any URL)
                    format!(
                        r#"<a href="/lang/{}{}" hreflang="{}" lang="{}">{}</a>"#,
                        l.code,
                        esc(self.here),
                        l.code,
                        l.code,
                        l.label
                    )
                }
            })
            .collect::<Vec<_>>()
            .join(r#"<span class="dim"> | </span>"#);
        let user = self
            .user
            .as_ref()
            .map(|(email, out)| format!(r#"<span class="who">{}</span>{out}"#, esc(email)))
            .unwrap_or_default();
        let tab = |n: &str, which: Tab, href: &str, label: &str| {
            let cur = if self.tab == Some(which) {
                r#" class="cur" aria-current="page""#
            } else {
                ""
            };
            format!(
                r#"<a data-menu="{n}" href="{href}"{cur}><span class="num">{n}</span>{}</a>"#,
                esc(label)
            )
        };
        // the way back to the site: the last item, at the right end (Q)
        let back = format!(
            r#"<a class="back" href="/"><span class="num">Q</span>{}</a>"#,
            esc(t.to_site.trim_start_matches("◄ "))
        );
        let menu = match self.tab {
            Some(_) if self.admin => format!(
                r#"<nav class="menu">{}{}{}{}{}{}{back}</nav>"#,
                tab("1", Tab::Users, "/admin", t.users),
                tab("2", Tab::Log, "/admin/log", t.log),
                tab("3", Tab::Sections, "/admin/sections", t.sections),
                tab(
                    "4",
                    Tab::Player,
                    "/admin/player",
                    crate::player::texts(t).tab
                ),
                tab(
                    "5",
                    Tab::Storage,
                    "/admin/storage",
                    crate::storage::tab_name(t)
                ),
                tab("6", Tab::Profile, "/account", t.profile),
            ),
            Some(_) => format!(
                r#"<nav class="menu">{}{back}</nav>"#,
                tab("1", Tab::Profile, "/account", t.profile),
            ),
            None => format!(r#"<nav class="menu">{back}</nav>"#),
        };
        format!(
            r#"<!DOCTYPE html>
<html lang="{code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow, noarchive, nosnippet, noimageindex">
<meta name="color-scheme" content="dark">
<title>{title} · Quasar Radio</title>
{fonts}
<style>{CSS}</style>
</head>
<body>
<header class="top"><span><a class="brand" href="/">✱ quasar radio</a> <span class="dim">/</span> {title}</span><span class="right">{user}<span class="langs">{langs}</span></span></header>
{menu}
<main{single}>
{body}
</main>
<footer class="keys">{keys}</footer>
<script src="{script}" defer></script>
</body>
</html>
"#,
            code = t.code,
            script = admin_js_url(),
            title = esc(self.title),
            single = if self.single {
                r#" class="single""#
            } else {
                ""
            },
            body = self.body,
        )
    }
}

/// A pane: a rounded frame with its title in the top line (`legend`, already HTML).
pub fn frame(class: &str, legend: &str, inner: &str) -> String {
    format!(r#"<fieldset class="pane {class}"><legend>{legend}</legend>{inner}</fieldset>"#)
}

/// The pages' style: black, grey frames, cyan for names, a blue selection bar; the site's
/// own fonts.
const CSS: &str = r#"
:root { --bg: #000; --fg: #c9ccd1; --dim: #7d828c; --line: #4a4f58; --hi: #f2f4f7;
  --cyan: #7fd4f5; --sel: #2e3b63; --key: #4c6fd8; --ok: #8bd17c; --bad: #ff6b6b; --gold: #f5c76b; }
* { box-sizing: border-box; }
html, body { margin: 0; background: var(--bg); color: var(--fg); }
body { font: 15px/1.45 "JetBrains Mono", "JetBrains Mono Box", ui-monospace, monospace;
  min-height: 100vh; display: flex; flex-direction: column; }
a { color: var(--cyan); text-decoration: none; }
a:hover { text-decoration: underline; }
a:focus-visible, button:focus-visible { outline: 2px solid var(--cyan); outline-offset: 2px; }
.dim { color: var(--dim); }
.top { display: flex; justify-content: space-between; gap: .3rem 1rem; flex-wrap: wrap;
  padding: .35rem .9rem; border-bottom: 1px solid #2f7d4a; color: var(--dim); }
.top .brand { color: var(--cyan); font-weight: 600; }
.top .right { display: flex; gap: .4rem 1rem; align-items: center; flex-wrap: wrap; }
.top .who { color: var(--fg); }
.langs .cur { color: var(--hi); }
.menu { display: flex; gap: .2rem; flex-wrap: wrap; align-items: center; padding: .25rem .6rem;
  background: #0d111c; border-bottom: 1px solid #1f2533; }
.menu a, .menu .off { padding: .05rem .6rem; border-radius: 4px; color: var(--fg); }
.menu a:hover { background: #1b2238; text-decoration: none; }
.menu a.cur { background: var(--sel); color: var(--hi); font-weight: 600; }
.menu a.back { margin-left: auto; }
.menu .off { color: #4d525c; cursor: default; }
.checks { display: flex; flex-wrap: wrap; gap: .1rem 1.2rem; }
.checks label { white-space: nowrap; cursor: pointer; }
.checks .n { color: var(--dim); }
input[type=checkbox], input[type=radio] { accent-color: var(--cyan); }
.form-kv dd { margin-bottom: .35rem; min-width: 0; }
/* the folders to pick: folded (open when some are ticked), by library, one a line */
details.folders > summary { cursor: pointer; color: var(--cyan); }
details.folders .lib-h { color: var(--hi); margin: .5rem 0 .1rem; }
details.folders .list { max-height: 24rem; overflow: auto; border-left: 1px solid var(--line); padding-left: .6rem; }
details.folders .list label { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: pointer; }
details.folders .list .n { color: var(--dim); }
.row .path { color: var(--dim); margin-left: .6rem; }
.msg { margin: 0 0 .6rem; }
.menu .num { color: var(--gold); margin-right: .45rem; }
.menu .off .num { color: inherit; }
main { flex: 1; display: grid; grid-template-columns: minmax(18rem, 38%) 1fr; gap: .6rem; padding: .6rem; }
main.single { grid-template-columns: 1fr; align-content: start; max-width: 48rem; margin: 0 auto; width: 100%; }
.side { display: grid; gap: .6rem; align-content: start; min-width: 0; }
.pane { border: 1px solid var(--line); border-radius: 6px; margin: 0; padding: .35rem .7rem .6rem; min-width: 0; }
.pane legend { padding: 0 .35rem; color: var(--hi); font-weight: 600; }
.pane.focus { border-color: #8a96b8; }
.list { padding: .3rem .2rem; }
.row { display: flex; justify-content: space-between; gap: .8rem; padding: .05rem .5rem;
  color: var(--fg); border-radius: 3px; white-space: nowrap; }
.row span:first-child { overflow: hidden; text-overflow: ellipsis; }
.row:hover { background: #1b2238; text-decoration: none; }
.row.sel { background: var(--sel); color: var(--hi); font-weight: 600; }
.row .mark { color: var(--dim); }
/* the triangles (tri()): the solid ◀ ▶ ▲ ▼ of the box font, narrowed to an even triangle */
.tri { display: inline-block; width: 1ch; text-align: center; line-height: 0; font-weight: normal;
  font-family: "JetBrains Mono Box", "JetBrains Mono", monospace; }
.tri-h { transform: scaleX(.866); }
.tri-v { transform: scaleY(.866); }
dl.kv { display: grid; grid-template-columns: max-content 1fr; gap: .1rem 1.2rem; margin: .2rem 0 .8rem; }
dl.kv dt { color: var(--dim); }
dl.kv dd { margin: 0; color: var(--hi); overflow-wrap: anywhere; }
.pk { display: flex; flex-wrap: wrap; gap: .2rem 1.6ch; align-items: baseline; margin: .2rem 0; }
.pk .pk-name { color: var(--hi); min-width: 18ch; }
.pk form { margin-left: auto; }
.ok { color: var(--ok); } .bad { color: var(--bad); } .gold { color: var(--gold); }
.actions { display: flex; gap: .6rem 1.2rem; flex-wrap: wrap; align-items: center; }
.actions .push { margin-left: auto; }
.actions.spaced { margin-top: .9rem; }
.actions.order { margin: .6rem 0 .2rem; padding: 0 .4rem; gap: .6rem; }
.actions.order .note { margin: 0; }
form { display: inline; margin: 0; }
button { font: inherit; color: var(--hi); background: #1f2a4a; border: 1px solid #5468a8;
  border-radius: 5px; padding: .15rem .8rem; cursor: pointer; transition: background .12s, border-color .12s; }
button:hover { background: #2c3c6b; border-color: #8ea2e6; }
button.danger { background: #3a1a1f; border-color: #a8505a; }
button.danger:hover { background: #55232b; border-color: #e07a85; }
button.link { background: none; border: none; color: var(--cyan); padding: 0; }
button.link:hover { text-decoration: underline; background: none; }
button.link.danger { color: #e07a85; }
.keys { display: flex; gap: .3rem 1.2rem; flex-wrap: wrap; padding: .3rem .9rem; border-top: 1px solid #2b2f36; color: var(--dim); }
.keys .key { font: inherit; color: var(--dim); background: none; border: 0; padding: 0; border-radius: 3px; }
.keys a.key:hover, .keys button.key:hover { color: var(--hi); text-decoration: none; background: none; }
.keys button.key { cursor: pointer; }
kbd { font: inherit; background: var(--key); color: #fff; border-radius: 3px; padding: 0 .35rem; margin-right: .35rem; }
.legend-line { display: flex; gap: 1.2rem; flex-wrap: wrap; color: var(--dim); }
.entries { display: grid; grid-template-columns: max-content max-content 1fr; gap: .05rem 1rem; margin: .2rem 0; }
p { margin: .3rem 0 .6rem; }
input[type=text], input[type=search] { font: inherit; color: var(--hi); background: #0d111c; border: 1px solid var(--line);
  border-radius: 4px; padding: .1rem .5rem; width: 18rem; max-width: 100%; }
input[type=text].short { width: 7rem; }
/* the files a user took: hour, name (cut to the frame), size; where from under them */
.files { display: grid; grid-template-columns: max-content minmax(0, 1fr) max-content; gap: .05rem 1rem; margin: .2rem 0; }
.files .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.files .size { text-align: right; }
.files .from { grid-column: 2 / 4; margin-bottom: .3rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
form.limits { display: flex; flex-wrap: wrap; gap: .4rem 1rem; align-items: center; }
input[type=text]:focus, input[type=search]:focus { outline: 2px solid var(--cyan); outline-offset: 1px; border-color: var(--cyan); }
form.inline { display: flex; gap: .6rem; flex-wrap: wrap; align-items: center; }
.note { color: var(--dim); font-size: 13px; margin: .3rem 0 0; overflow-wrap: anywhere; }
/* Nothing leaves the window: every box may shrink below its content, long words (an
   e-mail, a path, a name without spaces) break, a line kept whole (a list row) is cut
   with "…", and whatever still does not fit scrolls inside its own frame. */
main { grid-template-columns: minmax(min(18rem, 100%), 38%) minmax(0, 1fr); }
/* the bar between the two columns (`ADMIN_JS` puts it there): the border moves; unseen
   until the pointer is over it (or it is dragged, or has the keyboard) */
main.split2 { grid-template-columns: minmax(min(12rem, 100%), var(--left, 38%)) .6rem minmax(0, 1fr); column-gap: 0; }
.split { position: relative; cursor: col-resize; touch-action: none; }
.split::before { content: ""; position: absolute; top: 0; bottom: 0; left: calc(50% - 1px); width: 2px; border-radius: 1px; }
.split:hover::before, .split:focus-visible::before, .split.drag::before { background: var(--cyan); }
.split:focus-visible { outline: none; }
body.dragging { cursor: col-resize; user-select: none; }
/* the keyboard: the frame being worked in, the field in it (a box with its label) */
.pane.on { border-color: var(--cyan); }
.pane.on > legend { color: var(--cyan); }
input:focus-visible, summary:focus-visible { outline: 2px solid var(--cyan); outline-offset: 2px; }
label:has(> input:focus-visible) { background: var(--sel); color: var(--hi); }
label:has(> input:focus-visible) > input { outline: none; }
details.folders .find { display: block; width: 100%; max-width: 28rem; margin: .4rem 0; }
details.folders [hidden] { display: none !important; }
/* who sees the section: only with «only the users ticked» */
.form-kv:has(input[name=access][value=users]:not(:checked)) .only-users { display: none; }
main > *, .side > *, .pane *, .top *, .menu *, .keys * { min-width: 0; }
.pane { overflow-x: auto; overflow-wrap: anywhere; }
.top, .menu, .keys { overflow-wrap: anywhere; }
.checks label { white-space: normal; }
dl.kv { grid-template-columns: minmax(0, max-content) minmax(0, 1fr); }
/* a row: time, event, address; the event gives way first, the address keeps its width */
.entries { grid-template-columns: max-content minmax(0, 1fr) minmax(9ch, max-content); }
.row > span { overflow: hidden; text-overflow: ellipsis; }
/* a page of one wide pane: the storage's charts */
main:has(> .wide) { grid-template-columns: minmax(0, 1fr); align-content: start; }
.picks { display: flex; flex-wrap: wrap; gap: .3rem 2rem; margin: .2rem 0 .8rem; }
.picks nav { display: flex; flex-wrap: wrap; gap: .2rem; }
.picks a { padding: .05rem .6rem; border-radius: 4px; }
.picks a.cur { background: var(--sel); color: var(--hi); }
.store { margin: 0 0 1.6rem; }
.store h3 { margin: 0 0 .3rem; font-size: 1rem; color: var(--gold); }
.store .cap { margin: .5rem 0 0; color: var(--dim); font-size: 13px; }
.store [hidden] { display: none; }
.cards { display: flex; flex-wrap: wrap; gap: .4rem 2rem; margin: 0; }
.cards dt { color: var(--dim); font-size: 13px; }
.cards dd { margin: 0; color: var(--hi); }
.cards .p50 dd { color: var(--cyan); } .cards .p95 dd { color: var(--gold); } .cards .worst dd { color: #a994e6; }
.cards .bad dd { color: var(--bad); } .cards .gold dd { color: var(--gold); }
.store .uplot, .store .u-legend { font: inherit; }
.store .u-legend { font-size: 13px; text-align: left; margin: 0 0 0 64px; color: var(--dim); }
.store .u-legend .u-value { color: var(--fg); min-width: 8ch; text-align: left; }
@media (max-width: 44rem) {
  .store .u-legend { margin-left: 0; }
  main, main.split2 { grid-template-columns: minmax(0, 1fr); }
  .split { display: none; }
  .keys { display: none; }
  /* narrow: time and event, the address on a line of its own under them */
  .entries { grid-template-columns: max-content minmax(0, 1fr); }
  .entries > :nth-child(3n) { grid-column: 1 / -1; margin-bottom: .3rem; }
}
"#;

/// The texts of the application's pages in a language; the languages and their codes are
/// the site's (`sitegen::html::LANGS`): English (the site's root), Ukrainian, Russian.
pub struct Text {
    /// `lang` (and the `lang` cookie the site keeps the choice in).
    pub code: &'static str,
    pub label: &'static str,
    pub admin: &'static str,
    pub to_site: &'static str,
    pub sign_out: &'static str,
    pub sign_in_again: &'static str,
    pub users: &'static str,
    pub log: &'static str,
    pub sections: &'static str,
    pub soon: &'static str,
    pub nobody: &'static str,
    pub details: &'static str,
    pub legend: &'static str,
    pub email: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub status: &'static str,
    pub first: &'static str,
    pub last: &'static str,
    pub administrator: &'static str,
    pub user: &'static str,
    pub blocked: &'static str,
    pub active: &'static str,
    pub block: &'static str,
    pub unblock: &'static str,
    pub you: &'static str,
    pub users_note: &'static str,
    pub select: &'static str,
    pub recent: &'static str,
    pub empty: &'static str,
    pub ev_in: &'static str,
    pub ev_blocked: &'static str,
    pub ev_failed: &'static str,
    pub ev_out: &'static str,
    /// A session used from another address or browser.
    pub ev_moved: &'static str,
    /// The profile's sessions: the frame, a row's "signed in" and "active", the
    /// browser's own, end one, end the others, done; the admin's "end all".
    pub sessions: &'static str,
    pub sess_since: &'static str,
    pub sess_used: &'static str,
    pub this_device: &'static str,
    pub end_session: &'static str,
    pub end_others: &'static str,
    pub sessions_note: &'static str,
    pub sessions_ended: &'static str,
    pub end_all: &'static str,
    /// A user went past a limit; the admin card's frame of files taken (24 h): its
    /// title, the summary (`{n}` files, `{gb}`), none.
    pub ev_limit: &'static str,
    pub files_day: &'static str,
    pub files_summary: &'static str,
    pub files_none: &'static str,
    /// Limits on the added libraries' files: a user's (title), everyone's (title), the
    /// two fields, the hints (`{files}`, `{gb}`: what an empty field means), an
    /// administrator's, a value not taken.
    pub limits: &'static str,
    pub limits_site: &'static str,
    pub limit_files: &'static str,
    pub limit_gb: &'static str,
    pub limits_user_hint: &'static str,
    pub limits_site_hint: &'static str,
    pub limits_admin: &'static str,
    pub limits_bad: &'static str,
    pub time: &'static str,
    pub event: &'static str,
    pub ip: &'static str,
    pub browser: &'static str,
    pub why: &'static str,
    pub all_entries: &'static str,
    /// `{days}`: how long entries are kept.
    pub log_note: &'static str,
    pub key_select: &'static str,
    pub key_block: &'static str,
    pub key_menu: &'static str,
    /// The keys of the forms: Enter into the fields, Esc back to the list, save, order (the
    /// sections), a new one, delete, rescan, find in a list (also the find field's hint).
    pub key_fields: &'static str,
    pub key_back: &'static str,
    pub key_save: &'static str,
    pub key_order: &'static str,
    pub key_new: &'static str,
    pub key_delete: &'static str,
    pub key_rescan: &'static str,
    pub key_find: &'static str,
    pub sign_in: &'static str,
    pub unavailable: &'static str,
    pub cancelled: &'static str,
    pub incomplete: &'static str,
    pub failed: &'static str,
    /// The database does not answer: what still works, and what does not.
    pub db_down: &'static str,
    pub stale_form: &'static str,
    pub profile: &'static str,
    pub nick: &'static str,
    pub google_name: &'static str,
    pub save: &'static str,
    pub nick_hint: &'static str,
    pub saved: &'static str,
    pub nick_taken: &'static str,
    pub nick_invalid: &'static str,
    /// The profile's sections: what a tick does.
    pub sections_own: &'static str,
    /// The sections tab.
    pub s: SecText,
    /// Passkeys: the profile's list, the messages of their ceremonies.
    pub pk: PkText,
    /// The site's app on a phone: its sign-in and the devices.
    pub app: AppText,
}

/// The texts of passkeys.
pub struct PkText {
    pub title: &'static str,
    pub hint: &'static str,
    pub add: &'static str,
    pub none: &'static str,
    pub added_on: &'static str,
    pub used: &'static str,
    pub never: &'static str,
    pub delete: &'static str,
    pub confirm: &'static str,
    pub added: &'static str,
    pub deleted: &'static str,
    pub unsupported: &'static str,
    pub failed: &'static str,
    pub limit: &'static str,
    /// The browser refused: this authenticator has a passkey here already.
    pub exists: &'static str,
    pub unknown: &'static str,
    pub sign_in_failed: &'static str,
}

/// The texts of the app's sign-in and of the devices list.
pub struct AppText {
    pub title: &'static str,
    pub beta: &'static str,
    /// The sign-in page (`signin`): what it is for, its buttons.
    pub lead: &'static str,
    pub google: &'static str,
    pub passkey: &'static str,
    /// Signed in on the site already: go on as this user, or as another.
    pub go_on: &'static str,
    pub other: &'static str,
    pub explain: &'static str,
    pub cancel: &'static str,
    pub failed: &'static str,
    pub cancelled: &'static str,
    pub blocked: &'static str,
    /// Signed in: the way back to the app.
    pub done: &'static str,
    pub back: &'static str,
    pub back_note: &'static str,
    pub devices: &'static str,
    pub devices_none: &'static str,
    pub revoke: &'static str,
    pub revoke_confirm: &'static str,
    pub revoked: &'static str,
    pub busy: &'static str,
}

/// The texts of the sections tab.
pub struct SecText {
    pub new: &'static str,
    pub new_title: &'static str,
    pub root: &'static str,
    pub shown: &'static str,
    pub hidden: &'static str,
    pub id: &'static str,
    pub id_hint: &'static str,
    pub path: &'static str,
    pub path_hint: &'static str,
    pub label: &'static str,
    pub banner: &'static str,
    /// `{chars}`: the characters the banner font has.
    pub banner_hint: &'static str,
    pub visible: &'static str,
    /// Who sees the section: the field, then everyone, signed-in, the users ticked, the
    /// administrators.
    pub access: [&'static str; 5],
    pub users: &'static str,
    pub users_hint: &'static str,
    /// In place of the users when there are none yet.
    pub no_users: &'static str,
    pub source: &'static str,
    pub from_libraries: &'static str,
    pub local: &'static str,
    pub kinds: &'static str,
    /// MP3, tracker modules, ZX music, FLAC, DSD, WAV, Ogg, AAC, VGM, MIDI (`KINDS`
    /// order).
    pub kind_names: [&'static str; podscan::catalog::KINDS.len()],
    pub libraries: &'static str,
    /// Under the libraries and under the folders: what nothing ticked means.
    pub libs_hint: &'static str,
    pub folders_hint: &'static str,
    /// In place of the folders before the first scan.
    pub no_folders: &'static str,
    pub folders: &'static str,
    /// The folders' fold, closed: how many are ticked (`{n}`) of all (`{all}`).
    pub folders_picked: &'static str,
    /// The users' fold: how many are ticked (`{n}`) of all (`{all}`).
    pub users_picked: &'static str,
    pub podcasts: &'static str,
    pub up: &'static str,
    pub down: &'static str,
    /// Before ▲ ▼ under the list: what the order is for.
    pub order: &'static str,
    pub delete: &'static str,
    pub confirm_delete: &'static str,
    pub library: &'static str,
    pub scanned: &'static str,
    pub never: &'static str,
    pub scanning: &'static str,
    pub rescan: &'static str,
    pub folders_found: &'static str,
    pub note: &'static str,
    pub saved: &'static str,
    pub deleted: &'static str,
    pub rescan_started: &'static str,
    /// The last scan failed (its error after it), and what to do.
    pub scan_failed: &'static str,
    pub scan_failed_note: &'static str,
    /// Why a section was not saved, by `check_sections`' code.
    pub errors: [(&'static str, &'static str); 14],
}

pub const TEXTS: [Text; 3] = [
    Text {
        code: "en",
        label: "EN",
        admin: "admin",
        to_site: "◄ to the site",
        sign_out: "sign out",
        sign_in_again: "sign in again",
        users: "Users",
        log: "Sign-in log",
        sections: "Sections",
        soon: "coming soon",
        nobody: "nobody yet",
        details: "Details",
        legend: "Legend",
        email: "e-mail",
        name: "name",
        role: "role",
        status: "status",
        first: "first sign-in",
        last: "last",
        administrator: "administrator",
        user: "user",
        blocked: "blocked",
        active: "active",
        block: "Block",
        unblock: "Unblock",
        you: "that's you",
        users_note: "Blocking ends all of the user's sessions at once. Times are in your browser's time zone.",
        select: "select an entry",
        recent: "Recent sign-ins",
        empty: "no entries",
        ev_in: "signed in",
        ev_blocked: "refused: blocked",
        ev_failed: "sign-in failed",
        ev_out: "signed out",
        ev_moved: "session moved: another IP or browser",
        sessions: "Sessions",
        sess_since: "signed in",
        sess_used: "active",
        this_device: "this browser",
        end_session: "end",
        end_others: "sign out everywhere else",
        sessions_note: "Where you are signed in. A session unused for a week ends by itself. One you do not know: end it (and the others).",
        sessions_ended: "Sessions ended.",
        end_all: "end all sessions",
        ev_limit: "limit reached",
        files_day: "Closed files, 24 h",
        files_summary: "{n} files, {gb} GB",
        files_none: "none",
        limits: "Limits",
        limits_site: "Limits for everyone",
        limit_files: "files an hour",
        limit_gb: "GB a day",
        limits_user_hint: "On the added libraries' files. Empty: as for everyone ({files} files an hour, {gb} GB a day); 0: no limit.",
        limits_site_hint: "On the added libraries' files (closed sections), per user. Empty: the program's ({files} files an hour, {gb} GB a day); 0: no limit. Administrators have none.",
        limits_admin: "An administrator: no limits.",
        limits_bad: "A limit is a whole number from 0 to 1000000, or empty.",
        time: "time",
        event: "event",
        ip: "IP",
        browser: "browser",
        why: "reason",
        all_entries: "the whole log ►",
        log_note: "Entries are kept for {days} days, 10 000 at most. Times are in your browser's time zone.",
        key_select: "select",
        key_block: "block",
        key_menu: "menu",
        key_fields: "fields",
        key_back: "list",
        key_save: "save",
        key_order: "order",
        key_new: "new",
        key_delete: "delete",
        key_rescan: "rescan",
        key_find: "find",
        sign_in: "Sign-in",
        unavailable: "Sign-in is unavailable right now, try again later.",
        cancelled: "Sign-in cancelled.",
        incomplete: "An incomplete answer.",
        failed: "Could not sign in. Start again.",
        db_down: "The site's database is not answering: signing in and the closed sections will be back soon. The open sections work.",
        stale_form: "The form is out of date: open the page again.",
        profile: "Profile",
        nick: "nickname",
        google_name: "name (Google)",
        save: "Save",
        nick_hint: "2 to 32 characters: letters, digits, spaces and . _ -. The site shows it instead of your name; empty: the name from Google.",
        saved: "Saved.",
        nick_taken: "Someone already has this nickname.",
        nick_invalid: "Not a nickname: 2 to 32 letters, digits, spaces and . _ -.",
        sections_own: "Untick what you do not need: it leaves your menu here and your lists in the app. Its pages still open, and your favourites and history stay as they are.",
        pk: PkText {
            title: "Passkeys",
            hint: "A passkey lives on this device, on your phone or in a password manager, and signs you in without Google. Add one here after signing in with Google.",
            add: "+ add a passkey",
            none: "none yet",
            added_on: "added",
            used: "last used",
            never: "never",
            delete: "delete",
            confirm: "Delete this passkey?",
            added: "Passkey added.",
            deleted: "Passkey deleted.",
            unsupported: "This browser has no passkeys.",
            failed: "Could not add the passkey.",
            limit: "Ten passkeys at most, or this one is added already.",
            exists: "This device already has a passkey for this site.",
            unknown: "This passkey is not known here: sign in with Google and add it in the profile.",
            sign_in_failed: "Could not sign in with the passkey.",
        },
        app: AppText {
            title: "Quasar Player",
            beta: "beta",
            lead: "Sign in to see your sections in the app.",
            google: "Continue with Google",
            passkey: "Sign in with a passkey",
            go_on: "Continue",
            other: "Another Google account",
            explain: "The app will see the same sections and files as you do on the site. You can sign it out in your profile at any time.",
            cancel: "Cancel",
            failed: "Could not sign in. Try again.",
            cancelled: "Sign-in cancelled.",
            blocked: "This account is blocked.",
            done: "You are signed in.",
            back: "Back to the app",
            back_note: "If the app has not opened by itself, tap the button.",
            devices: "Apps",
            devices_none: "no app signed in",
            revoke: "revoke",
            revoke_confirm: "Sign this app out?",
            revoked: "The app is signed out.",
            busy: "Too many sign-ins at once: try again in a minute.",
        },
        s: SecText {
            new: "+ new section",
            new_title: "New section",
            root: "the site's root",
            shown: "shown",
            hidden: "hidden",
            id: "id",
            id_hint: "a-z, 0-9, -; can't be changed later",
            path: "path",
            path_hint: "the address: /<path>/; empty — the site's root",
            label: "label",
            banner: "banner",
            banner_hint: "two lines of the pixel font: {chars}",
            visible: "show on the site",
            access: [
                "access",
                "everyone",
                "signed-in visitors",
                "only the users ticked",
                "only administrators",
            ],
            users: "users",
            users_hint: "who sees the section and its files (administrators too: only when ticked); everyone else gets «not found»",
            no_users: "nobody has signed in yet",
            source: "source",
            from_libraries: "from the libraries",
            local: "the visitor's own folder (LOCAL)",
            kinds: "files",
            kind_names: [
                "MP3",
                "tracker modules",
                "ZX Spectrum music",
                "FLAC",
                "DSD",
                "WAV",
                "Ogg (Vorbis, Opus)",
                "AAC (M4A)",
                "VGM (OPL)",
                "MIDI",
            ],
            libraries: "libraries",
            libs_hint: "where the files come from: media — podcasts, modules — tracker music, ay — ZX Spectrum music, the others — albums added at start (--library); none ticked — media, modules and ay",
            folders_hint: "a finer choice than the libraries: the section gets only the folders (podcasts, authors, albums) ticked here; none ticked — every folder of the libraries above",
            no_folders: "the folders appear after the scan (a minute or so)",
            folders: "folders",
            folders_picked: "only some folders: {n} of {all} ticked",
            users_picked: "{n} of {all} ticked",
            podcasts: "group episodes by podcast",
            up: "▲ up",
            down: "▼ down",
            order: "order in the switcher:",
            delete: "Delete",
            confirm_delete: "Delete this section?",
            library: "Libraries",
            scanned: "last scan",
            never: "not yet",
            scanning: "scanning…",
            rescan: "Rescan",
            folders_found: "folders",
            note: "A change is on the site at once: the folders of the last scan are split again. New files in the libraries need a rescan.",
            saved: "Saved: the site is being updated.",
            deleted: "Deleted.",
            rescan_started: "Scanning the libraries: the site keeps the old data until it is done.",
            scan_failed: "The last scan failed",
            scan_failed_note: "The site shows what it had before it; a scan is tried again in 10 minutes. A library emptied on purpose: Rescan takes it as it is.",
            errors: [
                ("id", "The id: a-z, 0-9 and -, up to 32."),
                (
                    "path",
                    "The path: a-z, 0-9 and -, not one the site uses itself (dir, podcast, ru, ua, media, admin…); the visitor's folder can't be the root.",
                ),
                ("label", "The label: up to 16 characters, no < > &."),
                ("banner", "The banner: two lines, up to 12 characters each."),
                ("banner-chars", "The banner's font has only: {chars}."),
                ("kinds", "Tick at least one kind of files."),
                ("libraries", "Unknown library."),
                ("folders", "Unknown folder."),
                ("id-taken", "Another section has this id."),
                ("path-taken", "Another section has this path."),
                ("root-hidden", "The site's root can't be hidden or closed."),
                ("users", "Unknown user."),
                (
                    "no-root",
                    "The site needs a root: a section with an empty path.",
                ),
                ("gone", "No such section any more."),
            ],
        },
    },
    Text {
        code: "uk",
        label: "UA",
        admin: "адмінка",
        to_site: "◄ на сайт",
        sign_out: "вийти",
        sign_in_again: "увійти знову",
        users: "Користувачі",
        log: "Журнал входів",
        sections: "Розділи",
        soon: "незабаром",
        nobody: "поки нікого",
        details: "Подробиці",
        legend: "Позначення",
        email: "e-mail",
        name: "ім'я",
        role: "роль",
        status: "стан",
        first: "перший вхід",
        last: "останній",
        administrator: "адміністратор",
        user: "користувач",
        blocked: "заблокований",
        active: "активний",
        block: "Заблокувати",
        unblock: "Розблокувати",
        you: "це ви",
        users_note: "Блокування одразу закриває всі сесії користувача. Час — у часовому поясі браузера.",
        select: "виберіть запис",
        recent: "Останні входи",
        empty: "записів немає",
        ev_in: "увійшов",
        ev_blocked: "відмова: заблокований",
        ev_failed: "вхід не вдався",
        ev_out: "вийшов",
        ev_moved: "сесія змінила IP або браузер",
        sessions: "Сесії",
        sess_since: "вхід",
        sess_used: "активність",
        this_device: "цей браузер",
        end_session: "завершити",
        end_others: "вийти на всіх інших пристроях",
        sessions_note: "Де ви ввійшли. Сесія, якою не користувалися тиждень, завершується сама. Незнайому завершіть (і решту).",
        sessions_ended: "Сесії завершено.",
        end_all: "завершити всі сесії",
        ev_limit: "досягнуто ліміту",
        files_day: "Закриті файли, 24 год",
        files_summary: "файлів: {n}, {gb} ГБ",
        files_none: "немає",
        limits: "Ліміти",
        limits_site: "Ліміти для всіх",
        limit_files: "файлів на годину",
        limit_gb: "ГБ на добу",
        limits_user_hint: "На файли доданих медіатек. Порожньо — як у всіх ({files} файлів на годину, {gb} ГБ на добу); 0 — без ліміту.",
        limits_site_hint: "На файли доданих медіатек (закриті розділи), для кожного користувача. Порожньо — як у програми ({files} файлів на годину, {gb} ГБ на добу); 0 — без ліміту. Адміністраторів ліміти не стосуються.",
        limits_admin: "Адміністратор: без лімітів.",
        limits_bad: "Ліміт — ціле число від 0 до 1000000 або порожньо.",
        time: "час",
        event: "подія",
        ip: "IP",
        browser: "браузер",
        why: "причина",
        all_entries: "увесь журнал ►",
        log_note: "Записи зберігаються {days} днів, не більше 10 000. Час — у часовому поясі браузера.",
        key_select: "вибір",
        key_block: "блокування",
        key_menu: "меню",
        key_fields: "поля",
        key_back: "список",
        key_save: "зберегти",
        key_order: "порядок",
        key_new: "новий",
        key_delete: "видалити",
        key_rescan: "сканувати",
        key_find: "пошук",
        sign_in: "Вхід",
        unavailable: "Вхід зараз недоступний, спробуйте пізніше.",
        cancelled: "Вхід скасовано.",
        incomplete: "Неповна відповідь.",
        failed: "Увійти не вдалося. Почніть вхід знову.",
        db_down: "База сайту не відповідає: вхід і закриті розділи скоро повернуться. Відкриті розділи працюють.",
        stale_form: "Форма застаріла: відкрийте сторінку знову.",
        profile: "Профіль",
        nick: "нік",
        google_name: "ім'я (Google)",
        save: "Зберегти",
        nick_hint: "Від 2 до 32 символів: літери, цифри, пробіли та . _ -. Сайт показує його замість імені; порожній — ім'я з Google.",
        saved: "Збережено.",
        nick_taken: "Такий нік уже є в іншого користувача.",
        nick_invalid: "Це не нік: від 2 до 32 літер, цифр, пробілів та . _ -.",
        sections_own: "Зніміть позначку з непотрібного: воно зникне з вашого меню тут і зі списків у застосунку. Сторінки відкриватимуться, як і раніше, обране та історія залишаться.",
        pk: PkText {
            title: "Passkey",
            hint: "Passkey живе на цьому пристрої, на телефоні чи в менеджері паролів і пускає без Google. Додайте його тут, увійшовши через Google.",
            add: "+ додати passkey",
            none: "поки немає",
            added_on: "додано",
            used: "востаннє",
            never: "ніколи",
            delete: "видалити",
            confirm: "Видалити цей passkey?",
            added: "Passkey додано.",
            deleted: "Passkey видалено.",
            unsupported: "Цей браузер не вміє passkey.",
            failed: "Не вдалося додати passkey.",
            limit: "Не більше десяти passkey, або цей уже додано.",
            exists: "На цьому пристрої вже є passkey для цього сайту.",
            unknown: "Цей passkey тут невідомий: увійдіть через Google і додайте його в профілі.",
            sign_in_failed: "Не вдалося увійти з passkey.",
        },
        app: AppText {
            title: "Quasar Player",
            beta: "бета",
            lead: "Увійдіть, щоб бачити у застосунку свої розділи.",
            google: "Увійти через Google",
            passkey: "Увійти з passkey",
            go_on: "Продовжити",
            other: "Інший акаунт Google",
            explain: "Застосунок бачитиме ті самі розділи й файли, що й ви на сайті. Вийти з нього можна у профілі будь-коли.",
            cancel: "Скасувати",
            failed: "Увійти не вдалося. Спробуйте ще раз.",
            cancelled: "Вхід скасовано.",
            blocked: "Цей обліковий запис заблоковано.",
            done: "Ви ввійшли.",
            back: "Повернутися до застосунку",
            back_note: "Якщо застосунок не відкрився сам, натисніть кнопку.",
            devices: "Застосунки",
            devices_none: "жоден застосунок не ввійшов",
            revoke: "відкликати",
            revoke_confirm: "Вийти з цього застосунку?",
            revoked: "Застосунок вийшов.",
            busy: "Забагато входів одночасно: спробуйте за хвилину.",
        },
        s: SecText {
            new: "+ новий розділ",
            new_title: "Новий розділ",
            root: "корінь сайту",
            shown: "показаний",
            hidden: "прихований",
            id: "id",
            id_hint: "a-z, 0-9, -; потім не змінюється",
            path: "шлях",
            path_hint: "адреса: /<шлях>/; порожній — корінь сайту",
            label: "підпис",
            banner: "банер",
            banner_hint: "два рядки піксельного шрифту: {chars}",
            visible: "показувати на сайті",
            access: [
                "доступ",
                "усім",
                "тим, хто ввійшов",
                "лише позначеним користувачам",
                "лише адміністраторам",
            ],
            users: "користувачі",
            users_hint: "хто бачить розділ і його файли (адміністратори теж — лише позначені); решта отримує «не знайдено»",
            no_users: "ще ніхто не входив",
            source: "джерело",
            from_libraries: "з медіатек",
            local: "тека відвідувача (LOCAL)",
            kinds: "файли",
            kind_names: [
                "MP3",
                "трекерні модулі",
                "музика ZX Spectrum",
                "FLAC",
                "DSD",
                "WAV",
                "Ogg (Vorbis, Opus)",
                "AAC (M4A)",
                "VGM (OPL)",
                "MIDI",
            ],
            libraries: "медіатеки",
            libs_hint: "звідки беруться файли: media — подкасти, modules — трекерна музика, ay — музика ZX Spectrum, інші — альбоми, додані під час запуску (--library); нічого не позначено — media, modules і ay",
            folders_hint: "точніший вибір, ніж медіатеки: у розділі лише позначені тут теки (подкасти, автори, альбоми); нічого не позначено — усі теки медіатек вище",
            no_folders: "теки з'являться після сканування (приблизно хвилина)",
            folders: "теки",
            folders_picked: "лише деякі теки: позначено {n} з {all}",
            users_picked: "позначено {n} з {all}",
            podcasts: "групувати епізоди за подкастами",
            up: "▲ вище",
            down: "▼ нижче",
            order: "порядок у перемикачі:",
            delete: "Видалити",
            confirm_delete: "Видалити цей розділ?",
            library: "Медіатеки",
            scanned: "останнє сканування",
            never: "ще не було",
            scanning: "сканую…",
            rescan: "Пересканувати",
            folders_found: "тек",
            note: "Зміна одразу на сайті: теки останнього сканування діляться заново. Нові файли в медіатеках — після пересканування.",
            saved: "Збережено: сайт оновлюється.",
            deleted: "Видалено.",
            rescan_started: "Сканую медіатеки: доки не закінчу, сайт працює на старих даних.",
            scan_failed: "Останнє сканування не вдалося",
            scan_failed_note: "Сайт показує те, що було до нього; наступна спроба — за 10 хвилин. Медіатеку спорожнили навмисно — «Пересканувати» прийме її як є.",
            errors: [
                ("id", "id: a-z, 0-9 та -, до 32."),
                (
                    "path",
                    "Шлях: a-z, 0-9 та -, не той, що сайт використовує сам (dir, podcast, ru, ua, media, admin…); тека відвідувача не може бути коренем.",
                ),
                ("label", "Підпис: до 16 символів, без < > &."),
                ("banner", "Банер: два рядки, до 12 символів кожен."),
                ("banner-chars", "У шрифті банера є лише: {chars}."),
                ("kinds", "Позначте хоча б один вид файлів."),
                ("libraries", "Невідома медіатека."),
                ("folders", "Невідома тека."),
                ("id-taken", "Такий id уже є в іншого розділу."),
                ("path-taken", "Такий шлях уже є в іншого розділу."),
                ("root-hidden", "Корінь сайту не можна приховати чи закрити."),
                ("users", "Невідомий користувач."),
                (
                    "no-root",
                    "Сайту потрібен корінь: розділ з порожнім шляхом.",
                ),
                ("gone", "Такого розділу вже немає."),
            ],
        },
    },
    Text {
        code: "ru",
        label: "RU",
        admin: "админка",
        to_site: "◄ на сайт",
        sign_out: "выйти",
        sign_in_again: "войти заново",
        users: "Пользователи",
        log: "Журнал входов",
        sections: "Разделы",
        soon: "скоро",
        nobody: "пока никого",
        details: "Подробности",
        legend: "Обозначения",
        email: "e-mail",
        name: "имя",
        role: "роль",
        status: "статус",
        first: "первый вход",
        last: "последний",
        administrator: "администратор",
        user: "пользователь",
        blocked: "заблокирован",
        active: "активен",
        block: "Заблокировать",
        unblock: "Разблокировать",
        you: "это вы",
        users_note: "Блокировка сразу закрывает все сессии пользователя. Время — в часовом поясе браузера.",
        select: "выберите запись",
        recent: "Последние входы",
        empty: "записей нет",
        ev_in: "вошёл",
        ev_blocked: "отказ: заблокирован",
        ev_failed: "вход не удался",
        ev_out: "вышел",
        ev_moved: "сессия сменила IP или браузер",
        sessions: "Сессии",
        sess_since: "вход",
        sess_used: "активность",
        this_device: "этот браузер",
        end_session: "завершить",
        end_others: "выйти на всех других устройствах",
        sessions_note: "Где вы вошли. Сессия, которой не пользовались неделю, завершается сама. Незнакомую завершите (и остальные).",
        sessions_ended: "Сессии завершены.",
        end_all: "завершить все сессии",
        ev_limit: "достигнут лимит",
        files_day: "Закрытые файлы, 24 ч",
        files_summary: "файлов: {n}, {gb} ГБ",
        files_none: "нет",
        limits: "Лимиты",
        limits_site: "Лимиты для всех",
        limit_files: "файлов в час",
        limit_gb: "ГБ в сутки",
        limits_user_hint: "На файлы добавленных медиатек. Пусто — как у всех ({files} файлов в час, {gb} ГБ в сутки); 0 — без лимита.",
        limits_site_hint: "На файлы добавленных медиатек (закрытые разделы), на каждого пользователя. Пусто — как у программы ({files} файлов в час, {gb} ГБ в сутки); 0 — без лимита. Администраторов лимиты не касаются.",
        limits_admin: "Администратор: без лимитов.",
        limits_bad: "Лимит — целое число от 0 до 1000000 или пусто.",
        time: "время",
        event: "событие",
        ip: "IP",
        browser: "браузер",
        why: "причина",
        all_entries: "весь журнал ►",
        log_note: "Записи хранятся {days} дней, не больше 10 000. Время — в часовом поясе браузера.",
        key_select: "выбор",
        key_block: "блокировка",
        key_menu: "меню",
        key_fields: "поля",
        key_back: "список",
        key_save: "сохранить",
        key_order: "порядок",
        key_new: "новый",
        key_delete: "удалить",
        key_rescan: "скан",
        key_find: "поиск",
        sign_in: "Вход",
        unavailable: "Вход сейчас недоступен, попробуйте позже.",
        cancelled: "Вход отменён.",
        incomplete: "Неполный ответ.",
        failed: "Войти не удалось. Начните вход заново.",
        db_down: "База сайта не отвечает: вход и закрытые разделы скоро вернутся. Открытые разделы работают.",
        stale_form: "Форма устарела: откройте страницу заново.",
        profile: "Профиль",
        nick: "ник",
        google_name: "имя (Google)",
        save: "Сохранить",
        nick_hint: "От 2 до 32 символов: буквы, цифры, пробелы и . _ -. Сайт показывает его вместо имени; пустой — имя из Google.",
        saved: "Сохранено.",
        nick_taken: "Такой ник уже есть у другого пользователя.",
        nick_invalid: "Это не ник: от 2 до 32 букв, цифр, пробелов и . _ -.",
        sections_own: "Снимите отметку с ненужного: оно исчезнет из вашего меню здесь и из списков в приложении. Страницы откроются, как и раньше, избранное и история останутся.",
        pk: PkText {
            title: "Passkey",
            hint: "Passkey живёт на этом устройстве, на телефоне или в менеджере паролей и пускает без Google. Добавьте его здесь, войдя через Google.",
            add: "+ добавить passkey",
            none: "пока нет",
            added_on: "добавлен",
            used: "последний раз",
            never: "никогда",
            delete: "удалить",
            confirm: "Удалить этот passkey?",
            added: "Passkey добавлен.",
            deleted: "Passkey удалён.",
            unsupported: "Этот браузер не умеет passkey.",
            failed: "Не удалось добавить passkey.",
            limit: "Не больше десяти passkey, или этот уже добавлен.",
            exists: "На этом устройстве уже есть passkey для этого сайта.",
            unknown: "Этот passkey здесь неизвестен: войдите через Google и добавьте его в профиле.",
            sign_in_failed: "Не удалось войти с passkey.",
        },
        app: AppText {
            title: "Quasar Player",
            beta: "бета",
            lead: "Войдите, чтобы видеть в приложении свои разделы.",
            google: "Войти через Google",
            passkey: "Войти с passkey",
            go_on: "Продолжить",
            other: "Другой аккаунт Google",
            explain: "Приложение будет видеть те же разделы и файлы, что и вы на сайте. Выйти из него можно в профиле в любой момент.",
            cancel: "Отмена",
            failed: "Войти не удалось. Попробуйте ещё раз.",
            cancelled: "Вход отменён.",
            blocked: "Эта учётная запись заблокирована.",
            done: "Вы вошли.",
            back: "Вернуться в приложение",
            back_note: "Если приложение не открылось само, нажмите кнопку.",
            devices: "Приложения",
            devices_none: "ни одно приложение не вошло",
            revoke: "отозвать",
            revoke_confirm: "Выйти из этого приложения?",
            revoked: "Приложение вышло.",
            busy: "Слишком много входов сразу: попробуйте через минуту.",
        },
        s: SecText {
            new: "+ новый раздел",
            new_title: "Новый раздел",
            root: "корень сайта",
            shown: "показан",
            hidden: "скрыт",
            id: "id",
            id_hint: "a-z, 0-9, -; потом не меняется",
            path: "путь",
            path_hint: "адрес: /<путь>/; пустой — корень сайта",
            label: "подпись",
            banner: "баннер",
            banner_hint: "две строки пиксельного шрифта: {chars}",
            visible: "показывать на сайте",
            access: [
                "доступ",
                "всем",
                "вошедшим",
                "только отмеченным пользователям",
                "только администраторам",
            ],
            users: "пользователи",
            users_hint: "кто видит раздел и его файлы (администраторы тоже — только отмеченные); остальные получают «не найдено»",
            no_users: "ещё никто не входил",
            source: "источник",
            from_libraries: "из медиатек",
            local: "папка посетителя (LOCAL)",
            kinds: "файлы",
            kind_names: [
                "MP3",
                "трекерные модули",
                "музыка ZX Spectrum",
                "FLAC",
                "DSD",
                "WAV",
                "Ogg (Vorbis, Opus)",
                "AAC (M4A)",
                "VGM (OPL)",
                "MIDI",
            ],
            libraries: "медиатеки",
            libs_hint: "откуда берутся файлы: media — подкасты, modules — трекерная музыка, ay — музыка ZX Spectrum, остальные — альбомы, добавленные при запуске (--library); ничего не отмечено — media, modules и ay",
            folders_hint: "выбор точнее, чем медиатеки: в разделе только отмеченные здесь папки (подкасты, авторы, альбомы); ничего не отмечено — все папки медиатек выше",
            no_folders: "папки появятся после скана (примерно минута)",
            folders: "папки",
            folders_picked: "только некоторые папки: отмечено {n} из {all}",
            users_picked: "отмечено {n} из {all}",
            podcasts: "группировать эпизоды по подкастам",
            up: "▲ выше",
            down: "▼ ниже",
            order: "порядок в переключателе:",
            delete: "Удалить",
            confirm_delete: "Удалить этот раздел?",
            library: "Медиатеки",
            scanned: "последний скан",
            never: "ещё не было",
            scanning: "сканирую…",
            rescan: "Пересканировать",
            folders_found: "папок",
            note: "Правка сразу на сайте: папки последнего скана делятся заново. Новые файлы в медиатеках — после пересканирования.",
            saved: "Сохранено: сайт обновляется.",
            deleted: "Удалено.",
            rescan_started: "Сканирую медиатеки: пока не закончу, сайт работает на старых данных.",
            scan_failed: "Последний скан не удался",
            scan_failed_note: "Сайт показывает то, что было до него; следующая попытка — через 10 минут. Медиатеку опустошили намеренно — «Пересканировать» примет её как есть.",
            errors: [
                ("id", "id: a-z, 0-9 и -, до 32."),
                (
                    "path",
                    "Путь: a-z, 0-9 и -, не тот, что сайт использует сам (dir, podcast, ru, ua, media, admin…); папка посетителя не может быть корнем.",
                ),
                ("label", "Подпись: до 16 символов, без < > &."),
                ("banner", "Баннер: две строки, до 12 символов каждая."),
                ("banner-chars", "В шрифте баннера есть только: {chars}."),
                ("kinds", "Отметьте хотя бы один вид файлов."),
                ("libraries", "Неизвестная медиатека."),
                ("folders", "Неизвестная папка."),
                ("id-taken", "Такой id уже есть у другого раздела."),
                ("path-taken", "Такой путь уже есть у другого раздела."),
                ("root-hidden", "Корень сайта нельзя скрыть или закрыть."),
                ("users", "Неизвестный пользователь."),
                ("no-root", "Сайту нужен корень: раздел с пустым путём."),
                ("gone", "Такого раздела уже нет."),
            ],
        },
    },
];

/// The cookie the site keeps the visitor's language in (the site's switcher sets it too).
pub const LANG_COOKIE: &str = "lang";

/// The language of a page: `asked` (a passkey request's own; then also the cookie to keep
/// it, for the site as well), else the `lang` cookie, else the site's main one (English).
/// Links pick it through the web server (`/lang/<code><page>`), which sets the cookie.
pub fn language(
    headers: &axum::http::HeaderMap,
    asked: Option<&str>,
) -> (&'static Text, Option<axum::http::HeaderValue>) {
    let find = |code: &str| TEXTS.iter().find(|t| t.code == code);
    if let Some(t) = asked.and_then(find) {
        let cookie = format!(
            "{LANG_COOKIE}={}; Path=/; Max-Age=31536000; SameSite=Lax",
            t.code
        );
        return (t, axum::http::HeaderValue::from_str(&cookie).ok());
    }
    let from_cookie = crate::auth::cookie(headers, LANG_COOKIE);
    (
        from_cookie.as_deref().and_then(find).unwrap_or(&TEXTS[0]),
        None,
    )
}

/// A form to change a nickname: a text field (`value`) and a save button.
/// The two limits (files an hour, GB a day) as a form posting to `action`: `values` the
/// limits set (empty: none), `shown` what an empty field means (its placeholder).
pub fn limits_form(
    action: &str,
    csrf: &str,
    fields: &[(&str, &str)],
    t: &Text,
    values: [&str; 2],
    shown: [&str; 2],
) -> String {
    let mut f = format!(
        r#"<form method="post" action="{}" class="limits"><input type="hidden" name="csrf" value="{}">"#,
        esc(action),
        esc(csrf)
    );
    for (k, v) in fields {
        f.push_str(&format!(
            r#"<input type="hidden" name="{}" value="{}">"#,
            esc(k),
            esc(v)
        ));
    }
    for ((name, label), (value, shown)) in [("files", t.limit_files), ("gb", t.limit_gb)]
        .into_iter()
        .zip(values.into_iter().zip(shown))
    {
        f.push_str(&format!(
            r#"<label><input type="text" class="short" name="{name}" value="{}" placeholder="{}" inputmode="numeric" maxlength="7" autocomplete="off"> {}</label>"#,
            esc(value),
            esc(shown),
            esc(label)
        ));
    }
    f.push_str(&format!(
        r#"<button type="submit">{}</button></form>"#,
        esc(t.save)
    ));
    f
}

pub fn nick_form(
    action: &str,
    csrf: &str,
    fields: &[(&str, &str)],
    t: &Text,
    value: &str,
) -> String {
    let mut f = format!(
        r#"<form method="post" action="{}" class="inline"><input type="hidden" name="csrf" value="{}">"#,
        esc(action),
        esc(csrf)
    );
    for (k, v) in fields {
        f.push_str(&format!(
            r#"<input type="hidden" name="{}" value="{}">"#,
            esc(k),
            esc(v)
        ));
    }
    f.push_str(&format!(
        r#"<input type="text" name="nick" value="{}" maxlength="64" autocomplete="nickname" aria-label="{}"><button type="submit">{}</button></form>"#,
        esc(value),
        esc(t.nick),
        esc(t.save)
    ));
    f
}

/// A form with one button that posts `fields` (and the CSRF token) to `action`. `class`:
/// the button's look (`""`, `danger`, `link`); `key`: the keyboard key that presses it
/// (`data-key`, see `ADMIN_JS`), or `""`.
pub fn button(
    action: &str,
    csrf: &str,
    fields: &[(&str, &str)],
    label: &str,
    class: &str,
    key: &str,
) -> String {
    let mut f = format!(
        r#"<form method="post" action="{}"><input type="hidden" name="csrf" value="{}">"#,
        esc(action),
        esc(csrf)
    );
    for (k, v) in fields {
        f.push_str(&format!(
            r#"<input type="hidden" name="{}" value="{}">"#,
            esc(k),
            esc(v)
        ));
    }
    let key = if key.is_empty() {
        String::new()
    } else {
        format!(r#" data-key="{}""#, esc(key))
    };
    f.push_str(&format!(
        r#"<button type="submit" class="{}"{key}>{}</button></form>"#,
        esc(class),
        tri(&esc(label))
    ));
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices() {
        for (agent, want) in [
            (
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36",
                "Chrome · Android",
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
                "Safari · iOS",
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36 Edg/131.0",
                "Edge · Windows",
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 14.7; rv:133.0) Gecko/20100101 Firefox/133.0",
                "Firefox · macOS",
            ),
            ("curl/8.5", "?"),
        ] {
            assert_eq!(device(agent), want);
        }
    }

    #[test]
    fn languages() {
        use axum::http::{HeaderMap, header};
        let mut h = HeaderMap::new();
        assert_eq!(language(&h, None).0.code, "en");
        h.insert(header::COOKIE, "lang=uk".parse().unwrap());
        assert_eq!(language(&h, None).0.code, "uk");
        let (t, c) = language(&h, Some("ru"));
        assert_eq!(t.code, "ru");
        assert!(c.unwrap().to_str().unwrap().starts_with("lang=ru; Path=/"));
        let (t, c) = language(&h, Some("xx"));
        assert_eq!((t.code, c), ("uk", None));
        for t in &TEXTS {
            assert!(t.log_note.contains("{days}"), "{}", t.code);
        }
    }

    #[test]
    fn escaping_and_dates() {
        assert_eq!(
            esc(r#"<a href="x">'&'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
        assert_eq!(when(0), "01.01.1970 00:00");
        assert_eq!(when(1_796_496_000), "05.12.2026 18:40");
        assert_eq!(when(951_782_400), "29.02.2000 00:00");
        let p = Page {
            t: &TEXTS[2],
            title: "<T>",
            fonts_css: Some("fonts/f.css"),
            tab: Some(Tab::Log),
            admin: true,
            user: None,
            here: "/admin/log/3",
            single: false,
            body: "<p>b</p>",
            keys: &[("Q", "сайт", "/"), ("B", "x", "press:b")],
        }
        .render();
        assert!(p.contains("<title>&lt;T&gt; · Quasar Radio</title>") && p.contains("<p>b</p>"));
        assert!(!p.contains("<script>"), "no inline scripts");
        assert!(p.contains(r#"<html lang="ru">"#) && p.contains(r#"href="/lang/en/admin/log/3""#));
        assert!(p.contains(r#"<a data-menu="2" href="/admin/log" class="cur""#));
        assert!(
            p.contains(r#"<a class="back" href="/"><span class="num">Q</span>на сайт</a></nav>"#)
        );
        assert!(p.contains(r#"data-k="b""#));
        assert_eq!(
            time(1_796_496_000),
            r#"<time datetime="2026-12-05T18:40:00Z">05.12.2026 18:40 UTC</time>"#
        );
    }
}
