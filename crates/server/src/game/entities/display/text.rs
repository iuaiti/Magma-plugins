use calcite_data::data_serializers::COMPONENT;
use calcite_data::entity_data_ids::{
    TEXT_DISPLAY_DATA_BACKGROUND_COLOR_ID, TEXT_DISPLAY_DATA_LINE_WIDTH_ID, TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, TEXT_DISPLAY_DATA_TEXT_ID,
    TEXT_DISPLAY_DATA_TEXT_OPACITY_ID,
};
use calcite_nbt::Tag;
use calcite_protocol::play::EntityValue;

use super::DisplayState;
use crate::game::Game;
use crate::game::commands::{CommandSource, Target, View};
use crate::game::component::{self, Component, Decoding};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::load_codecs::named;
use crate::game::entities::save::Fields as SavedFields;
use crate::game::value_input::Input;
use crate::log;

const DEFAULT_LINE_WIDTH: i32 = 200;
const DEFAULT_OPACITY: i8 = -1;
const DEFAULT_BACKGROUND: i32 = 0x4000_0000;
const SHADOW: u8 = 1;
const SEE_THROUGH: u8 = 2;
const DEFAULT_BACKGROUND_FLAG: u8 = 4;
const ALIGN_LEFT: u8 = 8;
const ALIGN_RIGHT: u8 = 16;
const ALIGNMENTS: [&str; 3] = ["center", "left", "right"];
const CENTER: usize = 0;
const LEFT: usize = 1;
const RIGHT: usize = 2;
const FLAGS: [(&str, u8); 3] = [("shadow", SHADOW), ("see_through", SEE_THROUGH), ("default_background", DEFAULT_BACKGROUND_FLAG)];

pub struct TextState {
    text: Component,
    unresolved: Option<Component>,
}

impl TextState {
    pub fn new() -> TextState {
        TextState { text: Component::empty(), unresolved: None }
    }
}

fn state(entity: &Entity) -> Option<&TextState> {
    match &entity.behavior {
        Behavior::Display(DisplayState::Text(text)) => Some(&**text),
        _ => None,
    }
}

fn state_mut(entity: &mut Entity) -> Option<&mut TextState> {
    match &mut entity.behavior {
        Behavior::Display(DisplayState::Text(text)) => Some(&mut **text),
        _ => None,
    }
}

fn alignment(flags: u8) -> usize {
    if flags & ALIGN_LEFT != 0 {
        LEFT
    } else if flags & ALIGN_RIGHT != 0 {
        RIGHT
    } else {
        CENTER
    }
}

pub fn load(entity: &mut Entity, input: &mut Input) {
    let line_width = input.int_or("line_width", DEFAULT_LINE_WIDTH);
    entity.data.set(TEXT_DISPLAY_DATA_LINE_WIDTH_ID, EntityValue::Int(line_width));
    let opacity = input.byte_or("text_opacity", DEFAULT_OPACITY);
    entity.data.set(TEXT_DISPLAY_DATA_TEXT_OPACITY_ID, EntityValue::Byte(opacity as u8));
    let background = input.int_or("background", DEFAULT_BACKGROUND);
    entity.data.set(TEXT_DISPLAY_DATA_BACKGROUND_COLOR_ID, EntityValue::Int(background));
    let mut flags = 0;
    for (name, flag) in FLAGS {
        if input.boolean_or(name, false) {
            flags |= flag;
        }
    }
    match input.read("alignment", |tag| named(tag, &ALIGNMENTS)) {
        Some(LEFT) => flags |= ALIGN_LEFT,
        Some(RIGHT) => flags |= ALIGN_RIGHT,
        _ => {}
    }
    entity.data.set(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, EntityValue::Byte(flags));
    let text = input.read("text", |tag| component::decode(&Decoding::new(), tag));
    if let (Some(text), Some(state)) = (text, state_mut(entity)) {
        state.unresolved = Some(text);
    }
}

pub fn save(entity: &Entity, fields: SavedFields, put: &mut dyn FnMut(&str, Tag)) {
    let Some(state) = state(entity) else {
        return;
    };
    if fields.wants("text") {
        put("text", component::encode(&state.text));
    }
    put("line_width", Tag::Int(entity.data.int(TEXT_DISPLAY_DATA_LINE_WIDTH_ID)));
    put("background", Tag::Int(entity.data.int(TEXT_DISPLAY_DATA_BACKGROUND_COLOR_ID)));
    put("text_opacity", Tag::Byte(entity.data.byte(TEXT_DISPLAY_DATA_TEXT_OPACITY_ID) as i8));
    let flags = entity.data.byte(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID);
    for (name, flag) in FLAGS {
        put(name, Tag::Byte(i8::from(flags & flag != 0)));
    }
    put("alignment", Tag::String(ALIGNMENTS[alignment(flags)].to_owned()));
}

pub(in crate::game) fn text(entity: &Entity) -> Option<&Component> {
    state(entity).map(|s| &s.text)
}

pub(in crate::game) fn set_text(entity: &mut Entity, text: Component) {
    entity.data.set(TEXT_DISPLAY_DATA_TEXT_ID, EntityValue::Component(i32::from(COMPONENT), component::encode(&text)));
    if let Some(state) = state_mut(entity) {
        state.text = text;
    }
}

impl Game {
    fn resolved_display_text(&self, level: usize, entity: &Entity) -> Option<Option<Component>> {
        let text = state(entity)?.unresolved.as_ref()?;
        let source = CommandSource::name_resolution(Target::Entity(level, entity.id), View::Entity(level, entity), &self.shared);
        match self.resolve_component(&source, text) {
            Ok(resolved) => Some(Some(resolved)),
            Err(_) => {
                log::warn(&format!("Failed to parse display entity text Optional[{}]", component::encode(text)));
                Some(None)
            }
        }
    }

    pub(in crate::game) fn is_arriving(&self, target: Target) -> bool {
        matches!((self.arriving, target), (Some((level, id)), Target::Entity(other_level, other)) if level == other_level && id == other)
    }

    pub(in crate::game) fn resolve_arrived_display_text(&mut self, level: usize, id: i32) {
        self.arriving = Some((level, id));
        self.resolve_merged_display_text(level, id);
        self.arriving = None;
    }

    pub(in crate::game) fn resolve_merged_display_text(&mut self, level: usize, id: i32) {
        let Some(resolved) = self.entities[level].get(id).and_then(|entity| self.resolved_display_text(level, entity)) else {
            return;
        };
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        if let Some(state) = state_mut(entity) {
            state.unresolved = None;
        }
        if let Some(text) = resolved {
            set_text(entity, text);
        }
    }
}
