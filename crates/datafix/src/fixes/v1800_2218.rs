use calcite_nbt::{Compound, Tag};

use crate::fix::{Cx, FixFn, has_id};
use crate::fixes::shared::{namespaced_renamer, rename_advancements, rename_blocks, rename_entity, rename_items};
use crate::gson::stable_string;
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::reread;
use crate::tables::{CHUNK_STATUS_RENAMES, DYE_RENAMES};
use crate::tag::{compound, get, get_mut, ints, list_of, number_int, remove, set, stream, string, text, update};

const ILLAGER_BANNER: &str = "\"translate\":\"block.minecraft.illager_banner\"";
const OMINOUS_BANNER: &str = "\"translate\":\"block.minecraft.ominous_banner\"";
const LEVEL_XP_THRESHOLDS: [i32; 5] = [0, 10, 50, 100, 150];

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((18000, |cx| rename_items(cx, namespaced_renamer(DYE_RENAMES))));
    out.push((18020, |cx| {
        rename_blocks(
            cx,
            namespaced_renamer(&[("minecraft:stone_slab", "minecraft:smooth_stone_slab"), ("minecraft:sign", "minecraft:oak_sign"), ("minecraft:wall_sign", "minecraft:oak_wall_sign")]),
        );
    }));
    out.push((18020, |cx| rename_items(cx, namespaced_renamer(&[("minecraft:stone_slab", "minecraft:smooth_stone_slab"), ("minecraft:sign", "minecraft:oak_sign")]))));
    out.push((18030, |cx| cx.each(Ty::ItemStack, item_lore)));
    out.push((19040, |cx| cx.each(Ty::Entity, cat_split)));
    out.push((19050, |cx| {
        chunk_level(cx, |level| {
            if text(get(level, "Status")) == Some("postprocessed") {
                set(level, "Status", string("fullchunk"));
            }
        });
    }));
    out.push((19110, |cx| {
        chunk_level(cx, |level| {
            let status = text(get(level, "Status")).unwrap_or("empty").to_owned();
            let renamed = CHUNK_STATUS_RENAMES.iter().find(|(old, _)| *old == status).map_or("empty", |(_, new)| *new);
            if status != renamed {
                set(level, "Status", string(renamed));
            }
        });
    }));
    out.push((19140, |cx| {
        cx.block_entity("minecraft:chest", |chest| {
            if text(get(chest, "LootTable")) == Some("minecraft:chests/village_blacksmith") {
                set(chest, "LootTable", string("minecraft:chests/village/village_weaponsmith"));
            }
        });
    }));
    out.push((19170, |cx| {
        cx.entity("minecraft:cat", |cat| {
            if number_int(get(cat, "CatType"), 0) == 9 {
                set(cat, "CatType", Tag::Int(10));
            }
        });
    }));
    out.push((19180, |cx| cx.entity("minecraft:villager", villager_data)));
    out.push((19180, |cx| cx.entity("minecraft:zombie_villager", villager_data)));
    out.push((19200, |cx| chunk_level(cx, new_village_starts)));
    out.push((19200, |cx| {
        cx.each(Ty::StructureFeature, |feature| {
            update(feature, "id", |id| if namespaced(text(Some(&id)).unwrap_or("")) == "minecraft:new_village" { string("minecraft:village") } else { id });
        });
    }));
    out.push((19250, |cx| {
        cx.each(Ty::SavedMapIndex, |index| {
            let data = std::mem::replace(index, Tag::Byte(0));
            *index = compound([("data", data)]);
        });
    }));
    out.push((19280, |cx| rename_entity(cx, "minecraft:illager_beast", "minecraft:ravager")));
    out.push((19280, |cx| rename_items(cx, namespaced_renamer(&[("minecraft:illager_beast_spawn_egg", "minecraft:ravager_spawn_egg")]))));
    out.push((19460, |cx| cx.each(Ty::PoiChunk, reorganize_poi)));
    out.push((19480, |cx| {
        let output = cx.output();
        cx.items("minecraft:white_banner", |banner| {
            if let Some(tag) = get_mut(banner, "tag") {
                if let Some(display) = get_mut(tag, "display")
                    && let Some(Tag::String(name)) = get_mut(display, "Name")
                {
                    *name = name.replace(ILLAGER_BANNER, OMINOUS_BANNER);
                }
                reread(output, Ty::ItemStack, banner);
            }
        });
    }));
    out.push((19530, |cx| {
        cx.block_entity("minecraft:banner", |banner| {
            if let Some(Tag::String(name)) = get_mut(banner, "CustomName") {
                *name = name.replace(ILLAGER_BANNER, OMINOUS_BANNER);
            }
        });
    }));
    out.push((19550, |cx| cx.entity("minecraft:villager", rebuild_villager_level_and_xp)));
    out.push((19550, |cx| {
        cx.entity("minecraft:zombie_villager", |zombie| {
            if !get(zombie, "Xp").is_some_and(crate::tag::is_number) {
                let level = get(zombie, "VillagerData").map_or(1, |data| number_int(get(data, "level"), 1));
                set(zombie, "Xp", Tag::Int(min_xp_for_level(level)));
            }
        });
    }));
    out.push((19610, |cx| {
        chunk_level(cx, |level| {
            remove(level, "isLightOn");
        });
    }));
    out.push((19630, |cx| {
        cx.entity("minecraft:villager", |villager| {
            update(villager, "Gossips", |gossips| Tag::List(list_of(Some(&gossips)).into_iter().filter(|gossip| text(get(gossip, "Type")) != Some("golem")).collect()));
        });
    }));
    out.push((21000, |cx| cx.rename(Ty::Recipe, |id| (namespaced(id) == "minecraft:sugar").then_some("minecraft:sugar_from_sugar_cane"))));
    out.push((21000, |cx| {
        rename_advancements(cx, |id| (namespaced(id) == "minecraft:recipes/misc/sugar").then(|| "minecraft:recipes/misc/sugar_from_sugar_cane".to_owned()));
    }));
    out.push((22020, |cx| chunk_level(cx, quarter_biomes)));
    out.push((22090, |cx| rename_items(cx, namespaced_renamer(&[("minecraft:bee_hive", "minecraft:beehive")]))));
    out.push((22090, |cx| {
        cx.each(Ty::PoiChunk, |poi| {
            poi_records(poi, |record| {
                if let Some(Tag::String(kind)) = get_mut(record, "type")
                    && namespaced(kind) == "minecraft:bee_hive"
                {
                    *kind = "minecraft:beehive".to_owned();
                }
            });
        });
    }));
    out.push((22090, |cx| rename_blocks(cx, namespaced_renamer(&[("minecraft:bee_hive", "minecraft:beehive")]))));
    out.push((22110, |cx| {
        cx.each(Ty::StructureFeature, |feature| {
            update(feature, "references", |references| {
                let count = match &references {
                    value if crate::tag::is_number(value) => number_int(Some(value), 0),
                    _ => 0,
                };
                Tag::Int(if count > 0 { count } else { 1 })
            });
        });
    }));
    out.push((22180, |cx| {
        cx.each(Ty::PoiChunk, |poi| {
            if let Some(Tag::Compound(sections)) = get_mut(poi, "Sections") {
                sections.values_mut().for_each(|section| {
                    remove(section, "Valid");
                });
            }
        });
    }));
}

