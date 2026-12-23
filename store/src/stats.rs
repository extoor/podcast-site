//! What the S3 servers did for the site, measured where it asks them: how long each request
//! waited for the first byte of its answer, how it ended, what was read and how long that
//! took. One set of counters per remote, purpose and operation: a handful of atomics that
//! only grow, from the start on. The history is Prometheus' (siteapp's `/metrics`).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What a library is read for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Purpose {
    /// The scan: folders listed, files' beginnings read.
    #[default]
    Scan,
    /// Sent to a listener (or to gopherd).
    Play,
    /// A picture of an album.
    Cover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// A folder's listing, a page of it.
    List,
    /// A range of an object.
    Get,
}

impl Purpose {
    pub const ALL: [Self; 3] = [Self::Scan, Self::Play, Self::Cover];

    pub fn name(self) -> &'static str {
        match self {
            Self::Scan => "scan",
            Self::Play => "play",
            Self::Cover => "cover",
        }
    }
}

impl Op {
    pub const ALL: [Self; 2] = [Self::List, Self::Get];

    pub fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Get => "get",
        }
    }
}

/// The histogram's upper bounds, ms; a longer wait is counted after them. The steps are a
/// half at most where the waits mostly are: a percentile is as exact as they are.
pub const BOUNDS: [u32; 20] = [
    5, 10, 15, 20, 30, 40, 60, 80, 100, 150, 200, 300, 400, 600, 800, 1000, 1500, 2500, 5000,
    10_000,
];
pub const BUCKETS: usize = BOUNDS.len() + 1;

/// How a request ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Ok,
    /// Not there, not allowed, another version by now: the server is well.
    Refused,
    /// The server is not there, not well, or too slow.
    Failed,
}

pub struct Meter {
    waits: [AtomicU64; BUCKETS],
    wait_us: AtomicU64,
    refused: AtomicU64,
    failed: AtomicU64,
    retries: AtomicU64,
    bytes: AtomicU64,
    read_us: AtomicU64,
    /// The slowest request of a minute, of this one and the last: the minute's number in
    /// the high half, µs in the low one.
    slowest: [AtomicU64; 2],
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            waits: std::array::from_fn(|_| AtomicU64::default()),
            wait_us: AtomicU64::default(),
            refused: AtomicU64::default(),
            failed: AtomicU64::default(),
            retries: AtomicU64::default(),
            bytes: AtomicU64::default(),
            read_us: AtomicU64::default(),
            slowest: Default::default(),
        }
    }
}

/// A meter's counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Count {
    /// Requests by their wait for the first byte ([`BOUNDS`], then the longer ones).
    pub waits: [u64; BUCKETS],
    pub wait: Duration,
    pub refused: u64,
    pub failed: u64,
    /// Requests made again: after a failure, or to go on with a body that broke.
    pub retries: u64,
    pub bytes: u64,
    /// The time spent waiting for the bytes of the bodies.
    pub read: Duration,
    /// The slowest request of this minute and the last one.
    pub slowest: Duration,
}

impl Count {
    pub fn requests(&self) -> u64 {
        self.waits.iter().sum()
    }
}

fn us(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

/// The minute now is in, since 1970.
fn minute() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 60)
}

impl Meter {
    /// A request was answered, or was not.
    pub fn asked(&self, wait: Duration, end: End) {
        self.asked_at(wait, end, minute());
    }

    fn asked_at(&self, wait: Duration, end: End, minute: u64) {
        let us = us(wait);
        let n = BOUNDS.partition_point(|&ms| u64::from(ms) * 1000 < us);
        self.waits[n].fetch_add(1, Relaxed);
        self.wait_us.fetch_add(us, Relaxed);
        // a later minute is the greater number, whatever was in it
        let mark = minute << 32 | us.min(u64::from(u32::MAX));
        self.slowest[(minute % 2) as usize].fetch_max(mark, Relaxed);
        match end {
            End::Ok => {}
            End::Refused => {
                self.refused.fetch_add(1, Relaxed);
            }
            End::Failed => {
                self.failed.fetch_add(1, Relaxed);
            }
        }
    }

    pub fn again(&self) {
        self.retries.fetch_add(1, Relaxed);
    }

    /// Bytes of a body came.
    pub fn read(&self, bytes: usize, took: Duration) {
        self.bytes.fetch_add(bytes as u64, Relaxed);
        self.read_us.fetch_add(us(took), Relaxed);
    }

    pub fn count(&self) -> Count {
        self.count_at(minute())
    }

