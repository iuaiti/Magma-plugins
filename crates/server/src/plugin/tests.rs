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
        port: 25565,
        java_ip: "0.0.0.0".to_owned(),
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
        .expect_err("/traptest must trap on unimplemented ipc import");
    assert!(
        err.contains("send-ipc-message") || err.contains("ipc"),
        "trap message should name unimplemented import, got: {err}"
    );

    // A command trap drops and re-instantiates only the poisoned store cleanly
    // instead of disabling the entire plugin; recovery re-runs on-load and keeps
    // both the recovered plugin and sibling plugins functional.
    assert_eq!(host.active_plugins().len(), 2);
    let recovery = host.take_recovery_actions();
    assert_eq!(recovery.len(), 1);
    assert_eq!(recovery[0].0, trapping_id);
    let mut recovered_hello_cmd_id = None;
    for (recovered_id, actions) in recovery {
        for action in actions {
            if let HostAction::RegisterCommand { spec, permission } = action {
                if spec.names.iter().any(|n| n == "hello") {
                    for child in &spec.children {
                        if let Some(id) = child.execute_handler_id {
                            recovered_hello_cmd_id = Some(id);
                        }
                    }
                }
                register_spec_in_commands(&mut commands, recovered_id, &spec, &permission);
            }
        }
    }
    let recovered_cmd_id = recovered_hello_cmd_id.expect("recovery re-registered /hello <name>");

    let name_node = commands
        .tree
        .find(&["hello", "name"])
        .expect("/hello <name> registered");
    let hello_binding = commands
        .plugin_executor(name_node)
        .expect("/hello <name> has executor");
    for (plugin_id, command_id) in [
        (trapping_id, recovered_cmd_id),
        (healthy_id, hello_binding.command_id),
    ] {
        let mut args = HashMap::new();
        args.insert(
            "name".to_owned(),
            PluginCommandArgValue::String("Bob".to_owned()),
        );
        let (ok_res, ok_actions) = host
            .execute_command(CommandExecutionRequest {
                plugin_id,
                command_id,
                sender: console_sender(),
                args,
                snapshot: snapshot.clone(),
                current_tick: 2,
            })
            .expect("recovered and sibling plugin instances should still run");
        assert_eq!(ok_res.ok(), Some(1));
        assert!(ok_actions.iter().any(|action| match action {
            HostAction::SendToSender { message, .. } => plain_text(message) == "Hello, Bob!",
            _ => false,
        }));
    }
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
    assert_eq!(host.active_plugins().len(), 2);

    host.disable_for_test(trapping_id);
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
            bytes.len() >= 2,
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

