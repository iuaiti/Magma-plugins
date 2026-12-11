use calcite_ai::{
    AvoidEntityGoal, BlazeAttackGoal, EatBlockGoal, FloatGoal, LookAtPlayerGoal, MeleeAttackGoal,
    PanicGoal, RandomLookAroundGoal, RandomStrollGoal, SwellGoal, Threats,
};
use calcite_data::entity_data_ids::{
    CREEPER_DATA_IS_IGNITED, CREEPER_DATA_IS_POWERED, ENDERMAN_DATA_CREEPY,
    ENDERMAN_DATA_STARED_AT, VILLAGER_DATA_VILLAGER_DATA,
};
use calcite_data::{BlockState, Direction};
use calcite_protocol::play::EntityValue;

use super::fauna::{Fauna, anger, cat, fox, pet, wolf};
use super::golem::{Golem, iron, shulker};
use super::hostile::{Hostile, creeper, enderman};
use super::navigation::{LevelView, Soaking, Walker};
use super::villager::VillagerData;
use super::{MobKind, MobState, living, mob_mut, sheep, state};
use crate::game::entities::entity::Entity;
use crate::plugin::bridge::{BuiltinAiGoalWire, MobDataWire};
use crate::world::World;

const PROFESSIONS: [&str; 15] = [
    "minecraft:none",
    "minecraft:armorer",
    "minecraft:butcher",
    "minecraft:cartographer",
    "minecraft:cleric",
    "minecraft:farmer",
    "minecraft:fisherman",
    "minecraft:fletcher",
    "minecraft:leatherworker",
    "minecraft:librarian",
    "minecraft:mason",
    "minecraft:nitwit",
    "minecraft:shepherd",
    "minecraft:toolsmith",
    "minecraft:weaponsmith",
];

fn direction_from_u8(face: u8) -> Direction {
    match face {
        0 => Direction::Down,
        1 => Direction::Up,
        2 => Direction::North,
        3 => Direction::South,
        4 => Direction::West,
        _ => Direction::East,
    }
}

