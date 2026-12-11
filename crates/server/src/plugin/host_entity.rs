use wasmtime::component::Resource;

use crate::plugin::bindings::generated::pumpkin::plugin::{
    attributes::{Attribute, AttributeModifier, ModifierOperation},
    common::{BlockPos, EntityPose, NbtTree},
    damage_types::DamageType,
    entity_types::EntityType,
    item_stack::ItemStack,
    text::TextComponent,
    uuid::Uuid,
    world::{
        AgeableData, BlockDirection, BoundingBox, BuiltinAiGoal, CatData, CreeperData, DyeColor,
        EndermanData, Entity, EquipmentSlot, FoxData, HostEntity, HostLivingEntity, HostMob,
        IronGolemData, LivingEntity, Mob, MobData, PathNodeType, RayTraceBlockResult,
        RayTraceEntityResult, RaycastResult, SheepData, ShulkerData, SlimeData, VillagerData,
        VillagerProfession, WolfData, World, ZombieData,
    },
};
use crate::plugin::bridge::{
    AttributeModifierWire, BuiltinAiGoalWire, EntityMutation, EntitySnapshot, EntityTarget,
    HostQuery, HostReply, LivingSnapshot, MobDataWire, MobSnapshot, RaycastBlockHit,
    RaycastEntityHit,
};
use crate::plugin::host_server::wit_from_u128;
use crate::plugin::host_text::PluginText;
use crate::plugin::host_world::{
    stored_nbt_from_wit, unexpected_reply, unsupported, wit_nbt_from_stored,
};
use crate::plugin::state::{EntityHandle, PluginState, WorldHandle};

macro_rules! string_enum_roundtrip_map {
    (
        $to_fn:ident,
        $from_fn:ident,
        $enum_ty:ident,
        $fallback:ident,
        $( ($variant:ident, $id:expr) ),*
        $(,)?
    ) => {
        pub(crate) fn $to_fn(value: $enum_ty) -> &'static str {
            match value {
                $( $enum_ty::$variant => $id, )*
            }
        }

        pub(crate) fn $from_fn(id: &str) -> $enum_ty {
            let short = id.strip_prefix("minecraft:").unwrap_or(id);
            match short {
                $( $id => $enum_ty::$variant, )*
                _ => $enum_ty::$fallback,
            }
        }
    };
}

macro_rules! string_enum_to_id_map {
    ($to_fn:ident, $enum_ty:ident, $( ($variant:ident, $id:expr) ),* $(,)?) => {
        pub(crate) fn $to_fn(value: $enum_ty) -> &'static str {
            match value {
                $( $enum_ty::$variant => $id, )*
            }
        }
    };
}

string_enum_roundtrip_map!(
    entity_type_short_id,
    entity_type_from_id,
    EntityType,
    Marker,
    (AcaciaBoat, "acacia_boat"),
    (AcaciaChestBoat, "acacia_chest_boat"),
    (Allay, "allay"),
    (AreaEffectCloud, "area_effect_cloud"),
    (Armadillo, "armadillo"),
    (ArmorStand, "armor_stand"),
    (Arrow, "arrow"),
    (Axolotl, "axolotl"),
    (BambooChestRaft, "bamboo_chest_raft"),
    (BambooRaft, "bamboo_raft"),
    (Bat, "bat"),
    (Bee, "bee"),
    (BirchBoat, "birch_boat"),
    (BirchChestBoat, "birch_chest_boat"),
    (Blaze, "blaze"),
    (BlockDisplay, "block_display"),
    (Bogged, "bogged"),
    (Breeze, "breeze"),
    (BreezeWindCharge, "breeze_wind_charge"),
    (Camel, "camel"),
    (CamelHusk, "camel_husk"),
    (Cat, "cat"),
    (CaveSpider, "cave_spider"),
    (CherryBoat, "cherry_boat"),
    (CherryChestBoat, "cherry_chest_boat"),
    (ChestMinecart, "chest_minecart"),
    (Chicken, "chicken"),
    (Cod, "cod"),
    (CommandBlockMinecart, "command_block_minecart"),
    (CopperGolem, "copper_golem"),
    (Cow, "cow"),
    (Creaking, "creaking"),
    (Creeper, "creeper"),
    (Cushion, "cushion"),
    (DarkOakBoat, "dark_oak_boat"),
    (DarkOakChestBoat, "dark_oak_chest_boat"),
    (Dolphin, "dolphin"),
    (Donkey, "donkey"),
    (DragonFireball, "dragon_fireball"),
    (Drowned, "drowned"),
    (Egg, "egg"),
    (ElderGuardian, "elder_guardian"),
    (EndCrystal, "end_crystal"),
    (EnderDragon, "ender_dragon"),
    (EnderPearl, "ender_pearl"),
    (Enderman, "enderman"),
    (Endermite, "endermite"),
    (Evoker, "evoker"),
    (EvokerFangs, "evoker_fangs"),
    (ExperienceBottle, "experience_bottle"),
    (ExperienceOrb, "experience_orb"),
    (EyeOfEnder, "eye_of_ender"),
    (FallingBlock, "falling_block"),
    (Fireball, "fireball"),
    (FireworkRocket, "firework_rocket"),
    (FishingBobber, "fishing_bobber"),
    (Fox, "fox"),
    (Frog, "frog"),
    (FurnaceMinecart, "furnace_minecart"),
    (Ghast, "ghast"),
    (Giant, "giant"),
    (GlowItemFrame, "glow_item_frame"),
    (GlowSquid, "glow_squid"),
    (Goat, "goat"),
    (Guardian, "guardian"),
    (HappyGhast, "happy_ghast"),
    (Hoglin, "hoglin"),
    (HopperMinecart, "hopper_minecart"),
    (Horse, "horse"),
    (Husk, "husk"),
    (Illusioner, "illusioner"),
    (Interaction, "interaction"),
    (IronGolem, "iron_golem"),
    (Item, "item"),
    (ItemDisplay, "item_display"),
    (ItemFrame, "item_frame"),
    (JungleBoat, "jungle_boat"),
    (JungleChestBoat, "jungle_chest_boat"),
    (LeashKnot, "leash_knot"),
    (LightningBolt, "lightning_bolt"),
    (LingeringPotion, "lingering_potion"),
    (Llama, "llama"),
    (LlamaSpit, "llama_spit"),
    (MagmaCube, "magma_cube"),
    (MangroveBoat, "mangrove_boat"),
    (MangroveChestBoat, "mangrove_chest_boat"),
    (Mannequin, "mannequin"),
    (Marker, "marker"),
    (Minecart, "minecart"),
    (Mooshroom, "mooshroom"),
    (Mule, "mule"),
    (Nautilus, "nautilus"),
    (OakBoat, "oak_boat"),
    (OakChestBoat, "oak_chest_boat"),
    (Ocelot, "ocelot"),
    (OminousItemSpawner, "ominous_item_spawner"),
    (Painting, "painting"),
    (PaleOakBoat, "pale_oak_boat"),
    (PaleOakChestBoat, "pale_oak_chest_boat"),
    (Panda, "panda"),
    (Parched, "parched"),
    (Parrot, "parrot"),
    (Phantom, "phantom"),
    (Pig, "pig"),
    (Piglin, "piglin"),
    (PiglinBrute, "piglin_brute"),
    (Pillager, "pillager"),
    (Player, "player"),
    (PolarBear, "polar_bear"),
    (PoplarBoat, "poplar_boat"),
    (PoplarChestBoat, "poplar_chest_boat"),
    (Pufferfish, "pufferfish"),
    (Rabbit, "rabbit"),
    (Ravager, "ravager"),
    (Salmon, "salmon"),
    (Sheep, "sheep"),
    (Shulker, "shulker"),
    (ShulkerBullet, "shulker_bullet"),
    (Silverfish, "silverfish"),
    (Skeleton, "skeleton"),
    (SkeletonHorse, "skeleton_horse"),
    (Slime, "slime"),
    (SmallFireball, "small_fireball"),
    (Sniffer, "sniffer"),
    (SnowGolem, "snow_golem"),
    (Snowball, "snowball"),
    (SpawnerMinecart, "spawner_minecart"),
    (SpectralArrow, "spectral_arrow"),
    (Spider, "spider"),
    (SplashPotion, "splash_potion"),
    (SpruceBoat, "spruce_boat"),
    (SpruceChestBoat, "spruce_chest_boat"),
    (Squid, "squid"),
    (Stray, "stray"),
    (Strider, "strider"),
    (SulfurCube, "sulfur_cube"),
    (Tadpole, "tadpole"),
    (TextDisplay, "text_display"),
    (Tnt, "tnt"),
    (TntMinecart, "tnt_minecart"),
    (TraderLlama, "trader_llama"),
    (Trident, "trident"),
    (TropicalFish, "tropical_fish"),
    (Turtle, "turtle"),
    (Vex, "vex"),
    (Villager, "villager"),
    (Vindicator, "vindicator"),
    (WanderingTrader, "wandering_trader"),
    (Warden, "warden"),
    (WindCharge, "wind_charge"),
    (Witch, "witch"),
    (Wither, "wither"),
    (WitherSkeleton, "wither_skeleton"),
    (WitherSkull, "wither_skull"),
    (Wolf, "wolf"),
    (Zoglin, "zoglin"),
    (Zombie, "zombie"),
    (ZombieHorse, "zombie_horse"),
    (ZombieNautilus, "zombie_nautilus"),
    (ZombieVillager, "zombie_villager"),
    (ZombifiedPiglin, "zombified_piglin"),
);

