//! Where each take of a capture stands (#972): what it waits for, in one
//! word beside its number, and which of its buttons is the next one. Worked
//! out from what the stage shows of it; nothing is read here.

use bardo_domain::{JobState, Take, TakeChecks, TakeFlag, TakeStep};

use crate::{
    AnalysisStatus, ControlStatus, ControlVideoView, PerformedBlock, PerformedStep,
    PerformedTakeView, PerformedView, TakeAnalysisView, Text,
};

/// Where a take stands, in the order it goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeStand {
    /// Too long or too short to become a clip.
    Flagged(TakeFlag),
    /// It has to be recorded again, or switched to another mode.
    Blocked,
    /// Its analysis was not started, stopped or failed.
    ToAnalyze,
    /// Bardo is at work on it, on this computer.
    Preparing,
    /// Its control video is to be built by the user's click.
    ToBuild,
    /// Its control video waits to be watched.
    ToApprove,
    /// Nothing can be made of it until this is dealt with.
    Waits(PerformedBlock),
    /// A failed check holds it back.
    Held,
    ToPrompt,
    /// It waits for the capture's test take.
    ToTest,
    /// A provider is at work on it.
    Making,
    /// Its request is to be checked on again.
    ToCheck,
    ToDraft,
    DraftToReview,
    ToFinish,
    /// Its final waits to be watched and used.
    ToUse,
    /// Its final is in the video's media.
    Used,
    /// It is approved, and no take model is there to go on with.
    Ready,
}

impl TakeStand {
    pub fn of(
        take: &Take,
        analysis: Option<&TakeAnalysisView>,
        control: Option<&ControlVideoView>,
        performed: Option<&PerformedTakeView>,
        needs_test: bool,
    ) -> TakeStand {
        // What was started or made goes on whatever a check says.
        if let Some(view) = performed {
            if view.is_busy() {
                return TakeStand::Making;
            }
            if view.pending {
                return TakeStand::ToCheck;
            }
        }
        if analysis.is_some_and(TakeAnalysisView::blocked) {
            return TakeStand::Blocked;
        }
        if let Some(flag) = take.flag() {
            return TakeStand::Flagged(flag);
        }
        if let Some(analysis) = analysis {
            let parts = || std::iter::once(&analysis.face).chain(&analysis.depth);
            let at_work = |part: &AnalysisStatus| {
                matches!(
                    part,
                    AnalysisStatus::Queued | AnalysisStatus::Running { .. }
                )
            };
            if parts().any(|part| !at_work(part) && !matches!(part, AnalysisStatus::Done { .. })) {
                return TakeStand::ToAnalyze;
            }
            if parts().any(at_work) {
                return TakeStand::Preparing;
            }
        }
        match control.map(|control| (&control.status, control.can_approve())) {
            Some((
                ControlStatus::Waiting | ControlStatus::Queued | ControlStatus::Building { .. },
                _,
            )) => return TakeStand::Preparing,
            Some((
                ControlStatus::NotBuilt | ControlStatus::Cancelled | ControlStatus::Failed { .. },
                _,
            )) => return TakeStand::ToBuild,
            Some((ControlStatus::Ready { approved: false }, true)) => return TakeStand::ToApprove,
            Some((ControlStatus::Ready { approved: false }, false)) => return TakeStand::Blocked,
            Some((ControlStatus::Ready { approved: true }, _)) | None => {}
        }
        let Some(view) = performed else {
            return TakeStand::Ready;
        };
        if let Some(block) = view.block {
            return TakeStand::Waits(block);
        }
        if view.draft_to_review().is_some() && !view.expired {
            return TakeStand::DraftToReview;
        }
        if view.final_take.is_some() {
            return if view.used > 0 {
                TakeStand::Used
            } else {
                TakeStand::ToUse
            };
        }
        if view.preflight_holds() {
            return TakeStand::Held;
        }
        if view.prompt.is_none() {
            return TakeStand::ToPrompt;
        }
        if needs_test {
            return TakeStand::ToTest;
        }
        match view.next {
            PerformedStep::Prompt => TakeStand::ToPrompt,
            PerformedStep::Make(TakeStep::Final) => TakeStand::ToFinish,
            PerformedStep::Make(TakeStep::Draft | TakeStep::Test) => TakeStand::ToDraft,
        }
    }

