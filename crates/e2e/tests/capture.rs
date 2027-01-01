//! The capture run (#540) from its command line: what it refuses before it
//! asks anything, and a rehearsal whose recordings answer the next one.
#![cfg(feature = "qa-capture")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const KEYS: &str = "QA_ANTHROPIC_API_KEY=planted-key-0001-abcdefghij
QA_OPENAI_API_KEY=planted-key-0002-abcdefghij
QA_GEMINI_API_KEY=planted-key-0003-abcdefghij
QA_ELEVENLABS_API_KEY=planted-key-0004-abcdefghij
QA_KLING_API_KEY=planted-key-0005-abcdefghij
QA_TYPESAFE_API_KEY=planted-key-0006-abcdefghij
QA_YOUTUBE_API_KEY=planted-key-0007-abcdefghij
QA_HIGGSFIELD_KEY_ID=planted-key-0008-abcdefghij
QA_HIGGSFIELD_KEY_SECRET=planted-key-0009-abcdefghij
";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `capture` in `root` with `input` on its standard input: whether it
/// ended well, and all it said.
fn capture(root: &Path, args: &[&str], input: &str, set: &[(&str, &str)]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bardo-e2e"));
    command
        .arg("capture")
        .args(args)
        .current_dir(root)
        .env_remove("BARDO_QA_CASSETTES")
        .envs(set.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Where a run from the repository finds it.
    if std::env::var_os("BARDO_FFMPEG_DIR").is_none() {
        command.env(
            "BARDO_FFMPEG_DIR",
            repository().canonicalize().unwrap().join(".ffmpeg/bin"),
        );
    }
    let mut child = command.spawn().unwrap();
    // One that refuses before it reads its input closes it.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let ended = child.wait_with_output().unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&ended.stdout),
        String::from_utf8_lossy(&ended.stderr)
    );
    (ended.status.success(), said)
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// What a capture reads of the repository, in a folder of the test's own.
fn small_repository() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for part in [
        "e2e/qa",
        "crates/ai/tests/fixtures",
        "crates/banks/fixtures",
        "crates/app/data",
        "crates/publish/tests/fixtures",
    ] {
        copy(&repository().join(part), &folder.path().join(part));
    }
    folder
}

#[test]
fn a_real_run_asks_nothing_until_everything_is_in_place() {
    let folder = tempfile::tempdir().unwrap();
    let out = folder.path().join("out");
    let out = out.to_str().unwrap();
    let root = repository();
    let network = ("BARDO_QA_CASSETTES", "network");
    let refused = |args: &[&str], set: &[(&str, &str)]| {
        let args = [&["run", "--out", out, "--only", "jev"][..], args].concat();
        let (well, said) = capture(&root, &args, KEYS, set);
        assert!(!well, "{said}");
        assert!(said.contains("nothing was asked"), "{said}");
        assert!(!said.contains("planted-key"), "{said}");
        assert!(!Path::new(out).exists(), "it had begun");
        said
    };
    let today = jiff::Timestamp::now().to_string()[..10].to_owned();
    assert!(refused(&[], &[network]).contains("price page"));
    assert!(refused(&["--prices-read", "2026-01-01"], &[network]).contains("two days"));
    let read = ["--prices-read", today.as_str()];
    assert!(refused(&read, &[]).contains("BARDO_QA_CASSETTES"));
    let seen = ("QA_OPENAI_API_KEY", "planted-key-0002-abcdefghij");
    assert!(refused(&read, &[network, seen]).contains("environment"));
    assert!(refused(&read, &[network]).contains("interview"));
}

#[test]
fn a_rehearsal_s_recordings_answer_the_next_one() {
    let repository = small_repository();
    let root = repository.path();
    let steps = "key-checks,jev,claude-text,gemini-text,openai-research,kling-clip,higgsfield-clip";
    let made = "gemini-pictures";
    let (well, said) = capture(
        root,
        &[
            "rehearse",
            "--out",
            "first",
            "--only",
            &format!("{made},{steps}"),
        ],
        "",
        &[],
    );
    assert!(well, "{said}");

    // The gate passes what a rehearsal made, and stops a key.
    let (well, said) = capture(root, &["gate", "--out", "first"], KEYS, &[]);
    assert!(well, "{said}");
    let hidden = root.join("first/result/evidence/jev/note.txt");
    std::fs::create_dir_all(hidden.parent().unwrap()).unwrap();
    std::fs::write(&hidden, "?key=planted-key-0006-abcdefghij&x=1").unwrap();
    let (well, said) = capture(root, &["gate", "--out", "first"], KEYS, &[]);
    assert!(!well && said.contains("note.txt"), "{said}");
    assert!(!said.contains("planted-key"), "{said}");
    // Only the shape of a key: that file stays behind and the rest may go.
    std::fs::write(&hidden, format!("sk-ant-{}", "a1b2c3d4".repeat(6))).unwrap();
    let (well, said) = capture(root, &["gate", "--out", "first"], KEYS, &[]);
    assert!(well && said.contains("1 set aside"), "{said}");
    assert!(
        !hidden.exists()
            && root
                .join("first/result/evidence/jev/requests.jsonl")
                .exists()
    );
    let (well, said) = capture(root, &["gate", "--out", "first"], "", &[]);
    assert!(!well, "a gate with no key to look for passed: {said}");

    let (well, said) = capture(root, &["merge", "first/result/cassettes"], "", &[]);
    assert!(well && said.contains("jev-answers"), "{said}");
    let (well, said) = capture(root, &["plan"], "", &[]);
    assert!(well && said.contains("captured already"), "{said}");
    // What was recorded answers the same requests.
    let again = [
        "rehearse",
        "--out",
        "second",
        "--only",
        steps,
        "--again",
        steps,
        "--made",
        "first/result/made",
    ];
    let (well, said) = capture(root, &again, "", &[]);
    assert!(well, "{said}");
}
