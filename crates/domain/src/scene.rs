//! Scenes (PRD stories 34-36, 42, 44): the narration split into scenes,
//! each with the image prompt that draws it and the image drawn. Claude
//! plans the scenes on sentence boundaries of the narration, so every scene
//! starts and ends where the word timings say; the user edits any prompt;
//! the image provider draws one image per scene. Regenerating one scene's
//! image leaves the others alone and keeps the current image until the user
//! accepts the new one.
//!
//! A plan is a storyboard (#258): it names the video's recurring people
//! (the cast, #246) and places once, each with one fixed description, and
//! every scene says who it shows and where it happens. A scene's image is
//! drawn with the cast's portraits and with earlier scenes of the video as
//! references, so the place, the light and the look hold from one scene to
//! the next.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::sentence_end::{ends_sentence, has_end_mark};
use crate::{
    AspectRatio, BackdropId, ClipModelRef, ComposedClip, ComposedShot, Composition,
    ContentLanguage, CustomScene, CustomState, DepthFit, DrawnReference, FoundShot, Generation,
    GenerationId, Graphics, JobFailureKind, KindChange, Make, MapCentre, MediaAssetId, Narration,
    NarrationId, PageWants, ProductImage, ProductImageId, ProductLayout, ProductPictures,
    ProfileId, ReferencePictureId, ReliefMap, RepositoryError, SceneKind, SceneKindError,
    SceneSubject, SceneWords, ShotBackdropDrawing, ShotLook, StoredComposition, StoredCustomScene,
    StoredThreeDScene, StretchLimit, StyleChoice, ThreeDScene, ThreeDState, ThreeDWants, VideoLook,
    VideoProjectId, VisualStyle, WorldItemId, spoken_words,
};

uuid_id!(
    /// Identifies one scene plan of a video project.
    ScenePlanId
);

/// The longest sentence a scene can start inside of, in words. A run-on
/// paragraph without punctuation is cut here, so a scene can still change
/// within it.
pub const MAX_SENTENCE_WORDS: usize = 40;

/// A sentence of the narration: where scenes may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    /// Indexes of its words in the narration's word timings.
    pub words: Range<usize>,
    /// Byte range in the narration's text.
    pub text: Range<usize>,
    /// When its first word starts and its last word ends.
    pub start: Duration,
    pub end: Duration,
}

/// The sentences of the narration, in order: a word ending with `.`, `!`,
/// `?` or `…` (closing quotes and brackets aside) or followed by a line
/// break ends one, and none runs longer than `MAX_SENTENCE_WORDS`. The full
/// stop of an abbreviation or an initial ends none (#1050).
pub fn sentences(narration: &Narration) -> Vec<Sentence> {
    timed_sentences(narration, sentence_spans)
}

/// The sentences a version of `narration`'s video is adapted by: those of
/// [`sentences`], unless two scenes of `plan` start inside one of them, as
/// in a plan made when every full stop ended a sentence. Then it is those,
/// so that each scene still has words of its own.
pub fn sentences_under(plan: &ScenePlan, narration: &Narration) -> Vec<Sentence> {
    let apart = |sentences: &[Sentence]| {
        let mut starts = crate::scene_sentences(plan, sentences);
        starts.dedup();
        starts.len()
    };
    let now = sentences(narration);
    let before = timed_sentences(narration, spans_at_every_stop);
    if apart(&before) > apart(&now) {
        before
    } else {
        now
    }
}

fn timed_sentences(
    narration: &Narration,
    spans: impl Fn(&str, &[Range<usize>]) -> Vec<Range<usize>>,
) -> Vec<Sentence> {
    let words = narration.words.as_slice();
    let ranges: Vec<Range<usize>> = words.iter().map(|word| word.text.clone()).collect();
    spans(narration.text.as_str(), &ranges)
        .into_iter()
        .map(|span| {
            let (opening, closing) = (&words[span.start], &words[span.end - 1]);
            Sentence {
                text: opening.text.start..closing.text.end,
                start: opening.start,
                end: closing.end.max(opening.start),
                words: span,
            }
        })
        .collect()
}

/// The sentences of `text` as runs of its `words` (their places in
/// `text`, in order), by the rules of [`sentences`]. They depend on the
/// text alone, not on when it is spoken.
pub(crate) fn sentence_spans(text: &str, words: &[Range<usize>]) -> Vec<Range<usize>> {
    spans_ending(text, words, |index| {
        let word = |index: usize| words.get(index).map(|word| &text[word.clone()]);
        let before = index.checked_sub(1).and_then(word);
        ends_sentence(before, &text[words[index].clone()], word(index + 1))
    })
}

/// The sentences as they were cut until #1050, when the full stop of `Dr.`
/// ended one: what was numbered and planned by then goes by these.
pub(crate) fn spans_at_every_stop(text: &str, words: &[Range<usize>]) -> Vec<Range<usize>> {
    spans_ending(text, words, |index| {
        has_end_mark(&text[words[index].clone()])
    })
}

/// Where each sentence of `text` as it was cut until #1050 is among its
/// sentences now.
pub fn moved_sentences(text: &str) -> Vec<usize> {
    let words = spoken_words(text);
    let now = sentence_spans(text, &words);
    spans_at_every_stop(text, &words)
        .iter()
        .map(|was| now.partition_point(|span| span.end <= was.start))
        .collect()
}

/// The sentences of `text` as they were cut until #1050.
pub fn sentences_at_every_stop(text: &str) -> Vec<&str> {
    let words = spoken_words(text);
    spans_at_every_stop(text, &words)
        .into_iter()
        .map(|span| &text[words[span.start].start..words[span.end - 1].end])
        .collect()
}

fn spans_ending(
    text: &str,
    words: &[Range<usize>],
    ends_at: impl Fn(usize) -> bool,
) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut first = 0;
    for (index, word) in words.iter().enumerate() {
        let next = words.get(index + 1);
        let ends = next.is_none_or(|next| {
            ends_at(index)
                || text[word.end..next.start].contains('\n')
                || index + 1 - first >= MAX_SENTENCE_WORDS
        });
        if ends {
            spans.push(first..index + 1);
            first = index + 1;
        }
    }
    spans
}

/// Why prompt text is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SceneFieldError {
    PromptRequired,
    PromptTooLong,
}

impl SceneFieldError {
    pub const ALL: [SceneFieldError; 2] = [
        SceneFieldError::PromptRequired,
        SceneFieldError::PromptTooLong,
    ];
}

/// A scene's image prompt. Always valid: present, ends trimmed, within
/// limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePrompt(String);

impl ScenePrompt {
    /// In characters. Image models read a paragraph; more is a mistake.
    pub const MAX_CHARS: usize = 4_000;

    pub fn new(text: &str) -> Result<Self, SceneFieldError> {
        let text = text.trim();
        if text.is_empty() {
            Err(SceneFieldError::PromptRequired)
        } else if text.chars().count() > Self::MAX_CHARS {
            Err(SceneFieldError::PromptTooLong)
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An image drawn for a scene: the file in the project folder and the
/// generation that drew it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneImage {
    /// The file's name in the project folder.
    pub file: String,
    pub generation: Generation,
}

/// A user action on a scene's image that does not apply right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no new image of this scene is waiting for review")]
pub struct NoPendingImage;

/// Who an image of a scene was drawn showing (#269): each cast member, by
/// their index in the plan's cast, with the generation of the portrait
/// sent for them, or `None` for one drawn from the description alone.
pub type PortraitsUsed = Vec<(usize, Option<GenerationId>)>;

/// The most recurring characters a plan keeps, and so the most reference
/// portraits sent with one scene's image.
pub const MAX_CAST: usize = 3;

/// The longest name of a cast member, in characters.
pub const MAX_CAST_NAME_CHARS: usize = 60;

/// The most recurring objects a plan keeps (#361): a cup, a lantern, a
/// notebook that comes back from scene to scene.
pub const MAX_PROPS: usize = 4;

/// The most recurring objects one scene is drawn with, each with its
/// reference picture.
pub const MAX_SCENE_PROPS: usize = 3;

/// What a recurring member of a plan is (#361): someone, drawn with a
/// reference portrait, or a thing, drawn with a reference picture of it
/// alone. Both keep one look from scene to scene the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum CastKind {
    #[default]
    Person,
    Object,
}

impl CastKind {
    pub const ALL: [CastKind; 2] = [CastKind::Person, CastKind::Object];

    pub fn code(self) -> &'static str {
        match self {
            CastKind::Person => "person",
            CastKind::Object => "object",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// How many of this kind a plan keeps.
    pub fn max_planned(self) -> usize {
        match self {
            CastKind::Person => MAX_CAST,
            CastKind::Object => MAX_PROPS,
        }
    }

    /// How many of this kind one scene is drawn with.
    pub fn max_in_scene(self) -> usize {
        match self {
            CastKind::Person => MAX_CAST,
            CastKind::Object => MAX_SCENE_PROPS,
        }
    }
}

/// One of the video's recurring characters (#246) or objects (#361) as the
/// planner proposed them: what the scene prompts call them and their fixed
/// appearance.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CastDraft {
    pub name: String,
    pub description: String,
    /// The world's character this member is (#337): one the video picked,
    /// with its fixed appearance as the description. `None` for an extra
    /// the planner made up.
    pub character: Option<WorldItemId>,
    /// A person or a recurring object.
    pub kind: CastKind,
}

/// A recurring character of the video: the planner names them once with a
/// fixed appearance, the image provider draws their reference portrait,
/// and every scene that shows them is drawn with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMember {
    /// What the scene prompts call them, e.g. "the chef".
    pub name: String,
    /// The appearance as planned. The user's edits change `description`.
    generated_description: ScenePrompt,
    description: ScenePrompt,
    /// The reference portrait, once drawn.
    portrait: Option<SceneImage>,
    /// Why the last attempt to draw the portrait failed, until one
    /// succeeds.
    failure: Option<JobFailureKind>,
    /// The user chose to draw this person from the description alone
    /// (#269): no portrait is drawn or sent for them, and their face may
    /// change from scene to scene.
    described_only: bool,
    /// The world's character this member is (#337), whose reference
    /// picture for the video's look is their portrait. `None` for an extra
    /// of this video only.
    character: Option<WorldItemId>,
    /// A person, or a recurring object whose "portrait" is a picture of it
    /// alone (#361).
    kind: CastKind,
    /// The three-view sheet drawn from a portrait (#680), kept with the
    /// portrait it was drawn from: it counts only while that is still the
    /// member's portrait.
    sheet: Option<CastSheet>,
}

/// A person's three-view sheet (#680): the front, the back and a close
/// view of the face in one picture, drawn from their portrait when the
/// user asks, and sent with a scene's clip in the portrait's place to the
/// video models that document reference pictures. The scene pictures keep
/// being drawn from the portrait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastSheet {
    pub image: SceneImage,
    /// The portrait it was drawn from, by its generation.
    pub of: GenerationId,
}

/// Every stored field of a cast member, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastRecord {
    pub name: String,
    pub generated_description: ScenePrompt,
    pub description: ScenePrompt,
    pub portrait: Option<SceneImage>,
    pub failure: Option<JobFailureKind>,
}

impl CastMember {
    pub fn restore(record: CastRecord) -> Self {
        Self {
            name: record.name,
            generated_description: record.generated_description,
            description: record.description,
            portrait: record.portrait,
            failure: record.failure,
            described_only: false,
            character: None,
            kind: CastKind::Person,
            sheet: None,
        }
    }

    /// The member as a person or an object, as an adapter rebuilds it.
    pub fn with_kind(mut self, kind: CastKind) -> Self {
        self.kind = kind;
        self
    }

    /// Whether this is a person or a recurring object.
    pub fn kind(&self) -> CastKind {
        self.kind
    }

    /// The member drawn from the description alone or not, as an adapter
    /// rebuilds it.
    pub fn with_described_only(mut self, described_only: bool) -> Self {
        self.described_only = described_only;
        self
    }

    /// The member as the world's `character`, as an adapter rebuilds it.
    pub fn with_character(mut self, character: Option<WorldItemId>) -> Self {
        self.character = character;
        self
    }

    /// The member with the three-view sheet it holds, as an adapter
    /// rebuilds it.
    pub fn with_sheet(mut self, sheet: Option<CastSheet>) -> Self {
        self.sheet = sheet;
        self
    }

    /// The world's character this member is, if any.
    pub fn character(&self) -> Option<WorldItemId> {
        self.character
    }

    /// Makes the member this video's own: it no longer follows a world
    /// character. Returns whether it did.
    pub fn unlink(&mut self) -> bool {
        self.character.take().is_some()
    }

    /// A planned member, or `None` when the name or the description is not
    /// usable.
    fn planned(draft: &CastDraft) -> Option<Self> {
        let name: String = draft
            .name
            .trim()
            .chars()
            .take(MAX_CAST_NAME_CHARS)
            .collect();
        let description = ScenePrompt::new(&draft.description).ok()?;
        (!name.trim().is_empty()).then(|| Self {
            name: name.trim().to_owned(),
            generated_description: description.clone(),
            description,
            portrait: None,
            failure: None,
            described_only: false,
            character: draft.character,
            kind: draft.kind,
            sheet: None,
        })
    }

    pub fn description(&self) -> &ScenePrompt {
        &self.description
    }

    /// The name without a leading article ("the chef" is "chef"), as an
    /// edited prompt may still call them.
    fn called(&self) -> &str {
        without_article(&self.name)
    }

    pub fn generated_description(&self) -> &ScenePrompt {
        &self.generated_description
    }

    /// Whether the user changed the description since it was planned.
    pub fn is_edited(&self) -> bool {
        self.description != self.generated_description
    }

    pub fn portrait(&self) -> Option<&SceneImage> {
        self.portrait.as_ref()
    }

    pub fn failure(&self) -> Option<JobFailureKind> {
        self.failure
    }

    /// The three-view sheet of the portrait the member has now (#680).
    /// `None` without one, and for a sheet of a portrait that was drawn
    /// again or let go since, and for a person the user draws from the
    /// description alone: that sheet shows who they no longer are.
    pub fn sheet(&self) -> Option<&SceneImage> {
        let portrait = self.portrait.as_ref().filter(|_| !self.described_only)?;
        self.sheet
            .as_ref()
            .filter(|sheet| sheet.of == portrait.generation.id)
            .map(|sheet| &sheet.image)
    }

    /// The sheet as stored, whether or not it is still the portrait's.
    pub fn stored_sheet(&self) -> Option<&CastSheet> {
        self.sheet.as_ref()
    }

    /// Whether a three-view sheet can be drawn of this member (#680): a
    /// person with a portrait to draw it from. An object's picture is
    /// already the object alone, and a person drawn from the description
    /// alone has no fixed look to hold.
    pub fn takes_sheet(&self) -> bool {
        self.kind == CastKind::Person && !self.described_only && self.portrait.is_some()
    }

    /// Takes a newly drawn sheet of `portrait` (its generation) in place
    /// of the one held. Returns the replaced one, whose file can go.
    pub fn set_sheet(&mut self, image: SceneImage, portrait: GenerationId) -> Option<SceneImage> {
        self.sheet
            .replace(CastSheet {
                image,
                of: portrait,
            })
            .map(|sheet| sheet.image)
    }

    /// Lets go of the sheet. Returns it, whose file can go.
    pub fn remove_sheet(&mut self) -> Option<SceneImage> {
        self.sheet.take().map(|sheet| sheet.image)
    }

    /// Lets go of a sheet that is no longer the portrait's (the portrait
    /// was drawn again, or went). Returns it, whose file can go.
    pub fn shed_sheet(&mut self) -> Option<SceneImage> {
        let current = self
            .portrait
            .as_ref()
            .map(|portrait| portrait.generation.id);
        match &self.sheet {
            Some(sheet) if Some(sheet.of) != current => self.remove_sheet(),
            _ => None,
        }
    }

    /// What the image model draws the three-view sheet from, with the
    /// portrait as its one reference image (#680). The portrait already
    /// holds the video's look, so the sheet takes the look from it.
    pub fn sheet_prompt(&self) -> String {
        format!(
            "A three-view reference sheet of one character of a video, {name}: {description}\n\n\
             The reference image is this person's portrait. Draw the same person three times, \
             side by side on one plain, evenly lit background, never overlapping: on the left \
             the whole body seen from the front, standing straight with the arms at the sides; \
             in the middle the whole body seen from the back; on the right a close view of the \
             face and shoulders, facing the camera with a neutral expression. In all three \
             views the same face, skin tone, age, hair, build and clothes as in the reference, \
             in the reference's medium, line, texture and palette. {SHEET_RULE}",
            name = self.name,
            description = self.description.as_str(),
        )
    }

    /// Replaces the description with the user's. The portrait no longer
    /// shows it, so it goes: the next image drawn with this member draws
    /// a new one first. Returns whether the description changed and the
    /// portrait it dropped, whose file can go.
    pub fn edit_description(&mut self, description: ScenePrompt) -> (bool, Option<SceneImage>) {
        if description == self.description {
            return (false, None);
        }
        self.description = description;
        // A failure was about the old description.
        self.failure = None;
        (true, self.portrait.take())
    }

    /// Takes a newly drawn portrait in place of the current one. Returns
    /// the replaced one, whose file can go.
    pub fn set_portrait(&mut self, portrait: SceneImage) -> Option<SceneImage> {
        self.failure = None;
        self.portrait.replace(portrait)
    }

    /// Records that drawing the portrait failed. The portrait it has stays.
    pub fn fail(&mut self, kind: JobFailureKind) {
        self.failure = Some(kind);
    }

    /// Whether the user chose to draw this person from the description
    /// alone, without a portrait.
    pub fn is_described_only(&self) -> bool {
        self.described_only
    }

    /// Chooses to draw this person from the description alone, or with a
    /// portrait again. Returns whether the choice changed.
    pub fn set_described_only(&mut self, described_only: bool) -> bool {
        let changed = self.described_only != described_only;
        self.described_only = described_only;
        if described_only {
            // A portrait that failed is no longer asked for.
            self.failure = None;
        }
        changed
    }

    /// Lets go of a portrait whose file is gone or will not read, noting
    /// why: the person has none again, so the next image drawn with them
    /// draws one first. Returns the portrait, whose file can go.
    pub fn drop_portrait(&mut self, kind: JobFailureKind) -> Option<SceneImage> {
        self.failure = Some(kind);
        self.portrait.take()
    }

    /// The portrait, when it was drawn in `style`: a portrait in another
    /// look would pull the scenes drawn with it back to that look.
    pub fn portrait_in(&self, style: &VideoLook) -> Option<&SceneImage> {
        self.portrait
            .as_ref()
            .filter(|portrait| style.drew(&portrait.generation.prompt))
    }

    /// What the image model draws the reference portrait from, in the
    /// video's `style`. A style may ask for hard shadows, haze, a set or an
    /// angle, and the portrait is what every scene with the person is
    /// drawn from, so after the style it says again what a portrait keeps.
    pub fn portrait_prompt(&self, style: &VideoLook) -> String {
        if self.kind == CastKind::Object {
            // The same words as a world object's picture, so one saved to
            // the world is the picture it would have drawn (#361).
            return style.applied(&format!(
                "A reference picture of one object of a video, {name}: {description}\n\n\
                 The object alone and whole, centered, against a plain, evenly lit background. \
                 No people, no text, logos or watermarks.",
                name = self.name,
                description = self.description.as_str(),
            ));
        }
        let portrait = style.applied(&format!(
            "A reference portrait of one character of a video, {name}: {description}\n\n\
             Exactly one person, from the waist up, the whole head in frame, facing the \
             camera with a neutral expression, against a plain, evenly lit background. \
             Nothing covers the face. No other people, no text, logos or watermarks.",
            name = self.name,
            description = self.description.as_str(),
        ));
        if style.is_styled() {
            format!("{portrait} {PORTRAIT_IN_A_STYLE}")
        } else {
            portrait
        }
    }
}

/// What a three-view sheet's prompt ends with, and what tells a sheet's
/// prompt from any other.
const SHEET_RULE: &str = "One person shown three times, never three different people. No other \
    people, no text, labels, arrows, logos or watermarks.";

/// What a portrait drawn in a catalog style or a learned look ends with.
const PORTRAIT_IN_A_STYLE: &str = "In this portrait the style decides only the medium, the line, \
    the texture and the palette: keep the framing, the neutral expression and the plain, evenly \
    lit background asked for above, with the whole face clearly lit.";

/// What an image request says of an object's reference picture, after
/// its name and description: a world object's (#338) or a recurring
/// object's of the plan (#361).
const OBJECT_REFERENCE_RULE: &str = "It must look exactly as in this reference: its shape, \
colors, materials and markings. Do not copy the reference's framing or background.";

/// The prompt an image of a scene is drawn from: the scene's prompt, who
/// each cast member it shows is, where it happens, and what each other
/// scene sent with it is for. `referenced` are the members whose portrait
/// goes with the request, in that order; the others are only described.
/// The other scenes' images follow the portraits, in `setting.shots`
/// order.
pub fn scene_image_prompt(
    prompt: &str,
    shown: &[&CastMember],
    referenced: &[bool],
    setting: SceneSetting<'_>,
) -> String {
    let mut text = prompt.to_owned();
    // The people first, then the recurring objects (#361): their pictures
    // go with the request in that order.
    let mut members: Vec<(&CastMember, bool)> = shown
        .iter()
        .copied()
        .zip(referenced.iter().copied().chain(std::iter::repeat(false)))
        .collect();
    members.sort_by_key(|(member, _)| member.kind);
    let with: Vec<&CastMember> = members
        .iter()
        .filter(|(_, referenced)| *referenced)
        .map(|(member, _)| *member)
        .collect();
    let people: Vec<&CastMember> = with
        .iter()
        .copied()
        .filter(|member| member.kind == CastKind::Person)
        .collect();
    if !people.is_empty() {
        text.push_str(
            "\n\nThe reference images show the people in this scene, in this order. Each \
             person must look exactly as in their reference: the same face, skin tone, age, \
             hair, build and clothes. Do not copy the reference's pose, framing or \
             background.",
        );
        for (number, member) in people.iter().enumerate() {
            text.push_str(&format!(
                "\nReference {}: {}, {}",
                number + 1,
                member.name,
                member.description.as_str()
            ));
        }
    }
    let described = |kind: CastKind| -> Vec<&CastMember> {
        members
            .iter()
            .filter(|(member, referenced)| !*referenced && member.kind == kind)
            .map(|(member, _)| *member)
            .collect()
    };
    let described_people = described(CastKind::Person);
    if !described_people.is_empty() {
        text.push_str("\n\nThe people in this scene look like this:");
        for member in described_people {
            text.push_str(&format!(
                "\n{}: {}",
                member.name,
                member.description.as_str()
            ));
        }
    }
    for (offset, member) in with
        .iter()
        .filter(|member| member.kind == CastKind::Object)
        .enumerate()
    {
        text.push_str(&format!(
            "\n\nReference {}: {}, {}. {OBJECT_REFERENCE_RULE}",
            people.len() + offset + 1,
            member.name,
            member.description.as_str()
        ));
    }
    let described_props = described(CastKind::Object);
    if !described_props.is_empty() {
        text.push_str("\n\nThe recurring objects in this scene look like this:");
        for member in described_props {
            text.push_str(&format!(
                "\n{}: {}",
                member.name,
                member.description.as_str()
            ));
        }
    }
    if let Some(looks) = setting.product {
        text.push_str(&format!(
            "\n\nReference {}: {PRODUCT_REFERENCE_RULE}",
            with.len() + 1
        ));
        if !looks.trim().is_empty() {
            text.push_str("\nHow the product looks: ");
            text.push_str(looks.trim());
        }
    }
    let product_refs = usize::from(setting.product.is_some());
    if let Some(place) = setting.place {
        text.push_str("\n\n");
        text.push_str(&place.setting());
        if setting.place_picture {
            text.push_str(&format!(
                "\nReference {}: this place itself. Keep its architecture, objects, colors and \
                 materials as in this reference, in the light and time of day this prompt says. \
                 Draw a new shot, framed as this prompt says; do not repeat the reference's \
                 composition.",
                with.len() + product_refs + 1
            ));
        }
    }
    let place_refs = usize::from(setting.place.is_some() && setting.place_picture);
    let mut object_refs = 0;
    for object in setting.objects.iter().filter(|object| object.referenced) {
        object_refs += 1;
        text.push_str(&format!(
            "\n\nReference {}: {}, {}. {OBJECT_REFERENCE_RULE}",
            with.len() + product_refs + place_refs + object_refs,
            object.name,
            object.description
        ));
    }
    let described: Vec<&SceneObject<'_>> = setting
        .objects
        .iter()
        .filter(|object| !object.referenced)
        .collect();
    if !described.is_empty() {
        text.push_str("\n\nThe objects in this scene look like this:");
        for object in described {
            text.push_str(&format!("\n{}: {}", object.name, object.description));
        }
    }
    if let Some(look) = setting
        .neighbour_look
        .map(str::trim)
        .filter(|look| !look.is_empty())
    {
        text.push_str(&format!("\n\n{NEIGHBOUR_LOOK_LEAD} {look}"));
    }
    if let Some(style) = setting.style.line() {
        text.push_str("\n\n");
        text.push_str(&style);
    }
    if !setting.shots.is_empty() {
        text.push_str(
            if with.is_empty() && product_refs + place_refs + object_refs == 0 {
                "\n\nThe reference images are other shots of the same video, so that this image \
             belongs with them."
            } else {
                "\n\nThe reference images after those are other shots of the same video, so that \
             this image belongs with them."
            },
        );
    }
    for (offset, shot) in setting.shots.iter().enumerate() {
        let number = with.len() + product_refs + place_refs + object_refs + offset + 1;
        text.push_str(&format!("\nReference {number}: "));
        text.push_str(match shot {
            OtherShot::SamePlace => {
                "another shot in this same place. Keep the place as it is there: its \
                 architecture, objects, colors, light and time of day, and the same rendering \
                 style. People in it are in this scene only if this prompt names them. Draw \
                 a new shot, framed as this prompt says; do not repeat the reference's \
                 composition."
            }
            OtherShot::Before => {
                "the shot right before this one, in this same place. This scene continues \
                 from it: keep the place, the light, the time of day, what people wear and \
                 where things are, and the same rendering style. People in it are in this \
                 scene only if this prompt names them. Draw the next moment as a new shot, \
                 framed as this prompt says; do not repeat the reference's composition."
            }
            OtherShot::Look => {
                "another shot of this video. Match only how it is rendered: the medium, the \
                 line, the texture and the level of detail. Its place, its light and colors, \
                 its people and its composition are not part of this scene."
            }
        });
    }
    text
}

/// A user action on a cast member that does not apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the plan has no cast member {0}")]
pub struct NoSuchCastMember(pub usize);

/// The most recurring places a plan keeps.
pub const MAX_PLACES: usize = 8;

/// One of the video's recurring places (#258) as the planner proposed it:
/// what the scene prompts call it and its fixed description.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceDraft {
    pub name: String,
    pub description: String,
    /// The world's place this is (#338): one the video picked, with its
    /// fixed description. `None` for a place the planner made up.
    pub item: Option<WorldItemId>,
}

/// A recurring place of the video: the planner names it once with one
/// fixed description (the place, its period, time of day, light and
/// colors), and every scene that happens there is drawn with it and with
/// an earlier scene of the place as a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// What the scene prompts call it, e.g. "the kitchen".
    pub name: String,
    /// The description as planned. The user's edits change `description`.
    generated_description: ScenePrompt,
    description: ScenePrompt,
    /// The world's place this is (#338), whose picture for the video's
    /// look goes with every scene drawn here. `None` for a place of this
    /// video only.
    item: Option<WorldItemId>,
}

/// Every stored field of a place, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceRecord {
    pub name: String,
    pub generated_description: ScenePrompt,
    pub description: ScenePrompt,
}

impl Place {
    pub fn restore(record: PlaceRecord) -> Self {
        Self {
            name: record.name,
            generated_description: record.generated_description,
            description: record.description,
            item: None,
        }
    }

    /// The place as the world's `item`, as an adapter rebuilds it.
    pub fn with_item(mut self, item: Option<WorldItemId>) -> Self {
        self.item = item;
        self
    }

    /// The world's place this is, if any.
    pub fn item(&self) -> Option<WorldItemId> {
        self.item
    }

    /// Makes the place this video's own. Returns whether it followed one.
    pub fn unlink(&mut self) -> bool {
        self.item.take().is_some()
    }

    /// A planned place, or `None` when the name or the description is not
    /// usable.
    fn planned(draft: &PlaceDraft) -> Option<Self> {
        let name: String = draft
            .name
            .trim()
            .chars()
            .take(MAX_CAST_NAME_CHARS)
            .collect();
        let description = ScenePrompt::new(&draft.description).ok()?;
        (!name.trim().is_empty()).then(|| Self {
            name: name.trim().to_owned(),
            generated_description: description.clone(),
            description,
            item: draft.item,
        })
    }

    pub fn description(&self) -> &ScenePrompt {
        &self.description
    }

    pub fn generated_description(&self) -> &ScenePrompt {
        &self.generated_description
    }

    /// Whether the user changed the description since it was planned.
    pub fn is_edited(&self) -> bool {
        self.description != self.generated_description
    }

    /// Replaces the description with the user's; the next images drawn in
    /// the place follow it. Returns whether it changed.
    pub fn edit_description(&mut self, description: ScenePrompt) -> bool {
        if description == self.description {
            return false;
        }
        self.description = description;
        true
    }

    /// The name without a leading article ("the kitchen" is "kitchen"),
    /// as an edited prompt may still call it.
    fn called(&self) -> &str {
        without_article(&self.name)
    }

    /// What an image prompt says about a scene that happens here.
    pub fn setting(&self) -> String {
        format!(
            "The scene happens in {}: {}",
            self.name,
            self.description.as_str()
        )
    }
}

/// Whether `text` names `name` as whole words, whatever the case: "the
/// bar" is not named by "barn".
fn names(text: &str, name: &str) -> bool {
    let text = text.to_lowercase();
    let name = name.to_lowercase();
    !name.is_empty()
        && text.match_indices(&name).any(|(at, found)| {
            let before = text[..at].chars().next_back();
            let after = text[at + found.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
}

/// A user action on a place that does not apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the plan has no place {0}")]
pub struct NoSuchPlace(pub usize);

/// `name` without a leading English article.
fn without_article(name: &str) -> &str {
    let lower = name.to_lowercase();
    ["the ", "a ", "an "]
        .iter()
        .find(|article| lower.starts_with(**article))
        .map_or(name, |article| &name[article.len()..])
}

/// What another scene of the video is to a scene drawn with its image as
/// a reference (#258).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OtherShot {
    /// Another scene in the same place: the place holds.
    SamePlace,
    /// The scene right before, in the same place: the scene continues
    /// from it.
    Before,
    /// A scene of another place, for a scene whose place has no image
    /// yet: only the video's look holds.
    Look,
}

/// Where a scene happens and which other scenes go with its image
/// request, in the order of their reference images (after the cast's
/// portraits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneSetting<'a> {
    /// The scene's place, described in the prompt.
    pub place: Option<&'a Place>,
    /// What each other scene sent as a reference is to this one.
    pub shots: &'a [OtherShot],
    /// The video's visual style (#259), added after the people and the
    /// place.
    pub style: &'a VideoLook,
    /// For a scene of the product in use (#279): the product's photo is
    /// the reference right after the people's, and this is how the
    /// product looks.
    pub product: Option<&'a str>,
    /// The world place's picture goes with the request (#338), right
    /// after the product's.
    pub place_picture: bool,
    /// The world objects the scene shows (#338): those with a picture
    /// sent follow the place's, in this order; the others are described.
    pub objects: &'a [SceneObject<'a>],
    /// The look line of the found footage next to the scene (#444), added
    /// before the style's line: it steers this drawing only.
    pub neighbour_look: Option<&'a str>,
}

impl Default for SceneSetting<'_> {
    fn default() -> Self {
        Self {
            place: None,
            shots: &[],
            style: VideoLook::from_notes(),
            product: None,
            place_picture: false,
            objects: &[],
            neighbour_look: None,
        }
    }
}

/// What a drawn scene next to a found one is told before that footage's
/// look line (#444). An image whose prompt holds it is no look reference
/// for other scenes.
pub const NEIGHBOUR_LOOK_LEAD: &str = "Match the look of the neighbouring footage:";

/// A world object a scene shows, as its image request tells of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneObject<'a> {
    pub name: &'a str,
    pub description: &'a str,
    /// Its picture goes with the request.
    pub referenced: bool,
}

/// The most world objects one scene shows.
pub const MAX_SCENE_OBJECTS: usize = 3;

/// What a product in use scene's image request says of the product's
/// reference (#279), before how it looks.
pub const PRODUCT_REFERENCE_RULE: &str = "the product itself. Keep the product's shape, colors, \
label and proportions exactly as in this reference; show it being used as this prompt says, \
not the reference's framing or background.";

/// A clip made from a scene's image: the file in the project folder, its
/// length, the image it animated and the generation that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneClip {
    /// The file's name in the project folder.
    pub file: String,
    /// The length asked for, in seconds.
    pub seconds: u32,
    /// Set when it was asked for shorter than its scene on purpose
    /// (`ClipLength`): it plays slowed, to end when the scene does, within
    /// the limit it was made under.
    pub stretch: Option<StretchLimit>,
    /// The generation of the image it starts from.
    pub source_image: GenerationId,
    /// For a follow-on clip (#446): the frame of the scene before that it
    /// starts from instead of the scene's image. Once the scene before
    /// shows another last frame, the clip is stale.
    pub follows: Option<crate::FrameSource>,
    pub generation: Generation,
    /// Set while the clip is a cheap draft (#604): what its final needs.
    /// A final is never a new generation unless the user asks for one.
    pub draft: Option<ClipDraftOf>,
}

/// What a draft clip keeps for its final (#604).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipDraftOf {
    /// The provider's id of the draft's work, which its final names.
    pub handle: String,
    /// The model whose draft it is (the scene's then, not the draft
    /// tier's): the one that finishes it, or whose upscaler it goes to.
    pub model: ClipModelRef,
    pub final_way: crate::DraftFinal,
}

/// What a final's notes begin with, and what names its draft there.
const FINAL_NOTES: &str = "Final, ";
const OF_DRAFT: &str = "of the approved draft ";

/// What a clip edit's notes begin with.
const EDIT_NOTES: &str = "Clip edit, ";

impl SceneClip {
    /// Whether it is a draft still waiting for its final.
    pub fn is_draft(&self) -> bool {
        self.draft.is_some()
    }

    /// The notes of the final, `seconds` long, of the approved draft in
    /// `file`.
    pub fn final_notes(seconds: u32, file: &str) -> String {
        format!("{FINAL_NOTES}{seconds} s, {OF_DRAFT}{file}")
    }

    /// The notes of the edit, `seconds` long, of the clip in `file`.
    pub fn edit_notes(seconds: u32, file: &str) -> String {
        format!("{EDIT_NOTES}{seconds} s, of {file}")
    }

