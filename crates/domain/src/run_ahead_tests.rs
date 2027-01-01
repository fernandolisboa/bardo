use super::*;
use crate::{Mark, Provider};

/// Every step there is, each reached from the one before it: a new one
/// does not compile until it is listed here.
fn every_step() -> Vec<StepKind> {
    use StepKind::*;
    let after = |step: StepKind| match step {
        ReviewDossier(_) => Some(CutHighlight),
        CutHighlight => Some(ConfirmBrief),
        ConfirmBrief => Some(DecideClaims(1)),
        DecideClaims(_) => Some(CompleteBrief),
        CompleteBrief => Some(WriteScript),
        WriteScript => Some(ReviewScript),
        ReviewScript => Some(RewriteScript),
        RewriteScript => Some(RecordNarration),
        RecordNarration => Some(RecordAgain),
        RecordAgain => Some(FixTakes(1)),
        FixTakes(_) => Some(PlanScenes),
        PlanScenes => Some(PlaceScenes),
        PlaceScenes => Some(PlanAgain),
        PlanAgain => Some(WriteCustomScenes(1)),
        WriteCustomScenes(_) => Some(CheckWords(1)),
        CheckWords(_) => Some(FilmScenes(1)),
        FilmScenes(_) => Some(SetUpThreeD(1)),
        SetUpThreeD(_) => Some(DrawThreeD(1)),
        DrawThreeD(_) => Some(ReviewImages(1)),
        ReviewImages(_) => Some(DrawImages(1)),
        DrawImages(_) => Some(ReviewClips(1)),
        ReviewClips(_) => Some(AnimateClips(1)),
        AnimateClips(_) => Some(BuildCut),
        BuildCut => Some(Render),
        Render => Some(RenderAgain),
        RenderAgain => Some(ResumeRender),
        ResumeRender => Some(Export),
        Export => Some(ExportAgain),
        ExportAgain => Some(ExportRest),
        ExportRest => Some(ResumeExport),
        ResumeExport => Some(Post),
        Post => None,
    };
    std::iter::successors(Some(ReviewDossier(1)), |step| after(*step)).collect()
}

fn at(stage: Stage, step: StepKind) -> RunFacts {
    RunFacts::at(RunNext::Do { stage, step })
}

fn write() -> RunFacts {
    at(Stage::Script, StepKind::WriteScript)
}

fn scene(plan: ScenePlanId, index: usize) -> SceneToMake {
    SceneToMake { plan, index }
}

fn file(cut: &str) -> FileToRender {
    FileToRender {
        account: NetworkAccountId::new(),
        cut: cut.into(),
    }
}

/// A step it took for what `step` is for, which its job did.
fn did(step: &RunStep) -> (RunAheadStep, StepOutcome) {
    let (mut taken, outcome) = took(step.kind(), StepOutcome::Done);
    taken.things = step.things();
    (taken, outcome)
}

fn took(kind: RunStepKind, outcome: StepOutcome) -> (RunAheadStep, StepOutcome) {
    let step = RunAheadStep {
        kind,
        things: String::new(),
        job: Some(JobId::new()),
        at: SystemTime::UNIX_EPOCH,
        settled: false,
    };
    (step, outcome)
}

fn halted(reason: HaltReason, step: RunStepKind) -> RunMove {
    RunMove::Halt(RunHalt::at(reason, step))
}

#[test]
fn every_step_is_taken_or_left_to_the_user() {
    let choices = RunAheadChoices::default();
    let steps = every_step();
    assert_eq!(steps.len(), 32);
    for step in steps {
        let mut facts = at(Stage::Script, step);
        let own = DossierEntryId::new();
        facts.own_waiting = vec![own];
        let scene = scene(ScenePlanId::new(), 3);
        facts.to_write = vec![scene];
        facts.to_film = vec![scene];
        facts.to_draw_in_3d = vec![scene];
        facts.to_draw = vec![scene];
        facts.to_animate = vec![scene];
        let clip = GenerationId::new();
        facts.own_clips = vec![clip];
        let file = file("one cut");
        facts.render.files = vec![file.clone()];
        let export = FileToExport {
            network: Network::X,
            made_of: "one post".into(),
        };
        facts.export.files = vec![export.clone()];
        let expected = match step {
            StepKind::ReviewDossier(_) => RunMove::Take(RunStep::ConfirmEntries(vec![own])),
            StepKind::WriteScript => RunMove::Take(RunStep::WriteScript),
            StepKind::RecordNarration => RunMove::Take(RunStep::RecordNarration),
            StepKind::PlanScenes => RunMove::Take(RunStep::PlanScenes),
            StepKind::PlaceScenes => RunMove::Take(RunStep::PlaceScenes),
            StepKind::WriteCustomScenes(_) => {
                RunMove::Take(RunStep::WriteCustomScenes(vec![scene]))
            }
            StepKind::FilmScenes(_) => RunMove::Take(RunStep::FilmScenes(vec![scene])),
            StepKind::DrawThreeD(_) => RunMove::Take(RunStep::DrawThreeD(vec![scene])),
            StepKind::DrawImages(_) => RunMove::Take(RunStep::DrawImages(vec![scene])),
            StepKind::ReviewClips(_) => RunMove::Take(RunStep::AcceptClips(vec![clip])),
            StepKind::AnimateClips(_) => RunMove::Take(RunStep::AnimateClips(vec![scene])),
            StepKind::Render | StepKind::RenderAgain | StepKind::ResumeRender => {
                RunMove::Take(RunStep::Render(vec![file]))
            }
            StepKind::Export
            | StepKind::ExportAgain
            | StepKind::ExportRest
            | StepKind::ResumeExport => RunMove::Take(RunStep::Export(vec![export])),
            StepKind::Post => RunMove::Reached,
            step => RunMove::Halt(RunHalt::new(HaltReason::Yours { step })),
        };
        assert_eq!(choices.decide(&facts), expected, "{step:?}");
    }
}

