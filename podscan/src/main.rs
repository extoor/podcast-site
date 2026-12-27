//! podscan CLI: scans the media library, writes playlists and `catalog.json`.

#![forbid(unsafe_code)]

// One allocator everywhere, not the libc's: the static musl the image links (from Zig)
// held 2.5 times the memory of glibc or dlmalloc on a scan of tracker modules, and the
// application ran out of its pod's limit.
#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

use anyhow::{Context, Result, bail};
use podscan::build::{self, Options, Sources};
use std::path::PathBuf;

const USAGE: &str = "\
Использование: podscan [ПАРАМЕТРЫ]

Параметры:
{SOURCES}
  --out <ПАПКА>       каталог сборки (по умолчанию build)
  --rules <ФАЙЛ>      правила подкастов (по умолчанию podcasts.toml)
  --base-url <URL>    базовый URL сайта, например https://example.org
                      (по умолчанию $PODCAST_BASE_URL или http://localhost:8080)
  --allow-empty       медиатека без файлов (или почти все не читаются) — как есть;
                      без него такой скан останавливается: похоже на отвалившийся
                      том, прежний каталог остаётся
  -h, --help          эта справка";

fn usage() -> String {
    USAGE.replace("{SOURCES}", build::SOURCES_HELP)
}

fn parse_args() -> Result<Option<Options>> {
    let mut sources = Sources::default();
    let mut out = PathBuf::from("build");
    let mut rules = PathBuf::from("podcasts.toml");
    let mut base_url = std::env::var("PODCAST_BASE_URL").ok();
    let mut allow_empty = false;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().with_context(|| format!("{name}: нужно значение"));
        if sources.option(&arg, || value(&arg))? {
            continue;
        }
        match arg.as_str() {
            "--out" => out = value("--out")?.into(),
            "--rules" => rules = value("--rules")?.into(),
            "--base-url" => base_url = Some(value("--base-url")?),
            "--allow-empty" => allow_empty = true,
            "-h" | "--help" => {
                println!("{}", usage());
                return Ok(None);
            }
            other => bail!("неизвестный параметр: {other}\n\n{}", usage()),
        }
    }

    let (media, modules, ay, libraries) = sources.open()?;
    let base_url = base_url.unwrap_or_else(|| {
        qlog::warn!("--base-url не задан, используется http://localhost:8080");
        "http://localhost:8080".to_owned()
    });
    Ok(Some(Options {
        media,
        modules: Some(modules),
        ay: Some(ay),
        libraries,
        out,
        rules,
        base_url: build::base_url(&base_url)?,
        sections: podscan::catalog::presets(),
        allow_empty,
        prints: false,
    }))
}

fn main() -> Result<()> {
    let Some(o) = parse_args()? else {
        return Ok(());
    };
    let catalog = build::run(&o)?;
    qlog::info!("Готово: {} → {}", build::summary(&catalog), o.out.display());
    Ok(())
}
