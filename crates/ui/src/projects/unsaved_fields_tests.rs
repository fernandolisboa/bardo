//! The texts of a video's stages other than its script (issue #953): what
//! is typed and not saved stays with its video, and never lands anywhere
//! else.

use std::path::Path;
use std::time::SystemTime;

use bardo_app::bardo_domain::{
    BriefWord, CameraField, CaptureRepository as _, CardLine, ControlVideo, Network, PlacementText,
    PostPart, PostText, ProductPictures, Said, SceneKind, ScenePlanRepository as _, SceneText,
    TakePrompt, ThumbnailText, TypedText, VideoProjectId, control_fingerprint, needed_analyses,
};
use bardo_app::{Destination, GuidePlace, ShowcasePlace, Stage};
use bardo_storage::Database;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, size};

use super::ProjectsScreen;
use super::export::Rewrite;
use super::publish_tests::{render_ready, shows};
use super::scenes::SceneAction;
use super::unsaved_tests::kept_of;
use crate::kit;
use crate::shell::Shell;

mod chat;
mod composed_form;
mod custom_form;
mod dossier;
mod script_form;
mod three_d_form;
mod who_appears;

const TYPED: &str = "Água fria. ";

/// A field, whichever kind it is.
enum Field {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

/// Texts one button saves, and what stands beside them.
struct Group {
    stage: Stage,
    fields: Vec<TypedText>,
    chip: &'static str,
    save: String,
    discard: String,
}

struct Open<'a> {
    shell: Entity<Shell>,
    screen: Entity<ProjectsScreen>,
    video: VideoProjectId,
    db: Database,
    raw: rusqlite::Connection,
    cx: &'a mut VisualTestContext,
}

/// Makes the showcase's finished video an ad of its product, with texts for
/// an ad manager and an end card.
fn make_an_ad(folder: &Path, video: VideoProjectId) {
    let raw = rusqlite::Connection::open(folder.join("bardo.db")).unwrap();
    raw.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
    let id = video.to_string();
    for sql in [
        "UPDATE ad_brief_claim SET project_id = ?1",
        "UPDATE ad_brief SET project_id = ?1, confirmed_at = 1",
        "UPDATE video_project SET product_id = (SELECT product_id FROM ad_brief) WHERE id = ?1",
        "INSERT INTO ad_texts VALUES (?1, 'Your desk, at night.', 'A small planet', 0)",
    ] {
        raw.execute(sql, [&id]).unwrap();
    }
    let db = Database::open(&folder.join("bardo.db")).unwrap();
    let mut plan = db.scene_plan(video).unwrap().unwrap();
    let last = plan.scenes().len() - 1;
    let now = SystemTime::now();
    plan.set_scene_kind(
        last,
        SceneKind::EndCard,
        None,
        &ProductPictures::default(),
        now,
    )
    .unwrap();
    db.save_scene_plan(&plan).unwrap();
}

/// Gives the video a file for each network: Publish opens with one.
fn render_it(folder: &Path, video: VideoProjectId) {
    let raw = rusqlite::Connection::open(folder.join("bardo.db")).unwrap();
    let rendered = raw
        .execute(
            "INSERT INTO render (id, project_id, profile_id, account_id, network, aspect,
                                 resolution, codec, bitrate_kbps, max_duration_secs,
                                 loudness_tenths, file, encoder, duration_ns, size_bytes,
                                 cut, rendered_at)
             SELECT account.id, video.id, account.profile_id, account.id, account.network,
                    '9:16', 1080, 'h264', 8000, 60, -140, account.network || '.mp4', 'e',
                    27000000000, 1, 'c', 1
             FROM network_account AS account
             JOIN video_project AS video ON video.channel_id = account.channel_id
             WHERE video.id = ?1",
            [video.to_string()],
        )
        .unwrap();
    assert!(rendered > 1);
}

/// Gives the first take of the video's recording a prompt, as Claude would
/// have written it.
fn write_a_take_prompt(folder: &Path, screen: &ProjectsScreen, cx: &gpui_kit::App) {
    let video = screen.project.unwrap();
    let bardo = screen.bardo.read(cx);
    let db = Database::open(&folder.join("bardo.db")).unwrap();
    let capture = db.capture(video).unwrap().unwrap();
    let analyses = db.analyses(video).unwrap();
    let take = &capture.takes.as_slice()[0];
    let needed = needed_analyses(&analyses, capture.id, 0, take).unwrap();
    let fingerprint = control_fingerprint(capture.id, 0, take, capture.narration, &needed);
    let now = SystemTime::now();
    std::fs::write(bardo.video_folder(video).join("control.mp4"), "video").unwrap();
    db.save_control_video(&ControlVideo {
        project: video,
        capture: capture.id,
        position: 0,
        fingerprint: fingerprint.clone(),
        file: "control.mp4".into(),
        bytes: 5,
        frames: 1,
        uncovered: 0,
        encoder: "mpeg4".into(),
        built_at: now,
        job: None,
        approved_at: Some(now),
        replaced_approval: false,
    })
    .unwrap();
    db.approve_control_video(video, 0, &fingerprint, now)
        .unwrap();
    db.save_take_prompt(&TakePrompt {
        project: video,
        capture: capture.id,
        position: 0,
        control: fingerprint,
        model: bardo.take_models()[0].id.clone(),
        text: "She speaks to the camera.".into(),
        template: None,
        writer: "claude".into(),
        written_at: now,
        job: None,
        edited: false,
    })
    .unwrap();
}

