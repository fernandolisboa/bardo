//! What a step works with: the keys, the files made so far, and which of
//! its requests make which recording.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context as _, anyhow, bail, ensure};
use bardo_domain::{ApiKey, Metered, Provider};
use bardo_replay::Capture;
use serde::Serialize;

use super::plan::Step;

/// A refusal of the domain or of an adapter, as an error that says which
/// one and nothing a provider wrote: a failure's detail may quote an
/// answer.
pub trait Why<T> {
    fn why(self) -> anyhow::Result<T>;
}

/// Whether nothing is real, so that an error may be told whole.
pub static REHEARSAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl<T, E: std::fmt::Debug + 'static> Why<T> for Result<T, E> {
    fn why(self) -> anyhow::Result<T> {
        self.map_err(|error| {
            let any: &dyn std::any::Any = &error;
            match any.downcast_ref::<bardo_domain::ProviderFailure>() {
                Some(failure) => Refused(failure.kind).into(),
                None => {
                    let text = format!("{error:?}");
                    if REHEARSAL.load(std::sync::atomic::Ordering::Relaxed) {
                        return anyhow!("{text}");
                    }
                    let name = text.split(['(', '{', ' ']).next().unwrap_or_default();
                    anyhow!("{name}")
                }
            }
        })
    }
}

/// A provider's refusal: its kind alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused(pub bardo_domain::ProviderFailureKind);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the provider refused: {:?}", self.0)
    }
}

impl std::error::Error for Refused {}

/// The exchanges `from..to` of a step are the recording of `cassette`.
#[derive(Debug, Clone)]
pub struct Take {
    pub cassette: String,
    pub from: usize,
    pub to: usize,
    /// Requests to this piece of a path are another recording's (none's
    /// when its name is empty).
    pub apart: Option<(String, String)>,
}

/// A line of *what each provider should have billed*.
#[derive(Debug, Clone, Serialize)]
pub struct Billed {
    pub step: String,
    pub provider: String,
    pub model: String,
    pub what: String,
    /// Each meter that moved.
    pub used: BTreeMap<String, u64>,
    /// From the rate table; none when the model has no rate.
    pub usd: Option<f64>,
}

/// How long one request to a provider may stay unfinished.
const PATIENCE: Duration = Duration::from_secs(45 * 60);

/// Whether a price the provider gave still fits the step's most.
fn fits(quoted: f64, spent: f64, most: f64) -> bool {
    spent + quoted <= most + 1e-6
}

/// What was started and is not back yet.
const IN_FLIGHT: &str = "in-flight.txt";

pub struct Run {
    pub root: PathBuf,
    pub out: PathBuf,
    /// For files nobody needs after the run: never uploaded.
    pub work: PathBuf,
    /// Files earlier runs made, by name, to go on from.
    pub earlier: Option<PathBuf>,
    pub capture: &'static Capture,
    /// Nothing is real: no wait, stand-in inputs.
    pub rehearsal: bool,
    pub ffmpeg: PathBuf,
    pub keys: BTreeMap<&'static str, ApiKey>,
    /// The interview, already held against its fingerprint.
    pub source: Option<PathBuf>,
    /// Tells this run's requests from an earlier one's.
    pub name: String,
    pub rates: super::money::Rates,
    pub step: RefCell<Option<Step>>,
    pub takes: RefCell<Vec<Take>>,
    pub billed: RefCell<Vec<Billed>>,
    pub notes: RefCell<Vec<String>>,
    pub deadline: RefCell<Option<Instant>>,
}

impl Run {
    pub fn key(&self, provider: Provider) -> anyhow::Result<&ApiKey> {
        self.keys
            .get(provider.code())
            .with_context(|| format!("no key for {provider:?}"))
    }

    pub fn step_id(&self) -> String {
        self.step
            .borrow()
            .as_ref()
            .map(|step| step.id.clone())
            .unwrap_or_default()
    }

    /// Makes `call`, whose requests are the recording `cassette`.
    pub fn take<T>(
        &self,
        cassette: &str,
        call: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        self.recorded(cassette, None, call)
    }

    /// The same, but the requests whose path has `piece` are the recording
    /// `other`.
    pub fn take_apart<T>(
        &self,
        cassette: &str,
        piece: &str,
        other: &str,
        call: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        self.recorded(cassette, Some((piece.into(), other.into())), call)
    }

