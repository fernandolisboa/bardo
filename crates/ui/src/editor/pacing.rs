//! The pacing check in the editor (#475): a line above the timeline that
//! says the picture stands still for too long, and the list of where, in
//! the inspector while nothing is selected.

use std::time::Duration;

use bardo_app::{Control, PacingNotice, Side, Text, TourAnchor};
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Context, SharedString, div, px};

use super::{
    EditorScreen, HAIRLINE, OUTLINE, RAISED, TEXT, TEXT_2, TEXT_3, color, icon, label, tool_button,
};
use crate::guide;
use crate::shell::tr;
use crate::tour::Anchored as _;

impl EditorScreen {
    fn pacing(&self) -> Option<&PacingNotice> {
        self.editor.as_ref()?.view().pacing.as_ref()
    }

    /// Shows the list, in place of the selection or another panel, with
    /// the playhead on the stretch that starts at `at`.
    pub fn show_pacing(&mut self, at: Option<Duration>, cx: &mut Context<Self>) {
        if self.retention.on {
            self.toggle_retention(cx);
        }
        if self.cuts.on {
            self.toggle_cuts(cx);
        }
        self.select(None, cx);
        self.inspector_scroll.set_offset(Default::default());
        if let Some(at) = at {
            self.seek(at, cx);
        }
    }

    /// Whether the inspector shows the list now.
    fn lists_pacing(&self) -> bool {
        !self.retention.on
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
        Some(
            h_flex()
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
                .when(!self.lists_pacing(), |banner| {
                    banner.child(
                        tool_button("pacing-show", true, false)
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
        let rows = pacing.stretches.iter().enumerate().map(|(index, stretch)| {
            let at = stretch.at;
            let here = (at..stretch.end()).contains(&playhead);
            tool_button(("pacing-stretch", index), true, here)
                .w_full()
                .justify_start()
                .child(SharedString::from(bardo.still_stretch_text(stretch)))
                .tooltip(crate::kit::tip(tr(bardo, Text::PacingGoTo)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.seek(at, cx)))
        });
        Some(
            v_flex()
                .gap_1p5()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(label(tr(bardo, Text::PacingTitle), TEXT))
                        .child(guide::info(
                            bardo,
                            "pacing-info",
                            tr(bardo, Text::PacingHint),
                            guide::refs::EDITOR_PACING,
                        )),
                )
                .child(small(bardo.pacing_basis_text(pacing)))
                .child(v_flex().gap_0p5().children(rows))
                .into_any_element(),
        )
    }
}
