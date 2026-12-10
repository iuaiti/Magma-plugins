use calcite_data::recipes;
use calcite_structures::definition::{pool_names, structure_index, structures};
use calcite_worldgen::names::{find, name};

use super::super::suggestions::{Builder, suggest_resources};

const ADVANCEMENTS: &str = "minecraft:advancement";
const RECIPES: &str = "minecraft:recipe";
const STRUCTURES: &str = "minecraft:worldgen/structure";
const TEMPLATE_POOLS: &str = "minecraft:worldgen/template_pool";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedRegistry {
    Advancement,
    Recipe,
    Structure,
    TemplatePool,
}

impl LoadedRegistry {
    pub fn of(registry: &str) -> Option<LoadedRegistry> {
        match registry {
            ADVANCEMENTS => Some(LoadedRegistry::Advancement),
            RECIPES => Some(LoadedRegistry::Recipe),
            STRUCTURES => Some(LoadedRegistry::Structure),
            TEMPLATE_POOLS => Some(LoadedRegistry::TemplatePool),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LoadedRegistry::Advancement => ADVANCEMENTS,
            LoadedRegistry::Recipe => RECIPES,
            LoadedRegistry::Structure => STRUCTURES,
            LoadedRegistry::TemplatePool => TEMPLATE_POOLS,
        }
    }

    pub fn contains(self, id: &str) -> bool {
        match self {
            LoadedRegistry::Advancement => calcite_advancements::advancements().id_of(id).is_some(),
            LoadedRegistry::Recipe => recipes().id_of(id).is_some(),
            LoadedRegistry::Structure => structure_index(id).is_some(),
            LoadedRegistry::TemplatePool => find(id).is_some_and(|pool| pool_names().contains(&pool)),
        }
    }

    pub fn suggest(self, builder: &mut Builder) {
        match self {
            LoadedRegistry::Advancement => {
                let set = calcite_advancements::advancements();
                suggest_resources(set.definitions.iter().map(|definition| &*definition.name), builder, "");
            }
            LoadedRegistry::Recipe => {
                let data = recipes();
                suggest_resources(data.recipes.iter().map(|recipe| &*recipe.name), builder, "");
            }
            LoadedRegistry::Structure => suggest_resources(structures().iter().map(|structure| structure.name), builder, ""),
            LoadedRegistry::TemplatePool => suggest_resources(pool_names().iter().map(|&pool| name(pool)), builder, ""),
        }
    }
}
