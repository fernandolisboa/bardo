//! A script as a page to write on (#903): one sentence of narration to a
//! line, the way the scenes and the checks read it, without the lines
//! becoming part of the script. The page starts a line by adding a break
//! to the text it shows, and remembers where: every other break is the
//! script's, or one somebody typed, and is never lost.

use std::ops::Range;

use crate::scene::{ends_sentence, sentence_spans};

/// A script as its page shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinedScript {
    pub text: String,
    /// Where in `text` the breaks are that only the page has.
    pub breaks: Vec<usize>,
}

/// `text` with each sentence on a line of its own.
pub fn lined_script(text: &str) -> LinedScript {
    let words = crate::spoken_words(text);
    let mut lined = LinedScript::default();
    let mut from = 0;
    for pair in words.windows(2) {
        let next = pair[1].start;
        if text[pair[0].end..next].contains('\n') || !ends_sentence(&text[pair[0].clone()]) {
            continue;
        }
        lined.text.push_str(&text[from..next]);
        lined.breaks.push(lined.text.len());
        lined.text.push('\n');
        from = next;
    }
    lined.text.push_str(&text[from..]);
    lined
}

/// The script that `lined` shows: without the `breaks` of the page. One
/// beside a line left blank stays, since there the user sees a paragraph.
pub fn unlined_script(lined: &str, breaks: &[usize]) -> String {
    unlined_part(lined, breaks, 0..lined.len())
}

/// The `part` of the script that `lined` shows, as [`unlined_script`] has
/// it.
pub fn unlined_part(lined: &str, breaks: &[usize], part: Range<usize>) -> String {
    let mut text = String::with_capacity(part.len());
    let mut from = part.start;
    for &at in breaks.iter().filter(|at| part.contains(at)) {
        let (before, after) = (&lined[..at], &lined[at + 1..]);
        let blank = |line: Option<&str>| line.is_some_and(|line| line.trim().is_empty());
        let paragraph = blank(before.rsplit('\n').next()) || blank(after.split('\n').next());
        if paragraph && !after.trim().is_empty() {
            continue;
        }
        text.push_str(&lined[from..at]);
        // Somebody typed at the end of the line, past its space.
        if !before.ends_with(char::is_whitespace)
            && !after.is_empty()
            && !after.starts_with(char::is_whitespace)
        {
            text.push(' ');
        }
        from = at + 1;
    }
    text.push_str(&lined[from..part.end]);
    text
}

/// Where the `breaks` of the page in `from` are in `to`, the same text
/// after an edit. A break that came with the edit is not one of them.
pub fn breaks_after(from: &str, breaks: &[usize], to: &str) -> Vec<usize> {
    let same = |a: &u8, b: &u8| a == b;
    let head = (from.bytes().zip(to.bytes()))
        .take_while(|(a, b)| same(a, b))
        .count();
    let most = from.len().min(to.len()) - head;
    let tail = (from.bytes().rev().zip(to.bytes().rev()))
        .take(most)
        .take_while(|(a, b)| same(a, b))
        .count();
    let (from_end, to_end) = (from.len() - tail, to.len() - tail);
    // One edit can change words on many lines (*Replace all*): with as many
    // breaks as before, a break keeps its place if a word beside it does.
    let within = |text: &str, end: usize| -> Vec<usize> {
        (text.bytes().enumerate().take(end).skip(head))
            .filter(|(_, byte)| *byte == b'\n')
            .map(|(at, _)| at)
            .collect()
    };
    let (old, new) = (within(from, from_end), within(to, to_end));
    let beside = |text: &'_ str, at: usize| {
        let last = text[..at].rsplit('\n').next().unwrap_or_default();
        let next = text[at + 1..].split('\n').next().unwrap_or_default();
        (
            last.split_whitespace().next_back().map(str::to_owned),
            next.split_whitespace().next().map(str::to_owned),
        )
    };
    breaks
        .iter()
        .filter_map(|&at| {
            if at < head {
                return Some(at);
            }
            if at >= from_end {
                return Some(at - from_end + to_end);
            }
            let moved = *new.get(old.binary_search(&at).ok()?)?;
            let (was, is) = (beside(from, at), beside(to, moved));
            (old.len() == new.len() && (was.0 == is.0 || was.1 == is.1)).then_some(moved)
        })
        .collect()
}

/// Where in `text` each sentence that a check named is now, word for word:
/// the sentence that reads like it, the one nearest to the place it had
/// when that is known, or its words inside others. `None` when they are
/// gone.
pub fn sentence_places<'a>(
    text: &str,
    sentences: impl IntoIterator<Item = (&'a str, Option<usize>)>,
) -> Vec<Option<Range<usize>>> {
    let words = crate::spoken_words(text);
    let spans: Vec<Range<usize>> = sentence_spans(text, &words)
        .into_iter()
        .map(|span| words[span.start].start..words[span.end - 1].end)
        .collect();
    sentences
        .into_iter()
        .map(|(sentence, was)| sentence_place(text, &words, &spans, sentence, was))
        .collect()
}