    fn count_at(&self, minute: u64) -> Count {
        let get = |a: &AtomicU64| a.load(Relaxed);
        let slowest = self
            .slowest
            .iter()
            .map(get)
            .filter(|m| (m >> 32) + 1 >= minute)
            .map(|m| m & u64::from(u32::MAX))
            .max();
        Count {
            waits: std::array::from_fn(|i| get(&self.waits[i])),
            wait: Duration::from_micros(get(&self.wait_us)),
            refused: get(&self.refused),
            failed: get(&self.failed),
            retries: get(&self.retries),
            bytes: get(&self.bytes),
            read: Duration::from_micros(get(&self.read_us)),
            slowest: Duration::from_micros(slowest.unwrap_or(0)),
        }
    }
}

/// The meters of one remote.
pub struct Meters([[Meter; Op::ALL.len()]; Purpose::ALL.len()]);

impl Meters {
    pub fn of(&self, purpose: Purpose, op: Op) -> &Meter {
        &self.0[purpose as usize][op as usize]
    }

    pub fn each(&self) -> impl Iterator<Item = (Purpose, Op, &Meter)> {
        Purpose::ALL
            .into_iter()
            .flat_map(move |p| Op::ALL.into_iter().map(move |o| (p, o, self.of(p, o))))
    }
}

/// Every remote opened, by its name in rclone.conf (under a crypt: the S3 one's): as many as
/// the configuration names.
static ALL: Mutex<Vec<(String, Arc<Meters>)>> = Mutex::new(Vec::new());

/// The meters of a remote; the same for every library on it.
pub(crate) fn remote(name: &str) -> Arc<Meters> {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, m)) = all.iter().find(|(n, _)| n == name) {
        return m.clone();
    }
    let m = Arc::new(Meters(Default::default()));
    all.push((name.to_owned(), m.clone()));
    all.sort_by(|a, b| a.0.cmp(&b.0));
    m
}

pub fn remotes() -> Vec<(String, Arc<Meters>)> {
    ALL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_into_buckets() {
        assert!(BOUNDS.is_sorted_by(|a, b| a < b));
        let m = Meter::default();
        for us in [0, 5000, 5001, 10_000_000, 10_000_001] {
            m.asked(Duration::from_micros(us), End::Ok);
        }
        m.asked(Duration::from_millis(7), End::Refused);
        m.asked(Duration::from_millis(7), End::Failed);
        m.again();
        m.read(100, Duration::from_micros(5));
        let c = m.count();
        // a bound belongs to its bucket, as Prometheus' `le`
        assert_eq!((c.waits[0], c.waits[1]), (2, 3));
        assert_eq!((c.waits[BUCKETS - 2], c.waits[BUCKETS - 1]), (1, 1));
        assert_eq!((c.requests(), c.refused, c.failed), (7, 1, 1));
        assert_eq!(
            (c.retries, c.bytes, c.read),
            (1, 100, Duration::from_micros(5))
        );
        assert_eq!(c.slowest, Duration::from_micros(10_000_001));
    }

    #[test]
    fn the_slowest_of_two_minutes() {
        let m = Meter::default();
        let ms = Duration::from_millis;
        m.asked_at(ms(900), End::Ok, 100);
        m.asked_at(ms(20), End::Ok, 101);
        assert_eq!(m.count_at(100).slowest, ms(900));
        assert_eq!(m.count_at(101).slowest, ms(900));
        assert_eq!(m.count_at(102).slowest, ms(20));
        assert_eq!(m.count_at(103).slowest, ms(0));
        // the slot of a minute gone by is taken by a quicker one of now
        m.asked_at(ms(5), End::Ok, 102);
        assert_eq!(m.count_at(103).slowest, ms(5));
        // longer than the slot can say
        m.asked_at(Duration::from_secs(10_000), End::Failed, 104);
        assert_eq!(
            m.count_at(104).slowest,
            Duration::from_micros(u32::MAX.into())
        );
    }

    #[test]
    fn a_remote_has_one_set() {
        let (a, b) = (remote("stats-test"), remote("stats-test"));
        assert!(Arc::ptr_eq(&a, &b));
        a.of(Purpose::Play, Op::Get)
            .asked(Duration::from_millis(1), End::Ok);
        let seen: Vec<_> = b
            .each()
            .filter(|(.., m)| m.count().requests() > 0)
            .map(|(p, o, _)| (p.name(), o.name()))
            .collect();
        assert_eq!(seen, [("play", "get")]);
        assert!(remotes().iter().any(|(n, _)| n == "stats-test"));
    }
}
