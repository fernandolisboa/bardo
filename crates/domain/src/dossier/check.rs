//! The dossier check (#438, docs/spec/dossier.md, ADR-0055 point 10):
//! what a script states about the world, each statement tied to the
//! confirmed entry of its dossier that backs it and to how the sentence
//! frames it (as true, as a claim or legend, as story), or left unbacked.
//!
//! Like the claims check of an ad (#276), a check belongs to the text it
//! read and to the entries it read: once either changes it is out of
//! date, and checking again replaces it. It flags *unbacked* statements
//! and *myths told as fact*, and locks nothing.

use std::time::SystemTime;

use super::{Dossier, DossierEntryId, EntryState, Mark};
use crate::{CheckedScript, JobId, ScriptText, VideoProjectId};

/// How a sentence frames what it states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatementFrame {
    /// As true: the sentence states it.
    AsTrue,
    /// As a claim or a legend: "some say", "legend has it".
    AsClaim,
    /// As story: what happens in a story the video tells.
    AsStory,
}

impl StatementFrame {
    pub const ALL: [StatementFrame; 3] = [
        StatementFrame::AsTrue,
        StatementFrame::AsClaim,
        StatementFrame::AsStory,
    ];

    /// The stable code it is stored and asked under.
    pub fn code(self) -> &'static str {
        match self {
            StatementFrame::AsTrue => "true",
            StatementFrame::AsClaim => "claim",
            StatementFrame::AsStory => "story",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|framing| framing.code() == code)
    }
}

/// A confirmed entry as a dossier check reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedEntry {
    pub id: DossierEntryId,
    pub mark: Mark,
    /// Its line in the check's prompt: its mark, kind, name, *when* and
    /// text.
    pub line: String,
}

impl Dossier {
    /// The confirmed entries a check reads, in the order the dossier
    /// shows them: what a script may lean on.
    pub fn check_entries(&self) -> Vec<CheckedEntry> {
        self.ordered()
            .into_iter()
            .filter(|entry| entry.state == EntryState::Confirmed)
            .map(|entry| CheckedEntry {
                id: entry.id,
                mark: entry.mark,
                line: format!(
                    "[{}] {}",
                    entry.mark.code(),
                    entry
                        .prompt_line()
                        .trim_start_matches("- ")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            })
            .collect()
    }
}

/// The entries a check reads as its prompt numbers them, one per line
/// from 1. A check keeps it to know when the entries changed.
pub fn checked_entries_text(entries: &[CheckedEntry]) -> String {
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| format!("{}. {}", index + 1, entry.line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a check says about a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DossierFlag {
    /// No confirmed entry backs it.
    Unbacked,
    /// A myth backs it, and the sentence states it as true.
    MythAsFact,
}

/// One thing a script states about the world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierStatement {
    /// The sentence of the script that states it, counted from 0 by
    /// [`ScriptText::sentences`]; `None` when the checker named a sentence
    /// the script does not have.
    pub sentence: Option<usize>,
    /// What it states, in the checker's words.
    pub says: String,
    pub framed: StatementFrame,
    /// The confirmed entry that backs it, with its mark as the check read
    /// it; `None` when no entry does.
    pub backed_by: Option<(DossierEntryId, Mark)>,
}

impl DossierStatement {
    /// In characters. The checker is asked for a few words; a longer
    /// answer is cut.
    pub const MAX_SAYS_CHARS: usize = 300;

    /// What the check says about it: unbacked, a myth told as fact, or
    /// nothing. A statement a fact backs is fine however it is framed, and
    /// one fiction backs is the story's to tell.
    pub fn flag(&self) -> Option<DossierFlag> {
        match self.backed_by {
            None => Some(DossierFlag::Unbacked),
            Some((_, Mark::Myth)) if self.framed == StatementFrame::AsTrue => {
                Some(DossierFlag::MythAsFact)
            }
            Some(_) => None,
        }
    }
}

/// A script checked against the confirmed entries of its video's dossier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierCheck {
    pub project: VideoProjectId,
    /// The current script, or a regenerated one waiting beside it; never
    /// the post texts, which carry the attribution block instead.
    pub of: CheckedScript,
    /// The script as the check read it.
    pub text: String,
    /// The confirmed entries as the check read them
    /// ([`checked_entries_text`]).
    pub entries: String,
    pub statements: Vec<DossierStatement>,
    pub checked_at: SystemTime,
    /// The model that checked it.
    pub model: String,
    /// The job that checked it, so a resumed job does not check twice.
    pub job: Option<JobId>,
}

impl DossierCheck {
    /// The statements it flags, each with its flag, in order.
    pub fn flags(&self) -> impl Iterator<Item = (&DossierStatement, DossierFlag)> {
        self.statements
            .iter()
            .filter_map(|statement| statement.flag().map(|flag| (statement, flag)))
    }