    /// Its name, beside the take's number.
    pub fn text(self) -> Text {
        match self {
            TakeStand::Flagged(_) => Text::CaptureTakeFlagged,
            TakeStand::Blocked => Text::CaptureTakeBlocked,
            TakeStand::ToAnalyze => Text::TakeStandToAnalyze,
            TakeStand::Preparing => Text::TakeStandPreparing,
            TakeStand::ToBuild => Text::TakeStandToBuild,
            TakeStand::ToApprove => Text::TakeStandToApprove,
            TakeStand::Waits(_) => Text::TakeStandWaits,
            TakeStand::Held => Text::TakeStandHeld,
            TakeStand::ToPrompt => Text::TakeStandToPrompt,
            TakeStand::ToTest => Text::TakeStandToTest,
            TakeStand::Making => Text::TakeStandMaking,
            TakeStand::ToCheck => Text::TakeStandToCheck,
            TakeStand::ToDraft => Text::TakeStandToDraft,
            TakeStand::DraftToReview => Text::TakeStandDraftToReview,
            TakeStand::ToFinish => Text::TakeStandToFinish,
            TakeStand::ToUse => Text::TakeStandToUse,
            TakeStand::Used => Text::TakeStandUsed,
            TakeStand::Ready => Text::CaptureTakeOk,
        }
    }

    /// Whether its next step is a click on one of its own buttons.
    pub fn has_next(self) -> bool {
        matches!(
            self,
            TakeStand::ToAnalyze
                | TakeStand::ToBuild
                | TakeStand::ToApprove
                | TakeStand::ToPrompt
                | TakeStand::ToCheck
                | TakeStand::ToDraft
                | TakeStand::DraftToReview
                | TakeStand::ToFinish
                | TakeStand::ToUse
        )
    }

    /// Whether the user has to deal with it before it can go on.
    pub fn is_stuck(self) -> bool {
        matches!(
            self,
            TakeStand::Flagged(_) | TakeStand::Blocked | TakeStand::Held | TakeStand::Waits(_)
        )
    }
}

/// What a take goes through before a clip is made of it, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakePart {
    /// Its mode and its analysis.
    Analysis,
    Control,
    /// Its take model and the checks before anything is paid.
    Model,
    Prompt,
}

impl TakePart {
    /// The parts of `take` that are done, from the first on: past them,
    /// what the take waits for comes first. One that failed, waits or says
    /// something the user has not gone past yet ends the list.
    pub fn done(
        take: &Take,
        analysis: Option<&TakeAnalysisView>,
        control: Option<&ControlVideoView>,
        performed: Option<&PerformedTakeView>,
    ) -> Vec<TakePart> {
        let approved = control.is_some_and(|control| {
            matches!(control.status, ControlStatus::Ready { approved: true })
        });
        let analyzed = take.flag().is_none()
            && analysis.is_some_and(|view| {
                let done = |part: &AnalysisStatus| matches!(part, AnalysisStatus::Done { .. });
                // An approved take was watched with its warnings.
                !view.blocked()
                    && (std::iter::once(&view.face).chain(&view.depth)).all(done)
                    && (approved || view.checks.is_none_or(|checks| !warns(&checks)))
            });
        let model = performed.is_some_and(|view| view.block.is_none() && !view.preflight_holds());
        let prompt = performed.is_some_and(|view| {
            let settled = |job: &bardo_domain::Job| {
                !job.state().is_active() && job.state() != JobState::Failed
            };
            view.prompt.is_some() && view.prompt_job.as_ref().is_none_or(settled)
        });
        [
            (TakePart::Analysis, analyzed),
            (TakePart::Control, approved),
            (TakePart::Model, model),
            (TakePart::Prompt, prompt),
        ]
        .into_iter()
        .take_while(|(_, done)| *done)
        .map(|(part, _)| part)
        .collect()
    }
}

/// Whether `checks` found something to say.
fn warns(checks: &TakeChecks) -> bool {
    let TakeChecks {
        frames: _,
        no_face,
        several_faces,
        small_face,
        turned,
        mask_jumps,
        measures: _,
    } = checks;
    [no_face, several_faces, small_face, turned, mask_jumps]
        .into_iter()
        .any(|found| *found > 0)
}

/// Where the capture's test take stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestStand {
    /// None was asked for: a draft or a final was made already.
    NotNeeded,
    /// No take is ready to be tested.
    Waits,
    ToMake,
    Making,
    /// The last one stopped or failed.
    Stopped,
    ToReview,
    Approved,
}

