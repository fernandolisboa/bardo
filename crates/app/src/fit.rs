//! What a part that is one line high gives up when its row is too short
//! (docs/spec/interface-styles.md, "Header, tabs and stages"): a header
//! shortens its title and then puts facts away, a tab row puts tabs
//! behind a menu, and a video's stage strip drops facts and then names.
//! Nothing ever wraps. The interface measures what each piece needs and
//! asks here what shows; the rules are plain arithmetic, so they are
//! tested without a window. Widths are in px, at whatever size they were
//! measured.

/// How short a header's title may get before facts leave, in px at 100%
/// interface size, for a title [`TITLE_AT_LEAST_SIZE`] px high. A title
/// that needs less keeps what it needs.
pub const TITLE_AT_LEAST: f32 = 160.;

/// How many times its least a title keeps while a fact is still on the
/// line (#660): about thirty letters in the widest of the themes' fonts
/// (#900), which holds most titles whole.
/// A longer one shortens to this before the facts leave.
pub const TITLE_AT_EASE: f32 = 2.5;

/// The text size [`TITLE_AT_LEAST`] is for, in px at 100% interface size.
pub const TITLE_AT_LEAST_SIZE: f32 = 18.;

/// How short a title in text `title_size` px high may get before facts
/// leave (#639): [`TITLE_AT_LEAST`] holds as many letters at any size, so
/// a display title in a style of large titles is not cut to a word.
pub fn title_floor(title_size: f32) -> f32 {
    TITLE_AT_LEAST * (title_size / TITLE_AT_LEAST_SIZE).max(1.)
}

/// What a header shows of its title and its facts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderFit {
    /// The width the title gets: all it needs, or less with an ellipsis.
    pub title: f32,
    /// How many facts show, from the first; the others wait behind "+N".
    pub facts: usize,
}

/// Fits a header's line into `room`: `before` is what stands before the
/// title (the way here), which never yields; `title` and `facts` what
/// each needs, `more` what the "+N" that holds the facts put away needs,
/// and `title_at_least` the title's floor ([`title_floor`]). Facts leave
/// first, from the right, while the title would be shorter than its ease
/// ([`TITLE_AT_EASE`] times its floor, #660): the title names what is
/// open, and the facts stay one click away behind "+N". Once none is
/// left the title shortens to what the line has.
pub fn fit_header(
    room: f32,
    before: f32,
    title: f32,
    title_at_least: f32,
    facts: &[f32],
    more: f32,
    gap: f32,
) -> HeaderFit {
    // What everything but the title takes with `shown` facts on the line.
    let rest = |shown: usize| {
        let hidden = shown < facts.len();
        let pieces = usize::from(before > 0.) + 1 + shown + usize::from(hidden);
        before
            + facts[..shown].iter().sum::<f32>()
            + if hidden { more } else { 0. }
            + gap * pieces.saturating_sub(1) as f32
    };
    // The title at its ease, with as many facts as the line still holds.
    let ease = title.min(title_at_least * TITLE_AT_EASE);
    let shown = (0..=facts.len())
        .rev()
        .find(|shown| room - rest(*shown) >= ease)
        .unwrap_or(0);
    HeaderFit {
        title: (room - rest(shown)).clamp(0., title),
        facts: shown,
    }
}

/// The tabs of a row that show, in their order, when `room` does not hold
/// them all: `tabs` is what each needs, `more` what the menu that holds
/// the others needs. The selected tab always shows; the others leave from
/// the right.
pub fn fit_tabs(room: f32, tabs: &[f32], selected: usize, more: f32, gap: f32) -> Vec<usize> {
    let all: f32 = tabs.iter().sum::<f32>() + gap * tabs.len().saturating_sub(1) as f32;
    if all <= room {
        return (0..tabs.len()).collect();
    }
    let selected = selected.min(tabs.len().saturating_sub(1));
    // The selected tab and the menu are in; the others join from the left
    // while they fit, and none shows after one that left.
    let mut used = tabs.get(selected).copied().unwrap_or(0.) + gap + more;
    let mut shown = Vec::new();
    for (ix, tab) in tabs.iter().enumerate() {
        if ix == selected {
            continue;
        }
        if used + gap + tab > room {
            break;
        }
        used += gap + tab;
        shown.push(ix);
    }
    if !tabs.is_empty() {
        shown.push(selected);
        shown.sort_unstable();
    }
    shown
}

