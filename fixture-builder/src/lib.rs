use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

mod wit {
    wit_bindgen::generate!({
        path: "../crates/server/wit/pumpkin/v0.1",
        world: "plugin",
    });

    use super::PluginComponent;
    export!(PluginComponent);
}

use wit::exports::pumpkin::plugin::metadata::{Guest as MetadataGuest, PluginMetadata};
use wit::pumpkin::plugin::{
    command::{
        Arg, ArgumentType, Command, CommandError, CommandNode, CommandSender,
        CommandSuggestion, CommandSuggestions, ConsumedArgs, StringType, SuggestionRequest,
    },
    common::NamedColor,
    context::Context,
    event::{Event, EventPriority, EventType},
    ipc::{self, IpcMessage, PluginId},
    logging::{self, Level},
    scheduler,
    server::Server,
    text::TextComponent,
    world::{ChunkBuffer, Entity, GenerationPhase},
};

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static TICK_STARTS: AtomicU32 = AtomicU32::new(0);
static TICK_ENDS: AtomicU32 = AtomicU32::new(0);

struct PluginComponent;

impl MetadataGuest for PluginComponent {
    fn get_metadata() -> PluginMetadata {
        PluginMetadata {
            name: "magma-test-plugin".to_owned(),
            version: "0.1.0".to_owned(),
            authors: vec!["Magma-plugins".to_owned()],
            description: "Integration test fixture for Phases 0-2".to_owned(),
            dependencies: Vec::new(),
            permissions: Vec::new(),
        }
    }
}

impl wit::Guest for PluginComponent {
    fn init_plugin() {
        INITIALIZED.store(true, Ordering::SeqCst);
    }

    fn on_load(context: Context) -> Result<(), String> {
        let init_ok = INITIALIZED.load(Ordering::SeqCst);
        logging::log(
            Level::Info,
            &format!("magma-test-plugin v0.1.0 loaded (initialized={init_ok})"),
        );

        context.register_event(100, EventType::ServerTickStartEvent, EventPriority::Normal, false);
        context.register_event(101, EventType::ServerTickEndEvent, EventPriority::Normal, false);

        let _ = scheduler::schedule_repeating_task(1, 20, 20);
        let _ = scheduler::schedule_delayed_task(2, 1);

        let hello_cmd = Command::new(&["hello".to_owned()], "Greet a player");
        let name_arg = CommandNode::argument(
            "name",
            &ArgumentType::String(StringType::SingleWord),
        );
        name_arg.suggest_with_handler_id(10);
        name_arg.execute_with_handler_id(10);
        hello_cmd.then(name_arg);
        context.register_command(hello_cmd, "magma.hello");

        let trap_cmd = Command::new(&["traptest".to_owned()], "Test unimplemented import trap");
        trap_cmd.execute_with_handler_id(99);
        context.register_command(trap_cmd, "magma.traptest");

        Ok(())
    }

    fn on_unload(_context: Context) -> Result<(), String> {
        logging::log(Level::Info, "magma-test-plugin v0.1.0 unloaded");
        Ok(())
    }

    fn handle_event(event_id: u32, _server: Server, event: Event) -> Event {
        match event_id {
            100 => {
                if TICK_STARTS.fetch_add(1, Ordering::SeqCst) == 0 {
                    logging::log(Level::Info, "tick-start received");
                }
            }
            101 => {
                if TICK_ENDS.fetch_add(1, Ordering::SeqCst) == 0 {
                    logging::log(Level::Info, "tick-end received");
                }
            }
            _ => {}
        }
        event
    }

    fn handle_command(
        command_id: u32,
        sender: CommandSender,
        _server: Server,
        args: ConsumedArgs,
    ) -> Result<i32, CommandError> {
        match command_id {
            10 => {
                let name = match args.get_value("name") {
                    Arg::Simple(value) => value,
                    _ => "world".to_owned(),
                };
                let tc = TextComponent::text(&format!("Hello, {name}!"));
                tc.color_named(NamedColor::Aqua);
                tc.bold(true);
                sender.send_message(tc);
                Ok(1)
            }
            99 => {
                // Intentionally calls an unimplemented Phase 3 import so the host's
                // `define_unknown_imports_as_traps` traps cleanly at this call site.
                let _ = ipc::send_ipc_message("other", b"ping");
                Ok(0)
            }
            _ => Err(CommandError::CommandFailed(TextComponent::text(
                "unknown command id",
            ))),
        }
    }

    fn handle_command_suggestion(
        handler_id: u32,
        _sender: CommandSender,
        server: Server,
        request: SuggestionRequest,
    ) -> CommandSuggestions {
        if handler_id != 10 {
            return CommandSuggestions {
                start: request.start,
                length: 0,
                values: Vec::new(),
            };
        }
        let prefix = request.remaining.to_lowercase();
        let values = server
            .get_all_players()
            .into_iter()
            .map(|p| p.get_name())
            .filter(|name| name.to_lowercase().starts_with(&prefix))
            .map(|value| CommandSuggestion {
                value,
                tooltip: None,
            })
            .collect();
        CommandSuggestions {
            start: request.start,
            length: request.remaining.len() as u32,
            values,
        }
    }

    fn handle_task(handler_id: u32, server: Server) {
        match handler_id {
            1 => {
                let count = server.get_player_count();
                logging::log(Level::Info, &format!("Online players: {count}"));
                let tc = TextComponent::text(&format!("Online: {count}"));
                tc.color_named(NamedColor::Green);
                tc.bold(true);
                server.broadcast(&tc.get_text());
            }
            2 => {
                logging::log(Level::Info, "Delayed task fired");
            }
            _ => {}
        }
    }

    fn handle_ipc_message(_sender: PluginId, _message: IpcMessage) -> Result<IpcMessage, String> {
        Err("ipc not implemented".to_owned())
    }

    fn handle_ai_goal_can_start(_goal_id: u32, _server: Server, _entity: Entity) -> bool {
        false
    }

    fn handle_ai_goal_should_continue(_goal_id: u32, _server: Server, _entity: Entity) -> bool {
        false
    }

    fn handle_ai_goal_start(_goal_id: u32, _server: Server, _entity: Entity) {}

    fn handle_ai_goal_tick(_goal_id: u32, _server: Server, _entity: Entity) {}

    fn handle_ai_goal_stop(_goal_id: u32, _server: Server, _entity: Entity) {}

    fn handle_generate_phase(_generator_id: u32, _phase: GenerationPhase, _chunk: ChunkBuffer) {}
}
