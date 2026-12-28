**English** | [Українська](api.uk.md) | [Русский](api.ru.md)

# Site API v1

The API of the site application (`siteapp`) for the site's own app, Quasar Player (Android). The app
has its own screens and plays the music itself (the audiocore engine); everything it shows and plays
comes from the site through this API: sections, folders and albums, tracks with their format, live
radio, MilkDrop presets, links to files.

It runs with the site application only (`PAGES=app`); a static site has no API. Changes go to the
beta site first, then to production.

## Principles

- One major version in the path: `/api/v1/…`. Additions (new fields, new resources) keep `v1`; a change
  that breaks a client is `v2`, served next to `v1` until the apps moved.
- JSON in UTF-8; times — Unix seconds (UTC); sizes — bytes; durations — seconds.
- The same access rules as the site's pages: without a token — the sections open to everyone; with
  one — what that user sees on the site. A hidden or foreign section, folder or file answers 404, like a
  missing one: nothing hints that it exists.
- No query strings, as everywhere on the site: what is asked for is part of the path; the pages of a
  long list are followed by the `next` link of the answer.
- Cookies never reach the API (nginx drops them): it knows a user by its own tokens only, so no page of
  another site can act with a visitor's session (no CSRF); no CORS header is ever sent.
- Errors: the status and `{"error": "<code>"}` — `not_found`, `invalid_token`, `invalid_dpop_proof`,
  `invalid_request`, `invalid_grant`, `invalid_nick`, `nick_taken`, `too_many`, `too_large`, `slow_down` (with `Retry-After`), `unavailable`,
  `not_ready` (before the first build); never details from inside.
- Caching: every `GET` of the catalog has an `ETag` and `Cache-Control: private, no-cache`;
  `If-None-Match` answers 304.

## Security

### Transport

The app talks HTTPS only (cleartext refused), TLS 1.3 only, does not trust certificates the user
added, and pins the public keys (SPKI) of the issuing chain: the ZeroSSL ECC intermediate plus the
Sectigo and USERTrust ECC roots as backup pins. The site's own key changes on every renewal
(`certificate.privateKey.rotationPolicy: Always`), so it is not pinned. The server address of each
build (beta, prod) comes from the CI secrets at build time and is in no tracked file.

### Sign-in

The way OAuth 2.0 asks of native apps (RFC 8252), with PKCE (RFC 7636); the tokens are bound to a key
of the phone (DPoP, RFC 9449):

1. On first sign-in the app makes an EC P-256 key pair in the Android Keystore (StrongBox where the
   phone has it, not exportable). The private key never leaves the phone.
2. The app opens `/app/allow/<app id>/<challenge>/<state>` in a browser tab (Custom Tab): `app id` —
   its package name (`io.github.extoor.quasar`, `io.github.extoor.quasar.beta`; no other is taken),
   `challenge` — the S256 PKCE challenge (43 characters of base64url), `state` — 16–64 characters of
   base64url. It is a page of its own, in the app's look, with nothing of the site around it:
   Google, a passkey, or «continue» as who the browser is signed in as (forms of the site: an `Origin`
   check, the session's CSRF token). A sign-in with Google begun there comes back to the app; given up
   or failed — to that page, which says so.
3. The page then goes to `<app id>:/signed-in/<code>/<state>` (a private-use scheme, RFC 8252 §7.1) by
   itself and has a button for it; its «Cancel» is `<app id>:/cancelled/<state>`. The code lives 60 s, is good once and only with the PKCE
   verifier the app kept, so an app that caught it could not use it.
4. `POST /api/v1/auth/token` `{"grant": "code", "code", "verifier", "device": "<name>"}` with a `DPoP`
   proof. The device is stored — its user, name, key (its thumbprint, RFC 7638) — and gets
   `{"token_type": "DPoP", "access", "access_until", "refresh", "refresh_until"}`.
5. Every request then: `Authorization: DPoP <access>` and `DPoP: <proof>` — a JWT signed by the device's
   key with `htm` (the method), `htu` (`https://<site><path>`), `iat` (within ±60 s), a unique `jti`
   (a proof is good once) and `ath` (the token's SHA-256). A token with another key's proof, without a
   proof, with an old proof or a proof for another request — 401.
6. `POST /api/v1/auth/token` `{"grant": "refresh", "refresh"}` with a proof of the same key — a new pair;
   the old one is dead. The refresh token just replaced, sent again within 60 s with the same key (the
   answer was lost on the way), gets one more pair; later or with another key — the device is revoked
   (the token was stolen).
7. `POST /api/v1/auth/logout` (token and proof) — the app signs its device out: 204.

- Tokens are 32 random bytes; the database keeps only their SHA-256. An access token lives 10 minutes,
  a refresh token 30 days from its last use. A user may have 20 devices; one more replaces the least
  used.
- On the phone the tokens are kept encrypted with a Keystore key; no key or secret is built into the APK.
- The profile lists the user's apps (name, signed in, address and time of the last use) with a button
  to revoke each; the sign-in log notes the app's sign-ins, sign-outs, revocations and a stolen token.
- A blocked user's devices are refused at once (and work again when unblocked). Signing out of the site
  in a browser does not touch the app.

### Files

The engine reads files in pieces (Range), like the web player. A signed-in app reads every file and
live station through a signed link, the scheme of the links quasar-sink gets (`/sig/…`), made for the
device: `/sig/d<device>.<until>.<signature>/<path>`, an HMAC with the device's own random key (never
sent, kept by the site); it lives 15 minutes and dies with the device (revoked, signed out, its user
blocked). Each request through it is checked as the user's own (the section still theirs, the limits,
the file log). The app asks again before `until`, and the engine goes on from the same byte. Without a
token the app takes a file by its own path (sections open to everyone only). The access log leaves the
signature of `/sig/` links out.

