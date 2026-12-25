//! Excerpts for commentary or criticism (#479, docs/spec/dossier.md
//! *Excerpts for commentary*, ADR-0068): stretches of someone else's
//! footage that the narration comments on, put on the cut, described,
//! measured and written in a record.
//!
//! Bardo keeps what the user declares and shows what can be measured. It
//! proposes no excerpt, places none by itself, blocks nothing over one and
//! never says what a measure means.

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    CommentaryExcerpt, CommentaryExcerptId, ExcerptFootage, ExcerptLimit, ExcerptLimits,
    ExcerptMeasures, ExcerptWarning, KeptTie, MediaAsset, MediaAssetId, MediaRights, Narration,
    Placing, Purpose, PurposeKind, RepositoryError, SavedTimeline, ScenePlan, ShownClip,
    ShownExcerpts, ShownPercent, SourceRange, SpokenSentence, TiedSentence, Timeline, UserProfile,
    VideoProjectId, sentences, spoken_sentences,
};

use crate::editor::{Change, Editor, EditorError};
use crate::{AppError, Bardo, Text};

mod record;

pub(crate) use record::Record;
pub use record::{KeptRecord, RecordError};

/// The files of a video on the basis of commentary: they go on the cut in
/// excerpts only.
pub(crate) fn commentary_files(assets: &[MediaAsset], rights: &MediaRights) -> Vec<String> {
    assets
        .iter()
        .filter(|asset| {
            rights.declarations.iter().any(|declaration| {
                declaration.asset == asset.id && declaration.basis.is_commentary()
            })
        })
        .map(|asset| asset.file.clone())
        .collect()
}

/// The files of `assets` that `sounds` says have a sound.
pub(crate) fn sounding_files(
    assets: &[MediaAsset],
    sounds: &[(MediaAssetId, bool)],
) -> Vec<String> {
    (assets.iter())
        .filter(|asset| sounds.contains(&(asset.id, true)))
        .map(|asset| asset.file.clone())
        .collect()
}

/// The commentary files `shown` is of, as they are compared: a render that
/// kept others than its cut has now is out of date.
pub(crate) fn files_shown(shown: Option<&ShownExcerpts>) -> BTreeSet<String> {
    shown
        .into_iter()
        .flat_map(|shown| &shown.files)
        .map(|file| file.asset.to_string())
        .collect()
}

/// An excerpt a cut or a rendered file shows, as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptRow {
    pub id: CommentaryExcerptId,
    pub asset: MediaAssetId,
    /// The work it is of: as declared now, else as it read then.
    pub work: String,
    pub clips: Vec<ShownClip>,
    pub length: Duration,
    /// How much of its file is shown, by all the excerpts of it.
    pub file_share: ShownPercent,
    /// `None` for one removed since.
    pub purpose: Option<Purpose>,
    /// The sentences that comment on it.
    pub held: Vec<KeptTie>,
}

/// What Edit and the reviews show of the excerpts of a cut or of a rendered
/// file: the measures, each excerpt and the warnings, none of which blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptsNotice {
    pub shown: ShownExcerpts,
    pub measures: ExcerptMeasures,
    /// In the order they first show.
    pub rows: Vec<ExcerptRow>,
    pub warnings: Vec<ExcerptWarning>,
}

impl ExcerptsNotice {
    /// How many excerpts a review names.
    pub const REVIEWED: usize = 4;

    /// The warnings of excerpt `id`.
    pub fn warnings_of(&self, id: CommentaryExcerptId) -> impl Iterator<Item = &ExcerptWarning> {
        self.warnings
            .iter()
            .filter(move |warning| warning.excerpt() == Some(id))
    }

    /// The warnings of the whole video.
    pub fn of_the_video(&self) -> impl Iterator<Item = &ExcerptWarning> {
        self.warnings
            .iter()
            .filter(|warning| warning.excerpt().is_none())
    }

    /// Whether two files say the same of their excerpts: the narration a
    /// render kept says nothing on a screen.
    pub(crate) fn says_as(&self, other: &ExcerptsNotice) -> bool {
        self.measures == other.measures
            && self.rows == other.rows
            && self.warnings == other.warnings
    }

