use calcite_ai::{MoveControl, MoveStyle, PlayerGlimpse, TurtleSteering, TurtleView};
use calcite_data::entity_data_ids::{TURTLE_HAS_EGG, TURTLE_LAYING_EGG};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::view::MobCtx;
use super::super::{MobKind, MobState};
use super::Fauna;
use super::turtle::{self, TurtleState};
use crate::game::entities::Entities;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;
use crate::game::entities::game_event;
use crate::game::play::body::{Footstep, Physique, Place};
use crate::world::ChunkState;
use crate::world::destroy_event::destroyed_by;

const WATER: &str = "minecraft:water";
const LAY_VOLUME: f32 = 0.3;
const LAY_PITCH: f32 = 0.9;
const LAY_PITCH_SPREAD: f32 = 0.2;
const EGG_KINDS: i32 = 4;
const ENTITY_ACTION: &str = "minecraft:entity_action";

pub struct LaidEgg {
    pub sound: Option<Footstep>,
    pub egg: [i32; 3],
    pub eggs: i32,
}

pub fn is_turtle(entity: &Entity) -> bool {
    matches!(super::super::state(entity).map(|mob| &mob.kind), Some(MobKind::Fauna(Fauna::Turtle(_))))
}

fn state_of(entity: &Entity) -> Option<&TurtleState> {
    match &super::super::state(entity)?.kind {
        MobKind::Fauna(Fauna::Turtle(turtle)) => Some(&turtle.state),
        _ => None,
    }
}

pub fn set_turtle_steering(kind: &MobKind, movement: &mut MoveControl, baby: bool) {
    if let MobKind::Fauna(Fauna::Turtle(turtle)) = kind {
        movement.style = MoveStyle::Turtle(TurtleSteering { home: turtle.state.home, baby });
    }
}

pub fn turtle_travel(entity: &mut Entity, around: (&Entities, &[PlayerGlimpse]), place: &Place, physique: &Physique, (input, _speed): ([f32; 3], f32)) -> bool {
    if !is_turtle(entity) || !entity.in_water() {
        return false;
    }
    let targeting = super::super::hostility::checked_target(entity, around, place.world.difficulty).is_some();
    let Entity { body, behavior, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return false;
    };
    let MobState { kind: MobKind::Fauna(Fauna::Turtle(turtle)), .. } = &mut **mob else {
        return false;
    };
    body.move_relative(TurtleState::water_push(), input);
    let delta = body.delta;
    body.move_by(place, physique, delta);
    turtle.state.after_water_move(body, targeting);
    super::super::swimming::float_while_ridden(entity);
    true
}

pub fn lay_egg_events(entity: &Entity, level: &crate::world::Level, alive: bool, effects: &mut Vec<Effect>) {
    let Some(state) = state_of(entity) else {
        return;
    };
    let counter = state.lay_egg_counter;
    if !alive || !turtle::laying_egg(&entity.data) || counter < 1 || counter % turtle::LAY_EVENT_PERIOD != 0 {
        return;
    }
    let [x, y, z] = entity.body.block_position();
    if !turtle::on_sand(level, [x, y, z]) {
        return;
    }
    let below = level.block([x, y - 1, z]);
    effects.push(Effect::LevelEvent(destroyed_by(entity.silent()), [x, y, z], i32::from(below.id())));
    effects.push(game_event(entity, ENTITY_ACTION));
}

impl MobCtx<'_> {
    fn turtle_state(&self) -> &TurtleState {
        self.turtle.as_deref().expect("only turtles ask as turtles")
    }

    fn turtle_state_mut(&mut self) -> &mut TurtleState {
        self.turtle.as_deref_mut().expect("only turtles ask as turtles")
    }

    fn synched_bool(&self, slot: u8) -> bool {
        match self.synched.iter().rev().find(|(index, _)| *index == slot) {
            Some((_, EntityValue::Bool(value))) => *value,
            _ => self.data.boolean(slot),
        }
    }
}

impl TurtleView for MobCtx<'_> {
    fn has_egg(&self) -> bool {
        self.synched_bool(TURTLE_HAS_EGG)
    }

    fn going_home(&self) -> bool {
        self.turtle_state().going_home
    }

    fn set_going_home(&mut self, going_home: bool) {
        self.turtle_state_mut().going_home = going_home;
    }

    fn turtle_home(&self) -> [i32; 3] {
        self.turtle_state().home
    }

    fn travel_pos(&self) -> Option<[i32; 3]> {
        self.turtle_state().travel_pos
    }

    fn set_travel_pos(&mut self, travel_pos: Option<[i32; 3]>) {
        self.turtle_state_mut().travel_pos = travel_pos;
        self.navigation.path.set_travelling(travel_pos.is_some());
    }

    fn sea_level(&self) -> i32 {
        self.me.world.levels[self.me.level].sea_level
    }

    fn chunks_loaded(&self, [min_x, min_z]: [i32; 2], [max_x, max_z]: [i32; 2]) -> bool {
        (min_x >> 4..=max_x >> 4).all(|x| (min_z >> 4..=max_z >> 4).all(|z| matches!(self.me.world.chunk(self.me.level, x, z), ChunkState::Loaded(_))))
    }

    fn is_water_block(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).block().name() == WATER
    }

    fn is_sand(&self, block: [i32; 3]) -> bool {
        turtle::is_sand(&self.me.world.levels[self.me.level], block)
    }

    fn is_empty_block(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_air()
    }

    fn laying_egg(&self) -> bool {
        self.synched_bool(TURTLE_LAYING_EGG)
    }

    fn lay_egg_counter(&self) -> i32 {
        self.turtle_state().lay_egg_counter
    }

    fn set_laying_egg(&mut self, laying: bool) {
        self.turtle_state_mut().lay_egg_counter = i32::from(laying);
        self.synched.push((TURTLE_LAYING_EGG, EntityValue::Bool(laying)));
    }

    fn count_laying(&mut self) {
        self.turtle_state_mut().lay_egg_counter += 1;
    }

    fn lay_egg(&mut self, egg: [i32; 3]) {
        let sound = (!self.data.boolean(SILENT)).then(|| {
            let position = self.me.body.block_position().map(|axis| f64::from(axis) + 0.5);
            let pitch = LAY_PITCH + self.level_random.next_float() * LAY_PITCH_SPREAD;
            Footstep { sound: crate::game::sounds::sound_id(turtle::LAY_EGG_SOUND).into(), volume: LAY_VOLUME, pitch, position }
        });
        let eggs = self.random.next_int_bounded(EGG_KINDS) + 1;
        self.strike(Effect::LayEgg(Box::new(LaidEgg { sound, egg, eggs })));
        self.synched.push((TURTLE_HAS_EGG, EntityValue::Bool(false)));
        self.set_laying_egg(false);
        if let Some(animal) = self.animal.as_deref_mut() {
            animal.in_love = turtle::EGG_LOVE_TICKS;
        }
    }
}
