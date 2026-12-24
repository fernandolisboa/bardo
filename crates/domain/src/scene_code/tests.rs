use std::time::Duration;

use super::*;

fn author(name: &str) -> CodeAuthor {
    CodeAuthor {
        provider: "maker-of-models".into(),
        model: name.into(),
    }
}

fn code(text: &str) -> SceneCode {
    SceneCode {
        text: text.into(),
        beside: format!("beside {text}"),
    }
}

fn frames() -> Vec<CodeFrame> {
    (0..6)
        .map(|at| CodeFrame {
            at: Duration::from_millis(at * 100),
            jpeg: vec![at as u8],
        })
        .collect()
}

/// A maker that draws what it is told to, and by default everything.
#[derive(Default)]
struct Maker {
    /// What each drawing meets, in order; `None` or past the end draws.
    draws: Vec<Option<MakerFailure>>,
    clip: Option<MakerFailure>,
    drawn: Vec<String>,
    clips: usize,
}

impl SceneMaker for Maker {
    type Clip = String;

    fn draw(&mut self, code: &SceneCode, _kept: bool) -> Result<DrawnCode, MakerFailure> {
        let at = self.drawn.len();
        self.drawn.push(code.text.clone());
        if let Some(Some(failure)) = self.draws.get(at) {
            return Err(failure.clone());
        }
        Ok(DrawnCode {
            shown: format!("shown {}", code.text),
            frames: frames(),
            findings: vec![CodeFinding::EmptyStart],
        })
    }

    fn clip(&mut self, code: &SceneCode) -> Result<String, MakerFailure> {
        self.clips += 1;
        match &self.clip {
            Some(failure) => Err(failure.clone()),
            None => Ok(format!("clip of {}", code.text)),
        }
    }
}

/// What a call was asked with, to look at afterwards.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    call: CodeCall,
    apart: bool,
    last: bool,
    note: Option<String>,
    code: Option<String>,
    frames: usize,
    findings: usize,
    faults: Vec<String>,
}

struct Models {
    apart: bool,
    answers: Vec<Result<CodeAnswer, AskFailed>>,
    asked: Vec<Asked>,
    /// Stops the job once this many calls were asked.
    stop_after: Option<usize>,
}

impl Models {
    fn answering(answers: Vec<CodeAnswer>) -> Self {
        Self {
            apart: false,
            answers: answers.into_iter().map(Ok).collect(),
            asked: Vec::new(),
            stop_after: None,
        }
    }

    fn apart(mut self) -> Self {
        self.apart = true;
        self
    }

    fn calls(&self) -> Vec<CodeCall> {
        self.asked.iter().map(|asked| asked.call).collect()
    }
}

impl SceneModels for Models {
    fn checks_apart(&self) -> bool {
        self.apart
    }

    fn should_stop(&self) -> bool {
        self.stop_after == Some(self.asked.len())
    }

    fn ask(&mut self, request: &CodeRequest<'_>) -> Result<(CodeAnswer, CodeAuthor), AskFailed> {
        self.asked.push(Asked {
            call: request.call,
            apart: request.apart,
            last: request.last,
            note: request.note.map(str::to_owned),
            code: request.code.map(|(shown, _)| shown.to_owned()),
            frames: request.frames.len(),
            findings: request.findings.len(),
            faults: request
                .faults
                .iter()
                .map(|fault| fault.text.clone())
                .collect(),
        });
        let by = match request.apart {
            true => author("checker"),
            false => author("writer"),
        };
        self.answers.remove(0).map(|answer| (answer, by))
    }
}

/// Every save, in order.
#[derive(Default)]
struct Log(Vec<CodeWriting>);

impl WritingLog for Log {
    fn save(&mut self, writing: &CodeWriting) -> Result<(), String> {
        self.0.push(writing.clone());
        Ok(())
    }
}

fn run(
    writing: &mut CodeWriting,
    maker: &mut Maker,
    models: &mut Models,
) -> (WritingEnd<String>, Log) {
    let mut log = Log::default();
    let end = writing.run(maker, models, &mut log).unwrap();
    (end, log)
}

fn wrong(fault: &str, corrected: Option<&str>) -> CodeAnswer {
    CodeAnswer::Wrong {
        faults: vec![fault.into()],
        code: corrected.map(code),
    }
}

