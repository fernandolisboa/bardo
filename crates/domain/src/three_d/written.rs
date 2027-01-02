//! Written scenes (#736, docs/spec/3d-scenes.md § *Written scene*): a 3D
//! scene from a script a text model writes. What is kept of the writing is
//! what a custom scene keeps ([`CustomScene`]), its page being the script.
//! What is its own: an accepted script has no clip until the user has it
//! drawn, so the script before it stays until then, and one that came from
//! outside runs for the first time only when the user draws that scene.

use serde::{Deserialize, Serialize};

use super::{Make, PlateAsk, PlateOf, ThreeDScene, ThreeDState, ThreeDWants, millis};
use crate::composition::fingerprint_of;
use crate::{
    Attempt, ChangeNote, ChangeOf, CodeWriting, CustomScene, PageVersion, SceneCode, SceneKind,
    SceneSubject, SceneWords, WritingMade,
};

/// The version of the contract this Bardo has scripts written under.
pub const SCRIPT_CONTRACT: u32 = 1;
/// The most words of the narration a script waits for.
pub const MAX_CUES: usize = 8;

/// What a scene keeps as a written scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenScene {
    record: CustomScene,
    /// The script before the one in use, while that one has no clip: what
    /// *Go back* returns to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replaced: Option<Box<PageVersion>>,
}

impl WrittenScene {
    fn new(subject: &SceneSubject) -> Self {
        Self {
            record: CustomScene::new(subject, SceneKind::ThreeD),
            replaced: None,
        }
    }

    /// Its subject, its scripts and its writing.
    pub fn record(&self) -> &CustomScene {
        &self.record
    }

    /// The script *Go back* returns to.
    pub fn replaced(&self) -> Option<&PageVersion> {
        self.replaced.as_deref()
    }

    /// Starts a writing from the subject alone.
    pub fn write(&mut self) {
        self.record.write();
    }

    /// Starts a writing that changes `of` as `note` asks. `None` when there
    /// is no such script or it may not run yet.
    pub fn change(&mut self, of: ChangeOf, note: &ChangeNote) -> Option<()> {
        self.record.change_from(of, note, |script| SceneCode {
            text: script.page.clone(),
            beside: serde_json::to_string(&script.slots.numbers()).expect("numbers serialize"),
        })
    }

    pub fn writing_mut(&mut self) -> Option<&mut CodeWriting> {
        self.record.writing_mut()
    }

    pub fn set_writing(&mut self, writing: CodeWriting) {
        self.record.set_writing(writing);
    }

    /// *Discard the change*: whether there was a writing.
    pub fn drop_writing(&mut self) -> bool {
        self.record.drop_writing().is_some()
    }

    /// Takes in the script a writing made: the first is used at once, and
    /// another waits for review.
    pub fn came_right(&mut self, version: PageVersion) {
        self.record.came_right(version);
    }

    /// *Keep current*: whether one waited.
    pub fn keep_current(&mut self) -> bool {
        self.record.take_waiting().is_some()
    }

    /// *Discard*, an attempt: whether there was one.
    pub fn discard_attempt(&mut self) -> bool {
        self.record.take_attempt().is_some()
    }

    /// The user has the script in use drawn: from now on it may run.
    pub fn may_run(&mut self) {
        if let Some(script) = self.record.in_use_mut() {
            script.from_outside = false;
        }
    }

    /// When each word its script waits for is said, by the word's number in
    /// the script and in seconds, for a drawing asked as `ask`.
    pub fn cues(&self, ask: &PlateAsk) -> Vec<(u32, f64)> {
        let slots = self.record.in_use().into_iter();
        slots
            .flat_map(|script| script.slots.slots())
            .zip(&ask.times)
            .filter_map(|(slot, time)| Some((slot.slot, (*time)? as f64 / 1_000.0)))
            .collect()
    }

    /// What of it a writing left.
    pub fn made(&self) -> impl Iterator<Item = &WritingMade> {
        self.record.made()
    }

    /// Puts `script` in use. The one it replaces stays for *Go back*,
    /// unless the clip there is shows the one that stays already.
    fn put_in_use(&mut self, script: PageVersion, shown: Option<&str>) {
        let Some(old) = self.record.put_in_use(script) else {
            return;
        };
        let keeps = self
            .replaced
            .as_ref()
            .is_some_and(|kept| shown == Some(kept.page.as_str()));
        if !keeps {
            self.replaced = Some(Box::new(old));
        }
    }

    pub(super) fn use_words_now(&mut self, words: &SceneWords) {
        self.record.film_with_new_words(words);
    }

