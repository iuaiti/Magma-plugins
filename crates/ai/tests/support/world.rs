use std::collections::{HashMap, HashSet};

use calcite_ai::{
    AnimalGlimpse, AnimalView, Controlled, Controls, Fluid, Glimpse, Home, Hops, LavaSeekerView, MobView, PlayerGlimpse,
    Sensing,
};
use calcite_random::{LegacyRandom, RandomSource};

use super::{TestMob, carrot_age, garden, obstacle};

const MIN_Y: i32 = -64;
const MAX_Y: i32 = 319;
const PIG_EYE: f32 = 0.765;
const PIG_HALF_WIDTH: f64 = 0.45;
const PIG_HEIGHT: f64 = 0.9;
const PLAYER_EYE: f32 = 1.62;
const PLAYER_WIDTH: f32 = 0.6;
const PLAYER_HEIGHT: f32 = 1.8;
const PIG_SIZE: f32 = 0.9;
const FLOAT_JUMP_THRESHOLD: f64 = 0.4;
const TEMPT_RANGE: f64 = 10.0;
const SEA_TOP: i32 = 6;
pub const GRASS_EVENT: i32 = 2001;
pub const BLOCK_CLIENTS: i32 = 2;

pub fn bits64(value: f64) -> String {
    (value.to_bits() as i64).to_string()
}

pub struct Pig {
    pub id: i32,
    pub position: [f64; 3],
    pub age: i32,
    pub in_love: bool,
    pub alive: bool,
    pub panicking: bool,
}

pub struct Player {
    pub id: i32,
    pub position: [f64; 3],
    pub rotation: [f32; 2],
    pub spectator: bool,
    pub alive: bool,
    pub visibility: f64,
    pub hands: [u32; 2],
    pub creative: bool,
}

impl Player {
    pub fn glimpse(&self) -> PlayerGlimpse {
        PlayerGlimpse {
            glimpse: Glimpse {
                id: self.id,
                position: self.position,
                eye_y: self.position[1] + f64::from(PLAYER_EYE),
                rotation: self.rotation,
                alive: self.alive,
                size: [PLAYER_WIDTH, PLAYER_HEIGHT],
            },
            spectator: self.spectator,
            seen_by_anyone: !self.spectator && self.alive,
            visibility: self.visibility,
            vehicle: None,
            hands: self.hands,
            selected: 0,
            invulnerable: self.creative,
            creative: self.creative,
            adventure: false,
            known_movement: [0.0; 3],
            uuid: 0,
            sprinting: false,
            swimming: false,
            hero: false,
            discrete: false,
            in_water: false,
            head: 0,
            head_rotation: 0.0,
            held_item: None,
            walks_on_powder_snow: false,
            fall_distance: 0.0,
            drives_forward: false,
        }
    }
}

pub struct World {
    pub id: i32,
    pub tick_count: i32,
    pub no_action_time: i32,
    pub body: TestMob,
    pub controls: Controls,
    pub sensing: Sensing,
    pub random: LegacyRandom,
    pub script: LegacyRandom,
    pub players: Vec<Player>,
    pub glimpses: Vec<PlayerGlimpse>,
    pub pigs: Vec<Pig>,
    pub navigating: bool,
    pub target: [f64; 3],
    pub speed: f64,
    pub events: Vec<String>,
    pub panic: bool,
    pub fire: bool,
    pub floating: bool,
    pub in_love: bool,
    pub age: i32,
    pub home: Option<Home>,
    pub grassy: bool,
    pub eaten: HashSet<[i32; 3]>,
    pub hops: Hops,
    pub garden: bool,
    pub placed: HashMap<[i32; 3], Option<i32>>,
    pub lava: bool,
    pub in_lava: bool,
    pub hunt: Hunt,
    pub thinking: super::brain::Thinking,
}

