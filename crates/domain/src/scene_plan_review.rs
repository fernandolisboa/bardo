//! The AI review of a scene plan (#793, docs/spec/ai-reviews.md): the
//! prompts the pictures are about to be drawn from, read beside what the
//! narration says, before any picture is paid for.
//!
//! Each scene has a review of its own, kept under its plan and its number,
//! so that editing one leaves the others' standing and a new plan starts
//! with none. It is of the scene as a review reads it
//! ([`ScenePlan::check_line`]) and, for a finding that holds two scenes
//! against each other, of the other one too.

use crate::content_review::{finding_in, listed, most_serious, number_in};
use crate::{
    ContentReview, Finding, FindingKind, FindingWeight, ReviewAnswerError, ReviewKind,
    ReviewedThing, ScenePlan, ScenePlanId,
};

/// A scene as a review reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadScene {
    /// Its place in the plan, counted from 0.
    pub index: usize,
    /// What was read of it ([`ScenePlan::check_line`]).
    pub line: String,
}

/// The shape the reviewer of a plan answers in: its findings, each with the
/// number of its scene and of the one it is held against, 0 for none.
pub fn plan_review_schema() -> String {
    let kinds = FindingKind::PLAN.map(FindingKind::code);
    serde_json::json!({
        "type": "object",
        "properties": {
            "findings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "scene": {"type": "integer"},
                        "other": {"type": "integer"},
                        "kind": {"type": "string", "enum": kinds},
                        "weight": {
                            "type": "string",
                            "enum": FindingWeight::ALL.map(FindingWeight::code),
                        },
                        "what": {"type": "string"},
                        "why": {"type": "string"},
                        "mend": {"type": "string"},
                    },
                    "required": ["scene", "other", "kind", "weight", "what", "why", "mend"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["findings"],
        "additionalProperties": false,
    })
    .to_string()
}

/// One finding of an answer, on one of the scenes it was given to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneFinding {
    /// The scene it stands on, by its place in the plan.
    pub scene: usize,
    /// The one it is held against: one like it, or one that shows the same
    /// character or place otherwise.
    pub other: Option<usize>,
    pub finding: Finding,
}

/// What the reviewer's `answer` says of the scenes it `read`; those
/// `beside` were there to be compared with only. Both are places in the
/// plan, and the answer names a scene by its number there.
///
/// As with any review, a finding keeps its words when its kind or its
/// weight is off the list. One on no scene that was read is left out, for
/// it has no row to stand on, and two scenes held against each other from
/// both sides are said once.
pub fn read_plan_review(
    answer: &str,
    read: &[usize],
    beside: &[usize],
) -> Result<Vec<SceneFinding>, ReviewAnswerError> {
    let root: serde_json::Value =
        serde_json::from_str(answer).map_err(|error| ReviewAnswerError(error.to_string()))?;
    let mut found: Vec<SceneFinding> = Vec::new();
    for item in listed(&root, "findings")? {
        let Some(finding) = finding_in(item)? else {
            continue;
        };
        let number = |name| {
            number_in(item.get(name)).filter(|index| read.contains(index) || beside.contains(index))
        };
        let (mut scene, mut other) = (number("scene"), None);
        if finding.kind.is_some_and(FindingKind::holds_two_scenes) {
            other = number("other").filter(|other| Some(*other) != scene);
            // Told from the side of the one that was not to be read.
            if scene.is_none_or(|scene| !read.contains(&scene))
                && other.is_some_and(|other| read.contains(&other))
            {
                (scene, other) = (other, scene);
            }
        }
        let Some(scene) = scene.filter(|scene| read.contains(scene)) else {
            continue;
        };
        let twice = other.is_some()
            && found.iter().any(|known| {
                known.finding.kind == finding.kind
                    && ((Some(known.scene), known.other) == (Some(scene), other)
                        || (Some(known.scene), known.other) == (other, Some(scene)))
            });
        if !twice {
            found.push(SceneFinding {
                scene,
                other,
                finding,
            });
        }
    }
    Ok(found)
}

/// The review of each scene that was `read`, those nothing was `found` on
/// included; a finding's place is the scene it is held against. `like`
/// gives what they share.
pub fn plan_reviews(
    found: &[SceneFinding],
    read: &[ReadScene],
    beside: &[ReadScene],
    plan: ScenePlanId,
    like: &ContentReview,
) -> Vec<ContentReview> {
    let line_of = |index: usize| {
        read.iter()
            .chain(beside)
            .find(|scene| scene.index == index)
            .cloned()
    };
    read.iter()
        .map(|scene| {
            let mut findings: Vec<Finding> = found
                .iter()
                .filter(|found| found.scene == scene.index)
                .map(|found| Finding {
                    place: found.other,
                    ..found.finding.clone()
                })
                .collect();
            findings.sort_by_key(|finding| finding.weight);
            let findings = most_serious(findings);
            let mut against: Vec<ReadScene> = Vec::new();
            for other in findings.iter().filter_map(|finding| finding.place) {
                if !against.iter().any(|known| known.index == other) {
                    against.extend(line_of(other));
                }
            }
            ContentReview {
                thing: ReviewedThing::scene(like.thing.project, plan, scene.index),
                subject: Subject {
                    line: scene.line.clone(),
                    against,
                }
                .to_json(),
                findings,
                ..like.clone()
            }
        })
        .collect()
}