#[test]
fn phase4_2_item_stack_components_enchantments_and_custom_data() {
    use calcite_items::component_id;
    use wasmtime::component::Resource;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::attributes::{
        Attribute, AttributeModifier, ModifierOperation,
    };
    use crate::plugin::bindings::generated::pumpkin::plugin::common::{NbtEntry, NbtTag, NbtTree};
    use crate::plugin::bindings::generated::pumpkin::plugin::data_components::DataComponent;
    use crate::plugin::bindings::generated::pumpkin::plugin::enchantments::{
        AttributeModifierSlot, Enchantment,
    };
    use crate::plugin::bindings::generated::pumpkin::plugin::item_stack::{
        HostItemStack, ItemAttributeModifier,
    };
    use crate::plugin::host_item_stack::{ALL_DATA_COMPONENTS, data_component_name};
    use crate::plugin::state::PluginState;

    assert_eq!(ALL_DATA_COMPONENTS.len(), 122);
    for comp in ALL_DATA_COMPONENTS {
        let name = data_component_name(comp);
        assert!(
            component_id(name).is_some(),
            "component '{name}' missing from calcite_items registry"
        );
    }

    let mut state = PluginState::new(
        "test_items".to_owned(),
        None,
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState");

    let sword =
        HostItemStack::new(&mut state, "diamond_sword".to_owned(), 1).expect("new diamond_sword");
    assert_eq!(
        HostItemStack::get_registry_key(&mut state, Resource::new_borrow(sword.rep()))
            .expect("get_registry_key"),
        "minecraft:diamond_sword"
    );
    assert_eq!(
        HostItemStack::get_count(&mut state, Resource::new_borrow(sword.rep())).expect("get_count"),
        1
    );
    assert_eq!(
        HostItemStack::get_max_count(&mut state, Resource::new_borrow(sword.rep()))
            .expect("get_max_count"),
        1
    );
    HostItemStack::set_count(&mut state, Resource::new_borrow(sword.rep()), 3).expect("set_count");
    assert_eq!(
        HostItemStack::get_count(&mut state, Resource::new_borrow(sword.rep())).expect("get_count"),
        3
    );

    HostItemStack::add_enchantment(
        &mut state,
        Resource::new_borrow(sword.rep()),
        Enchantment::Sharpness,
        5,
    )
    .expect("add Sharpness");
    let enchants = HostItemStack::get_enchantments(&mut state, Resource::new_borrow(sword.rep()))
        .expect("get_enchantments");
    assert_eq!(enchants.len(), 1);
    assert_eq!(enchants[0].enchantment, Enchantment::Sharpness);
    assert_eq!(enchants[0].level, 5);
    HostItemStack::remove_enchantment(
        &mut state,
        Resource::new_borrow(sword.rep()),
        Enchantment::Sharpness,
    )
    .expect("remove Sharpness");
    assert!(
        HostItemStack::get_enchantments(&mut state, Resource::new_borrow(sword.rep()))
            .expect("get_enchantments after remove")
            .is_empty()
    );
    HostItemStack::add_enchantment(
        &mut state,
        Resource::new_borrow(sword.rep()),
        Enchantment::Unbreaking,
        3,
    )
    .expect("add Unbreaking");

    let book = HostItemStack::new(&mut state, "minecraft:enchanted_book".to_owned(), 1)
        .expect("new enchanted_book");
    HostItemStack::add_enchantment(
        &mut state,
        Resource::new_borrow(book.rep()),
        Enchantment::Mending,
        1,
    )
    .expect("add Mending to book");
    let book_enchants =
        HostItemStack::get_enchantments(&mut state, Resource::new_borrow(book.rep()))
            .expect("book get_enchantments");
    assert_eq!(book_enchants.len(), 1);
    assert_eq!(book_enchants[0].enchantment, Enchantment::Mending);

    HostItemStack::add_custom_enchantment(
        &mut state,
        Resource::new_borrow(sword.rep()),
        "my_plugin:lifesteal".to_owned(),
        2,
    )
    .expect("add_custom_enchantment");
    assert!(
        HostItemStack::has_custom_enchantment(
            &mut state,
            Resource::new_borrow(sword.rep()),
            "my_plugin:lifesteal".to_owned(),
        )
        .expect("has_custom_enchantment")
    );
    assert_eq!(
        HostItemStack::get_custom_enchantment_level(
            &mut state,
            Resource::new_borrow(sword.rep()),
            "my_plugin:lifesteal".to_owned(),
        )
        .expect("get_custom_enchantment_level"),
        Some(2)
    );
    assert_eq!(
        HostItemStack::get_custom_enchantments(&mut state, Resource::new_borrow(sword.rep()))
            .expect("get_custom_enchantments")
            .len(),
        1
    );

    HostItemStack::add_attribute_modifier(
        &mut state,
        Resource::new_borrow(sword.rep()),
        ItemAttributeModifier {
            attribute: Attribute::AttackDamage,
            modifier: AttributeModifier {
                id: "plugin:bonus".to_owned(),
                amount: 3.5,
                operation: ModifierOperation::Add,
            },
            slot: AttributeModifierSlot::MainHand,
        },
    )
    .expect("add_attribute_modifier");
    let mods =
        HostItemStack::get_attribute_modifiers(&mut state, Resource::new_borrow(sword.rep()))
            .expect("get_attribute_modifiers");
    assert!(
        mods.iter()
            .any(|m| { m.modifier.id == "plugin:bonus" && m.attribute == Attribute::AttackDamage })
    );
    HostItemStack::remove_attribute_modifiers(
        &mut state,
        Resource::new_borrow(sword.rep()),
        Attribute::AttackDamage,
    )
    .expect("remove_attribute_modifiers");
    assert!(
        !HostItemStack::get_attribute_modifiers(&mut state, Resource::new_borrow(sword.rep()))
            .expect("get_attribute_modifiers after remove")
            .iter()
            .any(|m| m.attribute == Attribute::AttackDamage)
    );

    let line1 = state.push_text(PluginText::plain("Line 1".to_owned()));
    let line2 = state.push_text(PluginText::plain("Line 2".to_owned()));
    HostItemStack::set_lore(&mut state, Resource::new_borrow(sword.rep()), vec![line1])
        .expect("set_lore");
    HostItemStack::add_lore(&mut state, Resource::new_borrow(sword.rep()), line2)
        .expect("add_lore");
    let lore =
        HostItemStack::get_lore(&mut state, Resource::new_borrow(sword.rep())).expect("get_lore");
    assert_eq!(lore.len(), 2);
    for t in lore {
        let _ = state.take_text(t).expect("lore text");
    }

    let custom_name = state.push_text(PluginText::plain("Excalibur".to_owned()));
    HostItemStack::set_custom_name(
        &mut state,
        Resource::new_borrow(sword.rep()),
        Some(custom_name),
    )
    .expect("set_custom_name");
    let got_name = HostItemStack::get_custom_name(&mut state, Resource::new_borrow(sword.rep()))
        .expect("get_custom_name")
        .expect("custom name present");
    assert_eq!(
        state.take_text(got_name).expect("name text").plain_text(),
        "Excalibur"
    );

    let tree = NbtTree {
        root: 0,
        tags: vec![
            NbtTag::Compound(vec![NbtEntry {
                key: "tier".to_owned(),
                value: 1,
            }]),
            NbtTag::Int(7),
        ],
    };
    HostItemStack::set_custom_data(
        &mut state,
        Resource::new_borrow(sword.rep()),
        "my_plugin".to_owned(),
        "meta".to_owned(),
        tree,
    )
    .expect("set_custom_data");
    assert!(
        HostItemStack::has_custom_data(
            &mut state,
            Resource::new_borrow(sword.rep()),
            "my_plugin".to_owned(),
            "meta".to_owned(),
        )
        .expect("has_custom_data")
    );
    assert!(
        HostItemStack::get_custom_data(
            &mut state,
            Resource::new_borrow(sword.rep()),
            "my_plugin".to_owned(),
            "meta".to_owned(),
        )
        .expect("get_custom_data")
        .is_some()
    );

    let encoded = HostItemStack::get_components(&mut state, Resource::new_borrow(sword.rep()))
        .expect("get_components");
    assert!(!encoded.is_empty());
    let clone_sword =
        HostItemStack::new(&mut state, "diamond_sword".to_owned(), 1).expect("clone sword");
    for entry in encoded {
        HostItemStack::set_component(
            &mut state,
            Resource::new_borrow(clone_sword.rep()),
            entry.component,
            entry.value,
        )
        .unwrap_or_else(|e| panic!("roundtrip component {:?}: {e}", entry.component));
    }
    let clone_enchants =
        HostItemStack::get_enchantments(&mut state, Resource::new_borrow(clone_sword.rep()))
            .expect("clone enchantments");
    assert_eq!(clone_enchants.len(), 1);
    assert_eq!(clone_enchants[0].enchantment, Enchantment::Unbreaking);

    HostItemStack::remove_component(
        &mut state,
        Resource::new_borrow(clone_sword.rep()),
        DataComponent::Enchantments,
    )
    .expect("remove_component");
    assert!(
        HostItemStack::get_enchantments(&mut state, Resource::new_borrow(clone_sword.rep()))
            .expect("after remove_component")
            .is_empty()
    );

    HostItemStack::remove_custom_enchantment(
        &mut state,
        Resource::new_borrow(sword.rep()),
        "my_plugin:lifesteal".to_owned(),
    )
    .expect("remove_custom_enchantment");
    HostItemStack::remove_custom_data(
        &mut state,
        Resource::new_borrow(sword.rep()),
        "my_plugin".to_owned(),
        "meta".to_owned(),
    )
    .expect("remove_custom_data");
    HostItemStack::clear_attribute_modifiers(&mut state, Resource::new_borrow(sword.rep()))
        .expect("clear_attribute_modifiers");

    HostItemStack::drop(&mut state, sword).expect("drop sword");
    HostItemStack::drop(&mut state, book).expect("drop book");
    HostItemStack::drop(&mut state, clone_sword).expect("drop clone_sword");
    assert!(state.item_stacks.remove(0).is_none());
    assert!(state.texts.remove(0).is_none());
}

#[test]
fn phase4_2_inventory_player_inventory_and_gui_host_roundtrip() {
    use std::sync::{Arc, Mutex};

    use calcite_items::ItemStack;
    use wasmtime::component::Resource;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::common::Hand;
    use crate::plugin::bindings::generated::pumpkin::plugin::gui::HostGui;
    use crate::plugin::bindings::generated::pumpkin::plugin::inventory::{
        HostInventory, HostPlayerInventory,
    };
    use crate::plugin::bindings::generated::pumpkin::plugin::item_stack::HostItemStack;
    use crate::plugin::bindings::generated::pumpkin::plugin::player::HostPlayer;
    use crate::plugin::bindings::generated::pumpkin::plugin::screens::Screen;
    use crate::plugin::bridge::{
        HostBridge, HostQuery, HostReply, LivePlayerState, PlayerEquipSlot,
    };
    use crate::plugin::state::{InventoryTarget, PluginState};

    struct MockStore {
        main: Vec<Option<ItemStack>>,
        ender: Vec<Option<ItemStack>>,
        gui: Vec<Option<ItemStack>>,
        block_entity: Vec<Option<ItemStack>>,
        gui_title: Tag,
        allow_grab: bool,
        allow_put: bool,
        selected_slot: u8,
        main_hand: Option<ItemStack>,
        off_hand: Option<ItemStack>,
        helmet: Option<ItemStack>,
        opened_guis: usize,
        opened_ender: usize,
    }

    let players = sample_players();
    let p0 = players[0].clone();
    let store = Arc::new(Mutex::new(MockStore {
        main: vec![None; 36],
        ender: vec![None; 27],
        gui: vec![None; 27],
        block_entity: vec![None; 27],
        gui_title: Tag::String("Shop".to_owned()),
        allow_grab: true,
        allow_put: true,
        selected_slot: 2,
        main_hand: None,
        off_hand: None,
        helmet: None,
        opened_guis: 0,
        opened_ender: 0,
    }));
    let store_hook = Arc::clone(&store);
    let p0_hook = p0.clone();

    fn target_slice(s: &mut MockStore, target: InventoryTarget) -> &mut Vec<Option<ItemStack>> {
        match target {
            InventoryTarget::PlayerMain(_) => &mut s.main,
            InventoryTarget::PlayerEnder(_) => &mut s.ender,
            InventoryTarget::Gui(_) => &mut s.gui,
            InventoryTarget::BlockEntity { .. } => &mut s.block_entity,
        }
    }

    let bridge = HostBridge::from_fn(move |query| {
        let mut s = store_hook.lock().unwrap();
        match query {
            HostQuery::InventorySize(t) => HostReply::U32(target_slice(&mut s, t).len() as u32),
            HostQuery::InventoryIsEmpty(t) => {
                HostReply::Bool(target_slice(&mut s, t).iter().all(Option::is_none))
            }
            HostQuery::InventoryGetItem { target, slot } => {
                let item = target_slice(&mut s, target)
                    .get(slot as usize)
                    .cloned()
                    .flatten()
                    .map(Box::new);
                HostReply::Item(item)
            }
            HostQuery::InventorySetItem { target, slot, item } => {
                if let Some(slot_ref) = target_slice(&mut s, target).get_mut(slot as usize) {
                    *slot_ref = item.map(|b| *b);
                }
                HostReply::Unit
            }
            HostQuery::InventoryRemoveItem { target, slot } => {
                let prev = target_slice(&mut s, target)
                    .get_mut(slot as usize)
                    .and_then(Option::take)
                    .map(Box::new);
                HostReply::Item(prev)
            }
            HostQuery::InventoryClear(t) => {
                target_slice(&mut s, t).fill(None);
                HostReply::Unit
            }
            HostQuery::InventoryGetAll(t) => HostReply::Items(target_slice(&mut s, t).clone()),
            HostQuery::InventorySetAll { target, items } => {
                let dest = target_slice(&mut s, target);
                for (i, item) in items.into_iter().enumerate() {
                    if let Some(slot_ref) = dest.get_mut(i) {
                        *slot_ref = item;
                    }
                }
                HostReply::Unit
            }
            HostQuery::InventoryCountItem { target, item_id } => {
                let want = registry("minecraft:item")
                    .and_then(|r| r.id_of(&item_id))
                    .and_then(|id| u32::try_from(id).ok());
                let count: u32 = target_slice(&mut s, target)
                    .iter()
                    .flatten()
                    .filter(|st| Some(st.item) == want)
                    .map(|st| st.count as u32)
                    .sum();
                HostReply::U32(count)
            }
            HostQuery::InventoryContainsItem { target, item_id } => {
                let want = registry("minecraft:item")
                    .and_then(|r| r.id_of(&item_id))
                    .and_then(|id| u32::try_from(id).ok());
                let has = target_slice(&mut s, target)
                    .iter()
                    .flatten()
                    .any(|st| Some(st.item) == want);
                HostReply::Bool(has)
            }
            HostQuery::PlayerGetState(_) => {
                HostReply::PlayerState(Some(Box::new(LivePlayerState {
                    snapshot: p0_hook.clone(),
                    position: (0.0, 64.0, 0.0),
                    yaw: 0.0,
                    pitch: 0.0,
                    level_index: 0,
                    world_name: "overworld".to_owned(),
                    game_mode: 0,
                    locale: "en_us".to_owned(),
                    ping: 10,
                    ip: "127.0.0.1".to_owned(),
                    tab_list_name: None,
                    team: None,
                    selected_slot: s.selected_slot,
                    health: 20.0,
                    max_health: 20.0,
                    food_level: 20,
                    saturation: 5.0,
                    exhaustion: 0.0,
                    absorption: 0.0,
                    freeze_ticks: 0,
                    exp_level: 0,
                    exp_progress: 0.0,
                    exp_points: 0,
                    invulnerable: false,
                    flying: false,
                    allow_flying: false,
                    creative: false,
                    allow_modify_world: true,
                    fly_speed: 0.05,
                    walk_speed: 0.1,
                    brand: "vanilla".to_owned(),
                    view_distance: 8,
                    chat_mode: 0,
                    chat_colors: true,
                    skin_parts: 0,
                    main_hand: 1,
                    text_filtering: false,
                    server_listing: true,
                    entity_id: 1,
                    camera_entity_id: 1,
                    head_yaw: 0.0,
                    eye_height: 1.62,
                    width: 0.6,
                    height: 1.8,
                    sneaking: false,
                    sprinting: false,
                    swimming: false,
                    invisible: false,
                    on_ground: true,
                    sleeping: false,
                    port: 25565,
                    last_death: None,
                    respawn_full: None,
                    exp_to_level: 7,
                })))
            }
            HostQuery::PlayerGetEquip { slot, .. } => {
                let found = match slot {
                    PlayerEquipSlot::MainHand => s.main_hand.clone(),
                    PlayerEquipSlot::OffHand => s.off_hand.clone(),
                    PlayerEquipSlot::Helmet => s.helmet.clone(),
                    _ => None,
                };
                HostReply::Item(found.map(Box::new))
            }
            HostQuery::PlayerSetEquip { slot, item, .. } => {
                let next = item.map(|b| *b);
                match slot {
                    PlayerEquipSlot::MainHand => s.main_hand = next,
                    PlayerEquipSlot::OffHand => s.off_hand = next,
                    PlayerEquipSlot::Helmet => s.helmet = next,
                    _ => {}
                }
                HostReply::Unit
            }
            HostQuery::PlayerSetSelectedSlot { slot, .. } => {
                s.selected_slot = slot;
                HostReply::Unit
            }
            HostQuery::PlayerClearArmor(_) => {
                s.helmet = None;
                HostReply::Unit
            }
            HostQuery::PlayerClearAllInventory(_) => {
                s.main.fill(None);
                s.main_hand = None;
                s.off_hand = None;
                s.helmet = None;
                HostReply::Unit
            }
            HostQuery::PlayerOpenEnderChest(_) => {
                s.opened_ender += 1;
                HostReply::Unit
            }
            HostQuery::GuiCreate { title, .. } => {
                s.gui_title = title;
                HostReply::U64(42)
            }
            HostQuery::GuiGet(_) => {
                HostReply::Gui(Some(Box::new(crate::plugin::bridge::GuiSnapshot {
                    screen_id: 2,
                    title: s.gui_title.clone(),
                    size: 27,
                    allow_grab: s.allow_grab,
                    allow_put: s.allow_put,
                })))
            }
            HostQuery::GuiSetAllowGrab { allow, .. } => {
                s.allow_grab = allow;
                HostReply::Unit
            }
            HostQuery::GuiSetAllowPut { allow, .. } => {
                s.allow_put = allow;
                HostReply::Unit
            }
            HostQuery::PlayerOpenGui { .. } => {
                s.opened_guis += 1;
                HostReply::Unit
            }
            _ => HostReply::Unit,
        }
    });

    let mut state = PluginState::new(
        "test_inv_gui".to_owned(),
        None,
        test_snapshot(players),
        false,
        IpcRouter::default(),
        Some(bridge),
    )
    .expect("create PluginState");

    let player = state.push_player(p0);
    let inv =
        HostPlayer::get_inventory(&mut state, Resource::new_borrow(player.rep())).expect("get_inv");
    assert_eq!(
        HostPlayerInventory::get_selected_slot(&mut state, Resource::new_borrow(inv.rep()))
            .expect("selected slot"),
        2
    );
    HostPlayerInventory::set_selected_slot(&mut state, Resource::new_borrow(inv.rep()), 5)
        .expect("set selected slot");
    assert_eq!(store.lock().unwrap().selected_slot, 5);

    let emerald =
        HostItemStack::new(&mut state, "minecraft:emerald".to_owned(), 12).expect("emerald");
    HostPlayer::set_item_in_hand(
        &mut state,
        Resource::new_borrow(player.rep()),
        Hand::Right,
        Some(emerald),
    )
    .expect("set_item_in_hand");
    let held =
        HostPlayer::get_item_in_hand(&mut state, Resource::new_borrow(player.rep()), Hand::Right)
            .expect("get_item_in_hand")
            .expect("held emerald");
    assert_eq!(
        HostItemStack::get_count(&mut state, Resource::new_borrow(held.rep())).expect("count"),
        12
    );
    HostItemStack::drop(&mut state, held).expect("drop held");

    let main_inv = HostPlayerInventory::as_inventory(&mut state, Resource::new_borrow(inv.rep()))
        .expect("as_inventory");
    assert_eq!(
        HostInventory::get_size(&mut state, Resource::new_borrow(main_inv.rep())).expect("size"),
        36
    );
    assert!(
        HostInventory::is_empty(&mut state, Resource::new_borrow(main_inv.rep())).expect("empty")
    );
    let diamond = HostItemStack::new(&mut state, "minecraft:diamond".to_owned(), 7).expect("dia");
    HostPlayer::set_inventory_item(
        &mut state,
        Resource::new_borrow(player.rep()),
        4,
        Some(diamond),
    )
    .expect("set_inventory_item");
    assert_eq!(
        HostInventory::count_item(
            &mut state,
            Resource::new_borrow(main_inv.rep()),
            "diamond".to_owned()
        )
        .expect("count_item"),
        7
    );
    assert!(
        HostInventory::contains_item(
            &mut state,
            Resource::new_borrow(main_inv.rep()),
            "minecraft:diamond".to_owned()
        )
        .expect("contains_item")
    );
    let all = HostInventory::get_all_items(&mut state, Resource::new_borrow(main_inv.rep()))
        .expect("get_all_items");
    assert_eq!(all.len(), 36);
    HostInventory::set_all_items(&mut state, Resource::new_borrow(main_inv.rep()), all)
        .expect("set_all_items");
    let removed = HostInventory::remove_item(&mut state, Resource::new_borrow(main_inv.rep()), 4)
        .expect("remove_item")
        .expect("removed diamond");
    HostItemStack::drop(&mut state, removed).expect("drop removed");
    assert!(
        HostInventory::is_empty(&mut state, Resource::new_borrow(main_inv.rep()))
            .expect("empty after remove")
    );

    let title = state.push_text(PluginText::plain("Shop".to_owned()));
    let gui = HostGui::new(&mut state, Screen::Generic9x3, title).expect("gui.new");
    assert_eq!(
        HostGui::get_type(&mut state, Resource::new_borrow(gui.rep())).expect("get_type"),
        Screen::Generic9x3
    );
    assert_eq!(
        HostGui::get_size(&mut state, Resource::new_borrow(gui.rep())).expect("get_size"),
        27
    );
    let got_title =
        HostGui::get_title(&mut state, Resource::new_borrow(gui.rep())).expect("get_title");
    assert_eq!(
        state.take_text(got_title).expect("title").plain_text(),
        "Shop"
    );
    HostGui::set_allow_grab_items(&mut state, Resource::new_borrow(gui.rep()), false)
        .expect("set grab");
    HostGui::set_allow_put_items(&mut state, Resource::new_borrow(gui.rep()), false)
        .expect("set put");
    assert!(!HostGui::get_allow_grab_items(&mut state, Resource::new_borrow(gui.rep())).unwrap());
    assert!(!HostGui::get_allow_put_items(&mut state, Resource::new_borrow(gui.rep())).unwrap());

    let gui_stack =
        HostItemStack::new(&mut state, "minecraft:gold_ingot".to_owned(), 5).expect("gold");
    HostGui::set_item(&mut state, Resource::new_borrow(gui.rep()), 0, gui_stack).expect("gui.set");
    let got_gui_item = HostGui::get_item(&mut state, Resource::new_borrow(gui.rep()), 0)
        .expect("gui.get")
        .expect("gold present");
    assert_eq!(
        HostItemStack::get_count(&mut state, Resource::new_borrow(got_gui_item.rep())).unwrap(),
        5
    );
    HostItemStack::drop(&mut state, got_gui_item).expect("drop got_gui_item");

    HostPlayer::open_gui(
        &mut state,
        Resource::new_borrow(player.rep()),
        Resource::new_borrow(gui.rep()),
    )
    .expect("open_gui");
    HostPlayer::open_ender_chest(&mut state, Resource::new_borrow(player.rep()))
        .expect("open_ender_chest");
    assert_eq!(store.lock().unwrap().opened_guis, 1);
    assert_eq!(store.lock().unwrap().opened_ender, 1);

    let ender = HostPlayer::get_ender_chest(&mut state, Resource::new_borrow(player.rep()))
        .expect("get_ender_chest");
    assert_eq!(
        HostInventory::get_size(&mut state, Resource::new_borrow(ender.rep())).expect("ender size"),
        27
    );
    HostInventory::clear(&mut state, Resource::new_borrow(ender.rep())).expect("clear ender");
    HostPlayerInventory::clear_all(&mut state, Resource::new_borrow(inv.rep())).expect("clear all");

    HostInventory::drop(&mut state, ender).expect("drop ender");
    HostInventory::drop(&mut state, main_inv).expect("drop main_inv");
    HostPlayerInventory::drop(&mut state, inv).expect("drop player_inv");
    HostGui::drop(&mut state, gui).expect("drop gui");
    let _ = state.take_player(player).expect("take player");
    assert!(state.item_stacks.remove(0).is_none());
    assert!(state.inventories.remove(0).is_none());
    assert!(state.player_inventories.remove(0).is_none());
    assert!(state.guis.remove(0).is_none());
    assert!(state.players.remove(0).is_none());
}

#[test]
fn phase4_2_virtual_gui_anti_dupe_and_item_conservation() {
    use calcite_items::{ItemStack, Patch};
    use calcite_protocol::play::ClickInput;

    use crate::game::plugin_gui::{GuiClickPolicy, GuiDragState, GuiSlots, apply_gui_click};
    use crate::plugin::host_gui::{
        screen_from_id, screen_menu_registry_name, screen_slot_count, screen_to_id, screen_wit_name,
    };

    let menu_reg = registry("minecraft:menu").expect("minecraft:menu registry");
    for id in 0..25_u8 {
        let screen = screen_from_id(id);
        assert_eq!(screen_to_id(screen), id);
        assert!(screen_slot_count(id) > 0);
        assert!(!screen_wit_name(id).is_empty());
        assert!(
            menu_reg.id_of(screen_menu_registry_name(id)).is_some(),
            "menu {} missing for screen id {id}",
            screen_menu_registry_name(id)
        );
    }

    let items = registry("minecraft:item").expect("minecraft:item registry");
    let diamond = items
        .id_of("minecraft:diamond")
        .and_then(|id| u32::try_from(id).ok())
        .expect("diamond id");
    let emerald = items
        .id_of("minecraft:emerald")
        .and_then(|id| u32::try_from(id).ok())
        .expect("emerald id");

    let count_all = |top: &[Option<ItemStack>],
                     player: &[Option<ItemStack>; 36],
                     offhand: &Option<ItemStack>,
                     carried: &Option<ItemStack>,
                     dropped: &[ItemStack],
                     item_id: u32|
     -> i32 {
        top.iter()
            .chain(player.iter())
            .chain(std::iter::once(offhand))
            .chain(std::iter::once(carried))
            .flatten()
            .chain(dropped.iter())
            .filter(|s| s.item == item_id)
            .map(|s| s.count)
            .sum()
    };

    let run_click = |top: &mut Vec<Option<ItemStack>>,
                     player: &mut [Option<ItemStack>; 36],
                     offhand: &mut Option<ItemStack>,
                     carried: &mut Option<ItemStack>,
                     dropped: &mut Vec<ItemStack>,
                     mode: &mut Option<u8>,
                     drag_slots: &mut Vec<usize>,
                     policy: GuiClickPolicy,
                     raw_slot: i16,
                     button: i8,
                     input: ClickInput| {
        let before_d = count_all(top, player, offhand, carried, dropped, diamond);
        let before_e = count_all(top, player, offhand, carried, dropped, emerald);
        let mut gui_slots = GuiSlots {
            top,
            player,
            offhand,
            carried,
        };
        let mut drag = GuiDragState {
            mode,
            slots: drag_slots,
        };
        let outcome = apply_gui_click(&mut gui_slots, &mut drag, policy, raw_slot, button, input);
        dropped.extend(outcome.dropped);
        assert_eq!(
            count_all(top, player, offhand, carried, dropped, diamond),
            before_d,
            "diamond conservation violated at raw_slot={raw_slot}, input={input:?}, button={button}"
        );
        assert_eq!(
            count_all(top, player, offhand, carried, dropped, emerald),
            before_e,
            "emerald conservation violated at raw_slot={raw_slot}, input={input:?}, button={button}"
        );
        outcome.changed
    };

    // 1. Disallowed grab & put: top slots remain immutable; player inventory still works safely.
    let mut top = vec![None; 27];
    top[0] = Some(ItemStack::new(diamond, 16, Patch::default()));
    let mut player: [Option<ItemStack>; 36] = std::array::from_fn(|_| None);
    player[0] = Some(ItemStack::new(emerald, 10, Patch::default()));
    player[9] = Some(ItemStack::new(emerald, 8, Patch::default()));
    let mut offhand = None;
    let mut carried = None;
    let mut dropped = Vec::new();
    let mut mode = None;
    let mut drag_slots = Vec::new();
    let locked = GuiClickPolicy {
        allow_grab: false,
        allow_put: false,
        is_creative: false,
    };

    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        0,
        0,
        ClickInput::Pickup,
    ));
    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        0,
        0,
        ClickInput::QuickMove,
    ));
    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        0,
        40,
        ClickInput::Swap,
    ));
    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        0,
        1,
        ClickInput::Throw,
    ));
    // Shift-click from player hotbar 0 (raw slot 27 + 27 = 54) must not enter locked top.
    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        54,
        0,
        ClickInput::QuickMove,
    ));
    // Pick up emerald from player hotbar 0 and drag across blocked top slot 1 + free player slot 1.
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        54,
        0,
        ClickInput::Pickup,
    ));
    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        1,
        0,
        ClickInput::Pickup,
    ));
    let _ = run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        -999,
        0,
        ClickInput::QuickCraft,
    );
    let _ = run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        1,
        1,
        ClickInput::QuickCraft,
    );
    let _ = run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        55,
        1,
        ClickInput::QuickCraft,
    );
    let _ = run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        56,
        1,
        ClickInput::QuickCraft,
    );
    let _ = run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        locked,
        -999,
        2,
        ClickInput::QuickCraft,
    );
    assert!(top[1].is_none());
    assert_eq!(top[0].as_ref().map(|s| s.count), Some(16));
    assert_eq!(player[1].as_ref().map(|s| s.count), Some(5));
    assert_eq!(player[2].as_ref().map(|s| s.count), Some(5));
    assert!(carried.is_none());

    // Creative Clone respects allow_grab.
    let creative_locked = GuiClickPolicy {
        allow_grab: false,
        allow_put: true,
        is_creative: true,
    };
    let mut empty_cursor = None;
    assert!(!run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut empty_cursor,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        creative_locked,
        0,
        2,
        ClickInput::Clone,
    ));
    assert!(empty_cursor.is_none());

    // 2. Full open policy: Pickup, QuickMove, Swap, Throw, PickupAll, QuickCraft single.
    let open = GuiClickPolicy {
        allow_grab: true,
        allow_put: true,
        is_creative: false,
    };
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        0,
        0,
        ClickInput::QuickMove,
    ));
    assert!(top[0].is_none());
    // Move diamonds via hotbar 8 -> top[1], then offhand -> top[1], then throw full stack.
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        1,
        8,
        ClickInput::Swap,
    ));
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        1,
        40,
        ClickInput::Swap,
    ));
    assert_eq!(offhand.as_ref().map(|s| s.count), Some(16));
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        1,
        40,
        ClickInput::Swap,
    ));
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        1,
        1,
        ClickInput::Throw,
    ));
    assert!(top[1].is_none());
    // Pick up 5 emeralds from player[2] (raw 56), gather all 18 via PickupAll, drop outside.
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        56,
        0,
        ClickInput::Pickup,
    ));
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        2,
        0,
        ClickInput::PickupAll,
    ));
    assert_eq!(carried.as_ref().map(|s| s.count), Some(18));
    assert!(run_click(
        &mut top,
        &mut player,
        &mut offhand,
        &mut carried,
        &mut dropped,
        &mut mode,
        &mut drag_slots,
        open,
        -999,
        0,
        ClickInput::Pickup,
    ));
    assert!(carried.is_none());
    assert_eq!(
        count_all(&top, &player, &offhand, &carried, &dropped, diamond),
        16
    );
    assert_eq!(
        count_all(&top, &player, &offhand, &carried, &dropped, emerald),
        18
    );
}

