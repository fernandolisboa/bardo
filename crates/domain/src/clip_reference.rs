//! The references a scene's clip sees (#605): the cast portraits, the
//! place, the recurring objects and the product the scene's picture was
//! drawn with, sent to a video model that documents reference pictures,
//! each with one stated job in the clip's prompt.
//!
//! Which references go is decided here, from the model's limits: a model
//! that takes none gets the request it always got, and a reference past a
//! model's limit is left out with a line in the clip's notes. Some models
//! take references only without a first frame (Happy Wan): the scene's
//! picture then goes as the first reference, to open on as closely as the
//! model can, instead of as the exact first frame; a clip that must start
//! or end on an exact frame (a follow-on, a clip that ends on the scene's
//! image) keeps its frames and leaves the references out.

use std::fmt;

use crate::StagedImage;

/// What one reference defines in a clip, and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipReferenceJob {
    /// The scene's own picture, sent as a reference to a model that takes
    /// no first frame beside references: the opening composition.
    Opening,
    /// A person of the cast: who they are, not their pose.
    Person,
    /// A person of the cast on their three-view sheet (#680): the front,
    /// the back and a close view of the face in one picture.
    PersonSheet,
    /// The product in use: its exact look, never changed.
    Product,
    /// The place the scene happens in.
    Place,
    /// A recurring object.
    Object,
}

impl ClipReferenceJob {
    pub const ALL: [ClipReferenceJob; 6] = [
        ClipReferenceJob::Opening,
        ClipReferenceJob::Person,
        ClipReferenceJob::PersonSheet,
        ClipReferenceJob::Product,
        ClipReferenceJob::Place,
        ClipReferenceJob::Object,
    ];

    /// The stable name it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            ClipReferenceJob::Opening => "opening",
            ClipReferenceJob::Person => "person",
            ClipReferenceJob::PersonSheet => "person_sheet",
            ClipReferenceJob::Product => "product",
            ClipReferenceJob::Place => "place",
            ClipReferenceJob::Object => "object",
        }
    }

    pub fn from_code(code: &str) -> Option<ClipReferenceJob> {
        Self::ALL.into_iter().find(|job| job.code() == code)
    }

    /// Which reference is kept first when a model takes fewer than the
    /// scene has: people, then the product, the place, the objects.
    fn rank(self) -> u8 {
        match self {
            ClipReferenceJob::Opening => 0,
            ClipReferenceJob::Person | ClipReferenceJob::PersonSheet => 1,
            ClipReferenceJob::Product => 2,
            ClipReferenceJob::Place => 3,
            ClipReferenceJob::Object => 4,
        }
    }

    /// What the reference defines, for the clip's prompt.
    fn defines(self) -> &'static str {
        match self {
            ClipReferenceJob::Opening => {
                "the opening frame: composition, framing, light and look. Open on it as closely \
                 as you can"
            }
            ClipReferenceJob::Person => {
                "who this person is: face, hair, build and clothes. Not their pose, not the \
                 background"
            }
            ClipReferenceJob::PersonSheet => {
                "who this person is, drawn three times on one sheet (front, back and a close \
                 view of the face): face, hair, build and clothes. One person, never three. Not \
                 their pose, not the sheet's layout or background"
            }
            ClipReferenceJob::Product => {
                "the product's exact look: shape, label, colors and text. Never change it"
            }
            ClipReferenceJob::Place => "the place: its layout, materials and light. Not the people",
            ClipReferenceJob::Object => {
                "this object: its shape, size, material, colors and markings"
            }
        }
    }

    /// The job in a few words, for the clip's notes.
    /// The job [`Self::label`] names.
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|job| job.label() == label)
    }

    fn label(self) -> &'static str {
        match self {
            ClipReferenceJob::Opening => "the opening frame",
            ClipReferenceJob::Person => "person",
            ClipReferenceJob::PersonSheet => "person on a three-view sheet",
            ClipReferenceJob::Product => "product",
            ClipReferenceJob::Place => "place",
            ClipReferenceJob::Object => "object",
        }
    }
}

/// How a model takes reference pictures, as its provider documents it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClipReferenceLimits {
    /// The most pictures one request takes, counting the first and last
    /// frames when the model counts them together (Seedance: 30 across
    /// references and frames).
    pub images: u8,
    /// Whether it takes references beside a first frame. Without it, a
    /// request with references has no first frame (Happy Wan).
    pub with_frames: bool,
}

