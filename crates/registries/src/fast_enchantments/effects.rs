use calcite_data::{
    BlastInteraction, Blasting, BlockParticle, BlockReplacement, Disk, DiskTest, EntityEffect, FloatProvider, FluidStateTest, LevelValue, ParticleSpawn, PositionKind, PositionSource,
    SoundHolder, ValueMatch, VelocitySource,
};

use super::json::{Json, boolean, float, float_provider, get, holder_set, id, kind, leak, level_value, list, listed, members, name, number, offset, text};

const BLOCKS: &str = "minecraft:block";

fn summon(effect: &Json) -> EntityEffect {
    let kinds = holder_set(get(effect, "entity").unwrap_or(&Json::Null), "minecraft:entity_type");
    EntityEffect::Summon { kinds, join_team: get(effect, "join_team").and_then(boolean) == Some(true) }
}

pub(super) fn sound_holder(value: &Json) -> Option<SoundHolder> {
    match text(value) {
        Some(registered) => Some(SoundHolder::Registered(name(registered))),
        None => Some(SoundHolder::Direct(name(get(value, "sound_id").and_then(text)?), get(value, "range").map(float))),
    }
}

fn sound(effect: &Json) -> Option<EntityEffect> {
    let sounds: Vec<SoundHolder> = get(effect, "sound").map_or(Vec::new(), listed).into_iter().filter_map(sound_holder).collect();
    Some(EntityEffect::Sound { sounds: leak(sounds), volume: get(effect, "volume").and_then(float_provider)?, pitch: get(effect, "pitch").and_then(float_provider)? })
}

pub fn values(effect: &Json, key: &str) -> LevelValue {
    get(effect, key).map_or(LevelValue::Constant(0.0), level_value)
}

fn mob_effect(effect: &Json) -> EntityEffect {
    EntityEffect::MobEffect {
        effects: holder_set(get(effect, "to_apply").unwrap_or(&Json::Null), "minecraft:mob_effect"),
        min_duration: values(effect, "min_duration"),
        max_duration: values(effect, "max_duration"),
        min_amplifier: values(effect, "min_amplifier"),
        max_amplifier: values(effect, "max_amplifier"),
    }
}

fn set_block_properties(effect: &Json) -> EntityEffect {
    let properties = get(effect, "properties").map_or(&[][..], members).iter().filter_map(|(key, value)| Some((name(key), name(text(value)?))));
    EntityEffect::SetBlockProperties { properties: leak(properties.collect()), offset: offset(effect), game_event: get(effect, "trigger_game_event").and_then(text).map(name) }
}

fn run_function(effect: &Json) -> Option<EntityEffect> {
    get(effect, "function").and_then(text).map(|function| EntityEffect::RunFunction(name(function)))
}

fn damage_entity(effect: &Json) -> Option<EntityEffect> {
    let damage_type = get(effect, "damage_type").and_then(text)?;
    Some(EntityEffect::Damage { damage_type: name(damage_type), min: values(effect, "min_damage"), max: values(effect, "max_damage") })
}

fn position_source(value: &Json) -> PositionSource {
    let kind = match get(value, "type").and_then(text) {
        Some("entity_position") => PositionKind::EntityPosition,
        _ => PositionKind::InBoundingBox,
    };
    let field = |key: &str, default: f32| get(value, key).map_or(default, float);
    PositionSource { kind, offset: field("offset", 0.0), scale: field("scale", 1.0) }
}

fn velocity_source(value: &Json) -> Option<VelocitySource> {
    let base = get(value, "base").map_or(Some(FloatProvider::Constant(0.0)), float_provider)?;
    Some(VelocitySource { movement_scale: get(value, "movement_scale").map_or(0.0, float), base })
}

fn particle(value: &Json) -> &'static str {
    name(&value.to_string())
}

