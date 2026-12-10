use calcite_ai::PlayerGlimpse;
use calcite_ai::brain::keys::ATTACK_TARGET;
use calcite_ai::brain::mobs::warden::{ROARING, set_dig_cooldown, set_disturbance_location};
use calcite_ai::brain::{EntityRef, MemoryKind, Memories};
use calcite_random::LegacyRandom;

use super::super::alliance::{Stance, allied};
use super::super::hurt::dead_or_dying;
use super::super::monster::HOSTILE;
use super::super::voice::{Voicing, base_pitch, sound_effect, sound_id};
use super::super::{MobKind, mob_mut};
use super::Hostile;
use super::warden::{WARDEN, Warden};
use super::warden_anger::{AngerLevel, Standing, Suspect, Witness};
use crate::game::entities::Entities;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::physics::Aabb;
use crate::world::World;
use crate::world::interaction::{box_within_bounds, within_border};

const ARMOR_STAND: &str = "minecraft:armor_stand";
const DEFAULT_ANGER: i32 = 35;
const FIXED_PITCH: f32 = 1.0;

#[derive(Clone, Copy)]
pub struct Surroundings<'a> {
    pub store: &'a Entities,
    pub players: &'a [PlayerGlimpse],
    pub world: &'a World,
    pub level: usize,
    pub warden: u128,
}

impl Surroundings<'_> {
    fn player(&self, id: i32) -> Option<&PlayerGlimpse> {
        self.players.iter().find(|player| player.glimpse.id == id)
    }

    fn within_world_border(&self, area: &Aabb) -> bool {
        box_within_bounds(&self.world.levels[self.level].border, area)
    }

    fn allied(&self, uuid: u128) -> bool {
        let teams = &self.world.loot.scores;
        let me = Stance { uuid: self.warden, team: teams.entity_team(self.warden), ..Stance::default() };
        let find = |uuid: u128| if uuid == me.uuid { Some(me.clone()) } else { Stance::among(uuid, self.store, self.players, teams) };
        find(uuid).is_some_and(|other| allied(&me, &other, &find))
    }

    pub fn within_border(&self, block: [i32; 3]) -> bool {
        within_border(&self.world.levels[self.level].border, block)
    }

    pub fn is_player(&self, id: i32) -> bool {
        self.player(id).is_some()
    }

    pub fn living(&self, id: i32) -> bool {
        self.is_player(id) || self.store.get(id).is_some_and(|entity| matches!(entity.behavior, Behavior::Mob(_)))
    }

    pub fn position(&self, id: i32) -> Option<[f64; 3]> {
        match self.player(id) {
            Some(player) => Some(player.glimpse.position),
            None => self.store.get(id).map(|entity| entity.body.position),
        }
    }

    pub fn by_uuid(&self, uuid: u128) -> Option<i32> {
        match self.players.iter().find(|player| player.uuid == uuid) {
            Some(player) => Some(player.glimpse.id),
            None => self.store.entity_with_uuid(uuid),
        }
    }

    pub fn suspect(&self, id: i32) -> Option<Suspect> {
        match self.player(id) {
            Some(player) => Some(Suspect { id, uuid: player.uuid, player: true }),
            None => self.store.get(id).map(|entity| Suspect { id, uuid: entity.uuid, player: false }),
        }
    }

    pub fn can_target(&self, id: i32) -> bool {
        if let Some(player) = self.player(id) {
            let [width, height] = player.glimpse.size;
            let area = Aabb::of_body(player.glimpse.position, width, height);
            return !player.spectator && !player.creative && !player.invulnerable && player.glimpse.alive && self.within_world_border(&area);
        }
        let Some(entity) = self.store.get(id).filter(|entity| !entity.removed && matches!(entity.behavior, Behavior::Mob(_))) else {
            return false;
        };
        let name = entity.definition().name;
        name != ARMOR_STAND
            && name != WARDEN
            && !entity.invulnerable
            && entity.invulnerable_time <= 0
            && !dead_or_dying(entity)
            && self.within_world_border(&entity.bounding_box())
            && !self.allied(entity.uuid)
    }
}

