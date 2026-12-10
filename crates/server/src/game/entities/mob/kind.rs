use super::ageable::{Ageable, Animal};
use super::variants::Variants;
use super::hostile::{Hostile, SkeletonBreed};
use super::nether::Nether;
use super::raider::RaiderClass;
use super::simple_container::SimpleContainer;
use super::{MOB_AMBIENT_INTERVAL, MobKind, aquatic, chicken, cow, held_is, pig, villager};
use calcite_items::ItemStack;

use crate::game::entities::data::SynchedData;

const SKELETON_PREFERRED_WEAPONS: &str = "minecraft:skeleton_preferred_weapons";
const DROWNED_PREFERRED_WEAPONS: &str = "minecraft:drowned_preferred_weapons";
const FROSTBITE_PREFERRED_WEAPONS: &str = "minecraft:frostbite_preferred_weapons";
const PILLAGER_PREFERRED_WEAPONS: &str = "minecraft:pillager_preferred_weapons";
const NAUTILUS_SHELL: &str = "minecraft:nautilus_shell";

impl MobKind {
    pub fn pet(&self) -> Option<&super::fauna::Pet> {
        match self {
            MobKind::Fauna(fauna) => fauna.pet(),
            MobKind::Nautilus(nautilus) => Some(&nautilus.pet),
            _ => None,
        }
    }

    pub fn on_fire_override(&self, data: &SynchedData) -> Option<bool> {
        matches!(self, MobKind::Nether(Nether::Blaze(_))).then(|| super::nether::blaze::charged(data))
    }

    pub fn converts_old_owner(&self) -> bool {
        self.pet().is_some() || matches!(self, MobKind::Equine(_))
    }

    pub fn is_mob(&self) -> bool {
        !matches!(self, MobKind::ArmorStand(_) | MobKind::Mannequin(_))
    }