impl<'a> Open<'a> {
    fn new(folder: &Path, ad: bool, cx: &'a mut TestAppContext) -> Self {
        let bardo = crate::headless::showcase(folder);
        let video = render_ready(&bardo).id;
        render_it(folder, video);
        if ad {
            make_an_ad(folder, video);
        }
        let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
        cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(4000.)));
        let screen = shell.read_with(cx, |shell, _| shell.videos().clone());
        let raw = rusqlite::Connection::open(folder.join("bardo.db")).unwrap();
        raw.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        let mut open = Self {
            shell,
            screen,
            video,
            db: Database::open(&folder.join("bardo.db")).unwrap(),
            raw,
            cx,
        };
        open.place(GuidePlace::Stage(Stage::Script));
        open.video(video, Stage::Script);
        open
    }

    fn place(&mut self, place: GuidePlace) {
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.show_place(ShowcasePlace::Place(place), window, cx);
        });
        self.cx.run_until_parked();
    }

    fn video(&mut self, video: VideoProjectId, stage: Stage) {
        // The Brief stage of a video that is no ad opens the newest ad.
        let stage = match stage {
            Stage::Brief if video != self.video => Stage::Script,
            stage => stage,
        };
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.show_project(video, window, cx);
            screen.show_stage(stage, window, cx);
        });
        self.cx.run_until_parked();
    }

    /// Another video of the same channel.
    fn other(&mut self) -> VideoProjectId {
        self.screen.read_with(self.cx, |screen, _| {
            let mut videos = screen.projects.iter();
            videos.find(|video| video.id != self.video).unwrap().id
        })
    }

    /// What a job that ends does.
    fn reload(&mut self) {
        self.screen
            .update_in(self.cx, |screen, window, cx| screen.runs_moved(window, cx));
        self.cx.run_until_parked();
    }

    fn click(&mut self, id: &str) {
        self.cx.run_until_parked();
        let id: &'static str = id.to_owned().leak();
        let at = self.cx.debug_bounds(id).expect(id);
        self.cx.simulate_click(at.center(), Modifiers::default());
        self.cx.run_until_parked();
    }

    fn shows(&mut self, id: &str) -> bool {
        shows(id.to_owned().leak(), self.cx)
    }

    /// Opens the editor of `field`, when it opens on a click.
    fn edit(&mut self, field: TypedText) {
        self.screen
            .update_in(self.cx, |screen, window, cx| match field {
                TypedText::Scene(_, index, text) => {
                    screen.edit_scene(index, text, window, cx);
                    screen.pick_scene(index, cx);
                }
                TypedText::Take(_, index, _) => screen.edit_take_prompt(index, window, cx),
                TypedText::Chapter(start, _) => screen.edit_chapter_title(start, window, cx),
                TypedText::Post(network, _) => screen.pick_network(network, window, cx),
                TypedText::Thumbnail(_) => screen.pick_network(Network::YouTube, window, cx),
                _ => {}
            });
        self.cx.run_until_parked();
    }

    /// What `field` holds: nothing while its editor is on another or shut.
    fn holds(&mut self, field: TypedText) -> Option<String> {
        self.screen.read_with(self.cx, |screen, cx| {
            Some(match screen.field(field, cx)? {
                Field::Line(line) => line.read(cx).value().to_string(),
                Field::Area(area) => area.read(cx).value().to_string(),
            })
        })
    }

    fn put(&mut self, field: TypedText, text: &str) {
        let text = text.to_owned();
        self.screen.update_in(self.cx, |screen, window, cx| {
            match screen.field(field, cx).expect("an open field") {
                Field::Line(line) => line.update(cx, |line, cx| {
                    line.set_selected_range(0..0, cx);
                    line.insert(text, window, cx);
                    cx.emit(InputEvent::Change);
                }),
                Field::Area(area) => area.update(cx, |area, cx| {
                    area.set_selected_range(0..0, cx);
                    area.insert(text, window, cx);
                    cx.emit(InputEvent::Change);
                }),
            }
        });
        self.cx.run_until_parked();
    }

    /// `field` as it is now: a take and a chapter saved say something else.
    fn now(&mut self, field: TypedText) -> TypedText {
        match field {
            TypedText::Take(..) => self.take(),
            TypedText::Chapter(..) => self.chapters()[1],
            field => field,
        }
    }

    fn unsaved_at(&mut self, stage: Stage) -> bool {
        self.screen.read_with(self.cx, |screen, cx| {
            screen.unsaved_stages(cx).contains(&stage)
        })
    }

    fn kept(&self, field: TypedText) -> Option<(String, String)> {
        kept_of(&self.db, self.video, field).map(|kept| (kept.text, kept.over))
    }

    /// Every way out of `group`'s texts and back leaves them as typed, not
    /// saved; one press then drops them all, and one saves them all.
    fn check(&mut self, group: &Group) {
        self.video(self.video, group.stage);
        let mut saved = Vec::new();
        for field in &group.fields {
            self.edit(*field);
            saved.push(self.holds(*field).expect("its editor"));
            self.put(*field, TYPED);
        }
        let typed: Vec<String> = saved.iter().map(|text| format!("{TYPED}{text}")).collect();
        self.held(group, &typed, "typed");
        let other = self.other();

        self.video(other, group.stage);
        for (at, field) in group.fields.iter().enumerate() {
            let there = self.holds(*field);
            assert!(!there.is_some_and(|text| text.contains(TYPED)), "{field:?}");
            assert_eq!(
                self.kept(*field),
                Some((typed[at].clone(), saved[at].clone()))
            );
        }
        assert!(!self.unsaved_at(group.stage));
        self.video(self.video, group.stage);
        self.held(group, &typed, "another video");

        self.another_bardo_project();
        self.video(self.video, group.stage);
        self.held(group, &typed, "another project");

        // Bardo closed and open again: a new screen over the same data.
        self.screen
            .update(self.cx, |screen, cx| screen.keep_unsaved(cx));
        let (bardo, video, stage) = (
            self.screen
                .read_with(self.cx, |screen, _| screen.bardo.clone()),
            self.video,
            group.stage,
        );
        let first = self.screen.clone();
        self.screen = self.cx.update(|window, cx| {
            gpui_kit::AppContext::new(cx, |cx| {
                let mut screen = ProjectsScreen::new(bardo, window, cx);
                screen.show_project(video, window, cx);
                screen.show_stage(stage, window, cx);
                screen
            })
        });
        for (at, field) in group.fields.iter().enumerate() {
            assert_eq!(
                self.holds(*field).as_ref(),
                Some(&typed[at]),
                "{field:?} opened again"
            );
        }
        assert!(self.unsaved_at(group.stage));
        self.screen = first;

        self.click(&group.discard);
        self.settled(group, &saved, other, "discarded");
        for field in &group.fields {
            self.edit(*field);
            self.put(*field, TYPED);
        }
        self.held(group, &typed, "typed again");
        self.click(&group.save);
        self.settled(group, &typed, other, "saved");
    }

    /// A notice's *Show*.
    fn show(&mut self, field: TypedText) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.open_field(field, window, cx)
        });
        self.cx.run_until_parked();
    }

    fn held(&mut self, group: &Group, typed: &[String], after: &str) {
        for (field, typed) in group.fields.iter().zip(typed) {
            assert_eq!(
                self.holds(*field).as_ref(),
                Some(typed),
                "{field:?} {after}"
            );
        }
        // The end card's scene is not the one a video opens on: a notice
        // names the card once, and its button shows it.
        if matches!(group.fields[0], TypedText::Card(_)) && !self.shows(group.chip) {
            let first = group.fields[0];
            assert_eq!(
                self.notices(group.stage),
                [format!("unsaved-{}", first.code())],
                "{after}"
            );
            self.show(first);
        }
        for id in [group.chip, &group.save, &group.discard] {
            assert!(self.shows(id), "{id}: {after}");
        }
        assert!(self.unsaved_at(group.stage), "the strip: {after}");
    }

    /// Nothing is kept of `group`, which reads `saved`, nor comes back.
    fn settled(&mut self, group: &Group, saved: &[String], other: VideoProjectId, after: &str) {
        self.video(other, group.stage);
        for field in &group.fields {
            assert_eq!(self.kept(*field), None, "{field:?} {after}");
        }
        self.video(self.video, group.stage);
        assert!(!self.shows(group.chip), "{after}");
        assert!(!self.unsaved_at(group.stage), "{after}");
        for (field, saved) in group.fields.iter().zip(saved) {
            let field = self.now(*field);
            self.edit(field);
            assert_eq!(
                self.holds(field).as_deref().map(str::trim),
                Some(saved.trim()),
                "{field:?} {after}"
            );
        }
    }

    fn another_bardo_project(&mut self) {
        let bardo = self
            .screen
            .read_with(self.cx, |screen, _| screen.bardo.clone());
        let (home, away) = bardo.read_with(self.cx, |bardo, _| {
            let home = bardo.open_project().unwrap().unwrap().id;
            let all = bardo.projects().unwrap();
            (home, all.iter().find(|p| p.id != home).unwrap().id)
        });
        for project in [away, home] {
            bardo.update(self.cx, |bardo, cx| {
                bardo.switch_project(project).unwrap();
                cx.notify();
            });
            self.cx.run_until_parked();
            self.place(GuidePlace::Screen(Destination::Videos));
            let open = self.screen.read_with(self.cx, |screen, _| screen.project);
            if project == away {
                assert_ne!(open, Some(self.video));
            }
        }
        self.place(GuidePlace::Stage(Stage::Script));
    }

    fn scene(&mut self, index: usize, text: SceneText) -> TypedText {
        let plan = self.db.scene_plan(self.video).unwrap().unwrap();
        TypedText::Scene(plan.id, index, text)
    }

    /// The same text of scene `index`.
    fn scene_of(&self, index: usize, field: TypedText) -> TypedText {
        match field {
            TypedText::Scene(plan, _, text) => TypedText::Scene(plan, index, text),
            field => field,
        }
    }

    /// Whether the button of `action` waits for a text not saved.
    fn waits(&mut self, action: SceneAction) -> bool {
        self.screen.read_with(self.cx, |screen, cx| {
            screen.waits_for_text(action, cx).is_some()
        })
    }

    fn take(&mut self) -> TypedText {
        self.screen
            .read_with(self.cx, |screen, _| screen.take_field(0).unwrap())
    }

    fn chapters(&mut self) -> Vec<TypedText> {
        self.screen.read_with(self.cx, |screen, _| {
            let rows = screen.chapters.as_ref().unwrap().rows.iter();
            rows.map(|row| TypedText::Chapter(row.start, Said::of(&row.title)))
                .collect()
        })
    }

    /// Changes what is saved beside Bardo's back, as a job would, and reads
    /// it again.
    fn written(&mut self, sql: &str) {
        let video = self.video.to_string();
        self.raw.execute(sql, [&video]).unwrap();
        self.reload();
    }

    /// The ids of the notices on the stage.
    fn notices(&mut self, stage: Stage) -> Vec<String> {
        self.screen.update(self.cx, |screen, cx| {
            let notices = screen.unsaved_notices(stage, cx);
            notices.iter().map(|notice| notice.id.to_string()).collect()
        })
    }
}

