use calcite_items::ItemStack;

use super::super::conversion::{Shearing, Shorn};
use super::super::interact::{Held, Interacted, Interactor, Swing, held_is, sheared_by};
use super::super::voice::sound_id;
use super::Hostile;
use super::super::{MobKind, state};
use super::skeleton::{Breed, set_sheared, sheared};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::{Effect, Heard};
use crate::game::play::body::Footstep;
use crate::game::sounds::PLAYERS;

const SHEARS: &str = "minecraft:shears";
const SHEAR_SOUND: &str = "minecraft:entity.bogged.shear";
const SHEARING_TABLE: &str = "minecraft:shearing/bogged";

pub fn ready_for_shearing(entity: &Entity) -> bool {
    let bogged = state(entity).is_some_and(|mob| matches!(&mob.kind, MobKind::Hostile(Hostile::Skeleton(skeleton)) if skeleton.breed == Breed::Bogged));
    bogged && !sheared(&entity.data)
}

pub fn shear_with(entity: &Entity, player: &Interactor) -> Option<Interacted> {
    if !held_is(player.held, SHEARS) || !ready_for_shearing(entity) {
        return None;
    }
    Some(Interacted {
        swing: Some(Swing::Predicted),
        held: Held::Worn,
        effects: shear_effects(entity, PLAYERS, player.held).into_iter().chain([sheared_by(entity, player)]).collect(),
    })
}

pub fn shear_effects(entity: &Entity, source: i32, tool: &ItemStack) -> Vec<Effect> {
    let sound = Footstep { sound: sound_id(SHEAR_SOUND).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    let heard = Heard { sound, source, entity: true, except: None };
    let height = f64::from(entity.size().height);
    let shearing = Shearing { table: SHEARING_TABLE, tool: tool.clone(), shorn: Shorn::Dropped(height) };
    vec![Effect::Heard(heard), Effect::Shear(Box::new(shearing))]
}

pub fn mark_sheared(entity: &mut Entity) {
    if ready_for_shearing(entity) {
        set_sheared(&mut entity.data, true);
    }
}
