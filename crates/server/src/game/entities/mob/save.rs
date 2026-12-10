use calcite_ai::Home;
use calcite_nbt::{Compound, Tag};
use calcite_random::LegacyRandom;
use calcite_world::{SavedAttribute, attribute_tag};

use super::ageable::{Ageable, Animal};
use super::combat::uuid_of;
use super::living::{health, left_handed, no_ai, set_health, set_left_handed, set_no_ai};
use super::{MobKind, MobState};
use crate::game::entities::data::SynchedData;
use crate::game::play::Effects;

const KEPT: [&str; 3] = [
    "locator_bar_icon",
    "DeathLootTable",
    "DeathLootTableSeed",
];
const LIVING_KEPT: usize = 1;
const IMPULSE_IMPACT: &str = "current_explosion_impact_pos";
const SLEEPING_POS: &str = "sleeping_pos";
const LOVE_CAUSE: &str = "LoveCause";
const NO_HOME: i32 = -1;

fn flag(value: bool) -> Tag {
    Tag::Byte(i8::from(value))
}


impl MobState {
    pub fn save(&self, data: &SynchedData, tick_count: i32, (eyes_in_water, freezing): (bool, bool), put: &mut impl FnMut(&str, Tag)) {
        let living = &self.living;
        put("Health", Tag::Float(health(data)));
        put("HurtTime", Tag::Short(living.hurt_time as i16));
        put("DeathTime", Tag::Short(living.death_time as i16));
        put("AbsorptionAmount", Tag::Float(living.absorption));
        put("current_impulse_context_reset_grace_time", Tag::Int(living.impulse_grace_time));
        if let Some(impact) = living.impulse_impact {
            put(IMPULSE_IMPACT, Tag::List(impact.iter().map(|&axis| Tag::Double(axis)).collect()));
        }
        put("attributes", Tag::List(living.attributes.saved().iter().map(attribute_tag).collect()));
        put("FallFlying", flag(super::gliding::gliding(data)));
        super::thinker::save(self.thinker.as_deref(), put);
        for (key, value) in living.kept.iter() {
            put(key, value.clone());
        }
        if let Some(bed) = super::villager::sleeping_pos_of(data) {
            put(SLEEPING_POS, Tag::IntArray(bed.to_vec()));
        }
        self.combat.save(tick_count, put);
        self.equipment.save(put);
        if let Some(effects) = living.effects.save() {
            put("active_effects", effects);
        }
        match &self.kind {
            MobKind::ArmorStand(stand) => return stand.save(data, put),
            MobKind::Mannequin(mannequin) => return mannequin.save(data, put),
            _ => {}
        }
        put("CanPickUpLoot", flag(super::wearing::can_pick_up_loot(self)));
        put("PersistenceRequired", flag(self.persistence_required));
        if let Some(home) = self.home {
            put("home_radius", Tag::Int(home.radius));
            put("home_pos", Tag::IntArray(home.center.to_vec()));
        }
        put("LeftHanded", flag(left_handed(data)));
        if no_ai(data) {
            put("NoAI", flag(true));
        }
        if let Some(ageable) = self.kind.ageable() {
            save_ageable(ageable, data, put);
        }
        if let Some(animal) = self.kind.animal() {
            save_animal(animal, put);
        }
        if let Some(variants) = self.kind.variants() {
            variants.save(data, put);
        }
        match &self.kind {
            MobKind::Mooshroom(mooshroom) => mooshroom.save(data, put),
            MobKind::Sheep(_) => super::sheep::save(data, put),
            MobKind::Chicken(chicken) => chicken.save(put),
            MobKind::Rabbit(rabbit) => rabbit.save(data, put),
            MobKind::Armadillo(armadillo) => armadillo.shell.save(put),
            MobKind::Goat(_) => super::goat::Goat::save(data, put),
            MobKind::Frog(_) => super::frog::Frog::save(data, put),
            MobKind::Axolotl(_) => super::axolotl::Axolotl::save(data, put),
            MobKind::Nautilus(nautilus) => nautilus.save(data, put),
            MobKind::Sniffer(_) => {}
            MobKind::HappyGhast(ghast) => ghast.save(put),
            MobKind::Allay(allay) => allay.save(put),
            MobKind::Aquatic(aquatic) => aquatic.save(data, put),
            MobKind::Villager(villager) => villager.save(data, put),
            MobKind::Trader(trader) => trader.save(put),
            MobKind::Zombie(zombie) => {
                zombie.save(data, (eyes_in_water, freezing), put);
                if let Some(villager) = zombie.villager.as_deref() {
                    villager.save(data, put);
                }
            }
            MobKind::Hostile(hostile) => hostile.save(data, freezing, put),
            MobKind::Bat(_) => super::bat::save(data, put),
            MobKind::Golem(golem) => golem.save(data, put),
            MobKind::Raider(raider) => raider.save(put),
            MobKind::Fauna(fauna) => fauna.save(data, put),
            MobKind::Equine(equine) => equine.save(data, put),
            MobKind::Nether(nether) => nether.save(data, put),
            MobKind::Pig(_) | MobKind::Cow(_) | MobKind::Guardian(_) | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => {}
        }
        super::steering::save(&self.kind, data, put);
    }