    /// The file of the draft it is the final of (#604), by its notes. The
    /// draft's own file goes once the final takes its place; its name still
    /// tells which draft it was.
    pub fn final_of(&self) -> Option<&str> {
        let notes = self.generation.instructions.strip_prefix(FINAL_NOTES)?;
        let (_, file) = notes.split_once(OF_DRAFT)?;
        file.split(';').next().map(str::trim)
    }

    /// Whether it is an edit of an earlier clip (#370): its prompt asks for
    /// the change, not for the whole motion.
    pub fn is_edit(&self) -> bool {
        self.generation.instructions.starts_with(EDIT_NOTES)
    }

    /// Whether it is an earlier clip with one shot made again (#645): its
    /// prompt is that shot's.
    pub fn is_shot_fix(&self) -> bool {
        self.generation
            .instructions
            .starts_with(crate::scene_guide::SHOT_FIX_NOTES)
    }

    /// How long the clip runs at the speed it was made.
    pub fn recorded(&self) -> Duration {
        Duration::from_secs(self.seconds.into())
    }

    /// What a stretched clip plays past its scene's end when its limit
    /// allows: the picture a transition out of it shows, which would
    /// otherwise be its last frame held.
    pub const STRETCH_HANDLE: Duration = Duration::from_millis(500);

    /// How long it plays over a scene of `scene`: its own length, or for
    /// a stretched clip the scene's and a handle after it, as far as its
    /// limit goes. Past that it holds its last frame, as any clip shorter
    /// than its scene does.
    pub fn played_over(&self, scene: Duration) -> Duration {
        match self.stretch {
            Some(limit) if scene > self.recorded() => {
                (scene + Self::STRETCH_HANDLE).min(limit.longest(self.seconds))
            }
            _ => self.recorded(),
        }
    }
}

/// A user action on a scene's clip that does not apply right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no new clip of this scene is waiting for review")]
pub struct NoPendingClip;

/// One scene: a stretch of the narration and the image shown over it, or
/// a clip animating that image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub start: Duration,
    pub end: Duration,
    /// The narration spoken over it.
    pub text: String,
    /// The prompt as planned. The user's edits change `prompt` only.
    generated_prompt: ScenePrompt,
    prompt: ScenePrompt,
    image: Option<SceneImage>,
    /// A regenerated image waiting for the user to accept or reject it.
    pending: Option<SceneImage>,
    /// Why the last attempt to draw it failed, until one succeeds.
    failure: Option<JobFailureKind>,
    /// How the clip moves, when the user wrote it; the image prompt
    /// otherwise.
    motion_prompt: Option<ScenePrompt>,
    /// The video model for this scene, instead of the channel's.
    clip_model: Option<ClipModelRef>,
    /// The clip the rough cut uses instead of the still image.
    clip: Option<SceneClip>,
    /// A new clip waiting for the user to accept or reject it.
    pending_clip: Option<SceneClip>,
    /// Why the last attempt to make a clip failed, until one succeeds.
    clip_failure: Option<JobFailureKind>,
    /// The cast members it shows, as indexes into the plan's cast.
    cast: Vec<usize>,
    /// How the clip moves, as planned; plans made before #246 have none.
    planned_motion: Option<ScenePrompt>,
    /// The recurring place it happens in, as an index into the plan's
    /// places; `None` for a place seen once or a plan made before #258.
    place: Option<usize>,
    /// The world objects it shows (#338), each once, at most
    /// [`MAX_SCENE_OBJECTS`].
    objects: Vec<WorldItemId>,
    /// The portraits `image` was drawn with; `None` for an image from
    /// before they were recorded (#269).
    image_portraits: Option<PortraitsUsed>,
    /// The portraits `pending` was drawn with.
    pending_portraits: Option<PortraitsUsed>,
    /// What the scene is, in an ad's plan (#278); a drawn scene in every
    /// other.
    kind: SceneKind,
    /// The product image a composed scene shows.
    product_image: Option<ProductImageId>,
    /// The picture Bardo composed for it, while it is a composed scene.
    shot: Option<ComposedShot>,
    /// How its product shot looks (#285): layout, place and backdrop.
    look: ShotLook,
    /// What an end card (#281) shows besides its image and look, as the
    /// fingerprint of the card's design (`crate::card_fingerprint`):
    /// `None` until Bardo first composes it.
    card: Option<String>,
    /// Which of its images were drawn with the product as a reference,
    /// and which picture and clip the user checked against the product's
    /// own image (#279).
    checks: ProductChecks,
    /// What a found scene shows (#444), kept while the scene is drawn so
    /// that turning it back costs nothing.
    found: Option<FoundShot>,
    /// Whether a drawn scene next to a found one is drawn with that
    /// footage's look line (#444); on unless the user turned it off.
    matches_neighbour: bool,
    /// Whether it shows a real event or a real person (#444), as the
    /// planner marked it or the user set it.
    reconstruction: bool,
    /// *Start from the previous scene* (#446): its next clip starts from
    /// the last frame of the scene before instead of its own image. Off
    /// unless the user turns it on.
    follows_on: bool,
    /// *and end on this scene's image*: a follow-on clip made by a model
    /// that ends on a frame arrives where the scene was drawn.
    ends_on_image: bool,
    /// *and continue its clip* (#494): with a model that extends
    /// clips, a follow-on goes on from the end of the clip before, motion
    /// and all, instead of from its last frame.
    extends_before: bool,
    /// Whether the planner said it continues the scene before (#446):
    /// Bardo's suggestion to start from it, never turned on by itself.
    continues: bool,
    /// What a composed scene shows (#472), kept while the scene is another
    /// kind so that turning it composed again shows its last composition.
    composition: Option<StoredComposition>,
    /// The clip Bardo made for it while composed, kept while the scene is
    /// another kind.
    composed_clip: Option<ComposedClip>,
    /// What a version's copy of its composition asks the user to look at
    /// (#473): until its form is saved.
    composed_marks: ComposedMarks,
    /// Whether its composition is the scene planner's, as it proposed it
    /// (#474): until its form saves another.
    composition_proposed: bool,
    /// Where the camera stands, its lens, how it moves and what the viewer
    /// learns (#605): as planned, then as the user edits it; empty in plans
    /// from before.
    camera: SceneCamera,
    /// The pictures `image` was drawn with besides the scene's other
    /// shots (#605): the cast's portraits, the product's photo, the place
    /// and the objects, which its clip sees too. Empty for an image from
    /// before they were recorded.
    image_references: Vec<DrawnReference>,
    /// The pictures `pending` was drawn with.
    pending_references: Vec<DrawnReference>,
    /// Its motion guide (#625), once one is drawn.
    motion_guide: Option<crate::SceneGuide>,
    /// What it keeps as a custom scene (#741), kept while the scene is
    /// another kind.
    custom: Option<StoredCustomScene>,
    /// What it keeps as a 3D scene (#735), kept while the scene is another
    /// kind.
    three_d: Option<StoredThreeDScene>,
}

/// The longest text of one camera field (#605), in characters.
pub const MAX_CAMERA_CHARS: usize = 200;

/// One field of a scene's camera (#605).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraField {
    /// Where the camera stands: "low, at the chef's knee".
    Position,
    /// Its lens: "35 mm", "wide".
    Lens,
    /// How it moves: "slow push in".
    Movement,
    /// What the viewer learns from the shot.
    Learns,
}

impl CameraField {
    pub const ALL: [CameraField; 4] = [
        CameraField::Position,
        CameraField::Lens,
        CameraField::Movement,
        CameraField::Learns,
    ];
}

/// How a scene is shot (#605): each field optional, written by the planner
/// and edited by the user, each at most [`MAX_CAMERA_CHARS`] on one line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SceneCamera {
    pub position: String,
    pub lens: String,
    pub movement: String,
    pub learns: String,
}

impl SceneCamera {
    /// The camera with each field made one line within the limit; a field
    /// of blanks is empty.
    pub fn new(position: &str, lens: &str, movement: &str, learns: &str) -> Self {
        Self {
            position: camera_text(position),
            lens: camera_text(lens),
            movement: camera_text(movement),
            learns: camera_text(learns),
        }
    }

    pub fn is_empty(&self) -> bool {
        CameraField::ALL
            .iter()
            .all(|field| self.get(*field).is_empty())
    }

    pub fn get(&self, field: CameraField) -> &str {
        match field {
            CameraField::Position => &self.position,
            CameraField::Lens => &self.lens,
            CameraField::Movement => &self.movement,
            CameraField::Learns => &self.learns,
        }
    }

    /// Sets `field` to `text`, made one line within the limit; whether it
    /// changed.
    pub fn set(&mut self, field: CameraField, text: &str) -> bool {
        let text = camera_text(text);
        let slot = match field {
            CameraField::Position => &mut self.position,
            CameraField::Lens => &mut self.lens,
            CameraField::Movement => &mut self.movement,
            CameraField::Learns => &mut self.learns,
        };
        if *slot == text {
            return false;
        }
        *slot = text;
        true
    }

    /// The camera as one line of a prompt, in English: `None` when it says
    /// nothing.
    pub fn prompt_line(&self) -> Option<String> {
        let parts: Vec<String> = [
            ("Camera position", &self.position),
            ("Lens", &self.lens),
            ("Camera move", &self.movement),
            ("The viewer learns", &self.learns),
        ]
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(label, text)| format!("{label}: {}.", text.trim_end_matches('.')))
        .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

/// `text` on one line, trimmed, within [`MAX_CAMERA_CHARS`].
fn camera_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_CAMERA_CHARS)
        .collect()
}

/// What a version's composed scene asks the user to look at, until its
/// form is saved (docs/spec/composed-scenes.md § *What travels*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct ComposedMarks {
    /// Copied from the source video: its texts are in the source's
    /// language (*Text in the source language*).
    pub source_text: bool,
    /// Its cues moved to the words at the same place of the version's
    /// narration (*Check the cues*).
    pub cues_moved: bool,
}

impl ComposedMarks {
    /// Whether it asks for anything.
    pub fn any(self) -> bool {
        self.source_text || self.cues_moved
    }

    /// As stored: a bit for each mark.
    pub fn bits(self) -> i64 {
        i64::from(self.source_text) | (i64::from(self.cues_moved) << 1)
    }

    pub fn from_bits(bits: i64) -> Self {
        Self {
            source_text: bits & 1 != 0,
            cues_moved: bits & 2 != 0,
        }
    }
}

/// What a scene of the product in use (#279) holds about its product:
/// whether its image and the image waiting for review were drawn with
/// the product's photo as a reference, and the image and the clip the
/// user checked against the real product. A check names what it was
/// made on, so a new image or clip is not checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProductChecks {
    pub image_drawn: bool,
    pub pending_drawn: bool,
    /// The image the user checked, by its generation.
    pub picture: Option<GenerationId>,
    /// The clip the user checked, by its generation.
    pub clip: Option<GenerationId>,
}

/// The sentence a product in use scene's clip prompt starts with (#279).
pub const PRODUCT_MOTION_RULE: &str = "The product stays rigid and unchanged: its shape, \
colors, label and proportions never change. Only the camera or the person moves.";

/// A product check that does not apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProductCheckError {
    #[error("the scene does not show the product in use")]
    NotInUse,
    /// Its image was not drawn with the product as a reference.
    #[error("the scene's image was not drawn with the product")]
    NotDrawn,
    #[error("the scene has no clip to check")]
    NoClip,
    /// Its picture is not checked, or its clip was made of another one.
    #[error("the scene's picture is not checked, or its clip is of another picture")]
    PictureUnchecked,
}

/// Every stored field of a scene, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneRecord {
    pub start: Duration,
    pub end: Duration,
    pub text: String,
    pub generated_prompt: ScenePrompt,
    pub prompt: ScenePrompt,
    pub image: Option<SceneImage>,
    pub pending: Option<SceneImage>,
    pub failure: Option<JobFailureKind>,
    pub motion_prompt: Option<ScenePrompt>,
    pub clip_model: Option<ClipModelRef>,
    pub clip: Option<SceneClip>,
    pub pending_clip: Option<SceneClip>,
    pub clip_failure: Option<JobFailureKind>,
}

/// The fingerprint a character's scene wants while a picture it shows
/// cannot be found: that of no clip.
const MISSING_PICTURE: &str = "missing-picture";

impl Scene {
    pub fn restore(record: SceneRecord) -> Self {
        Self {
            start: record.start,
            end: record.end,
            text: record.text,
            generated_prompt: record.generated_prompt,
            prompt: record.prompt,
            image: record.image,
            pending: record.pending,
            failure: record.failure,
            motion_prompt: record.motion_prompt,
            clip_model: record.clip_model,
            clip: record.clip,
            pending_clip: record.pending_clip,
            clip_failure: record.clip_failure,
            cast: Vec::new(),
            planned_motion: None,
            place: None,
            objects: Vec::new(),
            image_portraits: None,
            pending_portraits: None,
            kind: SceneKind::Drawn,
            product_image: None,
            shot: None,
            look: ShotLook::default(),
            card: None,
            checks: ProductChecks::default(),
            found: None,
            matches_neighbour: true,
            reconstruction: false,
            follows_on: false,
            ends_on_image: false,
            extends_before: false,
            continues: false,
            composition: None,
            composed_clip: None,
            composed_marks: ComposedMarks::default(),
            composition_proposed: false,
            camera: SceneCamera::default(),
            image_references: Vec::new(),
            pending_references: Vec::new(),
            motion_guide: None,
            custom: None,
            three_d: None,
        }
    }

    /// The scene showing `cast` (indexes into its plan's cast), as an
    /// adapter rebuilds it.
    pub fn with_cast(mut self, cast: Vec<usize>) -> Self {
        self.cast = cast;
        self
    }

    /// The scene with its planned motion prompt, as an adapter rebuilds it.
    pub fn with_planned_motion(mut self, motion: Option<ScenePrompt>) -> Self {
        self.planned_motion = motion;
        self
    }

    /// The scene happening in `place` (an index into its plan's places),
    /// as an adapter rebuilds it.
    pub fn with_place(mut self, place: Option<usize>) -> Self {
        self.place = place;
        self
    }

    /// The scene showing the world's `objects`, as an adapter rebuilds it:
    /// each once, at most [`MAX_SCENE_OBJECTS`].
    pub fn with_objects(mut self, objects: Vec<WorldItemId>) -> Self {
        let mut kept: Vec<WorldItemId> = Vec::new();
        for object in objects {
            if !kept.contains(&object) && kept.len() < MAX_SCENE_OBJECTS {
                kept.push(object);
            }
        }
        self.objects = kept;
        self
    }

    /// The world objects it shows.
    pub fn objects(&self) -> &[WorldItemId] {
        &self.objects
    }

    /// The scene with its camera (#605), as an adapter rebuilds it.
    pub fn with_camera(mut self, camera: SceneCamera) -> Self {
        self.camera = camera;
        self
    }

    /// How it is shot (#605).
    pub fn camera(&self) -> &SceneCamera {
        &self.camera
    }

    /// Sets one field of its camera (#605); whether it changed. A guide
    /// drawn from the camera before needs approval again (#625).
    pub fn set_camera(&mut self, field: CameraField, text: &str) -> bool {
        let changed = self.camera.set(field, text);
        if changed && let Some(guide) = &mut self.motion_guide {
            guide.approved = false;
        }
        changed
    }

    /// The scene with its motion guide (#625), as an adapter rebuilds it.
    pub fn with_motion_guide(mut self, guide: Option<crate::SceneGuide>) -> Self {
        self.motion_guide = guide;
        self
    }

    /// Its motion guide (#625), approved or waiting for approval.
    pub fn motion_guide(&self) -> Option<&crate::SceneGuide> {
        self.motion_guide.as_ref()
    }

    /// Its motion guide, only when approved: the one a clip sends.
    pub fn approved_guide(&self) -> Option<&crate::SceneGuide> {
        self.motion_guide.as_ref().filter(|guide| guide.approved)
    }

    /// Puts `guide` in place of the scene's, waiting for approval.
    pub fn set_motion_guide(&mut self, mut guide: crate::SceneGuide) {
        guide.approved = false;
        self.motion_guide = Some(guide);
    }

    /// Approves the scene's guide; whether it had one to approve.
    pub fn approve_motion_guide(&mut self) -> bool {
        match &mut self.motion_guide {
            Some(guide) => {
                guide.approved = true;
                true
            }
            None => false,
        }
    }

    /// Takes the scene's guide away, returning it.
    pub fn remove_motion_guide(&mut self) -> Option<crate::SceneGuide> {
        self.motion_guide.take()
    }

    /// The scene with the pictures its image and the image waiting for
    /// review were drawn with (#605), as an adapter rebuilds it. One
    /// without its image is dropped.
    pub fn with_drawn_references(
        mut self,
        image: Vec<DrawnReference>,
        pending: Vec<DrawnReference>,
    ) -> Self {
        self.image_references = if self.image.is_some() {
            image
        } else {
            Vec::new()
        };
        self.pending_references = if self.pending.is_some() {
            pending
        } else {
            Vec::new()
        };
        self
    }

    /// The pictures the scene's image was drawn with (#605).
    pub fn image_references(&self) -> &[DrawnReference] {
        &self.image_references
    }

    /// The pictures the image waiting for review was drawn with.
    pub fn pending_references(&self) -> &[DrawnReference] {
        &self.pending_references
    }

    /// The scene with the portraits its image and the image waiting for
    /// review were drawn with, as an adapter rebuilds it. One without its
    /// image is dropped.
    pub fn with_portraits(
        mut self,
        image: Option<PortraitsUsed>,
        pending: Option<PortraitsUsed>,
    ) -> Self {
        self.image_portraits = image.filter(|_| self.image.is_some());
        self.pending_portraits = pending.filter(|_| self.pending.is_some());
        self
    }

    /// A scene of a new plan: no image or clip yet.
    fn planned(start: Duration, end: Duration, text: String, prompt: ScenePrompt) -> Self {
        Self {
            start,
            end,
            text,
            generated_prompt: prompt.clone(),
            prompt,
            image: None,
            pending: None,
            failure: None,
            motion_prompt: None,
            clip_model: None,
            clip: None,
            pending_clip: None,
            clip_failure: None,
            cast: Vec::new(),
            planned_motion: None,
            place: None,
            objects: Vec::new(),
            image_portraits: None,
            pending_portraits: None,
            kind: SceneKind::Drawn,
            product_image: None,
            shot: None,
            look: ShotLook::default(),
            card: None,
            checks: ProductChecks::default(),
            found: None,
            matches_neighbour: true,
            reconstruction: false,
            follows_on: false,
            ends_on_image: false,
            extends_before: false,
            continues: false,
            composition: None,
            composed_clip: None,
            composed_marks: ComposedMarks::default(),
            composition_proposed: false,
            camera: SceneCamera::default(),
            image_references: Vec::new(),
            pending_references: Vec::new(),
            motion_guide: None,
            custom: None,
            three_d: None,
        }
    }

    /// The scene of an ad's plan with its kind, the product image it
    /// shows and the picture composed for it, as an adapter rebuilds it.
    /// A composed picture is kept only while the scene is composed.
    pub fn with_kind(
        mut self,
        kind: SceneKind,
        product_image: Option<ProductImageId>,
        shot: Option<ComposedShot>,
    ) -> Self {
        self.kind = kind;
        self.product_image = product_image;
        // A composed scene keeps the product shot it showed before, unused,
        // for when it turns back. Adapters give the composition after the
        // kind, so the kind alone decides here.
        self.shot = shot.filter(|_| {
            self.shows_composed_shot()
                || matches!(
                    kind,
                    SceneKind::Composed | SceneKind::Custom | SceneKind::ThreeD
                )
        });
        self
    }

    /// The scene with how its product shot looks, as an adapter rebuilds
    /// it.
    pub fn with_look(mut self, look: ShotLook) -> Self {
        self.look = look;
        self
    }

    /// The scene with what it shows when found (#444), as an adapter
    /// rebuilds it. A found scene whose media is gone (`None`) reads as a
    /// drawn scene: it keeps its drawing, and its prompt to draw one.
    pub fn with_found(mut self, found: Option<FoundShot>) -> Self {
        if found.is_none() && self.kind == SceneKind::Found {
            self.kind = SceneKind::Drawn;
        }
        self.found = found;
        self
    }

    /// The scene with what it shows when composed and the clip made for
    /// it (#472), as an adapter rebuilds it. A composed scene with no
    /// composition reads as a drawn scene: it keeps its drawing.
    pub fn with_composition(
        mut self,
        composition: Option<StoredComposition>,
        clip: Option<ComposedClip>,
    ) -> Self {
        if composition.is_none() && self.kind == SceneKind::Composed {
            self.kind = SceneKind::Drawn;
            self.shot = None;
        }
        self.composition = composition;
        self.composed_clip = clip;
        self
    }

    /// The scene with what a version's copy of its composition asks the
    /// user to look at (#473), as an adapter rebuilds it.
    pub fn with_composed_marks(mut self, marks: ComposedMarks) -> Self {
        self.composed_marks = marks;
        self
    }

    /// What its composition asks the user to look at until its form is
    /// saved: nothing for a scene that has no composition.
    pub fn composed_marks(&self) -> ComposedMarks {
        match self.composition {
            Some(_) => self.composed_marks,
            None => ComposedMarks::default(),
        }
    }

    /// The scene with whether its composition is the planner's own (#474),
    /// as an adapter rebuilds it.
    pub fn with_composition_proposed(mut self, proposed: bool) -> Self {
        self.composition_proposed = proposed;
        self
    }

    /// Whether its composition is the one the scene planner proposed, left
    /// as it was: nobody's work is lost with it.
    pub fn is_composition_proposed(&self) -> bool {
        self.composition_proposed && self.composition.is_some()
    }

    /// Whether it is a composed scene someone made or edited by hand,
    /// which planning the scenes again would lose.
    pub fn is_composed_by_hand(&self) -> bool {
        self.is_composed_scene() && !self.is_composition_proposed()
    }

    /// What a composed scene shows; kept while the scene is another kind.
    pub fn composition(&self) -> Option<&StoredComposition> {
        self.composition.as_ref()
    }

    /// The clip Bardo made for it; kept while the scene is another kind.
    pub fn composed_clip(&self) -> Option<&ComposedClip> {
        self.composed_clip.as_ref()
    }

    /// Whether Bardo draws it from its composition (#472): a scene of kind
    /// *composed*. Never drawn by a model, never animated, never a
    /// reference, free in every estimate; unlike a scene with a composed
    /// picture ([`Scene::shows_composed_shot`]), it is a clip.
    pub fn is_composed_scene(&self) -> bool {
        self.kind == SceneKind::Composed && self.composition.is_some()
    }

    /// The fingerprint a composed scene's clip must have now
    /// ([`crate::composed_fingerprint`]): of its composition as stored, in
    /// `graphics`, `aspect` and `language`, with its cues read on `words`
    /// (the scene's words) and its length. A posed character's adds its
    /// `track`: while one of its pictures cannot be found there is none,
    /// and the scene wants a clip it cannot have yet. `None` for a scene
    /// that is not composed, or whose composition this Bardo cannot read.
    pub fn wanted_fingerprint(
        &self,
        graphics: &Graphics,
        aspect: AspectRatio,
        language: ContentLanguage,
        words: &SceneWords,
        track: Option<&crate::SceneTrack>,
    ) -> Option<String> {
        let stored = self
            .composition
            .as_ref()
            .filter(|_| self.is_composed_scene())?;
        let composition = stored.composition()?;
        if composition.character().is_some() && track.is_none() {
            return Some(MISSING_PICTURE.to_owned());
        }
        let entrances = crate::entrances(&composition.elements(), words, self.duration());
        Some(crate::composed_fingerprint(
            stored.text(),
            graphics,
            aspect,
            language,
            &entrances,
            self.duration(),
            track,
        ))
    }

    /// Whether a composed scene waits for its clip (*To compose*): it has
    /// none, or one made for another fingerprint than `wanted`. A
    /// composition this Bardo cannot read (`wanted` is `None`) keeps the
    /// clip it has and plays it.
    pub fn needs_composing(&self, wanted: Option<&str>) -> bool {
        self.is_composed_scene()
            && match (&self.composed_clip, wanted) {
                (None, _) => true,
                (Some(clip), Some(wanted)) => clip.fingerprint != wanted,
                (Some(_), None) => false,
            }
    }

    /// The scene with what it keeps as a custom scene (#741), as an
    /// adapter rebuilds it. A custom scene with nothing kept reads as a
    /// drawn scene.
    pub fn with_custom(mut self, custom: Option<StoredCustomScene>) -> Self {
        if custom.is_none() && self.kind == SceneKind::Custom {
            self.kind = SceneKind::Drawn;
            self.shot = None;
        }
        self.custom = custom;
        self
    }

    /// What it keeps as a custom scene, whatever kind it is now.
    pub fn custom(&self) -> Option<&StoredCustomScene> {
        self.custom.as_ref()
    }

    /// What it keeps as a custom scene, when this Bardo reads it.
    pub fn custom_scene(&self) -> Option<&CustomScene> {
        self.custom.as_ref()?.scene()
    }

    /// The same, for the jobs and forms that change it.
    pub fn custom_scene_mut(&mut self) -> Option<&mut CustomScene> {
        self.custom.as_mut()?.scene_mut()
    }

    /// Whether a text model writes it as a page that is filmed (#741): a
    /// scene of kind *custom*. Undrawn like a composed scene, but its
    /// writing is paid: estimates count it apart.
    pub fn is_custom_scene(&self) -> bool {
        self.kind == SceneKind::Custom && self.custom.is_some()
    }

    /// Where a custom scene stands, for what it wants now: `None` for
    /// every other kind.
    pub fn custom_state(&self, wants: &PageWants<'_>) -> Option<CustomState> {
        let custom = self.custom.as_ref().filter(|_| self.is_custom_scene())?;
        Some(match custom.scene() {
            Some(scene) => scene.state(wants),
            None => CustomState::Newer,
        })
    }

    /// The scene with what it keeps as a 3D scene (#735), as an adapter
    /// rebuilds it. A 3D scene with nothing kept reads as a drawn scene.
    pub fn with_three_d(mut self, three_d: Option<StoredThreeDScene>) -> Self {
        if three_d.is_none() && self.kind == SceneKind::ThreeD {
            self.kind = SceneKind::Drawn;
            self.shot = None;
        }
        self.three_d = three_d;
        self
    }

    /// What it keeps as a 3D scene, whatever kind it is now.
    pub fn three_d(&self) -> Option<&StoredThreeDScene> {
        self.three_d.as_ref()
    }

    /// What it keeps as a 3D scene, when this Bardo reads it.
    pub fn three_d_scene(&self) -> Option<&ThreeDScene> {
        self.three_d.as_ref()?.scene()
    }

    /// The same, for the jobs and forms that change it.
    pub fn three_d_scene_mut(&mut self) -> Option<&mut ThreeDScene> {
        self.three_d.as_mut()?.scene_mut()
    }

    /// Whether the user's Blender draws it (#735): a scene of kind *3D*.
    /// Undrawn, and free.
    pub fn is_three_d_scene(&self) -> bool {
        self.kind == SceneKind::ThreeD && self.three_d.is_some()
    }

    /// Where a 3D scene stands, for what it wants now: `None` for every
    /// other kind.
    pub fn three_d_state(&self, wants: &ThreeDWants<'_>) -> Option<ThreeDState> {
        let three_d = self.three_d.as_ref().filter(|_| self.is_three_d_scene())?;
        Some(match three_d.scene() {
            Some(scene) => scene.state(wants),
            None => ThreeDState::Newer,
        })
    }

    /// Whether what it shows is a clip made on this computer that has no
    /// still of its own: a composed, a custom or a 3D scene.
    pub fn is_only_a_clip(&self) -> bool {
        self.is_composed_scene() || self.is_custom_scene() || self.is_three_d_scene()
    }

    /// The clip that plays for a scene that has one of its own making, by
    /// its file: a composed, a custom or a 3D scene's.
    pub fn own_clip(&self) -> Option<&str> {
        if self.is_composed_scene() {
            return self.composed_clip.as_ref().map(|clip| clip.file.as_str());
        }
        if let Some(three_d) = self.three_d.as_ref().filter(|_| self.is_three_d_scene()) {
            return three_d.clip().map(|clip| clip.file.as_str());
        }
        let custom = self.custom.as_ref().filter(|_| self.is_custom_scene())?;
        custom.clip().map(|clip| clip.file.as_str())
    }

    /// What stands for the scene wherever it is listed, by its file in the
    /// project folder: its picture ([`Self::picture`]), or for a scene that
    /// is only a clip the moment of it that stands for it
    /// ([`Self::standing_frame`]). A picture waiting for review never
    /// counts.
    pub fn miniature(&self) -> Option<(&str, Option<Duration>)> {
        if let Some(file) = self.picture() {
            return Some((file, None));
        }
        let another = (self.three_d_scene().filter(|_| self.is_three_d_scene()))
            .is_some_and(ThreeDScene::plays_another_script);
        match self.standing_frame().filter(|_| !another) {
            Some((file, at)) => Some((file, Some(at))),
            None => self.script_frame().map(|file| (file, None)),
        }
    }

    /// The middle one of the frames a written 3D scene whose clip is still
    /// to be drawn was accepted on (#736).
    fn script_frame(&self) -> Option<&str> {
        let scene = self.three_d_scene().filter(|_| self.is_three_d_scene())?;
        let frames = &scene.script().filter(|_| scene.is_written())?.frames;
        Some(&frames.get(frames.len() / 2)?.file)
    }

    /// The frame that stands for a scene that plays a clip and has no
    /// picture of its own ([`Self::picture`]): the clip's file and the
    /// moment of it, in the file's own time. The last frame of a composed
    /// scene, where every element is in place, a frame of a custom or a 3D
    /// scene where what it draws has arrived, and the first one found footage
    /// plays. `None` while there is no clip, and for every other scene.
    pub fn standing_frame(&self) -> Option<(&str, Duration)> {
        if self.is_found() {
            let found = self.found.as_ref().filter(|found| found.is_footage())?;
            return Some((&found.file, found.in_point));
        }
        if self.is_composed_scene() {
            let clip = self.composed_clip.as_ref()?;
            // Half a frame early: the frame shown from there on is the
            // last, and a time rounded on its way never falls after it.
            let last = crate::nearest_frame(clip.length).saturating_sub(1);
            let at = crate::frame_time(last).saturating_sub(crate::frame_time(1) / 2);
            return Some((&clip.file, at));
        }
        if let Some(three_d) = self.three_d.as_ref().filter(|_| self.is_three_d_scene()) {
            let clip = three_d.clip()?;
            return Some((&clip.file, clip.settled_at()));
        }
        let custom = self.custom.as_ref().filter(|_| self.is_custom_scene())?;
        let clip = custom.clip()?;
        Some((&clip.file, clip.settled_at()))
    }

    /// The scene with whether it matches a found neighbour's look and is a
    /// reconstruction (#444), as an adapter rebuilds it.
    pub fn with_found_marks(mut self, matches_neighbour: bool, reconstruction: bool) -> Self {
        self.matches_neighbour = matches_neighbour;
        self.reconstruction = reconstruction;
        self
    }

    /// The scene with its follow-on switches and the planner's mark
    /// (#446), as an adapter rebuilds it.
    pub fn with_follow_on(
        mut self,
        follows_on: bool,
        ends_on_image: bool,
        continues: bool,
    ) -> Self {
        self.follows_on = follows_on;
        self.ends_on_image = ends_on_image;
        self.continues = continues;
        self
    }

    /// The scene with whether its follow-on extends the clip before
    /// (#494), as an adapter rebuilds it.
    pub fn with_extends_before(mut self, extends_before: bool) -> Self {
        self.extends_before = extends_before;
        self
    }

    /// Whether its next clip starts from the scene before (#446).
    pub fn follows_on(&self) -> bool {
        self.follows_on
    }

    /// Whether its next follow-on clip ends on its image, with a model
    /// that ends on a frame.
    pub fn ends_on_image(&self) -> bool {
        self.ends_on_image
    }

    /// Whether its next follow-on clip extends the clip before, with a
    /// model that extends clips.
    pub fn extends_before(&self) -> bool {
        self.extends_before
    }

    /// Whether the planner said it continues the scene before.
    pub fn continues(&self) -> bool {
        self.continues
    }

    /// What a found scene shows; kept while the scene is drawn.
    pub fn found(&self) -> Option<&FoundShot> {
        self.found.as_ref()
    }

    /// Whether it shows found media instead of a drawing (#444).
    pub fn is_found(&self) -> bool {
        self.kind == SceneKind::Found && self.found.is_some()
    }

    /// Whether its picture is one no image model drew: a composed picture
    /// (a product shot or an end card), a composed scene (#472), found
    /// media, a custom scene (#741) or a 3D scene (#735). Such a scene is never animated,
    /// never drawn again for a new look and never a reference for another
    /// scene, a thumbnail or a place (ADR-0040 point 9, ADR-0056 point 9,
    /// ADR-0057, ADR-0066). It says nothing of what the scene costs:
    /// [`Scene::is_free`] does.
    pub fn is_undrawn(&self) -> bool {
        self.shows_composed_shot()
            || self.is_found()
            || self.is_composed_scene()
            || self.is_custom_scene()
            || self.is_three_d_scene()
    }

    /// Whether, drawn next to a found scene, it is drawn with that
    /// footage's look line.
    pub fn matches_neighbour(&self) -> bool {
        self.matches_neighbour
    }

    /// Whether it shows a real event or a real person.
    pub fn is_reconstruction(&self) -> bool {
        self.reconstruction
    }

    /// Whether it is found footage that ends before the scene does, so
    /// the cut holds its last frame.
    pub fn footage_holds(&self) -> bool {
        self.is_found()
            && self
                .found
                .as_ref()
                .is_some_and(|found| found.holds_over(self.duration()))
    }

    /// How its product shot looks: kept while the scene is drawn, for
    /// when it is composed again.
    pub fn look(&self) -> ShotLook {
        self.look
    }

    /// The scene with the end card design it shows, as an adapter
    /// rebuilds it.
    pub fn with_card(mut self, card: Option<String>) -> Self {
        self.card = card;
        self
    }

    /// The end card design the scene shows, by its fingerprint (#281).
    pub fn card(&self) -> Option<&str> {
        self.card.as_deref()
    }

    /// Whether the scene is the end card (#281).
    pub fn is_end_card(&self) -> bool {
        self.kind == SceneKind::EndCard
    }

    /// The scene with what it holds about its product, as an adapter
    /// rebuilds it. A flag or check about an image or clip it does not
    /// have is dropped.
    pub fn with_product_checks(mut self, checks: ProductChecks) -> Self {
        self.checks = ProductChecks {
            image_drawn: checks.image_drawn && self.image.is_some(),
            pending_drawn: checks.pending_drawn && self.pending.is_some(),
            picture: checks
                .picture
                .filter(|id| self.image.as_ref().is_some_and(|i| i.generation.id == *id)),
            clip: checks
                .clip
                .filter(|id| self.clip.as_ref().is_some_and(|c| c.generation.id == *id)),
        };
        self
    }

    /// What it holds about its product, for adapters.
    pub fn product_checks(&self) -> ProductChecks {
        self.checks
    }

    /// Whether it shows the product in use (#279).
    pub fn shows_product_in_use(&self) -> bool {
        self.kind == SceneKind::ProductInUse
    }