fn refusal(reason: &str) -> Option<MakerFailure> {
    Some(MakerFailure::Code {
        shown: "refused, as shown".into(),
        reasons: vec![reason.into()],
    })
}

#[test]
fn a_code_right_at_once_takes_two_calls_and_a_clip() {
    let mut writing = CodeWriting::new("a tide");
    let mut maker = Maker::default();
    let mut models = Models::answering(vec![CodeAnswer::Code(code("one")), CodeAnswer::Right]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert_eq!(
        end,
        WritingEnd::Right {
            code: code("one"),
            clip: "clip of one".into()
        }
    );
    assert_eq!(models.calls(), [CodeCall::Write, CodeCall::Check]);
    assert_eq!(writing.corrections(), 0);
    assert_eq!(writing.answered(), 2);
    // The finding of the free checks beside *right* is kept.
    assert_eq!(writing.findings(), [CodeFinding::EmptyStart]);
    let check = &models.asked[1];
    assert_eq!(check.code.as_deref(), Some("shown one"));
    assert_eq!((check.frames, check.findings), (6, 1));
    assert!(!check.last);
    assert_eq!(writing.writer(), Some(&author("writer")));
    assert_eq!(writing.checker(), Some(&author("writer")));
}

#[test]
fn two_corrections_then_a_verdict_and_no_third() {
    let answers = |last| {
        vec![
            CodeAnswer::Code(code("one")),
            wrong("the crank", Some("two")),
            wrong("the rod", Some("three")),
            last,
        ]
    };
    let mut writing = CodeWriting::new("a piston");
    let mut models = Models::answering(answers(CodeAnswer::Right));
    let (end, _) = run(&mut writing, &mut Maker::default(), &mut models);
    assert!(matches!(end, WritingEnd::Right { code, .. } if code.text == "three"));
    assert_eq!(writing.corrections(), 2);
    assert_eq!(
        models
            .asked
            .iter()
            .map(|asked| asked.last)
            .collect::<Vec<_>>(),
        [false, false, false, true]
    );

    // Still wrong: the last code and its frames are left, even when the
    // verdict brings another.
    let mut writing = CodeWriting::new("a piston");
    let mut models = Models::answering(answers(wrong("the valve", Some("four"))));
    let mut maker = Maker::default();
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    let WritingEnd::NotRight(left) = end else {
        panic!("{end:?}");
    };
    assert_eq!(left.code, Some((code("three"), frames())));
    assert_eq!(
        left.faults,
        [CodeFault {
            source: FaultSource::Checked,
            text: "the valve".into()
        }]
    );
    assert_eq!(maker.clips, 0);
    assert_eq!(maker.drawn, ["one", "two", "three"]);
}

#[test]
fn a_checker_apart_only_judges_and_the_writer_corrects() {
    let mut writing = CodeWriting::new("a piston");
    let mut models = Models::answering(vec![
        CodeAnswer::Code(code("one")),
        // A checker that writes code all the same is not listened to.
        wrong("the crank", Some("the checker's")),
        CodeAnswer::Code(code("two")),
        wrong("the rod", None),
        CodeAnswer::Code(code("three")),
        CodeAnswer::Right,
    ])
    .apart();
    let mut maker = Maker::default();
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { code, .. } if code.text == "three"));
    assert_eq!(
        models.calls(),
        [
            CodeCall::Write,
            CodeCall::Check,
            CodeCall::Correct,
            CodeCall::Check,
            CodeCall::Correct,
            CodeCall::Check
        ]
    );
    // Each call to who it belongs to, and the correction with everything
    // the check saw and found.
    for asked in &models.asked {
        assert_eq!(asked.apart, asked.call == CodeCall::Check);
    }
    let correction = &models.asked[2];
    assert_eq!(correction.code.as_deref(), Some("shown one"));
    assert_eq!((correction.frames, correction.findings), (6, 1));
    assert_eq!(correction.faults, ["the crank"]);
    assert_eq!(writing.writer(), Some(&author("writer")));
    assert_eq!(writing.checker(), Some(&author("checker")));
    assert_eq!(maker.drawn, ["one", "two", "three"]);
}