/// What the review of a scene read ([`ContentReview::subject`]).
struct Subject {
    line: String,
    /// The scenes its findings are held against.
    against: Vec<ReadScene>,
}

impl Subject {
    fn to_json(&self) -> String {
        let against: Vec<_> = self
            .against
            .iter()
            .map(|other| serde_json::json!({"scene": other.index, "line": other.line}))
            .collect();
        serde_json::json!({"line": self.line, "against": against}).to_string()
    }

    fn parse(subject: &str) -> Option<Self> {
        let root: serde_json::Value = serde_json::from_str(subject).ok()?;
        let line = |value: &serde_json::Value| Some(value.get("line")?.as_str()?.to_owned());
        Some(Self {
            line: line(&root)?,
            against: root
                .get("against")?
                .as_array()?
                .iter()
                .map(|other| {
                    Some(ReadScene {
                        index: usize::try_from(other.get("scene")?.as_u64()?).ok()?,
                        line: line(other)?,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// A review of a scene that still reads as it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandingReview {
    pub scene: usize,
    /// The scenes a finding of it was held against that read otherwise now:
    /// what it says of those is over.
    changed: Vec<usize>,
}

impl StandingReview {
    pub fn holds(&self, finding: &Finding) -> bool {
        finding
            .place
            .is_none_or(|other| !self.changed.contains(&other))
    }
}

impl ScenePlan {
    /// Whether a review of the plan reads scene `index`: one a picture is
    /// drawn for. What Bardo composes and what was found have no prompt to
    /// be held against.
    pub fn is_checked(&self, index: usize) -> bool {
        self.scenes()
            .get(index)
            .is_some_and(|scene| !scene.is_undrawn())
    }

    /// Scene `index` as a review reads it: all that decides what its
    /// picture shows, and not when it is on screen, which another take of
    /// the same words moves.
    pub fn check_line(&self, index: usize) -> Option<String> {
        let scene = self.scenes().get(index)?;
        let mut line = format!(
            "{}\n{}\n{}",
            scene.kind().code(),
            scene.text.trim(),
            scene.prompt().as_str()
        );
        let mut more = |text: &str| {
            line.push('\n');
            line.push_str(text);
        };
        if let Some(place) = self.scene_place(index).and_then(|at| self.places().get(at)) {
            more(&place.setting());
        }
        for member in self.scene_cast(index) {
            if let Ok(member) = self.cast_member(member) {
                more(&format!(
                    "{}: {}",
                    member.name,
                    member.description().as_str()
                ));
            }
        }
        if let Some(camera) = scene.camera().prompt_line() {
            more(&camera);
        }
        if scene.continues() {
            more("continues");
        }
        Some(line)
    }

    /// Scene `index` to be read, or to be compared with.
    pub fn read_scene(&self, index: usize) -> Option<ReadScene> {
        Some(ReadScene {
            index,
            line: self.check_line(index)?,
        })
    }

    /// The scene `review` is of, while it is one of this plan's that reads
    /// as it did.
    pub fn standing_review(&self, review: &ContentReview) -> Option<StandingReview> {
        if review.thing.kind != ReviewKind::ScenePlan {
            return None;
        }
        let (plan, scene) = review.thing.name.split_once(':')?;
        let scene: usize = scene.parse().ok()?;
        if plan != self.id.to_string() || !self.is_checked(scene) {
            return None;
        }
        let subject = Subject::parse(&review.subject)?;
        if self.check_line(scene)? != subject.line {
            return None;
        }
        Some(StandingReview {
            scene,
            changed: subject
                .against
                .into_iter()
                .filter(|other| self.check_line(other.index).as_ref() != Some(&other.line))
                .map(|other| other.index)
                .collect(),
        })
    }

    /// Whether `thing` is a scene of this plan, whatever it reads like.
    pub fn holds_scene(&self, thing: &ReviewedThing) -> bool {
        thing.kind == ReviewKind::ScenePlan
            && thing
                .name
                .split_once(':')
                .is_some_and(|(plan, _)| plan == self.id.to_string())
    }
}

#[cfg(test)]
#[path = "scene_plan_review_tests.rs"]
mod tests;
