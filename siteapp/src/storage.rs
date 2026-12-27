//! How the S3 servers do, as the site sees them (`store::stats`): its counters for Prometheus,
//! and the admin page "Storage" with charts of what Prometheus has kept of them.
//!
//! - `GET /metrics` on the checks' address (not public): Prometheus' text format. Labels of a few
//!   values each (remote, purpose, operation, outcome), no file and no user in them.
//! - `GET /admin/storage/data/<span>/<purpose>` — the numbers and the points of the charts, to
//!   administrators. The history is Prometheus' (`--prometheus`): the application asks it, by
//!   queries of its own with nothing of a visitor's in them; no browser reaches it. An answer is
//!   kept for [`FRESH`]: however many pages are open, Prometheus is asked once.

use crate::routes::{AdminPage, App, admin_session, not_found, script};
use crate::ui::{self, Tab, Text, esc};
use anyhow::{Context, Result, bail};
use axum::extract::{Path, State as Shared};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use store::stats::{self, BOUNDS, Count, Purpose};

/// How long an answer made from Prometheus' serves the next ones who ask.
const FRESH: Duration = Duration::from_secs(15);
/// Prometheus' answer, at most.
const ANSWER: u64 = 4 << 20;
/// The shortest time a rate is taken over, seconds: it needs a few samples in it, and the
/// chart's PodMonitor takes one every 30 s.
const WINDOW: i64 = 120;

/// `GET /metrics`.
pub async fn metrics() -> Response {
    let mut r = prometheus().into_response();
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    r
}

const FIRST_BYTE: &str = "quasar_s3_first_byte_seconds";
const SLOWEST: &str = "quasar_s3_slowest_seconds";
const REQUESTS: &str = "quasar_s3_requests_total";
const RETRIES: &str = "quasar_s3_retries_total";
const BYTES: &str = "quasar_s3_read_bytes_total";
const READ: &str = "quasar_s3_read_seconds_total";

/// Every counter from the start on, those still zero too: Prometheus counts a rise from the
/// first sample it has.
fn prometheus() -> String {
    let mut all = Vec::new();
    for (remote, meters) in stats::remotes() {
        let name = remote
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        for (purpose, op, m) in meters.each() {
            let labels = format!(
                r#"remote="{name}",purpose="{}",op="{}""#,
                purpose.name(),
                op.name()
            );
            all.push((labels, m.count()));
        }
    }
    let mut out = String::new();
    let head = |out: &mut String, name: &str, kind: &str, help: &str| {
        let _ = write!(out, "# HELP {name} {help}\n# TYPE {name} {kind}\n");
    };
    head(
        &mut out,
        "quasar_site_info",
        "gauge",
        "The site's application: its version and commit.",
    );
    let _ = writeln!(
        out,
        "quasar_site_info{{version=\"{}\",rev=\"{}\"}} 1",
        env!("CARGO_PKG_VERSION"),
        sitegen::COMMIT
    );
    head(
        &mut out,
        FIRST_BYTE,
        "histogram",
        "The wait of a request to an S3 server for the first byte of its answer.",
    );
    for (l, c) in &all {
        let mut sum = 0;
        for (n, ms) in c.waits.iter().zip(BOUNDS) {
            sum += n;
            let le = f64::from(ms) / 1000.0;
            let _ = writeln!(out, "{FIRST_BYTE}_bucket{{{l},le=\"{le}\"}} {sum}");
        }
        let n = c.requests();
        let _ = writeln!(out, "{FIRST_BYTE}_bucket{{{l},le=\"+Inf\"}} {n}");
        let _ = writeln!(out, "{FIRST_BYTE}_sum{{{l}}} {}", c.wait.as_secs_f64());
        let _ = writeln!(out, "{FIRST_BYTE}_count{{{l}}} {n}");
    }
    head(
        &mut out,
        REQUESTS,
        "counter",
        "Requests to an S3 server by how they ended: ok, refused (not there, not allowed), failed (the server not there or not well).",
    );
    for (l, c) in &all {
        let ok = c.requests().saturating_sub(c.refused + c.failed);
        for (how, n) in [("ok", ok), ("refused", c.refused), ("failed", c.failed)] {
            let _ = writeln!(out, "{REQUESTS}{{{l},outcome=\"{how}\"}} {n}");
        }
    }
    type Get = fn(&Count) -> f64;
    let rest: [(&str, &str, &str, Get); 4] = [
        (
            SLOWEST,
            "gauge",
            "The longest wait for a first byte in this minute and the last one.",
            |c| c.slowest.as_secs_f64(),
        ),
        (
            RETRIES,
            "counter",
            "Requests made again: after a failure, or to go on with a body that broke.",
            |c| c.retries as f64,
        ),
        (BYTES, "counter", "Bytes of the answers' bodies.", |c| {
            c.bytes as f64
        }),
        (
            READ,
            "counter",
            "Time spent waiting for the bytes of the bodies.",
            |c| c.read.as_secs_f64(),
        ),
    ];
    for (name, kind, help, get) in rest {
        head(&mut out, name, kind, help);
        for (l, c) in &all {
            let _ = writeln!(out, "{name}{{{l}}} {}", get(c));
        }
    }
    out
}