    /// How many statements it flags.
    pub fn open(&self) -> usize {
        self.flags().count()
    }

    /// Whether `text` is the script the check read.
    pub fn reads(&self, text: &ScriptText) -> bool {
        self.text == text.as_str()
    }

    /// Whether the script, or the confirmed entries (`entries`, as a check
    /// would read them now), changed since the check read them.
    pub fn is_outdated(&self, text: &ScriptText, entries: &str) -> bool {
        !self.reads(text) || self.entries != entries
    }

    /// The sentence of the checked script a statement names.
    pub fn sentence_of(&self, statement: &DossierStatement) -> Option<&str> {
        crate::script::script_sentences(&self.text)
            .get(statement.sentence?)
            .copied()
    }

    /// The check of a regenerated script, once that script is accepted.
    pub fn accepted(mut self) -> Self {
        self.of = CheckedScript::Current;
        self
    }
}

/// The shape the checker answers in: every statement with the number of
/// its sentence, what it states, how the sentence frames it and the
/// number of the entry that backs it (0 for none).
pub fn dossier_check_schema() -> String {
    serde_json::json!({
        "type": "object",
        "properties": {
            "statements": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "sentence": {"type": "integer"},
                        "says": {"type": "string"},
                        "framed": {
                            "type": "string",
                            "enum": StatementFrame::ALL.map(StatementFrame::code),
                        },
                        "entry": {"type": "integer"},
                    },
                    "required": ["sentence", "says", "framed", "entry"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["statements"],
        "additionalProperties": false,
    })
    .to_string()
}

/// The checker's answer is not in the shape it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unreadable dossier check: {0}")]
pub struct DossierCheckAnswerError(pub String);

/// The statements of the checker's `answer` about a script of `sentences`
/// sentences, with the confirmed `entries` in the order the prompt
/// numbered them, from 1.
///
/// A statement tied to no entry, or to a number the prompt did not give,
/// is unbacked: the checker cannot vouch for an entry the dossier does not
/// confirm. A framing the checker did not name, or named otherwise, reads
/// as true, so a myth is never let off by a slip. A statement that names
/// a sentence the script does not have is kept without one, so a flag is
/// never lost to a miscount; so is one whose words are missing, as long
/// as it names a sentence. One that names no sentence and says nothing is
/// left out. With no fiction entry confirmed there is no story to tell,
/// so a statement framed as story reads as true: a myth told as a scene
/// in a documentary is a myth told as fact.
pub fn dossier_statements(
    answer: &str,
    sentences: usize,
    entries: &[CheckedEntry],
) -> Result<Vec<DossierStatement>, DossierCheckAnswerError> {
    let root: serde_json::Value =
        serde_json::from_str(answer).map_err(|error| DossierCheckAnswerError(error.to_string()))?;
    let listed = root
        .get("statements")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| DossierCheckAnswerError("no list of statements".to_owned()))?;
    let number = |item: &serde_json::Value, field: &str| {
        item.get(field)
            .and_then(serde_json::Value::as_i64)
            .and_then(|number| usize::try_from(number).ok())
            .and_then(|number| number.checked_sub(1))
    };
    let tells_a_story = entries.iter().any(|entry| entry.mark == Mark::Fiction);
    let mut statements = Vec::new();
    for item in listed {
        if !item.is_object() {
            return Err(DossierCheckAnswerError(
                "a statement is not an object".to_owned(),
            ));
        }
        let says: String = item
            .get("says")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(DossierStatement::MAX_SAYS_CHARS)
            .collect();
        let sentence = number(item, "sentence").filter(|index| *index < sentences);
        if says.is_empty() && sentence.is_none() {
            continue;
        }
        let framed = item
            .get("framed")
            .and_then(serde_json::Value::as_str)
            .and_then(StatementFrame::from_code)
            .filter(|framed| tells_a_story || *framed != StatementFrame::AsStory)
            .unwrap_or(StatementFrame::AsTrue);
        statements.push(DossierStatement {
            sentence,
            says,
            framed,
            backed_by: number(item, "entry")
                .and_then(|index| entries.get(index))
                .map(|entry| (entry.id, entry.mark)),
        });
    }
    Ok(statements)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{DossierEntry, EntryOrigin, EntrySource};
    use crate::{EntryKind, Marks};

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
    }

