//! A dossier's story bible (#437, docs/spec/dossier.md, ADR-0055 point
//! 11): the fiction a video invents, written by one call with no tools and
//! waiting for the user like any entry a model wrote. A dramatized video's
//! bible keeps its confirmed facts as they are and invents around them.

use std::time::SystemTime;

use super::{Dossier, EntryKind, Mark, TakenIn, WrittenEntry};

/// How many entries one story bible writes at most; Bardo reads no more.
pub const BIBLE_ENTRIES_MAX: usize = 60;

/// An entry as a story bible call answered it: always fiction, with no
/// source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleEntry {
    pub kind: EntryKind,
    pub name: Option<String>,
    pub when: Option<String>,
    pub text: String,
}

impl EntryKind {
    /// The kinds a story bible writes: its characters as persons, its
    /// places, its events in order, and points for the rules of its world.
    pub const BIBLE: [EntryKind; 4] = [
        EntryKind::Person,
        EntryKind::Place,
        EntryKind::Event,
        EntryKind::Point,
    ];
}

impl Dossier {
    /// What a story bible keeps as it is: the confirmed facts and myths,
    /// each group under the fixed line that says how to use it. `None`
    /// when nothing is confirmed.
    pub fn bible_ground(&self) -> Option<String> {
        let parts: Vec<String> = [Mark::Fact, Mark::Myth]
            .into_iter()
            .filter_map(|mark| self.confirmed_group(mark))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// The fiction the user already confirmed, which a new bible builds on
    /// and does not write again. `None` when there is none.
    pub fn bible_so_far(&self) -> Option<String> {
        self.confirmed_group(Mark::Fiction)
    }

    /// Takes a story bible's answer in: its first [`BIBLE_ENTRIES_MAX`]
    /// entries, each fiction with no source and waiting for the user. An
    /// entry of a kind a bible does not write, a person whose name holds a
    /// real person's of the dossier, one that breaks an entry's rules, or
    /// any entry while the video does not use *Fiction*, is left out; one
    /// the dossier holds in any state is not added again; the dossier's
    /// limit holds.
    pub fn take_bible(&mut self, written: Vec<BibleEntry>, now: SystemTime) -> TakenIn {
        let people = self.real_people();
        let mut left_out = 0;
        let entries: Vec<WrittenEntry> = written
            .into_iter()
            .take(BIBLE_ENTRIES_MAX)
            .filter_map(|entry| {
                let real = entry.kind == EntryKind::Person
                    && entry
                        .name
                        .as_deref()
                        .is_some_and(|name| people.named_in(name).is_some());
                if real || !EntryKind::BIBLE.contains(&entry.kind) {
                    left_out += 1;
                    return None;
                }
                Some(WrittenEntry {
                    mark: Mark::Fiction,
                    kind: entry.kind,
                    name: entry.name,
                    when: entry.when,
                    text: entry.text,
                    sources: Vec::new(),
                })
            })
            .collect();
        let mut taken = self.take_written(entries, &[], now);
        taken.dropped += left_out;
        taken
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{EntryDraft, EntryState, MAX_DOSSIER_ENTRIES, Marks, VideoProjectId};

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn dossier(marks: &[Mark]) -> Dossier {
        Dossier::new(VideoProjectId::new(), Marks::of(marks), at(0)).unwrap()
    }

    fn bible(kind: EntryKind, name: Option<&str>, text: &str) -> BibleEntry {
        BibleEntry {
            kind,
            name: name.map(str::to_owned),
            when: None,
            text: text.to_owned(),
        }
    }

    fn typed(dossier: &mut Dossier, mark: Mark, kind: EntryKind, name: &str, text: &str) {
        let fields = EntryDraft {
            mark,
            kind,
            name: name.to_owned(),
            when: String::new(),
            text: text.to_owned(),
            address: String::new(),
        }
        .check()
        .unwrap();
        dossier.add_typed(fields, at(1)).unwrap();
    }

    #[test]
    fn a_bible_is_fiction_waiting_for_the_user_with_no_source() {
        let mut dossier = dossier(&[Mark::Fiction]);
        let taken = dossier.take_bible(
            vec![
                bible(
                    EntryKind::Person,
                    Some("Mara"),
                    "A lighthouse keeper who hums.",
                ),
                BibleEntry {
                    when: Some("Year 3 of the drought".to_owned()),
                    ..bible(EntryKind::Event, None, "The well runs dry.")
                },
                bible(
                    EntryKind::Point,
                    None,
                    "No one may cross the salt flats at night.",
                ),
            ],
            at(5),
        );
        assert_eq!(taken.added, 3);
        for entry in dossier.entries() {
            assert_eq!(entry.mark, Mark::Fiction);
            assert_eq!(entry.state, EntryState::Suggested);
            assert!(entry.sources.is_empty());
            assert_eq!(entry.world_item, None);
        }
        // Nothing waiting reaches a prompt.
        assert_eq!(dossier.bible_so_far(), None);
    }

    #[test]
    fn a_bible_writes_persons_places_events_and_points_only_and_at_most_sixty() {
        let mut dossier = dossier(&[Mark::Fiction]);
        let taken = dossier.take_bible(
            vec![
                bible(EntryKind::Work, Some("The Book"), "A book."),
                bible(EntryKind::Thing, Some("Lamp"), "A lamp."),
                bible(
                    EntryKind::Place,
                    Some("Harbour"),
                    "A harbour of grey stone.",
                ),
            ],
            at(5),
        );
        assert_eq!((taken.added, taken.dropped), (1, 2));

        let mut dossier = self::dossier(&[Mark::Fiction]);
        let many: Vec<BibleEntry> = (0..70)
            .map(|n| {
                bible(
                    EntryKind::Point,
                    None,
                    &format!("Rule number {n} of the world."),
                )
            })
            .collect();
        let taken = dossier.take_bible(many, at(5));
        assert_eq!(taken.added, BIBLE_ENTRIES_MAX);
        assert_eq!(dossier.entries().len(), BIBLE_ENTRIES_MAX);
    }

    #[test]
    fn a_bible_breaks_no_entry_rule_and_brings_back_nothing_known() {
        let mut dossier = dossier(&[Mark::Fact, Mark::Fiction]);
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Point,
            "",
            "Magic costs memory.",
        );
        dossier.take_bible(vec![bible(EntryKind::Point, None, "Dragons sleep.")], at(2));
        let slept = dossier.entries().last().unwrap().id;
        dossier
            .set_state(slept, EntryState::Rejected, at(3))
            .unwrap();
        let taken = dossier.take_bible(
            vec![
                // A person needs a name.
                bible(EntryKind::Person, None, "Someone."),
                bible(EntryKind::Point, None, "magic  costs MEMORY"),
                bible(EntryKind::Point, None, "Dragons sleep."),
                bible(EntryKind::Point, None, &"x".repeat(401)),
            ],
            at(5),
        );
        assert_eq!((taken.added, taken.known, taken.dropped), (0, 2, 2));
        assert_eq!(dossier.entry(slept).unwrap().state, EntryState::Rejected);
    }

    #[test]
    fn a_bible_needs_fiction_and_keeps_the_dossiers_limit() {
        let mut facts = dossier(&[Mark::Fact]);
        let taken = facts.take_bible(vec![bible(EntryKind::Point, None, "A rule.")], at(5));
        assert_eq!((taken.added, taken.dropped), (0, 1));

        let mut full = dossier(&[Mark::Fiction]);
        for n in 0..MAX_DOSSIER_ENTRIES - 1 {
            typed(
                &mut full,
                Mark::Fiction,
                EntryKind::Point,
                "",
                &format!("Rule {n}."),
            );
        }
        let taken = full.take_bible(
            vec![
                bible(EntryKind::Point, None, "One more."),
                bible(EntryKind::Point, None, "And another."),
            ],
            at(5),
        );
        assert_eq!((taken.added, taken.over), (1, 1));
    }

    #[test]
    fn a_bible_keeps_the_confirmed_facts_and_myths_and_builds_on_confirmed_fiction() {
        let mut dossier = dossier(&[Mark::Fact, Mark::Myth, Mark::Fiction]);
        assert_eq!(dossier.bible_ground(), None);
        typed(
            &mut dossier,
            Mark::Fact,
            EntryKind::Place,
            "Lisbon",
            "An earthquake struck Lisbon.",
        );
        typed(
            &mut dossier,
            Mark::Myth,
            EntryKind::Point,
            "",
            "The bells rang alone.",
        );
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Person,
            "Inês",
            "A baker's girl.",
        );
        dossier.take_bible(
            vec![bible(EntryKind::Point, None, "Waiting fiction.")],
            at(4),
        );
        let ground = dossier.bible_ground().unwrap();
        assert!(ground.starts_with("Facts: state these as fact:\n"));
        assert!(ground.contains("- Place, Lisbon: An earthquake struck Lisbon."));
        assert!(ground.contains("Myths and legends"));
        assert!(!ground.contains("Inês"));
        let so_far = dossier.bible_so_far().unwrap();
        assert!(so_far.contains("- Person, Inês: A baker's girl."));
        assert!(!so_far.contains("Waiting fiction"));
    }

