use std::cell::RefCell;
use std::rc::Rc;

use calcite_java::{format_decimal, string_hash};
use calcite_nbt::{Compound, Tag};

use super::super::commands::{Chain, Commands, Source, exception_text, parse_line, validate_deferred};
use super::super::text::Text;
use super::template::StringTemplate;
use super::{Instantiated, Instantiation};
use crate::log::SERVER_THREAD;

const MAX_CACHE_ENTRIES: usize = 64;
const MAX_FRACTION_DIGITS: usize = 15;

pub enum MacroEntry {
    Plain(Rc<Chain>),
    Template {
        template: StringTemplate,
        indices: Vec<usize>,
        compilation: Source,
    },
}

pub struct Macro {
    entries: Vec<MacroEntry>,
    parameters: Vec<String>,
    instance_suffix: i32,
    cache: RefCell<Vec<(Vec<String>, Rc<Instantiated>)>>,
}

impl Macro {
    pub fn new(entries: Vec<MacroEntry>, parameters: Vec<String>) -> Macro {
        let instance_suffix = parameters.iter().fold(1i32, |hash, parameter| hash.wrapping_mul(31).wrapping_add(string_hash(parameter)));
        Macro {
            entries,
            parameters,
            instance_suffix,
            cache: RefCell::new(Vec::new()),
        }
    }

    pub fn instantiate(&self, commands: &Commands, id: &str, arguments: Option<&Compound>) -> Result<Rc<Instantiated>, Instantiation> {
        let id_tag = || Tag::String(id.to_owned());
        let Some(arguments) = arguments else {
            return Err(Instantiation(Text::translatable("commands.function.error.missing_arguments", vec![id_tag()]).into_tag()));
        };
        let mut values = Vec::with_capacity(self.parameters.len());
        for parameter in &self.parameters {
            let Some(value) = arguments.get(parameter) else {
                let message = vec![id_tag(), Tag::String(parameter.clone())];
                return Err(Instantiation(Text::translatable("commands.function.error.missing_argument", message).into_tag()));
            };
            values.push(stringify(value));
        }
        let mut cache = self.cache.borrow_mut();
        if let Some(position) = cache.iter().position(|(known, _)| *known == values) {
            let entry = cache.remove(position);
            let function = Rc::clone(&entry.1);
            cache.push(entry);
            return Ok(function);
        }
        if cache.len() >= MAX_CACHE_ENTRIES {
            cache.remove(0);
        }
        let function = Rc::new(self.substitute_and_parse(commands, id, &values)?);
        cache.push((values, Rc::clone(&function)));
        Ok(function)
    }

    fn substitute_and_parse(&self, commands: &Commands, id: &str, values: &[String]) -> Result<Instantiated, Instantiation> {
        let mut lines = Vec::with_capacity(self.entries.len());
        let mut parsed = Vec::new();
        for entry in &self.entries {
            match entry {
                MacroEntry::Plain(line) => lines.push(Rc::clone(line)),
                MacroEntry::Template {
                    template,
                    indices,
                    compilation,
                } => {
                    let arguments: Vec<&str> = indices.iter().map(|&index| values[index].as_str()).collect();
                    let command = template.substitute(&arguments).map_err(|thrown| validation_failed(id, thrown.message))?;
                    let line = parse_line(commands, &command, compilation).map_err(|error| {
                        let arguments = vec![
                            Tag::String(id.to_owned()),
                            Tag::String(command.clone()),
                            Tag::String(exception_text(&error)),
                        ];
                        Instantiation(Text::translatable("commands.function.error.parse", arguments).into_tag())
                    })?;
                    let line = Rc::new(line);
                    parsed.push(Rc::clone(&line));
                    lines.push(line);
                }
            }
        }
        validate_deferred(id, parsed.iter().map(|line| &**line), SERVER_THREAD).map_err(|message| validation_failed(id, message))?;
        Ok(Instantiated { id: Rc::from(format!("{id}/{}", self.instance_suffix)), lines })
    }
}

fn validation_failed(id: &str, message: String) -> Instantiation {
    Instantiation(Text::translatable("commands.function.error.validation", vec![Tag::String(id.to_owned()), Tag::String(message)]).into_tag())
}

fn stringify(tag: &Tag) -> String {
    match tag {
        Tag::Float(value) => format_decimal(f64::from(*value), MAX_FRACTION_DIGITS),
        Tag::Double(value) => format_decimal(*value, MAX_FRACTION_DIGITS),
        Tag::Byte(value) => value.to_string(),
        Tag::Short(value) => value.to_string(),
        Tag::Long(value) => value.to_string(),
        Tag::String(value) => value.clone(),
        other => other.to_string(),
    }
}

