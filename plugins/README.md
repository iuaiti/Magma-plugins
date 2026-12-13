# Plugins Directory

Place compiled WebAssembly plugin components (`*.wasm`) built against Pumpkin's synchronous **v0.1** WIT contract (`pumpkin:plugin@0.1.0`) directly inside `plugins/`.

## Directory Layout

```text
plugins/
├── .compat/
│   └── pumpkin.toml      # Auto-generated read-only compat config (secrets redacted; preopened at ".")
├── my_plugin.wasm        # Loaded alphabetically before the first server tick
└── my_plugin/            # Host data folder preopened read/write at guest path "data"
```

- **Discovery:** At startup (`Game::load_plugins`), the server creates `plugins/` if missing, then scans `plugins/*.wasm` synchronously in sorted path order.
- **Lifecycle:** Each component is instantiated via Wasmtime (synchronous component model, Cranelift) and called in order: `init-plugin()` → `metadata::get-metadata()` → `on-load(context)`. On shutdown, `on-unload(context)` is called for every loaded plugin.
- **Data folder & compat `pumpkin.toml`:** `context.get-data-folder()` returns `"data"`, preopened read/write via WASI Preview 2 to `plugins/<file-stem>/` on the host (auto-created on load). `plugins/.compat/` (an auto-generated `pumpkin.toml` synced from `server.properties`, with RCON/management/Velocity secrets redacted) is preopened read-only at guest path `"."`, so plugins reading `pumpkin.toml` never see the server root or secrets.
- **Active plugin list:** Run `/plugin` (or `/plugins`) from console, RCON, or chat to list active plugins with version, description, and authors (trapped/disabled plugins are excluded).
- **Event dispatch:** `PluginHost` runs exports synchronously on a dedicated `"Plugin worker"` thread while `Game` services live `HostQuery` callbacks on the server thread. `register-event` accepts 29 event types (including bidirectional `player-custom-payload`, `packet-received`, and `packet-sent`); other types are warned about and ignored (they are not traps).

## Implemented vs. Trapped WIT Interfaces (`pumpkin:plugin@0.1.0`)

WIT sources live in [crates/server/wit/pumpkin/v0.1/](../crates/server/wit/pumpkin/v0.1/). The linker is built in `load_bytes_with_options` ([crates/server/src/plugin/mod.rs](../crates/server/src/plugin/mod.rs)); anything the host does not register is bound as a **trap** by `define_unknown_imports_as_traps_preserving_wasi` ([bindings.rs](../crates/server/src/plugin/bindings.rs)).

The table below covers **every interface imported by `plugin.wit`** (32 rows).

