use calcite_random::LegacyRandom;

use crate::controls::{Controlled, Controls};
use crate::flags::Flag;
use crate::selector::{Goal, GoalSelector};
use crate::sensing::Sensing;

const CONTROL_FLAG_INTERVAL: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glimpse {
    pub id: i32,
    pub position: [f64; 3],
    pub eye_y: f64,
    pub rotation: [f32; 2],
    pub alive: bool,
    pub size: [f32; 2],
}

impl Glimpse {
    pub fn distance_to_sqr(&self, position: [f64; 3]) -> f64 {
        let [x, y, z] = self.position;
        let (xd, yd, zd) = (x - position[0], y - position[1], z - position[2]);
        xd * xd + yd * yd + zd * zd
    }
}

pub fn body_box(position: [f64; 3], [width, height]: [f32; 2]) -> [[f64; 3]; 2] {
    let half = f64::from(width / 2.0);
    let [x, y, z] = position;
    [[x - half, y, z - half], [x + half, y + f64::from(height), z + half]]
}

pub fn boxes_intersect([low, high]: [[f64; 3]; 2], [other_low, other_high]: [[f64; 3]; 2]) -> bool {
    (0..3).all(|axis| low[axis] < other_high[axis] && high[axis] > other_low[axis])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerGlimpse {
    pub glimpse: Glimpse,
    pub spectator: bool,
    pub seen_by_anyone: bool,
    pub visibility: f64,
    pub vehicle: Option<i32>,
    pub hands: [u32; 2],
    pub selected: u8,
    pub invulnerable: bool,
    pub creative: bool,
    pub adventure: bool,
    pub known_movement: [f64; 3],
    pub uuid: u128,
    pub sprinting: bool,
    pub swimming: bool,
    pub hero: bool,
    pub discrete: bool,
    pub in_water: bool,
    pub head: u32,
    pub head_rotation: f32,
    pub held_item: Option<u32>,
    pub walks_on_powder_snow: bool,
    pub fall_distance: f64,
    pub drives_forward: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Threats {
    Players,
    Wolves,
    Monsters,
    Ocelots,
    Cats,
    Llamas,
    Guardians,
    Zombies,
    Evokers,
    Vindicators,
    Vexes,
    Pillagers,
    Illusioners,
    Zoglins,
    PolarBears,
    Creakings,
    UnscaredArmadillos,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenMob {
    pub glimpse: Glimpse,
    pub seen_by_anyone: bool,
    pub visibility: f64,
}

pub trait MobWatcherView: MobView {
    fn mobs_nearby(&self, inflate: [f64; 3]) -> Vec<SeenMob>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimalGlimpse {
    pub glimpse: Glimpse,
    pub seen_by_anyone: bool,
    pub visibility: f64,
    pub age: i32,
    pub in_love: bool,
    pub panicking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Home {
    pub center: [i32; 3],
    pub radius: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fluid {
    Water,
    Lava,
    Floatable,
}

pub trait MobView {
    type Body: Controlled;

    fn with_own_navigation<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> R
    where
        Self: Sized,
    {
        act(self)
    }

    fn body(&self) -> &Self::Body;

    fn parts(&mut self) -> (&mut Self::Body, &mut Controls);

    fn controls(&mut self) -> &mut Controls {
        self.parts().1
    }

    fn sensing(&mut self) -> &mut Sensing;

    fn random(&mut self) -> &mut LegacyRandom;

    fn id(&self) -> i32;

    fn tick_count(&self) -> i32;

    fn no_action_time(&self) -> i32;

    fn set_no_action_time(&mut self, ticks: i32);

    fn has_controlling_passenger(&self) -> bool;

    fn leashed(&self) -> bool;

    fn water_malus(&self) -> f32;

    fn set_water_malus(&mut self, malus: f32);

    fn carries(&self, player: &PlayerGlimpse) -> bool;

    fn tempt_range(&self) -> f64;

    fn is_baby(&self) -> bool {
        false
    }

    fn lures(&self, _item: u32) -> bool {
        false
    }

    fn players(&self) -> &[PlayerGlimpse];

    fn glimpse(&self, id: i32) -> Option<Glimpse>;

    fn line_of_sight(&self, target: &Glimpse) -> bool;

    fn navigation_done(&self) -> bool;

    fn stop_navigation(&mut self);

    fn move_to(&mut self, target: [f64; 3], speed: f64) -> bool;

    fn move_to_entity(&mut self, target: i32, speed: f64) -> bool;

    fn move_to_seen(&mut self, seen: &Glimpse, speed: f64) -> bool;

    fn tick_navigation(&mut self);

    fn custom_server_ai_step(&mut self) {}

    fn brain_halted(&self) -> bool {
        false
    }

    fn take_goal_halt(&mut self) -> bool {
        false
    }

    fn tick_controls(&mut self, navigating: bool) {
        tick_controls(self, navigating);
    }

    fn climbs_out_of_powder_snow(&self) -> bool {
        false
    }

    fn fluid_height(&self, fluid: Fluid) -> f64;

    fn fluid_jump_threshold(&self) -> f64;

    fn in_lava(&self) -> bool;

    fn in_water(&self) -> bool;

    fn on_fire(&self) -> bool;

    fn hurt_by_panic_cause(&self) -> bool;

    fn water_nearby(&self, horizontal: i32) -> Option<[i32; 3]>;

    fn home(&self) -> Option<Home>;

    fn outside_build_height(&self, y: i32) -> bool;

    fn max_y(&self) -> i32;

    fn stable_destination(&self, block: [i32; 3]) -> bool;

    fn has_malus(&mut self, block: [i32; 3]) -> bool;

    fn walk_target_value(&self, block: [i32; 3]) -> f32;

    fn is_water(&self, block: [i32; 3]) -> bool;

    fn is_solid(&self, block: [i32; 3]) -> bool;

    fn bright_outside(&self) -> bool;

    fn ground_navigation(&self) -> bool;

    fn distance_to_sqr(&self, position: [f64; 3]) -> f64 {
        let [x, y, z] = self.body().position();
        let (xd, yd, zd) = (x - position[0], y - position[1], z - position[2]);
        xd * xd + yd * yd + zd * zd
    }

    fn has_line_of_sight(&mut self, target: &Glimpse) -> bool {
        if let Some(visible) = self.sensing().cached(target.id) {
            return visible;
        }
        let visible = self.line_of_sight(target);
        self.sensing().remember(target.id, visible);
        visible
    }
}

pub trait MotionView: MobView {
    fn move_relative(&mut self, speed: f32);

    fn move_self(&mut self);
}

pub trait AnimalView: MobView {
    fn age(&self) -> i32;

    fn in_love(&self) -> bool;

    fn same_kind_nearby(&self, inflate: [f64; 3]) -> Vec<i32>;

    fn animal(&self, id: i32) -> Option<AnimalGlimpse>;

    fn can_mate(&self, partner: i32) -> bool;

    fn breed(&mut self, partner: i32);
}

#[repr(C)]
pub struct Selectors<G: ?Sized> {
    pub halted: bool,
    pub goals: GoalSelector<G>,
    pub targets: GoalSelector<G>,
}

impl<G: ?Sized> Default for Selectors<G> {
    fn default() -> Selectors<G> {
        Selectors {
            goals: GoalSelector::default(),
            targets: GoalSelector::default(),
            halted: false,
        }
    }
}

impl<G: ?Sized> Selectors<G> {
    pub fn update_control_flags(&mut self, tick_count: i32, (no_mob_controller, not_in_boat): (bool, bool), gates_targets: bool) {
        if tick_count % CONTROL_FLAG_INTERVAL == 0 {
            self.goals.set_control_flag(Flag::Move, no_mob_controller);
            self.goals.set_control_flag(Flag::Jump, no_mob_controller && not_in_boat);
            self.goals.set_control_flag(Flag::Look, no_mob_controller);
            if gates_targets {
                self.goals.set_control_flag(Flag::Target, no_mob_controller);
            }
        }
    }

    pub fn panicking<C: ?Sized>(&self) -> bool
    where
        G: Goal<C>,
    {
        self.goals.running().any(|goal| goal.panics())
    }
}

pub fn server_ai_step<C: MobView, G: Goal<C> + ?Sized>(selectors: &mut Selectors<G>, mob: &mut C) {
    if std::mem::take(&mut selectors.halted) {
        mob.tick_navigation();
        return resume_server_ai_step(mob);
    }
    let idle = mob.no_action_time();
    mob.set_no_action_time(idle.wrapping_add(1));
    mob.sensing().tick();
    let tick_count = mob.tick_count();
    crate::selector::trace_goals_of(Some((mob.id(), tick_count)));
    if tick_count.wrapping_add(mob.id()) % 2 != 0 && tick_count > 1 {
        selectors.targets.tick_running_goals(mob, false);
        selectors.goals.tick_running_goals(mob, false);
    } else {
        selectors.targets.tick_traced(mob, random_state);
        selectors.goals.tick_traced(mob, random_state);
    }
    crate::selector::trace_goals_of(None);
    if mob.take_goal_halt() {
        selectors.halted = true;
        return;
    }
    mob.tick_navigation();
    resume_server_ai_step(mob);
}

pub fn resume_server_ai_step<C: MobView + ?Sized>(mob: &mut C) {
    mob.custom_server_ai_step();
    if mob.brain_halted() {
        return;
    }
    let tick_count = mob.tick_count();
    let navigating = !mob.navigation_done();
    mob.tick_controls(navigating);
    let state = mob.random().state();
    let body = mob.body();
    crate::selector::trace_turn((mob.id(), tick_count, state), [body.x_rot(), body.y_rot(), body.y_head_rot()], [body.position(), body.delta_movement()]);
    let id = mob.id();
    let look = mob.parts().1.look.traced();
    crate::selector::trace_look((id, tick_count), look);
    let wanted = mob.parts().1.movement.traced();
    crate::selector::trace_move((id, tick_count), wanted);
}

pub fn tick_controls<C: MobView + ?Sized>(mob: &mut C, navigating: bool) {
    let (body, controls) = mob.parts();
    controls.tick(body, navigating);
}

fn random_state<C: MobView>(mob: &mut C) -> i64 {
    mob.random().state()
}
