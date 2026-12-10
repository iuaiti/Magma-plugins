<p align="center">
  <img src=".github/logo.svg" width="96" height="96" alt="Calcite logo">
</p>

<h1 align="center">Magma-plugins (Calcite Fork)</h1>

<p align="center">
  <a href="https://github.com/iuaiti/Magma-plugins/actions/workflows/ci.yml">
    <img src="https://github.com/iuaiti/Magma-plugins/actions/workflows/ci.yml/badge.svg" alt="CI">
  </a>
</p>

**Magma-plugins** is a fork of [Calcite](#upstream) (a Minecraft: Java Edition server written from scratch in Rust, synced with upstream Calcite for **Minecraft 26.4**) that adds a synchronous WebAssembly plugin host implementing **Pumpkin's `pumpkin:plugin@0.1.0` WIT contract** (`v0.1`). Plugins run synchronously on Calcite's single-threaded tick loop using Wasmtime (`wasmtime` 51, component model, Cranelift, `unsafe_code = "forbid"`).

## Status & Scope

Phases **0–2** are implemented. **Phase 3 is not built.**

- **Phase 0 (Lifecycle & Loader):** Creates `plugins/` automatically if missing, scans `plugins/*.wasm` at startup, instantiates `pumpkin:plugin@0.1.0` components with synchronous WASI Preview 2 (`wasmtime-wasi` and `wasmtime-wasi-http` P2, preopening `plugins/<file-stem>/` read/write at guest path `"data"`), invokes `init-plugin` → `metadata` → `on-load` (with dynamic tick-event fallback for `handle-event` if an older `v0.1` plugin has drifted packet/event definitions), invokes `on-unload` on shutdown, and traps unknown imports cleanly instead of failing instantiation.
- **Phase 1 (Core Host APIs):** Implements `logging`, `server` (read-only queries, `op-manager` queries, chat broadcast, command execution), `text` components (NBT & JSON serialization, formatting, hover/click events, legacy `&`/`§` parsing), `scheduler` (delayed & repeating tick tasks), `ipc` (synchronous plugin-to-plugin messaging), and `server-tick-start-event` / `server-tick-end-event`.
- **Phase 2 (Dynamic Commands):** Refactors Calcite's startup-immutable `COMMANDS` registry into mutable `Shared.commands`, adds the built-in `/plugin` (alias `/plugins`) command to inspect active plugins, supports runtime plugin command & argument registration via Brigadier, tab completion via `handle-command-suggestion`, command execution via `handle-command`, and re-sends updated command trees to connected players.

> [!WARNING]
> **What traps at runtime:** World manipulation (`world`), entity manipulation (`entity`), inventory/item manipulation (`inventory`, `item-stack`), `block-entity`, player mutation (teleporting, kicking, health, inventory), GUIs, scoreboards, boss bars, forms/dialogs, custom recipes/advancements/enchantments, i18n, and gameplay events beyond tick start/end are **not implemented** and will trap if invoked. Hot reload, plugin signing/marketplace verification, native `cdylib` plugins, and WIT `v0.2` are also out of scope.

### Implemented vs. Trapped Interfaces (`pumpkin:plugin@0.1.0`)

Derived directly from `crates/server/src/plugin/` ([details in `plugins/README.md`](plugins/README.md)):

| WIT Interface | Status | Supported Operations | Traps / Unsupported |
|---|---|---|---|
| `logging` | Live | `log`, `log-tracing` | — |
| `context` | Live (partial events) | `register-command`, `register-permission`, `get-data-folder` (`"data"`), `get-server`, `get-marketplace-metadata` (`none`), `register-event` (`server-tick-start-event`, `server-tick-end-event`, with dynamic fallback for older `v0.1` `handle-event` ABIs) | Other event types warn and are ignored |
| `text` | Live | Plain/translatable/keybind/selector components, legacy & JSON parsing/serialization, named/RGB colors, styles, click/hover events, NBT encoding | `rainbow` is a no-op |
| `scheduler` | Live | `schedule-delayed-task`, `schedule-repeating-task`, `cancel-task` | — |
| `server` | Partial | `get-sys-info`, `get-difficulty`, `get-player-count`, `get-mspt`, `get-tps`, `get-all-players`, `get-player-by-name`, `get-player-by-uuid`, `execute-command`, `broadcast`, `get-max-players`, `is-hardcore`, `is-online-mode`, `get-motd`, `has-whitelist`, `get-allow-nether`, `get-allow-end`, `get-view-distance`, `get-simulation-distance`, `get-default-gamemode`, `get-op-manager` (read-only queries) | World getters/create/unload/`save-all`, `ban-manager`, `whitelist-manager`, `op-player`, `deop-player`, `delete-message-*`, tab header/footer, server links, recipe/advancement/enchantment/datapack managers |
| `command` | Live | Command & node builders, `consumed-args.get-value`, `command-sender` info/replies, `handle-command`, `handle-command-suggestion` | `command-sender.world` returns `none`, `require-with-handler-id` is a no-op |
| `player` | Partial | `get-id`, `get-name`, `get-permission-level`, `get-display-name`, `send-system-message` | All mutation, movement, inventory, kick/ban, packet, `java-player`, and `bedrock-player` methods |
| `ipc` | Live | `send-ipc-message` synchronous dispatch to a loaded target plugin's `handle-ipc-message` export | Returns `err` if target is absent/unloaded; rejects reentrant calls/cycles |
| Remaining 24 WIT interfaces | Traps | None (types stubbed where needed for component instantiation) | `world`, `entity`, `inventory`, `block-entity`, `gui`, `scoreboard`, `boss-bar`, `forms`, `java-dialogs`, `status-effect`, `attributes`, `advancement`, `recipe`, `datapack`, `enchantments`, `damage-types`, `screens`, `statistics`, `display`, `game-rules`, `game-events`, `potions`, `entity-statuses`, `i18n` |
| WASI Preview 2 (`wasi:*@0.2.x`) | Live (`wasmtime-wasi` + `wasmtime-wasi-http` P2) | `filesystem` (`preopens`/`types` sandboxed to `"data"` -> `plugins/<file-stem>/`), `io`, `clocks`, `random`, `cli` (inherited stdout/stderr; env forwarding gated by `sys.env` / `sys.env.<KEY>`), `wasi:http` (gated by `http.outbound`/`network.outbound`), permission-gated `wasi:sockets`; semver preserved across `wasi:*@0.2.x` (`0.2.9`–`0.2.12`) | `wasi:sockets` (`network.dns`, `network.tcp*`, `network.udp*`, `network.loopback`, `network.outbound`), `wasi:http`, and env vars deny by default unless permitted |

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
3. Start the server (`./calcite-server nogui`) and run `/plugin` (or `/plugins`) to verify the plugin is active. See [plugins/README.md](plugins/README.md) for directory layout and interface details.

## Building from Source

Building requires a recent stable Rust toolchain (`edition = "2024"`, and `wasmtime` 51 requires Rust >= 1.97), `curl`, `jq`, `unzip`, and an internet connection. `tools/vanilla.sh` downloads and extracts the pinned Mojang vanilla server jar into `.vanilla/` (required at build time by `crates/data/build/main.rs`).

On Linux (verified on GitHub Actions `ubuntu-latest`):

```sh
tools/vanilla.sh
cargo build --release -p calcite-server
```

The server binary is written to `target/release/calcite-server` (add `--features gui` for the GUI window). Run `./calcite-server nogui`; it creates `plugins/` automatically if missing and loads any `plugins/*.wasm` components.

On Windows, run the commands below in **Git Bash** with Rust's GNU toolchain and [MinGW-w64](https://github.com/niXman/mingw-builds-binaries/releases) (`win32` thread model) on your `PATH`. MSVC cannot compile one of the C dependencies (`core-math`). Verified on GitHub Actions `windows-latest`:

```sh
rustup toolchain install stable-x86_64-pc-windows-gnu
tools/vanilla.sh
cargo +stable-x86_64-pc-windows-gnu build --release -p calcite-server --features gui
```

## CI & Artifacts

The workflow in [.github/workflows/ci.yml](.github/workflows/ci.yml) runs on pushes to `main`/`master`, pull requests, and manual `workflow_dispatch`:

- `fmt` — runs `rustfmt --edition 2024 --check` on the fork's plugin host and bridge modules.
- `clippy` — runs `cargo clippy --no-deps -p calcite-server --all-targets -- -D warnings` (enforcing `#[deny(clippy::all)]` on the fork's plugin modules while allowing pre-existing upstream `calcite-server` lints).
- `test` — runs `cargo test --workspace --lib --bins -- --skip _match_vanilla --skip _matches_vanilla` (including the bundled WASM fixture tests under `crates/server/src/plugin/tests.rs`), skipping integration/Java-parity harnesses that require a JVM vanilla server.
- `build` — builds `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-gnu` (`--features gui`) with separate caches for `.vanilla/` and Cargo `target/`, sets `CALCITE_BUILD` to the commit SHA, and uploads `calcite-server-linux-x86_64` and `calcite-server-windows-x86_64` workflow artifacts.

> [!NOTE]
> Optimized BOLT/zigbuild release artifacts (`tools/dist.sh`) are **not** produced by GitHub Actions because `tools/dist.sh` requires `perf` (`kernel.perf_event_paranoid <= 1`), BOLT, and `cargo-zigbuild`, which GitHub-hosted runners do not support.

## Contributing

Upstream Calcite does not accept pull requests. This fork exists independently to add and maintain the Pumpkin-compatible WASM plugin layer; issues and pull requests related to the fork's plugin host or CI may be submitted to this repository.

## License & Attribution

- Server code is licensed under the [GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0).
- Vendored WIT interface files in [crates/server/wit/pumpkin/v0.1/](crates/server/wit/pumpkin/v0.1/) are dual-licensed under `MIT OR Apache-2.0` from [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin) (`crates/pumpkin-plugin-wit/v0.1/` at commit `1fbe8ff3029e64564152a4c6390ad33199524c63`; see [PROVENANCE.md](crates/server/wit/pumpkin/v0.1/PROVENANCE.md)). No GPL-3.0 Pumpkin host code was copied into this repository.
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