    pub(super) fn moved(self, from: usize, to: &SceneWords) -> Self {
        Self {
            record: self.record.moved(from, to),
            ..self
        }
    }

    /// What a version of the video takes with it: the subject and the
    /// script in use, with its frames. It shows no words of its own, so
    /// another language asks for nothing.
    pub(super) fn for_a_version(self) -> Self {
        let mut record = self
            .record
            .for_a_version(&std::collections::HashMap::new(), false);
        // Only a script whose first writing failed leaves one of these.
        record.take_attempt();
        Self {
            record,
            replaced: None,
        }
    }

    pub(super) fn files(&self) -> impl Iterator<Item = &str> {
        let replaced = self.replaced.iter().flat_map(|script| script.files());
        self.record.files().chain(replaced)
    }

    /// Whether this Bardo runs what it holds.
    pub(super) fn is_sound(&self) -> bool {
        let attempt = (self.record.attempt()).and_then(|attempt| attempt.page.as_deref());
        (self.record.in_use().into_iter())
            .chain(self.record.waiting())
            .chain(self.replaced())
            .chain(attempt)
            .all(|script| script.contract <= SCRIPT_CONTRACT)
    }
}

impl ThreeDScene {
    pub fn written(&self) -> Option<&WrittenScene> {
        self.written.as_ref()
    }

    pub fn written_mut(&mut self) -> Option<&mut WrittenScene> {
        self.written.as_mut()
    }

    /// Whether what it shows is its script's.
    pub fn is_written(&self) -> bool {
        self.make == Make::Written
    }

    /// The script in use.
    pub fn script(&self) -> Option<&PageVersion> {
        self.written.as_ref()?.record.in_use()
    }

    /// Takes what a written scene must show, and makes it the scene's make.
    pub fn set_written_subject(&mut self, subject: &SceneSubject) {
        match &mut self.written {
            Some(written) => written.record.set_subject(subject),
            None => self.written = Some(WrittenScene::new(subject)),
        }
        self.set_make(Make::Written);
    }

    /// Whether the script in use came from outside and has yet to run here:
    /// only the user's *Draw* on this scene runs it.
    pub fn waits_for_the_users_draw(&self) -> bool {
        self.make == Make::Written && self.script().is_some_and(|script| script.from_outside)
    }

    /// Where what waits on its written scene stands while it shows
    /// something else ([`CustomScene::aside`]).
    pub fn written_aside(&self) -> Option<ThreeDState> {
        let record = self.written.as_ref()?.record();
        if record.writing().is_some() {
            return Some(ThreeDState::Stopped {
                has_script: record.has_page(),
            });
        }
        record.waiting().map(|_| ThreeDState::Review)
    }

    /// Takes in what a writing that did not come out right left. With no
    /// script to stay with, the scene shows the make it showed before.
    /// `false` when there is none either: it goes back to its former kind.
    pub fn came_wrong(&mut self, attempt: Attempt) -> bool {
        let Some(written) = &mut self.written else {
            return true;
        };
        written.record.came_wrong(attempt);
        self.stays_or_goes_back()
    }

    /// *Discard the change*, of a writing that stopped: `None` with none.
    /// Otherwise as [`Self::came_wrong`].
    pub fn discard_writing(&mut self) -> Option<bool> {
        let dropped = self.written.as_mut()?.drop_writing();
        dropped.then(|| self.stays_or_goes_back())
    }

    fn stays_or_goes_back(&mut self) -> bool {
        if self.make != Make::Written || self.script().is_some() {
            return true;
        }
        match self.before_written {
            Some(make) => {
                self.make = make;
                true
            }
            None => false,
        }
    }

    /// *Use new*: the script that waited is in use, and the scene shows it.
    /// Whether one waited.
    pub fn use_new_script(&mut self) -> bool {
        let shown = self.shown_script();
        let Some(written) = &mut self.written else {
            return false;
        };
        let Some(script) = written.record.take_waiting() else {
            return false;
        };
        written.put_in_use(script, shown.as_deref());
        self.set_make(Make::Written);
        true
    }

    /// *Use it anyway*: the attempt's script, with its frames. `false` when
    /// it left none.
    pub fn use_attempt_script(&mut self) -> bool {
        let shown = self.shown_script();
        let Some(written) = &mut self.written else {
            return false;
        };
        if written.record.version(ChangeOf::Attempt).is_none() {
            return false;
        }
        let Some(attempt) = written.record.take_attempt() else {
            return false;
        };
        let Some(script) = attempt.page else {
            return false;
        };
        let script = PageVersion {
            frames: attempt.frames,
            ..*script
        };
        written.put_in_use(script, shown.as_deref());
        self.set_make(Make::Written);
        true
    }