    pub fn preferred_weapons(&self) -> Option<&'static str> {
        match self {
            MobKind::Hostile(Hostile::Skeleton(skeleton)) if skeleton.breed != SkeletonBreed::Wither => Some(SKELETON_PREFERRED_WEAPONS),
            MobKind::Zombie(zombie) if zombie.drowned() => Some(DROWNED_PREFERRED_WEAPONS),
            MobKind::Zombie(zombie) if zombie.frostbite() => Some(FROSTBITE_PREFERRED_WEAPONS),
            MobKind::Raider(raider) if matches!(raider.class, RaiderClass::Pillager(_)) => Some(PILLAGER_PREFERRED_WEAPONS),
            _ => None,
        }
    }

    pub fn keeps_held(&self, current: Option<&ItemStack>) -> bool {
        matches!(self, MobKind::Zombie(zombie) if zombie.drowned()) && current.is_some_and(|stack| held_is(stack, NAUTILUS_SHELL))
    }

    pub fn animal(&self) -> Option<&Animal> {
        match self {
            MobKind::Pig(pig) => Some(&pig.animal),
            MobKind::Cow(cow) => Some(&cow.animal),
            MobKind::Mooshroom(mooshroom) => Some(&mooshroom.animal),
            MobKind::Sheep(sheep) => Some(&sheep.animal),
            MobKind::Chicken(chicken) => Some(&chicken.animal),
            MobKind::Rabbit(rabbit) => Some(&rabbit.animal),
            MobKind::Armadillo(armadillo) => Some(&armadillo.animal),
            MobKind::Goat(goat) => Some(&goat.animal),
            MobKind::Frog(frog) => Some(&frog.animal),
            MobKind::Axolotl(axolotl) => Some(&axolotl.animal),
            MobKind::Nautilus(nautilus) => Some(&nautilus.animal),
            MobKind::Sniffer(sniffer) => Some(&sniffer.animal),
            MobKind::HappyGhast(ghast) => Some(&ghast.animal),
            MobKind::Fauna(fauna) => Some(fauna.animal()),
            MobKind::Equine(equine) => Some(&equine.animal),
            MobKind::Nether(nether) => nether.animal(),
            MobKind::Allay(_) | MobKind::Zombie(_) | MobKind::Hostile(_) | MobKind::Raider(_) | MobKind::Aquatic(_) | MobKind::Guardian(_) | MobKind::Bat(_) | MobKind::Golem(_) | MobKind::Villager(_) | MobKind::Trader(_) | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => None,
        }
    }

    pub fn hostile_swimmer(&self) -> bool {
        self.monster() || matches!(self, MobKind::Nether(Nether::Hoglin(_)))
    }

    pub fn monster(&self) -> bool {
        match self {
            MobKind::Pig(_)
            | MobKind::Cow(_)
            | MobKind::Mooshroom(_)
            | MobKind::Sheep(_)
            | MobKind::Chicken(_)
            | MobKind::Rabbit(_)
            | MobKind::Armadillo(_)
            | MobKind::Goat(_) | MobKind::Sniffer(_)
            | MobKind::Allay(_)
            | MobKind::Frog(_)
            | MobKind::Axolotl(_) | MobKind::Nautilus(_)
            | MobKind::Fauna(_)
            | MobKind::Equine(_)
            | MobKind::Aquatic(_)
            | MobKind::Villager(_)
            | MobKind::Trader(_)
            | MobKind::Bat(_)
            | MobKind::Golem(_)
            | MobKind::HappyGhast(_)
            | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => false,
            MobKind::Zombie(_) | MobKind::Raider(_) | MobKind::Guardian(_) => true,
            MobKind::Hostile(hostile) => hostile.monster(),
            MobKind::Nether(nether) => nether.monster(),
        }
    }

    pub fn slot_inventory(&self) -> Option<&SimpleContainer> {
        match self {
            MobKind::Villager(villager) => Some(&villager.inventory),
            MobKind::Trader(trader) => Some(&trader.inventory),
            MobKind::Nether(Nether::Piglin(piglin)) => Some(&piglin.inventory),
            MobKind::Raider(raider) => match &raider.class {
                RaiderClass::Pillager(pillager) => Some(&pillager.inventory),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn slot_inventory_mut(&mut self) -> Option<&mut SimpleContainer> {
        match self {
            MobKind::Villager(villager) => Some(&mut villager.inventory),
            MobKind::Trader(trader) => Some(&mut trader.inventory),
            MobKind::Nether(Nether::Piglin(piglin)) => Some(&mut piglin.inventory),
            MobKind::Raider(raider) => match &mut raider.class {
                RaiderClass::Pillager(pillager) => Some(&mut pillager.inventory),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn ageable(&self) -> Option<&Ageable> {
        match self {
            MobKind::Aquatic(aquatic) => aquatic.ageable(),
            MobKind::Villager(villager) => Some(&villager.ageable),
            MobKind::Trader(trader) => Some(&trader.ageable),
            MobKind::Hostile(hostile) => hostile.ageable(),
            _ => self.animal().map(|animal| &animal.ageable),
        }
    }

    pub fn ageable_mut(&mut self) -> Option<&mut Ageable> {
        match self {
            MobKind::Aquatic(aquatic) => aquatic.ageable_mut(),
            MobKind::Villager(villager) => Some(&mut villager.ageable),
            MobKind::Trader(trader) => Some(&mut trader.ageable),
            MobKind::Hostile(hostile) => hostile.ageable_mut(),
            _ => self.animal_mut().map(|animal| &mut animal.ageable),
        }
    }

    pub fn ambient_interval(&self) -> i32 {
        match self {
            MobKind::Pig(_)
            | MobKind::Cow(_)
            | MobKind::Mooshroom(_)
            | MobKind::Sheep(_)
            | MobKind::Chicken(_)
            | MobKind::Rabbit(_)
            | MobKind::Armadillo(_)
            | MobKind::Goat(_) | MobKind::Sniffer(_)
            | MobKind::Frog(_)
            | MobKind::Axolotl(_) | MobKind::Nautilus(_)
            | MobKind::Fauna(_)
            | MobKind::HappyGhast(_) => super::fauna::ambient_interval(self),
            MobKind::Zombie(_) | MobKind::Hostile(_) | MobKind::Raider(_) | MobKind::Allay(_) => MOB_AMBIENT_INTERVAL,
            MobKind::Aquatic(_) => aquatic::AMBIENT_INTERVAL,
            MobKind::Guardian(_) => super::guardian::AMBIENT_INTERVAL,
            MobKind::Golem(_) => super::golem::AMBIENT_INTERVAL,
            MobKind::Equine(_) => super::equine::AMBIENT_INTERVAL,
            MobKind::Villager(_) | MobKind::Trader(_) => villager::AMBIENT_INTERVAL,
            MobKind::Bat(_) | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => MOB_AMBIENT_INTERVAL,
            MobKind::Nether(nether) => nether.ambient_interval(),
        }
    }

    pub fn animal_mut(&mut self) -> Option<&mut Animal> {
        match self {
            MobKind::Pig(pig) => Some(&mut pig.animal),
            MobKind::Cow(cow) => Some(&mut cow.animal),
            MobKind::Mooshroom(mooshroom) => Some(&mut mooshroom.animal),
            MobKind::Sheep(sheep) => Some(&mut sheep.animal),
            MobKind::Chicken(chicken) => Some(&mut chicken.animal),
            MobKind::Rabbit(rabbit) => Some(&mut rabbit.animal),
            MobKind::Armadillo(armadillo) => Some(&mut armadillo.animal),
            MobKind::Goat(goat) => Some(&mut goat.animal),
            MobKind::Frog(frog) => Some(&mut frog.animal),
            MobKind::Axolotl(axolotl) => Some(&mut axolotl.animal),
            MobKind::Nautilus(nautilus) => Some(&mut nautilus.animal),
            MobKind::Sniffer(sniffer) => Some(&mut sniffer.animal),
            MobKind::HappyGhast(ghast) => Some(&mut ghast.animal),
            MobKind::Fauna(fauna) => Some(fauna.animal_mut()),
            MobKind::Equine(equine) => Some(&mut equine.animal),
            MobKind::Nether(nether) => nether.animal_mut(),
            MobKind::Allay(_) | MobKind::Zombie(_) | MobKind::Hostile(_) | MobKind::Raider(_) | MobKind::Aquatic(_) | MobKind::Guardian(_) | MobKind::Bat(_) | MobKind::Golem(_) | MobKind::Villager(_) | MobKind::Trader(_) | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => None,
        }
    }

    pub fn variants(&self) -> Option<&'static Variants> {
        match self {
            MobKind::Pig(_) => Some(&pig::VARIANTS),
            MobKind::Cow(_) => Some(&cow::VARIANTS),
            MobKind::Chicken(_) => Some(&chicken::VARIANTS),
            MobKind::Fauna(fauna) => fauna.variants(),
            MobKind::Mooshroom(_)
            | MobKind::Sheep(_)
            | MobKind::Rabbit(_)
            | MobKind::Armadillo(_)
            | MobKind::Goat(_) | MobKind::Sniffer(_)
            | MobKind::Allay(_)
            | MobKind::Frog(_)
            | MobKind::Axolotl(_) | MobKind::Nautilus(_)
            | MobKind::Zombie(_) | MobKind::Hostile(_) | MobKind::Raider(_) | MobKind::Guardian(_) | MobKind::Bat(_) | MobKind::Golem(_)
            | MobKind::Aquatic(_)
            | MobKind::Equine(_)
            | MobKind::Villager(_)
            | MobKind::Trader(_)
            | MobKind::Nether(_)
            | MobKind::HappyGhast(_)
            | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => None,
        }
    }
}
