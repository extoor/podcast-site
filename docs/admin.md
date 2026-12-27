**English** | [Українська](admin.uk.md) | [Русский](admin.ru.md)

# The admin pages

The admin pages exist only when the site runs as an application (`siteapp`, in the chart
`app.enabled`; nginx with `PAGES=app`): the static site has no sign-in and no admin. How to
switch it on (the Google client, the Secret, the administrators) is in
[deploy.md](deploy.md).

## Who gets in

- Anyone with a Google account can sign in (the `[☺ sign in]` button on the site, or the
  key L); after that, a passkey added in the profile signs in without Google.
- An administrator is an e-mail from the list given at start (`SITE_ADMINS`, in the chart
  `app.auth.admins`). Signing in never makes anyone an administrator, and the list is not
  kept in the database: to add or remove one, change the list and restart.
- An administrator finds «admin» in the menu of the account button on the site (or presses G):
  that is `/admin`. To everyone else the admin pages answer «not found», just as a page that
  does not exist.
- The ways back to the site (the title «quasar radio», «◄ to the site», Q) lead to the page
  the admin pages (or the profile) were opened from, and the track that played there goes on
  from where it was — in the player's window or its bar, paused if it was paused.

## The screen

The pages look like a text-mode program: a top line (the site, who is signed in, the
language `EN | UA | RU`), a menu line, frames with titles in the border and a line of keys at
the bottom (each key there can be clicked too).

On a wide screen a page has two columns: the list on the left, the selected entry's frames
on the right. The border between them moves: drag the bar between the columns (it shows when
the pointer is over it), or focus it with Tab and use ←→ (Shift+←→ — by tenths); a double
click puts it back. The place is kept in the browser. On a narrow screen there is one
column.

Times are in the browser's time zone. The addresses have no query: what is selected is part
of the path (`/admin/users/<id>`, `/admin/sections/<id>` …), so a page can be bookmarked.

## 1 Users

Everyone who has signed in at least once. For the one selected:

- **Details** — e-mail, the name from Google, the nickname (the site shows it instead of the
  name; the administrator can change it, unique regardless of case), role, status, the
  first and the last sign-in. **Block** ends all of the user's sessions at once; a blocked
  user can't sign in and sees the site as a visitor who is not signed in.
- **Recent sign-ins** — the last entries of the sign-in log for this user.
- **Closed files, 24 h** — what the user has taken from the sections that are not open to
  everyone: how many files and gigabytes, and the last files by the hour, with the IP and the
  device. A file the browser downloads straight from an outside storage has no size here: it
  does not pass through the site.
- **Limits** — this user's own limits on such files: files an hour and gigabytes a day.
  Empty — as for everyone; 0 — no limit.

**Limits for everyone** — the same two limits for every user without their own (empty — the
program's defaults). Administrators have no limits.

## 2 Sign-in log

Every sign-in, refusal, failed attempt and sign-out: time, event (with the reason for a
failure), IP and browser. Kept for 180 days, 10 000 entries at most.

## 3 Sections

A section is a part of the site with its own address, banner and set of files; the switcher
under the banner leads between them. The list is in the switcher's order (▲▼ or Shift+↑↓
move a section); `◆` marks a section not open to everyone. A section's form:

| Field | |
|---|---|
| id | `a-z`, `0-9`, `-`; can't be changed later |
| path | the address `/<path>/`; empty — the site's root (there is always exactly one) |
| label | the name in the switcher, up to 16 characters |
| banner | two lines of the pixel font, up to 12 characters each |
| show on the site | a hidden section is in no switcher and answers «not found» to everyone |
| access | everyone; signed-in visitors; only the users ticked (administrators too only when ticked); only administrators (all of them, nobody to tick) |
| users | with «only the users ticked»: who sees the section and its files |
| source | the libraries, or the visitor's own folder (played in the browser, nothing is uploaded) |
| files | the kinds of files the section takes: MP3, tracker modules, ZX Spectrum music, FLAC, DSD, WAV, Ogg (Vorbis, Opus), AAC (M4A), VGM (OPL), MIDI |
| libraries | where the files come from; none ticked — the built-in ones |
| folders | a finer choice: only the folders ticked; none — every folder of those libraries |
| group by podcast | episodes under podcasts as well as under folders |

