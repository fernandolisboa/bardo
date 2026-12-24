use super::*;

const EN: ContentLanguage = ContentLanguage::English;
const PT: ContentLanguage = ContentLanguage::Portuguese;

/// `said`, a word each 400 ms, a third of it silence.
fn heard(said: &str) -> Vec<HeardWord> {
    said.split_whitespace()
        .enumerate()
        .map(|(index, word)| {
            let start = Duration::from_millis(400) * index as u32;
            HeardWord {
                text: word.to_owned(),
                start,
                end: start + Duration::from_millis(270),
            }
        })
        .collect()
}

fn check(script: &str, said: &str, language: ContentLanguage) -> Vec<Finding> {
    let words = heard(said);
    let length = Duration::from_millis(400) * words.len() as u32;
    check_narration(script, &words, length, language)
}

/// Kind, weight, the script's words and those heard.
fn brief(findings: &[Finding]) -> Vec<(FindingKind, FindingWeight, &str, &str)> {
    findings
        .iter()
        .map(|finding| {
            (
                finding.kind.unwrap(),
                finding.weight,
                finding.what.as_str(),
                finding.heard.as_ref().unwrap().words.as_str(),
            )
        })
        .collect()
}

#[test]
fn what_a_transcriber_writes_in_its_own_way_is_no_finding() {
    for (language, script, said) in [
        (EN, "It began in 1943.", "It began in nineteen forty-three."),
        (EN, "It began in nineteen forty-three.", "It began in 1943"),
        (EN, "It cost US$ 5 then.", "It cost five dollars then."),
        (EN, "It cost US$ 5 then.", "It cost $5 then."),
        (
            EN,
            "It cost $5.50 then.",
            "It cost five dollars and fifty cents then.",
        ),
        (EN, "Then Dr. Hale spoke.", "Then Doctor Hale spoke."),
        (
            EN,
            "A well-known, hand-made boat.",
            "A well known handmade boat.",
        ),
        (
            EN,
            "It's 10:30 a.m. — don't wait.",
            "It is ten thirty AM. Do not wait.",
        ),
        (EN, "Half of it: 50%.", "Half of it, fifty percent."),
        (
            EN,
            "On May 3rd, 1969, it left.",
            "On May third nineteen sixty nine it left",
        ),
        (EN, "“Stop!” she said…", "Stop, she said."),
        (EN, "The old ship sank.", "The old, uh, ship (sighs) sank."),
        (
            PT,
            "Começou em 1943.",
            "Começou em mil novecentos e quarenta e três.",
        ),
        (
            PT,
            "Começou em 1943 e acabou.",
            "Começou em mil novecentos e quarenta e três e acabou.",
        ),
        (
            PT,
            "Custava US$ 5 na época.",
            "Custava cinco dólares na época.",
        ),
        (
            PT,
            "Custava R$ 5,50 na época.",
            "Custava cinco reais e cinquenta centavos na época.",
        ),
        (
            PT,
            "Custou US$ 5 milhões.",
            "Custou cinco milhões de dólares.",
        ),
        (PT, "O Dr. Hale falou.", "O doutor Hale falou."),
        (PT, "Um guarda-chuva azul.", "Um guarda chuva azul."),
        (
            PT,
            "Às 10h30, 20% saíram.",
            "Às dez e meia, vinte por cento saíram",
        ),
        (
            PT,
            "No século XX, o 1º voo.",
            "No século vinte, o primeiro voo.",
        ),
        (PT, "Ele foi para o mar.", "Ele foi pro mar."),
    ] {
        let found = check(script, said, language);
        assert_eq!(brief(&found), [], "{script} / {said}");
    }
}

const SCRIPT: &str = "The probe left Earth in 1977. It carried a golden record with \
                      greetings in many languages. Nobody knows who will hear it.";

#[test]
fn what_was_not_said_as_written_is_found_with_its_time() {
    // As written.
    assert_eq!(check(SCRIPT, SCRIPT, EN), []);

    let found = check(
        SCRIPT,
        "The probe left Earth in 1977. It carried a silver record with greetings in many \
         languages. Nobody knows who will hear it.",
        EN,
    );
    use FindingKind::{Added, Repeated, SaidOtherwise, SentenceCut, Skipped};
    use FindingWeight::{Minor, Serious};
    assert_eq!(
        brief(&found),
        [(SaidOtherwise, Serious, "golden", "silver")]
    );
    assert_eq!(found[0].place, Some(1));
    let at = found[0].heard.as_ref().unwrap();
    assert_eq!(at.from, Duration::from_millis(3600));
    assert_eq!(at.to, Duration::from_millis(3870));

    for (said, expected) in [
        (
            "The probe left Earth in 1977. Nobody knows who will hear it.",
            (
                Skipped,
                Serious,
                "It carried a golden record with greetings in many languages.",
                "",
            ),
        ),
        (
            "The probe left Earth in 1977. It carried a golden record with. Nobody knows who \
             will hear it.",
            (SentenceCut, Serious, "greetings in many languages.", ""),
        ),
        (
            "The probe left Earth in 1977. It carried a It carried a golden record with \
             greetings in many languages. Nobody knows who will hear it.",
            (Repeated, Serious, "It carried a", "It carried a"),
        ),
        (
            "The probe left Earth in 1977. It carried a gol— It carried a golden record with \
             greetings in many languages. Nobody knows who will hear it.",
            (Repeated, Serious, "It carried a", "It carried a gol—"),
        ),
        (
            "The probe left Earth in 1977. It carried a golden record with greetings in many \
             languages. Nobody really knows who will hear it.",
            (Added, Minor, "", "really"),
        ),
        (
            "The probe not left Earth in 1977. It carried a golden record with greetings in many \
             languages. Nobody knows who will hear it.",
            (Added, Serious, "", "not"),
        ),
        (
            "The probe left Earth in 1997. It carried a golden record with greetings in many \
             languages. Nobody knows who will hear it.",
            (SaidOtherwise, Serious, "1977.", "1997."),
        ),
        (
            "The probe left Earth in 1977. It carried a golden records with greetings in many \
             languages. Nobody knows who will hear it.",
            (SaidOtherwise, Minor, "record", "records"),
        ),
    ] {
        assert_eq!(brief(&check(SCRIPT, said, EN)), [expected], "{said}");
    }
}