/// A picture the scene's picture was drawn with, by its job and name, as a
/// clip job reads it from the project folder (#605).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DrawnReference {
    pub job: ClipReferenceJob,
    /// Who or what it shows: "Ana", "the kitchen", "the cup".
    pub name: String,
    /// The file in the project folder.
    pub file: String,
}

/// One reference sent with a clip, handed to the provider ahead of the
/// submission like the first frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipReference {
    pub job: ClipReferenceJob,
    pub name: String,
    pub image: StagedImage,
    /// The picture itself, for a provider that takes it inline with the
    /// submission (Kling, #619) and stages nothing ahead: the very bytes
    /// [`Self::image`] was staged from, so a submission sent again is the
    /// same request. `None` when it can no longer be read: a provider that
    /// takes pictures inline then refuses the request rather than send
    /// another one.
    pub picture: Option<crate::ClipImage>,
}

/// Why a reference of the scene is not sent with its clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceLeftOut {
    /// The model documents no reference pictures.
    NotTaken,
    /// The clip starts or ends on an exact frame, and the model takes no
    /// references beside one.
    ExactFrames,
    /// Past the model's limit.
    OverLimit,
    /// Its file could not be read, or it is too large.
    Unreadable,
}

impl ReferenceLeftOut {
    pub const ALL: [Self; 4] = [
        Self::NotTaken,
        Self::ExactFrames,
        Self::OverLimit,
        Self::Unreadable,
    ];

    /// The reason its text names, as a clip's notes hold it.
    pub fn from_text(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|why| why.to_string() == text)
    }
}

impl fmt::Display for ReferenceLeftOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ReferenceLeftOut::NotTaken => "the model takes no reference pictures",
            ReferenceLeftOut::ExactFrames => {
                "the clip starts or ends on an exact frame, which the model takes only without \
                 references"
            }
            ReferenceLeftOut::OverLimit => "past the model's limit",
            ReferenceLeftOut::Unreadable => "its file could not be read or made small enough",
        })
    }
}

/// Which of a scene's references go with its clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceChoice<T> {
    /// Sent, in this order (after the opening frame, when it is one).
    pub sent: Vec<T>,
    pub left_out: Vec<(T, ReferenceLeftOut)>,
    /// The scene's picture goes as the first reference instead of as the
    /// first frame.
    pub opening_as_reference: bool,
}

/// The most references a clip's prompt names: each takes a line.
pub const MAX_PROMPT_REFERENCES: usize = 12;

/// The longest clip prompt any clip model takes (Higgsfield's 2500
/// characters): the motion gives way so the references and their rules
/// always fit.
pub const CLIP_PROMPT_CHARS: usize = 2500;

/// What goes with a clip of `model`'s `limits` (`None`: it takes no
/// references) from `candidates` with their jobs. `exact_frames` is set
/// when the clip must start or end on an exact frame (a follow-on, an end
/// frame). People come first, then the product, the place, the objects;
/// within a job, in the order given.
pub fn choose_clip_references<T>(
    limits: Option<ClipReferenceLimits>,
    candidates: Vec<(ClipReferenceJob, T)>,
    exact_frames: bool,
    end_frame: bool,
) -> ReferenceChoice<T> {
    let mut candidates = candidates;
    candidates.sort_by_key(|(job, _)| job.rank());
    fn all_out<T>(
        candidates: Vec<(ClipReferenceJob, T)>,
        why: ReferenceLeftOut,
    ) -> ReferenceChoice<T> {
        ReferenceChoice {
            sent: Vec::new(),
            left_out: candidates
                .into_iter()
                .map(|(_, item)| (item, why))
                .collect(),
            opening_as_reference: false,
        }
    }
    let Some(limits) = limits else {
        return all_out(candidates, ReferenceLeftOut::NotTaken);
    };
    if !limits.with_frames && (exact_frames || end_frame) {
        return all_out(candidates, ReferenceLeftOut::ExactFrames);
    }
    // The first frame, or the opening reference standing for it, and the
    // last frame each take a place.
    let frames = 1 + usize::from(end_frame && limits.with_frames);
    // Each reference takes a line of the prompt: past a dozen the lines
    // would crowd out the motion within the prompt's length.
    let room = usize::from(limits.images)
        .saturating_sub(frames)
        .min(MAX_PROMPT_REFERENCES);
    let mut sent = Vec::new();
    let mut left_out = Vec::new();
    for (_, item) in candidates {
        if sent.len() < room {
            sent.push(item);
        } else {
            left_out.push((item, ReferenceLeftOut::OverLimit));
        }
    }
    let opening_as_reference = !limits.with_frames && !sent.is_empty();
    ReferenceChoice {
        sent,
        left_out,
        opening_as_reference,
    }
}