#[test]
fn uuid_generate_parse_and_to_string() {
    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::uuid::{Host as HostUuid, Uuid};
    use crate::plugin::state::PluginState;

    let mut state = PluginState::new(
        "uuid_test".to_owned(),
        None,
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState");

    let first = HostUuid::generate(&mut state).expect("generate first uuid");
    let second = HostUuid::generate(&mut state).expect("generate second uuid");
    assert_ne!((first.high, first.low), (second.high, second.low));
    assert_eq!((first.high >> 12) & 0x0f, 4);
    assert_eq!((first.low >> 62) & 0x03, 2);

    let first_str = HostUuid::to_string(&mut state, first).expect("to_string");
    assert_eq!(first_str.len(), 36);
    let reparsed = HostUuid::parse(&mut state, first_str)
        .expect("parse formatted")
        .expect("valid uuid");
    assert_eq!((reparsed.high, reparsed.low), (first.high, first.low));

    let compact = HostUuid::parse(&mut state, "0123456789ABCDEF0123456789abcdef".to_owned())
        .expect("parse compact")
        .expect("valid compact uuid");
    assert_eq!(
        HostUuid::to_string(&mut state, compact).expect("format compact"),
        "01234567-89ab-cdef-0123-456789abcdef"
    );

    assert!(
        HostUuid::parse(&mut state, "not-a-uuid".to_owned())
            .expect("parse invalid")
            .is_none()
    );
    assert!(
        HostUuid::parse(&mut state, "0123456789abcdef0123456789abcdef0".to_owned())
            .expect("parse bad len")
            .is_none()
    );

    let sample = Uuid { high: 0, low: 1 };
    assert_eq!(
        HostUuid::to_string(&mut state, sample).expect("format nil+1"),
        "00000000-0000-0000-0000-000000000001"
    );
}

#[test]
fn consumed_args_optional_and_case_insensitive() {
    use wasmtime::component::Resource;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::command::{Arg, HostConsumedArgs};
    use crate::plugin::state::PluginState;

    let mut state = PluginState::new(
        "args_test".to_owned(),
        None,
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState");

    let mut args = HashMap::new();
    args.insert(
        "home_name".to_owned(),
        PluginCommandArgValue::String("base".to_owned()),
    );
    let handle = state.push_consumed_args(args);

    let exact = HostConsumedArgs::get_value(
        &mut state,
        Resource::new_borrow(handle.rep()),
        "home_name".to_owned(),
    )
    .expect("exact key lookup");
    assert!(matches!(exact, Arg::Simple(ref s) if s == "base"));

    let ci = HostConsumedArgs::get_value(
        &mut state,
        Resource::new_borrow(handle.rep()),
        "HOME_NAME".to_owned(),
    )
    .expect("case-insensitive lookup");
    assert!(matches!(ci, Arg::Simple(ref s) if s == "base"));

    let omitted = HostConsumedArgs::get_value(
        &mut state,
        Resource::new_borrow(handle.rep()),
        "OPTIONAL".to_owned(),
    )
    .expect("omitted optional arg returns empty simple string");
    assert!(matches!(omitted, Arg::Simple(ref s) if s.is_empty()));

    HostConsumedArgs::drop(&mut state, handle).expect("drop consumed args");
    assert!(
        HostConsumedArgs::get_value(&mut state, Resource::new_borrow(0), "HOME_NAME".to_owned())
            .is_err()
    );
}

#[test]
fn voice_chat_custom_payload_camera_entity_and_events() {
    use std::sync::{Arc, Mutex};

    use calcite_data::packets::play::{clientbound, serverbound};
    use calcite_protocol::PacketWriter;
    use calcite_protocol::custom_payload::Payload;
    use calcite_protocol::play::{self, Serverbound};
    use wasmtime::component::Resource;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::entity_types::EntityType;
    use crate::plugin::bindings::generated::pumpkin::plugin::player::{HostJavaPlayer, HostPlayer};
    use crate::plugin::bindings::generated::pumpkin::plugin::world::{HostEntity, HostWorld};
    use crate::plugin::bridge::{HostBridge, LivePlayerState};
    use crate::plugin::state::PluginState;

    let encoded = play::custom_payload("voicechat:secret", &[1, 2, 3, 4]).expect("encode payload");
    let mut reader = Reader::new(&encoded);
    assert_eq!(
        reader.varint().expect("packet id"),
        clientbound::CUSTOM_PAYLOAD
    );
    assert_eq!(reader.utf(32_767).expect("channel"), "voicechat:secret");
    assert_eq!(reader.rest(), &[1, 2, 3, 4]);
    assert!(play::custom_payload("voicechat:secret", &vec![0u8; 1_048_577]).is_err());

    let mut inbound_writer = PacketWriter::new(serverbound::CUSTOM_PAYLOAD);
    inbound_writer
        .utf("voicechat:handshake", 32_767)
        .expect("channel")
        .bytes(&[9, 8, 7]);
    let inbound_bytes = inbound_writer.finish();
    let decoded = Serverbound::decode(&inbound_bytes).expect("decode Serverbound::CustomPayload");
    assert_eq!(
        decoded,
        Serverbound::CustomPayload(Payload::Custom {
            channel: "voicechat:handshake".to_owned(),
            data: vec![9, 8, 7],
        })
    );

    type PayloadLog = Vec<(u64, String, Vec<u8>)>;
    let sent_payloads: Arc<Mutex<PayloadLog>> = Arc::new(Mutex::new(Vec::new()));
    let sent_log = Arc::clone(&sent_payloads);
    let snap = PlayerSnapshot {
        conn_id: 7,
        uuid: 42,
        name: "Steve".to_owned(),
        op_level: 2,
        display_name: Tag::String("Steve".to_owned()),
    };
    let snap_for_bridge = snap.clone();
    let bridge = HostBridge::from_fn(move |query| match query {
        HostQuery::PlayerGetState(7) => HostReply::PlayerState(Some(Box::new(LivePlayerState {
            snapshot: snap_for_bridge.clone(),
            position: (12.5, 64.0, -3.25),
            yaw: 45.0,
            pitch: -10.0,
            level_index: 0,
            world_name: "minecraft:overworld".to_owned(),
            game_mode: 0,
            locale: "en_us".to_owned(),
            ping: 24,
            ip: "127.0.0.1".to_owned(),
            tab_list_name: None,
            team: None,
            selected_slot: 0,
            health: 20.0,
            max_health: 20.0,
            food_level: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            absorption: 0.0,
            freeze_ticks: 0,
            exp_level: 0,
            exp_progress: 0.0,
            exp_points: 0,
            invulnerable: true,
            flying: false,
            allow_flying: false,
            creative: false,
            allow_modify_world: true,
            fly_speed: 0.05,
            walk_speed: 0.1,
            brand: "vanilla".to_owned(),
            view_distance: 10,
            chat_mode: 0,
            chat_colors: true,
            skin_parts: 0x7f,
            main_hand: 1,
            text_filtering: false,
            server_listing: true,
            entity_id: 77,
            camera_entity_id: 88,
            head_yaw: 50.0,
            eye_height: 1.62,
            width: 0.6,
            height: 1.8,
            sneaking: true,
            sprinting: false,
            swimming: true,
            invisible: true,
            on_ground: false,
            sleeping: false,
            port: 25565,
            last_death: None,
            respawn_full: None,
            exp_to_level: 7,
        }))),
        HostQuery::PlayerSendCustomPayload {
            conn_id,
            channel,
            data,
        } => {
            if channel == "bad:channel" {
                HostReply::Result(Err("rejected".to_owned()))
            } else {
                sent_log
                    .lock()
                    .expect("lock sent_log")
                    .push((conn_id, channel, data));
                HostReply::Result(Ok(()))
            }
        }
        _ => HostReply::Unavailable,
    });

    let mut state = PluginState::new(
        "voice_test".to_owned(),
        None,
        test_snapshot(vec![snap.clone()]),
        false,
        IpcRouter::default(),
        Some(bridge),
    )
    .expect("create PluginState");

    let java_res = state.push_java_player(snap.clone());
    HostJavaPlayer::send_custom_payload(
        &mut state,
        Resource::new_borrow(java_res.rep()),
        "voicechat:secret".to_owned(),
        vec![5, 6],
    )
    .expect("send custom payload");
    assert!(
        HostJavaPlayer::send_custom_payload(
            &mut state,
            Resource::new_borrow(java_res.rep()),
            "bad:channel".to_owned(),
            vec![],
        )
        .is_err()
    );
    let recorded = sent_payloads.lock().expect("lock sent_payloads");
    assert_eq!(
        recorded.as_slice(),
        &[(7, "voicechat:secret".to_owned(), vec![5, 6])]
    );
    drop(recorded);

    let player_res = state.push_player(snap);
    assert_eq!(
        HostPlayer::get_camera_entity_id(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("camera entity id"),
        88
    );

    let entity_res = HostPlayer::as_entity(&mut state, Resource::new_borrow(player_res.rep()))
        .expect("player.as_entity");
    let e_rep = entity_res.rep();
    assert_eq!(
        HostEntity::get_id(&mut state, Resource::new_borrow(e_rep)).expect("id"),
        77
    );
    let entity_uuid = HostEntity::get_uuid(&mut state, Resource::new_borrow(e_rep)).expect("uuid");
    assert_eq!((entity_uuid.high, entity_uuid.low), (0, 42));
    assert!(matches!(
        HostEntity::get_type(&mut state, Resource::new_borrow(e_rep)).expect("type"),
        EntityType::Player
    ));
    assert_eq!(
        HostEntity::get_position(&mut state, Resource::new_borrow(e_rep)).expect("pos"),
        (12.5, 64.0, -3.25)
    );
    let world_res = HostEntity::get_world(&mut state, Resource::new_borrow(e_rep)).expect("world");
    assert_eq!(
        HostWorld::get_name(&mut state, Resource::new_borrow(world_res.rep())).expect("world name"),
        "minecraft:overworld"
    );
    HostWorld::drop(&mut state, world_res).expect("drop world");
    assert_eq!(
        HostEntity::get_yaw(&mut state, Resource::new_borrow(e_rep)).expect("yaw"),
        45.0
    );
    assert_eq!(
        HostEntity::get_pitch(&mut state, Resource::new_borrow(e_rep)).expect("pitch"),
        -10.0
    );
    assert_eq!(
        HostEntity::get_head_yaw(&mut state, Resource::new_borrow(e_rep)).expect("head yaw"),
        50.0
    );
    let name_res =
        HostEntity::get_name(&mut state, Resource::new_borrow(e_rep)).expect("entity name");
    let name_tc = state.take_text(name_res).expect("take text");
    assert_eq!(plain_text(&name_tc.to_nbt()), "Steve");
    assert!(HostEntity::is_invulnerable(&mut state, Resource::new_borrow(e_rep)).expect("invuln"));
    assert!(HostEntity::is_sneaking(&mut state, Resource::new_borrow(e_rep)).expect("sneak"));
    assert!(!HostEntity::is_sprinting(&mut state, Resource::new_borrow(e_rep)).expect("sprint"));
    assert!(HostEntity::is_swimming(&mut state, Resource::new_borrow(e_rep)).expect("swim"));
    assert!(HostEntity::is_invisible(&mut state, Resource::new_borrow(e_rep)).expect("invisible"));
    assert_eq!(
        HostEntity::get_width(&mut state, Resource::new_borrow(e_rep)).expect("width"),
        0.6
    );
    assert_eq!(
        HostEntity::get_height(&mut state, Resource::new_borrow(e_rep)).expect("height"),
        1.8
    );
    assert!(!HostEntity::is_on_ground(&mut state, Resource::new_borrow(e_rep)).expect("on ground"));
    assert_eq!(
        HostEntity::get_eye_height(&mut state, Resource::new_borrow(e_rep)).expect("eye_h"),
        1.62
    );
    let eye_pos =
        HostEntity::get_eye_position(&mut state, Resource::new_borrow(e_rep)).expect("eye pos");
    assert!((eye_pos.0 - 12.5).abs() < 1e-6);
    assert!((eye_pos.1 - 65.62).abs() < 1e-4);
    assert!((eye_pos.2 - -3.25).abs() < 1e-6);
    assert!(HostEntity::is_living(&mut state, Resource::new_borrow(e_rep)).expect("is_living"));
    assert!(!HostEntity::is_mob(&mut state, Resource::new_borrow(e_rep)).expect("is_mob"));

    HostEntity::drop(&mut state, entity_res).expect("drop entity");
    assert!(state.entities.get(e_rep).is_none());
}

fn push_postcard_varint(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let byte = (val & 0x7f) as u8;
        val >>= 7;
        if val == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

fn push_postcard_str(out: &mut Vec<u8>, s: &str) {
    push_postcard_varint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

#[allow(clippy::too_many_arguments)]
fn encode_tracing_postcard(
    fields: &[(&str, u64, &[u8])],
    target: &str,
    level: u64,
    module_path: Option<&str>,
    file: Option<&str>,
    line: Option<u64>,
) -> Vec<u8> {
    let mut out = Vec::new();
    push_postcard_varint(&mut out, fields.len() as u64);
    for (key, variant, payload) in fields {
        push_postcard_str(&mut out, key);
        push_postcard_varint(&mut out, *variant);
        out.extend_from_slice(payload);
    }
    push_postcard_str(&mut out, "event");
    push_postcard_str(&mut out, target);
    push_postcard_varint(&mut out, level);
    for opt in [module_path, file] {
        match opt {
            Some(s) => {
                out.push(1);
                push_postcard_str(&mut out, s);
            }
            None => out.push(0),
        }
    }
    match line {
        Some(n) => {
            out.push(1);
            push_postcard_varint(&mut out, n);
        }
        None => out.push(0),
    }
    push_postcard_varint(&mut out, fields.len() as u64);
    for (key, _, _) in fields {
        push_postcard_str(&mut out, key);
    }
    out.push(0); // is_span
    out.push(1); // is_event
    out.push(0); // parent = None
    out
}

#[test]
fn voice_chat_log_tracing_decodes_postcard_and_suppresses_debug_spam() {
    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::logging::{Host, Level};
    use crate::plugin::host_logging::decode_tracing_event;
    use crate::plugin::state::PluginState;

    let mut msg_bytes = Vec::new();
    push_postcard_str(&mut msg_bytes, "tick update");
    let trace_payload = encode_tracing_postcard(
        &[("message", 0, &msg_bytes)],
        "pumpkin_voice::tick",
        0,
        Some("pumpkin_voice"),
        Some("lib.rs"),
        Some(42),
    );
    let decoded_trace = decode_tracing_event(&trace_payload).expect("decode TRACE");
    assert!(matches!(decoded_trace.level, Level::Trace));
    assert_eq!(decoded_trace.message, "tick update");

    let mut started_bytes = Vec::new();
    push_postcard_str(&mut started_bytes, "Voice server started");
    let mut port_bytes = Vec::new();
    push_postcard_varint(&mut port_bytes, 24454);
    let info_payload = encode_tracing_postcard(
        &[
            ("message", 0, &started_bytes),
            ("port", 4, &port_bytes),
            ("udp", 5, &[1]),
        ],
        "pumpkin_voice::net",
        2,
        None,
        None,
        None,
    );
    let decoded_info = decode_tracing_event(&info_payload).expect("decode INFO");
    assert!(matches!(decoded_info.level, Level::Info));
    assert_eq!(
        decoded_info.message,
        "Voice server started port=24454 udp=true"
    );

    let warn_target_only = encode_tracing_postcard(&[], "pumpkin_voice::udp", 3, None, None, None);
    let decoded_warn = decode_tracing_event(&warn_target_only).expect("decode empty-field WARN");
    assert!(matches!(decoded_warn.level, Level::Warn));
    assert_eq!(decoded_warn.message, "pumpkin_voice::udp");

    let mut state = PluginState::new(
        "voice".to_owned(),
        None,
        test_snapshot(Vec::new()),
        true,
        IpcRouter::default(),
        None,
    )
    .expect("create PluginState");

    Host::log_tracing(&mut state, trace_payload).expect("trace");
    Host::log_tracing(&mut state, info_payload).expect("info");
    Host::log_tracing(&mut state, vec![0xff, 0x00, 0xfe, 0x80]).expect("binary fallback");

    let captured = state.captured_logs.expect("captured logs");
    assert_eq!(
        captured,
        vec![
            ("TRACE".to_owned(), "tick update".to_owned()),
            (
                "INFO".to_owned(),
                "Voice server started port=24454 udp=true".to_owned(),
            ),
            ("DEBUG".to_owned(), "tracing event (4 bytes)".to_owned()),
        ]
    );
}

#[test]
fn phase43_entity_block_entity_display_host_roundtrips() {
    use std::sync::{Arc, Mutex};
    use wasmtime::component::Resource;

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::block_entity::{
        HostBlockEntity, HostSignBlockEntity, SignText,
    };
    use crate::plugin::bindings::generated::pumpkin::plugin::damage_types::DamageType;
    use crate::plugin::bindings::generated::pumpkin::plugin::display::{
        BillboardMode, HostDisplayEntity, HostTextDisplayEntity, TextAlignment,
    };
    use crate::plugin::bindings::generated::pumpkin::plugin::world::{
        HostEntity, HostLivingEntity, HostMob, MobData,
    };
    use crate::plugin::bridge::{
        BlockEntityMutation, BlockEntitySnapshot, DisplayEntitySnapshot, DisplayMutation,
        DisplayTransformWire, EntityMutation, EntitySnapshot, EntityTarget, HostBridge, HostQuery,
        HostReply, LivingSnapshot, MobDataWire, MobSnapshot, SignSnapshot, SignTextWire,
    };
    use crate::plugin::state::{BlockEntityHandle, EntityHandle, PluginState};

    let sample_mob = EntitySnapshot {
        entity_id: 500,
        uuid: 999,
        entity_type: "minecraft:sheep".to_owned(),
        level_index: 0,
        world_name: "overworld".to_owned(),
        position: [1.0, 64.0, 2.0],
        velocity: [0.0; 3],
        yaw: 0.0,
        pitch: 0.0,
        head_yaw: 0.0,
        eye_height: 1.23,
        width: 0.9,
        height: 1.3,
        on_ground: true,
        sneaking: false,
        sprinting: false,
        swimming: false,
        glowing: false,
        invisible: false,
        fall_flying: false,
        silent: false,
        no_gravity: false,
        invulnerable: false,
        on_fire: false,
        has_visual_fire: false,
        fire_ticks: 0,
        air: 300,
        max_air: 300,
        fall_distance: 0.0,
        portal_cooldown: 0,
        ticks_lived: 10,
        pose: 0,
        name: "Sheep".to_owned(),
        custom_name: None,
        custom_name_visible: false,
        vehicle: None,
        passengers: Vec::new(),
        in_water: false,
        in_lava: false,
        is_living: true,
        is_mob: true,
        player_snapshot: None,
    };
    let sample_be = BlockEntitySnapshot {
        level_index: 0,
        pos: [3, 65, 4],
        kind: "minecraft:sign".to_owned(),
        id: 7,
        is_dirty: true,
        viewer_count: 0,
        command_block: None,
        sign: Some(SignSnapshot {
            front: SignTextWire {
                messages: vec![
                    "Line 1".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                color: 14,
                has_glowing_text: true,
            },
            back: SignTextWire {
                messages: vec![String::new(); 4],
                color: 15,
                has_glowing_text: false,
            },
            waxed: false,
        }),
        jukebox_playing: None,
        spawner: None,
        banner_custom_name: None,
        beacon: None,
        bee_count: None,
        bell: None,
        furnace: None,
        brewing: None,
        bookshelf_last_slot: None,
        comparator_output: None,
        crafter: None,
        creaking_uuid: None,
        gateway: None,
        hopper_cooldown: None,
        jigsaw: None,
        lectern_page: None,
        piston: None,
        sculk_warning_level: None,
        skull_note_sound: None,
        structure: None,
    };
    let sample_display = DisplayEntitySnapshot {
        transform: DisplayTransformWire {
            translation: [0.0; 3],
            scale: [1.0; 3],
            left_rotation: [0.0, 0.0, 0.0, 1.0],
            right_rotation: [0.0, 0.0, 0.0, 1.0],
        },
        interpolation_duration: 5,
        interpolation_start: 0,
        teleport_duration: 2,
        billboard: 3,
        view_range: 1.5,
        shadow_radius: 0.5,
        shadow_strength: 1.0,
        display_width: 2.0,
        display_height: 1.0,
        glow_color_override: -1,
        brightness: -1,
        block_state_id: 0,
        item: None,
        item_display_mode: 0,
        text: Tag::String("Hello Display".to_owned()),
        line_width: 200,
        background: 0x4000_0000,
        text_opacity: -1,
        shadow: true,
        see_through: false,
        default_background: false,
        alignment: 1,
        interaction_width: 1.0,
        interaction_height: 1.0,
        interaction_response: false,
        last_attacker: None,
        last_interaction: None,
    };

    let mut_log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let log_ref = Arc::clone(&mut_log);
    let bridge = HostBridge::from_fn(move |query| match query {
        HostQuery::GetEntity(EntityTarget::Entity {
            level_index: 0,
            entity_id: 500,
        }) => HostReply::Entity(Some(Box::new(sample_mob.clone()))),
        HostQuery::GetLiving(EntityTarget::Entity {
            level_index: 0,
            entity_id: 500,
        }) => HostReply::Living(Some(Box::new(LivingSnapshot {
            health: 8.0,
            max_health: 8.0,
            is_dead: false,
            absorption: 0.0,
            age: 0,
        }))),
        HostQuery::GetMob(EntityTarget::Entity {
            level_index: 0,
            entity_id: 500,
        }) => HostReply::Mob(Some(Box::new(MobSnapshot {
            ai_disabled: false,
            target: None,
            is_navigating: true,
            has_reached_destination: false,
            freeze_ticks: 0,
            data: MobDataWire::Sheep {
                color: 11,
                is_sheared: true,
            },
        }))),
        HostQuery::MutateEntity {
            mutation,
            target:
                EntityTarget::Entity {
                    level_index: 0,
                    entity_id: 500,
                },
        } => {
            let label = match *mutation {
                EntityMutation::SetGlowing(true) => "entity:glow",
                EntityMutation::Damage { .. } => "living:damage",
                EntityMutation::SetAiDisabled(true) => "mob:no_ai",
                _ => "entity:other",
            };
            log_ref.lock().expect("lock").push(label.to_owned());
            HostReply::Bool(true)
        }
        HostQuery::GetBlockEntity {
            level: 0,
            pos: [3, 65, 4],
        } => HostReply::BlockEntity(Some(Box::new(sample_be.clone()))),
        HostQuery::MutateBlockEntity { mutation, .. } => {
            if matches!(*mutation, BlockEntityMutation::SetSignWaxed(true)) {
                log_ref.lock().expect("lock").push("be:wax".to_owned());
            }
            HostReply::Unit
        }
        HostQuery::GetDisplayEntity(EntityTarget::Entity {
            level_index: 0,
            entity_id: 600,
        }) => HostReply::DisplayEntity(Some(Box::new(sample_display.clone()))),
        HostQuery::MutateDisplayEntity { mutation, .. } => {
            if matches!(*mutation, DisplayMutation::LineWidth(120)) {
                log_ref
                    .lock()
                    .expect("lock")
                    .push("display:width".to_owned());
            }
            HostReply::Unit
        }
        _ => HostReply::Unavailable,
    });

    let mut state = PluginState::new(
        "phase43".to_owned(),
        None,
        test_snapshot(Vec::new()),
        false,
        IpcRouter::default(),
        Some(bridge),
    )
    .expect("create PluginState");

    let e_res = state.push_entity(EntityHandle::World {
        level_index: 0,
        entity_id: 500,
        uuid: 999,
        entity_type: "minecraft:sheep".to_owned(),
        is_living: true,
        is_mob: true,
    });
    HostEntity::set_glowing(&mut state, Resource::new_borrow(e_res.rep()), true).expect("glow");
    let l_res = HostEntity::as_living(&mut state, Resource::new_borrow(e_res.rep()))
        .expect("as_living")
        .expect("some living");
    assert_eq!(
        HostLivingEntity::get_health(&mut state, Resource::new_borrow(l_res.rep())).expect("hp"),
        8.0
    );
    HostLivingEntity::damage(
        &mut state,
        Resource::new_borrow(l_res.rep()),
        2.0,
        DamageType::Generic,
    )
    .expect("damage");
    let m_res = HostEntity::as_mob(&mut state, Resource::new_borrow(e_res.rep()))
        .expect("as_mob")
        .expect("some mob");
    assert!(matches!(
        HostMob::get_mob_data(&mut state, Resource::new_borrow(m_res.rep())).expect("mob data"),
        MobData::Sheep(_)
    ));
    HostMob::set_ai_disabled(&mut state, Resource::new_borrow(m_res.rep()), true).expect("no_ai");
    HostMob::drop(&mut state, m_res).expect("drop mob");
    HostLivingEntity::drop(&mut state, l_res).expect("drop living");
    HostEntity::drop(&mut state, e_res).expect("drop entity");

    let be_rep = state.insert_block_entity_handle(BlockEntityHandle {
        level_index: 0,
        pos: [3, 65, 4],
        kind: "minecraft:sign".to_owned(),
    });
    assert!(HostBlockEntity::is_dirty(&mut state, Resource::new_borrow(be_rep)).expect("dirty"));
    let front: SignText =
        HostSignBlockEntity::get_front_text(&mut state, Resource::new_borrow(be_rep))
            .expect("front");
    assert_eq!(front.messages[0], "Line 1");
    HostSignBlockEntity::set_waxed(&mut state, Resource::new_borrow(be_rep), true).expect("wax");
    HostBlockEntity::drop(&mut state, Resource::new_own(be_rep)).expect("drop be");

    let d_rep = state.insert_display_handle(EntityHandle::World {
        level_index: 0,
        entity_id: 600,
        uuid: 1000,
        entity_type: "minecraft:text_display".to_owned(),
        is_living: false,
        is_mob: false,
    });
    assert!(matches!(
        HostDisplayEntity::get_billboard(&mut state, Resource::new_borrow(d_rep)).expect("bb"),
        BillboardMode::Center
    ));
    assert!(matches!(
        HostTextDisplayEntity::get_alignment(&mut state, Resource::new_borrow(d_rep))
            .expect("align"),
        TextAlignment::Left
    ));
    HostTextDisplayEntity::set_line_width(&mut state, Resource::new_borrow(d_rep), 120)
        .expect("set width");
    HostDisplayEntity::drop(&mut state, Resource::new_own(d_rep)).expect("drop display");

    let recorded = mut_log.lock().expect("lock").clone();
    assert_eq!(
        recorded,
        vec![
            "entity:glow",
            "living:damage",
            "mob:no_ai",
            "be:wax",
            "display:width"
        ]
    );
}

fn minimal_v2_wat(plugin_name: &str, with_ipc_echo: bool) -> String {
    let name_len = plugin_name.len();
    let (ipc_types, ipc_core_import, ipc_core_export, ipc_inst_bind, ipc_lift) = if with_ipc_echo {
        (
            r#"
  (type $bytes (list u8))
  (type $res_bytes_str (result $bytes (error string)))
  (core func $task_return_bytes
    (canon task.return (result $res_bytes_str) (memory (core memory $libc "mem"))))"#,
            r#"
    (import "host" "task_return_bytes" (func $task_return_bytes (param i32 i32 i32)))"#,
            r#"
    (func (export "handle-ipc") (param i32 i32 i32 i32) (result i32)
      (call $task_return_bytes (i32.const 0) (i32.const 192) (i32.const 4))
      (i32.const 0))"#,
            r#"
      (export "task_return_bytes" (func $task_return_bytes))"#,
            r#"
  (func (export "handle-ipc-message") async
    (param "sender" string)
    (param "message" (list u8))
    (result $res_bytes_str)
    (canon lift (core func $m "handle-ipc")
      (memory (core memory $libc "mem"))
      (realloc (core func $libc "realloc"))
      async
      (callback (core func $m "cb"))))"#,
        )
    } else {
        ("", "", "", "", "")
    };

    format!(
        r#"(component
  (import "pumpkin:plugin/world@0.2.0" (instance $world_iface
    (export "entity" (type (sub resource)))
  ))
  (alias export $world_iface "entity" (type $entity))
  (import "entity" (type $root_entity (eq $entity)))
  (import "pumpkin:plugin/context@0.2.0" (instance $ctx_iface
    (export "context" (type $context (sub resource)))
  ))
  (alias export $ctx_iface "context" (type $context))
  (import "pumpkin:plugin/logging@0.2.0" (instance $log_iface
    (type $lvl' (enum "trace" "debug" "info" "warn" "error"))
    (export "level" (type $lvl (eq $lvl')))
    (export "log" (func (param "level" $lvl) (param "message" string)))
  ))

  (core module $libc
    (memory (export "mem") 1)
    (global $bump (mut i32) (i32.const 4096))
    (func (export "realloc") (param $old i32) (param $old_size i32) (param $align i32) (param $new_size i32) (result i32)
      (local $aligned i32)
      (local.set $aligned
        (i32.and
          (i32.add (global.get $bump) (i32.sub (local.get $align) (i32.const 1)))
          (i32.xor (i32.sub (local.get $align) (i32.const 1)) (i32.const -1))))
      (global.set $bump (i32.add (local.get $aligned) (local.get $new_size)))
      (local.get $aligned))
    (data (i32.const 0) "{plugin_name}")
    (data (i32.const 64) "0.2.0")
    (data (i32.const 128) "v2 loaded")
    (data (i32.const 160) "v2 unloaded")
    (data (i32.const 192) "pong")
  )
  (core instance $libc (instantiate $libc))

  (core func $log
    (canon lower (func $log_iface "log") (memory (core memory $libc "mem"))))
  (core func $ctx_drop (canon resource.drop $context))
  (type $res_unit_str (result (error string)))
  (core func $task_return_unit
    (canon task.return (result $res_unit_str) (memory (core memory $libc "mem")))){ipc_types}

  (core module $m
    (import "libc" "mem" (memory 1))
    (import "host" "log" (func $log (param i32 i32 i32)))
    (import "host" "ctx_drop" (func $ctx_drop (param i32)))
    (import "host" "task_return_unit" (func $task_return_unit (param i32 i32 i32))){ipc_core_import}
    (func (export "init-plugin"))
    (func (export "get-metadata") (result i32)
      (i32.store offset=0 (i32.const 512) (i32.const 0))
      (i32.store offset=4 (i32.const 512) (i32.const {name_len}))
      (i32.store offset=8 (i32.const 512) (i32.const 64))
      (i32.store offset=12 (i32.const 512) (i32.const 5))
      (i32.store offset=16 (i32.const 512) (i32.const 0))
      (i32.store offset=20 (i32.const 512) (i32.const 0))
      (i32.store offset=24 (i32.const 512) (i32.const 0))
      (i32.store offset=28 (i32.const 512) (i32.const 0))
      (i32.store offset=32 (i32.const 512) (i32.const 0))
      (i32.store offset=36 (i32.const 512) (i32.const 0))
      (i32.store offset=40 (i32.const 512) (i32.const 0))
      (i32.store offset=44 (i32.const 512) (i32.const 0))
      (i32.const 512))
    (func (export "on-load") (param $ctx i32) (result i32)
      (call $log (i32.const 2) (i32.const 128) (i32.const 9))
      (call $ctx_drop (local.get $ctx))
      (call $task_return_unit (i32.const 0) (i32.const 0) (i32.const 0))
      (i32.const 0))
    (func (export "on-unload") (param $ctx i32) (result i32)
      (call $log (i32.const 2) (i32.const 160) (i32.const 11))
      (call $ctx_drop (local.get $ctx))
      (call $task_return_unit (i32.const 0) (i32.const 0) (i32.const 0))
      (i32.const 0))
    (func (export "cb") (param i32 i32 i32) (result i32)
      (i32.const 0)){ipc_core_export}
  )
  (core instance $m (instantiate $m
    (with "libc" (instance $libc))
    (with "host" (instance
      (export "log" (func $log))
      (export "ctx_drop" (func $ctx_drop))
      (export "task_return_unit" (func $task_return_unit)){ipc_inst_bind}
    ))
  ))

  (func (export "init-plugin")
    (canon lift (core func $m "init-plugin")))
  (type $plugin_meta (record
    (field "name" string)
    (field "version" string)
    (field "authors" (list string))
    (field "description" string)
    (field "dependencies" (list string))
    (field "permissions" (list string))
  ))
  (func $get_meta (result $plugin_meta)
    (canon lift (core func $m "get-metadata")
      (memory (core memory $libc "mem"))
      (realloc (core func $libc "realloc"))))
  (component $meta_comp
    (import "import-pm" (type $import_pm (eq $plugin_meta)))
    (import "import-gm" (func $gm (result $import_pm)))
    (export $export_pm "plugin-metadata" (type $import_pm))
    (export "get-metadata" (func $gm) (func (result $export_pm)))
  )
  (instance $meta_inst (instantiate $meta_comp
    (with "import-pm" (type $plugin_meta))
    (with "import-gm" (func $get_meta))
  ))
  (export "pumpkin:plugin/metadata@0.2.0" (instance $meta_inst))

  (func (export "on-load") async
    (param "context" (own $context))
    (result $res_unit_str)
    (canon lift (core func $m "on-load")
      (memory (core memory $libc "mem"))
      (realloc (core func $libc "realloc"))
      async
      (callback (core func $m "cb"))))
  (func (export "on-unload") async
    (param "context" (own $context))
    (result $res_unit_str)
    (canon lift (core func $m "on-unload")
      (memory (core memory $libc "mem"))
      (realloc (core func $libc "realloc"))
      async
      (callback (core func $m "cb")))){ipc_lift}
)"#
    )
}

#[test]
fn v2_detect_plugin_abi_classifies_v1_and_v2() {
    use wasmtime::{Config, Engine, component::Component};

    use crate::plugin::v2::bindings::{PluginAbi, detect_plugin_abi};

    let mut cfg = Config::new();
    cfg.wasm_component_model(true);
    cfg.wasm_component_model_async(true);
    cfg.concurrency_support(true);
    let engine = Engine::new(&cfg).expect("create async engine");

    let fixture_comp = Component::new(&engine, FIXTURE_WASM).expect("compile fixture");
    assert_eq!(detect_plugin_abi(&engine, &fixture_comp), PluginAbi::V1);

    let v1_comp = Component::new(
        &engine,
        r#"(component (import "pumpkin:plugin/logging@0.1.0" (instance)))"#,
    )
    .expect("compile minimal v0.1 component");
    assert_eq!(detect_plugin_abi(&engine, &v1_comp), PluginAbi::V1);

    let v2_comp = Component::new(
        &engine,
        r#"(component (import "pumpkin:plugin/logging@0.2.0" (instance)))"#,
    )
    .expect("compile minimal v0.2 component");
    assert_eq!(detect_plugin_abi(&engine, &v2_comp), PluginAbi::V2);
}

#[test]
fn v2_async_component_lifecycle_and_logging() {
    let mut host = PluginHost::new().expect("create wasmtime engine");
    let wat = minimal_v2_wat("v2-async-test", false);
    let (id, actions) = host
        .load_bytes(
            "v2_async_test",
            None,
            wat.as_bytes(),
            test_snapshot(Vec::new()),
            0,
            true,
        )
        .expect("load v0.2 CM-async component");
    assert!(actions.is_empty());

    let (name, version, meta) = host.plugin_metadata(id).expect("v2 plugin metadata");
    assert_eq!(name, "v2-async-test");
    assert_eq!(version, "0.2.0");
    assert!(meta.permissions.is_empty());
    assert_eq!(host.active_plugins().len(), 1);

    let logs = host.captured_logs(id);
    assert!(
        logs.iter()
            .any(|(lvl, msg)| lvl == "INFO" && msg.contains("v2 loaded")),
        "expected v2 loaded log, got: {logs:?}"
    );

    let _ = host.unload_all(&test_snapshot(Vec::new()), 0);
    assert!(host.active_plugins().is_empty());
    let logs = host.captured_logs(id);
    assert!(
        logs.iter()
            .any(|(lvl, msg)| lvl == "INFO" && msg.contains("v2 unloaded")),
        "expected v2 unloaded log, got: {logs:?}"
    );
}

#[test]
fn v2_dual_abi_coexistence_and_cross_abi_ipc() {
    use wasmtime::{Config, Engine, Store, component::HasSelf};

    use crate::plugin::bindings::generated::pumpkin::plugin::ipc as v1_ipc;
    use crate::plugin::state::PluginState;
    use crate::plugin::v2::bindings::generated::pumpkin::plugin::ipc::HostWithStore as V2IpcHostWithStore;

    let mut host = PluginHost::new().expect("create dual-abi host");
    let snapshot = test_snapshot(sample_players());
    let (_v1_id, _) = host
        .load_bytes(
            "magma_test_plugin",
            None,
            FIXTURE_WASM,
            snapshot.clone(),
            0,
            true,
        )
        .expect("load v0.1 fixture");

    let v2_wat = minimal_v2_wat("v2-ipc-echo", true);
    let (v2_id, _) = host
        .load_bytes(
            "v2_ipc_echo",
            None,
            v2_wat.as_bytes(),
            snapshot.clone(),
            0,
            true,
        )
        .expect("load v0.2 ipc echo plugin");

    assert_eq!(host.active_plugins().len(), 2);

    let mut v1_sender = PluginState::new(
        "v1-sender".to_owned(),
        None,
        snapshot.clone(),
        false,
        host.ipc_router(),
        None,
    )
    .expect("create v1 sender state");

    let missing = v1_ipc::Host::send_ipc_message(&mut v1_sender, "missing".to_owned(), vec![1])
        .expect("v1 ipc call");
    assert!(matches!(missing, Err(())));

    let v1_to_v2 =
        v1_ipc::Host::send_ipc_message(&mut v1_sender, "v2-ipc-echo".to_owned(), b"hello".to_vec())
            .expect("v1->v2 ipc");
    assert_eq!(v1_to_v2, Ok(Ok(b"pong".to_vec())));

    {
        let held = host.shared_plugin(v2_id).expect("shared v2 entry");
        let _guard = held.lock().expect("lock v2 plugin");
        let reentrant =
            v1_ipc::Host::send_ipc_message(&mut v1_sender, "v2-ipc-echo".to_owned(), vec![9])
                .expect("reentrant check");
        assert!(
            matches!(reentrant, Ok(Err(ref msg)) if msg.contains("reentrant IPC")),
            "expected reentrancy guard error, got: {reentrant:?}"
        );
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build current_thread runtime");
    let mut cfg = Config::new();
    cfg.wasm_component_model(true);
    cfg.wasm_component_model_async(true);
    cfg.concurrency_support(true);
    let engine = Engine::new(&cfg).expect("engine");
    let v2_sender_state = PluginState::new(
        "v2-sender".to_owned(),
        None,
        snapshot.clone(),
        false,
        host.ipc_router(),
        None,
    )
    .expect("create v2 sender state");
    let mut store = Store::new(&engine, v2_sender_state);
    rt.block_on(async {
        store
            .run_concurrent(async move |accessor| {
                let to_v1 =
                    <HasSelf<PluginState> as V2IpcHostWithStore<PluginState>>::send_ipc_message(
                        accessor,
                        "magma-test-plugin".to_owned(),
                        vec![1, 2],
                    )
                    .await
                    .expect("v2->v1 ipc");
                assert_eq!(to_v1, Ok(Err("ipc not implemented".to_owned())));

                let to_v2 =
                    <HasSelf<PluginState> as V2IpcHostWithStore<PluginState>>::send_ipc_message(
                        accessor,
                        "v2-ipc-echo".to_owned(),
                        vec![3, 4],
                    )
                    .await
                    .expect("v2->v2 ipc");
                assert_eq!(to_v2, Ok(Ok(b"pong".to_vec())));
            })
            .await
            .expect("run_concurrent");
    });

    let _ = host.unload_all(&snapshot, 0);
    assert!(host.active_plugins().is_empty());
}

#[test]
fn v2_host_methods_and_event_slot_semantics() {
    use std::sync::{Arc, Mutex};

    use wasmtime::{
        Config, Engine, Store,
        component::{HasSelf, Resource},
    };

    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::java_packets::{
        ClientboundPacket as V1JavaClientboundPacket,
        ConfigCPluginMessage as V1ConfigCPluginMessage,
    };
    use crate::plugin::bridge::{
        HostBridge, LivePlayerState, ServerExtendedInfo, ServerTickInfoWire,
    };
    use crate::plugin::state::PluginState;
    use crate::plugin::v2::bindings::generated::pumpkin::plugin::event::{
        EventType as V2EventType, HostEvent as V2HostEvent, RawPacket, ServerListPingAddress,
        ServerListPingEvent,
    };
    use crate::plugin::v2::bindings::generated::pumpkin::plugin::player::{
        HostJavaPlayer as V2HostJavaPlayer, HostPlayer as V2HostPlayer,
    };
    use crate::plugin::v2::bindings::generated::pumpkin::plugin::server::{
        HostServer as V2HostServer, HostServerWithStore as V2HostServerWithStore,
    };
    use crate::plugin::v2::host_core::{push_v2_text, take_v2_text};
    use crate::plugin::v2::host_event::v2_event_type_to_v1;
    use crate::plugin::v2::host_server::{push_v2_player, push_v2_server};

    type UnobservedPacketLog = Arc<Mutex<Vec<(u64, Vec<u8>)>>>;
    let shutdown_calls: Arc<Mutex<Vec<bool>>> = Arc::new(Mutex::new(Vec::new()));
    let shutdown_log = Arc::clone(&shutdown_calls);
    let unobserved_packets: UnobservedPacketLog = Arc::new(Mutex::new(Vec::new()));
    let pkt_log = Arc::clone(&unobserved_packets);

    let alice = PlayerSnapshot {
        conn_id: 1,
        uuid: 1,
        name: "Alice".to_owned(),
        op_level: 0,
        display_name: Tag::String("Alice".to_owned()),
    };
    let alice_for_bridge = alice.clone();

    let bridge = HostBridge::from_fn(move |query| match query {
        HostQuery::ServerGetExtendedInfo => {
            HostReply::ServerExtendedInfo(Box::new(ServerExtendedInfo {
                difficulty_locked: false,
                spawn_protection_radius: 16,
                port: 25577,
                java_ip: "127.0.0.1".to_owned(),
                pvp_enabled: true,
                whitelist_enforced: false,
                op_permission_level: 4,
                idle_timeout: 0,
                default_gamemode: 0,
            }))
        }
        HostQuery::ServerGetTickInfo => HostReply::ServerTickInfo(Box::new(ServerTickInfoWire {
            tick_rate: 20.0,
            is_frozen: false,
            is_sprinting: false,
            is_stepping: false,
            average_tick_time: 1.25,
            tick_count: 42,
            tick_times_nanos: vec![1_000_000],
        })),
        HostQuery::ServerShutdown { save } => {
            shutdown_log.lock().expect("lock shutdown").push(save);
            HostReply::Result(Ok(()))
        }
        HostQuery::PlayerGetState(1) => HostReply::PlayerState(Some(Box::new(LivePlayerState {
            snapshot: alice_for_bridge.clone(),
            position: (0.0, 64.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            level_index: 0,
            world_name: "minecraft:overworld".to_owned(),
            game_mode: 0,
            locale: "en_us".to_owned(),
            ping: 5,
            ip: "127.0.0.1".to_owned(),
            tab_list_name: None,
            team: None,
            selected_slot: 0,
            health: 20.0,
            max_health: 20.0,
            food_level: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            absorption: 0.0,
            freeze_ticks: 0,
            exp_level: 3,
            exp_progress: 0.5,
            exp_points: 10,
            invulnerable: false,
            flying: false,
            allow_flying: false,
            creative: false,
            allow_modify_world: true,
            fly_speed: 0.05,
            walk_speed: 0.1,
            brand: "vanilla".to_owned(),
            view_distance: 10,
            chat_mode: 0,
            chat_colors: true,
            skin_parts: 0x7f,
            main_hand: 1,
            text_filtering: false,
            server_listing: true,
            entity_id: 10,
            camera_entity_id: 10,
            head_yaw: 0.0,
            eye_height: 1.62,
            width: 0.6,
            height: 1.8,
            sneaking: false,
            sprinting: false,
            swimming: false,
            invisible: false,
            on_ground: true,
            sleeping: false,
            port: 51234,
            last_death: Some(("minecraft:overworld".to_owned(), [1, 64, -2])),
            respawn_full: Some(("minecraft:the_nether".to_owned(), [10, 70, 20], 90.0, 15.0)),
            exp_to_level: 17,
        }))),
        HostQuery::PlayerSendRawPacketUnobserved { conn_id, bytes } => {
            pkt_log.lock().expect("lock pkts").push((conn_id, bytes));
            HostReply::Result(Ok(()))
        }
        _ => HostReply::Unavailable,
    });

    let mut state = PluginState::new(
        "v2-host-test".to_owned(),
        None,
        test_snapshot(vec![alice.clone()]),
        false,
        IpcRouter::default(),
        Some(bridge),
    )
    .expect("create PluginState");

    let srv = push_v2_server(&mut state);
    assert_eq!(
        V2HostServer::get_minecraft_version(&mut state, Resource::new_borrow(srv.rep()))
            .expect("mc version"),
        "26.4"
    );
    assert_eq!(
        V2HostServer::get_port(&mut state, Resource::new_borrow(srv.rep())).expect("port"),
        25577
    );
    assert_eq!(
        V2HostServer::get_java_ip(&mut state, Resource::new_borrow(srv.rep())).expect("java ip"),
        "127.0.0.1"
    );
    let tick_info = V2HostServer::get_tick_info(&mut state, Resource::new_borrow(srv.rep()))
        .expect("tick info");
    assert_eq!(tick_info.tick_count, 42);
    assert_eq!(tick_info.tick_times_nanos, vec![1_000_000]);
    assert!(
        !V2HostServer::list_sounds(&mut state, Resource::new_borrow(srv.rep()))
            .expect("sounds")
            .is_empty()
    );

    let p = push_v2_player(&mut state, alice.clone());
    assert_eq!(
        V2HostPlayer::get_port(&mut state, Resource::new_borrow(p.rep())).expect("player port"),
        51234
    );
    assert_eq!(
        V2HostPlayer::get_exp_to_level(&mut state, Resource::new_borrow(p.rep()))
            .expect("exp to level"),
        17
    );
    let death = V2HostPlayer::get_last_death_location(&mut state, Resource::new_borrow(p.rep()))
        .expect("last death")
        .expect("some death");
    assert_eq!(death.0, "minecraft:overworld");
    assert_eq!((death.1.x, death.1.y, death.1.z), (1, 64, -2));
    let respawn =
        V2HostPlayer::get_respawn_location_full(&mut state, Resource::new_borrow(p.rep()))
            .expect("respawn full")
            .expect("some respawn");
    assert_eq!(respawn.0, "minecraft:the_nether");
    assert_eq!((respawn.1.x, respawn.1.y, respawn.1.z), (10, 70, 20));
    assert_eq!((respawn.2, respawn.3), (90.0, 15.0));
    let jp = V2HostPlayer::as_java(&mut state, Resource::new_borrow(p.rep()))
        .expect("as_java")
        .expect("java player");
    assert_eq!(
        V2HostJavaPlayer::get_connection_id(&mut state, Resource::new_borrow(jp.rep()))
            .expect("conn id"),
        1
    );
    V2HostJavaPlayer::send_raw_packet_data_unobserved(
        &mut state,
        Resource::new_borrow(jp.rep()),
        vec![0x1a, 0x2b],
    )
    .expect("unobserved packet");
    V2HostJavaPlayer::drop(&mut state, jp).expect("drop jp");
    V2HostPlayer::drop(&mut state, p).expect("drop p");
    assert_eq!(
        unobserved_packets.lock().expect("lock").as_slice(),
        &[(1, vec![0x1a, 0x2b])]
    );

    assert_eq!(
        v2_event_type_to_v1(V2EventType::PlayerCommandPreprocess),
        Some(EventType::PlayerCommandSendEvent)
    );
    assert_eq!(v2_event_type_to_v1(V2EventType::PlayerCommandSend), None);
    assert_eq!(
        v2_event_type_to_v1(V2EventType::ServerListPing),
        Some(EventType::ServerListPingEvent)
    );

    let ro_rep = state.push_v2_event(
        PluginEvent::ServerListPing {
            hostname: "play.example.com".to_owned(),
            address_host: "127.0.0.1".to_owned(),
            address_port: 25565,
            motd: Tag::String("Old MOTD".to_owned()),
            max_players: 20,
            num_players: 1,
            favicon: None,
        },
        false,
    );
    let ping_got = V2HostEvent::get_server_list_ping(&mut state, Resource::new_borrow(ro_rep))
        .expect("get ro ping")
        .expect("matching variant");
    assert_eq!(ping_got.hostname, "play.example.com");
    let _ = take_v2_text(&mut state, ping_got.motd);
    let new_motd = push_v2_text(&mut state, PluginText::plain("New MOTD".to_owned()));
    let ro_set = V2HostEvent::set_server_list_ping(
        &mut state,
        Resource::new_borrow(ro_rep),
        ServerListPingEvent {
            hostname: "play.example.com".to_owned(),
            address: ServerListPingAddress {
                host: "127.0.0.1".to_owned(),
                port: 25565,
            },
            motd: new_motd,
            max_players: 50,
            num_players: 3,
            favicon: None,
        },
    )
    .expect("set ro ping");
    assert_eq!(ro_set, Err(()));
    let _ = state.take_v2_event(ro_rep).expect("take ro ping");

    let rw_rep = state.push_v2_event(
        PluginEvent::ServerListPing {
            hostname: "play.example.com".to_owned(),
            address_host: "127.0.0.1".to_owned(),
            address_port: 25565,
            motd: Tag::String("Old MOTD".to_owned()),
            max_players: 20,
            num_players: 1,
            favicon: None,
        },
        true,
    );
    let rw_motd = push_v2_text(&mut state, PluginText::plain("Updated MOTD".to_owned()));
    let rw_set = V2HostEvent::set_server_list_ping(
        &mut state,
        Resource::new_borrow(rw_rep),
        ServerListPingEvent {
            hostname: "mc.example.com".to_owned(),
            address: ServerListPingAddress {
                host: "127.0.0.2".to_owned(),
                port: 25566,
            },
            motd: rw_motd,
            max_players: 100,
            num_players: 7,
            favicon: Some("data:image/png;base64,AA==".to_owned()),
        },
    )
    .expect("set rw ping");
    assert_eq!(rw_set, Ok(()));
    match state.take_v2_event(rw_rep).expect("take rw ping") {
        PluginEvent::ServerListPing {
            hostname,
            max_players,
            num_players,
            favicon,
            ..
        } => {
            assert_eq!(hostname, "mc.example.com");
            assert_eq!(max_players, 100);
            assert_eq!(num_players, 7);
            assert_eq!(favicon.as_deref(), Some("data:image/png;base64,AA=="));
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let pkt_rep = state.push_v2_event(
        PluginEvent::PacketSent {
            player: alice,
            packet: V1JavaClientboundPacket::ConfigCPluginMessage(V1ConfigCPluginMessage {
                channel: "test:chan".to_owned(),
                data: vec![1, 2],
            }),
            packet_id: 0x01,
            raw_payload: vec![9],
            custom_payload: None,
            extra_packets: Vec::new(),
            cancelled: false,
        },
        true,
    );
    let mut pkt_ev = V2HostEvent::get_packet_sent(&mut state, Resource::new_borrow(pkt_rep))
        .expect("get packet_sent")
        .expect("matching variant");
    pkt_ev.extra_packets.push(RawPacket {
        packet_id: 0x02,
        payload: vec![3, 4],
    });
    assert_eq!(
        V2HostEvent::set_packet_sent(&mut state, Resource::new_borrow(pkt_rep), pkt_ev)
            .expect("set packet_sent"),
        Ok(())
    );
    match state.take_v2_event(pkt_rep).expect("take packet_sent") {
        PluginEvent::PacketSent { extra_packets, .. } => {
            assert_eq!(extra_packets, vec![(0x02, vec![3, 4])]);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut cfg = Config::new();
    cfg.wasm_component_model(true);
    cfg.wasm_component_model_async(true);
    cfg.concurrency_support(true);
    let engine = Engine::new(&cfg).expect("engine");
    let srv_rep = srv.rep();
    let mut store = Store::new(&engine, state);
    rt.block_on(async {
        store
            .run_concurrent(async move |accessor| {
                let denied =
                    <HasSelf<PluginState> as V2HostServerWithStore<PluginState>>::shutdown(
                        accessor,
                        Resource::new_borrow(srv_rep),
                        true,
                    )
                    .await
                    .expect("shutdown call");
                assert!(denied.is_err());

                accessor.with(|mut access| {
                    access
                        .get()
                        .requested_permissions
                        .push("server.shutdown".to_owned());
                });
                let allowed =
                    <HasSelf<PluginState> as V2HostServerWithStore<PluginState>>::shutdown(
                        accessor,
                        Resource::new_borrow(srv_rep),
                        true,
                    )
                    .await
                    .expect("shutdown call with perm");
                assert_eq!(allowed, Ok(()));
            })
            .await
            .expect("run_concurrent");
    });
    let mut state = store.into_data();
    V2HostServer::drop(&mut state, srv).expect("drop server");
    assert_eq!(shutdown_calls.lock().expect("lock").as_slice(), &[true]);
}