fn text_component_json(text: &str) -> String {
    stable_string(&compound([("text", string(text))]))
}

fn item_lore(stack: &mut Tag) {
    let lore = get_mut(stack, "tag").and_then(|tag| get_mut(tag, "display")).and_then(|display| get_mut(display, "Lore"));
    if let Some(Tag::List(lines)) = lore
        && lines.iter().all(|line| matches!(line, Tag::String(_)))
    {
        for line in lines {
            if let Tag::String(text) = line {
                *text = text_component_json(text);
            }
        }
    }
}

fn cat_split(entity: &mut Tag) {
    if !has_id(entity, "minecraft:ocelot") {
        return;
    }
    let kind = number_int(get(entity, "CatType"), 0);
    if kind == 0 {
        let owned = [get(entity, "Owner"), get(entity, "OwnerUUID")].into_iter().any(|owner| text(owner).is_some_and(|owner| !owner.is_empty()));
        if owned {
            set(entity, "Trusting", Tag::Byte(1));
        }
    } else if kind > 0 && kind < 4 {
        set(entity, "CatType", Tag::Int(kind));
        let owner = text(get(entity, "OwnerUUID")).unwrap_or("").to_owned();
        set(entity, "OwnerUUID", string(&owner));
        set(entity, "id", string("minecraft:cat"));
    }
}