/// How much of a stage its place in the strip shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StageForm {
    /// The mark alone, closer to its neighbours.
    Tight,
    /// The mark alone; the name is its tooltip.
    Mark,
    /// The mark and the name.
    Named,
    /// The mark, the name and the stage's fact.
    Whole,
}

/// What a stage needs in each form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageNeeds {
    pub whole: f32,
    pub named: f32,
    pub mark: f32,
    pub tight: f32,
}

impl StageNeeds {
    fn of(&self, form: StageForm) -> f32 {
        match form {
            StageForm::Whole => self.whole,
            StageForm::Named => self.named,
            StageForm::Mark => self.mark,
            StageForm::Tight => self.tight,
        }
    }
}

/// The form each stage of a strip takes in `room`, with the stage at
/// `current` on screen. While the strip does not fit, stages give up
/// their fact, then their name, the ones farthest from the stage on
/// screen first (of two as far, the later one). The stage on screen
/// always keeps its name (#639): it says where the user is. Where the
/// marks beside that name still run past the end, all of them draw closer
/// together (#934).
pub fn fit_strip(room: f32, stages: &[StageNeeds], current: usize, gap: f32) -> Vec<StageForm> {
    let mut forms = vec![StageForm::Whole; stages.len()];
    let needed = |forms: &[StageForm]| {
        stages
            .iter()
            .zip(forms)
            .map(|(stage, form)| stage.of(*form))
            .sum::<f32>()
            + gap * stages.len().saturating_sub(1) as f32
    };
    // Farthest from the stage on screen first, the later of two as far.
    let mut order: Vec<usize> = (0..stages.len()).collect();
    order.sort_by_key(|ix| {
        (
            std::cmp::Reverse(ix.abs_diff(current)),
            std::cmp::Reverse(*ix),
        )
    });
    for form in [StageForm::Named, StageForm::Mark] {
        for ix in &order {
            if needed(&forms) <= room {
                return forms;
            }
            if form == StageForm::Mark && *ix == current {
                continue;
            }
            forms[*ix] = form;
        }
    }
    if needed(&forms) > room {
        for (ix, form) in forms.iter_mut().enumerate() {
            if ix != current {
                *form = StageForm::Tight;
            }
        }
    }
    forms
}

/// How many of a strip's stages, from the first, show whole in `room` in
/// the `forms` they take there ([`fit_strip`]): the line cuts the others.
pub fn strip_shows(room: f32, stages: &[StageNeeds], forms: &[StageForm], gap: f32) -> usize {
    let ends = stages.iter().zip(forms).scan(-gap, |end, (stage, form)| {
        *end += gap + stage.of(*form);
        Some(*end)
    });
    // Each is placed on a whole pixel.
    ends.take_while(|end| *end <= room + 1.).count()
}

/// Whether a line of stages, each an equal share of `room` with `gap`
/// between two, holds every stage's name whole (#639): names that need
/// `names`. When it does not, only the stage on screen is named, never
/// a stump of each.
pub fn stage_names_fit(room: f32, names: &[f32], gap: f32) -> bool {
    if names.is_empty() {
        return true;
    }
    let share = (room - gap * (names.len() - 1) as f32) / names.len() as f32;
    // Half a pixel of rounding is still whole.
    names.iter().all(|name| *name <= share + 0.5)
}

/// What a toolbar's end shows when the bar is too short for all of it.
/// Each form gives up one more thing than the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolbarForm {
    /// Not even the bare actions fit: they show from the first and the
    /// bar cuts the rest (a window narrower than Bardo's smallest).
    Cut,
    /// The actions as icons where they have one, the leading one with its
    /// name and amount alone. Each keeps its amount (#875).
    Icons,
    /// The actions that do not lead as icons, the leading one whole with
    /// all of its price.
    Lead,
    /// Every action whole; the facts have left.
    Actions,
    /// The facts and every action.
    Whole,
}

/// What the end of a toolbar needs in each form, widest first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToolbarNeeds {
    pub whole: f32,
    pub actions: f32,
    pub lead: f32,
    pub icons: f32,
}

