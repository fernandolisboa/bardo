//! The bars over a screen, each one line that never wraps (issue #399):
//! the pieces of a header's line, the tab row and a video's stage strip,
//! with the marks that tell a stage's state. An arrangement gives each
//! bar its height and ground; what shows in the room it gets is decided
//! here, by the rules of `bardo_app` (`fit_header`, `fit_tabs`,
//! `fit_strip`), and placed by a [`line`].

use std::rc::Rc;

use bardo_app::{
    Side, StageForm, StageNeeds, StageState, TITLE_AT_LEAST, ToolbarForm, ToolbarNeeds, TourAnchor,
    fit_header, fit_strip, fit_strip_row, fit_tabs, fit_toolbar,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, Pixels, SharedString, div, px};

use super::line::{Line, Piece, line, needs, yielding};
use super::{Asked, TextRoles as _, fixed, scaled, scaled_px, tip};
use crate::appearance::{look, tokens};
use crate::icons::Lucide;
use crate::parts::{Action, Fact, More, OnClick, OnKey, OnPick, Toolbar};

/// The gap between the pieces of a bar, in px at 100% interface size.
const GAP: f32 = 8.;
/// The side of a stage's mark.
const MARK: f32 = 14.;

/// What a header's "+N" says of the facts it holds: their number and
/// their values in one line.
pub type FactsMore = Rc<dyn Fn(usize, &str) -> SharedString>;

#[cfg(feature = "showcase")]
thread_local! {
    /// The width the last header's title was given, and the width it
    /// needs whole.
    static TITLE_SEEN: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0., 0.)) };
}

/// For the look job's walk: the width the header's title was given and
/// the one it needs whole.
#[cfg(feature = "showcase")]
pub fn title_on_screen() -> (f32, f32) {
    TITLE_SEEN.get()
}

/// The start of a header's line: the way here, the title, then the
/// facts. The title shortens to `TITLE_AT_LEAST` before a fact leaves;
/// facts leave from the right behind a "+N" that shows them (and runs
/// `on_facts`, when the facts open something).
pub fn header_line(
    height: Pixels,
    trail: Vec<AnyElement>,
    title: AnyElement,
    facts: Vec<Fact>,
    on_facts: Option<OnClick>,
    facts_more: FactsMore,
) -> Line {
    let gap = scaled_px(GAP);
    line(height, gap, move |room, window, cx| {
        let t = tokens();
        let mut pieces = Vec::new();
        let mut before = px(0.);
        for crumb in trail {
            let mut crumb = h_flex()
                .flex_none()
                .gap_2()
                .text_body()
                .text_color(t.text2)
                .child(crumb)
                .child("›")
                .into_any_element();
            before += needs(&mut crumb, window, cx) + gap;
            pieces.push(Piece::whole(crumb));
        }
        // The last crumb's gap is the one before the title.
        before = (before - gap).max(px(0.));
        let mut title = yielding(
            div()
                .min_w_0()
                .text_title()
                .font_semibold()
                .text_color(t.text)
                .truncate()
                .child(title),
        );
        let title_needs = needs(&mut title, window, cx);
        let mut drawn: Vec<AnyElement> = facts
            .iter()
            .enumerate()
            .map(|(ix, fact)| header_fact(ix, fact, on_facts.clone(), cx))
            .collect();
        let fact_needs: Vec<f32> = drawn
            .iter_mut()
            .map(|fact| needs(fact, window, cx).into())
            .collect();
        // The widest "+N" there can be: every fact behind it.
        let more_needs = if facts.is_empty() {
            px(0.)
        } else {
            let mut widest = facts_behind(&facts, on_facts.clone(), &facts_more);
            needs(&mut widest, window, cx)
        };
        let fit = fit_header(
            room.into(),
            before.into(),
            title_needs.into(),
            scaled_px(TITLE_AT_LEAST).into(),
            &fact_needs,
            more_needs.into(),
            gap.into(),
        );
        #[cfg(feature = "showcase")]
        TITLE_SEEN.set((
            fit.title.min(f32::from(room - before)).max(0.),
            title_needs.into(),
        ));
        pieces.push(Piece::held(title, Pixels::from(fit.title)));
        drawn.truncate(fit.facts);
        pieces.extend(drawn.into_iter().map(Piece::whole));
        if fit.facts < facts.len() {
            pieces.push(Piece::whole(facts_behind(
                &facts[fit.facts..],
                on_facts,
                &facts_more,
            )));
        }
        pieces
    })
}

