use std::cell::RefCell;
use std::rc::Rc;

use calcite_brigadier::Suggestions;
use calcite_nbt::{Compound, Tag};
use smallvec::SmallVec;

use super::super::Game;
use super::super::functions::{CommandFunction, Instantiated, Instantiation};
use super::super::text::Text;
use super::arguments::{function_argument, integer, nbt, nbt_path};
use super::data::only;
use super::execution::{Accumulator, Action, Callback, ChainModifiers, Control, Escape, Failure, Sink, Step};
use super::list::format_list;
use super::message::{CommandError, Message, failure};
use super::source::{Source, Sources};
use super::suggestions::{Builder, Suggester, suggest_resources};
use super::{Chain, Commands, CustomExecutor, Ctx};

const NAME: &str = "name";
const ARGUMENTS: &str = "arguments";
const SOURCE: &str = "source";
const PATH: &str = "path";
const VALUE: &str = "value";
const CALL_FAILURE: &str = "commands.function.instantiationFailure";

pub const SUGGESTERS: &[(&str, Suggester)] = &[
    ("function name", suggest_functions),
    ("execute if function name", suggest_functions),
    ("execute unless function name", suggest_functions),
    ("schedule function function", suggest_functions),
    ("debug function name", suggest_functions),
];

pub fn executors() -> Vec<(String, CustomExecutor)> {
    let mut list: Vec<(String, CustomExecutor)> = vec![
        ("function name".to_owned(), run_plain),
        ("function name arguments".to_owned(), run_compound),
        ("return value".to_owned(), return_value),
        ("return fail".to_owned(), return_fail),
    ];
    for holder in ["block", "entity", "storage"] {
        list.push((format!("function name with {holder} {SOURCE}"), run_data));
        list.push((format!("function name with {holder} {SOURCE} path"), run_data_path));
    }
    list
}

pub fn suggest_functions(game: &Game, _: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    let library = &game.functions.library;
    suggest_resources(library.tag_names(), &mut builder, "#");
    suggest_resources(library.function_names(), &mut builder, "");
    builder.build()
}

impl Game {
    pub(in crate::game) fn function_collection<'c>(&self, context: &'c Ctx, name: &str) -> Result<(&'c str, SmallVec<[Rc<CommandFunction>; 1]>), CommandError> {
        let (tag, id, cache) = function_argument(context, name);
        let library = &self.functions.library;
        if tag {
            let functions = library.find_tag(id).ok_or_else(|| failure("arguments.function.tag.unknown", vec![Tag::String(id.to_owned())]))?;
            return Ok((id, functions.iter().cloned().collect()));
        }
        match library.function_cached(id, cache) {
            Some(function) => Ok((id, smallvec::smallvec![function])),
            None => Err(failure("arguments.function.unknown", vec![Tag::String(id.to_owned())])),
        }
    }
}

fn run_plain(game: &mut Game, control: &mut Control, sender: &Source, chain: &Rc<Chain>, modifiers: ChainModifiers) -> Result<(), Failure> {
    run_function(game, control, sender, chain, modifiers, |_, _, _| Ok(None))
}

fn run_compound(game: &mut Game, control: &mut Control, sender: &Source, chain: &Rc<Chain>, modifiers: ChainModifiers) -> Result<(), Failure> {
    run_function(game, control, sender, chain, modifiers, |game, context, functions| match nbt(context, ARGUMENTS) {
        Tag::Compound(arguments) => Ok(Some(instantiate_all(&game.shared.commands, functions, arguments))),
        _ => unreachable!("compound arguments hold compounds"),
    })
}

fn run_data(game: &mut Game, control: &mut Control, sender: &Source, chain: &Rc<Chain>, modifiers: ChainModifiers) -> Result<(), Failure> {
    run_function(game, control, sender, chain, modifiers, |game, context, functions| {
        let accessor = game.accessor(context, SOURCE)?;
        game.load_data(&accessor);
        match &*game.data(&accessor) {
            Tag::Compound(data) => Ok(Some(instantiate_all(&game.shared.commands, functions, data))),
            _ => unreachable!("data holders hold compounds"),
        }
    })
}

