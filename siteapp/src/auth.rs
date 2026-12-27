//! Sign-in with Google (OpenID Connect, the authorization code flow with PKCE) and the
//! sessions it opens.
//!
//! - The way out: a random `state` (also in a short-lived cookie, so only the browser that
//!   started can finish), a `nonce` and a PKCE verifier, kept in the database for ten
//!   minutes.
//! - The way back: the state must match the cookie and a stored sign-in (taken once); the
//!   code is exchanged at Google's token endpoint over TLS, so the ID token comes straight
//!   from Google (OpenID Connect Core 3.1.3.7: TLS stands for the signature check there);
//!   its issuer, audience, expiry, nonce and a verified e-mail are checked.
//! - A session: 32 random bytes in an `HttpOnly`, `SameSite=Lax` cookie (`__Host-` and
//!   `Secure` on HTTPS); the database keeps only its SHA-256, so a copy of the database
//!   opens no session. Every session has its own CSRF token for forms.

use crate::db::{Db, Event, LogEntry, Login, Session, User};
use crate::known::Known;
use anyhow::{Context, Result, bail};
use axum::http::{HeaderMap, HeaderValue, header};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];

/// How long a sign-in may take at Google.
const LOGIN_TTL: i64 = 600;
/// How long a session lasts at most (one unused for `db::SESSION_IDLE` ends sooner).
pub const SESSION_TTL: i64 = 30 * 24 * 3600;

/// The OAuth client made in Google Cloud.
pub struct Google {
    pub client_id: String,
    pub client_secret: String,
}

/// Sign-in settings and the database.
pub struct Auth {
    pub db: Db,
    /// What of it every page needs: there while it is away.
    pub known: Known,
    pub google: Google,
    /// The site's public origin (`https://example.org`): the way back from Google and the
    /// only origin forms are taken from.
    pub origin: String,
    /// E-mail addresses of the administrators (lower case).
    pub admins: Vec<String>,
}

/// Who is asking, for the sign-in log: the address (`X-Real-IP`, set by nginx from the
/// visitor's address, trusted proxies' headers only: only nginx reaches the application) and the browser.
#[derive(Debug, Clone, Default)]
pub struct Client {
    pub ip: String,
    pub agent: String,
}

impl Client {
    pub fn of(headers: &HeaderMap) -> Self {
        let text = |h| {
            headers
                .get(h)
                .and_then(|v: &HeaderValue| v.to_str().ok())
                .map(str::trim)
                .unwrap_or_default()
        };
        Self {
            ip: text("x-real-ip")
                .parse::<std::net::IpAddr>()
                .map(|ip| ip.to_string())
                .unwrap_or_default(),
            // kept in the database: a bounded length
            agent: text("user-agent").chars().take(300).collect(),
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// `n` random bytes, base64url.
pub fn random(n: usize) -> Result<String> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("нет случайных чисел: {e}"))?;
    Ok(B64.encode(b))
}

pub fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A path of this site to come back to after signing in, or `/`: never another host
/// (`//host`, `/\host`), never a scheme.
pub fn local_path(p: &str) -> String {
    let ok = p.starts_with('/')
        && !p.starts_with("//")
        && !p.contains('\\')
        && p.len() <= 512
        && !p.chars().any(|c| c.is_control());
    if ok { p.to_owned() } else { "/".to_owned() }
}

/// Percent-encoding for a query value: everything but the unreserved characters.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl Auth {
    /// The database made ready ([`Db::prepare`]) and what every page needs read from it.
    pub async fn prepare(&self) -> Result<()> {
        self.db.prepare().await?;
        self.reread().await
    }

    /// What every page needs as the database has it now.
    pub async fn reread(&self) -> Result<()> {
        let _turn = self.known.turn.lock().await;
        self.read_known().await
    }

    async fn read_known(&self) -> Result<()> {
        let player = crate::player::read(&self.db).await?;
        self.known.set_sections(self.db.sections().await?);
        self.known.set_player(player);
        Ok(())
    }

    /// Replaces the list of sections, for the pages too. Goes on to its end if who asked is
    /// gone: a section closed in the database only would stay open.
    pub async fn set_sections(
        self: &Arc<Self>,
        defs: Vec<podscan::catalog::SectionDef>,
    ) -> Result<()> {
        let auth = self.clone();
        let work = async move {
            let _turn = auth.known.turn.lock().await;
            let done = auth.db.set_sections(&defs).await;
            match done {
                Ok(()) => auth.known.set_sections(defs),
                // whether it was kept is not known (the answer lost): as it is there
                Err(_) => auth.read_known().await?,
            }
            done
        };
        tokio::spawn(work).await?
    }

