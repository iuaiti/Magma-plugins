use calcite_data::identifier;
use calcite_items::EquipmentSlot;
use calcite_nbt::{Compound, Tag};

const LOOT_TABLE: &str = "loot_table";
const SLOT_DROP_CHANCES: &str = "slot_drop_chances";

const NOT_A_STRING: &str = "Not a string";
const NOT_A_NUMBER: &str = "Not a number";

pub struct EquipmentTable {
    pub table: String,
    pub drop_chances: Vec<(EquipmentSlot, f32)>,
}

impl EquipmentTable {
    pub fn read(tag: &Compound) -> Option<EquipmentTable> {
        EquipmentTable::decode_map(tag).0
    }

    pub fn decode(tag: &Tag) -> (Option<EquipmentTable>, Vec<String>) {
        match tag {
            Tag::Compound(table) => EquipmentTable::decode_map(table),
            other => (None, vec![format!("Not a map: {other}")]),
        }
    }

    fn decode_map(tag: &Compound) -> (Option<EquipmentTable>, Vec<String>) {
        let mut errors = Vec::new();
        let table = match tag.get(LOOT_TABLE) {
            None => Err(format!("No key {LOOT_TABLE} in MapLike[{tag}]")),
            Some(Tag::String(text)) => identifier::read(text).map_err(|message| format!("Not a valid resource location: {text} {message}")),
            Some(_) => Err(NOT_A_STRING.to_owned()),
        };
        let table = table.map_err(|message| errors.push(message)).ok();
        let drop_chances = match tag.get(SLOT_DROP_CHANCES) {
            Some(Tag::Compound(chances)) => slot_chances(chances, &mut errors),
            Some(chance) => match chance.float_value() {
                Some(chance) => EquipmentSlot::VALUES.map(|slot| (slot, chance)).to_vec(),
                None => {
                    errors.push(format!("Failed to parse either. First: {NOT_A_NUMBER}; Second: Not a map: {chance}"));
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        (table.map(|table| EquipmentTable { table, drop_chances }), errors)
    }

    pub fn write(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert(LOOT_TABLE.to_owned(), Tag::String(self.table.clone()));
        let first = self.drop_chances.first().map(|(_, chance)| *chance);
        let uniform = first.filter(|first| {
            self.drop_chances.iter().all(|(_, chance)| chance == first) && EquipmentSlot::VALUES.iter().all(|slot| self.drop_chance(*slot).is_some())
        });
        match uniform {
            Some(chance) => {
                tag.insert(SLOT_DROP_CHANCES.to_owned(), Tag::Float(chance));
            }
            None if !self.drop_chances.is_empty() => {
                let chances = self.drop_chances.iter().map(|(slot, chance)| (slot.name().to_owned(), Tag::Float(*chance))).collect();
                tag.insert(SLOT_DROP_CHANCES.to_owned(), Tag::Compound(chances));
            }
            None => {}
        }
        tag
    }

    pub fn drop_chance(&self, slot: EquipmentSlot) -> Option<f32> {
        self.drop_chances.iter().find(|(chanced, _)| *chanced == slot).map(|(_, chance)| *chance)
    }
}

fn slot_chances(chances: &Compound, errors: &mut Vec<String>) -> Vec<(EquipmentSlot, f32)> {
    let mut read = Vec::new();
    let mut problems = Vec::new();
    let mut missed = Compound::new();
    for (name, chance) in chances.iter_java_order() {
        let slot = EquipmentSlot::VALUES.into_iter().find(|slot| slot.name() == name);
        if slot.is_none() {
            problems.push(format!("Unknown element name: {name}"));
        }
        if chance.float_value().is_none() {
            problems.push(NOT_A_NUMBER.to_owned());
        }
        match slot.zip(chance.float_value()) {
            Some(entry) => read.push(entry),
            None => {
                missed.insert(name.to_owned(), chance.clone());
            }
        }
    }
    if !problems.is_empty() {
        problems.reverse();
        errors.push(format!("{} missed input: {missed}", problems.join("; ")));
    }
    read
}