pub(crate) fn entity_type_to_id(value: EntityType) -> String {
    format!("minecraft:{}", entity_type_short_id(value))
}

string_enum_to_id_map!(
    attribute_short_id,
    Attribute,
    (AirDragModifier, "air_drag_modifier"),
    (Armor, "armor"),
    (ArmorToughness, "armor_toughness"),
    (AttackDamage, "attack_damage"),
    (AttackKnockback, "attack_knockback"),
    (AttackSpeed, "attack_speed"),
    (BelowNameDistance, "below_name_distance"),
    (BlockBreakSpeed, "block_break_speed"),
    (BlockInteractionRange, "block_interaction_range"),
    (Bounciness, "bounciness"),
    (BurningTime, "burning_time"),
    (CameraDistance, "camera_distance"),
    (
        ExplosionKnockbackResistance,
        "explosion_knockback_resistance"
    ),
    (EntityInteractionRange, "entity_interaction_range"),
    (FallDamageMultiplier, "fall_damage_multiplier"),
    (FlyingSpeed, "flying_speed"),
    (FollowRange, "follow_range"),
    (FrictionModifier, "friction_modifier"),
    (Gravity, "gravity"),
    (JumpStrength, "jump_strength"),
    (KnockbackResistance, "knockback_resistance"),
    (Luck, "luck"),
    (MaxAbsorption, "max_absorption"),
    (MaxHealth, "max_health"),
    (MiningEfficiency, "mining_efficiency"),
    (MovementEfficiency, "movement_efficiency"),
    (MovementSpeed, "movement_speed"),
    (NameTagDistance, "name_tag_distance"),
    (OxygenBonus, "oxygen_bonus"),
    (SafeFallDistance, "safe_fall_distance"),
    (Scale, "scale"),
    (SneakingSpeed, "sneaking_speed"),
    (SpawnReinforcements, "spawn_reinforcements"),
    (StepHeight, "step_height"),
    (SubmergedMiningSpeed, "submerged_mining_speed"),
    (SweepingDamageRatio, "sweeping_damage_ratio"),
    (TemptRange, "tempt_range"),
    (WaterMovementEfficiency, "water_movement_efficiency"),
    (WaypointTransmitRange, "waypoint_transmit_range"),
    (WaypointReceiveRange, "waypoint_receive_range"),
);

pub(crate) fn attribute_to_id(attr: Attribute) -> String {
    format!("minecraft:{}", attribute_short_id(attr))
}

string_enum_to_id_map!(
    damage_type_short_id,
    DamageType,
    (Arrow, "arrow"),
    (BadRespawnPoint, "bad_respawn_point"),
    (Cactus, "cactus"),
    (Campfire, "campfire"),
    (Cramming, "cramming"),
    (DragonBreath, "dragon_breath"),
    (Drown, "drown"),
    (DryOut, "dry_out"),
    (EnderPearl, "ender_pearl"),
    (Explosion, "explosion"),
    (Fall, "fall"),
    (FallingAnvil, "falling_anvil"),
    (FallingBlock, "falling_block"),
    (FallingStalactite, "falling_stalactite"),
    (Fireball, "fireball"),
    (Fireworks, "fireworks"),
    (FlyIntoWall, "fly_into_wall"),
    (Freeze, "freeze"),
    (Generic, "generic"),
    (GenericKill, "generic_kill"),
    (HotFloor, "hot_floor"),
    (InFire, "in_fire"),
    (InWall, "in_wall"),
    (IndirectMagic, "indirect_magic"),
    (Lava, "lava"),
    (LightningBolt, "lightning_bolt"),
    (MaceSmash, "mace_smash"),
    (Magic, "magic"),
    (MobAttack, "mob_attack"),
    (MobAttackNoAggro, "mob_attack_no_aggro"),
    (MobProjectile, "mob_projectile"),
    (OnFire, "on_fire"),
    (OutOfWorld, "out_of_world"),
    (OutsideBorder, "outside_border"),
    (PlayerAttack, "player_attack"),
    (PlayerExplosion, "player_explosion"),
    (SonicBoom, "sonic_boom"),
    (Spear, "spear"),
    (Spit, "spit"),
    (Stalagmite, "stalagmite"),
    (Starve, "starve"),
    (Sting, "sting"),
    (SulfurCubeHot, "sulfur_cube_hot"),
    (SweetBerryBush, "sweet_berry_bush"),
    (Thorns, "thorns"),
    (Thrown, "thrown"),
    (Trident, "trident"),
    (UnattributedFireball, "unattributed_fireball"),
    (WindCharge, "wind_charge"),
    (Wither, "wither"),
    (WitherSkull, "wither_skull"),
);

pub(crate) fn damage_type_to_id(damage_type: DamageType) -> String {
    format!("minecraft:{}", damage_type_short_id(damage_type))
}

pub(crate) fn block_direction_from_u8(face: u8) -> BlockDirection {
    match face {
        0 => BlockDirection::Down,
        1 => BlockDirection::Up,
        2 => BlockDirection::North,
        3 => BlockDirection::South,
        4 => BlockDirection::West,
        _ => BlockDirection::East,
    }
}

pub(crate) fn block_direction_to_u8(face: BlockDirection) -> u8 {
    match face {
        BlockDirection::Down => 0,
        BlockDirection::Up => 1,
        BlockDirection::North => 2,
        BlockDirection::South => 3,
        BlockDirection::West => 4,
        BlockDirection::East => 5,
    }
}

pub(crate) fn pose_from_i32(pose: i32) -> EntityPose {
    match pose {
        1 => EntityPose::FallFlying,
        2 => EntityPose::Sleeping,
        3 => EntityPose::Swimming,
        4 => EntityPose::SpinAttack,
        5 => EntityPose::Crouching,
        6 => EntityPose::LongJumping,
        7 => EntityPose::Dying,
        8 => EntityPose::Croaking,
        9 => EntityPose::UsingTongue,
        10 => EntityPose::Sitting,
        11 => EntityPose::Roaring,
        12 => EntityPose::Sniffing,
        13 => EntityPose::Emerging,
        14 => EntityPose::Digging,
        15 => EntityPose::Sliding,
        16 => EntityPose::Shooting,
        17 => EntityPose::Inhaling,
        _ => EntityPose::Standing,
    }
}

fn modifier_op_to_u8(op: ModifierOperation) -> u8 {
    match op {
        ModifierOperation::Add => 0,
        ModifierOperation::MultiplyBase => 1,
        ModifierOperation::MultiplyTotal => 2,
    }
}

fn modifier_op_from_u8(op: u8) -> ModifierOperation {
    match op {
        1 => ModifierOperation::MultiplyBase,
        2 => ModifierOperation::MultiplyTotal,
        _ => ModifierOperation::Add,
    }
}