impl ProjectsScreen {
    fn field(&self, field: TypedText, cx: &gpui_kit::App) -> Option<Field> {
        let line = |line: &Entity<InputState>| Some(Field::Line(line.clone()));
        let area = |area: &Entity<TextareaState>| Some(Field::Area(area.clone()));
        let shown = match field {
            TypedText::Brief(_) => self.brief_loaded.is_some(),
            TypedText::Card(_) => self.card_loaded.is_some(),
            TypedText::Placement(_) => self.placements.fields(cx).is_some(),
            TypedText::Thumbnail(_) => self.thumbnail.as_ref().is_some_and(|view| view.long),
            _ => true,
        };
        if !shown {
            return None;
        }
        match field {
            TypedText::Brief(BriefWord::Offer) => line(&self.brief_offer),
            TypedText::Brief(BriefWord::CallToAction) => line(&self.brief_call_to_action),
            TypedText::Brief(BriefWord::Link) => line(&self.brief_link),
            TypedText::Placement(PlacementText::Primary) => area(self.placements.primary()),
            TypedText::Placement(PlacementText::Headline) => line(self.placements.headline()),
            TypedText::Card(CardLine::Headline) => line(&self.card_headline),
            TypedText::Card(CardLine::SecondLine) => line(&self.card_second_line),
            TypedText::Thumbnail(ThumbnailText::Text) => line(&self.thumbnail_text),
            TypedText::Thumbnail(ThumbnailText::Prompt) => area(&self.thumbnail_prompt),
            TypedText::Post(network, text) => match text {
                _ if self.metadata_loaded.as_ref()?.0 != network => None,
                PostText::Title => line(&self.metadata_title),
                PostText::Description => area(&self.metadata_description),
                PostText::Tags => line(&self.metadata_tags),
            },
            TypedText::Scene(plan, index, SceneText::Chat(target)) => {
                let field = self.chat_field_for_tests(plan, index, target);
                field.map(Field::Area)
            }
            TypedText::Scene(plan, index, text) => (self.editing_scene
                == Some((plan, index, text)))
            .then(|| Field::Area(self.scene_editor.clone())),
            TypedText::Take(_, index, _) => (self.capture.editing_prompt == Some(index)
                && self.take_field(index) == Some(field))
            .then(|| Field::Area(self.take_prompt_editor.clone())),
            TypedText::Chapter(start, _) => (self.chapter_editing == Some(start)
                && self.chapter_field(start) == Some(field))
            .then(|| Field::Line(self.chapter_title.clone())),
            TypedText::Dossier(of) => {
                let field = self.dossier.read(cx).field_for_tests(of, cx);
                field.map(Field::Line)
            }
            TypedText::Appears(item) => {
                let field = self.who_appears.read(cx).field_for_tests(item);
                field.map(Field::Line)
            }
            TypedText::Script
            | TypedText::ScriptNote
            | TypedText::MusicPrompt
            | TypedText::Bridge(..) => None,
        }
    }
}

