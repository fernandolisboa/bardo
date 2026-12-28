//! A composed scene's form kept as a text while it is not saved (#957):
//! all that was typed in it, whether or not it reads as a composition.

use std::str::FromStr;

use bardo_domain::{Cue, Design, PoseKey, ShownPose, Stand};
use serde_json::{Map, Value, json};

use super::{CharacterDraft, ComposedDraft, DraftItem, cue};

/// How the text is laid out. A new field needs no new number: one that is
/// missing reads as an empty form has it.
const LAYOUT: u64 = 1;

/// A form not saved, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptDraft {
    pub draft: ComposedDraft,
    /// Another kind was picked for its scene while the form was open on it:
    /// it waits for *Composed* to be picked again.
    pub put_aside: bool,
}

impl KeptDraft {
    pub fn to_text(&self) -> String {
        let draft = &self.draft;
        let items: Vec<Value> = (draft.items.iter())
            .map(|item| {
                let mut map = object(json!({
                    "label": item.label,
                    "value": item.value,
                    "text": item.text,
                    "when": item.when,
                }));
                id(&mut map, "entry", item.entry);
                cue(&mut map, "cue", item.cue.as_ref());
                Value::Object(map)
            })
            .collect();
        let character = &draft.character;
        let poses: Vec<Value> = (character.poses.iter())
            .map(|shown| {
                let mut map = object(json!({ "pose": shown.pose.code() }));
                cue(&mut map, "cue", shown.cue.as_ref());
                Value::Object(map)
            })
            .collect();
        let mut shows = object(json!({
            "poses": poses,
            "speaks": character.speaks,
            "stand": character.stand.code(),
            "flip": character.flip,
        }));
        id(&mut shows, "sheet", character.sheet);
        id(&mut shows, "backdrop", character.backdrop);
        let mut map = object(json!({
            "layout": LAYOUT,
            "put_aside": self.put_aside,
            "decimal": draft.decimal.to_string(),
            "design": draft.design.code(),
            "title": draft.title,
            "subtitle": draft.subtitle,
            "footnote": draft.footnote,
            "value": draft.value,
            "prefix": draft.prefix,
            "unit": draft.unit,
            "caption": draft.caption,
            "count": draft.count,
            "grouping": draft.grouping,
            "items": items,
            "numbered": draft.numbered,
            "descending": draft.descending,
            "quotation": draft.quotation,
            "by": draft.by,
            "role": draft.role,
            "character": shows,
        }));
        id(&mut map, "entry", draft.entry);
        cue(&mut map, "title_cue", draft.title_cue.as_ref());
        cue(&mut map, "subtitle_cue", draft.subtitle_cue.as_ref());
        cue(&mut map, "cue", draft.cue.as_ref());
        cue(&mut map, "by_cue", draft.by_cue.as_ref());
        Value::Object(map).to_string()
    }

    /// The form in `text`; `None` when this Bardo cannot read it.
    pub fn read(text: &str) -> Option<Self> {
        let Value::Object(map) = serde_json::from_str(text).ok()? else {
            return None;
        };
        if map.get("layout")?.as_u64()? > LAYOUT {
            return None;
        }
        let design = Design::from_code(map.get("design")?.as_str()?)?;
        let empty = ComposedDraft::new(design);
        let mut items: Vec<DraftItem> = objects(&map, "items")
            .map(|item| DraftItem {
                label: said(item, "label"),
                value: said(item, "value"),
                text: said(item, "text"),
                when: said(item, "when"),
                entry: read_id(item, "entry"),
                cue: read_cue(item, "cue"),
            })
            .collect();
        // As few as the design needs at least, as the form has them.
        while items.len() < empty.items.len() {
            items.push(DraftItem::default());
        }
        let draft = ComposedDraft {
            design,
            title: said(&map, "title"),
            title_cue: read_cue(&map, "title_cue"),
            subtitle: said(&map, "subtitle"),
            subtitle_cue: read_cue(&map, "subtitle_cue"),
            footnote: said(&map, "footnote"),
            value: said(&map, "value"),
            prefix: said(&map, "prefix"),
            unit: said(&map, "unit"),
            caption: said(&map, "caption"),
            count: is_on(&map, "count", empty.count),
            grouping: is_on(&map, "grouping", empty.grouping),
            entry: read_id(&map, "entry"),
            cue: read_cue(&map, "cue"),
            items,
            numbered: is_on(&map, "numbered", empty.numbered),
            descending: is_on(&map, "descending", empty.descending),
            quotation: said(&map, "quotation"),
            by: said(&map, "by"),
            role: said(&map, "role"),
            by_cue: read_cue(&map, "by_cue"),
            decimal: match map.get("decimal").and_then(Value::as_str) {
                Some(",") => ',',
                _ => '.',
            },
            character: (map.get("character").and_then(Value::as_object))
                .map(read_character)
                .unwrap_or_default(),
        };
        Some(Self {
            draft,
            put_aside: is_on(&map, "put_aside", false),
        })
    }
}

fn read_character(map: &Map<String, Value>) -> CharacterDraft {
    let empty = CharacterDraft::default();
    let poses: Vec<ShownPose> = objects(map, "poses")
        .filter_map(|shown| {
            Some(ShownPose {
                pose: PoseKey::from_code(shown.get("pose")?.as_str()?)?,
                cue: read_cue(shown, "cue"),
            })
        })
        .collect();
    CharacterDraft {
        sheet: read_id(map, "sheet"),
        poses: match poses.is_empty() {
            true => empty.poses,
            false => poses,
        },
        speaks: is_on(map, "speaks", empty.speaks),
        stand: (map.get("stand").and_then(Value::as_str))
            .and_then(Stand::from_code)
            .unwrap_or_default(),
        flip: is_on(map, "flip", empty.flip),
        backdrop: read_id(map, "backdrop"),
    }
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn objects<'a>(
    map: &'a Map<String, Value>,
    key: &str,
) -> impl Iterator<Item = &'a Map<String, Value>> {
    (map.get(key).and_then(Value::as_array).into_iter())
        .flatten()
        .filter_map(Value::as_object)
}

fn id(map: &mut Map<String, Value>, key: &str, id: Option<impl ToString>) {
    if let Some(id) = id {
        map.insert(key.into(), Value::from(id.to_string()));
    }
}

fn read_id<T: From<uuid::Uuid>>(map: &Map<String, Value>, key: &str) -> Option<T> {
    let id = uuid::Uuid::from_str(map.get(key)?.as_str()?).ok()?;
    Some(T::from(id))
}

fn read_cue(map: &Map<String, Value>, key: &str) -> Option<Cue> {
    let cue = map.get(key)?;
    Some(Cue {
        at: usize::try_from(cue.get("at")?.as_u64()?).ok()?,
        word: cue.get("word")?.as_str()?.to_owned(),
    })
}

fn said(map: &Map<String, Value>, key: &str) -> String {
    let text = map.get(key).and_then(Value::as_str);
    text.unwrap_or_default().to_owned()
}

fn is_on(map: &Map<String, Value>, key: &str, default: bool) -> bool {
    map.get(key).and_then(Value::as_bool).unwrap_or(default)
}
