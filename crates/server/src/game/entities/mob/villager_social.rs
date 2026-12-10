use std::sync::LazyLock;

use calcite_ai::brain::mobs::villager::{HeldSeen, OfferFace, Pantry, SocialKinds, SocialView, Stack};
use calcite_ai::land_random_pos;
use calcite_data::{professions, registry};
use calcite_items::ItemStack;
use calcite_random::{LegacyRandom, RandomSource};

use super::view::MobCtx;
use super::villager::VillagerData;
use super::{MobKind, Thrown, state};
use crate::game::entities::tick::Effect;
use crate::game::spawning::is_village;

const ITEMS: &str = "minecraft:item";
const BELL: &str = "minecraft:bell";
const HAND_BELOW_EYE: f32 = 0.3;
const THROWN_PICKUP_DELAY: i32 = 10;
pub(super) const BIOME_TYPE_ROLL: f64 = 0.5;
const OWN_TYPE_ROLL: f64 = 0.75;
const GOSSIP_INTERVAL: i64 = 1200;
const GOSSIP_TRANSFERS: i32 = 10;

fn item_named(name: &str) -> u32 {
    registry(ITEMS).and_then(|items| items.id_of(name)).expect("vanilla has the item") as u32
}

fn type_id(name: &str) -> u32 {
    calcite_data::entity_type_id(name).expect("vanilla registers the type") as u32
}

static WHEAT: LazyLock<u32> = LazyLock::new(|| item_named("minecraft:wheat"));

fn stack_of(stack: &ItemStack) -> Stack {
    let nutrition = super::villager::nutrition(stack);
    Stack { item: stack.item, count: stack.count, max_stack: stack.max_stack_size(), nutrition }
}

pub fn thrown_from(position: [f64; 3], eye_height: f64, stack: ItemStack, target: [f64; 3], thrower: u128) -> Thrown {
    let [x, y, z] = position;
    let delta = calcite_ai::brain::behaviors::throw_delta(position, target);
    Thrown { stack, position: [x, y + eye_height - f64::from(HAND_BELOW_EYE), z], delta, pickup_delay: THROWN_PICKUP_DELAY, thrower }
}

pub struct VillagerBirth {
    pub partner: i32,
    pub kind: i32,
    pub bed: [i32; 3],
}