fn of(stage: Stage, fields: &[TypedText], chip: &'static str, save: &str, discard: &str) -> Group {
    Group {
        stage,
        fields: fields.to_vec(),
        chip,
        save: save.to_owned(),
        discard: discard.to_owned(),
    }
}

/// Makes the video a long one, whose YouTube post has a thumbnail and
/// chapters, and gives it three.
fn lengthen(folder: &Path, video: VideoProjectId) {
    let raw = rusqlite::Connection::open(folder.join("bardo.db")).unwrap();
    let id = video.to_string();
    for sql in [
        "UPDATE video_project SET video_format = 'long' WHERE id = ?1",
        "INSERT INTO chapters SELECT project_id, profile_id, 1, id, generation_id, 0, 1
         FROM video_metadata JOIN (SELECT id FROM narration WHERE project_id = ?1)
         WHERE project_id = ?1 AND network = 'youtube'",
        "INSERT INTO chapter VALUES (?1, 0, 0, 'Launch'), (?1, 1, 9000, 'Contact'),
         (?1, 2, 18000, 'After')",
    ] {
        raw.execute(sql, [&id]).unwrap();
    }
}

#[gpui_kit::test]
fn a_scenes_prompts_stay_with_their_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    for (stage, text) in [
        (Stage::Scenes, SceneText::Image),
        (Stage::Clips, SceneText::Motion),
    ] {
        let field = e.scene(0, text);
        e.check(&of(
            stage,
            &[field],
            "scene-unsaved",
            "save-scene-prompt-0",
            "cancel-scene-prompt-0",
        ));
    }
}