    pub fn row(&self, id: CommentaryExcerptId) -> Option<&ExcerptRow> {
        self.rows.iter().find(|row| row.id == id)
    }
}

/// The warnings of a review, one line each, with the excerpt a line is of
/// and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptReview {
    pub lines: Vec<(Option<(usize, CommentaryExcerptId)>, String)>,
    /// How many more excerpts have warnings, said.
    pub more: Option<String>,
}

/// How many other excerpts one that went on the cut covered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoveredExcerpts {
    /// Those the cut does not show any more.
    pub whole: usize,
    pub part: usize,
}

/// An excerpt that is not on the cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffExcerpt {
    pub excerpt: CommentaryExcerpt,
    pub work: String,
    /// The first of its sentences that the cut plays: where it goes back.
    /// Without one it stays off.
    pub back_at: Option<SpokenSentence>,
}

impl OffExcerpt {
    pub fn length(&self) -> Duration {
        self.excerpt
            .stretches
            .iter()
            .map(|stretch| stretch.end.saturating_sub(stretch.start))
            .sum()
    }
}

/// The excerpts of the video open in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorExcerpts {
    /// Those on the cut; `None` with none there.
    pub on_cut: Option<ExcerptsNotice>,
    /// Those that are not, the oldest first.
    pub off_cut: Vec<OffExcerpt>,
    /// Every excerpt of footage on this basis.
    pub all: Vec<CommentaryExcerpt>,
    /// What the cut speaks: the sentences a tie may name.
    pub sentences: Vec<SpokenSentence>,
    /// The footage on this basis, with its work.
    pub works: Vec<(MediaAssetId, String)>,
    /// Whether that footage has a sound, for the files looked at.
    pub sounds: Vec<(MediaAssetId, bool)>,
}

impl EditorExcerpts {
    /// What became of the excerpts there were `before` this, apart from
    /// `placed`, which went on the cut in between: how many are off it or
    /// show for less.
    pub fn covered_since(
        &self,
        before: &EditorExcerpts,
        placed: &[CommentaryExcerptId],
    ) -> CoveredExcerpts {
        let length = |excerpts: &EditorExcerpts, id| {
            let row = excerpts.on_cut.as_ref().and_then(|notice| notice.row(id));
            row.map(|row| row.length)
        };
        let mut covered = CoveredExcerpts::default();
        for row in before.on_cut.iter().flat_map(|notice| &notice.rows) {
            match length(self, row.id) {
                None => covered.whole += 1,
                Some(now) if now < row.length => covered.part += 1,
                Some(_) => {}
            }
        }
        // One put back may cover another put back before it.
        covered.whole += (placed.iter())
            .filter(|id| length(self, **id).is_none())
            .count();
        covered
    }

    pub fn get(&self, id: CommentaryExcerptId) -> Option<&CommentaryExcerpt> {
        self.all.iter().find(|excerpt| excerpt.id == id)
    }

    pub fn work(&self, asset: MediaAssetId) -> &str {
        self.works
            .iter()
            .find(|(of, _)| *of == asset)
            .map_or("", |(_, work)| work)
    }

    /// Whether `asset` has a sound; `None` until its file is looked at.
    pub fn has_sound(&self, asset: MediaAssetId) -> Option<bool> {
        (self.sounds.iter())
            .find(|(of, _)| *of == asset)
            .map(|(_, sound)| *sound)
    }

    /// Whether some of the footage is still to be looked at
    /// ([`Bardo::look_at_footage`]) to know if it has a sound.
    pub fn is_unheard_of(&self) -> bool {
        (self.works.iter()).any(|(asset, _)| self.has_sound(*asset).is_none())
    }

    /// Whether `asset` goes on the cut in excerpts only.
    pub fn takes(&self, asset: MediaAssetId) -> bool {
        self.works.iter().any(|(of, _)| *of == asset)
    }

