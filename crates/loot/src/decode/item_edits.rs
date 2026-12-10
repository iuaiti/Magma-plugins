use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Either, Fields, either};
use crate::{AttributeEdit, BookCover, CustomModelEdit, ExplosionEdit, FunctionKind, IntProvider, ItemEdit, ListEdit, ListOperation};
use calcite_items::{Stored, component_id, decode_component};
use calcite_java::json::JsonElement;
use calcite_nbt::{Compound, Tag};

use super::conditions::entity_target;
use super::function_kinds::{entity_text, text};
use super::holders::{by_name, element, holder_set, identifier, owned_slice, owned_str, unported};
use super::numbers::{float_provider, int_provider};
use super::predicates::json_tag;
use super::references::References;

const COMPONENT_TYPES: &str = "minecraft:data_component_type";
const POTIONS: &str = "minecraft:potion";
const TABLES: &str = "minecraft:loot_table";
const ATTRIBUTES: &str = "minecraft:attribute";
const OPERATIONS: [&str; 3] = ["add_value", "add_multiplied_base", "add_multiplied_total"];
const SLOT_GROUPS: [&str; 11] = ["any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body", "saddle"];
const MAX_EXPLOSIONS: usize = 256;
const MAX_PAGES: usize = 100;
const MAX_LORE: usize = 256;

pub fn item_edit<'a>(kind: &str, members: &'a Members, references: &References) -> DataResult<'a, FunctionKind> {
    let edit = match kind {
        "minecraft:toggle_tooltips" => json::field(members, "toggles", toggles).map(ItemEdit::ToggleTooltips),
        "minecraft:set_custom_model_data" => custom_model_data(members, references).map(ItemEdit::CustomModelData),
        "minecraft:set_random_dyes" => json::field(members, "number_of_dyes", |value| int_provider(value, references)).map(ItemEdit::RandomDyes),
        "minecraft:set_random_potion" => json::optional_field(members, "options", |options| holder_set(POTIONS, options, |entry| element(POTIONS, entry)))
            .map(|options| ItemEdit::RandomPotion(options.map(owned_slice))),
        "minecraft:set_banner_pattern" => banner_pattern(members),
        "minecraft:set_fireworks" => fireworks(members),
        "minecraft:set_firework_explosion" => firework_explosion(members).map(ItemEdit::FireworkExplosion),
        "minecraft:set_book_cover" => book_cover(members).map(ItemEdit::BookCover),
        "minecraft:set_writable_book_pages" => writable_pages(members),
        "minecraft:set_written_book_pages" => written_pages(members),
        "minecraft:set_loot_table" => container_loot_table(members, references),
        "minecraft:set_attributes" => attributes(members, references),
        "minecraft:set_lore" => lore(members, references),
        other => return unported("loot function", other),
    };
    edit.map(|edit| FunctionKind::Edit(Box::new(edit)))
}

fn checked<'a>(component: &str, tag: &Tag) -> DataResult<'a, Tag> {
    let id = component_id(component).expect("vanilla registers every edited component");
    match decode_component(&Stored, id, tag).into_result() {
        Ok(_) => DataResult::Success(tag.clone()),
        Err(message) => DataResult::error(move || message),
    }
}

fn checked_json<'a>(component: &str, value: &JsonElement) -> DataResult<'a, Tag> {
    calcite_codec::json_nbt::decode_json(value, |tag| checked(component, tag))
}

fn wrapped<'a>(component: &str, field: &str, value: &JsonElement, base: Compound) -> DataResult<'a, Tag> {
    let mut compound = base;
    compound.insert(field.to_owned(), json_tag(value));
    let field = field.to_owned();
    checked(component, &Tag::Compound(compound)).map(move |tag| match tag {
        Tag::Compound(mut compound) => compound.remove(&field).expect("the checked field is kept"),
        _ => unreachable!("a wrapped value is a compound"),
    })
}

fn non_negative(input: &JsonElement) -> DataResult<'_, usize> {
    json::int(input).flat_map(|value| match usize::try_from(value) {
        Ok(value) => DataResult::Success(value),
        Err(_) => DataResult::error(move || format!("Value must be non-negative: {value}")),
    })
}