#[gpui_kit::test]
fn a_takes_prompt_stays_with_its_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.screen.read_with(e.cx, |screen, cx| {
        write_a_take_prompt(folder.path(), screen, cx)
    });
    e.reload();
    let take = e.take();
    e.check(&of(
        Stage::Capture,
        &[take],
        "take-unsaved",
        "save-take-prompt-0",
        "cancel-take-prompt-0",
    ));
}

#[gpui_kit::test]
fn a_posts_texts_stay_with_their_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let fields = [PostText::Title, PostText::Description, PostText::Tags]
        .map(|text| TypedText::Post(Network::YouTube, text));
    e.check(&of(
        Stage::Publish,
        &fields,
        "post-unsaved",
        "save-metadata",
        "revert-metadata",
    ));
}

#[gpui_kit::test]
fn the_thumbnails_and_a_chapters_stay_with_their_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    lengthen(folder.path(), e.video);
    e.reload();
    e.check(&of(
        Stage::Publish,
        &[ThumbnailText::Text, ThumbnailText::Prompt].map(TypedText::Thumbnail),
        "thumbnail-unsaved",
        "apply-thumbnail",
        "revert-thumbnail",
    ));
    // Another network's post has no thumbnail: a notice says it once.
    let text = TypedText::Thumbnail(ThumbnailText::Text);
    e.put(text, TYPED);
    assert_eq!(e.notices(Stage::Publish), Vec::<String>::new());
    e.edit(TypedText::Post(Network::TikTok, PostText::Description));
    assert!(!e.shows("thumbnail-unsaved"));
    assert_eq!(
        e.notices(Stage::Publish),
        [format!("unsaved-{}", text.code())]
    );
    e.show(text);
    assert!(e.shows("thumbnail-unsaved"));
    e.click("revert-thumbnail");
    let chapter = e.chapters()[1];
    e.check(&of(
        Stage::Publish,
        &[chapter],
        "chapter-unsaved",
        "save-chapter-title-1",
        "cancel-chapter-title-1",
    ));
    // Enter saves it, as its button does.
    let chapter = e.chapters()[1];
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.edit_noted(PostPart::Chapters, Some(1), window, cx)
    });
    e.put(chapter, TYPED);
    e.cx.simulate_keystrokes("enter");
    e.cx.run_until_parked();
    assert!(!e.shows("save-chapter-title-1"));
    let chapter = e.chapters()[1];
    e.edit(chapter);
    assert!(e.holds(chapter).unwrap().starts_with(TYPED.trim_end()));
    // A note's *Edit* brings the field it is about into view.
    for part in [PostPart::Chapters, PostPart::Thumbnail] {
        e.screen.update_in(e.cx, |screen, window, cx| {
            screen.publish_scroll.scroll_to_bottom();
            screen.edit_noted(part, Some(1), window, cx);
        });
        e.cx.run_until_parked();
        let at = e.cx.debug_bounds("edited-field").expect("the field");
        let view = e
            .screen
            .read_with(e.cx, |screen, _| screen.publish_scroll.bounds());
        assert!(view.contains(&at.center()), "{part:?}: {at:?} in {view:?}");
    }
}

#[gpui_kit::test]
fn an_ads_texts_stay_with_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), true, cx);
    // First: until it has a headline of its own it shows the brief's call.
    let last = e.db.scene_plan(e.video).unwrap().unwrap().scenes().len() - 1;
    e.screen
        .update(e.cx, |screen, cx| screen.pick_scene(last, cx));
    e.check(&of(
        Stage::Scenes,
        &[CardLine::Headline, CardLine::SecondLine].map(TypedText::Card),
        "card-unsaved",
        &format!("save-end-card-{last}"),
        &format!("revert-end-card-{last}"),
    ));
    e.check(&of(
        Stage::Brief,
        &[BriefWord::Offer, BriefWord::CallToAction, BriefWord::Link].map(TypedText::Brief),
        "brief-unsaved",
        "save-brief",
        "revert-brief",
    ));
    e.check(&of(
        Stage::Publish,
        &[PlacementText::Primary, PlacementText::Headline].map(TypedText::Placement),
        "placement-unsaved",
        "placement-texts-save",
        "placement-texts-revert",
    ));
}

