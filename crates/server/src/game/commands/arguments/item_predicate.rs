use std::iter::once;

use calcite_brigadier::{BuiltIn, StringReader, Suggestions, SyntaxError};
use calcite_codec::DataResult;
use calcite_data::registry;
use calcite_items::{
    ItemTest, component_id, decode_component, decode_count, decode_predicate, is_persistent, item_tag,
    persistent_components,
};
use calcite_nbt::Tag;

use super::super::message::{CommandError, Message, failure_at, string as string_tag};
use super::super::suggestions::{Builder, suggest_matching, suggest_resources};
use super::item_stack::CommandItems;
use super::read_identifier;

const ITEMS: &str = "minecraft:item";
const PREDICATE_TYPES: &str = "minecraft:data_component_predicate_type";
const COUNT: &str = "minecraft:count";

#[derive(Clone, Copy)]
enum Hint {
    Nothing,
    Symbol(char),
    Items,
    Tags,
    Components,
    Predicates,
}

struct Entry {
    hint: Hint,
    error: CommandError,
}

#[derive(Default)]
struct Errors {
    cursor: Option<usize>,
    entries: Vec<Entry>,
}

impl Errors {
    fn reach(&mut self, cursor: usize) -> bool {
        if self.cursor.is_none_or(|last| cursor > last) {
            self.cursor = Some(cursor);
            self.entries.clear();
        }
        self.cursor == Some(cursor)
    }

    fn store(&mut self, cursor: usize, hint: Hint, error: impl FnOnce() -> CommandError) {
        if self.reach(cursor) {
            self.entries.push(Entry { hint, error: error() });
        }
    }
}

enum Component {
    Count,
    Typed(u16),
}

enum Predicate {
    Count,
    Typed(&'static str),
    Exists(u16),
}

struct Parser<'r, 's> {
    reader: &'r mut StringReader<'s>,
    errors: Errors,
    items: CommandItems,
    aborted: Option<CommandError>,
}

impl<'r, 's> Parser<'r, 's> {
    fn new(reader: &'r mut StringReader<'s>) -> Parser<'r, 's> {
        Parser {
            reader,
            errors: Errors::default(),
            items: CommandItems::new(),
            aborted: None,
        }
    }

    fn at(&self, cursor: usize) -> StringReader<'s> {
        let mut at = *self.reader;
        at.set_cursor(cursor);
        at
    }

    fn character(&mut self, symbol: char) -> bool {
        self.reader.skip_whitespace();
        let cursor = self.reader.cursor();
        if self.reader.peek() == Some(symbol) {
            self.reader.skip();
            return true;
        }
        let at = self.at(cursor);
        self.errors.store(cursor, Hint::Symbol(symbol), || {
            SyntaxError::at(
                Message::from(BuiltIn::LiteralIncorrect {
                    expected: symbol.to_string(),
                }),
                &at,
            )
        });
        false
    }

    fn lookup<T>(
        &mut self,
        hint: Hint,
        validate: impl FnOnce(&str, &StringReader) -> Result<T, CommandError>,
    ) -> Option<T> {
        self.reader.skip_whitespace();
        let mark = self.reader.cursor();
        let id = read_identifier(self.reader).ok().filter(|_| self.reader.cursor() > mark);
        let Some(id) = id else {
            let at = self.at(mark);
            self.errors.store(mark, hint, || failure_at("argument.id.invalid", Vec::new(), &at));
            return None;
        };
        match validate(&id, self.reader) {
            Ok(value) => Some(value),
            Err(error) => {
                self.errors.store(mark, hint, || error);
                None
            }
        }
    }

    fn top(&mut self) -> Option<Vec<ItemTest>> {
        let kind = self.kind()?;
        let after = self.reader.cursor();
        let mut tests: Vec<ItemTest> = kind.into_iter().collect();
        if !self.character('[') {
            self.reader.set_cursor(after);
            return Some(tests);
        }
        let mark = self.reader.cursor();
        match self.conditions() {
            Some(conditions) => tests.extend(conditions),
            None => self.reader.set_cursor(mark),
        }
        self.character(']').then_some(tests)
    }

