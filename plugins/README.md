# Plugins Directory

Place compiled WebAssembly plugin components (`*.wasm`) built against Pumpkin's synchronous **v0.1** WIT contract (`pumpkin:plugin@0.1.0`) directly inside `plugins/`.

## Directory Layout

```text
plugins/
├── my_plugin.wasm        # Loaded alphabetically before the first server tick
└── my_plugin/            # Plugin data folder path returned by context.get-data-folder()
```

- **Discovery:** At startup (`Game::load_plugins`), the server automatically creates `plugins/` if it does not exist yet, then scans `plugins/*.wasm` synchronously in sorted path order.
- **Lifecycle:** Each component is instantiated via Wasmtime (synchronous component model, Cranelift) and called in order: `init-plugin()` → `metadata::get-metadata()` → `on-load(context)`. On shutdown (`Game::stop` / crash stop), `on-unload(context)` is called for every loaded plugin.
- **Data folder:** `context.get-data-folder()` returns `plugins/<file-stem>/`.
- **Active plugin list:** Run `/plugin` (or `/plugins`) from the console, RCON, or in-game chat to view active plugins along with their version, description, and authors (trapped/disabled plugins are excluded).

## Implemented vs. Trapped WIT Interfaces (`pumpkin:plugin@0.1.0`)

The full v0.1 WIT definitions live in [crates/server/wit/pumpkin/v0.1/](../crates/server/wit/pumpkin/v0.1/). Interfaces not implemented yet instantiate cleanly and **trap at runtime** (`Linker::define_unknown_imports_as_traps` or explicit `unsupported` trap errors) only if called.

| Interface | Status | Behavior in Magma-plugins |
|---|---|---|
| `logging` | Live | `log`, `log-tracing` forward to server logs with `[plugin:<name>]` prefix. |
| `context` | Live (partial events) | `register-command`, `register-permission`, `get-data-folder`, `get-server`, `get-marketplace-metadata` (`none`). `register-event` dispatches `server-tick-start-event` and `server-tick-end-event`; other event types warn and ignore. |
| `text` | Live | `text`, `translate`, `translate-cross`, `entity-names`, `keybind`, `custom`, `from-legacy-string`, `from-legacy-string-with-code`, `from-json`, `to-json`, `add-child`, `add-text`, `get-text`, `encode`, `to-pretty-console`, `color-named`, `color-rgb`, `gradient-named` / `gradient` (first stop color), `bold`, `italic`, `underlined`, `strikethrough`, `obfuscated`, `insertion`, `font`, `shadow-color`, click events, hover events (`rainbow` is a no-op). |
| `scheduler` | Live | `schedule-delayed-task`, `schedule-repeating-task`, `cancel-task`, drained via the main server tick queue (`between_ticks`). |
| `server` | Partial (read-only + chat/cmd) | **Live:** `get-sys-info` (`total-memory` requires `--features gui`), `get-difficulty`, `get-player-count`, `get-mspt`, `get-tps`, `get-all-players`, `get-player-by-name`, `get-player-by-uuid`, `execute-command`, `broadcast`, `get-max-players`, `is-hardcore`, `is-online-mode`, `get-motd`, `has-whitelist`, `get-allow-nether`, `get-allow-end`, `get-view-distance`, `get-simulation-distance`, `get-default-gamemode`, `get-op-manager` (read-only: `is-op`, `get-op`, `get-permission-level`, `list-ops`).<br>**Explicit trap:** world queries/management (`get-all-worlds`, `get-world-by-name`, `has-world`, `create-world`, `unload-world`, `save-all`, `get-players-in-world`, `get-player-count-in-world`), `ban-manager`, `whitelist-manager`, `op-player`/`deop-player`, `delete-message-*`, `broadcast-tab-list-header-footer`, `set-server-links`, `get-recipe-manager`, `get-advancement*`, `get-enchantment*`, `get-datapack-manager`. |
| `command` | Live | Dynamic Brigadier registration (`command`, `command-node`), `handle-command` execution, `handle-command-suggestion` tab completion, `consumed-args.get-value`, `command-sender` queries and replies (`send-message`, `send-system-message`, `send-error`), and automatic client command tree refresh (`world` returns `none`, `get-locale` returns `en-us`, `require-with-handler-id` is a no-op). |
| `player` | Partial (read-only + chat) | **Live:** `player.get-id`, `player.get-name`, `player.get-permission-level`, `player.get-display-name`, `player.send-system-message`.<br>**Traps:** all mutation, movement, inventory, kick/ban, packet, `java-player`, and `bedrock-player` methods. |
| `gui`, `scoreboard`, `i18n`, `world`, `entity`, `boss-bar`, `forms`, `java-dialogs`, `status-effect`, `block-entity`, `ipc`, `attributes`, `advancement`, `recipe`, `inventory`, `datapack`, `enchantments`, `damage-types`, `screens`, `statistics`, `display`, `game-rules`, `game-events`, `potions`, `entity-statuses` | Traps | Unimplemented (Phase 3 / out of scope). Unknown imports trap at the call site without preventing plugin instantiation. |
| Minimal WASI P2 | Shimmed | `wasi:random/insecure-seed@0.2.*`, `wasi:random/random@0.2.*`, and `wasi:cli/environment@0.2.*` are provided for `wasm32-wasip2` components; unimplemented WASI interfaces trap if called. |