fn equipment_slot_to_u8(slot: EquipmentSlot) -> u8 {
    match slot {
        EquipmentSlot::MainHand => 0,
        EquipmentSlot::OffHand => 1,
        EquipmentSlot::Feet => 2,
        EquipmentSlot::Legs => 3,
        EquipmentSlot::Chest => 4,
        EquipmentSlot::Head => 5,
        EquipmentSlot::Body => 6,
        EquipmentSlot::Saddle => 7,
    }
}

fn path_node_type_to_u8(node: PathNodeType) -> u8 {
    match node {
        PathNodeType::Blocked => 0,
        PathNodeType::Open => 1,
        PathNodeType::Walkable => 2,
        PathNodeType::WalkableDoor => 3,
        PathNodeType::Trapdoor => 4,
        PathNodeType::PowderSnow => 5,
        PathNodeType::DangerPowderSnow => 6,
        PathNodeType::Fence => 7,
        PathNodeType::Lava => 8,
        PathNodeType::Water => 9,
        PathNodeType::WaterBorder => 10,
        PathNodeType::Rail => 11,
        PathNodeType::UnpassableRail => 12,
        PathNodeType::DangerFire => 13,
        PathNodeType::DamageFire => 14,
        PathNodeType::DangerOther => 15,
        PathNodeType::DamageOther => 16,
        PathNodeType::DoorOpen => 17,
        PathNodeType::DoorWoodClosed => 18,
        PathNodeType::DoorIronClosed => 19,
        PathNodeType::Breach => 20,
        PathNodeType::Leaves => 21,
        PathNodeType::StickyHoney => 22,
        PathNodeType::Cocoa => 23,
        PathNodeType::DamageCautious => 24,
        PathNodeType::DangerTrapdoor => 25,
    }
}

fn dye_color_to_u8(color: DyeColor) -> u8 {
    match color {
        DyeColor::White => 0,
        DyeColor::Orange => 1,
        DyeColor::Magenta => 2,
        DyeColor::LightBlue => 3,
        DyeColor::Yellow => 4,
        DyeColor::Lime => 5,
        DyeColor::Pink => 6,
        DyeColor::Gray => 7,
        DyeColor::LightGray => 8,
        DyeColor::Cyan => 9,
        DyeColor::Purple => 10,
        DyeColor::Blue => 11,
        DyeColor::Brown => 12,
        DyeColor::Green => 13,
        DyeColor::Red => 14,
        DyeColor::Black => 15,
    }
}

fn dye_color_from_u8(color: u8) -> DyeColor {
    match color {
        1 => DyeColor::Orange,
        2 => DyeColor::Magenta,
        3 => DyeColor::LightBlue,
        4 => DyeColor::Yellow,
        5 => DyeColor::Lime,
        6 => DyeColor::Pink,
        7 => DyeColor::Gray,
        8 => DyeColor::LightGray,
        9 => DyeColor::Cyan,
        10 => DyeColor::Purple,
        11 => DyeColor::Blue,
        12 => DyeColor::Brown,
        13 => DyeColor::Green,
        14 => DyeColor::Red,
        15 => DyeColor::Black,
        _ => DyeColor::White,
    }
}

fn villager_profession_to_u8(prof: VillagerProfession) -> u8 {
    match prof {
        VillagerProfession::None => 0,
        VillagerProfession::Armorer => 1,
        VillagerProfession::Butcher => 2,
        VillagerProfession::Cartographer => 3,
        VillagerProfession::Cleric => 4,
        VillagerProfession::Farmer => 5,
        VillagerProfession::Fisherman => 6,
        VillagerProfession::Fletcher => 7,
        VillagerProfession::Leatherworker => 8,
        VillagerProfession::Librarian => 9,
        VillagerProfession::Mason => 10,
        VillagerProfession::Nitwit => 11,
        VillagerProfession::Shepherd => 12,
        VillagerProfession::Toolsmith => 13,
        VillagerProfession::Weaponsmith => 14,
    }
}

fn villager_profession_from_u8(prof: u8) -> VillagerProfession {
    match prof {
        1 => VillagerProfession::Armorer,
        2 => VillagerProfession::Butcher,
        3 => VillagerProfession::Cartographer,
        4 => VillagerProfession::Cleric,
        5 => VillagerProfession::Farmer,
        6 => VillagerProfession::Fisherman,
        7 => VillagerProfession::Fletcher,
        8 => VillagerProfession::Leatherworker,
        9 => VillagerProfession::Librarian,
        10 => VillagerProfession::Mason,
        11 => VillagerProfession::Nitwit,
        12 => VillagerProfession::Shepherd,
        13 => VillagerProfession::Toolsmith,
        14 => VillagerProfession::Weaponsmith,
        _ => VillagerProfession::None,
    }
}

fn mob_data_from_wire(wire: MobDataWire) -> MobData {
    match wire {
        MobDataWire::Sheep { color, is_sheared } => MobData::Sheep(SheepData {
            color: dye_color_from_u8(color),
            is_sheared,
        }),
        MobDataWire::Wolf {
            is_tamed,
            owner,
            is_sitting,
            collar_color,
            is_angry,
            is_begging,
        } => MobData::Wolf(WolfData {
            is_tamed,
            owner: owner.map(wit_from_u128),
            is_sitting,
            collar_color: dye_color_from_u8(collar_color),
            is_angry,
            is_begging,
        }),
        MobDataWire::Cat {
            is_tamed,
            owner,
            is_sitting,
            collar_color,
        } => MobData::Cat(CatData {
            is_tamed,
            owner: owner.map(wit_from_u128),
            is_sitting,
            collar_color: dye_color_from_u8(collar_color),
        }),
        MobDataWire::Villager {
            profession,
            level,
            experience,
        } => MobData::Villager(VillagerData {
            profession: villager_profession_from_u8(profession),
            level,
            experience,
        }),
        MobDataWire::Creeper {
            is_powered,
            fuse,
            is_ignited,
            explosion_radius,
        } => MobData::Creeper(CreeperData {
            is_powered,
            fuse,
            is_ignited,
            explosion_radius,
        }),
        MobDataWire::Slime { size } => MobData::Slime(SlimeData { size }),
        MobDataWire::Enderman {
            carried_block_state,
            is_screaming,
            is_staring,
        } => MobData::Enderman(EndermanData {
            carried_block_state,
            is_screaming,
            is_staring,
        }),
        MobDataWire::IronGolem { is_player_created } => {
            MobData::IronGolem(IronGolemData { is_player_created })
        }
        MobDataWire::Fox {
            is_sitting,
            is_sleeping,
            is_crouching,
        } => MobData::Fox(FoxData {
            is_sitting,
            is_sleeping,
            is_crouching,
        }),
        MobDataWire::Ageable {
            is_baby,
            age,
            in_love_ticks,
        } => MobData::Ageable(AgeableData {
            is_baby,
            age,
            in_love_ticks,
        }),
        MobDataWire::Zombie {
            is_baby,
            can_break_doors,
        } => MobData::Zombie(ZombieData {
            is_baby,
            can_break_doors,
        }),
        MobDataWire::Shulker {
            attached_face,
            peek_amount,
            color,
        } => MobData::Shulker(ShulkerData {
            attached_face: block_direction_from_u8(attached_face),
            peek_amount,
            color: color.map(dye_color_from_u8),
        }),
        MobDataWire::Generic => MobData::Generic,
    }
}

