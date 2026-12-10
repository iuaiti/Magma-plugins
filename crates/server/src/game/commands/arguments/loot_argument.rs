use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use calcite_brigadier::StringReader;
use calcite_loot::decode::LootDecoder;
use calcite_loot::validate::{Problem, Root, element};
use calcite_loot::{IntProvider, Loot, LootCondition, LootFloat, LootFunction, LootTable, SharedText};

use super::super::message::CommandError;
use super::resource_or_id::{ResourceOrId, parse_decoded};

const PREDICATES: &str = "minecraft:predicate";
const INT_PROVIDERS: &str = "minecraft:context_int_provider";
const FLOAT_PROVIDERS: &str = "minecraft:context_float_provider";
const MODIFIERS: &str = "minecraft:item_modifier";
const TABLES: &str = "minecraft:loot_table";

enum Held<T: 'static> {
    Named(Loot<T>),
    Inline(Arc<T>),
}

impl<T: 'static> Clone for Held<T> {
    fn clone(&self) -> Held<T> {
        match self {
            Held::Named(found) => Held::Named(found.clone()),
            Held::Inline(inline) => Held::Inline(Arc::clone(inline)),
        }
    }
}

impl<T: 'static> Deref for Held<T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self {
            Held::Named(found) => &**found,
            Held::Inline(inline) => &**inline,
        }
    }
}

#[derive(Clone)]
enum Kind {
    Predicate(Held<LootCondition>),
    Int(Arc<IntProvider>),
    Float(Arc<LootFloat>),
    Modifier(Held<LootFunction>, Arc<[SharedText]>),
    Table(Held<LootTable>, Arc<[SharedText]>),
}

#[derive(Clone)]
pub struct LootArgument {
    name: Option<String>,
    context: &'static str,
    kind: Kind,
}

impl fmt::Debug for LootArgument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.name {
            Some(id) => write!(formatter, "Named({id})"),
            None => write!(formatter, "Inline"),
        }
    }
}

impl PartialEq for LootArgument {
    fn eq(&self, other: &LootArgument) -> bool {
        self.name == other.name && self.context == other.context && (self.name.is_some() || self.address() == other.address())
    }
}

fn address<T>(value: &T) -> *const () {
    (value as *const T).cast()
}

fn decoder() -> LootDecoder {
    LootDecoder::inline(crate::game::check_loot_path)
}

fn named<T, F>(context: &'static str, found: ResourceOrId<T, F>, held: impl FnOnce(F) -> Kind, inline: impl FnOnce(Arc<T>) -> Kind) -> LootArgument {
    match found {
        ResourceOrId::Id(id, value) => LootArgument { name: Some(id), context, kind: held(value) },
        ResourceOrId::Inline(decoded) => LootArgument { name: None, context, kind: inline(Arc::new(decoded)) },
    }
}

pub fn parse_predicate(reader: &mut StringReader, context: &'static str) -> Result<LootArgument, CommandError> {
    let decoder = decoder();
    let found = parse_decoded(reader, PREDICATES, calcite_loot::loot_predicate, |tag| decoder.inline_predicate(tag))?;
    decoder.note_inline_reads();
    Ok(named(context, found, |value| Kind::Predicate(Held::Named(value)), |inline| Kind::Predicate(Held::Inline(inline))))
}

pub fn parse_int_provider(reader: &mut StringReader, context: &'static str) -> Result<LootArgument, CommandError> {
    let decoder = decoder();
    let found = parse_decoded(reader, INT_PROVIDERS, calcite_loot::context_int_provider, |tag| decoder.inline_int(tag))?;
    decoder.note_inline_reads();
    Ok(named(context, found, |value| Kind::Int(Arc::new(value)), Kind::Int))
}

pub fn parse_modifier(reader: &mut StringReader, context: &'static str) -> Result<LootArgument, CommandError> {
    let decoder = decoder();
    let found = parse_decoded(reader, MODIFIERS, calcite_loot::item_modifier, |tag| decoder.inline_modifier(tag))?;
    decoder.note_inline_reads();
    let texts: Arc<[SharedText]> = decoder.texts().into();
    let named_texts = Arc::clone(&texts);
    Ok(named(context, found, |value| Kind::Modifier(Held::Named(value), named_texts), |inline| Kind::Modifier(Held::Inline(inline), texts)))
}

pub fn parse_table(reader: &mut StringReader, context: &'static str) -> Result<LootArgument, CommandError> {
    let decoder = decoder();
    let found = parse_decoded(reader, TABLES, calcite_loot::loot_table, |tag| decoder.inline_table(tag))?;
    decoder.note_inline_reads();
    let texts: Arc<[SharedText]> = decoder.texts().into();
    let named_texts = Arc::clone(&texts);
    Ok(named(context, found, |value| Kind::Table(Held::Named(value), named_texts), |inline| Kind::Table(Held::Inline(inline), texts)))
}

pub fn parse_float_provider(reader: &mut StringReader, context: &'static str) -> Result<LootArgument, CommandError> {
    let decoder = decoder();
    let found = parse_decoded(reader, FLOAT_PROVIDERS, calcite_loot::context_float_provider, |tag| decoder.inline_float(tag))?;
    decoder.note_inline_reads();
    Ok(named(context, found, |value| Kind::Float(Arc::new(value)), Kind::Float))
}

impl LootArgument {
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn problems(&self) -> Vec<Problem> {
        let (registry, root) = match &self.kind {
            Kind::Predicate(held) => (PREDICATES, Root::Condition(held)),
            Kind::Int(provider) => (INT_PROVIDERS, Root::Int(provider)),
            Kind::Float(provider) => (FLOAT_PROVIDERS, Root::Float(provider)),
            Kind::Modifier(held, _) => (MODIFIERS, Root::Function(held)),
            Kind::Table(held, _) => (TABLES, Root::Table(held)),
        };
        element(self.context, self.name.as_deref().map(|id| (registry, id)), root)
    }

    fn address(&self) -> *const () {
        match &self.kind {
            Kind::Predicate(held) => address(&**held),
            Kind::Int(provider) => address(&**provider),
            Kind::Float(provider) => address(&**provider),
            Kind::Modifier(held, _) => address(&**held),
            Kind::Table(held, _) => address(&**held),
        }
    }

    pub fn predicate(&self) -> &LootCondition {
        match &self.kind {
            Kind::Predicate(held) => held,
            _ => unreachable!("only the {PREDICATES} parser reads predicates"),
        }
    }

    pub fn int_provider(&self) -> Option<&IntProvider> {
        match &self.kind {
            Kind::Int(provider) => Some(provider),
            _ => None,
        }
    }

    pub fn float_provider(&self) -> Option<&LootFloat> {
        match &self.kind {
            Kind::Float(provider) => Some(provider),
            _ => None,
        }
    }

    pub fn modifier(&self) -> &LootFunction {
        match &self.kind {
            Kind::Modifier(held, _) => held,
            _ => unreachable!("only the {MODIFIERS} parser reads item modifiers"),
        }
    }

    pub fn table(&self) -> &LootTable {
        match &self.kind {
            Kind::Table(held, _) => held,
            _ => unreachable!("only the {TABLES} parser reads loot tables"),
        }
    }

    pub fn inline_texts(&self) -> &[SharedText] {
        match &self.kind {
            Kind::Modifier(_, texts) | Kind::Table(_, texts) => texts,
            _ => &[],
        }
    }
}