/// A fact on a header's line: plain text, a middle dot before every one
/// but the first, its tooltip saying what it is. One that opens
/// something takes a click.
fn header_fact(ix: usize, fact: &Fact, on_facts: Option<OnClick>, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let ink = if fact.warns { t.warning } else { t.text };
    let value = h_flex()
        .id(("header-fact", ix))
        .flex_none()
        .gap_1()
        .text_body()
        .text_color(ink)
        // A warning is told by its mark too, never by its color alone.
        .when(fact.warns, |value| {
            value.child(
                Icon::new(IconName::TriangleAlert)
                    .size(scaled(13.))
                    .text_color(ink),
            )
        })
        .children(
            fact.icon
                .clone()
                .map(|icon| Icon::new(icon).size(scaled(13.)).text_color(t.text2)),
        )
        .children(fact.label.clone().map(|label| {
            div()
                .flex_none()
                .text_color(t.text2)
                .child(SharedString::from(format!("{label}:")))
        }))
        .child(
            div()
                .whitespace_nowrap()
                .when(fact.figure, |value| {
                    value.font_family(cx.theme().mono_font_family.clone())
                })
                .child(fact.value.clone()),
        )
        .when_some(fact.tip.clone(), |value, text| value.tooltip(tip(text)))
        .when_some(on_facts, |value, on_facts| {
            value
                .cursor_pointer()
                .hover(|value| value.text_color(t.accent_text))
                .on_click(move |event, window, cx| on_facts(event, window, cx))
        });
    let value = match fact.anchor {
        Some(anchor) => super::anchor(anchor, value).into_any_element(),
        None => value.into_any_element(),
    };
    h_flex()
        .flex_none()
        .gap_2()
        .when(ix > 0, |fact| {
            fact.child(div().flex_none().text_body().text_color(t.text2).child("·"))
        })
        .child(value)
        .into_any_element()
}