    fn secure(&self) -> bool {
        self.origin.starts_with("https://")
    }

    /// Cookie names: with the `__Host-` prefix on HTTPS (the browser then takes them only
    /// from this host, path `/`, with `Secure`).
    pub fn cookie_name(&self, name: &str) -> String {
        if self.secure() {
            format!("__Host-{name}")
        } else {
            name.to_owned()
        }
    }

    fn cookie(&self, name: &str, value: &str, max_age: i64) -> HeaderValue {
        let secure = if self.secure() { "; Secure" } else { "" };
        let v = format!(
            "{}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}",
            self.cookie_name(name)
        );
        HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static(""))
    }

    fn redirect_uri(&self) -> String {
        format!("{}/auth/google/callback", self.origin)
    }

    pub fn is_admin(&self, email: &str) -> bool {
        let email = email.to_ascii_lowercase();
        self.admins.contains(&email)
    }

    /// Starts a sign-in: where to send the browser and the cookie binding it to the state.
    pub async fn start(&self, return_to: &str) -> Result<(String, HeaderValue)> {
        self.start_for(local_path(return_to)).await
    }

    /// [`start`](Self::start) for a sign-in that ends not at a page but in the site's app
    /// (`device::Asked::after`).
    pub async fn start_for(&self, return_to: String) -> Result<(String, HeaderValue)> {
        let state = random(32)?;
        let login = Login {
            verifier: random(48)?,
            nonce: random(32)?,
            return_to,
        };
        let challenge = B64.encode(Sha256::digest(login.verifier.as_bytes()));
        let t = now();
        if !self.db.add_login(&state, &login, t, t + LOGIN_TTL).await? {
            bail!("слишком много начатых входов");
        }
        let url = format!(
            "{AUTH_URL}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}\
             &code_challenge={challenge}&code_challenge_method=S256&prompt=select_account",
            encode(&self.google.client_id),
            encode(&self.redirect_uri()),
            encode("openid email profile"),
            state,
            login.nonce,
        );
        Ok((url, self.cookie("login", &state, LOGIN_TTL)))
    }

    /// Where a sign-in under way in this browser is to end (it stays under way).
    pub async fn returns_to(&self, headers: &HeaderMap, state: &str) -> Result<Option<String>> {
        if cookie(headers, &self.cookie_name("login")).as_deref() != Some(state) {
            return Ok(None);
        }
        self.db.login_return(state, now()).await
    }

    /// Finishes a sign-in with Google's answer (and logs how it went): the state checked
    /// against the browser's cookie, the code exchanged, a session opened. The session's
    /// cookie, the login's cleared, where to go and the user; a blocked account fails with
    /// `Blocked` (`e.is::<Blocked>()`).
    pub async fn finish(
        &self,
        headers: &HeaderMap,
        code: &str,
        state: &str,
    ) -> Result<([HeaderValue; 2], String, User)> {
        let result = self.finish_inner(headers, code, state).await;
        let (event, user, detail) = match &result {
            Ok((_, _, u)) => (Event::In, Some(u), String::new()),
            Err((Some(u), _)) => (Event::Blocked, Some(&**u), String::new()),
            Err((None, e)) => (Event::Failed, None, format!("{e:#}")),
        };
        self.log(event, user, &detail, &Client::of(headers)).await;
        result.map_err(|(_, e)| e)
    }

    /// Adds an entry to the sign-in log (a failure to write it is only reported).
    pub async fn log(&self, event: Event, user: Option<&User>, detail: &str, client: &Client) {
        let entry = LogEntry {
            id: 0,
            time: now(),
            user_id: user.map(|u| u.id),
            email: user.map(|u| u.email.clone()).unwrap_or_default(),
            event,
            detail: detail.to_owned(),
            ip: client.ip.clone(),
            agent: client.agent.clone(),
        };
        if let Err(e) = self.db.log(&entry).await {
            qlog::error!("журнал входов: {e:#}");
        }
    }

    /// Ends a user's sessions but the one of `keep` (a token's hash; empty: all of them), and
    /// notes it in the sign-in log.
    pub async fn end_sessions(&self, user: &User, keep: &str, client: &Client) -> Result<()> {
        let n = self.db.end_sessions(user.id, keep).await?;
        if n > 0 {
            self.log(
                Event::Out,
                Some(user),
                &format!("другие сессии: {n}"),
                client,
            )
            .await;
        }
        Ok(())
    }

    /// Revokes an app of the user's (another's: nothing), noted in the sign-in log.
    pub async fn revoke_device(&self, user: &User, id: i64, client: &Client) -> Result<()> {
        if self.db.revoke_device(id, Some(user.id)).await? {
            self.log(
                Event::Out,
                Some(user),
                "приложение отозвано в профиле",
                client,
            )
            .await;
        }
        Ok(())
    }

    /// The sign-in itself; on failure, the user if it was a blocked one.
    #[allow(clippy::type_complexity)]
    async fn finish_inner(
        &self,
        headers: &HeaderMap,
        code: &str,
        state: &str,
    ) -> Result<([HeaderValue; 2], String, User), (Option<Box<User>>, anyhow::Error)> {
        let fail = |e: anyhow::Error| (None, e);
        let cookie_state = cookie(headers, &self.cookie_name("login"));
        if cookie_state.as_deref() != Some(state) || state.is_empty() {
            return Err(fail(anyhow::anyhow!(
                "вход начат в другом браузере или устарел"
            )));
        }
        let login = self
            .db
            .take_login(state, now())
            .await
            .and_then(|l| l.context("вход не найден или устарел"))
            .map_err(fail)?;
        let id_token = self.exchange(code, &login.verifier).await.map_err(fail)?;
        let claims = self
            .check_id_token(&id_token, &login.nonce, now())
            .map_err(fail)?;
        let user = self
            .db
            .sign_in(&claims.sub, &claims.email, &claims.name, now())
            .await
            .map_err(fail)?;
        if user.blocked {
            return Err((Some(Box::new(user)), anyhow::Error::new(Blocked)));
        }
        let session = self
            .open_session(user.id, &Client::of(headers))
            .await
            .map_err(fail)?;
        Ok((
            [session, self.cookie("login", "", 0)],
            login.return_to,
            user,
        ))
    }

    /// A new session of a user, from `client`: its cookie.
    pub async fn open_session(&self, user_id: i64, client: &Client) -> Result<HeaderValue> {
        let token = random(32)?;
        let csrf = random(32)?;
        let t = now();
        self.db
            .add_session(
                &sha256_hex(&token),
                user_id,
                &csrf,
                t,
                t + SESSION_TTL,
                &client.ip,
                &client.agent,
            )
            .await?;
        Ok(self.cookie("session", &token, SESSION_TTL))
    }

    /// The cookie binding a passkey ceremony to the browser (empty value, 0: cleared).
    pub fn passkey_cookie(&self, id: &str, max_age: i64) -> HeaderValue {
        self.cookie("passkey", id, max_age)
    }

    /// The code for the ID token, at Google's token endpoint.
    async fn exchange(&self, code: &str, verifier: &str) -> Result<String> {
        let body = format!(
            "grant_type=authorization_code&code={}&client_id={}&client_secret={}&redirect_uri={}&code_verifier={}",
            encode(code),
            encode(&self.google.client_id),
            encode(&self.google.client_secret),
            encode(&self.redirect_uri()),
            encode(verifier),
        );
        tokio::task::spawn_blocking(move || ask_google(body)).await?
    }
}