fn direction_to_u8(face: Direction) -> u8 {
    match face {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

fn profession_id_to_u8(prof_id: i32) -> u8 {
    let Some(name) = calcite_data::registry("minecraft:villager_profession")
        .and_then(|r| r.name_of(prof_id as usize))
    else {
        return 0;
    };
    PROFESSIONS
        .iter()
        .position(|&p| p == name)
        .and_then(|idx| u8::try_from(idx).ok())
        .unwrap_or(0)
}

fn u8_to_profession_id(code: u8) -> Option<i32> {
    let name = *PROFESSIONS.get(usize::from(code))?;
    calcite_data::registry("minecraft:villager_profession")
        .and_then(|r| r.id_of(name))
        .map(|id| id as i32)
}

pub(in crate::game) fn living_health(entity: &Entity) -> f32 {
    living::health(&entity.data)
}

pub(in crate::game) fn set_living_health(entity: &mut Entity, health: f32) {
    let Entity { data, behavior, .. } = entity;
    if let Some(mob) = state_mut_from_behavior(behavior) {
        living::set_health(data, &mob.living, health);
    }
}

pub(in crate::game) fn living_no_ai(entity: &Entity) -> bool {
    living::no_ai(&entity.data)
}

pub(in crate::game) fn set_living_no_ai(entity: &mut Entity, disabled: bool) {
    living::set_no_ai(&mut entity.data, disabled);
}

pub(in crate::game) fn mob_age(mob: &MobState) -> i32 {
    mob.kind.ageable().map_or(0, |a| a.age)
}

pub(in crate::game) fn set_mob_age(entity: &mut Entity, age: i32) {
    let Entity { data, behavior, .. } = entity;
    if let Some(mob) = state_mut_from_behavior(behavior)
        && let Some(ageable) = mob.kind.ageable_mut()
    {
        ageable.set_age(data, age);
    }
}

fn state_mut_from_behavior(
    behavior: &mut crate::game::entities::Behavior,
) -> Option<&mut MobState> {
    match behavior {
        crate::game::entities::Behavior::Mob(mob) => Some(mob),
        _ => None,
    }
}

pub(in crate::game) fn read_mob_data(entity: &Entity, game_time: i64) -> MobDataWire {
    let Some(mob) = state(entity) else {
        return MobDataWire::Generic;
    };
    let data = &entity.data;
    match &mob.kind {
        MobKind::Sheep(_) => MobDataWire::Sheep {
            color: u8::try_from(sheep::color(data)).unwrap_or(0),
            is_sheared: sheep::sheared(data),
        },
        MobKind::Fauna(Fauna::Wolf(_)) => MobDataWire::Wolf {
            is_tamed: pet::is_tame(data),
            owner: pet::owner(data),
            is_sitting: pet::in_sitting_pose(data),
            collar_color: u8::try_from(wolf::collar_color(data)).unwrap_or(14),
            is_angry: wolf::angry(data, game_time),
            is_begging: data.boolean(calcite_data::entity_data_ids::WOLF_DATA_INTERESTED_ID),
        },
        MobKind::Fauna(Fauna::Cat(_)) => MobDataWire::Cat {
            is_tamed: pet::is_tame(data),
            owner: pet::owner(data),
            is_sitting: pet::in_sitting_pose(data),
            collar_color: u8::try_from(cat::collar_color(data)).unwrap_or(14),
        },
        MobKind::Fauna(Fauna::Fox(_)) => MobDataWire::Fox {
            is_sitting: fox::has(data, calcite_ai::FOX_SITTING),
            is_sleeping: fox::has(data, calcite_ai::FOX_SLEEPING),
            is_crouching: fox::has(data, calcite_ai::FOX_CROUCHING),
        },
        MobKind::Villager(villager) => {
            let vd = VillagerData::of(data, VILLAGER_DATA_VILLAGER_DATA);
            MobDataWire::Villager {
                profession: profession_id_to_u8(vd.profession),
                level: u8::try_from(vd.level.clamp(0, 255)).unwrap_or(1),
                experience: u32::try_from(villager.xp.max(0)).unwrap_or(0),
            }
        }
        MobKind::Hostile(Hostile::Creeper(creeper)) => MobDataWire::Creeper {
            is_powered: data.boolean(CREEPER_DATA_IS_POWERED),
            fuse: creeper.max_swell,
            is_ignited: data.boolean(CREEPER_DATA_IS_IGNITED),
            explosion_radius: u8::try_from(creeper.explosion_radius.clamp(0, 255)).unwrap_or(3),
        },
        MobKind::Hostile(Hostile::Cube(cube)) => MobDataWire::Slime { size: cube.size() },
        MobKind::Hostile(Hostile::Enderman(_)) => MobDataWire::Enderman {
            carried_block_state: enderman::carried(data).map(|s| s.id()),
            is_screaming: data.boolean(ENDERMAN_DATA_CREEPY),
            is_staring: data.boolean(ENDERMAN_DATA_STARED_AT),
        },
        MobKind::Golem(Golem::Iron(_)) => MobDataWire::IronGolem {
            is_player_created: iron::player_created(data),
        },
        MobKind::Golem(Golem::Shulker(_)) => MobDataWire::Shulker {
            attached_face: direction_to_u8(shulker::attach_face(data)),
            peek_amount: u8::try_from(shulker::raw_peek(data).clamp(0, 255)).unwrap_or(0),
            color: shulker::dye(data).and_then(|c| u8::try_from(c).ok()),
        },
        MobKind::Zombie(zombie) => MobDataWire::Zombie {
            is_baby: zombie.baby,
            can_break_doors: zombie.can_break_doors,
        },
        _ => {
            if let Some(ageable) = mob.kind.ageable() {
                let in_love_ticks = mob.kind.animal().map_or(0, |a| a.in_love);
                MobDataWire::Ageable {
                    is_baby: ageable.age < 0,
                    age: ageable.age,
                    in_love_ticks,
                }
            } else {
                MobDataWire::Generic
            }
        }
    }
}

pub(in crate::game) fn write_mob_data(
    entity: &mut Entity,
    wire: MobDataWire,
    game_time: i64,
) -> bool {
    let Entity { data, behavior, .. } = entity;
    let Some(mob) = state_mut_from_behavior(behavior) else {
        return false;
    };
    match (&mut mob.kind, wire) {
        (MobKind::Sheep(_), MobDataWire::Sheep { color, is_sheared }) => {
            sheep::set_color(data, usize::from(color));
            sheep::set_sheared(data, is_sheared);
            true
        }
        (
            MobKind::Fauna(Fauna::Wolf(w)),
            MobDataWire::Wolf {
                is_tamed,
                owner,
                is_sitting,
                collar_color,
                is_angry,
                is_begging,
            },
        ) => {
            wolf::set_tame(data, &mut mob.living, is_tamed);
            pet::set_owner(data, owner);
            pet::set_in_sitting_pose(data, is_sitting);
            w.pet.ordered_to_sit = is_sitting;
            wolf::set_collar_color(data, i32::from(collar_color));
            let end = if is_angry {
                game_time.saturating_add(600)
            } else {
                anger::NO_ANGER_END_TIME
            };
            anger::set_end_time(data, wolf::ANGER_SLOT, end);
            data.set(
                calcite_data::entity_data_ids::WOLF_DATA_INTERESTED_ID,
                EntityValue::Bool(is_begging),
            );
            true
        }
        (
            MobKind::Fauna(Fauna::Cat(c)),
            MobDataWire::Cat {
                is_tamed,
                owner,
                is_sitting,
                collar_color,
            },
        ) => {
            pet::set_tame_flag(data, is_tamed);
            pet::set_owner(data, owner);
            pet::set_in_sitting_pose(data, is_sitting);
            c.pet.ordered_to_sit = is_sitting;
            cat::set_collar_color(data, i32::from(collar_color));
            true
        }
        (
            MobKind::Fauna(Fauna::Fox(_)),
            MobDataWire::Fox {
                is_sitting,
                is_sleeping,
                is_crouching,
            },
        ) => {
            fox::set_flag(data, calcite_ai::FOX_SITTING, is_sitting);
            fox::set_flag(data, calcite_ai::FOX_SLEEPING, is_sleeping);
            fox::set_flag(data, calcite_ai::FOX_CROUCHING, is_crouching);
            true
        }
        (
            MobKind::Villager(v),
            MobDataWire::Villager {
                profession,
                level,
                experience,
            },
        ) => {
            if let Some(prof_id) = u8_to_profession_id(profession) {
                let mut vd = VillagerData::of(data, VILLAGER_DATA_VILLAGER_DATA);
                vd.profession = prof_id;
                vd.level = i32::from(level).max(1);
                vd.store(data, VILLAGER_DATA_VILLAGER_DATA);
                v.xp = i32::try_from(experience).unwrap_or(i32::MAX);
                true
            } else {
                false
            }
        }
        (
            MobKind::Hostile(Hostile::Creeper(c)),
            MobDataWire::Creeper {
                is_powered,
                fuse,
                is_ignited,
                explosion_radius,
            },
        ) => {
            data.set(CREEPER_DATA_IS_POWERED, EntityValue::Bool(is_powered));
            c.max_swell = fuse.max(0);
            data.set(CREEPER_DATA_IS_IGNITED, EntityValue::Bool(is_ignited));
            if is_ignited {
                creeper::ignite(data);
            }
            c.explosion_radius = i32::from(explosion_radius);
            true
        }
        (MobKind::Hostile(Hostile::Cube(cube)), MobDataWire::Slime { size }) => {
            cube.set_size(size, data, &mut mob.living.attributes);
            true
        }
        (
            MobKind::Hostile(Hostile::Enderman(_)),
            MobDataWire::Enderman {
                carried_block_state,
                is_screaming,
                is_staring,
            },
        ) => {
            let block_state = carried_block_state.and_then(BlockState::from_id);
            enderman::set_carried(data, block_state);
            data.set(ENDERMAN_DATA_CREEPY, EntityValue::Bool(is_screaming));
            data.set(ENDERMAN_DATA_STARED_AT, EntityValue::Bool(is_staring));
            true
        }
        (MobKind::Golem(Golem::Iron(_)), MobDataWire::IronGolem { is_player_created }) => {
            iron::set_player_created(data, is_player_created);
            true
        }
        (
            MobKind::Golem(Golem::Shulker(_)),
            MobDataWire::Shulker {
                attached_face,
                peek_amount,
                color,
            },
        ) => {
            shulker::set_attach_face(data, direction_from_u8(attached_face));
            let (slot, val) = shulker::peek_value(i32::from(peek_amount));
            data.set(slot, val);
            shulker::set_color(data, color.unwrap_or(shulker::NO_COLOR));
            true
        }
        (
            MobKind::Zombie(z),
            MobDataWire::Zombie {
                is_baby,
                can_break_doors,
            },
        ) => {
            z.set_baby(data, &mut mob.living, is_baby);
            z.can_break_doors = can_break_doors;
            true
        }
        (
            _,
            MobDataWire::Ageable {
                is_baby,
                age,
                in_love_ticks,
            },
        ) => {
            if let Some(ageable) = mob.kind.ageable_mut() {
                let target_age = if is_baby && age >= 0 { -24_000 } else { age };
                ageable.set_age(data, target_age);
                if let Some(animal) = mob.kind.animal_mut() {
                    animal.in_love = in_love_ticks.max(0);
                }
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

pub(in crate::game) fn add_builtin_goal(mob: &mut MobState, priority: u8, goal: BuiltinAiGoalWire) {
    let p = i32::from(priority);
    let goals = &mut mob.selectors.goals;
    match goal {
        BuiltinAiGoalWire::Swim => goals.add_goal(p, Box::new(FloatGoal::new())),
        BuiltinAiGoalWire::WanderAround(speed) => {
            goals.add_goal(p, Box::new(RandomStrollGoal::new(f64::from(speed))));
        }
        BuiltinAiGoalWire::MeleeAttack(speed) => {
            goals.add_goal(p, Box::new(MeleeAttackGoal::new(f64::from(speed), true)));
        }
        BuiltinAiGoalWire::LookAtPlayer(dist) => {
            goals.add_goal(p, Box::new(LookAtPlayerGoal::new(dist)));
        }
        BuiltinAiGoalWire::LookAround => {
            goals.add_goal(p, Box::new(RandomLookAroundGoal::default()))
        }
        BuiltinAiGoalWire::EscapeDanger(speed) => {
            goals.add_goal(p, Box::new(PanicGoal::new(f64::from(speed))));
        }
        BuiltinAiGoalWire::AvoidEntity(dist) => {
            goals.add_goal(
                p,
                Box::new(AvoidEntityGoal::new(Threats::Players, dist, 1.0, 1.2)),
            );
        }
        BuiltinAiGoalWire::BlazeAttack => goals.add_goal(p, Box::new(BlazeAttackGoal::default())),
        BuiltinAiGoalWire::CreeperIgnite => goals.add_goal(p, Box::new(SwellGoal::default())),
        BuiltinAiGoalWire::EatGrass => goals.add_goal(p, Box::new(EatBlockGoal::default())),
        BuiltinAiGoalWire::ZombieAttack(speed) => {
            goals.add_goal(
                p,
                Box::new(MeleeAttackGoal::zombie(f64::from(speed), false)),
            );
        }
    }
}

pub(in crate::game) fn navigate_to_point(
    entity: &mut Entity,
    world: &World,
    level: usize,
    point: [f64; 3],
    speed: f64,
) -> bool {
    let size = entity.size();
    let walks_on_powder_snow = entity.collider().walks_on_powder_snow;
    let soaking = Soaking::of(&entity.wetness, entity.first_tick);
    let passenger = entity.vehicle.is_some();
    let Entity {
        body,
        behavior,
        random,
        ..
    } = entity;
    let mob = mob_mut(behavior);
    let view = LevelView { world, level };
    let mut cache = world.levels[level].path_types.borrow_mut();
    let MobState {
        living,
        controls,
        navigation,
        ..
    } = mob;
    let mut walker = Walker {
        body,
        living,
        size,
        movement: &mut controls.movement,
        random,
        malus: &mut navigation.malus,
        passenger,
        soaking,
        walks_on_powder_snow,
        stands_on_lava: navigation.stands_on_lava,
        max_fall_distance: 3,
        water_hooks: None,
        creaking_home: None,
    };
    navigation
        .path
        .move_to_point(&view, Some(&mut cache), &mut walker, point, 0, speed)
}

pub(in crate::game) fn can_reach_point(
    entity: &mut Entity,
    world: &World,
    level: usize,
    point: [f64; 3],
    max_distance: f32,
) -> bool {
    let size = entity.size();
    let walks_on_powder_snow = entity.collider().walks_on_powder_snow;
    let soaking = Soaking::of(&entity.wetness, entity.first_tick);
    let passenger = entity.vehicle.is_some();
    let Entity {
        body,
        behavior,
        random,
        ..
    } = entity;
    let mob = mob_mut(behavior);
    let view = LevelView { world, level };
    let mut cache = world.levels[level].path_types.borrow_mut();
    let MobState {
        living,
        controls,
        navigation,
        ..
    } = mob;
    let mut walker = Walker {
        body,
        living,
        size,
        movement: &mut controls.movement,
        random,
        malus: &mut navigation.malus,
        passenger,
        soaking,
        walks_on_powder_snow,
        stands_on_lava: navigation.stands_on_lava,
        max_fall_distance: 3,
        water_hooks: None,
        creaking_home: None,
    };
    navigation
        .path
        .create_path_to_point(&view, Some(&mut cache), &mut walker, point, 0)
        .is_some_and(|path| {
            let end = path.target();
            let dist = ((f64::from(end[0]) - point[0]).powi(2)
                + (f64::from(end[1]) - point[1]).powi(2)
                + (f64::from(end[2]) - point[2]).powi(2))
            .sqrt() as f32;
            path.can_reach() && (max_distance <= 0.0 || dist <= max_distance)
        })
}