/// A post written again while its title is edited: the title keeps the
/// edits, the rest is the new post, and both titles are shown. A save the
/// disk refuses drops nothing.
#[gpui_kit::test]
fn a_text_that_changes_under_the_edits_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Publish);
    let [title, description] = [PostText::Title, PostText::Description]
        .map(|text| TypedText::Post(Network::YouTube, text));
    e.edit(title);
    let typed = format!("{TYPED}{}", e.holds(title).unwrap());
    e.put(title, TYPED);
    assert_eq!(e.notices(Stage::Publish), Vec::<String>::new());
    e.written(
        "UPDATE video_metadata SET title = 'A new one', description = 'Said again.'
         WHERE project_id = ?1 AND network = 'youtube'",
    );
    let changed = "unsaved-post:youtube:title".to_owned();
    for after in ["written again", "opened again"] {
        assert_eq!(e.holds(title).as_ref(), Some(&typed), "{after}");
        assert_eq!(
            e.holds(description).as_deref(),
            Some("Said again."),
            "{after}"
        );
        assert_eq!(
            e.notices(Stage::Publish),
            std::slice::from_ref(&changed),
            "{after}"
        );
        let other = e.other();
        e.video(other, Stage::Publish);
        assert_eq!(e.notices(Stage::Publish), Vec::<String>::new());
        e.video(e.video, Stage::Publish);
    }

    e.raw
        .execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON video_metadata
             BEGIN SELECT RAISE(ABORT, 'full'); END;
             CREATE TRIGGER full_too BEFORE UPDATE ON video_metadata
             BEGIN SELECT RAISE(ABORT, 'full'); END;",
        )
        .unwrap();
    e.click("save-metadata");
    assert_eq!(e.holds(title).as_ref(), Some(&typed), "a save refused");
    e.raw
        .execute_batch("DROP TRIGGER full; DROP TRIGGER full_too;")
        .unwrap();
    e.click("revert-metadata");
    assert_eq!(e.holds(title).as_deref(), Some("A new one"));
    assert_eq!(e.notices(Stage::Publish), Vec::<String>::new());
}

/// Each network's texts wait with it, and hold what goes with every
/// network's.
#[gpui_kit::test]
fn another_networks_post_never_gets_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Publish);
    let of = |network| TypedText::Post(network, PostText::Description);
    let (first, second) = (of(Network::TikTok), of(Network::YouTube));
    e.edit(first);
    let typed = format!("{TYPED}{}", e.holds(first).unwrap());
    e.put(first, TYPED);
    e.edit(second);
    assert!(!e.holds(second).unwrap().contains(TYPED));
    assert!(!e.shows("post-unsaved"));
    assert!(e.unsaved_at(Stage::Publish));
    assert_eq!(
        e.notices(Stage::Publish),
        ["unsaved-post:tiktok:description"]
    );
    e.screen
        .read_with(e.cx, |screen, cx| assert!(screen.posts_unsaved(cx)));
    e.put(second, TYPED);
    e.edit(first);
    assert_eq!(e.holds(first), Some(typed));
    e.click("save-metadata");
    e.edit(second);
    assert!(e.holds(second).unwrap().starts_with(TYPED));
    e.click("save-metadata");
    assert!(!e.unsaved_at(Stage::Publish));
}

/// Scenes planned again, takes and chapters written again: what was typed
/// for the old ones is said, and is in none of the new.
#[gpui_kit::test]
fn what_it_was_typed_for_is_gone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.screen.read_with(e.cx, |screen, cx| {
        write_a_take_prompt(folder.path(), screen, cx)
    });
    lengthen(folder.path(), e.video);
    e.reload();
    let take = e.take();
    let (scene, chapter) = (e.scene(0, SceneText::Image), e.chapters()[1]);
    for (stage, field, again) in [
        (
            Stage::Scenes,
            scene,
            &[
                "UPDATE scene SET plan_id = 'e5b9a0f4-5d5e-4b0f-9d3b-1f0a53a5c001'
                 WHERE plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
                "UPDATE scene_plan SET id = 'e5b9a0f4-5d5e-4b0f-9d3b-1f0a53a5c001'
                 WHERE project_id = ?1",
            ][..],
        ),
        (
            Stage::Capture,
            take,
            &["UPDATE take_prompt SET text = 'She looks away.' WHERE project_id = ?1"][..],
        ),
        (
            Stage::Publish,
            chapter,
            &["UPDATE chapter SET title = 'Silence' WHERE project_id = ?1 AND position = 1"][..],
        ),
    ] {
        e.video(e.video, stage);
        e.edit(field);
        e.put(field, TYPED);
        // The open editor alone says it.
        assert_eq!(e.notices(stage), Vec::<String>::new(), "{field:?}");
        let video = e.video.to_string();
        for sql in again {
            e.raw.execute(sql, [&video]).unwrap();
        }
        e.reload();
        let left = [format!("unsaved-{}", field.code())];
        assert_eq!(e.holds(field), None, "{field:?}");
        assert_eq!(e.notices(stage), left, "{field:?}");
        assert!(e.unsaved_at(stage));
        let other = e.other();
        e.video(other, stage);
        e.video(e.video, stage);
        assert_eq!(e.holds(field), None, "{field:?} opened again");
        assert_eq!(e.notices(stage), left, "{field:?} opened again");
        // The one in its place opens with its own words.
        let now = match field {
            TypedText::Scene(..) => e.scene(0, SceneText::Image),
            field => e.now(field),
        };
        assert_ne!(now, field);
        e.edit(now);
        assert!(!e.holds(now).unwrap().contains(TYPED), "{field:?}");
        // Words typed for it are its own, beside those left over.
        e.put(now, "Outra. ");
        e.video(other, stage);
        assert!(e.kept(field).unwrap().0.starts_with(TYPED), "{field:?}");
        assert!(e.kept(now).unwrap().0.starts_with("Outra. "), "{field:?}");
        e.video(e.video, stage);
        assert!(e.holds(now).unwrap().starts_with("Outra. "), "{field:?}");
        assert_eq!(e.notices(stage), left, "{field:?}");
    }
}

