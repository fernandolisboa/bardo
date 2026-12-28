//! A script as a page to write on (#903): one sentence of narration to a
//! line, the way the scenes and the checks read it, without the lines
//! becoming part of the script. A line the page starts by itself comes
//! after the space that was there, which is what tells it from one the
//! script has: the text stored is the text shown without those breaks.

use std::ops::Range;

use crate::scene::{ends_sentence, sentence_spans};

/// `text` with each sentence on a line of its own.
pub fn lined_script(text: &str) -> String {
    let words = crate::spoken_words(text);
    let mut lined = String::with_capacity(text.len() + words.len() / 8);
    let mut from = 0;
    for pair in words.windows(2) {
        let gap = pair[0].end..pair[1].start;
        let between = &text[gap.clone()];
        lined.push_str(&text[from..gap.start]);
        if let Some(at) = between.find('\n') {
            // A break of the script's own, with no space before it: that
            // would read as one the page made.
            lined.push_str(&between[at..]);
        } else {
            lined.push_str(between);
            if ends_sentence(&text[pair[0].clone()]) {
                lined.push('\n');
            }
        }
        from = gap.end;
    }
    lined.push_str(&text[from..]);
    lined
}

/// The script that `lined` shows: without the breaks the page made. In a
/// script that `flows` ([`script_flows`]), Enter typed at the end of a
/// sentence starts the next line as the page does, so it is no break of
/// the script's either.
pub fn unlined_script(lined: &str, flows: bool) -> String {
    let mut text = String::with_capacity(lined.len());
    let mut lines = lined.split('\n').peekable();
    while let Some(line) = lines.next() {
        let Some(next) = lines.peek() else {
            text.push_str(line);
            break;
        };
        let words = line.trim_end();
        let ends = words
            .split_whitespace()
            .next_back()
            .is_some_and(ends_sentence);
        let single = ends && !next.trim().is_empty();
        if single && words.len() < line.len() {
            text.push_str(line);
        } else if single && flows {
            text.push_str(words);
            text.push(' ');
        } else {
            text.push_str(words);
            text.push('\n');
        }
    }
    text
}

/// Whether `text` breaks lines only between paragraphs, with a blank line.
pub fn script_flows(text: &str) -> bool {
    let lines: Vec<&str> = text.trim().split('\n').collect();
    lines
        .windows(2)
        .all(|pair| pair[0].trim().is_empty() || pair[1].trim().is_empty())
}

/// Where in `text` the `sentence` a check named is now, word for word: the
/// sentence that reads like it, the one nearest to the place it had when
/// that is known, or its words inside others. `None` when they are gone.
pub fn sentence_place(text: &str, sentence: &str, was: Option<usize>) -> Option<Range<usize>> {
    let wanted: Vec<&str> = sentence.split_whitespace().collect();
    if wanted.is_empty() {
        return None;
    }
    let words = crate::spoken_words(text);
    let place = |span: &Range<usize>| words[span.start].start..words[span.end - 1].end;
    let reads = |range: &Range<usize>| {
        text[range.clone()]
            .split_whitespace()
            .eq(wanted.iter().copied())
    };
    let whole = sentence_spans(text, &words)
        .into_iter()
        .enumerate()
        .map(|(index, span)| (index, place(&span)))
        .filter(|(_, range)| reads(range))
        .min_by_key(|(index, _)| was.map_or(0, |was| index.abs_diff(was)));
    if let Some((_, range)) = whole {
        return Some(range);
    }
    // Sentences that were joined, or one the words limit cuts elsewhere now.
    (0..words.len())
        .filter(|start| text[words[*start].clone()].starts_with(wanted[0]))
        .find_map(|start| {
            let ends = (start..words.len()).take(wanted.len());
            ends.map(|end| words[start].start..words[end].end)
                .find(reads)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the script is after it was shown and nothing was typed.
    fn untouched(text: &str) -> String {
        unlined_script(&lined_script(text), script_flows(text))
    }

    #[test]
    fn each_sentence_has_a_line_and_a_paragraph_keeps_its_blank_one() {
        let text = "It left in 1977. Who heard it? “Nobody.” They\n\nDecades later… it spoke.";
        assert_eq!(
            lined_script(text),
            "It left in 1977. \nWho heard it? \n“Nobody.” \nThey\n\nDecades later… \nit spoke."
        );
    }

    #[test]
    fn a_script_shown_and_not_touched_is_the_same_script() {
        for text in [
            "",
            "One.",
            "One. Two! Three",
            "Two  spaces.  After.",
            "A list:\n- one.\n- two.\n\nEnd. Really.",
            "A line.\nAnother. And one more.\n",
            "Coração. Ação? É isso…\n\n\nFim.",
            "In 1977 ( at last. ) it left. — Then?",
        ] {
            assert_eq!(untouched(text), text);
        }
    }

    #[test]
    fn only_spaces_nobody_hears_go_from_before_a_break() {
        assert_eq!(untouched("One. \nTwo.  \n\nThree."), "One.\nTwo.\n\nThree.");
    }

    #[test]
    fn the_lines_are_shown_the_same_after_the_script_is_saved() {
        for text in ["One. Two.\n\nThree. Four.", "One.\nTwo. Three."] {
            assert_eq!(lined_script(&untouched(text)), lined_script(text));
        }
    }

    #[test]
    fn enter_after_a_sentence_starts_a_line_and_no_break_in_a_script_that_flows() {
        let shown = lined_script("One. Two.");
        let typed = shown.replace("One. \n", "One.\nAnd a half.\n");
        assert_eq!(unlined_script(&typed, true), "One. And a half. Two.");
        // A script that breaks its own lines keeps the ones typed.
        assert_eq!(unlined_script(&typed, false), "One.\nAnd a half.\nTwo.");
        // In the middle of a sentence it is a break somebody wants.
        assert_eq!(
            unlined_script("One,\ntwo. \nThree.", true),
            "One,\ntwo. Three."
        );
        // Twice, it is a paragraph.
        assert_eq!(unlined_script("One.\n \nTwo.", true), "One.\n\nTwo.");
    }

    #[test]
    fn a_script_flows_while_only_paragraphs_break_it() {
        assert!(script_flows("One. Two.\n\nThree.\n"));
        assert!(!script_flows("One.\nTwo.\n\nThree."));
    }

    #[test]
    fn a_sentence_is_found_where_it_reads_word_for_word() {
        let text = lined_script("Nobody spoke. It left. Nobody spoke. The end.");
        let at = |sentence: &str, was| {
            sentence_place(&text, sentence, was).map(|range| (range.start, text[range].to_owned()))
        };
        assert_eq!(at("It left.", None), Some((15, "It left.".to_owned())));
        assert_eq!(at("Nobody spoke.", None), Some((0, "Nobody spoke.".into())));
        // Said twice: the one nearest to where it was.
        assert_eq!(
            at("Nobody spoke.", Some(2)),
            Some((25, "Nobody spoke.".into()))
        );
        assert_eq!(at("It left at dawn.", None), None);
        assert_eq!(at("", None), None);
    }

    #[test]
    fn a_sentence_joined_to_another_is_still_found() {
        let text = "Then he said “It left. Good” and more.";
        assert_eq!(
            sentence_place(text, "said “It left.", None).map(|range| &text[range]),
            Some("said “It left.")
        );
        assert_eq!(
            sentence_place(text, "said “It", Some(9)).map(|r| &text[r]),
            Some("said “It")
        );
        // Not from the middle of a word.
        assert_eq!(sentence_place("Unit left.", "it left.", None), None);
    }
}
