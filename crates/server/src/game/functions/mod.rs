mod library;
mod macros;
mod parse;
mod run;
mod scheduled;
mod template;

use std::rc::Rc;

use calcite_nbt::{Compound, Tag};

use super::commands::{Chain, Commands};
use super::packs::PACKS;
use macros::Macro;

pub use library::{FunctionCache, FunctionLibrary, FunctionLoad, WORKER_THREAD};
pub use scheduled::{SCHEDULED_FILE, Scheduled, TimerQueue};

#[derive(Debug, PartialEq)]
pub struct Thrown {
    pub class: &'static str,
    pub message: String,
}

impl Thrown {
    pub fn line(&self) -> String {
        format!("{}: {}", self.class, self.message)
    }
}

pub enum Instantiation {
    Failed(Tag),
    Thrown(Thrown),
}

pub struct Instantiated {
    pub id: Rc<str>,
    pub lines: Vec<Rc<Chain>>,
}

enum Body {
    Plain(Rc<Instantiated>),
    Macro(Macro),
}

pub struct CommandFunction {
    pub id: Rc<str>,
    body: Body,
}

impl CommandFunction {
    pub fn is_macro(&self) -> bool {
        matches!(self.body, Body::Macro(_))
    }

    pub fn instantiate(&self, commands: &Commands, arguments: Option<&Compound>) -> Result<Rc<Instantiated>, Instantiation> {
        match &self.body {
            Body::Plain(function) => Ok(Rc::clone(function)),
            Body::Macro(function) => function.instantiate(commands, &self.id, arguments),
        }
    }
}

pub struct Functions {
    pub library: FunctionLibrary,
    ticking: Vec<Rc<CommandFunction>>,
    post_reload: bool,
}

impl Functions {
    pub fn new(library: FunctionLibrary) -> Functions {
        let mut functions = Functions {
            library,
            ticking: Vec::new(),
            post_reload: false,
        };
        functions.post_reload();
        functions
    }

    pub fn replace_library(&mut self, library: FunctionLibrary) {
        self.library = library;
        self.post_reload();
    }

    fn post_reload(&mut self) {
        self.ticking = self.library.tag(&PACKS.tick_tag).to_vec();
        self.post_reload = true;
    }

    pub fn due(&mut self) -> Vec<Rc<CommandFunction>> {
        let mut due = Vec::new();
        if std::mem::take(&mut self.post_reload) {
            due.extend(self.library.tag(&PACKS.load_tag).iter().cloned());
        }
        due.extend(self.ticking.iter().cloned());
        due
    }
}