#[test]
fn it_goes_through_its_last_stage_and_no_further() {
    let through = |last| RunAheadChoices {
        last,
        ..RunAheadChoices::default()
    };
    assert_eq!(
        through(Stage::Script).decide(&at(Stage::Narration, StepKind::RecordNarration)),
        RunMove::Reached
    );
    assert_eq!(through(Stage::Dossier).decide(&write()), RunMove::Reached);
    // What the form asked for before the script still comes first.
    let researching = RunAheadChoices {
        research: true,
        ..through(Stage::Dossier)
    };
    assert_eq!(
        researching.decide(&write()),
        RunMove::Take(RunStep::Research)
    );
}

#[test]
fn the_last_stages_offered_start_at_the_next_step() {
    use Stage::*;
    let from_script = [Script, Narration, Scenes, Clips, Render, Publish];
    assert_eq!(last_stages_from(Script, false), from_script);
    assert_eq!(last_stages_from(Dossier, false), from_script);
    // What comes before the script.
    assert_eq!(last_stages_from(Script, true), LAST_STAGES);
    assert_eq!(last_stages_from(Dossier, true), LAST_STAGES);
    assert_eq!(
        last_stages_from(Narration, true),
        [Narration, Scenes, Clips, Render, Publish]
    );
    assert_eq!(last_stages_from(Clips, true), [Clips, Render, Publish]);
    // The cut is built by itself: nothing stops at it.
    assert_eq!(last_stages_from(Edit, true), [Render, Publish]);
    assert_eq!(last_stages_from(Render, true), [Render, Publish]);
    assert_eq!(last_stages_from(Publish, true), [Publish]);
}

#[test]
fn research_then_the_bible_then_the_script_each_once() {
    let choices = RunAheadChoices {
        research: true,
        bible: true,
        ..RunAheadChoices::default()
    };
    let mut facts = write();
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::Research));
    facts
        .taken
        .push(took(RunStepKind::Research, StepOutcome::Done));
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::StoryBible));
    facts
        .taken
        .push(took(RunStepKind::StoryBible, StepOutcome::Done));
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WriteScript));

    // A research that failed is not paid for again on Continue.
    let mut failed = took(RunStepKind::Research, StepOutcome::Failed);
    failed.0.settled = true;
    facts.taken = vec![failed];
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::StoryBible));
}

/// The choices of a run ahead that uses found media.
fn with_found_media() -> RunAheadChoices {
    RunAheadChoices {
        research: true,
        found_media: true,
        ..RunAheadChoices::default()
    }
}

#[test]
fn found_media_is_searched_reviewed_and_approved_between_the_research_and_the_script() {
    let choices = with_found_media();
    let mut facts = write();
    facts.found.can_search = true;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::Research));
    facts
        .taken
        .push(took(RunStepKind::Research, StepOutcome::Done));
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::SearchMedia));
    facts
        .taken
        .push(took(RunStepKind::SearchMedia, StepOutcome::Done));
    let (first, second) = (CandidateId::new(), CandidateId::new());
    facts.found.to_review = vec![first, second];
    let review = RunStep::ReviewMedia(vec![first, second]);
    assert_eq!(choices.decide(&facts), RunMove::Take(review.clone()));
    // One its review could not read is not paid for again.
    facts.taken.push(did(&review));
    facts.found.to_review = vec![second];
    facts.found.to_approve = vec![first];
    let approve = RunStep::ApproveMedia(vec![first]);
    assert_eq!(choices.decide(&facts), RunMove::Take(approve.clone()));
    facts.taken.push(did(&approve));
    facts.found.to_approve.clear();
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WriteScript));
    // With the dossier as its last stage it still ends with the files.
    let dossier = RunAheadChoices {
        last: Stage::Dossier,
        ..choices
    };
    assert_eq!(dossier.decide(&facts), RunMove::Reached);
    facts.found.to_approve = vec![second];
    assert_eq!(
        dossier.decide(&facts),
        RunMove::Take(RunStep::ApproveMedia(vec![second]))
    );
}

#[test]
fn without_the_choice_or_somewhere_to_search_no_found_media_is_touched() {
    let mut facts = write();
    facts.taken = vec![took(RunStepKind::Research, StepOutcome::Done)];
    // No terms, or no bank on.
    assert_eq!(
        with_found_media().decide(&facts),
        RunMove::Take(RunStep::WriteScript)
    );
    facts.found = FoundMediaFacts {
        can_search: true,
        to_review: vec![CandidateId::new()],
        to_approve: vec![CandidateId::new()],
    };
    for choices in [
        RunAheadChoices {
            found_media: false,
            ..with_found_media()
        },
        RunAheadChoices {
            research: false,
            ..with_found_media()
        },
    ] {
        assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WriteScript));
    }
}

#[test]
fn a_search_or_a_review_that_failed_is_never_taken_again() {
    let choices = with_found_media();
    let mut facts = write();
    facts.found.can_search = true;
    facts.found.to_review = vec![CandidateId::new()];
    facts.taken = vec![
        took(RunStepKind::Research, StepOutcome::Done),
        took(RunStepKind::SearchMedia, StepOutcome::Done),
        took(RunStepKind::ReviewMedia, StepOutcome::Failed),
    ];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::JobFailed, RunStepKind::ReviewMedia)
    );
    facts.taken[2].0.settled = true;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WriteScript));
}

/// A candidate that passes, reviewed with `fit`.
fn passing(fit: u8) -> MediaCandidate {
    let mut candidate = crate::media_bank::tests::waiting();
    candidate.review = Some(crate::media_bank::tests::reviewed(&[], fit));
    candidate
}

