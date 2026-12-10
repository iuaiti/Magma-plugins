use super::bounds::DOUBLE_BOUNDS;
use super::common::{ASSET_ID, SOUND_EVENT};
use crate::schema::{Dispatch, Field, INT, Kinds, Preset, Schema, case, defaulted, inline, list, optional, required};

const SPAWN_CONDITION: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:spawn_condition_type"),
    cases: &[
        case("minecraft:structure", &Schema::Record(&[required("structures", &Schema::HolderSet("minecraft:worldgen/structure"))])),
        case("minecraft:moon_brightness", &Schema::Record(&[required("range", &DOUBLE_BOUNDS)])),
        case("minecraft:biome", &Schema::Record(&[required("biomes", &Schema::HolderSet("minecraft:worldgen/biome"))])),
    ],
});

const SELECTOR: Schema = Schema::Record(&[optional("condition", &SPAWN_CONDITION), required("priority", &INT)]);
const SELECTORS: Schema = list(&SELECTOR);
const SPAWN_CONDITIONS: Field = required("spawn_conditions", &SELECTORS);
const BABY_ASSET: Field = required("baby_asset_id", &Schema::Identifier);

const TWO_MODELS: Schema = Schema::Enum(&["normal", "cold"]);
const THREE_MODELS: Schema = Schema::Enum(&["normal", "cold", "warm"]);
const NAUTILUS_MODELS: Schema = Schema::Enum(&["normal", "warm"]);
const TWO_MODEL_TEXTURE: Schema = Schema::Record(&[defaulted("model", &TWO_MODELS, Preset::Str("normal")), ASSET_ID]);
const THREE_MODEL_TEXTURE: Schema = Schema::Record(&[defaulted("model", &THREE_MODELS, Preset::Str("normal")), ASSET_ID]);
const NAUTILUS_MODEL_TEXTURE: Schema = Schema::Record(&[defaulted("model", &NAUTILUS_MODELS, Preset::Str("normal")), ASSET_ID]);

const WOLF_ASSETS: Schema = Schema::Record(&[required("wild", &Schema::Identifier), required("tame", &Schema::Identifier), required("angry", &Schema::Identifier)]);

pub const WOLF_VARIANT: Schema = Schema::Record(&[required("assets", &WOLF_ASSETS), required("baby_assets", &WOLF_ASSETS), SPAWN_CONDITIONS]);
pub const WOLF_VARIANT_NETWORK: Schema = Schema::Record(&[required("assets", &WOLF_ASSETS), required("baby_assets", &WOLF_ASSETS)]);
pub const PIG_VARIANT: Schema = Schema::Record(&[inline(&TWO_MODEL_TEXTURE), BABY_ASSET, SPAWN_CONDITIONS]);
pub const PIG_VARIANT_NETWORK: Schema = Schema::Record(&[inline(&TWO_MODEL_TEXTURE), BABY_ASSET]);
pub const COW_VARIANT: Schema = Schema::Record(&[inline(&THREE_MODEL_TEXTURE), BABY_ASSET, SPAWN_CONDITIONS]);
pub const COW_VARIANT_NETWORK: Schema = Schema::Record(&[inline(&THREE_MODEL_TEXTURE), BABY_ASSET]);
pub const ZOMBIE_NAUTILUS_VARIANT: Schema = Schema::Record(&[inline(&NAUTILUS_MODEL_TEXTURE), SPAWN_CONDITIONS]);
pub const ZOMBIE_NAUTILUS_VARIANT_NETWORK: Schema = Schema::Record(&[inline(&NAUTILUS_MODEL_TEXTURE)]);
pub const CAT_VARIANT: Schema = Schema::Record(&[ASSET_ID, BABY_ASSET, SPAWN_CONDITIONS]);
pub const CAT_VARIANT_NETWORK: Schema = Schema::Record(&[ASSET_ID, BABY_ASSET]);
pub const FROG_VARIANT: Schema = Schema::Record(&[ASSET_ID, SPAWN_CONDITIONS]);
pub const FROG_VARIANT_NETWORK: Schema = Schema::Record(&[ASSET_ID]);

const WOLF_SOUNDS: Schema = Schema::Record(&[
    optional("ambient_sound", &SOUND_EVENT),
    optional("death_sound", &SOUND_EVENT),
    optional("growl_sound", &SOUND_EVENT),
    optional("hurt_sound", &SOUND_EVENT),
    optional("pant_sound", &SOUND_EVENT),
    optional("whine_sound", &SOUND_EVENT),
    optional("step_sound", &SOUND_EVENT),
]);
const CAT_SOUNDS: Schema = Schema::Record(&[
    optional("ambient_sound", &SOUND_EVENT),
    optional("stray_ambient_sound", &SOUND_EVENT),
    optional("hiss_sound", &SOUND_EVENT),
    optional("hurt_sound", &SOUND_EVENT),
    optional("death_sound", &SOUND_EVENT),
    optional("eat_sound", &SOUND_EVENT),
    optional("beg_for_food_sound", &SOUND_EVENT),
    optional("purr_sound", &SOUND_EVENT),
    optional("purreow_sound", &SOUND_EVENT),
]);
const PIG_SOUNDS: Schema = Schema::Record(&[
    optional("ambient_sound", &SOUND_EVENT),
    optional("hurt_sound", &SOUND_EVENT),
    optional("death_sound", &SOUND_EVENT),
    optional("step_sound", &SOUND_EVENT),
    optional("eat_sound", &SOUND_EVENT),
]);
const CHICKEN_SOUNDS: Schema = Schema::Record(&[
    optional("ambient_sound", &SOUND_EVENT),
    optional("hurt_sound", &SOUND_EVENT),
    optional("death_sound", &SOUND_EVENT),
    optional("step_sound", &SOUND_EVENT),
]);

pub const WOLF_SOUND_VARIANT: Schema = Schema::Record(&[required("adult_sounds", &WOLF_SOUNDS), required("baby_sounds", &WOLF_SOUNDS)]);
pub const CAT_SOUND_VARIANT: Schema = Schema::Record(&[required("adult_sounds", &CAT_SOUNDS), required("baby_sounds", &CAT_SOUNDS)]);
pub const PIG_SOUND_VARIANT: Schema = Schema::Record(&[required("adult_sounds", &PIG_SOUNDS), required("baby_sounds", &PIG_SOUNDS)]);
pub const CHICKEN_SOUND_VARIANT: Schema = Schema::Record(&[required("adult_sounds", &CHICKEN_SOUNDS), required("baby_sounds", &CHICKEN_SOUNDS)]);
pub const COW_SOUND_VARIANT: Schema = CHICKEN_SOUNDS;
