//! A form filled from a record that changed since it was read: what the user
//! typed stays, and every field left alone takes what is stored now. A save
//! writes the whole form, so a field left as it was read would bring back
//! what another place changed (#1008).

/// `typed`, a field first filled with `read`, over what is `stored` now.
pub(crate) fn field<T: PartialEq + Clone>(typed: T, read: &T, stored: &T) -> T {
    if typed == *read {
        stored.clone()
    } else {
        typed
    }
}

/// [`field`] of a text: the spaces around it, which no save keeps, are not
/// a change.
pub(crate) fn text(typed: String, read: &str, stored: &str) -> String {
    if typed.trim() == read.trim() {
        stored.to_owned()
    } else {
        typed
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        GenerationPresets, LearnedStyleDraft, PersonaDraft, ProductDraft, VoiceRef, WorldItemDraft,
    };

    fn narrator(name: &str, tone: &str) -> PersonaDraft {
        PersonaDraft {
            name: name.into(),
            tone: tone.into(),
            voice: Some(VoiceRef::elevenlabs("one", "One").unwrap()),
            ..PersonaDraft::default()
        }
    }

    #[test]
    fn a_field_left_alone_takes_what_is_stored() {
        let (read, stored) = (narrator("Ana", "calm"), narrator("Bia", "calm"));
        let typed = narrator(" Ana ", "warm");
        assert_eq!(
            typed.typed_over(&read, &stored),
            narrator("Bia", "warm"),
            "spaces are not a change of the name"
        );
    }

    #[test]
    fn what_was_typed_wins_over_what_is_stored() {
        let (read, stored) = (narrator("Ana", "calm"), narrator("Bia", "dry"));
        let typed = narrator("", "warm");
        assert_eq!(typed.clone().typed_over(&read, &stored), typed);
        assert_eq!(read.clone().typed_over(&read, &stored), stored);
    }

    #[test]
    fn a_voice_and_whether_it_is_real_go_together() {
        let read = narrator("Ana", "");
        let stored = PersonaDraft {
            voice: Some(VoiceRef::elevenlabs("clone", "Clone").unwrap()),
            realistic_voice: true,
            ..read.clone()
        };
        let typed = PersonaDraft {
            voice: Some(VoiceRef::elevenlabs("other", "Other").unwrap()),
            ..read.clone()
        };
        assert_eq!(typed.clone().typed_over(&read, &stored), typed);
        assert_eq!(read.clone().typed_over(&read, &stored), stored);
    }

    #[test]
    fn each_preset_is_a_field_of_its_own() {
        let with = |stability, speed| PersonaDraft {
            presets: GenerationPresets {
                stability,
                speed,
                ..GenerationPresets::default()
            },
            ..narrator("Ana", "")
        };
        let merged = with(10, 100).typed_over(&with(50, 100), &with(50, 110));
        assert_eq!(merged, with(10, 110));
    }

    #[test]
    fn the_other_forms_keep_and_take_by_field_too() {
        let product = |name: &str, facts: &str| ProductDraft {
            name: name.into(),
            facts: facts.into(),
            ..ProductDraft::default()
        };
        assert_eq!(
            product("Mug", "Blue\nLight")
                .typed_over(&product("Mug", "Blue"), &product("Cup", "Blue")),
            product("Cup", "Blue\nLight")
        );
        let item = |name: &str, never: &str| WorldItemDraft {
            name: name.into(),
            never: never.into(),
            ..WorldItemDraft::default()
        };
        assert_eq!(
            item("Ana", "runs").typed_over(&item("Ana", ""), &item("Bia", "")),
            item("Bia", "runs")
        );
        let style = |name: &str, last: &str| {
            let mut draft = LearnedStyleDraft {
                name: name.into(),
                ..LearnedStyleDraft::default()
            };
            draft.sections[5] = last.into();
            draft
        };
        assert_eq!(
            style("Ink", "fast").typed_over(&style("Ink", "slow"), &style("Pen", "slow")),
            style("Pen", "fast")
        );
    }
}