fn mob_data_to_wire(data: MobData) -> MobDataWire {
    match data {
        MobData::Sheep(d) => MobDataWire::Sheep {
            color: dye_color_to_u8(d.color),
            is_sheared: d.is_sheared,
        },
        MobData::Wolf(d) => MobDataWire::Wolf {
            is_tamed: d.is_tamed,
            owner: d
                .owner
                .map(|u| (u128::from(u.high) << 64) | u128::from(u.low)),
            is_sitting: d.is_sitting,
            collar_color: dye_color_to_u8(d.collar_color),
            is_angry: d.is_angry,
            is_begging: d.is_begging,
        },
        MobData::Cat(d) => MobDataWire::Cat {
            is_tamed: d.is_tamed,
            owner: d
                .owner
                .map(|u| (u128::from(u.high) << 64) | u128::from(u.low)),
            is_sitting: d.is_sitting,
            collar_color: dye_color_to_u8(d.collar_color),
        },
        MobData::Villager(d) => MobDataWire::Villager {
            profession: villager_profession_to_u8(d.profession),
            level: d.level,
            experience: d.experience,
        },
        MobData::Creeper(d) => MobDataWire::Creeper {
            is_powered: d.is_powered,
            fuse: d.fuse,
            is_ignited: d.is_ignited,
            explosion_radius: d.explosion_radius,
        },
        MobData::Slime(d) => MobDataWire::Slime { size: d.size },
        MobData::Enderman(d) => MobDataWire::Enderman {
            carried_block_state: d.carried_block_state,
            is_screaming: d.is_screaming,
            is_staring: d.is_staring,
        },
        MobData::IronGolem(d) => MobDataWire::IronGolem {
            is_player_created: d.is_player_created,
        },
        MobData::Fox(d) => MobDataWire::Fox {
            is_sitting: d.is_sitting,
            is_sleeping: d.is_sleeping,
            is_crouching: d.is_crouching,
        },
        MobData::Ageable(d) => MobDataWire::Ageable {
            is_baby: d.is_baby,
            age: d.age,
            in_love_ticks: d.in_love_ticks,
        },
        MobData::Zombie(d) => MobDataWire::Zombie {
            is_baby: d.is_baby,
            can_break_doors: d.can_break_doors,
        },
        MobData::Shulker(d) => MobDataWire::Shulker {
            attached_face: block_direction_to_u8(d.attached_face),
            peek_amount: d.peek_amount,
            color: d.color.map(dye_color_to_u8),
        },
        MobData::Generic => MobDataWire::Generic,
    }
}

fn goal_to_wire(goal: BuiltinAiGoal) -> BuiltinAiGoalWire {
    match goal {
        BuiltinAiGoal::Swim => BuiltinAiGoalWire::Swim,
        BuiltinAiGoal::WanderAround(s) => BuiltinAiGoalWire::WanderAround(s),
        BuiltinAiGoal::MeleeAttack(s) => BuiltinAiGoalWire::MeleeAttack(s),
        BuiltinAiGoal::LookAtPlayer(d) => BuiltinAiGoalWire::LookAtPlayer(d),
        BuiltinAiGoal::LookAround => BuiltinAiGoalWire::LookAround,
        BuiltinAiGoal::EscapeDanger(s) => BuiltinAiGoalWire::EscapeDanger(s),
        BuiltinAiGoal::AvoidEntity(d) => BuiltinAiGoalWire::AvoidEntity(d),
        BuiltinAiGoal::BlazeAttack => BuiltinAiGoalWire::BlazeAttack,
        BuiltinAiGoal::CreeperIgnite => BuiltinAiGoalWire::CreeperIgnite,
        BuiltinAiGoal::EatGrass => BuiltinAiGoalWire::EatGrass,
        BuiltinAiGoal::ZombieAttack(s) => BuiltinAiGoalWire::ZombieAttack(s),
    }
}

pub(crate) fn handle_to_target(handle: &EntityHandle) -> EntityTarget {
    match handle {
        EntityHandle::Player(p) => EntityTarget::Player(p.conn_id),
        EntityHandle::World {
            level_index,
            entity_id,
            ..
        } => EntityTarget::Entity {
            level_index: *level_index,
            entity_id: *entity_id,
        },
    }
}

pub(crate) fn entity_handle_from_snapshot(snap: &EntitySnapshot) -> EntityHandle {
    if let Some(player) = &snap.player_snapshot {
        EntityHandle::Player(player.clone())
    } else {
        EntityHandle::World {
            level_index: snap.level_index,
            entity_id: snap.entity_id,
            uuid: snap.uuid,
            entity_type: snap.entity_type.clone(),
            is_living: snap.is_living,
            is_mob: snap.is_mob,
        }
    }
}

pub(crate) fn ray_block_hit_to_wit(hit: RaycastBlockHit) -> RayTraceBlockResult {
    RayTraceBlockResult {
        pos: BlockPos {
            x: hit.pos[0],
            y: hit.pos[1],
            z: hit.pos[2],
        },
        face: block_direction_from_u8(hit.face),
        hit_pos: (hit.hit_pos[0], hit.hit_pos[1], hit.hit_pos[2]),
    }
}

pub(crate) fn ray_entity_hit_to_wit(
    state: &mut PluginState,
    hit: RaycastEntityHit,
) -> RayTraceEntityResult {
    let handle = entity_handle_from_snapshot(&hit.entity);
    RayTraceEntityResult {
        entity: state.push_entity(handle),
        hit_pos: (hit.hit_pos[0], hit.hit_pos[1], hit.hit_pos[2]),
        distance: hit.distance,
    }
}

fn snapshot_from_live_player(live: crate::plugin::bridge::LivePlayerState) -> EntitySnapshot {
    EntitySnapshot {
        entity_id: i32::try_from(live.entity_id).unwrap_or(0),
        uuid: live.snapshot.uuid,
        entity_type: "minecraft:player".to_owned(),
        level_index: live.level_index,
        world_name: live.world_name,
        position: [live.position.0, live.position.1, live.position.2],
        velocity: [0.0, 0.0, 0.0],
        yaw: live.yaw,
        pitch: live.pitch,
        head_yaw: live.head_yaw,
        eye_height: live.eye_height,
        width: live.width,
        height: live.height,
        on_ground: live.on_ground,
        sneaking: live.sneaking,
        sprinting: live.sprinting,
        swimming: live.swimming,
        glowing: false,
        invisible: live.invisible,
        fall_flying: false,
        silent: false,
        no_gravity: false,
        invulnerable: live.invulnerable,
        on_fire: false,
        has_visual_fire: false,
        fire_ticks: 0,
        air: 300,
        max_air: 300,
        fall_distance: 0.0,
        portal_cooldown: 0,
        ticks_lived: 0,
        pose: 0,
        name: live.snapshot.name.clone(),
        custom_name: None,
        custom_name_visible: false,
        vehicle: None,
        passengers: Vec::new(),
        in_water: false,
        in_lava: false,
        is_living: true,
        is_mob: false,
        player_snapshot: Some(live.snapshot),
    }
}

fn require_entity_snapshot_for_handle(
    state: &PluginState,
    method: &str,
    handle: &EntityHandle,
) -> wasmtime::Result<EntitySnapshot> {
    let target = handle_to_target(handle);
    if let Some(reply) = state.query_live(HostQuery::GetEntity(target)) {
        match reply {
            HostReply::Entity(Some(snap)) => return Ok(*snap),
            HostReply::Entity(None) => return Err(wasmtime::format_err!("{method}: entity gone")),
            other => return Err(unexpected_reply(method, other)),
        }
    }
    if let EntityHandle::Player(p) = handle {
        match state.require_live(method, HostQuery::PlayerGetState(p.conn_id))? {
            HostReply::PlayerState(Some(live)) => return Ok(snapshot_from_live_player(*live)),
            HostReply::PlayerState(None) => {
                return Err(wasmtime::format_err!("{method}: player is offline"));
            }
            other => return Err(unexpected_reply(method, other)),
        }
    }
    Err(wasmtime::format_err!(
        "live host bridge unavailable for {method}"
    ))
}

fn require_entity_snap(
    state: &PluginState,
    method: &str,
    res: &Resource<Entity>,
) -> wasmtime::Result<EntitySnapshot> {
    let handle = state.get_entity(res)?.clone();
    require_entity_snapshot_for_handle(state, method, &handle)
}

fn require_living_snap(
    state: &PluginState,
    method: &str,
    res: &Resource<LivingEntity>,
) -> wasmtime::Result<LivingSnapshot> {
    let handle = state.get_living_entity(res)?.clone();
    let target = handle_to_target(&handle);
    match state.require_live(method, HostQuery::GetLiving(target))? {
        HostReply::Living(Some(snap)) => Ok(*snap),
        HostReply::Living(None) => Err(wasmtime::format_err!(
            "{method}: living entity no longer exists"
        )),
        other => Err(unexpected_reply(method, other)),
    }
}

fn require_mob_snap(
    state: &PluginState,
    method: &str,
    res: &Resource<Mob>,
) -> wasmtime::Result<MobSnapshot> {
    let handle = state.get_mob(res)?.clone();
    let target = handle_to_target(&handle);
    match state.require_live(method, HostQuery::GetMob(target))? {
        HostReply::Mob(Some(snap)) => Ok(*snap),
        HostReply::Mob(None) => Err(wasmtime::format_err!("{method}: mob no longer exists")),
        other => Err(unexpected_reply(method, other)),
    }
}