/// The clip's prompt with its references (#605): `motion` first (a
/// provider that keeps only the start of a long prompt keeps it), then
/// what each reference defines, continuity, exclusions and a closing
/// consistency rule. With no references, `motion` as it is: what a model
/// without references always got.
pub fn clip_prompt_with_references(
    motion: &str,
    references: &[(ClipReferenceJob, &str)],
    opening_as_reference: bool,
) -> String {
    if references.is_empty() {
        return motion.to_owned();
    }
    let mut lines = vec![
        String::new(),
        String::new(),
        "References (each defines only what is named; the pictures are given in this order):"
            .to_owned(),
    ];
    let opening =
        opening_as_reference.then_some((ClipReferenceJob::Opening, "the scene's picture"));
    for (number, (job, name)) in opening
        .into_iter()
        .chain(references.iter().copied())
        .enumerate()
    {
        lines.push(format!(
            "Reference {}, {}: {}.",
            number + 1,
            name.trim().chars().take(60).collect::<String>(),
            job.defines()
        ));
    }
    lines.push(String::new());
    lines.push(
        "Continuity: everyone and everything stays where the opening frame puts them unless the \
         motion moves them; sizes stay true to each other; screen direction holds from start to \
         end."
            .to_owned(),
    );
    lines.push(
        "Exclusions: no people, objects, text or logos that neither the opening frame nor a \
         reference shows; no captions, no watermarks, no split screens."
            .to_owned(),
    );
    lines.push(
        "Consistency: every person, place, object and product looks the same in every frame as \
         in its reference."
            .to_owned(),
    );
    let block = lines.join("\n");
    let motion = motion.trim_end();
    let room = CLIP_PROMPT_CHARS.saturating_sub(block.chars().count());
    let motion = match motion.chars().count() > room {
        true => {
            let mut cut: String = motion.chars().take(room.saturating_sub(1)).collect();
            cut.push('…');
            cut
        }
        false => motion.to_owned(),
    };
    format!("{motion}{block}")
}

/// The references sent and left out, for a clip's notes: "references: 1
/// the scene's picture (the opening frame), 2 Ana (person); left out: the
/// cup (past the model's limit)". Empty when there were none.
pub fn reference_notes(
    sent: &[(ClipReferenceJob, &str)],
    opening_as_reference: bool,
    left_out: &[(&str, &str)],
) -> String {
    let opening =
        opening_as_reference.then_some((ClipReferenceJob::Opening, "the scene's picture"));
    let sent: Vec<String> = opening
        .into_iter()
        .chain(sent.iter().copied())
        .enumerate()
        .map(|(number, (job, name))| {
            format!("{} {} ({})", number + 1, note_name(name), job.label())
        })
        .collect();
    let left: Vec<String> = left_out
        .iter()
        .map(|(name, why)| format!("{} ({why})", note_name(name)))
        .collect();
    let mut parts = Vec::new();
    if !sent.is_empty() {
        parts.push(format!("references: {}", sent.join(", ")));
    }
    if !left.is_empty() {
        parts.push(format!("left out: {}", left.join(", ")));
    }
    parts.join("; ")
}

/// A clip's references as its notes record them (#605), for a reader in
/// any language: the jobs and reasons are codes, only the names are text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReferenceNotes {
    /// Sent, in order: the opening frame first when it went as one.
    pub sent: Vec<(ClipReferenceJob, String)>,
    /// Left out, with why (`None`: a reason this version does not know).
    pub left_out: Vec<(String, Option<ReferenceLeftOut>)>,
}

impl ReferenceNotes {
    pub fn is_empty(&self) -> bool {
        self.sent.is_empty() && self.left_out.is_empty()
    }
}

/// The reference notes in a clip's instructions, as [`reference_notes`]
/// wrote them there. Empty for a clip with none.
pub fn reference_notes_in(instructions: &str) -> ReferenceNotes {
    let mut notes = ReferenceNotes::default();
    // "name (why)": the last " (" opens the bracket, as names have none.
    fn split(item: &str) -> Option<(&str, &str)> {
        let (name, rest) = item.rsplit_once(" (")?;
        Some((name, rest.strip_suffix(')')?))
    }
    for part in instructions.split("; ") {
        if let Some(sent) = part.strip_prefix("references: ") {
            for item in sent.split(", ") {
                let Some((head, job)) = split(item) else {
                    continue;
                };
                let Some(job) = ClipReferenceJob::from_label(job) else {
                    continue;
                };
                // "1 Ana": the number is the order, which the list keeps.
                let name = head.split_once(' ').map_or(head, |(_, name)| name);
                notes.sent.push((job, name.to_owned()));
            }
        } else if let Some(left) = part.strip_prefix("left out: ") {
            // A reason may have a comma of its own: an item ends with its
            // bracket.
            for item in left.split_inclusive("), ") {
                if let Some((name, why)) = split(item.trim_end_matches(", ")) {
                    notes
                        .left_out
                        .push((name.to_owned(), ReferenceLeftOut::from_text(why)));
                }
            }
        }
    }
    notes
}