/// The "+N" at the end of a header's facts: the ones the line has no
/// room for. It says them as its tooltip, runs `on_facts` when the facts
/// open something, and stands for each one's anchor, so a tour that
/// points at a fact put away lights the "+N".
fn facts_behind(facts: &[Fact], on_facts: Option<OnClick>, facts_more: &FactsMore) -> AnyElement {
    let t = tokens();
    let values = facts
        .iter()
        .map(|fact| match (&fact.label, &fact.tip) {
            (Some(label), _) | (None, Some(label)) => format!("{label}: {}", fact.value),
            (None, None) => fact.value.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let name = facts_more(facts.len(), &values);
    let mut more = div()
        .id("header-facts-more")
        .flex_none()
        .px_2()
        .rounded(t.radius)
        .bg(t.sunken)
        .text_caption()
        .text_color(t.text2)
        // A fact that needs the user keeps its tone behind the count.
        .when(facts.iter().any(|fact| fact.warns), |more| {
            more.text_color(t.warning)
        })
        .child(SharedString::from(format!("+{}", facts.len())))
        .aria_label(name.clone())
        .tooltip(tip(name))
        .when_some(on_facts, |more, on_facts| {
            more.cursor_pointer()
                .hover(|more| more.text_color(t.text))
                .on_click(move |event, window, cx| on_facts(event, window, cx))
        })
        .into_any_element();
    for anchor in facts.iter().filter_map(|fact| fact.anchor) {
        more = super::anchor(anchor, more).into_any_element();
    }
    more
}

/// A header's *more* menu: "⋯", named for screen readers and its
/// tooltip, over the actions that wait in it.
pub fn more_menu(more: More) -> impl IntoElement {
    let More { id, name, items } = more;
    super::icon_button(id, IconName::Ellipsis, name, super::Rank::Quiet).with_button(|button| {
        use gpui_kit::component::menu::DropdownMenu as _;
        button.dropdown_menu(move |menu, _, _| {
            items.iter().fold(menu, |menu, item| {
                let on_click = Rc::clone(&item.on_click);
                let mut row = match item.disabled.clone() {
                    // A row that cannot run says why on a line of its own.
                    Some(reason) => super::menu_item_held(item.label.clone(), reason),
                    None => super::menu_item(item.label.clone()),
                }
                .checked(item.checked);
                if let Some(icon) = item.icon.clone() {
                    row = row.icon(icon);
                }
                let menu = if item.separated {
                    menu.separator()
                } else {
                    menu
                };
                menu.item(row.on_click(move |_, window, cx| on_click(window, cx)))
            })
        })
    })
}

/// The tabs of a place, as data: their names, the one on screen and what
/// picking one runs.
pub struct Tabs {
    pub id: &'static str,
    pub labels: Vec<SharedString>,
    pub selected: usize,
    pub on_pick: OnPick<usize>,
    /// The name of the menu that holds the tabs the row has no room for.
    pub more: SharedString,
}

/// A tab row: the tabs side by side on one line, a hairline under it. The
/// tab on screen has the text's ink, the strong weight and a line in the
/// accent under it. The row never wraps: tabs with no room wait in a
/// menu at its end, the one on screen never among them.
pub fn tab_row(tabs: Tabs, cx: &App) -> Div {
    let t = look(cx).tokens;
    let height = scaled_px(t.bars.tabs);
    let gap = scaled_px(4.);
    let row = line(height, gap, move |room, window, cx| {
        let Tabs {
            id,
            labels,
            selected,
            on_pick,
            more,
        } = tabs;
        let mut drawn: Vec<AnyElement> = labels
            .iter()
            .enumerate()
            .map(|(ix, label)| tab(id, ix, label.clone(), ix == selected, height, &on_pick))
            .collect();
        let tab_needs: Vec<f32> = drawn
            .iter_mut()
            .map(|tab| needs(tab, window, cx).into())
            .collect();
        // What the menu's button needs, were a tab to leave.
        let mut probe = super::icon_button(
            SharedString::from(format!("{id}-more-probe")),
            IconName::Ellipsis,
            more.clone(),
            super::Rank::Quiet,
        )
        .into_any_element();
        let more_needs = needs(&mut probe, window, cx);
        let shown = fit_tabs(
            room.into(),
            &tab_needs,
            selected,
            more_needs.into(),
            gap.into(),
        );
        let hidden: Vec<(usize, SharedString)> = labels
            .iter()
            .cloned()
            .enumerate()
            .filter(|(ix, _)| !shown.contains(ix))
            .collect();
        let mut pieces: Vec<Piece> = drawn
            .into_iter()
            .enumerate()
            .filter(|(ix, _)| shown.contains(ix))
            .map(|(_, tab)| Piece::whole(tab))
            .collect();
        if !hidden.is_empty() {
            let menu = super::icon_button(
                SharedString::from(format!("{id}-more")),
                IconName::Ellipsis,
                more,
                super::Rank::Quiet,
            )
            .with_button(|button| {
                use gpui_kit::component::menu::DropdownMenu as _;
                button.dropdown_menu(move |menu, _, _| {
                    hidden.iter().fold(menu, |menu, (ix, label)| {
                        let (ix, on_pick) = (*ix, Rc::clone(&on_pick));
                        menu.item(
                            super::menu_item(label.clone())
                                .on_click(move |_, window, cx| on_pick(ix, window, cx)),
                        )
                    })
                })
            });
            pieces.push(Piece::whole(menu));
        }
        pieces
    });
    h_flex()
        .w_full()
        .flex_none()
        // A style of floating cards draws no hairline under a bar.
        .when(t.lines, |bar| {
            bar.border_b(t.border_width).border_color(t.border)
        })
        .child(row)
}

fn tab(
    id: &'static str,
    ix: usize,
    label: SharedString,
    picked: bool,
    height: Pixels,
    on_pick: &OnPick<usize>,
) -> AnyElement {
    let t = tokens();
    let on_pick = Rc::clone(on_pick);
    h_flex()
        .id((id, ix))
        .relative()
        .flex_none()
        .h(height)
        .px_2()
        .cursor_pointer()
        .whitespace_nowrap()
        .text_body()
        .map(|tab| {
            if picked {
                tab.text_color(t.text).font_semibold().child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(fixed(2.))
                        .bg(t.accent),
                )
            } else {
                tab.text_color(t.text2).hover(|tab| tab.text_color(t.text))
            }
        })
        .child(label)
        .on_click(move |_, window, cx| on_pick(ix, window, cx))
        .into_any_element()
}

/// A toolbar's line (issue #401): its controls at the start, its facts
/// and actions at the end, and nothing wraps. While the line is too
/// short the facts leave, then the actions that do not lead show as
/// their icons, then the leading action's estimate goes to its tooltip
/// (`fit_toolbar`).
pub fn toolbar_line(tools: Toolbar, height: Pixels) -> Line {
    let gap = scaled_px(GAP);
    line(height, gap, move |room, window, cx| {
        let Toolbar {
            controls,
            facts,
            actions,
            info,
        } = tools;
        let start = (!controls.is_empty()).then(|| {
            h_flex()
                .flex_none()
                .gap(gap)
                .items_center()
                .children(controls)
                .into_any_element()
        });
        let mut start = start;
        let start_needs = start
            .as_mut()
            .map_or(px(0.), |start| needs(start, window, cx));
        let mut info = info.map(|info| div().flex_none().child(info).into_any_element());
        let info_needs = info
            .as_mut()
            .map_or(px(0.), |info| needs(info, window, cx) + gap);
        let end = |form: ToolbarForm, cx: &App| {
            h_flex()
                .flex_none()
                .gap(gap)
                .items_center()
                .when(form == ToolbarForm::Whole && !facts.is_empty(), |end| {
                    end.child(super::facts(&facts, cx).flex_none().flex_nowrap())
                })
                .children(
                    actions
                        .iter()
                        .map(|action| toolbar_action(action, form, cx)),
                )
        };
        let mut measure = |form: ToolbarForm, cx: &mut App| -> f32 {
            let mut drawn = end(form, cx).into_any_element();
            (needs(&mut drawn, window, cx) + info_needs).into()
        };
        // The line places a gap on each side of what fills its middle,
        // one more than the rule counts.
        let form = fit_toolbar(
            (room - gap).into(),
            start_needs.into(),
            ToolbarNeeds {
                whole: measure(ToolbarForm::Whole, cx),
                actions: measure(ToolbarForm::Actions, cx),
                lead: measure(ToolbarForm::Lead, cx),
                icons: measure(ToolbarForm::Icons, cx),
            },
            gap.into(),
        );
        // What the bar cuts is cut in its barest form.
        let shown = form.max(ToolbarForm::Icons);
        // The info mark is a piece of its own: an element measured here
        // cannot go inside another.
        let mut end = end(shown, cx).into_any_element();
        let end_needs = needs(&mut end, window, cx);
        let gaps = if start.is_some() { gap + gap } else { gap };
        let between = (room - start_needs - end_needs - info_needs - gaps).max(px(0.));
        start
            .map(Piece::whole)
            .into_iter()
            .chain([Piece::held(yielding(div()), between), Piece::whole(end)])
            .chain(info.map(Piece::whole))
            .collect()
    })
}

/// An action on a toolbar in `form`: whole, as its icon when it does not
/// lead and the bar is short, and without its estimate (which its
/// tooltip then says) when the bar is shorter still.
fn toolbar_action(action: &Action, form: ToolbarForm, cx: &App) -> AnyElement {
    let leads = matches!(action.asked, Asked::Lead(_));
    match form {
        ToolbarForm::Whole | ToolbarForm::Actions => super::action(action, cx).into_any_element(),
        ToolbarForm::Lead if leads => super::action(action, cx).into_any_element(),
        ToolbarForm::Lead | ToolbarForm::Icons | ToolbarForm::Cut => {
            if !leads && action.icon.is_some() {
                return super::action_icon(action, cx);
            }
            let Some(estimate) = action.estimate.clone() else {
                return super::action(action, cx).into_any_element();
            };
            let mut bare = action.clone();
            bare.estimate = None;
            div()
                .id((action.id.clone(), "estimate"))
                .flex_none()
                .child(super::action(&bare, cx))
                // An action that cannot run says why in its own tooltip.
                .when(action.disabled.is_none(), |boxed| {
                    boxed.tooltip(tip(estimate))
                })
                .into_any_element()
        }
    }
}

/// A stage of the strip, as data.
#[derive(Clone)]
pub struct StripStage {
    pub name: SharedString,
    /// The stage's one short fact: "48 words", "1 to review".
    pub fact: SharedString,
    pub state: StageState,
    /// The stage on screen.
    pub current: bool,
    /// What a click runs; `None` for a stage that cannot be opened.
    pub on_pick: Option<OnKey>,
}

/// A video's stage strip: each stage its mark, its name and its fact, on
/// one line. While the line is too short, stages give up their fact, then
/// their name, the farthest from the stage on screen first; the name and
/// the fact stay in each stage's tooltip.
pub fn stage_strip(stages: Vec<StripStage>, height: Pixels) -> Line {
    let gap = scaled_px(2.);
    line(height, gap, move |room, window, cx| {
        let current = stages.iter().position(|stage| stage.current).unwrap_or(0);
        let forms = [StageForm::Whole, StageForm::Named, StageForm::Mark];
        let stage_needs: Vec<StageNeeds> = stages
            .iter()
            .enumerate()
            .map(|(ix, stage)| {
                let [whole, named, mark] = forms.map(|form| {
                    let mut drawn = strip_stage(ix, stage, form, height, false);
                    needs(&mut drawn, window, cx).into()
                });
                StageNeeds { whole, named, mark }
            })
            .collect();
        fit_strip(room.into(), &stage_needs, current, gap.into())
            .into_iter()
            .zip(&stages)
            .enumerate()
            .map(|(ix, (form, stage))| Piece::whole(strip_stage(ix, stage, form, height, false)))
            .collect()
    })
}

/// A video's stage strip and the stage's toolbar on one row (#405), for
/// a style that puts the toolbar in the strip's row: the strip from the
/// start, the toolbar at the end, and nothing wraps. What gives way in
/// a short row is `fit_strip_row`'s to say: an action's name before a
/// stage's. The strip and the toolbar are each what a tour lights
/// ([`TourAnchor::Stages`], [`TourAnchor::Toolbar`]).
pub fn strip_row(stages: Vec<StripStage>, tools: Toolbar, height: Pixels) -> Line {
    use crate::tour::Anchored as _;
    let gap = scaled_px(GAP);
    let strip_gap = scaled_px(2.);
    // What stays free between the two, so they never read as one.
    let between = scaled_px(16.);
    // The pieces bring their own gaps: the strip's are not the toolbar's.
    line(height, px(0.), move |room, window, cx| {
        let current = stages.iter().position(|stage| stage.current).unwrap_or(0);
        let forms = [StageForm::Whole, StageForm::Named, StageForm::Mark];
        let stage_needs: Vec<StageNeeds> = stages
            .iter()
            .enumerate()
            .map(|(ix, stage)| {
                let [whole, named, mark] = forms.map(|form| {
                    let mut drawn = strip_stage(ix, stage, form, height, true);
                    needs(&mut drawn, window, cx).into()
                });
                StageNeeds { whole, named, mark }
            })
            .collect();
        let Toolbar {
            controls,
            facts,
            actions,
            info,
        } = tools;
        let mut start = (!controls.is_empty()).then(|| {
            h_flex()
                .flex_none()
                .gap(gap)
                .items_center()
                .children(controls)
                .into_any_element()
        });
        let start_needs = start
            .as_mut()
            .map_or(px(0.), |start| needs(start, window, cx));
        let mut info = info.map(|info| div().flex_none().pl(gap).child(info).into_any_element());
        let info_needs = info.as_mut().map_or(px(0.), |info| needs(info, window, cx));
        let end = |form: ToolbarForm, cx: &App| {
            h_flex()
                .flex_none()
                .gap(gap)
                .items_center()
                .when(form == ToolbarForm::Whole && !facts.is_empty(), |end| {
                    end.child(super::facts(&facts, cx).flex_none().flex_nowrap())
                })
                .children(
                    actions
                        .iter()
                        .map(|action| toolbar_action(action, form, cx)),
                )
        };
        let mut measure = |form: ToolbarForm, cx: &mut App| -> f32 {
            let mut drawn = end(form, cx).into_any_element();
            (needs(&mut drawn, window, cx) + info_needs).into()
        };
        let fit = fit_strip_row(
            room.into(),
            &stage_needs,
            current,
            strip_gap.into(),
            start_needs.into(),
            ToolbarNeeds {
                whole: measure(ToolbarForm::Whole, cx),
                actions: measure(ToolbarForm::Actions, cx),
                lead: measure(ToolbarForm::Lead, cx),
                icons: measure(ToolbarForm::Icons, cx),
            },
            gap.into(),
            between.into(),
        );
        let mut strip = h_flex()
            .relative()
            .flex_none()
            .h(height)
            .gap(strip_gap)
            .items_center()
            .children(
                stages
                    .iter()
                    .enumerate()
                    .zip(fit.stages)
                    .map(|((ix, stage), form)| strip_stage(ix, stage, form, height, true)),
            )
            .tour_anchor(TourAnchor::Stages, Side::Below, None)
            .into_any_element();
        let strip_needs = needs(&mut strip, window, cx);
        let mut end = end(fit.tools.max(ToolbarForm::Icons), cx).into_any_element();
        let end_needs = needs(&mut end, window, cx);
        let joint = if start.is_some() && end_needs > px(0.) {
            gap
        } else {
            px(0.)
        };
        let tools_needs = start_needs + joint + end_needs + info_needs;
        let free = (room - strip_needs - tools_needs).max(px(0.));
        let space = |width: Pixels| Piece::held(yielding(div()), width);
        let mut pieces = vec![Piece::whole(strip), space(free)];
        if tools_needs > px(0.) {
            // What a tour lights around the toolbar: its pieces are
            // each measured by itself, so none holds the others.
            pieces.push(Piece::behind(
                div().relative().h(height).w_full().tour_anchor(
                    TourAnchor::Toolbar,
                    Side::Below,
                    None,
                ),
                tools_needs,
            ));
        }
        pieces.extend(start.map(Piece::whole));
        if joint > px(0.) {
            pieces.push(space(joint));
        }
        pieces.push(Piece::whole(end));
        pieces.extend(info.map(Piece::whole));
        pieces
    })
}

/// A stage of the strip in `form`. With `tight`, in a row the strip
/// shares with a toolbar, a stage that is its mark alone keeps less
/// padding, so nine of them and the toolbar's controls fit a 1000 px
/// window in a monospace family too.
fn strip_stage(
    ix: usize,
    stage: &StripStage,
    form: StageForm,
    height: Pixels,
    tight: bool,
) -> AnyElement {
    let t = tokens();
    let locked = stage.state == StageState::Locked;
    let said = SharedString::from(format!("{} · {}", stage.name, stage.fact));
    // Where the style's buttons are round a stage is one too: as high as
    // a control (the bar's height less a step of the scale above and
    // under it, at most), with no line under the one on screen.
    let round = t.round;
    let height = if round {
        t.control.to_pixels(t.rem).min(height - scaled_px(8.))
    } else {
        height
    };
    h_flex()
        .id(("stage", ix))
        .relative()
        .flex_none()
        .h(height)
        .map(|place| {
            if tight && form == StageForm::Mark {
                place.px_2()
            } else {
                place.px_3()
            }
        })
        .gap_2()
        .whitespace_nowrap()
        .text_body()
        .when(round, |place| place.rounded(height / 2.))
        .map(|place| {
            if stage.current {
                // The stage on screen: the selection's tint, the strong
                // weight and a line in the accent under it.
                place
                    .bg(t.selected)
                    .text_color(t.text)
                    .when(!round, |place| {
                        place.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(fixed(2.))
                                .bg(t.accent),
                        )
                    })
            } else {
                place.text_color(t.text2)
            }
        })
        .when_some(stage.on_pick.clone(), |place, on_pick| {
            place
                .cursor_pointer()
                .when(!stage.current, |place| {
                    place.hover(|place| place.bg(t.hover).text_color(t.text))
                })
                .on_click(move |_, window, cx| on_pick(window, cx))
        })
        .child(stage_mark(stage.state))
        .when(form >= StageForm::Named, |place| {
            place.child(
                div()
                    .when(stage.current, |name| name.font_semibold())
                    .when(locked, |name| name.text_color(t.text2))
                    .child(stage.name.clone()),
            )
        })
        .when(form == StageForm::Whole, |place| {
            place.child(
                div()
                    .text_caption()
                    .text_color(match stage.state {
                        StageState::Attention => t.info,
                        _ => t.text2,
                    })
                    .child(stage.fact.clone()),
            )
        })
        // The name and the fact reach a screen reader whatever the room
        // left on screen.
        .aria_label(said.clone())
        .tooltip(tip(said))
        .into_any_element()
}