    #[test]
    fn only_a_confirmed_fiction_person_or_place_with_a_name_goes_to_the_world() {
        use crate::WorldKind;
        let mut dossier = dossier(&[Mark::Fact, Mark::Fiction]);
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Person,
            "Mara",
            "A keeper.",
        );
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Place,
            "Harbour",
            "Grey stone.",
        );
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Place,
            "",
            "Somewhere.",
        );
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Event,
            "Storm",
            "A storm.",
        );
        typed(
            &mut dossier,
            Mark::Fact,
            EntryKind::Person,
            "Ada Lovelace",
            "Wrote notes.",
        );
        dossier.take_bible(vec![bible(EntryKind::Person, Some("Tom"), "Waits.")], at(4));
        let kinds: Vec<Option<WorldKind>> = dossier
            .entries()
            .iter()
            .map(|entry| entry.world_kind())
            .collect();
        assert_eq!(
            kinds,
            [
                Some(WorldKind::Character),
                Some(WorldKind::Place),
                None,
                None,
                // A real person never goes to the World.
                None,
                // Waiting: confirmed first.
                None,
            ]
        );
    }

    #[test]
    fn a_bible_person_with_a_real_persons_name_is_left_out() {
        let mut dossier = dossier(&[Mark::Fact, Mark::Fiction]);
        typed(
            &mut dossier,
            Mark::Fact,
            EntryKind::Person,
            "Marquês de Pombal",
            "Rebuilt Lisbon after 1755.",
        );
        let taken = dossier.take_bible(
            vec![
                bible(
                    EntryKind::Person,
                    Some("Marquês de Pombal"),
                    "Walks the ruins at night.",
                ),
                bible(
                    EntryKind::Person,
                    Some("o velho marques de pombal"),
                    "Remembers the fire.",
                ),
                bible(EntryKind::Person, Some("Inês"), "His invented clerk."),
                // A place may carry the name: only people are drawn as one.
                bible(
                    EntryKind::Place,
                    Some("Praça do Marquês de Pombal"),
                    "A square.",
                ),
            ],
            at(2),
        );
        assert_eq!((taken.added, taken.dropped), (2, 2));
        let names: Vec<&str> = dossier
            .entries()
            .iter()
            .filter(|entry| entry.mark == Mark::Fiction)
            .filter_map(|entry| entry.name.as_deref())
            .collect();
        assert_eq!(names, ["Inês", "Praça do Marquês de Pombal"]);
    }

    #[test]
    fn a_fiction_person_named_as_a_real_one_or_too_long_for_the_world_is_not_saved() {
        use crate::{WorldItemDetails, WorldKind};
        let mut dossier = dossier(&[Mark::Fact, Mark::Fiction]);
        typed(
            &mut dossier,
            Mark::Fact,
            EntryKind::Person,
            "Ada Lovelace",
            "Wrote notes.",
        );
        // Typed by hand, so not left out: still never saved to the World.
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Person,
            "Young Ada Lovelace",
            "A dream of her.",
        );
        let longest = "N".repeat(WorldItemDetails::MAX_NAME_CHARS);
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Place,
            &longest,
            "A town.",
        );
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Place,
            &format!("{longest}N"),
            "A longer town.",
        );
        let kinds: Vec<(Option<WorldKind>, Option<WorldKind>)> = dossier
            .entries()
            .iter()
            .map(|entry| (entry.world_kind(), dossier.world_kind_of(entry.id)))
            .collect();
        assert_eq!(
            kinds,
            [
                (None, None),
                (Some(WorldKind::Character), None),
                (Some(WorldKind::Place), Some(WorldKind::Place)),
                (None, None),
            ]
        );
    }

    #[test]
    fn an_entry_that_stops_being_a_fiction_person_or_place_drops_its_world_link() {
        let mut dossier = dossier(&[Mark::Fact, Mark::Fiction]);
        typed(
            &mut dossier,
            Mark::Fiction,
            EntryKind::Person,
            "Mara",
            "A keeper.",
        );
        let id = dossier.entries()[0].id;
        let item = crate::WorldItemId::new();
        dossier.link_world_item(id, Some(item)).unwrap();
        let edit = |mark: Mark, kind: EntryKind, text: &str| {
            EntryDraft {
                mark,
                kind,
                name: "Mara".to_owned(),
                when: String::new(),
                text: text.to_owned(),
                address: String::new(),
            }
            .check()
            .unwrap()
        };
        dossier
            .edit(
                id,
                edit(Mark::Fiction, EntryKind::Person, "An old keeper."),
                at(5),
            )
            .unwrap();
        assert_eq!(dossier.entry(id).unwrap().world_item, Some(item));
        dossier
            .edit(
                id,
                edit(Mark::Fact, EntryKind::Person, "An old keeper."),
                at(6),
            )
            .unwrap();
        assert_eq!(dossier.entry(id).unwrap().world_item, None);
        dossier.link_world_item(id, Some(item)).unwrap();
        dossier
            .edit(id, edit(Mark::Fiction, EntryKind::Place, "A keep."), at(7))
            .unwrap();
        assert_eq!(dossier.entry(id).unwrap().world_item, None);
    }
}