#[derive(Default)]
pub struct Hunt {
    pub loot: super::items::Loot,
    pub target: Option<i32>,
    pub created: bool,
    pub last_hurt_by: Option<(i32, i32)>,
    pub peaceful: bool,
    pub universal_anger: bool,
    pub game_time: i64,
    pub followed: Option<[i32; 3]>,
    pub door: Option<[i32; 3]>,
    pub door_open: bool,
    pub collision: bool,
    pub hard: bool,
    pub no_griefing: bool,
    pub swinging: bool,
    pub den: super::pack::Den,
    pub follow_range: Option<f64>,
    pub blocks: HashMap<[i32; 3], Placed>,
    pub look_for_friends: i32,
    pub light: f32,
    pub vehicle: bool,
    pub delta: [f64; 3],
    pub bow: bool,
    pub helmet: bool,
    pub using: bool,
    pub using_ticks: i32,
    pub bow_interval: i32,
    pub dark: bool,
    pub walk_shift: f32,
    pub hunt_navigation: bool,
    pub flooded: bool,
    pub wading: bool,
    pub kinds: HashMap<i32, u32>,
    pub hover: Option<calcite_ai::BlazeHover>,
    pub charged: bool,
    pub silent: bool,
    pub shoals: HashMap<i32, super::school::Shoal>,
    pub pod: super::dolphin::Pod,
    pub monsters: Vec<super::snow::Monster>,
    pub snowballs: bool,
    pub flock: super::parrot::Flock,
    pub stable: super::horse::Stable,
    pub lance: super::spear::Lance,
    pub herd: super::caravan::Herd,
    pub coven: super::witch::Coven,
    pub trading: Option<i32>,
    pub hurt_recently: bool,
    pub litter: super::cat::Litter,
    pub town: super::village::Town,
    pub crossbow: i32,
    pub night: super::phantom::Night,
    pub skulk: super::fox::Skulk,
    pub grove: super::panda::Grove,
    pub reef: super::drowned::Reef,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    Infested,
    Stone,
    Air,
}

pub fn grass_column(x: i32, z: i32) -> bool {
    x.wrapping_mul(5).wrapping_add(z.wrapping_mul(3)).rem_euclid(4) != 0
}

fn lava_column(x: i32, z: i32) -> bool {
    x.wrapping_mul(3).wrapping_add(z.wrapping_mul(7)).rem_euclid(5) == 0
}

impl World {
    pub fn farmland(&self, [x, y, z]: [i32; 3]) -> bool {
        self.garden && y == -1 && garden(x, z)
    }

    pub fn carrots(&self, [x, y, z]: [i32; 3]) -> Option<i32> {
        if let Some(&placed) = self.placed.get(&[x, y, z]) {
            return placed;
        }
        (self.garden && y == 0 && garden(x, z)).then(|| carrot_age(x, z))
    }

    fn gardened(&self, [x, y, z]: [i32; 3]) -> bool {
        self.garden && garden(x, z) && (y == -1 || y == 0)
    }
}

fn pig_glimpse(pig: &Pig) -> Glimpse {
    Glimpse {
        id: pig.id,
        position: pig.position,
        eye_y: pig.position[1] + f64::from(PIG_EYE),
        rotation: [0.0; 2],
        alive: pig.alive,
        size: [PIG_SIZE, PIG_SIZE],
    }
}

pub fn pig_box(position: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let [x, y, z] = position;
    ([x - PIG_HALF_WIDTH, y, z - PIG_HALF_WIDTH], [x + PIG_HALF_WIDTH, y + PIG_HEIGHT, z + PIG_HALF_WIDTH])
}

impl World {
    fn lava_block(&self, [x, y, z]: [i32; 3]) -> bool {
        self.lava && y == -1 && lava_column(x, z)
    }

    pub fn stone(&self, block: [i32; 3]) -> bool {
        match block[1] {
            _ if self.hunt.reef.rocks.contains(&block) => true,
            _ if self.lava_block(block) || self.gardened(block) || self.thinking.pond.covers(block) => false,
            y if y <= -1 => y >= MIN_Y,
            0 => obstacle(block[0], block[2]) == 0,
            _ => false,
        }
    }

    pub fn follow(&mut self, target: [f64; 3], speed: f64) -> bool {
        let found = self.script.next_int_bounded(5) != 0;
        self.navigating = found;
        self.hunt.followed = None;
        self.target = target;
        self.speed = speed;
        found
    }

    fn follow_entity(&mut self, target: i32, position: [f64; 3], speed: f64) -> bool {
        let found = self.follow(position, speed);
        let reach = if self.hunt.hunt_navigation { "1 " } else { "" };
        self.events.push(format!("moveToEntity {target} {reach}{} {found}", bits64(speed)));
        found
    }

    fn own_animal(&self) -> AnimalGlimpse {
        AnimalGlimpse {
            glimpse: Glimpse {
                id: self.id,
                position: self.body.position,
                eye_y: self.body.eye_y(),
                rotation: [self.body.y_rot, self.body.x_rot],
                alive: true,
                size: [PIG_SIZE, PIG_SIZE],
            },
            seen_by_anyone: true,
            visibility: 1.0,
            age: self.age,
            in_love: self.in_love,
            panicking: false,
        }
    }
}