#[test]
fn only_a_candidate_reviewed_unwarned_offered_and_fit_enough_is_approved_unseen() {
    let passes = |candidate: &MediaCandidate| may_approve_unseen(candidate, false);
    assert!(passes(&passing(FOUND_FIT_MIN)));
    assert!(passes(&passing(100)));
    assert!(!passes(&passing(FOUND_FIT_MIN - 1)));

    let mut unread = passing(100);
    unread.review = None;
    assert!(!passes(&unread));

    for warning in crate::Warning::OF_THE_REVIEW {
        let mut warned = passing(100);
        warned.review = Some(crate::media_bank::tests::reviewed(&[warning], 100));
        assert!(!passes(&warned), "{warning}");
    }
    let mut restricted = passing(100);
    restricted.restrictions = vec!["personality rights".into()];
    assert!(!passes(&restricted));

    for licence in crate::LicenceCode::ALL {
        for share_alike in [false, true] {
            let mut other = passing(100);
            other.licence = licence;
            assert_eq!(
                may_approve_unseen(&other, share_alike),
                licence.offered(share_alike),
                "{licence:?}"
            );
        }
    }
    // What the user decided on stays as they left it.
    for state in [CandidateState::Rejected, CandidateState::Approved] {
        let mut decided = passing(100);
        decided.state = state;
        assert!(!passes(&decided));
    }
}

#[test]
fn the_best_fits_are_approved_thirty_at_most() {
    let mut pool: Vec<MediaCandidate> = (0..40).map(|n| passing(60 + n)).collect();
    let picked = found_to_approve(&pool, false, usize::MAX);
    assert_eq!(picked.len(), FOUND_APPROVED_MAX);
    assert_eq!(picked[0], pool[39].id);
    assert_eq!(picked[29], pool[10].id);
    assert_eq!(
        found_to_approve(&pool, false, 2),
        [pool[39].id, pool[38].id]
    );
    assert!(found_to_approve(&pool, false, 0).is_empty());
    // Among equals, the first found.
    pool.iter_mut().for_each(|candidate| {
        candidate.review = Some(crate::media_bank::tests::reviewed(&[], 80));
    });
    assert_eq!(found_to_approve(&pool, false, 1), [pool[0].id]);
}

#[test]
fn it_waits_while_a_job_of_the_video_runs() {
    let choices = RunAheadChoices::default();
    let mut facts = write();
    facts.busy = true;
    assert_eq!(choices.decide(&facts), RunMove::Wait);
    facts.busy = false;
    facts.next = RunNext::Working;
    assert_eq!(choices.decide(&facts), RunMove::Wait);
}

#[test]
fn a_step_that_failed_or_was_cancelled_halts_it_even_beside_another_job() {
    let choices = RunAheadChoices::default();
    let step = RunStepKind::WriteScript;
    let mut facts = write();
    facts.busy = true;
    facts.taken = vec![took(step, StepOutcome::Failed)];
    assert_eq!(choices.decide(&facts), halted(HaltReason::JobFailed, step));
    facts.taken = vec![took(step, StepOutcome::Cancelled)];
    assert_eq!(choices.decide(&facts), halted(HaltReason::Stopped, step));
    // Continue settled it: it is history.
    facts.taken[0].0.settled = true;
    facts.busy = false;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WriteScript));
}

#[test]
fn a_step_cancelled_before_it_ran_is_still_to_take() {
    let choices = RunAheadChoices {
        research: true,
        marks: Marks::of(&[Mark::Fact]),
        ..RunAheadChoices::default()
    };
    let mut facts = write();
    facts.taken = vec![took(RunStepKind::Research, StepOutcome::NotStarted)];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::Stopped, RunStepKind::Research)
    );
    facts.taken[0].0.settled = true;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::Research));
    // One that ran and was cancelled may have been paid for.
    facts.taken[0].1 = StepOutcome::Cancelled;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WriteScript));
}

#[test]
fn the_same_step_for_the_same_things_is_not_taken_twice() {
    let choices = RunAheadChoices::default();
    let mut facts = write();
    facts.taken = vec![took(RunStepKind::WriteScript, StepOutcome::Done)];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::WriteScript)
    );

    let (one, other) = (DossierEntryId::new(), DossierEntryId::new());
    let mut facts = at(Stage::Dossier, StepKind::ReviewDossier(1));
    facts.own_waiting = vec![one];
    let mut confirmed = took(RunStepKind::ConfirmEntries, StepOutcome::Done);
    confirmed.0.things = RunStep::ConfirmEntries(vec![one]).things();
    facts.taken = vec![confirmed];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::ConfirmEntries)
    );
    // Other entries are other things.
    facts.own_waiting = vec![other];
    assert_eq!(
        choices.decide(&facts),
        RunMove::Take(RunStep::ConfirmEntries(vec![other]))
    );
}

#[test]
fn entries_the_user_left_waiting_are_the_users() {
    let choices = RunAheadChoices::default();
    let step = StepKind::ReviewDossier(2);
    let mut facts = at(Stage::Dossier, step);
    facts.own_waiting = vec![DossierEntryId::new()];
    facts.others_waiting = 1;
    assert_eq!(
        choices.decide(&facts),
        RunMove::Halt(RunHalt::new(HaltReason::Yours { step }))
    );
}

#[test]
fn a_flagged_script_it_wrote_halts_it_unless_the_user_said_otherwise() {
    let choices = RunAheadChoices {
        last: Stage::Script,
        ..RunAheadChoices::default()
    };
    let mut facts = at(Stage::Narration, StepKind::RecordNarration);
    facts.flags = 2;
    // Not its own script.
    assert_eq!(choices.decide(&facts), RunMove::Reached);
    facts.taken = vec![took(RunStepKind::WriteScript, StepOutcome::Done)];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::Flags { open: 2 }, RunStepKind::WriteScript)
    );
    let going_on = RunAheadChoices {
        halt_on_flags: false,
        ..choices
    };
    assert_eq!(going_on.decide(&facts), RunMove::Reached);
    // Continued past the flags.
    facts.taken[0].0.settled = true;
    assert_eq!(choices.decide(&facts), RunMove::Reached);
}

#[test]
fn a_video_gone_or_posted_ends_it_for_good() {
    let choices = RunAheadChoices::default();
    let gone = RunMove::Halt(RunHalt::new(HaltReason::Gone));
    let mut facts = write();
    facts.gone = true;
    assert_eq!(choices.decide(&facts), gone);
    facts.gone = false;
    facts.next = RunNext::Posted;
    assert_eq!(choices.decide(&facts), gone);
    assert!(!RunHalt::new(HaltReason::Gone).can_continue());
}

