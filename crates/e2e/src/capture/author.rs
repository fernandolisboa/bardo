//! What the writer of a rehearsal writes: text that fits the form a request
//! asks for and the words it was given.

use serde_json::{Map, Value, json};

/// The script of every video of a rehearsal.
const SCRIPT: &str = "This penny is worth more than your house, and it exists by mistake.\n\nIn \
     1943 the Mint struck cents in steel, to save copper for the war.\n\nA few copper blanks \
     stayed in the machines, and about forty coins came out wrong.\n\nHold a magnet to yours. If \
     it sticks, it is steel. If it does not, call somebody.";

pub fn write(prompt: &str, schema: Option<&Value>) -> String {
    let Some(schema) = schema else {
        if let Some(frames) = between(prompt, "It lasts ", " frames at 24 fps") {
            return guide(frames);
        }
        // Two videos tell two stories, or their narrations would be the
        // same request.
        let kin = [
            "aunt",
            "uncle",
            "sister",
            "brother",
            "cousin",
            "neighbour",
            "teacher",
        ];
        let sum: usize = prompt.bytes().map(usize::from).sum();
        return format!(
            "{SCRIPT}\n\nAsk your {}, or a dealer {sum} doors away.",
            kin[sum % 7]
        );
    };
    let whole = Author {
        written: 0.into(),
        prompt,
        schema,
    }
    .fill("", schema);
    whole.to_string()
}

/// The number `text` has between two pieces.
fn between(text: &str, before: &str, after: &str) -> Option<u64> {
    let (_, rest) = text.split_once(before)?;
    rest.split_once(after)?.0.parse().ok()
}

/// The starter motion guide, its first shot held for as long as it takes.
fn guide(frames: u64) -> String {
    const STARTER: &str = include_str!("../../../domain/src/motion_guide/scenes/starter.json");
    let mut whole: Value = serde_json::from_str(STARTER).unwrap_or_default();
    let rest: u64 = whole["shots"]
        .as_array()
        .map(|shots| {
            shots
                .iter()
                .skip(1)
                .filter_map(|shot| shot["frames"].as_u64())
                .sum()
        })
        .unwrap_or_default();
    whole["shots"][0]["frames"] = frames.saturating_sub(rest).max(24).into();
    whole.to_string()
}

struct Author<'a> {
    /// No two things it writes are the same: a request made twice is
    /// refused.
    written: std::cell::Cell<usize>,
    prompt: &'a str,
    schema: &'a Value,
}

impl Author<'_> {
    fn fill(&self, name: &str, schema: &Value) -> Value {
        if let Some(at) = schema["$ref"].as_str() {
            let found = self.schema.pointer(at.trim_start_matches('#'));
            return found.map_or(Value::Null, |schema| self.fill(name, schema));
        }
        for choice in ["anyOf", "oneOf"] {
            if let Some(first) = schema[choice].get(0) {
                return self.fill(name, first);
            }
        }
        if let Some(only) = schema.get("const") {
            return only.clone();
        }
        if let Some(first) = schema["enum"].get(0) {
            return first.clone();
        }
        let kind = match &schema["type"] {
            Value::Array(kinds) => kinds[0].as_str().unwrap_or_default().to_owned(),
            kind => kind.as_str().unwrap_or_default().to_owned(),
        };
        match kind.as_str() {
            "object" => {
                let mut made = Map::new();
                if let Some(fields) = schema["properties"].as_object() {
                    for (name, field) in fields {
                        made.insert(name.clone(), self.fill(name, field));
                    }
                }
                Value::Object(made)
            }
            "array" => {
                let item = &schema["items"];
                // One for each network, format or whatever it is asked for.
                for each in ["network"] {
                    if let Some(all) = item["properties"][each]["enum"].as_array() {
                        return all
                            .iter()
                            .map(|value| {
                                let mut made = self.fill(name, item);
                                made[each] = value.clone();
                                made
                            })
                            .collect();
                    }
                }
                if name == "cast" && item["type"] == "object" {
                    let picked: Vec<Value> = super::studio::PEOPLE
                        .iter()
                        .filter(|person| self.prompt.contains(**person))
                        .map(|person| {
                            let mut made = self.fill(name, item);
                            made["name"] = json!(person);
                            made
                        })
                        .collect();
                    if !picked.is_empty() {
                        return picked.into();
                    }
                }
                if name == "captions"
                    && let Some((_, list)) = self.prompt.split_once("<captions>\n")
                {
                    return list
                        .lines()
                        .map_while(|line| line.split_once(' ')?.0.parse::<u64>().ok())
                        .map(|number| {
                            let mut made = self.fill(name, item);
                            made["number"] = number.into();
                            made
                        })
                        .collect();
                }
                // Moments of the interview, thirty seconds each, apart.
                if name == "highlights" || name == "moments" {
                    return (0..5)
                        .map(|n: u64| {
                            let mut made = self.fill(name, item);
                            if name == "highlights" {
                                made["first_sentence"] = (n * 11).into();
                                made["last_sentence"] = (n * 11 + 9).into();
                                made["strongest_sentence"] = (n * 11 + 4).into();
                                made["strong_sentences"] = json!([]);
                            } else {
                                made["start_second"] = (n * 33 + 2).into();
                                made["end_second"] = (n * 33 + 30).into();
                            }
                            made
                        })
                        .collect();
                }
                if item["properties"].get("first_sentence").is_some() {
                    return (0..4)
                        .map(|n| {
                            let mut made = self.fill(name, item);
                            made["first_sentence"] = json!(n * 2);
                            made
                        })
                        .collect();
                }
                let count = match name {
                    // One of its own for each it was given.
                    "sentences" => self.numbered().max(1),
                    _ => schema["minItems"].as_u64().unwrap_or(1).max(1),
                };
                (0..count)
                    .map(|_| self.fill(name, &schema["items"]))
                    .collect()
            }
            // Numbered from 1.
            "integer" if name == "claims" => 1.into(),
            "integer" | "number" => schema["minimum"].as_i64().unwrap_or(0).into(),
            "boolean" => false.into(),
            "null" => Value::Null,
            _ => json!(self.words(name)),
        }
    }

    /// How many lines the prompt numbers as `[0] …`.
    fn numbered(&self) -> u64 {
        let mut next = 0;
        for line in self.prompt.lines() {
            if line.trim_start().starts_with(&format!("[{next}]")) {
                next += 1;
            }
        }
        next
    }

    fn words(&self, name: &str) -> String {
        let n = self.written.get() + 1;
        self.written.set(n);
        match name {
            "script" => SCRIPT.into(),
            _ => format!("A copper coin on a wooden table, number {n}"),
        }
    }
}
