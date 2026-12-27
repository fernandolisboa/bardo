//! The three titles of a YouTube post, each a click from the field
//! (issue #861).

use bardo_app::bardo_domain::{Network, UiStyle, VideoFormat};
use gpui_kit::{AppContext as _, TestAppContext};

use super::{ProjectsScreen, Stage};
use crate::{appearance, layout};

#[gpui_kit::test]
fn a_title_used_fills_the_field_and_the_one_it_replaces_stays_a_click_away(
    cx: &mut TestAppContext,
) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let project = bardo
        .channels()
        .unwrap()
        .into_iter()
        .flat_map(|channel| bardo.video_projects(channel.id).unwrap())
        .find(|video| video.title == bardo_e2e::seed::PROJECT_TITLE)
        .unwrap();
    let format = bardo.video_format(&project).unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let (screen, cx) = cx.add_window_view(|window, cx| ProjectsScreen::new(bardo, window, cx));
    let [first, second, third] = bardo_e2e::seed::OFFERED_TITLES;
    screen.update_in(cx, |screen, window, cx| {
        screen.show_project(project.id, window, cx);
        screen.show_stage(Stage::Publish, window, cx);
        screen.pick_network(Network::YouTube, window, cx);
        assert_eq!(screen.metadata_title.read(cx).value().as_ref(), first);

        screen.use_title(third.to_owned(), window, cx);
        assert_eq!(screen.metadata_title.read(cx).value().as_ref(), third);

        // Only the field changed: saved, the three are still there.
        let draft = screen.metadata_draft(cx);
        let view = screen.bardo.update(cx, |bardo, _| {
            bardo
                .edit_metadata(project.id, Network::YouTube, draft)
                .unwrap();
            bardo.export_view(project.id).unwrap()
        });
        let post = view
            .targets
            .iter()
            .find(|target| target.network == Network::YouTube)
            .and_then(|target| target.metadata.as_ref())
            .unwrap();
        assert_eq!(post.title(), third);
        assert_eq!(post.titles(), [first, second, third]);
        // Studio tests the titles of a long video only.
        assert_eq!(view.long, format == VideoFormat::Long);
    });
}
