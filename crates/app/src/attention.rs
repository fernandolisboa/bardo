//! The one attention line of a screen (#899): in place of a stack of
//! notices over a video, one line that counts them, names the first two
//! in a few words and opens the rest. What shows, in what order and what
//! yields in a short line is decided here, without a window; a screen
//! gives each of its notices a weight and the words.
//!
//! What waits for an answer, the error of what the user just did and the
//! reason a button is off are no notices: they stand on the screen.

/// How much a notice weighs. The worst comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoticeWeight {
    /// Something failed or is over its limit.
    Danger,
    /// Something needs a look before it goes on.
    Warning,
    /// Worth knowing.
    Info,
    /// What goes on by itself or has just ended (a run ahead, a job at
    /// work): the line says it, and counts nothing for it.
    News,
}

impl NoticeWeight {
    fn counts(self) -> bool {
        self != NoticeWeight::News
    }
}

/// How many notices the line names.
const NAMED: usize = 2;

/// What the line shows of a screen's notices, each by its index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttentionLine {
    /// Every notice, as *See all* lists them: the one that leads, then the
    /// worst first, those of one weight in the order the screen gave them.
    pub order: Vec<usize>,
    /// The one that weighs the most, whose color the line takes.
    pub worst: usize,
    /// How many there are, news aside.
    pub count: usize,
    /// The ones the line names: the first two that count, or the first
    /// piece of news when none does.
    pub named: Vec<usize>,
    /// The first piece of news, said after the names.
    pub aside: Option<usize>,
}

/// What the line shows of notices that weigh `weights`; `None` with none
/// of them, when there is no line. The one that `leads`, if any, says why a
/// button in sight is off: it is named first, whatever it weighs (#880).
pub fn attention_line(weights: &[NoticeWeight], leads: Option<usize>) -> Option<AttentionLine> {
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by_key(|ix| weights[*ix]);
    let worst = *order.first()?;
    order.sort_by_key(|ix| leads != Some(*ix));
    let first = order[0];
    let count = weights.iter().filter(|weight| weight.counts()).count();
    let news = order.get(count).copied();
    let (named, aside) = if count == 0 {
        (vec![first], None)
    } else {
        (order[..count.min(NAMED)].to_vec(), news)
    };
    Some(AttentionLine {
        order,
        worst,
        count,
        named,
        aside,
    })
}

/// The narrowest a notice's short text is cut to, in px on screen, before
/// the one after it leaves.
const NAME_AT_LEAST: f32 = 120.;

/// What fits of the line in its room.
#[derive(Debug, Clone, PartialEq)]
pub struct AttentionFit {
    /// The width of each notice the line still names.
    pub named: Vec<f32>,
    /// Whether it still says the news after them.
    pub aside: bool,
}

/// Fits the words of the line into `room`, what is left of it once its
/// mark, its count and its buttons, which never yield, took theirs. The
/// news leaves first, then the second name; what is alone is cut with an
/// ellipsis. News `at_work` is what the user waits for: the second name
/// leaves before it, and the first is cut for it. `gap` is what stands
/// between two pieces.
pub fn fit_attention(
    room: f32,
    named: &[f32],
    aside: Option<f32>,
    at_work: bool,
    gap: f32,
) -> AttentionFit {
    let room = room.max(0.);
    let taken: f32 = named.iter().sum::<f32>() + gap * named.len().saturating_sub(1) as f32;
    if let Some(aside) = aside
        && taken + gap + aside <= room
    {
        return AttentionFit {
            named: named.to_vec(),
            aside: true,
        };
    }
    if at_work
        && let (Some(aside), Some(first)) = (aside, named.first())
        && room - gap - aside >= first.min(NAME_AT_LEAST)
    {
        return AttentionFit {
            named: vec![first.min(room - gap - aside)],
            aside: true,
        };
    }
    if taken <= room {
        return AttentionFit {
            named: named.to_vec(),
            aside: false,
        };
    }
    let Some(first) = named.first() else {
        return AttentionFit {
            named: Vec::new(),
            aside: false,
        };
    };
    // The second one is cut before it leaves, while enough of it reads.
    let left = room - first - gap;
    if named.len() > 1 && left >= NAME_AT_LEAST {
        return AttentionFit {
            named: vec![*first, left],
            aside: false,
        };
    }
    AttentionFit {
        named: vec![first.min(room)],
        aside: false,
    }
}

#[cfg(test)]
mod tests {
    use super::NoticeWeight::{Danger, Info, News, Warning};
    use super::*;

    #[test]
    fn with_no_notice_there_is_no_line() {
        assert_eq!(attention_line(&[], None), None);
    }

    #[test]
    fn one_notice_is_the_line() {
        let line = attention_line(&[Info], None).expect("a line");
        assert_eq!((line.count, line.named, line.aside), (1, vec![0], None));
    }

    #[test]
    fn the_worst_comes_first_and_equals_keep_their_order() {
        let line = attention_line(&[Info, Warning, Danger, Warning, Info], None).expect("a line");
        assert_eq!(line.order, [2, 1, 3, 0, 4]);
        assert_eq!(line.count, 5);
        assert_eq!(line.named, [2, 1]);
    }

    #[test]
    fn why_a_button_is_off_is_named_before_what_weighs_more() {
        let line = attention_line(&[Danger, Warning, Info, News], Some(2)).expect("a line");
        assert_eq!(line.named, [2, 0]);
        assert_eq!(line.order, [2, 0, 1, 3]);
        assert_eq!((line.count, line.worst, line.aside), (3, 0, Some(3)));
    }

    #[test]
    fn news_is_said_but_never_counted() {
        let line = attention_line(&[News, Info, Warning], None).expect("a line");
        assert_eq!(line.count, 2);
        assert_eq!(line.named, [2, 1]);
        assert_eq!(line.aside, Some(0));
        assert_eq!(line.order, [2, 1, 0]);
    }

    #[test]
    fn news_alone_is_the_line() {
        let line = attention_line(&[News, News], None).expect("a line");
        assert_eq!((line.count, line.named, line.aside), (0, vec![0], None));
        assert_eq!(line.order, [0, 1]);
    }

    #[test]
    fn a_short_line_drops_the_news_then_the_second_name_then_cuts() {
        let fit = |room| fit_attention(room, &[200., 200.], Some(100.), false, 10.);
        assert_eq!(
            fit(520.),
            AttentionFit {
                named: vec![200., 200.],
                aside: true
            }
        );
        assert_eq!(
            fit(519.),
            AttentionFit {
                named: vec![200., 200.],
                aside: false
            }
        );
        assert_eq!(fit(409.).named, [200., 199.]);
        assert_eq!(fit(330.).named, [200., 120.]);
        assert_eq!(fit(329.).named, [200.]);
        assert_eq!(fit(150.).named, [150.]);
        assert_eq!(fit(-5.).named, [0.]);
    }

    #[test]
    fn what_is_at_work_outlives_the_second_name() {
        let fit = |room| fit_attention(room, &[200., 200.], Some(100.), true, 10.);
        assert_eq!((fit(520.).named, fit(520.).aside), (vec![200., 200.], true));
        assert_eq!((fit(519.).named, fit(519.).aside), (vec![200.], true));
        assert_eq!((fit(230.).named, fit(230.).aside), (vec![120.], true));
        assert_eq!((fit(229.).named, fit(229.).aside), (vec![200.], false));
    }
}
