//! The player's download settings (the admin pages' tab "Player"): how the engine fetches
//! a stream ahead and when it is heard — for every kind of file, and per kind what differs.
//! Kept in the database (`settings`, key [`KEY`]) as the JSON the player takes
//! (`/auth/player`, the player's `Buffering` class: the same names and meanings); nothing
//! set — the player's own defaults. A change needs no page written: the player asks for
//! them as it starts.

use crate::routes::{AdminPage, App, admin_session, message, see_other};
use crate::ui::{self, Tab, Text, esc};
use axum::extract::{Form, Path, State as Shared};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The key of the settings in the database.
pub const KEY: &str = "player_buffering";

/// The kinds of stream with settings of their own (the player's `Buffering.KINDS`) and their
/// names. Modules, AY music, TFC, SAA and MIDI are downloaded whole: nothing to set.
/// `live` — a station of the site's radio: only `wait` and `prime` (one request, no seek),
/// and its defaults are its own ([`LIVE_WAIT`], [`LIVE_PRIME`]), not every kind's.
pub const KINDS: [(&str, &str); 8] = [
    ("mp3", "MP3"),
    ("flac", "FLAC"),
    ("wav", "WAV"),
    ("dsd", "DSD (DSF, DFF)"),
    ("ogg", "Ogg Vorbis, Opus"),
    ("aac", "AAC (M4A, ADTS)"),
    ("vgm", "VGM"),
    ("live", "LIVE (DAB+)"),
];

/// A live stream's defaults (`Buffering.LIVE`): it always waits, a second — every kind's
/// `wait` is off for clicking through a track, and the air has no seek; it starts at once
/// anyway when radiod gives the last seconds of the air ahead.
const LIVE_WAIT: bool = true;
const LIVE_PRIME: f64 = 1.0;
const LIVE_PARAMS: [&str; 1] = ["prime"];

/// One parameter: its name in the JSON, the smallest and largest value, the player's
/// default, whether it is a whole number.
struct Param {
    name: &'static str,
    min: f64,
    max: f64,
    default: f64,
    whole: bool,
}

/// The numbers, in the order of the form (`wait` is apart: yes or no). The defaults are
/// the player's (`Buffering.DEFAULTS`).
const PARAMS: [Param; 9] = [
    Param {
        name: "reserve",
        min: 5.0,
        max: 600.0,
        default: 120.0,
        whole: true,
    },
    Param {
        name: "initial",
        min: 1.0,
        max: 120.0,
        default: 8.0,
        whole: false,
    },
    Param {
        name: "growth",
        min: 1.0,
        max: 10.0,
        default: 2.0,
        whole: false,
    },
    Param {
        name: "maxMb",
        min: 1.0,
        max: 256.0,
        default: 32.0,
        whole: true,
    },
    Param {
        name: "first",
        min: 0.5,
        max: 60.0,
        default: 4.0,
        whole: false,
    },
    Param {
        name: "chunk",
        min: 1.0,
        max: 120.0,
        default: 20.0,
        whole: false,
    },
    Param {
        name: "chunkMinKb",
        min: 16.0,
        max: 16384.0,
        default: 256.0,
        whole: true,
    },
    Param {
        name: "chunkMaxKb",
        min: 64.0,
        max: 65536.0,
        default: 4096.0,
        whole: true,
    },
    Param {
        name: "prime",
        min: 0.5,
        max: 30.0,
        default: 3.0,
        whole: false,
    },
];

/// What the player waits for by default (`Buffering.DEFAULTS.wait`).
const WAIT: bool = true;

/// One set: the values given (none: as for every kind, or the player's default).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Set {
    #[serde(flatten)]
    pub numbers: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<bool>,
}

impl Set {
    fn is_empty(&self) -> bool {
        self.numbers.is_empty() && self.wait.is_none()
    }
}

/// Every set: `all` and the kinds that differ.
pub type Settings = BTreeMap<String, Set>;

/// The settings in the database (none or unreadable: empty — the player's defaults).
pub async fn read(db: &crate::db::Db) -> anyhow::Result<Settings> {
    let kept = db.setting(KEY).await?;
    Ok(kept
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default())
}