impl MobView for World {
    type Body = TestMob;

    fn body(&self) -> &TestMob {
        &self.body
    }

    fn parts(&mut self) -> (&mut TestMob, &mut Controls) {
        (&mut self.body, &mut self.controls)
    }

    fn sensing(&mut self) -> &mut Sensing {
        &mut self.sensing
    }

    fn random(&mut self) -> &mut LegacyRandom {
        &mut self.random
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn tick_count(&self) -> i32 {
        self.tick_count
    }

    fn no_action_time(&self) -> i32 {
        self.no_action_time
    }

    fn set_no_action_time(&mut self, ticks: i32) {
        self.no_action_time = ticks;
    }

    fn has_controlling_passenger(&self) -> bool {
        false
    }

    fn leashed(&self) -> bool {
        self.hunt.den.leashed
    }

    fn water_malus(&self) -> f32 {
        self.hunt.den.water_malus
    }

    fn set_water_malus(&mut self, malus: f32) {
        self.hunt.den.water_malus = malus;
    }

    fn carries(&self, _player: &PlayerGlimpse) -> bool {
        false
    }

    fn tempt_range(&self) -> f64 {
        TEMPT_RANGE
    }

    fn players(&self) -> &[PlayerGlimpse] {
        &self.glimpses
    }

    fn glimpse(&self, id: i32) -> Option<Glimpse> {
        if let Some(player) = self.players.iter().find(|player| player.id == id) {
            return Some(player.glimpse().glimpse);
        }
        if id == self.id {
            return Some(self.own_animal().glimpse);
        }
        if let Some(monster) = self.monster(id) {
            return Some(monster.glimpse());
        }
        if let Some(followee) = calcite_ai::FollowerView::followee(self, id) {
            return Some(followee.glimpse);
        }
        if let Some(llama) = self.hunt.herd.glimpse(id) {
            return Some(llama);
        }
        if let Some(villager) = self.hunt.town.villager(id) {
            return Some(villager.glimpse());
        }
        if let Some(item) = self.hunt.loot.glimpse(id) {
            return Some(item);
        }
        self.pigs.iter().find(|pig| pig.id == id).map(pig_glimpse)
    }

    fn line_of_sight(&self, target: &Glimpse) -> bool {
        (target.id.wrapping_mul(7).wrapping_add(target.position[0].floor() as i32)).rem_euclid(3) != 0
    }

    fn navigation_done(&self) -> bool {
        !self.navigating
    }

    fn stop_navigation(&mut self) {
        self.navigating = false;
        self.events.push("stop".to_owned());
    }

    fn move_to(&mut self, target: [f64; 3], speed: f64) -> bool {
        let found = self.follow(target, speed);
        let [x, y, z] = target;
        self.events.push(format!("moveTo {} {} {} {} {found}", bits64(x), bits64(y), bits64(z), bits64(speed)));
        if found {
            self.hunt.town.target_block = Some(target.map(|axis| axis.floor() as i32));
        }
        found
    }

    fn move_to_entity(&mut self, target: i32, speed: f64) -> bool {
        let position = self.glimpse(target).map_or([0.0; 3], |glimpse| glimpse.position);
        self.follow_entity(target, position, speed)
    }

    fn move_to_seen(&mut self, seen: &Glimpse, speed: f64) -> bool {
        self.follow_entity(seen.id, seen.position, speed)
    }

    fn tick_navigation(&mut self) {
        if !self.navigating {
            return;
        }
        if self.script.next_int_bounded(10) == 0 {
            self.navigating = false;
        } else {
            self.controls.movement.set_wanted_position(self.target, self.speed);
        }
    }

    fn custom_server_ai_step(&mut self) {
        if let Some(mut hover) = self.hunt.hover.take() {
            hover.custom_server_ai_step(self);
            self.hunt.hover = Some(hover);
        }
        self.think();
        if self.thinking.tank.on {
            super::axolotl::after_brain(self);
        }
        if self.thinking.burrow.on {
            calcite_ai::brain::mobs::sniffer::update_activity(self);
        }
        if self.garden {
            calcite_ai::hopping::custom_server_ai_step(self);
        }
    }

    fn tick_controls(&mut self, navigating: bool) {
        if self.garden {
            calcite_ai::hopping::tick_controls(self, navigating);
        } else {
            self.pause_fox_controls();
            self.pause_panda_controls();
            self.steer_drowned();
            calcite_ai::ghast_flight(self);
            calcite_ai::phantom_flight(self);
            calcite_ai::tick_controls(self, navigating);
        }
    }

    fn fluid_height(&self, _fluid: Fluid) -> f64 {
        if self.floating { 1.0 } else { 0.0 }
    }

    fn fluid_jump_threshold(&self) -> f64 {
        FLOAT_JUMP_THRESHOLD
    }

    fn in_lava(&self) -> bool {
        self.in_lava
    }

    fn in_water(&self) -> bool {
        self.hunt.den.water
    }

    fn on_fire(&self) -> bool {
        self.fire
    }

    fn hurt_by_panic_cause(&self) -> bool {
        self.panic
    }

    fn water_nearby(&self, _horizontal: i32) -> Option<[i32; 3]> {
        None
    }

    fn home(&self) -> Option<Home> {
        self.home
    }

    fn outside_build_height(&self, y: i32) -> bool {
        !(MIN_Y..=MAX_Y).contains(&y)
    }

    fn max_y(&self) -> i32 {
        MAX_Y
    }

    fn stable_destination(&self, [x, y, z]: [i32; 3]) -> bool {
        if self.hunt.reef.on {
            return self.amphibious_destination([x, y, z]);
        }
        if self.hunt.flock.flying {
            return self.stone([x, y, z]);
        }
        if self.hunt.flooded && !self.hunt.wading {
            return !self.stone([x, y, z]);
        }
        self.stone([x, y - 1, z])
    }

    fn has_malus(&mut self, block: [i32; 3]) -> bool {
        if self.thinking.pond.on {
            return super::frog::pond_malus(self, block);
        }
        self.stone(block) || self.farmland(block) || self.bamboo_stalk(block)
    }

    fn walk_target_value(&self, [x, y, z]: [i32; 3]) -> f32 {
        (x.wrapping_mul(7).wrapping_add(z.wrapping_mul(13)).wrapping_add(y.wrapping_mul(3))).rem_euclid(11) as f32 - self.hunt.walk_shift
    }

    fn is_water(&self, [x, y, z]: [i32; 3]) -> bool {
        self.thinking.pond.water([x, y, z]) || self.hunt.flooded && (0..SEA_TOP).contains(&y) && !self.stone([x, y, z])
    }

    fn is_solid(&self, block: [i32; 3]) -> bool {
        self.stone(block) || self.farmland(block) || self.bamboo_stalk(block)
    }

    fn bright_outside(&self) -> bool {
        !self.hunt.dark
    }

    fn ground_navigation(&self) -> bool {
        true
    }
}

impl LavaSeekerView for World {
    fn is_lava_target(&self, [x, y, z]: [i32; 3]) -> bool {
        self.lava_block([x, y, z]) && !self.stone([x, y + 1, z])
    }
}

impl AnimalView for World {
    fn age(&self) -> i32 {
        self.age
    }