/// A scene that shows something else now has no prompt to edit: what was
/// typed is said, and is in its editor again once the scene is drawn again.
#[gpui_kit::test]
fn a_scene_that_shows_something_else_says_what_was_typed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let kind = "UPDATE scene SET kind = 'KIND' WHERE position = 0
                AND plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)";
    let (image, motion) = (e.scene(0, SceneText::Image), e.scene(0, SceneText::Motion));
    for (stage, field) in [(Stage::Scenes, image), (Stage::Clips, motion)] {
        e.video(e.video, stage);
        e.edit(field);
        e.put(field, TYPED);
        assert!(e.shows("scene-unsaved"), "{field:?}");
        e.written(&kind.replace("KIND", "end_card"));
        assert!(!e.shows("scene-unsaved"), "{field:?}");
        let said = [format!("unsaved-{}", field.code())];
        assert_eq!(e.notices(stage), said, "{field:?}");
        e.written(&kind.replace("KIND", "drawn"));
        assert_eq!(e.notices(stage), Vec::<String>::new(), "{field:?}");
        assert!(e.shows("scene-unsaved"), "{field:?}");
        e.click("cancel-scene-prompt-0");
        assert!(!e.unsaved_at(stage), "{field:?}");
    }

    // Clips cannot be opened while no scene has a picture: Scenes says it.
    e.edit(motion);
    e.put(motion, TYPED);
    e.written(
        "UPDATE scene SET image_file = NULL, image_generation_id = NULL
         WHERE plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
    );
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", motion.code())]
    );
    assert!(e.unsaved_at(Stage::Scenes) && !e.unsaved_at(Stage::Clips));
}

/// What is paid for goes by the saved texts, so a button waits for the ones
/// it would go by that have edits, alone or in a batch, and for no other.
#[gpui_kit::test]
fn what_is_paid_for_waits_for_the_texts_it_goes_by(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.written(
        "DELETE FROM scene_clip
         WHERE plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
    );
    let lens = SceneText::Camera(CameraField::Lens);
    let (redraw, animate) = (SceneAction::Redraw(0), SceneAction::Animate(0));
    let all = [
        redraw,
        SceneAction::Redraw(1),
        animate,
        SceneAction::Animate(1),
    ];
    for (stage, text, waits) in [
        // These scenes have no motion of their own: they move by it.
        (Stage::Scenes, SceneText::Image, [true, false, true, false]),
        (Stage::Clips, SceneText::Motion, [false, false, true, false]),
        (Stage::Clips, lens, [false, false, true, false]),
    ] {
        let field = e.scene(0, text);
        e.video(e.video, stage);
        e.edit(field);
        assert_eq!(all.map(|action| e.waits(action)), [false; 4], "{text:?}");
        e.put(field, TYPED);
        assert_eq!(all.map(|action| e.waits(action)), waits, "{text:?}");
        assert_eq!(e.waits(SceneAction::AnimateMissing), waits[2], "{text:?}");
        // Out of its field, the button that is live there waits too.
        e.edit(e.scene_of(1, field));
        assert_eq!(all.map(|action| e.waits(action)), waits, "{text:?}, away");
        e.edit(field);
        e.click("cancel-scene-prompt-0");
        assert_eq!(all.map(|action| e.waits(action)), [false; 4], "{text:?}");
    }
    e.written(
        "UPDATE scene SET motion_prompt = 'Slow push in'
         WHERE plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
    );
    let image = e.scene(0, SceneText::Image);
    e.video(e.video, Stage::Scenes);
    e.edit(image);
    e.put(image, TYPED);
    let waits = [true, false, false, false];
    assert_eq!(all.map(|action| e.waits(action)), waits);
}

/// A scene with a text left on each of its two stages: the one editor they
/// share opens on the text of the stage on screen.
#[gpui_kit::test]
fn each_stage_opens_the_text_left_on_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let image = e.scene(0, SceneText::Image);
    let lens = e.scene(0, SceneText::Camera(CameraField::Lens));
    let mut typed = Vec::new();
    for (stage, field) in [(Stage::Scenes, image), (Stage::Clips, lens)] {
        e.video(e.video, stage);
        e.edit(field);
        e.put(field, TYPED);
        typed.push(e.holds(field).unwrap());
    }
    let other = e.other();
    e.video(other, Stage::Scenes);
    for (stage, field, typed) in [
        (Stage::Clips, lens, &typed[1]),
        (Stage::Scenes, image, &typed[0]),
        (Stage::Clips, lens, &typed[1]),
    ] {
        e.video(e.video, stage);
        assert_eq!(e.holds(field).as_ref(), Some(typed), "{stage:?}");
        assert!(e.shows("scene-unsaved"), "{stage:?}");
    }
    // Reverting one leaves the other, and it does not come back.
    e.click("cancel-scene-prompt-0");
    assert_eq!(e.holds(lens), None);
    e.video(e.video, Stage::Scenes);
    assert_eq!(e.holds(image).as_ref(), Some(&typed[0]));
}