    /// Whether its image was drawn with the product as a reference.
    pub fn product_drawn(&self) -> bool {
        self.image.is_some() && self.checks.image_drawn
    }

    /// Whether the image waiting for review was drawn with the product.
    pub fn pending_product_drawn(&self) -> bool {
        self.pending.is_some() && self.checks.pending_drawn
    }

    /// Whether its picture may be shown and animated: always, but for a
    /// scene of the product in use, whose image drawn with the product
    /// the user checked against the real product.
    pub fn product_checked(&self) -> bool {
        !self.shows_product_in_use()
            || (self.product_drawn()
                && self.checks.picture.is_some()
                && self.checks.picture == self.image.as_ref().map(|i| i.generation.id))
    }

    /// Whether its picture waits for the user's check: drawn with the
    /// product and not checked yet.
    pub fn needs_product_check(&self) -> bool {
        self.shows_product_in_use() && self.product_drawn() && !self.product_checked()
    }

    /// Whether the cut may use its clip: always, but for a scene of the
    /// product in use, whose clip the user checked.
    pub fn clip_checked(&self) -> bool {
        !self.shows_product_in_use()
            || (self.product_checked()
                && !self.is_clip_stale()
                && self
                    .clip
                    .as_ref()
                    .is_some_and(|clip| self.checks.clip == Some(clip.generation.id)))
    }

    /// Whether its clip may be checked: the product in use whose picture
    /// is checked, with a clip made of that picture.
    pub fn may_check_clip(&self) -> bool {
        self.shows_product_in_use()
            && self.product_checked()
            && self.clip.is_some()
            && !self.is_clip_stale()
    }

    /// Checks its picture: the product in it matches the real one.
    /// Returns whether that changed anything.
    pub fn check_product(&mut self) -> Result<bool, ProductCheckError> {
        if !self.shows_product_in_use() {
            return Err(ProductCheckError::NotInUse);
        }
        if !self.product_drawn() {
            return Err(ProductCheckError::NotDrawn);
        }
        let image = self.image.as_ref().map(|image| image.generation.id);
        Ok(self.checks.picture.replace(image.expect("drawn")) != image)
    }

    /// Checks its clip: the product stays as it is all through it.
    pub fn check_product_clip(&mut self) -> Result<bool, ProductCheckError> {
        if !self.shows_product_in_use() {
            return Err(ProductCheckError::NotInUse);
        }
        if !self.product_checked() || self.is_clip_stale() {
            return Err(ProductCheckError::PictureUnchecked);
        }
        let clip = self
            .clip
            .as_ref()
            .map(|clip| clip.generation.id)
            .ok_or(ProductCheckError::NoClip)?;
        Ok(self.checks.clip.replace(clip) != Some(clip))
    }

    /// What its clip is asked to do: the motion prompt, and for the
    /// product in use, first that the product stays as it is (first, so a
    /// provider that keeps only the start of a long prompt keeps it).
    pub fn clip_prompt(&self) -> String {
        self.clip_prompt_with(self.motion_prompt().as_str())
    }

    /// What its clip is asked to do when moved by `motion` instead of its
    /// motion prompt (a scene chat's new clip, #369), with the product
    /// rule first as [`Scene::clip_prompt`] puts it.
    pub fn clip_prompt_with(&self, motion: &str) -> String {
        let prompt = match self.shows_product_in_use() {
            true => format!("{PRODUCT_MOTION_RULE} {}", motion.trim_start()),
            false => motion.to_owned(),
        };
        // How it is shot (#605), after the motion.
        match self.camera.prompt_line() {
            Some(camera) => format!("{}\n{camera}", prompt.trim_end()),
            None => prompt,
        }
    }

    /// Whether the scene has yet to be drawn: it has no image, or it shows
    /// the product in use (#279) and neither its image nor the one waiting
    /// for review was drawn with the product. A composed or found scene is
    /// never drawn.
    pub fn needs_drawing(&self) -> bool {
        !self.is_undrawn()
            && (self.image.is_none()
                || (self.shows_product_in_use()
                    && !self.product_drawn()
                    && !self.pending_product_drawn()))
    }

    /// What the scene is: a drawn scene, unless an ad's plan says
    /// otherwise.
    pub fn kind(&self) -> SceneKind {
        self.kind
    }

    /// The product image a composed scene shows.
    pub fn product_image(&self) -> Option<ProductImageId> {
        self.product_image
    }

    /// Whether it shows a still Bardo composed instead of having it drawn:
    /// a product shot, from a product image, and the end card, with or
    /// without one (#281); *a scene with a composed picture*. Such a
    /// picture is free, is never animated and is never a reference for
    /// another scene. Not a composed scene ([`Scene::is_composed_scene`]),
    /// which is a clip.
    pub fn shows_composed_shot(&self) -> bool {
        match self.kind {
            SceneKind::ProductShot => self.product_image.is_some(),
            SceneKind::EndCard => true,
            SceneKind::Drawn
            | SceneKind::ProductInUse
            | SceneKind::Found
            | SceneKind::Composed
            | SceneKind::Custom
            | SceneKind::ThreeD => false,
        }
    }

    /// How a motion with depth sits on the still it shows (#480), by the
    /// style that drew it. A picture drawn in no style of the catalog holds.
    pub fn depth_fit(&self) -> DepthFit {
        if self.shows_composed_shot() || self.is_composed_scene() {
            return DepthFit::Never;
        }
        let drawn = self.image.as_ref().filter(|_| !self.is_undrawn());
        let style = drawn
            .and_then(|image| VideoLook::that_drew(&image.generation.prompt).choice())
            .and_then(StyleChoice::style);
        if style.is_some_and(VisualStyle::bends_with_depth) {
            DepthFit::Bends
        } else {
            DepthFit::Holds
        }
    }

    /// The picture composed for it.
    pub fn shot(&self) -> Option<&ComposedShot> {
        self.shot.as_ref()
    }

    /// The layout the image it shows is set in now (#320), `images`
    /// being its product's as they are: what its look says for an image
    /// of that kind, cut out or not. `None` when it shows no image, or
    /// one that is not among `images`.
    pub fn shot_layout(&self, images: &[ProductImage]) -> Option<ProductLayout> {
        let shown = self.product_image?;
        images
            .iter()
            .find(|image| image.id == shown)
            .map(|image| self.look.layout_for(image.kind, image.cut_out()))
    }

    /// Whether a composed scene still waits for its picture in `aspect`:
    /// it has none, or the one it has shows another image, was made for
    /// another shape or in another look, sets its image in another
    /// layout than `images` (its product's, as they are now) call for,
    /// or (an end card) shows another design or none was set yet. An
    /// image that is not among `images` has no layout to compare: its
    /// picture stands until it is.
    pub fn needs_shot(&self, aspect: AspectRatio, images: &[ProductImage]) -> bool {
        self.shows_composed_shot()
            && !self.shot.as_ref().is_some_and(|shot| {
                shot.image == self.product_image
                    && shot.aspect == aspect
                    && shot.look == Some(self.look)
                    && self
                        .shot_layout(images)
                        .is_none_or(|layout| shot.layout == Some(layout))
                    && (!self.is_end_card() || (self.card.is_some() && shot.card == self.card))
            })
    }

    /// Makes `card` the end card design the scene shows. Returns whether
    /// it changed: its picture is then composed again, for free.
    pub fn set_card(&mut self, card: String) -> bool {
        if self.card.as_deref() == Some(card.as_str()) {
            return false;
        }
        self.card = Some(card);
        true
    }

    /// Makes `shot` the scene's composed picture. Returns the picture
    /// that is no longer used, whose file can go: the one replaced (unless
    /// it is the same file), or `shot` itself when the scene is no longer
    /// composed and takes none.
    pub fn add_shot(&mut self, shot: ComposedShot) -> Option<ComposedShot> {
        if !self.shows_composed_shot() {
            return Some(shot);
        }
        self.failure = None;
        self.shot
            .replace(shot)
            .filter(|old| self.shot.as_ref().is_some_and(|new| new.file != old.file))
    }

    /// The still picture the scene shows, by its file in the project
    /// folder: for a composed scene the picture composed from the image
    /// it shows (none while another image's picture waits to be
    /// replaced), for a found scene its picture (none for footage), the
    /// drawn image for every other.
    pub fn picture(&self) -> Option<&str> {
        // Such a scene never shows the drawing it keeps for when it turns
        // back.
        if self.is_only_a_clip() {
            return None;
        }
        if self.is_found() {
            return self
                .found
                .as_ref()
                .filter(|found| !found.is_footage())
                .map(|found| found.file.as_str());
        }
        match self.shows_composed_shot() {
            true => self
                .shot
                .as_ref()
                .filter(|shot| shot.image == self.product_image)
                .map(|shot| shot.file.as_str()),
            false => self.image.as_ref().map(|image| image.file.as_str()),
        }
    }

    /// The cast members it shows, as indexes into the plan's cast.
    pub fn cast(&self) -> &[usize] {
        &self.cast
    }

    /// The recurring place it was planned in, as an index into the plan's
    /// places.
    pub fn place(&self) -> Option<usize> {
        self.place
    }

    pub fn duration(&self) -> Duration {
        self.end.saturating_sub(self.start)
    }

    pub fn prompt(&self) -> &ScenePrompt {
        &self.prompt
    }

    pub fn generated_prompt(&self) -> &ScenePrompt {
        &self.generated_prompt
    }

    /// Whether the user changed the prompt since it was planned.
    pub fn is_edited(&self) -> bool {
        self.prompt != self.generated_prompt
    }

    pub fn image(&self) -> Option<&SceneImage> {
        self.image.as_ref()
    }

    pub fn pending(&self) -> Option<&SceneImage> {
        self.pending.as_ref()
    }

    pub fn failure(&self) -> Option<JobFailureKind> {
        self.failure
    }

    /// Replaces the prompt with the user's. Returns whether it changed.
    pub fn edit_prompt(&mut self, prompt: ScenePrompt) -> bool {
        if prompt == self.prompt {
            return false;
        }
        self.prompt = prompt;
        true
    }

    /// The portraits the scene's image was drawn with; `None` when that
    /// was not recorded.
    pub fn image_portraits(&self) -> Option<&PortraitsUsed> {
        self.image_portraits.as_ref()
    }

    /// The portraits the image waiting for review was drawn with.
    pub fn pending_portraits(&self) -> Option<&PortraitsUsed> {
        self.pending_portraits.as_ref()
    }

    /// Takes a newly drawn image: it becomes the scene's image when there
    /// is none, else it waits for review beside the current one. Returns
    /// the image it pushed out (an earlier one waiting), whose file can go.
    pub fn add_image(&mut self, image: SceneImage) -> Option<SceneImage> {
        self.add_image_drawn_with(image, None)
    }

    /// `add_image`, recording the `portraits` the image was drawn with.
    pub fn add_image_drawn_with(
        &mut self,
        image: SceneImage,
        portraits: Option<PortraitsUsed>,
    ) -> Option<SceneImage> {
        self.add_drawing(image, portraits, false)
    }

    /// `add_image_drawn_with`, recording whether the image was drawn with
    /// the product's photo as a reference (#279).
    pub fn add_drawing(
        &mut self,
        image: SceneImage,
        portraits: Option<PortraitsUsed>,
        with_product: bool,
    ) -> Option<SceneImage> {
        self.add_drawing_with(image, portraits, with_product, Vec::new())
    }

    /// `add_drawing`, recording the pictures the image was drawn with
    /// (#605), which its clip sees too.
    pub fn add_drawing_with(
        &mut self,
        image: SceneImage,
        portraits: Option<PortraitsUsed>,
        with_product: bool,
        references: Vec<DrawnReference>,
    ) -> Option<SceneImage> {
        self.failure = None;
        if self.image.is_none() {
            self.image = Some(image);
            self.image_portraits = portraits;
            self.image_references = references;
            self.checks.image_drawn = with_product;
            None
        } else {
            self.pending_portraits = portraits;
            self.pending_references = references;
            self.checks.pending_drawn = with_product;
            self.pending.replace(image)
        }
    }

    /// Records that drawing it failed. The images it has stay.
    pub fn fail(&mut self, kind: JobFailureKind) {
        self.failure = Some(kind);
    }

    /// Makes the image waiting for review the scene's image. Returns the
    /// replaced one, whose file can go.
    pub fn accept_image(&mut self) -> Result<Option<SceneImage>, NoPendingImage> {
        let pending = self.pending.take().ok_or(NoPendingImage)?;
        self.image_portraits = self.pending_portraits.take();
        self.image_references = std::mem::take(&mut self.pending_references);
        // The new image is not the one checked (#279).
        self.checks.image_drawn = std::mem::take(&mut self.checks.pending_drawn);
        self.checks.picture = None;
        Ok(self.image.replace(pending))
    }

    /// Drops the image waiting for review and keeps the current one.
    /// Returns the dropped one, whose file can go.
    pub fn reject_image(&mut self) -> Result<SceneImage, NoPendingImage> {
        let pending = self.pending.take().ok_or(NoPendingImage)?;
        self.pending_portraits = None;
        self.pending_references.clear();
        self.checks.pending_drawn = false;
        Ok(pending)
    }

    /// What moves the clip: the user's motion prompt, else the planned
    /// one, else (plans made before #246) the image prompt.
    pub fn motion_prompt(&self) -> &ScenePrompt {
        self.motion_prompt
            .as_ref()
            .unwrap_or_else(|| self.default_motion())
    }

    /// The motion prompt the scene follows without one of the user's.
    fn default_motion(&self) -> &ScenePrompt {
        self.planned_motion.as_ref().unwrap_or(&self.prompt)
    }

    /// The motion prompt Claude planned, if the plan has one.
    pub fn planned_motion(&self) -> Option<&ScenePrompt> {
        self.planned_motion.as_ref()
    }

    /// The motion prompt the user wrote, if any.
    pub fn own_motion_prompt(&self) -> Option<&ScenePrompt> {
        self.motion_prompt.as_ref()
    }

    /// Sets the user's motion prompt; `None` goes back to the planned one
    /// (or the image prompt). Returns whether it changed.
    pub fn set_motion_prompt(&mut self, prompt: Option<ScenePrompt>) -> bool {
        let prompt = prompt.filter(|prompt| prompt != self.default_motion());
        if prompt == self.motion_prompt {
            return false;
        }
        self.motion_prompt = prompt;
        true
    }

    /// The video model the scene picked over its channel's.
    pub fn clip_model(&self) -> Option<&ClipModelRef> {
        self.clip_model.as_ref()
    }

    /// Picks the scene's video model; `None` follows the channel. Returns
    /// whether it changed.
    pub fn set_clip_model(&mut self, model: Option<ClipModelRef>) -> bool {
        if model == self.clip_model {
            return false;
        }
        self.clip_model = model;
        true
    }

    pub fn clip(&self) -> Option<&SceneClip> {
        self.clip.as_ref()
    }

    pub fn pending_clip(&self) -> Option<&SceneClip> {
        self.pending_clip.as_ref()
    }

    pub fn clip_failure(&self) -> Option<JobFailureKind> {
        self.clip_failure
    }

    /// Whether the clip animates an image the scene no longer shows.
    pub fn is_clip_stale(&self) -> bool {
        self.clip.as_ref().is_some_and(|clip| {
            self.image
                .as_ref()
                .is_none_or(|image| image.generation.id != clip.source_image)
        })
    }

    /// Takes a new clip. Clips cost money and replace the still image in
    /// the cut, so every one waits for review, beside the current clip if
    /// there is one. Returns the clip it pushed out (an earlier one
    /// waiting), whose file can go.
    pub fn add_clip(&mut self, clip: SceneClip) -> Option<SceneClip> {
        self.clip_failure = None;
        self.pending_clip.replace(clip)
    }

    /// Records that making a clip failed. The clips it has stay.
    pub fn fail_clip(&mut self, kind: JobFailureKind) {
        self.clip_failure = Some(kind);
    }

    /// Makes the clip waiting for review the scene's clip. Returns the
    /// replaced one, whose file can go.
    pub fn accept_clip(&mut self) -> Result<Option<SceneClip>, NoPendingClip> {
        let pending = self.pending_clip.take().ok_or(NoPendingClip)?;
        self.checks.clip = None;
        Ok(self.clip.replace(pending))
    }

    /// Drops the clip waiting for review and keeps what the scene had.
    /// Returns the dropped one, whose file can go.
    pub fn reject_clip(&mut self) -> Result<SceneClip, NoPendingClip> {
        self.pending_clip.take().ok_or(NoPendingClip)
    }

    /// Goes back to the still image. Returns the clip it dropped, whose
    /// file can go.
    pub fn remove_clip(&mut self) -> Option<SceneClip> {
        self.checks.clip = None;
        self.clip.take()
    }

    /// Whether a clip can be made: it needs the image to start from, and
    /// a picture Bardo composed is never animated.
    pub fn can_animate(&self) -> bool {
        self.image.is_some() && !self.is_undrawn()
    }

    /// Every image and clip file the scene holds.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.image
            .iter()
            .chain(&self.pending)
            .map(|image| image.file.as_str())
            .chain(
                self.clip
                    .iter()
                    .chain(&self.pending_clip)
                    .map(|clip| clip.file.as_str()),
            )
            .chain(self.shot.iter().map(|shot| shot.file.as_str()))
            .chain(self.composed_clip.iter().map(|clip| clip.file.as_str()))
            .chain(self.custom.iter().flat_map(StoredCustomScene::files))
            .chain(self.three_d.iter().flat_map(StoredThreeDScene::files))
    }
}

/// One scene as the planner proposed it: the sentence it starts at (an
/// index into `sentences`), its image prompt, the cast members it shows
/// (indexes into the drafted cast), how its clip moves and the recurring
/// place it happens in (an index into the drafted places).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SceneDraft {
    pub first_sentence: usize,
    pub prompt: String,
    pub cast: Vec<usize>,
    pub motion: String,
    pub place: Option<usize>,
    /// What the scene is, by a [`SceneKind`]'s code; only an ad's plan
    /// reads it.
    pub kind: String,
    /// For a product shot or an end card: which of the product's images
    /// it shows, by its position from 0.
    pub product_image: Option<usize>,
    /// The world objects it shows (#338), from those the video picked.
    pub objects: Vec<WorldItemId>,
    /// The found media it shows instead of a drawing (#444), by its number
    /// from 1 in the pool the request listed; a number the pool does not
    /// hold makes a drawn scene.
    pub found: Option<usize>,
    /// Whether it shows a real event or a real person (#444).
    pub reconstruction: bool,
    /// Whether it continues the scene before (#446): the same moment, in
    /// the same place, with someone of the same cast.
    pub continues: bool,
    /// How it is shot (#605); empty when the planner said nothing.
    pub camera: SceneCamera,
    /// The composition it proposes (#474), as the answer wrote it: read
    /// only when the plan takes proposals ([`PlanDraft::composed`]), and
    /// one Bardo cannot show as written makes a drawn scene.
    pub composed: Option<serde_json::Value>,
    /// What it must show as a custom scene (#741), as the answer wrote it:
    /// read only when the plan takes proposals ([`PlanDraft::custom`]) and
    /// it proposes no composition. One that is empty or too long makes a
    /// drawn scene.
    pub custom: Option<String>,
    /// The relief map it proposes (#735): read only when the plan takes
    /// proposals ([`PlanDraft::maps`]) and it proposes nothing else.
    pub map: Option<PlannedMap>,
}

/// A whole plan as the planner proposed it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanDraft {
    pub cast: Vec<CastDraft>,
    pub places: Vec<PlaceDraft>,
    pub scenes: Vec<SceneDraft>,
    /// For an ad's plan: its product's images, which decide the kinds
    /// its scenes may be. `None` for every other plan, whose scenes are
    /// all drawn whatever the answer says.
    pub product: Option<ProductPictures>,
    /// The found media the request listed, numbered from 1 (#444): what a
    /// scene's `found` number shows; `None` for one the project no longer
    /// holds, whose scene is drawn. Empty for a plan asked without them,
    /// whose scenes are all drawn.
    pub found: Vec<Option<FoundShot>>,
    /// For a plan asked to propose composed scenes (#474): what their
    /// numbers, quotations and entries are read against. `None` for every
    /// other plan, whose answer makes no composed scene.
    pub composed: Option<PlannedCompositions>,
    /// Whether the plan was asked to propose custom scenes (#741): the
    /// answer of every other plan makes none, whatever it says.
    pub custom: bool,
    /// Whether the plan was asked to propose relief maps (#735): the answer
    /// of every other plan makes none, whatever it says.
    pub maps: bool,
}

/// A relief map as a plan's answer proposed it (#735): names, never
/// coordinates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlannedMap {
    pub centre: String,
    /// The country the centre is in or near, in the model's words.
    pub country: Option<String>,
    pub width_km: u32,
    /// What the map must show.
    pub subject: String,
    /// The one place of Bardo's own list the names mean, once it looked;
    /// a map without it makes a drawn scene.
    pub found: Option<MapCentre>,
}

/// What the compositions of a plan's answer are taken in with (#474).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedCompositions {
    /// The video's language: how its narration writes numbers.
    pub language: ContentLanguage,
    /// The confirmed dossier entries the request listed, numbered from 1;
    /// `None` for one that is gone or no longer confirmed.
    pub entries: Vec<Option<crate::PlannedEntry>>,
    /// The posed characters the request listed (#827), numbered from 1;
    /// `None` for one whose sheet is gone.
    pub characters: Vec<Option<crate::PlannedCharacter>>,
    /// The picture, in the video's look, of each of the world's places the
    /// video picked: what stands behind a character of a scene there.
    pub backdrops: Vec<(WorldItemId, ReferencePictureId)>,
}

/// The planner's answer has no usable scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the scene plan has no usable scene")]
pub struct NoScenes;

/// A scene plan that does not apply right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the plan has no scene {0}")]
pub struct NoSuchScene(pub usize);

/// Why a scene is not made a custom scene (#741).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CustomError {
    #[error("the plan has no scene {0}")]
    NoSuchScene(usize),
    /// It never was one, and nothing says what it must show.
    #[error("the scene has nothing to show as a custom scene")]
    NoSubject,
    /// A newer Bardo made it: nothing of it is edited.
    #[error("the scene was made by a newer Bardo")]
    Newer,
}

/// Why a scene is not made a 3D scene (#735).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ThreeDError {
    #[error("the plan has no scene {0}")]
    NoSuchScene(usize),
    /// A newer Bardo made it: nothing of it is edited.
    #[error("the scene was made by a newer Bardo")]
    Newer,
}

/// A scene cannot be made composed that way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ComposeError {
    #[error("the plan has no scene {0}")]
    NoSuchScene(usize),
    /// No composition was given and the scene kept none it can show.
    #[error("the scene has no composition")]
    NoComposition,
}

/// A narration that reads other text than a plan's scenes were written
/// over, so the plan cannot be fitted to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the narration reads other text than the scenes were planned on")]
pub struct OtherText;

/// The pictures a plan holds that were paid for: what a narration that no
/// longer fits the plan puts out of date.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaidPictures {
    /// Scene images, the new ones waiting for review and the cast's
    /// portraits.
    pub images: usize,
    /// Clips, the new ones waiting for review included, and the custom
    /// scenes whose page was paid for.
    pub clips: usize,
}

impl PaidPictures {
    pub fn is_empty(&self) -> bool {
        self.images == 0 && self.clips == 0
    }
}

/// The scenes of a video project, planned on its narration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePlan {
    pub id: ScenePlanId,
    pub project: VideoProjectId,
    pub owner: ProfileId,
    /// The narration the scenes are timed on.
    pub narration: NarrationId,
    /// The planner's generation; never changes.
    pub generation: Generation,
    scenes: Vec<Scene>,
    /// The recurring characters the scenes show (#246).
    cast: Vec<CastMember>,
    /// The recurring places the scenes happen in (#258).
    places: Vec<Place>,
    pub updated_at: SystemTime,
}

/// Every stored field of a scene plan, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePlanRecord {
    pub id: ScenePlanId,
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub narration: NarrationId,
    pub generation: Generation,
    pub scenes: Vec<Scene>,
    pub updated_at: SystemTime,
}

/// A usable scene of a draft: the sentence it starts at and what it shows.
struct PlannedStart {
    first: usize,
    prompt: ScenePrompt,
    cast: Vec<usize>,
    motion: Option<ScenePrompt>,
    place: Option<usize>,
    kind: String,
    product_image: Option<usize>,
    objects: Vec<WorldItemId>,
    found: Option<usize>,
    reconstruction: bool,
    continues: bool,
    camera: SceneCamera,
    composed: Option<serde_json::Value>,
    custom: Option<String>,
    map: Option<PlannedMap>,
}

/// What a scene of an ad's plan is, from what the planner asked for: a
/// kind Bardo does not know, or one the product's images do not allow, is
/// a drawn scene; only the `last` scene is the end card; and a composed
/// scene naming an image the product does not have shows its first.
fn planned_kind(
    kind: &str,
    image: Option<usize>,
    last: bool,
    pictures: &ProductPictures,
) -> (SceneKind, Option<ProductImageId>) {
    let kind = SceneKind::from_code(kind)
        .filter(|kind| pictures.allows(*kind))
        .unwrap_or_default();
    let kind = match kind {
        SceneKind::EndCard if !last && pictures.allows(SceneKind::ProductShot) => {
            SceneKind::ProductShot
        }
        SceneKind::EndCard if !last => SceneKind::Drawn,
        kind => kind,
    };
    let image = match kind {
        SceneKind::ProductShot | SceneKind::EndCard => image
            .and_then(|position| pictures.at(position))
            .or_else(|| pictures.first()),
        SceneKind::Drawn
        | SceneKind::ProductInUse
        | SceneKind::Found
        | SceneKind::Composed
        | SceneKind::Custom
        | SceneKind::ThreeD => None,
    };
    (kind, image)
}

/// The scenes that show the relief map their draft proposes: at most one in
/// five, and never two in a row. One whose place was not found, or that
/// `shows_other`, shows none.
fn mapped_scenes(
    starts: &[PlannedStart],
    maps: bool,
    shows_other: impl Fn(&PlannedStart) -> bool,
) -> Vec<usize> {
    let most = match maps {
        true => (starts.len() / 5).max(1),
        false => 0,
    };
    let mut mapped: Vec<usize> = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let found = start.map.as_ref().is_some_and(|map| map.found.is_some());
        let follows = index > 0 && mapped.last() == Some(&(index - 1));
        if mapped.len() < most && found && !follows && !shows_other(start) {
            mapped.push(index);
        }
    }
    mapped
}

impl ScenePlan {
    /// The plan the planner proposed, made to fit the narration: scenes in
    /// the order of their first sentence, one per sentence at most, the
    /// first starting at the narration's start and each running until the
    /// next starts, so together they cover all of it. Drafts with a
    /// sentence the narration does not have or an unusable prompt are
    /// dropped. Cast members without a name or a usable description, past
    /// `MAX_CAST`, or shown in no scene are dropped too, and each scene
    /// keeps the members it names that are left, each once. Places follow
    /// the same rule, up to `MAX_PLACES`.
    pub fn from_draft(
        generation: Generation,
        narration: &Narration,
        draft: PlanDraft,
        now: SystemTime,
    ) -> Result<Self, NoScenes> {
        let PlanDraft {
            cast,
            places,
            scenes: mut drafts,
            product,
            found,
            composed,
            custom,
            maps,
        } = draft;
        // Nor are any of an ad's custom or in 3D (ADR-0066, ADR-0067).
        let custom = custom && product.is_none();
        let maps = maps && product.is_none();
        // An ad's scenes are never composed by its planner (ADR-0057).
        let composed = composed.filter(|_| product.is_none());
        let sentences = sentences(narration);
        drafts.sort_by_key(|draft| draft.first_sentence);
        let mut starts: Vec<PlannedStart> = Vec::new();
        for draft in drafts {
            let Ok(prompt) = ScenePrompt::new(&draft.prompt) else {
                continue;
            };
            let taken = starts
                .last()
                .is_some_and(|start| start.first == draft.first_sentence);
            if draft.first_sentence < sentences.len() && !taken {
                starts.push(PlannedStart {
                    first: draft.first_sentence,
                    prompt,
                    cast: draft.cast,
                    motion: ScenePrompt::new(&draft.motion).ok(),
                    place: draft.place,
                    kind: draft.kind,
                    product_image: draft.product_image,
                    objects: draft.objects,
                    found: draft.found,
                    reconstruction: draft.reconstruction,
                    continues: draft.continues,
                    camera: draft.camera,
                    composed: draft.composed,
                    custom: draft.custom,
                    map: draft.map,
                });
            }
        }
        // The usable members, by their drafted index.
        let mut usable: Vec<(usize, CastMember)> = cast
            .iter()
            .enumerate()
            .filter_map(|(index, draft)| Some((index, CastMember::planned(draft)?)))
            .collect();
        // Each scene keeps at most three recurring objects, in the order
        // it lists them (#361), so an object only a cut-off slot shows
        // takes no room in the plan. (A scene holds as many people as the
        // plan, and the picked characters among them go first below.)
        for start in &mut starts {
            let mut objects = 0;
            start.cast.retain(|drafted| {
                let object = usable
                    .iter()
                    .any(|(index, member)| index == drafted && member.kind == CastKind::Object);
                objects += usize::from(object);
                !object || objects <= MAX_SCENE_PROPS
            });
        }
        usable.retain(|(index, _)| starts.iter().any(|start| start.cast.contains(index)));
        // People come first, then the recurring objects (#361), each kind
        // cut to its own limit. The characters the video picked stay
        // before any extra.
        usable.sort_by_key(|(_, member)| (member.kind, member.character.is_none()));
        let mut counted = [0; CastKind::ALL.len()];
        usable.retain(|(_, member)| {
            let count = &mut counted[member.kind as usize];
            *count += 1;
            *count <= member.kind.max_planned()
        });
        // The usable places, likewise.
        let mut somewhere: Vec<(usize, Place)> = places
            .iter()
            .enumerate()
            .filter_map(|(index, draft)| Some((index, Place::planned(draft)?)))
            .collect();
        somewhere.retain(|(index, _)| starts.iter().any(|start| start.place == Some(*index)));
        // Past the limit, the world's places the video picked stay, then
        // the places with the most scenes, and a scene of another keeps its
        // description in its own prompt.
        let mut crowded: Vec<usize> = somewhere.iter().map(|(index, _)| *index).collect();
        crowded.sort_by_key(|index| {
            let picked = somewhere
                .iter()
                .any(|(at, place)| at == index && place.item.is_some());
            (
                !picked,
                std::cmp::Reverse(
                    starts
                        .iter()
                        .filter(|start| start.place == Some(*index))
                        .count(),
                ),
            )
        });
        crowded.truncate(MAX_PLACES);
        let (somewhere, dropped): (Vec<_>, Vec<_>) = somewhere
            .into_iter()
            .partition(|(index, _)| crowded.contains(index));
        for start in &mut starts {
            let described = dropped
                .iter()
                .find(|(index, _)| start.place == Some(*index))
                .and_then(|(_, place)| {
                    ScenePrompt::new(&format!("{} {}", start.prompt.as_str(), place.setting())).ok()
                });
            if let Some(prompt) = described {
                start.prompt = prompt;
            }
        }
        for start in &mut starts {
            let mut kept: Vec<usize> = Vec::new();
            let mut counted = [0; CastKind::ALL.len()];
            for drafted in &start.cast {
                if let Some(at) = usable.iter().position(|(index, _)| index == drafted)
                    && !kept.contains(&at)
                {
                    let kind = usable[at].1.kind;
                    counted[kind as usize] += 1;
                    if counted[kind as usize] <= kind.max_in_scene() {
                        kept.push(at);
                    }
                }
            }
            start.cast = kept;
            start.place = start
                .place
                .and_then(|drafted| somewhere.iter().position(|(index, _)| *index == drafted));
        }
        // The opening sentences belong to the first scene.
        match starts.first_mut() {
            Some(start) => start.first = 0,
            None => return Err(NoScenes),
        }
        let mapped = mapped_scenes(&starts, maps, |start| {
            (start.composed.is_some() && composed.is_some()) || (start.custom.is_some() && custom)
        });
        let text = narration.text.as_str();
        let end = narration
            .duration
            .max(sentences.last().map_or(Duration::ZERO, |s| s.end));
        let scenes = starts
            .iter()
            .enumerate()
            .map(|(index, start)| {
                let next = starts.get(index + 1).map(|next| next.first);
                let last = &sentences[next.unwrap_or(sentences.len()) - 1];
                let (kind, product_image) = match &product {
                    Some(pictures) => planned_kind(
                        &start.kind,
                        start.product_image,
                        index + 1 == starts.len(),
                        pictures,
                    ),
                    None => (SceneKind::Drawn, None),
                };
                let scene = Scene::planned(
                    if index == 0 {
                        Duration::ZERO
                    } else {
                        sentences[start.first].start
                    },
                    next.map_or(end, |next| sentences[next].start),
                    text[sentences[start.first].text.start..last.text.end].to_owned(),
                    start.prompt.clone(),
                )
                .with_cast(start.cast.clone())
                .with_planned_motion(start.motion.clone())
                .with_place(start.place)
                .with_objects(match kind {
                    SceneKind::Drawn | SceneKind::ProductInUse => start.objects.clone(),
                    _ => Vec::new(),
                })
                .with_kind(kind, product_image, None);
                // A found scene (#444) of a plan that is no ad's, by its
                // number in the pool; a number the pool does not hold is a
                // drawn scene, as an unknown kind is (ADR-0040 point 4).
                let shown = match product {
                    Some(_) => None,
                    None => start
                        .found
                        .and_then(|number| number.checked_sub(1))
                        .and_then(|at| found.get(at))
                        .cloned()
                        .flatten(),
                };
                let scene = scene
                    .with_found_marks(true, start.reconstruction)
                    .with_follow_on(false, false, start.continues && index > 0)
                    .with_camera(start.camera.clone());
                let mut scene = match shown {
                    Some(shot) => {
                        let mut scene = scene.with_found(Some(shot));
                        scene.kind = SceneKind::Found;
                        scene
                    }
                    None => scene,
                };
                // A composition Bardo can show as written makes it a
                // composed scene (#474), which keeps its prompt and found
                // media for when it turns back.
                let proposal = start.composed.as_ref().zip(composed.as_ref());
                if let Some(composition) = proposal.and_then(|(answer, with)| {
                    let words = SceneWords::of(text, &narration.words, scene.start, scene.end);
                    let place = start.place.and_then(|place| somewhere[place].1.item);
                    let source = crate::PlannedSource {
                        narration: &scene.text,
                        words: &words,
                        language: with.language,
                        entries: &with.entries,
                        characters: &with.characters,
                        backdrop: with
                            .backdrops
                            .iter()
                            .find(|(item, _)| Some(*item) == place)
                            .map(|(_, picture)| *picture),
                    };
                    crate::planned_composition(answer, source).ok()
                }) {
                    scene.kind = SceneKind::Composed;
                    scene.composition = Some(StoredComposition::of(composition));
                    scene.composition_proposed = true;
                }
                // What a page must show, *To write* (#741): the plan wrote
                // no page and paid for none. A design comes first.
                let subject = start
                    .custom
                    .as_deref()
                    .filter(|_| custom && start.composed.is_none())
                    .and_then(|subject| SceneSubject::new(subject).ok());
                if let Some(subject) = subject {
                    scene.kind = SceneKind::Custom;
                    scene.custom = Some(StoredCustomScene::of(CustomScene::proposed(&subject)));
                }
                // A relief map, *To set up* (#735): nothing is fetched.
                let map = start.map.as_ref().filter(|_| mapped.contains(&index));
                if let Some((map, centre)) = map.and_then(|map| Some((map, map.found.clone()?)))
                    && scene.kind == SceneKind::Drawn
                {
                    let relief = ReliefMap::around(centre, map.width_km);
                    scene.kind = SceneKind::ThreeD;
                    scene.three_d = Some(StoredThreeDScene::of(ThreeDScene::proposed(
                        relief,
                        &map.subject,
                    )));
                }
                scene
            })
            .collect();
        Ok(Self {
            id: ScenePlanId::new(),
            project: generation.project,
            owner: generation.owner,
            narration: narration.id,
            generation,
            scenes,
            cast: usable.into_iter().map(|(_, member)| member).collect(),
            places: somewhere.into_iter().map(|(_, place)| place).collect(),
            updated_at: now,
        })
    }

