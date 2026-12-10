use super::common::SOUND_EVENT;
use crate::schema::{Preset, Schema, defaulted, float_range, optional};

const VOLUME: Schema = float_range(1.0E-5, 10.0);
const PITCH: Schema = float_range(1.0E-5, 2.0);

pub const BLOCK_SOUND_SET: Schema = Schema::Record(&[
    defaulted("volume", &VOLUME, Preset::Float(1.0)),
    defaulted("pitch", &PITCH, Preset::Float(1.0)),
    optional("break_sound", &SOUND_EVENT),
    optional("step_sound", &SOUND_EVENT),
    optional("place_sound", &SOUND_EVENT),
    optional("hit_sound", &SOUND_EVENT),
    optional("fall_sound", &SOUND_EVENT),
]);
