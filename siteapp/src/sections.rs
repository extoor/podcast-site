//! The admin pages' sections tab: the site's sections (`podscan::catalog::SectionDef`), kept
//! in the database and edited here. A change is on the site at once: the builder splits
//! the folders of the last scan again (`App::resplit`); new files in the libraries need a
//! scan (`App::rescan`, the tab's button).

use crate::routes::{AdminPage, App, admin_session, message, see_other};
use crate::ui::{self, Tab, Text, esc};
use axum::extract::{Form, Path, State as Shared};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use podscan::catalog::{Access, KINDS, LIBRARIES, SectionDef, check_sections};
use serde::Deserialize;
use std::sync::Arc;

/// The form `/admin/sections/new` shows: a new section's (no section's id is `new`).
pub const NEW: &str = "new";

/// The address of a section's form.
fn form_url(id: &str) -> String {
    format!("/admin/sections/{}", crate::auth::encode(id))
}

/// Whether a visitor sees a section (its pages, its place in the switcher, its files):
/// `viewer` — the signed-in user's id and whether they are an administrator, `None` for a
/// visitor not signed in (or blocked). The same rule for administrators (decided
/// 07.12.2026): «only the users ticked» means them too; they edit any section in the admin
/// pages all the same. A hidden section: nobody.
pub fn can_see(d: &SectionDef, viewer: Option<(i64, bool)>) -> bool {
    d.visible
        && match (d.access, viewer) {
            (Access::All, _) => true,
            (_, None) => false,
            (Access::SignedIn, Some(_)) => true,
            (Access::Users, Some((id, _))) => d.users.contains(&id),
            (Access::Admins, Some((_, admin))) => admin,
        }
}

/// A section not saved yet: empty, shown, from the libraries.
fn blank() -> SectionDef {
    SectionDef {
        id: String::new(),
        path: String::new(),
        label: String::new(),
        banner: [String::new(), String::new()],
        local: false,
        kinds: Vec::new(),
        libraries: Vec::new(),
        folders: Vec::new(),
        podcasts: false,
        visible: true,
        access: Access::All,
        users: Vec::new(),
    }
}

/// Why a section was not saved, for people: the text for a check's code.
fn error_text(t: &Text, code: &str) -> String {
    let text =
        t.s.errors
            .iter()
            .find(|(c, _)| *c == code)
            .map_or(code, |(_, text)| text);
    text.replace("{chars}", sitegen::banner::CHARSET)
}

