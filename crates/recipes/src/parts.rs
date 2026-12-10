use std::sync::Arc;

use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Either, Fields, either};
use calcite_data::{CraftedStack, Ingredient};
use calcite_items::{Patch, Stored, component_id, decode_patch, wire_patch_bytes};
use calcite_java::json::JsonElement;
use calcite_loot::decode::holders::{item, tag_key};
use calcite_loot::decode::normalized;

const ITEMS: &str = "minecraft:item";

#[derive(Clone)]
pub struct Source {
    pub tag: Option<Box<str>>,
    pub items: Ingredient,
}

pub struct TransmuteResult {
    pub item: Option<u32>,
    pub count: i32,
    pub patch: Box<[u8]>,
}

pub fn ingredient(input: &JsonElement) -> DataResult<'_, Source> {
    let direct = || {
        either(json::list(input, item), || item(input)).map(|found| match found {
            Either::Left(list) => list,
            Either::Right(single) => vec![single],
        })
    };
    either(tag_key(input), direct).flat_map(|found| match found {
        Either::Left(tag) => match calcite_data::tags().get(ITEMS, &tag) {
            Some(entries) => DataResult::Success(Source { items: Arc::from(entries), tag: Some(tag.into()) }),
            None => DataResult::error(move || format!("Missing tag: '{tag}' in '{ITEMS}'")),
        },
        Either::Right(items) if items.is_empty() => DataResult::fixed("List must have contents"),
        Either::Right(items) => DataResult::Success(Source { tag: None, items: Arc::from(items) }),
    })
}

pub fn ingredient_field<'a>(fields: &mut Fields<'a>, members: &'a Members, name: &'static str) -> Option<Source> {
    fields.take(json::field(members, name, ingredient))
}

pub fn optional_ingredient<'a>(fields: &mut Fields<'a>, members: &'a Members, name: &'static str) -> Option<Option<Source>> {
    fields.take(json::optional_field(members, name, ingredient))
}

pub fn sized_list<'a, T>(
    input: &'a JsonElement,
    (min, max): (usize, usize),
    element: impl FnMut(&'a JsonElement) -> DataResult<'a, T>,
) -> DataResult<'a, Vec<T>> {
    let decoded = json::list(input, element);
    let count = match &decoded {
        DataResult::Success(list) | DataResult::Error(_, Some(list)) => list.len(),
        DataResult::Error(_, None) => return decoded,
    };
    if count < min {
        return DataResult::error(move || format!("List is too short: {count}, expected range [{min}-{max}]"));
    }
    if count > max {
        return DataResult::error(move || format!("List is too long: {count}, expected range [{min}-{max}]"));
    }
    decoded
}

pub fn extra_int_range(input: &JsonElement, min: i32, max: i32) -> DataResult<'_, i32> {
    json::int(input).flat_map(move |value| {
        if (min..=max).contains(&value) {
            DataResult::Success(value)
        } else {
            DataResult::error(move || format!("Value must be within range [{min};{max}]: {value}"))
        }
    })
}

fn patch(input: &JsonElement) -> DataResult<'_, Box<[u8]>> {
    calcite_codec::json_nbt::decode_json(input, |tag| {
        decode_patch(&Stored, tag)
            .map(|mut patch| {
                json_order(&mut patch, input);
                wire_patch_bytes(&patch).into_boxed_slice()
            })
            .detach()
    })
}

fn json_order(patch: &mut Patch, input: &JsonElement) {
    let JsonElement::Object(members) = input else {
        return;
    };
    let position = |id: u16| {
        members
            .iter()
            .position(|(key, _)| component_id(&normalized(key.trim_start_matches('!'))) == Some(id))
            .unwrap_or(usize::MAX)
    };
    patch.0.sort_by_key(|(id, _)| position(*id));
}

fn empty_patch() -> Box<[u8]> {
    wire_patch_bytes(&Patch::default()).into_boxed_slice()
}

fn count_and_patch<'a>(fields: &mut Fields<'a>, members: &'a Members) -> (Option<i32>, Option<Box<[u8]>>) {
    let count = fields.take(json::defaulted_field(members, "count", || 1, |count| extra_int_range(count, 1, 99)));
    let patch = fields.take(json::defaulted_field(members, "components", empty_patch, patch));
    (count, patch)
}

pub fn stack(input: &JsonElement) -> DataResult<'_, CraftedStack> {
    let full = json::map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let id = fields.take(json::field(members, "id", item));
        let (count, patch) = count_and_patch(&mut fields, members);
        fields.finish(|| Some(CraftedStack { item: id?, count: count?, patch: patch? }))
    });
    either(full, || item(input)).map(|found| match found {
        Either::Left(stack) => stack,
        Either::Right(item) => CraftedStack { item, count: 1, patch: empty_patch() },
    })
}

pub fn stack_field<'a>(fields: &mut Fields<'a>, members: &'a Members, name: &'static str) -> Option<CraftedStack> {
    fields.take(json::field(members, name, stack))
}

pub fn transmute_result(input: &JsonElement) -> DataResult<'_, TransmuteResult> {
    let full = json::map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let id = fields.take(json::optional_field(members, "id", item));
        let (count, patch) = count_and_patch(&mut fields, members);
        fields.finish(|| Some(TransmuteResult { item: id?, count: count?, patch: patch? }))
    });
    either(full, || item(input)).map(|found| match found {
        Either::Left(result) => result,
        Either::Right(item) => TransmuteResult { item: Some(item), count: 1, patch: empty_patch() },
    })
}

pub fn enumerated<'a>(input: &'a JsonElement, names: &'static [&'static str]) -> DataResult<'a, usize> {
    json::string(input).flat_map(move |name| match names.iter().position(|known| *known == name) {
        Some(index) => DataResult::Success(index),
        None => DataResult::error(move || format!("Unknown element name: {name}")),
    })
}

pub fn bounds(input: &JsonElement, allowed: (i32, i32)) -> DataResult<'_, (Option<i32>, Option<i32>)> {
    calcite_loot::decode::int_bounds(input).flat_map(move |(min, max)| {
        if let (Some(low), Some(high)) = (min, max)
            && low > high
        {
            return DataResult::error(move || format!("Swapped bounds in range: Optional[{low}] is higher than Optional[{high}]"));
        }
        if min.is_some_and(|low| low >= allowed.0) && max.is_some_and(|high| high <= allowed.1) {
            return DataResult::Success((min, max));
        }
        DataResult::error(move || format!("Range must be within [{}..{}], but was {}", allowed.0, allowed.1, range_text(min, max)))
    })
}

fn range_text(min: Option<i32>, max: Option<i32>) -> String {
    let low = min.map_or("(-\u{221e}".to_owned(), |low| format!("[{low}"));
    let high = max.map_or("+\u{221e})".to_owned(), |high| format!("{high}]"));
    format!("{low}..{high}")
}