impl TestStand {
    pub fn of(view: &PerformedView) -> TestStand {
        let ended = |job: &bardo_domain::Job| {
            let state = job.state();
            state == JobState::Failed || (state == JobState::Cancelled && view.test_pending)
        };
        if view.test_busy() {
            TestStand::Making
        } else if view.test_job.as_ref().is_some_and(ended) {
            TestStand::Stopped
        } else if view.test_to_review() {
            TestStand::ToReview
        } else if view.test.is_some() {
            TestStand::Approved
        } else if !view.needs_test {
            TestStand::NotNeeded
        } else if view.test_take.is_some() {
            TestStand::ToMake
        } else {
            TestStand::Waits
        }
    }

    /// Its name, in the line of facts; `None` where there is none to say.
    pub fn text(self) -> Option<Text> {
        Some(match self {
            TestStand::NotNeeded => return None,
            TestStand::Waits => Text::TestStandWaits,
            TestStand::ToMake => Text::TestStandToMake,
            TestStand::Making => Text::TakeStandMaking,
            TestStand::Stopped => Text::TestStandStopped,
            TestStand::ToReview => Text::TestStandToReview,
            TestStand::Approved => Text::TestStandApproved,
        })
    }

    /// Whether it has something to say or to do beyond its name.
    pub fn is_open(self) -> bool {
        matches!(
            self,
            TestStand::ToMake | TestStand::Making | TestStand::Stopped | TestStand::ToReview
        )
    }
}

