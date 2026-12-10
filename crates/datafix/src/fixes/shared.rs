use calcite_nbt::{Compound, Tag};

use crate::fix::{Cx, has_id};
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::typed;
use crate::tag::{fix_string_field, get, get_mut, list_of, remove, set, stream, string, text};

pub fn rename_blocks(cx: &mut Cx, rename: impl Fn(&str) -> Option<String>) {
    cx.each(Ty::BlockName, |name| {
        if let Tag::String(id) = name
            && let Some(new) = rename(id)
        {
            *id = new;
        }
    });
    cx.each(Ty::BlockState, |state| {
        if let Some(Tag::String(id)) = get_mut(state, "Name")
            && let Some(new) = rename(id)
        {
            *id = new;
        }
    });
    cx.each(Ty::FlatBlockState, |state| {
        if let Tag::String(flat) = state {
            let mut end = flat.len();
            if let Some(at) = flat.find('[').filter(|&at| at > 0) {
                end = at;
            }
            if let Some(at) = flat.find('{').filter(|&at| at > 0) {
                end = end.min(at);
            }
            if let Some(new) = rename(&flat[..end]) {
                *flat = format!("{new}{}", &flat[end..]);
            }
        }
    });
}

pub fn rename_items(cx: &mut Cx, rename: impl Fn(&str) -> Option<String>) {
    cx.each(Ty::ItemName, |name| {
        if let Tag::String(id) = name
            && let Some(new) = rename(id)
        {
            *id = new;
        }
    });
}

pub fn renamer(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |id| pairs.iter().find(|(old, _)| *old == id).map(|(_, new)| (*new).to_owned())
}

pub fn rename_attributes(cx: &mut Cx, old_components: bool, rename: fn(&str) -> String) {
    cx.each(Ty::DataComponents, |components| {
        let modifiers = get_mut(components, "minecraft:attribute_modifiers").and_then(|modifiers| if old_components { get_mut(modifiers, "modifiers") } else { Some(modifiers) });
        if let Some(Tag::List(modifiers)) = modifiers {
            modifiers.iter_mut().for_each(|modifier| fix_string_field(modifier, "type", rename));
        }
    });
    for ty in [Ty::Entity, Ty::Player] {
        cx.each(ty, |entity| {
            if let Some(Tag::List(attributes)) = get_mut(entity, "attributes") {
                attributes.iter_mut().for_each(|attribute| fix_string_field(attribute, "id", rename));
            }
        });
    }
}

pub fn rename_advancements(cx: &mut Cx, rename: impl Fn(&str) -> Option<String>) {
    cx.each(Ty::Advancements, |advancements| {
        if let Tag::Compound(entries) = advancements {
            let old = std::mem::take(entries);
            *entries = old.into_iter().map(|(id, value)| (rename(&id).unwrap_or(id), value)).collect();
        }
    });
}

pub fn remove_block_entities(cx: &mut Cx, ids: &[&str]) {
    let input = cx.input();
    let dropped = |block_entity: &Tag| typed(input, Ty::BlockEntity, block_entity) && ids.iter().any(|id| has_id(block_entity, id));
    cx.each(Ty::ItemStack, |stack| {
        if let Some(components) = get_mut(stack, "components")
            && get(components, "minecraft:block_entity_data").is_some_and(dropped)
        {
            remove(components, "minecraft:block_entity_data");
        }
    });
    cx.entity("minecraft:falling_block", |entity| {
        if get(entity, "TileEntityData").is_some_and(dropped) {
            remove(entity, "TileEntityData");
        }
    });
    cx.each(Ty::Structure, |structure| {
        if let Some(Tag::List(blocks)) = get_mut(structure, "blocks") {
            for block in blocks {
                if get(block, "nbt").is_some_and(dropped) {
                    remove(block, "nbt");
                }
            }
        }
    });
    cx.each(Ty::Chunk, |chunk| {
        if let Some(Tag::List(block_entities)) = get_mut(chunk, "block_entities") {
            block_entities.retain(|block_entity| !dropped(block_entity));
        }
    });
}

