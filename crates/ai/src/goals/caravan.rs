use crate::controls::Controlled;
use crate::flags::{Flag, Flags};
use crate::mob::{Glimpse, MobView};
use crate::selector::{Goal, reduced_tick_delay};

const CARAVAN_LIMIT: i32 = 8;
const SEARCH_INFLATE: [f64; 3] = [9.0, 4.0, 9.0];
const TOO_CLOSE_SQR: f64 = 4.0;
const STRAYED_SQR: f64 = 676.0;
const MAX_CATCH_UP_SPEED: f64 = 3.0;
const CATCH_UP_FACTOR: f64 = 1.2;
const CATCH_UP_TICKS: i32 = 40;
const RESET_SPEED: f64 = 2.1;
const WANTED_DISTANCE: f64 = 2.0;
const NORMALIZE_EPSILON: f64 = 1.0e-5f32 as f64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caravaner {
    pub glimpse: Glimpse,
    pub head: Option<i32>,
    pub has_tail: bool,
    pub leashed: bool,
}

pub trait CaravanView: MobView {
    fn llamas_nearby(&self, inflate: [f64; 3]) -> Vec<Caravaner>;

    fn caravaner(&self, id: i32) -> Option<Caravaner>;

    fn caravan_head(&self) -> Option<i32>;

    fn join_caravan(&mut self, head: i32);

    fn leave_caravan(&mut self);

    fn leashed_to_fence(&self) -> bool;
}

pub struct LlamaFollowCaravanGoal {
    speed_modifier: f64,
    dist_check_counter: i32,
}

impl LlamaFollowCaravanGoal {
    pub fn new(speed_modifier: f64) -> LlamaFollowCaravanGoal {
        LlamaFollowCaravanGoal { speed_modifier, dist_check_counter: 0 }
    }

    fn closest<C: CaravanView>(mob: &C, llamas: &[Caravaner], closest: &mut f64, eligible: impl Fn(&Caravaner) -> bool) -> Option<Caravaner> {
        let mut found = None;
        for candidate in llamas.iter().filter(|candidate| eligible(candidate)) {
            let distance = mob.distance_to_sqr(candidate.glimpse.position);
            if distance <= *closest {
                *closest = distance;
                found = Some(*candidate);
            }
        }
        found
    }

    fn first_is_leashed<C: CaravanView>(mob: &C, head: Option<i32>, counter: i32) -> bool {
        if counter > CARAVAN_LIMIT {
            return false;
        }
        let Some(head) = head.and_then(|id| mob.caravaner(id)) else {
            return false;
        };
        head.leashed || LlamaFollowCaravanGoal::first_is_leashed(mob, head.head, counter + 1)
    }

    fn approach<C: CaravanView>(mob: &C, head: &Glimpse) -> [f64; 3] {
        let [x, y, z] = mob.body().position();
        let [dx, dy, dz] = [head.position[0] - x, head.position[1] - y, head.position[2] - z];
        let distance_to = ((dx as f32) * (dx as f32) + (dy as f32) * (dy as f32) + (dz as f32) * (dz as f32)).sqrt();
        let scale = calcite_math::java_max(f64::from(distance_to) - WANTED_DISTANCE, 0.0);
        let length = (dx * dx + dy * dy + dz * dz).sqrt();
        if length < NORMALIZE_EPSILON {
            return [x + 0.0 * scale, y + 0.0 * scale, z + 0.0 * scale];
        }
        [x + dx / length * scale, y + dy / length * scale, z + dz / length * scale]
    }
}

impl<C: CaravanView> Goal<C> for LlamaFollowCaravanGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        if mob.leashed() || mob.caravan_head().is_some() {
            return false;
        }
        let llamas = mob.llamas_nearby(SEARCH_INFLATE);
        let mut closest_distance = f64::MAX;
        let mut closest = LlamaFollowCaravanGoal::closest(mob, &llamas, &mut closest_distance, |llama| llama.head.is_some() && !llama.has_tail);
        if closest.is_none() {
            closest = LlamaFollowCaravanGoal::closest(mob, &llamas, &mut closest_distance, |llama| llama.leashed && !llama.has_tail);
        }
        let Some(closest) = closest else {
            return false;
        };
        if closest_distance < TOO_CLOSE_SQR {
            return false;
        }
        if !closest.leashed && !LlamaFollowCaravanGoal::first_is_leashed(mob, closest.head, 1) {
            return false;
        }
        mob.join_caravan(closest.glimpse.id);
        true
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        let Some(head) = mob.caravan_head().and_then(|id| mob.glimpse(id)).filter(|head| head.alive) else {
            return false;
        };
        if !LlamaFollowCaravanGoal::first_is_leashed(mob, Some(head.id), 0) {
            return false;
        }
        if mob.distance_to_sqr(head.position) > STRAYED_SQR {
            if self.speed_modifier <= MAX_CATCH_UP_SPEED {
                self.speed_modifier *= CATCH_UP_FACTOR;
                self.dist_check_counter = reduced_tick_delay(CATCH_UP_TICKS);
                return true;
            }
            if self.dist_check_counter == 0 {
                return false;
            }
        }
        if self.dist_check_counter > 0 {
            self.dist_check_counter -= 1;
        }
        true
    }

    fn stop(&mut self, mob: &mut C) {
        mob.leave_caravan();
        self.speed_modifier = RESET_SPEED;
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(head) = mob.caravan_head().and_then(|id| mob.glimpse(id)) else {
            return;
        };
        if mob.leashed_to_fence() {
            return;
        }
        let wanted = LlamaFollowCaravanGoal::approach(mob, &head);
        mob.move_to(wanted, self.speed_modifier);
    }
}
