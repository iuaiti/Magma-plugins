use calcite_data::{Block, BlockState, CauldronKind, PlaceRule, ProjectileHitRule, RedstoneRule, ShapeRule, UseRule};
use calcite_worldgen::feature::survive::can_survive;

use super::super::game_events::{is_catalyst, is_shrieker};
use super::super::frogspawn::is_frogspawn;
use super::super::hatching::{is_sniffer_egg, is_turtle_egg};
use super::super::golem_building::is_pumpkin_head;
use super::super::creaking_heart::is_creaking_heart;
use super::super::eyeblossom::is_eyeblossom;
use super::super::potent_sulfur::is_potent_sulfur;
use super::super::plants::is_chorus;
use super::super::rails::is_rail_block;
use super::super::redstone::Orientation;
use super::super::weathering::is_frosted_ice;
use super::{Level, Pos, UPDATE_LIMIT};

const BRUSHABLE_DELAY: i32 = 2;

impl Level {
    pub(in crate::world) fn handle_neighbor_changed(&mut self, state: BlockState, pos: Pos, source: Block, orientation: Option<Orientation>, moved: bool) {
        if state.is_liquid_block() {
            self.liquid_neighbor_changed(state, pos);
        } else if is_rail_block(state) {
            self.rail_neighbor_changed(state, pos, source, moved);
        } else if is_frosted_ice(state.block()) {
            self.frosted_ice_neighbor_changed(state, pos, source);
        } else if state.block().projectile_hit_rule() == ProjectileHitRule::BigDripleaf {
            self.dripleaf_neighbor_changed(state, pos);
        } else if state.block().shape_rule() == ShapeRule::Jukebox {
            self.jukebox_neighbor_changed(state, pos);
        } else {
            self.redstone_neighbor_changed(state, pos, source, orientation);
        }
    }

    pub(in crate::world) fn tick_block(&mut self, state: BlockState, pos: Pos) {
        match state.block().shape_rule() {
            ShapeRule::Liquid => self.liquid_tick(state, pos),
            ShapeRule::BubbleColumn => self.bubble_column_tick(state, pos),
            ShapeRule::Falling | ShapeRule::ConcretePowder => self.falling_tick(state, pos),
            ShapeRule::Scaffolding => self.scaffolding_tick(state, pos),
            ShapeRule::Brushable => self.brushable_tick(state, pos),
            ShapeRule::HangingMoss => {
                if !can_survive(state, self, pos) {
                    self.destroy_block(pos, true, UPDATE_LIMIT);
                }
            }
            ShapeRule::Speleothem => self.speleothem_tick(state, pos),
            _ if state.block().redstone_rule() == RedstoneRule::DetectorRail => self.detector_rail_tick(state, pos),
            _ if state.block().use_rule() == UseRule::Composter => self.composter_tick(state, pos),
            _ if is_frosted_ice(state.block()) => self.frosted_ice_tick(state, pos),
            _ if is_chorus(state.block()) => self.chorus_tick(state, pos),
            _ if is_frogspawn(state.block()) => self.frogspawn_tick(state, pos),
            _ if is_sniffer_egg(state.block()) => self.sniffer_egg_tick(state, pos),
            _ if is_creaking_heart(state.block()) => self.creaking_heart_tick(state, pos),
            _ if is_eyeblossom(state.block()) => self.eyeblossom_tick(state, pos),
            _ if state.block().place_rule() == PlaceRule::DirtPath => self.turn_path_to_dirt(state, pos),
            _ if is_shrieker(state.block()) => self.sculk_shrieker_tick(state, pos),
            _ if is_catalyst(state.block()) => self.sculk_catalyst_tick(state, pos),
            _ if state.block().projectile_hit_rule() == ProjectileHitRule::BigDripleaf => self.dripleaf_tick(state, pos),
            _ if state.block().cauldron() != CauldronKind::None => self.cauldron_drip_tick(state, pos),
            _ => self.redstone_tick(state, pos),
        }
        self.recheck_openers(pos);
    }

    pub(in crate::world) fn on_place(&mut self, state: BlockState, pos: Pos, old: BlockState, moved: bool) {
        if state.block().fall_delay().is_some() {
            self.schedule_fall(state, pos);
        } else if state.block().shape_rule() == ShapeRule::Scaffolding {
            self.schedule_scaffolding(state, pos);
        } else if state.block().shape_rule() == ShapeRule::Brushable {
            self.schedule_tick(pos, state.block(), BRUSHABLE_DELAY);
        } else if state.is_liquid_block() {
            self.liquid_placed(state, pos);
        } else if is_rail_block(state) {
            self.rail_placed(state, pos, old, moved);
        } else if is_frosted_ice(state.block()) {
            self.frosted_ice_placed(pos);
        } else if is_frogspawn(state.block()) {
            self.frogspawn_placed(state, pos);
        } else if is_turtle_egg(state.block()) {
            self.turtle_egg_placed(pos);
        } else if is_sniffer_egg(state.block()) {
            self.sniffer_egg_placed(state, pos);
        } else if is_pumpkin_head(state) {
            self.carved_pumpkin_placed(state, pos, old);
        } else if is_potent_sulfur(state.block()) {
            self.potent_sulfur_placed(state, pos);
        } else if state.block().use_rule() == UseRule::Composter {
            self.composter_placed(state, pos);
        } else {
            self.redstone_placed(state, pos, old);
        }
    }

    pub(in crate::world) fn affect_neighbors_after_removal(&mut self, state: BlockState, pos: Pos, moved: bool) {
        if is_rail_block(state) {
            self.rail_removed(state, pos, moved);
        } else {
            self.redstone_removed(state, pos, moved);
        }
    }

    pub(in crate::world) fn update_indirect_neighbour_shapes(&mut self, state: BlockState, pos: Pos, flags: u32, limit: i32) {
        if state.block().redstone_rule() == RedstoneRule::Wire {
            self.wire_indirect_shapes(state, pos, flags, limit);
        }
    }
}