/// The token endpoint's answer to `body`: the ID token.
fn ask_google(body: String) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .post(TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body)
        .context("Google недоступен")?;
    let status = resp.status();
    let json: serde_json::Value = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_json()
        .context("ответ Google не JSON")?;
    if !status.is_success() {
        bail!(
            "Google отказал: {} {}",
            status.as_u16(),
            json.get("error").and_then(|e| e.as_str()).unwrap_or("")
        );
    }
    json.get("id_token")
        .and_then(|t| t.as_str())
        .map(str::to_owned)
        .context("нет id_token в ответе Google")
}

impl Auth {
    /// The claims of an ID token from the token endpoint (its signature: see the module).
    pub fn check_id_token(&self, token: &str, nonce: &str, now: i64) -> Result<Claims> {
        let payload = token.split('.').nth(1).context("id_token не JWT")?;
        let bytes = B64.decode(payload).context("id_token: base64")?;
        let c: serde_json::Value = serde_json::from_slice(&bytes).context("id_token: JSON")?;
        let s = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("");
        if !ISSUERS.contains(&s("iss")) {
            bail!("id_token: чужой издатель");
        }
        let aud_ok = match c.get("aud") {
            Some(serde_json::Value::String(a)) => *a == self.google.client_id,
            Some(serde_json::Value::Array(a)) => {
                a.iter().any(|x| x.as_str() == Some(&self.google.client_id))
            }
            _ => false,
        };
        if !aud_ok {
            bail!("id_token: не для этого клиента");
        }
        let exp = c.get("exp").and_then(|v| v.as_i64()).unwrap_or(0);
        if exp + 60 < now {
            bail!("id_token: истёк");
        }
        if s("nonce") != nonce || nonce.is_empty() {
            bail!("id_token: чужой nonce");
        }
        let verified = matches!(c.get("email_verified"), Some(serde_json::Value::Bool(true)))
            || s("email_verified") == "true";
        if s("sub").is_empty() || s("email").is_empty() || !verified {
            bail!("id_token: нет подтверждённого e-mail");
        }
        let name = if s("name").is_empty() {
            s("email")
        } else {
            s("name")
        };
        Ok(Claims {
            sub: s("sub").to_owned(),
            email: s("email").to_owned(),
            name: name.chars().take(100).collect(),
        })
    }

