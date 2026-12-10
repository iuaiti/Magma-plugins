use std::sync::LazyLock;

use calcite_ai::brain::behaviors::{
    Gated, GoToWantedItem, InteractWithDoor, LookAtTargetSink, MoveToTargetSink, SetEntityLookTarget, SetWalkTargetFromLookTarget, Swim, UpdateActivityFromSchedule,
};
use calcite_ai::brain::keys::{BREED_TARGET, HOME, HURT_BY_ENTITY, INTERACTION_TARGET, JOB_SITE, MEETING_POINT, NEAREST_HOSTILE, POTENTIAL_JOB_SITE, SECONDARY_JOB_SITE};
use calcite_ai::brain::mobs::villager::{
    AcquirePoi, AssignProfessionFromJobSite, CelebrateVillagersSurvivedRaid, GiveGiftToHero, GoToClosestVillage, GoToPotentialJobSite, HarvestFarmland, InsideBrownianWalk, InteractWith,
    JumpOnBed, LocateHidingPlace, LookAndFollowTradingPlayerSink, MoveToSkySeeingSpot, PoiCheck, PoiCompetitorScan, PoiKinds, PlayTagWithOtherKids, ReactToBell,
    ResetProfession, ResetRaidStatus, RingBell, SetRaidStatus,
    SetClosestHomeAsWalkTarget, SetHiddenState, SetLookAndInteract, SetWalkTargetAwayFrom, SetWalkTargetFromBlockMemory, ShowTradesToPlayer, SleepInBed,
    SocialKinds, SocializeAtBell, StrollAroundPoi, StrollToPoi, StrollToPoiList, TradeWithVillager, UseBonemeal, ValidateNearbyPoi, VillageBoundRandomStroll,
    VillagerCalmDown, VillagerMakeLove, VillagerPanicTrigger, WakeUp, WorkAtPoi, YieldJobSite, LookChoices, can_breed, full_look_choices, minimal_look_choices,
};
use calcite_ai::brain::poi_sensors::{NearestBedSensor, SecondaryPoiSensor};
use calcite_ai::brain::sensors::{HurtBySensor, NearestItemSensor, NearestLivingEntitySensor, PlayerSensor};
use calcite_ai::brain::village_sensors::{GolemSensor, VillagerBabiesSensor, VillagerHostilesSensor};
use calcite_ai::brain::{
    Activity, ActivityData, Brain, DoNothing, Fixed, GateBehavior, MemoryKind, MemoryStatus, OneShot, OrderPolicy, PackedMemory, RunningPolicy, Timed, Trigger, TriggerGate,
};
use calcite_data::{poi_types, professions};
use calcite_items::ItemStack;
use calcite_random::LegacyRandom;

use super::brain_build::{timed, type_id};
use super::thinker::Thinker;
use super::view::MobCtx;
use super::{MobBehavior, MobSensor as BoxedSensor};

type MobTrigger = dyn for<'a> Trigger<MobCtx<'a>>;

const SPEED: f32 = 0.5;
const STROLL_SPEED: f32 = 0.4;
const PANIC_SPEED: f32 = SPEED * 1.5;
const PRE_RAID_SPEED: f32 = SPEED * 1.5;
const RAID_STROLL_SPEED: f32 = SPEED * 1.1;
const RAID_HIDE_SPEED: f32 = SPEED * 1.4;
const CELEBRATE_DURATION: (i32, i32) = (600, 600);
const SWIM_CHANCE: f32 = 0.8;
const LOOK_DURATION: (i32, i32) = (45, 90);
const WALK_DURATION: (i32, i32) = (150, 250);
const PLAY_WALK_DURATION: (i32, i32) = (80, 120);
const SHOW_TRADES_DURATION: (i32, i32) = (400, 1600);
const LOVE_DURATION: (i32, i32) = (350, 350);
const GIFT_DURATION: (i32, i32) = (100, 100);
const FOLLOW_TRADER_DURATION: (i32, i32) = (i32::MAX, i32::MAX);
const JOB_SITE_WALK_DURATION: (i32, i32) = (1200, 1200);
const POI_EVENT: u8 = 14;
const HOSTILE_DISTANCES: [(&str, f32); 12] = [
    ("minecraft:drowned", 8.0),
    ("minecraft:evoker", 12.0),
    ("minecraft:frostbite", 8.0),
    ("minecraft:husk", 8.0),
    ("minecraft:illusioner", 12.0),
    ("minecraft:pillager", 15.0),
    ("minecraft:ravager", 12.0),
    ("minecraft:vex", 8.0),
    ("minecraft:vindicator", 10.0),
    ("minecraft:zoglin", 10.0),
    ("minecraft:zombie", 8.0),
    ("minecraft:zombie_villager", 8.0),
];
const REMEMBERED: [MemoryKind; 8] = [
    MemoryKind::Home,
    MemoryKind::JobSite,
    MemoryKind::PotentialJobSite,
    MemoryKind::MeetingPoint,
    MemoryKind::GolemDetectedRecently,
    MemoryKind::LastSlept,
    MemoryKind::LastWoken,
    MemoryKind::ItemPickupCooldownTicks,
];
const HAS_JOB_SITE: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::JobSite, MemoryStatus::ValuePresent)];
const HAS_MEETING_POINT: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::MeetingPoint, MemoryStatus::ValuePresent)];
const NO_HOME: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::Home, MemoryStatus::ValueAbsent)];
const NO_BABIES: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::VisibleVillagerBabies, MemoryStatus::ValueAbsent)];