/// Fits a toolbar's line into `room`: `start` is what its controls need
/// (the filter, the view switch), which never yield, and `end` what its
/// facts and actions need in each form. The facts leave first, then the
/// actions that do not lead shrink to icons, then what stands
/// beside the leading action's amount leaves for its tooltip. No amount
/// leaves before its button (#875).
pub fn fit_toolbar(room: f32, start: f32, end: ToolbarNeeds, gap: f32) -> ToolbarForm {
    let left = room - start - if start > 0. { gap } else { 0. };
    [
        (ToolbarForm::Whole, end.whole),
        (ToolbarForm::Actions, end.actions),
        (ToolbarForm::Lead, end.lead),
        (ToolbarForm::Icons, end.icons),
    ]
    .into_iter()
    .find(|(_, needed)| *needed <= left)
    .map_or(ToolbarForm::Cut, |(form, _)| form)
}

/// How a toolbar lays out in its room (#637): the form its end takes
/// and the lines it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarFit {
    pub form: ToolbarForm,
    /// One, or two: the controls on the first line and the facts and
    /// actions on the second.
    pub lines: usize,
    /// The controls in their shorter form (a view switch as one button
    /// with a menu).
    pub shorter: bool,
}

/// Fits a toolbar into `room` as [`fit_toolbar`] does while its end fits
/// beside its controls, at least as icons with the leading action whole.
/// The controls take their shorter form (`shorter` is what they then
/// need; the same as `start` when they have none) where that keeps the
/// actions' names (#899), and where the end does not fit otherwise; only
/// when that does not hold the end either, the toolbar takes a
/// second line rather than cut its actions (#637): the controls on the
/// first (shorter too when even they alone do not fit), and the end in
/// the widest form the second holds. A toolbar with no controls keeps
/// one line.
pub fn fit_toolbar_lines(
    room: f32,
    start: f32,
    shorter: f32,
    end: ToolbarNeeds,
    gap: f32,
) -> ToolbarFit {
    let form = fit_toolbar(room, start, end, gap);
    let one_line = |form, shorter| ToolbarFit {
        form,
        lines: 1,
        shorter,
    };
    if form >= ToolbarForm::Actions || start <= 0. {
        return one_line(form, false);
    }
    if shorter < start {
        let with_shorter = fit_toolbar(room, shorter, end, gap);
        if with_shorter >= ToolbarForm::Actions
            || (form == ToolbarForm::Cut && with_shorter != ToolbarForm::Cut)
        {
            return one_line(with_shorter, true);
        }
    }
    if form != ToolbarForm::Cut {
        return one_line(form, false);
    }
    ToolbarFit {
        form: fit_toolbar(room, 0., end, gap),
        lines: 2,
        shorter: start > room && shorter < start,
    }
}

/// The least room, in px at 100%, in which a form's groups lay their
/// fields in two columns (#402): a Wide window's record column in
/// Bancada has it, a Medium or a Narrow one's does not.
pub const FORM_TWO_FROM: f32 = 576.;

/// How many columns a form's fields take in `room`: two when the width
/// allows, one below.
pub fn form_columns(room: f32) -> usize {
    if room >= FORM_TWO_FROM { 2 } else { 1 }
}

/// The least width, in px at 100%, a card of a few to pick from is read
/// at: a theme, with its kind and its contrast on one line.
pub const CARD_AT_LEAST: f32 = 160.;

/// How many of `count` cards, `gap` apart, a row takes in `room`: all of
/// them, or three where that would make them too narrow. Five are a row,
/// or three and two, never four and one (#878).
pub fn cards_in_row(room: f32, gap: f32, count: usize) -> usize {
    let whole = count as f32 * (CARD_AT_LEAST + gap) - gap;
    if room >= whole { count } else { count.min(3) }
}

/// The width of a gallery's cards in a room `room` wide, `gap` apart,
/// where the style draws them `card` wide: the cards of a row share all
/// of it, as many as bring their width closest to the style's (#900).
/// Every row holds as many, so a last row's cards are as wide as the
/// others'.
pub fn gallery_card(room: f32, card: f32, gap: f32) -> f32 {
    let shared = |columns: f32| (room - gap * (columns - 1.)) / columns;
    // As many as fit at the style's width, or one more, a little narrower.
    let whole = ((room + gap) / (card + gap)).floor().max(1.);
    let (wide, narrow) = (shared(whole), shared(whole + 1.));
    let width = if wide - card > card - narrow {
        narrow
    } else {
        wide
    };
    width.floor().max(0.)
}

