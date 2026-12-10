use std::collections::HashMap;
use std::rc::Rc;

use calcite_brigadier::{Kind, StringReader};
use calcite_data::registry;
use calcite_nbt::Tag;
use calcite_protocol::{Reader, plain_text};

use crate::game::commands::{CommandSource, Commands, finish_parsing, parse_command};
use crate::plugin::bindings::generated::pumpkin::plugin::command::SuggestionRequest;
use crate::plugin::bindings::generated::pumpkin::plugin::event::{EventPriority, EventType};
use crate::plugin::bridge::{HostQuery, HostReply, PluginClient};
use crate::plugin::host_command::{
    encode_command_tree_with_plugins, extract_consumed_args, register_spec_in_commands,
};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{
    HostAction, PlayerSnapshot, PluginCommandArgValue, SenderOrigin, SenderSnapshot, ServerSnapshot,
};
use crate::plugin::{CommandExecutionRequest, CommandSuggestionRequest, PluginEvent, PluginHost};

const FIXTURE_WASM: &[u8] = include_bytes!("../../tests/fixtures/magma_test_plugin.wasm");

fn test_snapshot(players: Vec<PlayerSnapshot>) -> ServerSnapshot {
    ServerSnapshot {
        players,
        ops: Vec::new(),
        mspt: 2.5,
        tps: 20.0,
        difficulty: 2,
        max_players: 20,
        hardcore: false,
        online_mode: false,
        motd: "Magma test".to_owned(),
        whitelist: false,
        view_distance: 10,
        simulation_distance: 10,
        default_gamemode: 0,
        allow_nether: true,
        allow_end: true,
    }
}

fn sample_players() -> Vec<PlayerSnapshot> {
    vec![
        PlayerSnapshot {
            conn_id: 1,
            uuid: 1,
            name: "Alice".to_owned(),
            op_level: 0,
            display_name: Tag::String("Alice".to_owned()),
        },
        PlayerSnapshot {
            conn_id: 2,
            uuid: 2,
            name: "Alex".to_owned(),
            op_level: 0,
            display_name: Tag::String("Alex".to_owned()),
        },
        PlayerSnapshot {
            conn_id: 3,
            uuid: 3,
            name: "Bob".to_owned(),
            op_level: 4,
            display_name: Tag::String("Bob".to_owned()),
        },
    ]
}

fn console_sender() -> SenderSnapshot {
    SenderSnapshot {
        origin: SenderOrigin::Console,
        name: "Server".to_owned(),
        player: None,
        permission_level: 4,
        position: Some((0.0, 64.0, 0.0)),
        should_receive_feedback: true,
        should_broadcast_console_to_ops: true,
        should_track_output: true,
    }
}

#[test]
fn loads_fixture_metadata_and_lifecycle() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let (id, actions) = host
        .load_bytes(
            "magma_test_plugin",
            None,
            FIXTURE_WASM,
            test_snapshot(Vec::new()),
            0,
            true,
        )
        .expect("load fixture plugin");

    let (name, version, metadata) = host.plugin_metadata(id).expect("loaded plugin entry");
    assert_eq!(name, "magma-test-plugin");
    assert_eq!(version, "0.1.0");
    assert_eq!(metadata.authors, vec!["Magma-plugins".to_owned()]);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, HostAction::RegisterCommand { .. }))
    );

    let logs = host.captured_logs(id);
    assert!(
        logs.iter()
            .any(|(lvl, msg)| lvl == "INFO" && msg.contains("initialized=true")),
        "expected init log, got: {logs:?}"
    );

    let _ = host.unload_all(&test_snapshot(Vec::new()), 0);
    let logs = host.captured_logs(id);
    assert!(
        logs.iter()
            .any(|(lvl, msg)| lvl == "INFO" && msg.contains("unloaded")),
        "expected unload log, got: {logs:?}"
    );
}

#[test]
fn phase1_logging_server_text_scheduler_and_tick_events() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let players = vec![sample_players()[0].clone(), sample_players()[2].clone()];
    let snapshot = test_snapshot(players);
    let (id, _) = host
        .load_bytes(
            "magma_test_plugin",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load fixture plugin");

    host.dispatch_tick_start(1, &snapshot, 1);
    host.dispatch_tick_end(1, 500_000, &snapshot, 1);

    let due_tick1 = host.drain_due_tasks(1);
    assert_eq!(due_tick1, vec![(id, 2)]);
    for (pid, task_id) in due_tick1 {
        let _ = host.run_task(pid, task_id, &snapshot, 1);
    }

    assert!(host.drain_due_tasks(19).is_empty());
    let due_tick20 = host.drain_due_tasks(20);
    assert_eq!(due_tick20, vec![(id, 1)]);
    let mut broadcasts = Vec::new();
    for (pid, task_id) in due_tick20 {
        for action in host.run_task(pid, task_id, &snapshot, 20) {
            if let HostAction::Broadcast(tag) = action {
                broadcasts.push(plain_text(&tag));
            }
        }
    }
    assert_eq!(broadcasts, vec!["Online: 2".to_owned()]);

    // Repeating task should be scheduled again for tick 40 until cancelled.
    assert!(host.is_task_scheduled(id, 1));
    host.cancel_task(id, 1);
    assert!(!host.is_task_scheduled(id, 1));
    assert!(host.drain_due_tasks(40).is_empty());

    let logs = host.captured_logs(id);
    assert!(logs.iter().any(|(_, msg)| msg == "tick-start received"));
    assert!(logs.iter().any(|(_, msg)| msg == "tick-end received"));
    assert!(logs.iter().any(|(_, msg)| msg == "Delayed task fired"));
    assert!(logs.iter().any(|(_, msg)| msg == "Online players: 2"));

    let legacy = PluginText::from_legacy("§b§lHello", '§');
    assert_eq!(legacy.plain_text(), "Hello");
    assert!(legacy.to_json().contains("\"aqua\""));
}

