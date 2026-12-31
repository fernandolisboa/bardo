//! The models of the open video (#607): its text, picture and clip models
//! and who draws its motion guides, in the settings popup, and what the
//! header says of them.

use std::rc::Rc;

use bardo_app::bardo_domain::{
    Checker, ClipModelRef, GuideRendererId, ModelName, TextModelRef, VideoProjectId,
};
use bardo_app::{
    Bardo, CheckerError, ClipOption, ModelFrom, ReviewSwitchView, Text, VideoModelsError,
    VideoModelsView, Writing, model_name, working_with,
};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, SharedString, Window, div};

use super::{ProjectsScreen, group_caption};
use crate::kit::{self, TextRoles as _, Tone};
use crate::model_picker::ModelPicker;
use crate::parts::Fact;
use crate::priced_picker::{
    PricedOption, PricedPicker, checker_picker, checker_price, text_model_picker, text_price,
};
use crate::shell::tr;
use crate::{guide, picture_picker};

impl ProjectsScreen {
    /// Reads what the open video is made with.
    pub(super) fn load_models(&mut self, id: VideoProjectId, cx: &App) {
        let bardo = self.bardo.read(cx);
        self.models = bardo.video_models(id).ok();
        self.review_switches = bardo.review_switches(id).unwrap_or_default();
    }

    /// Has what this frame says of who writes and who checks name the
    /// video's own.
    pub(super) fn writing_shown(&self) -> Writing {
        let view = self.models.as_ref();
        working_with(
            view.map(|view| view.text.clone()),
            view.map(|view| view.checker.clone()),
        )
    }

    /// The model that checks what is written for the video, by name.
    pub(super) fn checker_name(&self) -> Option<String> {
        Some(model_name(self.checker()?.model()).to_owned())
    }

    /// The model that does the video's AI checks.
    pub(super) fn checker(&self) -> Option<&TextModelRef> {
        let view = self.models.as_ref()?;
        Some(view.checker.model().unwrap_or(&view.text))
    }

    /// Changes one of the video's models and re-reads what it changes: its
    /// estimates and what its stages offer.
    fn set_model(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        set: impl FnOnce(&Bardo, VideoProjectId) -> Result<(), VideoModelsError>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let said = set(self.bardo.read(cx), id).err();
        // A check refused for who was to do it.
        self.check_refused = None;
        self.guide_refused = None;
        self.load(window, cx);
        self.error = said.map(|error| error.message());
        cx.notify();
    }

    /// The video's own models as one of the header's facts; `None` while
    /// it follows its channel in all of them.
    pub(super) fn models_fact(&self, bardo: &Bardo) -> Option<Fact> {
        let view = self.models.as_ref().filter(|view| view.allowed)?;
        let names = own_models(bardo, view);
        (!names.is_empty())
            .then(|| Fact::new(names.join(", ")).tip(tr(bardo, Text::VideoModelsFact)))
    }