    /// The session of the request's cookie, if any. An error is the database's: who asks is
    /// not known, which is not the same as signed out.
    pub async fn session(&self, headers: &HeaderMap) -> Result<Option<(Session, String)>> {
        let Some(hash) = self.session_hash(headers) else {
            return Ok(None);
        };
        let t = now();
        let Some(s) = self.db.session(&hash, t).await? else {
            return Ok(None);
        };
        // where and when it is used: kept (a write a minute at most, or on a change), and a
        // change of address or browser goes into the sign-in log
        let client = Client::of(headers);
        let moved = !client.ip.is_empty()
            && ((!s.ip.is_empty() && s.ip != client.ip)
                || (!s.agent.is_empty() && s.agent != client.agent));
        if moved || (!client.ip.is_empty() && t - s.last_seen >= 60) {
            if moved {
                let detail = format!(
                    "{} → {}{}",
                    s.ip,
                    client.ip,
                    if s.agent != client.agent {
                        format!(
                            "; {} → {}",
                            crate::ui::device(&s.agent),
                            crate::ui::device(&client.agent)
                        )
                    } else {
                        String::new()
                    }
                );
                self.log(Event::Moved, Some(&s.user), &detail, &client)
                    .await;
            }
            if let Err(e) = self
                .db
                .touch_session(&hash, t, &client.ip, &client.agent)
                .await
            {
                qlog::error!("сессия: {e:#}");
            }
        }
        Ok(Some((s, hash)))
    }

    /// The hash of the token in the request's cookie, a session's or not.
    pub fn session_hash(&self, headers: &HeaderMap) -> Option<String> {
        cookie(headers, &self.cookie_name("session")).map(|t| sha256_hex(&t))
    }

    /// The cookie that ends a session in the browser.
    pub fn clear_session(&self) -> HeaderValue {
        self.cookie("session", "", 0)
    }

    /// Whether a form came from this site: the `Origin` header (or, without it, the
    /// `Referer`) must be the site's origin, and the form's CSRF token the session's.
    pub fn form_ok(&self, headers: &HeaderMap, session: &Session, csrf: &str) -> bool {
        self.same_origin(headers)
            && !csrf.is_empty()
            && constant_eq(csrf.as_bytes(), session.csrf.as_bytes())
    }

    /// Whether a request came from a page of this site: its `Origin` (or, without one, its
    /// `Referer`) is the site's origin.
    pub fn same_origin(&self, headers: &HeaderMap) -> bool {
        let from = headers
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .or_else(|| {
                let r = headers.get(header::REFERER)?.to_str().ok()?;
                let rest = r.strip_prefix(&self.origin)?;
                (rest.is_empty() || rest.starts_with('/')).then(|| self.origin.clone())
            });
        from.as_deref() == Some(self.origin.as_str())
    }
}

/// What the site takes from an ID token.
#[derive(Debug, PartialEq)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub name: String,
}

/// A cookie of the request by name.
pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned())
        .filter(|v| !v.is_empty())
}

pub fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A sign-in refused: the account is blocked.
#[derive(Debug)]
pub struct Blocked;

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("учётная запись заблокирована")
    }
}