/// The mark of a stage's state: a check (done), a spinner (working), a
/// dot in the info tone (something waits for the user; the count is the
/// stage's fact), a half-filled ring (partly done), an empty ring
/// (nothing done yet), a lock (waits on an earlier stage) or a dash
/// (nothing done and nothing needed). Each is a shape of its own, so the
/// state never rests on color alone.
pub fn stage_mark(state: StageState) -> Div {
    let t = tokens();
    let mark = |icon: Icon, ink| icon.size(scaled(MARK)).text_color(ink).into_any_element();
    let drawn = match state {
        StageState::Done => mark(Icon::new(IconName::Check), t.success),
        StageState::Working => Spinner::new()
            .with_size(scaled_px(MARK))
            .color(t.info)
            .into_any_element(),
        StageState::Attention => div()
            .size(scaled(8.))
            .rounded_full()
            .bg(t.info)
            .into_any_element(),
        StageState::Partial => mark(Icon::new(Lucide::Contrast), t.text2),
        StageState::Open => mark(Icon::new(Lucide::Circle), t.text2),
        StageState::Locked => mark(Icon::new(Lucide::Lock), t.text2),
        StageState::Optional => mark(Icon::new(IconName::Minus), t.text2),
    };
    div()
        .size(scaled(MARK))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(drawn)
}
