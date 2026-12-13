mod advancement_rewards;
mod attacking;
mod beacon;
mod bells;
mod between_ticks;
mod block_drops;
mod block_edits;
mod blocks;
mod boat_placing;
mod boat_pushing;
mod boating;
mod books;
mod boss_bars;
mod chat;
mod chest_vehicles;
mod chunks;
mod client_debug;
mod clocks;
mod combat_rules;
mod command_blocks;
mod command_editing;
pub(crate) mod commands;
mod compass;
pub(crate) mod component;
mod conduits;
mod configuration;
mod connection_tick;
mod containers;
mod controlled_knockback;
mod crafter;
mod creaking_hearts;
mod crowding;
mod crystal_placing;
mod cushion_placing;
mod deaths;
mod debug;
mod debug_report;
mod difficulty;
mod digging;
mod dimensions;
mod dispensing;
mod dispensing_tools;
mod dragon_breath;
mod dragon_fight;
mod dragon_respawn;
mod dueling;
mod effect_rules;
mod enchanted;
mod enchanted_blocks;
pub(crate) mod enchanted_conditions;
mod enchanted_disk;
mod enchanted_effects;
mod enchanted_hits;
mod enchanted_particle;
mod enchanted_world;
mod end_travel;
pub(crate) mod entities;
mod entity_collisions;
mod entity_placing;
mod entity_portals;
mod entity_use;
mod events;
mod explosion;
mod fall_blocks;
mod fall_rules;
mod falling_hurts;
mod filtering;
mod fishing;
mod followups;
mod framed_maps;
mod framing;
mod freezing;
mod functions;
mod gametest;
mod geysers;
mod ghast_riders;
mod hopper_carts;
mod inside;
mod interaction;
mod item_display;
mod keep_alive;
mod kinetic;
mod lance;
mod leash_use;
mod leashing;
mod leaving;
mod level_tick;
mod light;
mod limbs;
mod login;
mod looking_at;
mod loot_facts;
mod loot_texts;
mod loot_trap;
mod mace;
mod management;
mod merchant_menus;
mod metrics;
mod minecart_placing;
mod minecarts;
mod mob_stabbing;
mod mount_menus;
mod mounting;
mod ominous_items;
mod overload;
mod packs;
mod part_attacks;
mod perching;
mod perf_report;
mod piston_pushes;
mod play;
mod player_files;
#[deny(clippy::all)]
mod plugin_bridge;
#[deny(clippy::all)]
mod plugin_entity_query;
#[deny(clippy::all)]
pub(crate) mod plugin_gui;
#[deny(clippy::all)]
mod plugin_packets;
#[deny(clippy::all)]
mod plugin_query;
pub mod portal_process;
mod prepare_spawn;
mod pretty_nbt;
mod problems;
mod profile_cache;
mod profile_report;
mod profile_resolver;
mod profiler;
mod push_up;
pub(crate) mod raids;
mod random_teleport;
mod random_ticks;
mod rate_limit;
mod respawning;
mod root_vehicle;
mod rule_changes;
mod saving;
mod scoreboard;
mod shared;
mod shriekers;
mod shulker_pushes;
mod signs;
mod sleepers;
mod sounds;
mod spawn_eggs;
mod spawning;
mod special_dates;
mod spectating;
mod spectator_menu;
mod stabbing;
mod stacked;
mod status_refresh;
mod steeds;
mod steering;
mod struck_draws;
mod structure_blocks;
mod sweeping;
mod system_details;
mod tag_queries;
mod templates;
mod test_instance_blocks;
mod text;
mod thrown_pickups;
mod tick;
mod tick_rate;
mod tick_times;
mod tracking;
mod undelivered;
mod usage;
pub(crate) mod value_input;
mod view_distances;
mod view_pickables;
mod weather;
mod world_setup;

use crate::clock::Moment;
use crate::outbox::Outbox;
use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use calcite_protocol::Component;

use crate::crash_report::Crash;
use crate::log;
use crate::messages::{Command, ConnectionId, Event};
use crate::wake::Wake;
use crate::world::Relayed;
use crate::world::saved_reads::{MINECRAFT, load_saved, read_saved};

const CLOSED_CHANNEL: &str = "io.netty.channel.StacklessClosedChannelException";
use boss_bars::BossBars;
use configuration::{ConfigurationListener, Joining};
use login::LoginListener;
use play::PlayListener;
use scoreboard::{Scoreboard, ScoreboardFile};
use tick_times::TickTimes;
use tracking::Sightlines;
use undelivered::SystemChat;
use value_input::Input;

