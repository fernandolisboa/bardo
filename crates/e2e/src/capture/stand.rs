//! What answers a rehearsal in place of the network: each step's
//! cassettes, and for Bardo's own videos a writer that fills in the form
//! each request asks for.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context as _;
use base64::Engine as _;
use serde_json::Value;
use bardo_replay::{Answer, Library, NoAnswer, Player, Request, Stand, pack};

use super::plan::Step;
use super::writer;

#[derive(Clone)]
pub struct Theatre {
    library: Arc<Library>,
    work: PathBuf,
    drawn: Arc<AtomicU8>,
    now: Arc<Mutex<Option<(Player, bool)>>>,
}

impl Theatre {
    pub fn new(library: Library, work: PathBuf) -> Self {
        Self {
            library: Arc::new(library),
            work,
            drawn: Arc::default(),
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
        let mut answer = player.answer(request)?;
        if *writes && let Ok(mut body) = serde_json::from_slice::<Value>(&answer.body) {
            let drawn = self.drawn.fetch_add(1, Ordering::Relaxed);
            tint(&mut body, drawn);
            answer.body = body.to_string().into_bytes();
        }
        Ok(answer)
    }
}

/// Makes every picture of an answer its own: what is drawn from two copies
/// of one picture would be the same request twice.
fn tint(value: &mut Value, by: u8) {
    match value {
        Value::Object(fields) => fields.values_mut().for_each(|value| tint(value, by)),
        Value::Array(all) => all.iter_mut().for_each(|value| tint(value, by)),
        Value::String(text) if text.starts_with("iVBORw0KGgo") => {
            let engine = base64::engine::general_purpose::STANDARD;
            let Some(mut picture) = engine
                .decode(&*text)
                .ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|picture| picture.to_rgba8())
            else {
                return;
            };
            for pixel in picture.pixels_mut() {
                pixel.0[2] = pixel.0[2].wrapping_add(by.wrapping_mul(3));
            }
            // A product's picture must be a large one.
            let (wide, tall) = picture.dimensions();
            let picture = image::imageops::resize(
                &picture,
                wide * 2,
                tall * 2,
                image::imageops::FilterType::Nearest,
            );
            let mut out = std::io::Cursor::new(Vec::new());
            if picture.write_to(&mut out, image::ImageFormat::Png).is_ok() {
                *text = engine.encode(out.into_inner());
            }
        }
        _ => {}
    }
}