fn particles(effect: &Json) -> Option<EntityEffect> {
    let velocity = |key: &str| get(effect, key).and_then(velocity_source);
    let position = |key: &str| get(effect, key).map(position_source);
    Some(EntityEffect::Particles(ParticleSpawn {
        particle: particle(get(effect, "particle")?),
        horizontal: position("horizontal_position")?,
        vertical: position("vertical_position")?,
        horizontal_velocity: velocity("horizontal_velocity")?,
        vertical_velocity: velocity("vertical_velocity")?,
        speed: get(effect, "speed").map_or(Some(FloatProvider::Constant(0.0)), float_provider)?,
    }))
}

fn ids(value: &Json, key: &str, registry: &str) -> Option<&'static [u32]> {
    let entries = get(value, key).map(listed)?;
    let ids: Option<Vec<u32>> = entries.into_iter().map(|entry| id(registry, text(entry).filter(|entry| !entry.starts_with('#'))?)).collect();
    ids.map(leak)
}

fn block_test(value: &Json) -> Option<DiskTest> {
    let at = offset(value);
    match kind(value)? {
        "minecraft:all_of" => {
            let tests: Option<Vec<DiskTest>> = get(value, "predicates").map_or(&[][..], list).iter().map(block_test).collect();
            Some(DiskTest::All(leak(tests?)))
        }
        "minecraft:matching_block_tag" => Some(DiskTest::BlockTag { offset: at, tag: name(get(value, "tag").and_then(text)?) }),
        "minecraft:matching_blocks" => Some(DiskTest::Blocks { offset: at, blocks: ids(value, "blocks", BLOCKS)? }),
        "minecraft:matching_fluids" => Some(DiskTest::Fluids {
            offset: at,
            fluids: ids(value, "fluids", "minecraft:fluid")?,
            state: get(value, "state").map_or(Some(FluidStateTest::default()), fluid_state_test)?,
        }),
        "minecraft:unobstructed" => Some(DiskTest::Unobstructed { offset: at }),
        _ => None,
    }
}