pub fn list_operation(members: &Members, max: usize) -> DataResult<'_, ListOperation> {
    let operation = json::field(members, "mode", json::string).flat_map(|mode| match mode {
        "replace_all" => DataResult::Success(ListOperation::ReplaceAll),
        "append" => DataResult::Success(ListOperation::Append),
        "insert" => json::optional_field(members, "offset", non_negative).map(|offset| ListOperation::Insert { offset: offset.unwrap_or(0) }),
        "replace_section" => {
            let mut fields = Fields::new();
            let offset = fields.take(json::optional_field(members, "offset", non_negative));
            let size = fields.take(json::optional_field(members, "size", non_negative));
            fields.finish(|| Some(ListOperation::ReplaceSection { offset: offset?.unwrap_or(0), size: size? }))
        }
        other => {
            let other = other.to_owned();
            DataResult::error(move || format!("Unknown element name: {other}"))
        }
    });
    operation.flat_map(move |operation| match operation {
        ListOperation::ReplaceSection { size: Some(size), .. } if size > max => {
            DataResult::error(move || format!("Size value too large: {size}, max size is {max}"))
        }
        operation => DataResult::Success(operation),
    })
}

fn limited<'a, T>(input: &'a JsonElement, max: usize, element: impl FnMut(&'a JsonElement) -> DataResult<'a, T>) -> DataResult<'a, Vec<T>> {
    json::list(input, element).flat_map(move |values| {
        if values.len() > max {
            let count = values.len();
            DataResult::error(move || format!("List is too long: {count}, expected range [0-{max}]"))
        } else {
            DataResult::Success(values)
        }
    })
}

fn list_edit<'a, T>(input: &'a JsonElement, max: usize, element: impl FnMut(&'a JsonElement) -> DataResult<'a, T>) -> DataResult<'a, ListEdit<T>> {
    json::map(input).flat_map(move |members| {
        let mut fields = Fields::new();
        let values = fields.take(json::field(members, "values", |list| limited(list, max, element)));
        let operation = fields.take(list_operation(members, max));
        fields.finish(|| Some(ListEdit { values: owned_slice(values?), operation: operation? }))
    })
}

type Toggles = Box<[(Box<str>, bool)]>;

fn toggles(input: &JsonElement) -> DataResult<'_, Toggles> {
    json::map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let mut found = Vec::new();
        for (name, value) in members {
            let key = JsonElement::String(name.clone());
            let component = fields.take(by_name(COMPONENT_TYPES, &key).detach().flat_map(|_| identifier(&key).detach()));
            let shown = fields.take(json::boolean(value));
            if let (Some(component), Some(shown)) = (component, shown) {
                found.push((owned_str(&component), shown));
            }
        }
        fields.finish(|| Some(owned_slice(found)))
    })
}

fn custom_model_data<'a>(members: &'a Members, references: &References) -> DataResult<'a, CustomModelEdit> {
    let mut fields = Fields::new();
    let floats = fields.take(json::optional_field(members, "floats", |input| list_edit(input, usize::MAX, |value| float_provider(value, references))));
    let flags = fields.take(json::optional_field(members, "flags", |input| list_edit(input, usize::MAX, json::boolean)));
    let strings = fields.take(json::optional_field(members, "strings", |input| list_edit(input, usize::MAX, |value| json::string(value).map(owned_str))));
    let colors = fields.take(json::optional_field(members, "colors", |input| list_edit(input, usize::MAX, |value| color(value, references))));
    fields.finish(|| Some(CustomModelEdit { floats: floats?, flags: flags?, strings: strings?, colors: colors? }))
}

fn color<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, IntProvider> {
    either(int_provider(input, references), || {
        json::list(input, json::float).flat_map(|channels| match channels.as_slice() {
            [red, green, blue] => DataResult::Success(IntProvider::Constant(rgb([1.0, *red, *green, *blue]))),
            _ => {
                let count = channels.len();
                DataResult::error(move || format!("Input is not a list of 3 elements, got {count}"))
            }
        })
    })
    .map(|found| match found {
        Either::Left(provider) | Either::Right(provider) => provider,
    })
}

