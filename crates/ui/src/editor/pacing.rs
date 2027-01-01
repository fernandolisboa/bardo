//! The pacing check in the editor (#475): a line above the timeline that
//! says the picture stands still for too long, and the list of where, in
//! the inspector while nothing is selected.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::{Control, PacingNotice, Side, Text, TourAnchor};
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Context, SharedString, div, px};

use super::{
    EditorScreen, HAIRLINE, OUTLINE, RAISED, RAISED_HOVER, TEXT, TEXT_2, TEXT_3, color, icon,
    label, tool_button,
};
use crate::guide;
use crate::kit::{self, Ways, grouped};
use crate::shell::tr;
use crate::tour::Anchored as _;

/// How the list is shown.
#[derive(Default)]
pub(super) struct PacingList {
    /// Past the first [`PacingNotice::FIRST`].
    all: bool,
    /// The row under the playhead comes into view once drawn.
    reveal: Rc<Cell<bool>>,
}

impl EditorScreen {
    fn pacing(&self) -> Option<&PacingNotice> {
        self.editor.as_ref()?.view().pacing.as_ref()
    }

    /// Shows the list, in place of the selection or another panel, with
    /// the playhead on the stretch that starts at `at`, or where it is.
    /// The row under the playhead comes into view.
    pub fn show_pacing(&mut self, at: Option<Duration>, cx: &mut Context<Self>) {
        self.close_map(cx);
        if self.retention.on {
            self.toggle_retention(cx);
        }
        if self.cuts.on {
            self.toggle_cuts(cx);
        }
        self.select(None, cx);
        self.excerpts_form.first = false;
        self.inspector_scroll.set_offset(Default::default());
        if let Some(at) = at {
            self.seek_into_view(at, cx);
        }
        let playhead = self.editor.as_ref().map(|editor| editor.playhead());
        let on_a_row = self.pacing().zip(playhead).is_some_and(|(pacing, time)| {
            pacing.stretches.iter().any(|stretch| stretch.holds(time))
        });
        self.pacing_list.reveal.set(on_a_row);
    }

    pub(super) fn has_pacing(&self) -> bool {
        self.pacing().is_some()
    }

    /// Whether the inspector shows this list, and the excerpts', now.
    pub(super) fn lists_checks(&self) -> bool {
        self.map.is_none()
            && !self.retention.on
            && !self.cuts.on
            && (self.editor.as_ref()).is_some_and(|editor| {
                editor.selection().is_none() && editor.selected_lane().is_none()
            })
    }

    /// The line above the timeline: how many stretches, and the way to
    /// the list while the inspector shows something else.
    pub(super) fn render_pacing_banner(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let pacing = self.pacing()?;
        // Under the excerpts, it may start out of sight.
        let under = self.excerpts_form.first && self.excerpts().is_some();
        let listed = self.lists_checks() && !under;
        Some(
            h_flex()
                // As tall with the button as without it, so the preview
                // keeps its size.
                .min_h(px(41.))
                .px_3()
                .py_1p5()
                .gap_2()
                .bg(color(RAISED))
                .border_b_1()
                .border_color(color(HAIRLINE))
                .child(icon(IconName::Info, TEXT_2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.))
                        .text_color(color(TEXT_2))
                        .child(SharedString::from(bardo.gate_text(&pacing.gate()))),
                )
                .when(!listed, |banner| {
                    banner.child(
                        tool_button("pacing-show", tr(bardo, Text::PacingShow), true, false)
                            .flex_none()
                            .border_1()
                            .border_color(color(OUTLINE))
                            .child(tr(bardo, Text::PacingShow))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.show_pacing(None, cx)
                            })),
                    )
                })
                .tour_anchor(
                    TourAnchor::Control(Control::EditorPacing),
                    Side::Above,
                    None,
                )
                .into_any_element(),
        )
    }

    /// Every stretch, by when it starts; one clicked puts the playhead
    /// there, and the one under the playhead reads as picked.
    pub(super) fn render_pacing_list(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let pacing = self.pacing()?;
        let playhead = self.editor.as_ref()?.playhead();
        let small = |text: String| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(SharedString::from(text))
        };
        let all = self.pacing_list.all;
        let rows = (pacing.listed(all, Some(playhead)).into_iter()).map(|(index, stretch)| {
            let at = stretch.at;
            let here = stretch.holds(playhead);
            tool_button(
                ("pacing-stretch", index),
                SharedString::from(bardo.still_stretch_text(&stretch)),
                true,
                here,
            )
            .chosen(here)
            .w_full()
            .justify_start()
            .child(SharedString::from(bardo.still_stretch_text(&stretch)))
            .tooltip(kit::tip(tr(bardo, Text::PacingGoTo)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.seek_into_view(at, cx)))
            .when(here, |row| {
                row.child(kit::reveal_once(
                    Rc::clone(&self.pacing_list.reveal),
                    Some(&self.inspector_scroll),
                ))
            })
        });
        let more = pacing.is_long().then(|| {
            let says = if all {
                tr(bardo, Text::PacingShowFewer)
            } else {
                let n = pacing.stretches.len().to_string();
                SharedString::from(bardo.text_with(Text::PacingShowAll, &[("n", &n)]))
            };
            tool_button("pacing-all", says.clone(), true, false)
                .w_full()
                .border_1()
                .border_color(color(OUTLINE))
                .child(says)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.pacing_list.all = !this.pacing_list.all;
                    cx.notify();
                }))
        });
        Some(
            v_flex()
                .gap_1p5()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(label(tr(bardo, Text::PacingTitle), TEXT))
                        .child(guide::info_inked(
                            bardo,
                            "pacing-info",
                            (color(TEXT_2), color(RAISED_HOVER)),
                            tr(bardo, Text::PacingHint),
                            guide::refs::EDITOR_PACING,
                            cx,
                        )),
                )
                .child(small(bardo.pacing_basis_text(pacing)))
                .child(grouped(
                    Ways::Column,
                    v_flex().gap_0p5().children(rows).children(more),
                ))
                .into_any_element(),
        )
    }
}