#[test]
fn a_refused_code_costs_a_correction_and_goes_back_with_no_frames() {
    let mut writing = CodeWriting::new("a chat");
    let mut maker = Maker {
        draws: vec![refusal("a script")],
        ..Maker::default()
    };
    let mut models = Models::answering(vec![
        CodeAnswer::Code(code("one")),
        CodeAnswer::Code(code("two")),
        CodeAnswer::Right,
    ]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { code, .. } if code.text == "two"));
    assert_eq!(writing.corrections(), 1);
    let correction = &models.asked[1];
    assert_eq!(correction.call, CodeCall::Correct);
    assert_eq!(correction.code.as_deref(), Some("refused, as shown"));
    assert_eq!(correction.frames, 0);
    assert_eq!(correction.faults, ["a script"]);
    // It was not read twice to be sent back.
    assert_eq!(maker.drawn, ["one", "two"]);

    // Refused three times: over, with only the reasons.
    let mut writing = CodeWriting::new("a chat");
    let mut maker = Maker {
        draws: vec![refusal("a"), refusal("b"), refusal("c")],
        ..Maker::default()
    };
    let mut models = Models::answering(vec![
        CodeAnswer::Code(code("one")),
        CodeAnswer::Code(code("two")),
        CodeAnswer::Code(code("three")),
    ]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    let WritingEnd::NotRight(left) = end else {
        panic!("{end:?}");
    };
    assert_eq!(left.code, None);
    assert_eq!(left.faults[0].text, "c");
    assert_eq!(left.faults[0].source, FaultSource::Refused);
}

#[test]
fn cannot_ends_the_writing_with_its_reason() {
    let mut writing = CodeWriting::new("a map of Brazil");
    let mut models = Models::answering(vec![CodeAnswer::Cannot("it asks for a map".into())]);
    let (end, _) = run(&mut writing, &mut Maker::default(), &mut models);
    assert_eq!(
        end,
        WritingEnd::Cannot {
            reason: "it asks for a map".into(),
            left: LeftCode::default()
        }
    );
    assert_eq!(writing.answered(), 1);
}

#[test]
fn a_clip_too_slow_ends_it_with_no_further_call() {
    let mut writing = CodeWriting::new("noise");
    let mut maker = Maker {
        clip: refusal("too slow"),
        ..Maker::default()
    };
    let mut models = Models::answering(vec![CodeAnswer::Code(code("one")), CodeAnswer::Right]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    let WritingEnd::NotRight(left) = end else {
        panic!("{end:?}");
    };
    assert_eq!(left.code, None);
    assert_eq!(left.faults[0].text, "too slow");
    assert_eq!(models.asked.len(), 2);
}

#[test]
fn a_maker_that_cannot_run_costs_nothing_and_goes_on_from_there() {
    let mut writing = CodeWriting::new("a tide");
    let mut maker = Maker {
        draws: vec![Some(MakerFailure::CannotRun("no browser".into()))],
        ..Maker::default()
    };
    let mut models = Models::answering(vec![CodeAnswer::Code(code("one")), CodeAnswer::Right]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    let why = WritingStop::MakerCannotRun("no browser".into());
    assert_eq!(end, WritingEnd::Stopped(why.clone()));
    assert_eq!(writing.stop(), why);
    assert_eq!((writing.corrections(), writing.answered()), (0, 1));
    // Not by itself: only once the user says so.
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert_eq!(end, WritingEnd::Stopped(why));
    writing.go_on();
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { .. }));
    assert_eq!(models.calls(), [CodeCall::Write, CodeCall::Check]);
}

#[test]
fn a_lost_answer_is_sent_again_only_when_the_user_goes_on() {
    for lost_at in 0..2 {
        let mut writing = CodeWriting::new("a tide");
        let mut answers = vec![Ok(CodeAnswer::Code(code("one"))), Ok(CodeAnswer::Right)];
        answers.insert(lost_at, Err(AskFailed::Lost));
        let mut models = Models {
            answers,
            ..Models::answering(Vec::new())
        };
        let mut maker = Maker::default();
        let (end, _) = run(&mut writing, &mut maker, &mut models);
        assert_eq!(end, WritingEnd::Stopped(WritingStop::AnswerLost));
        assert!(writing.lost_an_answer());
        assert_eq!(writing.answered(), lost_at as u8);
        let (end, _) = run(&mut writing, &mut maker, &mut models);
        assert_eq!(end, WritingEnd::Stopped(WritingStop::AnswerLost));
        assert_eq!(models.asked.len(), lost_at + 1);
        writing.go_on();
        let (end, _) = run(&mut writing, &mut maker, &mut models);
        assert!(matches!(end, WritingEnd::Right { .. }));
        // The same call, to the model it belongs to.
        assert_eq!(models.asked[lost_at].call, models.asked[lost_at + 1].call);
        assert_eq!(writing.answered(), 2);
    }
}

