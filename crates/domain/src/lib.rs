//! Entities, value objects, domain services and provider interfaces.
//!
//! No I/O lives here; adapters in other crates implement the interfaces.

/// Declares a UUID-backed identifier type.
macro_rules! uuid_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $name(::uuid::Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(::uuid::Uuid::new_v4())
            }

            pub fn as_uuid(&self) -> ::uuid::Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl From<::uuid::Uuid> for $name {
            fn from(value: ::uuid::Uuid) -> Self {
                Self(value)
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

mod ad_angle;
mod ad_brief;
mod ad_export;
mod ad_framework;
mod ad_review;
mod agent_task;
mod antigravity;
mod appearance;
mod attribution;
mod backup;
mod bank_description;
mod board;
mod bridge;
mod budget;
mod byteplus;
mod camera;
mod caption;
mod caption_translation;
mod capture;
mod channel;
mod chapters;
mod claims_check;
mod claude_code;
mod clip;
mod clip_reference;
mod clock;
mod commentary;
mod commentary_cut;
mod commentary_measures;
mod commentary_sound;
#[cfg(test)]
mod commentary_tests;
mod composition;
mod connection;
mod content_review;
mod control_video;
mod cost;
mod custom_scene;
mod cut_retention;
mod cut_suggestion;
mod cutout;
mod decision;
mod dossier;
mod dubbing;
mod due;
mod edit;
mod end_card;
mod files;
mod finish;
mod folders;
mod follow_on;
mod following;
#[cfg(test)]
mod following_tests;
mod footage;
mod format;
mod found_frame;
mod framing;
mod generation;
mod graphics;
mod guide_renderers;
mod help_question;
mod highlight;
#[cfg(test)]
mod highlight_cut_tests;
mod highlight_making;
mod highlight_piece;
mod highlight_video;
mod image;
mod job;
mod layouts;
#[cfg(test)]
mod layouts_tests;
mod learned_style;
mod licence;
mod localization;
mod loose;
mod loose_audience;
mod market;
mod media;
mod media_bank;
mod media_review;
mod media_rights;
mod metadata;
mod miniature;
mod mix;
mod model_name;
mod motion;
mod motion_guide;
mod music_prompt;
mod music_track;
mod narrated_part;
mod narration;
mod narration_check;
mod network;
mod network_account;
mod own_cut;
mod owner_metrics;
mod pacing;
#[cfg(test)]
mod pacing_tests;
mod package;
mod part_cut;
#[cfg(test)]
mod part_cut_tests;
mod performance;
mod performed;
mod performed_cut;
mod persona;
mod persona_look;
mod piece_voice;
mod plan;
mod pose_sheet;
mod post_insights;
mod posting;
mod preflight;
mod product;
mod product_sheet;
mod product_shot;
mod production;
mod profile;
mod project;
mod project_key;
mod provider_key;
mod publication;
mod reading;
mod redaction;
mod reel;
mod reference_index;
mod reference_video;
mod relief;
mod removal;
mod render;
mod repository;
mod research;
mod reuse;
mod run_ahead;
mod runner;
mod scene;
mod scene_chat;
mod scene_code;
mod scene_guide;
mod scene_kind;
mod scene_plan_review;
mod scene_plan_size;
mod schedule;
mod script;
mod script_length;
mod script_lines;
mod sentence_end;
mod sharing;
mod shot_look;
mod shown_picture;
mod soundtrack;
mod source_link;
mod source_video;
mod speech;
mod spoken_form;
mod stage;
mod staging;
mod still_depth;
mod style_use;
mod style_writing;
mod take_analysis;
mod take_model;
mod template;
mod text;
mod text_choice;
mod theme;
mod three_d;
mod thumbnail;
mod tiktok;
mod timeline;
mod touches;
#[cfg(test)]
mod touches_tests;
mod tour;
mod transition;
mod typed_over;
mod typed_text;
mod update;
mod upload;
mod variety;
mod video_analyst;
mod video_models;
mod video_reader;
mod visual_style;
mod voice;
mod voice_sample;
mod web_research;
mod word_list;
mod world;
mod youtube_link;
mod youtube_policy;

pub use ad_angle::{
    AD_START_LENGTH, AdAngle, AdAngleFieldError, AdAngleId, AdAngleIdea, AdAngleNotSuggested,
    AdAngleRecord, AdRanking, AdRepository, AdStart, LooseAdStart, rank_ad_angles,
};
pub use ad_brief::{
    AdBrief, AdBriefRecord, BriefClaim, BriefClaimError, BriefFieldError, BriefNotReady, BriefText,
    ClaimDrift, ClaimSeen,
};
pub use ad_export::{
    AD_HEADLINE_MAX, AD_PRIMARY_MAX, AdExport, AdExportRepository, AdTextProblem, AdTexts,
    AdWindow, ad_clip_key,
};
pub use ad_framework::AdFramework;
pub use ad_review::{
    AdPostReview, AdReviewItem, CommercialDisclosure, DisclosureStep, MAX_SPONSORS, SponsorError,
    ad_synthetic_default, disclosure_step, sponsor_ids, unacknowledged,
};
pub use agent_task::{AgentTask, AgentTaskError};
pub use antigravity::{
    Antigravity, AntigravityFailure, AntigravityFailureKind, AntigravityModels, AntigravityPayer,
    AntigravityQuota, AntigravitySettings, AntigravityVersion, QuotaBucket, SLUG_EFFORTS,
    TinyRunReport,
};
pub use appearance::{
    Accent, ChatPlacement, Density, InterfaceSize, ModeChoice, ScenesForm, ScenesView, SidebarMode,
    StartScreen, ThemeFamily, ThemeMode, UiStyle, UiTheme, UiThemePreference, UnknownAccent,
    UnknownChatPlacement, UnknownDensity, UnknownInterfaceSize, UnknownScenesView,
    UnknownSidebarMode, UnknownStartScreen, UnknownUiStyle, UnknownUiTheme,
    UnknownUiThemePreference,
};
pub use attribution::{
    CARD_ADVANCE, CARD_LINE_HEIGHT, CARD_PAGE_LEAST, CARD_SIDE, CARD_TEXT, CARD_TOP, CardPage,
    Credit, Notice, PageChange, Placement, PostCredits, RenderAttribution, ThreeDShown,
    block_fingerprint, block_fits, card_always, card_length, card_pages, card_pointer,
    clean_post_text, first_appearances, footer_for, footer_with, needs_card, page_change,
    placement, short_address, source_on_end_card, source_on_screen,
};
pub use backup::{
    AUTOMATIC_BACKUP_EVERY, AUTOMATIC_BACKUPS_KEPT, BackupError, BackupInfo, BackupOptions,
    BackupStore, MediaSize, ProgressReport, RestoreOutcome, SavedBackup,
};
pub use bank_description::{
    BankDescription, CACHE_HOURS_MAX, CustomBank, CustomBankId, CustomBankRepository,
    DESCRIPTION_FORMAT, DESCRIPTION_HOSTS_MAX, DESCRIPTION_MAX_BYTES, DESCRIPTION_NAME_MAX,
    DescriptionError, DescriptionSyntax, HostRefusal, KeyPlace, KeySpot, PLACEHOLDERS,
    REQUESTS_PER_MINUTE_DEFAULT, REQUESTS_PER_MINUTE_MAX, ResultFields, SearchTemplate,
    YamlFeature, claim_json, host_refusal, placeholders, read_claim,
};
pub use board::{
    BOARD_STILL_LINES, Board, BoardState, BoardStill, BoardStillId, MAX_BOARD_STILL_BYTES,
    MAX_BOARD_STILLS,
};
pub use bridge::{
    BRIDGE_NOTE_MAX_CHARS, BRIDGE_PROMPT, Bridge, BridgeCut, BridgeId, BridgeRefusal,
    BridgeRepository, BridgeSpan, FrameSource, bridge_frames, bridge_prompt,
};
pub use budget::{Budget, BudgetLevel, Month};
pub use byteplus::{
    BYTEPLUS_DEFAULT_REGION, BYTEPLUS_SEPARATOR, BytePlusCredentials, BytePlusField,
    BytePlusFieldError, is_bucket_name,
};
pub use caption::{
    CAPTION_BAND, Caption, CaptionHighlight, CaptionStyle, Captions, LINE_RULES, LineRules,
    MAX_CAPTION_CHARS, SavedCaptions, UnknownCaptionHighlight, UnknownCaptionStyle, caption_band,
    caption_lines, caption_text,
};
pub use caption_translation::{
    CaptionLanguage, CaptionSources, CaptionTranslation, CaptionTranslationRepository,
    TranslatedCaptions, TranslatedText, TranslationShown, Translations,
};
pub use capture::{
    BoundaryError, BoundaryMove, CAPTURE_EXTENSIONS, Capture, CaptureConfirmation, CaptureId,
    CaptureProblem, CaptureRepository, CaptureVideo, CaptureVoice, CutKind, HeardWord,
    InvalidTakes, MAX_CAPTURE, MAX_CAPTURE_FPS, MAX_TAKE, MIN_CAPTURE, MIN_CAPTURE_FPS,
    MIN_CAPTURE_SIDE, MIN_SCRIPT_COVERAGE, MIN_TAKE, MIN_TAKE_PAUSE, RecordingFacts, TAKE_PADDING,
    Take, TakeFlag, TakeSource, Takes, audio_parts, script_coverage,
};
pub use channel::{
    Channel, ChannelDetails, ChannelDraft, ChannelFieldError, ChannelId, ChannelRepository,
};
pub use chapters::{
    Chapter, ChapterFieldError, ChapterProblem, ChapterRepository, Chapters, InvalidChapter,
    MAX_CHAPTER_TITLE, MIN_CHAPTER_LENGTH, MIN_CHAPTERS, chapter_lines, chapter_problems,
    chapter_title, place_chapters, timestamp,
};
pub use claims_check::{
    CheckedScript, CheckedStatement, ClaimsAnswerError, ClaimsCheck, checked_statements,
    claims_check_schema, posts_text,
};
pub use claude_code::{
    ClaudeAuth, ClaudeCode, ClaudeCodeFailure, ClaudeCodeFailureKind, ClaudeCodeVersion,
    ClaudeRoute, ClaudeRouteSwitches, ClaudeSignIn, PlanLimit, PlanLimitStatus,
};
pub use clip::{
    ClipDraftTier, ClipDurations, ClipEditRequest, ClipEditing, ClipExtendRequest, ClipExtending,
    ClipFinalRequest, ClipFit, ClipGenerator, ClipHandle, ClipImage, ClipLength, ClipModel,
    ClipModelError, ClipModelRef, ClipRequest, ClipStatus, ClipStep, ClipSubmission, ClipVideo,
    CurrentClipModel, DraftFinal, GeneratedClip, LastFrame, RequestCancel, RetiredClipModel,
    StagedImage, StagedVideo, StretchLimit, clip_shape, current_clip_model, no_clip_edit,
    no_clip_extend, no_draft_final, no_last_frame,
};
pub use clip_reference::{
    CLIP_PROMPT_CHARS, ClipReference, ClipReferenceJob, ClipReferenceLimits, DrawnReference,
    ReferenceChoice, ReferenceLeftOut, ReferenceNotes, choose_clip_references,
    clip_prompt_with_references, reference_notes, reference_notes_in,
};
pub use clock::{clock_ahead, clock_moves, move_clock_by, now};
pub use commentary::{
    CommentaryExcerpt, CommentaryExcerptId, CommentaryExcerptRepository, PURPOSE_WORDS_MAX,
    Placing, Purpose, PurposeKind, SpokenSentence, TiedSentence, held, moved_tie, spoken_sentences,
};
pub use commentary_cut::{AllTracks, ExcerptFootage};
pub use commentary_measures::{
    COMMENTARY_REACH, ExcerptLimit, ExcerptLimits, ExcerptMeasures, ExcerptReading, ExcerptWarning,
    FileMeasure, KeptTie, ShownClip, ShownExcerpt, ShownExcerpts, ShownFile, ShownPercent,
    passes_length,
};
pub use commentary_sound::{EXCERPT_FADE, ExcerptMix, ExcerptSound, HeardExcerpt};
pub use composition::{
    Bar, Body, COMPOSITION_FORMAT, COUNT, Composition, CompositionError, CompositionValue, Cue,
    DRAWABLE_SIGNS, Decimal, Design, ENTRANCE, ElementMotion, Entrance, Event, KeyNumber,
    LEAST_POSE, LEVELS_PER_SECOND, Line, MAX_COMPOSITION_BYTES, MAX_CUE_WORD,
    MOUTH_STEPS_PER_SECOND, MouthStep, NotDecimal, NumberMarks, NumberValue, PlannedCharacter,
    PlannedEntry, PlannedRefusal, PlannedSource, PoseAt, PosedCharacter, Quotation,
    RESERVED_DESIGNS, SETTLE, SceneWord, SceneWords, ShownPose, SpokenWord, Stand,
    StoredComposition, TextRefusal, UNCUED_STEP, ValueField, ValueFlag, ValueFlagged, check_values,
    composed_fingerprint, composition_text, drawable_set, entrances, fold_word, holds_digit,
    is_drawable, limits as composition_limits, mouth_is_apart, mouth_steps, nearest_mouth,
    number_tokens, planned_composition, poses_left_out, poses_on_screen, quotation_in, settled_at,
    syllables,
};
pub use connection::{
    AppCredentials, AppCredentialsFieldError, BrowserSignIn, ConnectedIdentity, ConnectionSecrets,
    ConnectionStatus, ConsentAnswer, ConsentCallback, ConsentError, ConsentPages, ConsentReceiver,
    ConsentRequest, DiscoveredAccount, NetworkConnection, NetworkConnectionRepository,
    NetworkSignIn, PastedTokenError, PastedTokenSignIn, SecretText, SignInFailure,
    SignInFailureKind, SignInMethod, TokenGrant, TokenSet, TokenSetTooLarge, parse_pasted_token,
};
pub use content_review::{
    ContentReview, ContentReviewRepository, DueReview, Finding, FindingKind, FindingWeight,
    OwnReviewSwitches, PostField, PostPart, ReviewAnswerError, ReviewHeld, ReviewKind,
    ReviewSwitches, ReviewedThing, findings_schema, findings_schema_by, review_findings,
    review_findings_by,
};
pub use control_video::{
    ApprovalBlock, CONTROL_AUDIO_BITRATE, CONTROL_BUDGET_BYTES, CONTROL_KEYFRAME_EVERY,
    CONTROL_LONG_SIDE, CONTROL_SHORT_SIDE, ControlVideo, FACE_HOLD, FIGURE_FAR_PERMILLE,
    FIGURE_MASK_FROM, FIGURE_NEAR_PERMILLE, FaceCover, HELD_GROWTH, MAX_CONTROL_BITRATE,
    MAX_CONTROL_BYTES, MIN_CONTROL_BITRATE, Outbound, SET_EXTENSIONS, SetSource, TakeSet,
    approval_block, control_bitrate, control_fingerprint, control_fps, control_size, face_cover,
    merged_checks, needed_analyses,
};
pub use cost::{
    Cost, CostPurpose, CostRecord, CostRecordId, CostRepository, JobCost, Meter, Metered, Money,
    MoneyError, Rate, RateFieldError, RateTable, Spend, UnknownCostPurpose, UnknownMeter, X_POST,
    X_POST_WITH_LINK, x_post_model,
};
pub use custom_scene::{
    Attempt, AttemptFrame, CUSTOM_SCENE_FORMAT, ChangeBase, ChangeNote, ChangeOf, CustomScene,
    CustomState, FilmedClip, MAX_CHANGE_NOTE, MAX_SUBJECT, NotFilmed, NotFilmedWhy, NumberOrigin,
    PAGE_CONTRACT, PageNumber, PageSlot, PageVersion, PageWants, SceneSubject, SlotMap,
    StoredCustomScene, SubjectError, WritingMade, check_page_numbers, no_origin, page_fingerprint,
};
pub use cut_retention::{
    MAX_DROPS, MIN_STEP_LOSS, PlacedDrop, RenderedCut, RetentionDrop, STEEP_TIMES, cut_timing,
    place_drops, retention_drops, time_at,
};
pub use cut_suggestion::{
    ChunkLimits, CutCandidate, CutChunk, CutPlace, CutReasons, CutRules, CutSuggestion,
    CutSuggestionRepository, CutSuggestions, DEFAULT_CUT_FLOOR, STRONG_CUT, SuggestionStatus,
    cut_candidates, cut_chunks, cut_marker, open_candidates, place_cut,
};
pub use cutout::{
    CUTOUT_MAX_BYTES, CUTOUT_MAX_SIDE, CutError, CutoutDoubt, CutoutMask, CutoutModel, CutoutPhoto,
    CutoutState, PendingCutout, ProductCutter, WaitingCutout, cutout_shrink,
};
pub use decision::{
    Answer, ChoiceAnswer, Confidence, DecisionEngine, DecisionEngineId, Decisions, InvalidQuestion,
    Question, Questions, ScoreAnswer, UnknownDecisionEngine, YesNoAnswer,
};
pub use dossier::{
    BIBLE_ENTRIES_MAX, BibleEntry, CheckedEntry, ConfirmedAll, Dossier, DossierCheck,
    DossierCheckAnswerError, DossierEntry, DossierEntryId, DossierError, DossierFlag,
    DossierQuestion, DossierRepository, DossierStatement, DossierUse, ENTRY_ADDRESS_MAX,
    ENTRY_NAME_MAX, ENTRY_TEXT_MAX, ENTRY_WHEN_MAX, EntriesReview, EntryDraft, EntryFieldError,
    EntryFields, EntryFinding, EntryKind, EntryNote, EntryNotes, EntryOrigin, EntrySource,
    EntryState, FOCUS_INSTRUCTION_MAX, Focus, MAX_DOSSIER_ENTRIES, MAX_DOSSIER_QUESTIONS,
    MAX_MEDIA_TERMS, MEDIA_TERM_MAX, MEDIA_TERM_SHOWS_MAX, Mark, Marks, MediaTerm,
    PLANNED_QUESTIONS, PLANNED_TERMS, QUESTION_MAX, REAL_PEOPLE_RULE, ReadEntry, RealPeople,
    ResearchDepth, StatementFrame, TakenIn, UnknownDossierCode, WrittenEntry, checked_entries_text,
    dossier_check_schema, dossier_statements, entry_key, entry_review_schema, is_web_address,
    names_address, next_focus, read_entry_reviews, take_out_web_addresses,
};
pub use dubbing::{DubHandle, DubRequest, DubStanding, Dubber, MadeDub};
pub use due::{DUE_GRACE, DueStep, PREPARE_AHEAD, UNPUBLISHED_LIFETIME, due_step, prepare_at};
pub use edit::{Edge, Edit, EditError, HISTORY_DEPTH, History, Item, ItemRef, Shift, Track};
pub use end_card::{
    CardDesign, CardFieldError, CardLayout, CardLogoPlace, CardText, CardTextAlign, CardTextPlace,
    END_CARD_MIN, END_CARD_TAIL, EndCard, EndCardRepository, MAX_CARD_HEADLINE,
    MAX_CARD_SECOND_LINE, card_fingerprint, card_room, end_card_end,
};
pub use files::{ProjectFileError, ProjectFiles};
pub use finish::{Finish, UnknownFinish};
pub use folders::{
    BOARDS_DIR, DefaultBase, FolderMove, FolderMoveError, FolderPlaces, FolderRepository,
    GLOBAL_DIR, MAX_PROJECT_FOLDER_CHARS, MAX_VIDEO_SLUG_CHARS, PROJECT_MANIFEST, ProjectFolders,
    ProjectManifest, VIDEOS_DIR, VideoFolder, VideoFolders, VideoToMove, WORLD_DIR,
    default_base_folder, is_synced, leaves_room, project_folder_name, safe_folder_name, short_id,
    video_folder_name,
};
pub use follow_on::{
    ClipTail, EXTEND_PROMPT, FOLLOW_ON_END, FOLLOW_ON_PROMPT, extend_prompt, follow_on_prompt,
    last_frame, new_seconds_from,
};
pub use following::{
    FOLLOWING_FPS, FOLLOWING_SIDE, FaceFollower, FacePoint, FacesSeen, FollowedFace, FollowedShot,
    PieceFaces, SeenFace, ShotWindow, ShotWindows, WindowPoint, position_on,
};
pub use footage::{FootageFile, FootageMoment, FootageRepository, footage_moments, moment_at};
pub use format::{AD_TAIL, UnknownVideoFormat, UnknownVideoLength, VideoFormat, VideoLength};
pub use found_frame::{FrameRefusal, FrameRights};
pub use framing::{
    CROP_STEPS, CropPosition, CropRect, FrameShape, Framing, PictureSize, UnknownFrameShape,
    crop_window,
};
pub use generation::{Generation, GenerationId, TemplateUsed};
pub use graphics::{
    ContrastWarning, Corners, Graphics, GraphicsColours, LineWeight, PinnedGraphicsRepository, Rgb,
    STARTING_GRAPHICS, StartingGraphics, TypeKind, TypePair, starting_graphics,
};
pub use guide_renderers::{GuideDefault, GuidePick, GuideRendererSettings};
pub use help_question::{
    HelpConversationId, HelpConversationSummary, HelpModel, HelpQuestionId, HelpRepository,
    KEPT_HELP_CONVERSATIONS, SavedHelpQuestion, UnknownHelpModel,
};
pub use highlight::{
    EndMove, EndStep, FINDING_OVERLAP, FINDING_WINDOW, FoundIn, Highlight, HighlightAnswer,
    HighlightEnd, HighlightId, HighlightKind, HighlightLength, HighlightOrigin, HighlightRanking,
    HighlightRepository, HighlightState, LONGEST_HIGHLIGHT, LengthRefusal, MAX_HIGHLIGHT_REASON,
    MAX_HIGHLIGHT_TITLE, MAX_LOOKING_FOR, MAX_OPENING_LINE, MAX_STRONG_LINES, MOST_HIGHLIGHTS,
    MomentAnswer, ProposalRefusal, ProposedHighlight, ReadSentence, SHORTEST_HIGHLIGHT,
    check_moment, check_proposal, choose_proposals, finding_window, highlights_wanted,
    may_be_highlight, moved_end, moved_to_file, moves_by_words, order_highlights, room_for_words,
    same_highlight, shifted, stretch_of_words, watching_windows,
};
pub use highlight_making::{
    BatchOptions, BlockedNetwork, HighlightFrame, HighlightMaking, HighlightMakingRepository,
    HighlightOptions, KeyOf, MakingGoal, MakingHalt, MakingProgress, MakingStep, NextMove,
    OPTION_SET_NAME_LIMIT, OptionSet, OptionSetId, SoundOptions, StepStanding, StepStandings,
    left_out_from_json, left_out_json, next_move, option_set_name,
};
pub use highlight_piece::{
    HighlightPiece, HighlightPieceId, HighlightPieceRepository, PIECE_SPARE, in_piece, piece_range,
    words_in_piece,
};
pub use highlight_video::{
    CreditPlaces, HighlightVideo, HighlightVideoRepository, ON_SCREEN_START, OnScreenCredit,
    VideoCredit,
};
pub use image::{
    CurrentImageModel, FigureRequest, Figures, GeneratedImage, ImageFormat, ImageGenerator,
    ImageModel, ImageModelRef, ImageRequest, ImageShape, ReferenceImage, RetiredImageModel,
    current_image_model, draws_figure, image_declares_transparency, image_dimensions, model_takes,
    picture_model_in_force, shape_of,
};
pub use job::{
    InconsistentJob, InvalidJobTransition, Job, JobFailure, JobFailureKind, JobId, JobKind,
    JobRecord, JobRepository, JobState, Progress, RetryPolicy, UnknownJobFailureKind,
    UnknownJobKind, UnknownJobState,
};
pub use layouts::{
    CLOSER_SIZE, FramedPicture, FramedStretch, Pane, PaneView, SMALLEST_WINDOW, Split, TwoKind,
    TwoWindows, WINDOW_STEPS, WindowWay, window_centred, window_region, window_share,
};
pub use learned_style::{
    LearnedStyle, LearnedStyleDraft, LearnedStyleId, LearnedStyleRepository, LearnedStyleText,
    NAME_FLOOR, NameNotAllowed, StyleField, StyleFieldError, StyleNames, StyleProblem,
    StyleSection, StyleUsers, field_problem, floor_name_in,
};
pub use licence::{
    Attribution, CcVersion, LeftOut, LicenceCode, LicenceCondition, LicenceReading, LicenceTerms,
    NotOffered, Refusal, pick_licence, read_licence,
};
pub use localization::{
    Adaptation, AdaptationError, AdaptedOpening, CarriedAudio, CarriedCut, Gap, Localization,
    LocalizationRepository, NewVersion, PlacedScene, STRETCH_FLAG, SceneLook, SourceSentence,
    TimeMap, adaptation_gaps, join_adapted, localized_cut, place_scenes, placed_scene_notes,
    scene_sentences, sentence_times, sentence_words, source_gaps,
};
pub use loose::{LOOSE_VIDEOS_DIR, SettingDifference, VideoSettings, loose_video};
pub use loose_audience::{
    AngleTarget, LooseAudience, LooseAudienceDraft, LooseAudienceFieldError, LooseAudienceId,
    LooseAudienceRecord,
};
pub use market::{
    ContentLanguage, Country, Market, UnsupportedContentLanguage, UnsupportedCountry,
};
pub use media::{
    AssetSource, MediaAsset, MediaAssetId, MediaAssetRepository, MediaKind, UnknownAssetSource,
    UnknownMediaKind,
};
pub use media_bank::{
    BankCode, BankError, BankFailure, BankKey, BankKeyError, BankKeys, BankResult,
    CREDIT_FIELD_MAX, CUSTOM_BANK_PREFIX, CandidateFiles, CandidateId, CandidateState, Downloaded,
    FetchRefusal, FileFormat, FoundKind, KeyNeed, LeftOutCount, MediaBank, MediaCandidate,
    MediaPoolRepository, NETWORK_HOSTS, Orientation, PREVIEW_SIDE, PoolError, PoolThumbnails,
    RESULTS_PER_TERM, SearchQuery, SearchTally, Sifted, THUMBNAIL_CACHE_DAYS, THUMBNAIL_SIDE,
    UnknownBank, addresses_in, candidate_of, clean_credit, copied_pool, data_line, fetch_limits,
    found_credit_line, host_of, is_https, is_ip_literal, is_network_host, on_a_network, sift,
};
pub use media_review::{
    CandidateReview, LookLineError, LookProblem, MediaReviewAnswerError, REVIEW_BATCH,
    REVIEW_NAMES_MAX, REVIEW_RUN_MAX, REVIEW_TEXT_MAX, ReviewModel, UnknownReviewModel, Warning,
    checked_look_line, look_problem, media_review_answer, media_review_schema,
};
pub(crate) use media_rights::check_declaration;
pub use media_rights::{
    BASIS_DETAIL_MAX, Basis, BasisDetail, BasisKind, CREDIT_LINE_MAX, Declaration,
    DeclarationDraft, DeclarationError, DerivedLink, LicenceMapping, LicenceRecord,
    LicenceRecordError, LicenceRecordId, MediaRights, MediaRightsRepository, NOTICE_MAX,
    creditable, declarable, reaches_the_bin,
};
pub use metadata::{
    DisclosureLabel, Export, ExportFiles, ExportRepository, METADATA_FILE, MetadataProblem,
    MetadataRules, Post, TITLES_OFFERED, TagPlacement, VideoMetadata, VideoMetadataDraft, compose,
    compose_with, fitting_chapters, normalize_tags, package_folder, problems, problems_with,
    text_length, titles_to_pick, video_file_name,
};
pub use miniature::{MINIATURE_CACHE_DAYS, MiniatureMaker, MiniatureShelf, Miniatures};
pub use mix::{
    AudioLane, DEFAULT_DUCK, DUCK_ATTACK, DUCK_HOLD, DUCK_RANGE, DUCK_RELEASE, Decibels, Dip,
    DuckEnvelope, Ducking, GAIN_RANGE, LaneMix, Mix,
};
pub use model_name::{
    LevelChoices, LevelPick, ModelLevel, ModelName, ModelOption, model_levels, pick_model,
};
pub use motion::{
    DepthFit, MOTION_VARIED, Motion, MotionDefault, MotionKind, MotionPattern, MotionStrength,
    MotionView, UnknownMotion,
};
pub use motion_guide::{
    CameraKey, FrameConstants, GuideEase, GuidePass, GuideRendererId, GuideScene, GuideShape,
    GuideShot, GuideTriangle, GuideWorld, MAX_GUIDE_FRAMES, MAX_GUIDE_SHAPES, MAX_GUIDE_TRIANGLES,
    MAX_MOTION_GUIDE_BYTES, MOTION_GUIDE_FORMAT, MOTION_GUIDE_PROMPT, MotionGuide,
    MotionGuideError, ShapeGroup, ShapeKey, ShapeKind, ShapeRepeat,
};
pub use music_prompt::{MusicPrompt, MusicPromptFieldError, MusicPromptRepository};
pub use music_track::{
    ComposedMusic, MAX_MUSIC_LENGTH, MIN_MUSIC_LENGTH, MUSIC_FIT_FADE, MUSIC_SHORT_BY,
    MusicGenerator, MusicRequest, MusicTrack, MusicTrackRepository, MusicTracks, may_sing,
    music_length,
};
pub use narrated_part::{
    NarratedPart, NarratedPartRepository, PART_TEXT_LIMIT, PartBackdrop, PartBasis, PartChoice,
    PartKind, PartPlace, PartStanding, ReadPart, part_text, unfounded,
};
pub use narration::{
    InvalidWordTimings, Narration, NarrationId, NarrationRepository, NarrationSource, WordTiming,
    WordTimings, spoken_words,
};
pub use narration_check::{HeardAt, HeardNarration, HeardPart, check_narration, narration_subject};
pub use network::{
    AspectRatio, Bitrate, Loudness, MaxDuration, Network, OutOfRange, PresetOverrides,
    RenderPreset, Resolution, UnknownAspectRatio, UnknownNetwork, UnknownVideoCodec,
    UnknownVisibility, VideoCodec, Visibility,
};
pub use network_account::{
    MetadataDefaults, NetworkAccount, NetworkAccountDetails, NetworkAccountDraft,
    NetworkAccountFieldError, NetworkAccountId, NetworkAccountRepository, RenderSettingsDraft,
};
pub use own_cut::OwnCut;
pub use owner_metrics::{
    AnalyticsError, AnalyticsErrorKind, Earnings, Monetization, MoneyReport, OwnerAnalytics,
    OwnerMetrics, OwnerReading, ReportPeriod, RetentionCurve, RetentionPoint, Share, VideoReport,
    dollars, read_owner_metrics, rpm, whole,
};
pub use pacing::{StillLimit, StillLimits, StillStretch, style_still_limit};
pub use package::{
    FolderImport, PACKAGE_EXTENSION, PACKAGE_FORMAT, PROJECT_RECORDS, PackageContents,
    PackageError, PackageExport, PackageImport, PackageImported, PackageManifest, ProjectPackages,
    free_name, package_file_name, rewrite_ids,
};
pub use performance::{
    EvidenceScope, FIRST_WEEK, FIRST_WEEK_LATEST_SYNC, FIRST_WEEK_MIN_AGE, FirstWeek,
    PastPerformance, PerformanceEvidence, PerformanceReason, PublishedVideo, Standing, first_week,
};
pub use performed::{
    LENGTH_TOLERANCE, MAX_TAKE_PROMPT, PerformedClip, PreflightOverride, TakePrompt,
    TakePromptError, TakeResult, TakeStretch, take_prompt_text,
};
pub use performed_cut::{PerformedPlace, PerformedSync, scene_at_narration};
pub use persona::{
    GenerationPresets, Persona, PersonaDetails, PersonaDraft, PersonaFieldError, PersonaId,
    PersonaRepository, VoiceFlag,
};
pub use persona_look::{
    LOOK_MAX_BYTES, LOOK_MAX_RATIO_TENTHS, LOOK_MAX_SIDE, LOOK_MIN_RATIO_TENTHS, LOOK_MIN_SIDE,
    LookAsset, LookAssetError, LookAssetKind, LookDescriptionError, LookDrawing, LookFaceMeasure,
    LookImage, LookImageError, LookSource, MAX_LOOK_DESCRIPTION, MAX_LOOK_PROMPT, PersonaLook,
    UnknownLookSource, look_description,
};
pub use piece_voice::{
    Dub, DubOrder, DubbedLine, NewVoice, PieceVoice, PieceVoiceId, VOICE_GAP, VOICE_MARGIN,
    VoiceChoice, VoiceOrder, VoicePart, VoiceTreatment, dub_part, dubbed_words, joined, masks_said,
    voice_parts, voice_spans, with_margin,
};
pub use plan::{
    Credits, PlanAccount, PlanConsentRequest, PlanGrant, PlanIdentity, PlanSession, PlanSignIn,
    SignInContext,
};
pub use pose_sheet::{
    FigureMeasure, MAX_POSES, Mouth, MouthFound, MouthPatch, OwnPose, OwnPoseError, POSE_SIZE,
    PoseDrawing, PoseKey, PosePicture, PosePictureId, PoseSheet, PoseSheetError, PoseSheetId,
    PoseSheetRepository, PoseShift, PoseSlot, PoseState, figure_words,
};
pub use post_insights::{
    Insights, InsightsReader, MEDIA_PAGES, MediaItem, MediaLookup, MediaPage, PostNumbers,
    PostReading, find_media, read_insights,
};
pub use posting::{
    CalendarProblem, MOST_POSTS_A_DAY, POSTING_LEAD, PostingOrder, YOUTUBE_UPLOADS_A_DAY,
    default_first_day, default_posting_hours, draft_slots, posting_slots, within_limit,
    youtube_starts, youtube_uploads_today,
};
pub use preflight::{
    BodyFraming, HALF_BODY_FACE, LookFace, MAX_FAST_FRAMES, MAX_OUT_OF_FRAME, MIN_PREFLIGHT_FACE,
    Preflight, PreflightCheck, PreflightOutcome, PreflightResult, preflight,
};
pub use product::{ConceptDrawing, ProductConcept, ad_images, may_draw_concept};
pub use product::{
    MAX_PRODUCT_IMAGES, PRODUCT_IMAGE_MAX_BYTES, PRODUCT_IMAGE_MAX_RATIO, PRODUCT_IMAGE_MAX_SIDE,
    PRODUCT_IMAGE_MIN_SIDE, PRODUCT_LOGO_MAX_RATIO, PRODUCT_LOGO_MIN_LONG_SIDE,
    PRODUCT_LOGO_MIN_SIDE, Product, ProductBrief, ProductDraft, ProductFieldError, ProductId,
    ProductImage, ProductImageError, ProductImageId, ProductImageKind, ProductInUse, ProductKind,
    ProductLogo, ProductOwnership, ProductPicture, ProductRepository, split_facts,
};
pub use product_sheet::{
    Alternative, AudienceSegment, CarriedSheet, Claim, ClaimError, ClaimId, ClaimKind, ClaimRecord,
    ClaimSource, ClaimState, Objection, ProductSheet, RestrictedCategory, SheetClaimError,
    SheetFieldError, SheetSource, SheetTaken, SheetText, WrittenClaim, WrittenSheet, WrittenSource,
};
pub use product_shot::{
    BackdropPaint, CardRecipe, ComposedPicture, DeviceOutline, SHADOW_BLUR, SHADOW_DROP,
    SHOT_SHORT_SIDE, ShotArea, ShotComposer, ShotError, ShotLayout, ShotRecipe, shot_frame,
    shot_room,
};
pub use production::{
    AnimatedScenes, HOOK_LENGTH, HookModel, NARRATION_CHARS_PER_SECOND, ProductionMode,
    TYPICAL_AD_SCENE, TYPICAL_OPENING_SCENE, TYPICAL_PRODUCT_SHOTS, TYPICAL_SCENE,
    UnknownHookModel, UnknownProductionMode, ad_scenes_on, typical_ad_scenes, typical_length,
    typical_scenes,
};
pub use profile::{ProfileId, ProfileRepository, UiLanguage, UnsupportedLanguage, UserProfile};
pub use project::{
    Project, ProjectColor, ProjectDetails, ProjectDraft, ProjectFieldError, ProjectId, ProjectList,
    ProjectRepository, ProjectState, UnknownProjectState, WorkOrigin, reorder_favorites,
};
pub use project_key::{Budgets, KeyPayer, ProjectBudget, ProjectKey, ProjectKeyRepository};
pub use provider_key::{
    ApiKey, ApiKeyError, BilledUse, KeyCheck, KeyCheckOutcome, KeyChecker, LimitReason, Provider,
    ProviderFailure, ProviderFailureKind, SecretStore, SecretStoreError, UnknownProvider,
};
pub use publication::{
    ChannelPoint, MetricsSnapshot, MetricsSyncOnStart, MetricsTotals, OwnerTotals, PostLink,
    PostLinkError, PostRetention, Publication, PublicationId, PublicationKind,
    PublicationRepository, STATS_BATCH, ScheduleReading, UnknownMetricsSync, VideoStatistics,
    VideoStats, channel_history, latest_of_each, sync_quota_units,
};
pub use reading::{
    MAX_SPEAKER_NAME, Passage, Person, Piece, ReadStretches, ReadText, ReadWord, Reading,
    ReadingPart, ReadingRepository, ReadingShots, ReadingState, Speaker,
};
pub use redaction::Redactor;
pub use reel::{
    Container, LIMIT_RECHECK, Mp4Layout, NextTry, PublishingLimit, REEL_FPS, REEL_MAX_BYTES,
    REEL_MAX_DURATION, REEL_MAX_WIDTH, REEL_MIN_DURATION, ReelFile, ReelSpecProblem, check_reel,
    format_cover_time, mp4_layout, parse_cover_time,
};
pub use reference_index::{
    INDEX_ADDRESS_MAX, INDEX_EXCERPT_MAX, INDEX_LABEL_MAX, INDEX_LEADS_PER_INDEX, INDEX_QUERY_MAX,
    INDEX_RECORDS_MAX, INDEX_TITLE_MAX, IndexKind, IndexQuery, IndexQueryError, IndexRecord,
    IndexSwitches, ReferenceIndex,
};
pub use reference_video::{
    Analysed, AnalysisLimit, EstimatedMeasures, MAX_QUOTED_WORDS, MAX_REFERENCE_VIDEOS, Moment,
    ReferenceInput, ReferenceVideo, ReferenceVideoDraft, ReferenceVideoError, ReferenceVideoId,
    ReferenceVideoRepository, VideoAnalysis, VideoMeasures, drop_long_quotes,
};
pub use relief::{
    CameraPath, GROUND_SHARE, GeoPoint, Ground, GroundArea, GroundGrid, MAP_LIMITS, MapCamera,
    MapCentre, MapColours, MapError, MapLimits, MapName, MapRise, MapRoute, NotAGrid, Pose,
    ReliefMap, SCENE_UNITS, Survey, UnseenPlaces, drawn_between, entry_id, frame_halves,
    scene_place, unseen_places,
};
pub use removal::{
    DeletedKind, DeletedWork, Discard, Disposal, PACKED_VIDEOS, PermanentReason, RemovalBlock,
    RemovalRepository, Trash, confirms_name,
};
pub use render::{
    CutFacts, Gate, GateLevel, LOUDNESS_GAIN_WARNING, LOUDNESS_TOLERANCE, MeasuredLoudness, Render,
    RenderId, RenderRepository, RenderedCredits, SILENCE, TRUE_PEAK_CEILING, cut_gates,
    output_gates, output_gates_with_card, warnings_from_json, warnings_json,
};
pub use repository::RepositoryError;
pub use research::{
    MarketData, MarketSample, Niche, NicheResearch, NicheResearchRepository, NicheScores,
    NicheSeedError, NicheSeeds, NicheStatistics, Score, UploadSample, rank,
};
pub use reuse::{
    ReuseShare, ReuseThreshold, SyntheticReason, reused_files, reused_models, synthetic_reasons,
};
pub use run_ahead::{
    AcceptedRisks, AccountToPost, ExportFacts, ExportHold, FOUND_APPROVED_MAX, FOUND_FIT_MIN,
    FileToExport, FileToRender, FoundMediaFacts, HaltReason, LAST_STAGES, MusicFacts,
    POSTING_NETWORKS, POSTING_STATEMENT, PostLeftOut, PostSettings, PostTo, PostingFacts,
    RISK_STATEMENT, ReelPost, RenderFacts, RenderHold, RunAhead, RunAheadChoices, RunAheadId,
    RunAheadRepository, RunAheadStep, RunFacts, RunHalt, RunMove, RunNext, RunPosting, RunState,
    RunStep, RunStepKind, SceneToMake, SeenHow, StepOutcome, ThumbnailFacts, Unseen, UnseenKind,
    UnseenThing, YouTubePost, found_to_approve, last_stages_from, may_approve_unseen,
};
pub use runner::{
    Holder, JOB_LEASE, JobHeldElsewhere, RUNNER_ALIVE, RUNNER_TICK, RunnerRole, RunnerSeen,
    UnknownRunnerRole, running_since,
};
pub use scene::{
    CameraField, CastDraft, CastKind, CastMember, CastRecord, CastSheet, ClipDraftOf, ComposeError,
    ComposedMarks, CustomError, MAX_CAMERA_CHARS, MAX_CAST, MAX_CAST_NAME_CHARS, MAX_PLACES,
    MAX_PROPS, MAX_SCENE_OBJECTS, MAX_SCENE_PROPS, MAX_SENTENCE_WORDS, NEIGHBOUR_LOOK_LEAD,
    NoPendingClip, NoPendingImage, NoScenes, NoSuchCastMember, NoSuchPlace, NoSuchScene, OtherShot,
    OtherText, PRODUCT_MOTION_RULE, PRODUCT_REFERENCE_RULE, PaidPictures, Place, PlaceDraft,
    PlaceRecord, PlanDraft, PlannedCompositions, PlannedMap, PortraitsUsed, ProductCheckError,
    ProductChecks, Scene, SceneCamera, SceneClip, SceneDraft, SceneFieldError, SceneImage,
    SceneObject, ScenePlan, ScenePlanId, ScenePlanRecord, ScenePlanRepository, ScenePrompt,
    SceneRecord, SceneSetting, Sentence, ThreeDError, moved_sentences, scene_image_prompt,
    sentences, sentences_at_every_stop, sentences_under,
};
pub use scene_chat::{
    Applied, CHAT_HISTORY_MESSAGES, ChatApplyError, ChatEntry, ChatOption, ChatOptionKind,
    ChatOutcome, ChatReply, ChatRequestError, ChatTarget, MAX_CHAT_REQUEST_CHARS, Proposal,
    ProposalError, SceneChatMessage, SceneChatMessageId, SceneChatRepository, Settled,
};
pub use scene_code::{
    AskFailed, CodeAnswer, CodeAuthor, CodeCall, CodeChange, CodeFault, CodeFinding, CodeFrame,
    CodeRequest, CodeWriting, DrawnCode, FaultSource, LeftCode, MAX_CORRECTIONS, MakerFailure,
    NotSaved, SceneCode, SceneMaker, SceneModels, SizedCall, SizedCalls, WritingEnd, WritingLeft,
    WritingLog, WritingStep, WritingStop, calls_left,
};
pub use scene_guide::{
    GUIDE_CHECK_INSTRUCTIONS, GUIDE_CHECK_SCHEMA, GUIDE_FINDINGS_MAX, GUIDE_PROMPT_LINE,
    GUIDE_REVIEW_INSTRUCTIONS, GUIDE_REVIEW_SCHEMA, GuideCheck, GuideLeftOut, GuideNote,
    GuideShotBrief, GuideShotSpan, SHOT_FIX_PROMPT, SceneGuide, ShapeNotDrawn, ShotFix,
    ShotFixRefused, ShotModel, VideoReferenceLimits, guide_change_task, guide_check_task,
    guide_correction_task, guide_fingerprint, guide_retry_task, guide_review_task, guide_shape,
    guide_shot_spans, json_object, prompt_with_guide, renderer_draws, shot_fix_instructions,
    shot_fix_prompt, shot_fixes,
};
pub use scene_kind::{
    ComposedClip, ComposedShot, FoundShot, KindChange, ProductPictures, SceneKind, SceneKindError,
};
pub use scene_plan_review::{
    ReadScene, SceneFinding, StandingReview, plan_review_schema, plan_reviews, read_plan_review,
};
pub use scene_plan_size::ScenePlanSize;
pub use schedule::{
    DateOrder, LocalTime, Rfc3339, SCHEDULE_GRACE, ScheduleProblem, Zone, check_publish_time,
    date_text, days_between, default_publish_time, local_time, parse_rfc3339, publish_time,
};
pub use script::{
    GeneratedScript, NoPendingScript, Script, ScriptFieldError, ScriptNote, ScriptNoteTooLong,
    ScriptRecord, ScriptRepository, ScriptText, UnsavedText,
};
pub use script_length::{LengthFit, TargetRange, spoken_length};
pub use script_lines::{
    LinedScript, breaks_after, lined_script, sentence_places, unlined_part, unlined_script,
};
pub use sharing::{
    CopyKind, Following, LibraryItem, LibraryKind, ShareableItem, Sharing, SharingRepository,
};
pub use shot_look::{
    BackdropDirection, BackdropId, DeviceKind, ProductLayout, ShotBackdrop, ShotBackdropDrawing,
    ShotColor, ShotLook, ShotPlacement,
};
pub use shown_picture::{
    CharacterPictures, MissingPicture, PictureShown, PosePictures, PoseStand, SceneTrack,
    SceneVoice, SheetNow, ShownKind, ShownLink, ShownPart, ShownPicture, ShownPictureId,
    ShownPictureRepository, newly_held, photographic_sheet, pictures_shown,
};
pub use soundtrack::{
    ComposedFrom, MAX_SOUNDTRACK_BYTES, SOUNDTRACK_NAME_LIMIT, Soundtrack, SoundtrackId,
    SoundtrackKept, SoundtrackRepository, soundtrack_name,
};
pub use source_link::{CreditLookup, LinkNetwork, LookupError, SourceLink};
pub use source_video::{
    CreditField, CreditFound, CreditOrigin, CreditText, LONGEST_SOURCE_RANGE, MAX_CREDIT_CHARS,
    MAX_LINK_CHARS, SHORTEST_SOURCE, SourceCredit, SourceFacts, SourceFile, SourceRange,
    SourceRefusal, SourceVideo, SourceVideoId, SourceVideoRepository, check_link_range,
};
pub use speech::{
    AlignedSpeech, Alignment, AlignmentRequest, ChangedSpeech, CharTiming, HeardSound, ReadSpeech,
    Speech, SpeechAligner, SpeechRequest, SpeechSynthesizer, SpeechTranscriber, Transcript,
    TranscriptionExtras, TranscriptionOffer, TranscriptionRequest, VoiceChangeRequest,
    VoiceChanger, VoiceIsolator, VoiceReader, align_heard, split_for_speech,
};
pub use stage::{Stage, StepKind};
pub use staging::{StagedUpload, StagingRepository};
pub use still_depth::StillDepth;
pub use style_use::{StyleInUse, StyleSwitches, VideoStyle, can_act};
pub use style_writing::{
    ChangedSentence, PendingChange, PendingText, SentenceFate, SuggestedSetting, SuggestedSettings,
    WrittenStyle,
};
pub use take_analysis::{
    ANALYSIS_CHUNK_FRAMES, AnalysisPart, BLENDSHAPE_NAMES, DEPTH_FAR_PERMILLE, DEPTH_NEAR_PERMILLE,
    DepthEstimator, DepthHistogram, DepthMap, DepthRange, DepthScale, Device, EDGE_MARGIN,
    FACE_FILE_VERSION, FACE_LANDMARKS, FaceFileError, FaceFrame, FaceLandmarks, FaceMeasures,
    FaceMesh, FaceObservation, FaceSource, FaceTracker, MASK_BACKGROUND, MASK_FACE_SKIN,
    MAX_FACE_SPEED, MAX_HEAD_TURN_DEGREES, MAX_MASK_CHANGE, MIN_FACE_HEIGHT, ModelFile, ModelInfo,
    PersonMask, PersonSegmenter, REGION_COUNT_EVERY, Region, RgbFrame, TakeAnalysis, TakeChecks,
    TakeMode, VisionError, VisionModels, analysis_fps, distinct_faces, take_frame_time,
    take_frames,
};
pub use take_model::{
    DEFAULT_TAKE_CAP, MIN_TAKE_CAP, StagedFile, TEST_TAKE_LENGTH, TakeDone, TakeGenerator,
    TakeInput, TakeModel, TakeRequest, TakeSpend, TakeStatus, TakeStep, TakeTier, VideoLimitBreach,
    VideoLimits, take_model_of,
};
pub use template::{
    MissingValue, RenderedPrompt, TemplateBody, TemplateField, TemplateFieldError, TemplateKind,
    TemplateProblem, TemplateRepository, TemplateSource, TemplateValues, TemplateVariable,
    TemplateVersion, TemplateVersionId, UnknownTemplateKind, template_in_use,
};
pub use text::{
    GeneratedText, Stop, TextEffort, TextFormat, TextGenerator, TextImage, TextModel, TextRequest,
    TokenUsage,
};
pub use text_choice::{
    NarrationModel, ResearchProvider, TextProvider, TranscriptionProvider, VideoAnalysisProvider,
};
pub use theme::{
    DEFAULT_LONG_CAP, DEFAULT_SHORT_CAP, Reason, SpendCap, Theme, ThemeFieldError, ThemeId,
    ThemeIdea, ThemeNotSuggested, ThemeRanking, ThemeRecord, ThemeRepository, ThemeStatus,
    UnknownSpendCap, UnknownThemeStatus, VideoProject, VideoProjectId, default_spend_cap,
    rank_themes,
};
pub use three_d::{
    DrawFinish, DrawnPlate, HitGrid, ImportedModel, MAX_CUES, MAX_MAP_SUBJECT, MODEL_LIMITS,
    MODEL_PITCH, Make, ModelAction, ModelDeclaration, ModelError, ModelFacts, ModelFormat,
    ModelLabel, ModelLight, ModelLimits, ModelLook, ModelShot, NameTrack, NamesAsk, NotDrawn,
    NotDrawnWhy, NotModelHits, Plate, PlateAsk, PlateOf, SCRIPT_CONTRACT, StoredThreeDScene,
    THREE_D_FORMAT, THREE_D_FPS, ThreeDClip, ThreeDCredit, ThreeDScene, ThreeDState, ThreeDWants,
    WrittenScene, drawn_frames, name_tracks,
};
pub use thumbnail::{
    BackgroundSource, DrawnBackground, MAX_THUMBNAIL_BYTES, MAX_THUMBNAIL_TEXT, THUMBNAIL_HEIGHT,
    THUMBNAIL_WIDTH, TextPlacement, Thumbnail, ThumbnailBackground, ThumbnailDesign,
    ThumbnailFieldError, ThumbnailLook, ThumbnailRepository, UnknownBackgroundSource,
    UnknownTextPlacement, UnknownThumbnailLook, thumbnail_text,
};
pub use tiktok::{
    ChunkPlan, ChunkPlanError, DraftRoom, TIKTOK_CHUNK, TIKTOK_DRAFT_WINDOW, TIKTOK_FPS,
    TIKTOK_MAX_BYTES, TIKTOK_MAX_CHUNK, TIKTOK_MAX_CHUNKS, TIKTOK_MAX_DURATION,
    TIKTOK_MAX_LAST_CHUNK, TIKTOK_MIN_CHUNK, TIKTOK_PENDING_DRAFTS, TIKTOK_SIDE, TikTokFile,
    TikTokSpecProblem, VideoContainer, check_tiktok, draft_room, video_container,
};
pub use timeline::{
    AudioItem, CaptionSpan, CutBasis, FPS, Picture, SavedAudioItem, SavedTimeline, SavedVideoItem,
    Timeline, TimelineRepository, VideoItem, VideoSource, frame_at, frame_time, min_length,
    nearest_frame, snap, timecode,
};
pub use touches::{
    ChannelMarkRepository, CutTracks, END_CARD_TIME, OPENING_LINE_START, OpeningLine, ShownCaption,
    TouchChoice, Touches, covered, opening_text,
};
pub use tour::{TourId, TourProgress, TourProgressRepository, TourState};
pub use transition::{PlayedTransition, Transition, TransitionKind, UnknownTransition};
pub use typed_text::{
    BriefWord, CardLine, DossierText, PlacementText, PostText, Said, SceneText, ThumbnailText,
    TypedText,
};
pub use update::{
    DownloadError, InstallerRunner, InstallerStore, InvalidVersion, PreRelease, Release,
    ReleaseAsset, ReleaseFeed, UpdateCheckError, Version, checksum_for, installer_name,
    installer_version, is_sha256,
};
pub use upload::{
    InvalidUploadTransition, NetworkPost, ScheduleChange, ScheduleOutcome, ThumbnailOutcome,
    UPLOAD_CHUNK, UPLOAD_CHUNK_UNIT, Upload, UploadError, UploadErrorKind, UploadFailure,
    UploadOutcome, UploadRun, UploadStatus, UploadedVideo, VideoState, VideoUpload, VideoUploader,
};
pub use variety::{
    LookBack, Opening, Repeated, SceneKindCounts, Variety, VarietyAspect, VarietyThreshold,
    VideoTraits,
};
pub use video_analyst::{
    AnalysisAnswer, AnalysisRequest, AnalysisSource, AnalysisTurns, Excerpt, ProviderFile,
    ProviderFileRepository, StagedSource, Staging, UnfollowedTurns, VideoAnalyst, VideoFile,
};
pub use video_models::{Checker, InvalidChecker, TextModelRef, VideoModels};
pub use video_reader::{
    Crop, FramesRead, LocalVideo, ReadFrame, VideoReadError, VideoReader, WAV_BYTES_PER_SECOND,
};
pub use visual_style::{LearnedLook, StyleChoice, VideoLook, VisualStyle};
pub use voice::{InvalidVoiceRef, Voice, VoiceCategory, VoiceLibrary, VoicePreviews, VoiceRef};
pub use voice_sample::{
    InvalidSampleText, SampleSource, SampleText, VoiceSampleStore, VoiceSampleStoreError,
};
pub use web_research::{PageRead, ResearchLimits, ResearchNotes, ResearchRequest, WebResearcher};
pub use word_list::{
    LIST_WORD_LIMIT, WORD_LIST_LIMIT, WordList, WordListRepository, listed_words, mask_text,
};
pub use world::{
    Look, MAX_OBJECTS, MAX_PICKED, MAX_PICKED_PLACES, PictureOrigin, PictureProvenance,
    ReferencePicture, ReferencePictureId, WorldFiles, WorldItem, WorldItemDetails, WorldItemDraft,
    WorldItemFieldError, WorldItemId, WorldItemUse, WorldKind, WorldPick, WorldRepository,
    same_name,
};
pub use youtube_link::YouTubeVideo;
pub use youtube_policy::{
    Forgotten, KEEP_AT_MOST, PRIVACY_POLICY_VERSION, PrivacyConsent, REFRESH_AFTER, UPKEEP_EVERY,
    YouTubeDataStore, YouTubeRetention, authorization_current, confirmed_at, keep_since,
};
