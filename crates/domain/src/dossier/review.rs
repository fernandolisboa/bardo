//! The AI review of a dossier's entries (#794, docs/spec/ai-reviews.md):
//! what a research wrote and the user has not looked at yet, read beside
//! the notes it was written from.
//!
//! Each entry has a review of its own, so that editing one leaves the
//! others' standing: it is of the entry's mark, kind, name, *when* and
//! text, and of the entries a finding of it speaks of besides. A review
//! that found nothing says that the notes hold the entry.

use std::collections::HashMap;
use std::time::SystemTime;

use super::{Dossier, DossierEntry, DossierEntryId, EntryOrigin, EntryState, Mark};
use crate::content_review::{finding_in, listed, number_in};
use crate::{
    ContentReview, Finding, FindingKind, FindingWeight, ReviewAnswerError, ReviewKind,
    ReviewedThing, VideoProjectId,
};

/// An entry as a review reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadEntry {
    pub id: DossierEntryId,
    /// Its line ([`DossierEntry::check_line`]).
    pub line: String,
}

impl From<&DossierEntry> for ReadEntry {
    fn from(entry: &DossierEntry) -> Self {
        Self {
            id: entry.id,
            line: entry.check_line(),
        }
    }
}

impl DossierEntry {
    /// Whether it is one the review can read: a fact or a myth a research
    /// wrote. Fiction is invented, and what the user typed or edited is
    /// theirs: neither came from notes.
    pub fn came_from_notes(&self) -> bool {
        self.origin == EntryOrigin::Model && self.mark != Mark::Fiction
    }
}

/// The shape the reviewer of entries answers in: its findings, each with
/// the number of its entry and of the one it contradicts (0 for none), and
/// the numbers of the entries the notes hold as they are.
pub fn entry_review_schema() -> String {
    let kinds = FindingKind::DOSSIER.map(FindingKind::code);
    serde_json::json!({
        "type": "object",
        "properties": {
            "findings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "entry": {"type": "integer"},
                        "other": {"type": "integer"},
                        "kind": {"type": "string", "enum": kinds},
                        "weight": {
                            "type": "string",
                            "enum": FindingWeight::ALL.map(FindingWeight::code),
                        },
                        "what": {"type": "string"},
                        "why": {"type": "string"},
                        "mend": {"type": "string"},
                    },
                    "required": ["entry", "other", "kind", "weight", "what", "why", "mend"],
                    "additionalProperties": false,
                },
            },
            "held": {"type": "array", "items": {"type": "integer"}},
        },
        "required": ["findings", "held"],
        "additionalProperties": false,
    })
    .to_string()
}

/// One finding of an answer, on one of the entries it was given to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryFinding {
    /// Among all it was given, counted from 0.
    pub entry: usize,
    /// The one it contradicts, counted in the same way.
    pub other: Option<usize>,
    pub finding: Finding,
}

/// What an answer says of the entries it was given to read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EntriesReview {
    pub findings: Vec<EntryFinding>,
    /// Those the notes hold as they are. One neither here nor in a finding
    /// was passed over: nothing is known of it.
    pub held: Vec<usize>,
}

/// What the reviewer's `answer` says of the first `read` of the `given`
/// entries: the others were there to be compared with only.
///
/// As with any review, a finding keeps its words when its kind or its
/// weight is off the list. One on no entry that was read is left out, for
/// it has no row to stand on, and a contradiction told from both sides is
/// kept once. An answer that says nothing of any entry is no review.
pub fn read_entry_reviews(
    answer: &str,
    read: usize,
    given: usize,
) -> Result<EntriesReview, ReviewAnswerError> {
    let root: serde_json::Value =
        serde_json::from_str(answer).map_err(|error| ReviewAnswerError(error.to_string()))?;
    let mut review = EntriesReview::default();
    for item in listed(&root, "findings")? {
        let Some(finding) = finding_in(item)? else {
            continue;
        };
        let number = |name| number_in(item.get(name)).filter(|index| *index < given);
        let (mut entry, mut other) = (number("entry"), None);
        if finding.kind == Some(FindingKind::Contradiction) {
            other = number("other").filter(|other| Some(*other) != entry);
            // Told from the side of the one that was not to be read.
            if entry.is_none_or(|entry| entry >= read) && other.is_some_and(|other| other < read) {
                (entry, other) = (other, entry);
            }
        }
        let Some(entry) = entry.filter(|entry| *entry < read) else {
            continue;
        };
        let twice = other.is_some()
            && review.findings.iter().any(|known| {
                (known.entry, known.other) == (entry, other)
                    || (Some(known.entry), known.other) == (other, Some(entry))
            });
        if !twice {
            review.findings.push(EntryFinding {
                entry,
                other,
                finding,
            });
        }
    }
    for held in listed(&root, "held")? {
        let Some(held) = number_in(Some(held)).filter(|index| *index < read) else {
            continue;
        };
        let found = review.findings.iter().any(|found| found.entry == held);
        if !found && !review.held.contains(&held) {
            review.held.push(held);
        }
    }
    if review.findings.is_empty() && review.held.is_empty() {
        return Err(ReviewAnswerError("it says nothing of any entry".to_owned()));
    }
    Ok(review)
}

