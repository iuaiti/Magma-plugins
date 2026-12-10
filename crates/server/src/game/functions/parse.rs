use std::rc::Rc;

use calcite_brigadier::StringReader;
use calcite_java::character::utf16_len;

use super::super::commands::{Chain, Commands, Source, exception_text, parse_line, validate_deferred};
use super::library::WORKER_THREAD;
use super::macros::{Macro, MacroEntry};
use super::template::StringTemplate;
use super::{Body, CommandFunction, Instantiated, Thrown};

const CONTINUATION: char = '\\';
const COMMENT: char = '#';
const SLASH: char = '/';
const MACRO: char = '$';
const MAX_LINE_LENGTH: usize = 2_000_000;
const TRUNCATED_LENGTH: usize = 512;
const ILLEGAL_ARGUMENT: &str = "java.lang.IllegalArgumentException";
const ILLEGAL_STATE: &str = "java.lang.IllegalStateException";

pub struct LoadError {
    pub exceptions: Vec<String>,
}

impl LoadError {
    fn argument(message: String) -> LoadError {
        LoadError {
            exceptions: vec![format!("{ILLEGAL_ARGUMENT}: {message}")],
        }
    }
}

pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find(['\n', '\r']) {
            Some(end) => {
                lines.push(&rest[..end]);
                let skip = if rest[end..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[end + skip..];
            }
            None => {
                lines.push(rest);
                rest = "";
            }
        }
    }
    lines
}

fn java_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

pub(super) fn check_length(line: &str) -> Result<(), Thrown> {
    let length = utf16_len(line);
    if length <= MAX_LINE_LENGTH {
        return Ok(());
    }
    let units: Vec<u16> = line.encode_utf16().take(TRUNCATED_LENGTH).collect();
    let truncated = String::from_utf16_lossy(&units);
    Err(Thrown {
        class: ILLEGAL_STATE,
        message: format!("Command too long: {length} characters, contents: {truncated}..."),
    })
}

fn checked_length(line: &str) -> Result<(), LoadError> {
    check_length(line).map_err(|thrown| LoadError { exceptions: vec![thrown.line()] })
}

pub fn from_lines(commands: &Commands, id: &str, lines: &[&str], compilation: &Source) -> Result<CommandFunction, LoadError> {
    let mut plain: Vec<Rc<Chain>> = Vec::new();
    let mut macros: Option<Vec<MacroEntry>> = None;
    let mut parameters: Vec<String> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let number = index + 1;
        let mut line = java_trim(lines[index]).to_owned();
        if line.ends_with(CONTINUATION) {
            loop {
                index += 1;
                if index == lines.len() {
                    return Err(LoadError::argument("Line continuation at end of file".to_owned()));
                }
                line.pop();
                line.push_str(java_trim(lines[index]));
                checked_length(&line)?;
                if !line.ends_with(CONTINUATION) {
                    break;
                }
            }
        }
        index += 1;
        checked_length(&line)?;
        let Some(first) = line.chars().next() else {
            continue;
        };
        if first == COMMENT {
            continue;
        }
        if first == SLASH {
            return Err(LoadError::argument(slash_message(&line, number)));
        }
        if first == MACRO {
            let command = &line[1..];
            let template = StringTemplate::parse(command).map_err(|cause| LoadError {
                exceptions: vec![
                    format!("{ILLEGAL_ARGUMENT}: Can't parse function line {number}: '{command}'"),
                    format!("{ILLEGAL_ARGUMENT}: {cause}"),
                ],
            })?;
            let entries = macros.get_or_insert_with(|| plain.drain(..).map(MacroEntry::Plain).collect());
            let indices = template
                .variables
                .iter()
                .map(|variable| match parameters.iter().position(|known| known == variable) {
                    Some(position) => position,
                    None => {
                        parameters.push(variable.clone());
                        parameters.len() - 1
                    }
                })
                .collect();
            entries.push(MacroEntry::Template {
                template,
                indices,
                compilation: Rc::clone(compilation),
            });
            continue;
        }
        let parsed = parse_line(commands, &line, compilation)
            .map_err(|error| LoadError::argument(format!("Whilst parsing command on line {number}: {}", exception_text(&error))))?;
        validate_deferred(id, [&parsed], WORKER_THREAD).map_err(|message| LoadError {
            exceptions: vec![format!("{ILLEGAL_STATE}: {message}")],
        })?;
        let parsed = Rc::new(parsed);
        match &mut macros {
            Some(entries) => entries.push(MacroEntry::Plain(parsed)),
            None => plain.push(parsed),
        }
    }
    let id: Rc<str> = Rc::from(id);
    let body = match macros {
        Some(entries) => Body::Macro(Macro::new(entries, parameters)),
        None => Body::Plain(Rc::new(Instantiated { id: Rc::clone(&id), lines: plain })),
    };
    Ok(CommandFunction { id, body })
}

fn slash_message(line: &str, number: usize) -> String {
    let mut reader = StringReader::new(line);
    reader.skip();
    if reader.peek() == Some(SLASH) {
        return format!(
            "Unknown or invalid command '{line}' on line {number} (if you intended to make a comment, use '#' not '//')"
        );
    }
    let name = reader.read_unquoted_string();
    format!("Unknown or invalid command '{line}' on line {number} (did you mean '{name}'? Do not use a preceding forwards slash.)")
}