    /// Says that the video's own clip model stands over the one its mode
    /// names, under the mode.
    pub(super) fn over_mode_note(&self, bardo: &Bardo, cx: &App) -> Option<AnyElement> {
        let view = self.models.as_ref()?;
        let own = view
            .clip
            .as_ref()
            .filter(|_| view.clip_from == ModelFrom::Video)?;
        self.production.as_ref()?.mode_model()?;
        let model = clip_title(bardo, view, own);
        Some(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(
                    bardo.text_with(Text::VideoModelsOverMode, &[("model", &model)]),
                ))
                .into_any_element(),
        )
    }

    /// *Models*, a group of the settings popup: one menu for each, the
    /// default first, each choice with its price.
    pub(super) fn models_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.models.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let caption = |bardo: &Bardo, text: Text| {
            div()
                .text_caption()
                .text_color(muted)
                .child(tr(bardo, text))
        };
        if !view.allowed {
            let bardo = self.bardo.read(cx);
            return Some(
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(group_caption(bardo, Text::VideoModelsTitle, cx))
                    .child(caption(bardo, Text::VideoModelsOffNote))
                    .into_any_element(),
            );
        }
        let text = self.text_control(view, cx);
        let checker = self.checker_control(view, cx);
        let picture = self.picture_control(view, cx);
        let clip = self.clip_control(view, cx);
        let guides = (!view.guides.is_empty()).then(|| self.guide_control(view, cx));
        let bardo = self.bardo.read(cx);
        let said = |text: String| {
            div()
                .text_caption()
                .text_color(muted)
                .child(SharedString::from(text))
        };
        let warning = |text: Text| kit::said(Tone::Warning, text, bardo, cx).text_caption();
        // As wide as the menus of *Video* above, so the columns line up.
        let setting = |label: Text, control: AnyElement| {
            v_flex()
                .gap_1()
                .w(kit::scaled(260.))
                .max_w_full()
                .child(caption(bardo, label))
                .child(kit::with_label(tr(bardo, label), control))
        };
        let text_price = view
            .texts
            .iter()
            .find(|option| option.model == view.text)
            .and_then(|option| text_price(bardo, option));
        let picture_price = view
            .pictures
            .iter()
            .find(|option| Some(&option.model.id) == view.picture.as_ref())
            .and_then(|option| picture_picker::picture_price(bardo, option));
        let text_gone =
            (!bardo.offers_text_model(&view.text)).then(|| warning(Text::VideoModelsTextGone));
        let checker_held =
            bardo
                .checker_held(&view.checker, &view.checkers)
                .map(|held| match held {
                    CheckerError::Gone(_) => Text::CheckerVideoGone,
                    CheckerError::WriterKey | CheckerError::MissingKey(_) => held.message(),
                });
        // The writer's price names the model it is, which its label does not.
        let check_price = checker_price(bardo, &view.checkers, &view.checker, &view.text)
            .filter(|_| checker_held.is_none())
            .map(|price| match view.checker {
                Checker::SameAsWriter => {
                    format!("{} · {price}", model_name(view.text.model()))
                }
                Checker::Model(_) => price,
            });
        let picture_gone = (view.own.picture.is_some() && view.picture.is_none())
            .then(|| warning(Text::VideoModelsPictureGone));
        let clip_gone = (view.own.clip.is_some() && view.clip.is_none())
            .then(|| warning(Text::VideoModelsClipGone));
        let no_clip_key = !view.clips.iter().any(|option| option.ready);
        Some(
            v_flex()
                .w_full()
                .gap_3()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(group_caption(bardo, Text::VideoModelsTitle, cx))
                        .child(guide::info(
                            bardo,
                            "video-models-info",
                            tr(bardo, Text::VideoModelsHint),
                            guide::refs::PROJECTS_MODELS,
                        )),
                )
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_x_3()
                        .gap_y_3()
                        .items_start()
                        .child(
                            setting(Text::VideoModelsText, text)
                                .children(text_price.map(said))
                                .children(text_gone),
                        )
                        .child(
                            setting(Text::CheckerLabel, checker)
                                .children(check_price.map(said))
                                .children(checker_held.map(warning))
                                .child(
                                    h_flex()
                                        .gap_1()
                                        .items_start()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .child(caption(bardo, Text::CheckerHint)),
                                        )
                                        .child(guide::info(
                                            bardo,
                                            "video-checker-info",
                                            tr(bardo, Text::CheckerAbout),
                                            guide::refs::AI_CHECKS,
                                        )),
                                ),
                        )
                        .child(
                            setting(Text::VideoModelsPicture, picture)
                                .children(picture_price.map(said))
                                .children(picture_gone),
                        ),
                )
                .child(
                    // Its levels have captions of their own: this one
                    // stands over them.
                    v_flex()
                        .w_full()
                        .gap_1()
                        .child(
                            div()
                                .text_caption()
                                .font_semibold()
                                .child(tr(bardo, Text::VideoModelsClip)),
                        )
                        .child(clip)
                        .children(clip_gone)
                        .children(
                            no_clip_key
                                .then(|| kit::note_said(Text::VideoModelsNoClipKey, bardo, cx)),
                        ),
                )
                .children(guides.map(|guides| setting(Text::VideoModelsGuide, guides)))
                .child(caption(bardo, Text::VideoModelsNext))
                .into_any_element(),
        )
    }

    /// *Checks that run by themselves* (#789), a group of the settings
    /// popup: for each, what the channel says, on or off.
    pub(super) fn reviews_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.review_switches.is_empty() {
            return None;
        }
        let pickers: Vec<(Text, AnyElement)> = self
            .review_switches
            .iter()
            .map(|switch| {
                (
                    Text::ReviewSwitchShort(switch.kind),
                    self.review_control(switch, cx),
                )
            })
            .collect();
        let bardo = self.bardo.read(cx);
        let muted = cx.theme().muted_foreground;
        let caption = |text: Text| {
            div()
                .text_caption()
                .text_color(muted)
                .child(tr(bardo, text))
        };
        Some(
            v_flex()
                .w_full()
                .gap_2()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(group_caption(bardo, Text::ReviewSwitchesLabel, cx))
                        .child(guide::info(
                            bardo,
                            "video-reviews-info",
                            tr(bardo, Text::ReviewSwitchesInfo),
                            guide::refs::AI_REVIEWS_BY_ITSELF,
                        )),
                )
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_3()
                        .items_start()
                        .children(pickers.into_iter().map(|(label, control)| {
                            let control = kit::with_label(tr(bardo, label), control);
                            v_flex()
                                .gap_1()
                                .w(kit::scaled(260.))
                                .max_w_full()
                                .child(caption(label))
                                .child(control)
                        })),
                )
                .child(caption(Text::ReviewSwitchesHint))
                .into_any_element(),
        )
    }

    fn review_control(&self, switch: &ReviewSwitchView, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let said = |on: bool| {
            bardo
                .text(if on {
                    Text::ReviewSwitchesOn
                } else {
                    Text::ReviewSwitchesOff
                })
                .into_owned()
        };
        let kind = switch.kind;
        PricedPicker {
            id: SharedString::from(format!("video-review-{}", kind.code())),
            options: [true, false]
                .map(|on| PricedOption {
                    model: on,
                    title: said(on),
                    price: None,
                    held: None,
                })
                .into(),
            value: switch.own,
            gone: SharedString::default(),
            follow: Some(SharedString::from(bardo.text_with(
                Text::VideoModelsFollow,
                &[("model", &said(switch.followed))],
            ))),
            followed: None,
            closed: None,
            on_pick: Rc::new(move |on, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    let Some(id) = this.project else {
                        return;
                    };
                    let said = this.bardo.read(cx).set_video_review(id, kind, on).err();
                    this.load(window, cx);
                    this.error = said.map(|error| {
                        tracing::warn!(%error, "could not save a review's switch");
                        Text::ReviewSwitchesNotSaved
                    });
                    cx.notify();
                });
            }),
        }
        .render()
    }

    fn text_control(&self, view: &VideoModelsView, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        text_model_picker(
            bardo,
            "video-text-model",
            view.texts.clone(),
            view.own.text.as_ref().map(|own| bardo.text_model_now(own)),
            (Text::VideoModelsFollow, &view.text_followed),
            Rc::new(move |model, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.set_model(window, cx, |bardo, id| {
                        bardo.set_video_text_model(id, model)
                    })
                });
            }),
        )
    }

    fn checker_control(&self, view: &VideoModelsView, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        checker_picker(
            bardo,
            "video-checker",
            view.checkers.clone(),
            view.own.checker.as_ref().map(|own| bardo.checker_now(own)),
            Some((Text::VideoModelsFollow, &view.checker_followed)),
            &view.text,
            Rc::new(move |checker, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.set_model(window, cx, |bardo, id| bardo.set_video_checker(id, checker))
                });
            }),
        )
    }

    fn picture_control(&self, view: &VideoModelsView, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        // A retired choice shows as the model in its place, and one nobody
        // offers as itself.
        let value = view
            .own
            .picture
            .as_ref()
            .map(|own| view.picture.clone().unwrap_or_else(|| own.clone()));
        let mut picker = picture_picker::PicturePicker::new(
            "video-picture-model",
            view.pictures.clone(),
            value,
            Rc::new(move |model, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.set_model(window, cx, |bardo, id| {
                        bardo.set_video_picture_model(id, model)
                    })
                });
            }),
        );
        if let Some(followed) = &view.picture_followed {
            picker = picker.follow(Text::VideoModelsFollow, followed.clone());
        }
        picker.render(bardo)
    }

    /// The clip model, a level at a time as everywhere (#329): only the
    /// models that can be picked now, and the one in force, with what a
    /// clip with it costs beside it.
    fn clip_control(&self, view: &VideoModelsView, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let offered: Vec<&ClipOption> = view
            .clips
            .iter()
            .filter(|option| {
                let id = Some(&option.model.id);
                option.ready || id == view.clip.as_ref() || id == view.clip_followed.as_ref()
            })
            .collect();
        let price = |option: &ClipOption| {
            option.per_clip.map(|price| {
                bardo.text_with(
                    Text::VideoModelsPerClip,
                    &[
                        ("price", &bardo.money(price)),
                        ("seconds", &option.seconds.to_string()),
                    ],
                )
            })
        };
        let current = offered
            .iter()
            .find(|option| Some(&option.model.id) == view.clip.as_ref())
            .and_then(|option| price(option));
        let value = view
            .own
            .clip
            .as_ref()
            .map(|own| view.clip.clone().unwrap_or_else(|| own.clone()));
        let models: Vec<(ClipModelRef, ModelName)> = offered
            .iter()
            .map(|option| (option.model.id.clone(), option.model.name.clone()))
            .collect();
        // What it follows is the production mode's, when that names one.
        let mode = self
            .production
            .as_ref()
            .and_then(|production| production.mode_model());
        let follow = if mode.is_some() && view.clip_followed == mode {
            Text::VideoModelsFollowMode
        } else {
            Text::VideoModelsFollow
        };
        let picker = ModelPicker::new(
            "video-clip-model",
            models,
            value,
            Rc::new(move |model, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.set_model(window, cx, |bardo, id| {
                        bardo.set_video_clip_model(id, model)
                    })
                });
            }),
        )
        .follow(follow, view.clip_followed.clone())
        .prices(
            offered
                .iter()
                .filter_map(|option| Some((option.model.id.clone(), price(option)?)))
                .collect(),
        )
        .render(bardo, cx);
        v_flex()
            .gap_1()
            .child(picker)
            .children(current.map(|price| {
                div()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(price))
            }))
            .into_any_element()
    }

    fn guide_control(&self, view: &VideoModelsView, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        // As *Default renderer* names them, under their own label.
        let short = |renderer: GuideRendererId| match renderer {
            GuideRendererId::Rust => "Rust",
            GuideRendererId::Cpp => "C++",
        };
        let followed = match view.guide_followed {
            Some(renderer) => short(renderer).into(),
            None => bardo.text(Text::GuideDefaultAsk),
        };
        PricedPicker {
            id: SharedString::from("video-guide-renderer"),
            options: view
                .guides
                .iter()
                .map(|renderer| PricedOption {
                    model: *renderer,
                    title: short(*renderer).to_owned(),
                    price: None,
                    held: None,
                })
                .collect(),
            // One turned off in Settings meanwhile is not used.
            value: view.own.guide.filter(|own| view.guides.contains(own)),
            gone: SharedString::default(),
            follow: Some(SharedString::from(
                bardo.text_with(Text::VideoModelsFollow, &[("model", &followed)]),
            )),
            followed: None,
            closed: None,
            on_pick: Rc::new(move |renderer, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.set_model(window, cx, |bardo, id| {
                        bardo.set_video_guide_renderer(id, renderer)
                    })
                });
            }),
        }
        .render()
    }
}

