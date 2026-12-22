//! The sign-in page of the site's app, in the phone's browser over it: on its own, nothing
//! of the site's pages or the admin pages around it, so there is nowhere to go but in or
//! back. Signed out — Google or a passkey; signed in already — «continue as», or either of
//! them for another account. What its buttons do: `device`.

use crate::device::Asked;
use crate::routes::own;
use crate::ui::{TEXTS, Text, esc};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::sync::LazyLock;

const JS: &str = concat!(
    include_str!("../../sitegen/src/passkey.js"),
    include_str!("signin.js")
);

/// Where [`script`] is served: `/app/signin.<hash>.js`, kept for a year by the browser.
pub fn script_url() -> &'static str {
    static URL: LazyLock<String> = LazyLock::new(|| {
        format!(
            "/{}",
            sitegen::engine::content_name("app", "signin", "js", JS.as_bytes())
        )
    });
    &URL
}

pub async fn script() -> Response {
    crate::routes::script(JS)
}

/// What went wrong, said on the page: it stays, another try is one tap away.
#[derive(Clone, Copy, PartialEq)]
pub enum Wrong {
    Failed,
    Cancelled,
    Blocked,
    Busy,
}

/// The visitor the browser is signed in as: the name shown, the e-mail, the CSRF token.
pub struct Who<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub csrf: &'a str,
}

