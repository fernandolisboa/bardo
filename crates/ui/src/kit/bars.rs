//! The bars over a screen, each one line that never wraps (issue #399):
//! the pieces of a header's line, the tab row and a video's stage strip,
//! with the marks that tell a stage's state. An arrangement gives each
//! bar its height and ground; what shows in the room it gets is decided
//! here, by the rules of `bardo_app` (`fit_header`, `fit_tabs`,
//! `fit_strip`), and placed by a [`line`].

use std::cell::RefCell;
use std::rc::Rc;

use bardo_app::{
    REM, Side, StageForm, StageNeeds, StageState, ToolbarForm, ToolbarNeeds, TourAnchor,
    fit_header, fit_strip, fit_strip_row, fit_tabs, fit_toolbar_lines, title_floor,
};
use gpui_kit::component::button::{ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, Hsla, Pixels, SharedString, Window, div, px};

use super::line::{Line, Piece, laid_slack, line, lines, needs, yielding};
use super::{Asked, IconButton, TextRoles as _, fixed, scaled, scaled_px, tip};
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

#[cfg(feature = "showcase")]
thread_local! {
    /// A toolbar drawn since the screen last started that cut its end.
    static TOOLBAR_CUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For the look job's walk: whether a toolbar cut its end since the
/// screen last started to draw (#637); a screen starts it afresh with
/// [`toolbar_cut_reset`].
#[cfg(feature = "showcase")]
pub fn toolbar_cut_on_screen() -> bool {
    TOOLBAR_CUT.get()
}

/// See [`toolbar_cut_on_screen`].
#[cfg(feature = "showcase")]
pub fn toolbar_cut_reset() {
    TOOLBAR_CUT.set(false);
}

/// Records, for the look job's walk, a toolbar that cut its end.
fn seen_cut(form: ToolbarForm) {
    #[cfg(feature = "showcase")]
    if form == ToolbarForm::Cut {
        TOOLBAR_CUT.set(true);
    }
    #[cfg(not(feature = "showcase"))]
    let _ = form;
}

/// For the look job's walk: the width the header's title was given and
/// the one it needs whole.
#[cfg(feature = "showcase")]
pub fn title_on_screen() -> (f32, f32) {
    TITLE_SEEN.get()
}

/// The start of a header's line: the way here, the title, then the
/// facts. Facts leave from the right, behind a "+N" that shows them (and
/// runs `on_facts`, when the facts open something), before the title
/// goes under its ease (#660); with none left the title shortens to its
/// least (`title_floor` of the title's size). With `trail_at_least`, the
/// last step of the way here (a picker) then narrows down to that width
/// before the title goes under its least (#639).
pub fn header_line(
    height: Pixels,
    trail: Vec<AnyElement>,
    trail_at_least: Option<Pixels>,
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
        let last = trail.len().saturating_sub(1);
        // What the header starts with, for the test of a page's edge.
        let alone = trail.is_empty();
        let starts = || "screen-start".to_owned();
        // The last step when it may narrow: its piece, what it needs whole
        // and the least it may take.
        let mut narrowing: Option<(AnyElement, Pixels, Pixels)> = None;
        for (ix, crumb) in trail.into_iter().enumerate() {
            let least = trail_at_least.filter(|_| ix == last);
            let mut crumb = h_flex()
                .when(ix == 0, |crumb| crumb.debug_selector(starts))
                .gap_2()
                .text_body()
                .text_color(t.text2)
                .map(|row| match least {
                    // The step shrinks, the "›" stays whole.
                    Some(_) => row
                        .min_w_0()
                        .child(h_flex().min_w_0().overflow_hidden().child(crumb))
                        .child(div().flex_none().child("›")),
                    None => row.flex_none().child(crumb).child("›"),
                })
                .into_any_element();
            // A step that narrows is held as it is placed: measured as such.
            if least.is_some() {
                crumb = yielding(crumb);
            }
            let needed = needs(&mut crumb, window, cx);
            before += needed + gap;
            match least {
                Some(least) => {
                    let mut mark = div().flex_none().text_body().child("›").into_any_element();
                    let at_least =
                        (least + scaled_px(GAP) + needs(&mut mark, window, cx)).min(needed);
                    narrowing = Some((crumb, needed, at_least));
                }
                None => pieces.push(Piece::whole(crumb)),
            }
        }
        // The last crumb's gap is the one before the title.
        before = (before - gap).max(px(0.));
        let before_at_least = narrowing
            .as_ref()
            .map_or(before, |(_, needed, least)| before - *needed + *least);
        let mut title = yielding(
            div()
                .when(alone, |title| title.debug_selector(starts))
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
            before_at_least.into(),
            title_needs.into(),
            scaled_px(title_floor(t.title.0 * REM)).into(),
            &fact_needs,
            more_needs.into(),
            gap.into(),
        );
        let narrowed = before - Pixels::from(fit.before);
        if let Some((crumb, needed, _)) = narrowing {
            pieces.push(Piece::held(crumb, needed - narrowed));
        }
        #[cfg(feature = "showcase")]
        TITLE_SEEN.set((
            fit.title
                .min(f32::from(room - Pixels::from(fit.before)))
                .max(0.),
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
        .when_some(fact.tip.clone(), |value, text| {
            // What the line shortens is whole in the tooltip.
            value.tooltip(tip(match &fact.in_full {
                Some(whole) => format!("{text}: {whole}").into(),
                None => text,
            }))
        })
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
            (Some(label), _) | (None, Some(label)) => format!("{label}: {}", fact.whole()),
            (None, None) => fact.whole().to_string(),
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
pub fn more_menu(more: More) -> AnyElement {
    more_menu_with(more, |button| button)
}

/// [`more_menu`] on a surface with colors of its own (the editor, dark
/// under a light theme): the button `side` high and wide, its dots in
/// `ink`, over `hover` under the mouse.
pub fn more_menu_inked(
    more: More,
    side: Pixels,
    (ink, hover): (Hsla, Hsla),
    cx: &App,
) -> AnyElement {
    let look = ButtonCustomVariant::new(cx)
        .foreground(ink)
        .hover(hover)
        .active(hover);
    more_menu_with(more, |button| {
        button.with_button(|button| button.custom(look).w(side).h(side))
    })
}

fn more_menu_with(more: More, change: impl FnOnce(IconButton) -> IconButton) -> AnyElement {
    let More { id, name, items } = more;
    // A pointer to a row lights the button that opens the menu (#698).
    let anchors: Vec<TourAnchor> = items.iter().filter_map(|item| item.anchor).collect();
    let button = super::icon_button(id, IconName::Ellipsis, name, super::Rank::Quiet);
    let mut menu = change(button)
        .opening(move |menu, _, _| {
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
        .into_any_element();
    for anchor in anchors {
        menu = super::anchor(anchor, menu).into_any_element();
    }
    menu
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
    tab_row_with(tabs, Vec::new(), cx)
}

/// A tab's padding at each side of its words, in px at 100%.
const TAB_PAD: f32 = 8.;

/// [`tab_row`] with controls at its end, at the width they need (#639);
/// the tabs take what is left and fold behind their menu first.
pub fn tab_row_with(tabs: Tabs, end: Vec<AnyElement>, cx: &App) -> Div {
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
            .opening(move |menu, _, _| {
                hidden.iter().fold(menu, |menu, (ix, label)| {
                    let (ix, on_pick) = (*ix, Rc::clone(&on_pick));
                    menu.item(
                        super::menu_item(label.clone())
                            .on_click(move |_, window, cx| on_pick(ix, window, cx)),
                    )
                })
            });
            pieces.push(Piece::whole(menu));
        }
        pieces
    });
    // The words of the first tab start at the bar's edge, where the title
    // over them does: its padding is taken back (#867).
    let row = div().flex_1().min_w_0().ml(-scaled(TAB_PAD)).child(row);
    h_flex()
        .w_full()
        .flex_none()
        .gap_3()
        .items_center()
        // A style of floating cards draws no hairline under a bar.
        .when(t.lines, |bar| {
            bar.border_b(t.border_width).border_color(t.border)
        })
        .map(|bar| {
            if end.is_empty() {
                bar.child(row)
            } else {
                bar.child(row)
                    .child(h_flex().flex_none().gap_2().items_center().children(end))
            }
        })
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
        .px(scaled(TAB_PAD))
        .cursor_pointer()
        .whitespace_nowrap()
        .text_body()
        .map(|tab| {
            if picked {
                tab.text_color(t.text).font_semibold().child(
                    div()
                        .absolute()
                        .left(scaled(TAB_PAD))
                        .right(scaled(TAB_PAD))
                        .bottom_0()
                        .h(fixed(2.))
                        .bg(t.accent),
                )
            } else {
                tab.text_color(t.text2).hover(|tab| tab.text_color(t.text))
            }
        })
        .child(
            div()
                .debug_selector(move || format!("{id}-{ix}"))
                .child(label),
        )
        .on_click(move |_, window, cx| on_pick(ix, window, cx))
        .into_any_element()
}

/// A toolbar's line (issue #401): its controls at the start, its facts
/// and actions at the end. While the line is too short the facts leave,
/// then the actions that do not lead show as their icons, then the
/// leading action's estimate goes to its tooltip (`fit_toolbar`). Shorter
/// still, the controls take their shorter form (a view switch as one
/// button with a menu), and then the facts and actions go to a second
/// line, so the leading action and its info mark are never cut (#637,
/// `fit_toolbar_lines`).
pub fn toolbar_line(tools: Toolbar, height: Pixels) -> Line {
    let gap = scaled_px(GAP);
    let parts: Rc<RefCell<Option<ToolbarParts>>> = Rc::default();
    let planned = Rc::clone(&parts);
    // The line places a gap on each side of what fills its middle, one
    // more than the rule counts.
    let fit = move |room: Pixels, parts: &Counts| {
        parts.fewest_lines(
            |shorter| {
                fit_toolbar_lines(
                    (room - gap).into(),
                    parts.start_needs.into(),
                    shorter.into(),
                    parts.needs,
                    gap.into(),
                )
            },
            |fitted| fitted.lines,
        )
    };
    lines(
        height,
        gap,
        move |window, cx| {
            let measured = ToolbarParts::measure(tools, gap, false, window, cx);
            let count = measured.counts();
            *planned.borrow_mut() = Some(measured);
            Box::new(move |room| fit(room, &count).0.lines)
        },
        move |room, window, cx| {
            let Some(mut parts) = parts.borrow_mut().take() else {
                return Vec::new();
            };
            let (fitted, barest) = fit(room + laid_slack(), &parts.counts());
            seen_cut(fitted.form);
            // What the bar cuts is cut in its barest form.
            let mut end = parts
                .end(fitted.form.max(ToolbarForm::Icons), cx)
                .into_any_element();
            let end_needs = needs(&mut end, window, cx);
            let (start, start_needs) = parts.take_start(fitted.shorter, barest, None);
            let info_needs = parts.info_needs;
            let has_start = !start.is_empty();
            let mut pieces = start;
            let between = if fitted.lines > 1 {
                // The controls keep the first line; the end takes the
                // second.
                pieces.push(Piece::next_line());
                room - end_needs - info_needs - gap
            } else {
                let gaps = if has_start { gap + gap } else { gap };
                room - start_needs - end_needs - info_needs - gaps
            };
            pieces.push(Piece::held(yielding(div()), between.max(px(0.))));
            pieces.push(Piece::whole(end));
            // The info mark is a piece of its own: an element measured
            // here cannot go inside another.
            pieces.extend(parts.info.take().map(Piece::whole));
            pieces
        },
    )
}

/// A toolbar's pieces, built once: its controls (and the shorter form of
/// those that have one) and its info mark, each with what it needs, and
/// what its end needs in each form. Built where a line asks for its
/// layout, and placed where it is laid out; each control is a piece of
/// its own, so a shorter one can take its place.
struct ToolbarParts {
    controls: Vec<AnyElement>,
    control_needs: Vec<Pixels>,
    /// The shorter form of a control, at its index, with what it needs.
    shorter: Vec<Option<(AnyElement, Pixels)>>,
    /// The barest form of a control, the same way.
    barest: Vec<Option<(AnyElement, Pixels)>>,
    gap: Pixels,
    start_needs: Pixels,
    shorter_needs: Pixels,
    barest_needs: Pixels,
    info: Option<AnyElement>,
    /// What the info mark takes after the end, its gap included.
    info_needs: Pixels,
    facts: Vec<Fact>,
    actions: Vec<Action>,
    needs: ToolbarNeeds,
}

/// A strip row's toolbar, built once, and what its stages need.
type RowParts = (ToolbarParts, Vec<StageNeeds>);

/// What a toolbar's rule reads of its parts, kept for its layout.
struct Counts {
    start_needs: Pixels,
    shorter_needs: Pixels,
    barest_needs: Pixels,
    needs: ToolbarNeeds,
}

impl Counts {
    /// What `fit` gives with the controls' shorter forms, or with their
    /// barest where that saves a line, and whether it took those.
    fn fewest_lines<T>(&self, fit: impl Fn(Pixels) -> T, lines: impl Fn(&T) -> usize) -> (T, bool) {
        let shorter = fit(self.shorter_needs);
        if self.barest_needs >= self.shorter_needs || lines(&shorter) == 1 {
            return (shorter, false);
        }
        let barest = fit(self.barest_needs);
        if lines(&barest) < lines(&shorter) {
            (barest, true)
        } else {
            (shorter, false)
        }
    }
}

impl ToolbarParts {
    /// `tools`, measured. The info mark brings its gap as its own
    /// padding when `padded` (a row whose pieces bring their own gaps),
    /// and counts the line's gap before it otherwise.
    fn measure(
        tools: Toolbar,
        gap: Pixels,
        padded: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let Toolbar {
            controls,
            shorter,
            barest,
            facts,
            actions,
            info,
        } = tools;
        let held = |control: AnyElement| div().flex_none().child(control).into_any_element();
        let mut controls: Vec<AnyElement> = controls.into_iter().map(held).collect();
        let control_needs: Vec<Pixels> = controls
            .iter_mut()
            .map(|control| needs(control, window, cx))
            .collect();
        let mut in_form = |given: Vec<(usize, AnyElement)>| {
            let mut placed: Vec<Option<(AnyElement, Pixels)>> =
                control_needs.iter().map(|_| None).collect();
            for (ix, control) in given {
                if let Some(place) = placed.get_mut(ix) {
                    let mut control = held(control);
                    let width = needs(&mut control, window, cx);
                    *place = Some((control, width));
                }
            }
            placed
        };
        let short = in_form(shorter);
        let bare = in_form(barest);
        let joined = |widths: &mut dyn Iterator<Item = Pixels>| {
            let (sum, count) = widths.fold((px(0.), 0usize), |(sum, n), w| (sum + w, n + 1));
            sum + gap * count.saturating_sub(1) as f32
        };
        let start_needs = joined(&mut control_needs.iter().copied());
        let shorter_needs = joined(
            &mut control_needs
                .iter()
                .zip(&short)
                .map(|(whole, short)| short.as_ref().map_or(*whole, |(_, width)| *width)),
        );
        let barest_needs = joined(&mut control_needs.iter().zip(short.iter().zip(&bare)).map(
            |(whole, (short, bare))| {
                (bare.as_ref().or(short.as_ref())).map_or(*whole, |(_, width)| *width)
            },
        ));
        let mut info = info.map(|info| {
            div()
                .flex_none()
                .when(padded, |mark| mark.pl(gap))
                .child(info)
                .into_any_element()
        });
        let info_needs = info.as_mut().map_or(px(0.), |info| {
            needs(info, window, cx) + if padded { px(0.) } else { gap }
        });
        let mut parts = Self {
            controls,
            control_needs,
            shorter: short,
            barest: bare,
            gap,
            start_needs,
            shorter_needs,
            barest_needs,
            info,
            info_needs,
            facts,
            actions,
            needs: ToolbarNeeds {
                whole: 0.,
                actions: 0.,
                lead: 0.,
                icons: 0.,
            },
        };
        let mut measure = |form: ToolbarForm, cx: &mut App| -> f32 {
            let mut drawn = parts.end(form, cx).into_any_element();
            (needs(&mut drawn, window, cx) + info_needs).into()
        };
        let needs = ToolbarNeeds {
            whole: measure(ToolbarForm::Whole, cx),
            actions: measure(ToolbarForm::Actions, cx),
            lead: measure(ToolbarForm::Lead, cx),
            icons: measure(ToolbarForm::Icons, cx),
        };
        parts.needs = needs;
        parts
    }

    fn counts(&self) -> Counts {
        Counts {
            start_needs: self.start_needs,
            shorter_needs: self.shorter_needs,
            barest_needs: self.barest_needs,
            needs: self.needs,
        }
    }

    /// The controls as pieces, each in its shorter form when `shorter` (the
    /// barest it has when `barest` too),
    /// and what they need together. With `spaced`, a row whose pieces
    /// bring their own gaps, a space that wide goes between two.
    fn take_start(
        &mut self,
        shorter: bool,
        barest: bool,
        spaced: Option<Pixels>,
    ) -> (Vec<Piece>, Pixels) {
        let controls = std::mem::take(&mut self.controls);
        let mut pieces = Vec::new();
        let mut width = px(0.);
        for (ix, control) in controls.into_iter().enumerate() {
            let short = if shorter {
                let bare = (self.barest.get_mut(ix))
                    .filter(|_| barest)
                    .and_then(Option::take);
                bare.or_else(|| self.shorter.get_mut(ix).and_then(Option::take))
            } else {
                None
            };
            let (control, needed) = short.unwrap_or((control, self.control_needs[ix]));
            if ix > 0 {
                width += self.gap;
                if let Some(space) = spaced {
                    pieces.push(Piece::whole(div().flex_none().w(space)));
                }
            }
            width += needed;
            pieces.push(Piece::whole(control));
        }
        (pieces, width)
    }

    /// The facts and actions at a toolbar's end, in `form`.
    fn end(&self, form: ToolbarForm, cx: &App) -> Div {
        h_flex()
            .flex_none()
            .gap(self.gap)
            .items_center()
            .when(
                form == ToolbarForm::Whole && !self.facts.is_empty(),
                |end| end.child(super::facts_line(&self.facts, cx).flex_none()),
            )
            .children(
                self.actions
                    .iter()
                    .map(|action| toolbar_action(action, form, cx)),
            )
    }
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
    /// Something of it waits to be looked at. The fact counts it; where
    /// the fact has no room, an eye says so.
    pub unseen: bool,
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
/// start, the toolbar at the end. What gives way in a short row is
/// `fit_strip_row`'s to say: an action's name before a stage's; and when
/// even the marks and the barest toolbar do not fit, the toolbar goes to
/// a line of its own under the strip, so its leading action is never
/// cut (#637). The strip and the toolbar are each what a tour lights
/// ([`TourAnchor::Stages`], [`TourAnchor::Toolbar`]).
pub fn strip_row(stages: Vec<StripStage>, tools: Toolbar, height: Pixels) -> Line {
    use crate::tour::Anchored as _;
    let gap = scaled_px(GAP);
    let strip_gap = scaled_px(2.);
    // What stays free between the two, so they never read as one.
    let between = scaled_px(16.);
    let stage_needs = move |stages: &[StripStage], window: &mut Window, cx: &mut App| {
        let forms = [StageForm::Whole, StageForm::Named, StageForm::Mark];
        stages
            .iter()
            .enumerate()
            .map(|(ix, stage)| {
                let [whole, named, mark] = forms.map(|form| {
                    let mut drawn = strip_stage(ix, stage, form, height, true);
                    needs(&mut drawn, window, cx).into()
                });
                StageNeeds { whole, named, mark }
            })
            .collect::<Vec<_>>()
    };
    let current = stages.iter().position(|stage| stage.current).unwrap_or(0);
    let fit = move |room: Pixels, stages: &[StageNeeds], counts: &Counts| {
        counts.fewest_lines(
            |shorter| {
                fit_strip_row(
                    room.into(),
                    stages,
                    current,
                    strip_gap.into(),
                    counts.start_needs.into(),
                    shorter.into(),
                    counts.needs,
                    gap.into(),
                    between.into(),
                )
            },
            |row| row.lines,
        )
    };
    let parts: Rc<RefCell<Option<RowParts>>> = Rc::default();
    let planned = Rc::clone(&parts);
    // The pieces bring their own gaps: the strip's are not the toolbar's.
    lines(
        height,
        px(0.),
        {
            let stages = stages.clone();
            move |window, cx| {
                let measured = ToolbarParts::measure(tools, gap, true, window, cx);
                let needed = stage_needs(&stages, window, cx);
                let counts = measured.counts();
                let kept = needed.clone();
                *planned.borrow_mut() = Some((measured, needed));
                Box::new(move |room| fit(room, &kept, &counts).0.lines)
            }
        },
        move |room, window, cx| {
            let Some((mut parts, needed)) = parts.borrow_mut().take() else {
                return Vec::new();
            };
            let (row, barest) = fit(room + laid_slack(), &needed, &parts.counts());
            seen_cut(row.tools);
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
                        .zip(row.stages)
                        .map(|((ix, stage), form)| strip_stage(ix, stage, form, height, true)),
                )
                .tour_anchor(TourAnchor::Stages, Side::Below, None)
                .into_any_element();
            let strip_needs = needs(&mut strip, window, cx);
            let mut end = parts
                .end(row.tools.max(ToolbarForm::Icons), cx)
                .into_any_element();
            let end_needs = needs(&mut end, window, cx);
            let (start, start_needs) = parts.take_start(row.shorter, barest, Some(gap));
            let info_needs = parts.info_needs;
            let joint = if !start.is_empty() && end_needs > px(0.) {
                gap
            } else {
                px(0.)
            };
            let tools_needs = start_needs + joint + end_needs + info_needs;
            let space = |width: Pixels| Piece::held(yielding(div()), width.max(px(0.)));
            let mut pieces = vec![Piece::whole(strip)];
            // The toolbar's own lines: under the strip when it left the
            // strip's row, and its end under its controls when one line
            // does not hold both.
            let tools_lines = row.lines.saturating_sub(1);
            let own_line = tools_lines > 0;
            if own_line {
                pieces.push(Piece::next_line());
            } else {
                // What the rule keeps free between the two, as a gap of
                // its own: a held piece takes no more than it holds.
                pieces.push(Piece::whole(div().flex_none().w(between)));
                pieces.push(space(room - strip_needs - between - tools_needs));
            }
            if tools_needs > px(0.) {
                // What a tour lights around the toolbar: its pieces are
                // each measured by itself, so none holds the others.
                let (width, high) = if own_line {
                    (room, tools_lines)
                } else {
                    (tools_needs, 1)
                };
                pieces.push(Piece::behind(
                    div()
                        .relative()
                        .h(height * high as f32)
                        .w_full()
                        .tour_anchor(TourAnchor::Toolbar, Side::Below, None),
                    width,
                ));
            }
            pieces.extend(start);
            if tools_lines > 1 {
                // The end on the line under the controls.
                pieces.push(Piece::next_line());
                pieces.push(space(room - end_needs - info_needs));
            } else if joint > px(0.) {
                // A gap of its own: a held piece takes no more than it
                // holds.
                pieces.push(Piece::whole(div().flex_none().w(joint)));
            }
            pieces.push(Piece::whole(end));
            pieces.extend(parts.info.take().map(Piece::whole));
            pieces
        },
    )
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
        .when(stage.unseen && form != StageForm::Whole, |place| {
            place.child(
                Icon::new(IconName::Eye)
                    .size(scaled(12.))
                    .text_color(t.info),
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