fn poi_named(name: &str) -> u16 {
    poi_types().iter().position(|kind| kind.name == name).expect("vanilla has the poi type") as u16
}

static HOME_POI: LazyLock<u16> = LazyLock::new(|| poi_named("minecraft:home"));
static MEETING_POI: LazyLock<u16> = LazyLock::new(|| poi_named("minecraft:meeting"));

fn kinds() -> SocialKinds {
    SocialKinds { villager: type_id(super::villager::VILLAGER), player: type_id("minecraft:player"), cat: type_id("minecraft:cat") }
}

fn one_shot<T: for<'a> Trigger<MobCtx<'a>> + 'static>(trigger: T) -> Box<MobBehavior> {
    Box::new(OneShot::new(trigger))
}

fn trigger<T: for<'a> Trigger<MobCtx<'a>> + 'static>(trigger: T) -> Box<MobTrigger> {
    Box::new(trigger)
}

fn breedable(mob: &MobCtx<'_>, villager: i32) -> bool {
    can_breed(mob, villager)
}

fn raid_victory(mob: &MobCtx<'_>) -> bool {
    calcite_ai::brain::mobs::villager::raid_victory(mob)
}

fn raid_running(mob: &MobCtx<'_>) -> bool {
    calcite_ai::brain::mobs::villager::raid_running(mob)
}

fn home() -> PoiKinds {
    PoiKinds(vec![*HOME_POI])
}

fn meeting() -> PoiKinds {
    PoiKinds(vec![*MEETING_POI])
}

fn trade_with(&memory: &calcite_ai::brain::Memory<calcite_ai::brain::EntityRef>) -> Box<MobBehavior> {
    let gate = GateBehavior::new(&[], &[memory.kind], OrderPolicy::Ordered, RunningPolicy::RunOne, vec![(Box::new(Timed::new(TradeWithVillager::default())) as Box<MobBehavior>, 1)]);
    Box::new(gate)
}

fn love() -> Box<MobBehavior> {
    let making = timed(VillagerMakeLove::new(*HOME_POI), LOVE_DURATION);
    Box::new(GateBehavior::new(&[], &[MemoryKind::BreedTarget], OrderPolicy::Ordered, RunningPolicy::RunOne, vec![(making, 1)]))
}

fn looks(choices: LookChoices) -> Box<MobBehavior> {
    let mut gated: Vec<(Box<MobBehavior>, i32)> =
        choices.targets.into_iter().map(|(lookable, weight)| (one_shot(SetEntityLookTarget::new(lookable, choices.distance)), weight)).collect();
    gated.push((Box::new(DoNothing::new(30, 60)), choices.idle));
    Box::new(GateBehavior::run_one(&[], gated))
}

fn full() -> Box<MobBehavior> {
    looks(full_look_choices(kinds()))
}

fn minimal() -> Box<MobBehavior> {
    looks(minimal_look_choices(kinds()))
}

fn show_trades() -> Box<MobBehavior> {
    timed(ShowTradesToPlayer::<ItemStack>::default(), SHOW_TRADES_DURATION)
}

fn gift() -> Box<MobBehavior> {
    timed(GiveGiftToHero::default(), GIFT_DURATION)
}

