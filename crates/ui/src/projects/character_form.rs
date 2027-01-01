//! What the form of a composed scene shows of a posed character (#826):
//! who it is, its poses on the scene's words, how it stands and what is
//! behind it. The texts beside it, *Save* and the preview are the form's
//! own ([`super::composed_scenes`]); what there is to pick comes from
//! `bardo_app`'s character scenes.

use std::collections::HashMap;
use std::sync::Arc;

use bardo_app::bardo_domain::{
    Look, MissingPicture, PoseKey, PosePictureId, PoseSheetId, ReferencePictureId, Stand, WorldItem,
};
use bardo_app::{CharacterChoice, CueSlot, DraftErrors, PoseChoice, ScenesView, SheetChoice, Text};
use gpui_kit::component::{Disableable as _, Selectable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, ObjectFit, RenderImage, SharedString, Task,
    Window, div, img,
};

use super::composed_scenes::{ComposedForm, NextButton};
use super::{OpenWorld, ProjectsScreen};
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::pose_sheet::as_image;
use crate::shell::tr;
use crate::world::WorldScreen;

/// The height of a pose in the form, and of a place; a pose is as wide as
/// three quarters of it, a place as a wide frame.
const POSE: f32 = 88.;
const PLACE: f32 = 56.;

/// The pixels a pose is made of, enough for a screen at twice the scale
/// with the interface at its largest.
const POSE_PIXELS: u32 = 264;

/// How many places show before *Show all*.
const PLACES: usize = 6;

/// What only a character's part of the form keeps.
#[derive(Default)]
pub(super) struct CharacterPart {
    /// The pose being picked: another for one of the list, or a new one.
    pub posing: Option<Posing>,
    /// Every place shows, not the first few.
    all_places: bool,
    /// The poses of the sheet, drawn small; `None` for one whose file
    /// cannot be read.
    stills: HashMap<PosePictureId, Option<Arc<RenderImage>>>,
    /// The sheet the stills are of.
    of: Option<PoseSheetId>,
    drawing: Option<Task<()>>,
}

impl CharacterPart {
    /// The pictures it holds, which leave the window's atlas with it.
    pub fn images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.stills.into_values().flatten()
    }
}

/// Which pose of the list is being picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Posing {
    Another(usize),
    New,
}

/// What a scene says when a picture it shows is gone: whether it waits for
/// a clip that cannot be made, or plays the one it has.
pub(super) fn missing_note(
    bardo: &bardo_app::Bardo,
    missing: MissingPicture,
    waits: bool,
    cx: &App,
) -> AnyElement {
    let (tone, then) = match waits {
        true => (Tone::Danger, Text::SceneCharacterMissingWaits),
        false => (Tone::Warning, Text::SceneCharacterMissingKeeps),
    };
    let what = match missing {
        MissingPicture::Sheet => Text::SceneCharacterMissingSheet,
        MissingPicture::Backdrop => Text::SceneCharacterMissingBackdrop,
        MissingPicture::File => Text::SceneCharacterMissingFile,
    };
    kit::notice(
        tone,
        format!("{} {}", bardo.text(what), bardo.text(then)),
        cx,
    )
    .into_any_element()
}