    /// Whether *Go back* is offered: there is a script before, and none
    /// waits, whose place the one in use would take.
    pub fn goes_back(&self) -> bool {
        (self.written.as_ref())
            .is_some_and(|written| written.replaced.is_some() && written.record.waiting().is_none())
    }

    /// *Go back*: the script before is in use again, and the one that had
    /// no clip yet waits. `false` when it cannot ([`Self::goes_back`]).
    pub fn go_back(&mut self) -> bool {
        if !self.goes_back() {
            return false;
        }
        let Some(written) = &mut self.written else {
            return false;
        };
        let Some(former) = written.replaced.take() else {
            return false;
        };
        if let Some(newer) = written.record.put_in_use(*former) {
            written.record.wait_behind(newer);
        }
        self.not_drawn = None;
        true
    }

    /// As it comes out of a package or a backup: no script of it ran here.
    pub fn from_outside(mut self) -> Self {
        self.written = self.written.map(|written| WrittenScene {
            record: written.record.brought_from_outside(),
            replaced: written.replaced.map(|mut script| {
                script.from_outside = true;
                script
            }),
        });
        self
    }

    /// The script its clip was drawn from.
    fn shown_script(&self) -> Option<String> {
        match &self.plate.as_ref()?.of {
            PlateOf::Written { script } => Some(script.clone()),
            PlateOf::Map { .. } | PlateOf::Model { .. } => None,
        }
    }

    /// Whether its clip was drawn from another script than the one in use,
    /// whose frames then stand for it: that clip is the former version's.
    pub fn plays_another_script(&self) -> bool {
        let Some(used) = self.script().filter(|_| self.is_written()) else {
            return false;
        };
        self.plate.is_some() && self.shown_script().as_ref() != Some(&used.page)
    }

    /// Its make is about to be *Written scene*: what it shows now is where
    /// it goes back to, when there is something to go back to.
    pub(super) fn leaves_for_written(&mut self) {
        let has = match self.make {
            Make::Map => self.map.is_some(),
            Make::Model => self.model.is_some(),
            Make::Written => false,
        };
        self.before_written = has.then_some(self.make);
    }

    /// The clip of the script in use is drawn: the one before goes.
    pub(super) fn drew_the_script(&mut self) {
        let shown = self.shown_script();
        if let Some(written) = &mut self.written
            && (written.record.in_use()).is_some_and(|script| shown.as_ref() == Some(&script.page))
        {
            written.replaced = None;
        }
    }

    /// What Blender draws of a script: its text, the numbers of the words
    /// it waits for, the shape it was written for, never the video's present
    /// one, and the channel's colours when it reads them.
    pub(super) fn written_look(&self, wants: &ThreeDWants<'_>) -> Option<String> {
        let script = self.script()?;
        let colours = &wants.graphics.colours;
        let coloured = script.page.contains("COLOURS").then(|| {
            [
                &colours.ground,
                &colours.accent,
                &colours.muted,
                &colours.ink,
            ]
            .map(ToString::to_string)
            .join(",")
        });
        let numbers: Vec<String> = (script.slots.slots().iter())
            .map(|slot| slot.slot.to_string())
            .collect();
        Some(fingerprint_of(&[
            format!("{:?}", Make::Written),
            script.page.clone(),
            numbers.join(","),
            coloured.unwrap_or_default(),
            script.aspect().code().to_owned(),
        ]))
    }

    pub(super) fn script_holds(&self, words: &SceneWords) -> bool {
        self.script().is_none_or(|script| script.slots.holds(words))
    }

    pub(super) fn script_times(&self, words: &SceneWords) -> Vec<Option<u64>> {
        let times = self.script().and_then(|script| script.slots.times(words));
        times
            .into_iter()
            .flat_map(std::collections::BTreeMap::into_values)
            .map(|time| Some(millis(time)))
            .collect()
    }

    /// Where a written scene with no script stands: `None` for the other
    /// makes, and for one that says nothing yet.
    pub(super) fn without_a_script(&self) -> Option<ThreeDState> {
        let written = self.written.as_ref()?;
        (self.make == Make::Written).then(|| match written.record.writing() {
            Some(_) => ThreeDState::Stopped { has_script: false },
            None => ThreeDState::ToWrite,
        })
    }

    /// What waits beside a script whose clip is up to date.
    pub(super) fn beside_the_script(&self) -> Option<ThreeDState> {
        (self.make == Make::Written)
            .then(|| self.written_aside())
            .flatten()
    }
}
