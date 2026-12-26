//! What the user is told about a script before its narration is paid for
//! (#853): about how long it will run against what its video aims at, and
//! that no check read what it states. The narration, the scenes and their
//! pictures are all paid for on that length. Nothing here holds anything
//! back.

use std::time::Duration;

use bardo_domain::{
    GenerationPresets, LengthFit, Mark, Narration, NarrationModel, Persona, Provider,
    RepositoryError, Script, TargetRange, VideoProject, spoken_length,
};

use crate::scenes::clock;
use crate::{Bardo, Text};

/// What a script's length is worked out from, beside its text: held by a
/// screen that says it as the user types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptPace {
    /// What the video aims at.
    pub target: TargetRange,
    /// The narrator's speed, in percent, where the voice's model uses it.
    pub speed: u8,
}

/// About how long a script runs, against its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptLength {
    pub words: usize,
    /// As shown: rounded.
    pub runs: Duration,
    pub target: TargetRange,
    pub fit: LengthFit,
}

impl ScriptPace {
    /// How long `text` runs, read at this pace.
    pub fn of(&self, text: &str) -> ScriptLength {
        self.running(text, spoken_length(text, self.speed))
    }

    fn running(&self, text: &str, runs: Duration) -> ScriptLength {
        ScriptLength {
            words: text.split_whitespace().count(),
            runs: self.target.shown(runs),
            target: self.target,
            fit: self.target.fit(runs),
        }
    }
}

/// The speed `persona` reads at with an ElevenLabs voice on `model`. A
/// Google voice is asked for a pace in words, which says nothing of how
/// long it takes.
fn speed(persona: Option<&Persona>, model: NarrationModel) -> u8 {
    persona
        .filter(|persona| persona.details.voice().provider() == Provider::ElevenLabs)
        .map_or(GenerationPresets::default(), |persona| {
            model.heard(persona.details.presets())
        })
        .speed
}

impl Bardo {
    /// What the length of `project`'s script is worked out from.
    pub(crate) fn script_pace(
        &self,
        project: &VideoProject,
    ) -> Result<ScriptPace, RepositoryError> {
        Ok(ScriptPace {
            target: project.target_range(self.video_format(project)?),
            speed: speed(
                self.narrator(project)?.as_ref(),
                self.profile.narration_model,
            ),
        })
    }

    /// How long `project` runs as its script stands: as `narration` was
    /// recorded while it still reads the script, else as the script is
    /// likely to be read.
    pub(crate) fn length_ahead(
        &self,
        project: &VideoProject,
        script: &Script,
        narration: Option<&Narration>,
    ) -> Result<ScriptLength, RepositoryError> {
        let pace = self.script_pace(project)?;
        let text = script.text().as_str();
        Ok(match narration.filter(|made| !made.is_stale(script)) {
            Some(made) => pace.running(text, made.duration),
            None => pace.of(text),
        })
    }

    /// Whether nothing reads what `project`'s script states: it is no ad,
    /// whose claims are checked, and its dossier has no confirmed entry to
    /// check it against. A video that is all fiction states nothing.
    pub(crate) fn states_unread(&self, project: &VideoProject) -> Result<bool, RepositoryError> {
        if project.is_ad() || project.is_highlight() {
            return Ok(false);
        }
        Ok(match self.dossiers.dossier(project.id)? {
            None => true,
            Some(dossier) => {
                let marks = dossier.marks();
                dossier.confirmed() == 0 && (marks.uses(Mark::Fact) || marks.uses(Mark::Myth))
            }
        })
    }

    /// "48 words · about 0:20 · aims at 0:45 to 1:00".
    pub fn script_length_text(&self, length: &ScriptLength) -> String {
        self.text_with(
            Text::ScriptRuns,
            &[
                ("n", &length.words.to_string()),
                ("length", &clock(length.runs)),
                ("from", &clock(length.target.from)),
                ("to", &clock(length.target.to)),
            ],
        )
    }

    /// The warning of a script well outside its target; `None` for one
    /// that is not.
    pub fn script_length_warning(&self, length: &ScriptLength) -> Option<String> {
        let (text, by) = match length.fit {
            LengthFit::Near => return None,
            LengthFit::Short(by) => (Text::ScriptRunsShort, by),
            LengthFit::Long(by) => (Text::ScriptRunsLong, by),
        };
        Some(self.text_with(
            text,
            &[
                ("length", &clock(length.runs)),
                ("by", &clock(by)),
                ("from", &clock(length.target.from)),
                ("to", &clock(length.target.to)),
            ],
        ))
    }
}

#[cfg(test)]
mod tests;