    const SCRIPT: &str = "Who built the lighthouse? Mara Lind built it in 1890. \
        Sailors say a ghost keeps its lamp. The ghost lit the lamp that night.";

    fn entry(
        mark: Mark,
        kind: EntryKind,
        name: Option<&str>,
        when: Option<&str>,
        text: &str,
        state: EntryState,
    ) -> DossierEntry {
        DossierEntry {
            id: DossierEntryId::new(),
            mark,
            kind,
            name: name.map(str::to_owned),
            when: when.map(str::to_owned),
            text: text.to_owned(),
            arrived: text.to_owned(),
            origin: EntryOrigin::Model,
            state,
            sources: vec![EntrySource::typed("https://example.org".to_owned())],
            world_item: None,
            added_at: at(0),
            changed_at: at(0),
        }
    }

    fn dossier(entries: Vec<DossierEntry>) -> Dossier {
        Dossier::restore(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth, Mark::Fiction]),
            entries,
            at(0),
        )
    }

    fn checked(entries: &[(Mark, &str)]) -> Vec<CheckedEntry> {
        entries
            .iter()
            .map(|(mark, line)| CheckedEntry {
                id: DossierEntryId::new(),
                mark: *mark,
                line: (*line).to_owned(),
            })
            .collect()
    }

    fn check(statements: Vec<DossierStatement>) -> DossierCheck {
        DossierCheck {
            project: VideoProjectId::new(),
            of: CheckedScript::Current,
            text: SCRIPT.to_owned(),
            entries: "1. [fact] Event (1890): The lighthouse was built.".to_owned(),
            statements,
            checked_at: at(20),
            model: "claude-test".to_owned(),
            job: None,
        }
    }

    #[test]
    fn a_check_reads_the_confirmed_entries_in_the_dossiers_order_with_their_marks() {
        let ghost = entry(
            Mark::Myth,
            EntryKind::Point,
            None,
            None,
            "Sailors say a ghost keeps the lamp.",
            EntryState::Confirmed,
        );
        let built = entry(
            Mark::Fact,
            EntryKind::Event,
            Some("The lighthouse is built"),
            Some("1890"),
            "Built  by\nMara Lind.",
            EntryState::Confirmed,
        );
        let waiting = entry(
            Mark::Fact,
            EntryKind::Point,
            None,
            None,
            "It is 30 metres tall.",
            EntryState::Suggested,
        );
        let rejected = entry(
            Mark::Fact,
            EntryKind::Point,
            None,
            None,
            "It was moved.",
            EntryState::Rejected,
        );
        let dossier = dossier(vec![ghost.clone(), waiting, rejected, built.clone()]);
        let entries = dossier.check_entries();
        assert_eq!(
            entries,
            [
                CheckedEntry {
                    id: built.id,
                    mark: Mark::Fact,
                    line: "[fact] Event, The lighthouse is built (1890): Built by Mara Lind."
                        .into(),
                },
                CheckedEntry {
                    id: ghost.id,
                    mark: Mark::Myth,
                    line: "[myth] Point: Sailors say a ghost keeps the lamp.".into(),
                },
            ]
        );
        assert_eq!(
            checked_entries_text(&entries),
            "1. [fact] Event, The lighthouse is built (1890): Built by Mara Lind.\n\
             2. [myth] Point: Sailors say a ghost keeps the lamp."
        );
        assert_eq!(checked_entries_text(&[]), "");
    }

    #[test]
    fn codes_round_trip() {
        for framing in StatementFrame::ALL {
            assert_eq!(StatementFrame::from_code(framing.code()), Some(framing));
        }
        assert_eq!(StatementFrame::from_code("fact"), None);
    }

    #[test]
    fn an_answer_ties_each_statement_to_its_sentence_its_framing_and_its_entry() {
        let entries = checked(&[(Mark::Fact, "built"), (Mark::Myth, "ghost")]);
        let answer = r#"{"statements":[
            {"sentence":2,"says":"Mara Lind built it in 1890","framed":"true","entry":1},
            {"sentence":3,"says":"A ghost keeps its lamp","framed":"claim","entry":2},
            {"sentence":4,"says":"The ghost lit the lamp","framed":"true","entry":2},
            {"sentence":4,"says":"It was that night","framed":"story","entry":0}
        ]}"#;
        let statements = dossier_statements(answer, 4, &entries).unwrap();
        assert_eq!(
            statements[0],
            DossierStatement {
                sentence: Some(1),
                says: "Mara Lind built it in 1890".into(),
                framed: StatementFrame::AsTrue,
                backed_by: Some((entries[0].id, Mark::Fact)),
            }
        );
        assert_eq!(statements[1].framed, StatementFrame::AsClaim);
        assert_eq!(statements[1].backed_by, Some((entries[1].id, Mark::Myth)));
        assert_eq!(
            statements
                .iter()
                .map(DossierStatement::flag)
                .collect::<Vec<_>>(),
            [
                None,
                None,
                Some(DossierFlag::MythAsFact),
                Some(DossierFlag::Unbacked)
            ]
        );
    }

    #[test]
    fn what_a_fact_or_fiction_backs_is_never_flagged_however_it_is_framed() {
        let id = DossierEntryId::new();
        for mark in [Mark::Fact, Mark::Fiction] {
            for framed in StatementFrame::ALL {
                let statement = DossierStatement {
                    sentence: Some(0),
                    says: "…".into(),
                    framed,
                    backed_by: Some((id, mark)),
                };
                assert_eq!(statement.flag(), None, "{mark:?} {framed:?}");
            }
        }
        // A myth told as a legend, or inside a story, is told as a myth.
        for framed in [StatementFrame::AsClaim, StatementFrame::AsStory] {
            let statement = DossierStatement {
                sentence: Some(0),
                says: "…".into(),
                framed,
                backed_by: Some((id, Mark::Myth)),
            };
            assert_eq!(statement.flag(), None, "{framed:?}");
        }
        // Unbacked whatever its framing, a story's too.
        for framed in StatementFrame::ALL {
            let statement = DossierStatement {
                sentence: Some(0),
                says: "…".into(),
                framed,
                backed_by: None,
            };
            assert_eq!(statement.flag(), Some(DossierFlag::Unbacked), "{framed:?}");
        }
    }

    #[test]
    fn with_no_fiction_confirmed_a_myth_told_as_a_scene_is_told_as_fact() {
        let answer = r#"{"statements":[{"sentence":1,"says":"The ghost lit the lamp","framed":"story","entry":1}]}"#;
        let documentary = checked(&[(Mark::Myth, "ghost"), (Mark::Fact, "lamp")]);
        let statements = dossier_statements(answer, 4, &documentary).unwrap();
        assert_eq!(statements[0].framed, StatementFrame::AsTrue);
        assert_eq!(statements[0].flag(), Some(DossierFlag::MythAsFact));
        let fiction = checked(&[(Mark::Myth, "ghost"), (Mark::Fiction, "the keeper")]);
        let statements = dossier_statements(answer, 4, &fiction).unwrap();
        assert_eq!(statements[0].framed, StatementFrame::AsStory);
        assert_eq!(statements[0].flag(), None);
    }

    #[test]
    fn an_entry_the_dossier_does_not_confirm_backs_nothing() {
        let entries = checked(&[(Mark::Fact, "built")]);
        for named in ["2", "7", "-1", "null", "\"1\"", "1.5"] {
            let answer = format!(
                r#"{{"statements":[{{"sentence":1,"says":"Built in 1890","framed":"true","entry":{named}}}]}}"#
            );
            let statements = dossier_statements(&answer, 4, &entries).unwrap();
            assert_eq!(statements[0].flag(), Some(DossierFlag::Unbacked), "{named}");
        }
        let answer =
            r#"{"statements":[{"sentence":1,"says":"Built in 1890","framed":"true","entry":1}]}"#;
        assert_eq!(
            dossier_statements(answer, 4, &[]).unwrap()[0].flag(),
            Some(DossierFlag::Unbacked)
        );
    }

    #[test]
    fn a_framing_the_checker_did_not_name_reads_as_true() {
        let entries = checked(&[(Mark::Myth, "ghost")]);
        for framed in ["\"legend\"", "null", "3", "\"\""] {
            let answer = format!(
                r#"{{"statements":[{{"sentence":3,"says":"A ghost","framed":{framed},"entry":1}}]}}"#
            );
            let statements = dossier_statements(&answer, 4, &entries).unwrap();
            assert_eq!(statements[0].framed, StatementFrame::AsTrue, "{framed}");
            assert_eq!(
                statements[0].flag(),
                Some(DossierFlag::MythAsFact),
                "{framed}"
            );
        }
        let answer = r#"{"statements":[{"sentence":3,"says":"A ghost","entry":1}]}"#;
        assert_eq!(
            dossier_statements(answer, 4, &entries).unwrap()[0].framed,
            StatementFrame::AsTrue
        );
    }

    #[test]
    fn a_statement_with_a_sentence_the_script_does_not_have_keeps_its_flag() {
        for named in ["0", "5", "-3", "null"] {
            let answer = format!(
                r#"{{"statements":[{{"sentence":{named},"says":"Built in 1890","framed":"true","entry":0}}]}}"#
            );
            let statements = dossier_statements(&answer, 4, &[]).unwrap();
            assert_eq!(statements.len(), 1, "{named}");
            assert_eq!(statements[0].sentence, None, "{named}");
            assert_eq!(statements[0].flag(), Some(DossierFlag::Unbacked), "{named}");
        }
    }

    #[test]
    fn what_a_statement_says_is_one_line_within_its_limit_and_a_bare_flag_keeps_its_sentence() {
        let long = "word ".repeat(200);
        let answer = serde_json::json!({"statements": [
            {"sentence": 1, "says": "  Built\n in 1890  ", "framed": "true", "entry": 0},
            {"sentence": 1, "says": long, "framed": "true", "entry": 0},
            {"sentence": 3, "says": "   ", "framed": "true", "entry": 0},
            // Neither a sentence nor words: nothing to show.
            {"sentence": 9, "says": "", "framed": "true", "entry": 0},
        ]})
        .to_string();
        let statements = dossier_statements(&answer, 4, &[]).unwrap();
        assert_eq!(statements.len(), 3);
        assert_eq!(statements[0].says, "Built in 1890");
        assert_eq!(
            statements[1].says.chars().count(),
            DossierStatement::MAX_SAYS_CHARS
        );
        assert_eq!(statements[2].sentence, Some(2));
        assert_eq!(statements[2].says, "");
    }

    #[test]
    fn an_answer_in_another_shape_is_refused() {
        for answer in [
            "The script is fine.",
            r#"{"flags":[]}"#,
            r#"{"statements":"none"}"#,
            r#"{"statements":["Built in 1890"]}"#,
        ] {
            assert!(dossier_statements(answer, 4, &[]).is_err(), "{answer}");
        }
        assert_eq!(
            dossier_statements(r#"{"statements":[]}"#, 4, &[]),
            Ok(vec![])
        );
    }

    #[test]
    fn the_schema_asks_for_a_sentence_what_it_says_its_framing_and_an_entry() {
        let schema: serde_json::Value = serde_json::from_str(&dossier_check_schema()).unwrap();
        let statement = &schema["properties"]["statements"]["items"];
        assert_eq!(
            statement["required"],
            serde_json::json!(["sentence", "says", "framed", "entry"])
        );
        assert_eq!(
            statement["properties"]["framed"]["enum"],
            serde_json::json!(["true", "claim", "story"])
        );
        assert_eq!(statement["additionalProperties"], false);
    }

    #[test]
    fn a_check_lists_its_flags_in_order() {
        let id = DossierEntryId::new();
        let statement = |sentence: usize, framed, backed_by| DossierStatement {
            sentence: Some(sentence),
            says: "…".into(),
            framed,
            backed_by,
        };
        let check = check(vec![
            statement(1, StatementFrame::AsTrue, Some((id, Mark::Fact))),
            statement(2, StatementFrame::AsTrue, Some((id, Mark::Myth))),
            statement(3, StatementFrame::AsStory, None),
            statement(2, StatementFrame::AsClaim, Some((id, Mark::Myth))),
        ]);
        assert_eq!(
            check
                .flags()
                .map(|(statement, flag)| (statement.sentence, flag))
                .collect::<Vec<_>>(),
            [
                (Some(2), DossierFlag::MythAsFact),
                (Some(3), DossierFlag::Unbacked)
            ]
        );
        assert_eq!(check.open(), 2);
        assert_eq!(
            check.sentence_of(&check.statements[1]),
            Some("Sailors say a ghost keeps its lamp.")
        );
        assert_eq!(
            check.sentence_of(&statement(9, StatementFrame::AsTrue, None)),
            None
        );
    }

    #[test]
    fn a_check_is_out_of_date_once_the_script_or_the_confirmed_entries_change() {
        let check = check(Vec::new());
        let same = ScriptText::new(SCRIPT).unwrap();
        let entries = check.entries.clone();
        assert!(!check.is_outdated(&same, &entries));
        let edited = ScriptText::new(&SCRIPT.replace("1890", "1891")).unwrap();
        assert!(check.is_outdated(&edited, &entries));
        assert!(check.is_outdated(&same, "1. [fact] Event (1891): The lighthouse was built."));
        assert!(check.is_outdated(&same, ""));
        let mut pending = check;
        pending.of = CheckedScript::Pending;
        assert_eq!(pending.accepted().of, CheckedScript::Current);
    }
}