fn rgb(channels: [f32; 4]) -> i32 {
    channels.iter().fold(0, |color, channel| (color << 8) | ((channel * 255.0).floor() as i32 & 0xFF))
}

fn banner_pattern(members: &Members) -> DataResult<'_, ItemEdit> {
    let mut fields = Fields::new();
    let patterns = fields.take(json::field(members, "patterns", |value| checked_json("minecraft:banner_patterns", value)));
    let append = fields.take(json::field(members, "append", json::boolean));
    fields.finish(|| Some(ItemEdit::BannerPatterns { patterns: patterns?, append: append? }))
}

fn fireworks(members: &Members) -> DataResult<'_, ItemEdit> {
    let mut fields = Fields::new();
    let explosions = fields.take(json::optional_field(members, "explosions", |input| {
        list_edit(input, MAX_EXPLOSIONS, |value| checked_json("minecraft:firework_explosion", value))
    }));
    let flight = fields.take(json::optional_field(members, "flight_duration", |value| json::int_range(value, 0, 255)));
    fields.finish(|| Some(ItemEdit::Fireworks { explosions: explosions?, flight_duration: flight? }))
}

fn explosion_part<'a>(members: &'a Members, field: &str) -> DataResult<'a, Option<Tag>> {
    let base = || {
        let mut compound = Compound::new();
        compound.insert("shape".to_owned(), Tag::String("small_ball".to_owned()));
        compound
    };
    match json::get(members, field) {
        None => DataResult::Success(None),
        Some(value) => wrapped("minecraft:firework_explosion", field, value, base()).map(Some),
    }
}

fn firework_explosion(members: &Members) -> DataResult<'_, ExplosionEdit> {
    let mut fields = Fields::new();
    let shape = fields.take(explosion_part(members, "shape"));
    let colors = fields.take(explosion_part(members, "colors"));
    let fade_colors = fields.take(explosion_part(members, "fade_colors"));
    let trail = fields.take(json::optional_field(members, "trail", json::boolean));
    let twinkle = fields.take(json::optional_field(members, "twinkle", json::boolean));
    fields.finish(|| Some(ExplosionEdit { shape: shape?, colors: colors?, fade_colors: fade_colors?, trail: trail?, twinkle: twinkle? }))
}

fn book_cover(members: &Members) -> DataResult<'_, BookCover> {
    let base = || {
        let mut compound = Compound::new();
        compound.insert("author".to_owned(), Tag::String(String::new()));
        compound
    };
    let mut fields = Fields::new();
    let title = fields.take(match json::get(members, "title") {
        None => DataResult::Success(None),
        Some(value) => wrapped("minecraft:written_book_content", "title", value, base()).map(Some),
    });
    let author = fields.take(json::optional_field(members, "author", |value| json::string(value).map(owned_str)));
    let generation = fields.take(json::optional_field(members, "generation", |value| json::int_range(value, 0, 3)));
    fields.finish(|| Some(BookCover { title: title?, author: author?, generation: generation? }))
}

fn writable_pages(members: &Members) -> DataResult<'_, ItemEdit> {
    let mut fields = Fields::new();
    let pages = fields.take(json::field(members, "pages", |value| wrapped("minecraft:writable_book_content", "pages", value, Compound::new())));
    let operation = fields.take(list_operation(members, MAX_PAGES));
    fields.finish(|| {
        let pages = match pages? {
            Tag::List(pages) => pages,
            single => vec![single],
        };
        Some(ItemEdit::WritablePages(ListEdit { values: owned_slice(pages), operation: operation? }))
    })
}

fn written_pages(members: &Members) -> DataResult<'_, ItemEdit> {
    let base = || {
        let mut compound = Compound::new();
        compound.insert("title".to_owned(), Tag::String(String::new()));
        compound.insert("author".to_owned(), Tag::String(String::new()));
        compound
    };
    let mut fields = Fields::new();
    let pages = fields.take(json::field(members, "pages", |value| wrapped("minecraft:written_book_content", "pages", value, base())));
    let operation = fields.take(list_operation(members, i32::MAX as usize));
    fields.finish(|| {
        let pages = match pages? {
            Tag::List(pages) => pages,
            single => vec![single],
        };
        Some(ItemEdit::WrittenPages(ListEdit { values: owned_slice(pages.iter().map(canonical_page).collect()), operation: operation? }))
    })
}

