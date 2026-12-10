use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Either, Fields, either};
use crate::{ContainerKind, ContextSource, CopyOperation, FunctionKind, MergeStrategy, NbtSource};
use calcite_java::json::JsonElement;

use super::conditions::{ENTITY_TARGETS, entity_target};
use super::functions::modifier;
use super::holders::{by_name, dispatch, identifier, owned, owned_slice, owned_str};
use super::readers::nbt_path;
use super::references::References;
use super::table::entry;

const COMPONENT_TYPES: &str = "minecraft:data_component_type";
const NBT_PROVIDER_TYPES: &str = "minecraft:loot_nbt_provider_type";
const STRATEGIES: [(&str, MergeStrategy); 3] = [("replace", MergeStrategy::Replace), ("append", MergeStrategy::Append), ("merge", MergeStrategy::Merge)];

fn context_source(input: &JsonElement, tool: bool) -> DataResult<'_, ContextSource> {
    json::string(input).flat_map(move |name| {
        if let Some((_, target)) = ENTITY_TARGETS.iter().find(|(known, _)| *known == name) {
            return DataResult::Success(ContextSource::Entity(*target));
        }
        match name {
            "block_entity" => DataResult::Success(ContextSource::BlockEntity),
            "tool" if tool => DataResult::Success(ContextSource::Tool),
            other => {
                let other = other.to_owned();
                DataResult::error(move || format!("Unknown element id: {other}"))
            }
        }
    })
}

pub fn copy_name(members: &Members) -> DataResult<'_, FunctionKind> {
    json::field(members, "source", |source| context_source(source, false)).map(FunctionKind::CopyName)
}

pub fn fill_player_head(members: &Members) -> DataResult<'_, FunctionKind> {
    json::field(members, "entity", entity_target).map(FunctionKind::FillPlayerHead)
}

fn component_list(input: &JsonElement) -> DataResult<'_, Box<[u16]>> {
    json::list(input, |component| by_name(COMPONENT_TYPES, component).map(|id| id as u16)).map(owned_slice)
}

pub fn copy_components(members: &Members) -> DataResult<'_, FunctionKind> {
    let mut fields = Fields::new();
    let source = fields.take(json::field(members, "source", |source| context_source(source, true)));
    let include = fields.take(json::optional_field(members, "include", component_list));
    let exclude = fields.take(json::optional_field(members, "exclude", component_list));
    fields.finish(|| Some(FunctionKind::CopyComponents { source: source?, include: include?, exclude: exclude? }))
}

pub(super) fn container_kind(input: &JsonElement) -> DataResult<'_, ContainerKind> {
    by_name(COMPONENT_TYPES, input).flat_map(move |_| identifier(input)).flat_map(|id| match id.as_str() {
        "minecraft:container" => DataResult::Success(ContainerKind::Container),
        "minecraft:bundle_contents" => DataResult::Success(ContainerKind::BundleContents),
        "minecraft:charged_projectiles" => DataResult::Success(ContainerKind::ChargedProjectiles),
        _ => DataResult::fixed("No items in component"),
    })
}

pub fn set_contents<'a>(members: &'a Members, references: &References) -> DataResult<'a, FunctionKind> {
    let mut fields = Fields::new();
    let kind = fields.take(json::field(members, "component", container_kind));
    let entries = fields.take(json::field(members, "entries", |list| json::list(list, |item| entry(item, references))));
    fields.finish(|| Some(FunctionKind::SetContents { kind: kind?, entries: owned_slice(entries?) }))
}

pub fn modify_contents<'a>(members: &'a Members, references: &References) -> DataResult<'a, FunctionKind> {
    let mut fields = Fields::new();
    let kind = fields.take(json::field(members, "component", container_kind));
    let modifier = fields.take(json::field(members, "modifier", |function| modifier(function, references)));
    fields.finish(|| Some(FunctionKind::ModifyContents { kind: kind?, modifier: owned(modifier?) }))
}

fn nbt_source(input: &JsonElement) -> DataResult<'_, NbtSource> {
    let typed = || {
        dispatch(NBT_PROVIDER_TYPES, input, |kind, members| match kind {
            "minecraft:storage" => json::field(members, "source", identifier).map(|id| NbtSource::Storage(owned_str(&id))),
            _ => json::field(members, "target", |target| context_source(target, false)).map(NbtSource::Context),
        })
    };
    either(context_source(input, false), typed).map(|found| match found {
        Either::Left(source) => NbtSource::Context(source),
        Either::Right(source) => source,
    })
}

fn strategy(input: &JsonElement) -> DataResult<'_, MergeStrategy> {
    json::string(input).flat_map(|name| match STRATEGIES.iter().find(|(known, _)| *known == name) {
        Some((_, strategy)) => DataResult::Success(*strategy),
        None => {
            let name = name.to_owned();
            DataResult::error(move || format!("Unknown element name: {name}"))
        }
    })
}

fn copy_operation<'a>(input: &'a JsonElement, references: &References) -> DataResult<'a, CopyOperation> {
    json::map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let source = fields.take(json::field(members, "source", |path| nbt_path(path, references)));
        let target = fields.take(json::field(members, "target", |path| nbt_path(path, references)));
        let strategy = fields.take(json::field(members, "op", strategy));
        fields.finish(|| Some(CopyOperation { source: owned_str(source?), target: owned_str(target?), strategy: strategy? }))
    })
}

pub fn copy_custom_data<'a>(members: &'a Members, references: &References) -> DataResult<'a, FunctionKind> {
    let mut fields = Fields::new();
    let source = fields.take(json::field(members, "source", nbt_source));
    let operations = fields.take(json::field(members, "ops", |list| json::list(list, |operation| copy_operation(operation, references))));
    fields.finish(|| {
        let source = source?;
        if let NbtSource::Context(context) = source {
            references.reads_data_of(context);
        }
        Some(FunctionKind::CopyCustomData { source, operations: owned_slice(operations?) })
    })
}