fn run_data_path(game: &mut Game, control: &mut Control, sender: &Source, chain: &Rc<Chain>, modifiers: ChainModifiers) -> Result<(), Failure> {
    run_function(game, control, sender, chain, modifiers, |game, context, functions| {
        let accessor = game.accessor(context, SOURCE)?;
        game.load_data(&accessor);
        let path = nbt_path(context, PATH);
        game.read_path_unordered(&accessor, path, |found| match &*only(found)? {
            Tag::Compound(arguments) => Ok(Some(instantiate_all(&game.shared.commands, functions, arguments))),
            other => Err(failure(
                "commands.function.error.argument_not_compound",
                vec![Tag::String(other.type_name().to_owned())],
            )),
        })
    })
}

fn run_function(
    game: &mut Game,
    control: &mut Control,
    sender: &Source,
    chain: &Rc<Chain>,
    modifiers: ChainModifiers,
    instances: impl FnOnce(&mut Game, &Ctx, &[Rc<CommandFunction>]) -> Result<Option<Instances>, CommandError>,
) -> Result<(), Failure> {
    let context = chain.executable.copy_for(Rc::clone(sender));
    let (id, functions) = game.function_collection(&context, NAME)?;
    if functions.is_empty() {
        return Err(failure("commands.function.scheduled.no_functions", vec![Tag::String(id.to_owned())]).into());
    }
    let mut prepared = instances(game, &context, &functions)?.map(IntoIterator::into_iter);
    let common = sender.for_functions();
    let message = || match functions.as_slice() {
        [only] => Text::translatable("commands.function.scheduled.single", vec![Tag::String(only.id.to_string())]).into_tag(),
        _ => {
            let names = functions.iter().map(|function| Tag::String(function.id.to_string())).collect();
            Text::translatable("commands.function.scheduled.multiple", vec![format_list(names)]).into_tag()
        }
    };
    game.send_success(sender, message, true);
    if modifiers.returns {
        let output = sender.callback.chain(&control.frame().result);
        for function in &functions {
            let collector = decorate(sender, &function.id, &output);
            queue_call(control, next_instance(&game.shared.commands, &mut prepared, function)?, &common, collector, true);
        }
        control.queue(Action::Fallthrough);
        return Ok(());
    }
    let original = sender.callback.clone();
    if functions.len() == 1 || original.is_empty() {
        for function in &functions {
            let collector = decorate(sender, &function.id, &original);
            queue_call(control, next_instance(&game.shared.commands, &mut prepared, function)?, &common, collector, false);
        }
        return Ok(());
    }
    let accumulator = Rc::new(Accumulator::default());
    let partial = Callback::of(Sink::Accumulate(Rc::clone(&accumulator)));
    for function in &functions {
        let collector = decorate(sender, &function.id, &partial);
        queue_call(control, next_instance(&game.shared.commands, &mut prepared, function)?, &common, collector, false);
    }
    control.queue(Action::Accumulated {
        accumulator,
        callback: original,
    });
    Ok(())
}

fn decorate(sender: &Source, id: &Rc<str>, callback: &Callback) -> Callback {
    if sender.silent {
        return callback.clone();
    }
    let signal = Sink::FunctionResult {
        source: Rc::clone(sender),
        function: Rc::clone(id),
    };
    Callback::of(signal).chain(callback)
}

type Instances = SmallVec<[Result<Rc<Instantiated>, Failure>; 1]>;

fn instantiate_all(commands: &Commands, functions: &[Rc<CommandFunction>], arguments: &Compound) -> Instances {
    let mut instances = Instances::new();
    for function in functions {
        let instance = instantiate(commands, function, Some(arguments), CALL_FAILURE);
        let failed = instance.is_err();
        instances.push(instance);
        if failed {
            break;
        }
    }
    instances
}

