use std::fs;
use std::path::Path;
use std::rc::Rc;
use crate::clock::Moment;

use calcite_java::format_fixed;
use calcite_nbt::Tag;

use super::super::Game;
use super::super::text::Text;
use super::super::functions::Instantiation;
use super::execution::{Action, Callback, ChainModifiers, Control, Escape, Failure, Tracer};
use super::message::{CommandError, failure};
use super::source::{CommandSource, FUNCTION_LEVEL, Origin, Source};
use super::{Chain, Ctx, CustomExecutor, Executor};
use crate::log;

const NAME: &str = "name";
const DEBUG_FOLDER: &str = "debug";
const DECIMALS: usize = 2;
const NANOS_PER_SECOND: f64 = 1_000_000_000.0;

pub enum DebugProfiler {
    Delayed,
    Running { started: Moment, tick: u64 },
}

pub const EXECUTORS: &[(&str, Executor)] = &[("debug start", start), ("debug stop", stop)];

pub fn executors() -> Vec<(String, CustomExecutor)> {
    vec![("debug function name".to_owned(), trace_functions)]
}

fn start(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    if game.debug_profiler.is_some() {
        return Err(failure("commands.debug.alreadyRunning", Vec::new()));
    }
    game.debug_profiler = Some(DebugProfiler::Delayed);
    game.send_success(&context.source, || Text::translatable("commands.debug.started", Vec::new()).into_tag(), true);
    Ok(0)
}

fn stop(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let (nanos, ticks) = match game.debug_profiler.take() {
        None => return Err(failure("commands.debug.notRunning", Vec::new())),
        Some(DebugProfiler::Delayed) => (0, 0),
        Some(DebugProfiler::Running { started, tick }) => (started.elapsed().as_nanos(), game.tick_count - tick),
    };
    let seconds = nanos as f64 / NANOS_PER_SECOND;
    let tps = ticks as f64 / seconds;
    let arguments = vec![Tag::String(format_fixed(seconds, DECIMALS)), Tag::Int(ticks as i32), Tag::String(format_fixed(tps, DECIMALS))];
    game.send_success(&context.source, || Text::translatable("commands.debug.stopped", arguments).into_tag(), true);
    Ok(tps as i32)
}

impl Game {
    pub(in crate::game) fn start_delayed_profiler(&mut self) {
        if matches!(self.debug_profiler, Some(DebugProfiler::Delayed)) {
            self.debug_profiler = Some(DebugProfiler::Running { started: Moment::now(), tick: self.tick_count });
        }
    }
}

fn trace_functions(game: &mut Game, control: &mut Control, sender: &Source, chain: &Rc<Chain>, modifiers: ChainModifiers) -> Result<(), Failure> {
    if modifiers.returns {
        return Err(failure("commands.debug.function.noReturnRun", Vec::new()).into());
    }
    if game.is_tracing() {
        return Err(failure("commands.debug.function.noRecursion", Vec::new()).into());
    }
    let context = chain.executable.copy_for(Rc::clone(sender));
    let (_, functions) = game.function_collection(&context, NAME)?;
    let stamp = crate::file_util::filename_date_time();
    let output_name = format!("debug-trace-{stamp}.txt");
    let mut tracked: Vec<(Rc<str>, usize)> = Vec::new();
    match create_trace_file(&output_name) {
        Ok(tracer) => {
            game.start_trace(tracer);
            control.trace_here();
            let traced = traced_source(sender);
            for function in &functions {
                match function.instantiate(&game.shared.commands, None) {
                    Ok(instantiated) => {
                        tracked.push((Rc::clone(&function.id), instantiated.lines.len()));
                        control.queue(Action::TraceLine(Rc::clone(&function.id)));
                        control.queue(Action::Call {
                            function: instantiated,
                            callback: Callback::empty(),
                            returns_parent: false,
                            source: Rc::clone(&traced),
                        });
                    }
                    Err(Instantiation::Failed(reason)) => game.send_failure(sender, reason),
                    Err(Instantiation::Thrown(thrown)) => return Err(Escape::from(&thrown).into()),
                }
            }
        }
        Err(error) => {
            log::warn(&format!("Tracing failed\n{error}"));
            game.send_failure(sender, Text::translatable("commands.debug.function.traceFailed", Vec::new()).into_tag());
        }
    }
    control.queue(Action::Feedback {
        source: Rc::clone(sender),
        message: traced_message(&tracked, &output_name),
    });
    Ok(())
}

fn create_trace_file(output_name: &str) -> std::io::Result<Tracer> {
    let folder = Path::new(DEBUG_FOLDER);
    fs::create_dir_all(folder)?;
    let path = folder.join(output_name);
    fs::File::create(&path)?;
    Ok(Tracer::new(path))
}

fn traced_source(sender: &CommandSource) -> Source {
    Rc::new(CommandSource {
        origin: Origin::Tracer,
        permission: sender.permission.max(FUNCTION_LEVEL),
        ..sender.clone()
    })
}

fn traced_message(tracked: &[(Rc<str>, usize)], output_name: &str) -> Tag {
    let total: usize = tracked.iter().map(|(_, size)| size).sum();
    let output = Tag::String(output_name.to_owned());
    match tracked {
        [(id, _)] => Text::translatable("commands.debug.function.success.single", vec![Tag::Int(total as i32), Tag::String(id.to_string()), output]),
        _ => Text::translatable("commands.debug.function.success.multiple", vec![Tag::Int(total as i32), Tag::Int(tracked.len() as i32), output]),
    }
    .into_tag()
}
