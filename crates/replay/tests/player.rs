//! Which recording answers a request, and what the log remembers.

use std::path::Path;

use bardo_replay::{Answer, Cassettes, LOG, NoAnswer, Player, Request, fits, report};

/// A folder with `cassettes`; each answer `a`, `b`, ... is a plain 200
/// whose body is its name.
fn folder(cassettes: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c", "d"] {
        std::fs::write(
            folder.path().join(format!("{name}.http")),
            format!("HTTP/1.1 200 OK\ncontent-type: text/plain\n\n{name}"),
        )
        .unwrap();
    }
    std::fs::write(folder.path().join("cassettes.toml"), cassettes).unwrap();
    folder
}

/// A cassette of steps, each `(method, path, extra, answer)`.
fn cassette(id: &str, extra: &str, steps: &[(&str, &str, &str, &str)]) -> String {
    let mut text = format!(
        "[[cassette]]\nid = \"{id}\"\ncall = \"a call\"\norigin = \"written\"\ncapture = true\n{extra}\n"
    );
    for (method, path, extra, answer) in steps {
        text.push_str(&format!(
            "[[cassette.step]]\nmethod = \"{method}\"\nhost = \"api.example.com\"\npath = \"{path}\"\nanswer = \"{answer}.http\"\n{extra}\n"
        ));
    }
    text
}

fn ask(folder: &Path, method: &str, address: &str) -> Result<String, NoAnswer> {
    send(folder, method, address, &[], b"")
}