impl ProjectsScreen {
    /// Draws the poses of the sheet the form shows, small, off the
    /// window's thread and each once.
    pub(super) fn draw_pose_stills(&mut self, cx: &mut Context<Self>) {
        let (Some(form), Some(view)) = (self.composed_form.as_mut(), self.scenes.as_ref()) else {
            return;
        };
        let shown = (form.draft.character.sheet)
            .filter(|_| form.draft.design == bardo_app::bardo_domain::Design::Character)
            .and_then(|sheet| view.characters.sheet(sheet));
        let part = &mut form.character;
        let wanted: Vec<PosePictureId> = (shown.iter())
            .flat_map(|(_, sheet)| sheet.poses.iter().map(|pose| pose.picture))
            .collect();
        for (_, image) in part.stills.extract_if(|id, _| !wanted.contains(id)) {
            if let Some(image) = image {
                cx.drop_image(image, None);
            }
        }
        let of = shown.map(|(_, sheet)| sheet.id());
        let missing = wanted.iter().any(|id| !part.stills.contains_key(id));
        if !missing || (part.of == of && part.drawing.is_some()) {
            return;
        }
        part.of = of;
        let Some((character, sheet)) = shown else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let work: Vec<_> = (wanted.into_iter())
            .filter(|id| !part.stills.contains_key(id))
            .map(|id| (id, bardo.pose_still(character.item.id, &sheet.sheet, id)))
            .collect();
        part.drawing = Some(cx.spawn(async move |this, cx| {
            for (id, still) in work {
                let made = cx
                    .background_executor()
                    .spawn(async move { still?.faces(POSE_PIXELS).ok() })
                    .await;
                let image = made.and_then(|made| as_image(made.closed));
                let kept = this.update(cx, |this, cx| {
                    if let Some(form) = this.composed_form.as_mut() {
                        form.character.stills.insert(id, image);
                    }
                    cx.notify();
                });
                if kept.is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                if let Some(form) = this.composed_form.as_mut() {
                    form.character.drawing = None;
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// The character's part of the form, between its design and its texts.
    pub(super) fn character_groups(
        &self,
        form: &ComposedForm,
        view: &ScenesView,
        words: &[String],
        errors: &DraftErrors,
        locked: bool,
        cx: &Context<Self>,
    ) -> Vec<FormGroup> {
        let shown = (form.draft.character.sheet).and_then(|sheet| view.characters.sheet(sheet));
        let mut groups = vec![self.who_group(form, view, shown, locked, cx)];
        if form.draft.character.sheet.is_none() {
            return groups;
        }
        let sheet = shown.map(|(_, sheet)| sheet);
        groups.push(self.poses_group(form, view, sheet, words, errors, locked, cx));
        groups.push(self.stands_group(form, sheet, locked, cx));
        groups.push(self.behind_group(form, view, locked, cx));
        groups
    }

    /// *Open … in the World*, on the video's look.
    fn open_world_button(
        &self,
        id: &'static str,
        view: &ScenesView,
        item: Option<&WorldItem>,
        rank: kit::Rank,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let label = match item {
            Some(item) => SharedString::from(
                bardo.text_with(Text::SceneCharacterOpenItem, &[("name", item.name())]),
            ),
            None => tr(bardo, Text::SceneCharacterOpenWorld),
        };
        let item = item.cloned();
        let look = view.characters.look.clone();
        let loose = view.project.is_loose();
        kit::long_button(id, label, rank)
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(OpenWorld {
                    item: item.clone(),
                    look: look.clone(),
                    loose,
                });
            }))
            .into_any_element()
    }

    /// Who it is, in which of its sheets; how to draw one when there is
    /// none to show.
    fn who_group(
        &self,
        form: &ComposedForm,
        view: &ScenesView,
        shown: Option<(&CharacterChoice, &SheetChoice)>,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let choices = &view.characters;
        let mut group = FormGroup::new(tr(bardo, Text::SceneCharacterWho));
        let gone = form.draft.character.sheet.is_some() && shown.is_none();
        if gone {
            // The line over the scene says it when the pictures left too.
            let keeps = (view.missing_pictures.iter()).all(|(at, _)| *at != form.index);
            let says = [
                Some(Text::SceneCharacterGone),
                keeps.then_some(Text::SceneCharacterGoneKeeps),
                (!choices.characters.is_empty()).then_some(Text::SceneCharacterGonePick),
            ];
            let says: Vec<String> = (says.into_iter().flatten())
                .map(|says| bardo.text(says).into_owned())
                .collect();
            group = group.body(kit::field_note(SharedString::from(says.join(" ")), cx));
        }
        if choices.characters.is_empty() {
            let note = match choices.to_draw {
                Some(_) => Text::SceneCharacterNone,
                None => Text::SceneCharacterNoneAtAll,
            };
            return group
                .body(kit::note_said(note, bardo, cx))
                .body(h_flex().child(self.open_world_button(
                    "scene-character-draw",
                    view,
                    choices.to_draw.as_ref(),
                    kit::Rank::Secondary,
                    cx,
                )));
        }
        let firsts: Vec<_> = choices
            .characters
            .iter()
            .map(|character| character.sheets.first().map(SheetChoice::id))
            .collect();
        let characters = kit::one_of(
            "scene-character",
            choices.characters.iter().map(|character| {
                kit::Segment::from(character.item.name().to_owned()).disabled(locked)
            }),
            choices
                .characters
                .iter()
                .position(|character| shown.is_some_and(|(it, _)| it.item.id == character.item.id)),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(first) = firsts.get(*picked).copied().flatten() {
                    this.turn_to_sheet(first, cx);
                }
            }),
            cx,
        );
        group = group.field(FormField::unlabeled(characters));
        let Some((character, sheet)) = shown else {
            return group;
        };
        if character.sheets.len() > 1 {
            let sheets: Vec<_> = character.sheets.iter().map(SheetChoice::id).collect();
            let looks = kit::one_of(
                "scene-character-sheet",
                character.sheets.iter().map(|it| {
                    kit::Segment::from(sheet_name(bardo, &it.sheet.look, &it.channel))
                        .disabled(locked)
                }),
                sheets.iter().position(|id| *id == sheet.id()),
                cx.listener(move |this, picked: &usize, _, cx| {
                    if let Some(id) = sheets.get(*picked).copied() {
                        this.turn_to_sheet(id, cx);
                    }
                }),
                cx,
            );
            group = group.field(FormField::new(tr(bardo, Text::SceneCharacterSheet), looks));
        }
        if !sheet.in_look {
            let own = character.sheets.iter().find(|sheet| sheet.in_look);
            let (note, way) = match own.map(SheetChoice::id) {
                Some(own) => (
                    Text::SceneCharacterOtherStyleHas,
                    kit::button(
                        "scene-character-own-style",
                        tr(bardo, Text::SceneCharacterUseStyle),
                        kit::Rank::Secondary,
                    )
                    .disabled(locked)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.turn_to_sheet(own, cx);
                    }))
                    .into_any_element(),
                ),
                None => (
                    Text::SceneCharacterOtherStyleNone,
                    self.open_world_button(
                        "scene-character-draw-style",
                        view,
                        Some(&character.item),
                        kit::Rank::Secondary,
                        cx,
                    ),
                ),
            };
            group = group.body(
                v_flex()
                    .gap_1()
                    .child(h_flex().child(kit::chip(
                        Tone::Info,
                        tr(bardo, Text::SceneCharacterOtherStyle),
                        cx,
                    )))
                    .child(kit::note_said(note, bardo, cx))
                    .child(h_flex().child(way)),
            );
        }
        group
    }

    fn turn_to_sheet(&mut self, sheet: PoseSheetId, cx: &mut Context<Self>) {
        let Some(choices) = self.scenes.as_ref().map(|view| view.characters.clone()) else {
            return;
        };
        self.edit_composed_form(cx, |form| {
            choices.turn_to(&mut form.draft.character, sheet);
            form.character.posing = None;
        });
    }

    /// Its poses, each with the word it shows on.
    #[allow(clippy::too_many_arguments)]
    fn poses_group(
        &self,
        form: &ComposedForm,
        view: &ScenesView,
        sheet: Option<&SheetChoice>,
        words: &[String],
        errors: &DraftErrors,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let draft = &form.draft;
        let poses = &draft.character.poses;
        let mut group = FormGroup::new(tr(bardo, Text::SceneCharacterPoses));
        if poses.len() > 1 {
            group = group.note(FieldHint::always(tr(bardo, Text::SceneCharacterPosesHint)));
        }
        for (n, shown) in poses.iter().enumerate() {
            let has = sheet.and_then(|sheet| sheet.pose(shown.pose));
            // Without it the scene shows the first pose.
            let drawn = has.or_else(|| sheet.and_then(|sheet| sheet.pose(PoseKey::Rest)));
            let name = has.map_or_else(
                || tr(bardo, Text::PoseName(shown.pose)),
                |pose| SharedString::from(bardo.pose_choice_name(pose)),
            );
            let picking = form.character.posing == Some(Posing::Another(n));
            let mut about = v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(div().text_body().child(name))
                        .when(
                            draft.character.speaks && drawn.is_some_and(|pose| !pose.speaks),
                            |line| {
                                line.child(kit::chip(
                                    Tone::Neutral,
                                    tr(bardo, Text::SceneCharacterSilent),
                                    cx,
                                ))
                            },
                        ),
                )
                .child(match n {
                    0 => kit::field_note(tr(bardo, Text::SceneCharacterFromStart), cx)
                        .into_any_element(),
                    _ => self.cue_row(form, CueSlot::Pose(n), words, &view.composed, locked, cx),
                });
            if has.is_none() && sheet.is_some() {
                about = about.child(kit::field_error(
                    tr(bardo, Text::SceneCharacterPoseMissing),
                    cx,
                ));
            }
            if errors.poses.contains(&n) {
                about = about.child(kit::field_error(
                    tr(bardo, Text::SceneCharacterNeedsWord),
                    cx,
                ));
            }
            if form.poses_left_out().contains(&n) {
                about = about.child(kit::field_error(
                    tr(bardo, Text::SceneCharacterPoseLeftOut),
                    cx,
                ));
            }
            let mut buttons = h_flex().flex_wrap().gap_1();
            let adds = !words.is_empty() && sheet.is_some_and(|sheet| sheet.poses.len() > 1);
            if sheet.is_some_and(|sheet| sheet.poses.len() > 1) || has.is_none() {
                buttons = buttons.child(
                    kit::button(
                        ("scene-pose-change", n),
                        tr(bardo, Text::SceneCharacterChangePose),
                        kit::Rank::Quiet,
                    )
                    .selected(picking)
                    .disabled(locked || sheet.is_none())
                    .when_some(form.led_to(NextButton::ChangePose(n)), |button, next| {
                        button.taking_focus(next)
                    })
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.edit_composed_form(cx, |form| {
                                form.character.posing = (!picking).then_some(Posing::Another(n));
                                form.picking = None;
                            });
                        },
                    )),
                );
            }
            if poses.len() > 1 {
                buttons = buttons.child(
                    kit::button(
                        ("scene-pose-remove", n),
                        tr(bardo, Text::SceneCharacterRemovePose),
                        kit::Rank::Quiet,
                    )
                    .disabled(locked)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.edit_composed_form(cx, |form| {
                                form.draft.remove_pose(n);
                                form.picking = None;
                                form.character.posing = None;
                                // *Add a pose* is not there for a sheet with
                                // one pose, nor without words.
                                let next = match adds {
                                    true => NextButton::AddPose,
                                    false => NextButton::ChangePose(n.saturating_sub(1)),
                                };
                                form.lead_to(next, window);
                            });
                        },
                    )),
                );
            }
            about = about.child(buttons);
            let row = h_flex()
                .items_start()
                .gap_3()
                .child(pose_frame(form, drawn, cx))
                .child(about);
            group = group.body(row);
            if let Some(sheet) = sheet.filter(|_| picking) {
                group = group.body(self.pose_picker(form, sheet, Posing::Another(n), locked, cx));
            }
        }
        let Some(sheet) = sheet else {
            return group;
        };
        if words.is_empty() {
            return group.body(kit::field_note(
                tr(bardo, Text::SceneCharacterPosesNoWords),
                cx,
            ));
        }
        if !draft.can_add_pose() || sheet.poses.len() < 2 {
            return group;
        }
        let adding = form.character.posing == Some(Posing::New);
        group = group.body(
            h_flex().child(
                kit::button(
                    "scene-pose-add",
                    tr(bardo, Text::SceneCharacterAddPose),
                    kit::Rank::Secondary,
                )
                .selected(adding)
                .disabled(locked)
                .when_some(form.led_to(NextButton::AddPose), |button, next| {
                    button.taking_focus(next)
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit_composed_form(cx, |form| {
                        form.character.posing = (!adding).then_some(Posing::New);
                        form.picking = None;
                    });
                })),
            ),
        );
        if adding {
            group = group.body(self.pose_picker(form, sheet, Posing::New, locked, cx));
        }
        group
    }

    /// The sheet's poses, to pick one of.
    fn pose_picker(
        &self,
        form: &ComposedForm,
        sheet: &SheetChoice,
        posing: Posing,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let chosen = match posing {
            Posing::Another(n) => form.draft.character.poses.get(n).map(|shown| shown.pose),
            Posing::New => None,
        };
        let tiles = sheet.poses.iter().enumerate().map(|(n, pose)| {
            let key = pose.key;
            Tile {
                id: ("scene-pose-pick", n).into(),
                name: bardo.pose_choice_name(pose).into(),
                picture: pose_frame(form, Some(pose), cx),
                // Wider than the picture: a pose's name is one long word.
                width: POSE + 4.,
                chosen: chosen == Some(key),
                locked,
                on_pick: Box::new(cx.listener(move |this, _: &(), window, cx| {
                    this.edit_composed_form(cx, |form| match posing {
                        Posing::Another(n) => {
                            form.draft.set_pose(n, key);
                            form.character.posing = None;
                            form.lead_to(NextButton::ChangePose(n), window);
                        }
                        Posing::New => {
                            // Its word is the next thing to pick.
                            form.picking = form.draft.add_pose(key);
                            form.character.posing = None;
                            if let Some(slot) = form.picking {
                                form.lead_to(NextButton::PickWord(slot), window);
                            }
                        }
                    });
                })),
            }
        });
        h_flex()
            .flex_wrap()
            .items_start()
            .gap_2()
            .children(tiles)
            .into_any_element()
    }

    /// Its side, whether it is mirrored and whether its mouth moves.
    fn stands_group(
        &self,
        form: &ComposedForm,
        sheet: Option<&SheetChoice>,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let character = &form.draft.character;
        let stands = [Stand::Left, Stand::Right];
        let sides = kit::choices(
            "scene-character-stand",
            stands.map(|stand| {
                kit::Segment::from(tr(bardo, Text::SceneCharacterStand(stand))).disabled(locked)
            }),
            stands.iter().position(|stand| *stand == character.stand),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(stand) = stands.get(*picked).copied() {
                    this.edit_composed_form(cx, |form| form.draft.character.stand = stand);
                }
            }),
            cx,
        );
        let flip = kit::checkbox(
            "scene-character-flip",
            tr(bardo, Text::SceneCharacterFlip),
            character.flip,
        )
        .disabled(locked)
        .on_click(cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.edit_composed_form(cx, |form| form.draft.character.flip = on);
        }));
        let speaks = kit::checkbox(
            "scene-character-speaks",
            tr(bardo, Text::SceneCharacterSpeaks),
            character.speaks,
        )
        .disabled(locked)
        .on_click(cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.edit_composed_form(cx, |form| form.draft.character.speaks = on);
        }));
        let silent = character.speaks
            && sheet.is_some_and(|sheet| {
                !character.poses.iter().any(|shown| {
                    let pose = sheet.pose(shown.pose);
                    let pose = pose.or_else(|| sheet.pose(PoseKey::Rest));
                    pose.is_some_and(|pose| pose.speaks)
                })
            });
        FormGroup::new(tr(bardo, Text::SceneCharacterStands))
            .field(
                FormField::new(tr(bardo, Text::SceneCharacterSide), sides).hint(Some(
                    FieldHint::always(tr(bardo, Text::SceneCharacterSideNote)),
                )),
            )
            .body(flip)
            .bodies(
                (character.flip)
                    .then(|| kit::field_note(tr(bardo, Text::SceneCharacterFlipNote), cx)),
            )
            .body(speaks)
            .bodies(silent.then(|| kit::field_note(tr(bardo, Text::SceneCharacterSpeaksNone), cx)))
    }

    /// What is behind it: the channel's graphics, or a place's picture.
    fn behind_group(
        &self,
        form: &ComposedForm,
        view: &ScenesView,
        locked: bool,
        cx: &Context<Self>,
    ) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let choices = &view.characters;
        let chosen = form.draft.character.backdrop;
        let pick = |backdrop: Option<ReferencePictureId>| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.edit_composed_form(cx, |form| form.draft.character.backdrop = backdrop);
            })
        };
        let mut group = FormGroup::new(tr(bardo, Text::SceneCharacterBehind)).body(
            h_flex().child(
                // It stands over the pictures of places, so it says by
                // itself whether it is the one in force.
                kit::toggle_chip(
                    "scene-behind-graphics",
                    tr(bardo, Text::SceneCharacterBehindGraphics),
                    chosen.is_none(),
                    cx,
                )
                .disabled(locked && chosen.is_some())
                .when(!locked, |chip| chip.on_click(pick(None))),
            ),
        );
        if let Some(named) = chosen.filter(|id| choices.backdrop(*id).is_none()) {
            let newer = (choices.replaced.iter())
                .find(|(old, _)| *old == named)
                .and_then(|(_, now)| *now);
            group = match newer {
                Some(newer) => group.body(
                    v_flex()
                        .gap_1()
                        .child(kit::field_note(
                            tr(bardo, Text::SceneCharacterBehindNewer),
                            cx,
                        ))
                        .child(
                            h_flex().child(
                                kit::button(
                                    "scene-behind-newer",
                                    tr(bardo, Text::SceneCharacterBehindUseNewer),
                                    kit::Rank::Secondary,
                                )
                                .disabled(locked)
                                .on_click(pick(Some(newer))),
                            ),
                        ),
                ),
                None => group.body(kit::field_note(
                    tr(bardo, Text::SceneCharacterBehindGone),
                    cx,
                )),
            };
        }
        if choices.backdrops.is_empty() {
            return group.body(kit::field_note(
                tr(bardo, Text::SceneCharacterBehindNote),
                cx,
            ));
        }
        let all = form.character.all_places || choices.backdrops.len() <= PLACES;
        let shown = (choices.backdrops.iter().enumerate())
            .filter(|(n, place)| all || *n < PLACES || chosen == Some(place.id));
        let tiles = shown.map(|(n, place)| {
            let picture = frame(PLACE * 16. / 9., PLACE, cx).child(
                img(place.path.clone())
                    .size_full()
                    .rounded(crate::appearance::look(cx).tokens.radius)
                    .object_fit(ObjectFit::Cover),
            );
            // Its look tells two pictures of one place apart.
            let name = match place.in_look {
                true => SharedString::from(place.name.clone()),
                false => SharedString::from(format!(
                    "{} · {}",
                    place.name,
                    sheet_name(bardo, &place.look, &place.channel)
                )),
            };
            let id = place.id;
            Tile {
                id: ("scene-behind", n).into(),
                name,
                picture,
                width: PLACE * 16. / 9.,
                chosen: chosen == Some(id),
                locked,
                on_pick: Box::new(cx.listener(move |this, _: &(), _, cx| {
                    this.edit_composed_form(cx, |form| {
                        form.draft.character.backdrop = Some(id);
                    });
                })),
            }
        });
        group = group.body(h_flex().flex_wrap().items_start().gap_2().children(tiles));
        if !all {
            let n = choices.backdrops.len().to_string();
            group = group.body(
                h_flex().child(kit::line_start(
                    kit::button(
                        "scene-behind-all",
                        SharedString::from(
                            bardo.text_with(Text::SceneCharacterBehindAll, &[("n", &n)]),
                        ),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.edit_composed_form(cx, |form| form.character.all_places = true);
                    })),
                )),
            );
        }
        group
    }
}