/// The settings as last read or saved: every page's player asks for them.
pub fn load(app: &App) -> Arc<Settings> {
    app.auth
        .as_ref()
        .map(|a| a.known.player())
        .unwrap_or_default()
}

/// `/auth/player`: the settings as the player takes them (anyone may ask: the site's pages
/// are everyone's). Without sign-in (no database): `{}`, the player's defaults.
pub async fn json(Shared(app): Shared<Arc<App>>) -> Response {
    let body = serde_json::to_string(&*load(&app)).unwrap_or_else(|_| "{}".into());
    let mut r = (StatusCode::OK, body).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    // changed in the admin pages: seen at the next start of the player
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    r
}

/// The value a set gets for a parameter: its own, else every kind's, else the default.
fn effective(all: &Set, own: Option<&Set>, p: &Param) -> f64 {
    own.and_then(|s| s.numbers.get(p.name))
        .or_else(|| all.numbers.get(p.name))
        .copied()
        .unwrap_or(p.default)
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

/// The tab: the kinds on the left (every kind first), the form of the one picked on the
/// right, under it how downloading works.
pub async fn page(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    kind: Option<Path<String>>,
) -> Response {
    // the kind picked (in the path), the note after the form
    let kind = kind
        .map(|Path(k)| k)
        .filter(|k| KINDS.iter().any(|(id, _)| id == k))
        .unwrap_or_else(|| "all".into());
    let m = crate::routes::flash(&headers);
    let here = format!("/admin/player/{kind}");
    let (auth, s) = match admin_session(&app, &headers, &here).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let _ = auth;
    let pt = texts(t);
    let sets = load(&app);
    let all = sets.get("all").cloned().unwrap_or_default();

    let mut list = String::new();
    let row = |id: &str, name: &str, own: bool| {
        format!(
            r#"<a class="row{}" href="/admin/player/{id}"><span>· {}</span>{}</a>"#,
            if id == kind { " sel" } else { "" },
            esc(name),
            if own {
                r#"<span class="mark gold">◆</span>"#
            } else {
                ""
            }
        )
    };
    list.push_str(&row("all", pt.all, !all.is_empty()));
    for (id, name) in KINDS {
        list.push_str(&row(id, name, sets.get(id).is_some_and(|s| !s.is_empty())));
    }
    let list = ui::frame("list focus", &esc(pt.kinds), &list);

    let own = (kind != "all").then(|| sets.get(&kind));
    let mine = own.flatten().cloned().unwrap_or_default();
    let set = if kind == "all" { &all } else { &mine };
    let mut rows = String::new();
    let live = kind == "live";
    for (p, (label, hint)) in PARAMS.iter().zip(pt.params) {
        if live && !LIVE_PARAMS.contains(&p.name) {
            continue;
        }
        // empty: what it gets from above (shown dim in the field)
        let above = if kind == "all" {
            p.default
        } else if live {
            LIVE_PRIME
        } else {
            effective(&all, None, p)
        };
        let value = set
            .numbers
            .get(p.name)
            .map(|v| number(*v))
            .unwrap_or_default();
        rows.push_str(&format!(
            r#"<dt>{}</dt><dd><input type="text" class="short" name="{}" value="{}" placeholder="{}" inputmode="decimal" maxlength="8" autocomplete="off"><p class="note">{}</p></dd>"#,
            esc(label),
            p.name,
            esc(&value),
            number(above),
            esc(hint)
        ));
    }
    let checked = |on: bool| if on { " checked" } else { "" };
    let wait_above = if kind == "all" {
        WAIT
    } else if live {
        LIVE_WAIT
    } else {
        all.wait.unwrap_or(WAIT)
    };
    let inherit = if kind == "all" {
        String::new()
    } else {
        format!(
            r#"<label><input type="radio" name="wait" value=""{}> {} ({})</label>"#,
            checked(set.wait.is_none()),
            esc(if live { pt.as_live } else { pt.as_all }),
            esc(if wait_above { pt.yes } else { pt.no })
        )
    };
    let wait = format!(
        r#"<dt>{}</dt><dd><div class="checks">{inherit}<label><input type="radio" name="wait" value="1"{}> {}</label><label><input type="radio" name="wait" value="0"{}> {}</label></div><p class="note">{}</p></dd>"#,
        esc(pt.wait.0),
        checked(set.wait == Some(true) || (kind == "all" && set.wait.is_none() && WAIT)),
        esc(pt.yes),
        checked(set.wait == Some(false) || (kind == "all" && set.wait.is_none() && !WAIT)),
        esc(pt.no),
        esc(pt.wait.1)
    );
    let note = match m.as_deref() {
        Some("saved") => format!(r#"<p class="ok msg">{}</p>"#, esc(pt.saved)),
        Some(m) if m.starts_with("bad-") => {
            let name = &m[4..];
            let label = PARAMS
                .iter()
                .zip(pt.params)
                .find(|(p, _)| p.name == name)
                .map(|(p, (l, _))| format!("{l}: {} – {}", number(p.min), number(p.max)))
                .unwrap_or_else(|| pt.chunks.to_owned());
            format!(r#"<p class="bad msg">{} {}</p>"#, esc(pt.bad), esc(&label))
        }
        _ => String::new(),
    };
    let title = if kind == "all" {
        pt.all.to_owned()
    } else {
        KINDS
            .iter()
            .find(|(id, _)| *id == kind)
            .map(|(_, n)| (*n).to_owned())
            .unwrap_or_default()
    };
    let hint = if kind == "all" {
        pt.all_hint
    } else if live {
        pt.live_hint
    } else {
        pt.kind_hint
    };
    let form = format!(
        r#"<p class="note">{}</p><form method="post" action="/admin/player/save" data-watch><input type="hidden" name="csrf" value="{}"><input type="hidden" name="k" value="{kind}"><dl class="kv form-kv">{rows}{wait}</dl><div class="actions"><button type="submit" data-key="s">{}</button><button type="submit" name="reset" value="1" class="danger push" data-key="del">{}</button></div></form>"#,
        esc(hint),
        esc(&s.csrf),
        esc(t.save),
        esc(if kind == "all" || live {
            pt.reset_all
        } else {
            pt.reset
        })
    );
    let how = ui::frame(
        "",
        &esc(pt.how_title),
        &pt.how
            .iter()
            .map(|p| format!(r#"<p class="note">{}</p>"#, esc(p)))
            .collect::<String>(),
    );
    // the message of the last save inside the form's frame, at its top
    let side = format!(
        "{}{how}",
        ui::frame("focus", &esc(&title), &format!("{note}{form}"))
    );
    AdminPage {
        t,
        s: &s,
        tab: Tab::Player,
        admin: true,
        here: &here,
        body: format!(r#"<div class="side">{list}</div><div class="side">{side}</div>"#),
        keys: &[
            ("↑↓", t.key_select, ""),
            ("Enter", t.key_fields, "press:enter"),
            ("Esc", t.key_back, "press:escape"),
            ("S", t.key_save, "press:s"),
            ("Del", pt.reset_key, "press:del"),
            (ui::MENU, t.key_menu, ""),
            ("Q", t.to_site.trim_start_matches("◄ "), "/"),
        ],
        cookie: None,
    }
    .respond(&app)
}

/// A set from the form: `Err(name)` — that value is not a number in its range.
fn from_form(fields: &[(String, String)], kind: &str) -> Result<Set, String> {
    let one = |k: &str| {
        fields
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.trim())
            .unwrap_or_default()
    };
    let mut set = Set::default();
    for p in &PARAMS {
        if kind == "live" && !LIVE_PARAMS.contains(&p.name) {
            continue;
        }
        let v = one(p.name).replace(',', ".");
        if v.is_empty() {
            continue;
        }
        let n: f64 = v.parse().map_err(|_| p.name.to_owned())?;
        if !n.is_finite() || n < p.min || n > p.max || (p.whole && n.fract() != 0.0) {
            return Err(p.name.to_owned());
        }
        set.numbers.insert(p.name.to_owned(), n);
    }
    set.wait = match one("wait") {
        "1" => Some(true),
        "0" => Some(false),
        // every kind's: an answer always (the radio has no «as above»)
        _ if kind == "all" => Some(WAIT),
        _ => None,
    };
    if kind == "all" && set.wait == Some(WAIT) {
        set.wait = None;
    }
    Ok(set)
}

/// Saves the set of one kind (`reset`: removes it — as for every kind, or the defaults).
pub async fn save(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let one = |k: &str| {
        fields
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    };
    let (auth, s) = match admin_session(&app, &headers, "/admin/player").await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    if !auth.form_ok(&headers, &s, one("csrf")) {
        return message(&app, t, StatusCode::FORBIDDEN, t.admin, t.stale_form);
    }
    let kind = one("k");
    if kind != "all" && !KINDS.iter().any(|(id, _)| *id == kind) {
        return see_other("/admin/player", &[]);
    }
    let back = |m: &str| crate::routes::back(&format!("/admin/player/{kind}"), m);
    let mut sets = match read(&auth.db).await {
        Ok(s) => s,
        Err(e) => return crate::routes::broken(&app, &headers, e),
    };
    if one("reset") == "1" {
        sets.remove(kind);
    } else {
        let set = match from_form(&fields, kind) {
            Ok(set) => set,
            Err(name) => return back(&format!("bad-{name}")),
        };
        // the request sizes the way round: the smallest not over the largest
        let all = sets.get("all").cloned().unwrap_or_default();
        let get = |n: &str| {
            let p = PARAMS.iter().find(|p| p.name == n).expect("a parameter");
            let own = (kind != "all").then_some(&set);
            if kind == "all" {
                set.numbers.get(n).copied().unwrap_or(p.default)
            } else {
                effective(&all, own, p)
            }
        };
        if get("chunkMinKb") > get("chunkMaxKb") {
            return back("bad-chunks");
        }
        if set.is_empty() {
            sets.remove(kind);
        } else {
            sets.insert(kind.to_owned(), set);
        }
    }
    let value = (!sets.is_empty()).then(|| serde_json::to_string(&sets).unwrap_or_default());
    match auth.db.set_setting(KEY, value.as_deref()).await {
        Ok(()) => {
            auth.known.set_player(sets);
            back("saved")
        }
        Err(e) => crate::routes::broken(&app, &headers, e),
    }
}

/// The tab's texts in one language.
pub struct PlayerText {
    pub tab: &'static str,
    kinds: &'static str,
    all: &'static str,
    all_hint: &'static str,
    kind_hint: &'static str,
    live_hint: &'static str,
    as_all: &'static str,
    as_live: &'static str,
    yes: &'static str,
    no: &'static str,
    saved: &'static str,
    bad: &'static str,
    chunks: &'static str,
    reset: &'static str,
    reset_all: &'static str,
    reset_key: &'static str,
    /// Each number's name and what it does (`PARAMS` order).
    params: [(&'static str, &'static str); 9],
    wait: (&'static str, &'static str),
    how_title: &'static str,
    how: &'static [&'static str],
}

/// The texts in the admin pages' language.
pub fn texts(t: &Text) -> &'static PlayerText {
    match t.code {
        "uk" => &UK,
        "ru" => &RU,
        _ => &EN,
    }
}

static EN: PlayerText = PlayerText {
    tab: "Player",
    kinds: "Kinds of file",
    all: "Every kind",
    all_hint: "For every kind of file; a kind may have its own values (on the left). An empty field: the player's default (shown in it).",
    kind_hint: "Only for this kind; an empty field: as for every kind (shown in it).",
    live_hint: "A station of the site's radio: one stream, no seek, so only how long it waits. Its own defaults (shown in the field), not every kind's: it waits, a second. It starts at once anyway when the receiver gives the last seconds of the air ahead.",
    as_all: "as for every kind",
    as_live: "the player's default",
    yes: "yes",
    no: "no",
    saved: "Saved: the player takes it at its next start (a page opened again).",
    bad: "Not saved, a value out of range —",
    chunks: "the smallest request is larger than the largest",
    reset: "As for every kind",
    reset_all: "The player's defaults",
    reset_key: "reset",
    params: [
        (
            "reserve, s",
            "the most downloaded ahead of what plays, in seconds of the stream",
        ),
        (
            "after a start, s",
            "ahead right after a start or a seek; the reserve grows from it",
        ),
        (
            "growth, ×",
            "then this many times what has played since (clicking through a track fetches a few seconds a click), up to the reserve",
        ),
        (
            "at most, MB",
            "never more bytes ahead than this (DSD64 is 0.7 MB a second, DSD256 2.8)",
        ),
        (
            "first request, s",
            "the first request after a start or a seek: small, so the sound starts as soon as it is in",
        ),
        (
            "request, s",
            "each later request (less while the reserve is smaller)",
        ),
        ("request at least, KB", "the smallest request"),
        ("request at most, KB", "the largest request"),
        (
            "wait for, s",
            "how many seconds are in before the sound starts (with «wait»)",
        ),
    ],
    wait: (
        "wait",
        "hold the sound until those seconds are in: at a start, after a seek, when the bytes ran out; «no» plays each piece as it comes (sooner, but a stutter on a slow line); a gapless change goes on at once either way",
    ),
    how_title: "How it downloads",
    how: &[
        "With the engine (every kind above) the page itself downloads the file in ranges (HTTP Range) through the site, a request at a time, and hands each one to the audio worklet; it keeps what is not decoded yet and drops what has played. Nothing is kept for later: not in the browser's cache (each range is asked once; a seek asks again from its byte), not on disk.",
        "After a start or a seek the first request is «first request» seconds; the sound starts when «wait for» seconds are in. Then the page keeps «after a start» seconds ahead, and as the track plays, «growth» times what has played, up to «reserve» and «at most». A request is «request» seconds of the stream, within «at least» and «at most».",
        "The next track (gapless) is fetched the same way while the current one ends, «after a start» seconds of it. Tracker modules, AY music, TFC, SAA and MIDI are downloaded whole: none of this is for them. Without the engine (an old browser) the browser's own <audio> decides.",
        "A change is seen when the player starts again (a page opened or reloaded).",
    ],
};

static UK: PlayerText = PlayerText {
    tab: "Плеєр",
    kinds: "Типи файлів",
    all: "Усі типи",
    all_hint: "Для всіх типів файлів; тип може мати свої значення (ліворуч). Порожнє поле — значення плеєра за замовчуванням (показане в ньому).",
    kind_hint: "Лише для цього типу; порожнє поле — як для всіх типів (показане в ньому).",
    live_hint: "Станція радіо сайту: один потік, без перемотування, тож лише скільки чекати. Свої значення за замовчуванням (показані в полі), не як для всіх: чекає, секунду. Однаково починає одразу, коли приймач дає останні секунди ефіру наперед.",
    as_all: "як для всіх",
    as_live: "як у плеєра",
    yes: "так",
    no: "ні",
    saved: "Збережено: плеєр візьме це під час наступного запуску (сторінку відкрито знову).",
    bad: "Не збережено, значення поза межами —",
    chunks: "найменший запит більший за найбільший",
    reset: "Як для всіх типів",
    reset_all: "Як у плеєра за замовчуванням",
    reset_key: "скинути",
    params: [
        (
            "запас, с",
            "найбільше, що завантажено наперед, у секундах потоку",
        ),
        (
            "після запуску, с",
            "наперед одразу після запуску чи перемотування; запас росте від цього",
        ),
        (
            "зростання, ×",
            "далі стільки разів від зіграного відтоді (хто клацає по треку, качає кілька секунд за клац), до запасу",
        ),
        (
            "не більше, МБ",
            "ніколи не більше байтів наперед (DSD64 — 0,7 МБ на секунду, DSD256 — 2,8)",
        ),
        (
            "перший запит, с",
            "перший запит після запуску чи перемотування: малий, щоб звук почався, щойно він прийшов",
        ),
        (
            "запит, с",
            "кожен наступний запит (менший, поки запас менший)",
        ),
        ("запит не менше, КБ", "найменший запит"),
        ("запит не більше, КБ", "найбільший запит"),
        (
            "чекати, с",
            "скільки секунд має бути в буфері, перш ніж почнеться звук (з «чекати»)",
        ),
    ],
    wait: (
        "чекати",
        "тримати звук, доки ці секунди не прийдуть: на початку, після перемотування, коли байти скінчилися; «ні» — грати кожен шматок, щойно він прийде (раніше, але на повільній лінії — заїкання); безшовний перехід іде одразу в обох випадках",
    ),
    how_title: "Як завантажується",
    how: &[
        "З рушієм (усі типи вище) сторінка сама завантажує файл частинами (HTTP Range) через сайт, по одному запиту, і віддає кожну аудіоворклету; він тримає ще не декодоване й викидає зігране. Нічого не зберігається на потім: ні в кеші браузера (кожну частину запитують раз; перемотування запитує знову від свого байта), ні на диску.",
        "Після запуску чи перемотування перший запит — «перший запит» секунд; звук починається, коли в буфері «чекати» секунд. Далі сторінка тримає наперед «після запуску» секунд, а поки трек грає — у «зростання» разів більше за зігране, до «запасу» і «не більше». Запит — «запит» секунд потоку, в межах «не менше» і «не більше».",
        "Наступний трек (безшовно) завантажується так само, поки поточний закінчується, — «після запуску» секунд. Трекерні модулі, AY-музика, TFC, SAA і MIDI завантажуються цілком: усе це не для них. Без рушія (старий браузер) вирішує сам <audio> браузера.",
        "Зміну видно, коли плеєр запускається знову (сторінку відкрито чи перезавантажено).",
    ],
};

static RU: PlayerText = PlayerText {
    tab: "Плеер",
    kinds: "Типы файлов",
    all: "Все типы",
    all_hint: "Для всех типов файлов; у типа могут быть свои значения (слева). Пустое поле — значение плеера по умолчанию (показано в нём).",
    kind_hint: "Только для этого типа; пустое поле — как для всех типов (показано в нём).",
    live_hint: "Станция радио сайта: один поток, без перемотки, поэтому только сколько ждать. Свои значения по умолчанию (показаны в поле), не как для всех: ждёт, секунду. Всё равно начинает сразу, когда приёмник даёт последние секунды эфира вперёд.",
    as_all: "как для всех",
    as_live: "как у плеера",
    yes: "да",
    no: "нет",
    saved: "Сохранено: плеер возьмёт это при следующем запуске (страница открыта заново).",
    bad: "Не сохранено, значение вне пределов —",
    chunks: "наименьший запрос больше наибольшего",
    reset: "Как для всех типов",
    reset_all: "Как у плеера по умолчанию",
    reset_key: "сбросить",
    params: [
        (
            "запас, с",
            "больше всего, что скачано вперёд, в секундах потока",
        ),
        (
            "после запуска, с",
            "вперёд сразу после запуска или перемотки; запас растёт от этого",
        ),
        (
            "рост, ×",
            "дальше во столько раз больше сыгранного с тех пор (кто щёлкает по треку, качает несколько секунд за щелчок), до запаса",
        ),
        (
            "не больше, МБ",
            "никогда не больше байтов вперёд (DSD64 — 0,7 МБ в секунду, DSD256 — 2,8)",
        ),
        (
            "первый запрос, с",
            "первый запрос после запуска или перемотки: маленький, чтобы звук начался, как только он пришёл",
        ),
        (
            "запрос, с",
            "каждый следующий запрос (меньше, пока запас меньше)",
        ),
        ("запрос не меньше, КБ", "наименьший запрос"),
        ("запрос не больше, КБ", "наибольший запрос"),
        (
            "ждать, с",
            "сколько секунд должно быть в буфере, прежде чем начнётся звук (с «ждать»)",
        ),
    ],
    wait: (
        "ждать",
        "держать звук, пока эти секунды не придут: в начале, после перемотки, когда байты кончились; «нет» — играть каждый кусок, как только он пришёл (раньше, но на медленной линии — заикание); бесшовный переход идёт сразу в обоих случаях",
    ),
    how_title: "Как скачивается",
    how: &[
        "С движком (все типы выше) страница сама скачивает файл кусками (HTTP Range) через сайт, по одному запросу, и отдаёт каждый аудиоворклету; он держит ещё не декодированное и выбрасывает сыгранное. Ничего не хранится на потом: ни в кэше браузера (каждый кусок запрашивается один раз; перемотка запрашивает заново со своего байта), ни на диске.",
        "После запуска или перемотки первый запрос — «первый запрос» секунд; звук начинается, когда в буфере «ждать» секунд. Дальше страница держит вперёд «после запуска» секунд, а пока трек играет — в «рост» раз больше сыгранного, до «запаса» и «не больше». Запрос — «запрос» секунд потока, в пределах «не меньше» и «не больше».",
        "Следующий трек (бесшовно) скачивается так же, пока текущий заканчивается, — «после запуска» секунд. Трекерные модули, AY-музыка, TFC, SAA и MIDI скачиваются целиком: всё это не для них. Без движка (старый браузер) решает сам <audio> браузера.",
        "Изменение видно, когда плеер запускается заново (страница открыта или перезагружена).",
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn values_from_the_form() {
        let s = from_form(
            &form(&[("reserve", "60"), ("first", "2,5"), ("wait", "0")]),
            "flac",
        )
        .unwrap();
        assert_eq!(s.numbers.get("reserve"), Some(&60.0));
        assert_eq!(s.numbers.get("first"), Some(&2.5));
        assert_eq!(s.wait, Some(false));
        let empty = from_form(&form(&[("wait", "")]), "flac").unwrap();
        assert!(empty.is_empty(), "as for every kind");
        assert_eq!(
            from_form(&form(&[("reserve", "1")]), "all"),
            Err("reserve".into())
        );
        assert_eq!(
            from_form(&form(&[("maxMb", "2.5")]), "all"),
            Err("maxMb".into())
        );
        assert_eq!(
            from_form(&form(&[("growth", "x")]), "all"),
            Err("growth".into())
        );
        assert_eq!(
            from_form(&form(&[("prime", "NaN")]), "all"),
            Err("prime".into())
        );
        // every kind: «yes» is the default, nothing stored
        assert!(
            from_form(&form(&[("wait", "1")]), "all")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_json_the_player_takes() {
        let mut sets = Settings::new();
        sets.insert(
            "flac".into(),
            from_form(&form(&[("first", "2"), ("wait", "0")]), "flac").unwrap(),
        );
        let j = serde_json::to_string(&sets).unwrap();
        assert_eq!(j, r#"{"flac":{"first":2.0,"wait":false}}"#);
        let back: Settings = serde_json::from_str(&j).unwrap();
        assert_eq!(back, sets);
    }

    /// The defaults here are the player's (`Buffering.DEFAULTS` in textplayer.js).
    #[test]
    fn the_players_defaults() {
        let js = include_str!("../../web/textplayer/textplayer.js");
        let start = js.find("Buffering.DEFAULTS = Object.freeze({").unwrap();
        let defaults = &js[start..start + js[start..].find("});").unwrap()];
        for p in &PARAMS {
            assert!(
                defaults.contains(&format!("{}: {},", p.name, number(p.default)))
                    || defaults.contains(&format!("{}: {} ", p.name, number(p.default))),
                "{}",
                p.name
            );
        }
        assert!(defaults.contains(&format!("wait: {WAIT},")));
        assert!(js.contains(&format!(
            "Buffering.LIVE = Object.freeze({{ wait: {LIVE_WAIT}, prime: {} }});",
            number(LIVE_PRIME)
        )));
        for (id, _) in KINDS {
            assert!(js.contains(&format!(r#""{id}""#)), "{id}");
        }
    }

    #[test]
    fn every_language_names_every_number() {
        for t in [&EN, &UK, &RU] {
            assert_eq!(t.params.len(), PARAMS.len());
            assert!(t.params.iter().all(|(l, h)| !l.is_empty() && !h.is_empty()));
        }
    }
}