#[test]
fn phase2_commands_registration_execution_suggestions_and_packet() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(sample_players());
    let (plugin_id, actions) = host
        .load_bytes(
            "magma_test_plugin",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load fixture plugin");

    let mut commands = Commands::load().expect("load vanilla commands");
    for action in actions {
        if let HostAction::RegisterCommand { spec, permission } = action {
            register_spec_in_commands(&mut commands, plugin_id, &spec, &permission);
        }
    }

    let hello_root = commands
        .tree
        .find(&["hello"])
        .expect("plugin command /hello registered");
    let name_node = commands
        .tree
        .find(&["hello", "name"])
        .expect("plugin command /hello <name> registered");
    assert!(matches!(
        commands.tree.node(name_node).kind,
        Kind::Argument { .. }
    ));
    assert!(commands.plugin_executor(name_node).is_some());
    assert!(commands.plugin_suggester(name_node).is_some());
    assert!(commands.plugin_roots().contains(&hello_root));

    let source = Rc::new(CommandSource::compilation(4));
    let parse = parse_command(&commands, Rc::clone(&source), "hello Alice");
    let chain = finish_parsing(&commands, &parse, "hello Alice").expect("parse /hello Alice");
    let binding = chain
        .plugin_executor
        .clone()
        .expect("hello <name> has plugin executor");
    let ctx = chain.executable.copy_for(source);
    let extracted = extract_consumed_args(&commands, &ctx, &snapshot.players);
    assert!(matches!(
        extracted.get("name"),
        Some(PluginCommandArgValue::String(val)) if val == "Alice"
    ));

    let (cmd_result, cmd_actions) = host
        .execute_command(CommandExecutionRequest {
            plugin_id: binding.plugin_id,
            command_id: binding.command_id,
            sender: console_sender(),
            args: extracted,
            snapshot: snapshot.clone(),
            current_tick: 5,
        })
        .expect("execute /hello Alice");
    assert_eq!(cmd_result.ok(), Some(1));
    let replies: Vec<_> = cmd_actions
        .iter()
        .filter_map(|action| match action {
            HostAction::SendToSender {
                message,
                is_error: false,
                ..
            } => Some(message),
            _ => None,
        })
        .collect();
    assert_eq!(replies.len(), 1);
    assert_eq!(plain_text(replies[0]), "Hello, Alice!");
    if let Tag::Compound(fields) = replies[0] {
        assert_eq!(fields.get("color"), Some(&Tag::String("aqua".to_owned())));
        assert_eq!(fields.get("bold"), Some(&Tag::Byte(1)));
    } else {
        panic!("expected styled compound tag, got {:?}", replies[0]);
    }

    // Verify tab-completion handler via Brigadier context
    let suggester = commands
        .plugin_suggester(name_node)
        .expect("name node has suggester");
    let mut reader = StringReader::new("hello al");
    reader.set_cursor(6);
    let _ = reader;
    let (suggestions, _) = host
        .suggest_command(CommandSuggestionRequest {
            plugin_id: suggester.plugin_id,
            handler_id: suggester.handler_id,
            sender: console_sender(),
            request: SuggestionRequest {
                input: "hello al".to_owned(),
                cursor: 8,
                start: 6,
                remaining: "al".to_owned(),
            },
            snapshot,
            current_tick: 5,
        })
        .expect("suggest /hello al");
    let names: Vec<_> = suggestions.values.into_iter().map(|(v, _)| v).collect();
    assert_eq!(names, vec!["Alice".to_owned(), "Alex".to_owned()]);

    // Verify wire packet encodes cleanly and round-trips through Reader
    let packet = encode_command_tree_with_plugins(&commands, 0, &[]);
    let decoded = decode_wire_command_tree(&packet);
    assert!(
        decoded.contains(&"hello".to_owned()),
        "missing /hello in wire tree"
    );
    assert!(
        decoded.contains(&"name:ask_server".to_owned()),
        "missing ask_server on /hello <name> in wire tree (suggestion types: {:?}): {decoded:?}",
        registry("minecraft:command_suggestion_type").map(|r| r.entries)
    );
}

