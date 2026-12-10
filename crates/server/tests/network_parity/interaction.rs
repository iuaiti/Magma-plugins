use std::cell::Cell;

use calcite_data::Direction;
use calcite_protocol::play::{
    self, ActionRequest, BlockHit, ItemAction, MovePlayer, UseItemOnRequest, UseItemRequest, pack_position,
};

use super::pair::Pair;

pub const MAIN_HAND: i32 = 0;
pub const OFF_HAND: i32 = 1;
pub const SPAWN_AWAY: &str = "setworldspawn -100 -60 -100";
pub const SETUP: &[&str] = &["gamerule random_tick_speed 0", SPAWN_AWAY];
const TOP_CENTER: [f32; 3] = [0.5, 1.0, 0.5];
const RANDOM_PITCH_SOUNDS: [&str; 89] = [
    "minecraft:entity.turtle.egg_break",
    "minecraft:entity.fish.swim",
    "minecraft:entity.generic.swim",
    "minecraft:entity.hostile.swim",
    "minecraft:entity.hostile.splash",
    "minecraft:entity.dolphin.swim",
    "minecraft:entity.dolphin.splash",
    "minecraft:entity.turtle.swim",
    "minecraft:entity.armadillo.roll",
    "minecraft:entity.goat.prepare_ram",
    "minecraft:entity.goat.screaming.prepare_ram",
    "minecraft:entity.armadillo.scute_drop",
    "minecraft:entity.iron_golem.repair",
    "minecraft:entity.snow_golem.shoot",
    "minecraft:entity.armadillo.unroll_finish",
    "minecraft:entity.armadillo.hurt_reduced",
    "minecraft:item.shield.block",
    "minecraft:item.shield.break",
    "minecraft:block.cave_vines.pick_berries",
    "minecraft:block.sweet_berry_bush.pick_berries",
    "minecraft:entity.arrow.shoot",
    "minecraft:entity.arrow.hit",
    "minecraft:item.crossbow.hit",
    "minecraft:item.trident.hit_ground",
    "minecraft:item.crossbow.shoot",
    "minecraft:item.crossbow.loading_end",
    "minecraft:entity.wind_charge.throw",
    "minecraft:entity.lingering_potion.throw",
    "minecraft:entity.splash_potion.throw",
    "minecraft:entity.fishing_bobber.throw",
    "minecraft:entity.fishing_bobber.retrieve",
    "minecraft:entity.snowball.throw",
    "minecraft:entity.ice_ball.throw",
    "minecraft:entity.ice_ball.break",
    "minecraft:entity.donkey.chest",
    "minecraft:entity.llama.chest",
    "minecraft:entity.mule.chest",
    "minecraft:entity.ender_pearl.throw",
    "minecraft:entity.experience_bottle.throw",
    "minecraft:entity.ender_eye.launch",
    "minecraft:entity.generic.burn",
    "minecraft:entity.generic.extinguish_fire",
    "minecraft:entity.generic.splash",
    "minecraft:entity.player.splash",
    "minecraft:entity.player.splash.high_speed",
    "minecraft:entity.player.swim",
    "minecraft:item.flintandsteel.use",
    "minecraft:item.firecharge.use",
    "minecraft:entity.blaze.shoot",
    "minecraft:entity.generic.drink",
    "minecraft:item.honey_bottle.drink",
    "minecraft:entity.player.burp",
    "minecraft:block.wooden_door.open",
    "minecraft:block.wooden_door.close",
    "minecraft:block.wooden_trapdoor.open",
    "minecraft:block.wooden_trapdoor.close",
    "minecraft:block.iron_trapdoor.open",
    "minecraft:block.iron_trapdoor.close",
    "minecraft:block.fence_gate.open",
    "minecraft:block.fence_gate.close",
    "minecraft:block.chest.open",
    "minecraft:block.chest.close",
    "minecraft:block.copper_chest.open",
    "minecraft:block.copper_chest.close",
    "minecraft:block.copper_chest_weathered.open",
    "minecraft:block.copper_chest_weathered.close",
    "minecraft:block.copper_chest_oxidized.open",
    "minecraft:block.copper_chest_oxidized.close",
    "minecraft:block.barrel.open",
    "minecraft:block.barrel.close",
    "minecraft:block.ender_chest.open",
    "minecraft:block.ender_chest.close",
    "minecraft:block.shulker_box.open",
    "minecraft:block.shulker_box.close",
    "minecraft:block.piston.extend",
    "minecraft:block.piston.contract",
    "minecraft:block.enchantment_table.use",
    "minecraft:block.tripwire.detach",
    "minecraft:block.sculk_sensor.clicking",
    "minecraft:block.sculk_sensor.clicking_stop",
    "minecraft:block.sculk_catalyst.bloom",
    "minecraft:entity.boat.paddle_water",
    "minecraft:entity.boat.paddle_land",
    "minecraft:block.amethyst_block.chime",
    "minecraft:block.big_dripleaf.tilt_down",
    "minecraft:block.big_dripleaf.tilt_up",
    "minecraft:item.bundle.insert",
    "minecraft:item.bundle.remove_one",
    "minecraft:item.bundle.drop_contents",
];