impl SocialView for MobCtx<'_> {
    type Shown = ItemStack;

    fn social_kinds(&self) -> SocialKinds {
        SocialKinds { villager: type_id(super::villager::VILLAGER), player: type_id("minecraft:player"), cat: type_id("minecraft:cat") }
    }

    fn entity_random(&mut self) -> &mut LegacyRandom {
        self.random
    }

    fn alive(&self) -> bool {
        super::living::health(self.data) > 0.0
    }

    fn pantry(&self, villager: i32) -> Option<Pantry> {
        if villager == self.id {
            let own = self.villager.as_ref()?;
            return Some(Pantry {
                food_level: i32::from(own.food_level),
                age: own.ageable.age,
                sleeping: self.sleeping_pos().is_some(),
                stacks: own.inventory.stacks().map(|stack| stack.map(stack_of)).collect(),
            });
        }
        let entity = self.store.get(villager)?;
        let MobKind::Villager(other) = &state(entity)?.kind else {
            return None;
        };
        Some(Pantry {
            food_level: i32::from(other.food_level),
            age: other.ageable.age,
            sleeping: super::villager::sleeping_pos_of(&entity.data).is_some(),
            stacks: other.inventory.stacks().map(|stack| stack.map(stack_of)).collect(),
        })
    }

    fn set_food_level(&mut self, villager: i32, level: i32) {
        if villager == self.id {
            if let Some(own) = self.villager.as_deref_mut() {
                own.food_level = level as i8;
            }
            return;
        }
        self.effects.push(Effect::VillagerFood(villager, level));
    }

    fn remove_items(&mut self, villager: i32, slot: usize, count: i32) {
        if villager == self.id {
            if let Some(own) = self.villager.as_deref_mut() {
                own.inventory.remove(slot, count);
            }
            return;
        }
        self.effects.push(Effect::VillagerItemsEaten(villager, slot, count));
    }

    fn requested_items(&self, profession: u32) -> Vec<u32> {
        professions()[profession as usize].requested_items.to_vec()
    }

    fn wheat(&self) -> u32 {
        *WHEAT
    }

    fn throw_from_slot(&mut self, slot: usize, count: i32, target: [f64; 3]) {
        let Some(stack) = self.villager.as_deref_mut().and_then(|own| own.inventory.remove(slot, count)) else {
            return;
        };
        let thrown = thrown_from(self.me.body.position, f64::from(self.me.size.eye_height), stack, target, self.uuid);
        self.effects.push(Effect::Throw(Box::new(thrown)));
    }

    fn gossip_with(&mut self, other: i32, time: i64) {
        let ready = |last: i64| time < last || time >= last + GOSSIP_INTERVAL;
        let store = self.store;
        let (Some(theirs), Some(mine)) = (store.get(other).and_then(super::villager_of), self.villager.as_deref_mut()) else {
            return;
        };
        if !ready(mine.last_gossip_time) || !ready(theirs.last_gossip_time) {
            return;
        }
        let learned = mine.gossips.transfer_from(&theirs.gossips, self.random, GOSSIP_TRANSFERS);
        mine.last_gossip_time = time;
        self.strike(Effect::Gossip(other, time, learned > 0));
    }

    fn breed(&mut self, partner: i32, bed: [i32; 3]) -> bool {
        let Some(partner_data) = self.store.get(partner).map(|entity| VillagerData::of(&entity.data, calcite_data::entity_data_ids::VILLAGER_DATA_VILLAGER_DATA)) else {
            return false;
        };
        let roll = self.random.next_double();
        let kind = if roll < BIOME_TYPE_ROLL {
            super::villager::type_of_biome(self.me.world.biome(self.me.level, self.me.body.block_position()))
        } else if roll < OWN_TYPE_ROLL {
            self.villager_data().kind
        } else {
            partner_data.kind
        };
        self.effects.push(Effect::VillagerBirth(Box::new(VillagerBirth { partner, kind, bed })));
        true
    }

    fn path_reaches(&mut self, target: [i32; 3], accuracy: i32) -> bool {
        let created = self.navigate(|path, view, cache, walker| path.create_path_to(view, Some(cache), walker, target, accuracy));
        created.is_some_and(|path| path.can_reach())
    }

    fn is_village(&self, block: [i32; 3]) -> bool {
        is_village(&self.me.world.levels[self.me.level], block)
    }

    fn land_random_pos(&mut self, horizontal: i32, vertical: i32) -> Option<[f64; 3]> {
        land_random_pos(self, horizontal, vertical)
    }

    fn trading_player(&self) -> Option<i32> {
        self.villager.as_ref().and_then(|own| own.trading_player)
    }

    fn touching_water(&self) -> bool {
        self.wetness.in_water()
    }

    fn hurt_recently(&self) -> bool {
        self.me.living.hurt_time > 0
    }

    fn held_by(&self, player: i32) -> HeldSeen {
        let Some(seen) = self.players.iter().find(|seen| seen.glimpse.id == player) else {
            return HeldSeen::default();
        };
        let item = |item: u32| (item != 0).then_some(item);
        HeldSeen { main: item(seen.hands[0]), off: item(seen.hands[1]), selected: seen.selected }
    }

    fn offers(&mut self) -> Option<Vec<OfferFace<ItemStack>>> {
        self.ensure_offers();
        let offers = self.villager.as_ref().and_then(|own| own.offers.as_ref())?;
        let faces = offers
            .iter()
            .map(|offer| OfferFace { cost_a: offer.cost_a.item, cost_b: offer.cost_b.as_ref().map(|cost| cost.item), out_of_stock: offer.out_of_stock(), result: offer.result.clone() })
            .collect();
        Some(faces)
    }

    fn hold_in_main_hand(&mut self, shown: Option<&ItemStack>, drop_chance: f32) {
        self.effects.push(Effect::Wield(calcite_items::EquipmentSlot::MainHand, shown.cloned()));
        self.effects.push(Effect::DropChance(calcite_items::EquipmentSlot::MainHand, drop_chance));
    }

    fn hero(&self, player: i32) -> bool {
        self.players.iter().any(|seen| seen.glimpse.id == player && seen.hero)
    }

    fn profession_key(&self, profession: u32) -> Option<String> {
        professions().get(profession as usize).map(|data| data.name.to_owned())
    }

    fn throw_gift(&mut self, table: &str, target: [f64; 3]) {
        self.effects.push(Effect::ThrowGift(table.to_owned(), target));
    }

    fn bell_at(&self, pos: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, pos).block() == crate::world::blocks::named(BELL)
    }

    fn ring_bell(&mut self, pos: [i32; 3]) {
        self.effects.push(Effect::RingBell(pos));
    }

    fn raid_at(&self, block: [i32; 3]) -> bool {
        self.me.world.levels[self.me.level].raids.raid_at(block).is_some()
    }
}
