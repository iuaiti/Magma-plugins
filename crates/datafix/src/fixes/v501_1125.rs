use calcite_nbt::Tag;

use crate::fix::FixFn;
use crate::fixes::shared::rename_items;
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::{reread, typed};
use crate::tables::{BLOCK_ENTITY_IDS, ENTITY_IDS, Lookup, SHULKER_BOX_COLORS};
use crate::tag::{compound, get, get_mut, ints, is_number, list_of, number_bool, number_int, remove, set, string, text};

static BLOCK_ENTITY_RENAMES: Lookup = Lookup::new(BLOCK_ENTITY_IDS);
static ENTITY_RENAMES: Lookup = Lookup::new(ENTITY_IDS);

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((5020, |cx| rename_items(cx, |id| (namespaced(id) == "minecraft:cooked_fished").then(|| "minecraft:cooked_fish".to_owned()))));
    out.push((5020, |cx| {
        cx.entity("Zombie", |zombie| {
            if !number_bool(get(zombie, "IsVillager"), false) {
                return;
            }
            if get(zombie, "ZombieType").is_none() {
                let profession = number_int(get(zombie, "VillagerProfession"), 0);
                let profession = if (0..=4).contains(&profession) { profession } else { -1 };
                set(zombie, "ZombieType", Tag::Int(profession + 1));
            }
            remove(zombie, "IsVillager");
        });
    }));
    out.push((7000, |cx| {
        cx.entity("Guardian", |guardian| {
            if number_bool(get(guardian, "Elder"), false) {
                set(guardian, "id", string("ElderGuardian"));
            }
        });
    }));
    out.push((7010, |cx| {
        cx.entity("Skeleton", |skeleton| match number_int(get(skeleton, "SkeletonType"), 0) {
            1 => set(skeleton, "id", string("WitherSkeleton")),
            2 => set(skeleton, "id", string("Stray")),
            _ => {}
        });
    }));
    out.push((7020, |cx| {
        let output = cx.output();
        cx.entity("Zombie", |zombie| {
            let kind = number_int(get(zombie, "ZombieType"), 0);
            remove(zombie, "ZombieType");
            match kind {
                1..=5 => {
                    set(zombie, "id", string("ZombieVillager"));
                    set(zombie, "Profession", Tag::Int(kind - 1));
                    reread(output, Ty::Entity, zombie);
                }
                6 => set(zombie, "id", string("Husk")),
                _ => {}
            }
        });
    }));
    out.push((7030, |cx| {
        let output = cx.output();
        cx.entity("EntityHorse", |horse| {
            let name = match number_int(get(horse, "Type"), 0) {
                1 => "Donkey",
                2 => "Mule",
                3 => "ZombieHorse",
                4 => "SkeletonHorse",
                _ => "Horse",
            };
            set(horse, "id", string(name));
            remove(horse, "Type");
            reread(output, Ty::Entity, horse);
        });
    }));
    out.push((7040, |cx| rename_id(cx, Ty::BlockEntity, &BLOCK_ENTITY_RENAMES)));
    out.push((7050, |cx| rename_id(cx, Ty::Entity, &ENTITY_RENAMES)));
    out.push((8040, |cx| {
        let input = cx.input();
        cx.items("minecraft:banner", |banner| {
            let base = get(banner, "tag")
                .and_then(|tag| get(tag, "BlockEntityTag"))
                .filter(|block_entity| typed(input, Ty::BlockEntity, block_entity))
                .and_then(|block_entity| get(block_entity, "Base"))
                .filter(|base| is_number(base));
            let Some(base) = base else { return };
            let damage = (number_int(Some(base), 0) & 15) as i16;
            set(banner, "Damage", Tag::Short(damage));
            let pick_marker = compound([("Lore", Tag::List(vec![string("(+NBT")]))]);
            let Some(tag) = get_mut(banner, "tag") else { return };
            if get(tag, "display") == Some(&pick_marker) {
                return;
            }
            if let Some(block_entity) = get_mut(tag, "BlockEntityTag") {
                remove(block_entity, "Base");
            }
        });
    }));
    out.push((8060, |cx| {
        cx.each(Ty::ItemStack, |stack| {
            let potion = matches!(text(get(stack, "id")), Some("minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion" | "minecraft:tipped_arrow"));
            if !potion {
                return;
            }
            if get(stack, "tag").is_none() {
                set(stack, "tag", compound([]));
            }
            if let Some(item_tag @ Tag::Compound(_)) = get_mut(stack, "tag")
                && text(get(item_tag, "Potion")).is_none()
            {
                set(item_tag, "Potion", string("minecraft:water"));
            }
        });
    }));
    out.push((8081, |cx| {
        cx.entity("minecraft:shulker", |shulker| {
            if get(shulker, "Color").is_none() {
                set(shulker, "Color", Tag::Byte(10));
            }
        });
    }));
    out.push((8130, |cx| {
        let input = cx.input();
        cx.items("minecraft:shulker_box", |stack| {
            let Some(block_entity) = get_mut(stack, "tag")
                .and_then(|tag| get_mut(tag, "BlockEntityTag"))
                .filter(|block_entity| typed(input, Ty::BlockEntity, block_entity))
            else {
                return;
            };
            let Some(color) = remove(block_entity, "Color") else { return };
            let color = number_int(Some(&color), 0);
            if let Some(name) = usize::try_from(color % 16).ok().and_then(|index| SHULKER_BOX_COLORS.get(index)) {
                set(stack, "id", string(name));
            }
        });
    }));
    out.push((8130, |cx| {
        cx.block_entity("minecraft:shulker_box", |shulker_box| {
            remove(shulker_box, "Color");
        });
    }));
    out.push((8200, |cx| rename_items(cx, |id| (namespaced(id) == "minecraft:totem").then(|| "minecraft:totem_of_undying".to_owned()))));
    out.push((10220, |cx| {
        let output = cx.output();
        cx.each(Ty::Player, |player| reread(output, Ty::Player, player));
    }));
    out.push((11250, |cx| {
        let output = cx.output();
        cx.each(Ty::Chunk, |chunk| inject_beds(output, chunk));
    }));
    out.push((11250, |cx| {
        cx.items("minecraft:bed", |bed| {
            if number_int(get(bed, "Damage"), 0) == 0 {
                set(bed, "Damage", Tag::Short(14));
            }
        });
    }));
}

