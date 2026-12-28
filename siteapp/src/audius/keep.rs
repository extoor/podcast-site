//! A list of Audius that does not answer during a scan: asked again, within bounds
//! ([`Pace`]), and if it still says nothing, it stays on the site as it was the last time it
//! did ([`Kept`], a file in the build folder, so a restart of the application keeps it
//! too). A list Audius no longer has ([`Kind::Gone`]) goes at once, one that has said
//! nothing for [`KEEP`] goes then.

use anyhow::{Context, Result};
use podscan::catalog::Folder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a list stays without an answer of its own (seconds): a week, the time most
/// of the charts are of.
pub(super) const KEEP: i64 = 7 * 24 * 3600;

/// How many times a list is asked for.
pub(super) const TRIES: u32 = 4;

/// The first pause before asking again (then twice as long each time), and how long a scan
/// goes on asking Audius in all (a slow day's whole scan took one of these three minutes).
const PAUSE: Duration = Duration::from_secs(1);
const IN_ALL: Duration = Duration::from_secs(180);

/// The longest `Retry-After` believed (a clock cannot be set to just any time ahead).
const LONGEST: Duration = Duration::from_secs(24 * 3600);

/// A list that gave nothing: why, and what to make of it.
#[derive(Debug)]
pub(super) struct Miss {
    pub why: anyhow::Error,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Audius no longer has it: an answer too.
    Gone,
    /// The request is not liked: the same again would not help.
    Refused,
    /// No answer, a broken one, a fault of the server's.
    Away,
    /// Too many requests, or the server asks to wait (as long as it says): for all of them.
    Hold(Option<Duration>),
}

impl Miss {
    pub fn away(why: anyhow::Error) -> Self {
        Self {
            why,
            kind: Kind::Away,
        }
    }

    /// What an answer other than `200` means; `retry_after`: its header.
    pub fn of(status: u16, retry_after: Option<&str>) -> Self {
        // seconds; the other form, a date, is not used by APIs like this: our own pause then
        let wait = retry_after
            .and_then(|v| v.trim().parse().ok())
            .map(|s| Duration::from_secs(s).min(LONGEST));
        Self {
            why: anyhow::anyhow!("ответ {status}"),
            kind: match status {
                404 | 410 => Kind::Gone,
                429 => Kind::Hold(wait),
                503 if wait.is_some() => Kind::Hold(wait),
                408 | 500.. => Kind::Away,
                _ => Kind::Refused,
            },
        }
    }
}

/// When a scan's requests may go: not while Audius asks to wait, not past the time a scan
/// has for them.
pub(super) struct Pace {
    till: Instant,
    after: Mutex<Instant>,
    pause: Duration,
}

impl Pace {
    pub fn new() -> Self {
        Self::of(IN_ALL, PAUSE)
    }

    pub fn of(in_all: Duration, pause: Duration) -> Self {
        let now = Instant::now();
        Self {
            till: now + in_all,
            after: Mutex::new(now),
            pause,
        }
    }

    /// Waits till a request may go; `false`: not in the time there is.
    fn turn(&self) -> bool {
        loop {
            // read, not held while asleep: another request may put it off further
            let after = *self.after.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            if after.max(now) >= self.till {
                return false;
            }
            if after <= now {
                return true;
            }
            std::thread::sleep(after - now);
        }
    }

    /// No request at all for `wait`.
    fn hold(&self, wait: Duration) {
        let till = Instant::now() + wait;
        let mut after = self.after.lock().unwrap_or_else(|e| e.into_inner());
        *after = till.max(*after);
    }

    /// Asks till there is an answer, at most [`TRIES`] times.
    pub fn insist<T>(&self, ask: impl Fn() -> Result<T, Miss>) -> Result<T, Miss> {
        let mut pause = self.pause;
        let mut last = Miss::away(anyhow::anyhow!("не спрошен: вышло время"));
        for n in 1..=TRIES {
            if !self.turn() {
                break;
            }
            last = match ask() {
                Err(m) if !matches!(m.kind, Kind::Gone | Kind::Refused) => m,
                done => return done,
            };
            match last.kind {
                Kind::Hold(wait) => self.hold(wait.unwrap_or(pause)),
                // this one alone waits, and not after its last try
                _ if n < TRIES => {
                    let left = self.till.saturating_duration_since(Instant::now());
                    std::thread::sleep(pause.min(left));
                }
                _ => {}
            }
            pause *= 2;
        }
        Err(last)
    }
}

/// Something Audius gave, and when (Unix seconds).
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Got<T> {
    pub at: i64,
    pub what: T,
}

impl<T> Got<T> {
    fn fresh(&self, now: i64) -> bool {
        now - self.at < KEEP
    }
}

/// A playlist or an artist: its id and name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Named {
    pub id: String,
    pub name: String,
}

/// What the lists gave the last time each of them answered.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Kept {
    /// By the folder's slug.
    folders: HashMap<String, Got<Folder>>,
    /// Which playlists, which artists there were.
    pub playlists: Option<Got<Vec<Named>>>,
    pub artists: Option<Got<Vec<Named>>>,
}

impl Kept {
    /// None yet, or not readable (written by another version): nothing is kept.
    pub fn read(file: &Path) -> Self {
        let read = match std::fs::read(file) {
            Ok(b) => serde_json::from_slice(&b).context("не разобран"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(e) => Err(e.into()),
        };
        read.unwrap_or_else(|e| {
            qlog::warn!("Audius: прошлые подборки, {}: {e:#}", file.display());
            Self::default()
        })
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        podscan::build::write_atomic(file, &serde_json::to_vec(self)?)
    }

    /// The folder as it was, if that was not too long ago; its links for the site's address
    /// of now.
    pub fn take(&mut self, slug: &str, now: i64, base_url: &str) -> Option<Got<Folder>> {
        let mut got = self.folders.remove(slug).filter(|g| g.fresh(now))?;
        for e in &mut got.what.episodes {
            e.url = format!("{base_url}/{}", e.path);
        }
        Some(got)
    }

    pub fn put(&mut self, got: Got<Folder>) {
        self.folders.insert(got.what.slug.clone(), got);
    }
}

/// A list's names as of now, or the last ones if it did not answer (`new`: none) and they
/// are not too old.
pub(super) fn names(
    new: Option<Vec<Named>>,
    before: Option<Got<Vec<Named>>>,
    now: i64,
) -> Option<Got<Vec<Named>>> {
    match new {
        Some(what) => Some(Got { at: now, what }),
        None => before.filter(|g| g.fresh(now)),
    }
}
