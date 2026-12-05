//! The application's own pages (sign-in result, the admin pages): plain server-rendered
//! HTML in the site's look, its fonts and colours, no scripts.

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

/// The script that shows every `<time datetime>` of a page in the browser's time zone
/// (the visitor's computer's), as `ДД.ММ.ГГГГ ЧЧ:ММ`; served as `/admin/time.js` (the
/// application's pages allow only their own script files, no inline ones).
pub const TIME_JS: &str = "document.querySelectorAll('time[datetime]').forEach(function(t){\
var d=new Date(t.dateTime),p=function(n){return(n<10?'0':'')+n};\
if(!isNaN(d)){t.textContent=p(d.getDate())+'.'+p(d.getMonth()+1)+'.'+d.getFullYear()+\
' '+p(d.getHours())+':'+p(d.getMinutes());\
try{t.title=Intl.DateTimeFormat().resolvedOptions().timeZone}catch(e){}}});\n";

/// A moment for a page: UTC in `<time datetime>` (shown as `… UTC` without JS), turned
/// into the browser's time zone by `TIME_JS`.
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

/// A whole page: `title` in a DOS-like window, `body` as given (already HTML).
pub fn page(title: &str, fonts_css: Option<&str>, body: &str) -> String {
    let fonts = fonts_css
        .map(|href| format!(r#"<link rel="stylesheet" href="/{}">"#, esc(href)))
        .unwrap_or_default();
    format!(
        r#"<!DOCTYPE html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow, noarchive, nosnippet, noimageindex">
<title>{title}</title>
{fonts}
<style>
body {{ background: #000; color: #c0c0c0; font: 16px/1.4 "JetBrains Mono", "JetBrains Mono Box", monospace; margin: 2rem auto; max-width: 64rem; padding: 0 1rem; }}
h1 {{ font: 16px/1.6 "Press Start 2P", monospace; color: #5ff; margin: 0 0 1.5rem; }}
.win {{ border: 3px double #aaa; padding: 1rem 1.5rem; }}
a {{ color: #ff5; }}
table {{ border-collapse: collapse; width: 100%; }}
th, td {{ text-align: left; padding: .2rem .8rem .2rem 0; vertical-align: top; }}
th {{ color: #5ff; font-weight: normal; border-bottom: 1px solid #555; }}
button {{ font: inherit; background: #00a; color: #fff; border: 0; padding: 0 .6rem; cursor: pointer; }}
button:hover, button:focus {{ background: #0aa; color: #000; }}
form {{ display: inline; margin: 0; }}
.muted {{ color: #777; }}
.bad {{ color: #f55; }}
.bar {{ display: flex; justify-content: space-between; gap: 1rem; margin-bottom: 1.5rem; flex-wrap: wrap; }}
</style>
</head>
<body>
<div class="win">
<h1>{title}</h1>
{body}
</div>
<script src="/admin/time.js" defer></script>
</body>
</html>
"#,
        title = esc(title)
    )
}

/// A form with one button that posts `fields` (and the CSRF token) to `action`.
pub fn button(action: &str, csrf: &str, fields: &[(&str, &str)], label: &str) -> String {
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
    f.push_str(&format!(
        r#"<button type="submit">{}</button></form>"#,
        esc(label)
    ));
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_and_dates() {
        assert_eq!(
            esc(r#"<a href="x">'&'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
        assert_eq!(when(0), "01.01.1970 00:00");
        assert_eq!(when(1_796_496_000), "05.12.2026 18:40");
        assert_eq!(when(951_782_400), "29.02.2000 00:00");
        let p = page("<T>", Some("fonts/f.css"), "<p>b</p>");
        assert!(p.contains("<title>&lt;T&gt;</title>") && p.contains("<p>b</p>"));
        assert!(!p.contains("<script>"), "no inline scripts");
        assert_eq!(
            time(1_796_496_000),
            r#"<time datetime="2026-12-05T18:40:00Z">05.12.2026 18:40 UTC</time>"#
        );
    }
}
