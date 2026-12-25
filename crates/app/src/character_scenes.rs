//! What the form of a posed character's scene offers (#826,
//! docs/spec/posed-characters.md § *By hand*): the characters with a pose
//! in use, their sheets and poses, and the places that can stand behind
//! them. The form itself is in [`crate::composed_form`]; what a scene is
//! drawn from, in [`crate::shown_pictures`].

use std::path::PathBuf;
use std::time::SystemTime;

use bardo_domain::{
    Look, Mouth, PoseKey, PosePictureId, PoseSheet, PoseSheetId, PoseSlot, PosedCharacter,
    ReferencePictureId, ScenePlan, ShownKind, VideoLook, VideoProject, WorldItem, WorldItemId,
    WorldKind,
};

use crate::composed_form::CharacterDraft;
use crate::shown_pictures::character_of;
use crate::world::WorldError;
use crate::{Bardo, Text};

/// A pose a scene can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseChoice {
    pub key: PoseKey,
    /// The user's own name, for a pose of theirs.
    pub own: Option<String>,
    pub picture: PosePictureId,
    /// It has a mouth in use, so it speaks.
    pub speaks: bool,
}

/// A sheet with its first pose in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetChoice {
    pub sheet: PoseSheet,
    /// The channel its look's notes are of; empty for another look.
    pub channel: String,
    /// It is in the video's look.
    pub in_look: bool,
    /// The poses in use, the first pose first.
    pub poses: Vec<PoseChoice>,
}

impl SheetChoice {
    fn of(sheet: PoseSheet, look: &Look, channel: String) -> Option<Self> {
        sheet.first()?;
        let poses = sheet
            .poses()
            .into_iter()
            .filter_map(|key| {
                Some(PoseChoice {
                    key,
                    own: sheet.own_pose(key).map(|own| own.name().to_owned()),
                    picture: sheet.kept(PoseSlot::pose(key))?.id,
                    speaks: Mouth::ALL
                        .into_iter()
                        .any(|mouth| sheet.kept(PoseSlot::mouth(key, mouth)).is_some()),
                })
            })
            .collect();
        Some(Self {
            in_look: sheet.look == *look,
            channel,
            poses,
            sheet,
        })
    }

    pub fn id(&self) -> PoseSheetId {
        self.sheet.id
    }

    pub fn pose(&self, key: PoseKey) -> Option<&PoseChoice> {
        self.poses.iter().find(|pose| pose.key == key)
    }

    /// The pose of this sheet for `key` of `from`. One of Bardo's keeps its
    /// key, whether this sheet has it or not; one of the user's is found by
    /// its name, since each sheet numbers its own, and is the pose at rest
    /// when there is none.
    fn matching(&self, from: Option<&SheetChoice>, key: PoseKey) -> PoseKey {
        if !matches!(key, PoseKey::Own(_)) || from.is_some_and(|from| from.id() == self.id()) {
            return key;
        }
        let name = from.and_then(|from| Some(from.sheet.own_pose(key)?.name()));
        name.and_then(|name| {
            (self.poses.iter())
                .find(|pose| pose.own.as_deref() == Some(name))
                .map(|pose| pose.key)
        })
        .unwrap_or(PoseKey::Rest)
    }
}

/// A character a scene can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterChoice {
    pub item: WorldItem,
    /// It is in the video's *Who appears*.
    pub picked: bool,
    /// Those in the video's look first.
    pub sheets: Vec<SheetChoice>,
}

/// A place's picture in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackdropChoice {
    pub id: ReferencePictureId,
    pub place: WorldItemId,
    pub name: String,
    pub look: Look,
    /// The channel its look's notes are of; empty for another look.
    pub channel: String,
    pub in_look: bool,
    pub path: PathBuf,
    /// When it was drawn or brought in.
    pub at: SystemTime,
}

/// Everything the form of a character's scene offers in a video.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharacterChoices {
    /// The video's look, which a sheet is drawn in to match it.
    pub look: Option<Look>,
    /// Those of *Who appears* first, then the project's, then the global
    /// library's.
    pub characters: Vec<CharacterChoice>,
    /// Those in the video's look first.
    pub backdrops: Vec<BackdropChoice>,
    /// A character to open in the World, where one is drawn: the first of
    /// *Who appears* with no sheet ready, else the first there is.
    pub to_draw: Option<WorldItem>,
    /// The backdrops scenes name that are no longer in use, each with the
    /// last picture its place got.
    pub replaced: Vec<(ReferencePictureId, Option<ReferencePictureId>)>,
}

impl CharacterChoices {
    /// The character and the sheet `id` is.
    pub fn sheet(&self, id: PoseSheetId) -> Option<(&CharacterChoice, &SheetChoice)> {
        self.characters.iter().find_map(|character| {
            let sheet = character.sheets.iter().find(|sheet| sheet.id() == id)?;
            Some((character, sheet))
        })
    }

    pub fn backdrop(&self, id: ReferencePictureId) -> Option<&BackdropChoice> {
        self.backdrops.iter().find(|choice| choice.id == id)
    }