fn run(state: RunState) -> RunAhead {
    RunAhead {
        id: RunAheadId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        channel: None,
        owner_project: None,
        choices: RunAheadChoices::default(),
        accepted: AcceptedRisks {
            at: SystemTime::UNIX_EPOCH,
            statement: RISK_STATEMENT,
        },
        state,
        left_out: Vec::new(),
        posting: None,
        started_at: SystemTime::UNIX_EPOCH,
        continued_at: None,
        ended_at: None,
        closed: false,
    }
}

#[test]
fn continue_settles_what_the_user_saw_and_nothing_else() {
    let stopped = run(RunState::Halted(RunHalt::new(HaltReason::Stopped)));
    let flagged = run(RunState::Halted(RunHalt::new(HaltReason::Flags {
        open: 1,
    })));
    let (step, _) = took(RunStepKind::WriteScript, StepOutcome::Done);
    // Stopped while it wrote: its flags were never shown.
    assert!(!stopped.settles(&step, StepOutcome::Done));
    assert!(flagged.settles(&step, StepOutcome::Done));
    assert!(stopped.settles(&step, StepOutcome::Failed));
    assert!(!stopped.settles(&step, StepOutcome::Working));
}

#[test]
fn every_halt_reads_back_as_it_was_kept() {
    let mut reasons = vec![
        HaltReason::SpendCap,
        HaltReason::Budget {
            provider: KeyOf(Provider::Claude),
        },
        HaltReason::NoPrice {
            provider: KeyOf(Provider::OpenAi),
            model: "gpt".into(),
        },
        HaltReason::MissingKey {
            provider: KeyOf(Provider::Claude),
        },
        HaltReason::CheckerNoKey {
            provider: KeyOf(Provider::OpenAi),
        },
        HaltReason::CheckerGone {
            provider: KeyOf(Provider::Gemini),
        },
        HaltReason::Flags { open: 3 },
        HaltReason::JobFailed,
        HaltReason::Stopped,
        HaltReason::NoStepTwice,
        HaltReason::WorldPictures,
        HaltReason::DraftsLost { drafts: 2 },
        HaltReason::RenderHeld {
            by: RenderHold::MissingMedia { clips: 3 },
        },
        HaltReason::RenderHeld {
            by: RenderHold::EveryFile,
        },
        HaltReason::RenderHeld {
            by: RenderHold::ProductUnchecked,
        },
        HaltReason::RenderHeld {
            by: RenderHold::EndCard,
        },
        HaltReason::RenderHeld {
            by: RenderHold::ToCompose,
        },
        HaltReason::ExportHeld {
            by: ExportHold::AdReview,
        },
        HaltReason::ExportHeld {
            by: ExportHold::NoText {
                networks: vec![Network::X],
            },
        },
        HaltReason::ExportHeld {
            by: ExportHold::Texts {
                networks: vec![Network::TikTok, Network::Kick],
            },
        },
        HaltReason::ExportHeld {
            by: ExportHold::Credits {
                networks: vec![Network::YouTube],
            },
        },
        HaltReason::PostHeld {
            left_out: vec![left(Network::TikTok, "specs")],
        },
        HaltReason::NotStarted,
        HaltReason::Gone,
    ];
    reasons.extend(
        every_step()
            .into_iter()
            .map(|step| HaltReason::Yours { step }),
    );
    for reason in reasons {
        for halt in [
            RunHalt::new(reason.clone()),
            RunHalt::at(reason, RunStepKind::Research),
        ] {
            let state = RunState::Halted(halt);
            let (code, json) = state.stored();
            assert_eq!(RunState::restore(code, json.as_deref()), state);
        }
    }
    // One a newer Bardo kept goes on only when asked.
    assert_eq!(
        RunState::restore("halted", Some(r#"{"why":"tomorrow"}"#)),
        RunState::Halted(RunHalt::new(HaltReason::Stopped))
    );
}

#[test]
fn choices_read_back_and_what_is_missing_reads_as_a_first_run_ahead() {
    let choices = RunAheadChoices {
        last: Stage::Dossier,
        research: true,
        depth: ResearchDepth::Quick,
        bible: true,
        found_media: true,
        marks: Marks::of(&[crate::Mark::Fact, crate::Mark::Fiction]),
        halt_on_flags: false,
        finals: true,
        music: false,
        thumbnail: false,
        posting: PostSettings {
            youtube: YouTubePost {
                visibility: Some(Visibility::Unlisted),
                at: Some(SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_123)),
                made_for_kids: true,
                thumbnail: false,
            },
            reel: ReelPost {
                at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000)),
                feed: false,
                cover: Duration::from_millis(1500),
            },
        },
    };
    assert_eq!(RunAheadChoices::from_json(&choices.to_json()), choices);
    assert_eq!(RunAheadChoices::from_json("{}"), RunAheadChoices::default());
    // A stage nothing stops at.
    assert_eq!(
        RunAheadChoices::from_json(r#"{"last":"edit"}"#).last,
        Stage::Render
    );
}

