//! The variety notice (#476): a video much like its channel's last ones.
//! The Overview and the upload and export reviews show it with the same
//! words: what repeats, each with the way to where it is changed. It
//! never blocks.

use std::rc::Rc;

use bardo_app::{Bardo, Text, VarietyNotice, VarietyPlace};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, SharedString, Window, div};

use crate::appearance::look;
use crate::guide;
use crate::kit::{self, TextRoles as _, Tone};
use crate::shell::tr;

/// Takes the user to where something that repeats is changed.
pub(crate) type GoTo = Rc<dyn Fn(VarietyPlace, &mut Window, &mut App)>;

/// Where the notice stands.
pub(crate) struct Shown {
    /// Tells its links apart from another notice's on the same screen.
    pub id: SharedString,
    /// The video's title and its channel's name, on a screen of several.
    pub video: Option<(String, String)>,
    /// The place the notice is on: what is changed there is no link.
    pub here: Option<VarietyPlace>,
    pub go: GoTo,
}

/// One of the things in the wrapped rows, a link or plain words, all as
/// tall.
fn line(words: impl IntoElement) -> Div {
    h_flex().min_h_5().min_w_0().text_caption().child(words)
}

pub(crate) fn notice(bardo: &Bardo, notice: &VarietyNotice, shown: Shown, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let variety = &notice.variety;
    let repeated = variety.repeated.len().to_string();
    let compared = variety.compared.to_string();
    let videos = variety.look_back.videos().to_string();
    let mut values = vec![
        ("repeated", repeated.as_str()),
        ("compared", compared.as_str()),
        ("videos", videos.as_str()),
    ];
    let all = variety.repeated.len() == variety.compared;
    let text = match &shown.video {
        Some((video, channel)) => {
            values.extend([("video", video.as_str()), ("channel", channel.as_str())]);
            if all {
                Text::VarietyNoticeVideoAll
            } else {
                Text::VarietyNoticeVideo
            }
        }
        None if all => Text::VarietyNoticeAll,
        None => Text::VarietyNoticeOver,
    };
    let threshold = notice.threshold.percent().to_string();
    let links = variety.repeated.iter().map(|one| {
        let place = notice.place_of(one.aspect);
        let here = place.is_some() && shown.here == place;
        let label = SharedString::from(bardo.text_with(
            match place {
                None => Text::VarietyRepeatedLater,
                Some(_) if here => Text::VarietyRepeatedHere,
                Some(VarietyPlace::Templates) => Text::VarietyRepeatedTemplate,
                Some(_) => Text::VarietyRepeated,
            },
            &[
                ("aspect", &bardo.text(Text::VarietyAspectName(one.aspect))),
                ("same", &one.videos.to_string()),
                ("videos", &videos),
            ],
        ));
        let Some(place) = place.filter(|_| !here) else {
            return line(div().child(label)).into_any_element();
        };
        let go = Rc::clone(&shown.go);
        line(
            kit::link(
                SharedString::from(format!("{}-{}", shown.id, one.aspect.code())),
                label,
            )
            .on_click(move |_, window, cx| go(place, window, cx)),
        )
        .into_any_element()
    });
    // The policy is weighed when a post goes: the Overview says less.
    let why = if shown.video.is_some() {
        tr(bardo, Text::VarietyNoticeQuiet)
    } else {
        SharedString::from(bardo.text_with(Text::VarietyNoticeWhy, &[("threshold", &threshold)]))
    };
    v_flex()
        .min_w_0()
        .gap_1()
        .child(
            kit::notice(
                Tone::Warning,
                SharedString::from(bardo.text_with(text, &values)),
                cx,
            )
            .text_caption(),
        )
        .child(
            h_flex()
                .flex_wrap()
                .items_center()
                .gap_x_3()
                .gap_y_1()
                .child(line(
                    div()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::VarietyRepeats)),
                ))
                .children(links),
        )
        .child(guide::note(
            bardo,
            SharedString::from(format!("{}-more", shown.id)),
            why,
            guide::refs::UPLOADING_VARIETY,
            cx,
        ))
        .into_any_element()
}