    pub fn load(&mut self, (tick_count, block): (i32, [i32; 3]), tag: &Compound, data: &mut SynchedData, random: &mut LegacyRandom) {
        let saved: Vec<SavedAttribute> = tag.list("attributes").unwrap_or_default().iter().filter_map(SavedAttribute::parse).collect();
        if let MobKind::Hostile(hostile) = &mut self.kind {
            hostile.load_size(tag, data, &mut self.living.attributes);
        }
        self.living.attributes.overlay(&saved);
        let living = &mut self.living;
        living.absorption = tag.float("AbsorptionAmount").unwrap_or(0.0).max(0.0);
        living.effects = Effects::load(tag.get("active_effects"));
        living.effects_dirty = true;
        let max = living.max_health();
        set_health(data, living, tag.float("Health").unwrap_or(max));
        living.hurt_time = i32::from(tag.int("HurtTime").unwrap_or(0) as i16);
        living.death_time = i32::from(tag.int("DeathTime").unwrap_or(0) as i16);
        living.impulse_grace_time = tag.int("current_impulse_context_reset_grace_time").unwrap_or(0);
        super::gliding::set_gliding(data, tag.boolean("FallFlying").unwrap_or(false));
        living.impulse_impact = match tag.get(IMPULSE_IMPACT) {
            Some(Tag::List(axes)) => match axes.as_slice() {
                [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some([*x, *y, *z]),
                _ => None,
            },
            _ => None,
        };
        living.kept = Compound::new();
        self.combat.load(tag, tick_count);
        self.equipment.load(tag);
        let bed: Option<[i32; 3]> = tag.int_array(SLEEPING_POS).and_then(|pos| pos.try_into().ok());
        data.set(calcite_data::entity_data_ids::LIVING_ENTITY_SLEEPING_POS_ID, crate::game::entities::mob_sleep::sleeping_value(bed));
        if bed.is_some() {
            data.set_pose(crate::game::entities::mob_sleep::SLEEPING);
        }
        let kept = if self.kind.is_mob() { &KEPT[..] } else { &KEPT[..LIVING_KEPT] };
        for &key in kept {
            if let Some(value) = tag.get(key) {
                living.kept.insert(key.to_owned(), value.clone());
            }
        }
        if !self.kind.is_mob() {
            return;
        }
        let boolean = |key: &str| tag.boolean(key).unwrap_or(false);
        let piglin = matches!(self.kind, MobKind::Nether(super::nether::Nether::Piglin(_) | super::nether::Nether::Brute(_)));
        self.can_pick_up_loot = tag.boolean("CanPickUpLoot").unwrap_or(piglin);
        self.persistence_required = boolean("PersistenceRequired");
        let radius = tag.int("home_radius").unwrap_or(NO_HOME);
        self.home = (radius >= 0).then(|| Home {
            center: match tag.int_array("home_pos") {
                Some(&[x, y, z]) => [x, y, z],
                _ => [0; 3],
            },
            radius,
        });
        set_left_handed(data, boolean("LeftHanded"));
        set_no_ai(data, boolean("NoAI"));
        if let Some(packed) = super::thinker::packed(tag) {
            self.thinker = super::thinker::make_brain(self, data, packed, random);
        }
        let was_baby = self.baby();
        if let Some(ageable) = self.kind.ageable_mut() {
            load_ageable(ageable, tag, data);
            if self.baby() != was_baby {
                super::villager::age_boundary_reached(self, data, random);
            }
            if self.baby() {
                self.living.applied_scale = self.living.attributes.scale();
            }
        }
        if let Some(animal) = self.kind.animal_mut() {
            load_animal(animal, tag);
        }
        if let Some(variants) = self.kind.variants() {
            variants.load(tag, data);
        }
        match &mut self.kind {
            MobKind::Mooshroom(mooshroom) => mooshroom.load(tag, data),
            MobKind::Sheep(_) => super::sheep::load(tag, data),
            MobKind::Chicken(chicken) => chicken.load(tag),
            MobKind::Rabbit(rabbit) => rabbit.load(tag, data),
            MobKind::Armadillo(armadillo) => armadillo.shell.load(tag, data),
            MobKind::Goat(goat) => goat.load(tag, data, &mut self.living.attributes),
            MobKind::Frog(_) => super::frog::Frog::load(tag, data),
            MobKind::Axolotl(_) => super::axolotl::Axolotl::load(tag, data),
            MobKind::Nautilus(nautilus) => nautilus.load(tag, data),
            MobKind::Sniffer(_) | MobKind::HappyGhast(_) => {}
            MobKind::Allay(allay) => allay.load(tag, data),
            MobKind::Aquatic(aquatic) => aquatic.load(tag, data),
            MobKind::Villager(villager) => villager.load(tag, data),
            MobKind::Trader(trader) => trader.load(tag, data),
            MobKind::Hostile(hostile) => hostile.load(tag, data, &mut self.living.attributes),
            MobKind::Bat(_) => super::bat::load(tag, data),
            MobKind::Golem(golem) => golem.load(tag, data),
            MobKind::Raider(raider) => {
                raider.load(tag, data);
                self.can_pick_up_loot |= raider.picks_up_after_load();
            }
            MobKind::Fauna(fauna) => fauna.load(tag, data, (&mut self.living, block)),
            MobKind::Equine(equine) => {
                equine.load(tag, data);
                super::equine::load_trap(self, tag);
            }
            MobKind::Zombie(zombie) => {
                zombie.load(tag, data, &mut self.living);
                if let Some(villager) = zombie.villager.as_deref_mut() {
                    villager.load(tag, data, random);
                }
                super::undead::set_can_break_doors(self, super::zombie::Zombie::saved_can_break_doors(tag));
            }
            MobKind::Nether(nether) => nether.load(tag, data, &mut self.living.attributes),
            MobKind::Pig(_) | MobKind::Cow(_) | MobKind::Guardian(_) | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => {}
        }
        super::steering::load(&mut self.kind, tag, data);
        super::hostile::load_creaking_home(self, tag, data);
        if matches!(self.kind, MobKind::Villager(_)) {
            super::thinker::remake_brain(self, data, random);
        }
        if matches!(self.kind, MobKind::HappyGhast(_)) {
            super::happy_ghast::load(self, tag, data);
        }
        super::hostile::reassess_weapon_goal(self);
        super::fauna::reassess_shy_goal(self, data);
    }
}

fn save_ageable(ageable: &Ageable, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
    if ageable.never_baby {
        return;
    }
    put("Age", Tag::Int(ageable.age));
    put("ForcedAge", Tag::Int(ageable.forced_age));
    put("AgeLocked", flag(Ageable::age_locked(data)));
}

fn save_animal(animal: &Animal, put: &mut impl FnMut(&str, Tag)) {
    put("InLove", Tag::Int(animal.in_love));
    if let Some(cause) = animal.love_cause {
        put(LOVE_CAUSE, Tag::from_uuid(cause));
    }
}

fn load_ageable(ageable: &mut Ageable, tag: &Compound, data: &mut SynchedData) {
    if ageable.never_baby {
        return;
    }
    ageable.set_age(data, tag.int("Age").unwrap_or(0));
    ageable.forced_age = tag.int("ForcedAge").unwrap_or(0);
    Ageable::set_age_locked(data, tag.boolean("AgeLocked").unwrap_or(false));
}

fn load_animal(animal: &mut Animal, tag: &Compound) {
    animal.in_love = tag.int("InLove").unwrap_or(0);
    animal.love_cause = uuid_of(tag.get(LOVE_CAUSE));
}