fn rename_id(cx: &mut crate::fix::Cx, ty: Ty, renames: &'static Lookup) {
    cx.each(ty, |record| {
        if let Some(Tag::String(id)) = get_mut(record, "id")
            && let Some(new) = renames.get(id)
        {
            *id = new.to_owned();
        }
    });
}

fn inject_beds(output: &'static crate::layout::Schema, chunk: &mut Tag) {
    let Some(level) = get_mut(chunk, "Level") else { return };
    let chunk_x = number_int(get(level, "xPos"), 0) << 4;
    let chunk_z = number_int(get(level, "zPos"), 0) << 4;
    let mut beds = Vec::new();
    for section in list_of(get(level, "Sections")) {
        let section_y = number_int(get(&section, "Y"), 0) << 4;
        for (index, block) in ints(get(&section, "Blocks")).into_iter().enumerate() {
            if (block & 0xFF) << 4 != 416 {
                continue;
            }
            let index = index as i32;
            let mut bed = compound([
                ("id", string("minecraft:bed")),
                ("x", Tag::Int((index & 15).wrapping_add(chunk_x))),
                ("y", Tag::Int((index >> 8 & 15).wrapping_add(section_y))),
                ("z", Tag::Int((index >> 4 & 15).wrapping_add(chunk_z))),
                ("color", Tag::Short(14)),
            ]);
            reread(output, Ty::BlockEntity, &mut bed);
            beds.push(bed);
        }
    }
    if beds.is_empty() {
        return;
    }
    if get(level, "TileEntities").is_none() {
        set(level, "TileEntities", Tag::List(Vec::new()));
    }
    if let Some(Tag::List(block_entities)) = get_mut(level, "TileEntities") {
        block_entities.extend(beds);
    }
}
