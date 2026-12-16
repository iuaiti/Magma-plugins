<p align="center">
  <img src=".github/logo.svg" width="96" height="96" alt="Calcite logo">
</p>

<h1 align="center">Magma Plugin (Calcite Fork)</h1>

<p align="center">
  <a href="https://github.com/iuaiti/Magma-plugins/actions/workflows/ci.yml">
    <img src="https://github.com/iuaiti/Magma-plugins/actions/workflows/ci.yml/badge.svg" alt="CI">
  </a>
</p>

> [!WARNING]
> **The repository has now been officially archived and will no longer be maintained, as [pumpkinmc](https://pumpkinmc.org/) is already excellent.** .

**Magma Plugin** is a fork of [Calcite](#upstream) (a Minecraft: Java Edition server written from scratch in Rust; `main` tracks **Minecraft 26.4**, while `mc-26.3` tracks **Minecraft 26.3**) that adds a Dual-ABI WebAssembly plugin host implementing both Pumpkin's frozen **`pumpkin:plugin@0.1.0`** (`v0.1`, synchronous WASI Preview 2) and **`pumpkin:plugin@0.2.0`** (`v0.2`, WASI Preview 3 + WebAssembly Component Model Async) WIT contracts. Plugins run via Wasmtime (`wasmtime` 51, component model + `component-model-async`, Cranelift, `unsafe_code = "forbid"`), with synchronous `v0.1` execution and persistent Tokio `Store::run_concurrent` actors for `v0.2`.

## Status & Scope

Phases **0–4.4** plus full frozen **v0.1 Java Play packet support** (lifecycle, core APIs, commands, live world/player/managers, scoreboards/boss bars/media/effects, item stacks/inventories/GUIs, entities/living entities/mobs/block-entities/displays, bidirectional custom payloads, full Java Play packet codecs across 138 clientbound and 68 serverbound cases, structured `log-tracing`, UUID/voice-chat bridge, and 29 gameplay/network events) are implemented.

- **Phase 0 (Lifecycle & Loader):** Creates `plugins/` automatically if missing, generates a read-only redacted `plugins/.compat/pumpkin.toml` synced from `server.properties`, scans `plugins/*.wasm` at startup, instantiates `pumpkin:plugin@0.1.0` components with synchronous WASI Preview 2 (`wasmtime-wasi` and `wasmtime-wasi-http` P2, preopening `plugins/<file-stem>/` read/write at guest path `"data"` and `plugins/.compat/` read-only at guest path `"."`), invokes `init-plugin` → `metadata` → `on-load` (with dynamic `Val` fallback for `handle-event` if an older `v0.1` plugin has drifted unused event/packet variants), invokes `on-unload` on shutdown, traps unknown imports cleanly instead of failing instantiation, and recovers trapped command/suggestion instances in place cleanly without disabling the whole plugin.
- **Phase 1 (Core Host APIs):** Implements `logging` (including structured `tracing_serde_structured` postcard decoding for `log-tracing`, with `TRACE`/`DEBUG` gated behind `MAGMA_PLUGIN_DEBUG=1` or `CALCITE_PLUGIN_DEBUG=1`), `uuid` (`generate`, `parse`, `to-string`), `server` queries/broadcasts, `text` components (NBT & JSON serialization, formatting, hover/click events, legacy `&`/`§` parsing), `scheduler` (delayed & repeating tick tasks), `ipc` (synchronous plugin-to-plugin messaging), and `server-tick-start-event` / `server-tick-end-event`.
- **Phase 2 (Dynamic Commands):** Refactors Calcite's startup-immutable `COMMANDS` registry into mutable `Shared.commands`, adds the built-in `/plugin` (alias `/plugins`) command to inspect active plugins, supports runtime plugin command & argument registration via Brigadier, tab completion via `handle-command-suggestion`, command execution via `handle-command`, per-player permission overrides, and automatic client command tree sync.
- **Phase 3 (Live Queries, World, Player & Gameplay Events):** Runs `PluginHost` on a dedicated `"Plugin worker"` thread while `Game` services synchronous `HostQuery` requests on the main tick thread (`unsafe_code = "forbid"`), implementing live `op-manager` / `ban-manager` / `whitelist-manager` read/write ops, `world` (blocks, time/age, spawn, heightmaps, rain/thunder, light, biome, game rules, custom data, `world-border`, save), `player` & `java-player` (position/gamemode/permissions/display & tab names/titles/teleport/kick/ban/health/damage/kill/food/exp/abilities/client settings), and 13 priority-ordered gameplay events (`server-tick-start`, `server-tick-end`, `player-join`, `player-leave`, `player-chat`, `player-command-send`, `player-move`, `player-teleport`, `player-gamemode-change`, `block-break`, `block-place`, `server-command`, `server-broadcast`).
- **Phase 4.1 (Scoreboards, Boss Bars, Media, Status Effects & Polish):** Adds live Java `scoreboard` (objectives, scores, display slots, teams, per-player & world), `boss-bar`, `world` (`play-sound*`, `spawn-particle`, `create-explosion`, `strike-lightning`, `get-scoreboard`), `player` status effects (`add/remove/clear/get/has-effect*`), visibility (`hide-from-player`, `show-to-player`, `can-see*`), `respawn`, per-player time/weather, compass/respawn locations, tab latency/listed/order, resource packs, `play-sound*`/`stop-sound`/`spawn-particles`, `send-game-event`, `send-entity-status`, `java-player.get-scoreboard`, and `server.set-server-links` / `player.set-server-links`.
- **Phase 4.2 (Items, Inventories, Virtual GUIs & Gameplay Events):** Adds `item-stack` (all 122 `data-components` with wire get/set/remove, vanilla & stored enchantments, custom enchantments, attribute modifiers, lore, custom name, namespaced custom data), `inventory` & `player-inventory` (main 36 slots, armor, offhand, hotbar selection, ender chest), virtual `gui` across all 25 `screens` types with server-authoritative anti-dupe `allow-grab`/`allow-put` enforcement, `player` / `java-player` voice-chat and custom-payload hooks (`as-entity`, `get-camera-entity-id`, `java-player.send-custom-payload`, `get-inventory`, `get-ender-chest`, `get/set-item-in-hand`, `get/set-inventory-item`, `get/set/clear/open-ender-chest`, `open-gui`), player-backed `entity` read getters, and 14 new events (`inventory-click`, `inventory-open`, `inventory-close`, `player-item-held`, `player-drop-item`, `player-swap-hands`, `player-interact`, `player-toggle-sneak`, `player-toggle-sprint`, `player-toggle-flight`, `player-resource-pack-status`, `player-custom-payload`, `player-hide-entity`, `player-show-entity`).
- **Phase 4.3 (Entities, Block Entities, Displays & Remaining Player APIs):** Adds live non-player & player `entity` / `living-entity` / `mob` APIs (`world.spawn-entity`, `world.get-entities`, `world.ray-trace*`, teleports, passengers, custom data, attributes, equipment, damage, AI goals/navigation/malus/look-at/mob data), `block-entity` resources and container inventories + NBT get/set, `display` (`display-entity`, `block-display-entity`, `item-display-entity`, `text-display-entity`, `interaction-entity`), and 25 `player` / `java-player` methods (`set-camera`, `set-camera-entity-id`, `reset-camera`, `open-book`, `open-sign-editor`, `set/is-movement-locked`, `transfer`, `cooldown` / `item-cooldown`, `get/set-skin`, `set-skin-parts`, `ray-trace*`, `get-target-*`, `launch-projectile`, `java-player.get-server-address`).
- **Phase 4.4 & Full Java Play Packets (Custom Payloads, Packet Codecs & Connection-Boundary Interception):** Enables bidirectional write-back on `player-custom-payload` (`channel`/`data`, including `minecraft:brand` and `voicechat:*`), implements full frozen `v0.1` Java Play packet codecs (**138 clientbound** and **68 serverbound** cases) with dynamic `Val` variant/field-name matching (falling back cleanly to `unknown` with preserved bytes for older/drifted `v0.1` plugins while keeping `v0.1` WIT frozen), routes all 138 Play cases through `java-player.send-packet`, captures unframed raw bytes on `packet-received` only while subscribed (with cancel and typed/raw write-back), and intercepts outgoing bodies at the connection boundary on `packet-sent` before compression/encryption (including shared packets and sends outside a tick, with reentrancy bypass for handler-generated sends). See [plugins/README.md](plugins/README.md#java-packets-v01-play-support).
- **WASI Preview 3 & Dual-ABI `pumpkin:plugin@0.2.0` (`v0.2`):** Automatically detects `v0.1` vs `v0.2` components (`detect_plugin_abi`), links `wasmtime-wasi` + `wasmtime-wasi-http` Preview 3 (`p3`, compatible across `wasi:*@0.3.x` releases) alongside Component Model Async (`component-model-async` + `concurrency_support`), runs each `v0.2` plugin in an isolated Tokio actor (`V2PluginActor` + `Store::run_concurrent`) with synchronous bridge dispatch from `PluginHost`, supports bidirectional cross-ABI `V1 <-> V2` IPC, and implements the `v0.2` host APIs in [crates/server/src/plugin/v2/](crates/server/src/plugin/v2/) (`logging`, `uuid`, `scheduler`, `text`, `context`, `ipc`, `command`, `server`, `player`/`java-player`, and resource-based `event` handlers across all 30 hooked events incl. `server-list-ping`, `player-command-preprocess`, `player-custom-payload`, `packet-received`, and `packet-sent` with `extra-packets`). See [plugins/README.md](plugins/README.md#dual-abi-v02--wasi-preview-3-support).

> [!WARNING]
> **What still traps at runtime:** World chunk generator hooks (`world.set-chunk-generator`, `chunk-buffer.*`, `mob.add-custom-ai-goal`), `forms`, `java-dialogs`, `advancement`, `recipe` / `datapack` / `enchantment-manager` registry mutators, `i18n`, `bedrock-player`, `bedrock-scoreboard`, `bedrock-packets`, `gametest`, `server.create/unload-world`, `server.delete-message-*`, and unhooked `v0.2` resource interfaces (e.g. `v0.2` `world`, `entity`, `inventory`, `gui`, `scoreboard`, `boss-bar`, `display`, `block-entity`) remain unimplemented and will trap if invoked (non-Play/`unknown` variants passed to `java-player.send-packet` return explicit host errors instead of sending). Hot reload, plugin signing/marketplace verification, and native `cdylib` plugins are out of scope.

### Implemented vs. Trapped Interfaces (`pumpkin:plugin@0.1.0`)

Derived directly from `crates/server/src/plugin/` ([details in `plugins/README.md`](plugins/README.md)):

| WIT Interface | Status | Supported Operations | Traps / Unsupported |
|---|---|---|---|
| `logging` | Live | `log`, `log-tracing` (structured `tracing_serde_structured` postcard decoding; `TRACE`/`DEBUG` gated on `MAGMA_PLUGIN_DEBUG` / `CALCITE_PLUGIN_DEBUG`) | — |
| `context` | Live | `register-command`, `register-permission`, `get-data-folder` (`"data"`), `get-server`, `get-marketplace-metadata` (`none`), `register-event` for 29 events (`server-tick-start`, `server-tick-end`, `player-join`, `player-leave`, `player-chat`, `player-command-send`, `player-move`, `player-teleport`, `player-gamemode-change`, `block-break`, `block-place`, `server-command`, `server-broadcast`, `inventory-click`, `inventory-open`, `inventory-close`, `player-item-held`, `player-drop-item`, `player-swap-hands`, `player-interact`, `player-toggle-sneak`, `player-toggle-sprint`, `player-toggle-flight`, `player-resource-pack-status`, `player-custom-payload`, `player-hide-entity`, `player-show-entity`, `packet-received`, `packet-sent`, with dynamic fallback for older `v0.1` ABIs) | Other event types warn and are ignored |
| `text` | Live | Plain/translatable/keybind/selector components, legacy & JSON parsing/serialization, named/RGB colors, styles, click/hover events, NBT encoding | `rainbow` is a no-op |
| `scheduler` | Live | `schedule-delayed-task`, `schedule-repeating-task`, `cancel-task` | — |
| `server` | Live (managers + worlds) | `get-sys-info`, `get-difficulty`, `get-player-count`, `get-mspt`, `get-tps`, player & world lookups (`get-all-worlds`, `get-world-by-name`, `has-world`, `get-players-in-world`, `get-player-count-in-world`), `save-all`, `execute-command`, `broadcast`, `broadcast-tab-list-header-footer`, `set-server-links`, server config getters, live read/write `op-manager`, `ban-manager` (player & IP), and `whitelist-manager` | `create-world`, `unload-world`, `delete-message-*`, `get-recipe-manager`, `get-advancement*`, `get-enchantment*`, `get-datapack-manager` |
| `world` | Partial | Static block/state catalog; live `get-id`/`name`/`dimension`/`sea-level`/`min-y`, `get/set-block*`, `get/set-time-of-day`, `get-world-age`, `get-spawn-location`, `get-height*`, rain/thunder, `broadcast-system-message`, light (`get/set-sky-light`, `get/set-block-light`), biome, `get/set-game-rule`, `save`, `custom-data`, live `world-border`, `get-scoreboard`, `play-sound*`, `spawn-particle`, `create-explosion`, `strike-lightning`, entities (`spawn-entity`, `get-entities`, `ray-trace*`), `get/set-block-entity*` (`nbt`), and live `get-chunk` with `chunk` block/biome/light/height/block-entity accessors | `set-chunk-generator`, `chunk-buffer.*` |
| `player` | Partial (`player` + `java-player`) | Live state getters, gamemode, permission overrides, display/tab names & latency/listed/order, tab header/footer, titles/actionbar, messages, transient block change, hurt animation, `teleport*`, `respawn`, `kick*`, `ban*`, health/heal/damage/kill, food, absorption, freeze ticks, exp, abilities, status effects, visibility (`hide`/`show`/`can-see*`), `as-entity`, camera (`set-camera*`, `reset-camera`, `get-camera-entity-id`), `open-book`, `open-sign-editor`, `set/is-movement-locked`, `transfer`, cooldowns & item cooldowns, skin & skin parts, `ray-trace*`, `get-target-*`, `launch-projectile`, per-player time & weather, compass/respawn location, resource packs, `play-sound*`/`stop-sound`/`spawn-particles`, `send-game-event`, `send-entity-status`, `set-server-links`, `delete-message-by-signature`, `delete-message-by-id`, `get/set/increment-statistic`, `get/set/increment-custom-statistic`, `send-stats`, `java-player.{get-scoreboard,send-custom-payload,get-server-address}`, `java-player.send-packet` (all 138 frozen Play cases), `get-inventory`, `get-ender-chest`, `get/set-item-in-hand`, `get/set-inventory-item`, `get/set/clear/open-ender-chest`, `open-gui` | `*advancement*`, `java-dialogs`, and all `bedrock-player` methods (non-Play/`unknown` `java-player.send-packet` calls return explicit host errors) |
| `item-stack` | Live (`item-stack` + `data-components`, `enchantments`, `attributes`) | `new`, `get-registry-key`, `get/set-count`, `get-max-count`, vanilla & stored enchantments, custom enchantments, attribute modifiers, lore, custom name, namespaced custom data, and `get-components` / `set-component` / `remove-component` across all 122 `DataComponent` variants | `enchantment-manager` global custom-enchantment registry traps |
| `inventory` | Live (`inventory` + `player-inventory`) | Main 36-slot player inventory, 27-slot ender chest, virtual GUI inventory, block-entity container inventories (`get-size`, `is-empty`, `get/set/remove-item`, `clear`, `get/set-all-items`, `count-item`, `contains-item`), armor/offhand accessors, hotbar slot, `clear-armor`, `clear-main`, `clear-all` | — |
| `gui` | Live (`gui` + `screens`) | Create virtual GUIs across all 25 `Screen` types (`generic-9x1`..`stonecutter`), inspect/edit slots & metadata (`get-type`, `get-title`, `get-size`, `clear-items`), and enforce `allow-grab-items` / `allow-put-items` server-authoritatively | — |
| `scoreboard` & `boss-bar` | Live (Java) | Live Java `scoreboard` (objectives, criteria, render types, number formats, display slots, scores, teams/settings) and `boss-bar` (title, health, color, division, flags, player viewers) | `bedrock-scoreboard` traps |
| `command` | Live | Command & node builders, `consumed-args.get-value` (exact & case-insensitive; omitted optional args return empty string), `command-sender` info (including `world` for players)/replies, `handle-command`, `handle-command-suggestion`, in-place recovery on command/suggestion traps | `get-locale` returns `en-us`, `require-with-handler-id` is a no-op |
| `ipc` | Live | `send-ipc-message` synchronous dispatch to a loaded target plugin's `handle-ipc-message` export | Returns `err` if target is absent/unloaded; rejects reentrant calls/cycles |
| `uuid` | Live | `generate` (v4), `parse`, `to-string` | — |
| `entity` / `living-entity` / `mob` | Partial (Live) | Full `entity` getters/setters, `teleport`, nearby entities, ray tracing, custom data, passengers; `living-entity` health, damage, absorption, attributes & modifiers, equipment; `mob` AI toggle, navigation, pathfinding malus, targets, built-in AI goals, and mob data | `mob.add-custom-ai-goal` traps |
| `block-entity` & `display` | Live | All 24 block-entity specializations + containers & NBT; `display-entity`, `block-display-entity`, `item-display-entity`, `text-display-entity`, `interaction-entity` | — |
| Value/enum & packet modules (`sounds`, `particles`, `status-effect`, `damage-types`, `game-events`, `entity-statuses`, `game-rules`, `potions`, `common`, `java-packets`) | Linked / Mapped | Frozen Java v0.1 Play packet codecs: 138 clientbound and 68 serverbound cases; typed/raw `packet-received` and `packet-sent` write-back/cancellation, plus `java-player.send-packet` | Non-Play/`unknown` sends return explicit errors; unrepresentable 26.4 wire shapes remain `unknown` with raw bytes preserved. `bedrock-packets` remains trapped. See [packet semantics](<plugins/README.md#java-packets-v01-play-support>). |
| Remaining WIT interfaces | Traps | None (types stubbed where needed for component instantiation) | `forms`, `java-dialogs`, `advancement`, `recipe`, `datapack`, `enchantment-manager`, `i18n`, `bedrock-packets` |
| WASI Preview 2 (`wasi:*@0.2.x`) | Live (`wasmtime-wasi` + `wasmtime-wasi-http` P2) | `filesystem` (`preopens`/`types` sandboxed: `"data"` read/write -> `plugins/<file-stem>/`, `"."` read-only -> `plugins/.compat/` containing only redacted `pumpkin.toml`), `io`, `clocks`, `random`, `cli` (inherited stdout/stderr; env forwarding gated by `sys.env` / `sys.env.<KEY>`), `wasi:http` (gated by `http.outbound`/`network.outbound`), permission-gated `wasi:sockets`; semver preserved across `wasi:*@0.2.x` (`0.2.9`–`0.2.12`) | `wasi:sockets` (`network.dns`, `network.tcp*`, `network.udp*`, `network.loopback`, `network.outbound`), `wasi:http`, and env vars deny by default unless permitted |

## Writing & Loading a Plugin

1. Compile a WebAssembly component targeting `pumpkin:plugin@0.1.0` (`world plugin` in [crates/server/wit/pumpkin/v0.1/](crates/server/wit/pumpkin/v0.1/)). For example, using `wit-bindgen` on Rust `wasm32-wasip2`:

```rust
wit_bindgen::generate!({
    path: "crates/server/wit/pumpkin/v0.1",
    world: "plugin",
});

struct MyPlugin;

impl Guest for MyPlugin {
    fn init_plugin() {}
    fn handle_event(_id: u32, _srv: Server, event: Event) -> Event { event }
    fn handle_command(_id: u32, sender: CommandSender, _srv: Server, _args: ConsumedArgs) -> Result<i32, CommandError> {
        let msg = TextComponent::text("Pong!");
        sender.send_message(msg);
        Ok(1)
    }
    fn handle_command_suggestion(_id: u32, _s: CommandSender, _srv: Server, req: SuggestionRequest) -> CommandSuggestions {
        CommandSuggestions { start: req.start, length: req.remaining.len() as u32, values: vec![] }
    }
    fn handle_task(_id: u32, server: Server) {
        logging::log(logging::Level::Info, &format!("Online: {}", server.get_player_count()));
    }
    fn handle_ipc_message(_sender: String, _msg: Vec<u8>) -> Result<Vec<u8>, String> { Err("unused".into()) }
    fn handle_ai_goal_can_start(_: u32, _: Server, _: Entity) -> bool { false }
    fn handle_ai_goal_should_continue(_: u32, _: Server, _: Entity) -> bool { false }
    fn handle_ai_goal_start(_: u32, _: Server, _: Entity) {}
    fn handle_ai_goal_tick(_: u32, _: Server, _: Entity) {}
    fn handle_ai_goal_stop(_: u32, _: Server, _: Entity) {}
    fn handle_generate_phase(_: u32, _: GenerationPhase, _: ChunkBuffer) {}

    fn on_load(context: Context) -> Result<(), String> {
        logging::log(logging::Level::Info, "Plugin loaded");
        scheduler::schedule_repeating_task(1, 20, 20);
        let cmd = Command::new(&["ping".into()], "Replies with Pong!");
        cmd.execute_with_handler_id(1);
        context.register_command(cmd, "");
        Ok(())
    }

    fn on_unload(_context: Context) -> Result<(), String> { Ok(()) }
}

impl exports::pumpkin::plugin::metadata::Guest for MyPlugin {
    fn get_metadata() -> exports::pumpkin::plugin::metadata::PluginMetadata {
        exports::pumpkin::plugin::metadata::PluginMetadata {
            name: "my-plugin".into(),
            version: "0.1.0".into(),
            authors: vec!["You".into()],
            description: "Minimal example".into(),
            dependencies: vec![],
            permissions: vec![],
        }
    }
}
```

2. Drop the `.wasm` component into `plugins/` next to the server binary (`plugins/my_plugin.wasm`; the directory is created automatically on first startup).
3. Start the server (`./magma-plugin nogui`) and run `/plugin` (or `/plugins`) to verify the plugin is active. See [plugins/README.md](plugins/README.md) for directory layout and interface details.

### `pumpkin.toml` Compatibility & Velocity Modern Forwarding

`server.properties` remains the primary configuration source, and Magma Plugin **does not** auto-create `pumpkin.toml` in the server root.

- **Read-only plugin compat view (`plugins/.compat/pumpkin.toml`):** On every startup, the server generates `plugins/.compat/pumpkin.toml` from `server.properties` (with host secrets such as RCON/management passwords and Velocity secrets redacted) and mounts `plugins/.compat/` read-only at WASI guest path `"."`. Plugins expecting to read `pumpkin.toml` see the server's configured bind address, port, MOTD, `online_mode`, difficulty, game mode, and proxy status without gaining access to the server root or secrets.
- **Velocity forwarding (optional root `pumpkin.toml` overlay):** For plugins such as **Multiversion** or an external **Velocity** proxy, create `pumpkin.toml` next to the server binary:

  ```toml
  [networking.proxy]
  enabled = true

  [networking.proxy.velocity]
  enabled = true
  secret = "your-velocity-forwarding-secret"
  ```

  and set `online-mode=false` (along with the backend bind settings, e.g. `server-ip=127.0.0.1` and `server-port=25566` for Multiversion) in `server.properties`. Startup fails fast on contradictory settings (`[networking.proxy] enabled = false` with Velocity enabled), empty secrets, or `online-mode=true`. During login, the server verifies Velocity modern forwarding (`v1`–`v4`, `velocity:player_info` HMAC-SHA256) before `Event::Verified`, rejects direct unproxied connections, and applies the forwarded IP, Mojang UUID, and profile properties before whitelist and ban checks.

## Building from Source

Building requires a recent stable Rust toolchain (`edition = "2024"`, and `wasmtime` 51 requires Rust >= 1.97), `curl`, `jq`, `unzip`, and an internet connection. `tools/vanilla.sh` downloads and extracts the pinned Mojang vanilla server jar into `.vanilla/` (required at build time by `crates/data/build/main.rs`).

On Linux (verified on GitHub Actions `ubuntu-latest`):

```sh
tools/vanilla.sh
cargo build --release -p calcite-server
```

The server binary is written to `target/release/magma-plugin` (or `target/dist/magma-plugin` with `--profile dist`; add `--features gui` for the GUI window). Run `./magma-plugin nogui`; it creates `plugins/` automatically if missing and loads any `plugins/*.wasm` components.

On Windows, run the commands below in **Git Bash** with Rust's GNU toolchain and [MinGW-w64](https://github.com/niXman/mingw-builds-binaries/releases) (`win32` thread model) on your `PATH`. MSVC cannot compile one of the C dependencies (`core-math`). Verified on GitHub Actions `windows-latest`:

```sh
rustup toolchain install stable-x86_64-pc-windows-gnu
tools/vanilla.sh
cargo +stable-x86_64-pc-windows-gnu build --release -p calcite-server --features gui
```

## CI & Artifacts

The workflow in [.github/workflows/ci.yml](.github/workflows/ci.yml) runs on pushes to `main`/`master`, pull requests, and manual `workflow_dispatch`:

- `fmt` — runs `rustfmt --edition 2024 --config skip_children=true --check` on the fork's plugin host, Java packet codecs, and bridge modules.
- `clippy` — runs `cargo clippy --no-deps -p calcite-server --all-targets -- -D warnings` (enforcing `#[deny(clippy::all)]` on the fork's plugin modules while allowing pre-existing upstream `calcite-server` lints).
- `test` — runs `cargo test --workspace --lib --bins -- --skip _match_vanilla --skip _matches_vanilla` (including the bundled WASM fixture tests under `crates/server/src/plugin/tests.rs` and the Java Play packet codec/bridge unit tests under `crates/server/src/plugin/java_packets/` and `crates/server/src/game/plugin_packets/`), skipping integration/Java-parity harnesses that require a JVM vanilla server.
- `build` — builds `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-gnu` (`--features gui`) with separate caches for `.vanilla/` and Cargo `target/`, sets `MAGMA_BUILD` / `CALCITE_BUILD` to the commit SHA, and uploads `magma-plugin-linux-x86_64` and `magma-plugin-windows-x86_64` workflow artifacts.
- **Release** ([.github/workflows/release.yml](.github/workflows/release.yml)) — triggered on `v*` tags (or `workflow_dispatch`), builds optimized `--profile dist` binaries (`magma-plugin-linux-x86_64` and `magma-plugin-windows-x86_64.exe`) plus `SHA256SUMS.txt` and publishes a GitHub Release (automatically marked pre-release for tags containing `-`).

> [!NOTE]
> Optimized BOLT/zigbuild release artifacts (`tools/dist.sh`) are **not** produced by GitHub Actions because `tools/dist.sh` requires `perf` (`kernel.perf_event_paranoid <= 1`), BOLT, and `cargo-zigbuild`, which GitHub-hosted runners do not support.

## Contributing

Upstream Calcite does not accept pull requests. This fork exists independently to add and maintain the Pumpkin-compatible WASM plugin layer; issues and pull requests related to the fork's plugin host or CI may be submitted to this repository.

## License & Attribution

- Server code is licensed under the [GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0).
- Vendored WIT interface files are dual-licensed under `MIT OR Apache-2.0` from [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin):
  - **`v0.1` ([crates/server/wit/pumpkin/v0.1/](crates/server/wit/pumpkin/v0.1/)):** from commit `1fbe8ff3029e64564152a4c6390ad33199524c63` (see [v0.1 PROVENANCE.md](crates/server/wit/pumpkin/v0.1/PROVENANCE.md); kept frozen).
  - **`v0.2` ([crates/server/wit/pumpkin/v0.2/](crates/server/wit/pumpkin/v0.2/)):** from commit `87a544a5d4638bd959aede4e3bea71ac2b19e22f` (see [v0.2 PROVENANCE.md](crates/server/wit/pumpkin/v0.2/PROVENANCE.md)).
  No GPL-3.0 Pumpkin host code was copied into this repository.
- Third-party components and attributions are listed in [NOTICE](NOTICE).

This project is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.

## Upstream

This repository is forked from **Calcite** (written by Tinux). For information, documentation, benchmarks, downloads, and support for upstream vanilla Calcite (without the Magma WASM plugin host):

- [Website](https://calcite.commonpowered.com)
- [Downloads](https://calcite.commonpowered.com/downloads.html)
- [Documentation](https://calcite.commonpowered.com/docs.html)
- [Benchmarks](https://calcite.commonpowered.com/benchmarks.html)
- [Support](https://calcite.commonpowered.com/support.html)
- [Twitter / X (@tinuxcommit)](https://x.com/tinuxcommit)