/// As a Bardo just started would: a new player each time.
fn send(
    folder: &Path,
    method: &str,
    address: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<String, NoAnswer> {
    let url = format!("https://api.example.com{address}");
    Player::open(folder)
        .answer(&Request {
            method,
            url: &url,
            headers,
            body,
        })
        .map(|answer: Answer| String::from_utf8(answer.body).unwrap())
}

fn unmatched(answer: Result<String, NoAnswer>) -> String {
    match answer {
        Err(NoAnswer::Unmatched(why)) => why,
        other => panic!("{other:?}"),
    }
}

/// Each request opens the folder anew, so this is also a Bardo closed and
/// opened again between any two.
#[test]
fn a_cassette_plays_its_steps_in_order_across_restarts() {
    let folder = folder(&cassette(
        "clip",
        "",
        &[
            ("POST", "/clips", "", "a"),
            ("GET", "/clips/{id}", "", "b"),
            ("GET", "/clips/{id}", "", "c"),
        ],
    ));
    let at = folder.path();
    assert_eq!(ask(at, "POST", "/clips").unwrap(), "a");
    assert_eq!(ask(at, "GET", "/clips/7").unwrap(), "b");
    assert_eq!(ask(at, "GET", "/clips/7").unwrap(), "c");
    // Played to its end: a third question has no answer.
    unmatched(ask(at, "GET", "/clips/7"));
    // From its start again.
    assert_eq!(ask(at, "POST", "/clips").unwrap(), "a");
    assert_eq!(ask(at, "GET", "/clips/7").unwrap(), "b");

    let report = report(at).unwrap();
    assert_eq!(report.requests, 6);
    assert_eq!(report.unmatched.len(), 1);
    assert_eq!(report.unfinished, ["clip"], "the second play stopped early");
}

#[test]
fn two_plays_at_once_each_go_on() {
    let folder = folder(&cassette(
        "clip",
        "",
        &[("POST", "/clips", "", "a"), ("GET", "/clips/1", "", "b")],
    ));
    let at = folder.path();
    ask(at, "POST", "/clips").unwrap();
    ask(at, "POST", "/clips").unwrap();
    assert_eq!(ask(at, "GET", "/clips/1").unwrap(), "b");
    assert_eq!(ask(at, "GET", "/clips/1").unwrap(), "b");
    unmatched(ask(at, "GET", "/clips/1"));
    assert!(report(at).unwrap().unfinished.is_empty());
}

#[test]
fn a_step_marked_many_answers_until_the_next_one_comes() {
    let folder = folder(&cassette(
        "upload",
        "",
        &[
            ("POST", "/start", "", "a"),
            ("PUT", "/part", "many = true", "b"),
            ("POST", "/end", "", "c"),
        ],
    ));
    let at = folder.path();
    ask(at, "POST", "/start").unwrap();
    for _ in 0..3 {
        assert_eq!(ask(at, "PUT", "/part").unwrap(), "b");
    }
    assert_eq!(ask(at, "POST", "/end").unwrap(), "c");
    unmatched(ask(at, "PUT", "/part"));

    // None at all: a file sent in one piece.
    ask(at, "POST", "/start").unwrap();
    assert_eq!(ask(at, "POST", "/end").unwrap(), "c");
}

/// A refusal first, then what works: the order of the list decides, and
/// `plays` lets the next one through.
#[test]
fn the_first_cassette_with_plays_left_answers() {
    let folder = folder(&format!(
        "{}{}",
        cassette("busy", "plays = 2", &[("POST", "/text", "", "a")]),
        cassette("text", "plays = 1", &[("POST", "/text", "", "b")]),
    ));
    let at = folder.path();
    let answers: Vec<String> = (0..3).map(|_| ask(at, "POST", "/text").unwrap()).collect();
    assert_eq!(answers, ["a", "a", "b"]);
    let why = unmatched(ask(at, "POST", "/text"));
    assert!(why.contains("played out: busy, text"), "{why}");
}

#[test]
fn the_fields_named_decide_and_the_nearest_miss_is_said() {
    let folder = folder(&cassette(
        "text",
        "",
        &[(
            "POST",
            "/text",
            r#"query = { alt = "sse" }
headers = { x-step = "start" }
body = { "/model" = "big-{version}", "/tools" = { present = false }, "/stream" = true, "/n" = 2, "/input" = { contains = "input_image" } }"#,
            "a",
        )],
    ));
    let at = folder.path();
    let good = r#"{"model":"big-6.3","stream":true,"n":2,"input":[{"type":"input_image"}]}"#;
    let try_with = |address: &str, step: &str, body: &str| {
        send(at, "POST", address, &[("X-Step", step)], body.as_bytes())
    };
    assert_eq!(try_with("/text?alt=sse", "start", good).unwrap(), "a");
    for (address, step, body, said) in [
        ("/text", "start", good.to_owned(), "query `alt`"),
        ("/text?alt=sse", "end", good.to_owned(), "header `x-step`"),
        (
            "/text?alt=sse",
            "start",
            good.replace("big", "small"),
            "body `/model` is not \"big-{version}\"",
        ),
        (
            "/text?alt=sse",
            "start",
            good.replace("\"n\"", "\"tools\":[],\"n\""),
            "body `/tools` is not absent",
        ),
        (
            "/text?alt=sse",
            "start",
            good.replace("true", "false"),
            "body `/stream` is not true",
        ),
        (
            "/text?alt=sse",
            "start",
            good.replace(":2", ":3"),
            "body `/n` is not 2",
        ),
        (
            "/text?alt=sse",
            "start",
            good.replace("input_image", "input_text"),
            "body `/input` is not a text with \"input_image\"",
        ),
    ] {
        let why = unmatched(try_with(address, step, &body));
        assert!(why.contains("nearest: text step 1"), "{why}");
        assert!(why.contains(said), "{why} should say {said}");
    }
}

#[test]
fn forms_are_read_by_the_names_of_their_fields() {
    let folder = folder(&format!(
        "{}{}",
        cassette(
            "token",
            "",
            &[(
                "POST",
                "/token",
                r#"body = { "/grant_type" = "refresh_token" }"#,
                "a"
            )],
        ),
        cassette(
            "sound",
            "",
            &[(
                "POST",
                "/sound",
                r#"body = { "/model_id" = "scribe", "/file" = { present = true } }"#,
                "b",
            )],
        ),
    ));
    let at = folder.path();
    let form = [("content-type", "application/x-www-form-urlencoded")];
    let refresh = b"grant_type=refresh_token&refresh_token=abc";
    assert_eq!(send(at, "POST", "/token", &form, refresh).unwrap(), "a");
    unmatched(send(at, "POST", "/token", &form, b"grant_type=code"));

    let form = [("Content-Type", "multipart/form-data; boundary=xx")];
    let sound = b"--xx\r\nContent-Disposition: form-data; name=\"model_id\"\r\n\r\nscribe\r\n--xx\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.mp3\"\r\nContent-Type: audio/mpeg\r\n\r\n\xff\xfb\r\n--xx--\r\n";
    assert_eq!(send(at, "POST", "/sound", &form, sound).unwrap(), "b");
}

#[test]
fn a_pattern_stands_for_one_piece_of_a_path() {
    assert!(fits("/v1/{id}/audio", "/v1/abc/audio", true));
    assert!(!fits("/v1/{id}/audio", "/v1/a/b/audio", true));
    assert!(!fits("/v1/{id}/audio", "/v1//audio", true), "never nothing");
    assert!(!fits("/v1/{id}", "/v1/abc/audio", true));
    assert!(fits("/files/{rest...}", "/files/a/b/c.jpg", true));
    assert!(fits("/files/{rest...}.mp4", "/files/a/b.mp4", true));
    assert!(!fits("/files/{rest...}.mp4", "/files/a/b.jpg", true));
    assert!(!fits("/m/{model}:go", "/m/a:stop", true));
    assert!(fits("/m/{big|small-2}:go", "/m/small-2:go", true));
    assert!(!fits("/m/{big|small-2}:go", "/m/quick:go", true));
}

#[test]
fn a_recorded_failure_is_played_as_one() {
    let text = cassette("lost", "", &[("POST", "/clips", "", "a")])
        .replace("answer = \"a.http\"", "fails = \"unanswered\"")
        + &cassette("gone", "", &[("GET", "/clips", "", "a")])
            .replace("answer = \"a.http\"", "fails = \"not-sent\"");
    let folder = folder(&text);
    let at = folder.path();
    assert!(matches!(
        ask(at, "POST", "/clips"),
        Err(NoAnswer::Unanswered(_))
    ));
    assert!(matches!(
        ask(at, "GET", "/clips"),
        Err(NoAnswer::NotSent(_))
    ));
    assert!(report(at).unwrap().unmatched.is_empty());
}

#[test]
fn media_takes_the_place_of_a_recordings_bytes() {
    let folder = folder(&format!(
        "{}{}",
        cassette(
            "inside",
            "",
            &[(
                "GET",
                "/inside",
                r#"media = { file = "p.png", at = "/data/0" }"#,
                "j"
            )],
        ),
        cassette(
            "whole",
            "",
            &[("GET", "/whole", r#"media = { file = "p.png" }"#, "a")]
        ),
    ));
    let at = folder.path();
    std::fs::write(
        at.join("j.http"),
        "HTTP/1.1 200 OK\r\ncontent-length: 3\r\n\r\n{\"data\":[\"AAAA\"]}",
    )
    .unwrap();
    std::fs::write(at.join("p.png"), "picture").unwrap();
    assert_eq!(ask(at, "GET", "/whole").unwrap(), "picture");
    let answer = Player::open(at)
        .answer(&Request {
            method: "GET",
            url: "https://api.example.com/inside",
            headers: &[],
            body: b"",
        })
        .unwrap();
    assert_eq!(answer.body, br#"{"data":["cGljdHVyZQ=="]}"#);
    assert_eq!(
        answer.headers,
        [("content-length".to_owned(), answer.body.len().to_string())]
    );
}

/// A folder that cannot be played refuses everything: falling through to
/// the network would spend money in a run that promised not to.
#[test]
fn a_folder_that_cannot_be_played_refuses_every_request() {
    let empty = tempfile::tempdir().unwrap();
    let why = unmatched(ask(empty.path(), "GET", "/x"));
    assert!(why.contains("cassettes.toml"), "{why}");

    let missing = empty.path().join("nowhere");
    unmatched(ask(&missing, "GET", "/x"));

    let broken = folder(&cassette("x", "", &[("GET", "/x", "", "nothing-here")]));
    let why = unmatched(ask(broken.path(), "GET", "/x"));
    assert!(why.contains("nothing-here.http is missing"), "{why}");
}

#[test]
fn the_log_keeps_no_key_and_survives_a_torn_line() {
    let folder = folder(&cassette(
        "steps",
        "",
        &[("POST", "/a", "", "a"), ("POST", "/a", "", "b")],
    ));
    let at = folder.path();
    let headers = [
        ("Authorization", "Bearer sk-very-secret-1234"),
        ("content-type", "application/json"),
    ];
    let body = br#"{"client_secret":"another-secret-5678","prompt":"a lighthouse","content":[{"url":"https://bucket.example.com/a(1).mp4?name='x'&X-Credential=AKsecret-1&X-Signature=secret-2"}]}"#;
    let address = "/a?api_key=third-secret-9012&page=1";
    assert_eq!(send(at, "POST", address, &headers, body).unwrap(), "a");
    let log = std::fs::read_to_string(at.join(LOG)).unwrap();
    assert!(!log.contains("secret-"), "{log}");
    for kept in [
        "…1234",
        "…5678",
        "…9012",
        "a lighthouse",
        "a(1).mp4?…",
        "\"page\":\"1\"",
    ] {
        assert!(log.contains(kept), "{kept} in {log}");
    }

    // A process ended in the middle of writing.
    std::fs::write(at.join(LOG), format!("{log}{{\"at_ms\":17")).unwrap();
    assert_eq!(send(at, "POST", address, &headers, body).unwrap(), "b");
    let log = std::fs::read_to_string(at.join(LOG)).unwrap();
    assert_eq!(log.lines().count(), 3, "{log}");
    let report = report(at).unwrap();
    assert_eq!((report.requests, report.unreadable), (2, 1));
}

#[test]
fn what_makes_a_cassette_unusable_is_said() {
    let folder = folder("");
    for (text, said) in [
        (
            cassette("x", "", &[("GET", "/x", "", "a")]).repeat(2),
            "two cassettes share this id",
        ),
        (
            cassette("X", "", &[("GET", "/x", "", "a")]),
            "an id is lowercase",
        ),
        (cassette("x", "step = []", &[]), "no step"),
        (
            cassette("x", "plays = 0", &[("GET", "/x", "", "a")]),
            "never be played",
        ),
        (
            cassette(
                "x",
                "captured_on = \"2026-12-30\"",
                &[("GET", "/x", "", "a")],
            ),
            "a captured cassette says its day",
        ),
        (
            cassette("x", "why_not_captured = \"no\"", &[("GET", "/x", "", "a")]),
            "why it is not captured",
        ),
        (
            cassette("x", "", &[("GET", "/x?a=b", "", "a")]),
            "leaves the query out",
        ),
        (
            cassette("x", "", &[("GET", "/x", "", "../a")]),
            "leaves the folder",
        ),
        (
            cassette("x", "", &[("GET", "/x", "fails = \"not-sent\"", "a")]),
            "an `answer` or `fails`",
        ),
    ] {
        let cassettes: Cassettes = toml::from_str(&text).unwrap();
        let problems = cassettes.problems(folder.path()).join("; ");
        assert!(problems.contains(said), "{said}: {problems}");
    }
}

#[test]
fn a_process_told_of_no_folder_refuses_every_request() {
    let answer = Player::untold().answer(&Request {
        method: "GET",
        url: "https://api.example.com/x",
        headers: &[],
        body: b"",
    });
    let why = unmatched(answer.map(|_| String::new()));
    assert!(why.contains("BARDO_QA_CASSETTES is not set"), "{why}");
}

/// A reference Bardo made up, looked for after a restart.
#[test]
fn an_answer_gives_back_what_an_earlier_step_was_sent() {
    let text = cassette(
        "dub",
        "",
        &[
            ("POST", "/dubs", "", "a"),
            (
                "GET",
                "/dubs",
                "echo = { step = 1, field = \"/reference\", at = \"/dubs/0/reference\" }",
                "b",
            ),
        ],
    );
    let folder = folder(&text);
    let at = folder.path();
    std::fs::write(
        at.join("b.http"),
        "HTTP/1.1 200 OK\n\n{\"dubs\":[{\"reference\":\"theirs\"}]}",
    )
    .unwrap();
    let order = |reference: &str| {
        send(
            at,
            "POST",
            "/dubs",
            &[("content-type", "application/json")],
            format!("{{\"reference\":\"{reference}\"}}").as_bytes(),
        )
    };
    for reference in ["first", "second"] {
        order(reference).unwrap();
        let listed = ask(at, "GET", "/dubs").unwrap();
        assert!(listed.contains(reference), "{listed}");
    }

    let early = text.replace("step = 1", "step = 2");
    let early: Cassettes = toml::from_str(&early).unwrap();
    let problems = early.problems(at).join("; ");
    assert!(problems.contains("echoes a step before it"), "{problems}");
}

#[test]
fn what_a_model_said_goes_in_an_answer_as_it_is() {
    let folder = folder(&cassette(
        "said",
        "",
        &[(
            "GET",
            "/said",
            r#"media = { file = "s.json", at = "/content/0/text" }"#,
            "j",
        )],
    ));
    let at = folder.path();
    std::fs::write(
        at.join("j.http"),
        "HTTP/1.1 200 OK\r\n\r\n{\"content\":[{\"text\":\"\"}]}",
    )
    .unwrap();
    std::fs::write(at.join("s.json"), "{\"findings\": []}").unwrap();
    let answer: serde_json::Value =
        serde_json::from_str(&ask(at, "GET", "/said").unwrap()).unwrap();
    assert_eq!(answer["content"][0]["text"], "{\"findings\": []}");
}