#[test]
fn a_scene_is_drawn_or_animated_once() {
    let choices = RunAheadChoices::default();
    let plan = ScenePlanId::new();
    let scenes = vec![scene(plan, 0), scene(plan, 12)];
    for (stage, step, made) in [
        (
            Stage::Scenes,
            StepKind::DrawImages(1),
            RunStep::DrawImages(scenes.clone()),
        ),
        (
            Stage::Clips,
            StepKind::AnimateClips(1),
            RunStep::AnimateClips(scenes.clone()),
        ),
    ] {
        let mut facts = at(stage, step);
        // One of the two is still missing after its job: another step in
        // between changes nothing.
        facts.to_draw = vec![scene(plan, 12)];
        facts.to_animate = facts.to_draw.clone();
        facts.taken = vec![
            did(&made),
            did(&RunStep::AcceptClips(vec![GenerationId::new()])),
        ];
        assert_eq!(
            choices.decide(&facts),
            halted(HaltReason::NoStepTwice, made.kind())
        );
        // Its number is no part of another's.
        facts.to_draw = vec![scene(plan, 1)];
        facts.to_animate = facts.to_draw.clone();
        assert!(matches!(choices.decide(&facts), RunMove::Take(_)));
        // Another plan's scene is another scene.
        facts.to_draw = vec![scene(ScenePlanId::new(), 12)];
        facts.to_animate = facts.to_draw.clone();
        assert!(matches!(choices.decide(&facts), RunMove::Take(_)));
        // Found by its job alone, it may have been for any scene.
        facts.taken[0].0.things = String::new();
        assert_eq!(
            choices.decide(&facts),
            halted(HaltReason::NoStepTwice, made.kind())
        );
        facts.taken[0].0.settled = true;
        assert!(matches!(choices.decide(&facts), RunMove::Take(_)));
    }
}

#[test]
fn a_custom_scene_is_written_once_and_filmed_again_once() {
    let choices = RunAheadChoices::default();
    let scenes = vec![scene(ScenePlanId::new(), 2)];
    for (step, made) in [
        (
            StepKind::WriteCustomScenes(1),
            RunStep::WriteCustomScenes(scenes.clone()),
        ),
        (StepKind::FilmScenes(1), RunStep::FilmScenes(scenes.clone())),
    ] {
        let mut facts = at(Stage::Scenes, step);
        facts.to_write = scenes.clone();
        facts.to_film = scenes.clone();
        assert_eq!(choices.decide(&facts), RunMove::Take(made.clone()));
        facts.taken = vec![did(&made)];
        assert_eq!(
            choices.decide(&facts),
            halted(HaltReason::NoStepTwice, made.kind())
        );
    }
}

#[test]
fn clips_that_waited_for_the_user_are_the_users() {
    let choices = RunAheadChoices::default();
    let step = StepKind::ReviewClips(2);
    let yours = RunMove::Halt(RunHalt::new(HaltReason::Yours { step }));
    let mut facts = at(Stage::Clips, step);
    facts.others_clips = 1;
    assert_eq!(choices.decide(&facts), yours);
    facts.own_clips = vec![GenerationId::new()];
    assert_eq!(choices.decide(&facts), yours);
}

#[test]
fn scenes_that_wait_for_something_of_the_users_halt_it() {
    let choices = RunAheadChoices::default();
    // A custom scene that stopped is not among those to write (#741): only
    // the user goes on with it.
    for (stage, step) in [
        (Stage::Clips, StepKind::AnimateClips(1)),
        (Stage::Scenes, StepKind::WriteCustomScenes(1)),
        (Stage::Scenes, StepKind::CheckWords(1)),
        (Stage::Scenes, StepKind::FilmScenes(1)),
    ] {
        assert_eq!(
            choices.decide(&at(stage, step)),
            RunMove::Halt(RunHalt::new(HaltReason::Yours { step })),
            "{step:?}"
        );
    }
}

#[test]
fn the_drafts_it_accepted_are_finished_only_when_asked() {
    let stopping = RunAheadChoices {
        last: Stage::Clips,
        ..RunAheadChoices::default()
    };
    let carrying_on = RunAheadChoices {
        finals: true,
        ..stopping
    };
    let (draft, lost) = (GenerationId::new(), GenerationId::new());
    let mut facts = at(Stage::Edit, StepKind::BuildCut);
    facts.drafts = vec![draft];
    facts.lost_drafts = vec![lost];
    assert_eq!(stopping.decide(&facts), RunMove::Reached);
    let finals = RunStep::MakeFinals(vec![draft]);
    assert_eq!(carrying_on.decide(&facts), RunMove::Take(finals.clone()));
    // Not before every scene has its clip.
    let plan = ScenePlanId::new();
    facts.next = RunNext::Do {
        stage: Stage::Clips,
        step: StepKind::AnimateClips(1),
    };
    facts.to_animate = vec![scene(plan, 0)];
    assert_eq!(
        carrying_on.decide(&facts),
        RunMove::Take(RunStep::AnimateClips(vec![scene(plan, 0)]))
    );

    facts.next = RunNext::Do {
        stage: Stage::Edit,
        step: StepKind::BuildCut,
    };
    facts.taken = vec![did(&finals)];
    assert_eq!(
        carrying_on.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::MakeFinals)
    );
    // One its model no longer finishes is said once.
    facts.drafts.clear();
    assert_eq!(
        carrying_on.decide(&facts),
        halted(
            HaltReason::DraftsLost { drafts: 1 },
            RunStepKind::MakeFinals
        )
    );
    let mut answered = did(&RunStep::MakeFinals(vec![lost]));
    answered.0.settled = true;
    facts.taken.push(answered);
    assert_eq!(carrying_on.decide(&facts), RunMove::Reached);

    // Through an earlier stage no clip is its to finish.
    let short = RunAheadChoices {
        last: Stage::Scenes,
        ..carrying_on
    };
    facts.drafts = vec![draft];
    facts.taken.clear();
    assert_eq!(short.decide(&facts), RunMove::Reached);
}

#[test]
fn a_picture_the_world_would_keep_is_the_users_to_draw() {
    let mut facts = at(Stage::Scenes, StepKind::DrawImages(2));
    facts.to_draw = vec![scene(ScenePlanId::new(), 0)];
    facts.world_pictures = 1;
    assert_eq!(
        RunAheadChoices::default().decide(&facts),
        halted(HaltReason::WorldPictures, RunStepKind::DrawImages)
    );
}

fn rendering(step: StepKind, render: RenderFacts) -> RunFacts {
    let mut facts = at(Stage::Render, step);
    facts.render = render;
    facts
}

