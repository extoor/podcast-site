//! sitegen CLI: reads `build/catalog.json` and writes `build/gopher/**/gophermap`
//! and `build/www/**/index.html`. With `--scan` it first runs the podscan scan itself,
//! so one command (one container, no shell) builds everything.

#![forbid(unsafe_code)]

// One allocator everywhere, not the libc's: the static musl the image links (from Zig)
// held 2.5 times the memory of glibc or dlmalloc on a scan of tracker modules, and the
// application ran out of its pod's limit.
#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

use anyhow::Result;
use sitegen::site::{self, Settings};

fn main() -> Result<()> {
    let usage = format!(
        "Использование: sitegen [ПАРАМЕТРЫ]\n\nПараметры:\n{}\n  -h, --help            эта справка",
        site::options_help()
    );
    let Some(s) = Settings::parse(std::env::args().skip(1), &usage, &mut |_, _| Ok(false))? else {
        return Ok(());
    };
    let built = site::build(&s)?;
    site::write(&s, &built)?;
    qlog::info!(
        "Готово: меню Gopher {} → {} (сервер в меню: {}:{}), страниц HTML {} → {}",
        built.menus.len(),
        s.build.join("gopher").display(),
        s.server.host,
        s.server.port,
        built.pages.len(),
        s.build.join("www").display()
    );
    Ok(())
}