pub fn random_pitch(event: &str) -> bool {
    RANDOM_PITCH_SOUNDS.contains(&event)
}

pub fn set_up(pair: &mut Pair, lines: &[&str]) {
    pair.run_console_answered(lines);
}

#[derive(Default)]
pub struct Sequence(Cell<i32>);

impl Sequence {
    pub fn starting_at(first: i32) -> Sequence {
        Sequence(Cell::new(first - 1))
    }

    pub fn next(&self) -> i32 {
        let next = self.0.get() + 1;
        self.0.set(next);
        next
    }

    pub fn dig(&self, action: ItemAction, pos: [i32; 3], direction: Direction) -> Vec<u8> {
        play::player_action(&ActionRequest {
            action,
            position: pack_position(pos),
            direction: direction as u8,
            sequence: self.next(),
        })
    }

    pub fn start(&self, pos: [i32; 3]) -> Vec<u8> {
        self.dig(ItemAction::StartDestroyBlock, pos, Direction::Up)
    }

    pub fn stop(&self, pos: [i32; 3]) -> Vec<u8> {
        self.dig(ItemAction::StopDestroyBlock, pos, Direction::Up)
    }

    pub fn abort(&self, pos: [i32; 3]) -> Vec<u8> {
        self.dig(ItemAction::AbortDestroyBlock, pos, Direction::Up)
    }

    pub fn click(&self, hand: i32, pos: [i32; 3], direction: Direction, cursor: [f32; 3]) -> Vec<u8> {
        play::use_item_on(&UseItemOnRequest {
            hand,
            hit: BlockHit {
                pos,
                direction,
                cursor,
                inside: false,
                world_border: false,
            },
            sequence: self.next(),
        })
    }

    pub fn place_on_top(&self, ground: [i32; 3]) -> Vec<u8> {
        self.click(MAIN_HAND, ground, Direction::Up, TOP_CENTER)
    }

    pub fn place_beside(&self, against: [i32; 3], face: Direction, height: f32) -> Vec<u8> {
        let [x, y, z] = face.offset();
        let cursor = [x, y, z].map(|step| 0.5 + 0.5 * step as f32);
        self.click(MAIN_HAND, against, face, [cursor[0], height, cursor[2]])
    }

    pub fn use_item(&self, hand: i32, rotation: [f32; 2]) -> Vec<u8> {
        play::use_item(&UseItemRequest {
            hand,
            sequence: self.next(),
            yaw: rotation[0],
            pitch: rotation[1],
        })
    }
}

pub fn single(action: ItemAction) -> Vec<u8> {
    play::player_action(&ActionRequest {
        action,
        position: 0,
        direction: 0,
        sequence: 0,
    })
}

pub fn turn(rotation: [f32; 2], on_ground: bool) -> [Vec<u8>; 2] {
    let movement = MovePlayer {
        position: None,
        rotation: Some(rotation),
        on_ground,
        horizontal_collision: false,
    };
    [play::move_player(&movement), play::client_tick_end()]
}

pub fn select(slot: i16) -> Vec<u8> {
    play::set_carried_item(slot)
}
