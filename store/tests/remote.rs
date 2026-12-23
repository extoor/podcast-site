//! A library in a real S3 server against the folder it was copied from (by rclone, under
//! its crypt or not): every name, size and byte, by streams and by a file read here and
//! there. Not in the repository: run by utils/store-check.sh, which makes them.
//!   STORE_CONF=<rclone.conf> STORE_AT=<remote:path> STORE_DIR=<folder>

use std::io::{Read, Seek, SeekFrom};
use store::{Conf, Store};

fn compare(a: &Store, b: &Store, dir: &str, files: &mut Vec<String>) {
    let list = |s: &Store| {
        let mut e = s.entries(dir).unwrap();
        e.iter_mut().for_each(|e| {
            e.modified = None;
            if e.folder {
                e.size = 0;
            }
        });
        e.sort_by(|a, b| a.name.cmp(&b.name));
        e
    };
    let (x, y) = (list(a), list(b));
    assert_eq!(x, y, "{dir:?}");
    for e in x {
        let path = if dir.is_empty() {
            e.name
        } else {
            format!("{dir}/{}", e.name)
        };
        if e.folder {
            compare(a, b, &path, files);
        } else {
            files.push(path);
        }
    }
}

#[test]
fn as_the_folder() {
    let var = |k: &str| std::env::var(k).ok();
    let (Some(conf), Some(at), Some(dir)) = (var("STORE_CONF"), var("STORE_AT"), var("STORE_DIR"))
    else {
        return;
    };
    let conf = Conf::parse(&std::fs::read_to_string(conf).unwrap()).unwrap();
    let far = Store::parse(&at, Some(&conf)).unwrap();
    let here = Store::folder(dir);
    let mut files = Vec::new();
    compare(&here, &far, "", &mut files);
    assert!(!files.is_empty());
    // the same places at every run
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n.max(1)
    };
    let mut bytes = 0;
    for f in &files {
        let want = here.read(f, u64::MAX).unwrap();
        let len = want.len() as u64;
        bytes += len;
        let get = |from: u64, n: u64| {
            let mut out = Vec::new();
            far.stream(f, from, n)
                .unwrap()
                .read_to_end(&mut out)
                .unwrap();
            out
        };
        assert!(get(0, u64::MAX) == want, "{f}: целиком");
        assert_eq!(far.len(f).unwrap(), len, "{f}");
        let mut open = far.open(f).unwrap();
        assert_eq!(open.len(), len);
        let mut places = vec![
            (0, 1),
            (len, 1),
            (len.saturating_sub(1), 5),
            (65_535, 2),
            (65_536, 1),
        ];
        places.extend((0..6).map(|_| (random(len), random(300_000))));
        for (from, n) in places {
            let a = (from.min(len)) as usize;
            let part = &want[a..(from.min(len) + n).min(len) as usize];
            assert!(get(from, n) == part, "{f}: {from}+{n}");
            open.seek(SeekFrom::Start(from)).unwrap();
            let mut got = Vec::new();
            (&mut open).take(n).read_to_end(&mut got).unwrap();
            assert!(got == part, "{f}: место {from}+{n}");
        }
    }
    println!("{at}: файлов {}, {} МБ — то же", files.len(), bytes >> 20);
    let missing = far.open("нет такого").err().unwrap();
    assert_eq!(missing.kind(), std::io::ErrorKind::NotFound, "{missing}");
    for bad in ["../x", "a//b", "/a", "a/..", ""] {
        assert!(far.open(bad).is_err(), "{bad}");
    }
}
