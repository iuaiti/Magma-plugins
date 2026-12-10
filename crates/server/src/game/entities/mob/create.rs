use calcite_ai::{Controls, Selectors, Sensing};
use calcite_data::entity_types;
use calcite_random::RandomSource;

use super::combat::MobCombat;
use super::equipment::MobEquipment;
use super::living::{self, Living};
use super::navigation::Navigation;
use super::{MobKind, MobState, Pig, nether, raider, allay, aquatic, bat, golem, guardian, armadillo, armor_stand, axolotl, equine, chicken, cow, fauna, frog, goat, hostile, mannequin, mooshroom, pig, rabbit, sheep, sniffer, thinker, undead, villager, zombie};
use crate::game::entities::data::SynchedData;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::play::Located;
use crate::game::play::body::NEW_ENTITY_TURN;

pub fn create_mob(kind: usize, id: i32) -> Option<Entity> {
    let mob_kind = match entity_types()[kind].name {
        pig::PIG => MobKind::Pig(Pig::new()),
        cow::COW => MobKind::Cow(cow::Cow::default()),
        mooshroom::MOOSHROOM => MobKind::Mooshroom(mooshroom::Mooshroom::default()),
        sheep::SHEEP => MobKind::Sheep(sheep::Sheep::default()),
        chicken::CHICKEN => MobKind::Chicken(chicken::Chicken::default()),
        rabbit::RABBIT => MobKind::Rabbit(rabbit::Rabbit::default()),
        armadillo::ARMADILLO => MobKind::Armadillo(armadillo::Armadillo::default()),
        goat::GOAT => MobKind::Goat(goat::Goat::default()),
        frog::FROG => MobKind::Frog(frog::Frog::new()),
        axolotl::AXOLOTL => MobKind::Axolotl(axolotl::Axolotl::default()),
        super::nautilus::NAUTILUS => MobKind::Nautilus(super::nautilus::Nautilus::new(false)),
        super::nautilus::ZOMBIE_NAUTILUS => MobKind::Nautilus(super::nautilus::Nautilus::new(true)),
        sniffer::SNIFFER => MobKind::Sniffer(sniffer::Sniffer::default()),
        super::happy_ghast::HAPPY_GHAST => MobKind::HappyGhast(super::happy_ghast::HappyGhast::default()),
        allay::ALLAY => MobKind::Allay(allay::Allay::default()),
        villager::VILLAGER => MobKind::Villager(Box::default()),
        super::wandering_trader::WANDERING_TRADER => MobKind::Trader(Box::default()),
        zombie::ZOMBIE => MobKind::Zombie(zombie::Zombie::new(zombie::Breed::Zombie)),
        zombie::HUSK => MobKind::Zombie(zombie::Zombie::new(zombie::Breed::Husk)),
        zombie::DROWNED => MobKind::Zombie(zombie::Zombie::new(zombie::Breed::Drowned)),
        zombie::ZOMBIE_VILLAGER => MobKind::Zombie(zombie::Zombie::new(zombie::Breed::Villager)),
        super::zombified_piglin::ZOMBIFIED_PIGLIN => MobKind::Zombie(zombie::Zombie::new(zombie::Breed::Piglin)),
        zombie::FROSTBITE => MobKind::Zombie(zombie::Zombie::new(zombie::Breed::Frostbite)),
        bat::BAT => MobKind::Bat(bat::Bat::default()),
        armor_stand::ARMOR_STAND => MobKind::ArmorStand(armor_stand::ArmorStand::default()),
        mannequin::MANNEQUIN => MobKind::Mannequin(mannequin::Mannequin::new()),
        name => hostile::Hostile::create(name)
            .map(MobKind::Hostile)
            .or_else(|| fauna::Fauna::create(name).map(MobKind::Fauna))
            .or_else(|| equine::Equine::create(name).map(MobKind::Equine))
            .or_else(|| aquatic::Aquatic::create(name).map(MobKind::Aquatic))
            .or_else(|| guardian::Guardian::create(name).map(MobKind::Guardian))
            .or_else(|| golem::Golem::create(name).map(MobKind::Golem))
            .or_else(|| raider::Raider::create(name).map(MobKind::Raider))
            .or_else(|| nether::Nether::create(name).map(MobKind::Nether))?,
    };
    let mut data = SynchedData::of_type(kind)?;
    if let MobKind::Mannequin(_) = mob_kind {
        mannequin::Mannequin::constructed(&mut data);
    }
    if let MobKind::Bat(_) = mob_kind {
        bat::constructed(&mut data);
    }
    let living = Living::new(kind);
    let navigation = Navigation::ground(&living);
    let mut mob = MobState {
        living,
        selectors: Selectors::default(),
        controls: Controls::default(),
        sensing: Sensing::default(),
        navigation,
        persistence_required: false,
        can_pick_up_loot: false,
        home: None,
        ambient_sound_time: 0,
        panicking: false,
        target: None,
        combat: MobCombat::default(),
        equipment: MobEquipment::default(),
        kind: mob_kind,
        located: Located::default(),
        thinker: None,
        reins: None,
    };
    match &mob.kind {
        MobKind::Pig(_) => pig::register_goals(&mut mob),
        MobKind::Cow(_) | MobKind::Mooshroom(_) => cow::register_goals(&mut mob),
        MobKind::Sheep(_) => sheep::register_goals(&mut mob),
        MobKind::Chicken(_) => chicken::register_goals(&mut mob),
        MobKind::Rabbit(_) => rabbit::register_goals(&mut mob),
        MobKind::Armadillo(_) => mob.navigation.path.set_can_float(true),
        MobKind::Goat(_) => goat::constructed(&mut mob),
        MobKind::Frog(_) => frog::constructed(&mut mob),
        MobKind::Axolotl(_) => axolotl::constructed(&mut mob),
        MobKind::Nautilus(_) => super::nautilus::constructed(&mut mob),
        MobKind::Sniffer(_) => sniffer::constructed(&mut mob),
        MobKind::HappyGhast(_) => super::happy_ghast::constructed(&mut mob),
        MobKind::Allay(_) => allay::constructed(&mut mob),
        MobKind::Zombie(_) => undead::register_zombie_goals(&mut mob),
        MobKind::Hostile(_) => hostile::register_goals(&mut mob),
        MobKind::Fauna(_) => fauna::register_goals(&mut mob),
        MobKind::Equine(_) => equine::register_goals(&mut mob),
        MobKind::Aquatic(_) => aquatic::register_goals(&mut mob),
        MobKind::Guardian(guardian) => {
            let elder = guardian.elder;
            mob.persistence_required = elder;
            guardian::register_goals(&mut mob);
        }
        MobKind::Golem(_) => golem::register_goals(&mut mob),
        MobKind::Raider(_) => raider::register_goals(&mut mob),
        MobKind::Villager(_) => villager::constructed(&mut mob),
        MobKind::Trader(_) => {
            villager::avoid_fire(&mut mob);
            super::wandering_trader::register_goals(&mut mob);
        }
        MobKind::Nether(_) => nether::constructed(&mut mob),
        MobKind::Bat(_) | MobKind::ArmorStand(_) | MobKind::Mannequin(_) => {}
    }
    if matches!(&mob.kind, MobKind::Zombie(zombie) if zombie.villager.is_some()) {
        super::zombie_villager::constructed(&mut data, &mut calcite_random::LegacyRandom::new(calcite_random::unique_seed()));
    }
    let mut entity = Entity::new(id, kind, Behavior::Mob(Box::new(mob)), data);
    let Behavior::Mob(mob) = &mut entity.behavior else {
        unreachable!("the entity was just made a mob");
    };
    if let MobKind::Fauna(fauna) = &mut mob.kind {
        fauna.constructed(&mut entity.data);
    }
    let max = mob.living.max_health();
    living::set_health(&mut entity.data, &mob.living, max);
    let y_rot = entity.random.next_float() * NEW_ENTITY_TURN;
    entity.body.rotation[0] = y_rot;
    entity.body.head = y_rot;
    if let Behavior::Mob(mob) = &mut entity.behavior
        && let MobKind::Hostile(hostile::Hostile::Cube(_)) = mob.kind
    {
        mob.controls.movement.style = calcite_ai::constructed_steering(y_rot);
    }
    hostile::constructed_wither(&mut entity);
    entity.no_physics |= super::dragon::is_dragon(&entity);
    let Entity { random, behavior, data, .. } = &mut entity;
    if let Behavior::Mob(mob) = behavior {
        mob.thinker = thinker::make_brain(mob, data, Vec::new(), random);
        match &mut mob.kind {
            MobKind::Armadillo(armadillo) => armadillo.shell.constructed(random),
            MobKind::Chicken(chicken) => chicken.egg_time = chicken::next_egg_time(random),
            MobKind::Rabbit(_) => rabbit::constructed(random),
            MobKind::Guardian(_) => {
                random.next_float();
            }
            _ => {}
        }
        fauna::constructed_with_random(mob, random);
        golem::constructed_with_random(mob, random);
    }
    if let Behavior::Mob(mob) = behavior
        && let MobKind::Aquatic(aquatic) = &mut mob.kind
    {
        aquatic.constructed(random);
        aquatic::register_fish_goals(mob, random);
    }
    Some(entity)
}
