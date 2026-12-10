use calcite_java::json::{JsonElement, parse_strict};
use calcite_nbt::{Compound, Tag};

use crate::gson::stable_json;
use crate::schema::Ty;
use crate::engine::run;
use crate::{CURRENT, data_version};

const BOOLEAN: &str = "\u{0}bool";
const JSON_DEFAULT: i32 = 1343;

pub fn upgrade_stats_text(text: &str) -> Option<String> {
    upgrade_text(Ty::Stats, text, false)
}

pub fn upgrade_advancements_text(text: &str) -> Option<String> {
    upgrade_text(Ty::Advancements, text, true)
}

fn upgrade_text(ty: Ty, text: &str, drop_version: bool) -> Option<String> {
    let mut json = parse_strict(text).ok()?;
    let Tag::Compound(mut root) = json_to_tag(&json) else { return None };
    let from = data_version(&root, JSON_DEFAULT);
    if from >= CURRENT {
        return None;
    }
    if drop_version {
        root.remove("DataVersion");
        if let JsonElement::Object(members) = &mut json {
            members.retain(|(key, _)| key != "DataVersion");
        }
    }
    let untouched = Tag::Compound(root);
    let mut tag = untouched.clone();
    let _ = run(ty, &mut tag, from, CURRENT);
    if tag == untouched {
        return drop_version.then(|| json.to_string());
    }
    Some(stable_json(&tag_to_json(&tag)))
}

fn json_to_tag(json: &JsonElement) -> Tag {
    match json {
        JsonElement::Null => Tag::Compound(Compound::new()),
        JsonElement::Bool(value) => Tag::Compound([(BOOLEAN.to_owned(), Tag::Byte(i8::from(*value)))].into_iter().collect()),
        JsonElement::Array(items) => Tag::List(items.iter().map(json_to_tag).collect()),
        JsonElement::Object(members) => Tag::Compound(members.iter().map(|(key, value)| (key.clone(), json_to_tag(value))).collect()),
        other => calcite_codec::json_nbt::convert(other),
    }
}

fn tag_to_json(tag: &Tag) -> JsonElement {
    match tag {
        Tag::Compound(compound) if compound.len() == 1 && compound.contains_key(BOOLEAN) => {
            JsonElement::Bool(compound.get(BOOLEAN).and_then(Tag::int_value).unwrap_or(0) != 0)
        }
        Tag::List(items) => JsonElement::Array(items.iter().map(tag_to_json).collect()),
        Tag::Compound(compound) => JsonElement::Object(compound.iter().map(|(key, value)| (key.to_owned(), tag_to_json(value))).collect()),
        other => calcite_codec::nbt_json::convert(other),
    }
}