    /// Picks for `draft`, which names no character yet, the one the user
    /// most likely wants: the first of *Who appears*, in the video's look.
    pub fn pick_first(&self, draft: &mut CharacterDraft) {
        let first = self.characters.first().and_then(|it| it.sheets.first());
        if draft.sheet.is_none() {
            draft.sheet = first.map(SheetChoice::id);
        }
    }

    /// Turns `draft` to the sheet `id`, its poses matched to that one's.
    pub fn turn_to(&self, draft: &mut CharacterDraft, id: PoseSheetId) {
        let Some((_, to)) = self.sheet(id) else {
            return;
        };
        let from = draft.sheet.and_then(|from| Some(self.sheet(from)?.1));
        for shown in &mut draft.poses {
            shown.pose = to.matching(from, shown.pose);
        }
        draft.sheet = Some(id);
    }
}

impl Bardo {
    /// What a character's scene of `video` may show. What the scenes of
    /// `plan` show already is among it, archived or not.
    pub(crate) fn character_choices(
        &self,
        video: &VideoProject,
        plan: Option<&ScenePlan>,
        style: &VideoLook,
    ) -> Result<CharacterChoices, WorldError> {
        let look = self.world_book.look_of(video, style);
        let names = self.world_looks()?;
        let channel_of = |look: &Look| {
            names
                .iter()
                .find(|(known, _)| known == look)
                .map_or_else(String::new, |(_, channel)| channel.clone())
        };
        let shown: Vec<&PosedCharacter> = plan
            .iter()
            .flat_map(|plan| plan.scenes())
            .filter_map(character_of)
            .collect();
        let appears = self.who_appears(video.id)?;
        let picked: Vec<WorldItemId> = appears.picked.iter().map(|(item, _)| item.id).collect();
        let owner = self.video_owner(video)?;
        let mut items: Vec<WorldItem> = Vec::new();
        for owner in owner.map(Some).into_iter().chain([None]) {
            items.extend(self.world_book.world.characters(self.profile.id, owner)?);
        }
        items.sort_by_key(|item| {
            let place = picked.iter().position(|id| *id == item.id);
            place.unwrap_or(picked.len())
        });

        let mut choices = CharacterChoices {
            look: Some(look.clone()),
            ..CharacterChoices::default()
        };
        for item in items {
            match item.kind {
                WorldKind::Character => {
                    let mut sheets: Vec<SheetChoice> = self
                        .world_book
                        .world
                        .pose_sheets(item.id)?
                        .into_iter()
                        .filter_map(|sheet| {
                            let channel = channel_of(&sheet.look);
                            SheetChoice::of(sheet, &look, channel)
                        })
                        .collect();
                    sheets.sort_by_key(|sheet| !sheet.in_look);
                    if sheets.is_empty() && !item.is_archived() && choices.to_draw.is_none() {
                        choices.to_draw = Some(item.clone());
                    }
                    let in_plan = sheets
                        .iter()
                        .any(|sheet| shown.iter().any(|shown| shown.sheet == sheet.id()));
                    if !sheets.is_empty() && (!item.is_archived() || in_plan) {
                        choices.characters.push(CharacterChoice {
                            picked: picked.contains(&item.id),
                            item,
                            sheets,
                        });
                    }
                }
                WorldKind::Place => {
                    let folder = self.world_book.folder(item.owner_project);
                    for picture in self.world_book.world.pictures(item.id)? {
                        let in_plan = shown.iter().any(|shown| shown.backdrop == Some(picture.id));
                        if !picture.kept || (item.is_archived() && !in_plan) {
                            continue;
                        }
                        choices.backdrops.push(BackdropChoice {
                            id: picture.id,
                            place: item.id,
                            name: item.name().to_owned(),
                            in_look: picture.look == look,
                            channel: channel_of(&picture.look),
                            path: self.world_book.files.path(&folder, &picture.file),
                            look: picture.look,
                            at: picture.provenance.generated_at,
                        });
                    }
                }
                WorldKind::Object => {}
            }
        }
        choices.backdrops.sort_by_key(|backdrop| !backdrop.in_look);
        for character in shown {
            let Some(named) = character.backdrop else {
                continue;
            };
            if choices.backdrop(named).is_some()
                || choices.replaced.iter().any(|(old, _)| *old == named)
            {
                continue;
            }
            let pictures = self
                .world_book
                .shown
                .character_pictures(video.id, character)?;
            let place = pictures
                .iter()
                .find(|shown| shown.picture.kind == ShownKind::Backdrop(named))
                .and_then(|shown| shown.picture.item);
            let now = place.and_then(|place| {
                (choices.backdrops.iter())
                    .filter(|backdrop| backdrop.place == place)
                    // Which look the one that is gone was in is not kept:
                    // the last one drawn is what most likely replaced it.
                    .max_by_key(|backdrop| backdrop.at)
                    .map(|backdrop| backdrop.id)
            });
            choices.replaced.push((named, now));
        }
        Ok(choices)
    }

    /// What a pose is called on screen: the user's own name for theirs.
    pub fn pose_choice_name(&self, pose: &PoseChoice) -> String {
        match &pose.own {
            Some(own) => own.clone(),
            None => self.text(Text::PoseName(pose.key)).into_owned(),
        }
    }
}

#[cfg(test)]
mod tests;
