use calcite_data::{attribute_id, identifier};
use calcite_items::ItemStack;
use calcite_nbt::{Compound, Tag};

const MODIFIER_OPERATIONS: [&str; 3] = ["add_value", "add_multiplied_base", "add_multiplied_total"];
const ATTRIBUTES: &str = "minecraft:attribute";

fn combined(messages: Vec<String>) -> Option<String> {
    let mut messages = messages;
    messages.reverse();
    (!messages.is_empty()).then(|| messages.join("; "))
}

pub fn field_problem(name: &str, tag: &Tag, message: &str) -> String {
    format!("Failed to decode value '{tag}' from field '{name}': {message}")
}

pub fn list_problem(name: &str, index: usize, tag: &Tag, message: &str) -> String {
    format!("Failed to decode value '{tag}' from field '{name}' at index {index}': {message}")
}

fn identifier_of(tag: &Tag) -> Result<String, String> {
    let Tag::String(text) = tag else {
        return Err("Not a string".to_owned());
    };
    identifier::read(text).map_err(|message| format!("Not a valid resource location: {text} {message}"))
}

fn required<'a>(map: &'a Compound, name: &str) -> Result<&'a Tag, String> {
    map.get(name).ok_or_else(|| format!("No key {name} in MapLike[{map}]"))
}

fn modifier_errors(tag: &Tag) -> Vec<String> {
    let Tag::Compound(map) = tag else {
        return vec![format!("Not a map: {tag}")];
    };
    let mut errors = Vec::new();
    if let Err(message) = required(map, "id").and_then(identifier_of) {
        errors.push(message);
    }
    if let Err(message) = required(map, "amount").and_then(|amount| amount.double_value().map(drop).ok_or_else(|| "Not a number".to_owned())) {
        errors.push(message);
    }
    match required(map, "operation") {
        Err(message) => errors.push(message),
        Ok(Tag::String(name)) if !MODIFIER_OPERATIONS.contains(&name.as_str()) => errors.push(format!("Unknown element name: {name}")),
        Ok(Tag::String(_)) => {}
        Ok(_) => errors.push("Not a string".to_owned()),
    }
    errors
}

fn attribute_errors(tag: &Tag) -> Vec<String> {
    let Tag::Compound(map) = tag else {
        return vec![format!("Not a map: {tag}")];
    };
    let mut errors = Vec::new();
    match required(map, "id").and_then(identifier_of) {
        Err(message) => errors.push(message),
        Ok(id) if attribute_id(&id).is_none() => errors.push(format!("Unknown registry key in ResourceKey[minecraft:root / {ATTRIBUTES}]: {id}")),
        Ok(_) => {}
    }
    match map.get("modifiers") {
        None => {}
        Some(Tag::List(modifiers)) => errors.extend(combined(modifiers.iter().flat_map(|modifier| combined(modifier_errors(modifier))).collect())),
        Some(other) => errors.push(format!("Not a list: {other}")),
    }
    errors
}

pub fn attributes(data: &Compound, problems: &mut Vec<String>) {
    match data.get("attributes") {
        Some(tag @ Tag::List(list)) => {
            if let Some(message) = combined(list.iter().flat_map(|attribute| combined(attribute_errors(attribute))).collect()) {
                problems.push(field_problem("attributes", tag, &message));
            }
        }
        Some(other) => problems.push(field_problem("attributes", other, &format!("Not a list: {other}"))),
        None => {}
    }
}

pub fn numeric(data: &Compound, name: &str, problems: &mut Vec<String>) {
    match data.get(name) {
        Some(Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_) | Tag::Float(_) | Tag::Double(_)) | None => {}
        Some(other) => problems.push(format!("Expected field '{name}' to contain number, but got {}", other.type_name())),
    }
}

pub fn typed<'a>(data: &'a Compound, name: &str, expected: &'static str, problems: &mut Vec<String>) -> Option<&'a Tag> {
    let tag = data.get(name)?;
    if tag.type_name() == expected {
        return Some(tag);
    }
    problems.push(format!("Expected field '{name}' to contain value of type {expected}, but got {}", tag.type_name()));
    None
}

pub fn decoded(data: &Compound, name: &str, decode: impl FnOnce(&Tag) -> Result<(), String>, problems: &mut Vec<String>) -> bool {
    let Some(tag) = data.get(name) else {
        return false;
    };
    match decode(tag) {
        Ok(()) => true,
        Err(message) => {
            problems.push(field_problem(name, tag, &message));
            false
        }
    }
}

pub fn registry_entry(tag: &Tag, registry: &str) -> Result<(), String> {
    let id = identifier_of(tag)?;
    match calcite_data::registry(registry).and_then(|entries| entries.id_of(&id)) {
        Some(_) => Ok(()),
        None => Err(format!("Unknown registry key in ResourceKey[minecraft:root / {registry}]: {id}")),
    }
}

pub fn resource_key(tag: &Tag) -> Result<(), String> {
    identifier_of(tag).map(drop)
}

pub fn keyed_ints(tag: &Tag) -> Result<(), String> {
    let Tag::Compound(map) = tag else {
        return Err(format!("Not a map: {tag}"));
    };
    let mut messages = Vec::new();
    let mut failed = Compound::new();
    for (key, value) in map.iter_java_order() {
        let mut errors = Vec::new();
        if let Err(message) = identifier::read(key) {
            errors.push(format!("Not a valid resource location: {key} {message}"));
        }
        if value.double_value().is_none() {
            errors.push("Not a number".to_owned());
        }
        if let Some(error) = combined(errors) {
            failed.insert(key.to_owned(), value.clone());
            messages.push(error);
        }
    }
    match combined(messages) {
        Some(message) => Err(format!("{message} missed input: {}", Tag::Compound(failed))),
        None => Ok(()),
    }
}

pub fn slotted_items(data: &Compound, name: &str, problems: &mut Vec<String>) -> Vec<(u8, ItemStack)> {
    let Some(Tag::List(list)) = typed(data, name, "LIST", problems) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for (index, tag) in list.iter().enumerate() {
        let (item, error) = ItemStack::decode_slotted_reported(tag);
        if let Some(message) = error {
            problems.push(list_problem(name, index, tag, &message));
        }
        items.extend(item);
    }
    items
}