fn sentence_place(
    text: &str,
    words: &[Range<usize>],
    spans: &[Range<usize>],
    sentence: &str,
    was: Option<usize>,
) -> Option<Range<usize>> {
    let wanted: Vec<&str> = sentence.split_whitespace().collect();
    let first = wanted.first()?;
    let reads = |range: &Range<usize>| {
        text[range.clone()]
            .split_whitespace()
            .eq(wanted.iter().copied())
    };
    let whole = spans
        .iter()
        .enumerate()
        .filter(|(_, range)| reads(range))
        .min_by_key(|(index, _)| was.map_or(0, |was| index.abs_diff(was)));
    if let Some((_, range)) = whole {
        return Some(range.clone());
    }
    // Sentences that were joined, or one the words limit cuts elsewhere now.
    (0..words.len())
        .filter(|start| text[words[*start].clone()].starts_with(first))
        .find_map(|start| {
            let ends = (start..words.len()).take(wanted.len());
            ends.map(|end| words[start].start..words[end].end)
                .find(reads)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The script after `edit` on its page.
    fn edited(text: &str, edit: impl Fn(&str) -> String) -> String {
        let lined = lined_script(text);
        let to = edit(&lined.text);
        assert_ne!(to, lined.text, "the edit did nothing");
        unlined_script(&to, &breaks_after(&lined.text, &lined.breaks, &to))
    }

    #[test]
    fn each_sentence_has_a_line_and_a_paragraph_keeps_its_blank_one() {
        let text = "It left in 1977. Who heard it? “Nobody.” They\n\nDecades later… it spoke.";
        assert_eq!(
            lined_script(text).text,
            "It left in 1977. \nWho heard it? \n“Nobody.” \nThey\n\nDecades later… \nit spoke."
        );
    }

    #[test]
    fn a_script_shown_and_not_touched_is_the_same_to_the_byte() {
        for text in [
            "",
            "One.",
            "One. Two! Three",
            "Two  spaces.  After.",
            "A list:\n- one.\n- two.\n\nEnd. Really.",
            "A line.\nAnother. And one more.\n",
            "Coração. Ação? É isso…\n\n\nFim.",
            "In 1977 ( at last. ) it left. — Then?",
            "One. \nTwo.  \n\nThree.",
            "One. \n— Two.",
            "One. \n***\nTwo. Three.",
            "— Olá. Oi.\r\n— Tudo bem? Tudo.\r\n\r\nFim.",
            "One.\u{a0}Two.\u{a0}\nThree.",
        ] {
            let lined = lined_script(text);
            assert_eq!(unlined_script(&lined.text, &lined.breaks), text);
        }
    }

    #[test]
    fn a_line_joined_to_the_next_by_its_words_takes_no_break_along() {
        let text = "He left. She stayed. The end.";
        assert_eq!(
            edited(text, |shown| shown.replace("left.", "left,")),
            "He left, She stayed. The end."
        );
        assert_eq!(
            edited("Dr. Smith left. Bye.", |shown| shown
                .replace("Dr.", "Doctor")),
            "Doctor Smith left. Bye."
        );
        // Typed at the end of the line, after its space.
        assert_eq!(
            edited(text, |shown| shown.replace("left. \n", "left. At dawn.\n")),
            "He left. At dawn. She stayed. The end."
        );
        // Joined by hand.
        assert_eq!(
            edited(text, |shown| shown.replacen('\n', "", 1)),
            "He left. She stayed. The end."
        );
    }

    #[test]
    fn a_break_somebody_types_or_pastes_is_never_lost() {
        let text = "One. Two. Three.";
        for (typed, kept) in [
            // In the middle of a sentence, and after a space.
            ("Buy \nmilk.", "Buy \nmilk."),
            ("A. \nB.", "A. \nB."),
            ("Buy:\n- one.\n- two.", "Buy:\n- one.\n- two."),
            ("— Olá.\n— Tudo bem?", "— Olá.\n— Tudo bem?"),
            ("A.\r\nB.", "A.\r\nB."),
        ] {
            assert_eq!(
                edited(text, |shown| shown.replace("Two.", typed)),
                format!("One. {kept} Three.")
            );
            assert_eq!(edited(text, |_| typed.to_owned()), kept);
        }
        // Enter at the end of a line leaves a blank one: a paragraph.
        assert_eq!(
            edited(text, |shown| shown.replacen('\n', "\n\n", 1)),
            "One. \n\nTwo. Three."
        );
        // The last sentence deleted leaves no break at the end.
        assert_eq!(
            edited(text, |shown| shown.replace("Three.", "")),
            "One. Two. "
        );
    }

    #[test]
    fn words_replaced_on_every_line_leave_the_breaks_of_the_page() {
        assert_eq!(
            edited("The cat ran. The cat hid. The cat slept.", |shown| shown
                .replace("cat", "dog")),
            "The dog ran. The dog hid. The dog slept."
        );
    }

    #[test]
    fn a_part_is_copied_as_the_script_has_it() {
        let LinedScript { text, breaks } = lined_script("One. Two. Three.\nFour.");
        let from = text.find("Two").unwrap();
        assert_eq!(
            unlined_part(&text, &breaks, from..text.len()),
            "Two. Three.\nFour."
        );
        assert_eq!(unlined_part(&text, &breaks, from..from + 3), "Two");
    }

    fn place(text: &str, sentence: &str, was: Option<usize>) -> Option<Range<usize>> {
        sentence_places(text, [(sentence, was)]).remove(0)
    }

    #[test]
    fn a_sentence_is_found_where_it_reads_word_for_word() {
        let text = lined_script("Nobody spoke. It left. Nobody spoke. The end.").text;
        let at = |sentence: &str, was| {
            place(&text, sentence, was).map(|range| (range.start, text[range].to_owned()))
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
            place(text, "said “It left.", None).map(|range| &text[range]),
            Some("said “It left.")
        );
        assert_eq!(
            place(text, "said “It", Some(9)).map(|r| &text[r]),
            Some("said “It")
        );
        // Not from the middle of a word.
        assert_eq!(place("Unit left.", "it left.", None), None);
    }
}
