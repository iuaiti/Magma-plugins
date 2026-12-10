use calcite_data::attribute_ids::KNOCKBACK_RESISTANCE;
use calcite_items::ItemStack;

use calcite_random::LegacyRandom;

use super::enchanted_conditions::StruckVictim;
use super::entities::{Member, mob};
use super::play::item_name;
use super::sounds::{PLAYERS, SoundEvent};
use super::{Game, send};
use crate::messages::ConnectionId;

const MACE: &str = "minecraft:mace";
pub const DENSITY: &str = "minecraft:smash_damage_per_fallen_block";
const SMASH_THRESHOLD: f64 = 1.5;
const HEAVY_THRESHOLD: f64 = 5.0;
const KNOCKBACK_RADIUS: f64 = 3.5;
const KNOCKBACK_POWER: f32 = 0.7;
const KNOCKBACK_LIFT: f32 = 0.7;
const NORMALIZE_EPSILON: f64 = 1.0e-5_f32 as f64;
const SMASH_EVENT: i32 = 2013;
const SMASH_EVENT_DATA: i32 = 750;
const GROUND_SOUND: &str = "minecraft:item.mace.smash_ground";
const HEAVY_SOUND: &str = "minecraft:item.mace.smash_ground_heavy";
const AIR_SOUND: &str = "minecraft:item.mace.smash_air";

pub fn is_mace(stack: &ItemStack) -> bool {
    item_name(stack.item) == MACE
}

pub fn can_smash(fall_distance: f64, gliding: bool) -> bool {
    fall_distance > SMASH_THRESHOLD && !gliding
}

pub struct Smasher {
    pub member: Member,
    pub position: [f64; 3],
    pub fall_distance: f64,
}

pub fn smash_bonus(weapon: &ItemStack, fall_distance: f64, (struck, random): (&StruckVictim, &mut LegacyRandom)) -> f32 {
    let damage = if fall_distance <= 3.0 {
        4.0 * fall_distance
    } else if fall_distance <= 8.0 {
        12.0 + 2.0 * (fall_distance - 3.0)
    } else {
        22.0 + fall_distance - 8.0
    };
    (damage + f64::from(struck.weapon_value(random, (weapon, DENSITY), 0.0)) * fall_distance) as f32
}

struct Bystander {
    member: Member,
    position: [f64; 3],
    knockback_resistance: f64,
}

fn distance_squared(from: [f64; 3], to: [f64; 3]) -> f64 {
    (0..3).map(|axis| (to[axis] - from[axis]) * (to[axis] - from[axis])).sum()
}

impl Game {
    pub(super) fn player_smasher(&self, origin: ConnectionId) -> Option<Smasher> {
        let player = self.player(origin)?;
        Some(Smasher { member: Member::Player(origin), position: player.position(), fall_distance: player.fall_distance() })
    }

    pub(super) fn mace_smash(&mut self, level: usize, smasher: &Smasher, victim: Member) {
        let Some((source, silent)) = self.lift_smasher(level, smasher) else {
            return;
        };
        let Some(victim_on_ground) = self.standing(level, victim).map(|standing| standing.on_ground) else {
            return;
        };
        let heavy = smasher.fall_distance > HEAVY_THRESHOLD;
        let sound = if victim_on_ground {
            if let Member::Player(origin) = smasher.member
                && let Some(player) = self.player_mut(origin)
            {
                player.mark_extra_fall_particles();
            }
            if heavy { HEAVY_SOUND } else { GROUND_SOUND }
        } else {
            AIR_SOUND
        };
        if !silent {
            self.play_sound(level, &SoundEvent { name: sound, source }, smasher.position, 1.0, 1.0);
        }
        self.mace_knockback(smasher.member, level, victim, heavy);
    }

    fn lift_smasher(&mut self, level: usize, smasher: &Smasher) -> Option<(i32, bool)> {
        match smasher.member {
            Member::Player(origin) => {
                let player = self.player_mut(origin)?;
                let silent = player.silent();
                let packet = player.smash_lift();
                if let Some(peer) = self.peers.get(&origin) {
                    send(&peer.commands, packet);
                }
                Some((PLAYERS, silent))
            }
            Member::Entity(id) => {
                let entity = self.entities[level].get_mut(id)?;
                let source = mob::state(entity).map(|mob| mob.sound_source())?;
                mob::smash_lift(entity, smasher.position);
                Some((source, entity.silent()))
            }
        }
    }

    fn bystanders(&self, smasher: Member, level: usize, victim: Member) -> Vec<Bystander> {
        let Some(standing) = self.standing(level, victim) else {
            return Vec::new();
        };
        let area = standing.area.inflate([KNOCKBACK_RADIUS; 3]);
        let mut found = Vec::new();
        for member in self.entities[level].members_near(&area) {
            match member {
                Member::Player(connection) if member != smasher && member != victim => {
                    let Some(player) = self.player(connection).filter(|player| player.bounding_box(&self.shared).intersects(&area)) else {
                        continue;
                    };
                    let nudged = player.nudged();
                    if nudged.spectator || nudged.creative_flying {
                        continue;
                    }
                    found.push(Bystander { member, position: nudged.position, knockback_resistance: nudged.knockback_resistance });
                }
                Member::Entity(_) if member != smasher && member != victim => {
                    let Member::Entity(id) = member else {
                        continue;
                    };
                    let Some(other) = self.entities[level].get(id).filter(|other| other.bounding_box().intersects(&area)) else {
                        continue;
                    };
                    let Some(state) = mob::state(other) else {
                        continue;
                    };
                    if self.tamed_by(level, id, victim) || mob::armor_stand(other).is_some_and(|stand| stand.marker()) {
                        continue;
                    }
                    let knockback_resistance = state.living.attributes.value(KNOCKBACK_RESISTANCE);
                    found.push(Bystander { member, position: other.body.position, knockback_resistance });
                }
                _ => {}
            }
        }
        found
    }

    fn mace_knockback(&mut self, smasher: Member, level: usize, victim: Member, heavy: bool) {
        let Some((center, on_pos)) = self.standing(level, victim).map(|standing| (standing.position, standing.on_pos)) else {
            return;
        };
        self.broadcast_level_event(level, SMASH_EVENT, on_pos, SMASH_EVENT_DATA);
        for bystander in self.bystanders(smasher, level, victim) {
            if self.allied(level, smasher, bystander.member) || distance_squared(center, bystander.position) > KNOCKBACK_RADIUS * KNOCKBACK_RADIUS {
                continue;
            }
            let direction: [f64; 3] = std::array::from_fn(|axis| bystander.position[axis] - center[axis]);
            let length = distance_squared(center, bystander.position).sqrt();
            let heaviness = if heavy { 2.0 } else { 1.0 };
            let power = (KNOCKBACK_RADIUS - length) * f64::from(KNOCKBACK_POWER) * heaviness * (1.0 - bystander.knockback_resistance);
            if power <= 0.0 {
                continue;
            }
            let normal = if length < NORMALIZE_EPSILON { [0.0; 3] } else { direction.map(|axis| axis / length) };
            let impulse = [normal[0] * power, f64::from(KNOCKBACK_LIFT), normal[2] * power];
            match bystander.member {
                Member::Player(connection) => {
                    let packet = self.player_mut(connection).and_then(|player| player.nudge(impulse));
                    if let (Some(packet), Some(peer)) = (packet, self.peers.get(&connection)) {
                        send(&peer.commands, packet);
                    }
                }
                Member::Entity(id) => {
                    if let Some(entity) = self.entities[level].get_mut(id) {
                        entity.push(impulse);
                    }
                }
            }
        }
    }
}