### Limits

- nginx: per address — the site's limit (`RATE_LIMIT` a minute) for `/api/`, and the sign-in's
  (`RATE_LIMIT_SIGN_IN`) for `/api/v1/auth/token` and `/app/`; past it 429 `{"error": "slow_down"}`
  with `Retry-After`. Bodies up to 64 KB (413).
- The application: per device 600 requests a minute; the token endpoint's body up to 16 KB; at most
  1000 sign-ins allowed and not yet taken; proofs remembered for two minutes (100 000 at most).
- The logs hold no tokens, proofs or codes: a device by its number.

## Resources

| Method, path | Token | Answer |
| --- | --- | --- |
| `GET /api/v1/` | — | `{"service": "quasar", "api": 1, "version", "rev"}` — what the app checks first |
| `GET /api/v1/me` | yes | `{"name", "admin"}`; 401 without a token |
| `GET /api/v1/profile` | yes | `{"name", "nick", "google_name", "email", "admin", "created", "passkeys": [{"id", "name", "created", "used"}], "sessions": [{"id", "name", "ip", "created", "used"}], "devices": [{"id", "name", "ip", "created", "used", "current"}], "sections": [{"id", "label", "hidden"}]}` — the user's own profile, as the site's page shows it: `nick` may be empty, `used` of a passkey `null` (never), `sessions` — the browsers signed in, `current` — the app that asks, `sections` — all the user may see, `hidden` — kept out of their lists |
| `POST /api/v1/profile/nick`, `…/sections`, `…/passkeys/delete`, `…/sessions/end`, `…/sessions/end-all`, `…/devices/revoke` | yes | changes of it: `{"nick"}` (empty: none; 400 `invalid_nick`, 409 `nick_taken`), `{"id", "hidden"}` — a section out of the user's lists or back in them (400 for one not in the profile), `{"id"}` of a passkey, a browser, another app; `end-all` has no body: every browser is signed out, the apps stay. Each answers with the profile after it; an `id` not the user's changes nothing; the app itself signs out by `/auth/logout` |
| `GET /api/v1/sections` | optional | `{"sections": [{"id", "label", "banner", "kinds", "search", "folders", "tracks"}]}` in the switcher's order, less those the user has hidden (they open by address as before) |
| `GET /api/v1/sections/<id>` | optional | `{"id", "label", "banner", "kinds", "search", "folders": [{"id", "slug", "title", "group", "tracks", "duration", "cover", "added"}], "podcasts": [{"slug", "title", "tracks", "duration", "cover", "added"}]}` |
| `GET /api/v1/sections/<id>/folders/<slug>` | optional | `{"total", "tracks": [...], "next"}` — 500 tracks a page; `next` — the next page's path, or `null` |
| `GET /api/v1/sections/<id>/podcasts/<slug>` | optional | the same for a podcast's episodes |
| `GET /api/v1/covers/<id>` | optional | a cover, as `cover` names it, or by the id of any track of the album: JPEG, PNG or WebP as it is in the library (up to 16 MB: keep it scaled down); 404 — it has none |
| `GET /api/v1/favourites` | yes | `{"tracks": [...], "folders": [...]}` — the user's favourites, the last marked first: a track and a folder as above, each with `marked` (when), a folder with its `section`; a file that left the libraries — `{"id", "title", "artist", "gone": true, "marked"}`. What the user does not see now is left out |
| `GET /api/v1/favourites/ids` | yes | the same by `id` alone: for the stars of a list |
| `POST /api/v1/favourites` | yes | `{"kind": "track"` or `"folder", "id", "on"}` marks or takes the mark off; the answer — `{"on"}`. 404 — not there or not theirs, 409 `too_many` — 5000 of a kind already. Only a lasting id (a UUID) can be marked |
| `GET /api/v1/recent` | yes | `{"on", "tracks": [...]}` — what the user listened to, the last first, 500 at most: a track as above with `listened` (when), `left` (seconds from its start where it was left; 0 — heard to the end) and `place` — the list to go on in (`section`, `what` — `folders` or `podcasts`, `slug`, `title`), or `null`; a file that left the libraries as in the favourites. `on` — whether the history is kept |
| `POST /api/v1/recent` | yes | `{"id", "at", "ended", "first", "from"}` — what the player plays: `at` seconds from its start, `first` — of this listening for the first time, `from` — the list, `<section>/<folders or podcasts>/<slug>`; 204. Say it after half a minute of music, then every minute, on a pause and at the end |
| `POST /api/v1/recent/forget`, `/api/v1/recent/keep` | yes | `{"id"}` forgets one (no `id`: all); `{"on"}` keeps the history or not (not: what was kept goes); 204 |
| `POST /api/v1/links` | yes | `{"paths": ["/lib/…", …]}` (up to 32) → `{"links": [{"path", "url", "until"}]}`; a file not the user's has no `url` |
| `GET /api/v1/live/<station>` | optional | how a live station comes in — `level` 0–5, SNR, `errors` — and what it says: `text` (`text`, `title`, `artist`, `album`, `running`) or `null`, `picture` — its address beside this one, or `null` (radiod's answer) |
| `GET /api/v1/live/<station>/<name>` | optional | the picture `picture` names: JPEG or PNG, up to 512 KB; its name is of its bytes, so it may be kept; 404 — the station shows another one now |
| `GET /api/v1/player` | optional | the player's buffering settings (the admin pages' «Player») |
| `GET /api/v1/soundfonts` | optional | `{"list": [{"id", "name", "url"}]}`: what MIDI may play on, the first by itself; `url` — a file open to everyone, read by ranges (tens of MB: take the parts a piece needs); 404 if the site has none |
| `GET /api/v1/milkdrop` | optional | `{"first", "presets", "textures", "list": [{"path", "version", "flash"}]}`; 404 if the site has no MilkDrop |
| `POST /api/v1/auth/token`, `/api/v1/auth/logout` | | sign-in, above |

A track: `{"id", "title", "artist", "album", "podcast", "date", "duration", "size", "kind", "format",
"path", "cover"}` — `id` is its lasting id (a UUID), the same when the file is renamed, moved or replaced by
a better copy. Until the database has given one (a new file while it is away) it is 64 bits of the SHA-256 of
the path, as all ids were before siteapp 0.11: take it for text, nothing more. A folder has such an `id` too
(`null` until then), a podcast has none: it is known by its `slug`; `kind` — `mp3`, `trackers`, `zx`, `flac`, `dsd`, `wav`, `ogg`, `aac`, `vgm` or `midi`; `format` —
`codec`, `rate`, `bits`, `channels`, `bitrate`, `detail`, as the scan read them; `path` — the file on the
site (`/media/…`, `/lib/<library>/…`), for a link; `cover` — the address of its picture, `null` where there can be none (modules,
ZX, MIDI, the radio). Whether there is one is known only once read: 404 is an answer to remember. The tracks
of an album have one address; `cover` of a folder or a podcast is its first track's.
`added` of a folder or a podcast — when its newest file came to the library (the file's time, Unix seconds), or `null`.

## Not yet

- Search (`Section::search`, Audius's tracks): the site has it on its pages; in the API later.