    /// [`ScenePlan::from_draft`] for a plan without recurring places.
    pub fn from_drafts(
        generation: Generation,
        narration: &Narration,
        cast: Vec<CastDraft>,
        drafts: Vec<SceneDraft>,
        now: SystemTime,
    ) -> Result<Self, NoScenes> {
        Self::from_draft(
            generation,
            narration,
            PlanDraft {
                cast,
                places: Vec::new(),
                scenes: drafts,
                product: None,
                found: Vec::new(),
                composed: None,
                custom: false,
                maps: false,
            },
            now,
        )
    }

    pub fn restore(record: ScenePlanRecord) -> Self {
        Self {
            id: record.id,
            project: record.project,
            owner: record.owner,
            narration: record.narration,
            generation: record.generation,
            scenes: record.scenes,
            cast: Vec::new(),
            places: Vec::new(),
            updated_at: record.updated_at,
        }
    }

    /// The plan with its cast, as an adapter rebuilds it.
    pub fn with_cast(mut self, cast: Vec<CastMember>) -> Self {
        self.cast = cast;
        self
    }

    /// The plan with its places, as an adapter rebuilds it.
    pub fn with_places(mut self, places: Vec<Place>) -> Self {
        self.places = places;
        self
    }

    /// The recurring places the scenes happen in.
    pub fn places(&self) -> &[Place] {
        &self.places
    }

    pub fn place(&self, index: usize) -> Result<&Place, NoSuchPlace> {
        self.places.get(index).ok_or(NoSuchPlace(index))
    }

    /// The place at `index`, to change; the plan's time moves to `now`.
    pub fn place_mut(&mut self, index: usize, now: SystemTime) -> Result<&mut Place, NoSuchPlace> {
        let place = self.places.get_mut(index).ok_or(NoSuchPlace(index))?;
        self.updated_at = now;
        Ok(place)
    }

    /// The place scene `index` is drawn in, by its index in the places:
    /// the one it was planned in, and once the user edited its prompt,
    /// only while the prompt still names it, so writing a scene somewhere
    /// else takes the place out of its image.
    pub fn scene_place(&self, index: usize) -> Option<usize> {
        let scene = self.scenes.get(index)?;
        // A picture composed from a product image, or a found one (#444),
        // happens in no place of the plan.
        if scene.is_undrawn() {
            return None;
        }
        let place = self.places.get(scene.place?)?;
        let named = || names(scene.prompt.as_str(), place.called());
        (!scene.is_edited() || named()).then_some(scene.place?)
    }

    /// The other scenes whose images go with scene `index`'s image
    /// request, so the video holds together from scene to scene, with what
    /// each one is to it. Only scenes that have an image count, never the
    /// scene itself:
    ///
    /// - the first other scene of the same place, as the place;
    /// - the scene right before it, when it is in the same place, as what
    ///   it continues from (alone when it is also the first of the place);
    /// - for a scene whose place has no image yet, or with no place: the
    ///   video's first other image, for its look only.
    ///
    /// An image shows a place only when it was drawn from the place as it
    /// is described now: once the user describes a place again, the images
    /// of how it was no longer hold the next ones to it. And only images
    /// drawn in the video's `style` count (#259): one drawn in another
    /// look would pull this scene back to it (see [`ScenePlan::shot_in`]).
    pub fn reference_shots(&self, index: usize, style: &VideoLook) -> Vec<(usize, OtherShot)> {
        let in_style = |other: usize| self.shot_in(other, style);
        let drawn = |other: usize| other != index && in_style(other).is_some();
        if index >= self.scenes.len() {
            return Vec::new();
        }
        let place = self.scene_place(index);
        let setting = place
            .and_then(|place| self.places.get(place))
            .map(Place::setting);
        let same_place = |other: usize| {
            place.is_some()
                && other != index
                && self.scene_place(other) == place
                && in_style(other).is_some_and(|image| {
                    setting
                        .as_deref()
                        .is_some_and(|setting| image.generation.prompt.contains(setting))
                })
        };
        // An image drawn with a found neighbour's look line (#444) is no
        // reference for the others, as a place, a shot to continue from or
        // a look: the neighbour's look does not spread.
        let own_look = |other: usize| {
            self.shot_in(other, style)
                .is_some_and(|image| !image.generation.prompt.contains(NEIGHBOUR_LOOK_LEAD))
        };
        // A composed or found scene is no shot to continue from: the one
        // before it is.
        let before = (0..index)
            .rev()
            .find(|&before| !self.scenes[before].is_undrawn())
            .filter(|&before| same_place(before) && own_look(before))
            .map(|before| (before, OtherShot::Before));
        let anchor = (0..self.scenes.len())
            .find(|&other| same_place(other) && own_look(other))
            .filter(|&anchor| before.is_none_or(|(before, _)| before != anchor))
            .map(|anchor| (anchor, OtherShot::SamePlace));
        if anchor.is_some() || before.is_some() {
            return anchor.into_iter().chain(before).collect();
        }
        (0..self.scenes.len())
            .find(|&other| drawn(other) && own_look(other))
            .map(|look| (look, OtherShot::Look))
            .into_iter()
            .collect()
    }

    /// Scene `index`'s image as other scenes drawn in `style` see it: the
    /// image it uses when that was drawn in the style, else the one that
    /// waits for review when that was. A video drawn again in a new style
    /// has every new image waiting beside one of the old look, and those
    /// new images are what hold it together from scene to scene until the
    /// user accepts them. The same goes for an image that shows a person
    /// as an older portrait did, or without one (#269): beside the portrait
    /// it would pull the next image back to the face being replaced.
    pub fn shot_in(&self, index: usize, style: &VideoLook) -> Option<&SceneImage> {
        // A composed scene shows a product image and a found one found
        // media (#444), never a drawing: whatever drawn image it still
        // holds is no reference for another scene.
        let scene = self.scenes.get(index).filter(|scene| !scene.is_undrawn())?;
        let fits = |image: &SceneImage, portraits: Option<&PortraitsUsed>| {
            style.drew(&image.generation.prompt)
                && !self.shows_old_portrait(index, image, portraits)
        };
        scene
            .image
            .as_ref()
            .filter(|image| fits(image, scene.image_portraits.as_ref()))
            .or_else(|| {
                scene
                    .pending
                    .as_ref()
                    .filter(|image| fits(image, scene.pending_portraits.as_ref()))
            })
    }

    /// The recurring characters the scenes show.
    pub fn cast(&self) -> &[CastMember] {
        &self.cast
    }

    pub fn cast_member(&self, index: usize) -> Result<&CastMember, NoSuchCastMember> {
        self.cast.get(index).ok_or(NoSuchCastMember(index))
    }

    /// The cast member at `index`, to change; the plan's time moves to
    /// `now`.
    pub fn cast_mut(
        &mut self,
        index: usize,
        now: SystemTime,
    ) -> Result<&mut CastMember, NoSuchCastMember> {
        let member = self.cast.get_mut(index).ok_or(NoSuchCastMember(index))?;
        self.updated_at = now;
        Ok(member)
    }

    /// The cast members scene `index` is drawn with, by their index in
    /// the cast: the ones it shows, and once the user edited its prompt,
    /// only those the prompt still names, so writing a person out of a
    /// scene takes them out of its image.
    ///
    /// The people come first and the recurring objects after them (#361),
    /// each in the scene's order: their pictures go with the image request
    /// in this order.
    pub fn scene_cast(&self, index: usize) -> Vec<usize> {
        let drawn = self.scenes.get(index).filter(|scene| !scene.is_undrawn());
        let mut members: Vec<usize> = drawn.map_or_else(Vec::new, |scene| {
            let prompt = scene.prompt.as_str().to_lowercase();
            scene
                .cast
                .iter()
                .copied()
                .filter(|&member| {
                    self.cast.get(member).is_some_and(|cast| {
                        !scene.is_edited() || prompt.contains(&cast.called().to_lowercase())
                    })
                })
                .collect()
        });
        members.sort_by_key(|&member| self.cast[member].kind);
        members
    }

    /// Cast members without a portrait in the video's `style` that drawing
    /// `scenes` would draw first, each once: the ones with none, and the
    /// ones whose portrait was drawn in another style. One the user chose
    /// to draw from the description alone gets none.
    pub fn missing_portraits(&self, scenes: &[usize], style: &VideoLook) -> Vec<usize> {
        let mut missing: Vec<usize> = Vec::new();
        for &scene in scenes {
            for member in self.scene_cast(scene) {
                let cast = &self.cast[member];
                if !cast.described_only
                    && cast.portrait_in(style).is_none()
                    && !missing.contains(&member)
                {
                    missing.push(member);
                }
            }
        }
        missing
    }

    /// Takes the "no portrait" failure off the scenes that no longer wait
    /// for one in `style`: everyone they show has a portrait now, or is
    /// drawn from the description by the user's choice. Returns the scenes
    /// it changed, to save. A scene that has an image goes back to it, and
    /// one without is to draw.
    pub fn settle_portrait_waits(&mut self, style: &VideoLook) -> Vec<usize> {
        let settled: Vec<usize> = (0..self.scenes.len())
            .filter(|&index| {
                self.scenes[index].failure == Some(JobFailureKind::PortraitMissing)
                    && self.missing_portraits(&[index], style).is_empty()
            })
            .collect();
        for &index in &settled {
            self.scenes[index].failure = None;
        }
        settled
    }

    /// Whether `image` of scene `index`, drawn with `portraits`, shows
    /// someone other than as their portrait shows them now: it was drawn
    /// with an older portrait of theirs, or without one. A person drawn
    /// from the description alone by the user's choice has no portrait to
    /// match. A person the record does not list was not in the image when
    /// it was drawn (the prompt had them written out), so it does not show
    /// their portrait either. For an image from before portraits were
    /// recorded, a portrait drawn after it tells, and so does having none
    /// now: the image cannot show the one that will be drawn.
    fn shows_old_portrait(
        &self,
        index: usize,
        image: &SceneImage,
        portraits: Option<&PortraitsUsed>,
    ) -> bool {
        self.scene_cast(index).into_iter().any(|member| {
            let cast = &self.cast[member];
            if cast.described_only {
                return false;
            }
            let current = cast.portrait.as_ref();
            match portraits {
                Some(portraits) => portraits
                    .iter()
                    .find(|(drawn, _)| *drawn == member)
                    .is_none_or(|(_, used)| {
                        used.is_none() || *used != current.map(|portrait| portrait.generation.id)
                    }),
                None => current.is_none_or(|portrait| {
                    portrait.generation.generated_at > image.generation.generated_at
                }),
            }
        })
    }