impl EntriesReview {
    /// The review of each entry it speaks of, out of those it was `given`.
    pub fn reviews(
        self,
        given: &[ReadEntry],
        of: VideoProjectId,
        like: &ContentReview,
    ) -> Vec<ContentReview> {
        let mut entries: Vec<usize> = self.held;
        for found in &self.findings {
            if !entries.contains(&found.entry) {
                entries.push(found.entry);
            }
        }
        entries.sort_unstable();
        entries
            .into_iter()
            .filter_map(|index| {
                let entry = given.get(index)?;
                let mut against: Vec<ReadEntry> = Vec::new();
                let mut findings: Vec<Finding> = self
                    .findings
                    .iter()
                    .filter(|found| found.entry == index)
                    .map(|found| Finding {
                        place: found.other.and_then(|other| given.get(other)).map(|other| {
                            against.push(other.clone());
                            against.len() - 1
                        }),
                        ..found.finding.clone()
                    })
                    .collect();
                findings.sort_by_key(|finding| finding.weight);
                findings.truncate(ContentReview::MAX_FINDINGS);
                Some(ContentReview {
                    thing: ReviewedThing::entry(of, entry.id),
                    subject: Subject {
                        line: entry.line.clone(),
                        against,
                    }
                    .to_json(),
                    findings,
                    ..like.clone()
                })
            })
            .collect()
    }
}

/// What the review of an entry read ([`ContentReview::subject`]).
struct Subject {
    line: String,
    /// The entries its findings speak of besides, by their place.
    against: Vec<ReadEntry>,
}

impl Subject {
    fn to_json(&self) -> String {
        let against: Vec<_> = self
            .against
            .iter()
            .map(|other| serde_json::json!({"id": other.id.to_string(), "entry": other.line}))
            .collect();
        serde_json::json!({"entry": self.line, "against": against}).to_string()
    }