/// Why a take's test, draft or final cannot be made now; `None` when it
/// can. `editing`: its prompt is open in the editor.
pub fn making_held(view: &PerformedTakeView, needs_test: bool, editing: bool) -> Option<Text> {
    if view.is_busy() {
        Some(Text::PerformedBusy)
    } else if let Some(block) = view.block {
        Some(Text::PerformedBlocked(block))
    } else if view.pending {
        Some(Text::PerformedPending)
    } else if view.preflight_holds() {
        Some(Text::PreflightFailedNote)
    } else if view.prompt.is_none() {
        Some(Text::TakeHeldPrompt)
    } else if editing {
        Some(Text::TakeHeldEditing)
    } else if needs_test {
        Some(Text::TestTakeNeeded)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        ApprovalBlock, CaptureId, ClipModelRef, Preflight, PreflightCheck, PreflightOutcome,
        PreflightResult, TakeMode, TakePrompt, TakeResult, TakeSet, VideoProjectId,
    };

    use super::*;

    fn take(seconds: u64) -> Take {
        Take {
            words: 0..1,
            start: Duration::ZERO,
            end: Duration::from_secs(seconds),
            revision: 1,
            mode: TakeMode::default(),
            set: TakeSet::Room,
            model: None,
        }
    }

    fn analysis(face: AnalysisStatus) -> TakeAnalysisView {
        TakeAnalysisView {
            mode: TakeMode::default(),
            face,
            depth: None,
            checks: None,
            redone: false,
        }
    }

    fn analyzed() -> TakeAnalysisView {
        analysis(AnalysisStatus::Done {
            device: bardo_domain::Device::Gpu,
        })
    }

    fn control(status: ControlStatus) -> ControlVideoView {
        ControlVideoView {
            mode: TakeMode::default(),
            set: TakeSet::Room,
            outbound: bardo_domain::Outbound::of(TakeMode::default(), &TakeSet::Room),
            status,
            built: None,
            block: None,
            approval_lost: false,
            job: None,
        }
    }

    fn approved() -> ControlVideoView {
        control(ControlStatus::Ready { approved: true })
    }

    fn performed() -> PerformedTakeView {
        PerformedTakeView {
            model: None,
            follows_channel: true,
            block: None,
            prompt: None,
            draft: None,
            final_take: None,
            expired: false,
            finished: false,
            prompt_job: None,
            job: None,
            busy: false,
            pending: false,
            next: PerformedStep::Prompt,
            estimate: None,
            skip_draft: None,
            prices: Vec::new(),
            preflight: None,
            overridden: false,
            length: Duration::from_secs(8),
            used: 0,
        }
    }

    fn model() -> ClipModelRef {
        ClipModelRef::new(bardo_domain::Provider::Kling, "a-model").unwrap()
    }

    fn prompted(next: TakeStep) -> PerformedTakeView {
        PerformedTakeView {
            prompt: Some(TakePrompt {
                project: VideoProjectId::new(),
                capture: CaptureId::new(),
                position: 0,
                control: "c".into(),
                model: model(),
                text: "Speaks.".into(),
                template: None,
                writer: "claude".into(),
                written_at: SystemTime::now(),
                job: None,
                edited: false,
            }),
            next: PerformedStep::Make(next),
            ..performed()
        }
    }

    fn made(step: TakeStep, accepted: bool) -> TakeResult {
        TakeResult {
            project: VideoProjectId::new(),
            capture: CaptureId::new(),
            position: 0,
            step,
            control: "c".into(),
            model: model(),
            priced_model: String::new(),
            prompt: String::new(),
            template: None,
            look: String::new(),
            realistic: false,
            request: String::new(),
            cost: None,
            file: String::new(),
            duration: Duration::from_secs(8),
            made_at: SystemTime::now(),
            job: None,
            accepted_at: accepted.then(SystemTime::now),
            deadline: None,
            seed: None,
        }
    }

    fn failing() -> Preflight {
        Preflight {
            results: vec![PreflightResult {
                check: PreflightCheck::Framing,
                outcome: PreflightOutcome::Failed,
            }],
            ..Preflight::default()
        }
    }

    #[test]
    fn a_take_stands_at_the_first_thing_it_waits_for() {
        let of = |analysis: &TakeAnalysisView, control: &ControlVideoView| {
            TakeStand::of(&take(8), Some(analysis), Some(control), None, false)
        };
        let waiting = control(ControlStatus::Waiting);
        assert_eq!(
            of(&analysis(AnalysisStatus::NotStarted), &waiting),
            TakeStand::ToAnalyze
        );
        assert_eq!(
            of(&analysis(AnalysisStatus::Cancelled), &waiting),
            TakeStand::ToAnalyze
        );
        assert_eq!(
            of(&analysis(AnalysisStatus::Queued), &waiting),
            TakeStand::Preparing
        );
        // One part at work does not hide the other, which stopped.
        let halves = TakeAnalysisView {
            depth: Some(AnalysisStatus::Cancelled),
            ..analysis(AnalysisStatus::Queued)
        };
        assert_eq!(of(&halves, &waiting), TakeStand::ToAnalyze);
        assert_eq!(of(&analyzed(), &waiting), TakeStand::Preparing);
        assert_eq!(
            of(&analyzed(), &control(ControlStatus::NotBuilt)),
            TakeStand::ToBuild
        );
        let ready = control(ControlStatus::Ready { approved: false });
        assert_eq!(of(&analyzed(), &ready), TakeStand::ToApprove);
        let uncovered = ControlVideoView {
            block: Some(ApprovalBlock::Uncovered),
            ..ready
        };
        assert_eq!(of(&analyzed(), &uncovered), TakeStand::Blocked);
        assert_eq!(of(&analyzed(), &approved()), TakeStand::Ready);
    }

    #[test]
    fn a_take_of_a_wrong_length_or_with_two_faces_is_stuck() {
        let of = |take: Take, analysis: TakeAnalysisView| {
            TakeStand::of(&take, Some(&analysis), None, None, false)
        };
        assert_eq!(
            of(take(1), analyzed()),
            TakeStand::Flagged(TakeFlag::TooShort)
        );
        let two = TakeAnalysisView {
            checks: Some(TakeChecks {
                frames: 10,
                several_faces: 3,
                ..TakeChecks::default()
            }),
            ..analyzed()
        };
        let stand = of(take(8), two);
        assert_eq!(stand, TakeStand::Blocked);
        assert!(stand.is_stuck() && !stand.has_next());
    }

    #[test]
    fn an_approved_take_goes_from_its_prompt_to_the_media() {
        let of = |view: &PerformedTakeView, needs_test| {
            TakeStand::of(
                &take(8),
                Some(&analyzed()),
                Some(&approved()),
                Some(view),
                needs_test,
            )
        };
        assert_eq!(of(&performed(), true), TakeStand::ToPrompt);
        let draft = prompted(TakeStep::Draft);
        assert_eq!(of(&draft, true), TakeStand::ToTest);
        assert!(!TakeStand::ToTest.has_next());
        assert_eq!(of(&draft, false), TakeStand::ToDraft);
        let mut view = PerformedTakeView {
            draft: Some(made(TakeStep::Draft, false)),
            ..prompted(TakeStep::Draft)
        };
        assert_eq!(of(&view, false), TakeStand::DraftToReview);
        view.expired = true;
        assert_eq!(of(&view, false), TakeStand::ToDraft);
        let mut view = PerformedTakeView {
            draft: Some(made(TakeStep::Draft, true)),
            ..prompted(TakeStep::Final)
        };
        assert_eq!(of(&view, false), TakeStand::ToFinish);
        view.final_take = Some(made(TakeStep::Final, false));
        assert_eq!(of(&view, false), TakeStand::ToUse);
        view.used = 1;
        assert_eq!(of(&view, false), TakeStand::Used);
        // What is under way, and what was asked for, come first.
        view.pending = true;
        assert_eq!(of(&view, false), TakeStand::ToCheck);
        view.busy = true;
        assert_eq!(of(&view, false), TakeStand::Making);
    }

    #[test]
    fn what_cannot_be_made_says_which_step_comes_before() {
        let held = |view: &PerformedTakeView| making_held(view, false, false);
        assert_eq!(held(&performed()), Some(Text::TakeHeldPrompt));
        let ready = prompted(TakeStep::Final);
        assert_eq!(held(&ready), None);
        assert_eq!(making_held(&ready, true, false), Some(Text::TestTakeNeeded));
        assert_eq!(
            making_held(&ready, false, true),
            Some(Text::TakeHeldEditing)
        );
        let failed = PerformedTakeView {
            preflight: Some(failing()),
            ..ready.clone()
        };
        assert_eq!(held(&failed), Some(Text::PreflightFailedNote));
        let anyway = PerformedTakeView {
            overridden: true,
            ..failed
        };
        assert_eq!(held(&anyway), None);
        let blocked = PerformedTakeView {
            block: Some(PerformedBlock::NoLook),
            ..ready
        };
        assert_eq!(
            held(&blocked),
            Some(Text::PerformedBlocked(PerformedBlock::NoLook))
        );
    }

    #[test]
    fn the_test_is_open_while_it_has_something_to_do() {
        let of = |view: &PerformedView| TestStand::of(view);
        let mut view = PerformedView {
            needs_test: true,
            ..PerformedView::default()
        };
        assert_eq!(of(&view), TestStand::Waits);
        assert!(!of(&view).is_open());
        view.test_take = Some(0);
        assert_eq!(of(&view), TestStand::ToMake);
        view.test_running = true;
        assert_eq!(of(&view), TestStand::Making);
        view.test_running = false;
        view.test = Some(made(TakeStep::Test, false));
        assert_eq!(of(&view), TestStand::ToReview);
        assert!(of(&view).is_open());
        view.test = Some(made(TakeStep::Test, true));
        assert_eq!(of(&view), TestStand::Approved);
        assert!(!of(&view).is_open());
        view.test = None;
        view.needs_test = false;
        assert_eq!(of(&view), TestStand::NotNeeded);
        assert_eq!(of(&view).text(), None);
    }

    #[test]
    fn what_is_done_makes_way_for_the_step_a_take_waits_for() {
        use TakePart::{Analysis, Control, Model, Prompt};
        let done = |analysis: &TakeAnalysisView, control: &ControlVideoView, view| {
            TakePart::done(&take(8), Some(analysis), Some(control), Some(view))
        };
        let none = performed();
        let to_approve = control(ControlStatus::Ready { approved: false });
        let waits = control(ControlStatus::Waiting);
        assert_eq!(done(&analysis(AnalysisStatus::Queued), &waits, &none), []);
        assert_eq!(done(&analyzed(), &to_approve, &none), [Analysis]);
        assert_eq!(
            done(&analyzed(), &approved(), &none),
            [Analysis, Control, Model]
        );
        let ready = prompted(TakeStep::Final);
        let all = [Analysis, Control, Model, Prompt];
        assert_eq!(done(&analyzed(), &approved(), &ready), all);

        // A warning stays until the user approved the take with it.
        let turned = TakeAnalysisView {
            checks: Some(TakeChecks {
                frames: 10,
                turned: 3,
                ..TakeChecks::default()
            }),
            ..analyzed()
        };
        assert_eq!(done(&turned, &to_approve, &none), []);
        assert_eq!(done(&turned, &approved(), &ready), all);

        // A check that holds the paid steps stays, and what follows it.
        let held = PerformedTakeView {
            preflight: Some(failing()),
            ..prompted(TakeStep::Final)
        };
        assert_eq!(done(&analyzed(), &approved(), &held), [Analysis, Control]);
        // What blocks it is said there with its button (#965).
        let blocked = PerformedTakeView {
            block: Some(PerformedBlock::NoLook),
            ..prompted(TakeStep::Final)
        };
        assert_eq!(
            done(&analyzed(), &approved(), &blocked),
            [Analysis, Control]
        );
        let short = TakePart::done(&take(1), Some(&analyzed()), Some(&approved()), Some(&ready));
        assert_eq!(short, []);
    }
}
