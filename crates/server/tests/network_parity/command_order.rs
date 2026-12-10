use std::collections::VecDeque;

use calcite_data::registry;
use calcite_protocol::Reader;

use super::normalize::hex;

const TYPE_MASK: u8 = 3;
const LITERAL: u8 = 1;
const ARGUMENT: u8 = 2;
const REDIRECT: u8 = 8;
const SUGGESTIONS: u8 = 16;
const HAS_MIN: u8 = 1;
const HAS_MAX: u8 = 2;
const MAX_NAME: usize = 32767;
const ARGUMENT_TYPES: &str = "minecraft:command_argument_type";
const SUGGESTION_TYPES: &str = "minecraft:command_suggestion_type";
const LITERAL_SUGGESTIONS: &str = "minecraft:literal";
const SHUFFLED: &str = "gamerule";
const RULE_LINE: &str = "/gamerule ";
const RULE_CHOICES: &str = "/gamerule (";
const STRING_TAG: u8 = 8;
pub const RULE_ENTRY: &str = "system_chat ";

struct Node {
    flags: u8,
    children: Vec<usize>,
    redirect: Option<usize>,
    name: String,
    parser: String,
}

pub fn sorted_commands(mut reader: Reader) -> String {
    let count = reader.varint().expect("node count") as usize;
    let mut nodes: Vec<Node> = (0..count).map(|_| read_node(&mut reader)).collect();
    let root = reader.varint().expect("root index") as usize;
    let shuffled = nodes[root]
        .children
        .iter()
        .copied()
        .find(|&child| nodes[child].name == SHUFFLED);
    if let Some(shuffled) = shuffled {
        let mut children = std::mem::take(&mut nodes[shuffled].children);
        children.sort_by(|&left, &right| nodes[left].name.cmp(&nodes[right].name));
        nodes[shuffled].children = children;
    }
    let mut ids = vec![None; count];
    let mut order = Vec::with_capacity(count);
    let mut queue = VecDeque::from([root]);
    while let Some(node) = queue.pop_front() {
        if ids[node].is_none() {
            ids[node] = Some(order.len());
            order.push(node);
            queue.extend(nodes[node].children.iter().copied());
            queue.extend(nodes[node].redirect);
        }
    }
    let id = |node: usize| ids[node].expect("every node is reachable from the root");
    let shown: Vec<String> = order
        .iter()
        .map(|&node| {
            let node = &nodes[node];
            let children: Vec<String> = node.children.iter().map(|&child| id(child).to_string()).collect();
            let redirect = node.redirect.map(|target| id(target).to_string()).unwrap_or_default();
            format!("{:02x} [{}] {redirect} {} {}", node.flags, children.join(","), node.name, node.parser)
        })
        .collect();
    format!("commands root {} {}", id(root), shown.join(" | "))
}

fn read_node(reader: &mut Reader) -> Node {
    let flags = reader.u8().expect("node flags");
    let count = reader.varint().expect("child count");
    let children = (0..count)
        .map(|_| reader.varint().expect("child index") as usize)
        .collect();
    let redirect = (flags & REDIRECT != 0).then(|| reader.varint().expect("redirect") as usize);
    let kind = flags & TYPE_MASK;
    let name = if kind == LITERAL || kind == ARGUMENT {
        reader.utf(MAX_NAME).expect("node name")
    } else {
        String::new()
    };
    let mut parser = if kind == ARGUMENT { read_parser(reader) } else { String::new() };
    if flags & SUGGESTIONS != 0 {
        parser.push_str(&format!(" suggests {}", read_suggestion(reader)));
    }
    Node {
        flags,
        children,
        redirect,
        name,
        parser,
    }
}

fn read_parser(reader: &mut Reader) -> String {
    let id = reader.varint().expect("parser id") as usize;
    let name = registry(ARGUMENT_TYPES)
        .and_then(|types| types.name_of(id))
        .expect("parsers come from the registry");
    let properties = match name {
        "minecraft:float" | "minecraft:integer" | "minecraft:time" => bounds(reader, |reader| {
            format!("{:x}", reader.i32().expect("bound"))
        }),
        "minecraft:double" | "minecraft:long" => bounds(reader, |reader| {
            format!("{:x}", reader.i64().expect("bound"))
        }),
        "minecraft:entity" | "minecraft:score_holder" | "minecraft:vec2" | "minecraft:vec3" => {
            reader.u8().expect("flags").to_string()
        }
        "minecraft:resource" | "minecraft:resource_or_tag" | "minecraft:resource_selector" => {
            reader.identifier().expect("registry")
        }
        "minecraft:pattern" => pattern(reader),
        "minecraft:context_float_provider"
        | "minecraft:context_int_provider"
        | "minecraft:loot_modifier"
        | "minecraft:loot_predicate"
        | "minecraft:loot_table"
        | "minecraft:slot_source" => reader.varint().expect("context key set").to_string(),
        _ => String::new(),
    };
    format!("{name}({properties})")
}

fn pattern(reader: &mut Reader) -> String {
    let pattern = reader.utf(MAX_NAME).expect("pattern");
    if !reader.bool().expect("error message presence") {
        return pattern;
    }
    let rest = reader.rest();
    let (message, length) = calcite_nbt::read_any_prefix(rest, &mut calcite_nbt::Accounter::unlimited())
        .expect("an error message is a component tag");
    *reader = Reader::new(&rest[length..]);
    format!("{pattern} {message:?}")
}

fn read_suggestion(reader: &mut Reader) -> String {
    let id = reader.varint().expect("suggestion type") as usize;
    let name = registry(SUGGESTION_TYPES)
        .and_then(|types| types.name_of(id))
        .expect("suggestion types come from the registry");
    if name != LITERAL_SUGGESTIONS {
        return name.to_owned();
    }
    let count = reader.varint().expect("literal count");
    let literals: Vec<String> = (0..count).map(|_| reader.utf(MAX_NAME).expect("literal")).collect();
    format!("{name}({})", literals.join(","))
}

fn bounds(reader: &mut Reader, read: fn(&mut Reader) -> String) -> String {
    let flags = reader.u8().expect("bound flags");
    let min = if flags & HAS_MIN != 0 { read(reader) } else { String::new() };
    let max = if flags & HAS_MAX != 0 { read(reader) } else { String::new() };
    format!("{flags} {min} {max}")
}

pub fn rule_usage(packet: &[u8], mut reader: Reader) -> String {
    if !matches!(reader.u8(), Ok(STRING_TAG)) {
        return hex(packet);
    }
    let length = reader.u16().expect("string length") as usize;
    let text = reader.bytes(length).expect("string bytes");
    match std::str::from_utf8(text) {
        Ok(text) if text.starts_with(RULE_LINE) => {
            format!("{RULE_ENTRY}{} {}", sorted_rule_choices(text), hex(reader.rest()))
        }
        _ => hex(packet),
    }
}

pub fn sorted_rule_choices(text: &str) -> String {
    let Some(start) = text.find(RULE_CHOICES) else {
        return text.to_owned();
    };
    let open = start + RULE_CHOICES.len();
    let Some(inner) = text[open..].strip_suffix(')') else {
        return text.to_owned();
    };
    let mut choices: Vec<&str> = inner.split('|').collect();
    choices.sort_unstable();
    format!("{}{})", &text[..open], choices.join("|"))
}