fn chunk_level(cx: &mut Cx, mut f: impl FnMut(&mut Tag)) {
    cx.each(Ty::Chunk, |chunk| {
        if let Some(level) = get_mut(chunk, "Level") {
            f(level);
        }
    });
}

fn villager_data(villager: &mut Tag) {
    let profession = number_int(get(villager, "Profession"), 0);
    let career = number_int(get(villager, "Career"), 0);
    let level = get(villager, "CareerLevel").cloned().unwrap_or(Tag::Int(1));
    for key in ["Profession", "Career", "CareerLevel"] {
        remove(villager, key);
    }
    let data = compound([("type", string("minecraft:plains")), ("profession", string(profession_id(profession, career))), ("level", level)]);
    set(villager, "VillagerData", data);
}

fn profession_id(profession: i32, career: i32) -> &'static str {
    match (profession, career) {
        (0, 2) => "minecraft:fisherman",
        (0, 3) => "minecraft:shepherd",
        (0, 4) => "minecraft:fletcher",
        (0, _) => "minecraft:farmer",
        (1, 2) => "minecraft:cartographer",
        (1, _) => "minecraft:librarian",
        (2, _) => "minecraft:cleric",
        (3, 2) => "minecraft:weaponsmith",
        (3, 3) => "minecraft:toolsmith",
        (3, _) => "minecraft:armorer",
        (4, 2) => "minecraft:leatherworker",
        (4, _) => "minecraft:butcher",
        (5, _) => "minecraft:nitwit",
        _ => "minecraft:none",
    }
}

fn new_village_starts(level: &mut Tag) {
    let Some(structures) = get_mut(level, "Structures") else { return };
    if let Some(Tag::Compound(starts)) = get_mut(structures, "Starts") {
        let old = std::mem::take(starts);
        *starts = old.into_iter().filter(|(name, _)| name != "Village").map(|(name, start)| (if name == "New_Village" { "Village".to_owned() } else { name }, start)).collect();
    }
    if let Some(references) = get_mut(structures, "References") {
        remove(references, "New_Village");
        remove(references, "Village");
    }
}

fn reorganize_poi(poi: &mut Tag) {
    let mut sections = Compound::new();
    for index in 0..16 {
        let key = index.to_string();
        if let Some(records) = remove(poi, &key) {
            sections.insert(key, compound([("Records", records)]));
        }
    }
    set(poi, "Sections", Tag::Compound(sections));
}

fn poi_records(poi: &mut Tag, mut f: impl FnMut(&mut Tag)) {
    let Some(Tag::Compound(sections)) = get_mut(poi, "Sections") else { return };
    for section in sections.values_mut() {
        update(section, "Records", |records| match stream(&records) {
            Some(mut items) => {
                items.iter_mut().for_each(&mut f);
                Tag::List(items)
            }
            None => records,
        });
    }
}

fn min_xp_for_level(level: i32) -> i32 {
    LEVEL_XP_THRESHOLDS[(level - 1).clamp(0, LEVEL_XP_THRESHOLDS.len() as i32 - 1) as usize]
}

fn rebuild_villager_level_and_xp(villager: &mut Tag) {
    let mut level = get(villager, "VillagerData").map_or(0, |data| number_int(get(data, "level"), 0));
    if level == 0 || level == 1 {
        let offers = get(villager, "Offers").and_then(|offers| get(offers, "Recipes")).and_then(stream).map_or(0, |recipes| recipes.len() as i32);
        level = (offers / 2).clamp(1, 5);
        if level > 1
            && let Some(data) = get_mut(villager, "VillagerData")
        {
            set(data, "level", Tag::Int(level));
        }
    }
    if !get(villager, "Xp").is_some_and(crate::tag::is_number) {
        set(villager, "Xp", Tag::Int(min_xp_for_level(level)));
    }
}

fn quarter_biomes(level: &mut Tag) {
    let Some(biomes) = get(level, "Biomes") else { return };
    let old = ints(Some(biomes));
    if old.len() != 256 {
        return;
    }
    let mut new = vec![0; 1024];
    for z in 0..4 {
        for x in 0..4 {
            let old_x = (x << 2) + 2;
            let old_z = (z << 2) + 2;
            new[z << 2 | x] = old[old_z << 4 | old_x];
        }
    }
    for slice in 1..64 {
        new.copy_within(0..16, slice * 16);
    }
    set(level, "Biomes", Tag::IntArray(new));
}