fn canonical_page(page: &Tag) -> Tag {
    match page {
        Tag::Compound(filterable) if filterable.get("raw").is_some() => {
            let mut canonical = Compound::new();
            for (key, value) in filterable.iter().filter(|(key, _)| matches!(*key, "raw" | "filtered")) {
                canonical.insert(key.to_owned(), calcite_items::canonical_text(value));
            }
            Tag::Compound(canonical)
        }
        text => calcite_items::canonical_text(text),
    }
}

fn container_loot_table<'a>(members: &'a Members, references: &References) -> DataResult<'a, ItemEdit> {
    let mut fields = Fields::new();
    let table = fields.take(json::field(members, "loot_table_id", |value| match identifier(value) {
        DataResult::Success(id) => {
            references.mention(TABLES, &id);
            DataResult::Success(id)
        }
        DataResult::Error(..) => DataResult::fixed("Only tag names supported"),
    }));
    let seed = fields.take(json::optional_field(members, "seed", json::long));
    fields.finish(|| Some(ItemEdit::ContainerLootTable { table: owned_str(&table?), seed: seed?.unwrap_or(0) }))
}

fn named<'a>(names: &'static [&'static str], input: &'a JsonElement) -> DataResult<'a, &'static str> {
    json::string(input).flat_map(move |name| match names.iter().find(|candidate| **candidate == name) {
        Some(found) => DataResult::Success(*found),
        None => {
            let name = name.to_owned();
            DataResult::error(move || format!("Unknown element name: {name}"))
        }
    })
}

fn slot_groups(input: &JsonElement) -> DataResult<'_, Vec<&'static str>> {
    let groups = match input {
        JsonElement::Array(_) => json::list(input, |slot| named(&SLOT_GROUPS, slot)),
        single => named(&SLOT_GROUPS, single).map(|slot| vec![slot]),
    };
    groups.flat_map(|groups| if groups.is_empty() { DataResult::fixed("List must have contents") } else { DataResult::Success(groups) })
}

fn attribute_edit<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, AttributeEdit> {
    json::map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let id = fields.take(json::field(members, "id", identifier));
        let attribute = fields.take(json::field(members, "attribute", |value| by_name(ATTRIBUTES, value).detach().flat_map(|_| identifier(value))));
        let operation = fields.take(json::field(members, "operation", |value| named(&OPERATIONS, value)));
        let amount = fields.take(json::field(members, "amount", |value| float_provider(value, references)));
        let slots = fields.take(json::field(members, "slot", slot_groups));
        fields.finish(|| {
            Some(AttributeEdit {
                id: owned_str(&id?),
                attribute: owned_str(&attribute?),
                operation: operation?,
                amount: amount?,
                slots: owned_slice(slots?),
            })
        })
    })
}

fn attributes<'a>(members: &'a Members, references: &References) -> DataResult<'a, ItemEdit> {
    let mut fields = Fields::new();
    let modifiers = fields.take(json::field(members, "modifiers", |list| json::list(list, |entry| attribute_edit(entry, references))));
    let replace = fields.take(json::optional_field(members, "replace", json::boolean));
    fields.finish(|| Some(ItemEdit::Attributes { modifiers: owned_slice(modifiers?), replace: replace?.unwrap_or(true) }))
}

fn lore<'a>(members: &'a Members, references: &References) -> DataResult<'a, ItemEdit> {
    let mut fields = Fields::new();
    let lines = fields.take(json::field(members, "lore", |list| limited(list, MAX_LORE, text)));
    let operation = fields.take(list_operation(members, MAX_LORE));
    let entity = fields.take(json::optional_field(members, "entity", entity_target));
    fields.finish(|| Some((lines?, operation?, entity?))).map(|(lines, operation, entity)| {
        let values = owned_slice(lines);
        let text = entity_text(entity, values.clone(), references);
        ItemEdit::Lore { lines: ListEdit { values, operation }, entity, text }
    })
}
