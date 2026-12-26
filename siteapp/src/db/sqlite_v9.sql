-- The schema of the SQLite database siteapp had before PostgreSQL (its version 9), for the
-- test of the import only.
CREATE TABLE users (
    id          INTEGER PRIMARY KEY,
    google_sub  TEXT NOT NULL UNIQUE,
    email       TEXT NOT NULL,
    name        TEXT NOT NULL,
    created     INTEGER NOT NULL,
    last_login  INTEGER NOT NULL,
    blocked     INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE sessions (
    token_hash  TEXT PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    csrf        TEXT NOT NULL,
    created     INTEGER NOT NULL,
    expires     INTEGER NOT NULL
);
CREATE INDEX sessions_user ON sessions(user_id);
CREATE TABLE logins (
    state       TEXT PRIMARY KEY,
    verifier    TEXT NOT NULL,
    nonce       TEXT NOT NULL,
    return_to   TEXT NOT NULL,
    expires     INTEGER NOT NULL
);

CREATE TABLE login_log (
    id          INTEGER PRIMARY KEY,
    time        INTEGER NOT NULL,
    user_id     INTEGER REFERENCES users(id) ON DELETE SET NULL,
    email       TEXT NOT NULL DEFAULT '',
    event       TEXT NOT NULL,
    detail      TEXT NOT NULL DEFAULT '',
    ip          TEXT NOT NULL DEFAULT '',
    agent       TEXT NOT NULL DEFAULT ''
);
CREATE INDEX login_log_user ON login_log(user_id, id);

ALTER TABLE users ADD COLUMN nick TEXT NOT NULL DEFAULT '';
-- the nickname in lower case (Unicode, by the application: NOCASE folds ASCII only)
ALTER TABLE users ADD COLUMN nick_key TEXT NOT NULL DEFAULT '';
CREATE UNIQUE INDEX users_nick ON users(nick_key) WHERE nick_key <> '';

-- the site's sections, in the switcher's order: each one's definition as JSON
-- (podscan::catalog::SectionDef); empty: the presets
CREATE TABLE sections (
    pos         INTEGER PRIMARY KEY,
    def         TEXT NOT NULL
);

-- passkeys (WebAuthn), added to an account after a Google sign-in. The user handle the
-- authenticators keep: random, made with the first passkey (never the e-mail).
ALTER TABLE users ADD COLUMN webauthn_id BLOB;
CREATE UNIQUE INDEX users_webauthn ON users(webauthn_id) WHERE webauthn_id IS NOT NULL;
CREATE TABLE passkeys (
    id          INTEGER PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    cred_id     BLOB NOT NULL UNIQUE,
    -- DER SubjectPublicKeyInfo and its COSE algorithm (-7 ES256, -8 EdDSA, -257 RS256)
    public_key  BLOB NOT NULL,
    alg         INTEGER NOT NULL,
    sign_count  INTEGER NOT NULL DEFAULT 0,
    name        TEXT NOT NULL DEFAULT '',
    created     INTEGER NOT NULL,
    last_used   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX passkeys_user ON passkeys(user_id);
-- a ceremony under way: the challenge, by the id in the browser's cookie; user_id: whose
-- passkey is being added (none: a sign-in)
CREATE TABLE challenges (
    id          TEXT PRIMARY KEY,
    challenge   TEXT NOT NULL,
    user_id     INTEGER REFERENCES users(id) ON DELETE CASCADE,
    expires     INTEGER NOT NULL
);

-- where a session is used from (the last request), and when: the profile lists them, a
-- session unused for SESSION_IDLE ends
ALTER TABLE sessions ADD COLUMN ip TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN agent TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN last_seen INTEGER NOT NULL DEFAULT 0;
UPDATE sessions SET last_seen = created;

-- the added libraries' files a user took, by the hour: from where, how much
CREATE TABLE file_log (
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    hour        INTEGER NOT NULL,
    path        TEXT NOT NULL,
    ip          TEXT NOT NULL DEFAULT '',
    agent       TEXT NOT NULL DEFAULT '',
    bytes       INTEGER NOT NULL DEFAULT 0,
    requests    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, hour, path)
);
CREATE INDEX file_log_hour ON file_log(hour);

-- the site's settings an administrator changes (absent: the program's defaults)
CREATE TABLE settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL
);
-- a user's own limits on the added libraries' files (NULL: the site's)
ALTER TABLE users ADD COLUMN limit_files INTEGER;
ALTER TABLE users ADD COLUMN limit_gb INTEGER;

-- the site's app (Quasar Player) on a user's phone: its key (DPoP, the thumbprint and the
-- public point), its tokens' hashes; deleting the row revokes it
CREATE TABLE devices (
    id              INTEGER PRIMARY KEY,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    jkt             TEXT NOT NULL UNIQUE,
    point           BLOB NOT NULL,
    -- the key its signed links to files are made with (random, never sent)
    link_key        TEXT NOT NULL,
    access_hash     TEXT NOT NULL UNIQUE,
    access_until    INTEGER NOT NULL,
    refresh_hash    TEXT NOT NULL UNIQUE,
    refresh_until   INTEGER NOT NULL,
    -- the refresh token just replaced and when: used again soon (an answer lost on the way)
    -- it gets a new pair, later it revokes the device
    prev_hash       TEXT NOT NULL DEFAULT '',
    rotated         INTEGER NOT NULL DEFAULT 0,
    created         INTEGER NOT NULL,
    last_seen       INTEGER NOT NULL,
    ip              TEXT NOT NULL DEFAULT '',
    agent           TEXT NOT NULL DEFAULT ''
);
CREATE INDEX devices_user ON devices(user_id);
CREATE INDEX devices_prev ON devices(prev_hash) WHERE prev_hash <> '';
-- an app's sign-in allowed in the browser: the code's hash (good once), whose, the PKCE
-- challenge it must answer
CREATE TABLE app_codes (
    code_hash   TEXT PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    challenge   TEXT NOT NULL,
    expires     INTEGER NOT NULL
);
PRAGMA user_version = 9;