fn sheet_name(bardo: &bardo_app::Bardo, look: &Look, channel: &str) -> SharedString {
    WorldScreen::look_name(bardo, look, channel)
}

/// A small picture's box.
fn frame(width: f32, height: f32, cx: &App) -> gpui_kit::Div {
    let t = crate::appearance::look(cx).tokens;
    div()
        .flex_none()
        .w(kit::scaled(width))
        .h(kit::scaled(height))
        .rounded(t.radius)
        .overflow_hidden()
        .border(t.border_width)
        .border_color(t.border)
        .bg(t.sunken)
}

/// A pose, small; empty until it is drawn or when its file cannot be read.
fn pose_frame(form: &ComposedForm, pose: Option<&PoseChoice>, cx: &App) -> gpui_kit::Div {
    let image = pose
        .and_then(|pose| form.character.stills.get(&pose.picture))
        .and_then(Clone::clone);
    frame(POSE * 0.75, POSE, cx)
        .children(image.map(|image| img(image).size_full().object_fit(ObjectFit::Contain)))
}

/// A picture to pick with its name under it, as the pose sheet's own are:
/// one click, one stop of the keyboard and one name for a screen reader.
#[derive(IntoElement)]
struct Tile {
    id: ElementId,
    name: SharedString,
    picture: gpui_kit::Div,
    width: f32,
    chosen: bool,
    locked: bool,
    on_pick: Box<OnPick>,
}

type OnPick = dyn Fn(&(), &mut Window, &mut App);

impl RenderOnce for Tile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = crate::appearance::look(cx);
        let t = look.tokens;
        let edge = match self.chosen {
            true => t.accent,
            false => t.border,
        };
        let content = v_flex()
            .w(kit::scaled(self.width))
            .gap_1()
            .child(self.picture.border_2().border_color(edge))
            .child(
                div()
                    .text_caption()
                    .when(self.chosen, |name| name.font_semibold())
                    .child(self.name.clone()),
            );
        if self.locked {
            return content.opacity(0.6).into_any_element();
        }
        let on_pick = self.on_pick;
        kit::choice(
            self.id,
            self.name,
            self.chosen,
            content,
            move |window, cx| on_pick(&(), window, cx),
            window,
            cx,
        )
        .rounded(t.radius)
        .into_any_element()
    }
}
