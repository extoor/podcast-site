//! The lasting ids of the folders and files a scan found: the database's
//! (`Db::settle_catalog`), or, while it is away, those of the last catalog.

use crate::routes::App;
use podscan::catalog::{Catalog, Folder, library_of};
use std::collections::HashMap;
use std::time::Instant;

/// Gives the folders and files their ids. `false`: the database did not answer; what the last
/// catalog knew has its ids all the same, the rest is to be asked for again.
pub async fn settle(app: &App, folders: &mut [Folder]) -> bool {
    // without sign-in there is no database, and nothing to keep by an id
    let Some(auth) = &app.auth else {
        return true;
    };
    let started = Instant::now();
    match auth.db.settle_catalog(folders, crate::auth::now()).await {
        Ok(s) => {
            qlog::info!(
                "каталог в базе: файлов {}, новых {}, переехало {}, вернулось {}, пропало {} ({:.1} с)",
                s.files,
                s.new,
                s.moved,
                s.back,
                s.gone,
                started.elapsed().as_secs_f64()
            );
            true
        }
        Err(e) => {
            qlog::error!("каталог в базе не обновлён: {e:#}");
            let last = app.last.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, catalog)) = last.as_ref() {
                recall(catalog, folders);
            }
            false
        }
    }
}

/// The ids of `last` for what is as it was: the folder's place; the file's path and content.
fn recall(last: &Catalog, folders: &mut [Folder]) {
    let was = || last.sections.iter().flat_map(|s| &s.folders);
    let place = |f: &Folder| {
        let library = library_of(&f.episodes.first()?.path).to_owned();
        Some((library, f.dir.clone()))
    };
    let dirs: HashMap<_, _> = was()
        .filter_map(|f| Some((place(f)?, f.id.as_ref()?)))
        .collect();
    let files: HashMap<_, _> = was()
        .flat_map(|f| &f.episodes)
        .filter_map(|e| Some(((e.path.as_str(), e.print.as_deref()), e.id.as_ref()?)))
        .collect();
    for f in folders {
        f.id = place(f).and_then(|p| dirs.get(&p).map(|id| (*id).clone()));
        for e in &mut f.episodes {
            let id = files.get(&(e.path.as_str(), e.print.as_deref()));
            e.id = id.map(|id| (*id).clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(dir: &str, files: &[(&str, &str, Option<&str>)]) -> Folder {
        let e = |(path, print, id): &(&str, &str, Option<&str>)| {
            json!({"title": "t", "size": 1, "path": path, "url": "", "tagged": false,
                   "print": print, "id": id})
        };
        serde_json::from_value(json!({
            "slug": "s", "title": "T", "dir": dir, "playlist": "", "total_duration_secs": 0,
            "id": files.iter().any(|f| f.2.is_some()).then(|| format!("id-{dir}")),
            "episodes": files.iter().map(e).collect::<Vec<_>>(),
        }))
        .unwrap()
    }

    #[test]
    fn the_last_catalog_remembers() {
        let last: Catalog = serde_json::from_value(json!({
            "format_version": podscan::catalog::FORMAT_VERSION, "generated_at": 1, "base_url": "",
            "sections": [{
                "id": "mp3", "label": "", "banner": ["", ""], "path": "", "all_playlist": "",
                "podcasts": [],
                "folders": [folder("A", &[("media/A/1", "a", Some("one")), ("media/A/2", "b", Some("two"))])],
            }],
        }))
        .unwrap();
        let mut now = [
            // the second is other content: whose it is only the database can say
            folder(
                "A",
                &[
                    ("media/A/1", "a", None),
                    ("media/A/2", "c", None),
                    ("media/A/3", "a", None),
                ],
            ),
            folder("A", &[("ay/A/1", "a", None)]),
        ];
        recall(&last, &mut now);
        let ids = |f: &Folder| f.episodes.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&now[0]), [Some("one".to_owned()), None, None]);
        assert_eq!(now[0].id.as_deref(), Some("id-A"));
        assert_eq!(
            (now[1].id.clone(), ids(&now[1])),
            (None, vec![None]),
            "another library"
        );
    }
}