fn fluid_state_test(value: &Json) -> Option<FluidStateTest> {
    let tests: Option<Vec<(&'static str, ValueMatch)>> = members(value)
        .iter()
        .map(|(property, matcher)| {
            let test = match text(matcher) {
                Some(exact) => ValueMatch::Exact(name(exact)),
                None => {
                    let bound = |key: &str| match get(matcher, key) {
                        None => Some(None),
                        Some(bound) => text(bound).map(|bound| Some(name(bound))),
                    };
                    ValueMatch::Range(bound("min")?, bound("max")?)
                }
            };
            Some((name(property), test))
        })
        .collect();
    Some(FluidStateTest(leak(tests?)))
}

fn simple_disk(effect: &Json) -> Option<Disk> {
    let state = get(effect, "block_state").filter(|state| kind(state).is_none())?;
    let block = get(state, "id").and_then(text).and_then(|block| id(BLOCKS, block))?;
    let properties: Vec<(&'static str, &'static str)> =
        get(state, "properties").map_or(&[][..], members).iter().filter_map(|(key, value)| Some((name(key), name(text(value)?)))).collect();
    let predicate = match get(effect, "predicate") {
        None => None,
        Some(test) => Some(block_test(test)?),
    };
    Some(Disk {
        radius: values(effect, "radius"),
        height: values(effect, "height"),
        offset: offset(effect),
        predicate,
        block,
        properties: leak(properties),
        game_event: get(effect, "trigger_game_event").and_then(text).map(name),
    })
}

fn replacement(effect: &Json) -> Option<BlockReplacement> {
    Some(BlockReplacement {
        offset: offset(effect),
        predicate: get(effect, "predicate").map(|predicate| name(&predicate.to_string())),
        block_state: name(&get(effect, "block_state")?.to_string()),
        game_event: get(effect, "trigger_game_event").and_then(text).map(name),
    })
}

fn disk(effect: &Json) -> Option<EntityEffect> {
    if let Some(disk) = simple_disk(effect) {
        return Some(EntityEffect::Disk(disk));
    }
    Some(EntityEffect::ReplaceDisk { radius: values(effect, "radius"), height: values(effect, "height"), replacement: replacement(effect)? })
}

fn interaction(effect: &Json) -> BlastInteraction {
    match get(effect, "block_interaction").and_then(text) {
        Some("block") => BlastInteraction::Block,
        Some("mob") => BlastInteraction::Mob,
        Some("tnt") => BlastInteraction::Tnt,
        Some("trigger") => BlastInteraction::Trigger,
        _ => BlastInteraction::Keep,
    }
}

fn block_particle(value: &Json) -> Option<BlockParticle> {
    Some(BlockParticle {
        particle: particle(get(value, "particle")?),
        scaling: get(value, "scaling").map_or(1.0, float),
        speed: get(value, "speed").map_or(1.0, float),
        weight: get(value, "weight").and_then(number)? as i32,
    })
}

fn explode(effect: &Json) -> Option<EntityEffect> {
    let flag = |key: &str| get(effect, key).and_then(boolean) == Some(true);
    Some(EntityEffect::Explode(Blasting {
        attribute_to_user: flag("attribute_to_user"),
        damage_type: get(effect, "damage_type").and_then(text).map(name),
        knockback: get(effect, "knockback_multiplier").map(level_value),
        immune_blocks: get(effect, "immune_blocks").map(|blocks| holder_set(blocks, BLOCKS)),
        offset: vector(get(effect, "offset")),
        radius: values(effect, "radius"),
        create_fire: flag("create_fire"),
        interaction: interaction(effect),
        small_particle: get(effect, "small_particle").map(particle),
        large_particle: get(effect, "large_particle").map(particle),
        block_particles: leak(get(effect, "block_particles").map_or(&[][..], list).iter().filter_map(block_particle).collect()),
        sound: match get(effect, "sound") {
            Some(sound) => Some(sound_holder(sound)?),
            None => None,
        },
    }))
}

fn vector(value: Option<&Json>) -> [f64; 3] {
    let axes = value.map_or(&[][..], list);
    std::array::from_fn(|axis| axes.get(axis).and_then(number).unwrap_or(0.0))
}

pub fn entity_effects(effect: &Json, out: &mut Vec<EntityEffect>) {
    match kind(effect) {
        Some("minecraft:all_of") => {
            for inner in get(effect, "effects").map_or(&[][..], list) {
                entity_effects(inner, out);
            }
        }
        Some("minecraft:summon_entity") => out.push(summon(effect)),
        Some("minecraft:run_function") => out.extend(run_function(effect)),
        Some("minecraft:set_block_properties") => out.push(set_block_properties(effect)),
        Some("minecraft:play_sound") => out.extend(sound(effect)),
        Some("minecraft:ignite") => out.push(EntityEffect::Ignite(values(effect, "duration"))),
        Some("minecraft:apply_mob_effect") => out.push(mob_effect(effect)),
        Some("minecraft:damage_entity") => out.extend(damage_entity(effect)),
        Some("minecraft:change_item_damage") => out.push(EntityEffect::ItemDamage(values(effect, "amount"))),
        Some("minecraft:spawn_particles") => out.extend(particles(effect)),
        Some("minecraft:replace_disk") => out.extend(disk(effect)),
        Some("minecraft:replace_block") => out.extend(replacement(effect).map(EntityEffect::ReplaceBlock)),
        Some("minecraft:explode") => out.extend(explode(effect)),
        Some("minecraft:apply_exhaustion") => out.push(EntityEffect::Exhaustion(values(effect, "amount"))),
        Some("minecraft:apply_impulse") => out.push(EntityEffect::Impulse {
            direction: vector(get(effect, "direction")),
            scale: vector(get(effect, "coordinate_scale")),
            magnitude: values(effect, "magnitude"),
        }),
        _ => {}
    }
}