    fn kind(&mut self) -> Option<Option<ItemTest>> {
        let start = self.reader.cursor();
        if let Some(item) = self.lookup(Hint::Items, element_id) {
            return Some(Some(ItemTest::Item(item)));
        }
        self.reader.set_cursor(start);
        if self.character('#') {
            return self.lookup(Hint::Tags, tagged_items).map(|items| Some(ItemTest::Tag(items)));
        }
        self.reader.set_cursor(start);
        self.character('*').then_some(None)
    }

    fn conditions(&mut self) -> Option<Vec<ItemTest>> {
        let mut conditions = vec![any_of(self.alternatives()?)];
        loop {
            let mark = self.reader.cursor();
            let next = if self.character(',') { self.alternatives() } else { None };
            match next {
                Some(alternatives) => conditions.push(any_of(alternatives)),
                None => {
                    self.reader.set_cursor(mark);
                    return Some(conditions);
                }
            }
        }
    }

    fn alternatives(&mut self) -> Option<Vec<ItemTest>> {
        let mut alternatives = vec![self.term()?];
        loop {
            let mark = self.reader.cursor();
            let next = if self.character('|') { self.term() } else { None };
            match next {
                Some(term) => alternatives.push(term),
                None => {
                    self.reader.set_cursor(mark);
                    return Some(alternatives);
                }
            }
        }
    }

    fn term(&mut self) -> Option<ItemTest> {
        let start = self.reader.cursor();
        if let Some(test) = self.test() {
            return Some(test);
        }
        self.reader.set_cursor(start);
        if self.character('!') {
            return self.test().map(|test| ItemTest::Not(Box::new(test)));
        }
        None
    }

    fn test(&mut self) -> Option<ItemTest> {
        if self.aborted.is_some() {
            return None;
        }
        let start = self.reader.cursor();
        let component = self.lookup(Hint::Components, component_kind);
        let after_component = self.reader.cursor();
        if let Some(kind) = &component
            && self.character('=')
        {
            let value = self.tag()?;
            return self.component_test(kind, &value);
        }
        self.reader.set_cursor(start);
        if let Some(kind) = self.lookup(Hint::Predicates, predicate_kind)
            && self.character('~')
        {
            let value = self.tag()?;
            return self.predicate_test(kind, &value);
        }
        let kind = component?;
        self.reader.set_cursor(after_component);
        Some(match kind {
            Component::Count => ItemTest::AllOf(Vec::new()),
            Component::Typed(id) => ItemTest::Has(id),
        })
    }

    fn tag(&mut self) -> Option<Tag> {
        self.reader.skip_whitespace();
        let mark = self.reader.cursor();
        match calcite_snbt::parse::<Message>(self.reader) {
            Ok(tag) => Some(tag),
            Err(error) => {
                self.errors.store(mark, Hint::Nothing, || error);
                None
            }
        }
    }

    fn component_test(&mut self, kind: &Component, value: &Tag) -> Option<ItemTest> {
        let (name, decoded) = match kind {
            Component::Count => (COUNT, decode_count(&self.items, value).detach()),
            Component::Typed(id) => (
                calcite_items::component_name(*id),
                decode_component(&self.items, *id, value)
                    .detach()
                    .map(|expected| ItemTest::Equals(*id, expected)),
            ),
        };
        self.checked("arguments.item.component.malformed", name, decoded)
    }

    fn predicate_test(&mut self, kind: Predicate, value: &Tag) -> Option<ItemTest> {
        let (name, decoded) = match kind {
            Predicate::Count => (COUNT, decode_count(&self.items, value).detach()),
            Predicate::Typed(name) => (name, decode_predicate(&self.items, name, value).expect("every component predicate type has a codec").detach()),
            Predicate::Exists(id) => (
                calcite_items::component_name(id),
                calcite_codec::map(value).map(|_| ItemTest::Has(id)).detach(),
            ),
        };
        self.checked("arguments.item.predicate.malformed", name, decoded)
    }