pub use saving::Unstarted;
pub use shared::{Settings, Shared, Startup};

pub fn generation_hooks() -> crate::world::GenerationHooks {
    crate::world::GenerationHooks {
        finalize: entities::finalize_structure_entity,
        create: entities::create_structure_entity,
        spawn_original: spawning::spawn_original_mobs,
        spawn_debug: spawning::spawn_debug_entities,
    }
}
pub(crate) use commands::{check_loot_path, copy_custom_data, stored_number};
pub use functions::WORKER_THREAD;
pub use gametest::{HeadlessRun, Reporter};
pub use packs::{
    LOAD_FAILED, LoadedResources, PACKS, Packs, StartupPacks, failure_with,
    load_startup_registries, load_startup_resources, select_startup_packs,
};
pub(crate) use play::Effects;
pub use player_files::create_player_folder;
pub(crate) use problems::Problems;
pub use spawning::check as check_spawning;

const TIME_SYNC_INTERVAL: u64 = 20;
const SPAWN_LOGGER: &str = "net.minecraft.server.network.config.PrepareSpawnTask";
const SPAWN_ENTITY_RADIUS: i32 = 3;
const LATENCY_BROADCAST_TICKS: u32 = 600;

enum Listener {
    Login(LoginListener),
    Configuration(Box<ConfigurationListener>),
    Play(Box<PlayListener>),
    Gone,
}

struct Peer {
    address: SocketAddr,
    transferred: bool,
    commands: Outbox,
    link: Arc<crate::messages::Link>,
    rate: rate_limit::PacketRate,
    listener: Listener,
    closing: Option<Closing>,
}

enum Closing {
    Kicked(Component),
    Removed(Component),
    Lost(Component),
    Handled,
}

pub struct Game {
    events: Receiver<Event>,
    wake: Wake,
    queued: VecDeque<Event>,
    tasks: VecDeque<between_ticks::ServerTask>,
    loot_trap: loot_trap::LootTrap,
    open: Arc<AtomicUsize>,
    peers: BTreeMap<ConnectionId, Peer>,
    joined: Vec<ConnectionId>,
    delisted: Option<ConnectionId>,
    arriving: Option<(usize, i32)>,
    departed_cart: Option<spawning::DepartedCart>,
    spawning_item: Option<calcite_items::ItemStack>,
    shared: Shared,
    tick_count: u64,
    chunks_ticked: bool,
    debug: debug::Debug,
    empty_ticks: i32,
    gui_ticks: u32,
    status_refresh: status_refresh::StatusRefresh,
    tick_times: TickTimes,
    profiler: profiler::Profiler,
    latency_broadcast_in: u32,
    ticks_until_autosave: i32,
    stopping: bool,
    no_save: bool,
    console_input: Vec<String>,
    command_output: command_blocks::CommandOutput,
    trace: std::cell::RefCell<Option<commands::Tracer>>,
    profiles: profile_resolver::ProfileResolver,
    debug_profiler: Option<commands::DebugProfiler>,
    perf: Option<commands::PerfRecorder>,
    jfr: Option<commands::JfrRecording>,
    jfr_recordings: i64,
    rcon_output: std::cell::RefCell<String>,
    filtering: filtering::Filtering,
    scoreboard: Scoreboard,
    scoreboard_file: ScoreboardFile,
    boss_bars: BossBars,
    sights: Vec<Sightlines>,
    sleep_status: Vec<sleepers::SleepStatus>,
    entities: Vec<entities::Entities>,
    packs: packs::Packs,
    functions: functions::Functions,
    scheduled: functions::TimerQueue,
    reentrant: commands::Reentrant,
    custom_spawners: spawning::CustomSpawners,
    game_tests: gametest::GameTests,
    usage: Option<crate::usage_stats::UsageStats>,
    plugins: Option<crate::plugin::bridge::PluginClient>,
    plugin_state: plugin_query::PluginRuntimeState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Clean,
    Failed,
}