pub fn remove_feature_flags(cx: &mut Cx, flags: &[&str]) {
    cx.each(Ty::LightweightLevel, |level| {
        let mut removed = list_of(get(level, "removed_features"));
        if let Some(Tag::List(enabled)) = get_mut(level, "enabled_features") {
            enabled.retain(|feature| match text(Some(feature)) {
                Some(id) if flags.contains(&id) => {
                    removed.push(string(id));
                    false
                }
                _ => true,
            });
        }
        if !removed.is_empty() {
            set(level, "removed_features", Tag::List(removed));
        }
    });
}

pub fn namespaced_renamer(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |id| {
        let id = crate::id::namespaced(id);
        pairs.iter().find(|(old, _)| *old == id).map(|(_, new)| (*new).to_owned())
    }
}

pub fn rename_entity(cx: &mut Cx, old: &str, new: &'static str) {
    cx.each(Ty::Entity, |entity| {
        if has_id(entity, old) {
            set(entity, "id", string(new));
        }
    });
    cx.rename(Ty::EntityName, |name| (name == old).then_some(new));
}

pub fn field_shape<'s>(schema: &'s crate::layout::Schema, shape: &'s crate::layout::Shape, name: &str) -> Option<&'s crate::layout::Shape> {
    match shape {
        crate::layout::Shape::Ref(ty) => field_shape(schema, schema.ty(*ty), name),
        crate::layout::Shape::Fields(fields) => fields.iter().find(|field| field.name == name).map(|field| &*field.shape),
        crate::layout::Shape::And(parts) => parts.iter().find_map(|part| field_shape(schema, part, name)),
        _ => None,
    }
}

pub fn typed_value<'t>(schema: &crate::layout::Schema, shape: &crate::layout::Shape, tag: &'t Tag, name: &str) -> Option<&'t Tag> {
    let value = get(tag, name)?;
    let field = field_shape(schema, shape, name)?;
    crate::read::reads(schema, field, value).then_some(value)
}

pub fn fix_component_ids(components: &mut Tag, change: &dyn Fn(&str) -> Vec<String>, rename_values: bool) {
    if let Some(display) = get_mut(components, "minecraft:tooltip_display")
        && let Some(hidden) = get_mut(display, "hidden_components")
        && let Some(ids) = stream(hidden)
    {
        let mut out = Vec::new();
        for id in ids {
            match text(Some(&id)) {
                Some(name) => out.extend(change(&namespaced(name)).into_iter().map(Tag::String)),
                None => out.push(id),
            }
        }
        *hidden = Tag::List(out);
    }
    let Tag::Compound(fields) = components else { return };
    let mut rebuilt = Compound::new();
    for (key, value) in std::mem::take(fields) {
        if let Some(id) = key.strip_prefix('!') {
            for new in change(&namespaced(id)) {
                rebuilt.insert(format!("!{new}"), value.clone());
            }
        } else if rename_values {
            for new in change(&namespaced(&key)) {
                rebuilt.insert(new, value.clone());
            }
        } else {
            rebuilt.insert(key, value);
        }
    }
    *fields = rebuilt;
}

pub fn renaming(old: &'static str, new: &'static str) -> impl Fn(&str) -> Vec<String> {
    move |id| vec![if id == old { new.to_owned() } else { id.to_owned() }]
}

pub fn fix_component(cx: &mut Cx, old: &'static str, new: &'static str, fix: impl Fn(Tag) -> Option<Tag>) {
    cx.each(Ty::DataComponents, |components| {
        fix_component_ids(components, &renaming(old, new), false);
        if let Some(component) = remove(components, old)
            && let Some(fixed) = fix(component)
        {
            set(components, new, fixed);
        }
    });
}