/// A form group's fields in rows, as indices into `wide` (one flag per
/// field, in order): a wide field (a text area, a picker of several
/// parts) takes a row of its own, the others fill `columns` per row in
/// their order. A field left alone on a row keeps one column's width.
pub fn form_rows(wide: &[bool], columns: usize) -> Vec<Vec<usize>> {
    let columns = columns.max(1);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut open = false;
    for (ix, wide) in wide.iter().enumerate() {
        if *wide {
            rows.push(vec![ix]);
            open = false;
            continue;
        }
        match rows.last_mut().filter(|row| open && row.len() < columns) {
            Some(row) => row.push(ix),
            None => {
                rows.push(vec![ix]);
                open = true;
            }
        }
    }
    rows
}

/// How many of a line's tools show, from the first, in `room` (#877):
/// `tools` is what each needs and `end` what stands at the line's end
/// (the timeline's zoom). The ones that do not fit wait in a menu that
/// needs `more`; with all of them on the line there is no menu.
pub fn fit_tools(room: f32, tools: &[f32], more: f32, end: f32, gap: f32) -> usize {
    let taken = |count: usize| tools[..count].iter().map(|tool| tool + gap).sum::<f32>();
    let room = room - end;
    if taken(tools.len()) <= room {
        return tools.len();
    }
    (0..tools.len())
        .rev()
        .find(|count| taken(*count) + more + gap <= room)
        .unwrap_or(0)
}

/// How high a lane of the timeline may be, in px: the least that still
/// shows what it says, the height it has at ease, and the most it takes
/// from a timeline made taller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneHeights {
    pub least: f32,
    pub ease: f32,
    pub most: f32,
}

