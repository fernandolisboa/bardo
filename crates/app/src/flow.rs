//! Where a run of items wraps (issue #638): facts on a line, or the parts
//! of a text joined by a middle dot. The line breaks between items, never
//! inside one, and a separator stands only between two items that share a
//! line, so no line starts or ends with it. The interface measures each
//! item and separator and asks here which items share each line. Widths
//! are in px, at whatever size they were measured.

use std::ops::Range;

/// The lines `items` take in `room`: each line is the range of the items
/// on it, in order. `separators` holds one width fewer than `items` (the
/// one at `ix` stands between items `ix` and `ix + 1`), and `gap` is the
/// room on each side of a separator. An item wider than `room` takes a
/// line of its own. No items, no lines.
pub fn flow_lines(items: &[f32], separators: &[f32], gap: f32, room: f32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0.;
    for (ix, &width) in items.iter().enumerate() {
        if ix == start {
            used = width;
            continue;
        }
        let join = separators.get(ix - 1).copied().unwrap_or(0.) + 2. * gap;
        if used + join + width <= room {
            used += join + width;
        } else {
            lines.push(start..ix);
            start = ix;
            used = width;
        }
    }
    if start < items.len() {
        lines.push(start..items.len());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_that_fit_share_one_line() {
        // 40 + (2 + 8 + 8) + 50 = 108.
        assert_eq!(flow_lines(&[40., 50.], &[2.], 8., 108.), vec![0..2]);
    }

    #[test]
    fn the_line_breaks_between_items_and_the_separator_goes_with_the_break() {
        // The second item needs the separator and its gaps too: 1 px short.
        assert_eq!(flow_lines(&[40., 50.], &[2.], 8., 107.), vec![0..1, 1..2]);
    }

    #[test]
    fn each_line_fills_as_far_as_it_can() {
        let lines = flow_lines(&[30., 30., 30., 30., 30.], &[2.; 4], 4., 80.);
        // 30 + 10 + 30 = 70; a third would need 110.
        assert_eq!(lines, vec![0..2, 2..4, 4..5]);
    }

    #[test]
    fn an_item_wider_than_the_room_takes_a_line_of_its_own() {
        let lines = flow_lines(&[20., 300., 20.], &[2., 2.], 4., 100.);
        assert_eq!(lines, vec![0..1, 1..2, 2..3]);
    }

    #[test]
    fn an_unbounded_room_is_one_line() {
        let lines = flow_lines(&[100.; 6], &[2.; 5], 8., f32::INFINITY);
        assert_eq!(lines, vec![0..6]);
    }

    #[test]
    fn no_items_no_lines() {
        assert!(flow_lines(&[], &[], 8., 100.).is_empty());
    }

    #[test]
    fn no_room_puts_each_item_on_its_own_line() {
        let lines = flow_lines(&[10., 10.], &[2.], 4., 0.);
        assert_eq!(lines, vec![0..1, 1..2]);
    }
}