#[test]
fn a_job_killed_during_a_call_reads_as_a_lost_answer() {
    let mut writing = CodeWriting::new("a tide");
    let mut models = Models::answering(vec![CodeAnswer::Code(code("one")), CodeAnswer::Right]);
    let (_, log) = run(&mut writing, &mut Maker::default(), &mut models);
    // As saved before each call was sent.
    let sent: Vec<&CodeWriting> = log.0.iter().filter(|saved| saved.sent.is_some()).collect();
    assert_eq!(sent.len(), 2);
    for saved in sent {
        let mut saved = saved.clone();
        assert!(saved.lost_an_answer());
        assert!(!saved.goes_on_by_itself());
        let mut none = Models::answering(Vec::new());
        let (end, _) = run(&mut saved, &mut Maker::default(), &mut none);
        assert_eq!(end, WritingEnd::Stopped(WritingStop::AnswerLost));
        assert!(none.asked.is_empty());
    }
}

#[test]
fn stopped_before_any_call_it_goes_on_without_paying_twice() {
    let answers = || {
        vec![
            CodeAnswer::Code(code("one")),
            wrong("the crank", None),
            CodeAnswer::Code(code("two")),
            wrong("the rod", None),
            CodeAnswer::Code(code("three")),
            wrong("the valve", None),
        ]
    };
    for stop in 0..6 {
        let mut writing = CodeWriting::new("a piston");
        let mut models = Models::answering(answers()).apart();
        models.stop_after = Some(stop);
        let mut maker = Maker::default();
        let (end, _) = run(&mut writing, &mut maker, &mut models);
        assert_eq!(end, WritingEnd::Stopped(WritingStop::Interrupted), "{stop}");
        // Kept as stored, and taken up by the next job.
        let text = serde_json::to_string(&writing).unwrap();
        let mut writing: CodeWriting = serde_json::from_str(&text).unwrap();
        assert!(writing.goes_on_by_itself());
        models.stop_after = None;
        let (end, _) = run(&mut writing, &mut maker, &mut models);
        assert!(
            matches!(&end, WritingEnd::NotRight(left) if left.code.is_some()),
            "{stop}: {end:?}"
        );
        assert_eq!(models.asked.len(), 6);
        // A correction taken up again carries the frames and the finding.
        for asked in models
            .asked
            .iter()
            .filter(|asked| asked.call == CodeCall::Correct)
        {
            assert_eq!((asked.frames, asked.faults.len()), (6, 1));
        }
    }
}

#[test]
fn a_job_cut_after_any_save_never_pays_past_the_limit() {
    // Every state the record was saved in, taken up again with answers
    // that never accept: together never more than the calls allowed.
    let answers = || {
        vec![
            CodeAnswer::Code(code("one")),
            wrong("a", Some("two")),
            wrong("b", Some("three")),
            wrong("c", None),
        ]
    };
    let mut writing = CodeWriting::new("a piston");
    let mut models = Models::answering(answers());
    let (_, log) = run(&mut writing, &mut Maker::default(), &mut models);
    for saved in log.0 {
        let mut saved = saved;
        saved.go_on();
        let mut models = Models::answering(answers().split_off(usize::from(saved.answered())));
        let (end, _) = run(&mut saved, &mut Maker::default(), &mut models);
        assert!(matches!(&end, WritingEnd::NotRight(left) if left.code.is_some()));
        assert_eq!(saved.answered(), 4);
    }
}

#[test]
fn a_checker_that_cannot_answer_stops_it_with_the_code_kept() {
    let mut writing = CodeWriting::new("a tide");
    let mut models = Models::answering(Vec::new()).apart();
    models.answers = vec![
        Ok(CodeAnswer::Code(code("one"))),
        Err(AskFailed::NotAnswered("no key".into())),
        Ok(CodeAnswer::Right),
    ];
    let mut maker = Maker::default();
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert_eq!(
        end,
        WritingEnd::Stopped(WritingStop::NotAnswered("no key".into()))
    );
    assert_eq!(writing.code(), Some(&code("one")));
    // The user made the writer check instead, and went on.
    models.apart = false;
    writing.go_on();
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { .. }));
    assert!(!models.asked[2].apart);
}