    /// The sentences to tick for excerpt `id`, those heard over it and the
    /// ones right before and after it first, and how many those are.
    pub fn sentences_for(&self, id: CommentaryExcerptId) -> (Vec<&SpokenSentence>, usize) {
        let spans: Vec<(Duration, Duration)> = self
            .on_cut
            .as_ref()
            .and_then(|notice| notice.row(id))
            .into_iter()
            .flat_map(|row| &row.clips)
            .map(|clip| (clip.at, clip.end()))
            .collect();
        let mut by_time: Vec<&SpokenSentence> = self.sentences.iter().collect();
        by_time.sort_by_key(|sentence| (sentence.at, sentence.place));
        let mut near = BTreeSet::new();
        for (from, to) in spans {
            let before = by_time.iter().rposition(|sentence| sentence.until <= from);
            let after = by_time.iter().position(|sentence| sentence.at >= to);
            near.extend(before);
            near.extend(after);
            near.extend(
                by_time
                    .iter()
                    .enumerate()
                    .filter(|(_, sentence)| sentence.at < to && from < sentence.until)
                    .map(|(index, _)| index),
            );
        }
        let count = near.len();
        let (first, rest): (Vec<_>, Vec<_>) = by_time
            .into_iter()
            .enumerate()
            .partition(|(index, _)| near.contains(index));
        (
            first
                .into_iter()
                .chain(rest)
                .map(|(_, sentence)| sentence)
                .collect(),
            count,
        )
    }
}

/// What one stretch marked on the footage map would take, for the notes
/// shown while the user marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkedExcerpt {
    pub length: Duration,
    /// The stretch alone, of the file.
    pub share: ShownPercent,
    /// The limits it passes, in seconds and in percent.
    pub too_long: Option<u16>,
    pub too_much: Option<u16>,
}

/// The moment of the narration file that plays at `at` on the cut.
fn narration_moment(timeline: &Timeline, at: Duration) -> Option<Duration> {
    timeline
        .narration()
        .iter()
        .find(|item| item.at <= at && at < item.end())
        .map(|item| item.start + (at - item.at))
}

fn footage_of(excerpt: &CommentaryExcerpt, asset: &MediaAsset) -> ExcerptFootage {
    ExcerptFootage {
        id: excerpt.id,
        file: asset.file.clone(),
        length: asset.duration,
        stretches: excerpt.stretches.clone(),
        sound: excerpt.sound,
    }
}

/// Whether `saved` plays excerpt `id`, whatever its file's basis is now.
fn plays(saved: Option<&SavedTimeline>, id: CommentaryExcerptId) -> bool {
    saved.is_some_and(|saved| saved.video.iter().any(|item| item.excerpt == Some(id)))
}

/// The source's excerpts for a version of its video in another language:
/// each on the copy of its file (`copies`), with its ties on what their
/// sentences became (`adapted`, one for each of the narration's). A tie to
/// words the narration no longer has is left out: it has none to follow.
pub(crate) fn copied_excerpts(
    excerpts: &[CommentaryExcerpt],
    version: VideoProjectId,
    copies: &std::collections::HashMap<MediaAssetId, MediaAssetId>,
    narration: &Narration,
    adapted: &[String],
) -> Vec<CommentaryExcerpt> {
    let said: Vec<SpokenSentence> = sentences(narration)
        .into_iter()
        .enumerate()
        .map(|(place, sentence)| SpokenSentence {
            place,
            text: narration.text.as_str()[sentence.text].to_owned(),
            at: sentence.start,
            until: sentence.end,
        })
        .collect();
    excerpts
        .iter()
        .filter_map(|excerpt| {
            let ties = excerpt
                .ties
                .iter()
                .map(|tie| {
                    let followed = bardo_domain::held(tie, &said)
                        .and_then(|sentence| Some((sentence.place, adapted.get(sentence.place)?)));
                    match followed {
                        Some((place, text)) => TiedSentence {
                            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                            place,
                        },
                        // It stays lost, and says which sentence it was.
                        None => tie.clone(),
                    }
                })
                .collect();
            Some(excerpt.copied(version, *copies.get(&excerpt.asset)?, ties))
        })
        .collect()
}

impl Bardo {
    /// What the measures of excerpts are compared with (Settings ›
    /// Dossier).
    pub fn excerpt_limits(&self) -> ExcerptLimits {
        self.profile.excerpt_limits
    }

