//! Found scenes on the Scenes stage (#444): what a scene shows, drawn or
//! found media; which found media; where found footage plays from; and,
//! on a drawn scene, whether it matches its found neighbour's look and
//! whether it is a reconstruction.

use crate::kit::TextRoles as _;
use std::time::Duration;

use bardo_app::bardo_domain::{MediaAssetId, Scene, SyntheticReason};
use bardo_app::{Bardo, Control, FoundMedia, ReuseNotice, Stage, Text, TourAnchor, scene_states};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, Subscription, Window, div};

use super::ProjectsScreen;
use super::scenes::field_label;
use crate::guide;
use crate::kit::{self, Tone};
use crate::parts::Notice;
use crate::shell::tr;

/// The in point scrubber of the found footage in the inspector.
pub(super) struct InPointSlider {
    index: usize,
    asset: MediaAssetId,
    last: Duration,
    /// The scene's in point when it was made: a new plan, or a save
    /// elsewhere, makes it again.
    saved: Duration,
    state: Entity<SliderState>,
    _released: Subscription,
}

/// `at` as the scrubber reads it: minutes, seconds and tenths.
fn time(at: Duration) -> String {
    let tenths = at.as_millis() / 100;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// What a piece of found media is called in a picker: its number, kind
/// and what it shows.
fn media_label(bardo: &Bardo, number: usize, media: &FoundMedia) -> SharedString {
    let kind = match media.footage {
        Some(length) => bardo.text_with(
            Text::SceneFoundFootage,
            &[("seconds", &format!("{:.1}", length.as_secs_f64()))],
        ),
        None => bardo.text(Text::SceneFoundPicture).into_owned(),
    };
    let shows: String = media.shows.chars().take(60).collect();
    let declared = if media.declared {
        format!(" ({})", bardo.text(Text::SceneFoundDeclared))
    } else {
        String::new()
    };
    SharedString::from(format!("{number} · {kind}{declared} · {shows}"))
}

/// The reuse share as a line, with the notice above the threshold: shown
/// at Edit and in the render, upload and export reviews. It never blocks.
pub(crate) fn reuse_notice(bardo: &Bardo, reuse: Option<&ReuseNotice>) -> Option<Notice> {
    let reuse = reuse?;
    let percent = reuse.percent().to_string();
    if reuse.over() {
        let threshold = reuse.threshold.percent().to_string();
        return Some(Notice::new(
            "reuse",
            Tone::Warning,
            bardo.text_with(
                Text::ReuseShareOver,
                &[("percent", &percent), ("threshold", &threshold)],
            ),
            bardo.text_with(
                Text::ReuseNoticeOver,
                &[("percent", &percent), ("threshold", &threshold)],
            ),
        ));
    }
    Some(
        Notice::brief(
            "reuse",
            Tone::Neutral,
            bardo.text_with(Text::ReuseShareLine, &[("percent", &percent)]),
        )
        .info(guide::info(
            bardo,
            "reuse-share-info",
            tr(bardo, Text::ReuseShareHint),
            guide::refs::EDITOR_REUSE,
        )),
    )
}

/// Why the synthetic-content disclosure starts on, as a review lists it
/// beside the switch (#444).
pub(crate) fn synthetic_reasons(bardo: &Bardo, reasons: &[SyntheticReason]) -> Option<Notice> {
    if reasons.is_empty() {
        return None;
    }
    let short = tr(bardo, Text::AttentionSynthetic);
    // A highlight's reasons are sentences of their own (#714, #715, #718).
    let sentence = |reason: &SyntheticReason| {
        matches!(
            reason,
            SyntheticReason::ChangedVoice | SyntheticReason::NarratedPart | SyntheticReason::Dub
        )
    };
    if reasons.iter().all(sentence) {
        let mut says = reasons
            .iter()
            .map(|reason| tr(bardo, Text::SyntheticReasonName(*reason)));
        let notice = Notice::new("synthetic", Tone::Neutral, short, says.next()?);
        return Some(says.fold(notice, |notice, says| {
            notice.body(div().text_caption().child(says))
        }));
    }
    Some(
        Notice::new(
            "synthetic",
            Tone::Neutral,
            short,
            tr(bardo, Text::SyntheticReasonsTitle),
        )
        .body(
            v_flex()
                .gap_1()
                .text_caption()
                .children(reasons.iter().map(|reason| {
                    div().child(SharedString::from(format!(
                        "• {}",
                        bardo.text(Text::SyntheticReasonName(*reason))
                    )))
                })),
        ),
    )
}

impl ProjectsScreen {
    /// Keeps the in point scrubber on the found footage the inspector
    /// shows, made again when another scene or piece is shown.
    pub(super) fn prepare_found_slider(
        &mut self,
        stage: Stage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.scenes.as_ref().and_then(|view| {
            if stage != Stage::Scenes {
                return None;
            }
            let states = scene_states(view, stage);
            let index = self.shown_scene_index(&states)?;
            let scene = view.plan.as_ref()?.scenes().get(index)?;
            let found = scene.found().filter(|_| scene.is_found())?;
            found
                .is_footage()
                .then(|| (index, found.asset, found.last_in_point(), found.in_point))
        });
        let Some((index, asset, last, in_point)) = shown else {
            self.found_slider = None;
            return;
        };
        if self.found_slider.as_ref().is_some_and(|slider| {
            slider.index == index
                && slider.asset == asset
                && slider.last == last
                && slider.saved == in_point
        }) {
            return;
        }
        let state = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(last.as_secs_f32().max(0.1))
                .step(0.1)
                .default_value(in_point.as_secs_f32())
        });
        let released = cx.subscribe_in(&state, window, move |this, _, event, window, cx| {
            if let SliderEvent::Release(value) = event {
                let at = Duration::from_secs_f32(value.start().max(0.));
                let saved = this.scene_action(window, cx, |bardo, id| {
                    bardo.set_found_in_point(id, index, at)
                });
                // Not saved: the scrubber goes back to the scene's in point.
                if saved.is_none() {
                    this.found_slider = None;
                    cx.notify();
                }
            }
        });
        self.found_slider = Some(InPointSlider {
            index,
            asset,
            last,
            saved: in_point,
            state,
            _released: released,
        });
    }

    /// What a scene of a video that is no ad shows (#444): drawn or found
    /// media, which media, where footage plays from; on a drawn scene,
    /// matching its found neighbour and the reconstruction mark. `None`
    /// for an ad, and where none of it applies.
    pub(super) fn render_scene_found(
        &self,
        index: usize,
        scene: &Scene,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.scenes.as_ref()?;
        if view.project.is_ad() {
            return None;
        }
        let plan = view.plan.as_ref()?;
        // While *Custom* is being filled in, the scene shows as one.
        let writing = self.shows_custom(index, scene);
        // So it does as *Composed* while a composed form is open on it,
        // which leaves the media it found one press away.
        let composing = !writing && (scene.is_composed_scene() || self.composed_form_open(index));
        let found = scene.is_found() && !writing && !composing;
        // Composed is offered to every scene (#473), found media while
        // the dossier has some.
        let in_3d = scene.is_three_d_scene() && !writing && !composing;
        let drawn = !found && !composing && !writing && !in_3d;
        let offers_found = !view.found.is_empty() || scene.is_found();
        // Only a neighbour whose media has a look line to send: a declared
        // import or an unreviewed piece has none.
        let next_to_found = [index.checked_sub(1), Some(index + 1)]
            .into_iter()
            .flatten()
            .filter_map(|other| plan.scenes().get(other))
            .filter(|other| other.is_found())
            .filter_map(|other| other.found())
            .any(|shot| {
                view.found
                    .iter()
                    .any(|media| media.asset == shot.asset && media.look.is_some())
            });
        let neighbour = drawn && next_to_found;
        let reconstruction = drawn && view.real_facts;
        // A clip job saving a scene meanwhile would be written over.
        let locked = busy || view.is_animating();
        let composed = self.composed_choice(index, scene, locked, cx);
        let (custom, no_custom) = self.custom_choice(index, scene, locked, cx);
        let in_3d = self.three_d_choice(index, scene, in_3d, locked, cx);
        let view = self.scenes.as_ref()?;
        let bardo = self.bardo.read(cx);
        let kept = scene
            .found()
            .map(|found| found.asset)
            .filter(|asset| view.found.iter().any(|media| media.asset == *asset))
            .or_else(|| view.found.first().map(|media| media.asset));
        let mut body = v_flex().gap_2();
        {
            let label = h_flex()
                .gap_1()
                .items_center()
                .child(field_label(tr(bardo, Text::SceneShowsLabel)))
                .child(guide::info(
                    bardo,
                    ("scene-found-info", index),
                    tr(bardo, Text::SceneShowsHint),
                    guide::refs::SCENES_FOUND,
                ));
            let mut offers = vec![Offer {
                segment: kit::Segment::from(tr(bardo, Text::SceneShowsDrawn)).disabled(locked),
                chosen: drawn,
                on_pick: Box::new(move |this, window, cx| {
                    this.close_new_composed_form(index, cx);
                    this.put_new_custom_aside(index, cx);
                    this.scene_action(window, cx, |bardo, id| bardo.set_scene_drawn(id, index));
                }),
            }];
            if offers_found {
                offers.push(Offer {
                    segment: kit::Segment::from(tr(bardo, Text::SceneShowsFound))
                        .disabled(kept.is_none() || locked),
                    chosen: found,
                    on_pick: Box::new(move |this, window, cx| {
                        this.close_new_composed_form(index, cx);
                        this.put_new_custom_aside(index, cx);
                        if let Some(asset) = kept {
                            this.scene_action(window, cx, |bardo, id| {
                                bardo.set_scene_found(id, index, asset)
                            });
                        }
                    }),
                });
            }
            offers.extend([composed, custom]);
            offers.extend(in_3d);
            let choices = offered(format!("scene-shows-{index}"), offers, cx);
            body = body.child(kit::anchor(
                TourAnchor::Control(Control::SceneFound),
                v_flex()
                    .gap_1()
                    .child(label)
                    .child(choices)
                    .children(no_custom),
            ));
            if found && view.found.is_empty() {
                body = body.child(div().text_caption().child(tr(bardo, Text::SceneFoundNone)));
            }
        }
        if found {
            let current = scene.found().map(|found| found.asset);
            let assets: Vec<_> = view.found.iter().map(|media| media.asset).collect();
            body = body.child(
                v_flex()
                    .gap_1()
                    .child(field_label(tr(bardo, Text::SceneFoundPick)))
                    .child(kit::choices_in_columns(
                        format!("scene-found-media-{index}"),
                        view.found.iter().enumerate().map(|(n, media)| {
                            kit::Segment::from(media_label(bardo, n + 1, media)).disabled(locked)
                        }),
                        assets.iter().position(|asset| current == Some(*asset)),
                        1,
                        cx.listener(move |this, picked: &usize, window, cx| {
                            if let Some(asset) = assets.get(*picked).copied() {
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.set_scene_found(id, index, asset)
                                });
                            }
                        }),
                        cx,
                    )),
            );
            if let Some(shot) = scene.found().filter(|shot| shot.is_footage()) {
                let slider = self
                    .found_slider
                    .as_ref()
                    .filter(|slider| slider.index == index && slider.asset == shot.asset);
                let at = slider.map_or(shot.in_point, |slider| {
                    Duration::from_secs_f32(slider.state.read(cx).value().start().max(0.))
                });
                body = body.child(
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(field_label(SharedString::from(
                                    bardo.text_with(Text::SceneInPoint, &[("time", &time(at))]),
                                )))
                                .child(guide::info(
                                    bardo,
                                    ("scene-in-point-info", index),
                                    tr(bardo, Text::SceneInPointHint),
                                    guide::refs::SCENES_FOUND,
                                )),
                        )
                        .children(slider.map(|slider| {
                            kit::called(
                                ("scene-in-point", index),
                                bardo.text_with(Text::SceneInPoint, &[("time", &time(at))]),
                                Slider::new(&slider.state).horizontal().disabled(locked),
                            )
                        })),
                );
                let length = scene.duration();
                if scene.footage_holds() {
                    body = body.child(
                        kit::notice(Tone::Warning, tr(bardo, Text::SceneFootageHolds), cx)
                            .text_caption(),
                    );
                } else if shot.played_over(length) > shot.left() {
                    body = body.child(
                        div()
                            .text_caption()
                            .child(tr(bardo, Text::SceneFootageSlowed)),
                    );
                }
            }
        }
        if neighbour {
            body = body.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        kit::checkbox(
                            ("scene-match-neighbour", index),
                            tr(bardo, Text::SceneMatchNeighbour),
                            scene.matches_neighbour(),
                        )
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, checked: &bool, window, cx| {
                                let on = *checked;
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.set_matches_neighbour(id, index, on)
                                });
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        ("scene-neighbour-info", index),
                        tr(bardo, Text::SceneMatchNeighbourHint),
                        guide::refs::SCENES_FOUND,
                    )),
            );
        }
        if reconstruction {
            body = body.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        kit::checkbox(
                            ("scene-reconstruction", index),
                            tr(bardo, Text::SceneReconstruction),
                            scene.is_reconstruction(),
                        )
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, checked: &bool, window, cx| {
                                let on = *checked;
                                this.scene_action(window, cx, |bardo, id| {
                                    bardo.set_reconstruction(id, index, on)
                                });
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        ("scene-reconstruction-info", index),
                        tr(bardo, Text::SceneReconstructionHint),
                        guide::refs::SCENES_FOUND,
                    )),
            );
        }
        Some(body.into_any_element())
    }

    /// The found media a found scene shows, as its picture: a picture's
    /// own file, footage's thumbnail while the pool keeps it.
    pub(super) fn found_preview(&self, scene: &Scene) -> Option<std::path::PathBuf> {
        let view = self.scenes.as_ref()?;
        let asset = scene.found().filter(|_| scene.is_found())?.asset;
        view.found
            .iter()
            .find(|media| media.asset == asset)
            .and_then(|media| media.preview.clone())
    }
}

/// One of what a scene may show (*Drawn*, *Composed*…), or of an ad
/// scene's kinds: how it is drawn, whether it is what the scene shows,
/// and what picking it does.
pub(super) struct Offer {
    pub(super) segment: kit::Segment,
    pub(super) chosen: bool,
    pub(super) on_pick: Box<PickOffer>,
}

type PickOffer = dyn Fn(&mut ProjectsScreen, &mut Window, &mut Context<ProjectsScreen>);

/// `offers` as one control.
pub(super) fn offered(
    id: String,
    offers: Vec<Offer>,
    cx: &Context<ProjectsScreen>,
) -> gpui_kit::Div {
    let chosen = offers.iter().position(|offer| offer.chosen);
    let (segments, picks): (Vec<_>, Vec<_>) = offers
        .into_iter()
        .map(|offer| (offer.segment, offer.on_pick))
        .unzip();
    kit::choices(
        id,
        segments,
        chosen,
        cx.listener(move |this, picked: &usize, window, cx| {
            if let Some(pick) = picks.get(*picked) {
                pick(this, window, cx);
            }
        }),
        cx,
    )
}