fn next_instance(
    commands: &Commands,
    prepared: &mut Option<smallvec::IntoIter<[Result<Rc<Instantiated>, Failure>; 1]>>,
    function: &CommandFunction,
) -> Result<Rc<Instantiated>, Failure> {
    match prepared {
        Some(instances) => instances.next().expect("functions after a failed instantiation are never queued"),
        None => instantiate(commands, function, None, CALL_FAILURE),
    }
}

fn queue_call(control: &mut Control, function: Rc<Instantiated>, source: &Source, callback: Callback, returns_parent: bool) {
    control.queue(Action::Call {
        function,
        callback,
        returns_parent,
        source: Rc::clone(source),
    });
}

fn instantiate(commands: &Commands, function: &CommandFunction, arguments: Option<&Compound>, key: &'static str) -> Result<Rc<Instantiated>, Failure> {
    function.instantiate(commands, arguments).map_err(|Instantiation(reason)| failure(key, vec![Tag::String(function.id.to_string()), reason]).into())
}

fn return_value(game: &mut Game, control: &mut Control, sender: &Source, chain: &Rc<Chain>, _: ChainModifiers) -> Result<(), Failure> {
    let value = integer(&chain.executable, VALUE);
    game.report_result(&sender.callback, true, value)?;
    game.report_result(&control.frame().result, true, value)?;
    control.discard_frame();
    Ok(())
}

fn return_fail(game: &mut Game, control: &mut Control, sender: &Source, _: &Rc<Chain>, _: ChainModifiers) -> Result<(), Failure> {
    game.report_result(&sender.callback, false, 0)?;
    game.report_result(&control.frame().result, false, 0)?;
    control.discard_frame();
    Ok(())
}

pub fn return_run(_: &mut Game, control: &mut Control, mut step: Step) -> Result<(), Escape> {
    if step.sources.is_empty() {
        if step.modifiers.returns {
            control.queue(Action::Fallthrough);
        }
        return Ok(());
    }
    control.discard_frame();
    let modifiers = ChainModifiers {
        returns: true,
        ..step.modifiers
    };
    let sources = std::mem::take(&mut step.sources);
    control.queue(Action::Build(step.next(modifiers, sources)));
    Ok(())
}

pub fn if_function<const PASSES_NONZERO: bool>(game: &mut Game, control: &mut Control, step: Step) -> Result<(), Escape> {
    let context = step.chain.modifiers[step.stage].copy_for(Rc::clone(&step.original));
    let functions = match game.function_collection(&context, NAME) {
        Ok((_, functions)) => functions,
        Err(error) => {
            game.handle_error(&step.original, error, step.modifiers.forked);
            return Ok(());
        }
    };
    if functions.is_empty() {
        return Ok(());
    }
    let mut instantiated = Vec::with_capacity(functions.len());
    for function in &functions {
        match instantiate(&game.shared.commands, function, None, "commands.execute.function.instantiationFailure") {
            Ok(function) => instantiated.push(function),
            Err(Failure::Syntax(error)) => {
                game.handle_error(&step.original, error, step.modifiers.forked);
                break;
            }
            Err(Failure::Escape(escape)) => return Err(escape),
        }
    }
    let instantiated: Rc<[Rc<Instantiated>]> = Rc::from(instantiated);
    let passed = Rc::new(RefCell::new(Sources::new()));
    for source in &step.sources {
        let output = Callback::of(Sink::Filter {
            passes_nonzero: PASSES_NONZERO,
            source: Rc::clone(source),
            passed: Rc::clone(&passed),
        });
        control.queue(Action::Isolated {
            functions: Rc::clone(&instantiated),
            source: source.for_functions(),
            output,
        });
    }
    let modifiers = step.modifiers;
    control.queue(Action::Filtered(step.next(modifiers, Sources::new()), passed));
    Ok(())
}
