//! The whole site in one call, for the `sitegen` CLI and the site application alike:
//! the shared options, the build (an optional scan, then menus, pages and the site's own
//! files) and writing it out.

use crate::engine::{Engine, Soundfont};
use crate::gopher::{self, Server};
use crate::html;
use anyhow::{Context, Result, bail};
use podscan::build::{self, Options, Sources};
use podscan::catalog::{Catalog, FORMAT_VERSION};
use std::fs;
use std::path::{Path, PathBuf};

/// The options both programs take, for their `--help`.
pub fn options_help() -> String {
    OPTIONS_HELP.replace("{SOURCES}", build::SOURCES_HELP)
}

const OPTIONS_HELP: &str = "\
  --build <ПАПКА>       каталог сборки с catalog.json (по умолчанию build)
  --scan                сначала просканировать медиатеку (как podscan): плейлисты
                        и catalog.json пишутся в каталог сборки
{SOURCES}
  --rules <ФАЙЛ>        с --scan: правила подкастов (по умолчанию podcasts.toml)
  --allow-empty         с --scan: медиатека без файлов (или почти все не читаются) —
                        как есть; без него такой скан останавливается (похоже на
                        отвалившийся том), прежняя сборка остаётся
  --base-url <URL>      с --scan: базовый URL сайта для плейлистов
                        (по умолчанию $PODCAST_BASE_URL или http://localhost:8080)
  --gopher-host <ИМЯ>   имя Gopher-сервера в меню
                        (по умолчанию $GOPHER_HOST или localhost)
  --gopher-port <ПОРТ>  порт Gopher-сервера в меню
                        (по умолчанию $GOPHER_PORT или 7070)
  --engine <ФАЙЛ>       audiocore.wasm — движок плеера на WebAssembly (бесшовное
                        воспроизведение); без него плеер играет через <audio>
                        (по умолчанию $AUDIOCORE_WASM)
  --soundfont <ФАЙЛ=НАЗВАНИЕ>
                        SoundFont для MIDI на выбор посетителя: файл в /soundfonts/
                        на сайте (его отдаёт веб-сервер) и название в плеере; можно
                        несколько раз, первый — по умолчанию (по умолчанию —
                        строки ФАЙЛ=НАЗВАНИЕ из $SOUNDFONTS)
  --milkdrop <ФАЙЛ>     milkviz.wasm — плагин MilkDrop в плеере (с --engine); пресеты
                        и текстуры отдаёт веб-сервер под /milkdrop/
                        (по умолчанию $MILKDROP_WASM)
  --favourites <ФАЙЛ>   собранный скрипт страницы «Избранное» (web/favourites); только с
                        приложением сайта и входом: оно хранит избранное
                        (по умолчанию $FAVOURITES_JS)";

/// What to build and where.
pub struct Settings {
    pub build: PathBuf,
    pub server: Server,
    /// `--scan`: scan the library first (else read the existing `catalog.json`).
    pub scan: Option<Options>,
    /// `--engine`: audiocore.wasm, the player's WebAssembly engine.
    pub engine: Option<PathBuf>,
    /// `--soundfont`: SoundFonts for MIDI under `/soundfonts/`.
    pub soundfonts: Vec<Soundfont>,
    /// `--milkdrop`: milkviz.wasm, the player's MilkDrop plugin (with `engine` only).
    pub milkdrop: Option<PathBuf>,
    /// `--favourites`: the script of the favourites' page (web/favourites, built); with the
    /// application that keeps them only.
    pub favourites: Option<PathBuf>,
    /// The pages are handed out by the site application (siteapp, which sets this): it
    /// checks every request, so a closed or hidden section's pages are in the same tree as
    /// everyone's; the section switcher is drawn by the page's script from `/auth/me`
    /// (who sees what changes without a page written), and `www/.app` tells a web server
    /// left serving the files itself (nginx without `PAGES=app`) to refuse.
    pub app: bool,
}

/// The mark of a build the site application hands out (see [`Settings::app`]).
pub const APP_MARK: &str = ".app";

/// One parameter the shared ones don't know, given to the program's own parser with a
/// way to take its value; it says whether it knew the parameter.
pub type Extra<'a> = dyn FnMut(&str, &mut dyn FnMut() -> Result<String>) -> Result<bool> + 'a;

impl Settings {
    /// From the command line (without the program name). `None`: `--help` was asked for
    /// (`usage` printed). Parameters other than the shared ones go to `extra`.
    pub fn parse(
        args: impl IntoIterator<Item = String>,
        usage: &str,
        extra: &mut Extra,
    ) -> Result<Option<Self>> {
        let mut build = PathBuf::from("build");
        let mut host = std::env::var("GOPHER_HOST").unwrap_or_else(|_| "localhost".into());
        let mut port = std::env::var("GOPHER_PORT").unwrap_or_else(|_| "7070".into());
        let mut scan = false;
        let mut allow_empty = false;
        let mut sources = Sources::default();
        let mut rules = PathBuf::from("podcasts.toml");
        let mut base_url = std::env::var("PODCAST_BASE_URL").ok();
        let mut engine = std::env::var_os("AUDIOCORE_WASM").map(PathBuf::from);
        let mut soundfonts = Vec::new();
        let file = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let mut milkdrop = file("MILKDROP_WASM");
        let mut favourites = file("FAVOURITES_JS");

        let mut it = args.into_iter();
        while let Some(arg) = it.next() {
            let mut value = || it.next().with_context(|| format!("{arg}: нужно значение"));
            if sources.option(&arg, &mut value)? {
                continue;
            }
            match arg.as_str() {
                "--build" => build = value()?.into(),
                "--gopher-host" => host = value()?,
                "--gopher-port" => port = value()?,
                "--scan" => scan = true,
                "--allow-empty" => allow_empty = true,
                "--rules" => rules = value()?.into(),
                "--base-url" => base_url = Some(value()?),
                "--engine" => engine = Some(value()?.into()),
                "--milkdrop" => milkdrop = Some(value()?.into()),
                "--favourites" => favourites = Some(value()?.into()),
                "--soundfont" => {
                    let v = value()?;
                    soundfonts.push(
                        Soundfont::parse(&v)
                            .with_context(|| format!("некорректный --soundfont: {v:?}"))?,
                    );
                }
                "-h" | "--help" => {
                    println!("{usage}");
                    return Ok(None);
                }
                other => {
                    if !extra(other, &mut value)? {
                        bail!("неизвестный параметр: {other}\n\n{usage}");
                    }
                }
            }
        }
        if soundfonts.is_empty()
            && let Ok(list) = std::env::var("SOUNDFONTS")
        {
            soundfonts = Soundfont::parse_list(&list)
                .map_err(|l| anyhow::anyhow!("некорректная строка в $SOUNDFONTS: {l:?}"))?;
        }
        // The host goes into every menu line: it must not break the line format.
        if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
            bail!("некорректный --gopher-host: {host:?}");
        }
        let port: u16 = port
            .parse()
            .ok()
            .filter(|&p| p > 0)
            .with_context(|| format!("некорректный --gopher-port: {port:?}"))?;
        let scan = if scan {
            let (media, modules, ay, libraries) = sources.open()?;
            let base_url = base_url.unwrap_or_else(|| {
                qlog::warn!("--base-url не задан, используется http://localhost:8080");
                "http://localhost:8080".to_owned()
            });
            Some(Options {
                media,
                modules: Some(modules),
                ay: Some(ay),
                libraries,
                out: build.clone(),
                rules,
                base_url: build::base_url(&base_url)?,
                sections: podscan::catalog::presets(),
                allow_empty,
                prints: false,
            })
        } else {
            None
        };
        Ok(Some(Self {
            build,
            server: Server { host, port },
            scan,
            engine,
            soundfonts,
            milkdrop,
            favourites,
            app: false,
        }))
    }
}