#[test]
fn a_correction_owed_stays_the_writers_when_the_checker_changes() {
    let mut writing = CodeWriting::new("a tide");
    let mut models = Models::answering(vec![
        CodeAnswer::Code(code("one")),
        wrong("the moon", None),
        CodeAnswer::Code(code("two")),
        CodeAnswer::Right,
    ])
    .apart();
    models.stop_after = Some(2);
    let mut maker = Maker::default();
    run(&mut writing, &mut maker, &mut models);
    models.stop_after = None;
    models.apart = false;
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { .. }));
    assert_eq!(models.asked[2].call, CodeCall::Correct);
    assert!(!models.asked[2].apart);
}

#[test]
fn a_change_starts_from_the_code_its_frames_and_the_note() {
    let change = CodeChange {
        note: "make the moon larger".into(),
        base: code("kept"),
    };
    let mut writing = CodeWriting::changing("a tide", change.clone());
    let mut maker = Maker::default();
    let mut models = Models::answering(vec![CodeAnswer::Code(code("new")), CodeAnswer::Right]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { code, .. } if code.text == "new"));
    let first = &models.asked[0];
    assert_eq!(first.note.as_deref(), Some("make the moon larger"));
    assert_eq!(first.code.as_deref(), Some("shown kept"));
    assert_eq!(first.frames, 6);
    // The check reads the new one.
    assert_eq!(models.asked[1].code.as_deref(), Some("shown new"));

    // A base this computer can no longer draw is changed without frames.
    let mut writing = CodeWriting::changing("a tide", change);
    let mut maker = Maker {
        draws: vec![refusal("a name no longer allowed")],
        ..Maker::default()
    };
    let mut models = Models::answering(vec![CodeAnswer::Code(code("new")), CodeAnswer::Right]);
    let (end, _) = run(&mut writing, &mut maker, &mut models);
    assert!(matches!(end, WritingEnd::Right { .. }));
    assert_eq!(models.asked[0].frames, 0);
    assert_eq!(writing.corrections(), 0);
}

/// Picks the next of a run's outcomes from a list that every run of the
/// walk below gives another way.
struct Walk {
    picks: Vec<(usize, usize)>,
    at: usize,
}

impl Walk {
    fn pick(&mut self, of: usize) -> usize {
        if self.at == self.picks.len() {
            self.picks.push((0, of));
        }
        let pick = self.picks[self.at].0;
        self.at += 1;
        pick
    }

    /// The next path, or `None` once every one was walked.
    fn next(mut self) -> Option<Self> {
        while let Some((pick, of)) = self.picks.pop() {
            if pick + 1 < of {
                self.picks.push((pick + 1, of));
                self.at = 0;
                return Some(self);
            }
        }
        None
    }
}

struct AnyMaker<'a>(&'a std::cell::RefCell<Walk>);

impl SceneMaker for AnyMaker<'_> {
    type Clip = ();

    fn draw(&mut self, _: &SceneCode, _: bool) -> Result<DrawnCode, MakerFailure> {
        match self.0.borrow_mut().pick(2) {
            0 => Ok(DrawnCode {
                frames: frames(),
                ..DrawnCode::default()
            }),
            _ => Err(MakerFailure::Code {
                shown: String::new(),
                reasons: vec!["no".into()],
            }),
        }
    }

    fn clip(&mut self, _: &SceneCode) -> Result<(), MakerFailure> {
        Ok(())
    }
}

struct AnyModels<'a>(&'a std::cell::RefCell<Walk>, bool, Vec<CodeCall>);

impl SceneModels for AnyModels<'_> {
    fn checks_apart(&self) -> bool {
        self.1
    }

    fn should_stop(&self) -> bool {
        false
    }

    fn ask(&mut self, request: &CodeRequest<'_>) -> Result<(CodeAnswer, CodeAuthor), AskFailed> {
        self.2.push(request.call);
        let mut walk = self.0.borrow_mut();
        let answer = match request.call {
            CodeCall::Write | CodeCall::Correct => match walk.pick(3) {
                0 => CodeAnswer::Code(code("x")),
                1 => CodeAnswer::Cannot("no".into()),
                _ => CodeAnswer::Malformed("?".into()),
            },
            CodeCall::Check => match walk.pick(4) {
                0 => CodeAnswer::Right,
                1 => wrong("w", Some("y")),
                2 => wrong("w", None),
                _ => CodeAnswer::Malformed("?".into()),
            },
        };
        Ok((answer, author("any")))
    }
}