fn mutate_entity(
    state: &PluginState,
    method: &str,
    target: EntityTarget,
    mutation: EntityMutation,
) -> wasmtime::Result<bool> {
    match state.require_live(
        method,
        HostQuery::MutateEntity {
            target,
            mutation: Box::new(mutation),
        },
    )? {
        HostReply::Bool(ok) => Ok(ok),
        HostReply::Unit => Ok(true),
        other => Err(unexpected_reply(method, other)),
    }
}

impl HostEntity for PluginState {
    fn get_id(&mut self, self_: Resource<Entity>) -> wasmtime::Result<u32> {
        let snap = require_entity_snap(self, "entity.get-id", &self_)?;
        Ok(u32::try_from(snap.entity_id).unwrap_or(0))
    }

    fn get_uuid(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Uuid> {
        Ok(wit_from_u128(self.get_entity(&self_)?.uuid()))
    }

    fn get_type(&mut self, self_: Resource<Entity>) -> wasmtime::Result<EntityType> {
        Ok(entity_type_from_id(self.get_entity(&self_)?.entity_type()))
    }

    fn get_position(&mut self, self_: Resource<Entity>) -> wasmtime::Result<(f64, f64, f64)> {
        let pos = require_entity_snap(self, "entity.get-position", &self_)?.position;
        Ok((pos[0], pos[1], pos[2]))
    }

    fn get_world(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Resource<World>> {
        let snap = require_entity_snap(self, "entity.get-world", &self_)?;
        Ok(self.push_world(WorldHandle {
            level_index: snap.level_index,
            name: snap.world_name,
        }))
    }

    fn get_yaw(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-yaw", &self_)?.yaw)
    }

    fn get_pitch(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-pitch", &self_)?.pitch)
    }

    fn get_head_yaw(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-head-yaw", &self_)?.head_yaw)
    }

    fn teleport(
        &mut self,
        self_: Resource<Entity>,
        pos: (f64, f64, f64),
        world_ref: Resource<World>,
    ) -> wasmtime::Result<()> {
        let level_index = self.take_world(world_ref)?.level_index;
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.teleport",
            target,
            EntityMutation::Teleport {
                level_index,
                pos: [pos.0, pos.1, pos.2],
            },
        )?;
        Ok(())
    }

    fn set_velocity(
        &mut self,
        self_: Resource<Entity>,
        velocity: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-velocity",
            target,
            EntityMutation::SetVelocity([velocity.0, velocity.1, velocity.2]),
        )?;
        Ok(())
    }

    fn get_velocity(&mut self, self_: Resource<Entity>) -> wasmtime::Result<(f64, f64, f64)> {
        let v = require_entity_snap(self, "entity.get-velocity", &self_)?.velocity;
        Ok((v[0], v[1], v[2]))
    }

    fn get_pose(&mut self, self_: Resource<Entity>) -> wasmtime::Result<EntityPose> {
        let pose = require_entity_snap(self, "entity.get-pose", &self_)?.pose;
        Ok(pose_from_i32(pose))
    }

    fn get_name(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Resource<TextComponent>> {
        let name = require_entity_snap(self, "entity.get-name", &self_)?.name;
        Ok(self.push_text(PluginText::plain(name)))
    }

    fn set_custom_name(
        &mut self,
        self_: Resource<Entity>,
        name: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = self.take_text(name)?.to_nbt();
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-custom-name",
            target,
            EntityMutation::SetCustomName(tag),
        )?;
        Ok(())
    }

    fn get_custom_name(
        &mut self,
        self_: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<TextComponent>>> {
        let snap = require_entity_snap(self, "entity.get-custom-name", &self_)?;
        Ok(snap
            .custom_name
            .map(|tag| self.push_text(PluginText::from_nbt_tag(tag))))
    }

    fn set_custom_name_visible(
        &mut self,
        self_: Resource<Entity>,
        visible: bool,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-custom-name-visible",
            target,
            EntityMutation::SetCustomNameVisible(visible),
        )?;
        Ok(())
    }

    fn is_custom_name_visible(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-custom-name-visible", &self_)?.custom_name_visible)
    }

    fn is_invulnerable(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-invulnerable", &self_)?.invulnerable)
    }