    fn recorded<T>(
        &self,
        cassette: &str,
        apart: Option<(String, String)>,
        call: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let from = self.capture.so_far();
        let made = call().with_context(|| cassette.to_owned())?;
        // Only a call that went well is a recording.
        self.takes.borrow_mut().push(Take {
            cassette: cassette.to_owned(),
            from,
            to: self.capture.so_far(),
            apart,
        });
        Ok(made)
    }

    pub fn bill(&self, provider: Provider, model: &str, used: Metered, what: &str) {
        let usd = self.rates.price(provider, model, &used);
        self.bill_priced(provider, model, used, what, usd);
    }

    pub fn bill_priced(
        &self,
        provider: Provider,
        model: &str,
        used: Metered,
        what: &str,
        usd: Option<f64>,
    ) {
        self.billed.borrow_mut().push(Billed {
            step: self.step_id(),
            provider: provider.code().to_owned(),
            model: model.to_owned(),
            what: what.to_owned(),
            used: super::money::meters(&used),
            usd,
        });
    }

    pub fn note(&self, what: &str) {
        self.notes
            .borrow_mut()
            .push(format!("{}: {what}", self.step_id()));
    }

    /// Work a provider has started: enough to find it on its site if this
    /// run ends before it does. Written at once, and gone when it ends
    /// well ([`Run::landed`]).
    pub fn in_flight(&self, what: &str, handle: &str) -> anyhow::Result<()> {
        let mut open = std::fs::read(self.out.join(IN_FLIGHT)).unwrap_or_default();
        open.extend(format!("{}: {what}: {handle}\n", self.step_id()).bytes());
        self.keep_result(IN_FLIGHT, &open)
    }

    pub fn landed(&self, handle: &str) -> anyhow::Result<()> {
        let open = std::fs::read_to_string(self.out.join(IN_FLIGHT)).unwrap_or_default();
        let end = format!(": {handle}");
        let left: Vec<&str> = open.lines().filter(|line| !line.ends_with(&end)).collect();
        if left.is_empty() {
            let _ = std::fs::remove_file(self.out.join(IN_FLIGHT));
            return Ok(());
        }
        self.keep_result(IN_FLIGHT, format!("{}\n", left.join("\n")).as_bytes())
    }

    /// Asks after work that is paid for. A provider that cannot be reached
    /// for a moment does not lose it: these questions cost nothing.
    pub fn patiently<T>(
        &self,
        began: Instant,
        ask: impl Fn() -> Result<T, bardo_domain::ProviderFailure>,
    ) -> anyhow::Result<T> {
        use bardo_domain::ProviderFailureKind::{LimitReached, ProviderDown, Unreachable};
        loop {
            match ask() {
                Err(failure)
                    if !self.rehearsal
                        && [Unreachable, ProviderDown, LimitReached].contains(&failure.kind) =>
                {
                    self.wait(began, Duration::from_secs(20))?;
                }
                other => return other.why(),
            }
        }
    }

    /// Holds the provider's own price against what is left of the step's
    /// most, before anything is sent. A rehearsal's prices are another
    /// request's. A price costs nothing: it is asked for three times.
    pub fn affords(
        &self,
        what: &str,
        price: impl Fn() -> Option<f64>,
    ) -> anyhow::Result<Option<f64>> {
        let mut quoted = price();
        if self.rehearsal {
            return Ok(None);
        }
        for _ in 0..2 {
            if quoted.is_none() {
                std::thread::sleep(Duration::from_secs(15));
                quoted = price();
            }
        }
        let Some(quoted) = quoted else {
            bail!("{what}: the provider gave no price, so it was not asked for");
        };
        self.note(&format!(
            "{what}: priced by the provider at US$ {quoted:.3}"
        ));
        let step = self.step.borrow().clone().context("no step is at work")?;
        let spent: f64 = self
            .billed
            .borrow()
            .iter()
            .filter(|one| one.step == step.id)
            .filter_map(|one| one.usd)
            .sum();
        ensure!(
            fits(quoted, spent, step.most_usd),
            "{what}: the provider's price, US$ {quoted:.2}, does not fit the step's US$ {:.2}, so \
             it was not asked for",
            step.most_usd
        );
        Ok(Some(quoted))
    }