    /// The scenes whose image shows a person as an older portrait of
    /// theirs did, or was drawn without their portrait (#269): they stay
    /// as they are until the user draws them again. One with a new image
    /// waiting for review that matches the portraits is not counted: it
    /// was drawn again already.
    pub fn with_old_portraits(&self) -> Vec<usize> {
        self.scenes
            .iter()
            .enumerate()
            .filter(|(index, scene)| {
                let old = |image: &SceneImage, portraits: Option<&PortraitsUsed>| {
                    self.shows_old_portrait(*index, image, portraits)
                };
                // A composed or found scene does not show the drawing it
                // holds.
                !scene.is_undrawn()
                    && scene
                        .image
                        .as_ref()
                        .is_some_and(|image| old(image, scene.image_portraits.as_ref()))
                    && !scene
                        .pending
                        .as_ref()
                        .is_some_and(|image| !old(image, scene.pending_portraits.as_ref()))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The scenes whose image was drawn in another style than `style`,
    /// the video's: they stay as they are until the user draws them again.
    /// One with a new image in `style` waiting for review is not counted:
    /// it was drawn again already.
    pub fn in_another_style(&self, style: &VideoLook) -> Vec<usize> {
        let drew = |image: &SceneImage| style.drew(&image.generation.prompt);
        self.scenes
            .iter()
            .enumerate()
            .filter(|(_, scene)| {
                // A composed or found scene does not show the drawing it
                // holds.
                !scene.is_undrawn()
                    && scene.image.as_ref().is_some_and(|image| !drew(image))
                    && !scene.pending.as_ref().is_some_and(drew)
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The scenes drawn with cast member `member`.
    pub fn scenes_with(&self, member: usize) -> Vec<usize> {
        (0..self.scenes.len())
            .filter(|&index| self.scene_cast(index).contains(&member))
            .collect()
    }

    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    /// The picture that stands for the video wherever it is listed (its
    /// miniature, docs/spec/interface-styles.md *Miniatures*): that of
    /// the first scene that has one ([`Scene::miniature`]).
    pub fn miniature(&self) -> Option<(&str, Option<Duration>)> {
        self.scenes.iter().find_map(Scene::miniature)
    }

    pub fn scene(&self, index: usize) -> Result<&Scene, NoSuchScene> {
        self.scenes.get(index).ok_or(NoSuchScene(index))
    }

    /// The scene at `index`, to change; the plan's time moves to `now`.
    pub fn scene_mut(&mut self, index: usize, now: SystemTime) -> Result<&mut Scene, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        self.updated_at = now;
        Ok(scene)
    }

    /// Whether the narration was generated again after this plan, so the
    /// scenes' times no longer match what is heard.
    pub fn is_stale(&self, narration: Option<&Narration>) -> bool {
        narration.is_none_or(|narration| narration.id != self.narration)
    }

    /// Where each scene's words start in `text` (byte offsets), when the
    /// scenes' words, in order, are all of `text` (nothing before, between
    /// or after them but white space) and every scene with words starts a
    /// sentence of `text`, as planned scenes do, by the cut of today or the
    /// one a plan may be from (#1050). `None` when `text` reads
    /// anything else, or breaks into sentences elsewhere.
    fn scene_offsets(&self, text: &str) -> Option<Vec<usize>> {
        let words = spoken_words(text);
        let sentences: BTreeSet<usize> = sentence_spans(text, &words)
            .iter()
            .chain(&spans_at_every_stop(text, &words))
            .map(|span| words[span.start].start)
            .collect();
        let mut offsets = Vec::with_capacity(self.scenes.len());
        let mut cursor = 0;
        for scene in &self.scenes {
            let rest = &text[cursor..];
            let at = cursor + (rest.len() - rest.trim_start().len());
            if !text[at..].starts_with(scene.text.as_str()) {
                return None;
            }
            if !scene.text.is_empty() && !sentences.contains(&at) {
                return None;
            }
            offsets.push(at);
            cursor = at + scene.text.len();
        }
        text[cursor..].trim().is_empty().then_some(offsets)
    }

    /// Whether `text` is what the scenes were written over: a narration
    /// that reads it can take this plan with [`ScenePlan::fitted_to`].
    pub fn reads(&self, text: &str) -> bool {
        self.scene_offsets(text).is_some()
    }

    /// The plan fitted to `narration`, a new reading of the text it was
    /// made for: every scene keeps its words, prompts, people, place,
    /// images and clips, and only when it starts and ends is read again
    /// from the new word timings, the way [`ScenePlan::from_draft`] times
    /// a new plan (the first scene from the start, each until the next
    /// starts, the last to the narration's end). It is the same plan, by
    /// its id, on the new narration. A narration that reads other text
    /// does not fit: those scenes are planned again.
    pub fn fitted_to(&self, narration: &Narration, now: SystemTime) -> Result<Self, OtherText> {
        if narration.id == self.narration {
            return Ok(self.clone());
        }
        let offsets = self
            .scene_offsets(narration.text.as_str())
            .ok_or(OtherText)?;
        let words = narration.words.as_slice();
        let end = narration
            .duration
            .max(words.last().map_or(Duration::ZERO, |word| word.end));
        let mut starts: Vec<Duration> = Vec::with_capacity(offsets.len());
        for (index, (scene, offset)) in self.scenes.iter().zip(&offsets).enumerate() {
            let word = words.get(words.partition_point(|word| word.text.start < *offset));
            let start = match word {
                _ if index == 0 => Duration::ZERO,
                // A scene with words starts at a word; one without (a
                // version's scene whose sentences were all dropped) where
                // the next words are said.
                Some(word) if scene.text.is_empty() || word.text.start == *offset => {
                    word.start.min(end)
                }
                None if scene.text.is_empty() => end,
                _ => return Err(OtherText),
            };
            starts.push(start.max(starts.last().copied().unwrap_or(Duration::ZERO)));
        }
        let scenes = self
            .scenes
            .iter()
            .enumerate()
            .map(|(index, scene)| Scene {
                start: starts[index],
                end: starts
                    .get(index + 1)
                    .copied()
                    .unwrap_or(end)
                    .max(starts[index]),
                ..scene.clone()
            })
            .collect();
        Ok(Self {
            narration: narration.id,
            scenes,
            updated_at: now,
            ..self.clone()
        })
    }

    /// The images and clips the plan holds.
    pub fn paid_pictures(&self) -> PaidPictures {
        let portraits = self
            .cast
            .iter()
            .filter(|member| member.portrait.is_some())
            .count();
        let count = |held: fn(&Scene) -> usize| self.scenes.iter().map(held).sum::<usize>();
        PaidPictures {
            images: portraits
                + count(|scene| {
                    usize::from(scene.image.is_some()) + usize::from(scene.pending.is_some())
                }),
            clips: count(|scene| {
                usize::from(scene.clip.is_some()) + usize::from(scene.pending_clip.is_some())
            }) + self.paid_custom_scenes(),
        }
    }

    /// Scenes without an image, which a new image job draws. A composed
    /// scene is never drawn.
    pub fn missing_images(&self) -> Vec<usize> {
        (0..self.scenes.len())
            .filter(|&index| self.scenes[index].needs_drawing())
            .collect()
    }

    /// The end card (#281): the last scene, when it is of that kind.
    pub fn end_card(&self) -> Option<usize> {
        let last = self.scenes.len().checked_sub(1)?;
        self.scenes[last].is_end_card().then_some(last)
    }

    /// Makes `card` the design the plan's end card shows. Returns the
    /// card's index when that changed: its picture is then out of date
    /// and is composed again, for free.
    pub fn set_end_card(&mut self, card: String, now: SystemTime) -> Option<usize> {
        let index = self.end_card()?;
        if !self.scenes[index].set_card(card) {
            return None;
        }
        self.updated_at = now;
        Some(index)
    }

    /// Composed scenes that wait for their picture in `aspect`, which
    /// Bardo makes for free; `images` are the product's as they are now
    /// ([`Scene::needs_shot`]).
    pub fn missing_shots(&self, aspect: AspectRatio, images: &[ProductImage]) -> Vec<usize> {
        (0..self.scenes.len())
            .filter(|&index| self.scenes[index].needs_shot(aspect, images))
            .collect()
    }

    /// Makes scene `index` of an ad's plan a scene of `kind`, within what
    /// the product's `pictures` allow; a composed scene shows `image`,
    /// else the image it showed before, else the product's first. The
    /// drawn image and the clip of a scene that becomes composed are kept
    /// unused, so going back costs nothing.
    pub fn set_scene_kind(
        &mut self,
        index: usize,
        kind: SceneKind,
        image: Option<ProductImageId>,
        pictures: &ProductPictures,
        now: SystemTime,
    ) -> Result<KindChange, SceneKindError> {
        let last = index + 1 == self.scenes.len();
        let scene = self
            .scenes
            .get_mut(index)
            .ok_or(SceneKindError::NoSuchScene(index))?;
        if !pictures.allows(kind) {
            return Err(SceneKindError::NotAllowed(kind));
        }
        if kind == SceneKind::EndCard && !last {
            return Err(SceneKindError::NotLast);
        }
        let image = match kind {
            SceneKind::ProductShot | SceneKind::EndCard => match image {
                Some(image) if !pictures.has(image) => return Err(SceneKindError::NoSuchImage),
                Some(image) => Some(image),
                None => scene
                    .product_image
                    .filter(|image| pictures.has(*image))
                    .or_else(|| pictures.first()),
            },
            SceneKind::Drawn
            | SceneKind::ProductInUse
            | SceneKind::Found
            | SceneKind::Composed
            | SceneKind::Custom
            | SceneKind::ThreeD => None,
        };
        if scene.kind == kind && scene.product_image == image {
            return Ok(KindChange::Same);
        }
        scene.kind = kind;
        scene.product_image = image;
        // A failure was about making the picture it showed before: a
        // drawing that failed, or a picture that could not be composed.
        scene.failure = None;
        self.updated_at = now;
        Ok(match scene.shows_composed_shot() {
            true => KindChange::Compose,
            false => KindChange::Drawn {
                // The product in use needs an image drawn with the
                // product (#279).
                needs_image: scene.needs_drawing(),
                dropped: scene.shot.take(),
            },
        })
    }

    /// Makes the product shot of scene `index` look as `look` says.
    /// Returns whether it changed: a changed look is composed again, for
    /// free. Only a composed scene has a look to change.
    pub fn set_shot_look(
        &mut self,
        index: usize,
        look: ShotLook,
        now: SystemTime,
    ) -> Result<bool, SceneKindError> {
        let scene = self
            .scenes
            .get_mut(index)
            .ok_or(SceneKindError::NoSuchScene(index))?;
        if !scene.shows_composed_shot() {
            return Err(SceneKindError::NotComposed);
        }
        if scene.look == look {
            return Ok(false);
        }
        scene.look = look;
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// Makes scene `index` a found scene showing `shot` (#444). Picking the
    /// media it showed before keeps its in point. Its drawn image and clip
    /// stay, unused, so turning it back costs nothing. Returns whether it
    /// changed.
    pub fn set_scene_found(
        &mut self,
        index: usize,
        shot: FoundShot,
        now: SystemTime,
    ) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        let shot = match &scene.found {
            Some(kept) if kept.asset == shot.asset => {
                let in_point = kept.in_point;
                FoundShot {
                    stretch: kept.stretch,
                    ..shot
                }
                .with_in_point(in_point)
            }
            _ => shot,
        };
        if scene.kind == SceneKind::Found && scene.found.as_ref() == Some(&shot) {
            return Ok(false);
        }
        scene.kind = SceneKind::Found;
        scene.found = Some(shot);
        // A failure was about the drawing it showed before.
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// Makes found, composed, custom or 3D scene `index` drawn again (#444,
    /// #472, #741, #735): it goes back to the drawing it had, and keeps its found
    /// media, its composition or its page, with their clips, for when it
    /// turns back. Returns whether it changed; a scene of another kind
    /// stays as it is.
    pub fn set_scene_drawn(&mut self, index: usize, now: SystemTime) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if !matches!(
            scene.kind,
            SceneKind::Found | SceneKind::Composed | SceneKind::Custom | SceneKind::ThreeD
        ) {
            return Ok(false);
        }
        scene.kind = SceneKind::Drawn;
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// When the first scene that writes text of its own over the picture
    /// starts, composed by Bardo, made as a page or a 3D scene with names
    /// (#863): an opening line
    /// would fall over that text.
    pub fn first_text_at(&self) -> Option<Duration> {
        self.scenes
            .iter()
            .find(|scene| {
                scene.is_composed_scene()
                    || scene.is_custom_scene()
                    || (scene.is_three_d_scene()
                        && scene.three_d_scene().is_some_and(ThreeDScene::writes_names))
            })
            .map(|scene| scene.start)
    }

    /// How many composed scenes someone made or edited by hand (#474):
    /// what planning the scenes again asks about besides their files.
    pub fn composed_by_hand(&self) -> usize {
        self.scenes
            .iter()
            .filter(|scene| scene.is_composed_by_hand())
            .count()
    }

    /// Makes scene `index` a composed scene (#472), of any plan, an ad's
    /// included: by hand, a path of its own, since an ad's planner is never
    /// offered the kind. It shows `composition`, or with `None` the last
    /// composition it kept while it was another kind. Its drawing, clips,
    /// found media and product shot stay, unused, so turning it back costs
    /// nothing. Returns whether it changed: its clip is then made again,
    /// for free, if its fingerprint moved. A composition given is one its
    /// form saved: the marks of a version's copy are cleared.
    pub fn set_scene_composed(
        &mut self,
        index: usize,
        composition: Option<Composition>,
        now: SystemTime,
    ) -> Result<bool, ComposeError> {
        let scene = self
            .scenes
            .get_mut(index)
            .ok_or(ComposeError::NoSuchScene(index))?;
        // A kept composition may be one this Bardo cannot read: it is
        // shown as kept, with the clip it has, and offers nothing to edit.
        let saved = composition.is_some();
        let stored = match composition {
            Some(composition) => StoredComposition::of(composition),
            None => scene
                .composition
                .clone()
                .ok_or(ComposeError::NoComposition)?,
        };
        // Saved from its form: what a version's copy asked to look at was
        // looked at (#473).
        let marks = match saved {
            true => ComposedMarks::default(),
            false => scene.composed_marks,
        };
        if scene.kind == SceneKind::Composed
            && scene.composition.as_ref() == Some(&stored)
            && scene.composed_marks == marks
        {
            return Ok(false);
        }
        // The planner's composition stays the planner's while the form saves
        // it as it was (#474).
        scene.composition_proposed &= scene.composition.as_ref() == Some(&stored);
        scene.kind = SceneKind::Composed;
        scene.composition = Some(stored);
        scene.composed_marks = marks;
        // A failure was about the picture it showed before.
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// Makes scene `index` a custom scene (#741) that must show `subject`,
    /// or with `None` turns it back into the one it was, page and clip
    /// included. What it was before stays on it, unused, and is what it
    /// goes back to. Returns whether it changed.
    pub fn set_scene_custom(
        &mut self,
        index: usize,
        subject: Option<&SceneSubject>,
        now: SystemTime,
    ) -> Result<bool, CustomError> {
        let scene = self
            .scenes
            .get_mut(index)
            .ok_or(CustomError::NoSuchScene(index))?;
        let before = (scene.kind, scene.custom.clone());
        let former = scene.kind;
        match (&mut scene.custom, subject) {
            (Some(StoredCustomScene::Newer { .. }), Some(_)) => return Err(CustomError::Newer),
            (Some(stored), subject) => {
                if let Some(custom) = stored.scene_mut() {
                    if let Some(subject) = subject {
                        custom.set_subject(subject);
                    }
                    custom.came_from(former);
                }
            }
            (None, Some(subject)) => {
                scene.custom = Some(StoredCustomScene::of(CustomScene::new(subject, former)));
            }
            (None, None) => return Err(CustomError::NoSubject),
        }
        scene.kind = SceneKind::Custom;
        if before == (scene.kind, scene.custom.clone()) {
            return Ok(false);
        }
        // A failure was about the picture it showed before.
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// Turns custom scene `index` back into what it was before: its former
    /// kind while what that kind shows is still there, else drawn. Returns
    /// whether it changed.
    pub fn leave_custom(&mut self, index: usize, now: SystemTime) -> Result<bool, NoSuchScene> {
        let last = index + 1 == self.scenes.len();
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.kind != SceneKind::Custom {
            return Ok(false);
        }
        let former = scene
            .custom_scene()
            .map_or(SceneKind::Drawn, CustomScene::former);
        scene.kind = match former {
            SceneKind::Found if scene.found.is_none() => SceneKind::Drawn,
            SceneKind::Composed if scene.composition.is_none() => SceneKind::Drawn,
            SceneKind::EndCard if !last => SceneKind::Drawn,
            former => former,
        };
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// Makes scene `index` a 3D scene (#735) with what it kept as one, or a
    /// new one of `make`; then `change` is made to it. What it was before
    /// stays on it, unused, and is what it goes back to. Returns whether
    /// anything changed.
    pub fn change_three_d(
        &mut self,
        index: usize,
        make: Make,
        change: impl FnOnce(&mut ThreeDScene),
        now: SystemTime,
    ) -> Result<bool, ThreeDError> {
        let scene = self
            .scenes
            .get_mut(index)
            .ok_or(ThreeDError::NoSuchScene(index))?;
        let former = scene.kind;
        let mut three_d = match &scene.three_d {
            Some(StoredThreeDScene::Newer { .. }) => return Err(ThreeDError::Newer),
            Some(StoredThreeDScene::Readable(kept)) => (**kept).clone(),
            None => ThreeDScene::new(make, former),
        };
        three_d.came_from(former);
        change(&mut three_d);
        let three_d = Some(StoredThreeDScene::of(three_d));
        if former == SceneKind::ThreeD && scene.three_d == three_d {
            return Ok(false);
        }
        scene.kind = SceneKind::ThreeD;
        scene.three_d = three_d;
        // A failure was about the picture it showed before.
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// Turns 3D scene `index` back into what it was before, as
    /// [`Self::leave_custom`] does.
    pub fn leave_three_d(&mut self, index: usize, now: SystemTime) -> Result<bool, NoSuchScene> {
        let last = index + 1 == self.scenes.len();
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.kind != SceneKind::ThreeD {
            return Ok(false);
        }
        let former = scene
            .three_d_scene()
            .map_or(SceneKind::Drawn, ThreeDScene::former);
        scene.kind = match former {
            SceneKind::Found if scene.found.is_none() => SceneKind::Drawn,
            SceneKind::Composed if scene.composition.is_none() => SceneKind::Drawn,
            SceneKind::Custom if scene.custom.is_none() => SceneKind::Drawn,
            SceneKind::EndCard if !last => SceneKind::Drawn,
            former => former,
        };
        scene.failure = None;
        self.updated_at = now;
        Ok(true)
    }

    /// How many scenes hold a 3D scene someone set up, or minutes of
    /// drawing: what planning the scenes again would lose with them.
    pub fn three_d_by_hand(&self) -> usize {
        self.scenes
            .iter()
            .filter(|scene| match scene.three_d() {
                Some(StoredThreeDScene::Readable(kept)) => !kept.is_only_proposed(),
                Some(StoredThreeDScene::Newer { .. }) => true,
                None => false,
            })
            .count()
    }

    /// How many scenes hold something of a custom scene that was paid for:
    /// what planning the scenes again would lose with them.
    pub fn paid_custom_scenes(&self) -> usize {
        self.scenes
            .iter()
            .filter(|scene| match scene.custom() {
                Some(StoredCustomScene::Readable(custom)) => custom.was_paid(),
                Some(StoredCustomScene::Newer { .. }) => true,
                None => false,
            })
            .count()
    }

    /// Makes `clip` composed scene `index`'s clip (#472). Returns the clip
    /// that is no longer used, whose file can go: the one replaced (unless
    /// it is the same file), or `clip` itself when the scene is no longer
    /// composed.
    pub fn add_composed_clip(
        &mut self,
        index: usize,
        clip: ComposedClip,
        now: SystemTime,
    ) -> Result<Option<ComposedClip>, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if !scene.is_composed_scene() {
            return Ok(Some(clip));
        }
        scene.failure = None;
        self.updated_at = now;
        let file = clip.file.clone();
        Ok(scene
            .composed_clip
            .replace(clip)
            .filter(|old| old.file != file))
    }

    /// Moves the in point of found footage scene `index` to `at`, on a
    /// frame and within the footage. Returns whether it moved.
    pub fn set_found_in_point(
        &mut self,
        index: usize,
        at: Duration,
        now: SystemTime,
    ) -> Result<bool, SceneKindError> {
        let scene = self
            .scenes
            .get_mut(index)
            .ok_or(SceneKindError::NoSuchScene(index))?;
        let found = scene
            .found
            .as_ref()
            .filter(|found| scene.kind == SceneKind::Found && found.is_footage())
            .ok_or(SceneKindError::NotFootage)?;
        let moved = found.clone().with_in_point(at);
        if moved.in_point == found.in_point {
            return Ok(false);
        }
        scene.found = Some(moved);
        self.updated_at = now;
        Ok(true)
    }

    /// Turns *Match the look of the neighbouring footage* on or off for
    /// scene `index`. Returns whether it changed; it changes the next
    /// drawing only.
    pub fn set_matches_neighbour(
        &mut self,
        index: usize,
        on: bool,
        now: SystemTime,
    ) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.matches_neighbour == on {
            return Ok(false);
        }
        scene.matches_neighbour = on;
        self.updated_at = now;
        Ok(true)
    }

    /// Marks scene `index` as a reconstruction, or not. Returns whether it
    /// changed.
    pub fn set_reconstruction(
        &mut self,
        index: usize,
        on: bool,
        now: SystemTime,
    ) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.reconstruction == on {
            return Ok(false);
        }
        scene.reconstruction = on;
        self.updated_at = now;
        Ok(true)
    }

    /// Turns *Start from the previous scene* (#446) on or off for scene
    /// `index`. Returns whether it changed; it changes the next clip only.
    pub fn set_follow_on(
        &mut self,
        index: usize,
        on: bool,
        now: SystemTime,
    ) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.follows_on == on {
            return Ok(false);
        }
        scene.follows_on = on;
        self.updated_at = now;
        Ok(true)
    }

    /// Turns *and end on this scene's image* (#446) on or off for scene
    /// `index`. Returns whether it changed.
    pub fn set_ends_on_image(
        &mut self,
        index: usize,
        on: bool,
        now: SystemTime,
    ) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.ends_on_image == on {
            return Ok(false);
        }
        scene.ends_on_image = on;
        self.updated_at = now;
        Ok(true)
    }

    /// Turns *and continue its clip* (#494) on or off for scene
    /// `index`. Returns whether it changed.
    pub fn set_extends_before(
        &mut self,
        index: usize,
        on: bool,
        now: SystemTime,
    ) -> Result<bool, NoSuchScene> {
        let scene = self.scenes.get_mut(index).ok_or(NoSuchScene(index))?;
        if scene.extends_before == on {
            return Ok(false);
        }
        scene.extends_before = on;
        self.updated_at = now;
        Ok(true)
    }

    /// The found media whose look line drawn scene `index` is drawn with
    /// (#444): the found scene right before it, then the one right after,
    /// in that order, while the scene matches its neighbours. Empty for a
    /// scene that is not drawn.
    pub fn found_neighbours(&self, index: usize) -> Vec<MediaAssetId> {
        let Some(scene) = self.scenes.get(index) else {
            return Vec::new();
        };
        if scene.is_undrawn() || !scene.matches_neighbour {
            return Vec::new();
        }
        [index.checked_sub(1), Some(index + 1)]
            .into_iter()
            .flatten()
            .filter_map(|other| self.scenes.get(other))
            .filter(|other| other.is_found())
            .filter_map(|other| other.found.as_ref().map(|found| found.asset))
            .collect()
    }

    /// Whether a found scene shows `asset`.
    pub fn shows_found(&self, asset: MediaAssetId) -> bool {
        self.scenes
            .iter()
            .any(|scene| scene.is_found() && scene.found.as_ref().is_some_and(|f| f.asset == asset))
    }

    /// Scenes of the product in use whose picture waits for the user's
    /// check, or for a drawing with the product (#279): the render waits
    /// for them.
    pub fn unchecked_products(&self) -> Vec<usize> {
        (0..self.scenes.len())
            .filter(|&index| !self.scenes[index].product_checked())
            .collect()
    }

    /// Scenes a clip can be made for that have none, accepted or waiting:
    /// what a new clip run animates.
    pub fn missing_clips(&self) -> Vec<usize> {
        (0..self.scenes.len())
            .filter(|&index| {
                let scene = &self.scenes[index];
                scene.can_animate()
                    && scene.product_checked()
                    && scene.clip.is_none()
                    && scene.pending_clip.is_none()
            })
            .collect()
    }

    /// Whether `file` is a picture or clip Bardo drew for a scene of the
    /// plan (a product shot, an end card, a composed scene's clip, kept or
    /// shown): such a file never goes to a model, as a bridge's frame or
    /// anything else (ADR-0040 point 9, ADR-0057).
    pub fn drawn_by_bardo(&self, file: &str) -> bool {
        self.scenes.iter().any(|scene| {
            scene.shot.as_ref().is_some_and(|shot| shot.file == file)
                || scene
                    .composed_clip
                    .as_ref()
                    .is_some_and(|clip| clip.file == file)
                || scene
                    .custom
                    .as_ref()
                    .is_some_and(|custom| custom.files().any(|kept| kept == file))
                || scene
                    .three_d
                    .as_ref()
                    .is_some_and(|three_d| three_d.files().any(|kept| kept == file))
        })
    }

    /// Every image and clip file of every scene, every portrait and
    /// every three-view sheet.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.scenes
            .iter()
            .flat_map(Scene::files)
            .chain(
                self.cast
                    .iter()
                    .filter_map(|member| member.portrait.as_ref())
                    .map(|portrait| portrait.file.as_str()),
            )
            .chain(
                self.cast
                    .iter()
                    .filter_map(|member| member.sheet.as_ref())
                    .map(|sheet| sheet.image.file.as_str()),
            )
    }
}

/// Persistence port for scene plans. Shared with job worker threads.
pub trait ScenePlanRepository: Send + Sync {
    /// The project's current plan.
    fn scene_plan(&self, project: VideoProjectId) -> Result<Option<ScenePlan>, RepositoryError>;

    /// Makes `plan` the project's plan with all its scenes, replacing any
    /// other, and saves the generations it refers to; all or none.
    fn save_scene_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError>;

    /// Saves `plan` fitted to a new narration ([`ScenePlan::fitted_to`]):
    /// the project's plan with its scenes at their new times. The
    /// project's saved cut goes with the old times, since it was laid out
    /// on them: the editor builds the rough cut again. All or none.
    fn save_fitted_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError>;

    /// Saves scene `index` of the saved plan `plan` (prompts, model,
    /// images, clips, failures) and the generations of its images and
    /// clips, leaving the other scenes as they are. Fails when the plan is
    /// no longer saved.
    fn save_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError>;

    /// Saves what scene `index` keeps as a custom scene (#741), with the
    /// kind it is, and nothing else of it. [`Self::save_scene`] leaves
    /// that out: a job that saves the scene's clip never writes over the
    /// answer of a writing that was paid for meanwhile, nor this over it.
    fn save_custom_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError>;

    /// Saves what scene `index` keeps as a 3D scene (#735), with the kind it
    /// is, and nothing else of it, as [`Self::save_custom_scene`] does.
    fn save_three_d_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError>;

    /// Saves cast member `index` of the saved plan `plan` (description,
    /// portrait, failure) and its portrait's generation, leaving the rest
    /// as it is. Fails when the plan is no longer saved.
    fn save_cast_member(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError>;

    /// Saves place `index` of the saved plan `plan` (its description),
    /// leaving the rest as it is. Fails when the plan is no longer saved.
    fn save_place(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError>;

    /// The backdrops drawn for the project's product shots (#285), newest
    /// first.
    fn shot_backdrops(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<ShotBackdropDrawing>, RepositoryError>;

    fn add_shot_backdrop(&self, backdrop: &ShotBackdropDrawing) -> Result<(), RepositoryError>;

    /// Marks the backdrop kept: the user looked at it and wants it.
    fn keep_shot_backdrop(&self, backdrop: BackdropId) -> Result<(), RepositoryError>;

    fn remove_shot_backdrop(&self, backdrop: BackdropId) -> Result<(), RepositoryError>;
}

impl<T: ScenePlanRepository + ?Sized> ScenePlanRepository for Arc<T> {
    fn scene_plan(&self, project: VideoProjectId) -> Result<Option<ScenePlan>, RepositoryError> {
        (**self).scene_plan(project)
    }

    fn save_scene_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError> {
        (**self).save_scene_plan(plan)
    }

    fn save_fitted_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError> {
        (**self).save_fitted_plan(plan)
    }

    fn save_custom_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        (**self).save_custom_scene(plan, index)
    }

    fn save_three_d_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        (**self).save_three_d_scene(plan, index)
    }

    fn save_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        (**self).save_scene(plan, index)
    }

    fn save_cast_member(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        (**self).save_cast_member(plan, index)
    }

    fn save_place(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        (**self).save_place(plan, index)
    }

    fn shot_backdrops(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<ShotBackdropDrawing>, RepositoryError> {
        (**self).shot_backdrops(project)
    }

    fn add_shot_backdrop(&self, backdrop: &ShotBackdropDrawing) -> Result<(), RepositoryError> {
        (**self).add_shot_backdrop(backdrop)
    }

    fn keep_shot_backdrop(&self, backdrop: BackdropId) -> Result<(), RepositoryError> {
        (**self).keep_shot_backdrop(backdrop)
    }

    fn remove_shot_backdrop(&self, backdrop: BackdropId) -> Result<(), RepositoryError> {
        (**self).remove_shot_backdrop(backdrop)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        Alignment, CharTiming, GenerationId, Provider, ScriptText, TemplateUsed, TemplateVersionId,
        TokenUsage, WordTimings,
    };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A narration of `text` with every character 100 ms long, lasting
    /// `tail` ms past its last character.
    pub(crate) fn narration(text: &str, tail: u64) -> Narration {
        let alignment = Alignment {
            chars: text
                .chars()
                .enumerate()
                .map(|(n, c)| CharTiming {
                    text: c.to_string(),
                    start: ms(n as u64 * 100),
                    end: ms(n as u64 * 100 + 100),
                })
                .collect(),
        };
        Narration {
            id: NarrationId::new(),
            project: VideoProjectId::new(),
            owner: ProfileId::new(),
            text: ScriptText::new(text).unwrap(),
            // Scenes follow the words, whoever spoke them.
            source: crate::NarrationSource::Imported {
                file_name: "take 3.wav".into(),
                aligner: Provider::ElevenLabs,
                model: "forced_alignment".into(),
            },
            audio_file: "narration.wav".into(),
            duration: alignment.end() + ms(tail),
            words: WordTimings::from_alignment(text, &alignment),
            generated_at: SystemTime::UNIX_EPOCH,
            job: None,
        }
    }

    fn generation(narration: &Narration, provider: Provider, output: &str) -> Generation {
        Generation {
            id: GenerationId::new(),
            owner: narration.owner,
            project: narration.project,
            provider,
            model: "model".into(),
            template: TemplateUsed {
                id: TemplateVersionId::new(),
                number: 1,
            },
            instructions: String::new(),
            prompt: "Plan.".into(),
            output: output.into(),
            usage: TokenUsage::default(),
            generated_at: SystemTime::UNIX_EPOCH,
            job: None,
        }
    }

    fn draft(first_sentence: usize, prompt: &str) -> SceneDraft {
        SceneDraft {
            first_sentence,
            prompt: prompt.into(),
            ..SceneDraft::default()
        }
    }

    fn plan(narration: &Narration, drafts: Vec<SceneDraft>) -> ScenePlan {
        ScenePlan::from_drafts(
            generation(narration, Provider::Claude, "{}"),
            narration,
            Vec::new(),
            drafts,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn image(narration: &Narration, file: &str) -> SceneImage {
        SceneImage {
            file: file.into(),
            generation: generation(narration, Provider::Gemini, file),
        }
    }

    const STORY: &str = "Hi there. Who are you?\nI am \"the probe.\" It ends";

    #[test]
    fn a_clips_notes_tell_what_kind_of_clip_it_is() {
        let n = narration(STORY, 0);
        let mut made = clip(&n, "clip-1.mp4", &image(&n, "scene-1.png"));
        assert_eq!(made.final_of(), None);
        assert!(!made.is_edit() && !made.is_shot_fix());

        made.generation.instructions = SceneClip::final_notes(8, "clip-draft.mp4");
        assert_eq!(made.final_of(), Some("clip-draft.mp4"));
        // What was left out of a request may follow the notes.
        made.generation.instructions.push_str("; no references");
        assert_eq!(made.final_of(), Some("clip-draft.mp4"));

        made.generation.instructions = SceneClip::edit_notes(8, "clip-1.mp4");
        assert!(made.is_edit() && made.final_of().is_none());
        made.generation.instructions = format!("{}2 \"push\"", crate::scene_guide::SHOT_FIX_NOTES);
        assert!(made.is_shot_fix() && !made.is_edit());
    }

    #[test]
    fn a_three_view_sheet_counts_only_for_the_portrait_it_was_drawn_from() {
        let n = narration(STORY, 0);
        let mut plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![
                member("the chef", "A man, brown skin."),
                CastDraft {
                    kind: CastKind::Object,
                    ..member("the cup", "A red cup.")
                },
            ],
            vec![cast_draft(0, "The chef cooks.", vec![0, 1])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let chef = plan.cast_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        // No portrait to draw it from yet.
        assert!(!chef.takes_sheet());
        let portrait = image(&n, "chef-1.png");
        chef.set_portrait(portrait.clone());
        assert!(chef.takes_sheet());
        assert_eq!(chef.sheet(), None);
        assert_eq!(
            chef.set_sheet(image(&n, "sheet-1.png"), portrait.generation.id),
            None
        );
        assert_eq!(chef.sheet().unwrap().file, "sheet-1.png");
        // Drawn again, the new sheet replaces the old one, whose file goes.
        let replaced = chef
            .set_sheet(image(&n, "sheet-2.png"), portrait.generation.id)
            .unwrap();
        assert_eq!(replaced.file, "sheet-1.png");
        assert_eq!(chef.shed_sheet(), None, "it is the portrait's");
        // Drawn from the description alone, the person has no fixed look.
        chef.set_described_only(true);
        assert_eq!(chef.sheet(), None);
        assert!(!chef.takes_sheet());
        chef.set_described_only(false);
        assert_eq!(chef.sheet().unwrap().file, "sheet-2.png");
        // A new portrait: the sheet shows who the person no longer is.
        chef.set_portrait(image(&n, "chef-2.png"));
        assert_eq!(chef.sheet(), None);
        assert_eq!(
            plan.files().collect::<Vec<_>>(),
            ["chef-2.png", "sheet-2.png"],
            "its file is the plan's until it is shed"
        );
        let chef = plan.cast_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(chef.shed_sheet().unwrap().file, "sheet-2.png");
        assert_eq!(chef.stored_sheet(), None);
        // An object's picture is already the object alone.
        let cup = plan.cast_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        cup.set_portrait(image(&n, "cup.png"));
        assert!(!cup.takes_sheet());
    }

    #[test]
    fn a_sheet_is_asked_for_as_one_person_three_times_from_the_portrait() {
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![member("the chef", "A man, brown skin.")],
            vec![cast_draft(0, "The chef cooks.", vec![0])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let prompt = plan.cast()[0].sheet_prompt();
        assert!(prompt.starts_with(
            "A three-view reference sheet of one character of a video, the chef: A man, brown \
             skin."
        ));
        for part in [
            "seen from the front",
            "seen from the back",
            "a close view of the face",
            "The reference image is this person's portrait",
            "never three different people",
        ] {
            assert!(prompt.contains(part), "{part}: {prompt}");
        }
    }

    #[test]
    fn sentences_end_at_marks_and_line_breaks() {
        let n = narration(STORY, 0);
        let texts: Vec<_> = sentences(&n)
            .iter()
            .map(|s| &STORY[s.text.clone()])
            .collect();
        assert_eq!(
            texts,
            [
                "Hi there.",
                "Who are you?",
                "I am \"the probe.\"",
                "It ends"
            ]
        );
        let first = &sentences(&n)[0];
        assert_eq!(first.words, 0..2);
        assert_eq!(
            (first.start, first.end),
            (ms(0), ms(800)),
            "'Hi' to 'there'"
        );
        let second = &sentences(&n)[1];
        assert_eq!(second.start, ms(1000));
    }

    /// Two sentences, which were four while every full stop ended one.
    const TITLED: &str = "It is worth US$ 5 today. Dr. Amelia Voss kept one. She met J. Hall.";

    /// The plan a planner gave on `narration` by the cut of every full stop:
    /// a scene at each of its sentences.
    fn planned_at_every_stop(narration: &Narration) -> ScenePlan {
        let was = timed_sentences(narration, spans_at_every_stop);
        // A narration whose sentences are those, to plan on.
        let broken: String = was
            .iter()
            .map(|sentence| &narration.text.as_str()[sentence.text.clone()])
            .collect::<Vec<_>>()
            .join("\n");
        let apart = Narration {
            text: ScriptText::new(&broken).unwrap(),
            ..narration.clone()
        };
        let drafts = (0..was.len()).map(|at| draft(at, "A scene.")).collect();
        plan(&apart, drafts)
    }

    #[test]
    fn a_title_and_an_initial_end_no_sentence() {
        let n = narration(TITLED, 0);
        let texts: Vec<_> = sentences(&n)
            .iter()
            .map(|s| &TITLED[s.text.clone()])
            .collect();
        assert_eq!(
            texts,
            [
                "It is worth US$ 5 today.",
                "Dr. Amelia Voss kept one.",
                "She met J. Hall."
            ]
        );
        // `Dr.` and `She met J.` were sentences of their own.
        assert_eq!(moved_sentences(TITLED), [0, 1, 1, 2, 2]);
        assert_eq!(moved_sentences(STORY), [0, 1, 2, 3]);
        assert_eq!(moved_sentences("_Stop._ He left. Next."), [0, 1]);
        assert_eq!(
            sentences_at_every_stop("Dr. Amelia Voss kept one."),
            ["Dr.", "Amelia Voss kept one."]
        );
    }

    #[test]
    fn a_plan_with_a_scene_after_a_title_still_fits_its_text() {
        let n = narration(TITLED, 0);
        let plan = planned_at_every_stop(&n);
        assert_eq!(plan.scenes()[2].text, "Amelia Voss kept one.");
        assert!(plan.reads(TITLED));
        let fitted = plan
            .fitted_to(&read_again(&n, 250, 0), SystemTime::UNIX_EPOCH)
            .unwrap();
        assert_eq!(fitted.scenes().len(), 5);
    }

    #[test]
    fn a_version_of_such_a_plan_keeps_words_for_each_scene() {
        let n = narration(TITLED, 0);
        let old = planned_at_every_stop(&n);
        assert_eq!(sentences_under(&old, &n).len(), 5);
        let new = plan(&n, (0..3).map(|at| draft(at, "A scene.")).collect());
        assert_eq!(sentences_under(&new, &n), sentences(&n));
    }

    #[test]
    fn a_run_on_sentence_is_cut_so_scenes_can_change_inside_it() {
        let text = vec!["word"; MAX_SENTENCE_WORDS + 5].join(" ");
        let n = narration(&text, 0);
        let lengths: Vec<_> = sentences(&n).iter().map(|s| s.words.len()).collect();
        assert_eq!(lengths, [MAX_SENTENCE_WORDS, 5]);
    }

    #[test]
    fn scenes_cover_the_whole_narration_back_to_back() {
        let n = narration(STORY, 500);
        let sentences = sentences(&n);
        let plan = plan(&n, vec![draft(2, "A probe."), draft(0, "A greeting.")]);
        let scenes = plan.scenes();
        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[0].start, Duration::ZERO);
        assert_eq!(scenes[0].end, sentences[2].start);
        assert_eq!(scenes[1].start, sentences[2].start);
        assert_eq!(scenes[1].end, n.duration, "to the end, silence included");
        assert_eq!(scenes[0].text, "Hi there. Who are you?");
        assert_eq!(scenes[1].text, "I am \"the probe.\" It ends");
        assert_eq!(scenes[0].prompt().as_str(), "A greeting.");
        assert!(!scenes[0].is_edited());
        assert_eq!(plan.narration, n.id);
        assert_eq!(plan.project, n.project);
        assert_eq!(plan.missing_images(), [0, 1]);
    }

    #[test]
    fn the_first_scene_starts_at_the_beginning_whatever_the_planner_said() {
        let n = narration(STORY, 0);
        let plan = plan(&n, vec![draft(1, "Who."), draft(3, "End.")]);
        assert_eq!(plan.scenes()[0].start, Duration::ZERO);
        assert_eq!(
            plan.scenes()[0].text,
            "Hi there. Who are you?\nI am \"the probe.\""
        );
    }

    #[test]
    fn unusable_drafts_are_dropped_and_none_left_is_an_error() {
        let n = narration(STORY, 0);
        let plan = plan(
            &n,
            vec![
                draft(0, "Opening."),
                draft(0, "Same sentence again."),
                draft(2, "  "),
                draft(9, "No such sentence."),
                draft(3, "End."),
            ],
        );
        let prompts: Vec<_> = plan.scenes().iter().map(|s| s.prompt().as_str()).collect();
        assert_eq!(prompts, ["Opening.", "End."]);

        let none = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            Vec::new(),
            vec![draft(7, "Out of range."), draft(1, "")],
            SystemTime::UNIX_EPOCH,
        );
        assert_eq!(none, Err(NoScenes));
    }

    #[test]
    fn prompts_are_trimmed_required_and_limited() {
        assert_eq!(ScenePrompt::new("  A ship. ").unwrap().as_str(), "A ship.");
        assert_eq!(ScenePrompt::new(" "), Err(SceneFieldError::PromptRequired));
        let longest = "é".repeat(ScenePrompt::MAX_CHARS);
        assert!(ScenePrompt::new(&longest).is_ok());
        assert_eq!(
            ScenePrompt::new(&format!("{longest}é")),
            Err(SceneFieldError::PromptTooLong)
        );
    }

    #[test]
    fn editing_a_prompt_keeps_the_planned_one() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "Planned.")]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert!(!scene.edit_prompt(ScenePrompt::new("Planned.").unwrap()));
        assert!(scene.edit_prompt(ScenePrompt::new("Mine.").unwrap()));
        assert_eq!(scene.prompt().as_str(), "Mine.");
        assert_eq!(scene.generated_prompt().as_str(), "Planned.");
        assert!(scene.is_edited());
        assert_eq!(plan.scene(3), Err(NoSuchScene(3)));
    }

    #[test]
    fn a_new_image_waits_for_review_beside_the_current_one() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "A."), draft(2, "B.")]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.fail(JobFailureKind::Declined);
        assert_eq!(scene.add_image(image(&n, "one.png")), None);
        assert_eq!(scene.failure(), None, "a success clears the failure");
        assert_eq!(scene.image().unwrap().file, "one.png");

        assert_eq!(scene.add_image(image(&n, "two.png")), None);
        assert_eq!(
            scene.image().unwrap().file,
            "one.png",
            "kept until accepted"
        );
        assert_eq!(scene.pending().unwrap().file, "two.png");
        let pushed = scene.add_image(image(&n, "three.png")).unwrap();
        assert_eq!(
            pushed.file, "two.png",
            "a newer one replaces the one waiting"
        );

        let replaced = scene.accept_image().unwrap().unwrap();
        assert_eq!(replaced.file, "one.png");
        assert_eq!(scene.image().unwrap().file, "three.png");
        assert_eq!(scene.pending(), None);
        assert_eq!(scene.accept_image(), Err(NoPendingImage));

        scene.add_image(image(&n, "four.png"));
        assert_eq!(scene.reject_image().unwrap().file, "four.png");
        assert_eq!(scene.image().unwrap().file, "three.png");
        assert_eq!(scene.reject_image(), Err(NoPendingImage));
        assert_eq!(plan.missing_images(), [1], "the other scene is untouched");
        assert_eq!(plan.files().collect::<Vec<_>>(), ["three.png"]);
    }

    fn clip(narration: &Narration, file: &str, source: &SceneImage) -> SceneClip {
        SceneClip {
            draft: None,
            follows: None,
            file: file.into(),
            seconds: 5,
            stretch: None,
            source_image: source.generation.id,
            generation: generation(narration, Provider::Higgsfield, file),
        }
    }

    #[test]
    fn every_new_clip_waits_for_review_and_the_still_can_come_back() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "A."), draft(2, "B.")]);
        assert_eq!(plan.missing_clips(), Vec::<usize>::new(), "no image yet");
        let still = image(&n, "still.png");
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert!(!scene.can_animate());
        scene.add_image(still.clone());
        assert_eq!(plan.missing_clips(), [0]);

        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.fail_clip(JobFailureKind::Declined);
        assert_eq!(scene.add_clip(clip(&n, "one.mp4", &still)), None);
        assert_eq!(scene.clip_failure(), None, "a success clears the failure");
        assert_eq!(scene.clip(), None, "even the first clip is reviewed");
        assert_eq!(scene.pending_clip().unwrap().file, "one.mp4");
        assert_eq!(plan.missing_clips(), Vec::<usize>::new(), "one is waiting");

        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        let pushed = scene.add_clip(clip(&n, "two.mp4", &still)).unwrap();
        assert_eq!(
            pushed.file, "one.mp4",
            "a newer one replaces the one waiting"
        );
        assert_eq!(scene.accept_clip().unwrap(), None);
        assert_eq!(scene.clip().unwrap().file, "two.mp4");
        assert_eq!(scene.accept_clip(), Err(NoPendingClip));

        scene.add_clip(clip(&n, "three.mp4", &still));
        assert_eq!(scene.reject_clip().unwrap().file, "three.mp4");
        assert_eq!(scene.clip().unwrap().file, "two.mp4", "kept");
        assert_eq!(scene.reject_clip(), Err(NoPendingClip));
        assert_eq!(
            plan.files().collect::<Vec<_>>(),
            ["still.png", "two.mp4"],
            "images and clips"
        );

        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(scene.remove_clip().unwrap().file, "two.mp4");
        assert_eq!(scene.clip(), None, "back to the still image");
        assert_eq!(scene.image().unwrap().file, "still.png");
    }

    #[test]
    fn a_clip_goes_stale_when_the_scene_takes_another_image() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "A.")]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        let first = image(&n, "first.png");
        scene.add_image(first.clone());
        scene.add_clip(clip(&n, "clip.mp4", &first));
        scene.accept_clip().unwrap();
        assert!(!scene.is_clip_stale());
        scene.add_image(image(&n, "second.png"));
        assert!(!scene.is_clip_stale(), "the new image is only waiting");
        scene.accept_image().unwrap();
        assert!(scene.is_clip_stale());
    }

    #[test]
    fn the_motion_prompt_follows_the_image_prompt_until_the_user_writes_one() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "A ship at dawn.")]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(scene.motion_prompt().as_str(), "A ship at dawn.");
        assert_eq!(scene.own_motion_prompt(), None);
        let slow = ScenePrompt::new("Slow push in, waves rolling.").unwrap();
        assert!(scene.set_motion_prompt(Some(slow.clone())));
        assert!(!scene.set_motion_prompt(Some(slow)));
        assert_eq!(
            scene.motion_prompt().as_str(),
            "Slow push in, waves rolling."
        );
        scene.edit_prompt(ScenePrompt::new("A ship at dusk.").unwrap());
        assert_eq!(
            scene.motion_prompt().as_str(),
            "Slow push in, waves rolling.",
            "the user's motion prompt stays"
        );
        assert!(scene.set_motion_prompt(None));
        assert_eq!(scene.motion_prompt().as_str(), "A ship at dusk.");
        let same = ScenePrompt::new("A ship at dusk.").unwrap();
        assert!(
            !scene.set_motion_prompt(Some(same)),
            "same as the image prompt"
        );
        assert_eq!(scene.own_motion_prompt(), None);
    }

    #[test]
    fn a_scene_can_pick_its_own_video_model() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "A.")]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(scene.clip_model(), None, "follows the channel");
        let model = ClipModelRef::new(Provider::Higgsfield, "kling").unwrap();
        assert!(scene.set_clip_model(Some(model.clone())));
        assert!(!scene.set_clip_model(Some(model.clone())));
        assert_eq!(scene.clip_model(), Some(&model));
        assert!(scene.set_clip_model(None));
    }

    fn member(name: &str, description: &str) -> CastDraft {
        CastDraft {
            name: name.into(),
            description: description.into(),
            character: None,
            kind: CastKind::Person,
        }
    }

    fn cast_draft(first_sentence: usize, prompt: &str, cast: Vec<usize>) -> SceneDraft {
        SceneDraft {
            first_sentence,
            prompt: prompt.into(),
            cast,
            motion: "Slow push in.".into(),
            place: None,
            kind: String::new(),
            product_image: None,
            ..Default::default()
        }
    }

    #[test]
    fn the_cast_is_planned_once_and_scenes_point_at_it() {
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![
                member("the chef", "A man in his fifties, brown skin, white apron."),
                member("  ", "No name."),
                member("the critic", "  "),
                member("the waiter", "Never shown."),
                member("the sous-chef", "A woman in her twenties, red hair."),
            ],
            vec![
                cast_draft(0, "The chef tastes a sauce.", vec![0, 0, 1, 9]),
                cast_draft(2, "The chef and the sous-chef plate.", vec![4, 0, 2]),
                cast_draft(3, "An empty kitchen.", Vec::new()),
            ],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let names: Vec<_> = plan.cast().iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            names,
            ["the chef", "the sous-chef"],
            "unusable and unshown members are dropped"
        );
        assert_eq!(plan.scenes()[0].cast(), [0], "each once, dropped ones gone");
        assert_eq!(plan.scenes()[1].cast(), [1, 0], "in the scene's order");
        assert!(plan.scenes()[2].cast().is_empty());
        assert_eq!(plan.scenes_with(0), [0, 1]);
        assert_eq!(
            plan.missing_portraits(&[2, 1, 0], VideoLook::from_notes()),
            [1, 0]
        );
        assert_eq!(
            plan.scenes()[0].planned_motion().map(ScenePrompt::as_str),
            Some("Slow push in.")
        );
    }

    #[test]
    fn picked_characters_stay_before_extras_when_the_cast_is_cut() {
        let n = narration(STORY, 0);
        let mut cast: Vec<_> = (0..MAX_CAST)
            .map(|i| member(&format!("extra {i}"), "A person."))
            .collect();
        let ana = WorldItemId::new();
        cast.push(CastDraft {
            character: Some(ana),
            ..member("Ana", "A baker in her sixties.")
        });
        let all: Vec<usize> = (0..=MAX_CAST).collect();
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            cast,
            vec![cast_draft(0, "A crowd.", all)],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.cast().len(), MAX_CAST);
        assert_eq!(plan.cast()[0].name, "Ana");
        assert_eq!(plan.cast()[0].character(), Some(ana));
        assert!(plan.cast()[1..].iter().all(|m| m.character().is_none()));
        assert!(plan.scene_cast(0).contains(&0), "Ana is still shown");
    }

    #[test]
    fn a_long_cast_is_cut_and_names_are_limited() {
        let n = narration(STORY, 0);
        let cast: Vec<_> = (0..MAX_CAST + 2)
            .map(|i| member(&format!("person {i}"), "A person."))
            .collect();
        let all: Vec<usize> = (0..MAX_CAST + 2).collect();
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            cast,
            vec![cast_draft(0, "A crowd.", all)],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.cast().len(), MAX_CAST);
        assert_eq!(plan.scenes()[0].cast().len(), MAX_CAST);
        assert_eq!(plan.scene_cast(0).len(), MAX_CAST);
        let long = "n".repeat(MAX_CAST_NAME_CHARS + 10);
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![member(&long, "A person.")],
            vec![cast_draft(0, "A person.", vec![0])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.cast()[0].name.chars().count(), MAX_CAST_NAME_CHARS);
    }

    #[test]
    fn a_portrait_is_kept_until_the_description_changes() {
        let n = narration(STORY, 0);
        let mut plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![member("the chef", "A man, brown skin.")],
            vec![cast_draft(0, "The chef cooks.", vec![0])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let chef = plan.cast_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        chef.fail(JobFailureKind::Declined);
        assert_eq!(chef.set_portrait(image(&n, "chef-1.png")), None);
        assert_eq!(chef.failure(), None, "a success clears the failure");
        let replaced = chef.set_portrait(image(&n, "chef-2.png")).unwrap();
        assert_eq!(replaced.file, "chef-1.png");
        assert_eq!(
            plan.missing_portraits(&[0], VideoLook::from_notes()),
            Vec::<usize>::new()
        );
        assert_eq!(plan.files().collect::<Vec<_>>(), ["chef-2.png"]);

        let chef = plan.cast_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        let same = ScenePrompt::new("A man, brown skin.").unwrap();
        assert_eq!(chef.edit_description(same), (false, None));
        let (changed, dropped) =
            chef.edit_description(ScenePrompt::new("A man, brown skin, mustache.").unwrap());
        assert!(changed);
        assert_eq!(dropped.unwrap().file, "chef-2.png");
        assert!(chef.is_edited());
        assert_eq!(chef.generated_description().as_str(), "A man, brown skin.");
        assert_eq!(
            plan.missing_portraits(&[0], VideoLook::from_notes()),
            [0],
            "drawn again next time"
        );
        assert_eq!(plan.cast_member(3), Err(NoSuchCastMember(3)));
    }

    /// A plan of two scenes with the chef and one without.
    fn chef_plan(n: &Narration) -> ScenePlan {
        ScenePlan::from_drafts(
            generation(n, Provider::Claude, "{}"),
            n,
            vec![member("the chef", "A man, brown skin.")],
            vec![
                cast_draft(0, "The chef cooks.", vec![0]),
                cast_draft(2, "The chef plates.", vec![0]),
                cast_draft(3, "An empty kitchen.", Vec::new()),
            ],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    /// The generation of the chef's portrait.
    fn chef_portrait(plan: &ScenePlan) -> Option<GenerationId> {
        plan.cast()[0].portrait().map(|p| p.generation.id)
    }

    #[test]
    fn an_image_drawn_with_an_older_portrait_or_none_is_out_of_date() {
        let n = narration(STORY, 0);
        let mut plan = chef_plan(&n);
        let at = SystemTime::UNIX_EPOCH;
        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(image(&n, "chef-1.png"));
        let first = chef_portrait(&plan);
        plan.scene_mut(0, at)
            .unwrap()
            .add_image_drawn_with(image(&n, "scene-0.png"), Some(vec![(0, first)]));
        // Drawn without the chef's portrait, and with nobody to match.
        plan.scene_mut(1, at)
            .unwrap()
            .add_image_drawn_with(image(&n, "scene-1.png"), Some(vec![(0, None)]));
        plan.scene_mut(2, at)
            .unwrap()
            .add_image_drawn_with(image(&n, "scene-2.png"), Some(Vec::new()));
        assert_eq!(plan.with_old_portraits(), [1], "only the one drawn without");

        // A new portrait: the scene drawn with the first one shows the old
        // face.
        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(image(&n, "chef-2.png"));
        assert_eq!(plan.with_old_portraits(), [0, 1]);

        // Drawn again with the new portrait: the new image waits, and the
        // scene is no longer counted; rejected, it is again.
        let second = chef_portrait(&plan);
        let scene = plan.scene_mut(0, at).unwrap();
        scene.add_image_drawn_with(image(&n, "scene-0b.png"), Some(vec![(0, second)]));
        assert_eq!(plan.with_old_portraits(), [1]);
        plan.scene_mut(0, at).unwrap().reject_image().unwrap();
        assert_eq!(plan.with_old_portraits(), [0, 1]);
        let scene = plan.scene_mut(0, at).unwrap();
        scene.add_image_drawn_with(image(&n, "scene-0c.png"), Some(vec![(0, second)]));
        scene.accept_image().unwrap();
        assert_eq!(scene.image_portraits(), Some(&vec![(0, second)]));
        assert_eq!(scene.pending_portraits(), None);
        assert_eq!(plan.with_old_portraits(), [1]);

        // A new look drops the portrait: every image of the chef shows the
        // old one.
        plan.cast_mut(0, at)
            .unwrap()
            .edit_description(ScenePrompt::new("A man, brown skin, mustache.").unwrap());
        assert_eq!(plan.with_old_portraits(), [0, 1]);
    }

    #[test]
    fn a_person_drawn_from_the_description_by_choice_has_no_portrait_to_match() {
        let n = narration(STORY, 0);
        let mut plan = chef_plan(&n);
        let at = SystemTime::UNIX_EPOCH;
        plan.scene_mut(0, at)
            .unwrap()
            .add_image_drawn_with(image(&n, "scene-0.png"), Some(vec![(0, None)]));
        assert_eq!(plan.with_old_portraits(), [0]);
        assert_eq!(
            plan.missing_portraits(&[0, 1], VideoLook::from_notes()),
            [0]
        );

        let chef = plan.cast_mut(0, at).unwrap();
        assert!(chef.set_described_only(true));
        assert!(!chef.set_described_only(true), "already chosen");
        assert!(plan.cast()[0].is_described_only());
        assert!(plan.with_old_portraits().is_empty());
        assert!(
            plan.missing_portraits(&[0, 1], VideoLook::from_notes())
                .is_empty(),
            "no portrait is drawn for them"
        );

        plan.cast_mut(0, at).unwrap().set_described_only(false);
        assert_eq!(plan.with_old_portraits(), [0]);
    }

    #[test]
    fn an_image_from_before_portraits_were_recorded_is_told_by_the_portrait_there_is_now() {
        let n = narration(STORY, 0);
        let mut plan = chef_plan(&n);
        let at = SystemTime::UNIX_EPOCH;
        let later = |file: &str, seconds: u64| {
            let mut image = image(&n, file);
            image.generation.generated_at = at + Duration::from_secs(seconds);
            image
        };
        // No portrait (it was declined, and the scene drawn anyway as
        // Bardo once did): the image cannot show the one to come.
        plan.scene_mut(0, at)
            .unwrap()
            .add_image(later("scene-0.png", 20));
        plan.scene_mut(2, at)
            .unwrap()
            .add_image(later("scene-2.png", 20));
        assert_eq!(
            plan.with_old_portraits(),
            [0],
            "the empty kitchen shows nobody"
        );

        let mut plan = chef_plan(&n);
        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(later("chef-1.png", 10));
        plan.scene_mut(0, at)
            .unwrap()
            .add_image(later("scene-0.png", 20));
        assert!(plan.with_old_portraits().is_empty(), "nothing tells");

        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(later("chef-2.png", 30));
        assert_eq!(plan.with_old_portraits(), [0], "it cannot show that one");

        // A new look drops the portrait: the same.
        plan.cast_mut(0, at)
            .unwrap()
            .edit_description(ScenePrompt::new("A man, brown skin, mustache.").unwrap());
        assert_eq!(plan.with_old_portraits(), [0]);
    }

    #[test]
    fn an_image_drawn_while_a_person_was_written_out_does_not_show_their_portrait() {
        let n = narration(STORY, 0);
        let mut plan = chef_plan(&n);
        let at = SystemTime::UNIX_EPOCH;
        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(image(&n, "chef-1.png"));
        let planned = plan.scenes()[0].prompt().clone();
        let scene = plan.scene_mut(0, at).unwrap();
        scene.edit_prompt(ScenePrompt::new("An empty stove.").unwrap());
        scene.add_image_drawn_with(image(&n, "scene-0.png"), Some(Vec::new()));
        assert!(plan.with_old_portraits().is_empty(), "nobody is in it");

        // Written back in: the image was drawn without them.
        plan.scene_mut(0, at).unwrap().edit_prompt(planned);
        assert_eq!(plan.scene_cast(0), [0]);
        assert_eq!(plan.with_old_portraits(), [0]);
    }

    #[test]
    fn an_image_showing_an_older_face_is_no_reference_for_the_next_ones() {
        let n = narration(STORY, 0);
        let mut plan = chef_plan(&n);
        let at = SystemTime::UNIX_EPOCH;
        let style = VideoLook::from_notes();
        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(image(&n, "chef-1.png"));
        let first = chef_portrait(&plan);
        plan.scene_mut(0, at)
            .unwrap()
            .add_image_drawn_with(image(&n, "scene-0.png"), Some(vec![(0, first)]));
        assert_eq!(
            plan.shot_in(0, style).map(|image| image.file.as_str()),
            Some("scene-0.png")
        );
        assert_eq!(plan.reference_shots(1, style), [(0, OtherShot::Look)]);

        // A new portrait: the image of the old face would pull the next
        // one back to it.
        plan.cast_mut(0, at)
            .unwrap()
            .set_portrait(image(&n, "chef-2.png"));
        assert_eq!(plan.shot_in(0, style), None);
        assert!(plan.reference_shots(1, style).is_empty());

        // Drawn again, the image that waits is the one the others follow.
        let second = chef_portrait(&plan);
        plan.scene_mut(0, at)
            .unwrap()
            .add_image_drawn_with(image(&n, "scene-0b.png"), Some(vec![(0, second)]));
        assert_eq!(
            plan.shot_in(0, style).map(|image| image.file.as_str()),
            Some("scene-0b.png")
        );
        assert_eq!(plan.reference_shots(1, style), [(0, OtherShot::Look)]);
    }

    #[test]
    fn a_scene_stops_waiting_for_a_portrait_once_nobody_in_it_lacks_one() {
        let n = narration(STORY, 0);
        let mut plan = chef_plan(&n);
        let at = SystemTime::UNIX_EPOCH;
        let style = VideoLook::from_notes();
        for index in [0, 1] {
            plan.scene_mut(index, at)
                .unwrap()
                .fail(JobFailureKind::PortraitMissing);
        }
        // Another failure is not about the portrait.
        plan.scene_mut(2, at)
            .unwrap()
            .fail(JobFailureKind::Declined);
        assert!(plan.settle_portrait_waits(style).is_empty(), "still none");

        let chef = plan.cast_mut(0, at).unwrap();
        chef.fail(JobFailureKind::Declined);
        chef.set_described_only(true);
        assert_eq!(chef.failure(), None, "the portrait is no longer asked for");
        assert_eq!(plan.settle_portrait_waits(style), [0, 1]);
        assert_eq!(plan.scenes()[0].failure(), None);
        assert_eq!(plan.scenes()[2].failure(), Some(JobFailureKind::Declined));
        assert!(plan.settle_portrait_waits(style).is_empty());

        // A portrait that will not read is let go, and noted.
        let chef = plan.cast_mut(0, at).unwrap();
        chef.set_described_only(false);
        chef.set_portrait(image(&n, "chef-1.png"));
        let dropped = chef.drop_portrait(JobFailureKind::Files);
        assert_eq!(
            dropped.map(|portrait| portrait.file),
            Some("chef-1.png".into())
        );
        assert_eq!(chef.portrait(), None);
        assert_eq!(chef.failure(), Some(JobFailureKind::Files));
    }

    #[test]
    fn an_edited_prompt_is_drawn_only_with_the_people_it_still_names() {
        let n = narration(STORY, 0);
        let mut plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![member("the chef", "A man."), member("Ana", "A woman.")],
            vec![cast_draft(0, "The chef and Ana cook.", vec![0, 1])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.scene_cast(0), [0, 1]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.edit_prompt(ScenePrompt::new("Our Chef alone at the stove.").unwrap());
        assert_eq!(plan.scene_cast(0), [0], "Ana was written out");
        assert_eq!(plan.scenes_with(1), Vec::<usize>::new());
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.edit_prompt(ScenePrompt::new("An empty kitchen.").unwrap());
        assert!(plan.scene_cast(0).is_empty());
        assert_eq!(
            plan.missing_portraits(&[0], VideoLook::from_notes()),
            Vec::<usize>::new()
        );

        let ana = plan.cast_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        ana.fail(JobFailureKind::Declined);
        ana.edit_description(ScenePrompt::new("A woman, red hair.").unwrap());
        assert_eq!(ana.failure(), None, "the failure was about the old look");
    }

    #[test]
    fn a_scene_prompt_names_its_people_and_their_references() {
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![
                member("the chef", "A man in his fifties, brown skin."),
                member("the critic", "A woman in her forties, grey bob."),
            ],
            vec![cast_draft(0, "The chef serves the critic.", vec![0, 1])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let shown: Vec<&CastMember> = plan.cast().iter().collect();
        let prompt = scene_image_prompt(
            "The chef serves the critic.",
            &shown,
            &[true, false],
            SceneSetting::default(),
        );
        assert!(prompt.starts_with("The chef serves the critic.\n\n"));
        assert!(prompt.contains("Reference 1: the chef, A man in his fifties, brown skin."));
        assert!(!prompt.contains("Reference 2"));
        assert!(prompt.contains("the critic: A woman in her forties, grey bob."));
        assert_eq!(
            scene_image_prompt("Stars.", &[], &[], SceneSetting::default()),
            "Stars."
        );
        assert!(
            plan.cast()[0]
                .portrait_prompt(VideoLook::from_notes())
                .contains("the chef: A man in his fifties")
        );
    }

    fn prop(name: &str, description: &str) -> CastDraft {
        CastDraft {
            kind: CastKind::Object,
            ..member(name, description)
        }
    }

    #[test]
    fn recurring_objects_follow_the_people_each_cut_to_its_own_limit() {
        let n = narration(STORY, 0);
        let mut cast: Vec<CastDraft> = (0..MAX_PROPS + 1)
            .map(|i| prop(&format!("object {i}"), "A thing."))
            .collect();
        cast.extend((0..MAX_CAST + 1).map(|i| member(&format!("person {i}"), "A person.")));
        let all: Vec<usize> = (0..cast.len()).collect();
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            cast,
            vec![
                cast_draft(0, "Everyone with everything.", all),
                cast_draft(2, "The last object alone.", vec![MAX_PROPS - 1]),
            ],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let kinds: Vec<CastKind> = plan.cast().iter().map(CastMember::kind).collect();
        let mut expected = vec![CastKind::Person; MAX_CAST];
        expected.extend(vec![CastKind::Object; MAX_PROPS]);
        assert_eq!(kinds, expected, "people first, then objects, each cut");
        assert_eq!(plan.cast()[MAX_CAST].name, "object 0");
        let first = plan.scene_cast(0);
        assert_eq!(
            first.len(),
            MAX_CAST + MAX_SCENE_PROPS,
            "a scene holds three objects"
        );
        assert!(
            first[..MAX_CAST]
                .iter()
                .all(|&m| plan.cast()[m].kind() == CastKind::Person),
            "the people's pictures go first"
        );
        assert_eq!(plan.scene_cast(1), [MAX_CAST + MAX_PROPS - 1]);
        assert_eq!(
            plan.missing_portraits(&[1], VideoLook::from_notes()),
            [MAX_CAST + MAX_PROPS - 1],
            "an object's picture is drawn like a portrait"
        );
        // A fourth object of one scene, shown nowhere else, is not kept.
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            (0..MAX_SCENE_PROPS + 1)
                .map(|i| prop(&format!("object {i}"), "A thing."))
                .collect(),
            vec![cast_draft(
                0,
                "Everything.",
                (0..=MAX_SCENE_PROPS).collect(),
            )],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.cast().len(), MAX_SCENE_PROPS);
    }

    #[test]
    fn a_scene_prompt_holds_its_recurring_objects_to_their_pictures() {
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![
                prop(
                    "the cup",
                    "A squat white porcelain cup with a thin gold rim.",
                ),
                member("the barista", "A woman in her thirties, short black hair."),
                prop("the kettle", "A matte black gooseneck kettle."),
            ],
            vec![cast_draft(
                0,
                "The barista pours into the cup.",
                vec![0, 1, 2],
            )],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let shown: Vec<&CastMember> = plan
            .scene_cast(0)
            .into_iter()
            .map(|m| &plan.cast()[m])
            .collect();
        assert_eq!(shown[0].name, "the barista");
        let place = Place::planned(&somewhere("the counter", "A marble counter.")).unwrap();
        let world = [SceneObject {
            name: "Brass lamp",
            description: "An old brass lamp.",
            referenced: true,
        }];
        let prompt = scene_image_prompt(
            "The barista pours into the cup.",
            &shown,
            &[true, true, false],
            SceneSetting {
                place: Some(&place),
                place_picture: true,
                objects: &world,
                ..SceneSetting::default()
            },
        );
        assert!(prompt.contains("Reference 1: the barista, A woman in her thirties"));
        assert!(prompt.contains(
            "Reference 2: the cup, A squat white porcelain cup with a thin gold rim.. It must \
             look exactly as in this reference"
        ));
        assert!(prompt.contains(
            "The recurring objects in this scene look like this:\nthe kettle: A matte black"
        ));
        assert!(
            prompt.contains("Reference 3: this place itself."),
            "{prompt}"
        );
        assert!(prompt.contains("Reference 4: Brass lamp"));
        assert!(!prompt.contains("The people in this scene look like this"));
        let picture = shown[1].portrait_prompt(VideoLook::from_notes());
        assert!(picture.starts_with("A reference picture of one object of a video, the cup:"));
        assert!(!picture.contains("waist up"));
    }

    #[test]
    fn an_object_drawn_with_an_older_picture_marks_its_scenes() {
        let n = narration(STORY, 0);
        let mut plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![prop("the cup", "A white cup.")],
            vec![
                cast_draft(0, "The cup on a table.", vec![0]),
                cast_draft(2, "The cup in a hand.", vec![0]),
            ],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let picture = image(&n, "cup.png");
        let used = vec![(0, Some(picture.generation.id))];
        plan.cast_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .set_portrait(picture.clone());
        for index in [0, 1] {
            plan.scene_mut(index, SystemTime::UNIX_EPOCH)
                .unwrap()
                .add_image_drawn_with(image(&n, &format!("s{index}.png")), Some(used.clone()));
        }
        assert!(plan.with_old_portraits().is_empty());
        let (changed, dropped) = plan
            .cast_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .edit_description(ScenePrompt::new("A tall blue mug.").unwrap());
        assert!(changed && dropped.is_some());
        assert_eq!(plan.with_old_portraits(), [0, 1]);
    }

    fn somewhere(name: &str, description: &str) -> PlaceDraft {
        PlaceDraft {
            name: name.into(),
            description: description.into(),
            ..Default::default()
        }
    }

    fn placed(first_sentence: usize, prompt: &str, place: Option<usize>) -> SceneDraft {
        SceneDraft {
            first_sentence,
            prompt: prompt.into(),
            place,
            ..SceneDraft::default()
        }
    }

    /// Four scenes: the kitchen, the street, nowhere that recurs, and the
    /// kitchen again.
    fn storyboard(n: &Narration) -> ScenePlan {
        ScenePlan::from_draft(
            generation(n, Provider::Claude, "{}"),
            n,
            PlanDraft {
                product: None,
                cast: Vec::new(),
                places: vec![
                    somewhere(
                        "the kitchen",
                        "A small tiled kitchen at night, one warm lamp.",
                    ),
                    somewhere("  ", "No name."),
                    somewhere("the cellar", "Never shown."),
                    somewhere("The Street", "A wet cobbled street at dawn."),
                    somewhere("the attic", "  "),
                ],
                scenes: vec![
                    placed(0, "Wide shot of the kitchen.", Some(0)),
                    placed(1, "The street, empty.", Some(3)),
                    placed(2, "A map of the city.", Some(9)),
                    placed(3, "Close on the stove in the kitchen.", Some(0)),
                ],
                found: Vec::new(),
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    /// Gives scene `index` an image drawn from its prompt and its place as
    /// they are now.
    fn draw(plan: &mut ScenePlan, n: &Narration, index: usize) {
        draw_in(plan, n, index, VideoLook::from_notes());
    }

    /// The same, drawn in `style`.
    fn draw_in(plan: &mut ScenePlan, n: &Narration, index: usize, style: &VideoLook) {
        let mut image = image(n, &format!("scene-{index}.png"));
        image.generation.prompt = scene_image_prompt(
            plan.scenes()[index].prompt().as_str(),
            &[],
            &[],
            SceneSetting {
                place: plan
                    .scene_place(index)
                    .and_then(|place| plan.place(place).ok()),
                shots: &[],
                style,
                product: None,
                ..Default::default()
            },
        );
        plan.scene_mut(index, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_image(image);
    }

    #[test]
    fn places_are_planned_once_and_scenes_point_at_them() {
        let n = narration(STORY, 0);
        let plan = storyboard(&n);
        let names: Vec<&str> = plan
            .places()
            .iter()
            .map(|place| place.name.as_str())
            .collect();
        assert_eq!(names, ["the kitchen", "The Street"], "usable and shown");
        let places: Vec<Option<usize>> = plan.scenes().iter().map(Scene::place).collect();
        assert_eq!(places, [Some(0), Some(1), None, Some(0)]);
        assert_eq!(
            plan.place(0).unwrap().description().as_str(),
            "A small tiled kitchen at night, one warm lamp."
        );
        assert_eq!(plan.place(2), Err(NoSuchPlace(2)));
        assert!(plan.scenes().iter().all(|scene| scene.cast().is_empty()));

        // A plan without places is the plan it always was.
        let plain = self::plan(&n, vec![draft(0, "A."), draft(2, "B.")]);
        assert!(plain.places().is_empty());
        assert_eq!(plain.scene_place(0), None);
    }

    #[test]
    fn no_more_places_than_the_limit_are_kept() {
        let text = ["Go."; MAX_PLACES + 2].join(" ");
        let n = narration(&text, 0);
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: Vec::new(),
                places: (0..MAX_PLACES + 2)
                    .map(|index| somewhere(&format!("room {index}"), "A room."))
                    .collect(),
                scenes: (0..MAX_PLACES + 2)
                    .map(|index| placed(index, "A room.", Some(index)))
                    .collect(),
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.places().len(), MAX_PLACES);
        assert_eq!(plan.scenes()[MAX_PLACES - 1].place(), Some(MAX_PLACES - 1));
        assert_eq!(plan.scenes()[MAX_PLACES].place(), None, "past the limit");
        assert_eq!(
            plan.scenes()[MAX_PLACES].prompt().as_str(),
            format!("A room. The scene happens in room {MAX_PLACES}: A room."),
            "its description stays in its own prompt"
        );
        assert!(!plan.scenes()[MAX_PLACES].is_edited());
        assert_eq!(plan.scenes()[0].prompt().as_str(), "A room.");
    }

    #[test]
    fn past_the_limit_the_places_with_the_most_scenes_stay() {
        let text = ["Go."; MAX_PLACES + 3].join(" ");
        let n = narration(&text, 0);
        // One scene in each of nine rooms, then two more in the last room.
        let last = MAX_PLACES;
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: Vec::new(),
                places: (0..=last)
                    .map(|index| somewhere(&format!("room {index}"), "A room."))
                    .collect(),
                scenes: (0..MAX_PLACES + 3)
                    .map(|index| placed(index, "A room.", Some(index.min(last))))
                    .collect(),
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let names: Vec<&str> = plan
            .places()
            .iter()
            .map(|place| place.name.as_str())
            .collect();
        assert_eq!(names.len(), MAX_PLACES);
        assert_eq!(names.last(), Some(&"room 8"), "three scenes happen there");
        assert!(!names.contains(&"room 7"), "the last listed with one scene");
        assert_eq!(plan.scenes()[7].place(), None);
        assert_eq!(plan.scenes()[MAX_PLACES + 2].place(), Some(MAX_PLACES - 1));
    }

    #[test]
    fn a_scene_is_drawn_with_the_shots_it_belongs_with() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        for index in 0..4 {
            assert!(
                plan.reference_shots(index, VideoLook::from_notes())
                    .is_empty(),
                "nothing is drawn"
            );
        }

        draw(&mut plan, &n, 0);
        assert!(
            plan.reference_shots(0, VideoLook::from_notes()).is_empty(),
            "never itself"
        );
        assert_eq!(
            plan.reference_shots(1, VideoLook::from_notes()),
            [(0, OtherShot::Look)],
            "a new place takes only the video's look"
        );
        assert_eq!(
            plan.reference_shots(2, VideoLook::from_notes()),
            [(0, OtherShot::Look)],
            "and so does a scene with no place"
        );
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::SamePlace)],
            "back in the kitchen"
        );

        // A second scene in the street, right after the first.
        let street = Scene::planned(
            ms(0),
            ms(1),
            String::new(),
            ScenePrompt::new("A cat crosses the street.").unwrap(),
        )
        .with_place(Some(1));
        plan.scenes.insert(2, street);
        draw(&mut plan, &n, 1);
        assert_eq!(
            plan.reference_shots(2, VideoLook::from_notes()),
            [(1, OtherShot::Before)],
            "the scene before is also the place's first"
        );
        draw(&mut plan, &n, 2);
        let third = Scene::planned(
            ms(1),
            ms(2),
            String::new(),
            ScenePrompt::new("The cat on a wall of the street.").unwrap(),
        )
        .with_place(Some(1));
        plan.scenes.insert(3, third);
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(1, OtherShot::SamePlace), (2, OtherShot::Before)],
            "the place, then what it continues from"
        );
        assert_eq!(
            plan.reference_shots(1, VideoLook::from_notes()),
            [(2, OtherShot::SamePlace)],
            "drawn again, the first of a place follows the others"
        );
        assert!(plan.reference_shots(99, VideoLook::from_notes()).is_empty());
    }

    #[test]
    fn a_plan_without_places_still_shares_its_look() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "A."), draft(1, "B."), draft(2, "C.")]);
        draw(&mut plan, &n, 1);
        assert_eq!(
            plan.reference_shots(0, VideoLook::from_notes()),
            [(1, OtherShot::Look)]
        );
        assert!(plan.reference_shots(1, VideoLook::from_notes()).is_empty());
        assert_eq!(
            plan.reference_shots(2, VideoLook::from_notes()),
            [(1, OtherShot::Look)]
        );
    }

    #[test]
    fn an_edited_prompt_keeps_its_place_only_while_it_names_it() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        draw(&mut plan, &n, 0);
        assert_eq!(plan.scene_place(3), Some(0));
        let scene = plan.scene_mut(3, SystemTime::UNIX_EPOCH).unwrap();
        scene.edit_prompt(ScenePrompt::new("The stove, cold, in the Kitchen.").unwrap());
        assert_eq!(plan.scene_place(3), Some(0), "still there");
        let scene = plan.scene_mut(3, SystemTime::UNIX_EPOCH).unwrap();
        scene.edit_prompt(ScenePrompt::new("A train leaving the city.").unwrap());
        assert_eq!(plan.scene_place(3), None, "written somewhere else");
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::Look)],
            "so the kitchen is no longer its place"
        );
        assert_eq!(plan.scenes()[3].place(), Some(0), "as planned");
    }

    #[test]
    fn a_place_is_named_by_whole_words_only() {
        assert!(names("Close on the stove in the Kitchen.", "kitchen"));
        assert!(names("The kitchen's window, open.", "kitchen"));
        assert!(names("launch pad at dawn", "launch pad"));
        assert!(!names("A red barn in a field.", "bar"));
        assert!(!names("She ties her scarf.", "car"));
        assert!(!names("A streetlamp flickers.", "street"));
        assert!(!names("Anything.", ""));
    }

    #[test]
    fn an_image_of_a_place_as_it_was_no_longer_holds_the_next_ones_to_it() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        draw(&mut plan, &n, 0);
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::SamePlace)]
        );

        let noon = ScenePrompt::new("A wide farmhouse kitchen at noon.").unwrap();
        plan.place_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .edit_description(noon);
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::Look)],
            "the old kitchen only lends its look"
        );
        // Drawn again from the new description, it only counts once the
        // user took the new image.
        draw(&mut plan, &n, 0);
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::Look)]
        );
        plan.scene_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .accept_image()
            .unwrap();
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::SamePlace)]
        );
    }

    #[test]
    fn a_place_can_be_described_again() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        let later = SystemTime::UNIX_EPOCH + Duration::from_secs(5);
        let kitchen = plan.place_mut(0, later).unwrap();
        assert!(!kitchen.is_edited());
        let same = kitchen.description().clone();
        assert!(!kitchen.edit_description(same));
        assert!(kitchen.edit_description(ScenePrompt::new("A steel kitchen at noon.").unwrap()));
        assert!(kitchen.is_edited());
        assert_eq!(
            kitchen.generated_description().as_str(),
            "A small tiled kitchen at night, one warm lamp."
        );
        assert_eq!(plan.updated_at, later);
        assert_eq!(plan.place_mut(7, later).map(|_| ()), Err(NoSuchPlace(7)));
    }

    #[test]
    fn a_scene_prompt_says_where_it_happens_and_what_each_shot_is_for() {
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: vec![member("the chef", "A man in his fifties.")],
                places: vec![somewhere("the kitchen", "A small tiled kitchen at night.")],
                scenes: vec![SceneDraft {
                    place: Some(0),
                    ..cast_draft(0, "The chef plates a dish in the kitchen.", vec![0])
                }],
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let shown: Vec<&CastMember> = plan.cast().iter().collect();
        let kitchen = plan.place(0).ok();

        // Described, with nothing drawn yet to follow.
        let alone = scene_image_prompt(
            "The chef plates a dish.",
            &shown,
            &[false],
            SceneSetting {
                place: kitchen,
                shots: &[],
                ..SceneSetting::default()
            },
        );
        assert!(
            alone
                .ends_with("\n\nThe scene happens in the kitchen: A small tiled kitchen at night.")
        );
        assert!(!alone.contains("Reference"));

        // Portraits first, then the other shots, numbered on.
        let prompt = scene_image_prompt(
            "The chef plates a dish.",
            &shown,
            &[true],
            SceneSetting {
                place: kitchen,
                shots: &[OtherShot::SamePlace, OtherShot::Before],
                ..SceneSetting::default()
            },
        );
        assert!(prompt.contains("Reference 1: the chef, A man in his fifties."));
        assert!(prompt.contains("\n\nThe reference images after those are other shots"));
        assert!(prompt.contains("Reference 2: another shot in this same place."));
        assert!(prompt.contains("only if this prompt names them"));
        assert!(prompt.contains("Reference 3: the shot right before this one"));
        assert!(!prompt.contains("Reference 4"));
        let place = prompt.find("The scene happens in the kitchen").unwrap();
        assert!(place < prompt.find("Reference 2").unwrap());

        // The look of another place is all a new place takes.
        let look = scene_image_prompt(
            "A wet street at dawn.",
            &[],
            &[],
            SceneSetting {
                place: None,
                shots: &[OtherShot::Look],
                ..SceneSetting::default()
            },
        );
        assert!(look.contains("\n\nThe reference images are other shots of the same video"));
        assert!(look.contains("Reference 1: another shot of this video. Match only how"));
        assert!(look.contains("its people and its composition are not part of this scene."));
        assert!(!look.contains("The scene happens in"));
    }

    #[test]
    fn the_planned_motion_prompt_comes_before_the_image_prompt() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![cast_draft(0, "A ship at dawn.", Vec::new())]);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(scene.motion_prompt().as_str(), "Slow push in.");
        assert_eq!(scene.own_motion_prompt(), None);
        let same = ScenePrompt::new("Slow push in.").unwrap();
        assert!(!scene.set_motion_prompt(Some(same)), "same as planned");
        let mine = ScenePrompt::new("Pan left.").unwrap();
        assert!(scene.set_motion_prompt(Some(mine)));
        assert_eq!(scene.motion_prompt().as_str(), "Pan left.");
        assert!(scene.set_motion_prompt(None));
        assert_eq!(scene.motion_prompt().as_str(), "Slow push in.");
    }

    /// `narration`, read again: the same text, every character `char_ms`
    /// long, lasting `tail` ms past its last character.
    fn read_again(narration: &Narration, char_ms: u64, tail: u64) -> Narration {
        read(narration, narration.text.as_str(), char_ms, tail)
    }

    /// Another narration of `narration`'s project, reading `text`.
    fn read(narration: &Narration, text: &str, char_ms: u64, tail: u64) -> Narration {
        let alignment = Alignment {
            chars: text
                .chars()
                .enumerate()
                .map(|(n, c)| CharTiming {
                    text: c.to_string(),
                    start: ms(n as u64 * char_ms),
                    end: ms((n as u64 + 1) * char_ms),
                })
                .collect(),
        };
        Narration {
            id: NarrationId::new(),
            text: ScriptText::new(text).unwrap(),
            duration: alignment.end() + ms(tail),
            words: WordTimings::from_alignment(text, &alignment),
            ..narration.clone()
        }
    }

    /// A storyboard of `STORY` with a person, a place and every kind of
    /// picture: an image, a new one waiting, a clip, a new one waiting and
    /// a portrait.
    fn pictured_plan(n: &Narration) -> ScenePlan {
        let mut plan = ScenePlan::from_draft(
            generation(n, Provider::Claude, "{}"),
            n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: vec![member("the probe", "A small silver probe with one dish.")],
                places: vec![somewhere(
                    "the hangar",
                    "A dim hangar with a concrete floor.",
                )],
                scenes: vec![
                    SceneDraft {
                        place: Some(0),
                        ..cast_draft(0, "The probe in the hangar.", vec![0])
                    },
                    cast_draft(1, "A voice from the dark.", Vec::new()),
                    SceneDraft {
                        place: Some(0),
                        ..cast_draft(2, "The probe answers in the hangar.", vec![0])
                    },
                ],
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let first = image(n, "one.png");
        let moving = clip(n, "one.mp4", &first);
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.add_image(first.clone());
        scene.add_image(image(n, "one-again.png"));
        scene.add_clip(moving);
        scene.accept_clip().unwrap();
        scene.add_clip(clip(n, "one-again.mp4", &first));
        scene.edit_prompt(ScenePrompt::new("The probe in the hangar, at night.").unwrap());
        plan.scene_mut(2, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_image(image(n, "three.png"));
        plan.cast_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .set_portrait(image(n, "probe.png"));
        plan
    }

    #[test]
    fn a_plan_counts_the_pictures_paid_for() {
        let n = narration(STORY, 0);
        assert_eq!(
            plan(&n, vec![draft(0, "A.")]).paid_pictures(),
            PaidPictures::default()
        );
        assert!(PaidPictures::default().is_empty());
        let pictures = pictured_plan(&n).paid_pictures();
        assert_eq!(
            pictures,
            PaidPictures {
                images: 4,
                clips: 2
            },
            "two images of scene 1, one of scene 3 and a portrait; two clips"
        );
        assert!(!pictures.is_empty());
    }

    #[test]
    fn a_new_narration_of_the_same_text_fits_the_plan_and_keeps_every_picture() {
        let n = narration(STORY, 0);
        let plan = pictured_plan(&n);
        // Read again, slower, with a pause at the end.
        let again = read_again(&n, 250, 700);
        assert!(plan.is_stale(Some(&again)));
        assert!(plan.reads(again.text.as_str()));

        let later = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
        let fitted = plan.fitted_to(&again, later).unwrap();

        assert!(!fitted.is_stale(Some(&again)));
        assert_eq!(fitted.id, plan.id, "the same plan: its jobs still find it");
        assert_eq!(fitted.narration, again.id);
        assert_eq!(fitted.generation, plan.generation);
        assert_eq!(fitted.updated_at, later);
        assert_eq!(fitted.cast(), plan.cast());
        assert_eq!(fitted.places(), plan.places());
        // Each scene starts where the new narration says its first word.
        let spoken = sentences(&again);
        let times: Vec<_> = fitted.scenes().iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(
            times,
            [
                (Duration::ZERO, spoken[1].start),
                (spoken[1].start, spoken[2].start),
                (spoken[2].start, again.duration),
            ]
        );
        assert_eq!(spoken[1].start, ms(10 * 250), "'Who' is the 11th character");
        // Nothing else about a scene changed.
        for (fitted, scene) in fitted.scenes().iter().zip(plan.scenes()) {
            let timed_as_before = Scene {
                start: scene.start,
                end: scene.end,
                ..fitted.clone()
            };
            assert_eq!(&timed_as_before, scene);
        }
        assert_eq!(fitted.paid_pictures(), plan.paid_pictures());
        assert_eq!(
            fitted.files().collect::<Vec<_>>(),
            plan.files().collect::<Vec<_>>()
        );
        // It is the plan the planner's answer would give on this narration.
        let planned = ScenePlan::from_drafts(
            generation(&again, Provider::Claude, "{}"),
            &again,
            Vec::new(),
            vec![draft(0, "A."), draft(1, "B."), draft(2, "C.")],
            later,
        )
        .unwrap();
        let planned: Vec<_> = planned
            .scenes()
            .iter()
            .map(|s| (s.start, s.end, s.text.clone()))
            .collect();
        let fitted_scenes: Vec<_> = fitted
            .scenes()
            .iter()
            .map(|s| (s.start, s.end, s.text.clone()))
            .collect();
        assert_eq!(fitted_scenes, planned);
    }

    #[test]
    fn fitting_a_plan_to_its_own_narration_changes_nothing() {
        let n = narration(STORY, 300);
        let plan = pictured_plan(&n);
        let fitted = plan.fitted_to(&n, plan.updated_at).unwrap();
        assert_eq!(fitted, plan);
    }

    #[test]
    fn a_narration_read_the_very_same_way_gives_the_plan_its_own_times() {
        // Accents, an opening quote, a dash on its own and a mark before
        // the first word; the last word ends past the narration's length.
        let text = "— Era uma vez, em março. \"Não sei\", disse ela.\nÉ só — nada mais.";
        for tail in [0, 300] {
            let mut n = narration(text, tail);
            if tail == 0 {
                n.duration -= ms(250);
            }
            for firsts in [vec![0], vec![0, 1, 2], vec![0, 2]] {
                let drafts = firsts.iter().map(|&first| draft(first, "A shot")).collect();
                let planned = plan(&n, drafts);
                let same = Narration {
                    id: NarrationId::new(),
                    ..n.clone()
                };
                assert!(planned.reads(text));
                let fitted = planned.fitted_to(&same, planned.updated_at).unwrap();
                assert_eq!(fitted.scenes(), planned.scenes(), "{firsts:?}");
                assert_eq!(fitted.narration, same.id);
            }
        }
    }

    #[test]
    fn a_scene_that_would_no_longer_start_a_sentence_does_not_fit() {
        let n = narration("Hi there.\nWho are you\nI am the probe.", 0);
        let planned = plan(
            &n,
            vec![draft(0, "One"), draft(1, "Two"), draft(2, "Three")],
        );
        for text in [
            // The space between two scenes is gone: one word holds both.
            "Hi there.Who are you\nI am the probe.",
            // The line break that ended a sentence is a space now.
            "Hi there.\nWho are you I am the probe.",
        ] {
            let other = read(&n, text, 100, 0);
            assert!(!planned.reads(text), "{text:?}");
            assert_eq!(
                planned.fitted_to(&other, SystemTime::UNIX_EPOCH),
                Err(OtherText),
                "{text:?}"
            );
        }
        // Other white space where a sentence still ends is the same text.
        let text = "Hi there.  Who are you\n\nI am the probe.\n";
        assert!(planned.reads(text));
        let fitted = planned
            .fitted_to(&read(&n, text, 100, 0), SystemTime::UNIX_EPOCH)
            .unwrap();
        assert_eq!(fitted.scenes().len(), 3);
    }

    #[test]
    fn a_narration_of_other_text_does_not_fit_the_plan() {
        let n = narration(STORY, 0);
        let plan = pictured_plan(&n);
        for text in [
            // A word changed inside a scene.
            "Hi there. Who are they?\nI am \"the probe.\" It ends",
            // A sentence more at the end.
            "Hi there. Who are you?\nI am \"the probe.\" It ends here. Or not.",
            // A sentence less.
            "Hi there. Who are you?",
            // A sentence more at the start.
            "Listen. Hi there. Who are you?\nI am \"the probe.\" It ends",
            // A scene's last sentence moved into the next line break.
            "Hi there. Who are you?\nI am \"the probe.\"\nIt ends",
        ] {
            let other = read(&n, text, 100, 0);
            assert!(!plan.reads(text), "{text:?}");
            assert_eq!(
                plan.fitted_to(&other, SystemTime::UNIX_EPOCH),
                Err(OtherText),
                "{text:?}"
            );
        }
    }

    #[test]
    fn white_space_between_scenes_does_not_stop_a_plan_from_fitting() {
        let n = narration(STORY, 0);
        let plan = pictured_plan(&n);
        // The second scene now starts on a new line.
        let text = "Hi there.\n\nWho are you?\nI am \"the probe.\" It ends";
        let again = read(&n, text, 100, 0);
        let fitted = plan.fitted_to(&again, SystemTime::UNIX_EPOCH).unwrap();
        let spoken = sentences(&again);
        assert_eq!(fitted.scenes()[1].start, spoken[1].start);
        assert_eq!(fitted.scenes()[1].text, "Who are you?");
    }

    #[test]
    fn a_scene_without_words_keeps_its_place_in_a_fitted_plan() {
        let n = narration(STORY, 0);
        let plan = pictured_plan(&n);
        // As a version's placed plan can be: its middle scene lost every
        // sentence, and the first one took them.
        let mut scenes = plan.scenes().to_vec();
        scenes[0].text = "Hi there. Who are you?".into();
        scenes[0].end = scenes[2].start;
        scenes[1].text = String::new();
        scenes[1].start = scenes[2].start;
        scenes[1].end = scenes[2].start;
        let placed = ScenePlan::restore(ScenePlanRecord {
            id: plan.id,
            project: plan.project,
            owner: plan.owner,
            narration: plan.narration,
            generation: plan.generation.clone(),
            scenes,
            updated_at: plan.updated_at,
        });
        let again = read_again(&n, 200, 0);
        let fitted = placed.fitted_to(&again, SystemTime::UNIX_EPOCH).unwrap();
        let third = sentences(&again)[2].start;
        let times: Vec<_> = fitted.scenes().iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(
            times,
            [
                (Duration::ZERO, third),
                (third, third),
                (third, again.duration)
            ]
        );
    }

    #[test]
    fn a_plan_goes_stale_when_the_narration_is_generated_again() {
        let n = narration(STORY, 0);
        let plan = plan(&n, vec![draft(0, "A.")]);
        assert!(!plan.is_stale(Some(&n)));
        let again = Narration {
            id: NarrationId::new(),
            ..n.clone()
        };
        assert!(plan.is_stale(Some(&again)));
        assert!(plan.is_stale(None));
    }

    #[test]
    fn the_style_goes_after_the_people_and_the_place_and_before_the_other_shots() {
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: vec![member("the chef", "A man in his fifties.")],
                places: vec![somewhere("the kitchen", "A small tiled kitchen at night.")],
                scenes: vec![
                    SceneDraft {
                        cast: vec![0],
                        ..placed(0, "The chef plates a dish in the kitchen.", Some(0))
                    },
                    SceneDraft {
                        cast: vec![0],
                        ..placed(1, "The chef tastes it in the kitchen.", Some(0))
                    },
                ],
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let shown: Vec<&CastMember> = plan.cast().iter().collect();
        let manga = &VideoLook::Chosen(crate::StyleChoice::Catalog(crate::VisualStyle::Manga));
        let setting = SceneSetting {
            place: plan.place(0).ok(),
            shots: &[OtherShot::Before],
            style: manga,
            product: None,
            ..Default::default()
        };
        let prompt = scene_image_prompt("The chef plates a dish.", &shown, &[true], setting);
        let line = manga.line().unwrap();
        let style = prompt
            .find(&line)
            .expect("the style's text is in the prompt");
        assert!(prompt.find("The scene happens in the kitchen").unwrap() < style);
        assert!(style < prompt.find("The reference images after those").unwrap());
        assert!(manga.drew(&prompt));

        // With no style chosen the prompt is what it was before styles.
        let plain = scene_image_prompt(
            "The chef plates a dish.",
            &shown,
            &[true],
            SceneSetting {
                style: VideoLook::from_notes(),
                ..setting
            },
        );
        assert_eq!(plain, prompt.replace(&format!("\n\n{line}"), ""));
        assert!(VideoLook::from_notes().drew(&plain));
    }

    #[test]
    fn world_pictures_follow_the_portraits_and_come_before_the_other_shots() {
        let n = narration(STORY, 0);
        let rosa = WorldItemId::new();
        let lamp = WorldItemId::new();
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: vec![member("the chef", "A man in his fifties.")],
                places: vec![PlaceDraft {
                    item: Some(rosa),
                    ..somewhere("the kitchen", "A small tiled kitchen at night.")
                }],
                scenes: vec![SceneDraft {
                    cast: vec![0],
                    objects: vec![lamp, lamp, WorldItemId::new(), WorldItemId::new(), lamp],
                    ..placed(0, "The chef plates a dish in the kitchen.", Some(0))
                }],
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.places()[0].item(), Some(rosa));
        assert_eq!(
            plan.scenes[0].objects().len(),
            MAX_SCENE_OBJECTS,
            "each once"
        );
        assert_eq!(plan.scenes[0].objects()[0], lamp);
        let shown: Vec<&CastMember> = plan.cast().iter().collect();
        let objects = [
            SceneObject {
                name: "the brass lamp",
                description: "A dented brass oil lamp",
                referenced: true,
            },
            SceneObject {
                name: "the map",
                description: "A torn paper map",
                referenced: false,
            },
        ];
        let prompt = scene_image_prompt(
            "The chef plates a dish.",
            &shown,
            &[true],
            SceneSetting {
                place: plan.place(0).ok(),
                shots: &[OtherShot::Before],
                place_picture: true,
                objects: &objects,
                ..Default::default()
            },
        );
        assert!(prompt.contains("Reference 1: the chef"));
        assert!(prompt.contains("Reference 2: this place itself"));
        assert!(prompt.contains("Reference 3: the brass lamp, A dented brass oil lamp"));
        assert!(
            prompt.contains("The objects in this scene look like this:\nthe map: A torn paper map")
        );
        assert!(
            prompt.contains("Reference 4: the shot right before"),
            "{prompt}"
        );
    }

    #[test]
    fn a_picked_place_stays_past_the_limit_of_places() {
        let picked = WorldItemId::new();
        let mut places: Vec<PlaceDraft> = (0..=MAX_PLACES)
            .map(|at| somewhere(&format!("room {at}"), "A plain room."))
            .collect();
        places[MAX_PLACES].item = Some(picked);
        // Every place but the picked one has two scenes; it has one.
        let mut scenes = Vec::new();
        let mut sentence = 0;
        for at in 0..=MAX_PLACES {
            let count = if at == MAX_PLACES { 1 } else { 2 };
            for _ in 0..count {
                scenes.push(placed(sentence, &format!("In room {at}."), Some(at)));
                sentence += 1;
            }
        }
        let long = (0..sentence)
            .map(|at| format!("Sentence number {at} is here."))
            .collect::<Vec<_>>()
            .join(" ");
        let n = narration(&long, 0);
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                places,
                scenes,
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.places().len(), MAX_PLACES);
        assert!(
            plan.places()
                .iter()
                .any(|place| place.item() == Some(picked))
        );
    }

    #[test]
    fn a_portrait_is_drawn_in_the_videos_style() {
        let n = narration(STORY, 0);
        let mut plan = ScenePlan::from_drafts(
            generation(&n, Provider::Claude, "{}"),
            &n,
            vec![member("the chef", "A man, brown skin.")],
            vec![cast_draft(0, "The chef cooks.", vec![0])],
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let notes = VideoLook::from_notes();
        let clay = &VideoLook::Chosen(crate::StyleChoice::Catalog(
            crate::VisualStyle::ClayStopMotion,
        ));
        let anime = &VideoLook::Chosen(crate::StyleChoice::Catalog(crate::VisualStyle::Anime));
        let chef = plan.cast_member(0).unwrap();
        let plain = chef.portrait_prompt(notes);
        assert!(plain.ends_with("no text, logos or watermarks."));
        let styled = chef.portrait_prompt(clay);
        let rest = styled
            .strip_prefix(&clay.applied(&plain))
            .expect("the portrait, then the style");
        assert!(
            rest.starts_with(" In this portrait the style decides only the medium")
                && rest.ends_with("with the whole face clearly lit."),
            "{rest}"
        );
        assert!(clay.drew(&styled));

        // A portrait from before the style was chosen is drawn again
        // first, and is no reference until then.
        let mut portrait = image(&n, "chef-1.png");
        portrait.generation.prompt = plain;
        plan.cast_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .set_portrait(portrait);
        assert!(plan.missing_portraits(&[0], notes).is_empty());
        assert_eq!(plan.missing_portraits(&[0], clay), [0]);
        assert!(plan.cast_member(0).unwrap().portrait_in(clay).is_none());
        assert!(
            plan.cast_member(0).unwrap().portrait().is_some(),
            "it stays"
        );

        let mut portrait = image(&n, "chef-2.png");
        portrait.generation.prompt = plan.cast_member(0).unwrap().portrait_prompt(clay);
        plan.cast_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .set_portrait(portrait);
        assert!(plan.missing_portraits(&[0], clay).is_empty());
        assert_eq!(plan.missing_portraits(&[0], anime), [0], "another style");
        assert_eq!(plan.missing_portraits(&[0], notes), [0], "and back to none");
    }

    #[test]
    fn an_image_in_another_style_holds_nothing_to_it() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        let notes = VideoLook::from_notes();
        let manga = &VideoLook::Chosen(crate::StyleChoice::Catalog(crate::VisualStyle::Manga));
        draw(&mut plan, &n, 0);
        draw(&mut plan, &n, 1);
        assert_eq!(plan.reference_shots(3, notes), [(0, OtherShot::SamePlace)]);
        assert!(plan.in_another_style(notes).is_empty());

        // The video takes a style: what was drawn stays, and is no
        // reference for what is drawn next.
        assert_eq!(plan.in_another_style(manga), [0, 1]);
        for index in 0..4 {
            assert!(plan.reference_shots(index, manga).is_empty(), "{index}");
        }

        // The street is drawn in it: the look of the video is its image,
        // not the kitchen's from before.
        draw_in(&mut plan, &n, 1, manga);
        assert_eq!(plan.in_another_style(manga), [0], "drawn again, to review");
        let waiting = plan.scenes()[1].pending().unwrap().file.clone();
        assert_eq!(plan.shot_in(1, manga).unwrap().file, waiting);
        assert_eq!(
            plan.reference_shots(3, manga),
            [(1, OtherShot::Look)],
            "the new image holds the next ones before it is accepted"
        );
        assert_eq!(
            plan.shot_in(1, notes),
            plan.scenes()[1].image(),
            "and the one in use still is the notes' image"
        );
        plan.scene_mut(1, SystemTime::UNIX_EPOCH)
            .unwrap()
            .accept_image()
            .unwrap();
        assert_eq!(plan.in_another_style(manga), [0]);
        assert_eq!(plan.reference_shots(3, manga), [(1, OtherShot::Look)]);
        assert_eq!(plan.reference_shots(2, manga), [(1, OtherShot::Look)]);

        // Then the kitchen: the next scene there holds to it.
        draw_in(&mut plan, &n, 0, manga);
        plan.scene_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .accept_image()
            .unwrap();
        assert!(plan.in_another_style(manga).is_empty());
        assert_eq!(plan.reference_shots(3, manga), [(0, OtherShot::SamePlace)]);
        assert_eq!(plan.in_another_style(notes), [0, 1]);
    }

    /// The pictures of a product with `kinds` of images, in order.
    fn pictures(kinds: &[crate::ProductImageKind]) -> ProductPictures {
        ProductPictures::new(
            kinds
                .iter()
                .map(|kind| (ProductImageId::new(), *kind))
                .collect(),
        )
    }

    fn kinded(first_sentence: usize, kind: &str, image: Option<usize>) -> SceneDraft {
        SceneDraft {
            first_sentence,
            prompt: format!("Scene {first_sentence}."),
            kind: kind.into(),
            product_image: image,
            ..SceneDraft::default()
        }
    }

    /// An ad's plan of `drafts` for a product with `pictures`.
    fn ad_plan(n: &Narration, pictures: &ProductPictures, drafts: Vec<SceneDraft>) -> ScenePlan {
        ScenePlan::from_draft(
            generation(n, Provider::Claude, "{}"),
            n,
            PlanDraft {
                scenes: drafts,
                product: Some(pictures.clone()),
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn kinds(plan: &ScenePlan) -> Vec<(SceneKind, Option<ProductImageId>)> {
        plan.scenes()
            .iter()
            .map(|scene| (scene.kind(), scene.product_image()))
            .collect()
    }

    fn shot(image: ProductImageId, file: &str) -> ComposedShot {
        ComposedShot {
            file: file.into(),
            image: Some(image),
            card: None,
            aspect: AspectRatio::Vertical,
            look: Some(ShotLook::default()),
            layout: Some(ProductLayout::Card),
            tones: Vec::new(),
        }
    }

    #[test]
    fn an_ads_plan_keeps_the_kinds_its_product_allows() {
        use crate::ProductImageKind::{Photo, Screen};
        let n = narration(STORY, 0);
        let both = pictures(&[Screen, Photo]);
        let plan = ad_plan(
            &n,
            &both,
            vec![
                kinded(0, "product_in_use", None),
                kinded(1, "product_shot", Some(1)),
                kinded(2, "hero", None),
                kinded(3, "end_card", None),
            ],
        );
        assert_eq!(
            kinds(&plan),
            [
                (SceneKind::ProductInUse, None),
                (SceneKind::ProductShot, both.at(1)),
                (SceneKind::Drawn, None),
                (SceneKind::EndCard, both.first()),
            ],
            "a kind Bardo does not know is a drawn scene"
        );
        assert!(plan.scenes()[1].shows_composed_shot() && plan.scenes()[3].shows_composed_shot());
        assert!(
            !plan.scenes()[0].shows_composed_shot(),
            "the product in use is drawn"
        );

        // A product shot naming an image the product does not have shows
        // its first, and an end card before the last scene is a product
        // shot.
        let plan = ad_plan(
            &n,
            &both,
            vec![
                kinded(0, "end_card", Some(1)),
                kinded(1, "product_shot", Some(7)),
                kinded(2, "drawn", Some(0)),
            ],
        );
        assert_eq!(
            kinds(&plan),
            [
                (SceneKind::ProductShot, both.at(1)),
                (SceneKind::ProductShot, both.first()),
                (SceneKind::Drawn, None),
            ]
        );

        // Screens only: the product is never drawn in use.
        let screens = pictures(&[Screen]);
        let plan = ad_plan(
            &n,
            &screens,
            vec![
                kinded(0, "product_in_use", None),
                kinded(1, "product_shot", None),
            ],
        );
        assert_eq!(
            kinds(&plan),
            [
                (SceneKind::Drawn, None),
                (SceneKind::ProductShot, screens.first())
            ]
        );
    }

    #[test]
    fn a_product_without_an_image_gets_drawn_scenes_and_an_end_card_of_text() {
        let n = narration(STORY, 0);
        let plan = ad_plan(
            &n,
            &ProductPictures::default(),
            vec![
                kinded(0, "product_shot", Some(0)),
                kinded(1, "product_in_use", None),
                kinded(2, "end_card", Some(0)),
            ],
        );
        assert_eq!(
            kinds(&plan),
            [
                (SceneKind::Drawn, None),
                (SceneKind::Drawn, None),
                (SceneKind::EndCard, None),
            ]
        );
        // The end card is composed with no image (#281): free, never
        // drawn.
        let composed: Vec<bool> = plan
            .scenes()
            .iter()
            .map(Scene::shows_composed_shot)
            .collect();
        assert_eq!(composed, [false, false, true]);
        assert_eq!(plan.missing_images(), [0, 1], "the others are drawn");
        assert_eq!(plan.missing_shots(AspectRatio::Vertical, &[]), [2]);
    }

    #[test]
    fn a_plan_that_is_no_ads_has_drawn_scenes_whatever_the_answer_says() {
        let n = narration(STORY, 0);
        let plan = plan(
            &n,
            vec![
                kinded(0, "product_shot", Some(0)),
                kinded(1, "end_card", None),
            ],
        );
        assert_eq!(
            kinds(&plan),
            [(SceneKind::Drawn, None), (SceneKind::Drawn, None)]
        );
        assert_eq!(plan.missing_images(), [0, 1]);
    }

    #[test]
    fn a_plan_with_no_picture_has_no_miniature() {
        let n = narration(STORY, 0);
        let plan = plan(&n, vec![draft(0, "one"), draft(1, "two")]);
        assert_eq!(plan.miniature(), None);
    }

    #[test]
    fn the_first_scene_with_a_picture_stands_for_the_video() {
        let n = narration(STORY, 0);
        let mut plan = plan(
            &n,
            vec![draft(0, "one"), draft(1, "two"), draft(2, "three")],
        );
        let now = SystemTime::UNIX_EPOCH;
        // The first scene has none yet: the second's stands for the video.
        plan.scene_mut(1, now)
            .unwrap()
            .add_image(image(&n, "second.png"));
        plan.scene_mut(2, now)
            .unwrap()
            .add_image(image(&n, "third.png"));
        assert_eq!(plan.miniature(), Some(("second.png", None)));
        plan.scene_mut(0, now)
            .unwrap()
            .add_image(image(&n, "first.png"));
        assert_eq!(plan.miniature(), Some(("first.png", None)));
    }

    #[test]
    fn a_picture_waiting_for_review_never_stands_for_the_video() {
        let n = narration(STORY, 0);
        let mut plan = plan(&n, vec![draft(0, "one"), draft(1, "two")]);
        let now = SystemTime::UNIX_EPOCH;
        let scene = plan.scene_mut(0, now).unwrap();
        scene.add_image(image(&n, "kept.png"));
        // Drawn again: the new one waits, the kept one still shows.
        scene.add_image(image(&n, "new.png"));
        assert_eq!(
            scene.pending().map(|image| image.file.as_str()),
            Some("new.png")
        );
        assert_eq!(plan.miniature(), Some(("kept.png", None)));
        plan.scene_mut(0, now).unwrap().accept_image().unwrap();
        assert_eq!(plan.miniature(), Some(("new.png", None)));
    }

    #[test]
    fn a_composed_shot_stands_for_the_video() {
        let n = narration(STORY, 0);
        let photo = pictures(&[crate::ProductImageKind::Photo]);
        let image_id = photo.first().unwrap();
        let mut plan = ad_plan(
            &n,
            &photo,
            vec![kinded(0, "product_shot", None), kinded(1, "drawn", None)],
        );
        let now = SystemTime::UNIX_EPOCH;
        plan.scene_mut(1, now)
            .unwrap()
            .add_image(image(&n, "drawn.png"));
        // The shot is not composed yet: the drawn scene's picture stands.
        assert_eq!(plan.miniature(), Some(("drawn.png", None)));
        plan.scene_mut(0, now)
            .unwrap()
            .add_shot(shot(image_id, "shot.png"));
        assert_eq!(plan.miniature(), Some(("shot.png", None)));
    }

    #[test]
    fn a_composed_scene_is_neither_drawn_nor_animated_and_shows_its_own_picture() {
        let n = narration(STORY, 0);
        let photo = pictures(&[crate::ProductImageKind::Photo]);
        let image_id = photo.first().unwrap();
        let mut plan = ad_plan(
            &n,
            &photo,
            vec![kinded(0, "drawn", None), kinded(1, "product_shot", None)],
        );
        assert_eq!(plan.missing_images(), [0]);
        assert_eq!(plan.missing_shots(AspectRatio::Vertical, &[]), [1]);
        assert_eq!(plan.scenes()[1].picture(), None);

        let scene = plan.scene_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(scene.add_shot(shot(image_id, "shot-a.png")), None);
        assert_eq!(scene.picture(), Some("shot-a.png"));
        assert!(!scene.can_animate());
        assert!(scene.files().any(|file| file == "shot-a.png"));
        assert!(plan.missing_shots(AspectRatio::Vertical, &[]).is_empty());
        assert_eq!(
            plan.missing_shots(AspectRatio::Landscape, &[]),
            [1],
            "made for another shape"
        );
        assert!(plan.missing_clips().is_empty());

        // Composed again under another name, the first file can go; under
        // the same name nothing does.
        let scene = plan.scene_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(
            scene.add_shot(shot(image_id, "shot-b.png")),
            Some(shot(image_id, "shot-a.png"))
        );
        assert_eq!(scene.add_shot(shot(image_id, "shot-b.png")), None);

        // A drawn scene takes no composed picture.
        let drawn = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(
            drawn.add_shot(shot(image_id, "stray.png")),
            Some(shot(image_id, "stray.png"))
        );
        assert_eq!(drawn.picture(), None);
        draw(&mut plan, &n, 0);
        assert_eq!(plan.scenes()[0].picture(), Some("scene-0.png"));
        assert!(plan.scenes()[0].can_animate());
    }

    #[test]
    fn a_new_look_is_composed_again_and_keeps_its_picture_meanwhile() {
        let n = narration(STORY, 0);
        let photo = pictures(&[crate::ProductImageKind::Photo]);
        let image_id = photo.first().unwrap();
        let mut plan = ad_plan(
            &n,
            &photo,
            vec![kinded(0, "drawn", None), kinded(1, "product_shot", None)],
        );
        plan.scene_mut(1, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_shot(shot(image_id, "shot-a.png"));
        let look = ShotLook {
            placement: crate::ShotPlacement::Left,
            ..ShotLook::default()
        };
        let later = SystemTime::UNIX_EPOCH + Duration::from_secs(5);
        assert_eq!(plan.set_shot_look(1, look, later), Ok(true));
        assert_eq!(plan.updated_at, later);
        assert_eq!(plan.scenes()[1].look(), look);
        assert_eq!(plan.missing_shots(AspectRatio::Vertical, &[]), [1]);
        assert_eq!(plan.scenes()[1].picture(), Some("shot-a.png"));
        assert_eq!(plan.set_shot_look(1, look, later), Ok(false));
        assert_eq!(
            plan.set_shot_look(0, look, later),
            Err(SceneKindError::NotComposed)
        );
        assert_eq!(
            plan.set_shot_look(5, look, later),
            Err(SceneKindError::NoSuchScene(5))
        );

        // A picture made before looks is composed again.
        let mut old = shot(image_id, "shot-b.png");
        old.look = None;
        let scene = plan.scene_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        scene.add_shot(old);
        assert!(scene.needs_shot(AspectRatio::Vertical, &[]));
        let mut new = shot(image_id, "shot-c.png");
        new.look = Some(look);
        scene.add_shot(new);
        assert!(!scene.needs_shot(AspectRatio::Vertical, &[]));
    }

    #[test]
    fn a_picture_set_in_another_layout_than_its_image_calls_for_is_composed_again() {
        use crate::{ProductImage, ProductImageKind, ProductPicture};
        let n = narration(STORY, 0);
        let photo = pictures(&[ProductImageKind::Photo]);
        let image_id = photo.first().unwrap();
        let mut plan = ad_plan(
            &n,
            &photo,
            vec![kinded(0, "drawn", None), kinded(1, "product_shot", None)],
        );
        // A PNG header, RGBA: 800 x 800.
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(800u32.to_be_bytes());
        bytes.extend(800u32.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        let image = |kind: ProductImageKind, see_through: bool| ProductImage {
            id: image_id,
            product: crate::ProductId::new(),
            picture: ProductPicture::image(bytes.clone())
                .unwrap()
                .decided(see_through),
            kind,
            confirmed_at: SystemTime::UNIX_EPOCH,
            cutout: None,
        };
        let vertical = AspectRatio::Vertical;
        let photo = [image(ProductImageKind::Photo, false)];
        assert_eq!(
            plan.scenes()[1].shot_layout(&photo),
            Some(ProductLayout::Card)
        );
        assert_eq!(plan.scenes()[1].shot_layout(&[]), None);
        assert_eq!(plan.scenes()[0].shot_layout(&photo), None, "shows no image");

        // Composed as a card while the image was a photo.
        plan.scene_mut(1, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_shot(shot(image_id, "shot-a.png"));
        assert!(plan.missing_shots(vertical, &photo).is_empty());

        // Marked a screen: the same look now sets it in a device, so the
        // picture is out of date, and is still shown meanwhile.
        let screen = [image(ProductImageKind::Screen, false)];
        assert_eq!(plan.missing_shots(vertical, &screen), [1]);
        assert_eq!(plan.scenes()[1].picture(), Some("shot-a.png"));
        let mut device = shot(image_id, "shot-b.png");
        device.layout = Some(ProductLayout::Device);
        plan.scene_mut(1, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_shot(device);
        assert!(plan.missing_shots(vertical, &screen).is_empty());
        // Marked a photo again: out of date once more.
        assert_eq!(plan.missing_shots(vertical, &photo), [1]);

        // A photo found to be see-through stands cut out.
        let cut_out = [image(ProductImageKind::Photo, true)];
        assert_eq!(
            plan.scenes()[1].shot_layout(&cut_out),
            Some(ProductLayout::Cutout)
        );
        assert_eq!(plan.missing_shots(vertical, &cut_out), [1]);

        // A picture made before layouts were recorded is composed again.
        let mut old = shot(image_id, "shot-c.png");
        old.layout = None;
        let scene = plan.scene_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        scene.add_shot(old);
        assert!(scene.needs_shot(vertical, &photo));
        // An image that is gone has no layout to compare.
        assert!(!scene.needs_shot(vertical, &[]));
    }

    #[test]
    fn a_composed_scene_is_not_among_the_scenes_to_draw_again() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        let photo = pictures(&[crate::ProductImageKind::Photo]);
        for index in 0..2 {
            draw(&mut plan, &n, index);
        }
        let style = &VideoLook::Chosen(crate::StyleChoice::Catalog(crate::VisualStyle::ALL[0]));
        assert_eq!(plan.in_another_style(style), [0, 1]);
        plan.set_scene_kind(
            1,
            SceneKind::ProductShot,
            None,
            &photo,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(
            plan.in_another_style(style),
            [0],
            "its drawing is not shown, so it is not drawn again in the new style"
        );
        assert!(!plan.with_old_portraits().contains(&1));
    }

    #[test]
    fn a_scene_camera_is_one_line_each_and_follows_the_motion_in_the_clip_prompt() {
        let mut camera = SceneCamera::new("  low, at\nknee height ", "35 mm", "", "");
        assert_eq!(camera.position, "low, at knee height");
        assert!(!camera.set(CameraField::Lens, " 35 mm "), "unchanged");
        assert!(camera.set(CameraField::Movement, "slow push in."));
        assert_eq!(
            camera.prompt_line().unwrap(),
            "Camera position: low, at knee height. Lens: 35 mm. Camera move: slow push in."
        );
        assert!(SceneCamera::default().prompt_line().is_none());
        let long = "x".repeat(MAX_CAMERA_CHARS + 10);
        assert_eq!(
            SceneCamera::new(&long, "", "", "").position.len(),
            MAX_CAMERA_CHARS
        );

        let n = narration("One sentence.", 0);
        let mut scene = plan(&n, vec![draft(0, "A pier at dawn.")]).scenes()[0].clone();
        let plain = scene.clip_prompt();
        scene.set_camera(CameraField::Learns, "the pier is empty");
        assert_eq!(
            scene.clip_prompt(),
            format!("{plain}\nThe viewer learns: the pier is empty.")
        );
    }

    #[test]
    fn the_pictures_an_image_was_drawn_with_follow_it_through_review() {
        let n = narration("One sentence.", 0);
        let mut scene = plan(&n, vec![draft(0, "A pier at dawn.")]).scenes()[0].clone();
        let reference = |name: &str| DrawnReference {
            job: crate::ClipReferenceJob::Person,
            name: name.into(),
            file: format!("cast-{name}.png"),
        };
        scene.add_drawing_with(
            image(&n, "scene-0.png"),
            None,
            false,
            vec![reference("Ana")],
        );
        assert_eq!(scene.image_references(), [reference("Ana")]);
        scene.add_drawing_with(
            image(&n, "scene-1.png"),
            None,
            false,
            vec![reference("Rui")],
        );
        assert_eq!(scene.pending_references(), [reference("Rui")]);
        scene.reject_image().unwrap();
        assert!(scene.pending_references().is_empty());
        scene.add_drawing_with(
            image(&n, "scene-2.png"),
            None,
            false,
            vec![reference("Rui")],
        );
        scene.accept_image().unwrap();
        assert_eq!(scene.image_references(), [reference("Rui")]);
        assert!(scene.pending_references().is_empty());
    }

    #[test]
    fn a_composed_scene_is_no_reference_for_another() {
        let n = narration(STORY, 0);
        let mut plan = storyboard(&n);
        let photo = pictures(&[crate::ProductImageKind::Photo]);
        // The street scene was drawn, then made a product shot: it keeps
        // the drawing, which no other scene is drawn from.
        draw(&mut plan, &n, 1);
        plan.set_scene_kind(
            1,
            SceneKind::ProductShot,
            None,
            &photo,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert!(plan.scenes()[1].image().is_some());
        assert_eq!(plan.scene_place(1), None, "it happens nowhere");
        assert!(plan.shot_in(1, VideoLook::from_notes()).is_none());
        assert!(
            plan.reference_shots(0, VideoLook::from_notes()).is_empty(),
            "not even for the look"
        );
        // The look reference is the first drawn picture.
        draw(&mut plan, &n, 3);
        assert_eq!(
            plan.reference_shots(2, VideoLook::from_notes()),
            [(3, OtherShot::Look)]
        );

        // A scene continues from the drawn scene before it, over a
        // composed one in between.
        let mut plan = storyboard(&n);
        plan.scenes[1].place = Some(0);
        plan.scenes[2].place = Some(0);
        for index in 0..3 {
            draw(&mut plan, &n, index);
        }
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::SamePlace), (2, OtherShot::Before)]
        );
        plan.set_scene_kind(
            2,
            SceneKind::ProductShot,
            None,
            &photo,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(
            plan.reference_shots(3, VideoLook::from_notes()),
            [(0, OtherShot::SamePlace), (1, OtherShot::Before)],
            "the composed scene is skipped as the shot before"
        );
        assert!(plan.scene_cast(2).is_empty());
    }

    #[test]
    fn the_product_in_use_is_drawn_with_the_product_and_checked_before_it_moves() {
        use crate::ProductImageKind::Photo;
        let n = narration(STORY, 0);
        let now = SystemTime::UNIX_EPOCH;
        let photo = pictures(&[Photo]);
        let mut plan = ad_plan(
            &n,
            &photo,
            vec![kinded(0, "drawn", None), kinded(1, "drawn", None)],
        );
        // A drawing made without the product does not count for it.
        plan.scene_mut(0, now)
            .unwrap()
            .add_image(image(&n, "old.png"));
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::ProductInUse, None, &photo, now),
            Ok(KindChange::Drawn {
                needs_image: true,
                dropped: None,
            })
        );
        assert!(plan.missing_images().contains(&0));
        assert_eq!(plan.unchecked_products(), [0]);
        let scene = plan.scene_mut(0, now).unwrap();
        assert_eq!(scene.check_product(), Err(ProductCheckError::NotDrawn));
        assert!(!scene.needs_product_check());

        // Drawn with it, it waits for review, then for the check.
        scene.add_drawing(image(&n, "with.png"), None, true);
        assert!(scene.pending_product_drawn());
        assert!(!plan.missing_images().contains(&0));
        let scene = plan.scene_mut(0, now).unwrap();
        scene.accept_image().unwrap();
        assert!(scene.needs_product_check());
        assert!(!scene.product_checked());
        assert!(!plan.missing_clips().contains(&0), "not animated unchecked");
        let scene = plan.scene_mut(0, now).unwrap();
        assert_eq!(scene.check_product(), Ok(true));
        assert_eq!(scene.check_product(), Ok(false));
        assert!(scene.product_checked() && !scene.needs_product_check());
        assert!(plan.unchecked_products().is_empty());
        assert!(plan.missing_clips().contains(&0));

        // Its clip keeps the product still, and plays once checked.
        let scene = plan.scene_mut(0, now).unwrap();
        assert!(scene.clip_prompt().starts_with(PRODUCT_MOTION_RULE));
        let source = scene.image().unwrap().clone();
        scene.add_clip(clip(&n, "moves.mp4", &source));
        scene.accept_clip().unwrap();
        assert!(!scene.clip_checked());
        assert!(matches!(
            crate::VideoSource::of(scene),
            crate::VideoSource::Still(file) if file == "with.png"
        ));
        assert_eq!(scene.check_product_clip(), Ok(true));
        assert!(matches!(
            crate::VideoSource::of(scene),
            crate::VideoSource::Clip { .. }
        ));

        // Drawn again and accepted, it is not checked any more.
        scene.add_drawing(image(&n, "again.png"), None, true);
        scene.accept_image().unwrap();
        assert!(scene.needs_product_check());
        // Its clip, of the earlier picture, plays no more and cannot be
        // checked until the new picture is.
        assert!(!scene.clip_checked() && !scene.may_check_clip());
        assert_eq!(
            scene.check_product_clip(),
            Err(ProductCheckError::PictureUnchecked)
        );
        assert!(matches!(
            crate::VideoSource::of(scene),
            crate::VideoSource::Still(_)
        ));
        assert_eq!(plan.unchecked_products(), [0]);

        // Other scenes need no check, and their clip prompt is the motion.
        let other = plan.scene_mut(1, now).unwrap();
        assert!(other.product_checked() && other.clip_checked());
        assert_eq!(other.clip_prompt(), other.motion_prompt().as_str());
        assert_eq!(other.check_product(), Err(ProductCheckError::NotInUse));
    }

    #[test]
    fn a_scenes_kind_changes_within_what_the_product_allows() {
        use crate::ProductImageKind::{Photo, Screen};
        let n = narration(STORY, 0);
        let both = pictures(&[Screen, Photo]);
        let later = SystemTime::UNIX_EPOCH + Duration::from_secs(9);
        let mut plan = ad_plan(
            &n,
            &both,
            vec![
                kinded(0, "drawn", None),
                kinded(1, "drawn", None),
                kinded(2, "drawn", None),
            ],
        );
        draw(&mut plan, &n, 0);

        // To a product shot: composed at once, from the first image unless
        // another is named, and the drawing is kept.
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::ProductShot, None, &both, later),
            Ok(KindChange::Compose)
        );
        assert_eq!(plan.updated_at, later);
        assert_eq!(plan.scenes()[0].product_image(), both.first());
        assert!(plan.scenes()[0].image().is_some());
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::ProductShot, None, &both, later),
            Ok(KindChange::Same)
        );
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::ProductShot, both.at(1), &both, later),
            Ok(KindChange::Compose),
            "another image is another picture"
        );
        assert_eq!(
            plan.scenes()[0].picture(),
            None,
            "no picture of another image stands in for it"
        );
        plan.scene_mut(0, later)
            .unwrap()
            .add_shot(shot(both.at(1).unwrap(), "shot.png"));
        assert_eq!(plan.scenes()[0].picture(), Some("shot.png"));
        // A picture that could not be composed is not held against the
        // drawing it goes back to.
        plan.scene_mut(0, later)
            .unwrap()
            .fail(JobFailureKind::Files);

        // Away from it: the drawing it kept is there, so nothing is paid,
        // and the composed picture goes.
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::Drawn, None, &both, later),
            Ok(KindChange::Drawn {
                needs_image: false,
                dropped: Some(shot(both.at(1).unwrap(), "shot.png")),
            })
        );
        assert_eq!(plan.scenes()[0].picture(), Some("scene-0.png"));
        assert_eq!(plan.scenes()[0].shot(), None);
        assert_eq!(plan.scenes()[0].failure(), None);

        // A scene that was never drawn needs a drawing, which is the
        // user's to ask for.
        plan.set_scene_kind(1, SceneKind::ProductShot, None, &both, later)
            .unwrap();
        assert_eq!(
            plan.set_scene_kind(1, SceneKind::Drawn, None, &both, later),
            Ok(KindChange::Drawn {
                needs_image: true,
                dropped: None,
            })
        );
        assert_eq!(plan.missing_images(), [1, 2]);

        // What is not allowed changes nothing.
        let before = plan.clone();
        let screens = pictures(&[Screen]);
        assert_eq!(
            plan.set_scene_kind(1, SceneKind::ProductInUse, None, &screens, later),
            Err(SceneKindError::NotAllowed(SceneKind::ProductInUse))
        );
        assert_eq!(
            plan.set_scene_kind(
                1,
                SceneKind::ProductShot,
                None,
                &ProductPictures::default(),
                later
            ),
            Err(SceneKindError::NotAllowed(SceneKind::ProductShot))
        );
        assert_eq!(
            plan.set_scene_kind(1, SceneKind::EndCard, None, &both, later),
            Err(SceneKindError::NotLast)
        );
        assert_eq!(
            plan.set_scene_kind(
                1,
                SceneKind::ProductShot,
                Some(ProductImageId::new()),
                &both,
                later
            ),
            Err(SceneKindError::NoSuchImage)
        );
        assert_eq!(
            plan.set_scene_kind(9, SceneKind::Drawn, None, &both, later),
            Err(SceneKindError::NoSuchScene(9))
        );
        assert_eq!(plan, before);

        // The last scene can be the end card: composed, with the
        // product's image when it has one and as a card of text when not.
        assert_eq!(
            plan.set_scene_kind(2, SceneKind::EndCard, None, &both, later),
            Ok(KindChange::Compose)
        );
        let mut bare = ad_plan(
            &n,
            &ProductPictures::default(),
            vec![kinded(0, "drawn", None)],
        );
        assert_eq!(
            bare.set_scene_kind(
                0,
                SceneKind::EndCard,
                None,
                &ProductPictures::default(),
                later
            ),
            Ok(KindChange::Compose)
        );
        assert!(bare.scene(0).unwrap().shows_composed_shot());
        assert_eq!(bare.scene(0).unwrap().product_image(), None);
    }

    #[test]
    fn a_fitted_plan_keeps_its_kinds_and_composed_pictures() {
        let n = narration(STORY, 0);
        let photo = pictures(&[crate::ProductImageKind::Photo]);
        let mut plan = ad_plan(
            &n,
            &photo,
            vec![kinded(0, "drawn", None), kinded(1, "product_shot", None)],
        );
        plan.scene_mut(1, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_shot(shot(photo.first().unwrap(), "shot.png"));
        let again = Narration {
            id: NarrationId::new(),
            ..narration(STORY, 500)
        };
        let fitted = plan.fitted_to(&again, SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(kinds(&fitted), kinds(&plan));
        assert_eq!(fitted.scenes()[1].picture(), Some("shot.png"));
    }

    /// A plan of `drafts` asked with the found media `pool` (#444).
    fn found_plan(
        n: &Narration,
        pool: Vec<Option<FoundShot>>,
        drafts: Vec<SceneDraft>,
    ) -> ScenePlan {
        ScenePlan::from_draft(
            generation(n, Provider::Claude, "{}"),
            n,
            PlanDraft {
                scenes: drafts,
                found: pool,
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn showing(first_sentence: usize, found: Option<usize>, reconstruction: bool) -> SceneDraft {
        SceneDraft {
            first_sentence,
            prompt: format!("Scene {first_sentence}."),
            found,
            reconstruction,
            ..SceneDraft::default()
        }
    }

    #[test]
    fn a_plan_shows_the_found_media_its_scenes_name_by_number() {
        let n = narration(STORY, 0);
        let picture = FoundShot::picture(MediaAssetId::new(), "found.jpg");
        let footage = FoundShot::footage(
            MediaAssetId::new(),
            "found.mp4",
            Duration::from_secs(8),
            Some(StretchLimit::DEFAULT),
        );
        let plan = found_plan(
            &n,
            vec![Some(picture.clone()), Some(footage.clone()), None],
            vec![
                showing(0, Some(2), false),
                showing(1, Some(3), true),
                showing(2, Some(0), false),
                showing(3, Some(1), false),
            ],
        );
        let kinds: Vec<SceneKind> = plan.scenes().iter().map(Scene::kind).collect();
        assert_eq!(
            kinds,
            [
                SceneKind::Found,
                SceneKind::Drawn,
                SceneKind::Drawn,
                SceneKind::Found
            ],
            "a number the pool does not hold, or no longer, is a drawn scene"
        );
        assert_eq!(plan.scenes()[0].found(), Some(&footage));
        assert_eq!(plan.scenes()[3].picture(), Some("found.jpg"));
        assert!(plan.scenes()[1].is_reconstruction());
        assert!(!plan.scenes()[0].is_reconstruction());
        assert!(plan.scenes().iter().all(Scene::matches_neighbour));
        assert_eq!(
            plan.scenes()[0].prompt().as_str(),
            "Scene 0.",
            "a found scene keeps its prompt, to be drawn instead"
        );
        assert_eq!(
            plan.missing_images(),
            [1, 2],
            "a found scene is never drawn"
        );
        assert_eq!(
            plan.found_neighbours(1),
            [footage.asset],
            "the found scene before it"
        );
        assert_eq!(
            plan.found_neighbours(2),
            [picture.asset],
            "the found scene after it"
        );
        assert!(
            plan.found_neighbours(0).is_empty(),
            "a found scene is not drawn"
        );
        assert!(plan.shows_found(picture.asset));
        assert!(!plan.shows_found(MediaAssetId::new()));
        assert!(
            plan.files().next().is_none(),
            "found files are not the plan's"
        );
    }

    #[test]
    fn an_ads_plan_never_has_a_found_scene() {
        use crate::ProductImageKind::Photo;
        let n = narration(STORY, 0);
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                scenes: vec![SceneDraft {
                    kind: "found".into(),
                    ..showing(0, Some(1), false)
                }],
                product: Some(pictures(&[Photo])),
                found: vec![Some(FoundShot::picture(MediaAssetId::new(), "found.jpg"))],
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert_eq!(plan.scenes()[0].kind(), SceneKind::Drawn);
        assert!(!pictures(&[Photo]).allows(SceneKind::Found));
    }

    #[test]
    fn a_scene_turns_found_and_back_keeping_what_each_had() {
        let n = narration(STORY, 0);
        let mut plan = found_plan(&n, Vec::new(), vec![showing(0, None, false)]);
        let now = SystemTime::UNIX_EPOCH;
        plan.scene_mut(0, now)
            .unwrap()
            .add_image(image(&n, "drawn.png"));
        let footage = FoundShot::footage(
            MediaAssetId::new(),
            "found.mp4",
            Duration::from_secs(8),
            None,
        );
        assert!(plan.set_scene_found(0, footage.clone(), now).unwrap());
        assert!(!plan.set_scene_found(0, footage.clone(), now).unwrap());
        assert!(
            plan.set_found_in_point(0, Duration::from_secs(3), now)
                .unwrap()
        );
        assert_eq!(plan.scenes()[0].picture(), None);
        assert!(!plan.scenes()[0].can_animate());
        assert!(plan.missing_images().is_empty());

        let change = plan
            .set_scene_kind(0, SceneKind::Drawn, None, &ProductPictures::default(), now)
            .unwrap();
        assert_eq!(
            change,
            KindChange::Drawn {
                needs_image: false,
                dropped: None
            },
            "the drawing it had shows again, for nothing"
        );
        assert_eq!(plan.scenes()[0].picture(), Some("drawn.png"));
        assert!(plan.scenes()[0].can_animate());
        assert_eq!(
            plan.scenes()[0].found().map(|found| found.in_point),
            Some(Duration::from_secs(3)),
            "the footage is kept while drawn"
        );
        assert_eq!(
            plan.set_found_in_point(0, Duration::ZERO, now),
            Err(SceneKindError::NotFootage),
            "a drawn scene has no in point"
        );
        // Picked again, the footage keeps its in point.
        assert!(plan.set_scene_found(0, footage, now).unwrap());
        assert_eq!(
            plan.scenes()[0].found().map(|found| found.in_point),
            Some(Duration::from_secs(3))
        );
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::Found, None, &ProductPictures::default(), now),
            Err(SceneKindError::NotAllowed(SceneKind::Found)),
            "a scene turns found only with its media"
        );
        assert!(plan.set_reconstruction(0, true, now).unwrap());
        assert!(!plan.set_reconstruction(0, true, now).unwrap());
        assert!(plan.set_matches_neighbour(0, false, now).unwrap());
        assert!(!plan.scenes()[0].matches_neighbour());
        // Drawn again from the stage.
        assert!(plan.set_scene_drawn(0, now).unwrap());
        assert!(
            !plan.set_scene_drawn(0, now).unwrap(),
            "a drawn scene stays"
        );
        assert_eq!(plan.scenes()[0].picture(), Some("drawn.png"));
        assert!(plan.scenes()[0].found().is_some());
    }

    #[test]
    fn a_found_scene_whose_media_is_gone_reads_as_drawn() {
        let n = narration(STORY, 0);
        let plan = found_plan(
            &n,
            vec![Some(FoundShot::picture(MediaAssetId::new(), "found.jpg"))],
            vec![showing(0, Some(1), false)],
        );
        let scene = plan.scenes()[0]
            .clone()
            .with_kind(SceneKind::Found, None, None)
            .with_found(None);
        assert_eq!(scene.kind(), SceneKind::Drawn);
        assert!(!scene.is_undrawn());
    }

    #[test]
    fn a_drawing_with_a_neighbours_look_is_no_shot_of_its_place_for_the_others() {
        let n = narration(STORY, 0);
        let mut plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                product: None,
                found: Vec::new(),
                cast: Vec::new(),
                places: vec![somewhere("the kitchen", "A small tiled kitchen at night.")],
                scenes: (0..3)
                    .map(|start| SceneDraft {
                        place: Some(0),
                        ..cast_draft(start, "A dish in the kitchen.", Vec::new())
                    })
                    .collect(),
                composed: None,
                custom: false,
                maps: false,
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let setting = plan.place(0).unwrap().setting();
        let now = SystemTime::UNIX_EPOCH;
        let mut matched = image(&n, "matched.png");
        matched.generation.prompt = format!("{setting}\n\n{NEIGHBOUR_LOOK_LEAD} grainy film");
        plan.scene_mut(0, now).unwrap().add_image(matched);
        let mut own = image(&n, "own.png");
        own.generation.prompt = setting.to_string();
        plan.scene_mut(1, now).unwrap().add_image(own);
        assert_eq!(
            plan.reference_shots(2, VideoLook::from_notes()),
            [(1, OtherShot::Before)],
            "the matched drawing is not the place's shot"
        );
    }

    #[test]
    fn a_drawing_with_a_neighbours_look_is_no_look_for_the_others() {
        let n = narration(STORY, 0);
        let mut plan = found_plan(
            &n,
            Vec::new(),
            vec![
                showing(0, None, false),
                showing(1, None, false),
                showing(2, None, false),
            ],
        );
        let now = SystemTime::UNIX_EPOCH;
        let mut matched = image(&n, "matched.png");
        matched.generation.prompt =
            format!("A street. {NEIGHBOUR_LOOK_LEAD} grainy black and white");
        plan.scene_mut(0, now).unwrap().add_image(matched);
        plan.scene_mut(1, now)
            .unwrap()
            .add_image(image(&n, "own.png"));
        let refs = plan.reference_shots(2, VideoLook::from_notes());
        assert_eq!(
            refs,
            [(1, OtherShot::Look)],
            "the matched drawing is skipped"
        );

        let prompt = scene_image_prompt(
            "A street.",
            &[],
            &[],
            SceneSetting {
                neighbour_look: Some("  grainy black and white  "),
                ..SceneSetting::default()
            },
        );
        assert_eq!(
            prompt,
            format!("A street.\n\n{NEIGHBOUR_LOOK_LEAD} grainy black and white")
        );
        let none = scene_image_prompt(
            "A street.",
            &[],
            &[],
            SceneSetting {
                neighbour_look: Some(" "),
                ..SceneSetting::default()
            },
        );
        assert_eq!(none, "A street.");
    }

    /// Three drawn scenes, each with an image.
    fn drawn_three(n: &Narration) -> ScenePlan {
        let mut plan = plan(n, vec![draft(0, "A."), draft(1, "B."), draft(2, "C.")]);
        for (index, file) in ["a.png", "b.png", "c.png"].into_iter().enumerate() {
            plan.scene_mut(index, SystemTime::UNIX_EPOCH)
                .unwrap()
                .add_image(image(n, file));
        }
        plan
    }

    /// Gives scene `index` a follow-on clip `file` that started from
    /// `start`, in use.
    fn follow_on(plan: &mut ScenePlan, n: &Narration, index: usize, file: &str) {
        let start = plan.follow_on_from(index);
        let scene = plan.scene_mut(index, SystemTime::UNIX_EPOCH).unwrap();
        let still = scene.image().unwrap().clone();
        scene.add_clip(SceneClip {
            follows: start,
            ..clip(n, file, &still)
        });
        scene.accept_clip().unwrap();
    }

    #[test]
    fn a_follow_on_starts_from_the_newest_last_frame_of_the_scene_before() {
        let n = narration(STORY, 0);
        let mut plan = drawn_three(&n);
        assert_eq!(
            plan.follow_on_from(0),
            None,
            "the first scene has none before"
        );
        assert_eq!(
            plan.follow_on_from(1),
            Some(crate::FrameSource::Still {
                file: "a.png".into()
            })
        );
        // A clip waiting for review counts before the one the cut shows,
        // so a chain made in one run flows.
        let still = plan.scenes()[0].image().unwrap().clone();
        plan.scene_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_clip(clip(&n, "a.mp4", &still));
        let Some(crate::FrameSource::Video { file, .. }) = plan.follow_on_from(1) else {
            panic!("a frame of the waiting clip");
        };
        assert_eq!(file, "a.mp4");
        assert_eq!(
            plan.shown(0),
            crate::VideoSource::Still("a.png".into()),
            "the cut still shows the still"
        );
    }

    #[test]
    fn an_extension_goes_on_from_the_end_of_the_clip_before() {
        let n = narration(STORY, 0);
        let mut plan = drawn_three(&n);
        let context = Duration::from_secs(10);
        assert_eq!(plan.follow_on_tail(0, context), None, "nothing before");
        assert_eq!(plan.follow_on_tail(1, context), None, "a still before");
        follow_on(&mut plan, &n, 0, "a.mp4");
        let tail = plan.follow_on_tail(1, context).unwrap();
        assert_eq!(tail.file, "a.mp4");
        assert_eq!(tail.from, Duration::ZERO);
        // Up to and with the frame a follow-on would start from.
        let Some(crate::FrameSource::Video { at, .. }) = plan.follow_on_from(1) else {
            panic!("a frame of the clip");
        };
        assert_eq!(
            tail.to,
            crate::frame_time(crate::nearest_frame(at) + 1),
            "with that frame whole"
        );
        // Only the end the model looks at.
        let end = plan.follow_on_tail(1, Duration::from_secs(1)).unwrap();
        assert_eq!(end.to, tail.to);
        assert_eq!(end.length(), Duration::from_secs(1));
        // The most it may bill is what the cut shows of the scene before.
        assert_eq!(plan.length_before(0), Duration::ZERO);
        assert!(plan.length_before(1) >= tail.length());
    }

    #[test]
    fn a_follow_on_goes_stale_with_the_scene_before_and_takes_the_chain_with_it() {
        let n = narration(STORY, 0);
        let mut plan = drawn_three(&n);
        follow_on(&mut plan, &n, 1, "b.mp4");
        follow_on(&mut plan, &n, 2, "c.mp4");
        assert!(!plan.is_follow_on_stale(1) && !plan.is_follow_on_stale(2));
        assert!(matches!(plan.shown(2), crate::VideoSource::Clip { .. }));

        // Scene 1 now ends on another picture: its follow-on is stale and
        // the cut shows its still, so scene 2's is stale too.
        let still = plan.scenes()[0].image().unwrap().clone();
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.add_clip(clip(&n, "a.mp4", &still));
        assert!(
            !plan.is_follow_on_stale(1),
            "a clip waiting changes nothing"
        );
        plan.scene_mut(0, SystemTime::UNIX_EPOCH)
            .unwrap()
            .accept_clip()
            .unwrap();
        assert!(plan.is_follow_on_stale(1));
        assert!(plan.is_follow_on_stale(2));
        let shown = plan.shown_sources();
        assert_eq!(shown[1], crate::VideoSource::Still("b.png".into()));
        assert_eq!(shown[2], crate::VideoSource::Still("c.png".into()));

        // Made again in order, the chain plays again.
        follow_on(&mut plan, &n, 1, "b2.mp4");
        assert!(!plan.is_follow_on_stale(1));
        assert!(plan.is_follow_on_stale(2));
        follow_on(&mut plan, &n, 2, "c2.mp4");
        assert!(!plan.is_follow_on_stale(2));
    }

    #[test]
    fn the_follow_on_switches_change_only_when_asked() {
        let n = narration(STORY, 0);
        let mut plan = drawn_three(&n);
        let now = SystemTime::UNIX_EPOCH;
        assert!(!plan.scenes()[1].follows_on(), "off by default");
        assert!(plan.set_follow_on(1, true, now).unwrap());
        assert!(!plan.set_follow_on(1, true, now).unwrap());
        assert!(plan.set_ends_on_image(1, true, now).unwrap());
        assert!(plan.scenes()[1].follows_on() && plan.scenes()[1].ends_on_image());
        assert!(!plan.scenes()[1].extends_before(), "off by default");
        assert!(plan.set_extends_before(1, true, now).unwrap());
        assert!(!plan.set_extends_before(1, true, now).unwrap());
        assert!(plan.scenes()[1].extends_before());
        assert_eq!(plan.set_follow_on(9, true, now), Err(NoSuchScene(9)));
    }

    #[test]
    fn the_planner_s_mark_is_suggested_in_the_same_place_with_cast_in_common() {
        let n = narration(STORY, 0);
        let scene = |first, cast: Vec<usize>, place, continues| SceneDraft {
            cast,
            place,
            continues,
            ..draft(first, "A shot.")
        };
        let plan = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                cast: vec![member("Ana", "A woman."), member("Rui", "A man.")],
                places: vec![
                    somewhere("Kitchen", "A kitchen."),
                    somewhere("Yard", "A yard."),
                ],
                scenes: vec![
                    scene(0, vec![0, 1], Some(0), true),
                    scene(1, vec![1], Some(0), true),
                    scene(2, vec![0], Some(0), true),
                    scene(3, vec![0], Some(1), true),
                ],
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert!(
            !plan.scenes()[0].continues(),
            "the first scene continues nothing"
        );
        assert!(plan.suggests_follow_on(1));
        assert!(!plan.suggests_follow_on(2), "no one in common");
        assert!(!plan.suggests_follow_on(3), "another place");
        let mut on = plan.clone();
        on.set_follow_on(1, true, SystemTime::UNIX_EPOCH).unwrap();
        assert!(!on.suggests_follow_on(1), "once on, no mark");
    }

    #[test]
    fn a_follow_on_never_starts_from_a_composed_picture_or_a_clip_of_an_old_image() {
        let n = narration(STORY, 0);
        let mut plan = drawn_three(&n);
        // A clip made from an image the scene no longer has would not
        // play once used: the follow-on starts from the still.
        let old = plan.scenes()[0].image().unwrap().clone();
        let scene = plan.scene_mut(0, SystemTime::UNIX_EPOCH).unwrap();
        scene.add_clip(clip(&n, "a.mp4", &old));
        scene.add_image(image(&n, "a2.png"));
        scene.accept_image().unwrap();
        assert_eq!(
            plan.follow_on_from(1),
            Some(crate::FrameSource::Still {
                file: "a2.png".into()
            })
        );
        // A picture Bardo composed never goes to a model (ADR-0040).
        let shots = pictures(&[crate::ProductImageKind::Photo]);
        plan.set_scene_kind(
            1,
            SceneKind::ProductShot,
            None,
            &shots,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert!(plan.scenes()[1].shows_composed_shot());
        assert_eq!(plan.follow_on_from(2), None);
        // One pass gives what each call gives.
        let all = plan.follow_ons();
        for (index, (start, stale)) in all.into_iter().enumerate() {
            assert_eq!(start, plan.follow_on_from(index));
            assert_eq!(stale, plan.is_follow_on_stale(index));
        }
    }

    fn key_number(value: &str) -> Composition {
        Composition::read(&format!(
            r#"{{"format":1,"design":"key_number","value":"{value}","cue":{{"at":1,"word":"once"}}}}"#
        ))
        .unwrap()
    }

    fn composed_clip(file: &str, fingerprint: &str) -> ComposedClip {
        ComposedClip {
            file: file.into(),
            fingerprint: fingerprint.into(),
            aspect: AspectRatio::Vertical,
            length: Duration::from_secs(4),
        }
    }

    /// A plan that takes composed scenes in, `STORY`'s language and no
    /// entry, from `drafts`.
    fn composed_plan(n: &Narration, drafts: Vec<SceneDraft>) -> ScenePlan {
        ScenePlan::from_draft(
            generation(n, Provider::Claude, "{}"),
            n,
            PlanDraft {
                scenes: drafts,
                found: vec![Some(FoundShot::picture(MediaAssetId::new(), "found.jpg"))],
                composed: Some(PlannedCompositions {
                    language: ContentLanguage::English,
                    entries: Vec::new(),
                    characters: Vec::new(),
                    backdrops: Vec::new(),
                }),
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn proposing(first_sentence: usize, title: &str, cue: &str) -> SceneDraft {
        SceneDraft {
            composed: Some(serde_json::json!({
                "design": "title", "title": title, "title_cue_words": cue, "footnote": "",
                "subtitle": "", "subtitle_cue_words": ""
            })),
            ..showing(first_sentence, None, false)
        }
    }

    #[test]
    fn a_plan_takes_in_the_composed_scenes_it_can_show_as_written() {
        let n = narration("One came first. Then two went far. The end.", 0);
        let plan = composed_plan(
            &n,
            vec![
                proposing(0, "The first", "came first"),
                SceneDraft {
                    found: Some(1),
                    ..proposing(1, "Far away", "went")
                },
                proposing(2, "In 1977", ""),
            ],
        );
        let [first, second, last] = plan.scenes() else {
            panic!("{plan:?}");
        };
        assert!(first.is_composed_scene() && first.is_composition_proposed());
        assert!(!first.is_composed_by_hand());
        assert_eq!(first.prompt().as_str(), "Scene 0.", "it can be drawn");
        let cue = |scene: &Scene| {
            let composition = scene.composition().unwrap().composition().unwrap();
            composition.title_cue.clone().map(|cue| (cue.at, cue.word))
        };
        assert_eq!(cue(first), Some((1, "came".into())));
        // Counted in the scene's own words, not the narration's.
        assert_eq!(cue(second), Some((2, "went".into())));
        // Found media it named as well are kept for when it turns back.
        assert!(second.is_composed_scene() && second.found().is_some());
        // A year nobody said: drawn, with its prompt.
        assert_eq!(last.kind(), SceneKind::Drawn);
        assert_eq!(last.composition(), None);
        assert_eq!(last.prompt().as_str(), "Scene 2.");
    }

    #[test]
    fn a_plan_not_asked_for_composed_scenes_makes_none() {
        let n = narration(STORY, 0);
        let plan = found_plan(&n, Vec::new(), vec![proposing(0, "The first", "")]);
        assert_eq!(plan.scenes()[0].kind(), SceneKind::Drawn);
        assert_eq!(plan.scenes()[0].composition(), None);
        // Nor does an ad's, whatever it is given.
        let ad = ScenePlan::from_draft(
            generation(&n, Provider::Claude, "{}"),
            &n,
            PlanDraft {
                scenes: vec![proposing(0, "The first", "")],
                product: Some(pictures(&[crate::ProductImageKind::Photo])),
                composed: Some(PlannedCompositions {
                    language: ContentLanguage::English,
                    entries: Vec::new(),
                    characters: Vec::new(),
                    backdrops: Vec::new(),
                }),
                ..PlanDraft::default()
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        assert!(
            ad.scenes()
                .iter()
                .all(|scene| scene.composition().is_none())
        );
    }

    #[test]
    fn a_proposed_composition_is_the_planners_until_the_form_changes_it() {
        let n = narration(STORY, 0);
        let now = SystemTime::UNIX_EPOCH;
        let mut plan = composed_plan(&n, vec![proposing(0, "The first", "")]);
        let as_proposed = plan.scenes()[0]
            .composition()
            .and_then(StoredComposition::composition)
            .unwrap()
            .clone();
        // Turned back and composed again, or saved as it was: still its.
        plan.set_scene_drawn(0, now).unwrap();
        assert!(!plan.scenes()[0].is_composed_by_hand());
        plan.set_scene_composed(0, None, now).unwrap();
        plan.set_scene_composed(0, Some(as_proposed.clone()), now)
            .unwrap();
        assert!(!plan.scenes()[0].is_composed_by_hand());
        // Edited, and edited back: the user's.
        plan.set_scene_composed(0, Some(key_number("3")), now)
            .unwrap();
        assert!(plan.scenes()[0].is_composed_by_hand());
        plan.set_scene_composed(0, Some(as_proposed), now).unwrap();
        assert!(plan.scenes()[0].is_composed_by_hand());
        assert_eq!(plan.composed_by_hand(), 1);
    }

    #[test]
    fn a_versions_marks_last_until_the_form_saves_the_composition() {
        let n = narration(STORY, 0);
        let mut plan = found_plan(&n, Vec::new(), vec![showing(0, None, false)]);
        let now = SystemTime::UNIX_EPOCH;
        plan.set_scene_composed(0, Some(key_number("3")), now)
            .unwrap();
        let marks = ComposedMarks {
            source_text: true,
            cues_moved: true,
        };
        assert_eq!(ComposedMarks::from_bits(marks.bits()), marks);
        assert_eq!(ComposedMarks::from_bits(0), ComposedMarks::default());
        let scene = plan.scenes()[0].clone().with_composed_marks(marks);
        let mut plan = ScenePlan::restore(ScenePlanRecord {
            id: plan.id,
            project: plan.project,
            owner: plan.owner,
            narration: plan.narration,
            generation: plan.generation.clone(),
            scenes: vec![scene],
            updated_at: now,
        });
        // Turned drawn and composed again: still asking.
        plan.set_scene_drawn(0, now).unwrap();
        assert!(plan.set_scene_composed(0, None, now).unwrap());
        assert_eq!(plan.scenes()[0].composed_marks(), marks);
        // Saved from its form, even unchanged: looked at.
        assert!(
            plan.set_scene_composed(0, Some(key_number("3")), now)
                .unwrap()
        );
        assert!(!plan.scenes()[0].composed_marks().any());
        // A scene with no composition asks for nothing.
        let bare = plan.scenes()[0]
            .clone()
            .with_composition(None, None)
            .with_composed_marks(marks);
        assert!(!bare.composed_marks().any());
    }

    #[test]
    fn a_scene_turns_composed_and_back_keeping_its_drawing_clip_and_composition() {
        let n = narration(STORY, 0);
        let mut plan = found_plan(&n, Vec::new(), vec![showing(0, None, false)]);
        let now = SystemTime::UNIX_EPOCH;
        let drawn = image(&n, "drawn.png");
        let scene = plan.scene_mut(0, now).unwrap();
        scene.add_image(drawn.clone());
        scene.add_clip(clip(&n, "moving.mp4", &drawn));
        assert!(plan.scenes()[0].can_animate());

        assert_eq!(
            plan.set_scene_composed(0, None, now),
            Err(ComposeError::NoComposition),
            "nothing kept to show yet"
        );
        assert_eq!(
            plan.set_scene_composed(9, Some(key_number("3")), now),
            Err(ComposeError::NoSuchScene(9))
        );
        assert!(
            plan.set_scene_composed(0, Some(key_number("3")), now)
                .unwrap()
        );
        assert!(
            !plan
                .set_scene_composed(0, Some(key_number("3")), now)
                .unwrap()
        );
        let scene = &plan.scenes()[0];
        assert_eq!(scene.kind(), SceneKind::Composed);
        assert!(scene.is_composed_scene() && scene.is_undrawn());
        assert!(!scene.shows_composed_shot(), "not a composed picture");
        assert!(!scene.can_animate(), "never animated");
        assert!(!scene.needs_drawing());
        assert_eq!(scene.picture(), None, "never the drawing it keeps");
        assert_eq!(scene.miniature(), None, "nothing stands for it yet");
        assert_eq!(crate::VideoSource::of(scene), crate::VideoSource::Missing);
        assert!(plan.missing_images().is_empty());
        assert!(plan.missing_clips().is_empty());
        assert!(scene.needs_composing(Some("a")), "To compose: no clip yet");

        // Its clip, made for a fingerprint.
        assert_eq!(
            plan.add_composed_clip(0, composed_clip("c1.mp4", "a"), now),
            Ok(None)
        );
        let scene = &plan.scenes()[0];
        assert!(!scene.needs_composing(Some("a")));
        assert!(scene.needs_composing(Some("b")), "the fingerprint moved");
        assert!(
            !scene.needs_composing(None),
            "an unreadable one keeps its clip"
        );
        assert_eq!(
            crate::VideoSource::of(scene),
            crate::VideoSource::Clip {
                file: "c1.mp4".into(),
                length: Duration::from_secs(4),
                stretched_from: None,
                from: Duration::ZERO,
            }
        );
        // The last of its 120 frames stands for it: the first at or after
        // half a frame before that one.
        let (file, at) = scene.miniature().unwrap();
        assert_eq!(file, "c1.mp4");
        let at = at.unwrap();
        assert!(crate::frame_time(118) < at && at < crate::frame_time(119));
        assert_eq!(plan.miniature(), Some(("c1.mp4", Some(at))));
        assert!(scene.files().any(|file| file == "c1.mp4"));
        assert!(scene.files().any(|file| file == "drawn.png"));
        assert_eq!(
            plan.add_composed_clip(0, composed_clip("c2.mp4", "b"), now)
                .unwrap()
                .map(|old| old.file),
            Some("c1.mp4".into()),
            "the replaced clip's file can go"
        );

        // Back to drawn: the drawing and its clip show again, for nothing.
        assert!(plan.set_scene_drawn(0, now).unwrap());
        let scene = &plan.scenes()[0];
        assert_eq!(scene.picture(), Some("drawn.png"));
        assert_eq!(scene.miniature(), Some(("drawn.png", None)));
        assert!(scene.can_animate());
        assert!(scene.files().any(|file| file == "moving.mp4"));
        assert!(!scene.needs_composing(Some("x")), "not composed now");
        assert!(scene.composition().is_some() && scene.composed_clip().is_some());
        assert_eq!(
            plan.add_composed_clip(0, composed_clip("late.mp4", "b"), now)
                .unwrap()
                .map(|clip| clip.file),
            Some("late.mp4".into()),
            "a clip arriving after it turned back is not taken"
        );

        // Composed again: its last composition and clip.
        assert!(plan.set_scene_composed(0, None, now).unwrap());
        let scene = &plan.scenes()[0];
        assert_eq!(
            scene.composed_clip().map(|clip| clip.file.as_str()),
            Some("c2.mp4")
        );
        assert_eq!(
            scene.composition().and_then(StoredComposition::composition),
            Some(&key_number("3"))
        );
        // Found and back: kept too.
        let found = FoundShot::picture(MediaAssetId::new(), "found.jpg");
        assert!(plan.set_scene_found(0, found, now).unwrap());
        assert!(plan.scenes()[0].composition().is_some());
    }

    #[test]
    fn an_ad_scene_turns_composed_by_hand_and_back_through_its_kinds() {
        let n = narration(STORY, 0);
        let mut plan = found_plan(&n, Vec::new(), vec![showing(0, None, false)]);
        let now = SystemTime::UNIX_EPOCH;
        let pictures = pictures(&[crate::ProductImageKind::Photo]);
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::Composed, None, &pictures, now),
            Err(SceneKindError::NotAllowed(SceneKind::Composed)),
            "the ad's kinds never offer it"
        );
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::ProductShot, None, &pictures, now),
            Ok(KindChange::Compose)
        );
        let shot = ComposedShot {
            file: "shot.png".into(),
            image: plan.scenes()[0].product_image(),
            card: None,
            aspect: AspectRatio::Vertical,
            look: Some(plan.scenes()[0].look()),
            layout: Some(ProductLayout::Card),
            tones: Vec::new(),
        };
        assert_eq!(plan.scene_mut(0, now).unwrap().add_shot(shot), None);
        assert!(
            plan.set_scene_composed(0, Some(key_number("12")), now)
                .unwrap()
        );
        assert_eq!(plan.scenes()[0].picture(), None);
        assert!(!plan.scenes()[0].needs_shot(AspectRatio::Vertical, &[]));
        assert!(
            plan.scenes()[0].files().any(|file| file == "shot.png"),
            "its product shot is kept, unused"
        );
        // An adapter rebuilds the scene from bare fields: the kind first,
        // the composition after.
        let scene = &plan.scenes()[0];
        let rebuilt = scene
            .clone()
            .with_composition(None, None)
            .with_kind(
                SceneKind::Composed,
                scene.product_image(),
                scene.shot().cloned(),
            )
            .with_composition(scene.composition().cloned(), None);
        assert!(
            rebuilt.shot().is_some(),
            "and kept when the scene is rebuilt"
        );
        assert!(rebuilt.is_composed_scene());
        assert_eq!(
            plan.set_scene_kind(0, SceneKind::ProductShot, None, &pictures, now),
            Ok(KindChange::Compose)
        );
        assert_eq!(plan.scenes()[0].picture(), Some("shot.png"), "for nothing");
    }

    #[test]
    fn a_composed_scene_with_no_composition_reads_as_drawn() {
        let n = narration(STORY, 0);
        let plan = found_plan(&n, Vec::new(), vec![showing(0, None, false)]);
        let scene = plan.scenes()[0]
            .clone()
            .with_kind(SceneKind::Composed, None, None)
            .with_composition(None, Some(composed_clip("c.mp4", "a")));
        assert_eq!(scene.kind(), SceneKind::Drawn);
        assert!(!scene.is_undrawn());
        let newer = StoredComposition::read(r#"{"format":7,"design":"x"}"#.into());
        let scene = scene
            .with_kind(SceneKind::Composed, None, None)
            .with_composition(Some(newer), Some(composed_clip("c.mp4", "a")));
        assert!(scene.is_composed_scene());
        assert_eq!(
            scene.wanted_fingerprint(
                &Graphics::default(),
                AspectRatio::Vertical,
                ContentLanguage::English,
                &SceneWords::default(),
                None,
            ),
            None,
            "a newer Bardo's composition is not composed here"
        );
        assert!(!scene.needs_composing(None), "it keeps and plays its clip");
    }

    #[test]
    fn a_composed_scenes_wanted_fingerprint_reads_its_cue_on_its_words() {
        let n = narration(STORY, 0);
        let mut plan = found_plan(&n, Vec::new(), vec![showing(0, None, false)]);
        let now = SystemTime::UNIX_EPOCH;
        plan.set_scene_composed(0, Some(key_number("3")), now)
            .unwrap();
        let scene = &plan.scenes()[0];
        let fingerprint = |words: &[(&str, u64)]| {
            let words = SceneWords::new(
                words
                    .iter()
                    .map(|(word, at)| crate::SceneWord {
                        word: crate::fold_word(word),
                        start: Duration::from_millis(*at),
                    })
                    .collect(),
            );
            scene
                .wanted_fingerprint(
                    &Graphics::default(),
                    AspectRatio::Vertical,
                    ContentLanguage::English,
                    &words,
                    None,
                )
                .unwrap()
        };
        let base = fingerprint(&[("Just", 0), ("once", 200)]);
        assert_eq!(
            base,
            fingerprint(&[("Just", 0), ("once", 200), ("more", 900)])
        );
        assert_ne!(
            base,
            fingerprint(&[("Just", 0), ("once", 400)]),
            "a new narration's timing"
        );
        assert_ne!(
            base,
            fingerprint(&[("Just", 0), ("twice", 200)]),
            "the cue no longer holds"
        );
    }
}