| Interface | Status | Notes |
|---|---|---|
| `logging` | implemented | `log`, `log-tracing` (structured `tracing_serde_structured` postcard decoding; `TRACE`/`DEBUG` gated on `MAGMA_PLUGIN_DEBUG` / `CALCITE_PLUGIN_DEBUG`) forward to server logs with `[plugin:<name>]` prefix. |
| `context` | implemented | `register-command`, `register-permission`, `get-data-folder`, `get-server`, `get-marketplace-metadata` (always `none`), `register-event` (priority-sorted, blocking write-back) for 29 events (`packet-received`, `packet-sent`, bidirectional `player-custom-payload`). |
| `text` | implemented | Builders, JSON/legacy conversion, colors, gradient, decorations, click/hover events. `rainbow` is a documented no-op. |
| `scheduler` | implemented | `schedule-delayed-task`, `schedule-repeating-task`, `cancel-task`, drained via the main tick queue. |
| `command` | implemented | Dynamic Brigadier registration, `handle-command`, `handle-command-suggestion`, `consumed-args.get-value`, sender queries/replies/permission checks. `get-locale` returns `en-us`; `require-with-handler-id` is a no-op. |
| `block-entity` | implemented | All 24 block-entity traits incl. container, furnace, sign, command-block, jukebox, mob-spawner, map, banner, beacon, beehive, bell, brewing-stand, chiseled-bookshelf, comparator, crafter, creaking-heart, end-gateway, ender-chest, hopper, jigsaw, lectern, piston, sculk-shrieker, skull, structure-block. |
| `display` | implemented | `display-entity`, `block-display-entity`, `item-display-entity`, `text-display-entity`, `interaction-entity` (transforms, billboard, interpolation, text/block/item payloads). |
| `boss-bar` | implemented | Create/update/remove, title, health, color, division, darken-sky, dragon-bar, fog, viewer add/remove/list. |
| `inventory` | implemented | `inventory` + `player-inventory`: size, item get/set/remove/clear, bulk get/set, count, contains, hands, hotbar slot, armor, offhand, plus block-entity container inventories. |
| `gui` | implemented | All 25 `screens` types, slot/metadata access, `allow-grab-items` / `allow-put-items` enforcement (incl. shift-click, swaps, throw, drag). |
| `ipc` | implemented | `send-ipc-message` dispatches synchronously to a loaded target's `handle-ipc-message`; errors when the recipient is absent and rejects reentrant cycles. |
| `server` | partial | **Live:** sys-info, difficulty, player/world lookups, `save-all`, `execute-command`, `broadcast`, tab-list header/footer, server links, max players, hardcore, online-mode, MOTD, whitelist flag, allow-nether/end, view/simulation distance, default gamemode, op/ban/whitelist managers (read/write).<br>**Traps (11):** `create-world`, `unload-world`, `delete-message-by-signature`, `delete-message-by-id`, `get-recipe-manager`, `get-advancement`, `get-all-advancement-ids`, `get-enchantment-manager`, `get-enchantment`, `get-all-enchantment-ids`, `get-datapack-manager`. |
| `world` | partial | **Live:** static block/state catalog, block & state get/set, time, world age, dimension, spawn, heights, weather, system messages, sky/block light reads, biome, entities (`spawn-entity`, `get-entities`), ray tracing, block-entity type + NBT, save, custom data, game rules, scoreboard, sounds, particles, explosions, lightning, world-border, entity/living-entity/mob read & write APIs (attributes, built-in AI goals, navigation, equipment, mob data).<br>**Traps (33):** `get-chunk`, `set-sky-light`, `set-block-light`, `set-chunk-generator`, all 17 `chunk.*` methods, all 11 `chunk-buffer.*` methods, `mob.add-custom-ai-goal`. |
| `player` | partial | **Live:** identity, position/rotation, world, gamemode, permissions, names, tab list, titles/actionbar, messages, teleport/respawn, kick/ban, health/food/XP, abilities, status effects, visibility, `as-entity`, camera (`set-camera*`, `reset-camera`, `get-camera-entity-id`), `open-book`, `open-sign-editor`, `set/is-movement-locked`, `transfer`, cooldowns & item cooldowns, skin & skin parts, `ray-trace*`, `get-target-*`, `launch-projectile`, per-player time/weather, compass/respawn location, resource packs, sounds/particles, game events, entity status, `java-player` settings/brand/kick/scoreboard/custom payload/`get-server-address`/`send-packet` (all 138 frozen Play cases; see packet semantics below), inventory/ender chest/item-in-hand, `open-gui`.<br>**Traps:** 16 `player.*` (`statistics`, advancement calls, `delete-message-*`), `java-player.show-dialog` / `clear-dialog`, all 12 `bedrock-player.*`. Non-Play/`unknown` `send-packet` calls return explicit host errors. `as-bedrock` always returns `none`. |
| `scoreboard` | partial | **Live:** `scoreboard` (objectives, criteria, render types, number formats, display slots, scores, teams/settings).<br>**Traps (9):** all `bedrock-scoreboard.*` methods. |
| `i18n` | traps | `translate` and `load-translations` are not registered. |
| `recipe` | traps | `recipe-manager` resource is pre-registered for clean instantiation; all 3 methods trap. |
| `datapack` | traps | `datapack-manager` resource is pre-registered; all 9 methods trap. |
| `enchantments` | traps | `enchantment-manager` resource is pre-registered; all 4 methods trap. |
| `entity` | traps (type-only) | Pure `use` re-export of `world` resources; declares no methods, so nothing can trap. Use `world`'s entity APIs. |
| `forms` | traps (type-only) | Types only (`form`, `simple-form`, `modal-form`, `custom-form`). Reached via `player.open-form` / `bedrock-player.open-form`, which trap. |
| `java-dialogs` | traps (type-only) | Types only. Reached via `java-player.show-dialog` / `clear-dialog`, which trap. |
| `status-effect` | traps (type-only) | Enum/types only; effect application lives in `player`. |
| `attributes` | traps (type-only) | Types only; attribute access lives in `world`'s living-entity and in `item-stack`. |
| `advancement` | traps (type-only) | Types only. Reached via `server.get-advancement*` and `player.*advancement*`, which trap. |
| `damage-types` | traps (type-only) | Enum/types only. |
| `screens` | traps (type-only) | Enum/types only; consumed by `gui` and `player`. |
| `statistics` | traps (type-only) | Enum/types only. Reached via `player.*statistic*`, which trap. |
| `game-rules` | traps (type-only) | Enum/types only; consumed by `world.get-game-rule` / `set-game-rule`, which are live. |
| `game-events` | traps (type-only) | Enum/types only. |
| `potions` | traps (type-only) | Enum/types only. |
| `entity-statuses` | traps (type-only) | Enum/types only; consumed by `player.send-entity-status`, which is live. |