    fn parse(subject: &str) -> Option<Self> {
        let root: serde_json::Value = serde_json::from_str(subject).ok()?;
        let line = |value: &serde_json::Value| Some(value.get("entry")?.as_str()?.to_owned());
        Some(Self {
            line: line(&root)?,
            against: root
                .get("against")?
                .as_array()?
                .iter()
                .map(|other| {
                    let id = uuid::Uuid::parse_str(other.get("id")?.as_str()?).ok()?;
                    Some(ReadEntry {
                        id: DossierEntryId::from(id),
                        line: line(other)?,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// One finding as it stands on an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryNote {
    /// The entry whose review holds it, to put it aside by: a
    /// contradiction stands on both entries and is kept with one.
    pub kept_with: DossierEntryId,
    /// When that review was made, and the finding's number in it.
    pub reviewed_at: SystemTime,
    pub index: usize,
    /// The entry it contradicts.
    pub other: Option<DossierEntryId>,
    pub finding: Finding,
}

/// What the AI review says of an entry as it reads now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EntryNotes {
    /// When its own review was made and by which model; `None` while only
    /// another entry's review speaks of it.
    pub reviewed: Option<(SystemTime, String)>,
    /// Its own review found nothing: the notes hold it as it is.
    pub held: bool,
    /// Its own, then those of another's review.
    pub notes: Vec<EntryNote>,
}

impl EntryNotes {
    /// The findings the user has not put aside.
    pub fn open(&self) -> impl Iterator<Item = &EntryNote> {
        self.notes.iter().filter(|note| !note.finding.dismissed)
    }

    /// Whether *Confirm all waiting* passes over the entry.
    pub fn is_serious(&self) -> bool {
        self.open()
            .any(|note| note.finding.weight == FindingWeight::Serious)
    }
}

impl Dossier {
    /// What `reviews`, those kept of the video, say of its entries as they
    /// read now. An entry that changed since has nothing, and a
    /// contradiction goes once either entry changed, was rejected or was
    /// deleted.
    pub fn entry_notes(&self, reviews: &[ContentReview]) -> HashMap<DossierEntryId, EntryNotes> {
        let stands = |read: &ReadEntry| {
            self.entry(read.id).is_some_and(|entry| {
                entry.state != EntryState::Rejected && entry.check_line() == read.line
            })
        };
        let mut notes: HashMap<DossierEntryId, EntryNotes> = HashMap::new();
        let mut mirrored: Vec<(DossierEntryId, EntryNote)> = Vec::new();
        for review in reviews {
            if review.thing.kind != ReviewKind::Dossier {
                continue;
            }
            let Some((id, subject)) = uuid::Uuid::parse_str(&review.thing.name)
                .ok()
                .map(DossierEntryId::from)
                .zip(Subject::parse(&review.subject))
            else {
                continue;
            };
            if !self
                .entry(id)
                .is_some_and(|entry| entry.came_from_notes() && entry.check_line() == subject.line)
            {
                continue;
            }
            let own = notes.entry(id).or_default();
            own.reviewed = Some((review.reviewed_at, review.model.clone()));
            own.held = review.findings.is_empty();
            for (index, finding) in review.findings.iter().enumerate() {
                let other = finding.place.and_then(|place| subject.against.get(place));
                if other.is_some_and(|other| !stands(other)) {
                    continue;
                }
                let note = EntryNote {
                    kept_with: id,
                    reviewed_at: review.reviewed_at,
                    index,
                    other: other.map(|other| other.id),
                    finding: finding.clone(),
                };
                // What was rejected contradicts nothing any more.
                let rejected = self
                    .entry(id)
                    .is_some_and(|entry| entry.state == EntryState::Rejected);
                if let Some(other) = other.filter(|_| !rejected) {
                    mirrored.push((
                        other.id,
                        EntryNote {
                            other: Some(id),
                            ..note.clone()
                        },
                    ));
                }
                own.notes.push(note);
            }
        }
        for (id, note) in mirrored {
            notes.entry(id).or_default().notes.push(note);
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{EntryFields, EntryKind, JobId, Marks};

    fn at(second: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(second)
    }

    fn typed(mark: Mark, text: &str) -> EntryFields {
        EntryFields {
            mark,
            kind: EntryKind::Point,
            name: None,
            when: None,
            text: text.to_owned(),
            address: None,
        }
    }

    fn entry(mark: Mark, text: &str) -> DossierEntry {
        DossierEntry {
            origin: EntryOrigin::Model,
            state: EntryState::Suggested,
            ..DossierEntry::typed(typed(mark, text), at(0))
        }
    }

    fn dossier(entries: &[DossierEntry]) -> Dossier {
        let mut dossier = Dossier::new(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth]),
            at(0),
        )
        .unwrap();
        for entry in entries {
            dossier.add_suggested(entry.clone()).unwrap();
        }
        dossier
    }

    fn found(entry: i64, other: i64, kind: &str, weight: &str) -> serde_json::Value {
        serde_json::json!({
            "entry": entry, "other": other, "kind": kind, "weight": weight,
            "what": "The notes say 1978.", "why": "", "mend": "",
        })
    }

    fn answer(findings: &[serde_json::Value], held: &[i64]) -> String {
        serde_json::json!({"findings": findings, "held": held}).to_string()
    }

    fn like() -> ContentReview {
        ContentReview {
            thing: ReviewedThing::entry(VideoProjectId::new(), DossierEntryId::new()),
            subject: String::new(),
            findings: Vec::new(),
            reviewed_at: at(5),
            model: "gpt-6.3-astra".to_owned(),
            job: Some(JobId::new()),
        }
    }

    /// The reviews an answer about all of `dossier`'s entries leaves.
    fn reviewed(dossier: &Dossier, answer: &str) -> Vec<ContentReview> {
        let given: Vec<ReadEntry> = dossier.entries().iter().map(ReadEntry::from).collect();
        read_entry_reviews(answer, given.len(), given.len())
            .unwrap()
            .reviews(&given, dossier.project, &like())
    }

    #[test]
    fn an_answer_says_what_the_notes_hold_and_what_they_do_not() {
        let review = read_entry_reviews(
            &answer(
                &[
                    found(2, 0, "detail_differs", "serious"),
                    found(3, 1, "contradiction", "serious"),
                    // The same one, from the other side.
                    found(1, 3, "contradiction", "serious"),
                    // On the one that is there to compare with.
                    found(5, 4, "contradiction", "minor"),
                    found(5, 0, "not_in_notes", "minor"),
                    found(9, 0, "not_in_notes", "minor"),
                ],
                &[1, 2, 5, 0, 12],
            ),
            4,
            5,
        )
        .unwrap();
        let at: Vec<_> = review.findings.iter().map(|f| (f.entry, f.other)).collect();
        assert_eq!(at, [(1, None), (2, Some(0)), (3, Some(4))]);
        // A finding wins over *held*, and entry 1 has none of its own.
        assert_eq!(review.held, [0]);
    }

    #[test]
    fn a_contradiction_with_nothing_named_keeps_its_words() {
        let review =
            read_entry_reviews(&answer(&[found(1, 1, "contradiction", "x")], &[]), 1, 1).unwrap();
        assert_eq!(review.findings[0].other, None);
        assert_eq!(review.findings[0].finding.weight, FindingWeight::Minor);
    }

    #[test]
    fn an_answer_about_no_entry_is_no_review() {
        for bad in [
            answer(&[], &[]),
            answer(&[found(7, 0, "not_in_notes", "minor")], &[8]),
            r#"{"findings": []}"#.to_owned(),
            "All fine.".to_owned(),
        ] {
            assert!(read_entry_reviews(&bad, 2, 2).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_schema_asks_for_every_field_and_the_dossiers_kinds() {
        let schema: serde_json::Value = serde_json::from_str(&entry_review_schema()).unwrap();
        let item = &schema["properties"]["findings"]["items"];
        assert_eq!(
            item["required"].as_array().unwrap().len(),
            item["properties"].as_object().unwrap().len()
        );
        assert_eq!(
            item["properties"]["kind"]["enum"].as_array().unwrap().len(),
            FindingKind::DOSSIER.len()
        );
    }

    #[test]
    fn an_edited_entry_loses_its_finding_and_the_others_keep_theirs() {
        let mut dossier = dossier(&[
            entry(Mark::Fact, "It flew in 1977."),
            entry(Mark::Fact, "The crew was small."),
        ]);
        let (first, second) = (dossier.entries()[0].id, dossier.entries()[1].id);
        let reviews = reviewed(
            &dossier,
            &answer(&[found(1, 0, "detail_differs", "serious")], &[2]),
        );
        let notes = dossier.entry_notes(&reviews);
        assert!(notes[&first].is_serious() && !notes[&first].held);
        assert!(notes[&second].held && notes[&second].notes.is_empty());

        // The same words again: it is the user's now, whatever it says.
        let mut same = dossier.clone();
        same.edit(first, typed(Mark::Fact, "It flew in 1977."), at(9))
            .unwrap();
        assert!(!same.entry_notes(&reviews).contains_key(&first));

        dossier
            .edit(first, typed(Mark::Fact, "It flew in 1978."), at(9))
            .unwrap();
        let notes = dossier.entry_notes(&reviews);
        assert!(!notes.contains_key(&first));
        assert!(notes[&second].held);
    }

    #[test]
    fn a_contradiction_stands_on_both_entries_until_either_goes() {
        let base = dossier(&[
            entry(Mark::Fact, "It flew in 1977."),
            entry(Mark::Fact, "It flew in 1978."),
        ]);
        let (first, second) = (base.entries()[0].id, base.entries()[1].id);
        let reviews = reviewed(
            &base,
            &answer(&[found(2, 1, "contradiction", "serious")], &[1]),
        );
        let notes = base.entry_notes(&reviews);
        assert_eq!(notes[&second].notes[0].other, Some(first));
        assert_eq!(notes[&first].notes[0].other, Some(second));
        assert_eq!(notes[&first].notes[0].kept_with, second);
        assert!(notes[&first].is_serious() && notes[&second].is_serious());

        for gone in [first, second] {
            let mut rejected = base.clone();
            rejected
                .set_state(gone, EntryState::Rejected, at(9))
                .unwrap();
            let mut deleted = base.clone();
            deleted.delete(gone).unwrap();
            let left = if gone == first { second } else { first };
            for dossier in [rejected, deleted] {
                let notes = dossier.entry_notes(&reviews);
                assert!(notes.get(&left).is_none_or(|notes| notes.notes.is_empty()));
            }
        }
        // Put aside, it is on neither.
        let mut aside = reviews.clone();
        for review in &mut aside {
            for finding in &mut review.findings {
                finding.dismissed = true;
            }
        }
        assert!(
            base.entry_notes(&aside)
                .values()
                .all(|notes| !notes.is_serious())
        );
    }

    #[test]
    fn confirm_all_passes_over_the_flagged_ones_and_counts_them_apart() {
        let mut dossier = dossier(&[
            entry(Mark::Fact, "It flew in 1977."),
            entry(Mark::Fact, "It sold 40 copies."),
            entry(Mark::Fact, "The crew was small."),
            entry(Mark::Myth, "It hums."),
        ]);
        let reviews = reviewed(
            &dossier,
            &answer(
                &[
                    found(1, 0, "detail_differs", "serious"),
                    found(3, 0, "not_in_notes", "serious"),
                    found(4, 0, "notes_differ", "minor"),
                ],
                &[2],
            ),
        );
        let notes = dossier.entry_notes(&reviews);
        let done = dossier.confirm_all_waiting(at(9), |id| {
            notes.get(&id).is_some_and(EntryNotes::is_serious)
        });
        assert_eq!((done.confirmed, done.skipped, done.flagged), (1, 1, 2));
    }
}