impl std::error::Error for Blocked {}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(db: Db, origin: &str) -> Auth {
        Auth {
            db,
            known: Known::new(std::env::temp_dir().join("siteapp-none.json")),
            google: Google {
                client_id: "cid.apps.googleusercontent.com".into(),
                client_secret: "secret".into(),
            },
            origin: origin.into(),
            admins: vec!["admin@example.org".into()],
        }
    }

    async fn auth(origin: &str) -> Auth {
        with(crate::db::testing::fresh().await, origin)
    }

    fn jwt(claims: serde_json::Value) -> String {
        format!("e30.{}.sig", B64.encode(claims.to_string()))
    }

    #[test]
    fn id_token_checks() {
        let a = with(crate::db::testing::away(), "https://example.org");
        let good = serde_json::json!({
            "iss": "https://accounts.google.com", "aud": "cid.apps.googleusercontent.com",
            "exp": 1000, "nonce": "n", "sub": "123", "email": "x@example.org",
            "email_verified": true, "name": "X"
        });
        assert_eq!(
            a.check_id_token(&jwt(good.clone()), "n", 900).unwrap(),
            Claims {
                sub: "123".into(),
                email: "x@example.org".into(),
                name: "X".into()
            }
        );
        for (k, v) in [
            ("iss", serde_json::json!("https://evil.example")),
            ("aud", serde_json::json!("other")),
            ("exp", serde_json::json!(100)),
            ("nonce", serde_json::json!("m")),
            ("email_verified", serde_json::json!(false)),
            ("sub", serde_json::json!("")),
        ] {
            let mut c = good.clone();
            c[k] = v;
            assert!(a.check_id_token(&jwt(c), "n", 900).is_err(), "{k}");
        }
        assert!(a.check_id_token("garbage", "n", 900).is_err());
        assert!(a.check_id_token(&jwt(good), "", 900).is_err(), "no nonce");
    }

    #[tokio::test]
    async fn start_and_state() {
        let a = auth("https://example.org").await;
        let (url, c) = a.start("//evil.example/x").await.unwrap();
        assert!(url.starts_with(AUTH_URL));
        assert!(url.contains("redirect_uri=https%3A%2F%2Fexample.org%2Fauth%2Fgoogle%2Fcallback"));
        assert!(url.contains("code_challenge_method=S256"));
        let c = c.to_str().unwrap();
        assert!(c.starts_with("__Host-login=") && c.contains("HttpOnly") && c.contains("Secure"));
        let state = c["__Host-login=".len()..].split(';').next().unwrap();
        // another browser (no cookie) cannot finish
        let err = a
            .finish(&HeaderMap::new(), "code", state)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("другом браузере"));
        // the stored sign-in goes back to / (not another host)
        assert_eq!(
            a.db.take_login(state, now())
                .await
                .unwrap()
                .unwrap()
                .return_to,
            "/"
        );
    }

    #[tokio::test]
    async fn paths_cookies_forms() {
        for (p, want) in [
            ("/zx/", "/zx/"),
            ("//evil", "/"),
            ("/\\evil", "/"),
            ("https://evil", "/"),
            ("", "/"),
        ] {
            assert_eq!(local_path(p), want, "{p}");
        }
        let dev = with(crate::db::testing::away(), "http://localhost:8080");
        assert_eq!(dev.cookie_name("session"), "session");
        assert!(
            !dev.cookie("session", "t", 1)
                .to_str()
                .unwrap()
                .contains("Secure")
        );

        let a = auth("https://example.org").await;
        assert!(a.is_admin("Admin@Example.org"));
        assert!(!a.is_admin("x@example.org"));
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            "a=1; __Host-session=tok; b=2".parse().unwrap(),
        );
        assert_eq!(cookie(&h, "__Host-session").as_deref(), Some("tok"));

        let u = a.db.sign_in("s", "x@example.org", "X", 1).await.unwrap();
        let s = Session {
            user: u,
            csrf: "c".into(),
            ip: String::new(),
            agent: String::new(),
            last_seen: 1,
            row: 1,
        };
        let mut h = HeaderMap::new();
        assert!(!a.form_ok(&h, &s, "c"), "no origin");
        h.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
        assert!(!a.form_ok(&h, &s, "c"));
        h.insert(header::ORIGIN, "https://example.org".parse().unwrap());
        assert!(a.form_ok(&h, &s, "c"));
        assert!(!a.form_ok(&h, &s, "d"));
        assert!(!a.form_ok(&h, &s, ""));
        let mut h = HeaderMap::new();
        h.insert(
            header::REFERER,
            "https://example.org.evil/".parse().unwrap(),
        );
        assert!(!a.form_ok(&h, &s, "c"));
        h.insert(
            header::REFERER,
            "https://example.org/admin".parse().unwrap(),
        );
        assert!(a.form_ok(&h, &s, "c"));
    }
}
