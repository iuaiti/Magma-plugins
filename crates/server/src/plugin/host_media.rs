use std::collections::HashMap;
use std::sync::LazyLock;

use calcite_data::registry;
use calcite_protocol::write_varint;

use crate::plugin::bindings::generated::pumpkin::plugin::entity_statuses::EntityStatus;
use crate::plugin::bindings::generated::pumpkin::plugin::particles::Particle;
use crate::plugin::bindings::generated::pumpkin::plugin::player::{
    ClientGameEvent, KnownServerLink, ServerLink, ServerLinkLabel,
};
use crate::plugin::bindings::generated::pumpkin::plugin::sounds::{Sound, SoundCategory};
use crate::plugin::bindings::generated::pumpkin::plugin::status_effect::StatusEffectType;
use crate::plugin::bridge::ServerLinkWire;
use crate::plugin::state::PluginState;

static SOUND_KEY_MAP: LazyLock<HashMap<String, &'static str>> =
    LazyLock::new(|| build_alnum_map("minecraft:sound_event"));

static PARTICLE_KEY_MAP: LazyLock<HashMap<String, &'static str>> =
    LazyLock::new(|| build_alnum_map("minecraft:particle_type"));

fn build_alnum_map(reg_name: &str) -> HashMap<String, &'static str> {
    let mut map = HashMap::new();
    if let Some(reg) = registry(reg_name) {
        for &entry in reg.entries {
            let short = entry.strip_prefix("minecraft:").unwrap_or(entry);
            map.insert(normalize_alnum(short), entry);
        }
    }
    map
}

pub(crate) fn normalize_alnum(input: &str) -> String {
    input
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|b| char::from(b.to_ascii_lowercase()))
        .collect()
}

