use calcite_data::entity_is;
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_protocol::play;

use super::falling::{cause_fall_damage, fall_voice_of};
use super::hurt::Place;
use super::state;
use super::voice::sound_id;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::fall_blocks::Trampled;
use crate::game::fall_rules::{FallOn, block_fall_sound, powder_snow_landing_is_loud, trampling_size};
use crate::game::play::body::Footstep;

const HONEY_SLIDE: &str = "minecraft:block.honey_block.slide";
const HONEY_EVENT: u8 = 54;
const ZOMBIE: &str = "Zombie";
const EGG_SPARED: [&str; 2] = ["Turtle", "Bat"];

pub fn fall_on_block(entity: &mut Entity, fall: FallOn, pos: [i32; 3], place: &Place, effects: &mut Vec<Effect>) {
    match fall {
        FallOn::Damage(impact) => {
            cause_fall_damage(entity, &impact, place, effects);
        }
        FallOn::Honey(impact) => {
            play_sound(entity, sound_id(HONEY_SLIDE), 1.0, 1.0, effects);
            effects.push(Effect::ToTrackers(play::entity_event(entity.id, HONEY_EVENT)));
            if cause_fall_damage(entity, &impact, place, effects)
                && let Some(sound) = block_fall_sound(place.world.block_state(place.level, pos))
            {
                play_sound(entity, sound.event, sound.volume, sound.pitch, effects);
            }
        }
        FallOn::Trample(impact) => {
            let size = entity.size();
            if place.world.rules.boolean(MOB_GRIEFING) && trampling_size(size.width, size.height) {
                effects.push(Effect::Trample(Trampled { pos, trampler: entity.uuid, lifted: false }, impact.distance));
            } else {
                effects.push(Effect::LevelRoll);
            }
            cause_fall_damage(entity, &impact, place, effects);
        }
        FallOn::Egg(impact) => {
            if !entity_is(entity.kind, ZOMBIE) && may_crack_egg(entity, place) {
                effects.push(Effect::CrackEgg(pos));
            }
            cause_fall_damage(entity, &impact, place, effects);
        }
        FallOn::PowderSnow(distance) => {
            if let Some(big) = powder_snow_landing_is_loud(distance) {
                let voice = fall_voice_of(entity, big);
                play_sound(entity, sound_id(voice), 1.0, 1.0, effects);
            }
        }
        FallOn::Nothing => {}
    }
}

fn may_crack_egg(entity: &Entity, place: &Place) -> bool {
    !EGG_SPARED.iter().any(|class| entity_is(entity.kind, class)) && place.world.rules.boolean(MOB_GRIEFING)
}

fn play_sound(entity: &Entity, sound: impl Into<calcite_data::SoundEvent>, volume: f32, pitch: f32, effects: &mut Vec<Effect>) {
    if entity.data.boolean(SILENT) {
        return;
    }
    let source = state(entity).expect("only mobs fall as mobs").sound_source();
    effects.push(Effect::Sound(Footstep { sound: sound.into(), volume, pitch, position: entity.body.position }, source));
}