#[test]
fn it_renders_what_no_gate_blocks_and_then_has_arrived() {
    let choices = RunAheadChoices::default();
    let files = vec![file("one cut"), file("one cut")];
    let mut facts = rendering(
        StepKind::Render,
        RenderFacts {
            files: files.clone(),
            blocked: 1,
            ..RenderFacts::default()
        },
    );
    let render = RunStep::Render(files);
    assert_eq!(choices.decide(&facts), RunMove::Take(render.clone()));

    // The file it left out is out of date, so the video asks for a render
    // again: there is none to make.
    facts.next = RunNext::Do {
        stage: Stage::Render,
        step: StepKind::RenderAgain,
    };
    facts.render.files.clear();
    facts.taken = vec![did(&render)];
    assert_eq!(choices.decide(&facts), RunMove::Reached);
    // Nothing but what a gate blocks, and nothing rendered.
    facts.taken.clear();
    let every_file = halted(
        HaltReason::RenderHeld {
            by: RenderHold::EveryFile,
        },
        RunStepKind::Render,
    );
    assert_eq!(choices.decide(&facts), every_file);
    // Its render failed: that is no arrival.
    let (mut failed, outcome) = took(RunStepKind::Render, StepOutcome::Failed);
    failed.settled = true;
    facts.taken = vec![(failed, outcome)];
    assert_eq!(choices.decide(&facts), every_file);
}

#[test]
fn what_would_render_black_or_unchecked_halts_it() {
    for by in [
        RenderHold::MissingMedia { clips: 2 },
        RenderHold::ProductUnchecked,
        RenderHold::EndCard,
        RenderHold::ToCompose,
    ] {
        let facts = rendering(
            StepKind::Render,
            RenderFacts {
                held: Some(by),
                files: vec![file("one cut")],
                stopped: vec![file("one cut")],
                ..RenderFacts::default()
            },
        );
        assert_eq!(
            RunAheadChoices::default().decide(&facts),
            halted(HaltReason::RenderHeld { by }, RunStepKind::Render)
        );
    }
}

#[test]
fn a_render_that_stopped_goes_on_only_after_the_user_said_so() {
    let choices = RunAheadChoices::default();
    let (done, left) = (file("one cut"), file("one cut"));
    let mut facts = rendering(
        StepKind::ResumeRender,
        RenderFacts {
            files: vec![left.clone()],
            stopped: vec![left.clone()],
            ..RenderFacts::default()
        },
    );
    let mut first = did(&RunStep::Render(vec![done, left.clone()]));
    for outcome in [StepOutcome::Failed, StepOutcome::Cancelled] {
        first.0.settled = false;
        first.1 = outcome;
        facts.taken = vec![first.clone()];
        assert!(matches!(choices.decide(&facts), RunMove::Halt(_)));
        facts.taken[0].0.settled = true;
        assert_eq!(
            choices.decide(&facts),
            RunMove::Take(RunStep::ResumeRender(vec![left.clone()]))
        );
    }
}

#[test]
fn the_same_file_of_the_same_cut_is_rendered_once() {
    let choices = RunAheadChoices::default();
    let one = file("one cut");
    let mut facts = rendering(
        StepKind::RenderAgain,
        RenderFacts {
            files: vec![one.clone()],
            ..RenderFacts::default()
        },
    );
    facts.taken = vec![did(&RunStep::Render(vec![one.clone()]))];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::Render)
    );
    // The user changed the cut while it rendered.
    facts.render.files = vec![FileToRender {
        cut: "another".into(),
        ..one
    }];
    assert!(matches!(choices.decide(&facts), RunMove::Take(_)));
}

fn through_publish() -> RunAheadChoices {
    RunAheadChoices {
        last: Stage::Publish,
        ..RunAheadChoices::default()
    }
}

fn post(network: Network, made_of: &str) -> FileToExport {
    FileToExport {
        network,
        made_of: made_of.into(),
    }
}

fn publishing(step: StepKind, export: ExportFacts) -> RunFacts {
    let mut facts = at(Stage::Publish, step);
    facts.export = export;
    facts
}

#[test]
fn it_writes_the_posts_then_exports_and_never_posts() {
    let choices = through_publish();
    let mut facts = publishing(
        StepKind::Export,
        ExportFacts {
            write_texts: true,
            ..ExportFacts::default()
        },
    );
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WritePosts));
    // Written, and none there: it is not paid for again.
    facts.taken = vec![did(&RunStep::WritePosts)];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::WritePosts)
    );
    let files = vec![post(Network::YouTube, "a"), post(Network::X, "b")];
    facts.export = ExportFacts {
        files: files.clone(),
        ..ExportFacts::default()
    };
    let export = RunStep::Export(files);
    assert_eq!(choices.decide(&facts), RunMove::Take(export.clone()));
    facts.taken.push(did(&export));
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::Export)
    );
    // A post the user edited while it exported.
    facts.export.files = vec![post(Network::X, "c")];
    assert!(matches!(choices.decide(&facts), RunMove::Take(_)));
    facts.next = RunNext::Do {
        stage: Stage::Publish,
        step: StepKind::Post,
    };
    assert_eq!(choices.decide(&facts), RunMove::Reached);
    // Through an earlier stage, none of it.
    facts.next = RunNext::Do {
        stage: Stage::Publish,
        step: StepKind::Export,
    };
    assert_eq!(RunAheadChoices::default().decide(&facts), RunMove::Reached);
}

#[test]
fn an_ads_review_is_never_answered() {
    let facts = publishing(
        StepKind::Export,
        ExportFacts {
            files: vec![post(Network::YouTube, "a")],
            ad_review: true,
            ..ExportFacts::default()
        },
    );
    assert_eq!(
        through_publish().decide(&facts),
        halted(
            HaltReason::ExportHeld {
                by: ExportHold::AdReview
            },
            RunStepKind::Export
        )
    );
}

#[test]
fn a_network_left_out_of_the_export_halts_it_after_the_others_went() {
    let by = ExportHold::Texts {
        networks: vec![Network::TikTok],
    };
    let mut facts = publishing(
        StepKind::Export,
        ExportFacts {
            files: vec![post(Network::YouTube, "a")],
            held: Some(by.clone()),
            ..ExportFacts::default()
        },
    );
    assert!(matches!(
        through_publish().decide(&facts),
        RunMove::Take(RunStep::Export(_))
    ));
    facts.export.files.clear();
    facts.next = RunNext::Do {
        stage: Stage::Publish,
        step: StepKind::ExportRest,
    };
    assert_eq!(
        through_publish().decide(&facts),
        halted(HaltReason::ExportHeld { by }, RunStepKind::Export)
    );
}