    /// Sets `limit` to the nearest value the form offers, or to no limit.
    pub fn set_excerpt_limit(
        &mut self,
        limit: ExcerptLimit,
        value: Option<i64>,
    ) -> Result<(), AppError> {
        let updated = UserProfile {
            excerpt_limits: self.profile.excerpt_limits.with(limit, value),
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// What is said of `shown`, a cut's excerpts or a rendered file's, with
    /// their purposes, sentences and works as they are now.
    pub(crate) fn excerpts_notice(
        &self,
        project: VideoProjectId,
        shown: &ShownExcerpts,
    ) -> Result<ExcerptsNotice, RepositoryError> {
        let excerpts = self.commentary_excerpts.commentary_excerpts(project)?;
        let rights = self.media_rights.media_rights(project)?;
        let narration = self
            .narrations
            .narration(project)?
            .map(|narration| narration.id);
        let readings = shown.readings(&excerpts, narration);
        let measures = shown.measures();
        let rows = readings
            .iter()
            .map(|reading| {
                let asset = reading.shown.asset;
                ExcerptRow {
                    id: reading.shown.id,
                    asset,
                    work: work_now(&rights, asset)
                        .or_else(|| shown.file(asset).map(|file| file.work.clone()))
                        .unwrap_or_default(),
                    clips: reading.shown.clips.clone(),
                    length: reading.shown.length(),
                    file_share: measures
                        .file(asset)
                        .map(|file| file.share)
                        .unwrap_or_default(),
                    purpose: reading.now.map(|excerpt| excerpt.purpose.clone()),
                    held: reading.held.clone(),
                }
            })
            .collect();
        Ok(ExcerptsNotice {
            warnings: shown.warnings(&readings, &self.profile.excerpt_limits),
            measures,
            rows,
            shown: shown.clone(),
        })
    }

    /// Whether each file on the basis of commentary has a sound, for those
    /// looked at.
    pub(crate) fn commentary_sounds(
        &self,
        assets: &[MediaAsset],
        rights: &MediaRights,
    ) -> Result<Vec<(MediaAssetId, bool)>, RepositoryError> {
        let files = commentary_files(assets, rights);
        let mut sounds = Vec::new();
        for asset in assets.iter().filter(|asset| files.contains(&asset.file)) {
            if let Some(file) = self.footage.footage_file(asset.id)? {
                sounds.push((asset.id, !file.silent));
            }
        }
        Ok(sounds)
    }

    /// The excerpts of `project` as the editor shows them; `None` while the
    /// video has no footage on this basis.
    pub(crate) fn editor_excerpts(
        &self,
        project: VideoProjectId,
        timeline: Option<&Timeline>,
        narration: Option<&Narration>,
        (assets, rights): (&[MediaAsset], &MediaRights),
        sounds: Vec<(MediaAssetId, bool)>,
    ) -> Result<Option<EditorExcerpts>, RepositoryError> {
        let files = commentary_files(assets, rights);
        if files.is_empty() {
            return Ok(None);
        }
        let works: Vec<(MediaAssetId, String)> = assets
            .iter()
            .filter(|asset| files.contains(&asset.file))
            .map(|asset| (asset.id, work_now(rights, asset.id).unwrap_or_default()))
            .collect();
        let mut all = self.commentary_excerpts.commentary_excerpts(project)?;
        all.retain(|excerpt| works.iter().any(|(asset, _)| *asset == excerpt.asset));
        let cut = timeline.zip(narration);
        let sentences = cut.map_or_else(Vec::new, |(timeline, narration)| {
            spoken_sentences(timeline, narration)
        });
        let on_cut = cut
            .and_then(|(timeline, narration)| {
                ShownExcerpts::of(timeline, narration, &all, assets, rights)
            })
            .map(|shown| self.excerpts_notice(project, &shown))
            .transpose()?;
        let off_cut = all
            .iter()
            .filter(|excerpt| {
                (on_cut.as_ref()).is_none_or(|notice| notice.row(excerpt.id).is_none())
            })
            .map(|excerpt| OffExcerpt {
                work: works
                    .iter()
                    .find(|(asset, _)| *asset == excerpt.asset)
                    .map(|(_, work)| work.clone())
                    .unwrap_or_default(),
                back_at: excerpt.ties_among(&sentences).0.into_iter().next(),
                excerpt: excerpt.clone(),
            })
            .collect();
        Ok(Some(EditorExcerpts {
            on_cut,
            off_cut,
            all,
            sentences,
            works,
            sounds,
        }))
    }

    /// Whether what `editor` shows was left behind by a file whose basis
    /// changed: its clips are read, and its history kept, by the basis.
    pub(crate) fn commentary_changed(&self, editor: &Editor) -> Result<bool, RepositoryError> {
        let Some(timeline) = &editor.view().timeline else {
            return Ok(false);
        };
        let project = editor.project();
        let files = commentary_files(
            &self.media_assets.media_assets(project)?,
            &self.media_rights.media_rights(project)?,
        );
        Ok(timeline.commentary() != files)
    }

    /// Whether every excerpt `timeline` names is still kept: an undo may
    /// bring back one that was removed since.
    pub(crate) fn keeps_excerpts_of(
        &self,
        project: VideoProjectId,
        timeline: &Timeline,
    ) -> Result<bool, RepositoryError> {
        let named: Vec<_> = (timeline.video().iter())
            .filter_map(|item| item.excerpt)
            .collect();
        if named.is_empty() {
            return Ok(true);
        }
        let kept = self.commentary_excerpts.commentary_excerpts(project)?;
        Ok(named
            .iter()
            .all(|id| kept.iter().any(|excerpt| excerpt.id == *id)))
    }

    /// Puts the stretch of footage `asset` picked on its map on the cut at
    /// the playhead, as an excerpt of its own with nothing said of it yet.
    /// `None` when the cut had changed under the editor, which starts over.
    pub fn place_excerpt(
        &self,
        editor: &mut Editor,
        asset: MediaAssetId,
        stretch: SourceRange,
        placing: Placing,
    ) -> Result<Option<CommentaryExcerptId>, EditorError> {
        let project = editor.project();
        if self.commentary_changed(editor)? {
            self.refresh_editor(editor)?;
        }
        let view = editor.view();
        let timeline = view.timeline.as_ref().ok_or(EditorError::NothingToCut)?;
        let asset = (view.media.iter())
            .map(|media| &media.asset)
            .find(|held| held.id == asset)
            .filter(|held| timeline.commentary().contains(&held.file))
            .ok_or(EditorError::Edit(bardo_domain::EditError::NoSuchItem))?;
        let excerpt =
            CommentaryExcerpt::picked(project, asset.id, stretch, placing, SystemTime::now());
        let ends: Vec<Duration> = self
            .narrations
            .narration(project)?
            .iter()
            .flat_map(sentences)
            .map(|sentence| sentence.end)
            .collect();
        let (at, _) = editor.snapped(editor.playhead(), Duration::ZERO);
        let (edit, placed) =
            timeline.place_excerpt(&footage_of(&excerpt, asset), placing, at, &ends)?;
        self.commentary_excerpts
            .save_commentary_excerpts(std::slice::from_ref(&excerpt))
            .map_err(EditorError::NotSaved)?;
        let made = self.change(editor, Change::Placed(edit, Some(placed)));
        let shown = (editor.view().timeline.as_ref())
            .is_some_and(|timeline| timeline.excerpts().contains(&excerpt.id));
        if !shown {
            // Nothing plays it, so nothing is to be kept of it.
            self.commentary_excerpts
                .remove_commentary_excerpt(excerpt.id)?;
        }
        made?;
        Ok(shown.then_some(excerpt.id))
    }

    /// Takes every clip of excerpt `id` off the cut, in one edit. It stays
    /// the video's, not on the cut.
    pub fn take_excerpt_off(
        &self,
        editor: &mut Editor,
        id: CommentaryExcerptId,
    ) -> Result<(), EditorError> {
        let plan: ScenePlan = self
            .scene_plans
            .scene_plan(editor.project())?
            .ok_or(EditorError::NothingToCut)?;
        let timeline = (editor.view().timeline.as_ref()).ok_or(EditorError::NothingToCut)?;
        let edit = timeline.take_off(id, &plan)?;
        self.change(editor, Change::Placed(edit, None))
    }

    /// Puts `ids` back on the cut in one edit, each where the first of its
    /// sentences starts, the way it was last placed. Gives those that stay
    /// off, the cut playing none of their sentences.
    pub fn put_excerpts_back(
        &self,
        editor: &mut Editor,
        ids: &[CommentaryExcerptId],
    ) -> Result<Vec<CommentaryExcerptId>, EditorError> {
        let view = editor.view();
        let timeline = view.timeline.as_ref().ok_or(EditorError::NothingToCut)?;
        let excerpts = view.excerpts.as_ref().ok_or(EditorError::NothingToCut)?;
        let mut going = Vec::new();
        let mut staying = Vec::new();
        for off in excerpts
            .off_cut
            .iter()
            .filter(|off| ids.contains(&off.excerpt.id))
        {
            let asset = (view.media.iter())
                .map(|media| &media.asset)
                .find(|asset| asset.id == off.excerpt.asset);
            let moment =
                (off.back_at.as_ref()).and_then(|sentence| narration_moment(timeline, sentence.at));
            match asset.zip(moment) {
                Some((asset, moment)) => {
                    going.push((footage_of(&off.excerpt, asset), off.excerpt.placing, moment));
                }
                None => staying.push(off.excerpt.id),
            }
        }
        if !going.is_empty() {
            let (edit, placed) = timeline.put_excerpts_back(&going)?;
            self.change(editor, Change::Placed(edit, Some(placed)))?;
        }
        Ok(staying)
    }

    /// Keeps what the user says of excerpt `id`: its purpose and the
    /// sentences that comment on it. Neither is part of the cut, so undo
    /// and the renders stay as they are.
    pub fn describe_excerpt(
        &self,
        editor: &mut Editor,
        id: CommentaryExcerptId,
        purpose: Purpose,
        ties: Vec<TiedSentence>,
    ) -> Result<(), EditorError> {
        let project = editor.project();
        let mut excerpt = self
            .commentary_excerpts
            .commentary_excerpts(project)?
            .into_iter()
            .find(|excerpt| excerpt.id == id)
            .ok_or(EditorError::ExcerptGone)?;
        if excerpt.purpose == purpose && excerpt.ties == ties {
            return Ok(());
        }
        excerpt.purpose = purpose;
        excerpt.ties = ties;
        self.commentary_excerpts
            .save_commentary_excerpts(&[excerpt])
            .map_err(EditorError::NotSaved)?;
        self.refresh_editor(editor)
    }

    /// Forgets excerpt `id`, which the cut must not play.
    pub fn remove_excerpt(
        &self,
        editor: &mut Editor,
        id: CommentaryExcerptId,
    ) -> Result<(), EditorError> {
        if plays(
            self.timelines.saved_timeline(editor.project())?.as_ref(),
            id,
        ) {
            return Err(EditorError::ExcerptOnCut);
        }
        self.commentary_excerpts
            .remove_commentary_excerpt(id)
            .map_err(EditorError::NotSaved)?;
        self.refresh_editor(editor)
    }

    /// What marking `stretch` of a file `length` long would take.
    pub fn marked_excerpt(&self, stretch: SourceRange, length: Duration) -> MarkedExcerpt {
        let marked = stretch.end.saturating_sub(stretch.start);
        let share = ShownPercent::of(marked, length);
        let limits = self.profile.excerpt_limits;
        MarkedExcerpt {
            length: marked,
            share,
            too_long: limits
                .get(ExcerptLimit::Length)
                .filter(|limit| bardo_domain::passes_length(marked, *limit)),
            too_much: limits
                .get(ExcerptLimit::Share)
                .filter(|limit| share.over(*limit)),
        }
    }
}

/// The work `asset` is declared to be of now; `None` on another basis.
fn work_now(rights: &MediaRights, asset: MediaAssetId) -> Option<String> {
    rights
        .declarations
        .iter()
        .find(|declaration| declaration.asset == asset)
        .filter(|declaration| declaration.basis.is_commentary())
        .map(|declaration| declaration.basis.detail().to_owned())
}

/// What the screens say of excerpts, in the interface language.
impl Bardo {
    /// A share as a percentage: whole, with a tenth under 1%.
    pub fn shown_percent(&self, share: ShownPercent) -> String {
        match share.whole() {
            Some(whole) => format!("{whole}%"),
            None => format!(
                "{}%",
                self.localized_decimal(&format!("{:.1}", share.value()))
            ),
        }
    }

    /// A length in whole seconds, as the limits are said: `24 s`, `1:04`
    /// from a minute on.
    pub fn excerpt_length(&self, length: Duration) -> String {
        let seconds = (length + Duration::from_millis(500)).as_secs();
        match seconds {
            0..60 => self.text_with(Text::SettingsPacingValue, &[("n", &seconds.to_string())]),
            _ => self.clock(seconds),
        }
    }

    /// A count with its noun in the interface language.
    fn counted(&self, n: usize, one: Text, many: Text) -> String {
        self.text_with(if n == 1 { one } else { many }, &[("n", &n.to_string())])
    }

    /// *Excerpts: 3, from 2 works · 24 s, 9% of the video · commentary
    /// 21%*.
    pub fn excerpts_line(&self, notice: &ExcerptsNotice) -> String {
        let measures = &notice.measures;
        self.text_with(
            Text::ExcerptsLine,
            &[
                ("n", &measures.count.to_string()),
                (
                    "works",
                    &self.counted(
                        measures.works,
                        Text::ExcerptsWorksOne,
                        Text::ExcerptsWorksMany,
                    ),
                ),
                ("time", &self.excerpt_length(measures.time)),
                ("share", &self.shown_percent(measures.share)),
                ("spoken", &self.excerpt_length(measures.commentary)),
                ("commentary", &self.shown_percent(measures.commentary_share)),
            ],
        )
    }

    /// How many warnings there are; `None` with none.
    pub fn excerpt_warnings_count(&self, notice: &ExcerptsNotice) -> Option<String> {
        let n = notice.warnings.len();
        (n > 0).then(|| self.counted(n, Text::ExcerptsWarningsOne, Text::ExcerptsWarningsMany))
    }

    /// A warning as one sentence. It says what is so, not what it means.
    pub fn excerpt_warning_text(&self, warning: &ExcerptWarning) -> String {
        match warning {
            ExcerptWarning::NoSentence(_) => self.text(Text::ExcerptNoSentence).into_owned(),
            ExcerptWarning::SentenceChanged { was, .. } => self.text_with(
                Text::ExcerptSentenceChanged,
                &[("words", &self.quoted(was))],
            ),
            ExcerptWarning::NoPurpose(_) => self.text(Text::ExcerptNoPurpose).into_owned(),
            ExcerptWarning::TooLong { limit, .. } => self.text_with(
                Text::ExcerptTooLong,
                &[(
                    "limit",
                    &self.excerpt_length(Duration::from_secs((*limit).into())),
                )],
            ),
            ExcerptWarning::ShareOver { limit, .. } => {
                self.text_with(Text::ExcerptShareOver, &[("limit", &format!("{limit}%"))])
            }
            ExcerptWarning::LowCommentary { percent, limit } => self.text_with(
                Text::ExcerptLowCommentary,
                &[
                    ("percent", &self.shown_percent(*percent)),
                    ("limit", &format!("{limit}%")),
                ],
            ),
        }
    }

    fn quoted(&self, texts: &[String]) -> String {
        texts
            .iter()
            .map(|text| self.text_with(Text::ExcerptQuoted, &[("words", text)]))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A purpose on one line: its kind, then the user's words; `None` when
    /// nothing is said.
    pub fn purpose_text(&self, purpose: &Purpose) -> Option<String> {
        let words = purpose.words();
        match purpose.kind {
            Some(PurposeKind::Another) | None => (!words.is_empty()).then(|| words.to_owned()),
            Some(kind) if words.is_empty() => {
                Some(self.text(Text::ExcerptPurposeName(kind)).into_owned())
            }
            Some(kind) => Some(self.text_with(
                Text::ExcerptPurposeWithWords,
                &[
                    ("kind", &self.text(Text::ExcerptPurposeName(kind))),
                    ("words", words),
                ],
            )),
        }
    }

    /// The warnings as a review lists them: those of the whole video, then
    /// one line for each excerpt that has any, as many as
    /// [`ExcerptsNotice::REVIEWED`], and how many more excerpts do.
    pub fn excerpt_review(&self, notice: &ExcerptsNotice) -> ExcerptReview {
        let said = |warnings: Vec<&ExcerptWarning>| {
            (warnings.into_iter())
                .map(|warning| self.excerpt_warning_text(warning))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let video: Vec<_> = notice.of_the_video().collect();
        let mut lines = Vec::new();
        if !video.is_empty() {
            lines.push((None, said(video)));
        }
        let warned: Vec<_> = (notice.rows.iter().enumerate())
            .map(|(index, row)| (index, row, notice.warnings_of(row.id).collect::<Vec<_>>()))
            .filter(|(_, _, warnings)| !warnings.is_empty())
            .collect();
        let more = warned.len().saturating_sub(ExcerptsNotice::REVIEWED);
        lines.extend((warned.into_iter().take(ExcerptsNotice::REVIEWED)).map(
            |(index, row, warnings)| {
                let says = self.text_with(
                    Text::ExcerptWarningOf,
                    &[("work", &row.work), ("warning", &said(warnings))],
                );
                (Some((index + 1, row.id)), says)
            },
        ));
        ExcerptReview {
            lines,
            more: (more > 0)
                .then(|| self.counted(more, Text::ExcerptsMoreOne, Text::ExcerptsMoreMany)),
        }
    }

    /// What an excerpt put on the cut covered of the others; `None` for
    /// nothing.
    pub fn covered_text(&self, covered: CoveredExcerpts) -> Option<String> {
        let whole = (covered.whole > 0).then(|| {
            self.counted(
                covered.whole,
                Text::ExcerptsCoveredOne,
                Text::ExcerptsCoveredMany,
            )
        });
        let part = (covered.part > 0).then(|| {
            self.counted(
                covered.part,
                Text::ExcerptsPartCoveredOne,
                Text::ExcerptsPartCoveredMany,
            )
        });
        let said: Vec<String> = whole.into_iter().chain(part).collect();
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// Where an excerpt plays on the video, one time for clips that play on
    /// from each other.
    pub fn excerpt_times(&self, clips: &[ShownClip]) -> String {
        ShownClip::joined(clips)
            .iter()
            .map(|clip| self.clock(clip.at.as_secs()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// What is marked on a map, as an excerpt: how much of the file it
    /// is. Its length is beside it already.
    pub fn marked_excerpt_text(&self, marked: &MarkedExcerpt) -> String {
        self.text_with(
            Text::ExcerptMarked,
            &[("share", &self.shown_percent(marked.share))],
        )
    }

    /// The limits it passes, one sentence each.
    pub fn marked_excerpt_notes(&self, marked: &MarkedExcerpt) -> Vec<String> {
        let long = marked.too_long.map(|limit| {
            self.text_with(
                Text::ExcerptTooLong,
                &[(
                    "limit",
                    &self.excerpt_length(Duration::from_secs(limit.into())),
                )],
            )
        });
        let much = marked.too_much.map(|limit| {
            self.text_with(Text::ExcerptMarkedMuch, &[("limit", &format!("{limit}%"))])
        });
        long.into_iter().chain(much).collect()
    }

    /// A limit as Settings says it, or that there is none.
    pub fn excerpt_limit_text(&self, limit: ExcerptLimit) -> String {
        match (self.excerpt_limits().get(limit), limit) {
            (None, _) => self.text(Text::SettingsExcerptsNoLimit).into_owned(),
            (Some(value), ExcerptLimit::Length) => {
                self.text_with(Text::SettingsPacingValue, &[("n", &value.to_string())])
            }
            (Some(value), _) => format!("{value}%"),
        }
    }
}

#[cfg(test)]
mod tests;
