use std::rc::Rc;

use calcite_nbt::Tag;

use super::super::super::Game;
use crate::uncaught::suppressing;
use super::super::super::text::Text;
use super::super::message::{CommandError, escaped, failure};
use super::super::source::{CommandSource, Source, Sources};
use super::super::{Chain, Ctx, Executor, Filter, Modifier};
use super::{Action, ChainModifiers, Control, Escape, Execution, Failure, Frame, Step, escalate, schedule};

impl Game {
    pub(super) fn build_contexts(&mut self, execution: &mut Execution, frame: &Rc<Frame>, step: Step) -> Result<(), Escape> {
        let Step {
            chain,
            mut stage,
            mut modifiers,
            original,
            mut sources,
        } = step;
        while stage < chain.modifiers.len() {
            let context = &chain.modifiers[stage];
            let handlers = chain.stage(stage);
            if handlers.forks {
                modifiers.forked = true;
            }
            if let Some(custom) = handlers.custom_modifier {
                let mut control = Control {
                    execution: &mut *execution,
                    frame,
                };
                let step = Step {
                    chain: Rc::clone(&chain),
                    stage,
                    modifiers,
                    original,
                    sources,
                };
                return custom(self, &mut control, step);
            }
            if let Some(filter) = handlers.filter {
                execution.increment_cost();
                let forked = modifiers.forked;
                let mut kept = 0;
                for index in 0..sources.len() {
                    let passed = match self.run_filter(filter, &context.copy_for(Rc::clone(&sources[index]))) {
                        Ok(passed) => passed,
                        Err(error) => {
                            let error = escalate(error)?;
                            if !forked {
                                self.handle_error(&sources[index], error, false);
                                return Ok(());
                            }
                            false
                        }
                    };
                    if (kept + usize::from(passed)) as i64 >= i64::from(execution.fork_limit) {
                        let error = failure("command.forkLimit", vec![Tag::Int(execution.fork_limit)]);
                        self.handle_error(&original, error, forked);
                        return Ok(());
                    }
                    if passed {
                        sources.swap(kept, index);
                        kept += 1;
                    }
                }
                sources.truncate(kept);
                stage += 1;
                continue;
            }
            if let Some(modifier) = handlers.modifier {
                execution.increment_cost();
                let forked = modifiers.forked;
                let mut next = Sources::new();
                for source in &sources {
                    let found = match self.run_modifier(modifier, &context.copy_for(Rc::clone(source))) {
                        Ok(found) => found,
                        Err(error) => {
                            let error = escalate(error)?;
                            if !forked {
                                self.handle_error(source, error, false);
                                return Ok(());
                            }
                            Sources::new()
                        }
                    };
                    if (next.len() + found.len()) as i64 >= i64::from(execution.fork_limit) {
                        let error = failure("command.forkLimit", vec![Tag::Int(execution.fork_limit)]);
                        self.handle_error(&original, error, forked);
                        return Ok(());
                    }
                    if next.is_empty() {
                        next = found;
                    } else {
                        next.extend(found);
                    }
                }
                sources = next;
            }
            stage += 1;
        }
        if sources.is_empty() {
            if modifiers.returns {
                execution.queue(frame, Action::Fallthrough);
            }
            return Ok(());
        }
        if let Some(custom) = chain.custom_executor {
            for source in &sources {
                let mut control = Control {
                        execution: &mut *execution,
                        frame,
                    };
                match custom(self, &mut control, source, &chain, modifiers) {
                    Ok(()) => {}
                    Err(Failure::Syntax(error)) => {
                        let error = escalate(error)?;
                        self.handle_error(source, error, modifiers.forked);
                        self.report_result(&source.callback, false, 0)?;
                    }
                    Err(Failure::Escape(escape)) => return Err(escape),
                }
            }
            return Ok(());
        }
        if modifiers.returns {
            let first = &sources[0];
            sources = smallvec::smallvec![first.with_callback(first.callback.chain(&frame.result))];
        }
        if sources.len() == 1 && execution.quota > 0 && !execution.overflow && self.reentrant.is_empty() {
            return self.execute_command(execution, frame.depth, modifiers, &chain, &sources[0]);
        }
        schedule(
            execution,
            frame,
            sources.len(),
            |index| execute_action(modifiers, &chain, &sources[index]),
            |next| Action::Executes {
                modifiers,
                chain: Rc::clone(&chain),
                sources: Rc::from(sources.as_slice()),
                next,
            },
        );
        Ok(())
    }

    pub(super) fn execute_command(
        &mut self,
        execution: &mut Execution,
        depth: u32,
        modifiers: ChainModifiers,
        chain: &Chain,
        source: &Source,
    ) -> Result<(), Escape> {
        execution.increment_cost();
        let context = chain.executable.copy_for(Rc::clone(source));
        let executed = if let Some(binding) = &chain.plugin_executor {
            Some(self.execute_plugin_command(binding, &context))
        } else {
            chain.executor.map(|executor| self.execute_resolving_signs(executor, &context))
        };
        let result = match executed {
            None => {
                self.send_failure(source, command_failed());
                Ok(())
            }
            Some(Ok(result)) => self.report_result(&source.callback, true, result).map(|()| {
                let returned = if modifiers.forked { 1 } else { result };
                self.trace(|tracer| tracer.on_return(depth, &chain.executable.input, returned));
            }),
            Some(Err(error)) => match escalate(error) {
                Ok(error) => self.report_result(&source.callback, false, 0).map(|()| {
                    if modifiers.forked {
                        self.trace(|tracer| tracer.on_return(depth, &chain.executable.input, 0));
                    } else {
                        self.handle_error(source, error, false);
                    }
                }),
                Err(escape) => Err(escape),
            },
        };
        self.settle_after_command();
        result
    }

    fn execute_resolving_signs(&mut self, executor: Executor, context: &Ctx) -> Result<i32, CommandError> {
        let result = suppressing(|| executor(self, context)).unwrap_or_else(|thrown| Err(escaped(thrown)));
        if self.shared.world.follow_ups.take_block_text() {
            self.resolve_signs();
            self.resolve_lecterns();
        }
        result
    }

    fn run_filter(&mut self, filter: Filter, context: &Ctx) -> Result<bool, CommandError> {
        suppressing(|| filter(self, context)).unwrap_or_else(|thrown| Err(escaped(thrown)))
    }

    fn run_modifier(&mut self, modifier: Modifier, context: &Ctx) -> Result<Sources, CommandError> {
        suppressing(|| modifier(self, context)).unwrap_or_else(|thrown| Err(escaped(thrown)))
    }

    pub(in crate::game) fn handle_error(&self, source: &CommandSource, error: CommandError, forked: bool) {
        self.trace(|tracer| tracer.on_error(&calcite_protocol::plain_text(&error.message.text())));
        if !forked && !source.silent {
            self.send_failure(source, error.into_fields().message.into_text());
        }
    }
}

pub(super) fn execute_action(modifiers: ChainModifiers, chain: &Rc<Chain>, source: &Source) -> Action {
    Action::Execute {
        modifiers,
        chain: Rc::clone(chain),
        source: Rc::clone(source),
    }
}

fn command_failed() -> Tag {
    Text::translatable("command.failed", Vec::new()).into_tag()
}