pub(crate) fn pascal_to_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let chars: Vec<char> = name.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        let prev_lower = idx > 0 && chars[idx - 1].is_ascii_lowercase();
        let prev_digit = idx > 0 && chars[idx - 1].is_ascii_digit();
        if (ch.is_ascii_uppercase() && (prev_lower || prev_digit))
            || (ch.is_ascii_digit() && prev_lower)
        {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

pub(crate) fn sound_name_from_debug(debug: &str) -> String {
    let variant = debug.rsplit("::").next().unwrap_or(debug);
    let key = normalize_alnum(variant);
    if let Some(&entry) = SOUND_KEY_MAP.get(&key) {
        return entry.to_owned();
    }
    format!("minecraft:{}", pascal_to_snake(variant))
}

pub(crate) fn sound_name(sound: Sound) -> String {
    sound_name_from_debug(&format!("{sound:?}"))
}

pub(crate) fn sound_category_id(category: SoundCategory) -> i32 {
    match category {
        SoundCategory::Master => 0,
        SoundCategory::Music => 1,
        SoundCategory::Records => 2,
        SoundCategory::Weather => 3,
        SoundCategory::Blocks => 4,
        SoundCategory::Hostile => 5,
        SoundCategory::Neutral => 6,
        SoundCategory::Players => 7,
        SoundCategory::Ambient => 8,
        SoundCategory::Voice => 9,
        SoundCategory::Ui => 10,
    }
}

pub(crate) fn particle_name_from_debug(debug: &str) -> String {
    let variant = debug.rsplit("::").next().unwrap_or(debug);
    let key = normalize_alnum(variant);
    if let Some(&entry) = PARTICLE_KEY_MAP.get(&key) {
        return entry.to_owned();
    }
    format!("minecraft:{}", pascal_to_snake(variant))
}

pub(crate) fn particle_name(particle: Particle) -> String {
    particle_name_from_debug(&format!("{particle:?}"))
}

pub(crate) fn encode_particle_wire(particle_name: &str) -> Option<Vec<u8>> {
    let reg = registry("minecraft:particle_type")?;
    let id = reg.id_of(particle_name)? as i32;
    let mut out = Vec::with_capacity(16);
    write_varint(&mut out, id);
    match particle_name {
        "minecraft:block"
        | "minecraft:block_marker"
        | "minecraft:falling_dust"
        | "minecraft:dust_pillar"
        | "minecraft:block_crumble" => {
            write_varint(&mut out, 1);
        }
        "minecraft:geyser" | "minecraft:geyser_plume" => {
            out.extend_from_slice(&1_i32.to_be_bytes());
        }
        "minecraft:geyser_base" | "minecraft:geyser_poof" => {
            out.extend_from_slice(&1_i32.to_be_bytes());
            out.extend_from_slice(&0.0_f32.to_be_bytes());
        }
        "minecraft:dragon_breath" => {
            out.extend_from_slice(&1.0_f32.to_be_bytes());
        }
        "minecraft:dust" => {
            out.extend_from_slice(&0x00FF_0000_i32.to_be_bytes());
            out.extend_from_slice(&1.0_f32.to_be_bytes());
        }
        "minecraft:dust_color_transition" => {
            out.extend_from_slice(&0x00FF_0000_i32.to_be_bytes());
            out.extend_from_slice(&0x00FF_FFFF_i32.to_be_bytes());
            out.extend_from_slice(&1.0_f32.to_be_bytes());
        }
        "minecraft:effect" | "minecraft:instant_effect" => {
            out.extend_from_slice(&(-1_i32).to_be_bytes());
            out.extend_from_slice(&1.0_f32.to_be_bytes());
        }
        "minecraft:entity_effect" | "minecraft:tinted_leaves" | "minecraft:flash" => {
            out.extend_from_slice(&(-1_i32).to_be_bytes());
        }
        "minecraft:sculk_charge" | "minecraft:bubble_column_up" => {
            out.extend_from_slice(&0.0_f32.to_be_bytes());
        }
        "minecraft:current_down" => {
            out.extend_from_slice(&1.0_f32.to_be_bytes());
        }
        "minecraft:item" | "minecraft:shriek" => {
            write_varint(&mut out, 0);
        }
        "minecraft:trail" => {
            out.extend_from_slice(&0.0_f64.to_be_bytes());
            out.extend_from_slice(&0.0_f64.to_be_bytes());
            out.extend_from_slice(&0.0_f64.to_be_bytes());
            out.extend_from_slice(&0x00FF_FFFF_i32.to_be_bytes());
            write_varint(&mut out, 1);
        }
        "minecraft:vibration" => {
            write_varint(&mut out, 0);
            out.extend_from_slice(&0_i64.to_be_bytes());
            write_varint(&mut out, 1);
        }
        _ => {}
    }
    Some(out)
}

pub(crate) fn status_effect_name(effect: StatusEffectType) -> &'static str {
    match effect {
        StatusEffectType::Speed => "minecraft:speed",
        StatusEffectType::Slowness => "minecraft:slowness",
        StatusEffectType::Haste => "minecraft:haste",
        StatusEffectType::MiningFatigue => "minecraft:mining_fatigue",
        StatusEffectType::Strength => "minecraft:strength",
        StatusEffectType::InstantHealth => "minecraft:instant_health",
        StatusEffectType::InstantDamage => "minecraft:instant_damage",
        StatusEffectType::JumpBoost => "minecraft:jump_boost",
        StatusEffectType::Nausea => "minecraft:nausea",
        StatusEffectType::Regeneration => "minecraft:regeneration",
        StatusEffectType::Resistance => "minecraft:resistance",
        StatusEffectType::FireResistance => "minecraft:fire_resistance",
        StatusEffectType::WaterBreathing => "minecraft:water_breathing",
        StatusEffectType::Invisibility => "minecraft:invisibility",
        StatusEffectType::Blindness => "minecraft:blindness",
        StatusEffectType::NightVision => "minecraft:night_vision",
        StatusEffectType::Hunger => "minecraft:hunger",
        StatusEffectType::Weakness => "minecraft:weakness",
        StatusEffectType::Poison => "minecraft:poison",
        StatusEffectType::Wither => "minecraft:wither",
        StatusEffectType::HealthBoost => "minecraft:health_boost",
        StatusEffectType::Absorption => "minecraft:absorption",
        StatusEffectType::Saturation => "minecraft:saturation",
        StatusEffectType::Glowing => "minecraft:glowing",
        StatusEffectType::Levitation => "minecraft:levitation",
        StatusEffectType::Luck => "minecraft:luck",
        StatusEffectType::Unluck => "minecraft:unluck",
        StatusEffectType::SlowFalling => "minecraft:slow_falling",
        StatusEffectType::ConduitPower => "minecraft:conduit_power",
        StatusEffectType::DolphinsGrace => "minecraft:dolphins_grace",
        StatusEffectType::BadOmen => "minecraft:bad_omen",
        StatusEffectType::HeroOfTheVillage => "minecraft:hero_of_the_village",
        StatusEffectType::Darkness => "minecraft:darkness",
        StatusEffectType::TrialOmen => "minecraft:trial_omen",
        StatusEffectType::RaidOmen => "minecraft:raid_omen",
        StatusEffectType::WindCharged => "minecraft:wind_charged",
        StatusEffectType::Weaving => "minecraft:weaving",
        StatusEffectType::Oozing => "minecraft:oozing",
        StatusEffectType::Infested => "minecraft:infested",
    }
}