`item-stack` and `uuid` are registered by the host but are **not** imported by `plugin.wit`; they are reachable only through other interfaces' types. They are fully implemented.

WASI Preview 2 (`wasi:*@0.2.x`) is fully live via `wasmtime_wasi::p2::add_to_linker_sync` and `wasmtime_wasi_http::p2::add_only_http_to_linker_sync`: filesystem (sandboxed `"data"` read/write, `"."` read-only compat), io, clocks, random, cli (env forwarding gated by `sys.env`), and permission-gated `http`/`sockets` (denied by default). Trap registration explicitly skips all `wasi:*@0.2.*` imports so semver resolution of `@0.2.9`, `@0.2.10`, `@0.2.12`, etc. binds cleanly.

## Java packets v0.1 Play support

The frozen contract is unchanged. Coverage counts refer to variant cases, not the standalone records that lack a variant arm:

| Variant | Play cases | Non-Play cases | `unknown` | Total |
|---|---:|---:|---:|---:|
| `serverbound-packet` | 68 | 16 | 1 | 85 |
| `clientbound-packet` | 138 | 26 (20 configuration, 4 login, 2 status) | 1 | 165 |

- `java-player.send-packet` encodes Play cases to the native 26.4 protocol. Non-Play and `unknown` values produce a clear host error: an active Play connection cannot send a login, status, or configuration packet. Invalid or unrepresentable field values also produce an error, never a silent drop.
- `packet-received` captures the original unframed bytes only while a receive listener is registered; `raw-payload` excludes the packet-ID VarInt. Native decoding discards some fields, so captured bytes—not a lossy reconstruction—are used. Packets already queued before subscription may have no capture. No receive-buffer clone or outgoing Java packet decode occurs without the corresponding listener.
- `packet-sent` intercepts outgoing bodies at the connection boundary before compression/encryption, including shared packets and sends outside a tick. Handler-generated sends bypass only packet-sent interception, for every target player, to prevent recursive events.
- Write-back priority is cancellation, then a changed typed packet, then changed raw payload/packet ID, otherwise the original bytes. Invalid incoming raw mutations are logged and dropped; unknown/unrepresentable outgoing packets remain available to raw handlers and pass unchanged unless explicitly modified/cancelled. The dedicated `player-custom-payload` event remains bidirectional, including `minecraft:brand` and `voicechat:*`.
- Dynamic event and send-packet imports match guest packet variant/record names instead of discriminant or field positions. An older guest lacking a case or with incompatible packet fields receives `unknown` while retaining packet ID, raw payload and cancellation. An unchanged `unknown` result does not erase the host typed value.

### Frozen field representation and 26.4 differences

Text components, number formats and inline dialogs use SNBT; JSON text components are accepted where valid SNBT. Item strings use native ItemStack SNBT (`{id,count,components}`; `{}` is empty). Velocity strings are JSON `[x,y,z]`. Structured opaque fields use JSON or `wire:<hex>` at validated field boundaries; see the codec helpers for individual records.

Not every native 26.4 value can fit the frozen v0.1 fields. Such packets decode to `unknown` and preserve their original raw bytes rather than discarding fields. Encoding uses documented 26.4 defaults only where the frozen schema omits a field, otherwise rejects incompatible values. Serverbound teleport acknowledgement and punch have no corresponding frozen variant arm (standalone records do not add arms); raw event handlers can still inspect them. Duplicate frozen packet aliases share native wire IDs and decode to a canonical case.

## What a Trap Looks Like at Runtime

A trapped method is linked and instantiable — the plugin loads normally — but the moment the guest calls it, the host function returns an error and Wasmtime raises a trap. The guest sees the import failure as a trap inside the calling function, and the host logs it, e.g.:

```text
unsupported in Magma Plugin: player.get-statistic
unsupported in Magma Plugin (Phase 3): chunk-buffer.fill-layer
unknown import: `pumpkin:plugin/recipe@0.1.0#register-shaped` has not been defined
```

Two distinct outcomes follow, and the difference matters when you write a plugin:

- **A trap inside a command handler or suggestion handler does not unload the plugin.** The host logs `command <id> trapped`, then re-instantiates the component from its cached `InstancePre`, re-runs `init-plugin` / `metadata` / `on-load`, and re-registers the plugin's commands and events. Guest state in linear memory is lost by that restart, so treat a trap as "my plugin restarted", not "my plugin is fine".
- **A trap inside an event handler or a scheduled task disables the plugin** for the rest of the session: it is marked unloaded, removed from the IPC router, and its handlers and tasks are dropped. `/plugin` no longer lists it.

Probe a risky method from a command you can run manually rather than from `on-load` or an event handler: a trap during `on-load` fails the whole load, and a trap in an event handler takes the plugin down.