/// A built site, in memory.
pub struct Site {
    pub catalog: Catalog,
    /// What drew the pages: the site application draws its own (a search's) with it.
    pub renderer: html::Renderer,
    /// Gopher menus (and robots.txt, the open sections' playlists): path under `gopher/` →
    /// text.
    pub menus: Vec<(String, String)>,
    /// HTML pages: path under `www/` → text (also in `www`).
    pub pages: Vec<(String, String)>,
    /// Everything under `www/`: the pages (of every section, closed and hidden ones too),
    /// icons, fonts, the player's engine, robots.txt, with gzip copies.
    pub www: Vec<(String, Vec<u8>)>,
}

/// Builds the site: scans first with `--scan` (writing `catalog.json` and the playlists,
/// as podscan does), else reads the catalog of the last scan.
pub fn build(s: &Settings) -> Result<Site> {
    let catalog = match &s.scan {
        Some(o) => {
            let catalog = build::run(o)?;
            qlog::info!("Скан: {}", build::summary(&catalog));
            catalog
        }
        None => read_catalog(&s.build.join("catalog.json"))?,
    };
    render(catalog, s)
}

/// The site's data ready to serve: the page renderer (pages drawn when asked for), the
/// Gopher menus and the web's own files (icons, fonts, the player's engine, robots.txt,
/// with gzip copies), which other programs serve from the build folder.
pub struct Data {
    pub renderer: html::Renderer,
    pub menus: Vec<(String, String)>,
    pub files: Vec<(String, Vec<u8>)>,
}