impl Game {
    pub fn new(
        events: Receiver<Event>,
        wake: Wake,
        open: Arc<AtomicUsize>,
        shared: Shared,
        (packs, mut resources): (packs::Packs, LoadedResources),
    ) -> Result<Game, String> {
        LazyLock::force(&packs::PACKS);
        let mut scoreboard = Scoreboard::mirrored(shared.world.loot.scores.clone());
        let folder = shared.world.dir.join(saving::SAVED_DATA_FOLDER);
        let stored_scoreboard = read_saved(
            log::SERVER_THREAD,
            &folder,
            MINECRAFT,
            scoreboard::SCOREBOARD_FILE,
        );
        let scoreboard_file = ScoreboardFile::load(stored_scoreboard.as_ref(), &mut scoreboard);
        let boss_bars = load_saved(
            log::SERVER_THREAD,
            &folder,
            boss_bars::BOSS_BARS_FILE,
            BossBars::load,
        );
        let sights = shared
            .world
            .levels
            .iter()
            .map(|_| Sightlines::new())
            .collect();
        let sleep_status = shared
            .world
            .levels
            .iter()
            .map(|_| sleepers::SleepStatus::default())
            .collect();
        let entities = shared
            .world
            .levels
            .iter()
            .map(|_| entities::Entities::sectioned())
            .collect();
        let scheduled = load_saved(
            log::SERVER_THREAD,
            &folder,
            functions::SCHEDULED_FILE,
            functions::TimerQueue::load,
        );
        let profiles = profile_resolver::ProfileResolver::new(
            shared.settings.profile_cache_idle,
            shared.settings.profile_cache_size,
        );
        let mut game = Game {
            events,
            wake,
            queued: VecDeque::new(),
            tasks: VecDeque::new(),
            loot_trap: loot_trap::LootTrap::default(),
            open,
            peers: BTreeMap::new(),
            joined: Vec::new(),
            delisted: None,
            arriving: None,
            departed_cart: None,
            spawning_item: None,
            ticks_until_autosave: shared.settings.first_autosave_ticks,
            shared,
            tick_count: 0,
            chunks_ticked: false,
            debug: debug::Debug::default(),
            empty_ticks: 0,
            gui_ticks: 0,
            status_refresh: status_refresh::StatusRefresh::default(),
            tick_times: TickTimes::default(),
            profiler: profiler::Profiler::from_environment(),
            latency_broadcast_in: 0,
            stopping: false,
            no_save: false,
            console_input: Vec::new(),
            command_output: command_blocks::CommandOutput::default(),
            trace: std::cell::RefCell::new(None),
            profiles,
            debug_profiler: None,
            perf: None,
            jfr: None,
            jfr_recordings: 0,
            rcon_output: std::cell::RefCell::default(),
            filtering: filtering::Filtering::default(),
            scoreboard,
            scoreboard_file,
            boss_bars,
            sights,
            sleep_status,
            entities,
            packs,
            functions: functions::Functions::new(functions::FunctionLibrary::default()),
            scheduled,
            reentrant: Vec::new(),
            custom_spawners: spawning::CustomSpawners::new(),
            game_tests: gametest::GameTests::default(),
            usage: crate::usage_stats::UsageStats::start(),
            plugins: None,
            plugin_state: plugin_query::PluginRuntimeState::default(),
        };
        game.shared
            .world
            .rules
            .set_features(&game.packs.features.names());
        let redstone_experiments = game
            .packs
            .features
            .intersects(packs::Features::from_names([crate::world::redstone::EXPERIMENT]).0);
        for level in &mut game.shared.world.levels {
            level.set_redstone_experiments(redstone_experiments);
        }
        game.shared.commands = resources
            .commands
            .take()
            .expect("startup resources include command registry");
        game.install_resources(resources);
        game.prepare_world();
        Ok(game)
    }

