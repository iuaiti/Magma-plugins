use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::hash::BuildHasherDefault;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use calcite_data::NameHasher;
use calcite_java::{hash_map_order, identifier_hash};

use super::super::commands::{Commands, Source};
use super::super::packs::{PACKS, Resources, build_tags, load_tags, tags_dir};
use super::CommandFunction;
use super::parse::{LoadError, from_lines, split_lines};
use crate::log;

const COMPLETION_EXCEPTION: &str = "java.util.concurrent.CompletionException";

pub const WORKER_THREAD: &str = "Worker-Main-1";

static GENERATIONS: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct FunctionLibrary {
    functions: HashMap<String, Rc<CommandFunction>, BuildHasherDefault<NameHasher>>,
    tags: HashMap<String, Vec<Rc<CommandFunction>>>,
    generation: u64,
}

#[derive(Default)]
pub struct FunctionCache(RefCell<Option<(u64, Weak<CommandFunction>)>>);

impl Clone for FunctionCache {
    fn clone(&self) -> FunctionCache {
        FunctionCache::default()
    }
}

impl PartialEq for FunctionCache {
    fn eq(&self, _: &FunctionCache) -> bool {
        true
    }
}

impl fmt::Debug for FunctionCache {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("FunctionCache")
    }
}

pub struct FunctionLoad<'a> {
    pub commands: &'a Commands,
    pub resources: &'a Resources,
    pub compilation: &'a Source,
    pub thread: &'a str,
}

impl FunctionLibrary {
    pub fn load(load: &FunctionLoad) -> FunctionLibrary {
        let builders = load_tags(load.resources, &tags_dir(&PACKS.function_registry), WORKER_THREAD);
        let listed = load.resources.list(&PACKS.function_folder, &PACKS.function_suffix, WORKER_THREAD);
        let mut results: Vec<(String, Result<CommandFunction, LoadError>)> = Vec::with_capacity(listed.len());
        for (location, resource) in listed {
            let Some(id) = location.strip(&PACKS.function_folder, &PACKS.function_suffix) else {
                continue;
            };
            let parsed = match resource.read() {
                Ok(text) => from_lines(load.commands, &id, &split_lines(&text), load.compilation),
                Err(error) => Err(LoadError {
                    exceptions: vec![format!("java.io.UncheckedIOException: {error}")],
                }),
            };
            results.push((id, parsed));
        }
        let hashes: Vec<i32> = results.iter().map(|(id, _)| identifier_hash(id)).collect();
        let order = hash_map_order(&hashes);
        let mut slots: Vec<Option<(String, Result<CommandFunction, LoadError>)>> = results.into_iter().map(Some).collect();
        let mut functions = HashMap::default();
        for index in order {
            let Some((id, parsed)) = slots[index].take() else {
                continue;
            };
            match parsed {
                Ok(function) => {
                    functions.insert(id, Rc::new(function));
                }
                Err(error) => log::error_from(load.thread, &failure_report(&id, &error)),
            }
        }
        let tags = build_tags(&builders, |id, _| functions.get(id).cloned(), load.thread);
        let generation = GENERATIONS.fetch_add(1, Ordering::Relaxed);
        FunctionLibrary { functions, tags, generation }
    }

    pub fn function(&self, id: &str) -> Option<&Rc<CommandFunction>> {
        self.functions.get(id)
    }

    pub fn function_cached(&self, id: &str, cache: &FunctionCache) -> Option<Rc<CommandFunction>> {
        if let Some((generation, function)) = &*cache.0.borrow()
            && *generation == self.generation
            && let Some(function) = function.upgrade()
        {
            return Some(function);
        }
        let function = self.functions.get(id)?;
        *cache.0.borrow_mut() = Some((self.generation, Rc::downgrade(function)));
        Some(Rc::clone(function))
    }

    pub fn tag(&self, id: &str) -> &[Rc<CommandFunction>] {
        self.find_tag(id).unwrap_or(&[])
    }

    pub fn find_tag(&self, id: &str) -> Option<&[Rc<CommandFunction>]> {
        self.tags.get(id).map(Vec::as_slice)
    }

    pub fn function_names(&self) -> impl Iterator<Item = &str> {
        let mut names: Vec<&str> = self.functions.keys().map(String::as_str).collect();
        names.sort_unstable();
        names.into_iter()
    }

    pub fn tag_names(&self) -> impl Iterator<Item = &str> {
        self.tags.keys().map(String::as_str)
    }
}

impl PartialEq for CommandFunction {
    fn eq(&self, other: &CommandFunction) -> bool {
        self.id == other.id
    }
}

fn failure_report(id: &str, error: &LoadError) -> String {
    let mut report = format!("Failed to load function {id}");
    if let Some(first) = error.exceptions.first() {
        report.push_str(&format!("\n{COMPLETION_EXCEPTION}: {first}"));
    }
    for cause in &error.exceptions {
        report.push_str(&format!("\nCaused by: {cause}"));
    }
    report
}