/// The data of a catalog: menus, the renderer and the site's own files.
pub fn prepare(catalog: Catalog, s: &Settings) -> Result<Data> {
    let menus = gopher_files(&catalog, s)?;
    let engine = match &s.engine {
        Some(path) => {
            let mut e = Engine::new(fs::read(path).with_context(|| {
                format!("не удалось прочитать движок плеера {}", path.display())
            })?);
            e.soundfonts = s.soundfonts.clone();
            if let Some(path) = &s.milkdrop {
                e.add_milkdrop(fs::read(path).with_context(|| {
                    format!("не удалось прочитать движок MilkDrop {}", path.display())
                })?);
            }
            Some(e)
        }
        None => {
            if s.milkdrop.is_some() {
                qlog::warn!("MilkDrop без движка плеера (--engine) не подключается");
            }
            None
        }
    };
    let mut renderer = html::Renderer::new(catalog, &s.server, engine.as_ref())?;
    renderer.drawn_switcher(s.app);
    let mut www: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(path) = s.favourites.as_ref().filter(|_| s.app) {
        let js = fs::read(path).with_context(|| {
            format!(
                "не удалось прочитать скрипт «Избранного» {}",
                path.display()
            )
        })?;
        let name = crate::engine::content_name("player", "favourites", "js", &js);
        renderer.favourites(&format!("/{name}"))?;
        www.push((name, js));
    }
    www.extend(crate::icon::files()?);
    www.extend(crate::fonts::files());
    www.extend(crate::assets::files());
    www.extend(
        html::error_pages()?
            .into_iter()
            .map(|(p, t)| (p, t.into_bytes())),
    );
    if let Some(e) = engine {
        www.extend(e.files);
    }
    www.push((
        "robots.txt".to_owned(),
        crate::ROBOTS_TXT.as_bytes().to_vec(),
    ));
    if s.app {
        www.push((APP_MARK.to_owned(), Vec::new()));
    }
    Ok(Data {
        renderer,
        menus,
        // gzip copies next to the player's files: nginx sends them as they are (gzip_static)
        files: podscan::gz::with_copies(www),
    })
}

/// Menus, pages and the site's own files from a catalog: every page drawn.
pub fn render(catalog: Catalog, s: &Settings) -> Result<Site> {
    let data = prepare(catalog, s)?;
    let r = &data.renderer;
    let pages: Vec<(String, String)> = r
        .paths()
        .into_iter()
        .map(|p| {
            let page = r
                .render(&p)
                .with_context(|| format!("страница {p} не нарисовалась"))?;
            Ok((p, page))
        })
        .collect::<Result<_>>()?;
    // gzip copies next to the pages too
    let mut www = podscan::gz::with_copies(
        pages
            .iter()
            .map(|(p, t)| (p.clone(), t.clone().into_bytes()))
            .collect(),
    );
    www.extend(data.files);
    Ok(Site {
        catalog: data.renderer.catalog().clone(),
        renderer: data.renderer,
        menus: data.menus,
        pages,
        www,
    })
}

