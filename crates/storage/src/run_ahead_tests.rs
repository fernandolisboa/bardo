use std::time::Duration;

use bardo_domain::{
    HaltReason, Job, JobId, JobKind, JobRepository, RISK_STATEMENT, RunHalt, Stage, StepKind,
};

use super::*;
use crate::highlight_video::tests::{Made, made};

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn run(made: &Made, started: u64) -> RunAhead {
    RunAhead {
        id: RunAheadId::new(),
        project: made.video.project,
        owner: made.store.owner,
        channel: Some(ChannelId::new()),
        owner_project: None,
        choices: RunAheadChoices {
            last: Stage::Dossier,
            research: true,
            ..RunAheadChoices::default()
        },
        accepted: AcceptedRisks {
            at: at(started),
            statement: RISK_STATEMENT,
        },
        state: RunState::Going,
        left_out: Vec::new(),
        posting: None,
        started_at: at(started),
        continued_at: None,
        ended_at: None,
        closed: false,
    }
}

fn delete_video(db: &Database, project: VideoProjectId) {
    db.conn()
        .execute(
            "DELETE FROM video_project WHERE id = ?1",
            [project.to_string()],
        )
        .unwrap();
}

fn rows(db: &Database, table: &str) -> i64 {
    db.conn()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

#[test]
fn a_video_has_one_run_going_and_the_latest_is_the_one_shown() {
    let made = made();
    let (db, owner) = (&made.store.db, made.store.owner);
    let mut first = run(&made, 10);
    assert!(db.start_run(&first).unwrap());
    assert_eq!(db.run(first.id).unwrap(), Some(first.clone()));
    // Another while it goes: nothing is saved.
    assert!(!db.start_run(&run(&made, 11)).unwrap());
    assert_eq!(rows(db, "run_ahead"), 1);
    assert_eq!(db.runs_going(owner).unwrap(), std::slice::from_ref(&first));

    first.state = RunState::Halted(RunHalt::new(HaltReason::Yours {
        step: StepKind::RecordNarration,
    }));
    first.ended_at = Some(at(12));
    first.continued_at = Some(at(11));
    first.left_out = vec![bardo_domain::BlockedNetwork {
        network: bardo_domain::Network::TikTok,
        gate: bardo_domain::Gate::NoEncoder(bardo_domain::VideoCodec::Hevc),
    }];
    first.posting = Some(RunPosting {
        accepted: AcceptedRisks {
            at: at(9),
            statement: 1,
        },
        accounts: vec![bardo_domain::PostTo {
            network: bardo_domain::Network::YouTube,
            account: bardo_domain::NetworkAccountId::new(),
            channel: "Quiet Orbit".into(),
            destination: "UC1".into(),
        }],
        left_out: Vec::new(),
    });
    db.save_run(&first).unwrap();
    assert_eq!(db.run(first.id).unwrap(), Some(first.clone()));
    assert!(db.runs_going(owner).unwrap().is_empty());
    assert_eq!(db.runs_open(owner).unwrap(), std::slice::from_ref(&first));

    // A new one closes the one before, even in the same instant.
    let second = run(&made, 10);
    assert!(db.start_run(&second).unwrap());
    assert!(db.run(first.id).unwrap().unwrap().closed);
    assert_eq!(db.latest_run(second.project).unwrap(), Some(second.clone()));
    assert_eq!(db.runs_open(owner).unwrap(), [second]);
}

#[test]
fn steps_keep_their_order_and_what_was_settled() {
    let made = made();
    let db = &made.store.db;
    let run = run(&made, 10);
    db.start_run(&run).unwrap();
    let step = |kind, job, things: &str| RunAheadStep {
        kind,
        things: things.into(),
        job,
        at: at(11),
        settled: false,
    };
    let mut steps = vec![
        step(RunStepKind::Research, Some(JobId::new()), ""),
        step(RunStepKind::ConfirmEntries, None, "a,b"),
        step(RunStepKind::WriteScript, Some(JobId::new()), ""),
    ];
    for step in &steps {
        db.add_run_step(run.id, step).unwrap();
    }
    assert_eq!(db.run_steps(run.id).unwrap(), steps);
    steps[2].settled = true;
    db.settle_run_steps(run.id, &steps).unwrap();
    assert_eq!(db.run_steps(run.id).unwrap(), steps);
}

#[test]
fn a_job_names_the_run_ahead_that_queued_it() {
    let made = made();
    let (db, owner) = (&made.store.db, made.store.owner);
    let run = run(&made, 10);
    db.start_run(&run).unwrap();
    let payload = format!(r#"{{"project":"{}"}}"#, run.project);
    let mut job =
        Job::new(owner, JobKind::ScriptGeneration, payload.as_str()).of_run_ahead(Some(run.id));
    db.save(&job).unwrap();
    // A later save, by whoever runs it, keeps it.
    job.start(at(12)).unwrap();
    db.save(&job).unwrap();
    let saved = JobRepository::job(db, job.id()).unwrap().unwrap();
    assert_eq!(saved.run_ahead(), Some(run.id));
    // One of a run ahead that is gone is still a job.
    let other = Job::new(owner, JobKind::ScriptGeneration, payload.as_str())
        .of_run_ahead(Some(RunAheadId::new()));
    db.save(&other).unwrap();
    assert_eq!(
        JobRepository::job(db, other.id())
            .unwrap()
            .unwrap()
            .run_ahead(),
        None
    );
}

#[test]
fn a_thing_once_seen_stays_seen_and_all_of_it_goes_with_the_video() {
    let made = made();
    let db = &made.store.db;
    let run = run(&made, 10);
    db.start_run(&run).unwrap();
    db.add_run_step(
        run.id,
        &RunAheadStep {
            kind: RunStepKind::WriteScript,
            things: String::new(),
            job: None,
            at: at(10),
            settled: false,
        },
    )
    .unwrap();
    let thing = |kind| UnseenThing {
        kind,
        id: Uuid::new_v4(),
    };
    let unseen = |thing| Unseen {
        project: run.project,
        thing,
        run: Some(run.id),
        made_at: at(11),
        seen: None,
    };
    let entry = unseen(thing(UnseenKind::DossierEntry));
    let script = unseen(thing(UnseenKind::Script));
    db.note_unseen(&[entry.clone(), script.clone()]).unwrap();
    assert_eq!(
        db.unseen(run.project).unwrap(),
        [entry.clone(), script.clone()]
    );

    let mark = |how, seconds| {
        // One that was never noted is not made up.
        let things = [entry.thing, thing(UnseenKind::Script)];
        db.mark_seen(run.project, &things, at(seconds), how)
            .unwrap();
    };
    mark(SeenHow::Edited, 12);
    mark(SeenHow::Marked, 13);
    db.note_unseen(std::slice::from_ref(&entry)).unwrap();
    let seen = Unseen {
        seen: Some((at(12), SeenHow::Edited)),
        ..entry
    };
    assert_eq!(db.unseen(run.project).unwrap(), [seen, script.clone()]);

    delete_video(db, run.project);
    for table in ["run_ahead", "run_ahead_step", "unseen"] {
        assert_eq!(rows(db, table), 0, "{table}");
    }
    // A job that ends after its video was deleted brings nothing back.
    db.note_unseen(&[script]).unwrap();
    assert_eq!(rows(db, "unseen"), 0);
}

#[test]
fn a_channel_keeps_its_last_choices_and_loose_videos_theirs() {
    let made = made();
    let (db, owner) = (&made.store.db, made.store.owner);
    assert_eq!(db.last_run_choices(owner, None).unwrap(), None);
    let choices = run(&made, 1).choices;
    db.save_last_run_choices(owner, None, &RunAheadChoices::default())
        .unwrap();
    db.save_last_run_choices(owner, None, &choices).unwrap();
    assert_eq!(db.last_run_choices(owner, None).unwrap(), Some(choices));
    assert_eq!(
        db.last_run_choices(owner, Some(ChannelId::new())).unwrap(),
        None
    );
}

#[test]
fn a_run_ahead_in_a_restored_backup_waits_to_be_asked() {
    let made = made();
    let db = &made.store.db;
    let run = run(&made, 10);
    db.start_run(&run).unwrap();
    // The backup itself keeps it as it was.
    crate::backup::clean(&db.conn(), None).unwrap();
    assert!(db.run(run.id).unwrap().unwrap().is_going());
    crate::backup::clean(&db.conn(), Some(at(50))).unwrap();
    let restored = db.run(run.id).unwrap().unwrap();
    assert_eq!(
        restored.state,
        RunState::Halted(RunHalt::new(HaltReason::Stopped))
    );
    assert!(restored.can_continue());
    assert_eq!(restored.ended_at, Some(at(50)));
}