pub(crate) fn status_effect_from_name(name: &str) -> Option<StatusEffectType> {
    Some(match name {
        "minecraft:speed" => StatusEffectType::Speed,
        "minecraft:slowness" => StatusEffectType::Slowness,
        "minecraft:haste" => StatusEffectType::Haste,
        "minecraft:mining_fatigue" => StatusEffectType::MiningFatigue,
        "minecraft:strength" => StatusEffectType::Strength,
        "minecraft:instant_health" => StatusEffectType::InstantHealth,
        "minecraft:instant_damage" => StatusEffectType::InstantDamage,
        "minecraft:jump_boost" => StatusEffectType::JumpBoost,
        "minecraft:nausea" => StatusEffectType::Nausea,
        "minecraft:regeneration" => StatusEffectType::Regeneration,
        "minecraft:resistance" => StatusEffectType::Resistance,
        "minecraft:fire_resistance" => StatusEffectType::FireResistance,
        "minecraft:water_breathing" => StatusEffectType::WaterBreathing,
        "minecraft:invisibility" => StatusEffectType::Invisibility,
        "minecraft:blindness" => StatusEffectType::Blindness,
        "minecraft:night_vision" => StatusEffectType::NightVision,
        "minecraft:hunger" => StatusEffectType::Hunger,
        "minecraft:weakness" => StatusEffectType::Weakness,
        "minecraft:poison" => StatusEffectType::Poison,
        "minecraft:wither" => StatusEffectType::Wither,
        "minecraft:health_boost" => StatusEffectType::HealthBoost,
        "minecraft:absorption" => StatusEffectType::Absorption,
        "minecraft:saturation" => StatusEffectType::Saturation,
        "minecraft:glowing" => StatusEffectType::Glowing,
        "minecraft:levitation" => StatusEffectType::Levitation,
        "minecraft:luck" => StatusEffectType::Luck,
        "minecraft:unluck" => StatusEffectType::Unluck,
        "minecraft:slow_falling" => StatusEffectType::SlowFalling,
        "minecraft:conduit_power" => StatusEffectType::ConduitPower,
        "minecraft:dolphins_grace" => StatusEffectType::DolphinsGrace,
        "minecraft:bad_omen" => StatusEffectType::BadOmen,
        "minecraft:hero_of_the_village" => StatusEffectType::HeroOfTheVillage,
        "minecraft:darkness" => StatusEffectType::Darkness,
        "minecraft:trial_omen" => StatusEffectType::TrialOmen,
        "minecraft:raid_omen" => StatusEffectType::RaidOmen,
        "minecraft:wind_charged" => StatusEffectType::WindCharged,
        "minecraft:weaving" => StatusEffectType::Weaving,
        "minecraft:oozing" => StatusEffectType::Oozing,
        "minecraft:infested" => StatusEffectType::Infested,
        _ => return None,
    })
}

pub(crate) fn client_game_event_id(event: ClientGameEvent) -> u8 {
    match event {
        ClientGameEvent::NoRespawnBlockAvailable => 0,
        ClientGameEvent::BeginRaining => 1,
        ClientGameEvent::EndRaining => 2,
        ClientGameEvent::ChangeGameMode => 3,
        ClientGameEvent::WinGame => 4,
        ClientGameEvent::DemoEvent => 5,
        ClientGameEvent::ArrowHitPlayer => 6,
        ClientGameEvent::RainLevelChange => 7,
        ClientGameEvent::ThunderLevelChange => 8,
        ClientGameEvent::PlayPufferfishStringSound => 9,
        ClientGameEvent::PlayElderGuardianMobAppearance => 10,
        ClientGameEvent::EnabledRespawnScreen => 11,
        ClientGameEvent::LimitedCrafting => 12,
        ClientGameEvent::StartWaitingChunks => 13,
    }
}