impl Witness for Surroundings<'_> {
    fn standing(&self, suspect: &Suspect) -> Standing {
        let present = if suspect.player { self.is_player(suspect.id) } else { self.store.get(suspect.id).is_some_and(|entity| !entity.removed) };
        match (present, suspect.player) {
            (true, _) if self.can_target(suspect.id) => Standing::Valid,
            (true, _) => Standing::Invalid,
            (false, true) => Standing::Unloaded,
            (false, false) => Standing::Gone,
        }
    }

    fn find(&self, uuid: u128) -> Option<Suspect> {
        self.by_uuid(uuid).and_then(|id| self.suspect(id))
    }
}

pub struct Wrath<'a> {
    pub warden: &'a mut Warden,
    pub memories: &'a mut Memories,
    pub around: Surroundings<'a>,
    pub no_ai: bool,
    pub pose: i32,
}

pub fn attack_target_of(memories: &Memories) -> Option<i32> {
    memories.get_copy(ATTACK_TARGET).map(|EntityRef(id)| id)
}

pub fn active_anger_of(warden: &Warden, memories: &Memories) -> i32 {
    warden.anger.active_anger(attack_target_of(memories))
}

pub fn angry_at(warden: &Warden, memories: &Memories, around: &Surroundings) -> Option<i32> {
    let angry = AngerLevel::of(active_anger_of(warden, memories)).angry();
    if angry { warden.anger.active_entity(|id| around.can_target(id)) } else { None }
}

impl Wrath<'_> {
    pub fn attack_target(&self) -> Option<i32> {
        attack_target_of(self.memories)
    }

    pub fn active_anger(&self) -> i32 {
        active_anger_of(self.warden, self.memories)
    }

    pub fn anger_level(&self) -> AngerLevel {
        AngerLevel::of(self.active_anger())
    }

    pub fn active_entity(&self) -> Option<i32> {
        self.warden.anger.active_entity(|id| self.around.can_target(id))
    }

    pub fn entity_angry_at(&self) -> Option<i32> {
        angry_at(self.warden, self.memories, &self.around)
    }

    pub fn increase_anger_at(&mut self, target: Option<i32>, amount: i32, play_sound: bool) -> Option<&'static str> {
        let id = target.filter(|&id| !self.no_ai && self.around.can_target(id))?;
        let suspect = self.around.suspect(id)?;
        set_dig_cooldown(self.memories);
        let maybe_switch_target = !self.attack_target().is_some_and(|target| self.around.is_player(target));
        let anger = self.warden.anger.increase(suspect, amount);
        if suspect.player && maybe_switch_target && AngerLevel::of(anger).angry() {
            self.memories.erase(MemoryKind::AttackTarget);
        }
        (play_sound && self.pose != ROARING).then(|| self.anger_level().listening_sound())
    }

    pub fn increase_default_anger_at(&mut self, target: Option<i32>) -> Option<&'static str> {
        self.increase_anger_at(target, DEFAULT_ANGER, true)
    }

    pub fn disturb(&mut self, block: [i32; 3]) {
        let allowed = self.around.within_border(block) && self.entity_angry_at().is_none();
        set_disturbance_location(self.memories, block, allowed);
    }
}

pub fn wrath_of<'a>(entity: &'a mut Entity, around: Surroundings<'a>) -> Option<Wrath<'a>> {
    let no_ai = super::super::living::no_ai(&entity.data);
    let pose = entity.data.pose();
    let mob = mob_mut(&mut entity.behavior);
    let MobKind::Hostile(Hostile::Warden(warden)) = &mut mob.kind else {
        return None;
    };
    let memories = &mut mob.thinker.as_deref_mut()?.mind.memories;
    Some(Wrath { warden, memories, around, no_ai, pose })
}

pub fn voiced_sound(data: &SynchedData, random: &mut LegacyRandom, position: [f64; 3], name: &str, volume: f32) -> Option<Effect> {
    let voicing = Voicing { volume, baby: false, pitch: base_pitch(false), source: HOSTILE, pitch_scale: 1.0 };
    sound_effect(data, random, position, sound_id(name), &voicing)
}

pub fn fixed_sound(data: &SynchedData, position: [f64; 3], name: &str, volume: f32) -> Option<Effect> {
    let step = Footstep { sound: sound_id(name).into(), volume, pitch: FIXED_PITCH, position };
    (!data.boolean(SILENT)).then_some(Effect::Sound(step, HOSTILE))
}