#[test]
fn a_narration_that_stops_is_cut_where_it_stops() {
    let found = check(SCRIPT, "The probe left Earth in 1977. It carried a", EN);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, Some(FindingKind::SentenceCut));
    assert_eq!(found[0].place, Some(1));
    assert!(found[0].what.starts_with("golden record"));
    // Nothing heard at all is the whole script, once.
    let found = check(SCRIPT, "", EN);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, Some(FindingKind::Skipped));
    assert_eq!(found[0].weight, FindingWeight::Serious);
}

#[test]
fn a_name_heard_otherwise_is_minor() {
    let script = "The ship of Kowalczyk sank. Kowalczyk swam.";
    let found = check(script, "The ship of Kovalchik sank. Kovalchik swam.", EN);
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|finding| finding.weight == FindingWeight::Minor)
    );
}

#[test]
fn a_lost_no_is_serious() {
    let found = check("Ele não voltou.", "Ele voltou.", PT);
    assert_eq!(
        brief(&found),
        [(FindingKind::Skipped, FindingWeight::Serious, "não", "")]
    );
}

#[test]
fn a_long_silence_counts_only_inside_a_sentence() {
    let script = "The probe left. It carried a record.";
    let mut words = heard(script);
    let later = |words: &mut Vec<HeardWord>, from: usize, by: u64| {
        for word in &mut words[from..] {
            word.start += Duration::from_millis(by);
            word.end += Duration::from_millis(by);
        }
    };
    // Between the two sentences.
    later(&mut words, 3, 5_000);
    let length = Duration::from_secs(20);
    assert_eq!(check_narration(script, &words, length, EN), []);
    // Before "a record".
    later(&mut words, 5, 2_500);
    let found = check_narration(script, &words, length, EN);
    assert_eq!(
        brief(&found),
        [(
            FindingKind::Silence,
            FindingWeight::Minor,
            "carried … a",
            ""
        )]
    );
    let at = found[0].heard.as_ref().unwrap();
    assert_eq!(at.to - at.from, Duration::from_millis(2_630));
    later(&mut words, 5, 2_000);
    let found = check_narration(script, &words, length, EN);
    assert_eq!(found[0].weight, FindingWeight::Serious);
}

#[test]
fn a_narration_of_something_else_keeps_as_many_findings_as_a_review_holds() {
    let script = "alpha beta gamma delta. ".repeat(100);
    let said = "alpha zulu gamma yankee ".repeat(100);
    let found = check(&script, &said, EN);
    assert_eq!(found.len(), crate::ContentReview::MAX_FINDINGS);
    assert!(found.is_sorted_by_key(|finding| finding.place));
}

#[test]
fn an_hour_of_words_is_compared_whole() {
    let script: String = (0..9_000)
        .map(|n| format!("w{}x ", n * 7919 % 2_003))
        .collect();
    let said: String = script
        .split_whitespace()
        .enumerate()
        .filter(|(index, _)| *index != 4_321)
        .map(|(_, word)| format!("{word} "))
        .collect();
    assert_eq!(check(&script, &said, EN).len(), 1);
}

#[test]
fn a_reviews_subject_holds_the_text_and_the_quote_comes_from_it() {
    assert_eq!(subject_text("1 2 3\nOne.\nTwo."), "One.\nTwo.");
    let review = crate::ContentReview {
        thing: ReviewedThing::narration(VideoProjectId::new()),
        subject: "1 2 3\nOne came. Two left.".to_owned(),
        findings: check("One came. Two left.", "One came. Two stayed.", EN),
        reviewed_at: std::time::UNIX_EPOCH,
        model: "scribe_v3".to_owned(),
        job: None,
    };
    assert_eq!(review.sentence_of(&review.findings[0]), Some("Two left."));
}

#[test]
fn what_is_missing_starts_where_the_last_part_ended() {
    let mut heard = HeardNarration::default();
    let length = Duration::from_secs(60);
    assert_eq!(heard.missing(length), Some(Duration::ZERO));
    for (end, model) in [
        (20, "scribe_v3"),
        (40, "gemini-transcribe-1"),
        (60, "scribe_v3"),
    ] {
        heard.parts.push(HeardPart {
            end: Duration::from_secs(end),
            words: Vec::new(),
            model: model.to_owned(),
        });
    }
    assert_eq!(heard.missing(length), None);
    assert_eq!(heard.models(), ["scribe_v3", "gemini-transcribe-1"]);
}
