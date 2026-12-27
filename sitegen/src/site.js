// The site's own script, on every page (sitegen puts it in <head>): the language cookie,
// the build time in the browser's time zone, the search box, the account button and the
// section switcher, and the page's modules started with their options. What a page needs
// is in its data block, <script type="application/json" id="page-data">: a page has no
// inline script of its own, so its CSP allows only the site's script files.
// While the player plays (in its window or folded into the bar at the bottom), a link to
// another page of the site does not load it: the page is fetched and its <main> put in
// place of this one, so the music goes on (see show()).
(function () {
"use strict";
var d = document;
function store() { try { return sessionStorage; } catch (e) { return null; } }

// The language: a page's URL is the same in every language, the web server serves the
// page of the language in the cookie (else the browser's). A click on the switcher sets
// the cookie and loads the page again (while the music plays: shows it again without
// loading it, the player in the new language); a page of another language than the cookie's
// (from the back-forward cache, or the cookie changed in another tab) loads again too,
// once: a server that does not pick by the cookie must not loop.
var LANG = "lang", here = d.documentElement.lang;
function wanted() { var m = d.cookie.match(/(?:^|; )lang=([a-z]+)/); return m && m[1]; }
function check() {
  var w = wanted(), s = store();
  if (!w || w === here || !s) return;
  try {
    if (s.getItem("lang_reload") === w + location.pathname) return;
    s.setItem("lang_reload", w + location.pathname);
  } catch (e) { return; }
  location.reload();
}
check();
addEventListener("pageshow", function (e) { if (e.persisted) check(); });
d.addEventListener("click", function (e) {
  var a = e.target.closest && e.target.closest(".lang a[hreflang]");
  if (!a) return;
  e.preventDefault();
  d.cookie = LANG + "=" + a.hreflang + "; path=/; max-age=31536000; SameSite=Lax";
  try { store().removeItem("lang_reload"); } catch (e2) { /* nothing kept */ }
  if (playing()) show(location.href, false, scrollY, true);
  else location.reload();
});

// The catalog's build time: UTC in the page, the browser's local time here.
function built() {
  d.querySelectorAll("time.built").forEach(function (t) {
    var at = new Date(t.dateTime), p = function (n) { return (n < 10 ? "0" : "") + n; };
    if (!isNaN(at)) t.textContent = p(at.getDate()) + "." + p(at.getMonth() + 1) + "." + at.getFullYear() + " " + p(at.getHours()) + ":" + p(at.getMinutes());
  });
}

// A section's search box: the words go into the path (no address of the site has a
// query); characters a path cannot have plainly become spaces.
function search() {
  d.querySelectorAll("form.search").forEach(function (f) {
    f.addEventListener("submit", function (e) {
      e.preventDefault();
      var q = f.q.value.replace(/[\/\\%#?;.]/g, " ").replace(/\s+/g, " ").trim();
      if (q) go(f.dataset.at + encodeURIComponent(q) + "/");
    });
  });
}

// The page's modules, only these, with the options in the data block.
var MODULES = ["TextPlayer", "LocalFiles", "Mine", "KeyNav"];
// the player of the first page with one: kept from page to page (shown without loading)
var player = null;

// The banner on the screen's pixels: its bricks (█ of our banner font, 1233/2048 em wide,
// the seam drawn in) a whole number of device pixels wide and its lines high, each banner
// line started on a pixel, the outlines moved by whole pixels. Done again when the window,
// the zoom (devicePixelRatio) or the page changes; the font is ours, so no measuring.
var BRICK = 1233 / 2048, dprWatch = null;
function snap() {
  var box = d.querySelector(".banners");
  if (!box) return;
  var r = devicePixelRatio || 1;
  var wide = matchMedia("(min-width: 40.01rem)").matches;
  // the page's width for 76 em, the widest of our banners (a phone); a longer line of an
  // administrator's: for that
  var em = [].reduce.call(box.querySelectorAll(".banner"), function (m, b) {
    return Math.max(m, (+b.style.getPropertyValue("--w") + 2) * BRICK);
  }, 76);
  var css = Math.min(10, (innerWidth - 32) / em);           // as the stylesheet's font-size
  var n = Math.max(1, Math.floor(css * BRICK * r));         // a brick, in device pixels
  var fs = n / (r * BRICK);
  var lh = Math.max(1, Math.round(fs * (wide ? 1.2 : 2384 / 2048) * r)) / r;
  var px = function (em) { return Math.round(em * n) / r + "px"; };
  box.style.fontSize = fs + "px";
  box.style.setProperty("--blh", lh + "px");
  box.style.setProperty("--o1x", px(-0.15)); box.style.setProperty("--o1y", Math.round(-0.2 * lh * r) / r + "px");
  box.style.setProperty("--o2x", px(0.25)); box.style.setProperty("--o2y", Math.round(0.15 * lh * r) / r + "px");
  box.classList.add("snap");
  [].forEach.call(box.querySelectorAll(".banner"), function (b) {
    b.style.transform = "";
    var at = b.getBoundingClientRect(), x = at.left * r, y = (at.top + scrollY) * r;
    b.style.transform = "translate(" + (Math.round(x) - x) / r + "px," + (Math.round(y) - y) / r + "px)";
  });
  // another zoom (a window moved to another screen, Ctrl + / −): again
  if (dprWatch) dprWatch.removeEventListener("change", snap);
  dprWatch = matchMedia("(resolution: " + r + "dppx)");
  dprWatch.addEventListener("change", snap);
}

// The section switcher on several lines (a phone): no separator at a line's end.
function seps() {
  var all = [].slice.call(d.querySelectorAll("nav.sections .sep"));
  all.map(function (p) { return p.previousElementSibling.offsetTop !== p.nextElementSibling.offsetTop; })
    .forEach(function (end, i) { all[i].classList.toggle("end", end); });
}
function fit() { snap(); seps(); }
addEventListener("resize", fit);
if (d.fonts && d.fonts.ready) d.fonts.ready.then(fit);

function ready() {
  snap();
  ours = files(d);
  [].forEach.call(d.querySelectorAll("script[src]"), function (s) { loaded[s.getAttribute("src")] = true; });
  run(d.getElementById("page-data"), null);
  resume();
}

// --- leaving for the application's own pages, and back ----------------------------------
// The profile, the admin pages, a sign-in (or a reload after signing in or out) leave this
// page: the page and what plays are kept in the tab (sessionStorage "back"), the admin
// pages' ways back to the site (admin.js) lead to that page, and there the track goes on
// from where it was (once: then only the page is kept). A page without the playing
// track's link (another page shown while it plays): the page of its list instead. Not
// after half a day. Nothing runs in between: written on leaving, read once on loading.
var BACK = "back", BACK_LIFE = 12 * 3600 * 1000;
function leave() {
  try {
    var s = { page: location.pathname, t: Date.now() };
    var p = player && player.snapshot ? player.snapshot() : null;
    if (p) {
      s.play = p;
      if (p.list && ![].some.call(d.querySelectorAll("a[href]"), function (a) { return a.href === p.href; })) s.page = p.list;
    }
    sessionStorage.setItem(BACK, JSON.stringify(s));
  } catch (e) { /* no storage: nothing kept */ }
}
// back from quasar-sink's page the site's key is taken first (`hint`), so that a track
// playing on quasar-sink goes on there: until then `hold` keeps what waits for it
var hold = null;
function resume() {
  if (hold) { hold.push(resume); return; }
  var s;
  try { s = JSON.parse(sessionStorage.getItem(BACK) || "null"); } catch (e) { return; }
  if (!s || !s.play) return;
  try { sessionStorage.setItem(BACK, JSON.stringify({ page: s.page, t: s.t })); } catch (e) { /* as it was */ }
  if (s.page !== location.pathname || !(Date.now() - s.t < BACK_LIFE)) return;
  if (player && player.resume) player.resume(s.play);
}
// A track to go on with in its list, from where it was left: t.page, t.href, t.left (seconds).
// The page is shown without loading it, so that the click that asked for it lets the sound
// start; loaded all the same if it must be.
function takeUp(t) {
  var href = new URL(t.href, location.href).href;
  try {
    sessionStorage.setItem(BACK, JSON.stringify({ page: t.page, t: Date.now(),
      play: { href: href, at: t.left || 0, playing: true, folded: false, list: t.page } }));
  } catch (e) { return; }
  if (t.page === location.pathname) resume();
  else show(new URL(t.page, location.href).href, true, 0);
}
addEventListener("take-up", function (e) { takeUp(e.detail); });
// The player made here has the tracks' stars and tells what is heard, whatever page it is
// made on; closed by the visitor, its track is not offered again (offer).
function made(options) {
  return Object.assign({}, options, { star: stars.player, listened: stars.listened,
    art: function (a) { return a.dataset.track ? "/auth/cover/" + encodeURIComponent(a.dataset.track) : ""; },
    closed: function (a) { try { if (a.dataset.track) sessionStorage.setItem(DONE, a.dataset.track); } catch (e) { /* offered again */ } } });
}
// The player's script, on a page without one.
function withPlayer(src, then, failed) {
  if (window.TextPlayer) { then(); return; }
  var sc = d.createElement("script");
  sc.src = src;
  sc.onload = function () { loaded[src] = true; then(); };
  if (failed) sc.onerror = failed;
  d.head.append(sc);
}
// The track the user was in the middle of (t.page, t.href, t.left): the player stands folded
// with it, paused where it was left, in the list it was played from; nothing of it is fetched
// before the visitor asks for it. Not over a page whose list the browser makes.
var DONE = "go-on";
function offer(t, src) {
  if (!t || playing()) return;
  try { if (sessionStorage.getItem(DONE) === t.id) return; } catch (e) { /* offered then */ }
  var parts = function (doc) {
    try { return JSON.parse(doc.getElementById("page-data").textContent).attach || []; } catch (e) { return []; }
  };
  if (parts(d).some(function (a) { return a[0] === "LocalFiles" || a[0] === "Mine"; })) return;
  var at = { href: new URL(t.href, location.href).href, at: t.left || 0, page: t.page };
  if (t.page === location.pathname) { if (player) player.offer(at); return; }
  fetch(t.page, { credentials: "same-origin", headers: { Accept: "text/html" } }).then(function (r) {
    if (!r.ok) throw r.status;
    return r.text();
  }).then(function (text) {
    var doc = new DOMParser().parseFromString(text, "text/html");
    var its = parts(doc).filter(function (a) { return a[0] === "TextPlayer"; })[0];
    var links = its ? [].slice.call(doc.querySelectorAll(its[1].links)) : [];
    if (!links.some(function (a) { return a.href === at.href; })) return;
    withPlayer(src, function () {
      if (playing()) return;
      if (player) player.offer(Object.assign(at, { links: links }));
      else {
        player = TextPlayer.attach(made(Object.assign({}, its[1], { links: links })));
        if (player) player.offer(at);
      }
    });
  }).catch(function () { /* no offer then */ });
}
// A page's parts once it is there: `from` — the path of the page it was reached from
// without loading (null: loaded).
function run(el, from) {
  var data;
  built();
  search();
  try { data = JSON.parse(el.textContent); } catch (e) { return; }
  (data.attach || []).forEach(function (a) {
    var m = MODULES.indexOf(a[0]) < 0 ? null : window[a[0]];
    if (!m || !m.attach) return;
    if (a[0] === "TextPlayer") {
      if (player) {
        player.adopt(a[1].links);
        if (player.setLang) player.setLang(a[1].lang);
      } else player = m.attach(made(a[1]));
    } else if (a[0] === "LocalFiles" || a[0] === "Mine") {
      // the lists made in the browser (the visitor's folder, the user's own pages) go to
      // the player there is (made: the one it made)
      m.attach(Object.assign({}, a[1], { player: made(a[1].player), use: player, made: function (p) { player = p; } }));
    } else if (a[0] === "KeyNav") {
      m.attach(Object.assign({}, a[1], { go: go, from: from }));
    } else m.attach(a[1]);
  });
  if (data.account) account(data.account);
}

// --- pages without loading them, while the music plays --------------------------------
// A link of the site to a page (a path ending in "/"; not the language, sign-in, admin
// pages) is fetched, and its <main> and data block take the place of this page's; the
// address and the history follow (back and forward do the same); the language switcher
// shows this page again in another one. Whatever goes wrong (an error, a page of another
// language than asked, the site's own files changed by a new build) — the page is loaded
// as usual.
var playing = function () { return !!(player && player.active); };
var loaded = {};                    // the scripts there are, by address
var NOT = /^\/(lang|auth|admin|account|sig)(\/|$)/;
function page(a) {
  if (!a || !a.href || a.target || a.hasAttribute("download")) return null;
  var u;
  try { u = new URL(a.href, location.href); } catch (e) { return null; }
  if (u.origin !== location.origin || u.search || !/\/$/.test(u.pathname) || NOT.test(u.pathname)) return null;
  if (u.pathname === location.pathname) return null;   // this page (an anchor in it): as is
  return u.href;
}
d.addEventListener("click", function (e) {
  if (e.defaultPrevented || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey || !playing()) return;
  var u = page(e.target.closest && e.target.closest("a[href]"));
  if (!u) return;
  e.preventDefault();
  go(u);
});
addEventListener("popstate", function (e) {
  if (e.state && e.state.soft) show(location.href, false, e.state.y || 0);
});
var pending = null;                 // the page being fetched (another click aborts it)
// A page of the site: without loading it while the music plays, else as usual.
function go(url) {
  if (playing()) show(url, true, 0);
  else location.href = url;
}
function show(url, push, y, relang) {
  if (pending) pending.abort();
  var ac = window.AbortController ? new AbortController() : null;
  pending = ac;
  var load = function () { location.href = url; };
  fetch(url, { credentials: "same-origin", headers: { Accept: "text/html" }, signal: ac ? ac.signal : undefined,
    cache: relang ? "no-cache" : "default" })
    .then(function (r) {
      if (!r.ok || !/^text\/html/.test(r.headers.get("Content-Type") || "")) throw new Error("not a page");
      return r.text().then(function (t) { return [r.url || url, t]; });
    })
    .then(function (got) {
      if (pending !== ac) return;
      pending = null;
      if (!swap(got[0], got[1], push, y, relang)) { url = got[0]; load(); }
    })
    .catch(function (e) { if (!(e && e.name === "AbortError") && pending === ac) { pending = null; load(); } });
}
// the site's own files of a page: its scripts and styles in <head>; this page's as it was
// loaded (the player adds its plugin's script later: not a new build)
function files(doc) {
  return [].map.call(doc.head.querySelectorAll("script[src], link[rel=stylesheet]"), function (x) {
    return x.getAttribute("src") || x.getAttribute("href");
  }).join(" ");
}
var ours = "";                     // set once the page is parsed (ready): this script comes first in <head>
// The fetched page in place of this one: false if it must be loaded instead. relang: the
// language the cookie asks for, not this page's.
function swap(url, text, push, y, relang) {
  var nd = new DOMParser().parseFromString(text, "text/html");
  var main = nd.querySelector("main"), data = nd.getElementById("page-data"), cur = d.querySelector("main");
  var old = d.getElementById("page-data"), lang = nd.documentElement.lang;
  if (!main || !data || !cur || !old || files(nd) !== ours) return false;
  if (relang ? lang !== wanted() : lang !== here) return false;
  try { JSON.parse(data.textContent); } catch (e) { return false; }
  // its modules' files: a module there is in another file (a new build) — loaded instead
  var want = [].map.call(main.querySelectorAll("script[src]"), function (s) { return s.getAttribute("src"); });
  var name = function (src) { return src.replace(/^.*\//, "").split(".")[0]; };
  var have = Object.keys(loaded).map(name);
  if (want.some(function (src) { return !loaded[src] && have.indexOf(name(src)) >= 0; })) return false;
  [].forEach.call(main.querySelectorAll("script"), function (s) { s.remove(); });
  var from = location.pathname;
  if (push) {
    history.scrollRestoration = "manual";
    try { history.replaceState({ soft: 1, y: scrollY }, ""); } catch (e) { /* kept as is */ }
    history.pushState({ soft: 1, y: 0 }, "", url);
  }
  d.title = nd.title;
  if (relang) { here = lang; d.documentElement.lang = lang; }
  cur.replaceWith(d.adoptNode(main));
  old.replaceWith(d.adoptNode(data));
  // its buttons at once, not after the scripts below
  var says = JSON.parse(data.textContent).account;
  if (acct && says) acct(says);
  // the scripts it has that this page had not (each once), then its modules
  var news = want.filter(function (src) { return !loaded[src]; });
  var next = function () {
    if (news.length) {
      var src = news.shift(), sc = d.createElement("script");
      sc.src = src;
      sc.onload = function () { loaded[src] = true; next(); };
      sc.onerror = function () { location.reload(); };
      d.body.append(sc);
      return;
    }
    run(data, from);
    resume();                        // a track to go on with here (takeUp)
    scrollTo(0, y);
    snap();
  };
  next();
  return true;
}

// A user's favourites (the application's /auth/favourites): a star at the end of every line
// with something that has a lasting id (data-track of its link, data-folder of its line), a
// button beside a folder's playlist; on their own page the page's script draws them. A click,
// or * on the selected line, marks or unmarks. The marks are kept in the tab (sessionStorage),
// so the stars of the next page are there at once.
var stars = (function () {
  var KEY = "favourites", marks = null, text = null, csrf = "", fail = null, tell = null, src = "";
  function known(kind) { return marks[kind + "s"]; }
  function keep() { try { store().setItem(KEY, JSON.stringify(marks)); } catch (e) { /* asked for again */ } }
  function paint(b) {
    var on = known(b.dataset.kind).indexOf(b.dataset.id) >= 0, says = on ? text.remove : text.add;
    b.setAttribute("aria-pressed", on);
    b.textContent = on ? "★" : "☆";
    b.title = says;
    b.setAttribute("aria-label", says);
    if (b.classList.contains("named")) {
      var s = d.createElement("span");
      s.className = "txt";
      s.textContent = " " + (on ? text.marked : text.add);
      b.append(s);
    }
  }
  function star(kind, id, named) {
    var b = d.createElement("button");
    b.type = "button";
    b.className = "fav ours" + (named ? " named" : "");
    b.dataset.kind = kind;
    b.dataset.id = id;
    paint(b);
    return b;
  }
  // the page's stars: drawn, or again as the marks are now; none for whoever is signed out
  function draw() {
    if (tell) tell();
    if (!marks || !text) { d.querySelectorAll(".fav.ours").forEach(function (b) { b.remove(); }); return; }
    d.querySelectorAll(".fav.ours").forEach(paint);
    d.querySelectorAll("a[data-track]").forEach(function (a) {
      var li = a.closest("li");
      if (li && !li.querySelector(":scope > .fav")) li.append(star("track", a.dataset.track));
    });
    d.querySelectorAll("[data-folder]").forEach(function (x) {
      if (!x.querySelector(":scope > .fav")) x.append(star("folder", x.dataset.folder, x.tagName !== "LI"));
    });
  }
  function toggle(b) {
    if (b.disabled) return;
    b.disabled = true;
    change(b.dataset.kind, b.dataset.id, b.getAttribute("aria-pressed") !== "true")
      .then(function () { b.disabled = false; if (d.activeElement === d.body) b.focus({ preventScroll: true }); });
  }
  var asked = {};                    // on their way to the site
  function change(kind, id, on) {
    if (asked[kind + id] || !marks || !csrf) return Promise.resolve();
    asked[kind + id] = 1;
    return fetch("/auth/favourites", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ kind: kind, id: id, on: on, csrf: csrf }) })
      .then(function (r) {
        if (!r.ok) throw r.status;
        marks[kind + "s"] = known(kind).filter(function (x) { return x !== id; });
        if (on) known(kind).unshift(id);
        keep();
        dispatchEvent(new CustomEvent("favourite", { detail: { kind: kind, id: id, on: on } }));
        draw();
      })
      .catch(function (why) { fail(text.title, why === 409 ? text.full : text.failed); })
      .then(function () { delete asked[kind + id]; });
  }
  // a change the user's own page asks for (web/mine); done(true) once the site made it
  addEventListener("mine", function (e) {
    var q = e.detail;
    fetch(q.path, { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" },
      body: JSON.stringify(Object.assign({ csrf: csrf }, q.body)) })
      .then(function (r) { if (!r.ok) throw r.status; q.done(true); })
      .catch(function () { fail(text.title, text.failed); q.done(false); });
  });
  // a list made in the browser is there
  addEventListener("rows", draw);
  d.addEventListener("click", function (e) {
    var b = e.target.closest && e.target.closest("button.fav");
    if (b) toggle(b);
  });
  return {
    // a page of the site: its texts (none: the site has no favourites), the player's script
    page: function (t, says, player) {
      text = t;
      src = player;
      fail = says;
      if (!marks && t) try { marks = JSON.parse(store().getItem(KEY)); } catch (e) { marks = null; }
      draw();
    },
    // who the visitor is: the session's token; signed out — null
    user: function (token) {
      csrf = token || "";
      if (!csrf || !text) {
        marks = null;
        try { store().removeItem(KEY); } catch (e) { /* nothing kept */ }
        draw();
        return;
      }
      fetch("/auth/favourites", { credentials: "same-origin", cache: "no-store" }).then(function (r) {
        return r.ok ? r.json().then(function (j) { marks = j; keep(); draw(); offer(j.last, src); }) : null;
      }).catch(function () { /* the stars of before, if any */ });
    },
    // the player's (textplayer's option `star`)
    player: {
      state: function (a) { return marks && text && a.dataset.track ? known("track").indexOf(a.dataset.track) >= 0 : null; },
      toggle: function (a) { change("track", a.dataset.track, known("track").indexOf(a.dataset.track) < 0); },
      label: function (on) { return on ? text.remove : text.add; },
      watch: function (fn) { tell = fn; }
    },
    // what the player says of the track it plays (textplayer's option `listened`)
    listened: function (h) {
      var id = h.link.dataset.track;
      if (!id || !csrf) return;
      fetch("/auth/recent", { method: "POST", credentials: "same-origin", keepalive: true, headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: id, at: h.at, ended: h.ended, first: h.first, from: h.list, csrf: csrf }) }).catch(function () { /* the next one */ });
    },
    // the star of the line selected
    key: function () {
      var li = d.activeElement && d.activeElement.closest("li"), b = li && li.querySelector(":scope > .fav");
      if (b) toggle(b);
      return !!b;
    }
  };
})();

// The account button in the nav row, drawn from /auth/me of the site application (the
// pages are the same for everyone): signed out — [☺ sign in]; signed in — [☺ name ▼],
// a menu over the page. The last answer (the name, an admin or not) is kept in the tab, so
// the next page has its buttons at once and they do not blink; the new answer corrects them.
// Keys: L — sign in or the menu, ↑↓ in it, Enter, Esc; G — the
// admin pages. Without the application (a static site: 404): nothing.
var acct = null;                    // the account button's state, after its first page
function account(T) {
if(acct){acct(T);return}
var el=d.getElementById("acct");if(!el||!window.fetch)return;
var me=null,menu=null,list=null,known=false;
// another page shown without loading: its button and switcher drawn from what is known
acct=function(T2){T=T2;stars.page(T.favourites,fail,T.player);if(menu){menu.remove();menu=null}el=d.getElementById("acct");if(!el)return;if(known)draw();if(list)sections(list)};
function paused(){return!!d.querySelector(".tp-overlay:not([hidden])")||d.documentElement.hasAttribute("data-tp-detached")}
function google(){leave();location.href="/auth/google"}
function passkey(){close(false);
passkeySignIn().then(function(r){if(r=="in"){leave();location.reload()}
else if(r=="blocked")location.href="/auth/blocked";
else if(r)fail(T.passkey,r.error||T.failed+(r.name?" ("+r.name+")":""))})}
function fail(title,text){var show=function(){TextPlayer.message({title:title,text:text,ok:"OK"})};
withPlayer(T.player,show,function(){alert(text)})}
function go(u){leave();location.href=u}
function logout(){var back=function(){saw({});leave();location.reload()};
// drawn from what is kept, the session's token may be still on its way
asked.then(function(){if(!me||!me.csrf){back();return}
fetch("/auth/logout",{method:"POST",credentials:"same-origin",redirect:"manual",
headers:{"Content-Type":"application/x-www-form-urlencoded"},body:"csrf="+encodeURIComponent(me.csrf)}).then(back,back)})}
function btn(text,fn){var b=d.createElement("button");b.type="button";b.className="acct-btn";
b.textContent=text;b.onclick=fn;return b}
function line(t){var s=d.createElement("span");s.className="acct-line";s.textContent=t;return s}
function close(focus){if(!menu)return;menu.remove();menu=null;draw();if(focus)el.querySelector("button").focus({preventScroll:true})}
function open(){var items;
if(me){items=[[T.profile,function(){go("/account")}]];
if(me.admin)items.push([T.admin,function(){go("/admin")}]);
items.push([T.out,logout])}
else{items=[[T.google,google,"G","ic-g"]];if(passkeySignIn)items.push([T.passkey,passkey,"\ud83d\udddd\ufe0e","ic-k"])}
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
// the way to the favourites, beside
var f=el.querySelector(":scope > a");if(f&&!me){f.remove();f=null}if(!f&&me&&T.favourites){f=d.createElement("a");f.className="acct-btn";f.href="/favourites/";
f.title=T.favourites.title;f.setAttribute("aria-label",T.favourites.title);f.innerHTML='[<span class="st">★</span>]';
if(location.pathname==f.pathname)f.setAttribute("aria-current","page");el.prepend(f)}
var car=d.createElement("span");car.className="tri tri-v";car.textContent=menu?"▲":"▼";
b.textContent="[☺ "+(me?(me.name.length>24?me.name.slice(0,23)+"…":me.name):T["in"])+" ";b.append(car,"]");
b.setAttribute("aria-haspopup","menu");b.setAttribute("aria-expanded",menu?"true":"false");
el.hidden=false}
function sections(list){var nav=d.querySelector("nav.sections");if(!nav||!list||!list.length)return;
var cur=nav.getAttribute("data-cur"),own=nav.querySelector(".cur");nav.textContent="";
// the section the user has hidden from themselves, open by its address: its name stands here
if(cur&&own&&!list.some(function(s){return s.id==cur}))list=[{id:cur,label:own.textContent}].concat(list);
list.forEach(function(s,i){if(i){var p=d.createElement("span");p.className="sep";p.textContent=" | ";nav.append(p)}
var a;if(s.id==cur){a=d.createElement("span");a.className="cur";a.setAttribute("aria-current","true")}
else{a=d.createElement("a");a.href="/"+s.path}a.textContent=s.label;nav.append(a)});
nav.hidden=list.length<2;nav.classList.remove("pending");seps()}
// quasar-sink's strip over <main> (any visitor in a desktop Chromium — the extension is for
// Chrome and Edge — no extension on this page: its content script marks the page at its
// start): not installed — "how to install" and "connect"; installed, but this site not
// allowed yet — "connect"; just back from quasar-sink's page — what came of it. "connect"
// leads to quasar-sink's own page (http://127.0.0.1:7700/allow/<this page>), where the
// visitor allows this site; it comes back here and the site's own key is taken
// (localStorage "quasar-sink", as the player keeps it; "quasar-sink-paired" tells the
// player). This computer is asked by itself only if the browser already lets the site reach
// it (else Chrome would ask the visitor out of the blue). Closing the install strip or the
// "connect" one is kept, each by itself; the guide's page (/docs/quasar-sink/) always has it.
var SINK = "quasar-sink", SINK_BACK = "sink-back";
function sinkUrl() { return "http://127.0.0.1:7700/allow/" + encodeURIComponent(location.origin + location.pathname); }
function sinkGo(u) { try { sessionStorage.setItem(SINK_BACK, "1"); } catch (e) { /* no word back */ } leave(); location.href = u || sinkUrl(); }
// the player's "connect" (Options › Output): this way, keeping what plays
window.addEventListener("quasar-sink-connect", function (e) { e.preventDefault(); sinkGo(e.detail); });
// the player's key no longer taken: the strip again, closed or not
window.addEventListener("quasar-sink-ask", function () { strip("ask", true); });
window.addEventListener("quasar-sink-paired", function () { var b = d.querySelector(".sink-hint"); if (b && b.getAttribute("data-state") != "ok") b.remove(); });
// asks quasar-sink here for this site's key: done("ok" | "site" | "down")
function sinkAsk(wait, done) {
  var ws, over = false, tm, end = function (v) { if (over) return; over = true; clearTimeout(tm); try { ws.close(); } catch (e) { /* closed */ } done(v); };
  tm = setTimeout(function () { end("down"); }, wait);
  try { ws = new WebSocket("ws://127.0.0.1:7700"); } catch (e) { end("down"); return; }
  ws.onopen = function () { ws.send('{"t":"token"}'); };
  ws.onmessage = function (x) {
    var v; try { v = JSON.parse(x.data); } catch (e) { return; }
    if (v && v.t == "token" && typeof v.token == "string" && v.token) {
      try { localStorage.setItem(SINK, JSON.stringify({ token: v.token, name: typeof v.name == "string" && v.name ? v.name.slice(0, 40) : "quasar-sink" })); } catch (e) { /* for this page only */ }
      // the player first: what waits for the key (a track to resume) finds it
      try { dispatchEvent(new Event("quasar-sink-paired")); } catch (e) { /* old browser */ }
      end("ok");
    } else if (v && v.t == "denied") end(v.why == "site" ? "site" : "down");
  };
  ws.onerror = ws.onclose = function () { end("down"); };
}
// Chrome's word on this site reaching this computer, after a socket failed: still asking
// the visitor (a socket fails meanwhile) — waited for, cb("granted" | "denied"); blocked
// (Chrome may block it without asking) — cb("denied"); else (no such permission, granted,
// no answer within a minute) — cb("")
function asked(cb) {
  var P = navigator.permissions, n = ["loopback-network", "local-network-access"], left = n.length, over = false, tm;
  var end = function (v) { if (over) return; over = true; clearTimeout(tm); cb(v); };
  if (!P) { end(""); return; }
  tm = setTimeout(function () { end(""); }, 60000);
  n.forEach(function (name) {
    P.query({ name: name }).then(function (s) {
      if (s.state == "prompt") s.onchange = function () { end(s.state == "granted" || s.state == "denied" ? s.state : ""); };
      else if (s.state == "denied") end("denied");
      else if (--left == 0) end("");
    }, function () { if (--left == 0) end(""); });
  });
}
// whether quasar-sink here still takes the key kept (the site may have been removed on its
// page, or the key be an older one): done(true | false), no answer — true
function sinkCheck(token, done) {
  var ws, over = false, tm, end = function (v) { if (over) return; over = true; clearTimeout(tm); try { ws.close(); } catch (e) { /* closed */ } done(v); };
  tm = setTimeout(function () { end(true); }, 5000);
  try { ws = new WebSocket("ws://127.0.0.1:7700"); } catch (e) { end(true); return; }
  ws.onopen = function () { ws.send(JSON.stringify({ t: "outputs", token: token })); };
  ws.onmessage = function (x) { var v; try { v = JSON.parse(x.data); } catch (e) { return; } end(!(v && v.t == "denied")); };
  ws.onerror = ws.onclose = function () { end(true); };
}
// the site's key, Chrome's question waited out: done("ok" | "site" | "down" | "blocked")
function sinkAskOnce(wait, done) {
  sinkAsk(wait, function (v) {
    if (v != "down") { done(v); return; }
    asked(function (s) { if (s == "granted") sinkAsk(wait, done); else done(s == "denied" ? "blocked" : v); });
  });
}
// whether the browser already lets this site reach apps on this computer
function reach(cb) {
  var P = navigator.permissions, n = ["loopback-network", "local-network-access"], i = 0;
  if (!P) { cb(false); return; }
  (function next() { if (i >= n.length) { cb(false); return; } P.query({ name: n[i++] }).then(function (s) { if (s.state == "granted") cb(true); else next(); }, next); })();
}
// the strip: "install" | "ask" (closed for good, each by itself, unless `force`), "ok" (goes
// by itself), "site" (not allowed), "down" (no answer), "blocked" (the browser doesn't let
// the site reach this computer); `fixed` — no [×] (the guide's page)
function strip(st, force, fixed) {
  var H = T.sink, key = { install: "sink-hint", ask: "sink-connect" }[st];
  if (!H) return;
  if (!force && key) try { if (localStorage.getItem(key)) return; } catch (e) { return; }
  var old = d.querySelector(".sink-hint"); if (old) old.remove();
  var box = d.createElement("div"), p = d.createElement("p"), t = d.createElement("span");
  box.className = "sink-hint"; box.setAttribute("role", "note"); box.setAttribute("data-state", st);
  t.className = "txt"; t.textContent = "♪ " + H[{ install: 0, ask: 5, ok: 6, site: 7, down: 8, blocked: 9 }[st]]; p.append(t);
  if ((st == "install" || st == "down") && location.pathname != "/docs/quasar-sink/") { var a = d.createElement("a"); a.href = H[2]; a.target = "_blank"; a.rel = "noopener"; a.textContent = "[" + H[1] + "]"; p.append(a); }
  if (st != "ok") { var c = d.createElement("a"); c.href = sinkUrl(); c.textContent = "[" + H[4] + "]"; c.onclick = function (e) { e.preventDefault(); sinkGo(); }; p.append(c); }
  if (!fixed) {
    var x = d.createElement("button"); x.type = "button"; x.textContent = "[×]"; x.title = H[3]; x.setAttribute("aria-label", H[3]);
    x.onclick = function () { if (key) try { localStorage.setItem(key, "closed"); } catch (e) { /* this page only */ } box.remove(); };
    p.append(x);
  }
  box.append(p);
  var m = d.querySelector("main"); if (m) m.before(box);
  if (st == "ok") setTimeout(function () { box.remove(); }, 12000);
}
function hint() {
  var ud = navigator.userAgentData, back = false, guide = location.pathname == "/docs/quasar-sink/";
  if (!T.sink || !ud || !ud.brands.some(function (b) { return b.brand == "Chromium"; }) || ud.mobile || !matchMedia("(pointer: fine)").matches) return;
  try { back = !!sessionStorage.getItem(SINK_BACK); sessionStorage.removeItem(SINK_BACK); } catch (e) { return; }
  // back from quasar-sink's page: the key at once (a track waits for it to resume);
  // Chrome may ask the visitor now, so a long wait
  if (back) {
    hold = [];
    sinkAskOnce(30000, function (v) { var h = hold; hold = null; strip(v, true); h.forEach(function (f) { f(); }); });
    return;
  }
  setTimeout(function () {
    if (d.documentElement.hasAttribute("data-quasar-sink")) return;
    var kept;
    try { kept = JSON.parse(localStorage.getItem(SINK) || "null"); } catch (e) { return; }
    reach(function (yes) {
      // a key kept: checked quietly where the browser lets it; refused — dropped (the player
      // too, on "quasar-sink-ask") and the strip asks to connect again
      if (kept) {
        var seen; try { seen = sessionStorage.getItem("sink-checked"); sessionStorage.setItem("sink-checked", "1"); } catch (e) { seen = 1; }
        // once a tab
        if (yes && kept.token && !seen) sinkCheck(kept.token, function (ok) {
          if (ok) return;
          try { localStorage.removeItem(SINK); } catch (e) { /* as it was */ }
          try { dispatchEvent(new Event("quasar-sink-ask")); } catch (e) { strip("ask", true); }
        });
        return;
      }
      if (!yes) { strip("install", guide, guide); return; }
      // connected by itself (the site allowed, its key here no more): said so for a while
      sinkAsk(5000, function (v) { if (v == "ok") strip("ok", true); else strip(v == "site" ? "ask" : "install", guide, guide); });
    });
  }, 500);
}
// asked once the page is all there: what comes of it goes into its lists
var asked=new Promise(function(yes){var go=function(){hint();yes(ask())};
if(d.readyState==="loading")d.addEventListener("DOMContentLoaded",go);else go()});
function saw(who){try{if(who)sessionStorage.setItem("who",JSON.stringify(who));else sessionStorage.removeItem("who")}catch(e){}}
function none(){me=null;known=false;close(false);el.hidden=true}
try{var was=JSON.parse(sessionStorage.getItem("who")||"null");if(was){me=was.name?{name:was.name,admin:was.admin}:null;known=true;draw()}}catch(e){}
function keep(list){try{sessionStorage.setItem("sections",JSON.stringify(list||[]))}catch(e){}}
try{var nav0=d.querySelector("nav.sections"),kept=JSON.parse(sessionStorage.getItem("sections")||"null");
if(nav0&&kept&&(!nav0.getAttribute("data-cur")||kept.some(function(s){return s.id==nav0.getAttribute("data-cur")})))sections(kept)}catch(e){}
stars.page(T.favourites,fail,T.player);
function ask(){return fetch("/auth/me",{credentials:"same-origin",cache:"no-store"}).then(function(r){
if(r.status==200)return r.json().then(function(j){me=j;known=true;saw({name:j.name,admin:j.admin});list=j.sections;draw();keep(j.sections);sections(j.sections);stars.user(j.csrf)});
if(r.status==404)saw(null);
if(r.status==404||r.status==503)none();
if(r.status==503)return r.json().then(function(j){list=kept||j.sections;sections(list)},function(){});   // not known who: no button
if(r.status==401||r.status==404)stars.user(null);
if(r.status==401){me=null;saw({})}
if(r.status==401)return r.json().then(function(j){known=true;list=j.sections;draw();keep(j.sections);sections(j.sections)},function(){known=true;draw()})}).catch(function(){})}
d.addEventListener("click",function(e){if(menu&&el&&e.composedPath().indexOf(el)<0)close(false)});
d.addEventListener("keydown",function(e){
if(!el||el.hidden||e.ctrlKey||e.metaKey||e.altKey||e.defaultPrevented||paused())return;
if(menu){var bs=[].slice.call(menu.querySelectorAll("button")),i=bs.indexOf(d.activeElement);
if(e.key=="Escape"||e.code=="KeyL"){e.preventDefault();e.stopPropagation();close(true);return}
if(e.key=="ArrowDown"||e.key=="ArrowUp"){e.preventDefault();e.stopPropagation();
i=e.key=="ArrowDown"?Math.min(bs.length-1,i+1):Math.max(0,i<0?0:i-1);bs[i].focus({preventScroll:true});return}
if(e.key=="Backspace"){e.preventDefault();e.stopPropagation();close(true);return}
return}
var t=e.target;if(t&&(t.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)))return;
if(e.key=="*"){if(stars.key())e.preventDefault()}
else if(e.code=="KeyL"){e.preventDefault();open()}
else if(e.code=="KeyG"&&me&&me.admin){e.preventDefault();go("/admin")}},true)}

if (d.readyState === "loading") {
  d.addEventListener("DOMContentLoaded", ready);
  // the header as soon as it is read: the page's scripts may take longer than its first drawing
  var early = new MutationObserver(function () {
    if (!d.querySelector(".navr nav.lang")) return;
    early.disconnect();
    var says = null;
    try { says = JSON.parse(d.getElementById("page-data").textContent).account; } catch (e) { return; }
    if (says) account(says);
  });
  early.observe(d.documentElement, { childList: true, subtree: true });
  d.addEventListener("DOMContentLoaded", function () { early.disconnect(); });
} else ready();
})();