fn core(profession: u32) -> ActivityData<MobBehavior> {
    let data = &professions()[profession as usize];
    let held = PoiKinds(data.held_job_site.to_vec());
    let acquirable = super::villager_view::acquirable_job_sites(profession);
    let default = (Timed::<()>::DEFAULT_DURATION, Timed::<()>::DEFAULT_DURATION);
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, timed(Swim::new(SWIM_CHANCE), default)),
        (0, one_shot(InteractWithDoor::default())),
        (0, timed(LookAtTargetSink, LOOK_DURATION)),
        (0, timed(VillagerPanicTrigger, default)),
        (0, one_shot(WakeUp)),
        (0, one_shot(ReactToBell)),
        (0, one_shot(SetRaidStatus)),
        (0, one_shot(ValidateNearbyPoi::new(held, JOB_SITE))),
        (0, one_shot(ValidateNearbyPoi::new(acquirable.clone(), POTENTIAL_JOB_SITE))),
        (1, timed(MoveToTargetSink::default(), WALK_DURATION)),
        (2, one_shot(PoiCompetitorScan)),
        (3, timed(LookAndFollowTradingPlayerSink::new(SPEED), FOLLOW_TRADER_DURATION)),
        (5, one_shot(GoToWantedItem::new(Fixed(true), SPEED, false, 4))),
        (6, one_shot(AcquirePoi::validating(acquirable, JOB_SITE, POTENTIAL_JOB_SITE, true, None, PoiCheck::Any))),
        (7, timed(GoToPotentialJobSite::new(SPEED), JOB_SITE_WALK_DURATION)),
        (8, one_shot(YieldJobSite::new(SPEED))),
        (10, one_shot(AcquirePoi::new(home(), HOME, false, Some(POI_EVENT), PoiCheck::FreeBed))),
        (10, one_shot(AcquirePoi::new(meeting(), MEETING_POINT, true, Some(POI_EVENT), PoiCheck::Any))),
        (10, one_shot(AssignProfessionFromJobSite)),
        (10, one_shot(ResetProfession)),
    ];
    ActivityData::prioritized(Activity::Core, behaviors)
}

fn work(profession: u32) -> ActivityData<MobBehavior> {
    let farmer = professions()[profession as usize].name == "minecraft:farmer";
    let working = if farmer { WorkAtPoi::at_composter() } else { WorkAtPoi::new() };
    let tasks: Vec<(Box<MobBehavior>, i32)> = vec![
        (Box::new(Timed::new(working)), 7),
        (one_shot(StrollAroundPoi::new(JOB_SITE, STROLL_SPEED, 4)), 2),
        (one_shot(StrollToPoi::new(JOB_SITE, STROLL_SPEED, 1, 10)), 5),
        (one_shot(StrollToPoiList::new(SECONDARY_JOB_SITE, SPEED, 1, 6, JOB_SITE)), 5),
        (Box::new(Timed::new(HarvestFarmland::default())), if farmer { 2 } else { 5 }),
        (Box::new(Timed::new(UseBonemeal::default())), if farmer { 4 } else { 7 }),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (5, minimal()),
        (5, Box::new(GateBehavior::run_one(&[], tasks))),
        (10, show_trades()),
        (10, one_shot(SetLookAndInteract::new(kinds().player, 4))),
        (2, one_shot(SetWalkTargetFromBlockMemory::new(JOB_SITE, SPEED, 9, 100, 1200))),
        (3, gift()),
        (99, one_shot(UpdateActivityFromSchedule)),
    ];
    ActivityData::prioritized(Activity::Work, behaviors).requiring(&HAS_JOB_SITE)
}

fn play() -> ActivityData<MobBehavior> {
    let villager = kinds().villager;
    let choices: Vec<(Box<MobBehavior>, i32)> = vec![
        (one_shot(InteractWith::new(villager, 8, Fixed(true), INTERACTION_TARGET, SPEED, 2)), 2),
        (one_shot(InteractWith::new(kinds().cat, 8, Fixed(true), INTERACTION_TARGET, SPEED, 2)), 1),
        (one_shot(VillageBoundRandomStroll::new(SPEED)), 1),
        (one_shot(SetWalkTargetFromLookTarget::new(Fixed(SPEED), 2)), 1),
        (Box::new(Timed::new(JumpOnBed::new(SPEED))), 2),
        (Box::new(DoNothing::new(20, 40)), 2),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, timed(MoveToTargetSink::default(), PLAY_WALK_DURATION)),
        (5, full()),
        (5, one_shot(PlayTagWithOtherKids)),
        (5, Box::new(GateBehavior::run_one(&NO_BABIES, choices))),
        (99, one_shot(UpdateActivityFromSchedule)),
    ];
    ActivityData::prioritized(Activity::Play, behaviors)
}

