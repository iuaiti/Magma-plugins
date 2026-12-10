use calcite_nbt::{Compound, Tag};

use crate::fix::FixFn;
use crate::gson::rewrite_from_lenient;
use crate::layout::Ty;
use crate::raw::{raw_mut, restore};
use crate::read::{reread, typed};
use crate::tables::{ITEM_IDS, ITEM_POTIONS, SPAWN_EGG_ENTITIES};
use crate::tag::{boolean, compound, get, get_mut, is_number, number_bool, number_byte, number_float, number_int, remove, set, stream, string, text};

const DIRECTIONS: [[i32; 3]; 4] = [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]];

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((1000, |cx| {
        cx.each(Ty::Entity, drop_chances);
        cx.each(Ty::EntityEquipment, equipment);
    }));
    out.push((1010, |cx| cx.entity("Villager", |villager| set(villager, "CanPickUpLoot", boolean(true)))));
    out.push((1020, |cx| {
        cx.each(Ty::ItemStack, |stack| {
            if let Some(id) = get_mut(stack, "id")
                && is_number(id)
            {
                *id = string(indexed(ITEM_IDS, number_int(Some(id), 0)).unwrap_or("minecraft:air"));
            }
        });
    }));
    out.push((1020, |cx| cx.items("minecraft:potion", potion)));
    out.push((1050, |cx| {
        let input = cx.input();
        cx.items("minecraft:spawn_egg", |stack| {
            let damage = number_int(get(stack, "Damage"), 0) as i16;
            if let Some(name) = indexed(SPAWN_EGG_ENTITIES, i32::from(damage) & 0xFF) {
                let old = get(stack, "tag").and_then(|tag| get(tag, "EntityTag")).and_then(|entity| text(get(entity, "id")));
                if old != Some(name) {
                    spawn_egg_entity(input, stack, name);
                }
            }
            if damage != 0 {
                set(stack, "Damage", Tag::Short(0));
            }
        });
    }));
    out.push((1060, |cx| {
        let output = cx.output();
        cx.each(Ty::UntaggedSpawner, |spawner| {
            let mut fixed = spawner.clone();
            spawner_ids(&mut fixed);
            if typed(output, Ty::UntaggedSpawner, &fixed) {
                if let Some(raw) = raw_mut(&mut fixed) {
                    spawner_ids(raw);
                }
                *spawner = fixed;
                reread(output, Ty::UntaggedSpawner, spawner);
            }
        });
    }));
    out.push((1070, |cx| {
        let output = cx.output();
        cx.entity("Minecart", |cart| {
            let name = match number_int(get(cart, "Type"), 0) {
                1 => "MinecartChest",
                2 => "MinecartFurnace",
                _ => "MinecartRideable",
            };
            set(cart, "id", string(name));
            remove(cart, "Type");
            reread(output, Ty::Entity, cart);
        });
    }));
    out.push((1080, |cx| {
        cx.each(Ty::Entity, |entity| {
            if let Some(uuid) = text(get(entity, "UUID")).and_then(calcite_java::uuid::uuid_from_string) {
                remove(entity, "UUID");
                set(entity, "UUIDMost", Tag::Long((uuid >> 64) as i64));
                set(entity, "UUIDLeast", Tag::Long(uuid as i64));
            }
        });
    }));
    out.push((1090, |cx| cx.each(Ty::Entity, health)));
    out.push((1100, |cx| {
        let input = cx.input();
        cx.entity("EntityHorse", |horse| {
            let saddled = get(horse, "SaddleItem").is_some_and(|saddle| typed(input, Ty::ItemStack, saddle));
            if !saddled && number_bool(get(horse, "Saddle"), false) {
                set(horse, "SaddleItem", compound([("id", string("minecraft:saddle")), ("Count", Tag::Byte(1)), ("Damage", Tag::Short(0))]));
                remove(horse, "Saddle");
            }
        });
    }));
    out.push((1110, |cx| {
        cx.entity("Painting", |painting| facing(painting, false));
        cx.entity("ItemFrame", |frame| facing(frame, true));
    }));
    out.push((1130, |cx| {
        cx.each(Ty::Entity, |entity| {
            for (field, size) in [("HandDropChances", 2), ("ArmorDropChances", 4)] {
                if zero_list(get(entity, field), size) {
                    remove(entity, field);
                }
            }
        });
    }));
    out.push((1350, |cx| {
        let input = cx.input();
        cx.each(Ty::EntityTree, |tree| {
            let Some(vehicle) = get(tree, "Riding").filter(|vehicle| typed(input, Ty::EntityTree, vehicle)).cloned() else { return };
            let mut rider = std::mem::replace(tree, Tag::Byte(0));
            restore(&mut rider, "Riding");
            *tree = on_top(vehicle, rider);
        });
        let output = cx.output();
        cx.each(Ty::Player, |player| reread(output, Ty::Player, player));
    }));
    out.push((1430, |cx| {
        cx.each(Ty::Entity, |entity| {
            if text(get(entity, "id")) == Some("TippedArrow") {
                set(entity, "id", string("Arrow"));
            }
        });
        cx.rename(Ty::EntityName, |name| (name == "TippedArrow").then_some("Arrow"));
    }));
    out.push((1470, |cx| {
        cx.entity("ArmorStand", |stand| {
            if number_bool(get(stand, "Silent"), false) && !number_bool(get(stand, "Marker"), false) {
                remove(stand, "Silent");
            }
        });
    }));
    out.push((1650, |cx| {
        cx.block_entity("Sign", |sign| {
            for line in ["Text1", "Text2", "Text3", "Text4"] {
                if let Some(Tag::String(text)) = get_mut(sign, line) {
                    *text = rewrite_from_lenient(text);
                }
            }
        });
    }));
    out.push((1650, |cx| {
        cx.items("minecraft:written_book", |book| {
            if let Some(Tag::List(pages)) = get_mut(book, "tag").and_then(|tag| get_mut(tag, "pages"))
                && pages.iter().all(|page| matches!(page, Tag::String(_)))
            {
                for page in pages {
                    if let Tag::String(text) = page {
                        *text = rewrite_from_lenient(text);
                    }
                }
            }
        });
    }));
}

