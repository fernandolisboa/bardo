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
        // Two videos tell two stories, or their narrations would be the
        // same request.
        let kin = ["aunt", "uncle", "sister", "brother", "cousin", "neighbour", "teacher"];
        let sum: usize = prompt.bytes().map(usize::from).sum();
        return format!("{SCRIPT}\n\nAsk your {}, or a dealer {sum} doors away.", kin[sum % 7]);
    };
    let whole = Author { written: 0.into(), prompt, schema }.fill("", schema);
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
                (0..count).map(|_| self.fill(name, &schema["items"])).collect()
            }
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
