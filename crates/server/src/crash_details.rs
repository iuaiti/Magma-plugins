use std::fmt::Write;
use std::panic::{self, PanicHookInfo};
use std::sync::Mutex;

use crate::system_info;

const MAX_FRAMES: usize = 64;
const BINARY: &str = "magma-plugin";
#[cfg(target_os = "linux")]
const MAPS: &str = "/proc/self/maps";

static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);

pub fn install() {
    system_info::mark_start();
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let details = describe(info);
        if let Ok(mut last) = LAST_PANIC.lock() {
            *last = Some(details);
        }
        previous(info);
    }));
}

pub fn take_panic() -> Option<String> {
    LAST_PANIC.lock().ok()?.take()
}

fn describe(info: &PanicHookInfo) -> String {
    let thread = std::thread::current();
    let mut out = String::from("-- Panic --\nDetails:\n");
    let _ = writeln!(out, "\tThread: {}", thread.name().unwrap_or("unnamed"));
    if let Some(location) = info.location() {
        let _ = writeln!(out, "\tLocation: {}:{}:{}", location.file(), location.line(), location.column());
    }
    let _ = writeln!(out, "\tMagma Plugin Build: {}", system_info::build());
    out.push_str("\tStack:\n");
    let range = executable_range();
    let mut frames = 0;
    backtrace::trace(|frame| {
        let address = frame.ip() as usize;
        let name = symbol_name(frame);
        let place = match range {
            Some((start, end)) if (start..end).contains(&address) => format!("{BINARY}+{:#x}", address - start),
            _ => format!("{address:#x}"),
        };
        let _ = writeln!(out, "\t\t{place} {}", name.unwrap_or_default());
        frames += 1;
        frames < MAX_FRAMES
    });
    out
}

#[cfg(not(windows))]
fn symbol_name(frame: &backtrace::Frame) -> Option<String> {
    let mut name = None;
    backtrace::resolve_frame(frame, |symbol| {
        if name.is_none() {
            name = symbol.name().map(|found| found.to_string());
        }
    });
    name
}

#[cfg(windows)]
fn symbol_name(_frame: &backtrace::Frame) -> Option<String> {
    None
}

#[cfg(not(target_os = "linux"))]
fn executable_range() -> Option<(usize, usize)> {
    None
}

#[cfg(target_os = "linux")]
fn executable_range() -> Option<(usize, usize)> {
    let executable = std::env::current_exe().ok()?;
    let executable = executable.to_str()?;
    let maps = std::fs::read_to_string(MAPS).ok()?;
    let mapped: Vec<(usize, usize)> = maps
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if *fields.get(5)? != executable {
                return None;
            }
            let (start, end) = fields.first()?.split_once('-')?;
            Some((usize::from_str_radix(start, 16).ok()?, usize::from_str_radix(end, 16).ok()?))
        })
        .collect();
    Some((mapped.iter().map(|range| range.0).min()?, mapped.iter().map(|range| range.1).max()?))
}