fn rest() -> ActivityData<MobBehavior> {
    let choices: Vec<(Box<MobBehavior>, i32)> = vec![
        (one_shot(SetClosestHomeAsWalkTarget::new(SPEED)), 1),
        (one_shot(InsideBrownianWalk::new(SPEED)), 4),
        (one_shot(GoToClosestVillage::new(SPEED, 4)), 2),
        (Box::new(DoNothing::new(20, 40)), 2),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (2, one_shot(SetWalkTargetFromBlockMemory::new(HOME, SPEED, 1, 150, 1200))),
        (3, one_shot(ValidateNearbyPoi::new(home(), HOME))),
        (3, Box::new(Timed::new(SleepInBed::default()))),
        (5, Box::new(GateBehavior::run_one(&NO_HOME, choices))),
        (5, minimal()),
        (99, one_shot(UpdateActivityFromSchedule)),
    ];
    ActivityData::prioritized(Activity::Rest, behaviors)
}

fn meet() -> ActivityData<MobBehavior> {
    let strolls: Vec<(Box<MobTrigger>, i32)> = vec![
        (trigger(StrollAroundPoi::new(MEETING_POINT, STROLL_SPEED, 40)), 2),
        (trigger(SocializeAtBell::new(kinds().villager)), 2),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (2, one_shot(TriggerGate::one_shuffled(strolls))),
        (10, show_trades()),
        (10, one_shot(SetLookAndInteract::new(kinds().player, 4))),
        (2, one_shot(SetWalkTargetFromBlockMemory::new(MEETING_POINT, SPEED, 6, 100, 200))),
        (3, gift()),
        (3, one_shot(ValidateNearbyPoi::new(meeting(), MEETING_POINT))),
        (3, trade_with(&INTERACTION_TARGET)),
        (5, full()),
        (99, one_shot(UpdateActivityFromSchedule)),
    ];
    ActivityData::prioritized(Activity::Meet, behaviors).requiring(&HAS_MEETING_POINT)
}

fn idle() -> ActivityData<MobBehavior> {
    let villager = kinds().villager;
    let choices: Vec<(Box<MobBehavior>, i32)> = vec![
        (one_shot(InteractWith::new(villager, 8, Fixed(true), INTERACTION_TARGET, SPEED, 2)), 2),
        (one_shot(InteractWith::new(villager, 8, breedable, BREED_TARGET, SPEED, 2)), 1),
        (one_shot(InteractWith::new(kinds().cat, 8, Fixed(true), INTERACTION_TARGET, SPEED, 2)), 1),
        (one_shot(VillageBoundRandomStroll::new(SPEED)), 1),
        (one_shot(SetWalkTargetFromLookTarget::new(Fixed(SPEED), 2)), 1),
        (Box::new(Timed::new(JumpOnBed::new(SPEED))), 1),
        (Box::new(DoNothing::new(30, 60)), 1),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (2, Box::new(GateBehavior::run_one(&[], choices))),
        (3, gift()),
        (3, one_shot(SetLookAndInteract::new(kinds().player, 4))),
        (3, show_trades()),
        (3, trade_with(&INTERACTION_TARGET)),
        (3, love()),
        (5, full()),
        (99, one_shot(UpdateActivityFromSchedule)),
    ];
    ActivityData::prioritized(Activity::Idle, behaviors)
}

fn panic() -> ActivityData<MobBehavior> {
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, one_shot(VillagerCalmDown)),
        (1, one_shot(SetWalkTargetAwayFrom::entity(NEAREST_HOSTILE, PANIC_SPEED, 6, false))),
        (1, one_shot(SetWalkTargetAwayFrom::entity(HURT_BY_ENTITY, PANIC_SPEED, 6, false))),
        (3, one_shot(VillageBoundRandomStroll::within(PANIC_SPEED, 2, 2))),
        (5, minimal()),
    ];
    ActivityData::prioritized(Activity::Panic, behaviors)
}