pub async fn page(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    id: Option<Path<String>>,
) -> Response {
    // the section picked (its id in the path, `new`: a new one's form), the note after a form
    let picked = id.map(|Path(id)| id);
    let fresh = picked.as_deref() == Some(NEW);
    let m = crate::routes::flash(&headers);
    let here = match &picked {
        Some(id) => form_url(id),
        None => "/admin/sections".to_owned(),
    };
    let (auth, s) = match admin_session(&app, &headers, &here) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (t, _) = ui::language(&headers, None);
    let defs = match auth.db.sections() {
        Ok(d) => d,
        Err(e) => {
            qlog::error!("разделы: {e:#}");
            return message(
                &app,
                t,
                StatusCode::INTERNAL_SERVER_ERROR,
                t.admin,
                t.db_error,
            );
        }
    };
    let (draft, new) = match (fresh, &picked) {
        (true, _) => (blank(), true),
        (_, Some(id)) => match defs.iter().find(|d| &d.id == id) {
            Some(d) => (d.clone(), false),
            None => (defs[0].clone(), false),
        },
        _ => (defs[0].clone(), false),
    };
    let note = match m.as_deref() {
        Some("saved") => format!(r#"<p class="ok msg">{}</p>"#, esc(t.s.saved)),
        Some("deleted") => format!(r#"<p class="ok msg">{}</p>"#, esc(t.s.deleted)),
        Some("rescan") => format!(r#"<p class="ok msg">{}</p>"#, esc(t.s.rescan_started)),
        _ => String::new(),
    };
    render(
        &app,
        t,
        &s,
        &defs,
        &draft,
        new,
        &note,
        &here,
        StatusCode::OK,
    )
}

/// The tab: the list of sections and the library on the left, the form on the right.
#[allow(clippy::too_many_arguments)]
fn render(
    app: &App,
    t: &'static Text,
    s: &crate::db::Session,
    defs: &[SectionDef],
    draft: &SectionDef,
    new: bool,
    note: &str,
    here: &str,
    status: StatusCode,
) -> Response {
    let st = &t.s;
    // the list: a selection bar, ⌂ the root, ● shown, ○ hidden
    let mut list = String::new();
    for d in defs {
        let sel = !new && d.id == draft.id;
        let mark = if !d.visible {
            r#"<span class="mark">○</span>"#
        } else if d.access != Access::All {
            r#"<span class="mark gold">◆</span>"#
        } else if d.path.is_empty() {
            r#"<span class="mark gold">⌂</span>"#
        } else {
            r#"<span class="mark ok">●</span>"#
        };
        list.push_str(&format!(
            r#"<a class="row{}" href="{}"><span>· {}<span class="path">/{}</span></span>{mark}</a>"#,
            if sel { " sel" } else { "" },
            esc(&form_url(&d.id)),
            esc(&d.label),
            esc(&d.path),
        ));
    }
    list.push_str(&format!(
        r#"<a class="row{}" href="/admin/sections/new" data-key="n"><span>{}</span></a>"#,
        if new { " sel" } else { "" },
        esc(st.new)
    ));
    let at = defs
        .iter()
        .position(|d| !new && d.id == draft.id)
        .map_or(0, |i| i + 1);
    if !new {
        list.push_str(&order(t, s, &draft.id));
    }
    let list = ui::frame(
        "list focus",
        &format!("{} {}/{}", esc(t.sections), at, defs.len()),
        &list,
    );

    let lib = app
        .library
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let scanned = if lib.scanned > 0 {
        ui::time(lib.scanned)
    } else {
        esc(st.never)
    };
    let action = if lib.scanning {
        format!(r#"<span class="gold">{}</span>"#, esc(st.scanning))
    } else {
        ui::button("/admin/rescan", &s.csrf, &[], st.rescan, "", "r")
    };
    // the last scan failed: the site has the build before it; why, and what the button does
    let failed = lib.failed.as_deref().map_or(String::new(), |why| {
        format!(
            r#"<p class="bad msg">{}: {}</p><p class="note">{}</p>"#,
            esc(st.scan_failed),
            esc(why),
            esc(st.scan_failed_note)
        )
    });
    let library = ui::frame(
        "",
        &esc(st.library),
        &format!(
            r#"<dl class="kv"><dt>{}</dt><dd>{scanned}</dd><dt>{}</dt><dd>{}</dd></dl>{failed}<div class="actions">{action}</div><p class="note">{}</p>"#,
            esc(st.scanned),
            esc(st.folders_found),
            lib.folders.len(),
            esc(st.note),
        ),
    );

    let users = app
        .auth
        .as_ref()
        .and_then(|a| a.db.users().ok())
        .unwrap_or_default();
    let form = form(t, s, draft, new, &lib.folders, &lib.added, &users);
    let title = if new {
        esc(st.new_title)
    } else {
        esc(&draft.label)
    };
    // the message of the last action inside the form's frame, at its top
    let side = ui::frame("focus", &title, &format!("{note}{form}"));
    let mut r = AdminPage {
        t,
        s,
        tab: Tab::Sections,
        admin: true,
        here,
        body: format!(r#"<div class="side">{list}{library}</div><div class="side">{side}</div>"#),
        keys: &[
            ("↑↓", t.key_select, ""),
            ("Enter", t.key_fields, "press:enter"),
            ("Esc", t.key_back, "press:escape"),
            ("S", t.key_save, "press:s"),
            ("/", t.key_find, "press:/"),
            ("Shift+↑↓", t.key_order, ""),
            ("N", t.key_new, "press:n"),
            ("Del", t.key_delete, "press:del"),
            ("R", t.key_rescan, "press:r"),
            (ui::MENU, t.key_menu, ""),
            ("Q", t.to_site.trim_start_matches("◄ "), "/"),
        ],
        cookie: None,
    }
    .respond(app);
    *r.status_mut() = status;
    r
}

/// The form of a section: everything it has, the folders of the last scan to pick from.
fn form(
    t: &Text,
    s: &crate::db::Session,
    d: &SectionDef,
    new: bool,
    folders: &[(String, String, [usize; KINDS.len()])],
    added: &[String],
    users: &[crate::db::User],
) -> String {
    let st = &t.s;
    let checked = |on: bool| if on { " checked" } else { "" };
    let text = |name: &str, value: &str, max: usize| {
        format!(
            r#"<input type="text" name="{name}" value="{}" maxlength="{max}" autocomplete="off">"#,
            esc(value)
        )
    };
    let id = if new {
        format!(
            r#"{}<p class="note">{}</p>"#,
            text("id", &d.id, 32),
            esc(st.id_hint)
        )
    } else {
        format!(
            r#"<span>{}</span><input type="hidden" name="id" value="{}">"#,
            esc(&d.id),
            esc(&d.id)
        )
    };
    let kinds: String = KINDS
        .iter()
        .zip(st.kind_names)
        .map(|(k, name)| {
            format!(
                r#"<label><input type="checkbox" name="kind" value="{k}"{}> {}</label>"#,
                checked(d.kinds.iter().any(|x| x == k)),
                esc(name)
            )
        })
        .collect();
    // the built-in libraries, the added ones, and any the section names that are gone
    let mut libs: Vec<&str> = LIBRARIES.to_vec();
    libs.extend(added.iter().map(String::as_str));
    for l in &d.libraries {
        if !libs.contains(&l.as_str()) {
            libs.push(l);
        }
    }
    let libraries: String = libs
        .iter()
        .map(|l| {
            let on = checked(d.libraries.iter().any(|x| x == l));
            let l = esc(l);
            format!(r#"<label><input type="checkbox" name="lib" value="{l}"{on}> {l}</label>"#)
        })
        .collect();
    // the folders of the last scan, and any the section names that the scan did not find
    let mut list: Vec<(String, String, usize)> = folders
        .iter()
        .map(|(key, title, n)| (key.clone(), title.clone(), n.iter().sum()))
        .collect();
    for f in &d.folders {
        if !list.iter().any(|(k, _, _)| k == f) {
            list.push((f.clone(), f.clone(), 0));
        }
    }
    // by library (the scan's order), one a line, the whole name on hover; folded, open
    // when some are ticked
    let mut by_lib: Vec<(&str, String, usize)> = Vec::new();
    for (key, title, n) in &list {
        let lib = key.split('/').next().unwrap_or_default();
        let row = format!(
            r#"<label title="{t}"><input type="checkbox" name="folder" value="{}"{}> {t} <span class="n">· {n}</span></label>"#,
            esc(key),
            checked(d.folders.iter().any(|x| x == key)),
            t = esc(title)
        );
        match by_lib.iter_mut().find(|(l, _, _)| *l == lib) {
            Some((_, rows, count)) => {
                rows.push_str(&row);
                *count += 1;
            }
            None => by_lib.push((lib, row, 1)),
        }
    }
    let folders: String = if list.is_empty() {
        String::new()
    } else {
        let groups: String = by_lib
            .iter()
            .map(|(lib, rows, count)| {
                format!(
                    r#"<div class="lib-h">{} <span class="n">· {count}</span></div><div class="list">{rows}</div>"#,
                    esc(lib)
                )
            })
            .collect();
        fold(
            !d.folders.is_empty(),
            st.folders_picked,
            d.folders.len(),
            list.len(),
            t.key_find,
            &groups,
        )
    };
    // the users, and any the section names that are gone (deleted)
    let mut people: Vec<(i64, String, bool)> = users
        .iter()
        .map(|u| (u.id, format!("{} · {}", u.shown_name(), u.email), u.blocked))
        .collect();
    for id in &d.users {
        if !people.iter().any(|(i, _, _)| i == id) {
            people.push((*id, format!("#{id}"), true));
        }
    }
    // folded (there may be thousands), the ticked ones first, one a line
    people.sort_by_key(|(id, name, _)| (!d.users.contains(id), name.to_lowercase()));
    let rows: String = people
        .iter()
        .map(|(id, name, dim)| {
            format!(
                r#"<label title="{n}"{}><input type="checkbox" name="user" value="{id}"{}> {n}</label>"#,
                if *dim { r#" class="dim""# } else { "" },
                checked(d.users.contains(id)),
                n = esc(name)
            )
        })
        .collect();
    let people = if people.is_empty() {
        format!(r#"<span class="dim">{}</span>"#, esc(st.no_users))
    } else {
        fold(
            d.access == Access::Users && d.users.is_empty(),
            st.users_picked,
            d.users.len(),
            people.len(),
            t.key_find,
            &format!(r#"<div class="list">{rows}</div>"#),
        )
    };
    let access: String = [Access::All, Access::SignedIn, Access::Users, Access::Admins]
        .iter()
        .zip(&st.access[1..])
        .map(|(a, name)| {
            let v = match a {
                Access::All => "all",
                Access::SignedIn => "signed-in",
                Access::Users => "users",
                Access::Admins => "admins",
            };
            format!(
                r#"<label><input type="radio" name="access" value="{v}"{}> {}</label>"#,
                checked(d.access == *a),
                esc(name)
            )
        })
        .collect();
    let folders = if folders.is_empty() {
        format!(r#"<span class="dim">{}</span>"#, esc(st.no_folders))
    } else {
        folders
    };
    format!(
        r#"<form method="post" action="/admin/sections/save" data-watch><input type="hidden" name="csrf" value="{csrf}"><input type="hidden" name="orig" value="{orig}">
<dl class="kv form-kv">
<dt>{l_id}</dt><dd>{id}</dd>
<dt>{l_path}</dt><dd>/{path}/<p class="note">{h_path}</p></dd>
<dt>{l_label}</dt><dd>{label}</dd>
<dt>{l_banner}</dt><dd>{b1}<br>{b2}<p class="note">{h_banner}</p></dd>
<dt></dt><dd><label><input type="checkbox" name="visible" value="1"{visible}> {l_visible}</label></dd>
<dt>{l_access}</dt><dd class="checks">{access}</dd>
<dt class="only-users">{l_users}</dt><dd class="only-users">{people}<p class="note">{h_users}</p></dd>
<dt>{l_source}</dt><dd class="checks"><label><input type="radio" name="source" value="lib"{src_lib}> {l_lib}</label><label><input type="radio" name="source" value="local"{src_local}> {l_local}</label></dd>
<dt>{l_kinds}</dt><dd class="checks">{kinds}</dd>
<dt>{l_libs}</dt><dd><div class="checks">{libraries}</div><p class="note">{h_libs}</p></dd>
<dt>{l_folders}</dt><dd>{folders}<p class="note">{h_folders}</p></dd>
<dt></dt><dd><label><input type="checkbox" name="podcasts" value="1"{podcasts}> {l_podcasts}</label></dd>
</dl>
<div class="actions"><button type="submit" data-key="s">{save}</button>{delete}</div></form>{delete_form}"#,
        csrf = esc(&s.csrf),
        orig = if new { String::new() } else { esc(&d.id) },
        l_id = esc(st.id),
        l_path = esc(st.path),
        path = text("path", d.path.trim_end_matches('/'), 32),
        h_path = esc(st.path_hint),
        l_label = esc(st.label),
        label = text("label", &d.label, 16),
        l_banner = esc(st.banner),
        b1 = text("b1", &d.banner[0], 12),
        b2 = text("b2", &d.banner[1], 12),
        h_banner = esc(&st.banner_hint.replace("{chars}", sitegen::banner::CHARSET)),
        visible = checked(d.visible),
        l_visible = esc(st.visible),
        l_access = esc(st.access[0]),
        l_users = esc(st.users),
        h_users = esc(st.users_hint),
        l_source = esc(st.source),
        src_lib = checked(!d.local),
        src_local = checked(d.local),
        l_lib = esc(st.from_libraries),
        l_local = esc(st.local),
        l_kinds = esc(st.kinds),
        l_libs = esc(st.libraries),
        h_libs = esc(st.libs_hint),
        h_folders = esc(st.folders_hint),
        l_folders = esc(st.folders),
        podcasts = checked(d.podcasts),
        l_podcasts = esc(st.podcasts),
        save = esc(t.save),
        // delete: a form of its own, its button among the form's (form="…")
        delete = if new {
            String::new()
        } else {
            format!(
                r#"<button type="submit" class="danger push" form="sec-delete" data-key="del">{}</button>"#,
                esc(st.delete)
            )
        },
        delete_form = if new {
            String::new()
        } else {
            format!(
                r#"<form id="sec-delete" method="post" action="/admin/sections/delete" data-confirm="{}"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="id" value="{}"></form>"#,
                esc(st.confirm_delete),
                esc(&s.csrf),
                esc(&d.id)
            )
        },
    )
}

/// A long list of checkboxes, folded: the summary says how many are ticked (`{n}` of
/// `{all}` in `picked`, counted again by the script as they are ticked), a find field
/// (shown by the script) filters the lines.
fn fold(open: bool, picked: &str, n: usize, all: usize, find: &str, inner: &str) -> String {
    let summary = esc(picked)
        .replace("{n}", &format!("<span data-picked>{n}</span>"))
        .replace("{all}", &all.to_string());
    format!(
        r#"<details class="folders" data-filter{}><summary>{summary}</summary><input type="search" class="find" placeholder="{}" aria-label="{}" autocomplete="off" hidden>{inner}</details>"#,
        if open { " open" } else { "" },
        esc(find),
        esc(find)
    )
}

/// ▲ ▼ under the list: the selected section higher or lower in it (and in the switcher).
fn order(t: &Text, s: &crate::db::Session, id: &str) -> String {
    let st = &t.s;
    let move_to = |dir: &str, label: &str, key: &str| {
        ui::button(
            "/admin/sections/move",
            &s.csrf,
            &[("id", id), ("dir", dir)],
            label,
            "",
            key,
        )
    };
    format!(
        r#"<div class="actions order"><span class="note">{}</span>{}{}</div>"#,
        esc(st.order),
        move_to("up", st.up, "shift-up"),
        move_to("down", st.down, "shift-down")
    )
}

/// A section from the form's fields (`orig`: the id of the one edited, empty for a new one).
fn from_form(fields: &[(String, String)]) -> (String, SectionDef) {
    let one = |k: &str| {
        fields
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default()
    };
    let all = |k: &str| -> Vec<String> {
        fields
            .iter()
            .filter(|(n, _)| n == k)
            .map(|(_, v)| v.trim().to_owned())
            .collect()
    };
    let seg = one("path").trim_matches('/').to_ascii_lowercase();
    let local = one("source") == "local";
    let mut d = SectionDef {
        id: one("id").to_ascii_lowercase(),
        path: if seg.is_empty() {
            String::new()
        } else {
            format!("{seg}/")
        },
        label: one("label"),
        banner: [one("b1").to_uppercase(), one("b2").to_uppercase()],
        local,
        kinds: all("kind"),
        libraries: all("lib"),
        folders: all("folder"),
        podcasts: one("podcasts") == "1",
        visible: one("visible") == "1",
        access: match one("access").as_str() {
            "signed-in" => Access::SignedIn,
            "users" => Access::Users,
            "admins" => Access::Admins,
            _ => Access::All,
        },
        users: all("user").iter().filter_map(|u| u.parse().ok()).collect(),
    };
    d.users.sort_unstable();
    d.users.dedup();
    if d.access != Access::Users {
        d.users.clear();
    }
    if local {
        d.kinds.clear();
        d.libraries.clear();
        d.folders.clear();
        d.podcasts = false;
    }
    (one("orig"), d)
}

/// The admin and the form's CSRF token checked, or the response for a failure.
fn admin_form(
    app: &App,
    headers: &HeaderMap,
    csrf: &str,
) -> Result<(Arc<crate::auth::Auth>, crate::db::Session, &'static Text), Response> {
    let (auth, s) = admin_session(app, headers, "/admin/sections")?;
    let (t, _) = ui::language(headers, None);
    if !auth.form_ok(headers, &s, csrf) {
        return Err(message(
            app,
            t,
            StatusCode::FORBIDDEN,
            t.admin,
            t.stale_form,
        ));
    }
    Ok((auth, s, t))
}

/// Stores the list and has the site split again.
fn store(app: &App, auth: &crate::auth::Auth, defs: &[SectionDef]) -> Result<(), ()> {
    auth.db
        .set_sections(defs)
        .map_err(|e| qlog::error!("разделы: {e:#}"))?;
    app.resplit.notify_one();
    Ok(())
}

pub async fn save(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let csrf = fields
        .iter()
        .find(|(k, _)| k == "csrf")
        .map(|(_, v)| v.as_str())
        .unwrap_or_default();
    let (auth, s, t) = match admin_form(&app, &headers, csrf) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (orig, mut draft) = from_form(&fields);
    let Ok(mut defs) = auth.db.sections() else {
        return message(
            &app,
            t,
            StatusCode::INTERNAL_SERVER_ERROR,
            t.admin,
            t.db_error,
        );
    };
    // the users the section had: kept even if they are gone from the database
    let had: Vec<i64> = defs
        .iter()
        .find(|d| d.id == orig)
        .map(|d| d.users.clone())
        .unwrap_or_default();
    let new = orig.is_empty();
    let error = |code: &str, draft: &SectionDef, defs: &[SectionDef]| {
        let note = format!(r#"<p class="bad msg">{}</p>"#, esc(&error_text(t, code)));
        let here = form_url(if new { NEW } else { &orig });
        render(
            &app,
            t,
            &s,
            defs,
            draft,
            new,
            &note,
            &here,
            StatusCode::BAD_REQUEST,
        )
    };
    if new {
        defs.push(draft.clone());
    } else {
        // the id stays what it was
        draft.id = orig.clone();
        match defs.iter_mut().find(|d| d.id == orig) {
            Some(d) => *d = draft.clone(),
            None => return error("gone", &draft, &defs),
        }
    }
    let listed = || {
        if new {
            defs[..defs.len() - 1].to_vec()
        } else {
            defs.clone()
        }
    };
    if let Err((_, code)) = check_sections(&defs) {
        return error(code, &draft, &listed());
    }
    if !draft.banner.iter().all(|l| sitegen::banner::drawable(l)) {
        return error("banner-chars", &draft, &listed());
    }
    let known: Vec<i64> = auth
        .db
        .users()
        .map(|u| u.iter().map(|u| u.id).collect())
        .unwrap_or_default();
    if draft
        .users
        .iter()
        .any(|u| !known.contains(u) && !had.contains(u))
    {
        return error("users", &draft, &listed());
    }
    // libraries: the built-in, the added (or ones the section had already)
    let before = || {
        auth.db
            .sections()
            .ok()
            .and_then(|d| d.into_iter().find(|d| d.id == orig))
    };
    let added = app
        .library
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .added
        .clone();
    let had = before().map(|d| d.libraries).unwrap_or_default();
    if draft
        .libraries
        .iter()
        .any(|l| !LIBRARIES.contains(&l.as_str()) && !added.contains(l) && !had.contains(l))
    {
        return error("libraries", &draft, &listed());
    }
    // folders the last scan found (or the section had already)
    let known: Vec<String> = app
        .library
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .folders
        .iter()
        .map(|(k, _, _)| k.clone())
        .collect();
    let before: Vec<String> = before().map(|d| d.folders).unwrap_or_default();
    if !known.is_empty()
        && draft
            .folders
            .iter()
            .any(|f| !known.contains(f) && !before.contains(f))
    {
        return error("folders", &draft, &listed());
    }
    if store(&app, &auth, &defs).is_err() {
        return message(
            &app,
            t,
            StatusCode::INTERNAL_SERVER_ERROR,
            t.admin,
            t.db_error,
        );
    }
    crate::routes::back(&form_url(&draft.id), "saved")
}

#[derive(Deserialize)]
pub struct MoveForm {
    csrf: String,
    id: String,
    dir: String,
}

pub async fn move_one(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<MoveForm>,
) -> Response {
    let (auth, _, t) = match admin_form(&app, &headers, &f.csrf) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Ok(mut defs) = auth.db.sections() else {
        return message(
            &app,
            t,
            StatusCode::INTERNAL_SERVER_ERROR,
            t.admin,
            t.db_error,
        );
    };
    if let Some(i) = defs.iter().position(|d| d.id == f.id) {
        let j = match f.dir.as_str() {
            "up" => i.checked_sub(1),
            _ => (i + 1 < defs.len()).then_some(i + 1),
        };
        if let Some(j) = j {
            defs.swap(i, j);
            if store(&app, &auth, &defs).is_err() {
                return message(
                    &app,
                    t,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    t.admin,
                    t.db_error,
                );
            }
        }
    }
    see_other(&form_url(&f.id), &[])
}

#[derive(Deserialize)]
pub struct IdForm {
    csrf: String,
    id: String,
}

pub async fn delete(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<IdForm>,
) -> Response {
    let (auth, s, t) = match admin_form(&app, &headers, &f.csrf) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Ok(defs) = auth.db.sections() else {
        return message(
            &app,
            t,
            StatusCode::INTERNAL_SERVER_ERROR,
            t.admin,
            t.db_error,
        );
    };
    let Some(gone) = defs.iter().find(|d| d.id == f.id).cloned() else {
        return see_other("/admin/sections", &[]);
    };
    let left: Vec<SectionDef> = defs.iter().filter(|d| d.id != f.id).cloned().collect();
    if let Err((_, code)) = check_sections(&left) {
        let note = format!(r#"<p class="bad msg">{}</p>"#, esc(&error_text(t, code)));
        let here = form_url(&f.id);
        return render(
            &app,
            t,
            &s,
            &defs,
            &gone,
            false,
            &note,
            &here,
            StatusCode::BAD_REQUEST,
        );
    }
    if store(&app, &auth, &left).is_err() {
        return message(
            &app,
            t,
            StatusCode::INTERNAL_SERVER_ERROR,
            t.admin,
            t.db_error,
        );
    }
    crate::routes::back("/admin/sections", "deleted")
}

#[derive(Deserialize)]
pub struct CsrfOnly {
    csrf: String,
}

pub async fn rescan(
    Shared(app): Shared<Arc<App>>,
    headers: HeaderMap,
    Form(f): Form<CsrfOnly>,
) -> Response {
    if let Err(r) = admin_form(&app, &headers, &f.csrf) {
        return r;
    }
    app.library
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .scanning = true;
    app.rescan_as_is
        .store(true, std::sync::atomic::Ordering::Relaxed);
    app.rescan.notify_one();
    let _: Option<HeaderValue> = None;
    crate::routes::back("/admin/sections", "rescan")
}

/// Settings key: the added libraries a section has been made for already (a JSON list):
/// each gets one once, and a section deleted in the admin pages does not come back.
const AUTO_KEY: &str = "auto_sections";

/// A section for every added library (`--library`) that no section names yet and that
/// has files: the library's id as its path (`<id>/`), its label and banner (upper case;
/// "ALBUMS" under it, Audius's "TRACKS"), the kinds its files are of, closed (`users`, none ticked: nobody
/// sees it until an administrator ticks the users). `found`: the added libraries and
/// their kinds of files ([`KINDS`] ids); `done`: those made before. Returns the new list
/// (none: nothing to add) and the libraries handled now (a section made, or one that
/// cannot be: logged, not tried again).
pub fn auto_sections(
    defs: &[SectionDef],
    found: &[(String, Vec<String>)],
    done: &[String],
) -> (Option<Vec<SectionDef>>, Vec<String>) {
    let mut out = defs.to_vec();
    let mut handled = Vec::new();
    for (id, kinds) in found {
        if kinds.is_empty() || done.contains(id) || LIBRARIES.contains(&id.as_str()) {
            continue;
        }
        handled.push(id.clone());
        if out.iter().any(|d| d.libraries.contains(id)) {
            continue;
        }
        let name: String = id.to_uppercase();
        // the radio has a banner of its own; Audius gives tracks, the other libraries albums
        let banner = if id == crate::live::LIBRARY {
            crate::live::BANNER.map(str::to_owned)
        } else {
            [
                name.chars().take(12).collect(),
                if id == crate::audius::LIBRARY {
                    "TRACKS"
                } else {
                    "ALBUMS"
                }
                .to_owned(),
            ]
        };
        let def = SectionDef {
            id: id.clone(),
            path: format!("{id}/"),
            label: if id == crate::live::LIBRARY {
                banner.join(" ")
            } else {
                name.chars().take(16).collect()
            },
            banner,
            local: false,
            kinds: kinds.clone(),
            libraries: vec![id.clone()],
            folders: Vec::new(),
            podcasts: false,
            visible: true,
            access: Access::Users,
            users: Vec::new(),
        };
        let mut next = out.clone();
        next.push(def);
        match check_sections(&next) {
            Ok(()) => {
                qlog::info!(
                    "Медиатека {id}: новый раздел /{id}/, закрыт — отметьте пользователей в админке"
                );
                out = next;
            }
            Err((_, e)) => {
                qlog::warn!("медиатека {id}: раздел не создан ({e}), заведите его в админке")
            }
        }
    }
    let changed = out.len() != defs.len();
    (changed.then_some(out), handled)
}

/// [`auto_sections`] with the database: stores the new list and the libraries handled.
/// Returns the list to build with.
pub fn add_library_sections(
    auth: &crate::auth::Auth,
    defs: Vec<SectionDef>,
    found: &[(String, Vec<String>)],
) -> Vec<SectionDef> {
    let done: Vec<String> = auth
        .db
        .setting(AUTO_KEY)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let (new, handled) = auto_sections(&defs, found, &done);
    if handled.is_empty() {
        return defs;
    }
    if let Some(new) = &new
        && let Err(e) = auth.db.set_sections(new)
    {
        qlog::error!("разделы медиатек: {e:#}");
        return defs;
    }
    let all: Vec<String> = done.into_iter().chain(handled).collect();
    if let Err(e) = serde_json::to_string(&all)
        .map_err(anyhow::Error::from)
        .and_then(|v| auth.db.set_setting(AUTO_KEY, Some(&v)))
    {
        qlog::error!("разделы медиатек: {e:#}");
    }
    new.unwrap_or(defs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_for_a_new_library() {
        let presets = podscan::catalog::presets();
        let found = vec![
            ("albums".to_owned(), vec!["flac".to_owned()]),
            ("empty".to_owned(), vec![]),
        ];
        let (new, handled) = auto_sections(&presets, &found, &[]);
        let new = new.expect("a section added");
        assert_eq!(handled, ["albums"]);
        let d = new.last().unwrap();
        assert_eq!(
            (d.id.as_str(), d.path.as_str(), d.label.as_str()),
            ("albums", "albums/", "ALBUMS")
        );
        assert_eq!(d.libraries, ["albums"]);
        assert_eq!(d.kinds, ["flac"]);
        // closed: nobody until ticked
        assert_eq!((d.access, d.users.len()), (Access::Users, 0));
        assert!(check_sections(&new).is_ok());
        // once: made before (or deleted since), or named by a section already
        assert_eq!(
            auto_sections(&presets, &found, &["albums".to_owned()]),
            (None, vec![])
        );
        assert_eq!(auto_sections(&new, &found, &[]).0, None);
        // a library whose id is a reserved path: handled (not tried again), no section
        let bad = vec![("player".to_owned(), vec!["flac".to_owned()])];
        assert_eq!(
            auto_sections(&presets, &bad, &[]),
            (None, vec!["player".to_owned()])
        );
    }

    #[test]
    fn the_radio_s_section() {
        let presets = podscan::catalog::presets();
        let found = vec![(crate::live::LIBRARY.to_owned(), vec!["aac".to_owned()])];
        let new = auto_sections(&presets, &found, &[]).0.expect("added");
        let d = new.last().unwrap();
        assert_eq!(
            (d.path.as_str(), d.label.as_str(), &d.banner),
            (
                "live/",
                "QUASAR LIVE",
                &["QUASAR".to_owned(), "LIVE".to_owned()]
            )
        );
        assert_eq!(
            (d.access, d.libraries.as_slice()),
            (Access::Users, &["live".to_owned()][..])
        );
        assert!(check_sections(&new).is_ok());
    }

    #[test]
    fn a_section_from_its_form() {
        let f = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        let (orig, d) = from_form(&f(&[
            ("orig", ""),
            ("id", " Kiss "),
            ("path", "/Kiss/"),
            ("label", "KISS"),
            ("b1", "kiss fm"),
            ("b2", "all"),
            ("visible", "1"),
            ("source", "lib"),
            ("kind", "mp3"),
            ("kind", "trackers"),
            ("lib", "media"),
            ("folder", "media/KissFM"),
        ]));
        assert_eq!(orig, "");
        assert_eq!((d.id.as_str(), d.path.as_str()), ("kiss", "kiss/"));
        assert_eq!(d.banner, ["KISS FM".to_owned(), "ALL".to_owned()]);
        assert_eq!(d.kinds, ["mp3", "trackers"]);
        assert!(d.visible && !d.podcasts && !d.local);
        let (_, d) = from_form(&f(&[("path", ""), ("source", "local"), ("kind", "mp3")]));
        assert!(d.local && d.kinds.is_empty() && d.path.is_empty() && !d.visible);
        let (_, d) = from_form(&f(&[
            ("access", "users"),
            ("user", "7"),
            ("user", "3"),
            ("user", "7"),
            ("user", "x"),
        ]));
        assert_eq!((d.access, d.users.as_slice()), (Access::Users, &[3, 7][..]));
        // users only with «only the users ticked»
        let (_, d) = from_form(&f(&[("access", "signed-in"), ("user", "3")]));
        assert_eq!((d.access, d.users.len()), (Access::SignedIn, 0));
        let (_, d) = from_form(&f(&[("access", "<b>")]));
        assert_eq!(d.access, Access::All);
    }

    #[test]
    fn who_sees_a_section() {
        let mut d = blank();
        let (anon, user, other, admin) =
            (None, Some((3, false)), Some((5, false)), Some((9, true)));
        assert!([anon, user, other, admin].iter().all(|v| can_see(&d, *v)));
        d.access = Access::SignedIn;
        assert!(!can_see(&d, anon) && can_see(&d, user) && can_see(&d, other));
        d.access = Access::Users;
        d.users = vec![3];
        assert!(!can_see(&d, anon) && can_see(&d, user) && !can_see(&d, other));
        assert!(!can_see(&d, admin), "administrators too: only when ticked");
        d.users.push(9);
        assert!(can_see(&d, admin));
        d.visible = false;
        assert!(!can_see(&d, user) && !can_see(&d, admin), "hidden: nobody");
    }

    #[test]
    fn every_check_has_its_text() {
        for t in &ui::TEXTS {
            for code in [
                "id",
                "path",
                "label",
                "banner",
                "banner-chars",
                "kinds",
                "libraries",
                "folders",
                "id-taken",
                "path-taken",
                "root-hidden",
                "no-root",
                "users",
                "gone",
            ] {
                assert!(
                    t.s.errors.iter().any(|(c, _)| *c == code),
                    "{}: {code}",
                    t.code
                );
            }
        }
    }
}