/// Prometheus, where the history is.
pub struct Prometheus {
    agent: ureq::Agent,
    /// `http(s)://host[:port][/path]`, no `/` at its end.
    url: String,
    /// The matcher of this site's own series: one Prometheus has production's and beta's.
    own: String,
    kept: tokio::sync::Mutex<HashMap<Asked, (Instant, Arc<Value>)>>,
}

/// A span and a purpose: what a page is of.
type Asked = (usize, &'static str);

/// A query's result: the labels of each series and its points (one for an instant query).
type Series = Vec<(BTreeMap<String, String>, Vec<(i64, f64)>)>;

impl Prometheus {
    /// `namespace`: the Kubernetes namespace the site runs in, as Prometheus labels its
    /// targets; empty: every series is this site's.
    pub fn new(url: &str, namespace: &str) -> Result<Self> {
        let url = url.trim().trim_end_matches('/');
        let rest = url
            .strip_prefix("http://")
            .or_else(|| url.strip_prefix("https://"))
            .with_context(|| format!("--prometheus: нужен http:// или https://: {url:?}"))?;
        let plain = |c: char| c.is_ascii_alphanumeric() || ".-_:[]/".contains(c);
        if rest.is_empty() || rest.starts_with('/') || !rest.chars().all(plain) {
            bail!("--prometheus: только схема, хост, порт и путь: {url:?}");
        }
        let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if !namespace.chars().all(name) {
            bail!("--metrics-namespace: имя пространства Kubernetes, а не {namespace:?}");
        }
        let agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .proxy(None)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        Ok(Self {
            agent,
            url: url.to_owned(),
            own: if namespace.is_empty() {
                String::new()
            } else {
                format!("namespace=\"{namespace}\",")
            },
            kept: Default::default(),
        })
    }

    fn ask(&self, what: &str, form: &[(&str, &str)]) -> Result<Series> {
        #[derive(Deserialize)]
        struct Answer {
            data: Data,
        }
        #[derive(Deserialize)]
        struct Data {
            result: Vec<One>,
        }
        #[derive(Deserialize)]
        struct One {
            metric: BTreeMap<String, String>,
            value: Option<(f64, String)>,
            #[serde(default)]
            values: Vec<(f64, String)>,
        }
        let mut res = self
            .agent
            .post(format!("{}/api/v1/{what}", self.url))
            .send_form(form.iter().copied())
            .context("Prometheus")?;
        let a: Answer = res
            .body_mut()
            .with_config()
            .limit(ANSWER)
            .read_json()
            .context("Prometheus: ответ не разобран")?;
        let points = |o: &One| {
            (o.value.iter().chain(&o.values))
                .filter_map(|(t, v)| Some((*t as i64, v.parse().ok()?)))
                // of no requests a percentile is NaN
                .filter(|(_, v): &(i64, f64)| v.is_finite())
                .collect()
        };
        let all = a.data.result.into_iter();
        Ok(all.map(|o| (o.metric.clone(), points(&o))).collect())
    }

    /// The value of `query` at `at`, by remote.
    fn now(&self, query: &str, at: i64) -> Result<BTreeMap<String, f64>> {
        let got = self.ask("query", &[("query", query), ("time", &at.to_string())])?;
        Ok(got
            .into_iter()
            .filter_map(|(mut l, p)| Some((l.remove("remote")?, p.first()?.1)))
            .collect())
    }

    /// The values of `query` over the span, by remote.
    fn over(&self, query: &str, r: &Range) -> Result<BTreeMap<String, Vec<Option<f64>>>> {
        let got = self.ask(
            "query_range",
            &[
                ("query", query),
                ("start", &r.from.to_string()),
                ("end", &r.end.to_string()),
                ("step", &r.step.to_string()),
            ],
        )?;
        Ok(got
            .into_iter()
            .filter_map(|(mut l, points)| {
                let mut v = vec![None; r.points()];
                for (t, x) in points {
                    let i = usize::try_from((t - r.from) / r.step).ok()?;
                    *v.get_mut(i)? = Some(x);
                }
                Some((l.remove("remote")?, v))
            })
            .collect())
    }

    /// The page's numbers and charts: its script (`storage.js`) says what it takes.
    fn page(&self, span: usize, purpose: Option<Purpose>, now: i64) -> Result<Value> {
        let (_, long, step) = SPANS[span];
        let end = now.div_euclid(step) * step;
        let r = Range {
            from: end - long,
            end,
            step,
        };
        let own = match purpose {
            Some(p) => format!("{}purpose=\"{}\"", self.own, p.name()),
            None => self.own.trim_end_matches(',').to_owned(),
        };
        // a rate's window is no shorter than a few samples; what it counts is scaled to a step
        let window = step.max(WINDOW);
        let part = step as f64 / window as f64;
        let quantile = |q: &str, op: &str, over: i64| {
            format!(
                "1000 * histogram_quantile({q}, sum by (remote, le) (rate({FIRST_BYTE}_bucket{{{own},op=\"{op}\"}}[{over}s])))"
            )
        };
        let slowest = |over: i64| {
            format!(
                "1000 * max by (remote) (max_over_time({SLOWEST}{{{own},op=\"get\"}}[{over}s]))"
            )
        };
        let sum = |name: &str, more: &str, over: i64| {
            format!("sum by (remote) (increase({name}{{{own}{more}}}[{over}s]))")
        };
        let gets = ",op=\"get\"";
        let failed = ",outcome=\"failed\"";
        // every one of them at once: the page waits for the slowest, not for their sum
        let charts = [
            ("p50", quantile("0.5", "get", window)),
            ("p95", quantile("0.95", "get", window)),
            ("worst", slowest(step.max(60))),
            (
                "requests",
                format!("{part} * {}", sum(REQUESTS, gets, window)),
            ),
            (
                "bad",
                format!(
                    "{part} * ({} + {})",
                    sum(REQUESTS, failed, window),
                    sum(RETRIES, "", window)
                ),
            ),
        ];
        let numbers = [
            ("p50", quantile("0.5", "get", long)),
            ("p95", quantile("0.95", "get", long)),
            ("worst", slowest(long)),
            ("requests", sum(REQUESTS, gets, long)),
            ("bytes", sum(BYTES, gets, long)),
            ("read", sum(READ, gets, long)),
            ("refused", sum(REQUESTS, ",outcome=\"refused\"", long)),
            ("failed", sum(REQUESTS, failed, long)),
            ("retries", sum(RETRIES, "", long)),
            ("lists", sum(REQUESTS, ",op=\"list\"", long)),
            ("lists_p50", quantile("0.5", "list", long)),
            ("lists_p95", quantile("0.95", "list", long)),
        ];
        let (charts, numbers) = std::thread::scope(|s| {
            let c = charts.map(|(k, q)| {
                (
                    k,
                    s.spawn({
                        let r = &r;
                        move || self.over(&q, r)
                    }),
                )
            });
            let n = numbers.map(|(k, q)| (k, s.spawn(move || self.now(&q, now))));
            (c.map(|(k, h)| (k, h.join())), n.map(|(k, h)| (k, h.join())))
        });
        let died = |_| anyhow::anyhow!("сбой потока");
        // the remotes of now, whether anything was read or not, and any other of the history
        let mut stores: BTreeMap<String, (Value, Value)> = stats::remotes()
            .into_iter()
            .map(|(r, _)| (r, (json!({}), json!({}))))
            .collect();
        for (k, got) in charts {
            for (remote, v) in got.map_err(died)?? {
                let v: Vec<_> = v.into_iter().map(|x| x.map(tenth)).collect();
                stores
                    .entry(remote)
                    .or_insert_with(|| (json!({}), json!({})))
                    .0[k] = json!(v);
            }
        }
        for (k, got) in numbers {
            for (remote, v) in got.map_err(died)?? {
                stores
                    .entry(remote)
                    .or_insert_with(|| (json!({}), json!({})))
                    .1[k] = json!((v * 1000.0).round() / 1000.0);
            }
        }
        let stores: Vec<Value> = stores
            .into_iter()
            .map(|(name, (charts, numbers))| json!({ "name": name, "charts": charts, "numbers": numbers }))
            .collect();
        Ok(json!({ "from": r.from, "step": step, "points": r.points(), "stores": stores }))
    }
}

struct Range {
    from: i64,
    end: i64,
    step: i64,
}

impl Range {
    fn points(&self) -> usize {
        usize::try_from((self.end - self.from) / self.step).unwrap_or(0) + 1
    }
}

fn tenth(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// A span shown: its name in the address, its length and a chart's step, in seconds.
const SPANS: [(&str, i64, i64); 3] = [
    ("hour", 3600, 60),
    ("day", 86_400, 300),
    ("week", 7 * 86_400, 3600),
];

/// What is asked for in the address: a span and a purpose (`all`: every one).
fn asked(path: Option<&(String, String)>) -> Option<(usize, Option<Purpose>)> {
    let Some((span, purpose)) = path else {
        return Some((1, Some(Purpose::Play)));
    };
    let span = SPANS.iter().position(|(s, ..)| s == span)?;
    if purpose == "all" {
        return Some((span, None));
    }
    let purpose = Purpose::ALL.into_iter().find(|p| p.name() == purpose)?;
    Some((span, Some(purpose)))
}

fn purpose_name(p: Option<Purpose>) -> &'static str {
    p.map_or("all", Purpose::name)
}

/// The script of the page with the library of its charts, its style: `/admin/<name>.<hash>.…`.
pub fn assets() -> &'static [(String, &'static str); 2] {
    static ALL: LazyLock<[(String, &'static str); 2]> = LazyLock::new(|| {
        let js = concat!(
            include_str!("../vendor/uPlot.js"),
            include_str!("storage.js")
        );
        let css = include_str!("../vendor/uPlot.css");
        let name = |ext, text: &str| {
            let n = sitegen::engine::content_name("admin", "storage", ext, text.as_bytes());
            format!("/{n}")
        };
        [(name("js", js), js), (name("css", css), css)]
    });
    &ALL
}