#[test]
fn a_file_a_gate_left_out_does_not_keep_the_others_from_publish() {
    let mut facts = rendering(
        StepKind::RenderAgain,
        RenderFacts {
            blocked: 1,
            current: 1,
            ..RenderFacts::default()
        },
    );
    let files = vec![post(Network::YouTube, "a")];
    facts.export.files = files.clone();
    assert_eq!(
        through_publish().decide(&facts),
        RunMove::Take(RunStep::Export(files))
    );
    facts.export.files.clear();
    assert_eq!(through_publish().decide(&facts), RunMove::Reached);
    // With no file at all there is nothing to publish.
    facts.render.current = 0;
    assert_eq!(
        through_publish().decide(&facts),
        halted(
            HaltReason::RenderHeld {
                by: RenderHold::EveryFile
            },
            RunStepKind::Render
        )
    );
}

fn left(network: Network, why: &str) -> PostLeftOut {
    PostLeftOut {
        network,
        why: why.into(),
    }
}

fn to(network: Network) -> AccountToPost {
    AccountToPost {
        network,
        account: NetworkAccountId::new(),
    }
}

fn posting(posting: PostingFacts) -> RunFacts {
    RunFacts {
        posting: Some(posting),
        ..publishing(StepKind::Post, ExportFacts::default())
    }
}

#[test]
fn it_posts_to_every_ticked_account_at_once_and_only_after_the_export() {
    let accounts = vec![to(Network::YouTube), to(Network::TikTok)];
    let mut facts = posting(PostingFacts {
        to_post: accounts.clone(),
        ..PostingFacts::default()
    });
    let post = RunStep::Post(accounts);
    let choices = through_publish();
    assert_eq!(choices.decide(&facts), RunMove::Take(post.clone()));
    // Something is left to export first.
    let mut exporting = facts.clone();
    exporting.next = RunNext::Do {
        stage: Stage::Publish,
        step: StepKind::ExportAgain,
    };
    exporting.export.files = vec![self::post(Network::YouTube, "a")];
    assert!(matches!(
        choices.decide(&exporting),
        RunMove::Take(RunStep::Export(_))
    ));
    // Tried, and still to try: never again by itself.
    facts.taken = vec![did(&RunStep::Post(match &post {
        RunStep::Post(accounts) => accounts[..1].to_vec(),
        _ => unreachable!(),
    }))];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::NoStepTwice, RunStepKind::Post)
    );
    // Without posting it ends there, whatever is exported.
    facts.posting = None;
    assert_eq!(choices.decide(&facts), RunMove::Reached);
}

#[test]
fn its_own_posts_are_where_it_was_going_and_the_users_end_it() {
    let choices = through_publish();
    let mut facts = posting(PostingFacts {
        sent: 1,
        left_out: vec![left(Network::TikTok, "specs")],
        ..PostingFacts::default()
    });
    assert_eq!(choices.decide(&facts), RunMove::Reached, "a draft");
    facts.next = RunNext::Posted;
    assert_eq!(choices.decide(&facts), RunMove::Reached);
    facts.busy = true;
    assert_eq!(choices.decide(&facts), RunMove::Wait, "one is on its way");
    facts.busy = false;
    facts.taken = vec![took(RunStepKind::Post, StepOutcome::Failed)];
    assert_eq!(
        choices.decide(&facts),
        halted(HaltReason::JobFailed, RunStepKind::Post)
    );
    facts.taken.clear();
    facts.posting = Some(PostingFacts {
        to_post: vec![to(Network::YouTube)],
        ..PostingFacts::default()
    });
    assert_eq!(
        choices.decide(&facts),
        RunMove::Halt(RunHalt::new(HaltReason::Gone)),
        "the user posted it"
    );
}

#[test]
fn with_every_account_held_it_halts_and_a_post_that_failed_is_the_users() {
    let left_out = vec![left(Network::YouTube, "not_connected")];
    let mut facts = posting(PostingFacts {
        left_out: left_out.clone(),
        ..PostingFacts::default()
    });
    assert_eq!(
        through_publish().decide(&facts),
        halted(HaltReason::PostHeld { left_out }, RunStepKind::Post)
    );
    facts.posting = Some(PostingFacts::default());
    assert_eq!(
        through_publish().decide(&facts),
        halted(
            HaltReason::Yours {
                step: StepKind::Post
            },
            RunStepKind::Post
        )
    );
}

#[test]
fn a_posting_reads_back_and_one_that_does_not_read_posts_nothing() {
    let posting = RunPosting {
        accepted: AcceptedRisks {
            at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
            statement: POSTING_STATEMENT,
        },
        accounts: vec![PostTo {
            network: Network::InstagramReels,
            account: NetworkAccountId::new(),
            channel: "Quiet Orbit".into(),
            destination: "178".into(),
        }],
        left_out: vec![left(Network::InstagramReels, "specs")],
    };
    assert_eq!(
        RunPosting::from_json(&posting.to_json()),
        Some(posting.clone())
    );
    assert_eq!(RunPosting::from_json("{}"), None);
    let elsewhere = posting.to_json().replace("instagram_reels", "nowhere");
    assert_eq!(RunPosting::from_json(&elsewhere), None);
    // What is remembered for the next video names no account.
    assert!(!RunAheadChoices::default().to_json().contains("account"));
}

/// A video about to be rendered with no music.
fn without_music() -> RunFacts {
    let mut facts = rendering(
        StepKind::Render,
        RenderFacts {
            files: vec![file("one cut")],
            ..RenderFacts::default()
        },
    );
    facts.music.lacks = true;
    facts
}