/// The page that asks.
pub fn ask(
    t: &'static Text,
    fonts: Option<&str>,
    asked: &Asked,
    who: Option<Who>,
    wrong: Option<Wrong>,
) -> Response {
    let a = &t.app;
    let form = |id: &str, to: &str, csrf: &str, inner: &str| {
        let hidden: String = asked
            .fields()
            .iter()
            .chain([&("csrf", csrf)])
            .map(|(k, v)| format!(r#"<input type="hidden" name="{k}" value="{}">"#, esc(v)))
            .collect();
        format!(r#"<form id="{id}" method="post" action="{to}">{hidden}{inner}</form>"#)
    };
    let google = |class: &str, text: &str| {
        form(
            "google",
            "/app/google",
            "",
            &format!(
                r#"<button class="{class}">{GOOGLE}<span>{}</span></button>"#,
                esc(text)
            ),
        )
    };
    // shown by the script where the browser has passkeys
    let passkey = format!(
        r#"<button id="passkey" type="button" hidden>{KEY}<span>{}</span></button>"#,
        esc(a.passkey)
    );
    let buttons = match &who {
        Some(w) => format!(
            r#"<p class="who"><b>{}</b><br>{}</p>{}{passkey}{}"#,
            esc(w.name),
            esc(w.email),
            form(
                "allow",
                "/app/allow",
                w.csrf,
                &format!(
                    r#"<button class="main"><span>{}</span></button>"#,
                    esc(a.go_on)
                )
            ),
            google("", a.other),
        ),
        None => format!(
            "{}{passkey}{}",
            google("main", a.google),
            // sent by the script after a passkey, with the token of the session it opened
            form("allow", "/app/allow", "", ""),
        ),
    };
    let wrong_text = match wrong {
        None => "",
        Some(Wrong::Failed) => a.failed,
        Some(Wrong::Cancelled) => a.cancelled,
        Some(Wrong::Blocked) => a.blocked,
        Some(Wrong::Busy) => a.busy,
    };
    let status = match wrong {
        None | Some(Wrong::Cancelled) => StatusCode::OK,
        Some(Wrong::Failed) => StatusCode::BAD_REQUEST,
        Some(Wrong::Blocked) => StatusCode::FORBIDDEN,
        Some(Wrong::Busy) => StatusCode::SERVICE_UNAVAILABLE,
    };
    let inner = format!(
        r#"<p class="lead">{}</p>
{buttons}
<p id="say" role="alert" data-failed="{}" data-blocked="{}">{}</p>
<p class="note">{}</p>
<a class="cancel" href="{}">{}</a>"#,
        esc(a.lead),
        esc(a.failed),
        esc(a.blocked),
        esc(wrong_text),
        esc(a.explain),
        esc(&asked.back("cancelled", None)),
        esc(a.cancel),
    );
    own(status, page(t, fonts, asked, &inner, true), None)
}

/// The page that goes back to the app with the code.
pub fn done(t: &'static Text, fonts: Option<&str>, asked: &Asked, code: &str) -> Response {
    let a = &t.app;
    let inner = format!(
        r#"<p class="lead">{}</p>
<a id="back" class="button main" href="{}"><span>{}</span></a>
<p class="note">{}</p>"#,
        esc(a.done),
        esc(&asked.back("signed-in", Some(code))),
        esc(a.back),
        esc(a.back_note),
    );
    // no switcher of languages: it would lead back to the question
    let mut r = own(StatusCode::OK, page(t, fonts, asked, &inner, false), None);
    // the address of a finished sign-in and the code in the page go nowhere
    r.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    r.into_response()
}

fn page(
    t: &'static Text,
    fonts: Option<&str>,
    asked: &Asked,
    inner: &str,
    switcher: bool,
) -> String {
    let fonts = fonts
        .map(|href| format!(r#"<link rel="stylesheet" href="/{}">"#, esc(href)))
        .unwrap_or_default();
    let langs: Vec<String> = TEXTS
        .iter()
        .filter(|_| switcher)
        .map(|l| {
            if l.code == t.code {
                format!(r#"<span aria-current="true">{}</span>"#, l.label)
            } else {
                format!(
                    r#"<a href="/lang/{c}{}" hreflang="{c}" lang="{c}">{}</a>"#,
                    esc(&asked.path()),
                    l.label,
                    c = l.code,
                )
            }
        })
        .collect();
    let beta = if asked.beta {
        format!(r#" <small>{}</small>"#, esc(t.app.beta))
    } else {
        String::new()
    };
    format!(
        r##"<!DOCTYPE html>
<html lang="{code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="robots" content="noindex, nofollow, noarchive">
<meta name="theme-color" content="#07080d">
<title>{title}</title>
<link rel="icon" href="{icon}">
{fonts}<style>{CSS}</style>
</head>
<body>
<main>
<img src="{icon}" alt="" width="88" height="88">
<h1>{title}{beta}</h1>
{inner}
</main>
<footer>{langs}</footer>
<script src="{script}" defer></script>
</body>
</html>
"##,
        code = t.code,
        title = esc(t.app.title),
        icon = sitegen::icon::urls().icon_192,
        langs = langs.join(" "),
        script = script_url(),
    )
}

/// Google's mark, as its guide for sign-in buttons has it.
const GOOGLE: &str = r##"<svg viewBox="0 0 48 48" aria-hidden="true"><path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"/><path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"/><path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"/><path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"/></svg>"##;

const KEY: &str = r##"<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8.5" r="4.5"/><path d="M11.3 11.7 20 20.4M16.6 17l2.4-2.4M13.9 14.3l1.8-1.8"/></svg>"##;

/// The app's look: the night, cyan and violet light, glass buttons.
const CSS: &str = r#"
:root { color-scheme: dark; }
* { box-sizing: border-box; }
html { background: #07080d; }
body { margin: 0; min-height: 100vh; min-height: 100dvh; display: flex; flex-direction: column;
  padding: max(24px, env(safe-area-inset-top)) 24px max(20px, env(safe-area-inset-bottom));
  color: #f2f4f7; font: 16px/1.5 "JetBrains Mono", ui-monospace, monospace; text-align: center;
  background: radial-gradient(90vmin 70vmin at 22% 8%, #1d6d8a40, transparent),
    radial-gradient(100vmin 80vmin at 88% 78%, #6b3fa03d, transparent); }
main { margin: auto; width: 100%; max-width: 360px; display: flex; flex-direction: column; align-items: stretch; }
img { margin: 0 auto 18px; display: block; filter: drop-shadow(0 0 28px #5be3ff59); }
h1 { margin: 0; font-size: 1.5rem; line-height: 1.25; font-weight: 700; }
h1 small { font-size: .8rem; font-weight: 600; color: #ffc56b; vertical-align: .35em; }
.lead { margin: 10px 0 26px; color: #c3c8d2; }
.who { margin: 0 0 16px; padding: 12px 16px; border: 1px solid #ffffff1f; border-radius: 18px; background: #ffffff0a;
  color: #9aa1ae; font-size: .85rem; overflow-wrap: anywhere; }
.who b { color: #f2f4f7; font-size: 1rem; }
form { margin: 0; }
button, .button { width: 100%; min-height: 54px; margin: 0 0 12px; padding: 0 20px; display: flex; align-items: center;
  justify-content: center; gap: 12px; border: 1px solid #ffffff2e; border-radius: 27px; background: #ffffff0f; color: #f2f4f7;
  font: inherit; font-weight: 600; text-decoration: none; cursor: pointer; }
button[hidden] { display: none; }
button:hover, .button:hover { background: #ffffff1c; }
button:active, .button:active { transform: scale(.985); }
button:disabled { opacity: .55; cursor: default; }
.main { background: #f2f4f7; border-color: #f2f4f7; color: #07080d; }
.main:hover { background: #fff; }
:focus-visible { outline: 2px solid #5be3ff; outline-offset: 3px; }
svg { width: 20px; height: 20px; flex: none; }
#say { margin: 4px 0 0; color: #ff9c9c; }
#say:empty { display: none; }
.note { margin: 14px 0 0; color: #9aa1ae; font-size: .8rem; }
.cancel { margin: 14px auto 0; padding: 12px 24px; color: #c3c8d2; }
footer { margin-top: 24px; font-size: .85rem; }
footer a, footer span { display: inline-block; padding: 10px 12px; }
footer a { color: #9aa1ae; text-decoration: none; }
"#;
