use std::cmp::Ordering;
use std::collections::BTreeMap;

use calcite_advancements::ADVANCEMENTS;
use calcite_loot::LootData;
use calcite_java::json::{JsonElement, parse_strict_all};
use calcite_loot::decode::{LOOT_REGISTRIES, LootDecoder, registry_folder};
use calcite_loot::validate::{tree_report, validate};
use calcite_recipes::{Decoded, RECIPES};

use crate::game::entities::mob::trading::{Catalog, build_catalog};

use super::config::PACKS;
use super::resources::Resources;
use crate::log;

const ROOT: &str = "minecraft:root";
const STATE_EXCEPTION: &str = "java.lang.IllegalStateException";
const LOADING_FAILED: &str = "java.lang.IllegalStateException: Failed to load registries due to errors";
const VALIDATION_FAILED: &str = "java.lang.IllegalStateException: Failed to validate loot data, see logs";
const REPORTED: &str = "net.minecraft.ReportedException: Registry Loading";

type ElementErrors = Vec<(String, Vec<String>)>;

#[derive(Default)]
pub struct RegistryErrors {
    by_registry: BTreeMap<String, ElementErrors>,
    invalid_loot: bool,
}

impl RegistryErrors {
    pub(super) fn add(&mut self, registry: &str, element: String, exception: Vec<String>) {
        self.by_registry.entry(registry.to_owned()).or_default().push((element, exception));
    }

    fn is_empty(&self) -> bool {
        self.by_registry.is_empty()
    }

    pub fn log(&mut self, thread: &str) {
        if self.by_registry.is_empty() {
            return;
        }
        let mut text = String::from("Registry loading errors:\n");
        let mut registries: Vec<(&String, &mut ElementErrors)> = self.by_registry.iter_mut().collect();
        registries.sort_by(|left, right| identifier_order(left.0, right.0));
        for (registry, elements) in registries {
            text.push_str(&format!("> Errors in registry {registry}:\n"));
            elements.sort_by(|left, right| identifier_order(&left.0, &right.0));
            for (element, exception) in elements.iter() {
                text.push_str(&format!(">> Errors in element {element}:\n"));
                for (index, line) in exception.iter().enumerate() {
                    if index > 0 {
                        text.push_str("Caused by: ");
                    }
                    text.push_str(line);
                    text.push('\n');
                }
            }
        }
        log::error_from(thread, &text);
    }

    pub fn exception(&self) -> Vec<String> {
        if self.invalid_loot {
            return vec![VALIDATION_FAILED.to_owned()];
        }
        vec![REPORTED.to_owned(), LOADING_FAILED.to_owned()]
    }
}

fn identifier_order(left: &str, right: &str) -> Ordering {
    let split = |id: &str| -> (String, String) {
        match id.split_once(':') {
            Some((namespace, path)) => (path.to_owned(), namespace.to_owned()),
            None => (id.to_owned(), String::new()),
        }
    };
    split(left).cmp(&split(right))
}

pub struct ParsedFile {
    pub id: String,
    pub pack: String,
    pub json: JsonElement,
}

fn parse_registry(resources: &Resources, registry: &str, thread: &str, errors: &mut RegistryErrors) -> Vec<ParsedFile> {
    let folder = registry_folder(registry);
    let files: Vec<_> = resources
        .list(folder, &PACKS.json_suffix, thread)
        .into_iter()
        .filter_map(|(location, resource)| Some((location.strip(folder, &PACKS.json_suffix)?, resource.read(), resource.pack)))
        .collect();
    let texts: Vec<&str> = files.iter().map(|(_, text, _)| text.as_deref().unwrap_or_default()).collect();
    let jsons = parse_strict_all(&texts);
    let mut parsed = Vec::new();
    for ((id, text, pack), json) in files.into_iter().zip(jsons) {
        let failed = format!("{STATE_EXCEPTION}: Failed to parse {id} from pack {pack}");
        match (text, json) {
            (Err(error), _) => errors.add(registry, id, vec![failed, format!("java.io.IOException: {error}")]),
            (Ok(_), Ok(json)) => parsed.push(ParsedFile { id, pack, json }),
            (Ok(_), Err(error)) => errors.add(registry, id, vec![failed, error.syntax_exception(), error.cause()]),
        }
    }
    parsed
}

pub struct Reloadable {
    pub loot: LootData,
    pub trades: Catalog,
    pub advancements: Vec<(String, calcite_advancements::Decoded)>,
    pub recipes: Vec<(String, Decoded)>,
}

#[derive(Default)]
struct LookingAt {
    while_using: bool,
    elsewhere: bool,
}

impl LookingAt {
    fn note(&mut self, advancement: &calcite_advancements::Decoded) {
        match advancement.criteria.iter().all(|(_, criterion)| matches!(criterion.trigger, calcite_advancements::Trigger::UsingItem(_))) {
            true => self.while_using = true,
            false => self.elsewhere = true,
        }
    }
}