/// The network of the post on screen loses its account and has it back.
#[gpui_kit::test]
fn a_network_that_goes_and_comes_back_has_its_texts(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Publish);
    let title = TypedText::Post(Network::YouTube, PostText::Title);
    e.edit(title);
    let typed = format!("{TYPED}{}", e.holds(title).unwrap());
    e.put(title, TYPED);
    let network = |from: &str, to: &str| {
        format!("UPDATE network_account SET network = '{to}' WHERE network = '{from}' AND ?1 <> ''")
    };
    e.written(&network("youtube", "kick"));
    assert_eq!(e.holds(title), None);
    assert_eq!(e.notices(Stage::Publish), ["unsaved-post:youtube:title"]);
    // Left over, it holds nothing of the others back.
    e.screen
        .read_with(e.cx, |screen, cx| assert!(!screen.posts_unsaved(cx)));
    e.written(&network("kick", "youtube"));
    e.edit(title);
    assert_eq!(e.holds(title), Some(typed));
}

/// An upload refused with the review open says so there, with its button
/// (#965).
#[gpui_kit::test]
fn the_open_upload_review_says_why_it_did_not_start(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Publish);
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.open_upload_review(window, cx);
        screen.upload_error = Some(bardo_app::Text::PublicationConnectForMetrics);
        cx.notify();
        assert!(screen.upload_draft.is_some());
    });
    e.cx.run_until_parked();
    assert!(e.shows("way-out-accounts"));
}

/// The upload review takes nothing while the post has edits, whichever
/// button asks, and shows them once saved, with the choices made on it.
#[gpui_kit::test]
fn the_upload_review_waits_for_the_save_and_follows_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Publish);
    let title = TypedText::Post(Network::YouTube, PostText::Title);
    e.edit(title);
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.open_upload_review(window, cx);
        assert!(screen.upload_draft.is_some());
    });
    e.put(title, TYPED);
    e.screen.update_in(e.cx, |screen, window, cx| {
        assert!(screen.shown_post_unsaved(cx));
        screen.confirm_upload(window, cx);
        assert!(screen.upload_draft.is_some() && screen.upload_error.is_none());
    });
    assert!(e.shows("upload-save-first"));
    e.click("save-metadata");
    e.screen.read_with(e.cx, |screen, cx| {
        assert!(!screen.shown_post_unsaved(cx));
        let (review, _) = screen.upload_draft.as_ref().expect("the review");
        assert_eq!(Some(review), screen.upload_now.as_ref());
        let post = review.post.as_ref().unwrap();
        assert!(format!("{post:?}").contains(TYPED.trim()));
    });
    assert!(!e.shows("upload-save-first"));
}

/// Beside the texts: a camera line keeps its name, a network says what it
/// holds, writing again counts every network's edits, and *Run ahead*
/// names the stages it reads as saved.
#[gpui_kit::test]
fn what_stands_beside_texts_not_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let lens = e.scene(0, SceneText::Camera(CameraField::Lens));
    e.video(e.video, Stage::Clips);
    assert!(!e.shows("camera-editor-label"));
    e.edit(lens);
    assert!(e.shows("camera-editor-label"));
    e.click("cancel-scene-prompt-0");

    e.video(e.video, Stage::Publish);
    for network in [Network::TikTok, Network::YouTube] {
        let text = TypedText::Post(network, PostText::Description);
        e.edit(text);
        e.put(text, TYPED);
    }
    e.screen.read_with(e.cx, |screen, cx| {
        let view = screen.export_view.as_ref().unwrap();
        let of = |network| screen.edits_replaced(view, Rewrite::One(network), cx);
        assert_eq!(
            [Network::TikTok, Network::YouTube, Network::X].map(of),
            [1, 1, 0]
        );
        assert_eq!(screen.edits_replaced(view, Rewrite::All, cx), 2);
        assert!(screen.network_unsaved(Network::TikTok, cx));
        assert!(!screen.network_unsaved(Network::X, cx));
    });

    // This video is posted already: another one can run.
    let video = e.screen.read_with(e.cx, |screen, cx| {
        let bardo = screen.bardo.read(cx);
        let mut videos = screen.projects.iter().map(|video| video.id);
        videos.find(|video| {
            let form = bardo.run_ahead_form(*video);
            form.is_ok_and(|form| form.refusal.is_none())
        })
    });
    let video = video.expect("a video that can run");
    e.raw
        .execute(
            "INSERT OR IGNORE INTO script
             SELECT ?2, profile_id, text, source_generation_id, NULL, updated_at
             FROM script WHERE project_id = ?1",
            [&e.video, &video].map(ToString::to_string),
        )
        .unwrap();
    e.video(video, Stage::Script);
    let panel = (e.screen).read_with(e.cx, |screen, _| screen.run_ahead.clone());
    for typed in [false, true] {
        if typed {
            e.screen.update_in(e.cx, |screen, window, cx| {
                screen
                    .editor
                    .update(cx, |script, cx| script.set_value(TYPED, window, cx));
            });
        }
        panel.update_in(e.cx, |panel, window, cx| panel.open_form(window, cx));
        e.cx.run_until_parked();
        let stages = (e.screen).read_with(e.cx, |screen, cx| screen.unsaved_stages(cx));
        assert_eq!(stages.contains(&Stage::Script), typed);
        assert_eq!(e.shows("run-ahead-unsaved"), typed);
    }
}