    fn set_invulnerable(
        &mut self,
        self_: Resource<Entity>,
        invulnerable: bool,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-invulnerable",
            target,
            EntityMutation::SetInvulnerable(invulnerable),
        )?;
        Ok(())
    }

    fn get_fire_ticks(&mut self, self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Ok(require_entity_snap(self, "entity.get-fire-ticks", &self_)?.fire_ticks)
    }

    fn set_fire_ticks(&mut self, self_: Resource<Entity>, ticks: i32) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-fire-ticks",
            target,
            EntityMutation::SetFireTicks(ticks),
        )?;
        Ok(())
    }

    fn get_fall_distance(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-fall-distance", &self_)?.fall_distance)
    }

    fn set_fall_distance(
        &mut self,
        self_: Resource<Entity>,
        distance: f32,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-fall-distance",
            target,
            EntityMutation::SetFallDistance(distance),
        )?;
        Ok(())
    }

    fn get_ticks_lived(&mut self, self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Ok(require_entity_snap(self, "entity.get-ticks-lived", &self_)?.ticks_lived)
    }

    fn set_ticks_lived(&mut self, self_: Resource<Entity>, ticks: i32) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-ticks-lived",
            target,
            EntityMutation::SetTicksLived(ticks),
        )?;
        Ok(())
    }

    fn is_sneaking(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-sneaking", &self_)?.sneaking)
    }

    fn set_sneaking(&mut self, self_: Resource<Entity>, sneaking: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-sneaking",
            target,
            EntityMutation::SetSneaking(sneaking),
        )?;
        Ok(())
    }

    fn is_sprinting(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-sprinting", &self_)?.sprinting)
    }

    fn set_sprinting(&mut self, self_: Resource<Entity>, sprinting: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-sprinting",
            target,
            EntityMutation::SetSprinting(sprinting),
        )?;
        Ok(())
    }

    fn is_swimming(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-swimming", &self_)?.swimming)
    }

    fn set_swimming(&mut self, self_: Resource<Entity>, swimming: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-swimming",
            target,
            EntityMutation::SetSwimming(swimming),
        )?;
        Ok(())
    }

    fn is_invisible(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-invisible", &self_)?.invisible)
    }

    fn set_invisible(&mut self, self_: Resource<Entity>, invisible: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-invisible",
            target,
            EntityMutation::SetInvisible(invisible),
        )?;
        Ok(())
    }

    fn is_glowing(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-glowing", &self_)?.glowing)
    }

    fn set_glowing(&mut self, self_: Resource<Entity>, glowing: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-glowing",
            target,
            EntityMutation::SetGlowing(glowing),
        )?;
        Ok(())
    }

    fn is_fall_flying(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-fall-flying", &self_)?.fall_flying)
    }

    fn set_fall_flying(
        &mut self,
        self_: Resource<Entity>,
        fall_flying: bool,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-fall-flying",
            target,
            EntityMutation::SetFallFlying(fall_flying),
        )?;
        Ok(())
    }

    fn is_silent(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-silent", &self_)?.silent)
    }

    fn set_silent(&mut self, self_: Resource<Entity>, silent: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-silent",
            target,
            EntityMutation::SetSilent(silent),
        )?;
        Ok(())
    }

    fn has_gravity(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(!require_entity_snap(self, "entity.has-gravity", &self_)?.no_gravity)
    }

    fn set_has_gravity(&mut self, self_: Resource<Entity>, gravity: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-has-gravity",
            target,
            EntityMutation::SetHasGravity(gravity),
        )?;
        Ok(())
    }

    fn get_width(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-width", &self_)?.width)
    }

    fn get_height(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-height", &self_)?.height)
    }

    fn set_rotation(
        &mut self,
        self_: Resource<Entity>,
        yaw: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-rotation",
            target,
            EntityMutation::SetRotation { yaw, pitch },
        )?;
        Ok(())
    }

    fn is_on_ground(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-on-ground", &self_)?.on_ground)
    }

    fn is_on_fire(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-on-fire", &self_)?.on_fire)
    }

    fn set_on_fire(&mut self, self_: Resource<Entity>, on_fire: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-on-fire",
            target,
            EntityMutation::SetOnFire(on_fire),
        )?;
        Ok(())
    }

    fn has_visual_fire(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.has-visual-fire", &self_)?.has_visual_fire)
    }

    fn set_visual_fire(
        &mut self,
        self_: Resource<Entity>,
        visual_fire: bool,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-visual-fire",
            target,
            EntityMutation::SetVisualFire(visual_fire),
        )?;
        Ok(())
    }

    fn get_portal_cooldown(&mut self, self_: Resource<Entity>) -> wasmtime::Result<u32> {
        Ok(require_entity_snap(self, "entity.get-portal-cooldown", &self_)?.portal_cooldown)
    }

    fn set_portal_cooldown(
        &mut self,
        self_: Resource<Entity>,
        cooldown: u32,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-portal-cooldown",
            target,
            EntityMutation::SetPortalCooldown(cooldown),
        )?;
        Ok(())
    }

    fn get_remaining_air(&mut self, self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Ok(require_entity_snap(self, "entity.get-remaining-air", &self_)?.air)
    }

    fn set_remaining_air(&mut self, self_: Resource<Entity>, air: i32) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-remaining-air",
            target,
            EntityMutation::SetRemainingAir(air),
        )?;
        Ok(())
    }

    fn get_max_air(&mut self, self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Ok(require_entity_snap(self, "entity.get-max-air", &self_)?.max_air)
    }

    fn get_eye_height(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(require_entity_snap(self, "entity.get-eye-height", &self_)?.eye_height)
    }

    fn get_eye_position(&mut self, self_: Resource<Entity>) -> wasmtime::Result<(f64, f64, f64)> {
        let snap = require_entity_snap(self, "entity.get-eye-position", &self_)?;
        Ok((
            snap.position[0],
            snap.position[1] + f64::from(snap.eye_height),
            snap.position[2],
        ))
    }

    fn get_nearby_entities(
        &mut self,
        self_: Resource<Entity>,
        x: f64,
        y: f64,
        z: f64,
    ) -> wasmtime::Result<Vec<Resource<Entity>>> {
        let target = handle_to_target(self.get_entity(&self_)?);
        match self.require_live(
            "entity.get-nearby-entities",
            HostQuery::EntityGetNearby {
                target,
                half_extents: [x.max(0.0), y.max(0.0), z.max(0.0)],
            },
        )? {
            HostReply::Entities(list) => Ok(list
                .into_iter()
                .map(|snap| self.push_entity(entity_handle_from_snapshot(&snap)))
                .collect()),
            other => Err(unexpected_reply("entity.get-nearby-entities", other)),
        }
    }

    fn get_vehicle(
        &mut self,
        self_: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        let snap = require_entity_snap(self, "entity.get-vehicle", &self_)?;
        Ok(snap
            .vehicle
            .map(|v| self.push_entity(entity_handle_from_snapshot(&v))))
    }

    fn set_vehicle(
        &mut self,
        self_: Resource<Entity>,
        vehicle: Option<Resource<Entity>>,
    ) -> wasmtime::Result<()> {
        let vehicle_target = match vehicle {
            Some(v) => {
                let handle = self
                    .entities
                    .remove(v.rep())
                    .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
                Some(handle_to_target(&handle))
            }
            None => None,
        };
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.set-vehicle",
            target,
            EntityMutation::SetVehicle(vehicle_target),
        )?;
        Ok(())
    }

    fn get_passengers(
        &mut self,
        self_: Resource<Entity>,
    ) -> wasmtime::Result<Vec<Resource<Entity>>> {
        let snap = require_entity_snap(self, "entity.get-passengers", &self_)?;
        Ok(snap
            .passengers
            .into_iter()
            .map(|p| self.push_entity(entity_handle_from_snapshot(&p)))
            .collect())
    }

    fn add_passenger(
        &mut self,
        self_: Resource<Entity>,
        passenger: Resource<Entity>,
    ) -> wasmtime::Result<()> {
        let p_handle = self
            .entities
            .remove(passenger.rep())
            .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.add-passenger",
            target,
            EntityMutation::AddPassenger(handle_to_target(&p_handle)),
        )?;
        Ok(())
    }

    fn remove_passenger(
        &mut self,
        self_: Resource<Entity>,
        passenger: Resource<Entity>,
    ) -> wasmtime::Result<()> {
        let p_handle = self
            .entities
            .remove(passenger.rep())
            .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.remove-passenger",
            target,
            EntityMutation::RemovePassenger(handle_to_target(&p_handle)),
        )?;
        Ok(())
    }

    fn eject_passengers(&mut self, self_: Resource<Entity>) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.eject-passengers",
            target,
            EntityMutation::EjectPassengers,
        )?;
        Ok(())
    }

    fn get_bounding_box(&mut self, self_: Resource<Entity>) -> wasmtime::Result<BoundingBox> {
        let snap = require_entity_snap(self, "entity.get-bounding-box", &self_)?;
        let hw = f64::from(snap.width) * 0.5;
        let h = f64::from(snap.height);
        Ok(BoundingBox {
            min: (
                snap.position[0] - hw,
                snap.position[1],
                snap.position[2] - hw,
            ),
            max: (
                snap.position[0] + hw,
                snap.position[1] + h,
                snap.position[2] + hw,
            ),
        })
    }

    fn is_in_water(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-in-water", &self_)?.in_water)
    }

    fn is_in_lava(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(require_entity_snap(self, "entity.is-in-lava", &self_)?.in_lava)
    }

    fn remove(&mut self, self_: Resource<Entity>) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(self, "entity.remove", target, EntityMutation::Remove)?;
        Ok(())
    }

    fn raycast(
        &mut self,
        self_: Resource<Entity>,
        max_distance: f64,
        fluid_handling: bool,
    ) -> wasmtime::Result<Option<RaycastResult>> {
        let target = handle_to_target(self.get_entity(&self_)?);
        match self.require_live(
            "entity.raycast",
            HostQuery::EntityRaycastBlock {
                target,
                max_distance,
                include_fluids: fluid_handling,
            },
        )? {
            HostReply::RaycastBlock(opt) => Ok(opt.map(|hit| RaycastResult {
                pos: BlockPos {
                    x: hit.pos[0],
                    y: hit.pos[1],
                    z: hit.pos[2],
                },
                face: block_direction_from_u8(hit.face),
            })),
            other => Err(unexpected_reply("entity.raycast", other)),
        }
    }

    fn ray_trace_block(
        &mut self,
        self_: Resource<Entity>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        let target = handle_to_target(self.get_entity(&self_)?);
        match self.require_live(
            "entity.ray-trace-block",
            HostQuery::EntityRaycastBlock {
                target,
                max_distance,
                include_fluids,
            },
        )? {
            HostReply::RaycastBlock(opt) => Ok(opt.map(ray_block_hit_to_wit)),
            other => Err(unexpected_reply("entity.ray-trace-block", other)),
        }
    }

    fn ray_trace_entity(
        &mut self,
        self_: Resource<Entity>,
        max_distance: f64,
    ) -> wasmtime::Result<Option<RayTraceEntityResult>> {
        let target = handle_to_target(self.get_entity(&self_)?);
        match self.require_live(
            "entity.ray-trace-entity",
            HostQuery::EntityRaycastEntity {
                target,
                max_distance,
            },
        )? {
            HostReply::RaycastEntities(mut list) => Ok(if list.is_empty() {
                None
            } else {
                Some(ray_entity_hit_to_wit(self, list.swap_remove(0)))
            }),
            other => Err(unexpected_reply("entity.ray-trace-entity", other)),
        }
    }

    fn get_target_entity(
        &mut self,
        self_: Resource<Entity>,
        max_distance: f64,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        Ok(self
            .ray_trace_entity(self_, max_distance)?
            .map(|hit| hit.entity))
    }

    fn set_custom_data(
        &mut self,
        self_: Resource<Entity>,
        namespace: String,
        key: String,
        value: NbtTree,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let stored = Box::new(stored_nbt_from_wit(value)?);
        let _ = mutate_entity(
            self,
            "entity.set-custom-data",
            target,
            EntityMutation::SetCustomData {
                namespace,
                key,
                value: stored,
            },
        )?;
        Ok(())
    }

    fn get_custom_data(
        &mut self,
        self_: Resource<Entity>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<Option<NbtTree>> {
        let target = handle_to_target(self.get_entity(&self_)?);
        match self.require_live(
            "entity.get-custom-data",
            HostQuery::EntityGetCustomData {
                target,
                namespace,
                key,
            },
        )? {
            HostReply::CustomData(opt) => Ok(opt.map(|tree| wit_nbt_from_stored(*tree))),
            other => Err(unexpected_reply("entity.get-custom-data", other)),
        }
    }

    fn remove_custom_data(
        &mut self,
        self_: Resource<Entity>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "entity.remove-custom-data",
            target,
            EntityMutation::RemoveCustomData { namespace, key },
        )?;
        Ok(())
    }

    fn has_custom_data(
        &mut self,
        self_: Resource<Entity>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<bool> {
        let target = handle_to_target(self.get_entity(&self_)?);
        self.require_bool(
            "entity.has-custom-data",
            HostQuery::EntityHasCustomData {
                target,
                namespace,
                key,
            },
        )
    }

    fn as_living(
        &mut self,
        self_: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<LivingEntity>>> {
        let handle = self.get_entity(&self_)?.clone();
        Ok(handle.is_living().then(|| self.push_living_entity(handle)))
    }

    fn as_mob(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Option<Resource<Mob>>> {
        let handle = self.get_entity(&self_)?.clone();
        Ok(handle.is_mob().then(|| self.push_mob(handle)))
    }

    fn is_living(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(self.get_entity(&self_)?.is_living())
    }

    fn is_mob(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(self.get_entity(&self_)?.is_mob())
    }

    fn drop(&mut self, rep: Resource<Entity>) -> wasmtime::Result<()> {
        self.entities.remove(rep.rep());
        Ok(())
    }
}

impl HostLivingEntity for PluginState {
    fn as_entity(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<Resource<Entity>> {
        let handle = self.get_living_entity(&self_)?.clone();
        Ok(self.push_entity(handle))
    }

    fn as_mob(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<Option<Resource<Mob>>> {
        let handle = self.get_living_entity(&self_)?.clone();
        Ok(handle.is_mob().then(|| self.push_mob(handle)))
    }

    fn is_mob(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<bool> {
        Ok(self.get_living_entity(&self_)?.is_mob())
    }

    fn get_health(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<f32> {
        Ok(require_living_snap(self, "living-entity.get-health", &self_)?.health)
    }

    fn set_health(&mut self, self_: Resource<LivingEntity>, health: f32) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.set-health",
            target,
            EntityMutation::SetHealth(health),
        )?;
        Ok(())
    }

    fn get_max_health(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<f32> {
        Ok(require_living_snap(self, "living-entity.get-max-health", &self_)?.max_health)
    }

    fn set_max_health(
        &mut self,
        self_: Resource<LivingEntity>,
        max_health: f32,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.set-max-health",
            target,
            EntityMutation::SetMaxHealth(max_health),
        )?;
        Ok(())
    }

    fn damage(
        &mut self,
        self_: Resource<LivingEntity>,
        amount: f32,
        damage_type: DamageType,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.damage",
            target,
            EntityMutation::Damage {
                amount,
                damage_type: damage_type_to_id(damage_type),
            },
        )?;
        Ok(())
    }

    fn is_dead(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<bool> {
        Ok(require_living_snap(self, "living-entity.is-dead", &self_)?.is_dead)
    }

    fn get_absorption(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<f32> {
        Ok(require_living_snap(self, "living-entity.get-absorption", &self_)?.absorption)
    }

    fn set_absorption(
        &mut self,
        self_: Resource<LivingEntity>,
        amount: f32,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.set-absorption",
            target,
            EntityMutation::SetAbsorption(amount),
        )?;
        Ok(())
    }

    fn get_attribute_value(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
    ) -> wasmtime::Result<f64> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        match self.require_live(
            "living-entity.get-attribute-value",
            HostQuery::LivingGetAttribute {
                target,
                attribute: attribute_to_id(attr),
            },
        )? {
            HostReply::Attribute(Some(wire)) => Ok(wire.value),
            HostReply::Attribute(None) => Ok(0.0),
            other => Err(unexpected_reply("living-entity.get-attribute-value", other)),
        }
    }

    fn get_attribute_base(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
    ) -> wasmtime::Result<f64> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        match self.require_live(
            "living-entity.get-attribute-base",
            HostQuery::LivingGetAttribute {
                target,
                attribute: attribute_to_id(attr),
            },
        )? {
            HostReply::Attribute(Some(wire)) => Ok(wire.base),
            HostReply::Attribute(None) => Ok(0.0),
            other => Err(unexpected_reply("living-entity.get-attribute-base", other)),
        }
    }

    fn set_attribute_base(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
        value: f64,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.set-attribute-base",
            target,
            EntityMutation::SetAttributeBase {
                attribute: attribute_to_id(attr),
                value,
            },
        )?;
        Ok(())
    }

    fn add_attribute_modifier(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
        modifier: AttributeModifier,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.add-attribute-modifier",
            target,
            EntityMutation::AddAttributeModifier {
                attribute: attribute_to_id(attr),
                modifier: AttributeModifierWire {
                    id: modifier.id,
                    amount: modifier.amount,
                    operation: modifier_op_to_u8(modifier.operation),
                },
            },
        )?;
        Ok(())
    }

    fn remove_attribute_modifier(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
        id: String,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.remove-attribute-modifier",
            target,
            EntityMutation::RemoveAttributeModifier {
                attribute: attribute_to_id(attr),
                id,
            },
        )?;
        Ok(())
    }

    fn get_attribute_modifiers(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
    ) -> wasmtime::Result<Vec<AttributeModifier>> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        match self.require_live(
            "living-entity.get-attribute-modifiers",
            HostQuery::LivingGetAttribute {
                target,
                attribute: attribute_to_id(attr),
            },
        )? {
            HostReply::Attribute(Some(wire)) => Ok(wire
                .modifiers
                .into_iter()
                .map(|m| AttributeModifier {
                    id: m.id,
                    amount: m.amount,
                    operation: modifier_op_from_u8(m.operation),
                })
                .collect()),
            HostReply::Attribute(None) => Ok(Vec::new()),
            other => Err(unexpected_reply(
                "living-entity.get-attribute-modifiers",
                other,
            )),
        }
    }

    fn reset_attribute(
        &mut self,
        self_: Resource<LivingEntity>,
        attr: Attribute,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.reset-attribute",
            target,
            EntityMutation::ResetAttribute(attribute_to_id(attr)),
        )?;
        Ok(())
    }

    fn reset_all_attributes(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.reset-all-attributes",
            target,
            EntityMutation::ResetAllAttributes,
        )?;
        Ok(())
    }

    fn get_equipment(
        &mut self,
        self_: Resource<LivingEntity>,
        slot: EquipmentSlot,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        match self.require_live(
            "living-entity.get-equipment",
            HostQuery::LivingGetEquipment {
                target,
                slot: equipment_slot_to_u8(slot),
            },
        )? {
            HostReply::Item(opt) => Ok(opt.map(|item| self.push_item_stack(*item))),
            other => Err(unexpected_reply("living-entity.get-equipment", other)),
        }
    }

    fn set_equipment(
        &mut self,
        self_: Resource<LivingEntity>,
        slot: EquipmentSlot,
        stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        let item = match stack {
            Some(res) => Some(Box::new(self.take_item_stack(res)?)),
            None => None,
        };
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.set-equipment",
            target,
            EntityMutation::SetEquipment {
                slot: equipment_slot_to_u8(slot),
                item,
            },
        )?;
        Ok(())
    }

    fn clear_equipment(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.clear-equipment",
            target,
            EntityMutation::ClearEquipment,
        )?;
        Ok(())
    }

    fn get_age(&mut self, self_: Resource<LivingEntity>) -> wasmtime::Result<i32> {
        Ok(require_living_snap(self, "living-entity.get-age", &self_)?.age)
    }

    fn set_age(&mut self, self_: Resource<LivingEntity>, age: i32) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.set-age",
            target,
            EntityMutation::SetAge(age),
        )?;
        Ok(())
    }

    fn send_system_message(
        &mut self,
        self_: Resource<LivingEntity>,
        message: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = self.take_text(message)?.to_nbt();
        let target = handle_to_target(self.get_living_entity(&self_)?);
        let _ = mutate_entity(
            self,
            "living-entity.send-system-message",
            target,
            EntityMutation::SendSystemMessage(tag),
        )?;
        Ok(())
    }

    fn drop(&mut self, rep: Resource<LivingEntity>) -> wasmtime::Result<()> {
        self.living_entities.remove(rep.rep());
        Ok(())
    }
}