fn guide_name(renderer: GuideRendererId) -> Text {
    match renderer {
        GuideRendererId::Rust => Text::GuideRendererRust,
        GuideRendererId::Cpp => Text::GuideRendererCpp,
    }
}

/// A clip model by name and provider, or by its id when nobody offers it.
fn clip_title(bardo: &Bardo, view: &VideoModelsView, model: &ClipModelRef) -> String {
    view.clips
        .iter()
        .find(|option| option.model.id == *model)
        .map_or_else(
            || model.model().to_owned(),
            |option| crate::model_picker::titled(bardo, &option.model.name, model),
        )
}

/// The names of the models the video picked for itself, as in force now.
fn own_models(bardo: &Bardo, view: &VideoModelsView) -> Vec<String> {
    let text = view
        .own
        .text
        .as_ref()
        .map(|_| model_name(view.text.model()).to_owned());
    let checker = view.own.checker.as_ref().map(|_| match &view.checker {
        Checker::SameAsWriter => bardo.text(Text::VideoChecksAsWriter).into_owned(),
        Checker::Model(model) => bardo.text_with(
            Text::VideoChecksWith,
            &[("model", model_name(model.model()))],
        ),
    });
    let picture = view.own.picture.as_ref().map(|own| {
        let model = view.picture.as_ref().unwrap_or(own);
        view.pictures
            .iter()
            .find(|option| option.model.id == *model)
            .map_or_else(
                || model.model().to_owned(),
                |option| option.model.name.to_string(),
            )
    });
    let clip = view.own.clip.as_ref().map(|own| {
        let model = view.clip.as_ref().unwrap_or(own);
        view.clips
            .iter()
            .find(|option| option.model.id == *model)
            .map_or_else(
                || model.model().to_owned(),
                |option| option.model.name.to_string(),
            )
    });
    let guide = view
        .own
        .guide
        .filter(|own| view.guides.contains(own))
        .map(|own| bardo.text(guide_name(own)).into_owned());
    [text, checker, picture, clip, guide]
        .into_iter()
        .flatten()
        .collect()
}