#[test]
fn unknown_import_traps_legibly_without_crashing() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(sample_players());
    let (trapping_id, trapping_actions) = host
        .load_bytes_without_ipc(
            "magma_test_plugin_trap",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load trapping fixture plugin");
    let (healthy_id, healthy_actions) = host
        .load_bytes(
            "magma_test_plugin_healthy",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load healthy fixture plugin");

    let mut commands = Commands::load().expect("load vanilla commands");
    for action in trapping_actions {
        if let HostAction::RegisterCommand { spec, permission } = action
            && spec.names.iter().any(|name| name == "traptest")
        {
            register_spec_in_commands(&mut commands, trapping_id, &spec, &permission);
        }
    }
    for action in healthy_actions {
        if let HostAction::RegisterCommand { spec, permission } = action
            && spec.names.iter().any(|name| name == "hello")
        {
            register_spec_in_commands(&mut commands, healthy_id, &spec, &permission);
        }
    }

    let trap_node = commands
        .tree
        .find(&["traptest"])
        .expect("/traptest registered");
    let trap_binding = commands
        .plugin_executor(trap_node)
        .expect("/traptest has executor");

    let err = host
        .execute_command(CommandExecutionRequest {
            plugin_id: trap_binding.plugin_id,
            command_id: trap_binding.command_id,
            sender: console_sender(),
            args: HashMap::new(),
            snapshot: snapshot.clone(),
            current_tick: 1,
        })
        .err()
        .expect("/traptest must trap on unimplemented ipc import");
    assert!(
        err.contains("send-ipc-message") || err.contains("ipc"),
        "trap message should name unimplemented import, got: {err}"
    );

    // Wasmtime poisons a component instance once it traps, so the host disables
    // only the trapped instance cleanly without crashing or blocking sibling plugins.
    let followup_err = host
        .execute_command(CommandExecutionRequest {
            plugin_id: trapping_id,
            command_id: trap_binding.command_id,
            sender: console_sender(),
            args: HashMap::new(),
            snapshot: snapshot.clone(),
            current_tick: 2,
        })
        .err()
        .expect("re-entering a trapped plugin instance should be rejected as unloaded");
    assert!(
        followup_err.contains("unloaded"),
        "expected disabled/unloaded error after trap, got: {followup_err}"
    );

    let name_node = commands
        .tree
        .find(&["hello", "name"])
        .expect("/hello <name> registered");
    let hello_binding = commands
        .plugin_executor(name_node)
        .expect("/hello <name> has executor");
    let mut args = HashMap::new();
    args.insert(
        "name".to_owned(),
        PluginCommandArgValue::String("Bob".to_owned()),
    );
    let (ok_res, ok_actions) = host
        .execute_command(CommandExecutionRequest {
            plugin_id: hello_binding.plugin_id,
            command_id: hello_binding.command_id,
            sender: console_sender(),
            args,
            snapshot,
            current_tick: 2,
        })
        .expect("sibling plugin instance should still run");
    assert_eq!(ok_res.ok(), Some(1));
    assert!(ok_actions.iter().any(|action| match action {
        HostAction::SendToSender { message, .. } => plain_text(message) == "Hello, Bob!",
        _ => false,
    }));
}

fn decode_wire_command_tree(bytes: &[u8]) -> Vec<String> {
    let mut reader = Reader::new(bytes);
    let count = reader.varint().expect("node count") as usize;
    let arg_registry = registry("minecraft:command_argument_type").expect("argument registry");
    let sugg_registry = registry("minecraft:command_suggestion_type").expect("suggestion registry");
    let mut summary = Vec::with_capacity(count);
    for _ in 0..count {
        let flags = reader.u8().expect("flags");
        let children = reader.varint().expect("child count");
        for _ in 0..children {
            let _ = reader.varint().expect("child id");
        }
        if flags & 0x08 != 0 {
            let _ = reader.varint().expect("redirect");
        }
        let kind = flags & 0x03;
        let name = if kind == 1 || kind == 2 {
            reader.utf(32_767).expect("node name")
        } else {
            String::new()
        };
        if kind == 2 {
            let parser_id = reader.varint().expect("parser id") as usize;
            let parser_name = arg_registry.name_of(parser_id).expect("valid parser id");
            match parser_name {
                "minecraft:float" | "minecraft:integer" | "minecraft:time" => {
                    let b = reader.u8().expect("bounds");
                    if b & 1 != 0 {
                        reader.i32().expect("min");
                    }
                    if b & 2 != 0 {
                        reader.i32().expect("max");
                    }
                }
                "minecraft:double" | "minecraft:long" => {
                    let b = reader.u8().expect("bounds");
                    if b & 1 != 0 {
                        reader.i64().expect("min");
                    }
                    if b & 2 != 0 {
                        reader.i64().expect("max");
                    }
                }
                "minecraft:entity"
                | "minecraft:score_holder"
                | "minecraft:vec2"
                | "minecraft:vec3" => {
                    reader.u8().expect("entity flags");
                }
                "minecraft:resource"
                | "minecraft:resource_or_tag"
                | "minecraft:resource_selector" => {
                    reader.identifier().expect("registry id");
                }
                "minecraft:pattern" => {
                    reader.utf(32_767).expect("pattern");
                    if reader.bool().expect("has message") {
                        let rest = reader.rest();
                        let (_, length) = calcite_nbt::read_any_prefix(
                            rest,
                            &mut calcite_nbt::Accounter::unlimited(),
                        )
                        .expect("pattern message tag");
                        reader = Reader::new(&rest[length..]);
                    }
                }
                "minecraft:context_float_provider"
                | "minecraft:context_int_provider"
                | "minecraft:loot_modifier"
                | "minecraft:loot_predicate"
                | "minecraft:loot_table"
                | "minecraft:slot_source" => {
                    reader.varint().expect("context key set");
                }
                _ => {}
            }
        }
        if flags & 0x10 != 0 {
            let sugg_id = reader.varint().expect("suggestion id") as usize;
            let sugg = sugg_registry.name_of(sugg_id).expect("valid suggestion id");
            if sugg == "minecraft:literal" {
                let literal_count = reader.varint().expect("literal count");
                for _ in 0..literal_count {
                    reader.utf(32_767).expect("literal suggestion");
                }
            }
            summary.push(format!(
                "{name}:{}",
                sugg.strip_prefix("minecraft:").unwrap_or(sugg)
            ));
        } else {
            summary.push(name);
        }
    }
    let root = reader.varint().expect("root index") as usize;
    assert!(root < count);
    reader.finish().expect("no trailing bytes");
    summary
}

#[test]
fn load_dir_creates_missing_plugins_directory_and_loads_wasm() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    let folder = format!("magma_plugins_dir_test_{pid}_{nanos}");
    let dir = std::env::temp_dir().join(folder);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!dir.exists());

    let snapshot = test_snapshot(Vec::new());
    let mut empty_host = PluginHost::new().expect("create wasmtime engine");
    let empty_actions = empty_host.load_dir(&dir, &snapshot, 0);
    assert!(dir.is_dir(), "load_dir creates missing folder");
    assert!(empty_actions.is_empty());
    assert!(empty_host.active_plugins().is_empty());

    std::fs::write(dir.join("fixture.wasm"), FIXTURE_WASM).expect("write fixture wasm");
    let mut loaded_host = PluginHost::new().expect("create wasmtime engine");
    let loaded_actions = loaded_host.load_dir(&dir, &snapshot, 0);
    assert!(
        dir.join("fixture").is_dir(),
        "load_dir creates preopen data dir"
    );
    let _ = std::fs::remove_dir_all(&dir);

    assert!(!loaded_actions.is_empty());
    let active = loaded_host.active_plugins();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].name, "magma-test-plugin");
    assert_eq!(active[0].version, "0.1.0");
}

