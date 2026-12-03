//! The gate of the guide's ranking (issue #417, `docs/spec/ask-bardo.md`,
//! "Retrieval"): questions in each language, each naming the section that
//! answers it, a third of them in words the guide does not use. Every
//! expected section must be among the excerpts sent, and at least four in
//! five among the first five sections.

use bardo_domain::UiLanguage;
use serde::Deserialize;

use super::rank::{is_stop_word, tokens};
use super::{Guide, GuidePlace};

#[derive(Debug, Deserialize)]
struct Gate {
    question: Vec<Question>,
}

#[derive(Debug, Deserialize)]
struct Question {
    language: String,
    text: String,
    /// `page#section`, or `page` for its introduction; none for a question
    /// the guide does not answer.
    answer: Option<String>,
    /// Written in words the guide does not use.
    #[serde(default)]
    own_words: bool,
    /// The place it is asked from, as a guide link names it.
    place: Option<String>,
}

fn gate() -> Gate {
    toml::from_str(include_str!("gate.toml")).expect("gate.toml is valid")
}

fn language(code: &str) -> UiLanguage {
    match code {
        "en-US" => UiLanguage::EnUs,
        "pt-BR" => UiLanguage::PtBr,
        other => panic!("unknown language {other}"),
    }
}

#[test]
fn every_answer_names_a_section_the_guide_has() {
    for question in gate().question {
        let guide = Guide::load(language(&question.language));
        if let Some(place) = &question.place {
            assert!(GuidePlace::parse(place).is_some(), "{place}");
        }
        let Some(answer) = &question.answer else {
            continue;
        };
        let (page, section) = match answer.split_once('#') {
            Some((page, section)) => (page, Some(section)),
            None => (answer.as_str(), None),
        };
        let page = guide
            .page(page)
            .unwrap_or_else(|| panic!("{}: no page {page}", question.text));
        if let Some(section) = section {
            assert!(
                page.section(section).is_some(),
                "{}: no section {answer}",
                question.text
            );
        }
    }
}

#[test]
fn the_ranking_passes_the_gate_in_both_languages() {
    let gate = gate();
    let mut report = String::new();
    let mut failed = false;
    for code in ["en-US", "pt-BR"] {
        let guide = Guide::load(language(code));
        let questions: Vec<&Question> = gate
            .question
            .iter()
            .filter(|question| question.language == code)
            .collect();
        let answered: Vec<&&Question> = questions
            .iter()
            .filter(|question| question.answer.is_some())
            .collect();
        let own_words = answered
            .iter()
            .filter(|question| question.own_words)
            .count();
        if answered.len() < 40 {
            failed = true;
            report.push_str(&format!("{code}: only {} questions\n", answered.len()));
        }
        if own_words * 3 < answered.len() {
            failed = true;
            report.push_str(&format!(
                "{code}: only {own_words} of {} in the user's own words\n",
                answered.len()
            ));
        }
        if questions.len() == answered.len() {
            failed = true;
            report.push_str(&format!("{code}: no question the guide does not answer\n"));
        }
        // A question in the user's own words holds a word the guide
        // never uses.
        for question in &answered {
            if !question.own_words {
                continue;
            }
            let foreign = tokens(&question.text).into_iter().any(|(_, word)| {
                word.chars().count() > 1
                    && !is_stop_word(guide.language(), &word)
                    && !guide.index.holds(&word)
            });
            if !foreign {
                failed = true;
                report.push_str(&format!(
                    "{code}: {:?} is marked own_words but the guide uses every word\n",
                    question.text
                ));
            }
        }
        let mut in_five = 0;
        for question in &answered {
            let answer = question.answer.as_deref().unwrap_or_default();
            let place = question.place.as_deref().and_then(GuidePlace::parse);
            let excerpts = guide.excerpts(&question.text, place);
            // The position among the sections sent; an expected
            // introduction counts where it is sent.
            let position = excerpts
                .iter()
                .filter(|excerpt| excerpt.section.is_some() || !answer.contains('#'))
                .position(|excerpt| {
                    let name = match &excerpt.section {
                        Some(section) => format!("{}#{section}", excerpt.page),
                        None => excerpt.page.clone(),
                    };
                    name == answer
                });
            match position {
                Some(at) if at < 5 => in_five += 1,
                Some(at) => report.push_str(&format!(
                    "{code} #{} {:?} -> {answer}\n",
                    at + 1,
                    question.text
                )),
                None => {
                    failed = true;
                    let top: Vec<String> = excerpts
                        .iter()
                        .filter_map(|excerpt| {
                            excerpt
                                .section
                                .as_ref()
                                .map(|section| format!("{}#{section}", excerpt.page))
                        })
                        .take(5)
                        .collect();
                    report.push_str(&format!(
                        "{code} MISSING {:?} -> {answer}; sent first: {top:?}\n",
                        question.text
                    ));
                }
            }
        }
        report.push_str(&format!(
            "{code}: {in_five} of {} among the first five\n",
            answered.len()
        ));
        if in_five * 5 < answered.len() * 4 {
            failed = true;
        }
    }
    eprintln!("{report}");
    assert!(!failed, "{report}");
}