    pub fn run(mut self, reports: &crate::crash_report::CrashReports) -> Stop {
        self.wake.bind_current();
        crate::outbox::mark_game_thread();
        let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.apply_announce_player_achievements();
            self.init_headless();
            if !self.is_headless() {
                self.save_after_startup();
            }
            self.load_plugins();
            self.shared.notifier.notify("server/started", None);
            if let Some(error) = self.shared.icon_error.take() {
                log::error(&error);
            }
            self.tick_loop();
        }));
        let mut relayed = None;
        if let Err(panic) = started {
            let panic = match panic.downcast::<Relayed>() {
                Ok(worker) => {
                    let crash = Crash::of(worker.0.as_ref());
                    relayed = Some(crash.trace());
                    crash
                }
                Err(panic) => Crash::of(panic.as_ref()),
            };
            let report = reports.server_panic(&panic, &self.system_report());
            self.crash_headless(&report);
        }
        self.shared.tick_clock.stopped();
        if let Some(trace) = relayed {
            self.stop_after_worker_crash(&trace);
            return Stop::Failed;
        }
        if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.stop())) {
            log::error(&format!(
                "Exception stopping the server\n{}",
                Crash::of(panic.as_ref()).trace()
            ));
            self.exit_headless();
            return Stop::Failed;
        }
        self.exit_headless();
        Stop::Clean
    }

    fn tick_loop(&mut self) {
        let mut next_tick = Moment::now();
        let mut last_overload_warning: Option<Moment> = None;
        loop {
            let sprinting = self.sprint_this_tick();
            let tick_nanos = if sprinting {
                0
            } else {
                self.shared.tick_rate.nanos_per_tick()
            };
            if sprinting {
                next_tick = Moment::now();
                last_overload_warning = Some(next_tick);
            } else {
                overload::catch_up(&mut next_tick, &mut last_overload_warning, tick_nanos);
                next_tick += Duration::from_nanos(tick_nanos);
            }
            self.shared
                .tick_clock
                .set_next_tick(next_tick, self.shared.tick_rate.millis_per_tick());
            self.start_delayed_profiler();
            self.start_perf_tick();
            self.profiler.start_tick();
            self.profiler.push("tick");
            self.update_chunks();
            self.profiler.push("scheduledPacketProcessing");
            self.process_queued_packets();
            self.profiler.pop();
            self.shared.world.update_light();
            let tick_started = Moment::now();
            self.tick();
            self.tick_headless();
            self.debug.tick_time.tick_method_ran(tick_started);
            self.profiler.pop();
            if self.stopping {
                return;
            }
            self.profiler.push("nextTickWait");
            self.debug.tick_time.start_tasks();
            self.wait_until_next_tick(next_tick, tick_nanos, sprinting);
            self.debug.tick_time.finish_tasks();
            if sprinting {
                self.shared.tick_rate.end_sprint_tick();
            }
            self.profiler.pop();
            self.log_full_tick_time();
            self.profiler.end_tick();
            self.end_perf_tick();
            self.update_tick_time_logging();
            self.report_usage();
            if !self.shared.ready {
                self.shared.ready = true;
                self.publish_management_status();
            }
        }
    }

    fn join(&mut self, id: ConnectionId, joining: Joining, now: u64) {
        let in_game: Vec<ConnectionId> = self.in_game().map(|(other, _)| other).collect();
        let duplicate = in_game.iter().any(|other| {
            matches!(&self.peers[other].listener, Listener::Play(player) if player.profile.id == joining.profile.id)
        });
        if duplicate {
            self.disconnect(id, translatable("multiplayer.disconnect.duplicate_login"));
            return;
        }
        let Peer {
            address,
            transferred,
            ..
        } = self.peers[&id];
        match self.shared.players.can_login(
            address,
            &joining.profile,
            in_game.len(),
            self.shared.properties.white_list,
        ) {
            Ok(None) => {}
            Ok(Some(reason)) => {
                self.disconnect(id, reason);
                return;
            }
            Err(exception) => {
                log::error(&format!(
                    "Couldn't place player in world
{exception}"
                ));
                self.disconnect(
                    id,
                    translatable("multiplayer.disconnect.invalid_player_data"),
                );
                return;
            }
        }
        let [x, _, z] = joining.spawn.position.map(|axis| axis.floor() as i32);
        self.wait_for_entities(joining.spawn.level, (x >> 4, z >> 4), SPAWN_ENTITY_RADIUS);
        let entity_id = self.shared.next_entity_id();
        let others: Vec<_> = in_game
            .iter()
            .filter_map(|other| match &self.peers[other].listener {
                Listener::Play(player) => Some(player.entry()),
                _ => None,
            })
            .collect();
        let commands = self.peers[&id].commands.clone();
        let problems = joining
            .spawn
            .saved
            .as_ref()
            .map(|saved| saved.problems.clone())
            .unwrap_or_default();
        let attached = joining
            .spawn
            .saved
            .as_ref()
            .map(|saved| saved.attached.clone())
            .unwrap_or_default();
        let placed = play::place_new_player(
            joining,
            play::Newcomer {
                connection: id,
                address,
                entity_id,
                transferred,
            },
            play::Present {
                others: &others,
                scoreboard: &self.scoreboard,
            },
            now,
            &commands,
            &mut self.shared,
        );
        drop(others);
        self.shared
            .world
            .loot
            .scores
            .name_player(placed.player.profile.id, &placed.player.profile.name);
        if let Some(peer) = self.peers.get_mut(&id) {
            peer.listener = Listener::Play(Box::new(placed.player));
            self.joined.push(id);
        }
        let Some(join_message) = self.on_plugin_player_join(id, placed.joined) else {
            self.disconnect(id, Component::Text("Disconnected by plugin".to_owned()));
            return;
        };
        self.send_system_message(&join_message);
        for other in &in_game {
            if !self.plugin_state.is_player_hidden(*other, id) {
                send(&self.peers[other].commands, placed.own_info.clone());
            }
        }
        if let Some(peer) = self.peers.get(&id)
            && let Listener::Play(player) = &peer.listener
        {
            player.send_initial_server_links_if_any(
                &peer.commands,
                self.plugin_state.server_links.as_deref(),
            );
        }
        self.filter_joined(id);
        if let Some(uuid) = self.player(id).map(PlayListener::uuid) {
            self.rebind_kill_credits(uuid);
        }
        self.start_tracking(id);
        if let Some(level) = self.player(id).map(PlayListener::level_index) {
            self.update_sleepers(level);
        }
        let announcements = match self.peers.get_mut(&id) {
            Some(Peer {
                listener: Listener::Play(player),
                commands,
                ..
            }) => player.finish_placing(
                commands,
                &self.shared,
                &self.scoreboard,
                &mut self.boss_bars,
                id,
            ),
            _ => Vec::new(),
        };
        self.announce(id, &announcements);
        if let Some(player) = self.player(id) {
            let notice = crate::management::dto::player(player.profile.id, &player.profile.name);
            self.shared.notifier.notify("players/joined", Some(notice));
        }
        let described = self
            .player(id)
            .map(|player| player.described(&self.shared))
            .unwrap_or_default();
        let mut tree = Problems::new(&described);
        for problem in problems {
            tree.report(problem);
        }
        let mut saved = Input::new(&attached, &mut tree);
        self.load_pearls(&mut saved);
        self.load_parent_vehicle(id, &mut saved);
        entities::report_problems(SPAWN_LOGGER, &tree);
    }

    fn send_system_chat(&self, id: ConnectionId, chat: &SystemChat) {
        let Some(peer) = self.peers.get(&id) else {
            return;
        };
        let accepts_chat =
            matches!(&peer.listener, Listener::Play(player) if player.accepts_system_chat());
        if peer.closing.is_some() {
            if accepts_chat {
                log::warn_from(
                    &log::network_thread(id),
                    &crate::messages::undelivered(undelivered::SYSTEM_CHAT, CLOSED_CHANNEL),
                );
            }
            return;
        }
        let _ = peer.commands.send(chat.command(accepts_chat));
    }

    fn player(&self, id: ConnectionId) -> Option<&PlayListener> {
        match &self.peers.get(&id)?.listener {
            Listener::Play(player) => Some(player.as_ref()),
            _ => None,
        }
    }

    fn player_mut(&mut self, id: ConnectionId) -> Option<&mut PlayListener> {
        match &mut self.peers.get_mut(&id)?.listener {
            Listener::Play(player) => Some(player.as_mut()),
            _ => None,
        }
    }

    fn in_game(&self) -> impl Iterator<Item = (ConnectionId, &PlayListener)> {
        self.joined
            .iter()
            .filter_map(|id| match &self.peers.get(id)?.listener {
                Listener::Play(player) => Some((*id, player.as_ref())),
                _ => None,
            })
    }

    fn broadcast(&self, packet: &[u8]) {
        for (id, _) in self.in_game() {
            send(&self.peers[&id].commands, packet.to_vec());
        }
    }

    fn broadcast_in_level(&self, level: usize, packet: &[u8]) {
        for (id, player) in self.in_game() {
            if player.level_index() == level {
                send(&self.peers[&id].commands, packet.to_vec());
            }
        }
    }
}

fn send(commands: &Outbox, packet: Vec<u8>) {
    let _ = commands.send(Command::Send(packet));
}

fn translatable(key: &'static str) -> Component {
    Component::translatable(key, Vec::new())
}

pub(crate) fn problem_tree(element: &str, problems: &[String]) -> String {
    let mut tree = Problems::new(element);
    for problem in problems {
        tree.report(problem.clone());
    }
    tree.tree()
}