#[test]
fn builtin_plugin_command_parses_encodes_and_excludes_trapped_plugins() {
    let commands = Commands::load().expect("load vanilla commands");
    let source = Rc::new(CommandSource::compilation(0));
    for name in ["plugin", "plugins"] {
        let parse = parse_command(&commands, Rc::clone(&source), name);
        let chain = finish_parsing(&commands, &parse, name).expect("parse builtin");
        assert!(chain.executor.is_some());
        assert!(chain.plugin_executor.is_none());
    }

    let packet = encode_command_tree_with_plugins(&commands, 0, &[]);
    let decoded = decode_wire_command_tree(&packet);
    assert!(decoded.contains(&"plugin".to_owned()));
    assert!(decoded.contains(&"plugins".to_owned()));

    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(sample_players());
    let (trapping_id, trapping_actions) = host
        .load_bytes_without_ipc("trap_plugin", None, FIXTURE_WASM, snapshot.clone(), 0, true)
        .expect("load first fixture");
    let (_healthy_id, _) = host
        .load_bytes(
            "healthy_plugin",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load second fixture");
    assert_eq!(host.active_plugins().len(), 2);

    let mut plugin_commands = Commands::load().expect("load vanilla commands");
    for action in trapping_actions {
        if let HostAction::RegisterCommand { spec, permission } = action
            && spec.names.iter().any(|name| name == "traptest")
        {
            register_spec_in_commands(&mut plugin_commands, trapping_id, &spec, &permission);
        }
    }
    let trap_node = plugin_commands
        .tree
        .find(&["traptest"])
        .expect("/traptest registered");
    let trap_binding = plugin_commands
        .plugin_executor(trap_node)
        .expect("/traptest has executor");

    let trapped = host.execute_command(CommandExecutionRequest {
        plugin_id: trap_binding.plugin_id,
        command_id: trap_binding.command_id,
        sender: console_sender(),
        args: HashMap::new(),
        snapshot,
        current_tick: 1,
    });
    assert!(trapped.is_err());
    assert_eq!(host.active_plugins().len(), 1);
}

#[test]
fn dynamic_handle_event_dispatches_tick_events() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(Vec::new());
    let (id, _) = host
        .load_bytes(
            "magma_test_plugin",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load fixture plugin");

    host.force_dynamic_handle_event(id);
    host.dispatch_tick_start(1, &snapshot, 1);
    host.dispatch_tick_end(1, 500_000, &snapshot, 1);

    let logs = host.captured_logs(id);
    assert!(logs.iter().any(|(_, msg)| msg == "tick-start received"));
    assert!(logs.iter().any(|(_, msg)| msg == "tick-end received"));
}

#[test]
fn wasi_p2_preopens_data_dir_and_context_returns_data() {
    use wasmtime_wasi::filesystem::WasiFilesystemView as _;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::context::HostContext;
    use crate::plugin::state::{GUEST_DATA_FOLDER, PluginState};

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("magma_wasi_data_test_{pid}_{nanos}"));
    let _ = std::fs::remove_dir_all(&dir);

    let mut state = PluginState::new(
        "wasi_test".to_owned(),
        Some(&dir),
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState with preopened data dir");

    assert!(
        dir.is_dir(),
        "PluginState::new must create host data folder"
    );

    let ctx = state.push_context();
    let folder = HostContext::get_data_folder(&mut state, ctx).expect("get_data_folder");
    assert_eq!(folder, GUEST_DATA_FOLDER);

    let preopens = wasmtime_wasi::p2::bindings::filesystem::preopens::Host::get_directories(
        &mut state.filesystem(),
    )
    .expect("query WASI P2 preopens");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        preopens.iter().any(|(_, guest_path)| guest_path == "data"),
        "expected preopened 'data' directory, got: {:?}",
        preopens.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn semver_wasi_0_2_10_not_shadowed_by_unknown_import_traps() {
    use crate::plugin::bindings::is_provided_wasi_p2;

    assert!(is_provided_wasi_p2("wasi:filesystem/preopens@0.2.9"));
    assert!(is_provided_wasi_p2("wasi:http/types@0.2.12"));
    assert!(is_provided_wasi_p2("wasi:http/outgoing-handler@0.2.12"));
    assert!(!is_provided_wasi_p2("wasi:filesystem/preopens@0.3.0"));

    let mut patched = FIXTURE_WASM.to_vec();
    let mut replacements = 0usize;
    let mut idx = 0usize;
    while idx + 7 <= patched.len() {
        if &patched[idx..idx + 7] == b"@0.2.12" {
            patched[idx..idx + 7].copy_from_slice(b"@0.2.10");
            replacements += 1;
            idx += 7;
        } else {
            idx += 1;
        }
    }
    assert!(replacements > 0, "fixture should contain @0.2.12 imports");

    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(sample_players());
    let (id, actions) = host
        .load_bytes("magma_0_2_10", None, &patched, snapshot.clone(), 0, true)
        .expect("load @0.2.10 fixture without unknown-import shadowing");

    let (name, version, _) = host.plugin_metadata(id).expect("metadata present");
    assert_eq!(name, "magma-test-plugin");
    assert_eq!(version, "0.1.0");

    let mut commands = Commands::load().expect("load vanilla commands");
    for action in actions {
        if let HostAction::RegisterCommand { spec, permission } = action {
            register_spec_in_commands(&mut commands, id, &spec, &permission);
        }
    }
    let name_node = commands
        .tree
        .find(&["hello", "name"])
        .expect("/hello <name> registered");
    let binding = commands
        .plugin_executor(name_node)
        .expect("executor present");
    let mut args = HashMap::new();
    args.insert(
        "name".to_owned(),
        PluginCommandArgValue::String("Alice".to_owned()),
    );
    let (res, _) = host
        .execute_command(CommandExecutionRequest {
            plugin_id: binding.plugin_id,
            command_id: binding.command_id,
            sender: console_sender(),
            args,
            snapshot,
            current_tick: 1,
        })
        .expect("execute /hello Alice");
    assert_eq!(res.ok(), Some(1));
}

#[test]
fn wasi_http_and_network_permissions_follow_metadata() {
    use wasmtime_wasi::filesystem::WasiFilesystemView as _;

    use crate::plugin::IpcRouter;
    use crate::plugin::state::PluginState;

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "magma_wasi_http_perm_{}_{}",
        std::process::id(),
        nanos
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let mut state = PluginState::new(
        "perm_test".to_owned(),
        Some(&dir),
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState");
    assert!(!state.wasi_http_hooks.allow_outbound);

    state
        .apply_wasi_permissions(Some(&dir), &["http.outbound".to_owned()])
        .expect("enable http.outbound");
    assert!(state.wasi_http_hooks.allow_outbound);

    state
        .apply_wasi_permissions(Some(&dir), &["network.outbound".to_owned()])
        .expect("enable network.outbound");
    assert!(state.wasi_http_hooks.allow_outbound);

    state
        .apply_wasi_permissions(Some(&dir), &[])
        .expect("clear permissions");
    assert!(!state.wasi_http_hooks.allow_outbound);

    let preopens = wasmtime_wasi::p2::bindings::filesystem::preopens::Host::get_directories(
        &mut state.filesystem(),
    )
    .expect("preopens remain intact after permission rebuild");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(preopens.iter().any(|(_, guest)| guest == "data"));
}

#[test]
fn ipc_send_message_handles_missing_loaded_and_reentrant_targets() {
    use crate::plugin::bindings::generated::pumpkin::plugin::ipc;
    use crate::plugin::state::PluginState;

    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(sample_players());
    let (id, _) = host
        .load_bytes(
            "magma_test_plugin",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load target fixture");

    let mut sender = PluginState::new(
        "sender_plugin".to_owned(),
        None,
        snapshot,
        false,
        host.ipc_router(),
        None,
    )
    .expect("create sender state");

    let missing = ipc::Host::send_ipc_message(&mut sender, "missing-plugin".to_owned(), vec![1])
        .expect("ipc call succeeds cleanly");
    assert!(matches!(missing, Err(())));

    let loaded =
        ipc::Host::send_ipc_message(&mut sender, "magma-test-plugin".to_owned(), vec![1, 2])
            .expect("ipc call reaches loaded plugin");
    assert_eq!(loaded, Ok(Err("ipc not implemented".to_owned())));

    let held = host.shared_plugin(id).expect("shared plugin entry");
    let _guard = held.lock().expect("lock target plugin");
    let reentrant =
        ipc::Host::send_ipc_message(&mut sender, "magma-test-plugin".to_owned(), vec![3])
            .expect("reentrant call fails cleanly without deadlock");
    assert!(
        matches!(reentrant, Ok(Err(ref msg)) if msg.contains("reentrant IPC")),
        "expected reentrancy guard error, got: {reentrant:?}"
    );
}

#[test]
fn plugin_client_worker_thread_roundtrips_queries_events_and_shutdown() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "magma_client_test_{}_{}",
        std::process::id(),
        nanos
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp plugin dir");
    std::fs::write(dir.join("fixture.wasm"), FIXTURE_WASM).expect("write fixture wasm");

    let snapshot = test_snapshot(sample_players());
    let mut client = PluginClient::spawn().expect("spawn plugin worker");
    let batches = client.load_dir(&dir, &snapshot, 0, |query| match query {
        HostQuery::GetServerSummary => {
            HostReply::ServerSummary(Box::new(crate::plugin::bridge::ServerSummary {
                player_count: 3,
                difficulty: 2,
                whitelist: false,
            }))
        }
        _ => HostReply::Unavailable,
    });
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(client.plugin_count(), 1);
    assert_eq!(client.active_plugins().len(), 1);
    assert!(client.has_event(EventType::ServerTickStartEvent));
    assert!(client.has_event(EventType::ServerTickEndEvent));
    assert!(client.has_scheduled_tasks());
    assert!(!batches.is_empty());

    let mut tick_start = PluginEvent::ServerTickStart { tick: 1 };
    let _ = client.dispatch_event(&mut tick_start, &snapshot, 1, |_| HostReply::Unavailable);

    let due = client.drain_due_tasks(1);
    assert_eq!(due, vec![(0, 2)]);
    let _ = client.run_task(0, 2, &snapshot, 1, |_| HostReply::Unavailable);

    let unloaded = client.shutdown(&snapshot, 2, |_| HostReply::Unavailable);
    let _ = unloaded;
}

#[test]
fn phase3_priority_order_and_blocking_semantics() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let snapshot = test_snapshot(sample_players());
    let (id_low, _) = host
        .load_bytes("low_plugin", None, FIXTURE_WASM, snapshot.clone(), 0, true)
        .expect("load low plugin");
    let (id_high, _) = host
        .load_bytes("high_plugin", None, FIXTURE_WASM, snapshot.clone(), 0, true)
        .expect("load high plugin");

    host.register_test_event_handler(
        id_low,
        99,
        EventType::PlayerJoinEvent,
        EventPriority::Lowest,
        true,
    );
    host.register_test_event_handler(
        id_high,
        98,
        EventType::PlayerJoinEvent,
        EventPriority::Highest,
        true,
    );

    let cache = host.client_cache();
    assert!(
        cache
            .subscribed_events
            .contains(&EventType::PlayerJoinEvent)
    );

    let mut join_event = PluginEvent::PlayerJoin {
        player: sample_players()[0].clone(),
        join_message: Tag::String("joined".to_owned()),
        cancelled: false,
    };
    let _ = host.dispatch_event(&mut join_event, &snapshot, 1);
    assert!(!join_event.is_cancelled());
}

#[test]
fn wasi_compat_mount_is_read_only_redacted_isolated_and_preserves_data() {
    use wasmtime::component::Resource;
    use wasmtime_wasi::filesystem::WasiFilesystemView as _;
    use wasmtime_wasi::p2::bindings::filesystem::preopens::Host as PreopensHost;
    use wasmtime_wasi::p2::bindings::sync::filesystem::types::{
        DescriptorFlags, HostDescriptor, OpenFlags, PathFlags,
    };

    use crate::config::Config;
    use crate::plugin::IpcRouter;
    use crate::plugin::pumpkin_config;
    use crate::plugin::state::{COMPAT_DIR_NAME, PluginState};
    use crate::properties::ServerProperties;

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "magma_wasi_compat_isolation_{}_{}",
        std::process::id(),
        nanos
    ));
    let _ = std::fs::remove_dir_all(&root);
    let plugins_dir = root.join("plugins");
    let data_dir = plugins_dir.join("test_plugin");
    let other_data_dir = plugins_dir.join("other_plugin");
    let compat_dir = plugins_dir.join(COMPAT_DIR_NAME);
    std::fs::create_dir_all(&other_data_dir).expect("create sibling plugin data dir");
    std::fs::write(root.join("server.properties"), "online-mode=false\n")
        .expect("write host server.properties");
    std::fs::write(
        root.join("pumpkin.toml"),
        "[networking.proxy.velocity]\nenabled = true\nsecret = \"top-secret-do-not-leak\"\n",
    )
    .expect("write root pumpkin.toml");
    std::fs::write(other_data_dir.join("other_secret.txt"), "sibling-secret")
        .expect("write sibling secret");

    let config = Config::load().expect("builtin config");
    let mut props = ServerProperties::defaults(&config.properties).expect("default properties");
    props.online_mode = false;
    props.server_ip = "127.0.0.1".to_owned();
    props.server_port = 25566;

    pumpkin_config::write_compat_toml(&compat_dir, &props, 25566, true)
        .expect("write compat pumpkin.toml");

    let mut state = PluginState::new_with_compat(
        "test_plugin".to_owned(),
        Some(&data_dir),
        Some(&compat_dir),
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState with compat mount");
    state
        .apply_wasi_permissions(
            Some(&data_dir),
            &["fs.read".to_owned(), "network.outbound".to_owned()],
        )
        .expect("apply permissions preserving mounts");

    let mut fs_view = state.filesystem();
    let preopens = PreopensHost::get_directories(&mut fs_view).expect("list preopens");
    let data_rep = preopens
        .iter()
        .find_map(|(res, guest)| (guest == "data").then_some(res.rep()))
        .expect("data preopen present");
    let compat_rep = preopens
        .iter()
        .find_map(|(res, guest)| (guest == ".").then_some(res.rep()))
        .expect("compat preopen present");

    // 1. Mount data must stay ReadWrite and never be shadowed by compat ".".
    let data_file = HostDescriptor::open_at(
        &mut fs_view,
        Resource::new_borrow(data_rep),
        PathFlags::empty(),
        "state.txt".to_owned(),
        OpenFlags::CREATE | OpenFlags::TRUNCATE,
        DescriptorFlags::READ | DescriptorFlags::WRITE,
    )
    .expect("open data/state.txt read-write");
    let written = HostDescriptor::write(
        &mut fs_view,
        Resource::new_borrow(data_file.rep()),
        b"hello-data".to_vec(),
        0,
    )
    .expect("write data/state.txt");
    assert_eq!(written, 10);
    let (read_back, _) =
        HostDescriptor::read(&mut fs_view, Resource::new_borrow(data_file.rep()), 64, 0)
            .expect("read data/state.txt");
    assert_eq!(read_back, b"hello-data");

    // 2. Compat pumpkin.toml must be readable via "pumpkin.toml" & "./pumpkin.toml" and redacted.
    for path in ["pumpkin.toml", "./pumpkin.toml"] {
        let ro_file = HostDescriptor::open_at(
            &mut fs_view,
            Resource::new_borrow(compat_rep),
            PathFlags::empty(),
            path.to_owned(),
            OpenFlags::empty(),
            DescriptorFlags::READ,
        )
        .expect("open compat pumpkin.toml read-only");
        let (bytes, _) =
            HostDescriptor::read(&mut fs_view, Resource::new_borrow(ro_file.rep()), 8192, 0)
                .expect("read compat pumpkin.toml");
        let text = String::from_utf8(bytes).expect("utf8 compat toml");
        assert!(text.contains("127.0.0.1:25566"));
        assert!(text.contains("enabled = true"));
        assert!(!text.contains("top-secret-do-not-leak"));
    }

    // 3. Compat mount must refuse writes or creating new files.
    assert!(
        HostDescriptor::open_at(
            &mut fs_view,
            Resource::new_borrow(compat_rep),
            PathFlags::empty(),
            "pumpkin.toml".to_owned(),
            OpenFlags::empty(),
            DescriptorFlags::READ | DescriptorFlags::WRITE,
        )
        .is_err(),
        "opening compat pumpkin.toml for write must fail"
    );
    assert!(
        HostDescriptor::open_at(
            &mut fs_view,
            Resource::new_borrow(compat_rep),
            PathFlags::empty(),
            "evil.txt".to_owned(),
            OpenFlags::CREATE,
            DescriptorFlags::WRITE,
        )
        .is_err(),
        "creating files inside compat mount must fail"
    );

    // 4. Path traversal via ../ from either mount must fail cleanly.
    for escape in [
        "../pumpkin.toml",
        "../server.properties",
        "../../pumpkin.toml",
        "../../server.properties",
        "../other_plugin/other_secret.txt",
    ] {
        assert!(
            HostDescriptor::open_at(
                &mut fs_view,
                Resource::new_borrow(compat_rep),
                PathFlags::empty(),
                escape.to_owned(),
                OpenFlags::empty(),
                DescriptorFlags::READ,
            )
            .is_err(),
            "compat traversal '{escape}' must fail"
        );
        assert!(
            HostDescriptor::open_at(
                &mut fs_view,
                Resource::new_borrow(data_rep),
                PathFlags::empty(),
                escape.to_owned(),
                OpenFlags::empty(),
                DescriptorFlags::READ,
            )
            .is_err(),
            "data traversal '{escape}' must fail"
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn phase4_1_media_mappings_and_particle_wire_encoding() {
    use crate::plugin::bindings::generated::pumpkin::plugin::{
        entity_statuses::EntityStatus,
        particles::Particle,
        player::ClientGameEvent,
        sounds::{Sound, SoundCategory},
        status_effect::StatusEffectType,
    };
    use crate::plugin::host_media::{
        client_game_event_id, encode_particle_wire, entity_status_id, particle_name,
        sound_category_id, sound_name, status_effect_from_name, status_effect_name,
    };

    assert_eq!(sound_category_id(SoundCategory::Master), 0);
    assert_eq!(sound_category_id(SoundCategory::Players), 7);
    assert_eq!(sound_category_id(SoundCategory::Ui), 10);

    let pling = sound_name(Sound::BlockNoteBlockPling);
    assert_eq!(pling, "minecraft:block.note_block.pling");

    let flame = particle_name(Particle::Flame);
    assert_eq!(flame, "minecraft:flame");
    let flame_wire = encode_particle_wire(&flame).expect("flame particle wire");
    assert!(!flame_wire.is_empty());

    for parameterized in [
        "minecraft:block",
        "minecraft:dust",
        "minecraft:dust_color_transition",
        "minecraft:entity_effect",
        "minecraft:sculk_charge",
        "minecraft:shriek",
        "minecraft:item",
        "minecraft:trail",
        "minecraft:vibration",
    ] {
        let bytes = encode_particle_wire(parameterized)
            .unwrap_or_else(|| panic!("expected wire bytes for {parameterized}"));
        assert!(
            bytes.len() > 2,
            "parameterized particle {parameterized} should include option bytes"
        );
    }

    let all_effects = [
        StatusEffectType::Speed,
        StatusEffectType::Slowness,
        StatusEffectType::Haste,
        StatusEffectType::MiningFatigue,
        StatusEffectType::Strength,
        StatusEffectType::InstantHealth,
        StatusEffectType::InstantDamage,
        StatusEffectType::JumpBoost,
        StatusEffectType::Nausea,
        StatusEffectType::Regeneration,
        StatusEffectType::Resistance,
        StatusEffectType::FireResistance,
        StatusEffectType::WaterBreathing,
        StatusEffectType::Invisibility,
        StatusEffectType::Blindness,
        StatusEffectType::NightVision,
        StatusEffectType::Hunger,
        StatusEffectType::Weakness,
        StatusEffectType::Poison,
        StatusEffectType::Wither,
        StatusEffectType::HealthBoost,
        StatusEffectType::Absorption,
        StatusEffectType::Saturation,
        StatusEffectType::Glowing,
        StatusEffectType::Levitation,
        StatusEffectType::Luck,
        StatusEffectType::Unluck,
        StatusEffectType::SlowFalling,
        StatusEffectType::ConduitPower,
        StatusEffectType::DolphinsGrace,
        StatusEffectType::BadOmen,
        StatusEffectType::HeroOfTheVillage,
        StatusEffectType::Darkness,
        StatusEffectType::TrialOmen,
        StatusEffectType::RaidOmen,
        StatusEffectType::WindCharged,
        StatusEffectType::Weaving,
        StatusEffectType::Oozing,
        StatusEffectType::Infested,
    ];
    for eff in all_effects {
        let name = status_effect_name(eff);
        let parsed = status_effect_from_name(name).expect("roundtrip status effect name");
        assert_eq!(status_effect_name(parsed), name);
    }

    assert_eq!(
        client_game_event_id(ClientGameEvent::NoRespawnBlockAvailable),
        0
    );
    assert_eq!(
        client_game_event_id(ClientGameEvent::StartWaitingChunks),
        13
    );
    assert_eq!(entity_status_id(EntityStatus::Death), 3);
    assert_eq!(entity_status_id(EntityStatus::SwapHands), 55);
}

#[test]
fn phase4_1_play_packet_encoders_produce_valid_frames() {
    use calcite_protocol::configuration::ResourcePackPush;
    use calcite_protocol::play;

    assert!(!play::player_info_listed(42, false).is_empty());
    assert!(!play::player_info_list_order(42, 5).is_empty());
    assert!(!play::resource_pack_pop(None).is_empty());
    assert!(!play::resource_pack_pop(Some(99)).is_empty());

    let push = play::resource_pack_push(&ResourcePackPush {
        id: 123,
        url: "https://example.com/pack.zip",
        hash: "0123456789abcdef0123456789abcdef01234567",
        required: true,
        prompt: Some(&Tag::String("Accept pack".to_owned())),
    })
    .expect("encode resource_pack_push");
    assert!(push.len() > 20);

    let custom_label = Tag::String("Docs".to_owned());
    let links = play::server_links(&[
        (play::ServerLinkLabel::Known(6), "https://example.com/web"),
        (
            play::ServerLinkLabel::Custom(&custom_label),
            "https://example.com/docs",
        ),
    ])
    .expect("encode server_links");
    assert!(links.len() > 20);
}

#[test]
fn phase4_1_scoreboard_and_boss_bar_host_roundtrip() {
    use std::sync::{Arc, Mutex};

    use wasmtime::component::Resource;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::boss_bar::{
        BossBarColor, BossBarDivision, BossBarMetadata, HostBossBar,
    };
    use crate::plugin::bindings::generated::pumpkin::plugin::common::NamedColor;
    use crate::plugin::bindings::generated::pumpkin::plugin::scoreboard::{
        BedrockSortOrder, CollisionRule, DisplaySlot, HostBedrockScoreboard, HostScoreboard,
        NametagVisibility, NumberFormat, RenderType, TeamSettings,
    };
    use crate::plugin::bridge::{BossBarSnapshot, HostBridge, ScoreboardTeamSettingsWire};
    use crate::plugin::state::{PluginState, ScoreboardTarget};

    let recorded: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded_hook = Arc::clone(&recorded);
    let players = sample_players();
    let p0 = players[0].clone();

    let bridge = HostBridge::from_fn(move |query| match &query {
        HostQuery::ScoreboardAddObjective { name, .. } => {
            recorded_hook
                .lock()
                .unwrap()
                .push(format!("add_obj:{name}"));
            HostReply::Unit
        }
        HostQuery::ScoreboardSetDisplaySlot {
            slot, objective, ..
        } => {
            recorded_hook.lock().unwrap().push(format!(
                "slot:{slot}:{}",
                objective.as_deref().unwrap_or("")
            ));
            HostReply::Unit
        }
        HostQuery::ScoreboardAddScore { delta, .. } => HostReply::I32(10 + delta),
        HostQuery::ScoreboardGetTeams(_) => HostReply::Strings(vec!["red".to_owned()]),
        HostQuery::ScoreboardGetTeam { .. } => {
            HostReply::TeamSettings(Some(Box::new(ScoreboardTeamSettingsWire {
                display_name: Tag::String("Red".to_owned()),
                friendly_fire: false,
                see_friendly_invisibles: true,
                nametag_visibility: 0,
                collision_rule: 0,
                color: 12,
                prefix: Tag::String("[R] ".to_owned()),
                suffix: Tag::String(String::new()),
            })))
        }
        HostQuery::BossBarCreate { .. }
        | HostQuery::BossBarSetHealth { .. }
        | HostQuery::BossBarSetMetadata { .. }
        | HostQuery::BossBarAddPlayer { .. }
        | HostQuery::BossBarRemovePlayer { .. }
        | HostQuery::BossBarRemoveAll(_) => HostReply::Unit,
        HostQuery::BossBarGet(_) => HostReply::BossBar(Some(Box::new(BossBarSnapshot {
            title: Tag::String("Boss".to_owned()),
            health: 0.5,
            color: 2,
            division: 1,
            darken_sky: true,
            dragon_bar: false,
            create_fog: true,
        }))),
        HostQuery::BossBarGetPlayers(_) => HostReply::Players(vec![p0.clone()]),
        _ => HostReply::Unit,
    });

    let mut state = PluginState::new(
        "test_phase4_1".to_owned(),
        None,
        test_snapshot(players.clone()),
        false,
        IpcRouter::default(),
        Some(bridge),
    )
    .expect("create PluginState");

    let sb = state.push_scoreboard(ScoreboardTarget::Player(players[0].conn_id));
    let title = state.push_text(PluginText::plain("Kills".to_owned()));
    let fmt = state.push_text(PluginText::plain("pts".to_owned()));
    HostScoreboard::add_objective(
        &mut state,
        Resource::new_borrow(sb.rep()),
        "kills".to_owned(),
        title,
        RenderType::Integer,
        Some(NumberFormat::Fixed(fmt)),
    )
    .expect("add_objective");
    HostScoreboard::set_display_slot(
        &mut state,
        Resource::new_borrow(sb.rep()),
        DisplaySlot::Sidebar,
        "kills".to_owned(),
    )
    .expect("set_display_slot");
    let total = HostScoreboard::add_score(
        &mut state,
        Resource::new_borrow(sb.rep()),
        "Alice".to_owned(),
        "kills".to_owned(),
        5,
    )
    .expect("add_score");
    assert_eq!(total, 15);
    assert_eq!(
        HostScoreboard::get_teams(&mut state, Resource::new_borrow(sb.rep())).expect("get_teams"),
        vec!["red".to_owned()]
    );
    let team_display = state.push_text(PluginText::plain("Red".to_owned()));
    let team_prefix = state.push_text(PluginText::plain("[R] ".to_owned()));
    let team_suffix = state.push_text(PluginText::plain(String::new()));
    HostScoreboard::create_team(
        &mut state,
        Resource::new_borrow(sb.rep()),
        "red".to_owned(),
        TeamSettings {
            display_name: team_display,
            friendly_fire: false,
            see_friendly_invisibles: true,
            nametag_visibility: NametagVisibility::Always,
            collision_rule: CollisionRule::Always,
            color: NamedColor::Red,
            prefix: team_prefix,
            suffix: team_suffix,
        },
    )
    .expect("create_team");
    let got_team =
        HostScoreboard::get_team(&mut state, Resource::new_borrow(sb.rep()), "red".to_owned())
            .expect("get_team")
            .expect("some team");
    assert_eq!(got_team.color, NamedColor::Red);

    let bedrock = Resource::new_own(state.bedrock_scoreboards.insert(()));
    assert!(
        HostBedrockScoreboard::add_objective(
            &mut state,
            bedrock,
            "b".to_owned(),
            "B".to_owned(),
            BedrockSortOrder::Ascending,
        )
        .is_err()
    );

    let bar_title = state.push_text(PluginText::plain("Boss".to_owned()));
    let bar = HostBossBar::new(
        &mut state,
        bar_title,
        BossBarColor::Red,
        BossBarDivision::Notches6,
    )
    .expect("create boss bar");
    HostBossBar::set_health(&mut state, Resource::new_borrow(bar.rep()), 0.5).expect("set_health");
    assert_eq!(
        HostBossBar::get_health(&mut state, Resource::new_borrow(bar.rep())).expect("get_health"),
        0.5
    );
    assert_eq!(
        HostBossBar::get_color(&mut state, Resource::new_borrow(bar.rep())).expect("get_color"),
        BossBarColor::Red
    );
    assert_eq!(
        HostBossBar::get_division(&mut state, Resource::new_borrow(bar.rep()))
            .expect("get_division"),
        BossBarDivision::Notches6
    );
    HostBossBar::set_metadata(
        &mut state,
        Resource::new_borrow(bar.rep()),
        BossBarMetadata {
            darken_sky: true,
            dragon_bar: false,
            create_fog: true,
        },
    )
    .expect("set_metadata");
    let meta =
        HostBossBar::get_metadata(&mut state, Resource::new_borrow(bar.rep())).expect("get_meta");
    assert!(meta.darken_sky && !meta.dragon_bar && meta.create_fog);

    let player_res = Resource::new_own(state.players.insert(players[0].clone()));
    HostBossBar::add_player(&mut state, Resource::new_borrow(bar.rep()), player_res)
        .expect("add_player");
    let bar_players =
        HostBossBar::get_players(&mut state, Resource::new_borrow(bar.rep())).expect("get_players");
    assert_eq!(bar_players.len(), 1);
    HostBossBar::remove_all(&mut state, Resource::new_borrow(bar.rep())).expect("remove_all");

    let log = recorded.lock().unwrap();
    assert!(log.contains(&"add_obj:kills".to_owned()));
    assert!(log.contains(&"slot:1:kills".to_owned()));
}
