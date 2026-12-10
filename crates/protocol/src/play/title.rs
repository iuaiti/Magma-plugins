use calcite_data::packets::play::clientbound;
use calcite_nbt::Tag;

use crate::writer::PacketWriter;

pub fn set_title_text(text: &Tag) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_TITLE_TEXT).nbt(text).finish()
}

pub fn set_subtitle_text(text: &Tag) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_SUBTITLE_TEXT).nbt(text).finish()
}

pub fn set_action_bar_text(text: &Tag) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_ACTION_BAR_TEXT).nbt(text).finish()
}

pub fn set_titles_animation(fade_in: i32, stay: i32, fade_out: i32) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_TITLES_ANIMATION)
        .i32(fade_in)
        .i32(stay)
        .i32(fade_out)
        .finish()
}

pub fn clear_titles(reset_times: bool) -> Vec<u8> {
    PacketWriter::new(clientbound::CLEAR_TITLES).bool(reset_times).finish()
}

pub fn tab_list(header: &Tag, footer: &Tag) -> Vec<u8> {
    PacketWriter::new(clientbound::TAB_LIST)
        .nbt(header)
        .nbt(footer)
        .finish()
}
