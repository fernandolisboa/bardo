//! An open record is headed by its name, and what has a picture opens on it
//! (issue #971).

use bardo_app::bardo_domain::{ScenesForm, UiStyle};
use bardo_app::{Destination, GuidePlace, LibraryTab, ShowcasePlace};
use gpui_kit::{Entity, SharedString, TestAppContext, VisualTestContext, size};

use crate::attention_tests::shell_over;
use crate::kit::tests::take_titles;
use crate::parts::FormHeading;
use crate::shell::Shell;
use crate::{headless, kit, layout};

#[test]
fn a_record_is_headed_by_its_name_as_it_is_typed() {
    let title = |saved, typed| {
        FormHeading::of_record(saved, typed, SharedString::from("New character"))
            .title
            .to_string()
    };
    assert_eq!(title(None, ""), "New character");
    assert_eq!(title(None, "Ana"), "New character");
    assert_eq!(title(Some("Ana"), "Ana"), "Ana");
    assert_eq!(title(Some("Ana"), " Ana Lua "), "Ana Lua");
    // Emptied, it is still the one saved.
    assert_eq!(title(Some("Ana"), "  "), "Ana");
}

// A test each, so they run side by side.

#[gpui_kit::test]
fn a_record_opens_on_its_name_and_its_picture_in_bancada(cx: &mut TestAppContext) {
    opens_on_its_name_and_picture(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn a_record_opens_on_its_name_and_its_picture_in_palco(cx: &mut TestAppContext) {
    opens_on_its_name_and_picture(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn a_record_opens_on_its_name_and_its_picture_in_caderno(cx: &mut TestAppContext) {
    opens_on_its_name_and_picture(UiStyle::Caderno, cx);
}

/// Opens `place` and says the titles over its form.
fn titles(place: GuidePlace, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    cx.run_until_parked();
    take_titles();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let mut titles = take_titles();
    titles.dedup();
    titles
}

fn resize(width: f32, height: f32, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
    cx.run_until_parked();
}

fn opens_on_its_name_and_picture(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    // The narrator's look: a picture taller than wide.
    let narrator = bardo.personas().unwrap()[0].clone();
    let tall = bardo
        .products()
        .unwrap()
        .iter()
        .flat_map(|product| bardo.product_images(product.id).unwrap())
        .find(|image| image.picture.height() > image.picture.width())
        .expect("a tall picture");
    let file = folder.path().join("look.png");
    std::fs::write(&file, tall.picture.bytes()).unwrap();
    bardo.import_look(narrator.id, &file, true).unwrap();

    let world: Vec<String> = bardo
        .world(
            bardo.open_project().unwrap().map(|project| project.id),
            false,
        )
        .unwrap()
        .iter()
        .map(|card| card.character.name().to_owned())
        .collect();
    let narrators = vec![narrator.details.name().to_owned()];
    let products: Vec<String> = bardo
        .products()
        .unwrap()
        .iter()
        .map(|product| product.brief.name().to_owned())
        .collect();
    let channels: Vec<String> = bardo
        .channels()
        .unwrap()
        .iter()
        .map(|channel| channel.details.name().to_owned())
        .collect();
    let (shell, cx) = shell_over(bardo, cx);
    cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));

    resize(1260., 780., cx);
    let places = [
        (GuidePlace::Screen(Destination::Channels), &channels),
        (GuidePlace::Screen(Destination::Narrators), &narrators),
        (GuidePlace::Library(LibraryTab::Narrators), &narrators),
        (GuidePlace::Screen(Destination::Products), &products),
        (GuidePlace::Library(LibraryTab::Products), &products),
        (GuidePlace::Screen(Destination::World), &world),
    ];
    for (place, names) in places {
        let titles = titles(place, &shell, cx);
        assert_eq!(titles.len(), 1, "{style:?}, {place:?}: {titles:?}");
        assert!(
            names.contains(&titles[0]),
            "{style:?}, {place:?}: {titles:?}"
        );
    }

    // The character's portrait, whole over the bar of *Save*, before the name.
    let portrait = cx.debug_bounds("world-picture-0").expect("the portrait");
    let save = cx.debug_bounds("save-character").expect("the bar");
    assert!(portrait.size.width >= kit::fixed(160.), "{portrait:?}");
    assert!(
        portrait.bottom() < save.top(),
        "{style:?}: {portrait:?}, {save:?}"
    );
    let look = "world-appearance";
    let field = cx.debug_bounds(look).expect("the appearance");
    assert!(field.top() > portrait.bottom(), "{style:?}: {field:?}");

    // Where the record has two columns it is beside them.
    resize(1920., 1040., cx);
    let portrait = cx.debug_bounds("world-picture-0").expect("the portrait");
    let field = cx.debug_bounds(look).expect("the appearance");
    assert!(portrait.left() > field.right(), "{style:?}: {portrait:?}");
    let save = cx.debug_bounds("save-character").expect("the bar");
    assert!(portrait.bottom() < save.top(), "{style:?}: {portrait:?}");

    // In the narrowest window it stays inside its column.
    resize(640., 600., cx);
    let portrait = cx.debug_bounds("world-picture-0").expect("the portrait");
    assert!(
        portrait.right() <= kit::fixed(640.),
        "{style:?}: {portrait:?}"
    );

    for place in [Destination::Narrators, Destination::Products] {
        // Beside the name, and under it in a narrow column.
        for (width, beside) in [(1260., true), (640., false)] {
            resize(width, 780., cx);
            titles(GuidePlace::Screen(place), &shell, cx);
            let picture = cx.debug_bounds("form-picture").expect("the picture");
            let title = cx.debug_bounds("form-title").expect("the name");
            let said = format!("{style:?}, {place:?} at {width}: {picture:?}, {title:?}");
            assert_eq!(picture.size.width, kit::fixed(kit::HEAD_PICTURE), "{said}");
            assert!(picture.right() <= kit::fixed(width), "{said}");
            if beside {
                assert!(title.left() > picture.right(), "{said}");
                assert!(
                    (title.top() - picture.top()).abs() < kit::fixed(12.),
                    "{said}"
                );
            } else {
                assert!(title.bottom() < picture.top(), "{said}");
            }
        }
    }
}
