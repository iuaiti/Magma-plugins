use calcite_data::game_rule_ids::{MOB_GRIEFING, PROJECTILES_CAN_BREAK_BLOCKS};
use calcite_data::{ProjectileHitRule, entity_type_id, tags};
use calcite_loot::EntityParams;
use calcite_items::{ItemStack, Patch};

use super::projectile::BlockImpact;
use super::owners::Owner;
use super::vibration_source;
use crate::game::play::item_use::UseContext;
use crate::game::play::{Scores, predicates_allow};
use crate::game::{Game, Listener};
use crate::world::projectile_hits::{ProjectileStrike, Struck};

const ENTITY_TAGS: &str = "minecraft:entity_type";
const IMPACT_PROJECTILES: &str = "minecraft:impact_projectiles";
const TRIDENT: &str = "minecraft:trident";
const FAST_TRIDENT: f64 = 0.6;
const ADVENTURE: u8 = 2;
const NO_ITEM: u32 = 0;

fn impacts(kind: usize) -> bool {
    tags().get(ENTITY_TAGS, IMPACT_PROJECTILES).is_some_and(|types| types.contains(&(kind as u32)))
}

impl Game {
    fn projectile_strike(&self, level: usize, impact: &BlockImpact, owner: &Owner) -> ProjectileStrike {
        let pos = impact.pos;
        let rules = &self.shared.world.rules;
        let world = &self.shared.world.levels[level];
        let player = match owner {
            Owner::Player(connection) => self.player(*connection),
            _ => None,
        };
        let may_interact = match (owner, player) {
            (Owner::Player(_), Some(player)) => player.may_interact(&self.shared, pos),
            (Owner::Gone, _) => true,
            _ => rules.boolean(MOB_GRIEFING),
        };
        let predicated = impact.can_break.as_ref().is_some_and(|predicates| predicates_allow(predicates, world, pos));
        let permitted = predicated
            || match (owner, player) {
                (Owner::Player(_), Some(player)) => player.game_mode != ADVENTURE,
                (Owner::Player(_), None) | (Owner::Gone, _) => self.shared.settings.default_game_mode != ADVENTURE,
                _ => rules.boolean(MOB_GRIEFING),
            };
        let no_item = ItemStack::new(NO_ITEM, 0, Patch::default());
        let may_prime = player.is_none_or(|player| player.may_break_with(impact.arrow.as_ref().unwrap_or(&no_item), world, pos));
        let player_source = player.map(|player| player.vibration_source());
        let owner_source = match owner {
            Owner::Player(_) => player_source,
            Owner::Living(owner_level, id) => self.entities[*owner_level].get(*id).map(vibration_source),
            _ => None,
        };
        ProjectileStrike {
            pos,
            face: impact.face,
            location: impact.location,
            on_fire: impact.on_fire,
            may_interact,
            may_break: impacts(impact.kind) && rules.boolean(PROJECTILES_CAN_BREAK_BLOCKS) && permitted,
            fast_trident: entity_type_id(TRIDENT) == Some(impact.kind) && impact.speed > FAST_TRIDENT,
            arrow: impact.arrow.is_some(),
            projectile: self.online_source(impact.source),
            owner: owner_source,
            player_owner: player_source,
            may_prime,
            breaker: self.projectile_breaker(level, impact),
        }
    }

    fn projectile_breaker(&self, level: usize, impact: &BlockImpact) -> Option<EntityParams> {
        let rule = self.shared.world.levels[level].block(impact.pos).block().projectile_hit_rule();
        if !matches!(rule, ProjectileHitRule::ChorusFlower | ProjectileHitRule::DecoratedPot) {
            return None;
        }
        let id = self.entities[level].entity_with_uuid(impact.source.uuid)?;
        let this = self.loot_facts(crate::game::commands::Target::Entity(level, id))?;
        let mut params = EntityParams { this, ..EntityParams::default() };
        self.resolve_loot_texts(&mut params);
        Some(params)
    }

    pub(in crate::game) fn projectile_struck_block(&mut self, level: usize, impact: &BlockImpact) {
        let owner = impact.owner.map_or(Owner::Gone, |uuid| self.projectile_owner(level, uuid));
        let strike = self.projectile_strike(level, impact, &owner);
        let struck = self.shared.world.levels[level].projectile_hit(&strike);
        self.send_level_events(level);
        let Owner::Player(connection) = owner else {
            return;
        };
        let projectile = match struck {
            Struck::Target(_) => self.entities[level].entity_with_uuid(impact.source.uuid).and_then(|id| self.loot_facts(crate::game::commands::Target::Entity(level, id))).map(|facts| calcite_loot::EntityFacts { position: impact.position, ..facts }),
            _ => None,
        };
        let mut others = Vec::new();
        let mut announcements = Vec::new();
        if let Some(peer) = self.peers.get_mut(&connection)
            && let Listener::Play(player) = &mut peer.listener
        {
            let mut scores = Scores { board: &mut self.scoreboard, to_others: &mut others };
            let mut context = UseContext { commands: &peer.commands, shared: &mut self.shared, scores: &mut scores, announcements: &mut announcements, hearing: None, entities: None };
            player.struck_by_own_projectile(&struck, projectile.as_ref(), &mut context);
        }
        self.broadcast_from(connection, &others);
        self.announce(connection, &announcements);
    }
}
