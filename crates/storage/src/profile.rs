use bardo_domain::{
    Accent, AnalysisLimit, ChatPlacement, DecisionEngineId, Density, ExcerptLimit, ExcerptLimits,
    HelpModel, InterfaceSize, MetricsSyncOnStart, PrivacyConsent, ProfileId, ProfileRepository,
    RepositoryError, ResearchDepth, ReuseThreshold, ReviewModel, ScenesView, Score, SidebarMode,
    StartScreen, StillLimit, StillLimits, UiLanguage, UiStyle, UiThemePreference, UserProfile,
};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

impl ProfileRepository for Database {
    fn load_default(&self) -> Result<Option<UserProfile>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                "SELECT id, ui_language, ui_theme, ui_style, metrics_sync, cut_suggestion_floor,
                        offer_screen_tours, background_agent, auto_backup, update_check,
                        privacy_version, privacy_accepted_at, decision_engine,
                        video_summary, chat_placement, help_model, analysis_limit,
                        research_depth, allow_share_alike, media_review_model,
                        reuse_threshold, scenes_view, ui_accent, ui_density,
                        ui_sidebar, start_screen, claude_code_path, claude_route,
                        ui_size, claude_switch_to_plan, claude_switch_to_key,
                        text_provider, text_model, research_provider,
                        chatgpt_plan_on_its_own, openai_route, openai_switch_to_plan,
                        openai_switch_to_key, picture_provider, picture_model,
                        transcription_provider, antigravity_path, google_plan_terms_at,
                        google_route, google_switch_to_plan, google_switch_to_key,
                        video_analysis_provider, guide_rust_on, guide_cpp_on, guide_default,
                        index_papers_on, index_government_on, narration_model,
                        models_per_video, variety_threshold, variety_look_back,
                        checker, picture_review_model,
                        still_limit_short, still_limit_long, scene_writing,
                        excerpt_length, excerpt_share, excerpt_commentary,
                        first_steps_skipped
                 FROM user_profile
                 ORDER BY created_at, rowid LIMIT 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, bool>(6)?,
                        row.get::<_, bool>(7)?,
                        row.get::<_, bool>(8)?,
                        row.get::<_, bool>(9)?,
                        row.get::<_, Option<i64>>(10)?,
                        row.get::<_, Option<i64>>(11)?,
                        row.get::<_, String>(12)?,
                        row.get::<_, bool>(13)?,
                        row.get::<_, String>(14)?,
                        row.get::<_, String>(15)?,
                        row.get::<_, i64>(16)?,
                        row.get::<_, String>(17)?,
                        row.get::<_, bool>(18)?,
                        row.get::<_, String>(19)?,
                        row.get::<_, i64>(20)?,
                        row.get::<_, String>(21)?,
                        row.get::<_, String>(22)?,
                        row.get::<_, String>(23)?,
                        row.get::<_, String>(24)?,
                        row.get::<_, String>(25)?,
                        row.get::<_, Option<String>>(26)?,
                        row.get::<_, String>(27)?,
                        row.get::<_, String>(28)?,
                        row.get::<_, bool>(29)?,
                        row.get::<_, bool>(30)?,
                        row.get::<_, String>(31)?,
                        row.get::<_, String>(32)?,
                        row.get::<_, String>(33)?,
                        row.get::<_, bool>(34)?,
                        row.get::<_, String>(35)?,
                        row.get::<_, bool>(36)?,
                        row.get::<_, bool>(37)?,
                        (
                            (
                                row.get::<_, Option<String>>(38)?,
                                row.get::<_, Option<String>>(39)?,
                            ),
                            row.get::<_, String>(40)?,
                        ),
                        (
                            row.get::<_, Option<String>>(41)?,
                            row.get::<_, Option<i64>>(42)?,
                        ),
                        (
                            row.get::<_, String>(43)?,
                            row.get::<_, bool>(44)?,
                            row.get::<_, bool>(45)?,
                        ),
                        row.get::<_, String>(46)?,
                        (
                            row.get::<_, bool>(47)?,
                            row.get::<_, bool>(48)?,
                            row.get::<_, String>(49)?,
                        ),
                        (row.get::<_, bool>(50)?, row.get::<_, bool>(51)?),
                        (row.get::<_, String>(52)?, row.get::<_, bool>(53)?),
                        (
                            row.get::<_, i64>(54)?,
                            row.get::<_, i64>(55)?,
                            row.get::<_, Option<String>>(56)?,
                            row.get::<_, String>(57)?,
                        ),
                        (row.get::<_, i64>(58)?, row.get::<_, i64>(59)?),
                        row.get::<_, Option<String>>(60)?,
                        (
                            row.get::<_, Option<i64>>(61)?,
                            row.get::<_, Option<i64>>(62)?,
                            row.get::<_, Option<i64>>(63)?,
                        ),
                        row.get::<_, bool>(64)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;

