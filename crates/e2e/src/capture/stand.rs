//! What answers a rehearsal in place of the network: each step's
//! cassettes, and for Bardo's own videos a writer that fills in the form
//! each request asks for.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context as _;
use bardo_replay::{Answer, Library, NoAnswer, Player, Request, Stand, pack};

use super::plan::Step;
use super::writer;

#[derive(Clone)]
pub struct Theatre {
    library: Arc<Library>,
    work: PathBuf,
    now: Arc<Mutex<Option<(Player, bool)>>>,
}

impl Theatre {
    pub fn new(library: Library, work: PathBuf) -> Self {
        Self {
            library: Arc::new(library),
            work,
            now: Arc::default(),
        }
    }

    /// Lays out the answers of `step`.
    pub fn set(&self, step: &Step) -> anyhow::Result<()> {
        let folder = self.work.join("stand").join(&step.id);
        if folder.exists() {
            std::fs::remove_dir_all(&folder)?;
        }
        let ids: Vec<String> = step
            .records
            .iter()
            .chain(&step.rehearse)
            .cloned()
            .collect();
        pack(&self.library, &ids, &folder).with_context(|| step.id.clone())?;
        // What no cassette is made from is written to the request.
        let writes = step.records.is_empty();
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Player::open(folder), writes));
        Ok(())
    }
}

impl Stand for Theatre {
    fn answer(&self, request: &Request<'_>) -> Result<Answer, NoAnswer> {
        let now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((player, writes)) = now.as_ref() else {
            return Err(NoAnswer::Unmatched("no step is at work".into()));
        };
        if *writes && let Some(answer) = writer::answer(request) {
            return Ok(answer);
        }
        player.answer(request)
    }
}