The root can't be hidden or closed. Whoever may not see a section gets «not found» for its
pages, playlists and files, as if it were not there — the built-in libraries' files too
(a closed section may take its folders from them); Gopher has only the sections open to
everyone and sends only their files. A file of a section open to everyone is neither
counted nor logged.

A saved change is on the site at once: the folders of the last scan are split again, no file
is read. New files in the libraries need a scan: **Rescan** in the **Libraries** frame (the
site keeps the old data until it is done); the site also rescans on its schedule.

A scan that finds a library empty though the last one had files in it, or can't read most
of them, or can't reach a library's folder at all, stops: that is a volume that has gone
(a storage or a mount down), and a site built from it would lose those pages. The site keeps
what it had, the **Libraries** frame says why the last scan failed, and the scan is tried
again in 10 minutes. A library emptied on purpose: **Rescan** takes it as it is.

A library added to the deployment gets a section of its own after its first scan: closed,
with nobody ticked, so nobody sees it until users are ticked here (or it is opened to the
administrators, as a section for testing the site and the player would be). It is made once: a deleted
one does not come back. The radio (the library `live`, from radiod) gets the section
«QUASAR / LIVE» at `live/` so: its stations are one folder, the ensemble.

## 4 Player

How the player downloads a track: how far ahead, in what pieces, how much is in before the
sound starts. The values are for all file types, and any type may have its own (empty — as
for all types; for all types empty — the player's defaults, shown in the field). The frame
**How it downloads** explains each value. **LIVE (DAB+)** — the site's radio: only how long it
waits (by default it does, a second, whatever all types do: the air has no seek; it starts at
once anyway when the receiver gives the last seconds of the air). A change is seen when the
player starts again (the page opened or reloaded).

## 5 Storage

How the S3 servers with the libraries do, as the site itself sees them: for each of them the wait
of a request for the first byte of its answer — the median, p95 (95 requests of a hundred are
faster) and the longest —, the speed of reading, how much was read, failures and requests made
again, for an hour, a day or a week. Apart: what was read for the listeners, by the scan (its
requests are many and unhurried) and for the covers. The time is the browser's; the numbers are asked for again
every minute, only while the page is seen.

The site only counts; the history is kept by Prometheus, and the page is there when the deployment
says where it is ([deploy.md](deploy.md), `app.metrics`). Neither the names of files nor users are in
those counters. The charts are drawn by uPlot, which the site serves itself.

## 6 Profile

Everyone's own page (`/account`), not only an administrator's: the nickname, the sections (which
of those they may see stand in their menu and in the app; a wish, not a right: the access is set in «3 Sections»), the passkeys
(up to ten; add one after signing in with Google) and the sessions — where you are signed in,
with «end» for one and «sign out everywhere else» — and the apps (Quasar Player on a phone,
[API](api.md)): each with its name, when it signed in and was last used, and «revoke». A
revoked app, and every app of a blocked user, is refused at once; the sign-in log notes the
apps' sign-ins and a refresh token used by another key (a stolen one: the app is revoked).

## Keys

| Key | |
|---|---|
| ↑↓, Home/End | move through the list |
| Enter | into the fields of the frame (↑↓ between them, Space and ←→ change them) |
| Esc | back to the list |
| S, Ctrl+S | save |
| / | find in a folded list |
| N, Del | a new section, delete |
| Shift+↑↓ | a section up or down |
| R | rescan the libraries |
| B | block or unblock the user |
| P | add a passkey (profile) |
| 1–6 | the menu |
| Q | back to the site |

## Security

The admin pages are the application's own pages behind nginx, with their own strict CSP (no
inline scripts). A form is accepted only with the session's CSRF token and from the site's
own pages (Origin/Referer). The session is an `HttpOnly` cookie; the database keeps only its
hash. A session not used for a week ends by itself.
