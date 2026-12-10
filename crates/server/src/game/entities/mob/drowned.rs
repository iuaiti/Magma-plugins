use calcite_ai::{
    DrownedAttackGoal, DrownedGoToBeachGoal, DrownedGoToWaterGoal, DrownedSteering, DrownedSwimUpGoal, DrownedTridentAttackGoal, DrownedView, Hand, HurtByTargetGoal, ItemHands, MoveStyle,
    NearestAttackableTargetGoal, PlayerGlimpse, Prey, RandomStrollGoal,
};
use calcite_items::EquipmentSlot;
use calcite_pathfinding::{NavigationKind, PathType};
use calcite_physics::entity_can_stand_on;
use calcite_random::RandomSource;

use super::equipment::MobEquipment;
use super::navigation::Navigation;
use super::undead::baby_on_land;
use super::view::MobCtx;
use super::zombie::Zombie;
use super::{MobKind, MobState, held_is, no_ai, sound_id};
use crate::game::entities::Entities;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Footstep, Physique, Place};

pub const SWIM_SOUND: &str = "minecraft:entity.drowned.swim";
pub const TRIDENT: &str = "minecraft:trident";
const SHOOT_SOUND: &str = "minecraft:entity.drowned.shoot";
const WATER: &str = "minecraft:water";
const SPEED: f64 = 1.0;
const SHOOT_PITCH_SPREAD: f32 = 0.4;
const SHOOT_PITCH_BASE: f32 = 0.8;
const SWIM_PUSH: f32 = 0.01;
const SWIM_DRAG: f64 = 0.9;
const PLAYER_INTERVAL: i32 = 10;
const TURTLE_INTERVAL: i32 = 10;
const VILLAGERS: &[&str] = &["minecraft:villager", "minecraft:wandering_trader"];
const IRON_GOLEMS: &[&str] = &["minecraft:iron_golem"];
const AXOLOTLS: &[&str] = &["minecraft:axolotl"];
const TURTLES: &[&str] = &["minecraft:turtle"];
const NOT_ALERTED: &[&str] = &["minecraft:zombified_piglin"];
const KIN: &[&str] = &["Drowned"];
const HOSTILE: i32 = super::monster::HOSTILE;
const PEACEFUL: u8 = 0;

pub fn add_behaviour_goals(mob: &mut MobState) {
    mob.navigation = Navigation::of(NavigationKind::Amphibious, &mob.living);
    mob.navigation.malus.set(PathType::Water, 0.0);
    mob.controls.movement.style = MoveStyle::Drowned(DrownedSteering::default());
    let goals = &mut mob.selectors.goals;
    goals.add_goal(1, Box::new(DrownedGoToWaterGoal::new(SPEED)));
    goals.add_goal(2, Box::new(DrownedTridentAttackGoal::new(SPEED)));
    goals.add_goal(2, Box::new(DrownedAttackGoal::new(SPEED, false)));
    goals.add_goal(5, Box::new(DrownedGoToBeachGoal::new(SPEED)));
    goals.add_goal(6, Box::new(DrownedSwimUpGoal::new(SPEED)));
    goals.add_goal(7, Box::new(RandomStrollGoal::new(SPEED)));
    let targets = &mut mob.selectors.targets;
    targets.add_goal(1, Box::new(HurtByTargetGoal::alerting_others(NOT_ALERTED).ignoring_damage_from(KIN)));
    targets.add_goal(2, Box::new(NearestAttackableTargetGoal::with(Prey::Players, PLAYER_INTERVAL, true, None).in_water_by_day()));
    targets.add_goal(3, Box::new(NearestAttackableTargetGoal::new(Prey::Kinds(VILLAGERS), false)));
    targets.add_goal(3, Box::new(NearestAttackableTargetGoal::new(Prey::Kinds(IRON_GOLEMS), true)));
    targets.add_goal(3, Box::new(NearestAttackableTargetGoal::new(Prey::Kinds(AXOLOTLS), true)));
    targets.add_goal(5, Box::new(NearestAttackableTargetGoal::with(Prey::Kinds(TURTLES), TURTLE_INTERVAL, true, Some(baby_on_land))));
}

fn drowned_of(entity: &Entity) -> Option<(&MobState, &Zombie)> {
    let mob = super::state(entity)?;
    match &mob.kind {
        MobKind::Zombie(zombie) if zombie.drowned() => Some((mob, zombie)),
        _ => None,
    }
}

pub fn is_drowned(entity: &Entity) -> bool {
    drowned_of(entity).is_some()
}