#[test]
fn no_path_has_more_than_four_answered_calls_or_a_third_correction() {
    for (apart, most) in [(false, 4), (true, 6)] {
        let mut walk = Some(Walk {
            picks: Vec::new(),
            at: 0,
        });
        let (mut paths, mut longest) = (0, 0);
        while let Some(this) = walk {
            let cell = std::cell::RefCell::new(this);
            let mut writing = CodeWriting::new("anything");
            let mut models = AnyModels(&cell, apart, Vec::new());
            let end = writing
                .run(&mut AnyMaker(&cell), &mut models, &mut Log::default())
                .unwrap();
            assert!(!matches!(end, WritingEnd::Stopped(_)));
            let calls = models.2;
            assert!(calls.len() <= most, "{calls:?}");
            assert_eq!(calls.len(), usize::from(writing.answered()));
            assert!(writing.corrections() <= MAX_CORRECTIONS, "{calls:?}");
            assert!(
                calls
                    .iter()
                    .filter(|call| **call == CodeCall::Correct)
                    .count()
                    <= 2
            );
            longest = longest.max(calls.len());
            paths += 1;
            walk = cell.into_inner().next();
        }
        assert_eq!(longest, most);
        assert!(paths > 50, "{paths}");
    }
}

fn total(calls: &SizedCalls, of: SizedCall) -> f64 {
    calls
        .iter()
        .filter(|(kind, _)| *kind == of)
        .map(|(_, count)| count)
        .sum()
}

#[test]
fn what_is_left_is_the_spikes_rate_and_at_most_four_calls_or_six() {
    let fresh = calls_left(None, false, false);
    assert_eq!(
        fresh.highest,
        [
            (SizedCall::Write, 1.0),
            (SizedCall::JudgeAndCorrect, 2.0),
            (SizedCall::Judge, 1.0)
        ]
    );
    // 0.85 corrections and 1.85 frame checks a scene.
    assert!((total(&fresh.usual, SizedCall::JudgeAndCorrect) - 0.85).abs() < 1e-9);
    assert!((total(&fresh.usual, SizedCall::Judge) - 1.0).abs() < 1e-9);

    let apart = calls_left(None, false, true);
    assert_eq!(total(&apart.highest, SizedCall::Judge), 3.0);
    assert_eq!(total(&apart.highest, SizedCall::Correct), 2.0);
    assert!((total(&apart.usual, SizedCall::Judge) - 1.85).abs() < 1e-9);
    assert!((total(&apart.usual, SizedCall::Correct) - 0.85).abs() < 1e-9);

    // A change is written from the frames too.
    let change = calls_left(None, true, false);
    assert_eq!(total(&change.highest, SizedCall::WriteFromFrames), 1.0);

    // Of one that stopped, only what is not paid yet.
    let mut writing = CodeWriting::new("a tide");
    let mut models = Models::answering(vec![
        CodeAnswer::Code(code("one")),
        wrong("the moon", Some("two")),
    ]);
    models.stop_after = Some(2);
    run(&mut writing, &mut Maker::default(), &mut models);
    let left = calls_left(Some(&writing), false, false);
    assert_eq!(
        left.highest,
        [(SizedCall::JudgeAndCorrect, 1.0), (SizedCall::Judge, 1.0)]
    );

    // An accepted one has its clip left, which is free.
    let mut writing = CodeWriting::new("a tide");
    let mut maker = Maker {
        clip: Some(MakerFailure::CannotRun("no browser".into())),
        ..Maker::default()
    };
    let mut models = Models::answering(vec![CodeAnswer::Code(code("one")), CodeAnswer::Right]);
    run(&mut writing, &mut maker, &mut models);
    assert_eq!(
        calls_left(Some(&writing), false, false),
        WritingLeft {
            usual: Vec::new(),
            highest: Vec::new()
        }
    );
}