fn load_advancements(resources: &Resources, decoder: &LootDecoder, thread: &str, errors: &mut RegistryErrors) -> (Vec<(String, calcite_advancements::Decoded)>, LookingAt) {
    let mut advancements = Vec::new();
    let mut looking_at = LookingAt::default();
    for file in parse_registry(resources, ADVANCEMENTS, thread, errors) {
        let (decoded, reads) = decoder.with_local_reads(|| calcite_advancements::decode(&file.json, decoder));
        if reads.looking_at
            && let Ok(advancement) = &decoded
        {
            looking_at.note(advancement);
        }
        match decoded {
            Ok(advancement) => advancements.push((file.id, advancement)),
            Err(message) => {
                let failed = format!("{STATE_EXCEPTION}: Failed to parse {} from pack {}", file.id, file.pack);
                errors.add(ADVANCEMENTS, file.id, vec![failed, format!("{STATE_EXCEPTION}: {message}")]);
            }
        }
    }
    (advancements, looking_at)
}

fn load_recipes(files: Vec<ParsedFile>, errors: &mut RegistryErrors) -> Vec<(String, Decoded)> {
    let mut recipes = Vec::new();
    for file in files {
        match calcite_recipes::decode(&file.json) {
            Ok(recipe) => recipes.push((file.id, recipe)),
            Err(exception) => {
                let mut lines = vec![format!("{STATE_EXCEPTION}: Failed to parse {} from pack {}", file.id, file.pack)];
                lines.extend(exception);
                errors.add(RECIPES, file.id, lines);
            }
        }
    }
    recipes
}

pub fn load_reloadable(resources: &Resources, thread: &str) -> Result<Reloadable, RegistryErrors> {
    let mut errors = RegistryErrors::default();
    let decoder = LootDecoder::checking_paths(crate::game::check_loot_path);
    let parsed: Vec<(&str, Vec<ParsedFile>)> = LOOT_REGISTRIES.into_iter().map(|registry| (registry, parse_registry(resources, registry, thread, &mut errors))).collect();
    let recipe_files = parse_registry(resources, RECIPES, thread, &mut errors);
    let mut listed: BTreeMap<&str, Vec<String>> = parsed.iter().map(|(registry, files)| (*registry, files.iter().map(|file| file.id.clone()).collect())).collect();
    listed.insert(RECIPES, recipe_files.iter().map(|file| file.id.clone()).collect());
    let tags = super::loot_tags::load_loot_tags(resources, &listed, &decoder, thread);
    let decoder = decoder.with_tags(tags.clone());
    let mut data = LootData { tags, ..LootData::default() };
    let mut loaded: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (registry, files) in parsed {
        for file in files {
            match decoder.decode(registry, &file.id, &file.json, &mut data) {
                Ok(()) => loaded.entry(registry).or_default().push(file.id),
                Err(message) => {
                    let failed = format!("{STATE_EXCEPTION}: Failed to parse {} from pack {}", file.id, file.pack);
                    errors.add(registry, file.id, vec![failed, format!("{STATE_EXCEPTION}: {message}")]);
                }
            }
        }
    }
    let outside = decoder.reads();
    let (advancements, looking_at) = load_advancements(resources, &decoder, thread, &mut errors);
    data.reads = calcite_loot::LootReads { looking_at: outside.looking_at || looking_at.elsewhere, ..decoder.reads() };
    data.looking_at_while_using = looking_at.while_using;
    data.queries = decoder.queries();
    data.texts = decoder.texts();
    let recipes = load_recipes(recipe_files, &mut errors);
    let trades = match build_catalog() {
        Ok(trades) => trades,
        Err(failures) => {
            for failure in failures {
                errors.add(failure.registry, failure.id.to_owned(), vec![format!("{STATE_EXCEPTION}: {}", failure.message)]);
            }
            Catalog::default()
        }
    };
    loaded.insert(RECIPES, recipes.iter().map(|(id, _)| id.clone()).collect());
    for registry in LOOT_REGISTRIES.into_iter().chain([RECIPES]) {
        let bound = loaded.get(registry).cloned().unwrap_or_default();
        let unbound = decoder.unbound(registry, |id| bound.iter().any(|known| known == id));
        let (kind, mut unbound) = match unbound.is_empty() {
            true => ("tags", decoder.missing_tags(registry)),
            false => ("values", unbound),
        };
        if unbound.is_empty() {
            continue;
        }
        unbound.sort_by(|left, right| identifier_order(left, right));
        let message = format!("{STATE_EXCEPTION}: Unbound {kind} in registry ResourceKey[{ROOT} / {registry}]: [{}]", unbound.join(", "));
        errors.add(ROOT, registry.to_owned(), vec![message]);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let validation = validate(&data);
    if !validation.problems.is_empty() {
        log::warn_from(thread, &format!("Found validation problems in loot data: {}", tree_report(&validation.problems)));
    }
    if validation.has_errors() {
        return Err(RegistryErrors { invalid_loot: true, ..RegistryErrors::default() });
    }
    for (id, advancement) in &advancements {
        if let Some(report) = calcite_advancements::validation_report(advancement, &data) {
            log::warn_from(thread, &format!("Found validation problems in advancement {id}: \n{report}"));
        }
    }
    Ok(Reloadable { loot: data, trades, advancements, recipes })
}
