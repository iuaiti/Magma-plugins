use calcite_loot::validate::{Field, fields, report as report_lines};
use calcite_loot::{LootCondition, LootData};

use crate::definition::{Instance, Trigger};

const ENTITY: &str = "minecraft:advancement_entity";
const LOCATION: &str = "minecraft:advancement_location";
const BLOCK_USE: &str = "minecraft:block_use";

pub fn report(criteria: &[(String, Instance)], data: &LootData) -> Option<String> {
    let mut found = Vec::new();
    for (name, instance) in criteria {
        collect(name, instance, &mut found);
    }
    let problems = fields(data, &found);
    (!problems.is_empty()).then(|| report_lines(&problems))
}

fn collect<'a>(name: &str, instance: &'a Instance, found: &mut Vec<Field<'a>>) {
    held(name, "player", ENTITY, instance.player.as_ref(), found);
    match &instance.trigger {
        Trigger::Location(player) => held(name, "player", ENTITY, player.as_ref(), found),
        Trigger::FishingRodHooked { entity, .. } | Trigger::PlayerHurtEntity { entity, .. } => held(name, "entity", ENTITY, entity.as_ref(), found),
        Trigger::TargetHit { projectile, .. } => held(name, "projectile", ENTITY, projectile.as_ref(), found),
        Trigger::ItemUsedOnBlock(location) | Trigger::AllayDropItemOnBlock(location) | Trigger::PlacedBlock(location) | Trigger::AnyBlockUse(location) => {
            held(name, "location", LOCATION, location.as_ref(), found);
        }
        Trigger::DefaultBlockUse(location) => held(name, "location", BLOCK_USE, location.as_ref(), found),
        Trigger::KilledEntity(kill) | Trigger::KilledByEntity(kill) | Trigger::KillMobNearSculkCatalyst(kill) => held(name, "entity", ENTITY, kill.entity.first(), found),
        Trigger::BredAnimals { parent, partner, child } => {
            held(name, "parent", ENTITY, parent.first(), found);
            held(name, "partner", ENTITY, partner.first(), found);
            held(name, "child", ENTITY, child.first(), found);
        }
        Trigger::FallAfterExplosion { cause, .. } => held(name, "cause", ENTITY, cause.first(), found),
        Trigger::InteractedWithEntity { entity, .. }
        | Trigger::ThrownItemPickedUpByEntity { entity, .. }
        | Trigger::ThrownItemPickedUpByPlayer { entity, .. }
        | Trigger::ShearedEquipment { entity, .. } => held(name, "entity", ENTITY, entity.first(), found),
        Trigger::TameAnimal(entity) | Trigger::SummonedEntity(entity) => held(name, "entity", ENTITY, entity.first(), found),
        Trigger::VillagerTrade { villager, .. } => held(name, "villager", ENTITY, villager.first(), found),
        Trigger::LightningStrike { lightning, bystander } => {
            held(name, "lightning", ENTITY, lightning.first(), found);
            held(name, "bystander", ENTITY, bystander.first(), found);
        }
        Trigger::EffectsChanged { source, .. } => held(name, "source", ENTITY, source.first(), found),
        Trigger::CuredZombieVillager { zombie, villager } => {
            held(name, "zombie", ENTITY, zombie.first(), found);
            held(name, "villager", ENTITY, villager.first(), found);
        }
        Trigger::ChanneledLightning(victims) | Trigger::KilledByArrow { victims, .. } => {
            for (index, victim) in victims.iter().enumerate() {
                found.push(Field { path: format!("{name}.victims[{index}]"), set: ENTITY, condition: victim, entered: false });
            }
        }
        _ => {}
    }
}

fn held<'a>(name: &str, field: &str, set: &'static str, condition: Option<&'a LootCondition>, found: &mut Vec<Field<'a>>) {
    if let Some(condition) = condition {
        found.push(Field { path: format!("{name}.{field}"), set, condition, entered: true });
    }
}
