use std::collections::BTreeMap;

use calcite_data::COMMAND_NODES;

use super::{Commands, node_paths};

fn missing(commands: &Commands, id: usize) -> Vec<String> {
    let node = &COMMAND_NODES[id];
    let mut gaps = Vec::new();
    if node.executable && commands.executor(id).is_none() && commands.custom_executor(id).is_none() {
        gaps.push("executor".to_owned());
    }
    if node.suggests && commands.suggester(id).is_none() {
        gaps.push("suggestions".to_owned());
    }
    gaps
}

#[test]
#[ignore = "prints the command nodes that are not ported"]
fn print_command_inventory() {
    let commands = Commands::load().unwrap_or_else(|error| panic!("{error}"));
    let (_, paths) = node_paths();
    let mut by_command: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut totals: BTreeMap<&str, usize> = BTreeMap::new();
    for (id, path) in paths.iter().enumerate().skip(1) {
        let root = path.split(' ').next().unwrap_or_default();
        *totals.entry(root).or_default() += 1;
        let gaps = missing(&commands, id);
        if !gaps.is_empty() {
            by_command.entry(root).or_default().push(format!("{path}: {}", gaps.join(", ")));
        }
    }
    for (command, lines) in &by_command {
        println!("== {command} ({} of {} nodes)", lines.len(), totals[command]);
        for line in lines {
            println!("  {line}");
        }
    }
}