pub async fn js() -> Response {
    script(assets()[0].1)
}

pub async fn css() -> Response {
    let mut r = script(assets()[1].1);
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/css; charset=utf-8"),
    );
    r
}

/// `GET /admin/storage/data/<span>/<purpose>`: administrators only.
pub async fn data(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Path(path): Path<(String, String)>,
) -> Response {
    if let Err(r) = admin_session(&app, &headers, "/admin/storage").await {
        return r;
    }
    let (Some((span, purpose)), Some(p)) = (asked(Some(&path)), app.prometheus.clone()) else {
        return not_found();
    };
    // one asks at a time: the others wait, and take what it brought
    let key = (span, purpose_name(purpose));
    let mut kept = p.kept.lock().await;
    let v = match kept.get(&key).filter(|(at, _)| at.elapsed() < FRESH) {
        Some((_, v)) => v.clone(),
        None => {
            let from = p.clone();
            let got =
                tokio::task::spawn_blocking(move || from.page(span, purpose, crate::auth::now()));
            match got.await {
                Ok(Ok(v)) => {
                    let v = Arc::new(v);
                    kept.insert(key, (Instant::now(), v.clone()));
                    v
                }
                Ok(Err(e)) => {
                    qlog::warn!("хранилища: {e:#}");
                    return StatusCode::BAD_GATEWAY.into_response();
                }
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }
    };
    drop(kept);
    let mut r = axum::Json(&*v).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

struct Texts {
    lang: &'static str,
    tab: &'static str,
    spans: [&'static str; 3],
    /// Play, scan, covers, all.
    purposes: [(&'static str, &'static str); 4],
    note: &'static str,
    no_js: &'static str,
    /// No Prometheus is given.
    off: &'static str,
    /// The script's: see `storage.js`.
    script: &'static str,
}

/// A language's texts of the page (English for one that has none).
fn texts(t: &Text) -> &'static Texts {
    TEXTS.iter().find(|x| x.lang == t.code).unwrap_or(&TEXTS[0])
}

pub fn tab_name(t: &Text) -> &'static str {
    texts(t).tab
}

const TEXTS: [Texts; 3] = [
    Texts {
        lang: "en",
        tab: "Storage",
        spans: ["hour", "day", "week"],
        purposes: [
            ("play", "listening"),
            ("scan", "the scan"),
            ("cover", "covers"),
            ("all", "everything"),
        ],
        note: "Measured by the site itself: how long a request to the S3 server waits for the first byte of its answer. Half of the requests are faster than the median, 95 of a hundred than p95.",
        no_js: "The charts need JavaScript.",
        off: "The history is kept by Prometheus, and the site has not been told where it is (--prometheus).",
        script: r#"{"median":"median","p95":"p95","worst":"worst","speed":"speed","reads":"reads","got":"read","failed":"failures","retries":"retries","refused":"refused","lists":"folder listings","wait":"wait for the first byte","count":"reads","bad":"failures and retries","none":"Nothing was read in this time.","nostore":"Every library is a folder: there is no S3 to measure.","gone":"No answer from the site. It is asked again in a moment.","noprom":"Prometheus does not answer. It is asked again in a moment.","signin":"The session has ended: sign in again.","time":"time","units":"B KB MB GB TB","ms":"ms","s":"s"}"#,
    },
    Texts {
        lang: "uk",
        tab: "Сховища",
        spans: ["година", "доба", "тиждень"],
        purposes: [
            ("play", "відтворення"),
            ("scan", "сканування"),
            ("cover", "обкладинки"),
            ("all", "усе"),
        ],
        note: "Сайт міряє сам: скільки запит до S3 чекає першого байта відповіді. Половина запитів швидша за медіану, 95 зі ста — за p95.",
        no_js: "Графікам потрібен JavaScript.",
        off: "Історію зберігає Prometheus, а сайту не сказано, де він (--prometheus).",
        script: r#"{"median":"медіана","p95":"p95","worst":"найдовше","speed":"швидкість","reads":"читань","got":"прочитано","failed":"збоїв","retries":"повторів","refused":"відмов","lists":"списки тек","wait":"очікування першого байта","count":"читання","bad":"збої й повтори","none":"За цей час нічого не читали.","nostore":"Усі медіатеки — теки: S3, який можна виміряти, немає.","gone":"Сайт не відповів. За мить запит повториться.","noprom":"Prometheus не відповідає. За мить запит повториться.","signin":"Сеанс закінчився: увійдіть знову.","time":"час","units":"Б КБ МБ ГБ ТБ","ms":"мс","s":"с"}"#,
    },
    Texts {
        lang: "ru",
        tab: "Хранилища",
        spans: ["час", "сутки", "неделя"],
        purposes: [
            ("play", "воспроизведение"),
            ("scan", "сканирование"),
            ("cover", "обложки"),
            ("all", "всё"),
        ],
        note: "Сайт измеряет сам: сколько запрос к S3 ждёт первого байта ответа. Половина запросов быстрее медианы, 95 из ста — быстрее p95.",
        no_js: "Графикам нужен JavaScript.",
        off: "Историю хранит Prometheus, а сайту не сказано, где он (--prometheus).",
        script: r#"{"median":"медиана","p95":"p95","worst":"самое долгое","speed":"скорость","reads":"чтений","got":"прочитано","failed":"сбоев","retries":"повторов","refused":"отказов","lists":"списки папок","wait":"ожидание первого байта","count":"чтения","bad":"сбои и повторы","none":"За это время ничего не читали.","nostore":"Все медиатеки — папки: S3, который можно измерить, нет.","gone":"Сайт не ответил. Через мгновение запрос повторится.","noprom":"Prometheus не отвечает. Через мгновение запрос повторится.","signin":"Сеанс закончился: войдите снова.","time":"время","units":"Б КБ МБ ГБ ТБ","ms":"мс","s":"с"}"#,
    },
];

/// `GET /admin/storage[/<span>/<purpose>]`: the frame; its script asks for the numbers.
pub async fn page(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    path: Option<Path<(String, String)>>,
) -> Response {
    let path = path.map(|Path(p)| p);
    let Some((span, purpose)) = asked(path.as_ref()) else {
        return not_found();
    };
    let here = format!("/admin/storage/{}/{}", SPANS[span].0, purpose_name(purpose));
    let (_, s) = match admin_session(&app, &headers, &here).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let x = texts(t);
    let keys: &[ui::Key] = &[
        (ui::MENU, t.key_menu, ""),
        ("Q", t.to_site.trim_start_matches("◄ "), "/"),
    ];
    let pick = |on: bool, href: String, name: &str| {
        let cur = if on {
            r#" class="cur" aria-current="true""#
        } else {
            ""
        };
        format!(r#"<a href="{href}"{cur}>{}</a>"#, esc(name))
    };
    let spans: String = SPANS
        .iter()
        .zip(x.spans)
        .enumerate()
        .map(|(i, ((id, ..), name))| {
            let to = format!("/admin/storage/{id}/{}", purpose_name(purpose));
            pick(i == span, to, name)
        })
        .collect();
    let purposes: String = x
        .purposes
        .iter()
        .map(|(id, name)| {
            let to = format!("/admin/storage/{}/{id}", SPANS[span].0);
            pick(*id == purpose_name(purpose), to, name)
        })
        .collect();
    let [(js, _), (css, _)] = assets();
    if app.prometheus.is_none() {
        return AdminPage {
            t,
            s: &s,
            tab: Tab::Storage,
            admin: true,
            here: &here,
            body: ui::frame("wide", &esc(x.tab), &format!("<p>{}</p>", esc(x.off))),
            keys,
            cookie: None,
        }
        .respond(&app);
    }
    let inner = format!(
        r#"<link rel="stylesheet" href="{css}">
<div class="picks"><nav>{spans}</nav><nav>{purposes}</nav></div>
<div id="storage" data-from="/admin/storage/data/{}/{}" data-texts="{}"><noscript>{}</noscript></div>
<p class="note">{}</p>
<script src="{js}" defer></script>"#,
        SPANS[span].0,
        purpose_name(purpose),
        esc(x.script),
        esc(x.no_js),
        esc(x.note)
    );
    AdminPage {
        t,
        s: &s,
        tab: Tab::Storage,
        admin: true,
        here: &here,
        body: ui::frame("wide", &esc(x.tab), &inner),
        keys,
        cookie: None,
    }
    .respond(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let a = |s: &str, p: &str| asked(Some(&(s.to_owned(), p.to_owned())));
        assert_eq!(asked(None), Some((1, Some(Purpose::Play))));
        assert_eq!(a("week", "all"), Some((2, None)));
        assert_eq!(a("hour", "scan"), Some((0, Some(Purpose::Scan))));
        assert_eq!((a("month", "all"), a("day", "x")), (None, None));
    }

    #[test]
    fn where_prometheus_is() {
        for ok in ["http://prom.example:9090", "https://example.org/prom/"] {
            assert!(Prometheus::new(ok, "podcasts-beta").is_ok(), "{ok}");
        }
        for bad in [
            "prom:9090",
            "http://",
            "http:///x",
            "http://a@b",
            "http://a?q=1",
            "ftp://a",
        ] {
            assert!(Prometheus::new(bad, "").is_err(), "{bad}");
        }
        assert!(Prometheus::new("http://a", "x\"} or {a=\"").is_err());
    }

    #[test]
    fn every_language() {
        for t in &ui::TEXTS {
            let x = texts(t);
            assert_eq!(x.lang, t.code);
            let keys = |x: &Texts| -> Vec<String> {
                let v: serde_json::Map<String, Value> = serde_json::from_str(x.script).unwrap();
                v.keys().cloned().collect()
            };
            assert_eq!(keys(x), keys(&TEXTS[0]));
        }
        // each of them is one the script takes
        let js = include_str!("storage.js");
        let v: serde_json::Map<String, Value> = serde_json::from_str(TEXTS[0].script).unwrap();
        for k in v.keys() {
            assert!(js.contains(&format!("T.{k}")), "{k}");
        }
    }

    #[test]
    fn prometheus_text() {
        let out = prometheus();
        assert!(out.contains("# TYPE quasar_s3_first_byte_seconds histogram"));
        for l in out.lines().filter(|l| !l.starts_with('#')) {
            let (_, n) = l.rsplit_once(' ').unwrap();
            assert!(n.parse::<f64>().is_ok(), "{l}");
        }
    }

    /// A stand-in Prometheus: what is asked of it, and answers of its shape.
    #[test]
    fn a_page_from_prometheus() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let (tx, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let (mut s, tx) = (s.unwrap(), tx.clone());
                std::thread::spawn(move || {
                    let (mut got, mut b) = (Vec::new(), [0; 4096]);
                    let form = loop {
                        let n = s.read(&mut b).unwrap();
                        got.extend_from_slice(&b[..n]);
                        let text = String::from_utf8_lossy(&got).into_owned();
                        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
                        let long = head.lines().find_map(|l| {
                            let (k, v) = l.split_once(": ")?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.parse().ok())?
                        });
                        if long == Some(body.len()) {
                            break text;
                        }
                        assert!(n > 0, "{text}");
                    };
                    let range = form.starts_with("POST /api/v1/query_range ");
                    let one = if range {
                        r#""values":[[1799996400,"1.26"],[1799996460,"NaN"],[1800000000,"7"]]"#
                    } else {
                        r#""value":[1800000030.5,"12.34"]"#
                    };
                    let body = format!(
                        r#"{{"status":"success","data":{{"resultType":"x","result":[{{"metric":{{"remote":"st-prom"}},{one}}}]}}}}"#
                    );
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = tx.send(form);
                });
            }
        });
        let p = Prometheus::new(&url, "podcasts-beta").unwrap();
        let v = p.page(0, Some(Purpose::Play), 1_800_000_030).unwrap();
        assert_eq!(
            (&v["from"], &v["points"]),
            (&json!(1_799_996_400), &json!(61))
        );
        let s = v["stores"].as_array().unwrap();
        let s = s.iter().find(|s| s["name"] == "st-prom").unwrap();
        assert_eq!(s["numbers"]["p95"], 12.34);
        let p50 = s["charts"]["p50"].as_array().unwrap();
        assert_eq!(
            (p50.len(), &p50[0], &p50[1], &p50[60]),
            (61, &json!(1.3), &Value::Null, &json!(7.0))
        );
        drop(p);
        let all: Vec<String> = asked.try_iter().collect();
        assert_eq!(all.len(), 17);
        // each of this site's own, and of what was picked
        for q in &all {
            assert!(q.contains("namespace%3D%22podcasts-beta%22"), "{q}");
            assert!(q.contains("purpose%3D%22play%22"), "{q}");
        }
        // no Prometheus: an error, not a panic
        let p = Prometheus::new("http://127.0.0.1:9", "").unwrap();
        assert!(p.page(0, None, 1_800_000_000).is_err());
    }
}