    fn in_love(&self) -> bool {
        self.in_love
    }

    fn same_kind_nearby(&self, inflate: [f64; 3]) -> Vec<i32> {
        let (low, high) = pig_box(self.body.position);
        let low = [0, 1, 2].map(|axis| low[axis] - inflate[axis]);
        let high = [0, 1, 2].map(|axis| high[axis] + inflate[axis]);
        let mut found = vec![self.id];
        for pig in &self.pigs {
            let (min, max) = pig_box(pig.position);
            if (0..3).all(|axis| low[axis] < max[axis] && high[axis] > min[axis]) {
                found.push(pig.id);
            }
        }
        found
    }

    fn animal(&self, id: i32) -> Option<AnimalGlimpse> {
        if id == self.id {
            return Some(self.own_animal());
        }
        let pig = self.pigs.iter().find(|pig| pig.id == id)?;
        Some(AnimalGlimpse {
            glimpse: pig_glimpse(pig),
            seen_by_anyone: pig.alive,
            visibility: 1.0,
            age: pig.age,
            in_love: pig.in_love,
            panicking: pig.panicking,
        })
    }

    fn can_mate(&self, partner: i32) -> bool {
        partner != self.id && self.in_love && self.animal(partner).is_some_and(|partner| partner.in_love)
    }

    fn breed(&mut self, partner: i32) {
        self.events.push(format!("breed {partner}"));
    }
}