    fn write(&self, file: &Path, bytes: &[u8]) -> anyhow::Result<()> {
        let folder = file.parent().context("a folder")?;
        std::fs::create_dir_all(folder)?;
        std::fs::write(file, bytes).with_context(|| format!("writing {}", file.display()))
    }

    /// Where a step's evidence waits until it is cleaned: not uploaded.
    pub fn raw_evidence(&self, step: &str) -> PathBuf {
        self.work.join("evidence").join(step)
    }

    /// Evidence of the step at work.
    pub fn keep(&self, name: &str, bytes: &[u8]) -> anyhow::Result<()> {
        self.write(&self.raw_evidence(&self.step_id()).join(name), bytes)
    }

    pub fn keep_text(&self, name: &str, text: &str) -> anyhow::Result<()> {
        self.keep(name, text.as_bytes())
    }

    /// A file of the result, wherever in it.
    pub fn keep_result(&self, name: &str, bytes: &[u8]) -> anyhow::Result<()> {
        self.write(&self.out.join(name), bytes)
    }

    /// A folder of the result, copied as it is.
    pub fn keep_folder(&self, from: &Path, name: &str) -> anyhow::Result<()> {
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let inner = format!("{name}/{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                self.keep_folder(&entry.path(), &inner)?;
            } else {
                self.keep_result(&inner, &std::fs::read(entry.path())?)?;
            }
        }
        Ok(())
    }

    /// Something to be listened to by a person (M17).
    pub fn listen(&self, name: &str, bytes: &[u8]) -> anyhow::Result<()> {
        self.write(&self.out.join("listen").join(name), bytes)
    }

    /// A file later steps start from.
    pub fn keep_made(&self, name: &str, bytes: &[u8]) -> anyhow::Result<()> {
        self.write(&self.out.join("made").join(name), bytes)
    }

    pub fn made(&self, name: &str) -> anyhow::Result<Vec<u8>> {
        let here = self.out.join("made").join(name);
        let before = self.earlier.as_ref().map(|folder| folder.join(name));
        let file = [Some(here), before]
            .into_iter()
            .flatten()
            .find(|file| file.is_file())
            .with_context(|| format!("no step made {name}: nothing was asked with it"))?;
        Ok(std::fs::read(file)?)
    }

    pub fn repo_file(&self, name: &str) -> anyhow::Result<Vec<u8>> {
        std::fs::read(self.root.join(name)).with_context(|| name.to_owned())
    }

    /// Names a request to its provider so that it can be found again.
    pub fn tag(&self, what: &str) -> String {
        let plain: String = what
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        format!("{}-{}-{plain}", self.name, self.step_id())
    }

    /// Waits before asking again, and gives up on a request that is not
    /// done in time: what it cost is in the ledger either way.
    pub fn wait(&self, began: Instant, delay: Duration) -> anyhow::Result<()> {
        ensure!(
            began.elapsed() < PATIENCE,
            "it was not done in {} minutes",
            PATIENCE.as_secs() / 60
        );
        if let Some(deadline) = *self.deadline.borrow() {
            ensure!(Instant::now() < deadline, "the step's time is up");
        }
        // A stopped run still fetches what it has paid for: the step's own
        // time ends the wait.
        std::thread::sleep(if self.rehearsal {
            Duration::ZERO
        } else {
            delay
        });
        Ok(())
    }

    pub fn work(&self, name: &str) -> anyhow::Result<PathBuf> {
        std::fs::create_dir_all(&self.work)?;
        Ok(self.work.join(name))
    }

    pub fn ffmpeg(&self, args: &[&str]) -> anyhow::Result<()> {
        let done = Command::new(&self.ffmpeg)
            .args(["-v", "error", "-y", "-nostdin"])
            .args(args)
            .output()
            .context("starting ffmpeg")?;
        ensure!(
            done.status.success(),
            "ffmpeg: {}",
            String::from_utf8_lossy(&done.stderr)
        );
        Ok(())
    }

    /// `bytes` made into another file by ffmpeg.
    pub fn ffmpeg_bytes(
        &self,
        bytes: &[u8],
        from: &str,
        args: &[&str],
        to: &str,
    ) -> anyhow::Result<Vec<u8>> {
        let source = self.work(&format!("from.{from}"))?;
        let made = self.work(&format!("to.{to}"))?;
        std::fs::write(&source, bytes)?;
        let (source, made_text) = (text(&source)?, text(&made)?);
        let mut all = vec!["-i", source];
        all.extend(args);
        all.push(made_text);
        self.ffmpeg(&all)?;
        Ok(std::fs::read(&made)?)
    }

    /// A piece of the public-domain interview, as a file.
    pub fn interview_cut(&self, name: &str, at: u64, seconds: u64) -> anyhow::Result<PathBuf> {
        let made = self.work(name)?;
        self.ffmpeg(&[
            "-ss",
            &at.to_string(),
            "-t",
            &seconds.to_string(),
            "-i",
            text(&self.interview()?)?,
            "-vf",
            "scale=640:-2,fps=24",
            "-pix_fmt",
            "yuv420p",
            text(&made)?,
        ])?;
        Ok(made)
    }

    pub fn interview_sound(&self, name: &str, at: u64, seconds: u64) -> anyhow::Result<Vec<u8>> {
        let made = self.work(name)?;
        self.ffmpeg(&[
            "-ss",
            &at.to_string(),
            "-t",
            &seconds.to_string(),
            "-i",
            text(&self.interview()?)?,
            "-vn",
            "-ac",
            "1",
            "-b:a",
            "96k",
            text(&made)?,
        ])?;
        Ok(std::fs::read(&made)?)
    }

    /// `sound` over a still picture, as a file somebody recorded.
    pub fn talk(&self, sound: &[u8]) -> anyhow::Result<PathBuf> {
        let heard = self.work("talk.mp3")?;
        std::fs::write(&heard, sound)?;
        let made = self.work("talk.mp4")?;
        self.ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x46423c:s=640x360:r=24",
            "-i",
            text(&heard)?,
            // Bardo takes sources of a minute or more.
            "-af",
            "apad=whole_dur=90",
            "-pix_fmt",
            "yuv420p",
            "-shortest",
            text(&made)?,
        ])?;
        Ok(made)
    }

    /// The interview the golden highlights are cut from; a drawn stand-in
    /// of three minutes in a rehearsal.
    pub fn interview(&self) -> anyhow::Result<PathBuf> {
        let file = self.work("interview.mp4")?;
        if file.is_file() {
            return Ok(file);
        }
        if let Some(own) = &self.source {
            return Ok(own.clone());
        }
        ensure!(self.rehearsal, "the interview was not brought");
        {
            let part = self.work("interview.part.mp4")?;
            self.ffmpeg(&[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=640x360:r=24:d=180",
                "-f",
                "lavfi",
                "-i",
                "sine=f=220:d=180",
                "-pix_fmt",
                "yuv420p",
                "-shortest",
                text(&part)?,
            ])?;
            std::fs::rename(part, &file)?;
        }
        Ok(file)
    }

    /// The starter motion guide's first four seconds.
    pub fn motion_guide(&self) -> anyhow::Result<Vec<u8>> {
        use bardo_domain::{GuidePass, MotionGuide};
        const STARTER: &str = include_str!("../../../domain/src/motion_guide/scenes/starter.json");
        let guide = MotionGuide::parse(STARTER).map_err(|error| anyhow!("{error}"))?;
        let whole = self.work("guide.mp4")?;
        bardo_media::motion_guide::export_guide(
            &bardo_media::motion_guide::RustGuide::processor(),
            &bardo_media::BundledFfmpeg::new(),
            &guide,
            GuidePass::Guide,
            (1280, 720),
            &whole,
            &(),
        )
        .map_err(|error| anyhow!("{error}"))?;
        // Seedance takes no less than four seconds.
        self.ffmpeg_bytes(
            &std::fs::read(whole)?,
            "mp4",
            &[
                "-vf",
                "tpad=stop_mode=clone:stop_duration=4",
                "-t",
                "4.0",
                "-an",
            ],
            "mp4",
        )
    }
}

#[cfg(test)]
#[test]
fn a_price_over_the_step_s_most_does_not_fit() {
    assert!(fits(0.7, 0.0, 0.7));
    assert!(!fits(0.71, 0.0, 0.7));
    assert!(!fits(1.8, 1.9, 3.6));
}

pub fn text(path: &Path) -> anyhow::Result<&str> {
    path.to_str().context("a path that is text")
}