#[test]
fn the_music_is_prompted_composed_and_placed_before_the_render() {
    let choices = RunAheadChoices::default();
    let mut facts = without_music();
    assert_eq!(
        choices.decide(&facts),
        RunMove::Take(RunStep::WriteMusicPrompt)
    );
    facts.taken = vec![did(&RunStep::WriteMusicPrompt)];
    facts.music.prompted = true;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::ComposeMusic));
    facts.taken.push(did(&RunStep::ComposeMusic));
    let track = MediaAssetId::new();
    facts.music = MusicFacts {
        lacks: false,
        prompted: true,
        to_place: Some(track),
    };
    let place = RunStep::PlaceMusic(track);
    assert_eq!(choices.decide(&facts), RunMove::Take(place.clone()));
    facts.taken.push(did(&place));
    facts.music.to_place = None;
    assert!(matches!(
        choices.decide(&facts),
        RunMove::Take(RunStep::Render(_))
    ));

    // With a prompt of the user's, only the track is paid for.
    let mut facts = without_music();
    facts.music.prompted = true;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::ComposeMusic));
}

#[test]
fn without_the_choice_with_music_or_with_nothing_to_render_none_is_composed() {
    let renders = |choices: RunAheadChoices, facts: &RunFacts| {
        matches!(
            choices.decide(facts),
            RunMove::Take(RunStep::Render(_) | RunStep::ResumeRender(_))
        )
    };
    let on = RunAheadChoices::default();
    assert!(renders(
        RunAheadChoices { music: false, ..on },
        &without_music()
    ));
    let mut facts = without_music();
    facts.music.lacks = false;
    assert!(renders(on, &facts));
    // A render that stopped goes on as it was.
    let mut facts = without_music();
    facts.render.stopped = facts.render.files.clone();
    assert!(renders(on, &facts));
    // Held or with every file blocked, nothing would play it.
    let mut facts = without_music();
    facts.render.held = Some(RenderHold::EndCard);
    assert!(matches!(on.decide(&facts), RunMove::Halt(_)));
    let mut facts = without_music();
    facts.render.files.clear();
    facts.render.blocked = 1;
    assert!(matches!(on.decide(&facts), RunMove::Halt(_)));
}

#[test]
fn a_music_step_that_failed_halts_once_and_is_never_paid_again() {
    let choices = RunAheadChoices::default();
    for step in [RunStep::WriteMusicPrompt, RunStep::ComposeMusic] {
        let mut facts = without_music();
        facts.music.prompted = step == RunStep::ComposeMusic;
        let (mut taken, _) = did(&step);
        facts.taken = vec![(taken.clone(), StepOutcome::Failed)];
        assert_eq!(
            choices.decide(&facts),
            halted(HaltReason::JobFailed, step.kind())
        );
        taken.settled = true;
        facts.taken = vec![(taken.clone(), StepOutcome::Failed)];
        assert!(matches!(
            choices.decide(&facts),
            RunMove::Take(RunStep::Render(_))
        ));
        // Cancelled before it ran, nothing was paid: it is still to take.
        facts.taken = vec![(taken, StepOutcome::NotStarted)];
        assert_eq!(choices.decide(&facts), RunMove::Take(step));
    }
}

#[test]
fn the_thumbnail_is_made_after_the_texts_and_before_youtubes_export() {
    let choices = through_publish();
    let files = vec![
        post(Network::YouTube, "its file"),
        post(Network::TikTok, "its file"),
    ];
    let mut facts = publishing(
        StepKind::Export,
        ExportFacts {
            write_texts: true,
            ..ExportFacts::default()
        },
    );
    facts.thumbnail = ThumbnailFacts::ToWrite;
    assert_eq!(choices.decide(&facts), RunMove::Take(RunStep::WritePosts));
    facts.export = ExportFacts {
        files: files.clone(),
        ..ExportFacts::default()
    };
    facts.taken = vec![did(&RunStep::WritePosts)];
    for (thumbnail, step) in [
        (ThumbnailFacts::ToWrite, RunStep::WriteThumbnail),
        (ThumbnailFacts::ToDraw, RunStep::DrawThumbnail),
        (ThumbnailFacts::ToSave, RunStep::SaveThumbnail),
    ] {
        facts.thumbnail = thumbnail;
        assert_eq!(choices.decide(&facts), RunMove::Take(step.clone()));
        facts.taken.push(did(&step));
        // Once: what did not come of it is gone on without.
        assert_eq!(
            choices.decide(&facts),
            RunMove::Take(RunStep::Export(files.clone()))
        );
    }

    // Off, or with nothing left for YouTube, none is made.
    facts.taken.clear();
    facts.thumbnail = ThumbnailFacts::ToWrite;
    let off = RunAheadChoices {
        thumbnail: false,
        ..choices
    };
    assert_eq!(
        off.decide(&facts),
        RunMove::Take(RunStep::Export(files.clone()))
    );
    facts.export.files.remove(0);
    assert_eq!(
        choices.decide(&facts),
        RunMove::Take(RunStep::Export(files[1..].to_vec()))
    );
}

#[test]
fn a_run_ahead_from_before_makes_neither_and_a_form_starts_with_both() {
    let before = r#"{"last":"publish","finals":true}"#;
    let form = RunAheadChoices::from_json(before);
    assert!(form.music && form.thumbnail);
    let run = RunAheadChoices::of_run_json(before);
    assert!(!run.music && !run.thumbnail && run.finals);
    assert_eq!(run.last, Stage::Publish);
    let on = RunAheadChoices::default();
    assert_eq!(RunAheadChoices::of_run_json(&on.to_json()), on);
}

#[test]
fn a_thumbnail_is_known_by_what_it_shows() {
    let design = ThumbnailDesign {
        text: "Three cities".into(),
        placement: Default::default(),
        look: Default::default(),
        background: None,
    };
    let other = ThumbnailDesign {
        text: "Four cities".into(),
        ..design.clone()
    };
    let one = UnseenThing::thumbnail(&design);
    assert_eq!(one, UnseenThing::thumbnail(&design));
    assert_ne!(one, UnseenThing::thumbnail(&other));
}