pub fn trident_in(equipment: &MobEquipment) -> bool {
    equipment.get(EquipmentSlot::MainHand).is_some_and(|stack| held_is(stack, TRIDENT))
}

fn wants_to_swim(entity: &Entity, around: (&Entities, &[PlayerGlimpse]), peaceful: bool) -> bool {
    drowned_of(entity).is_some_and(|(mob, zombie)| zombie.searching_for_land || super::hostility::target_combatant(mob.target, around, peaceful).is_some_and(|target| target.in_water))
}

fn under_water(entity: &Entity) -> bool {
    is_drowned(entity) && entity.under_water()
}

pub fn swims(entity: &Entity, around: (&Entities, &[PlayerGlimpse]), difficulty: u8) -> Option<bool> {
    is_drowned(entity).then(|| !no_ai(&entity.data) && under_water(entity) && wants_to_swim(entity, around, difficulty == PEACEFUL))
}

pub fn swimming(entity: &Entity) -> bool {
    is_drowned(entity) && entity.data.swimming()
}

pub fn pushed_by_fluid(entity: &Entity) -> bool {
    !swimming(entity)
}

pub fn travel(entity: &mut Entity, around: (&Entities, &[PlayerGlimpse]), place: &Place, physique: &Physique, input: [f32; 3]) -> bool {
    if !under_water(entity) || !wants_to_swim(entity, around, place.world.difficulty == PEACEFUL) {
        return false;
    }
    let body = &mut entity.body;
    body.move_relative(SWIM_PUSH, input);
    let delta = body.delta;
    body.move_by(place, physique, delta);
    body.delta = body.delta.map(|axis| axis * SWIM_DRAG);
    super::swimming::float_while_ridden(entity);
    true
}

pub fn steer(ctx: &mut MobCtx<'_>) {
    let Some(searching) = ctx.zombie.as_deref().filter(|zombie| zombie.drowned()).map(|zombie| zombie.searching_for_land) else {
        return;
    };
    let target = calcite_ai::CombatView::target(ctx).and_then(|id| calcite_ai::CombatView::combatant(ctx, id));
    let wants_to_swim = searching || target.is_some_and(|target| target.in_water);
    let rising = target.is_some_and(|target| target.glimpse.position[1] > ctx.me.body.position[1]) || searching;
    let swimming = wants_to_swim && ctx.me.in_water;
    ctx.controls.movement.style = MoveStyle::Drowned(DrownedSteering { swimming, rising });
}

pub fn throw_trident(ctx: &mut MobCtx<'_>, target: i32) {
    ctx.effects.push(Effect::ThrowTrident(target, ctx.me.body.position));
    let pitch = 1.0 / (ctx.random.next_float() * SHOOT_PITCH_SPREAD + SHOOT_PITCH_BASE);
    if !ctx.data.boolean(SILENT) {
        let step = Footstep { sound: sound_id(SHOOT_SOUND).into(), volume: 1.0, pitch, position: ctx.me.body.position };
        ctx.effects.push(Effect::Sound(step, HOSTILE));
    }
}

impl DrownedView for MobCtx<'_> {
    fn sea_level(&self) -> i32 {
        self.me.world.levels[self.me.level].sea_level
    }

    fn searching_for_land(&self) -> bool {
        self.zombie.as_deref().is_some_and(|zombie| zombie.searching_for_land)
    }

    fn set_searching_for_land(&mut self, searching: bool) {
        if let Some(zombie) = self.zombie.as_deref_mut() {
            zombie.searching_for_land = searching;
        }
    }

    fn holds_trident(&self) -> bool {
        trident_in(self.equipment)
    }

    fn is_water_block(&self, block: [i32; 3]) -> bool {
        self.me.world.levels[self.me.level].block(block).block().name() == WATER
    }

    fn is_beach(&self, block: [i32; 3]) -> bool {
        let [x, y, z] = block;
        let level = &self.me.world.levels[self.me.level];
        let context = self.collision_context();
        level.block([x, y + 1, z]).is_air() && level.block([x, y + 2, z]).is_air() && entity_can_stand_on(level.block(block), level, block, &context)
    }

    fn path_target(&self) -> Option<[i32; 3]> {
        self.navigation.path.path().map(|path| path.target())
    }

    fn start_using_main_hand(&mut self) {
        self.start_using_item(Hand::Main);
    }

    fn stop_using_item(&mut self) {
        ItemHands::stop_using_item(self);
    }
}