        let Some((
            id,
            ui_language,
            ui_theme,
            ui_style,
            metrics_sync,
            cut_floor,
            screen_tours,
            background_agent,
            auto_backup,
            update_check,
            privacy_version,
            privacy_accepted_at,
            decision_engine,
            video_summary,
            chat_placement,
            help_model,
            analysis_limit,
            research_depth,
            allow_share_alike,
            media_review_model,
            reuse_threshold,
            scenes_view,
            ui_accent,
            ui_density,
            ui_sidebar,
            start_screen,
            claude_code_path,
            claude_route,
            ui_size,
            claude_switch_to_plan,
            claude_switch_to_key,
            text_provider,
            text_model,
            research_provider,
            chatgpt_plan_on_its_own,
            openai_route,
            openai_switch_to_plan,
            openai_switch_to_key,
            (picture_model, transcription_provider),
            (antigravity_path, google_plan_terms_at),
            (google_route, google_switch_to_plan, google_switch_to_key),
            video_analysis_provider,
            (guide_rust_on, guide_cpp_on, guide_default),
            (index_papers_on, index_government_on),
            (narration_model, models_per_video),
            (variety_threshold, variety_look_back, checker, picture_review_model),
            (still_limit_short, still_limit_long),
            scene_writing,
            (excerpt_length, excerpt_share, excerpt_commentary),
            first_steps_skipped,
        )) = row
        else {
            return Ok(None);
        };
        Ok(Some(UserProfile {
            id: ProfileId::from(Uuid::parse_str(&id).map_err(boxed)?),
            ui_language: ui_language.parse::<UiLanguage>().map_err(boxed)?,
            ui_theme: UiThemePreference::from_code_or_default(&ui_theme),
            ui_style: UiStyle::from_code_or_default(&ui_style),
            scenes_view: ScenesView::from_code_or_default(&scenes_view),
            ui_accent: Accent::from_code_or_default(&ui_accent),
            ui_density: Density::from_code_or_default(&ui_density),
            ui_size: InterfaceSize::from_code_or_default(&ui_size),
            ui_sidebar: SidebarMode::from_code_or_default(&ui_sidebar),
            start_screen: StartScreen::from_code_or_default(&start_screen),
            metrics_sync: MetricsSyncOnStart::from_code_or_default(&metrics_sync),
            cut_suggestion_floor: Score::new(u8::try_from(cut_floor).map_err(boxed)?),
            decision_engine: DecisionEngineId::from_code_or_default(&decision_engine),
            offer_screen_tours: screen_tours,
            first_steps_skipped,
            background_agent,
            auto_backup,
            update_check,
            video_summary,
            chat_placement: ChatPlacement::from_code_or_default(&chat_placement),
            analysis_limit: AnalysisLimit::nearest(analysis_limit),
            help_model: HelpModel::from_code_or_default(&help_model),
            research_depth: ResearchDepth::from_code_or_default(&research_depth),
            allow_share_alike,
            media_review_model: ReviewModel::from_code_or_default(&media_review_model),
            picture_review_model: picture_review_model.parse().unwrap_or(ReviewModel::Main),
            reuse_threshold: ReuseThreshold::new(reuse_threshold),
            variety_threshold: bardo_domain::VarietyThreshold::new(variety_threshold),
            variety_look_back: bardo_domain::LookBack::new(variety_look_back),
            still_limits: StillLimits {
                short: StillLimit::new(still_limit_short),
                long: StillLimit::new(still_limit_long),
            },
            excerpt_limits: ExcerptLimits::default()
                .with(ExcerptLimit::Length, excerpt_length)
                .with(ExcerptLimit::Share, excerpt_share)
                .with(ExcerptLimit::Commentary, excerpt_commentary),
            claude_code_path: claude_code_path.map(std::path::PathBuf::from),
            claude_route: bardo_domain::ClaudeRoute::from_code(&claude_route),
            claude_switches: bardo_domain::ClaudeRouteSwitches {
                to_plan: claude_switch_to_plan,
                to_key: claude_switch_to_key,
            },
            text_provider: bardo_domain::TextProvider::from_code(&text_provider),
            text_model,
            checker: crate::channel::checker(checker)?.unwrap_or_default(),
            scene_writing: scene_writing
                .map(|model| model.parse())
                .transpose()
                .map_err(boxed)?,
            research_provider: bardo_domain::ResearchProvider::from_code(&research_provider),
            transcription_provider: bardo_domain::TranscriptionProvider::from_code(
                &transcription_provider,
            ),
            narration_model: bardo_domain::NarrationModel::from_code(&narration_model),
            video_analysis_provider: bardo_domain::VideoAnalysisProvider::from_code(
                &video_analysis_provider,
            ),
            chatgpt_plan_on_its_own,
            antigravity_path: antigravity_path.map(std::path::PathBuf::from),
            google_plan_terms_at: google_plan_terms_at.map(from_unix_millis),
            openai_route: bardo_domain::ClaudeRoute::from_openai_code(&openai_route),
            openai_switches: bardo_domain::ClaudeRouteSwitches {
                to_plan: openai_switch_to_plan,
                to_key: openai_switch_to_key,
            },
            google_route: bardo_domain::ClaudeRoute::from_google_code(&google_route),
            google_switches: bardo_domain::ClaudeRouteSwitches {
                to_plan: google_switch_to_plan,
                to_key: google_switch_to_key,
            },
            picture_model: crate::channel::picture_model(picture_model)?,
            models_per_video,
            // A default a later Bardo wrote reads as Rust.
            guide_renderers: bardo_domain::GuideRendererSettings::new(
                guide_rust_on,
                guide_cpp_on,
                bardo_domain::GuideDefault::from_code(&guide_default).unwrap_or(
                    bardo_domain::GuideDefault::Renderer(bardo_domain::GuideRendererId::Rust),
                ),
            ),
            index_leads: bardo_domain::IndexSwitches {
                papers: index_papers_on,
                government: index_government_on,
            },
            privacy: match (privacy_version, privacy_accepted_at) {
                (Some(version), Some(at)) => Some(PrivacyConsent {
                    version: u32::try_from(version).map_err(boxed)?,
                    accepted_at: from_unix_millis(at),
                }),
                _ => None,
            },
        }))
    }

    fn save(&self, profile: &UserProfile) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO user_profile (id, ui_language, ui_theme, ui_style, metrics_sync,
                                           cut_suggestion_floor, offer_screen_tours,
                                           background_agent, auto_backup, update_check,
                                           privacy_version, privacy_accepted_at,
                                           decision_engine, video_summary, chat_placement,
                                           help_model, analysis_limit, research_depth,
                                           allow_share_alike, media_review_model,
                                           reuse_threshold, scenes_view, ui_accent,
                                           ui_density, ui_sidebar, start_screen,
                                           claude_code_path, claude_route, ui_size,
                                           claude_switch_to_plan, claude_switch_to_key,
                                           text_provider, text_model, research_provider,
                                           chatgpt_plan_on_its_own, openai_route,
                                           openai_switch_to_plan, openai_switch_to_key,
                                           picture_provider, picture_model,
                                           transcription_provider, antigravity_path,
                                           google_plan_terms_at, google_route,
                                           google_switch_to_plan, google_switch_to_key,
                                           video_analysis_provider, guide_rust_on,
                                           guide_cpp_on, guide_default, index_papers_on,
                                           index_government_on, narration_model,
                                           models_per_video, variety_threshold,
                                           variety_look_back, checker,
                                           picture_review_model,
                                           still_limit_short, still_limit_long,
                                           scene_writing, excerpt_length,
                                           excerpt_share, excerpt_commentary,
                                           first_steps_skipped)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31,
                         ?32, ?33, ?34, ?35, ?36, ?37, ?38, ?39, ?40, ?41, ?42, ?43, ?44, ?45,
                         ?46, ?47, ?48, ?49, ?50, ?51, ?52, ?53, ?54, ?55, ?56, ?57, ?58,
                         ?59, ?60, ?61, ?62, ?63, ?64, ?65)
                 ON CONFLICT (id) DO UPDATE SET
                     ui_language = excluded.ui_language,
                     ui_theme = excluded.ui_theme,
                     ui_style = excluded.ui_style,
                     metrics_sync = excluded.metrics_sync,
                     cut_suggestion_floor = excluded.cut_suggestion_floor,
                     offer_screen_tours = excluded.offer_screen_tours,
                     background_agent = excluded.background_agent,
                     auto_backup = excluded.auto_backup,
                     update_check = excluded.update_check,
                     privacy_version = excluded.privacy_version,
                     privacy_accepted_at = excluded.privacy_accepted_at,
                     decision_engine = excluded.decision_engine,
                     video_summary = excluded.video_summary,
                     chat_placement = excluded.chat_placement,
                     help_model = excluded.help_model,
                     analysis_limit = excluded.analysis_limit,
                     research_depth = excluded.research_depth,
                     allow_share_alike = excluded.allow_share_alike,
                     media_review_model = excluded.media_review_model,
                     reuse_threshold = excluded.reuse_threshold,
                     scenes_view = excluded.scenes_view,
                     ui_accent = excluded.ui_accent,
                     ui_density = excluded.ui_density,
                     ui_sidebar = excluded.ui_sidebar,
                     start_screen = excluded.start_screen,
                     claude_code_path = excluded.claude_code_path,
                     claude_route = excluded.claude_route,
                     ui_size = excluded.ui_size,
                     claude_switch_to_plan = excluded.claude_switch_to_plan,
                     claude_switch_to_key = excluded.claude_switch_to_key,
                     text_provider = excluded.text_provider,
                     text_model = excluded.text_model,
                     research_provider = excluded.research_provider,
                     chatgpt_plan_on_its_own = excluded.chatgpt_plan_on_its_own,
                     openai_route = excluded.openai_route,
                     openai_switch_to_plan = excluded.openai_switch_to_plan,
                     openai_switch_to_key = excluded.openai_switch_to_key,
                     picture_provider = excluded.picture_provider,
                     picture_model = excluded.picture_model,
                     transcription_provider = excluded.transcription_provider,
                     antigravity_path = excluded.antigravity_path,
                     google_plan_terms_at = excluded.google_plan_terms_at,
                     google_route = excluded.google_route,
                     google_switch_to_plan = excluded.google_switch_to_plan,
                     google_switch_to_key = excluded.google_switch_to_key,
                     video_analysis_provider = excluded.video_analysis_provider,
                     guide_rust_on = excluded.guide_rust_on,
                     guide_cpp_on = excluded.guide_cpp_on,
                     guide_default = excluded.guide_default,
                     index_papers_on = excluded.index_papers_on,
                     index_government_on = excluded.index_government_on,
                     narration_model = excluded.narration_model,
                     models_per_video = excluded.models_per_video,
                     variety_threshold = excluded.variety_threshold,
                     variety_look_back = excluded.variety_look_back,
                     checker = excluded.checker,
                     picture_review_model = excluded.picture_review_model,
                     still_limit_short = excluded.still_limit_short,
                     still_limit_long = excluded.still_limit_long,
                     scene_writing = excluded.scene_writing,
                     excerpt_length = excluded.excerpt_length,
                     excerpt_share = excluded.excerpt_share,
                     excerpt_commentary = excluded.excerpt_commentary,
                     first_steps_skipped = excluded.first_steps_skipped",
                params![
                    profile.id.to_string(),
                    profile.ui_language.tag(),
                    profile.ui_theme.code(),
                    profile.ui_style.code(),
                    profile.metrics_sync.code(),
                    profile.cut_suggestion_floor.value(),
                    profile.offer_screen_tours,
                    profile.background_agent,
                    profile.auto_backup,
                    profile.update_check,
                    profile.privacy.map(|consent| consent.version),
                    profile
                        .privacy
                        .map(|consent| to_unix_millis(consent.accepted_at)),
                    profile.decision_engine.code(),
                    profile.video_summary,
                    profile.chat_placement.code(),
                    profile.help_model.code(),
                    profile.analysis_limit.minutes(),
                    profile.research_depth.code(),
                    profile.allow_share_alike,
                    profile.media_review_model.code(),
                    profile.reuse_threshold.percent(),
                    profile.scenes_view.code(),
                    profile.ui_accent.code(),
                    profile.ui_density.code(),
                    profile.ui_sidebar.code(),
                    profile.start_screen.code(),
                    profile
                        .claude_code_path
                        .as_ref()
                        .map(|path| path.to_string_lossy().into_owned()),
                    profile.claude_route.code(),
                    profile.ui_size.code(),
                    profile.claude_switches.to_plan,
                    profile.claude_switches.to_key,
                    profile.text_provider.code(),
                    profile.text_model,
                    profile.research_provider.code(),
                    profile.chatgpt_plan_on_its_own,
                    profile.openai_route.openai_code(),
                    profile.openai_switches.to_plan,
                    profile.openai_switches.to_key,
                    profile
                        .picture_model
                        .as_ref()
                        .map(|model| model.provider().code()),
                    profile
                        .picture_model
                        .as_ref()
                        .map(|model| model.model().to_owned()),
                    profile.transcription_provider.code(),
                    profile
                        .antigravity_path
                        .as_ref()
                        .map(|path| path.to_string_lossy().into_owned()),
                    profile.google_plan_terms_at.map(to_unix_millis),
                    profile.google_route.google_code(),
                    profile.google_switches.to_plan,
                    profile.google_switches.to_key,
                    profile.video_analysis_provider.code(),
                    profile
                        .guide_renderers
                        .is_on(bardo_domain::GuideRendererId::Rust),
                    profile
                        .guide_renderers
                        .is_on(bardo_domain::GuideRendererId::Cpp),
                    profile.guide_renderers.default_renderer().code(),
                    profile.index_leads.papers,
                    profile.index_leads.government,
                    profile.narration_model.code(),
                    profile.models_per_video,
                    profile.variety_threshold.percent(),
                    i64::try_from(profile.variety_look_back.videos()).map_err(boxed)?,
                    profile.checker.model().map(ToString::to_string),
                    profile.picture_review_model.code(),
                    profile.still_limits.short.seconds(),
                    profile.still_limits.long.seconds(),
                    profile.scene_writing.as_ref().map(ToString::to_string),
                    profile.excerpt_limits.get(ExcerptLimit::Length),
                    profile.excerpt_limits.get(ExcerptLimit::Share),
                    profile.excerpt_limits.get(ExcerptLimit::Commentary),
                    profile.first_steps_skipped,
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{ProjectColor, UiTheme};

    use super::*;

    #[test]
    fn empty_database_has_no_profile() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.load_default().unwrap(), None);
    }

    #[test]
    fn saved_profile_is_loaded_back() {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::PtBr);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn a_chosen_claude_code_file_is_kept_and_can_be_cleared() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap().unwrap().claude_code_path, None);
        let chosen = std::path::PathBuf::from(r"D:\tools\claude\claude.exe");
        profile.claude_code_path = Some(chosen.clone());
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().claude_code_path,
            Some(chosen)
        );
        profile.claude_code_path = None;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap().unwrap().claude_code_path, None);
    }

    #[test]
    fn the_text_and_research_providers_are_kept_and_start_on_claude() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.text_provider, bardo_domain::TextProvider::Claude);
        assert_eq!(loaded.text_model, "");
        assert_eq!(
            loaded.research_provider,
            bardo_domain::ResearchProvider::Claude
        );
        profile.text_provider = bardo_domain::TextProvider::OpenAi;
        profile.text_model = "gpt-6.3-astra".to_owned();
        profile.research_provider = bardo_domain::ResearchProvider::OpenAi;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.text_provider, bardo_domain::TextProvider::OpenAi);
        assert_eq!(loaded.text_model, "gpt-6.3-astra");

        assert_eq!(
            loaded.research_provider,
            bardo_domain::ResearchProvider::OpenAi
        );
        // A value a later Bardo wrote is read as Claude, never elsewhere.
        db.conn()
            .execute(
                "UPDATE user_profile SET text_provider = 'mistral',
                                         research_provider = 'google'",
                [],
            )
            .unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.text_provider, bardo_domain::TextProvider::Claude);
        assert_eq!(
            loaded.research_provider,
            bardo_domain::ResearchProvider::Claude
        );
    }

    #[test]
    fn the_transcription_provider_is_kept_and_starts_on_elevenlabs() {
        use bardo_domain::TranscriptionProvider;
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.transcription_provider,
            TranscriptionProvider::ElevenLabs
        );
        profile.transcription_provider = TranscriptionProvider::Google;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.transcription_provider, TranscriptionProvider::Google);
        // A value a later Bardo wrote is read as ElevenLabs.
        db.conn()
            .execute(
                "UPDATE user_profile SET transcription_provider = 'whisper'",
                [],
            )
            .unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.transcription_provider,
            TranscriptionProvider::ElevenLabs
        );
    }

    #[test]
    fn the_narration_model_is_kept_and_starts_on_multilingual_v2() {
        use bardo_domain::NarrationModel;
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.narration_model, NarrationModel::MultilingualV2);
        profile.narration_model = NarrationModel::V4;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.narration_model, NarrationModel::V4);
    }

    #[test]
    fn the_steps_of_the_first_use_show_until_they_are_skipped() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert!(!db.load_default().unwrap().unwrap().first_steps_skipped);
        profile.first_steps_skipped = true;
        db.save(&profile).unwrap();
        assert!(db.load_default().unwrap().unwrap().first_steps_skipped);
    }

    #[test]
    fn videos_may_pick_their_models_until_the_user_says_otherwise() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert!(loaded.models_per_video);
        profile.models_per_video = false;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert!(!loaded.models_per_video);
    }

    #[test]
    fn who_writes_scene_code_is_kept_and_starts_as_the_text_model() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap().unwrap().scene_writing, None);
        for model in [Some("openai:gpt-6.3-astra"), None] {
            profile.scene_writing = model.map(|model| model.parse().unwrap());
            db.save(&profile).unwrap();
            let loaded = db.load_default().unwrap().unwrap();
            assert_eq!(loaded.scene_writing, profile.scene_writing);
        }
    }

    #[test]
    fn the_checker_is_kept_and_starts_as_the_writer() {
        use bardo_domain::Checker;

        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.checker, Checker::SameAsWriter);
        for checker in ["openai:gpt-6.3-astra", "writer"] {
            profile.checker = checker.parse().unwrap();
            db.save(&profile).unwrap();
            let loaded = db.load_default().unwrap().unwrap();
            assert_eq!(loaded.checker, profile.checker);
        }
    }

    #[test]
    fn the_variety_settings_are_kept_and_start_on_the_rule_of_thumb() {
        use bardo_domain::{LookBack, VarietyThreshold};
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.variety_threshold, VarietyThreshold::DEFAULT);
        assert_eq!(loaded.variety_look_back, LookBack::DEFAULT);
        profile.variety_threshold = VarietyThreshold::new(85);
        profile.variety_look_back = LookBack::new(8);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_pacing_limits_are_kept_and_start_on_the_rule_of_thumb() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.still_limits, StillLimits::default());
        profile.still_limits = StillLimits {
            short: StillLimit::new(3),
            long: StillLimit::new(14),
        };
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_excerpt_limits_are_kept_and_may_be_none() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.excerpt_limits, ExcerptLimits::default());
        profile.excerpt_limits = ExcerptLimits::default()
            .with(ExcerptLimit::Length, Some(30))
            .with(ExcerptLimit::Share, None);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_video_analysis_provider_is_kept_and_starts_on_google() {
        use bardo_domain::VideoAnalysisProvider;
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.video_analysis_provider,
            VideoAnalysisProvider::Google
        );
        profile.video_analysis_provider = VideoAnalysisProvider::OpenAi;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.video_analysis_provider,
            VideoAnalysisProvider::OpenAi
        );
        // A value a later Bardo wrote is read as Google.
        db.conn()
            .execute(
                "UPDATE user_profile SET video_analysis_provider = 'sora'",
                [],
            )
            .unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.video_analysis_provider,
            VideoAnalysisProvider::Google
        );
    }

    #[test]
    fn the_index_leads_switches_are_kept_and_start_both_on() {
        use bardo_domain::{IndexKind, IndexSwitches};
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.index_leads, IndexSwitches::default());
        profile.index_leads = profile.index_leads.with(IndexKind::Government, false);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert!(loaded.index_leads.papers);
        assert!(!loaded.index_leads.government);
    }

    #[test]
    fn the_guide_renderers_are_kept_and_start_both_on_with_rust() {
        use bardo_domain::{GuideDefault, GuideRendererId, GuideRendererSettings};
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.guide_renderers, GuideRendererSettings::default());
        profile.guide_renderers = GuideRendererSettings::default()
            .with_default(GuideDefault::Ask)
            .unwrap();
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.guide_renderers.default_renderer(), GuideDefault::Ask);
        profile.guide_renderers = profile.guide_renderers.turned(GuideRendererId::Rust, false);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert!(!loaded.guide_renderers.is_on(GuideRendererId::Rust));
        assert_eq!(
            loaded.guide_renderers.default_renderer(),
            GuideDefault::Renderer(GuideRendererId::Cpp)
        );
        // A default a later Bardo wrote reads as one that is on.
        db.conn()
            .execute("UPDATE user_profile SET guide_default = 'three-js'", [])
            .unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.guide_renderers.default_renderer(),
            GuideDefault::Renderer(GuideRendererId::Cpp)
        );
    }

    #[test]
    fn the_claude_route_is_kept_and_starts_on_the_key() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.claude_route, bardo_domain::ClaudeRoute::ApiKey);
        profile.claude_route = bardo_domain::ClaudeRoute::Plan;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.claude_route, bardo_domain::ClaudeRoute::Plan);
    }

    #[test]
    fn the_chatgpt_plans_consent_to_work_on_its_own_is_kept_and_starts_off() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert!(!db.load_default().unwrap().unwrap().chatgpt_plan_on_its_own);
        profile.chatgpt_plan_on_its_own = true;
        db.save(&profile).unwrap();
        assert!(db.load_default().unwrap().unwrap().chatgpt_plan_on_its_own);
    }

    #[test]
    fn the_google_route_and_its_switches_are_kept_and_start_on_the_key() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.google_route, bardo_domain::ClaudeRoute::ApiKey);
        assert_eq!(
            loaded.google_switches,
            bardo_domain::ClaudeRouteSwitches::default()
        );
        profile.google_route = bardo_domain::ClaudeRoute::Plan;
        profile.google_switches.to_plan = true;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.google_route, bardo_domain::ClaudeRoute::Plan);
        assert!(loaded.google_switches.to_plan && !loaded.google_switches.to_key);
        // Kept apart from the other routes'.
        assert_eq!(loaded.openai_route, bardo_domain::ClaudeRoute::ApiKey);
        assert_eq!(loaded.claude_route, bardo_domain::ClaudeRoute::ApiKey);
        assert!(!loaded.openai_switches.to_plan && !loaded.claude_switches.to_plan);
    }

    #[test]
    fn the_openai_route_and_its_switches_are_kept_and_start_on_the_key() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.openai_route, bardo_domain::ClaudeRoute::ApiKey);
        assert_eq!(
            loaded.openai_switches,
            bardo_domain::ClaudeRouteSwitches::default()
        );
        profile.openai_route = bardo_domain::ClaudeRoute::Plan;
        profile.openai_switches.to_key = true;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded.openai_route, bardo_domain::ClaudeRoute::Plan);
        assert!(loaded.openai_switches.to_key && !loaded.openai_switches.to_plan);
        // Kept apart from the Claude route's.
        assert_eq!(loaded.claude_route, bardo_domain::ClaudeRoute::ApiKey);
        assert!(!loaded.claude_switches.to_key);
    }

    #[test]
    fn the_route_switches_are_kept_and_start_off() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(
            loaded.claude_switches,
            bardo_domain::ClaudeRouteSwitches::default()
        );
        profile.claude_switches.to_key = true;
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert!(loaded.claude_switches.to_key && !loaded.claude_switches.to_plan);
        profile.claude_switches = bardo_domain::ClaudeRouteSwitches {
            to_plan: true,
            to_key: false,
        };
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert!(loaded.claude_switches.to_plan && !loaded.claude_switches.to_key);
    }

    #[test]
    fn saving_again_updates_instead_of_duplicating() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        profile.ui_language = UiLanguage::PtBr;
        db.save(&profile).unwrap();

        assert_eq!(db.load_default().unwrap(), Some(profile));
        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM user_profile", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn the_background_agent_is_off_until_turned_on() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert!(!db.load_default().unwrap().unwrap().background_agent);

        profile.background_agent = true;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_media_review_uses_the_quick_model_until_changed() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().media_review_model,
            ReviewModel::Quick
        );
        profile.media_review_model = ReviewModel::Main;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_picture_review_uses_the_main_model_until_changed() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().picture_review_model,
            ReviewModel::Main
        );
        profile.picture_review_model = ReviewModel::Quick;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn offering_screen_tours_is_on_until_turned_off() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert!(db.load_default().unwrap().unwrap().offer_screen_tours);

        profile.offer_screen_tours = false;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn checking_for_updates_is_on_until_turned_off() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert!(db.load_default().unwrap().unwrap().update_check);

        profile.update_check = false;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_video_summary_shows_until_collapsed() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert!(db.load_default().unwrap().unwrap().video_summary);

        profile.video_summary = false;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_chat_placement_is_saved_and_unknown_values_read_as_beside() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().chat_placement,
            ChatPlacement::Beside
        );

        profile.chat_placement = ChatPlacement::Floating;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));

        db.conn()
            .execute("UPDATE user_profile SET chat_placement = 'sidebar'", [])
            .unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().chat_placement,
            ChatPlacement::Beside
        );
    }

    #[test]
    fn the_privacy_policy_is_unaccepted_until_the_user_accepts_it() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap().unwrap().privacy, None);

        let at =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(1_760_000_000_123);
        profile.privacy = Some(PrivacyConsent::current(at));
        db.save(&profile).unwrap();
        let loaded = db.load_default().unwrap().unwrap();
        assert_eq!(loaded, profile);
        assert!(loaded.accepted_privacy());
    }

    #[test]
    fn theme_preference_is_saved_and_loaded_back() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().ui_theme,
            UiThemePreference::default()
        );

        profile.ui_theme = UiThemePreference::fixed(UiTheme::BlackGold);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    /// Issue #404: what an older Bardo stored still reads, as that theme's
    /// mode, and the four new choices come back as saved; a value this
    /// version does not know is the default.
    #[test]
    fn the_appearance_choices_are_saved_and_an_older_theme_still_reads() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        db.conn()
            .execute("UPDATE user_profile SET ui_theme = 'fixed:brass'", [])
            .unwrap();
        let stored = db.load_default().unwrap().unwrap();
        assert_eq!(stored.ui_theme, UiThemePreference::fixed(UiTheme::Brass));
        assert_eq!(stored.ui_theme.dark, UiTheme::Graphite);
        assert_eq!(stored.ui_accent, Accent::Automatic);
        assert_eq!(stored.ui_density, Density::Comfortable);
        assert_eq!(stored.ui_size, InterfaceSize::Standard);
        assert_eq!(stored.ui_sidebar, SidebarMode::Automatic);
        assert_eq!(stored.start_screen, StartScreen::Overview);

        profile.ui_size = InterfaceSize::Largest;
        profile.ui_accent = Accent::Color(ProjectColor::Teal);
        profile.ui_density = Density::Compact;
        profile.ui_sidebar = SidebarMode::Collapsed;
        profile.start_screen = StartScreen::LastVideo;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));

        db.conn()
            .execute(
                "UPDATE user_profile SET ui_accent = 'magenta', ui_density = 'tiny',
                                         ui_sidebar = 'left', start_screen = 'costs',
                                         ui_size = '95'",
                [],
            )
            .unwrap();
        let stored = db.load_default().unwrap().unwrap();
        assert_eq!(stored.ui_accent, Accent::Automatic);
        assert_eq!(stored.ui_density, Density::Comfortable);
        assert_eq!(stored.ui_size, InterfaceSize::Standard);
        assert_eq!(stored.ui_sidebar, SidebarMode::Automatic);
        assert_eq!(stored.start_screen, StartScreen::Overview);
    }

    #[test]
    fn unknown_stored_theme_reads_as_the_default() {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        db.conn()
            .execute("UPDATE user_profile SET ui_theme = 'fixed:neon'", [])
            .unwrap();

        assert_eq!(
            db.load_default().unwrap().unwrap().ui_theme,
            UiThemePreference::default()
        );
    }

    #[test]
    fn style_and_scenes_view_are_saved_and_loaded_back() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        let stored = db.load_default().unwrap().unwrap();
        assert_eq!(stored.ui_style, UiStyle::default());
        assert_eq!(stored.scenes_view, ScenesView::Style);

        for view in ScenesView::ALL {
            profile.scenes_view = *view;
            for style in UiStyle::ALL {
                profile.ui_style = *style;
                db.save(&profile).unwrap();
                assert_eq!(db.load_default().unwrap(), Some(profile.clone()));
            }
        }
    }

    #[test]
    fn unknown_stored_style_and_scenes_view_read_as_the_defaults() {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        db.conn()
            .execute(
                "UPDATE user_profile SET ui_style = 'studio', scenes_view = 'storyboard'",
                [],
            )
            .unwrap();

        let stored = db.load_default().unwrap().unwrap();
        assert_eq!(stored.ui_style, UiStyle::default());
        assert_eq!(stored.scenes_view, ScenesView::default());
    }

    #[test]
    fn decision_engine_is_saved_and_unknown_values_read_as_jev() {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().decision_engine,
            DecisionEngineId::Jev
        );
        assert_eq!(db.load_default().unwrap(), Some(profile));

        db.conn()
            .execute("UPDATE user_profile SET decision_engine = 'retired'", [])
            .unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().decision_engine,
            DecisionEngineId::Jev
        );
    }

    #[test]
    fn metrics_sync_setting_is_saved_and_unknown_values_read_as_the_default() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().metrics_sync,
            MetricsSyncOnStart::Every6Hours
        );

        profile.metrics_sync = MetricsSyncOnStart::Off;
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));

        db.conn()
            .execute("UPDATE user_profile SET metrics_sync = 'weekly'", [])
            .unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().metrics_sync,
            MetricsSyncOnStart::Every6Hours
        );
    }

    #[test]
    fn cut_suggestion_floor_is_saved() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::EnUs);
        db.save(&profile).unwrap();
        assert_eq!(
            db.load_default().unwrap().unwrap().cut_suggestion_floor,
            bardo_domain::DEFAULT_CUT_FLOOR
        );

        profile.cut_suggestion_floor = Score::new(65);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn profile_survives_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("bardo.db");
        let profile = UserProfile::new(UiLanguage::PtBr);

        Database::open(&path).unwrap().save(&profile).unwrap();

        let reopened = Database::open(&path).unwrap();
        assert_eq!(reopened.load_default().unwrap(), Some(profile));
    }

    #[test]
    fn the_picture_model_is_kept_and_none_until_chosen() {
        let db = Database::open_in_memory().unwrap();
        let mut profile = UserProfile::new(UiLanguage::PtBr);
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap().unwrap().picture_model, None);
        profile.picture_model = Some(
            bardo_domain::ImageModelRef::new(
                bardo_domain::Provider::OpenAi,
                "gpt-image-2.6-flare/high",
            )
            .unwrap(),
        );
        db.save(&profile).unwrap();
        assert_eq!(db.load_default().unwrap(), Some(profile));
    }
}
