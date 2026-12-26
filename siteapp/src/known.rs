//! What the database says that every page needs — the sections with who sees them, the
//! player's settings — kept in memory, so the site's open part works while the database is
//! away. The sections are kept in a file of the build folder too, for a start without it. Not
//! known at all: nothing is shown rather than a closed section taken for an open one.

use crate::player::Settings;
use anyhow::{Context, Result};
use podscan::catalog::SectionDef;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::watch;

pub type Sections = Arc<Vec<SectionDef>>;

pub struct Known {
    sections: watch::Sender<Option<Sections>>,
    player: RwLock<Arc<Settings>>,
    file: PathBuf,
    /// Held from asking the database till its answer is here: an older answer never comes
    /// after a newer one.
    pub turn: tokio::sync::Mutex<()>,
}

impl Known {
    /// Nothing known yet; `file`: where the sections are kept between the starts.
    pub fn new(file: PathBuf) -> Self {
        Self {
            sections: watch::Sender::new(None),
            player: RwLock::default(),
            file,
            turn: Default::default(),
        }
    }

    /// The sections, if they are known.
    pub fn sections(&self) -> Option<Sections> {
        self.sections.borrow().clone()
    }

    /// Waits till the sections are known.
    pub async fn wait(&self) {
        // the sender is this very value: it cannot be gone
        let _ = self.sections.subscribe().wait_for(Option::is_some).await;
    }

    pub fn player(&self) -> Arc<Settings> {
        self.player
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_player(&self, s: Settings) {
        *self.player.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(s);
    }

    /// The sections as the database has them now. A file that cannot be written goes: an
    /// old one would open what has been closed since.
    pub fn set_sections(&self, defs: Vec<SectionDef>) {
        if let Err(e) = self.write(&defs) {
            qlog::error!("разделы: {}: {e:#}", self.file.display());
            let _ = std::fs::remove_file(&self.file);
        }
        self.sections.send_replace(Some(Arc::new(defs)));
    }

    /// As before anything was read.
    #[cfg(test)]
    pub fn forget(&self) {
        self.sections.send_replace(None);
    }

    fn write(&self, defs: &[SectionDef]) -> Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.file.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(defs)?)?;
        Ok(std::fs::rename(&tmp, &self.file)?)
    }

    /// The sections of the last run, unless they are known already: for a start without the
    /// database.
    pub fn recall(&self) -> Result<()> {
        if self.sections().is_none() {
            let text = std::fs::read(&self.file)
                .with_context(|| format!("нет и {}", self.file.display()))?;
            let defs = serde_json::from_slice(&text).context("прошлые разделы не читаются")?;
            self.sections.send_replace(Some(Arc::new(defs)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podscan::catalog::{Access, presets};

    #[test]
    fn the_last_sections_are_recalled() {
        let dir = std::env::temp_dir().join(format!("siteapp-known-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("sections.json");
        let k = Known::new(file.clone());
        assert!(k.recall().is_err(), "never the presets instead");
        assert!(k.sections().is_none());
        let mut defs = presets();
        defs[1].access = Access::Users;
        k.set_sections(defs.clone());
        let next = Known::new(file.clone());
        next.recall().unwrap();
        assert_eq!(*next.sections().unwrap(), defs);
        // known from the database: the file says nothing more
        std::fs::write(&file, "[]").unwrap();
        k.recall().unwrap();
        assert_eq!(*k.sections().unwrap(), defs);
        // not written: not left there as it was
        std::fs::create_dir(file.with_extension("tmp")).unwrap();
        k.set_sections(defs);
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