/// A name as the notes may hold it: their separators read as spaces.
fn note_name(name: &str) -> String {
    name.replace([';', ',', '(', ')'], " ").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDANCE: ClipReferenceLimits = ClipReferenceLimits {
        images: 4,
        with_frames: true,
    };
    const HAPPY_WAN: ClipReferenceLimits = ClipReferenceLimits {
        images: 3,
        with_frames: false,
    };

    fn scene() -> Vec<(ClipReferenceJob, &'static str)> {
        vec![
            (ClipReferenceJob::Object, "cup"),
            (ClipReferenceJob::Place, "kitchen"),
            (ClipReferenceJob::Person, "Ana"),
            (ClipReferenceJob::Person, "Rui"),
        ]
    }

    #[test]
    fn a_model_without_references_gets_none_and_says_why() {
        let choice = choose_clip_references(None, scene(), false, false);
        assert!(choice.sent.is_empty());
        assert!(!choice.opening_as_reference);
        assert_eq!(choice.left_out.len(), 4);
        assert!(
            choice
                .left_out
                .iter()
                .all(|(_, why)| *why == ReferenceLeftOut::NotTaken)
        );
    }

    #[test]
    fn people_come_first_and_the_rest_past_the_limit_is_left_out() {
        // Four pictures, one of them the first frame: three references.
        let choice = choose_clip_references(Some(SEEDANCE), scene(), false, false);
        assert_eq!(choice.sent, ["Ana", "Rui", "kitchen"]);
        assert_eq!(choice.left_out, [("cup", ReferenceLeftOut::OverLimit)]);
        assert!(!choice.opening_as_reference);
        // An end frame takes a place too.
        let choice = choose_clip_references(Some(SEEDANCE), scene(), true, true);
        assert_eq!(choice.sent, ["Ana", "Rui"]);
    }

    #[test]
    fn a_model_that_takes_references_only_without_frames_opens_on_the_picture_as_one() {
        let choice = choose_clip_references(Some(HAPPY_WAN), scene(), false, false);
        assert!(choice.opening_as_reference);
        assert_eq!(
            choice.sent,
            ["Ana", "Rui"],
            "the opening takes the first place"
        );
        // A clip on exact frames keeps them, without references.
        let choice = choose_clip_references(Some(HAPPY_WAN), scene(), true, false);
        assert!(choice.sent.is_empty() && !choice.opening_as_reference);
        assert!(
            choice
                .left_out
                .iter()
                .all(|(_, why)| *why == ReferenceLeftOut::ExactFrames)
        );
        // With nothing to send, the scene's picture stays the first frame.
        let choice = choose_clip_references::<&str>(Some(HAPPY_WAN), Vec::new(), false, false);
        assert!(!choice.opening_as_reference);
    }

    #[test]
    fn the_prompt_gives_each_reference_one_job_and_is_unchanged_without_any() {
        assert_eq!(
            clip_prompt_with_references("Slow push in.", &[], false),
            "Slow push in."
        );
        let prompt = clip_prompt_with_references(
            "Slow push in.",
            &[
                (ClipReferenceJob::Person, "Ana"),
                (ClipReferenceJob::Place, "the kitchen"),
            ],
            true,
        );
        assert!(prompt.starts_with("Slow push in.\n"));
        assert!(prompt.contains("Reference 1, the scene's picture: the opening frame"));
        assert!(prompt.contains("Reference 2, Ana: who this person is"));
        assert!(prompt.contains("Reference 3, the kitchen: the place"));
        for section in ["Continuity:", "Exclusions:", "Consistency:"] {
            assert!(prompt.contains(section), "{section}");
        }
    }

    #[test]
    fn the_notes_list_what_was_sent_and_what_was_left_out() {
        let notes = reference_notes(
            &[(ClipReferenceJob::Person, "Ana")],
            true,
            &[("the cup", &ReferenceLeftOut::OverLimit.to_string())],
        );
        assert_eq!(
            notes,
            "references: 1 the scene's picture (the opening frame), 2 Ana (person); left out: \
             the cup (past the model's limit)"
        );
        assert_eq!(reference_notes(&[], false, &[]), "");
        let instructions = format!("Image to video, 5 s, from scene-1.png; {notes}");
        assert_eq!(
            reference_notes_in(&instructions),
            ReferenceNotes {
                sent: vec![
                    (ClipReferenceJob::Opening, "the scene's picture".to_owned()),
                    (ClipReferenceJob::Person, "Ana".to_owned()),
                ],
                left_out: vec![("the cup".to_owned(), Some(ReferenceLeftOut::OverLimit))],
            }
        );
        assert!(reference_notes_in("Image to video, 5 s, from scene-1.png").is_empty());
    }

    #[test]
    fn a_name_with_the_notes_separators_still_reads_back() {
        let notes = reference_notes(
            &[(ClipReferenceJob::Person, "Ana; (the chef), Jr")],
            false,
            &[],
        );
        let read = reference_notes_in(&notes);
        assert_eq!(read.sent.len(), 1);
        assert_eq!(read.sent[0].0, ClipReferenceJob::Person);
        assert!(!read.sent[0].1.contains([';', ',', '(', ')']));
    }

    #[test]
    fn a_long_motion_gives_way_to_the_references() {
        let motion = "slow push in ".repeat(400);
        let prompt =
            clip_prompt_with_references(&motion, &[(ClipReferenceJob::Person, "Ana")], false);
        assert!(prompt.chars().count() <= CLIP_PROMPT_CHARS);
        assert!(prompt.ends_with("as in its reference."));
        assert!(prompt.contains("Reference 1, Ana"));
    }

    #[test]
    fn a_prompt_names_at_most_a_dozen_references() {
        let many: Vec<_> = (0..40).map(|n| (ClipReferenceJob::Object, n)).collect();
        let choice = choose_clip_references(
            Some(ClipReferenceLimits {
                images: 50,
                with_frames: false,
            }),
            many,
            false,
            false,
        );
        assert_eq!(choice.sent.len(), MAX_PROMPT_REFERENCES);
        assert_eq!(choice.left_out.len(), 40 - MAX_PROMPT_REFERENCES);
    }

    #[test]
    fn a_three_view_sheet_ranks_as_its_person_and_says_it_is_one_person() {
        // A sheet stands where the person's portrait stood: before the
        // place and the objects, in the order given among the people.
        let choice = choose_clip_references(
            Some(SEEDANCE),
            vec![
                (ClipReferenceJob::Place, "kitchen"),
                (ClipReferenceJob::Person, "Rui"),
                (ClipReferenceJob::PersonSheet, "Ana"),
            ],
            false,
            false,
        );
        assert_eq!(choice.sent, ["Rui", "Ana", "kitchen"]);
        let prompt = clip_prompt_with_references(
            "Slow push in.",
            &[(ClipReferenceJob::PersonSheet, "Ana")],
            false,
        );
        assert!(prompt.contains("Reference 1, Ana: who this person is, drawn three times"));
        assert!(prompt.contains("One person, never three"));
        // The notes name it, and read back as the sheet.
        let notes = reference_notes(&[(ClipReferenceJob::PersonSheet, "Ana")], false, &[]);
        assert_eq!(notes, "references: 1 Ana (person on a three-view sheet)");
        assert_eq!(
            reference_notes_in(&notes).sent,
            [(ClipReferenceJob::PersonSheet, "Ana".to_owned())]
        );
    }

    #[test]
    fn a_job_round_trips_through_its_code() {
        for job in ClipReferenceJob::ALL {
            assert_eq!(ClipReferenceJob::from_code(job.code()), Some(job));
        }
        assert_eq!(ClipReferenceJob::from_code("pose"), None);
    }

    #[test]
    fn every_reason_a_reference_stays_out_reads_back() {
        let whys = ReferenceLeftOut::ALL.map(|why| why.to_string());
        let left: Vec<_> = whys.iter().map(|why| ("Ana", why.as_str())).collect();
        let notes = reference_notes(&[], false, &left);
        let read = reference_notes_in(&format!("Follow-on, 5 s; {notes}"));
        let back: Vec<_> = read.left_out.iter().map(|(_, why)| *why).collect();
        assert_eq!(back, ReferenceLeftOut::ALL.map(Some));
        assert!(read.left_out.iter().all(|(name, _)| name == "Ana"));
    }
}