pub(crate) fn entity_status_id(status: EntityStatus) -> u8 {
    match status {
        EntityStatus::Jump => 1,
        EntityStatus::KineticHit => 2,
        EntityStatus::Death => 3,
        EntityStatus::StartAttacking => 4,
        EntityStatus::StopAttacking => 5,
        EntityStatus::TamingFailed => 6,
        EntityStatus::TamingSucceeded => 7,
        EntityStatus::ShakeWetness => 8,
        EntityStatus::UseItemComplete => 9,
        EntityStatus::EatGrass => 10,
        EntityStatus::OfferFlower => 11,
        EntityStatus::LoveHearts => 12,
        EntityStatus::VillagerAngry => 13,
        EntityStatus::VillagerHappy => 14,
        EntityStatus::WitchHatMagic => 15,
        EntityStatus::ZombieConverting => 16,
        EntityStatus::FireworksExplode => 17,
        EntityStatus::InLoveHearts => 18,
        EntityStatus::SquidAnimSynch => 19,
        EntityStatus::SilverfishMergeAnim => 20,
        EntityStatus::GuardianAttackSound => 21,
        EntityStatus::ReducedDebugInfo => 22,
        EntityStatus::FullDebugInfo => 23,
        EntityStatus::PermissionLevelAll => 24,
        EntityStatus::PermissionLevelModerators => 25,
        EntityStatus::PermissionLevelGamemasters => 26,
        EntityStatus::PermissionLevelAdmins => 27,
        EntityStatus::PermissionLevelOwners => 28,
        EntityStatus::FishingRodReelIn => 31,
        EntityStatus::ArmorstandWobble => 32,
        EntityStatus::StopOfferFlower => 34,
        EntityStatus::ProtectedFromDeath => 35,
        EntityStatus::DolphinLookingForTreasure => 38,
        EntityStatus::RavagerStunned => 39,
        EntityStatus::TrustingFailed => 40,
        EntityStatus::TrustingSucceeded => 41,
        EntityStatus::VillagerSweat => 42,
        EntityStatus::FoxEat => 45,
        EntityStatus::Teleport => 46,
        EntityStatus::MainhandBreak => 47,
        EntityStatus::OffhandBreak => 48,
        EntityStatus::HeadBreak => 49,
        EntityStatus::ChestBreak => 50,
        EntityStatus::LegsBreak => 51,
        EntityStatus::FeetBreak => 52,
        EntityStatus::HoneySlide => 53,
        EntityStatus::HoneyJump => 54,
        EntityStatus::SwapHands => 55,
        EntityStatus::CancelShakeWetness => 56,
        EntityStatus::StartRam => 58,
        EntityStatus::EndRam => 59,
        EntityStatus::Poof => 60,
        EntityStatus::TendrilsShiver => 61,
        EntityStatus::SonicCharge => 62,
        EntityStatus::SnifferDiggingSound => 63,
        EntityStatus::ArmadilloPeek => 64,
        EntityStatus::BodyBreak => 65,
        EntityStatus::Shake => 66,
        EntityStatus::DrownParticles => 67,
        EntityStatus::SaddleBreak => 68,
        EntityStatus::RavagerRoared => 69,
        EntityStatus::TntPrime => 70,
        EntityStatus::BoatSink => 71,
        EntityStatus::BoatLaunch => 72,
    }
}

pub(crate) fn server_links_from_wit(
    state: &mut PluginState,
    links: Vec<ServerLink>,
) -> wasmtime::Result<Vec<ServerLinkWire>> {
    let mut out = Vec::with_capacity(links.len());
    for link in links {
        match link.label {
            ServerLinkLabel::Known(known) => {
                let id = match known {
                    KnownServerLink::BugReport => 0,
                    KnownServerLink::CommunityGuidelines => 1,
                    KnownServerLink::Support => 2,
                    KnownServerLink::Status => 3,
                    KnownServerLink::Feedback => 4,
                    KnownServerLink::Community => 5,
                    KnownServerLink::Website => 6,
                    KnownServerLink::Forums => 7,
                    KnownServerLink::News => 8,
                    KnownServerLink::Announcements => 9,
                };
                out.push(ServerLinkWire {
                    known_id: Some(id),
                    custom_label: None,
                    url: link.url,
                });
            }
            ServerLinkLabel::Custom(tc) => {
                let tag = state.take_text(tc)?.to_nbt();
                out.push(ServerLinkWire {
                    known_id: None,
                    custom_label: Some(tag),
                    url: link.url,
                });
            }
        }
    }
    Ok(out)
}
