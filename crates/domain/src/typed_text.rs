//! The texts of a video that are typed, then saved, and are kept with the
//! video while they are not (#951, #953).

use std::time::Duration;

use uuid::Uuid;

use crate::{CameraField, CaptureId, Network, ScenePlanId};

/// A text of a video that is typed, then saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypedText {
    Script,
    /// What should change in the script (#854).
    ScriptNote,
    MusicPrompt,
    Brief(BriefWord),
    /// An ad's text for an ad manager.
    Placement(PlacementText),
    Card(CardLine),
    Thumbnail(ThumbnailText),
    /// A network's post.
    Post(Network, PostText),
    /// A text of scene `usize` of a plan: scenes planned again are of
    /// another plan, and never take the words typed for these.
    Scene(ScenePlanId, usize, SceneText),
    /// The prompt of take `usize` of a capture, while it says that.
    Take(CaptureId, usize, Said),
    /// The title of the chapter that starts there in the narration, while
    /// it says that.
    Chapter(Duration, Said),
}

/// Words, told apart from others. Takes and chapters have no id of their
/// own and are cut and written again in place: what they say tells the one
/// a text was typed for from another that took its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Said(u64);

impl Said {
    pub fn of(words: &str) -> Self {
        // FNV-1a: the same on every machine and in every release.
        Self(
            words
                .bytes()
                .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
                }),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BriefWord {
    Offer,
    CallToAction,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlacementText {
    Primary,
    Headline,
}

/// A line of an ad's end card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardLine {
    Headline,
    SecondLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThumbnailText {
    Text,
    Prompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostText {
    Title,
    Description,
    Tags,
}

/// A text of a scene, or of who and what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SceneText {
    Image,
    Motion,
    /// A cast member's description.
    Cast(usize),
    /// A place's description.
    Place(usize),
    /// One field of the scene's camera (#605).
    Camera(CameraField),
    /// The whole form of a composed scene, written as one text (#957).
    Composed,
    /// What a custom scene must show (#958).
    Subject,
    /// The same, typed for a scene that is not custom and shows another kind
    /// since: it waits for *Custom* to be picked again.
    SubjectAside,
    /// The change asked for of a version of a custom scene, told by the
    /// version's page.
    Change(Said),
    /// The same once sent, until the scene has it: its job may stop before
    /// that, and the words are the user's again.
    ChangeSent(Said),
}

impl SceneText {
    /// Whether a form of its own holds it, not the editor the scenes share.
    pub fn has_a_form(self) -> bool {
        matches!(
            self,
            Self::Composed
                | Self::Subject
                | Self::SubjectAside
                | Self::Change(_)
                | Self::ChangeSent(_)
        )
    }
}

/// The texts whose name says all of which one it is.
const NAMED: [(TypedText, &str); 12] = [
    (TypedText::Script, "script"),
    (TypedText::ScriptNote, "script_note"),
    (TypedText::MusicPrompt, "music_prompt"),
    (TypedText::Brief(BriefWord::Offer), "brief_offer"),
    (
        TypedText::Brief(BriefWord::CallToAction),
        "brief_call_to_action",
    ),
    (TypedText::Brief(BriefWord::Link), "brief_link"),
    (
        TypedText::Placement(PlacementText::Primary),
        "placement_primary",
    ),
    (
        TypedText::Placement(PlacementText::Headline),
        "placement_headline",
    ),
    (TypedText::Card(CardLine::Headline), "card_headline"),
    (TypedText::Card(CardLine::SecondLine), "card_second_line"),
    (TypedText::Thumbnail(ThumbnailText::Text), "thumbnail_text"),
    (
        TypedText::Thumbnail(ThumbnailText::Prompt),
        "thumbnail_prompt",
    ),
];

const POST: [(PostText, &str); 3] = [
    (PostText::Title, "title"),
    (PostText::Description, "description"),
    (PostText::Tags, "tags"),
];

const CAMERA: [(CameraField, &str); 4] = [
    (CameraField::Position, "position"),
    (CameraField::Lens, "lens"),
    (CameraField::Movement, "movement"),
    (CameraField::Learns, "learns"),
];

fn code_of<T: PartialEq>(codes: &[(T, &'static str)], which: T) -> &'static str {
    codes
        .iter()
        .find(|(one, _)| *one == which)
        .map_or("", |(_, code)| code)
}

fn of_code<T: Copy>(codes: &[(T, &'static str)], code: &str) -> Option<T> {
    codes
        .iter()
        .find(|(_, known)| *known == code)
        .map(|(one, _)| *one)
}

impl TypedText {
    /// How it is stored: its name, then which one it is of, as in
    /// `post:youtube:title`.
    pub fn code(self) -> String {
        match self {
            TypedText::Post(network, text) => {
                format!("post:{}:{}", network.code(), code_of(&POST, text))
            }
            TypedText::Scene(plan, scene, text) => {
                let text = match text {
                    SceneText::Image => "image".to_owned(),
                    SceneText::Motion => "motion".to_owned(),
                    SceneText::Cast(member) => format!("cast:{member}"),
                    SceneText::Place(place) => format!("place:{place}"),
                    SceneText::Camera(field) => format!("camera:{}", code_of(&CAMERA, field)),
                    SceneText::Composed => "composed".to_owned(),
                    SceneText::Subject => "subject".to_owned(),
                    SceneText::SubjectAside => "subject_aside".to_owned(),
                    SceneText::Change(page) => format!("change:{:016x}", page.0),
                    SceneText::ChangeSent(page) => format!("change_sent:{:016x}", page.0),
                };
                format!("scene:{plan}:{scene}:{text}")
            }
            TypedText::Take(capture, take, said) => {
                format!("take:{capture}:{take}:{:016x}", said.0)
            }
            TypedText::Chapter(start, said) => {
                format!("chapter:{}:{:016x}", start.as_nanos(), said.0)
            }
            named => code_of(&NAMED, named).to_owned(),
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let parts: Vec<&str> = code.split(':').collect();
        let id = |text: &str| Uuid::parse_str(text).ok();
        let said = |text: &str| u64::from_str_radix(text, 16).ok().map(Said);
        Some(match parts.as_slice() {
            [name] => of_code(&NAMED, name)?,
            ["post", network, text] => TypedText::Post(
                Network::ALL
                    .into_iter()
                    .find(|known| known.code() == *network)?,
                of_code(&POST, text)?,
            ),
            ["scene", plan, scene, text @ ..] => TypedText::Scene(
                id(plan)?.into(),
                scene.parse().ok()?,
                match text {
                    ["image"] => SceneText::Image,
                    ["motion"] => SceneText::Motion,
                    ["cast", member] => SceneText::Cast(member.parse().ok()?),
                    ["place", place] => SceneText::Place(place.parse().ok()?),
                    ["camera", field] => SceneText::Camera(of_code(&CAMERA, field)?),
                    ["composed"] => SceneText::Composed,
                    ["subject"] => SceneText::Subject,
                    ["subject_aside"] => SceneText::SubjectAside,
                    ["change", page] => SceneText::Change(said(page)?),
                    ["change_sent", page] => SceneText::ChangeSent(said(page)?),
                    _ => return None,
                },
            ),
            ["take", capture, take, words] => {
                TypedText::Take(id(capture)?.into(), take.parse().ok()?, said(words)?)
            }
            ["chapter", start, words] => {
                TypedText::Chapter(Duration::from_nanos(start.parse().ok()?), said(words)?)
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_read_back_from_its_own_code() {
        let mut all: Vec<TypedText> = NAMED.map(|(text, _)| text).into();
        for network in Network::ALL {
            all.extend(POST.map(|(text, _)| TypedText::Post(network, text)));
        }
        let plan = ScenePlanId::new();
        for scene in [0, 12] {
            let texts = [
                SceneText::Image,
                SceneText::Motion,
                SceneText::Cast(3),
                SceneText::Place(0),
                SceneText::Composed,
                SceneText::Subject,
                SceneText::SubjectAside,
                SceneText::Change(Said::of("<html>")),
                SceneText::Change(Said::of("<html >")),
                SceneText::ChangeSent(Said::of("<html>")),
            ];
            let camera = CAMERA.map(|(field, _)| SceneText::Camera(field));
            all.extend(
                texts
                    .into_iter()
                    .chain(camera)
                    .map(|text| TypedText::Scene(plan, scene, text)),
            );
        }
        for said in ["", "The storm", "The calm"].map(Said::of) {
            all.push(TypedText::Take(CaptureId::new(), 2, said));
            all.push(TypedText::Chapter(Duration::ZERO, said));
            all.push(TypedText::Chapter(Duration::from_millis(61_250), said));
        }
        let mut codes: Vec<String> = all.iter().map(|text| text.code()).collect();
        for (text, code) in all.iter().zip(&codes) {
            assert_eq!(TypedText::from_code(code), Some(*text), "{code}");
        }
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
        for unknown in [
            "",
            "novel",
            "post:orkut:title",
            "scene:1:2:image",
            "take:x:1:0",
        ] {
            assert_eq!(TypedText::from_code(unknown), None, "{unknown}");
        }
    }
}
