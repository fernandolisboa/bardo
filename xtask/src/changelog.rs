//! The two change logs stay in step (from 0.7.0 on): `CHANGELOG.pt-BR.md`
//! has the same version headings as `CHANGELOG.md`, newest first, and each
//! version names the same issues, so a slice that writes its entry in one
//! language writes it in the other too.

#[cfg(test)]
use std::collections::BTreeSet;
#[cfg(test)]
use std::path::Path;

/// The heading of the entries no version has yet.
pub const UNRELEASED: &str = "Unreleased";

/// The first version written in both languages; `CHANGELOG.md` keeps the
/// older ones in English only.
#[cfg(test)]
const FIRST_IN_BOTH: &str = "0.7.0";

/// Each `## ` section of a change log: its heading and the issue numbers
/// (`#N`) it names. Sections stop at the one after `last`, when given.
#[cfg(test)]
fn sections(text: &str, last: Option<&str>) -> Vec<(String, BTreeSet<u32>)> {
    let mut out: Vec<(String, BTreeSet<u32>)> = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if out.last().is_some_and(|(h, _)| Some(h.as_str()) == last) {
                break;
            }
            out.push((heading.trim().to_owned(), BTreeSet::new()));
        } else if let Some((_, issues)) = out.last_mut() {
            issues.extend(issue_numbers(line));
        }
    }
    out
}

/// The text under `## heading`, without the blank lines around it; none
/// when the heading is missing or has nothing under it.
pub fn body(text: &str, heading: &str) -> Option<String> {
    let lines: Vec<&str> = text
        .lines()
        .skip_while(|line| line.strip_prefix("## ").map(str::trim) != Some(heading))
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .collect();
    let body = lines.join("\n").trim().to_owned();
    (!body.is_empty()).then_some(body)
}

/// The headings that are versions, newest first.
pub fn versions(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(str::trim)
        .filter(|heading| *heading != UNRELEASED)
}

pub fn newest_version(text: &str) -> Option<&str> {
    versions(text).next()
}

pub fn issue_numbers(line: &str) -> Vec<u32> {
    let mut numbers = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find('#') {
        rest = &rest[at + 1..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse() {
            numbers.push(n);
        }
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        std::fs::read_to_string(root.join(name)).unwrap()
    }

    #[test]
    fn the_portuguese_change_log_has_every_version_and_issue_of_the_english_one() {
        let english = sections(&read("CHANGELOG.md"), Some(FIRST_IN_BOTH));
        let portuguese = sections(&read("CHANGELOG.pt-BR.md"), None);
        assert_eq!(
            english.last().map(|(h, _)| h.as_str()),
            Some(FIRST_IN_BOTH),
            "CHANGELOG.md has no `## {FIRST_IN_BOTH}` section"
        );
        let headings = |s: &[(String, BTreeSet<u32>)]| -> Vec<String> {
            s.iter().map(|(h, _)| h.clone()).collect()
        };
        assert_eq!(
            headings(&portuguese),
            headings(&english),
            "CHANGELOG.pt-BR.md must have the same `## ` headings as CHANGELOG.md from {FIRST_IN_BOTH} on"
        );
        for ((heading, en), (_, pt)) in english.iter().zip(&portuguese) {
            let missing: Vec<_> = en.difference(pt).collect();
            let extra: Vec<_> = pt.difference(en).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "`## {heading}`: issues only in CHANGELOG.md {missing:?}, only in CHANGELOG.pt-BR.md {extra:?}"
            );
        }
    }

    #[test]
    fn a_body_is_what_is_under_its_heading() {
        let text = "intro\n## Unreleased\n\n## 0.7.0\n\n### A\n\n- b (#6)\n\n## 0.6.0\n- c\n";
        assert_eq!(body(text, UNRELEASED), None);
        assert_eq!(body(text, "0.7.0").unwrap(), "### A\n\n- b (#6)");
        assert_eq!(body(text, "0.6.0").unwrap(), "- c");
        assert_eq!(body(text, "0.5.0"), None);
        assert_eq!(newest_version(text), Some("0.7.0"));
    }

    #[test]
    fn sections_stop_after_the_last_one_asked_for() {
        let text =
            "intro #1\n## Unreleased\n- a (#5)\n## 0.7.0\n- b (#6, #7)\n## 0.6.0\n- c (#8)\n";
        let s = sections(text, Some("0.7.0"));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0], ("Unreleased".into(), BTreeSet::from([5])));
        assert_eq!(s[1], ("0.7.0".into(), BTreeSet::from([6, 7])));
    }
}