fn pre_raid() -> ActivityData<MobBehavior> {
    let gathers: Vec<(Box<MobTrigger>, i32)> = vec![
        (trigger(SetWalkTargetFromBlockMemory::new(MEETING_POINT, PRE_RAID_SPEED, 2, 150, 200)), 6),
        (trigger(VillageBoundRandomStroll::new(PRE_RAID_SPEED)), 2),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, one_shot(RingBell)),
        (0, one_shot(TriggerGate::one_shuffled(gathers))),
        (5, minimal()),
        (99, one_shot(ResetRaidStatus)),
    ];
    ActivityData::prioritized(Activity::PreRaid, behaviors)
}

fn raid() -> ActivityData<MobBehavior> {
    let outdoors: Vec<(Box<MobTrigger>, i32)> = vec![
        (trigger(MoveToSkySeeingSpot::new(SPEED)), 5),
        (trigger(VillageBoundRandomStroll::new(RAID_STROLL_SPEED)), 2),
    ];
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, one_shot(Gated::new(raid_victory, TriggerGate::one_shuffled(outdoors)))),
        (0, timed(CelebrateVillagersSurvivedRaid::default(), CELEBRATE_DURATION)),
        (2, one_shot(Gated::new(raid_running, LocateHidingPlace::new(24, RAID_HIDE_SPEED, 1)))),
        (5, minimal()),
        (99, one_shot(ResetRaidStatus)),
    ];
    ActivityData::prioritized(Activity::Raid, behaviors)
}

fn hide() -> ActivityData<MobBehavior> {
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, one_shot(SetHiddenState::new(15, 3))),
        (1, one_shot(LocateHidingPlace::new(32, SPEED * 1.25, 2))),
        (5, minimal()),
    ];
    ActivityData::prioritized(Activity::Hide, behaviors)
}

pub fn make_brain(packed: Vec<PackedMemory>, random: &mut LegacyRandom, profession: u32, baby: bool) -> Thinker {
    let hostiles = HOSTILE_DISTANCES.iter().map(|(name, distance)| (type_id(name), *distance)).collect();
    let sensors: Vec<Box<BoxedSensor>> = vec![
        Box::new(NearestLivingEntitySensor),
        Box::new(PlayerSensor),
        Box::new(NearestItemSensor),
        Box::new(NearestBedSensor::default()),
        Box::new(HurtBySensor),
        Box::new(VillagerHostilesSensor::new(hostiles)),
        Box::new(VillagerBabiesSensor::new(kinds().villager)),
        Box::new(SecondaryPoiSensor),
        Box::new(GolemSensor::new(type_id("minecraft:iron_golem"))),
    ];
    let mut activities = vec![if baby { play() } else { work(profession) }];
    activities.extend([core(profession), meet(), rest(), idle(), panic(), pre_raid(), raid(), hide()]);
    let (brain, mind) = Brain::build_remembering::<MobCtx<'_>>(&REMEMBERED, sensors, activities, packed, random);
    Thinker { mind, brain }
}

pub fn refresh(ctx: &mut MobCtx<'_>) {
    let Some(mut old) = ctx.brain.take() else {
        return;
    };
    old.stop_all(ctx);
    rebuild(ctx);
}

pub fn rebuild(ctx: &mut MobCtx<'_>) {
    use calcite_ai::brain::BrainView;
    let packed = ctx.memories().pack();
    let profession = ctx.villager_data().profession as u32;
    let baby = ctx.baby;
    let Thinker { mind, brain } = make_brain(packed, ctx.random, profession, baby);
    if let Some(held) = ctx.mind.as_deref_mut() {
        *held = mind;
    }
    ctx.brain = Some(brain);
    register_goals(ctx);
}

pub fn stop_retired_brain(ctx: &mut MobCtx<'_>) {
    let Some(mut old) = ctx.villager.as_deref_mut().and_then(|villager| villager.retired_brain.take()) else {
        return;
    };
    old.stop_all(ctx);
    register_goals(ctx);
}

pub fn register_goals(ctx: &mut MobCtx<'_>) {
    use calcite_ai::brain::{BrainView, Schedule};
    let schedule = if ctx.baby { Schedule::BabyVillager } else { Schedule::Villager };
    let game_time = ctx.game_time();
    let activity = ctx.scheduled_activity(schedule);
    let Some(mind) = ctx.mind.as_deref_mut() else {
        return;
    };
    mind.set_schedule(schedule);
    mind.update_activity_from_schedule(game_time, |_| activity);
}
