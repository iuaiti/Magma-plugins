use calcite_data::attribute_ids::EXPLOSION_KNOCKBACK_RESISTANCE;
use calcite_nbt::Tag;

use super::{CREATIVE, PlayListener};
use crate::game::Shared;
use crate::physics::Aabb;

const IMPACT: &str = "last_explosion_impact_pos";
const IMPULSE_IMPACT: &str = "current_explosion_impact_pos";
const IMPULSE_GRACE: i32 = 40;

pub struct Blasted {
    pub position: [f64; 3],
    pub area: Aabb,
    pub eye_y: f64,
    pub knockback_resistance: f64,
    pub spectator: bool,
    pub pushed: bool,
    pub flying: bool,
}

impl PlayListener {
    pub fn blasted(&self, shared: &Shared) -> Blasted {
        let position = self.position();
        let spectator = self.is_spectator();
        Blasted {
            position,
            area: self.bounding_box(shared),
            eye_y: position[1] + self.eye_height(shared),
            knockback_resistance: self.attributes.value(EXPLOSION_KNOCKBACK_RESISTANCE),
            spectator,
            pushed: !spectator && (self.game_mode != CREATIVE || !self.abilities.flying()) && self.vehicle().is_none(),
            flying: self.abilities.flying(),
        }
    }

    pub fn take_inside_outcomes(&mut self) -> Vec<crate::game::inside::Outcome> {
        std::mem::take(&mut self.inside_outcomes)
    }

    pub fn push_from_explosion(&mut self, knockback: [f64; 3]) {
        self.movement.body.push(knockback);
    }

    pub fn hit_by_explosion(&mut self, cause: Option<calcite_loot::EntityFacts>, by_wind_charge: bool) {
        let impact = position_tag(self.movement.body.position);
        self.carried.kept_mut().insert(IMPACT.to_owned(), impact);
        self.falls.blasted_by(cause);
        self.ignore_fall_damage_from_impulse(by_wind_charge);
    }

    pub(super) fn take_explosion_impact(&mut self) -> Option<[f64; 3]> {
        match self.carried.kept_mut().remove(IMPACT) {
            Some(Tag::List(axes)) => match axes.as_slice() {
                [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some([*x, *y, *z]),
                _ => None,
            },
            _ => None,
        }
    }

    fn ignore_fall_damage_from_impulse(&mut self, ignore: bool) {
        if !ignore {
            self.timers.impulse_grace = 0;
            return;
        }
        self.ignore_fall_damage_from(self.movement.body.position);
    }

    pub(super) fn ignore_fall_damage_from(&mut self, impact: [f64; 3]) {
        self.timers.impulse_grace = self.timers.impulse_grace.max(IMPULSE_GRACE);
        self.carried.kept_mut().insert(IMPULSE_IMPACT.to_owned(), position_tag(impact));
    }

    pub fn impulse_impact(&self) -> Option<[f64; 3]> {
        let Some(Tag::List(axes)) = self.carried.kept().get(IMPULSE_IMPACT) else {
            return None;
        };
        match axes.as_slice() {
            [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some([*x, *y, *z]),
            _ => None,
        }
    }

    pub fn in_impulse_grace(&self) -> bool {
        self.timers.impulse_grace > 0
    }

    pub fn reset_impulse(&mut self) {
        self.timers.impulse_grace = 0;
        self.carried.kept_mut().remove(IMPULSE_IMPACT);
    }

    pub fn try_reset_impulse(&mut self) {
        if self.timers.impulse_grace == 0 {
            self.reset_impulse();
        }
    }
}

fn position_tag(position: [f64; 3]) -> Tag {
    Tag::List(position.iter().map(|&axis| Tag::Double(axis)).collect())
}