    fn checked(&mut self, key: &str, name: &str, decoded: DataResult<'static, ItemTest>) -> Option<ItemTest> {
        if let Some(error) = self.items.interrupted(self.reader) {
            self.aborted = Some(error);
            return None;
        }
        match decoded {
            DataResult::Success(test) => Some(test),
            DataResult::Error(message, _) => {
                let cursor = self.reader.cursor();
                let error = failure_at(key, vec![string_tag(name), string_tag(&message.render())], self.reader);
                self.errors.store(cursor, Hint::Nothing, || error);
                None
            }
        }
    }
}

fn element_id(id: &str, reader: &StringReader) -> Result<u32, CommandError> {
    registry(ITEMS)
        .and_then(|items| items.id_of(id))
        .map(|item| item as u32)
        .ok_or_else(|| failure_at("argument.item.id.invalid", vec![string_tag(id)], reader))
}

fn tagged_items(id: &str, reader: &StringReader) -> Result<Vec<u32>, CommandError> {
    item_tag(id).ok_or_else(|| failure_at("arguments.item.tag.unknown", vec![string_tag(id)], reader))
}

fn component_kind(id: &str, reader: &StringReader) -> Result<Component, CommandError> {
    if id == COUNT {
        return Ok(Component::Count);
    }
    component_id(id)
        .filter(|component| is_persistent(*component))
        .map(Component::Typed)
        .ok_or_else(|| failure_at("arguments.item.component.unknown", vec![string_tag(id)], reader))
}

fn predicate_kind(id: &str, reader: &StringReader) -> Result<Predicate, CommandError> {
    if id == COUNT {
        return Ok(Predicate::Count);
    }
    let predicates = registry(PREDICATE_TYPES).expect("vanilla has component predicate types");
    if let Some(index) = predicates.id_of(id) {
        return Ok(Predicate::Typed(predicates.entries[index]));
    }
    component_id(id)
        .map(Predicate::Exists)
        .ok_or_else(|| failure_at("arguments.item.predicate.unknown", vec![string_tag(id)], reader))
}

fn any_of(mut alternatives: Vec<ItemTest>) -> ItemTest {
    match alternatives.len() {
        1 => alternatives.remove(0),
        _ => ItemTest::AnyOf(alternatives),
    }
}

pub fn parse_item_predicate(reader: &mut StringReader) -> Result<ItemTest, CommandError> {
    let mut parser = Parser::new(reader);
    let parsed = parser.top();
    if let Some(error) = parser.aborted.take() {
        return Err(error);
    }
    match parsed {
        Some(tests) => Ok(ItemTest::AllOf(tests)),
        None => Err(parser.errors.entries.into_iter().next().expect("a failed parse stores its error").error),
    }
}

pub fn suggest_item_predicate(builder: Builder) -> Suggestions<Message> {
    let mut reader = StringReader::new(builder.input());
    reader.set_cursor(builder.start());
    let mut parser = Parser::new(&mut reader);
    if parser.top().is_some() {
        let end = parser.reader.cursor();
        parser.errors.reach(end);
    }
    let errors = parser.errors;
    let Some(cursor) = errors.cursor.filter(|_| !errors.entries.is_empty()) else {
        return builder.build();
    };
    let mut builder = builder.create_offset(cursor);
    for entry in &errors.entries {
        match entry.hint {
            Hint::Nothing => {}
            Hint::Symbol(symbol) => suggest_matching([symbol.to_string().as_str()], &mut builder),
            Hint::Items => {
                let items = registry(ITEMS).map_or(&[][..], |items| items.entries);
                suggest_resources(items.iter().copied(), &mut builder, "");
            }
            Hint::Tags => suggest_resources(calcite_data::tags().names(ITEMS), &mut builder, ""),
            Hint::Components => {
                let predicates = registry(PREDICATE_TYPES).map_or(&[][..], |predicates| predicates.entries);
                suggest_resources(once(COUNT).chain(predicates.iter().copied()), &mut builder, "");
            }
            Hint::Predicates => suggest_resources(once(COUNT).chain(persistent_components()), &mut builder, ""),
        }
    }
    builder.build()
}
