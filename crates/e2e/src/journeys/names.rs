//! A journey names a control as en-US shows it. In a pt-BR run the name is
//! looked up in the interface's own texts, so a journey is written once.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context as _, bail};
use toml::Value;

use super::format::{Element, Target};

pub struct Names {
    /// Each en-US text with its pt-BR ones: a word can have more than one.
    texts: BTreeMap<String, BTreeSet<String>>,
}

impl Names {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        let read = |language: &str| -> anyhow::Result<BTreeMap<String, String>> {
            let path = root.join(format!("crates/app/locales/{language}.toml"));
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let mut texts = BTreeMap::new();
            flatten("", &toml::from_str(&text)?, &mut texts);
            Ok(texts)
        };
        Ok(Self::of(&read("en-US")?, &read("pt-BR")?))
    }

    fn of(english: &BTreeMap<String, String>, portuguese: &BTreeMap<String, String>) -> Self {
        let mut texts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (key, text) in english {
            if let Some(other) = portuguese.get(key) {
                texts.entry(text.clone()).or_default().insert(other.clone());
            }
        }
        Self { texts }
    }

    /// `target` as a pt-BR Bardo names it.
    pub fn in_portuguese(&self, target: &mut Target) -> anyhow::Result<()> {
        let mut element = target.element();
        self.translate(&mut element)?;
        *target = Target::Of(element);
        Ok(())
    }

    fn translate(&self, element: &mut Element) -> anyhow::Result<()> {
        for other in [&mut element.within, &mut element.above]
            .into_iter()
            .flatten()
        {
            self.in_portuguese(other)?;
        }
        let given = element.pt.take();
        let is_part = element.starts.is_some() || element.contains.is_some();
        let named = element.name.as_mut().or(element.starts.as_mut());
        let Some(name) = named.or(element.contains.as_mut()) else {
            return Ok(());
        };
        *name = match given {
            Some(given) => given,
            // A part is seldom a whole text, and one left in English would
            // find nothing, or let a `hides` hold.
            None if is_part && !self.knows(name) => {
                bail!("{name:?} is only a part of a name: say it in pt-BR with `pt`")
            }
            None => self.of_text(name)?,
        };
        Ok(())
    }

    /// Whether `name` is a text of the interface, values included.
    pub fn knows(&self, name: &str) -> bool {
        let fits = |text: &String| text == name || values_in(text, name).is_some();
        self.texts.keys().any(fits)
            || name
                .split_once(": ")
                .is_some_and(|(what, _)| self.texts.contains_key(what))
    }

    /// The text itself, then a text with a value in it (`Add key: {name}`);
    /// anything else is the user's own words, the same in both languages.
    pub fn of_text(&self, name: &str) -> anyhow::Result<String> {
        let mut found = self.texts.get(name).cloned().unwrap_or_default();
        if found.is_empty() {
            for (english, portuguese) in &self.texts {
                let Some(values) = values_in(english, name) else {
                    continue;
                };
                for text in portuguese {
                    let filled = values.iter().fold(text.clone(), |text, (slot, value)| {
                        let value = match self.texts.get(value) {
                            Some(one) if one.len() == 1 => one.first().unwrap_or(value),
                            _ => value,
                        };
                        text.replace(slot, value)
                    });
                    found.insert(filled);
                }
            }
        }
        // Two texts put together, as a repeated button's name and what it is
        // about: `Add key: Claude`.
        if found.is_empty()
            && let Some((what, about)) = name.split_once(": ")
            && self.texts.contains_key(what)
        {
            return Ok(format!("{}: {}", self.of_text(what)?, self.of_text(about)?));
        }
        match found.len() {
            0 => Ok(name.to_owned()),
            1 => Ok(found.pop_first().unwrap_or_default()),
            _ => bail!("{name:?} may be any of {found:?} in pt-BR: say which with `pt`"),
        }
    }
}

fn flatten(under: &str, value: &Value, into: &mut BTreeMap<String, String>) {
    match value {
        Value::Table(table) => {
            for (key, value) in table {
                flatten(&format!("{under}.{key}"), value, into);
            }
        }
        Value::String(text) => {
            into.insert(under.to_owned(), text.clone());
        }
        _ => {}
    }
}

/// The values `text` has where `pattern` has its slots, when it fits. A
/// pattern that is hardly more than its slots fits anything, and is left
/// out.
fn values_in(pattern: &str, text: &str) -> Option<Vec<(String, String)>> {
    let mut words = String::new();
    let mut values = Vec::new();
    let mut slot: Option<String> = None;
    let mut rest = pattern;
    let mut left = text;
    loop {
        let (plain, after) = match rest.find('{') {
            Some(at) => (&rest[..at], Some(&rest[at..])),
            None => (rest, None),
        };
        words.push_str(plain);
        match slot.take() {
            None => left = left.strip_prefix(plain)?,
            Some(slot) => {
                let at = match (plain.is_empty(), after) {
                    (true, None) => left.len(),
                    // Two slots side by side: no telling where one ends.
                    (true, Some(_)) => return None,
                    (false, None) => left.len().checked_sub(plain.len())?,
                    (false, Some(_)) => left.find(plain)?,
                };
                let value = left.get(..at)?;
                left = left.get(at..)?.strip_prefix(plain)?;
                if value.is_empty() {
                    return None;
                }
                values.push((slot, value.to_owned()));
            }
        }
        let Some(after) = after else { break };
        let end = after.find('}')? + 1;
        slot = Some(after[..end].to_owned());
        rest = &after[end..];
    }
    let letters = words.chars().filter(|c| c.is_alphabetic()).count();
    (left.is_empty() && !values.is_empty() && letters >= 3).then_some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        let of = |texts: &[(&str, &str)]| {
            texts
                .iter()
                .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
                .collect()
        };
        Names::of(
            &of(&[
                ("save", "Save"),
                ("add", "Add key: {name}"),
                ("line", "{a}: {b}"),
                ("open.verb", "Open"),
                ("open.state", "Open"),
                ("music", "Music"),
            ]),
            &of(&[
                ("save", "Salvar"),
                ("add", "Adicionar chave: {name}"),
                ("line", "{a}: {b}"),
                ("open.verb", "Abrir"),
                ("open.state", "Aberto"),
                ("music", "Música"),
            ]),
        )
    }

    #[test]
    fn a_name_is_looked_up_and_the_users_words_stay() {
        let names = names();
        assert_eq!(names.of_text("Save").unwrap(), "Salvar");
        assert_eq!(
            names.of_text("Add key: Claude").unwrap(),
            "Adicionar chave: Claude"
        );
        assert_eq!(
            names.of_text("Add key: Music").unwrap(),
            "Adicionar chave: Música"
        );
        assert_eq!(names.of_text("Space Archives").unwrap(), "Space Archives");
        // Only slots and a colon: it would fit anything.
        assert_eq!(names.of_text("One: two").unwrap(), "One: two");
    }

    #[test]
    fn a_word_with_two_meanings_asks_which() {
        let names = names();
        let error = names.of_text("Open").unwrap_err().to_string();
        assert!(
            error.contains("Aberto") && error.contains("Abrir"),
            "{error}"
        );
        let mut target = Target::Of(Element {
            name: Some("Open".into()),
            pt: Some("Abrir".into()),
            within: Some(Box::new(Target::Name("Save".into()))),
            ..Element::default()
        });
        names.in_portuguese(&mut target).unwrap();
        let element = target.element();
        assert_eq!(element.name.as_deref(), Some("Abrir"));
        assert_eq!(
            element.within.unwrap().element().name.as_deref(),
            Some("Salvar")
        );
    }
}