/// Writes the menus to `<build>/gopher` and the web files to `<build>/www`, each folder
/// swapped in whole; the private part of older builds goes.
pub fn write(s: &Settings, site: &Site) -> Result<()> {
    write_gopher(s, &site.menus)?;
    replace_dir(&s.build.join("www"), &site.www)?;
    let old = s.build.join("private");
    if old.exists() {
        fs::remove_dir_all(&old)
            .with_context(|| format!("не удалось удалить {}", old.display()))?;
    }
    Ok(())
}

/// Writes Gopher's tree alone (`<build>/gopher`, swapped in whole): what changes when a
/// section is opened, closed, hidden or shown — the web's files stay as they are.
pub fn write_gopher(s: &Settings, menus: &[(String, String)]) -> Result<()> {
    replace_dir(&s.build.join("gopher"), menus)
}

/// The list of the libraries' files Gopher may send, in its tree (gopherd's `LISTED`): a
/// path a line, as the catalog has them; no selector reaches it (a dot in front).
pub const GOPHER_FILES: &str = ".files";

/// Gopher's tree of a catalog: the menus, robots.txt, the open sections' playlists
/// (`.m3u`: the Spectrum's players know no other; in Gopher's own tree — the web's are
/// everyone's in one tree, checked per request by the site application) and the list of
/// the open sections' files ([`GOPHER_FILES`]: gopherd sends no other library's file —
/// a closed section's folder may be in the same library).
pub fn gopher_files(catalog: &Catalog, s: &Settings) -> Result<Vec<(String, String)>> {
    let mut menus = gopher::menus(catalog, &s.server)?;
    menus.push(("robots.txt".to_owned(), crate::ROBOTS_TXT.to_owned()));
    let mut files: Vec<&str> = Vec::new();
    for section in catalog.sections.iter().filter(|s| s.public()) {
        for (rel, text) in build::section_playlists(section) {
            menus.push((podscan::m3u::m3u_path(&rel), text));
        }
        files.extend(
            section
                .folders
                .iter()
                .flat_map(|f| &f.episodes)
                .map(|e| e.path.as_str()),
        );
    }
    files.sort_unstable();
    files.dedup();
    let mut list = String::with_capacity(files.iter().map(|f| f.len() + 1).sum());
    for f in files {
        list.push_str(f);
        list.push('\n');
    }
    menus.push((GOPHER_FILES.to_owned(), list));
    Ok(menus)
}

/// `catalog.json` of the last scan, in the format this build understands.
pub fn read_catalog(path: &Path) -> Result<Catalog> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("не удалось прочитать {}", path.display()))?;
    let catalog: Catalog =
        serde_json::from_str(&text).with_context(|| format!("ошибка в {}", path.display()))?;
    if catalog.format_version != FORMAT_VERSION {
        bail!(
            "{}: версия формата {}, ожидается {FORMAT_VERSION} — перезапустите podscan",
            path.display(),
            catalog.format_version
        );
    }
    Ok(catalog)
}

/// Writes `files` into a fresh directory next to `dir` and swaps it in, so a running
/// server sees either the old or the new set of files, not a half-written one.
pub fn replace_dir<T: AsRef<[u8]>>(dir: &Path, files: &[(String, T)]) -> Result<()> {
    let new = dir.with_extension("new");
    let old = dir.with_extension("old");
    for d in [&new, &old] {
        if d.exists() {
            fs::remove_dir_all(d).with_context(|| format!("не удалось удалить {}", d.display()))?;
        }
    }
    for (rel, text) in files {
        let path = new.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("не удалось создать {}", parent.display()))?;
        }
        fs::write(&path, text)
            .with_context(|| format!("не удалось записать {}", path.display()))?;
    }
    if dir.exists() {
        fs::rename(dir, &old)
            .with_context(|| format!("не удалось переименовать {}", dir.display()))?;
    }
    fs::rename(&new, dir).with_context(|| format!("не удалось переименовать {}", new.display()))?;
    if old.exists() {
        fs::remove_dir_all(&old)
            .with_context(|| format!("не удалось удалить {}", old.display()))?;
    }
    Ok(())
}