/// Shares `room` among the timeline's lanes (#877), in whole px, so all
/// of them are in view: each gives up, or takes, the same part of what
/// it can. With less room than their least they keep their least, and
/// the timeline scrolls.
pub fn fit_lanes<const N: usize>(room: f32, lanes: [LaneHeights; N]) -> [f32; N] {
    let total = |height: fn(&LaneHeights) -> f32| lanes.iter().map(height).sum::<f32>();
    let (least, ease, most) = (total(|l| l.least), total(|l| l.ease), total(|l| l.most));
    let part = |from: f32, to: f32| {
        if to > from {
            ((room - from) / (to - from)).clamp(0., 1.)
        } else {
            1.
        }
    };
    let (up_to_ease, past_ease) = (part(least, ease), part(ease, most));
    lanes.map(|lane| {
        let height = lane.least
            + (lane.ease - lane.least) * up_to_ease
            + (lane.most - lane.ease) * past_ease;
        height.floor()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f32 = 8.;

    #[test]
    fn five_cards_take_one_row_or_three_and_two() {
        for (room, row) in [(920., 5), (848., 5), (847., 3), (680., 3), (536., 3)] {
            assert_eq!(cards_in_row(room, 12., 5), row, "{room} px");
        }
        assert_eq!(cards_in_row(300., 12., 2), 2);
    }

    #[test]
    fn a_strip_shows_the_stages_that_end_in_its_room() {
        let stage = StageNeeds {
            whole: 90.,
            named: 60.,
            mark: 30.,
            tight: 20.,
        };
        let (stages, forms) = (
            [stage; 3],
            [StageForm::Named, StageForm::Mark, StageForm::Mark],
        );
        // They end at 60, 98 and 136.
        for (room, shown) in [
            (136., 3),
            (135., 3),
            (134., 2),
            (98., 2),
            (96., 1),
            (40., 0),
        ] {
            assert_eq!(strip_shows(room, &stages, &forms, GAP), shown, "{room} px");
        }
        assert_eq!(strip_shows(40., &[], &[], GAP), 0);
    }

    #[test]
    fn a_header_with_room_shows_its_title_and_every_fact() {
        let fit = fit_header(600., 50., 200., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 200.,
                facts: 2,
            }
        );
    }

    #[test]
    fn facts_leave_before_the_title_goes_under_its_ease() {
        // With both facts the title would get 186 and with one 216, under
        // the 300 it needs (its ease is 400); with none, 50 + 30 and two
        // gaps take 96 of 400: the title is whole.
        let fit = fit_header(400., 50., 300., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 300.,
                facts: 0,
            }
        );
        // A fact stays where the title is whole beside it.
        let fit = fit_header(484., 50., 300., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 300.,
                facts: 1,
            }
        );
    }

    #[test]
    fn a_long_title_shortens_to_its_ease_and_keeps_the_facts() {
        // 50 + 80 + 60 and three gaps take 214 of 620: the title gets 406,
        // over its ease of 400, and both facts stay.
        let fit = fit_header(620., 50., 900., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 406.,
                facts: 2,
            }
        );
    }

    #[test]
    fn with_no_fact_left_the_title_shortens_down_to_its_least() {
        let fit = fit_header(350., 50., 300., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 254.,
                facts: 0,
            }
        );
        let fit = fit_header(260., 50., 300., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 164.,
                facts: 0,
            }
        );
    }

    #[test]
    fn a_short_title_keeps_what_it_needs_and_no_more() {
        let fit = fit_header(200., 0., 90., TITLE_AT_LEAST, &[80., 60.], 30., GAP);
        // 90 + 80 + 30 and two gaps are 216; with no fact, 90 + 30 + 8.
        assert_eq!(
            fit,
            HeaderFit {
                title: 90.,
                facts: 0,
            }
        );
    }

    #[test]
    fn a_header_with_no_room_left_cuts_its_title_and_never_goes_negative() {
        let fit = fit_header(120., 50., 300., TITLE_AT_LEAST, &[80.], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 24.,
                facts: 0,
            }
        );
        let fit = fit_header(40., 50., 300., TITLE_AT_LEAST, &[80.], 30., GAP);
        assert_eq!(fit.title, 0.);
    }

    #[test]
    fn a_header_without_facts_needs_no_more() {
        let fit = fit_header(300., 0., 400., TITLE_AT_LEAST, &[], 30., GAP);
        assert_eq!(
            fit,
            HeaderFit {
                title: 300.,
                facts: 0,
            }
        );
    }

    #[test]
    fn a_larger_title_may_get_less_short() {
        assert_eq!(title_floor(TITLE_AT_LEAST_SIZE), TITLE_AT_LEAST);
        assert_eq!(title_floor(13.), TITLE_AT_LEAST);
        assert_eq!(title_floor(27.), 240.);
    }

    #[test]
    fn tabs_that_fit_all_show() {
        assert_eq!(fit_tabs(300., &[80., 80., 80.], 0, 40., GAP), vec![0, 1, 2]);
    }

    #[test]
    fn tabs_leave_from_the_right_behind_the_menu() {
        // Four tabs need 344; the first with the menu takes 128, the
        // second 216, the third 304 of 310.
        assert_eq!(
            fit_tabs(310., &[80., 80., 80., 80.], 0, 40., GAP),
            vec![0, 1, 2]
        );
        assert_eq!(
            fit_tabs(250., &[80., 80., 80., 80.], 0, 40., GAP),
            vec![0, 1]
        );
    }

    #[test]
    fn the_selected_tab_always_shows_after_the_ones_that_fit() {
        assert_eq!(
            fit_tabs(250., &[80., 80., 80., 80.], 3, 40., GAP),
            vec![0, 3]
        );
        // In a row too short for anything else, the selected one alone.
        assert_eq!(fit_tabs(100., &[80., 80., 80., 80.], 2, 40., GAP), vec![2]);
    }

    #[test]
    fn no_tab_shows_after_one_that_left_but_the_selected_one() {
        // The wide second tab leaves; the narrow third does not jump the
        // queue, and the selected fourth shows.
        assert_eq!(
            fit_tabs(260., &[60., 200., 20., 60.], 3, 40., GAP),
            vec![0, 3]
        );
        assert_eq!(fit_tabs(200., &[60., 200., 20., 60.], 0, 40., GAP), vec![0]);
    }

    fn stages(count: usize) -> Vec<StageNeeds> {
        vec![
            StageNeeds {
                whole: 150.,
                named: 90.,
                mark: 30.,
                tight: 20.,
            };
            count
        ]
    }

    #[test]
    fn a_strip_with_room_shows_every_stage_whole() {
        let forms = fit_strip(1200., &stages(7), 2, GAP);
        assert_eq!(forms, vec![StageForm::Whole; 7]);
    }

    #[test]
    fn facts_leave_first_from_the_stages_farthest_from_the_one_on_screen() {
        // Seven whole need 1098; each fact given up frees 60.
        let forms = fit_strip(1000., &stages(7), 2, GAP);
        use StageForm::{Named, Whole};
        // 6 is four away, 5 three; then 4 and 0 are both two away, and the
        // later one goes first.
        assert_eq!(forms, vec![Whole, Whole, Whole, Whole, Whole, Named, Named]);
        let forms = fit_strip(900., &stages(7), 2, GAP);
        assert_eq!(forms, vec![Named, Whole, Whole, Whole, Named, Named, Named]);
    }

    #[test]
    fn names_leave_only_once_no_stage_has_a_fact_left() {
        // Seven named need 678.
        let forms = fit_strip(678., &stages(7), 2, GAP);
        assert_eq!(forms, vec![StageForm::Named; 7]);
        let forms = fit_strip(600., &stages(7), 2, GAP);
        use StageForm::{Mark, Named};
        assert_eq!(forms, vec![Named, Named, Named, Named, Named, Mark, Mark]);
    }

    #[test]
    fn nine_stages_in_the_narrow_shell_keep_the_name_of_the_one_on_screen() {
        // 592 px: nine marks need 334, so some names stay, the stage on
        // screen's last of all.
        let forms = fit_strip(592., &stages(9), 8, GAP);
        assert_eq!(forms[8], StageForm::Named);
        assert!(
            forms
                .iter()
                .filter(|form| **form == StageForm::Mark)
                .count()
                >= 4
        );
        assert!(forms.iter().all(|form| *form != StageForm::Whole));
        // With no room at all, marks alone but the stage on screen's,
        // which keeps its name (#639): the strip is cut, never wrapped.
        let forms = fit_strip(100., &stages(9), 8, GAP);
        let mut marks = vec![StageForm::Tight; 9];
        marks[8] = StageForm::Named;
        assert_eq!(forms, marks);
    }

    /// Issue #934: the eye of the last stage, on screen in the narrow
    /// shell, was cut at the strip's end.
    #[test]
    fn marks_draw_closer_before_the_stage_on_screen_is_cut() {
        // Eight marks, a name and the gaps between them need 394.
        let named_at = |forms: &[StageForm]| {
            let mut left = forms.to_vec();
            (left.remove(8), left)
        };
        let forms = fit_strip(394., &stages(9), 8, GAP);
        assert_eq!(
            named_at(&forms),
            (StageForm::Named, vec![StageForm::Mark; 8])
        );
        let forms = fit_strip(393., &stages(9), 8, GAP);
        assert_eq!(
            named_at(&forms),
            (StageForm::Named, vec![StageForm::Tight; 8])
        );
    }

    /// Issue #639: Palco's strip beside the toolbar showed nine marks and
    /// no name.
    #[test]
    fn the_stage_on_screen_is_the_last_to_lose_its_name_and_never_does() {
        let forms = fit_strip(0., &stages(9), 4, GAP);
        assert_eq!(forms[4], StageForm::Named);
        assert_eq!(
            forms
                .iter()
                .filter(|form| **form == StageForm::Tight)
                .count(),
            8
        );
    }

    /// Issue #639: the Overview's featured video cut every stage's name
    /// to a stump.
    #[test]
    fn stage_names_show_only_when_each_fits_its_share() {
        // Nine shares of (500 - 8 × 4) / 9 = 52.
        let names = [40., 52., 30., 50., 40., 40., 40., 40., 40.];
        assert!(stage_names_fit(500., &names, 4.));
        assert!(!stage_names_fit(490., &names, 4.));
        assert!(stage_names_fit(10., &[], 4.));
    }

    #[test]
    fn a_strip_of_no_stages_is_empty() {
        assert!(fit_strip(100., &[], 0, GAP).is_empty());
    }
    const END: ToolbarNeeds = ToolbarNeeds {
        whole: 400.,
        actions: 300.,
        lead: 220.,
        icons: 120.,
    };

    #[test]
    fn a_toolbar_with_room_shows_its_facts_and_every_action() {
        assert_eq!(fit_toolbar(700., 200., END, GAP), ToolbarForm::Whole);
        assert_eq!(fit_toolbar(608., 200., END, GAP), ToolbarForm::Whole);
    }

    #[test]
    fn a_toolbars_facts_leave_first_then_actions_shrink_then_the_rest_of_the_price() {
        assert_eq!(fit_toolbar(607., 200., END, GAP), ToolbarForm::Actions);
        assert_eq!(fit_toolbar(507., 200., END, GAP), ToolbarForm::Lead);
        assert_eq!(fit_toolbar(427., 200., END, GAP), ToolbarForm::Icons);
        assert_eq!(fit_toolbar(328., 200., END, GAP), ToolbarForm::Icons);
    }

    #[test]
    fn a_toolbar_too_short_for_its_icons_is_cut_and_never_wraps() {
        assert_eq!(fit_toolbar(327., 200., END, GAP), ToolbarForm::Cut);
        assert_eq!(fit_toolbar(0., 200., END, GAP), ToolbarForm::Cut);
    }

    /// Issue #637: the leading action is never cut by its bar.
    #[test]
    fn a_toolbar_too_short_for_its_icons_takes_a_second_line() {
        // 200 + 8 + 120 = 328 holds the controls and the icons.
        assert_eq!(
            fit_toolbar_lines(328., 200., 200., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Icons,
                lines: 1,
                shorter: false
            }
        );
        // One px less: the end leaves for a line of its own, and there
        // it has the whole room, so it shows as much as that holds.
        assert_eq!(
            fit_toolbar_lines(327., 200., 200., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Actions,
                lines: 2,
                shorter: false
            }
        );
        assert_eq!(
            fit_toolbar_lines(230., 200., 200., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Lead,
                lines: 2,
                shorter: false
            }
        );
        assert_eq!(
            fit_toolbar_lines(120., 200., 200., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Icons,
                lines: 2,
                shorter: false
            }
        );
        // Under the icons themselves the window is narrower than any of
        // Bardo's: the second line is cut.
        assert_eq!(
            fit_toolbar_lines(119., 200., 200., END, GAP).form,
            ToolbarForm::Cut
        );
    }

    /// Issue #637: shorter controls (a view switch as a menu) keep the
    /// toolbar to one line before it takes a second.
    #[test]
    fn a_toolbars_controls_shorten_before_it_takes_a_second_line() {
        // 200 + 8 + 120 do not fit 327; 120 + 8 + 120 do.
        assert_eq!(
            fit_toolbar_lines(327., 200., 120., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Icons,
                lines: 1,
                shorter: true
            }
        );
        // The shorter controls are not enough: a second line, the
        // controls whole on the first.
        assert_eq!(
            fit_toolbar_lines(247., 200., 120., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Lead,
                lines: 2,
                shorter: false
            }
        );
        // Controls wider than the room itself shorten on their line.
        assert!(fit_toolbar_lines(150., 200., 120., END, GAP).shorter);
        // With room, the controls stay whole.
        assert!(!fit_toolbar_lines(328., 200., 120., END, GAP).shorter);
    }

    /// Issue #899: a button more in the bar shortens the controls before
    /// it takes the names of the actions.
    #[test]
    fn a_toolbars_controls_shorten_before_its_actions_lose_their_names() {
        let fit = |room| {
            let fit = fit_toolbar_lines(room, 200., 120., END, GAP);
            (fit.form, fit.lines, fit.shorter)
        };
        assert_eq!(fit(508.), (ToolbarForm::Actions, 1, false));
        assert_eq!(fit(507.), (ToolbarForm::Actions, 1, true));
        assert_eq!(fit(428.), (ToolbarForm::Actions, 1, true));
        // They would not keep the names: the controls stay whole.
        assert_eq!(fit(427.), (ToolbarForm::Icons, 1, false));
    }

    #[test]
    fn a_toolbar_with_room_keeps_one_line_in_the_form_it_fits() {
        for room in [700., 607., 507., 427.] {
            let fit = fit_toolbar_lines(room, 200., 200., END, GAP);
            assert_eq!(fit.lines, 1);
            assert_eq!(fit.form, fit_toolbar(room, 200., END, GAP));
        }
        // With no controls there is nothing to leave a line to.
        assert_eq!(
            fit_toolbar_lines(100., 0., 0., END, GAP),
            ToolbarFit {
                form: ToolbarForm::Cut,
                lines: 1,
                shorter: false
            }
        );
    }

    #[test]
    fn a_toolbar_without_controls_gives_its_whole_line_to_the_end() {
        assert_eq!(fit_toolbar(400., 0., END, GAP), ToolbarForm::Whole);
        assert_eq!(fit_toolbar(399., 0., END, GAP), ToolbarForm::Actions);
    }
    #[test]
    fn a_form_takes_two_columns_when_the_width_allows() {
        // Bancada at 1260 px: 1260 less the navigation (204), the list
        // (300) and the record's padding (48).
        assert_eq!(form_columns(708.), 2);
        assert_eq!(form_columns(FORM_TWO_FROM), 2);
        // At 640 px: less the rail (48), the compact list (240) and the
        // padding.
        assert_eq!(form_columns(304.), 1);
        assert_eq!(form_columns(FORM_TWO_FROM - 1.), 1);
    }

    #[test]
    fn fields_pair_up_in_two_columns_and_a_wide_one_takes_its_row() {
        // name, kind | description (wide) | offer, link | call to action
        let wide = [false, false, true, false, false, false];
        assert_eq!(
            form_rows(&wide, 2),
            vec![vec![0, 1], vec![2], vec![3, 4], vec![5]]
        );
        // A field before a wide one stays alone: order is never changed.
        assert_eq!(
            form_rows(&[false, true, false], 2),
            vec![vec![0], vec![1], vec![2]]
        );
    }

    #[test]
    fn one_column_gives_every_field_its_row() {
        assert_eq!(
            form_rows(&[false, false, true, false], 1),
            vec![vec![0], vec![1], vec![2], vec![3]]
        );
        assert!(form_rows(&[], 2).is_empty());
        // No columns at all reads as one.
        assert_eq!(form_rows(&[false, false], 0), vec![vec![0], vec![1]]);
    }

    /// Issue #900: Palco's gallery beside its inspector at 1260 px drew two
    /// cards and left the room of a third empty.
    #[test]
    fn a_gallerys_cards_share_all_of_their_row() {
        for (room, columns) in [(658., 3.), (536., 2.), (900., 4.), (280., 1.), (405., 2.)] {
            let card = gallery_card(room, 220., 12.);
            let row = columns * card + (columns - 1.) * 12.;
            assert!(row <= room && row > room - columns, "{card} in {room}");
        }
        // A card never asks for more than a room narrower than itself.
        assert_eq!(gallery_card(150., 220., 12.), 150.);
    }

    #[test]
    fn a_toolbar_puts_its_last_tools_in_a_menu() {
        let tools = [50., 60., 70.];
        // All of them, their gaps and the end: 180 + 24 + 56.
        assert_eq!(fit_tools(260., &tools, 28., 56., GAP), 3);
        // One px less, and the menu takes the place of the last.
        assert_eq!(fit_tools(259., &tools, 28., 56., GAP), 2);
        assert_eq!(fit_tools(217., &tools, 28., 56., GAP), 1);
        assert_eq!(fit_tools(40., &tools, 28., 56., GAP), 0);
        assert_eq!(fit_tools(0., &[], 28., 56., GAP), 0);
    }

    const LANES: [LaneHeights; 2] = [
        LaneHeights {
            least: 20.,
            ease: 30.,
            most: 30.,
        },
        LaneHeights {
            least: 40.,
            ease: 80.,
            most: 180.,
        },
    ];

    #[test]
    fn lanes_share_the_room_there_is() {
        assert_eq!(fit_lanes(60., LANES), [20., 40.]);
        assert_eq!(fit_lanes(85., LANES), [25., 60.]);
        assert_eq!(fit_lanes(110., LANES), [30., 80.]);
        assert_eq!(fit_lanes(160., LANES), [30., 130.]);
        // Under their least they keep it; over their most they stop.
        assert_eq!(fit_lanes(0., LANES), [20., 40.]);
        assert_eq!(fit_lanes(900., LANES), [30., 180.]);
    }

    #[test]
    fn lanes_never_take_more_than_the_room() {
        for room in 60..=300 {
            let room = room as f32;
            assert!(fit_lanes(room, LANES).iter().sum::<f32>() <= room, "{room}");
        }
    }
}