impl HostMob for PluginState {
    fn as_entity(&mut self, self_: Resource<Mob>) -> wasmtime::Result<Resource<Entity>> {
        let handle = self.get_mob(&self_)?.clone();
        Ok(self.push_entity(handle))
    }

    fn as_living(&mut self, self_: Resource<Mob>) -> wasmtime::Result<Resource<LivingEntity>> {
        let handle = self.get_mob(&self_)?.clone();
        Ok(self.push_living_entity(handle))
    }

    fn add_ai_goal(
        &mut self,
        self_: Resource<Mob>,
        priority: u8,
        goal: BuiltinAiGoal,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.add-ai-goal",
            target,
            EntityMutation::AddAiGoal {
                priority,
                goal: goal_to_wire(goal),
            },
        )?;
        Ok(())
    }

    fn add_custom_ai_goal(
        &mut self,
        _self_: Resource<Mob>,
        _priority: u8,
        _goal_id: u32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("mob.add-custom-ai-goal"))
    }

    fn clear_ai_goals(&mut self, self_: Resource<Mob>) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.clear-ai-goals",
            target,
            EntityMutation::ClearAiGoals,
        )?;
        Ok(())
    }

    fn set_ai_disabled(&mut self, self_: Resource<Mob>, disabled: bool) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.set-ai-disabled",
            target,
            EntityMutation::SetAiDisabled(disabled),
        )?;
        Ok(())
    }

    fn is_ai_disabled(&mut self, self_: Resource<Mob>) -> wasmtime::Result<bool> {
        Ok(require_mob_snap(self, "mob.is-ai-disabled", &self_)?.ai_disabled)
    }

    fn set_target(
        &mut self,
        self_: Resource<Mob>,
        target_res: Option<Resource<Entity>>,
    ) -> wasmtime::Result<()> {
        let new_target = match target_res {
            Some(res) => {
                let h = self
                    .entities
                    .remove(res.rep())
                    .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
                Some(handle_to_target(&h))
            }
            None => None,
        };
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.set-target",
            target,
            EntityMutation::SetTarget(new_target),
        )?;
        Ok(())
    }

    fn get_target(&mut self, self_: Resource<Mob>) -> wasmtime::Result<Option<Resource<Entity>>> {
        let snap = require_mob_snap(self, "mob.get-target", &self_)?;
        Ok(snap
            .target
            .map(|t| self.push_entity(entity_handle_from_snapshot(&t))))
    }

    fn navigate_to_pos(
        &mut self,
        self_: Resource<Mob>,
        pos: (f64, f64, f64),
        speed: f64,
    ) -> wasmtime::Result<bool> {
        let target = handle_to_target(self.get_mob(&self_)?);
        mutate_entity(
            self,
            "mob.navigate-to-pos",
            target,
            EntityMutation::NavigateToPos {
                pos: [pos.0, pos.1, pos.2],
                speed,
            },
        )
    }

    fn navigate_to_entity(
        &mut self,
        self_: Resource<Mob>,
        target_res: Resource<Entity>,
        speed: f64,
    ) -> wasmtime::Result<bool> {
        let nav_handle = self
            .entities
            .remove(target_res.rep())
            .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
        let target = handle_to_target(self.get_mob(&self_)?);
        mutate_entity(
            self,
            "mob.navigate-to-entity",
            target,
            EntityMutation::NavigateToEntity {
                target: handle_to_target(&nav_handle),
                speed,
            },
        )
    }

    fn stop_navigation(&mut self, self_: Resource<Mob>) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.stop-navigation",
            target,
            EntityMutation::StopNavigation,
        )?;
        Ok(())
    }

    fn is_navigating(&mut self, self_: Resource<Mob>) -> wasmtime::Result<bool> {
        Ok(require_mob_snap(self, "mob.is-navigating", &self_)?.is_navigating)
    }

    fn has_reached_destination(&mut self, self_: Resource<Mob>) -> wasmtime::Result<bool> {
        Ok(require_mob_snap(self, "mob.has-reached-destination", &self_)?.has_reached_destination)
    }

    fn set_navigation_speed(&mut self, self_: Resource<Mob>, speed: f64) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.set-navigation-speed",
            target,
            EntityMutation::SetNavigationSpeed(speed),
        )?;
        Ok(())
    }

    fn can_reach(
        &mut self,
        self_: Resource<Mob>,
        pos: (f64, f64, f64),
        max_distance: f32,
    ) -> wasmtime::Result<bool> {
        let target = handle_to_target(self.get_mob(&self_)?);
        self.require_bool(
            "mob.can-reach",
            HostQuery::MobCanReach {
                target,
                pos: [pos.0, pos.1, pos.2],
                max_distance,
            },
        )
    }

    fn set_pathfinding_malus(
        &mut self,
        self_: Resource<Mob>,
        node_type: PathNodeType,
        malus: f32,
    ) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.set-pathfinding-malus",
            target,
            EntityMutation::SetPathfindingMalus {
                node_type: path_node_type_to_u8(node_type),
                malus,
            },
        )?;
        Ok(())
    }

    fn get_pathfinding_malus(
        &mut self,
        self_: Resource<Mob>,
        node_type: PathNodeType,
    ) -> wasmtime::Result<f32> {
        let target = handle_to_target(self.get_mob(&self_)?);
        match self.require_live(
            "mob.get-pathfinding-malus",
            HostQuery::MobGetPathfindingMalus {
                target,
                node_type: path_node_type_to_u8(node_type),
            },
        )? {
            HostReply::F32(v) => Ok(v),
            other => Err(unexpected_reply("mob.get-pathfinding-malus", other)),
        }
    }

    fn look_at(&mut self, self_: Resource<Mob>, pos: (f64, f64, f64)) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.look-at",
            target,
            EntityMutation::LookAtPos([pos.0, pos.1, pos.2]),
        )?;
        Ok(())
    }

    fn look_at_entity(
        &mut self,
        self_: Resource<Mob>,
        target_res: Resource<Entity>,
    ) -> wasmtime::Result<()> {
        let look_handle = self
            .entities
            .remove(target_res.rep())
            .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.look-at-entity",
            target,
            EntityMutation::LookAtEntity(handle_to_target(&look_handle)),
        )?;
        Ok(())
    }

    fn get_mob_data(&mut self, self_: Resource<Mob>) -> wasmtime::Result<MobData> {
        let snap = require_mob_snap(self, "mob.get-mob-data", &self_)?;
        Ok(mob_data_from_wire(snap.data))
    }

    fn set_mob_data(&mut self, self_: Resource<Mob>, data: MobData) -> wasmtime::Result<bool> {
        let target = handle_to_target(self.get_mob(&self_)?);
        mutate_entity(
            self,
            "mob.set-mob-data",
            target,
            EntityMutation::SetMobData(mob_data_to_wire(data)),
        )
    }

    fn set_freeze_ticks(&mut self, self_: Resource<Mob>, ticks: i32) -> wasmtime::Result<()> {
        let target = handle_to_target(self.get_mob(&self_)?);
        let _ = mutate_entity(
            self,
            "mob.set-freeze-ticks",
            target,
            EntityMutation::SetFreezeTicks(ticks),
        )?;
        Ok(())
    }

    fn get_freeze_ticks(&mut self, self_: Resource<Mob>) -> wasmtime::Result<i32> {
        Ok(require_mob_snap(self, "mob.get-freeze-ticks", &self_)?.freeze_ticks)
    }

    fn drop(&mut self, rep: Resource<Mob>) -> wasmtime::Result<()> {
        self.mobs.remove(rep.rep());
        Ok(())
    }
}