fn indexed(table: &[(i32, &'static str)], key: i32) -> Option<&'static str> {
    table.iter().find(|(index, _)| *index == key).map(|(_, name)| *name)
}

fn empty() -> Tag {
    Tag::Compound(Compound::new())
}

fn drop_chances(entity: &mut Tag) {
    let Some(chances) = remove(entity, "DropChances").as_ref().and_then(stream) else { return };
    let mut chances = chances.iter().map(|chance| number_float(Some(chance), 0.0)).chain(std::iter::repeat(0.0));
    let mut next = || Tag::Float(chances.next().unwrap_or(0.0));
    let hand = next();
    if get(entity, "HandDropChances").is_none() {
        set(entity, "HandDropChances", Tag::List(vec![hand, Tag::Float(0.0)]));
    }
    if get(entity, "ArmorDropChances").is_none() {
        let armor = (0..4).map(|_| next()).collect();
        set(entity, "ArmorDropChances", Tag::List(armor));
    }
}

fn equipment(entity: &mut Tag) {
    let Some(Tag::List(items)) = get(entity, "Equipment").cloned() else { return };
    if let Some(hand) = items.first() {
        set(entity, "HandItems", Tag::List(vec![hand.clone(), empty()]));
    }
    if items.len() > 1 {
        let mut armor = vec![empty(), empty(), empty(), empty()];
        for (slot, item) in armor.iter_mut().zip(items.iter().skip(1)) {
            *slot = item.clone();
        }
        set(entity, "ArmorItems", Tag::List(armor));
    }
    restore(entity, "Equipment");
}

fn potion(stack: &mut Tag) {
    let damage = number_int(get(stack, "Damage"), 0) as i16;
    let Some(item_tag @ Tag::Compound(_)) = get_mut(stack, "tag") else { return };
    let mut splash = false;
    if text(get(item_tag, "Potion")).is_none() {
        let name = indexed(ITEM_POTIONS, i32::from(damage) & 127).unwrap_or("minecraft:water");
        set(item_tag, "Potion", string(name));
        splash = i32::from(damage) & 16384 == 16384;
    }
    if splash {
        set(stack, "id", string("minecraft:splash_potion"));
    }
    if damage != 0 {
        set(stack, "Damage", Tag::Short(0));
    }
}

fn spawn_egg_entity(input: &'static crate::layout::Schema, stack: &mut Tag, name: &str) {
    if get(stack, "tag").is_none() {
        set(stack, "tag", empty());
    }
    let Some(item_tag @ Tag::Compound(_)) = get_mut(stack, "tag") else { return };
    let mut entity = get(item_tag, "EntityTag").filter(|entity| typed(input, Ty::EntityTree, entity)).cloned().unwrap_or_else(empty);
    set(&mut entity, "id", string(name));
    reread(input, Ty::EntityTree, &mut entity);
    set(item_tag, "EntityTag", entity);
}

fn spawner_ids(spawner: &mut Tag) {
    if let Some(Tag::String(entity_id)) = get(spawner, "EntityId").cloned() {
        let mut data = get(spawner, "SpawnData").cloned().unwrap_or_else(empty);
        set(&mut data, "id", string(if entity_id.is_empty() { "Pig" } else { &entity_id }));
        set(spawner, "SpawnData", data);
        remove(spawner, "EntityId");
    }
    if let Some(potentials) = get(spawner, "SpawnPotentials").and_then(stream) {
        let potentials = potentials.into_iter().map(|mut potential| {
            if let Some(Tag::String(kind)) = get(&potential, "Type").cloned() {
                let mut data = get(&potential, "Properties").cloned().unwrap_or_else(empty);
                set(&mut data, "id", Tag::String(kind));
                set(&mut potential, "Entity", data);
                remove(&mut potential, "Type");
                remove(&mut potential, "Properties");
            }
            potential
        });
        set(spawner, "SpawnPotentials", Tag::List(potentials.collect()));
    }
}

fn health(entity: &mut Tag) {
    let health = match get(entity, "HealF") {
        Some(old) if is_number(old) => {
            let health = number_float(Some(old), 0.0);
            remove(entity, "HealF");
            health
        }
        _ => match get(entity, "Health") {
            Some(old) if is_number(old) => number_float(Some(old), 0.0),
            _ => return,
        },
    };
    set(entity, "Health", Tag::Float(health));
}

fn facing(entity: &mut Tag, item_frame: bool) {
    if get(entity, "Facing").is_some_and(is_number) {
        return;
    }
    let direction = if get(entity, "Direction").is_some_and(is_number) {
        let direction = i32::from(number_byte(get(entity, "Direction"), 0)) % 4;
        let Some(steps) = usize::try_from(direction).ok().and_then(|index| DIRECTIONS.get(index)) else { return };
        for (axis, step) in ["TileX", "TileY", "TileZ"].into_iter().zip(steps) {
            set(entity, axis, Tag::Int(number_int(get(entity, axis), 0).wrapping_add(*step)));
        }
        remove(entity, "Direction");
        if item_frame && get(entity, "ItemRotation").is_some_and(is_number) {
            set(entity, "ItemRotation", Tag::Byte((i32::from(number_byte(get(entity, "ItemRotation"), 0)) * 2) as i8));
        }
        direction
    } else {
        let direction = i32::from(number_byte(get(entity, "Dir"), 0)) % 4;
        remove(entity, "Dir");
        direction
    };
    set(entity, "Facing", Tag::Byte(direction as i8));
}

fn zero_list(chances: Option<&Tag>, size: usize) -> bool {
    chances.and_then(stream).is_some_and(|chances| chances.len() == size && chances.iter().all(|chance| is_number(chance) && number_float(Some(chance), 1.0) == 0.0))
}

fn on_top(mut root: Tag, rider: Tag) -> Tag {
    let passenger = match get(&root, "Passengers") {
        Some(Tag::List(passengers)) if !passengers.is_empty() => on_top(passengers[0].clone(), rider),
        _ => rider,
    };
    set(&mut root, "Passengers", Tag::List(vec![passenger]));
    root
}
