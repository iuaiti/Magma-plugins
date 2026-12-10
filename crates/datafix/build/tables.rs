use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;

use crate::java::{Token, declaration, matching, read_tokens};

#[derive(Clone, Copy)]
enum Kind {
    Str,
    Int,
}

struct Source<'a> {
    datafix: &'a Path,
    out: String,
}

pub fn generate(datafix: &Path) -> String {
    let mut source = Source { datafix, out: String::new() };
    source.pairs("ITEM_FLATTENING", "fixes/ItemStackTheFlatteningFix", "MAP", Kind::Str, Kind::Str);
    source.strings("ITEM_DAMAGE_IDS", "fixes/ItemStackTheFlatteningFix", "DAMAGE_IDS", None);
    source.pairs("BLOCK_IDS", "fixes/EntityBlockStateFix", "MAP", Kind::Str, Kind::Int);
    source.pairs("ITEM_IDS", "fixes/ItemIdFix", "ITEM_NAMES", Kind::Int, Kind::Str);
    source.strings("SPECIAL_OBJECTIVE_CRITERIA", "fixes/StatsCounterFix", "SPECIAL_OBJECTIVE_CRITERIA", None);
    source.strings("STATS_SKIP", "fixes/StatsCounterFix", "SKIP", Some("add"));
    source.pairs("STATS_CUSTOM", "fixes/StatsCounterFix", "CUSTOM_MAP", Kind::Str, Kind::Str);
    source.pairs("STATS_ITEM_KEYS", "fixes/StatsCounterFix", "ITEM_KEYS", Kind::Str, Kind::Str);
    source.pairs("STATS_ENTITY_KEYS", "fixes/StatsCounterFix", "ENTITY_KEYS", Kind::Str, Kind::Str);
    source.pairs("STATS_ENTITIES", "fixes/StatsCounterFix", "ENTITIES", Kind::Str, Kind::Str);
    source.pairs("RECIPES", "fixes/RecipesFix", "RECIPES", Kind::Str, Kind::Str);
    source.pairs("RECIPES_RENAMENING", "fixes/RecipesRenameningFix", "RECIPES", Kind::Str, Kind::Str);
    source.pairs("ADVANCEMENTS", "fixes/AdvancementsFix", "RENAMES", Kind::Str, Kind::Str);
    source.pairs("GENERATOR_BIOMES", "fixes/LevelDataGeneratorOptionsFix", "MAP", Kind::Str, Kind::Str);
    source.pairs("SPAWN_EGGS", "fixes/ItemStackSpawnEggFix", "MAP", Kind::Str, Kind::Str);
    source.pairs("ENCHANTMENTS", "fixes/ItemStackEnchantmentNamesFix", "MAP", Kind::Int, Kind::Str);
    source.pairs("CORAL", "fixes/RenamedCoralFix", "RENAMED_IDS", Kind::Str, Kind::Str);
    source.pairs("CORAL_FANS", "fixes/RenamedCoralFansFix", "RENAMED_IDS", Kind::Str, Kind::Str);
    source.pairs("THE_RENAMENING_ENTITIES", "fixes/EntityTheRenameningFix", "RENAMED_IDS", Kind::Str, Kind::Str);
    source.pairs("THE_RENAMENING_BLOCKS", "fixes/EntityTheRenameningFix", "RENAMED_BLOCKS", Kind::Str, Kind::Str);
    source.pairs("COD_SALMON", "fixes/EntityCodSalmonFix", "RENAMED_IDS", Kind::Str, Kind::Str);
    source.pairs("COD_SALMON_EGGS", "fixes/EntityCodSalmonFix", "RENAMED_EGG_IDS", Kind::Str, Kind::Str);
    source.schema_entities("ENTITIES_V1460", "schemas/V1460", "registerEntities");
    source.schema_entities("ENTITIES_V99", "schemas/V99", "registerEntities");
    source.schema_entities("BLOCK_ENTITIES_V99", "schemas/V99", "registerBlockEntities");
    source.array("SPAWN_EGG_ENTITIES", "fixes/ItemSpawnEggFix", "ID_TO_ENTITY");
    source.pairs("ENTITY_IDS", "fixes/EntityIdFix", "ID_MAP", Kind::Str, Kind::Str);
    source.pairs("BLOCK_ENTITY_IDS", "fixes/BlockEntityIdFix", "ID_MAP", Kind::Str, Kind::Str);
    source.pairs("ITEM_TO_BLOCK_ENTITY_V99", "schemas/V99", "ITEM_TO_BLOCKENTITY", Kind::Str, Kind::Str);
    source.pairs("ITEM_TO_BLOCK_ENTITY_V704", "schemas/V704", "ITEM_TO_BLOCKENTITY", Kind::Str, Kind::Str);
    source.pairs("ITEM_TO_ENTITY_V705", "schemas/V705", "ITEM_TO_ENTITY", Kind::Str, Kind::Str);
    source.listed_pairs("ITEM_TO_ENTITY_V99", "schemas/V99", "ITEM_TO_ENTITY");
    source.array("ITEM_POTIONS", "fixes/ItemPotionFix", "POTIONS");
    source.structure_renames();
    source.pairs("STONECUTTER_RECIPES", "fixes/StonecutterRecipeRenameFix", "RECIPE_RENAMES", Kind::Str, Kind::Str);
    source.pairs("STONECUTTER_ADVANCEMENTS", "fixes/StonecutterRecipeRenameFix", "ADVANCEMENT_RENAMES", Kind::Str, Kind::Str);
    source.game_rules();
    source.modifier_uuids();
    source.listed_pairs("ATTRIBUTE_MODIFIER_NAMES", "fixes/AttributeModifierIdFix", "NAME_MAP");
    source.trial_spawner_configs();
    source.strings("SHULKER_BOX_COLORS", "fixes/ItemShulkerBoxColorFix", "NAMES_BY_COLOR", None);
    source.pairs("DYE_RENAMES", "fixes/DyeItemRenameFix", "RENAMED_IDS", Kind::Str, Kind::Str);
    source.pairs("CHUNK_STATUS_RENAMES", "fixes/ChunkStatusFix2", "RENAMES_AND_DOWNGRADES", Kind::Str, Kind::Str);
    source.strings("WALL_BLOCKS", "fixes/WallPropertyFix", "WALL_BLOCKS", None);
    source.pairs("JIGSAW_ORIENTATIONS", "fixes/LegacyJigsawRotationFix", "RENAMES", Kind::Str, Kind::Str);
    source.pairs("LEGACY_BIOMES", "fixes/BiomeFix", "BIOMES", Kind::Str, Kind::Str);
    source.set_members("UUID_ABSTRACT_HORSES", "fixes/EntityUUIDFix", "ABSTRACT_HORSES");
    source.set_members("UUID_TAMEABLE_ANIMALS", "fixes/EntityUUIDFix", "TAMEABLE_ANIMALS");
    source.set_members("UUID_ANIMALS", "fixes/EntityUUIDFix", "ANIMALS");
    source.set_members("UUID_MOBS", "fixes/EntityUUIDFix", "MOBS");
    source.set_members("UUID_LIVING_ENTITIES", "fixes/EntityUUIDFix", "LIVING_ENTITIES");
    source.set_members("UUID_PROJECTILES", "fixes/EntityUUIDFix", "PROJECTILES");
    source.pairs_after("LEGACY_ATTRIBUTE_RENAMES", "DataFixers", "Attribute renames");
    source.structure_defaults();
    source.pairs("MOB_EFFECT_IDS", "fixes/MobEffectIdFix", "ID_MAP", Kind::Int, Kind::Str);
    source.pairs("SCOREBOARD_DISPLAY_SLOTS", "fixes/ScoreboardDisplaySlotFix", "SLOT_RENAMES", Kind::Str, Kind::Str);
    source.pairs("CAT_ADVANCEMENT_VARIANTS", "DataFixers", "catAdvancementMigrationMap", Kind::Str, Kind::Str);
    source.labelled_pairs("GAME_EVENT_RENAMES", "DataFixers", "game_event_renames_3084", Kind::Str, Kind::Str);
    source.labelled_pairs("CAT_VARIANTS", "DataFixers", "Change cat variant type", Kind::Int, Kind::Str);
    source.labelled_ids("POTTERY_SHARDS", "DataFixers", "Pottery shard item renaming to Pottery sherd");
    source.pairs("COPPER_RENAMES", "DataFixers", "copperBlocksToRename", Kind::Str, Kind::Str);
    source.pairs("WAXED_COPPER_RENAMES", "DataFixers", "waxedCopperRename", Kind::Str, Kind::Str);
    source.pairs("GRIMSTONE_RENAMES", "DataFixers", "grimstoneBlocksToRename", Kind::Str, Kind::Str);
    source.pairs("CAVES_AND_CLIFFS_BIOMES", "fixes/CavesAndCliffsRenames", "RENAMES", Kind::Str, Kind::Str);
    source.static_puts("LEGACY_BIOMES_BY_ID", "fixes/ChunkHeightAndBiomeFix", "BIOMES_BY_ID");
    source.strings("BLOCKS_BEFORE_FEATURE_STATUS", "fixes/ChunkHeightAndBiomeFix", "BLOCKS_BEFORE_FEATURE_STATUS", None);
    source.strings("STATUS_IS_OR_AFTER_SURFACE", "fixes/ChunkHeightAndBiomeFix", "STATUS_IS_OR_AFTER_SURFACE", None);
    source.strings("STATUS_IS_OR_AFTER_NOISE", "fixes/ChunkHeightAndBiomeFix", "STATUS_IS_OR_AFTER_NOISE", None);
    source.strings("OLD_HEIGHTMAP_TYPES", "fixes/ChunkHeightAndBiomeFix", "HEIGHTMAP_TYPES", None);
    source.strings("ALWAYS_WATERLOGGED", "fixes/ChunkProtoTickListFix", "ALWAYS_WATERLOGGED", None);
    source.structure_conversions();
    source.pairs("THE_RENAMENING_ITEMS", "fixes/EntityTheRenameningFix", "RENAMED_ITEMS", Kind::Str, Kind::Str);
    source.listed_pairs("FLOWER_POTS", "fixes/ChunkPalettedStorageFix", "FLOWER_POT_MAP");
    source.pairs("PALETTE_DYE_COLORS", "fixes/ChunkPalettedStorageFix", "DYE_COLOR_MAP", Kind::Int, Kind::Str);
    source.bit_set("PALETTE_FIX_BLOCKS", "fixes/ChunkPalettedStorageFix", "FIX.set");
    source.bit_set("PALETTE_VIRTUAL_BLOCKS", "fixes/ChunkPalettedStorageFix", "VIRTUAL.set");
    source.pairs("LEAVES", "fixes/LeavesFix", "LEAVES", Kind::Str, Kind::Int);
    source.strings("LOGS", "fixes/LeavesFix", "LOGS", None);
    source.pairs("PAINTING_MOTIVES", "fixes/EntityPaintingMotiveFix", "MAP", Kind::Str, Kind::Str);
    source.strings("NAMEABLE_BLOCK_ENTITIES", "fixes/BlockEntityCustomNameToComponentFix", "NAMEABLE_BLOCK_ENTITIES", None);
    source.out
}

impl Source<'_> {
    fn tokens(&self, class: &str) -> Vec<Token> {
        read_tokens(&self.datafix.join(format!("{class}.java")))
    }

    fn pairs(&mut self, name: &str, class: &str, field: &str, key: Kind, value: Kind) {
        let tokens = self.tokens(class);
        let body = declaration(&tokens, field);
        let entries: Vec<(String, String)> = (0..body.len().saturating_sub(5))
            .filter(|&i| is_put(&body[i]) && body[i + 1].is('(') && body[i + 3].is(',') && body[i + 5].is(')'))
            .filter_map(|i| Some((literal(&body[i + 2], key)?, literal(&body[i + 4], value)?)))
            .collect();
        assert!(!entries.is_empty(), "{class} {field}: no entries");
        self.emit_pairs(name, &entries, key, value);
    }

    fn listed_pairs(&mut self, name: &str, class: &str, field: &str) {
        let tokens = self.tokens(class);
        let body = declaration(&tokens, field);
        let strings: Vec<String> = body.iter().filter_map(|token| token.string().map(str::to_owned)).collect();
        assert!(!strings.is_empty() && strings.len() % 2 == 0, "{class} {field}: expected key and value pairs");
        let entries: Vec<(String, String)> = strings.chunks(2).map(|pair| (pair[0].clone(), pair[1].clone())).collect();
        self.emit_pairs(name, &entries, Kind::Str, Kind::Str);
    }

    fn strings(&mut self, name: &str, class: &str, field: &str, call: Option<&str>) {
        let tokens = self.tokens(class);
        let body = declaration(&tokens, field);
        let entries: Vec<String> = match call {
            None => body.iter().filter_map(|token| token.string().map(str::to_owned)).collect(),
            Some(call) => (0..body.len().saturating_sub(3))
                .filter(|&i| body[i].ident() == Some(call) && body[i + 1].is('(') && body[i + 3].is(')'))
                .filter_map(|i| body[i + 2].string().map(str::to_owned))
                .collect(),
        };
        assert!(!entries.is_empty(), "{class} {field}: no entries");
        let _ = writeln!(self.out, "pub static {name}: &[&str] = &[");
        for entry in entries {
            let _ = writeln!(self.out, "    {entry:?},");
        }
        self.out.push_str("];\n\n");
    }

    fn array(&mut self, name: &str, class: &str, field: &str) {
        let tokens = self.tokens(class);
        let start = tokens.iter().position(|token| token.ident() == Some(field)).unwrap_or_else(|| panic!("{class} {field} not found"));
        let open = (start..tokens.len()).find(|&i| tokens[i].is('{')).expect("array body");
        let body = &tokens[open..matching(&tokens, open)];
        let entries: Vec<(String, String)> = (0..body.len().saturating_sub(6))
            .filter(|&i| body[i].ident() == Some("map") && body[i + 1].is('[') && body[i + 3].is(']') && body[i + 4].is('=') && body[i + 6].is(';'))
            .filter_map(|i| Some((body[i + 2].int()?.to_string(), body[i + 5].string()?.to_owned())))
            .collect();
        assert!(!entries.is_empty(), "{class} {field}: no entries");
        self.emit_pairs(name, &entries, Kind::Int, Kind::Str);
    }

    fn schema_entities(&mut self, name: &str, class: &str, method: &str) {
        let tokens = self.tokens(class);
        let start = (0..tokens.len() - 1).find(|&i| tokens[i].ident() == Some(method) && tokens[i + 1].is('(')).expect("schema method");
        let open = (start..tokens.len()).find(|&i| tokens[i].is('{')).expect("method body");
        let body = &tokens[open..matching(&tokens, open)];
        let mut names = BTreeSet::new();
        for i in 0..body.len().saturating_sub(6) {
            let Some(call) = body[i].ident() else { continue };
            let helper = matches!(call, "registerMob" | "registerSimple" | "registerThrowableProjectile" | "registerMinecart" | "registerInventory");
            if helper && body[i + 1].is('(') && body[i + 2].ident() == Some("schema") && body[i + 4].ident() == Some("map") {
                names.extend(body[i + 6].string().map(str::to_owned));
            }
            if matches!(call, "schema.registerSimple" | "schema.register") && body[i + 1].is('(') && body[i + 2].ident() == Some("map") {
                names.extend(body[i + 4].string().map(str::to_owned));
            }
        }
        assert!(!names.is_empty(), "{class} {method}: no entities");
        let _ = writeln!(self.out, "pub static {name}: &[&str] = &[");
        for entry in names {
            let _ = writeln!(self.out, "    {entry:?},");
        }
        self.out.push_str("];\n\n");
    }

    fn structure_renames(&mut self) {
        let tokens = self.tokens("fixes/ChunkStructuresTemplateRenameFix");
        let mut entries = Vec::new();
        for i in 0..tokens.len().saturating_sub(8) {
            if !(is_put(&tokens[i]) && tokens[i + 1].is('(') && tokens[i + 3].is(',') && tokens[i + 4].ident() == Some("Pair.of")) {
                continue;
            }
            let structure = tokens[i + 2].string().expect("structure id").to_owned();
            let child = tokens[i + 6].string().expect("child id").to_owned();
            let close = matching(&tokens, i + 5);
            let inner = &tokens[i + 7..close];
            let renames: Vec<(String, String)> = (0..inner.len().saturating_sub(5))
                .filter(|&j| is_put(&inner[j]) && inner[j + 1].is('(') && inner[j + 3].is(',') && inner[j + 5].is(')'))
                .filter_map(|j| Some((inner[j + 2].string()?.to_owned(), inner[j + 4].string()?.to_owned())))
                .collect();
            entries.push((structure, child, renames));
        }
        assert_eq!(entries.len(), 4, "ChunkStructuresTemplateRenameFix: expected 4 structures");
        self.out.push_str("pub type TemplateRenames = (&'static str, &'static str, &'static [(&'static str, &'static str)]);\n\npub static STRUCTURE_TEMPLATE_RENAMES: &[TemplateRenames] = &[\n");
        for (structure, child, renames) in entries {
            let _ = writeln!(self.out, "    ({structure:?}, {child:?}, &[");
            for (from, to) in renames {
                let _ = writeln!(self.out, "        ({from:?}, {to:?}),");
            }
            self.out.push_str("    ]),\n");
        }
        self.out.push_str("];\n\n");
    }

    fn game_rules(&mut self) {
        let tokens = self.tokens("fixes/GameRuleRegistryFix");
        self.out.push_str("pub type GameRuleRename = (&'static str, &'static str, RuleValue);

pub static GAME_RULE_RENAMES: &[GameRuleRename] = &[
");
        let mut count = 0;
        for i in 0..tokens.len().saturating_sub(6) {
            if tokens[i].ident() != Some("renameAndFixField") || !tokens[i + 1].is('(') || !tokens[i + 3].is(',') || !tokens[i + 5].is(',') {
                continue;
            }
            let (Some(old), Some(new)) = (tokens[i + 2].string(), tokens[i + 4].string()) else { continue };
            if old == "GameRules" {
                continue;
            }
            let converter = &tokens[i + 6..matching(&tokens, i + 1)];
            let named = |name: &str| converter.iter().any(|token| token.ident().is_some_and(|ident| ident == name || ident.ends_with(&format!(".{name}"))));
            let value = if named("convertBooleanInverted") {
                "RuleValue::InvertedBoolean".to_owned()
            } else if named("convertBoolean") {
                "RuleValue::Boolean".to_owned()
            } else if named("convertInteger") {
                let bounds: Vec<i64> = converter.iter().filter_map(Token::int).collect();
                let min = bounds.first().copied().unwrap_or(i64::from(i32::MIN));
                let max = bounds.get(1).copied().unwrap_or(i64::from(i32::MAX));
                format!("RuleValue::Integer({min}, {max})")
            } else {
                panic!("GameRuleRegistryFix: unknown converter for {old}");
            };
            let _ = writeln!(self.out, "    ({old:?}, {new:?}, {value}),");
            count += 1;
        }
        assert!(count > 0, "GameRuleRegistryFix: no renames");
        self.out.push_str("];

");
    }

    fn modifier_uuids(&mut self) {
        let tokens = self.tokens("fixes/AttributeModifierIdFix");
        let body = declaration(&tokens, "ID_MAP");
        let entries: Vec<(u128, String)> = (0..body.len().saturating_sub(5))
            .filter(|&i| body[i].ident().is_some_and(|name| name.ends_with("fromString")) && body[i + 1].is('(') && body[i + 3].is(')') && body[i + 4].is(','))
            .filter_map(|i| Some((uuid(body[i + 2].string()?), body[i + 5].string()?.to_owned())))
            .collect();
        assert!(!entries.is_empty(), "AttributeModifierIdFix ID_MAP: no entries");
        self.out.push_str("pub static ATTRIBUTE_MODIFIER_UUIDS: &[(u128, &str)] = &[
");
        for (uuid, id) in entries {
            let _ = writeln!(self.out, "    ({uuid:#x}, {id:?}),");
        }
        self.out.push_str("];

");
    }

    fn trial_spawner_configs(&mut self) {
        let tokens = self.tokens("fixes/TrialSpawnerConfigInRegistryFix");
        let entries: Vec<[String; 3]> = (0..tokens.len().saturating_sub(6))
            .filter(|&i| tokens[i].ident() == Some("register") && tokens[i + 1].is('(') && tokens[i + 2].ident() == Some("configsToKey") && tokens[i + 3].is(','))
            .filter_map(|i| {
                let name = tokens[i + 4].string()?.strip_prefix("minecraft:")?.to_owned();
                let (normal, next) = java_value(&tokens, i + 6);
                let (ominous, _) = java_value(&tokens, next + 1);
                Some([name, normal, ominous])
            })
            .collect();
        assert!(!entries.is_empty(), "TrialSpawnerConfigInRegistryFix: no configs");
        self.out.push_str("pub static TRIAL_SPAWNER_CONFIGS: &[(&str, &str, &str)] = &[
");
        for [name, normal, ominous] in entries {
            let _ = writeln!(self.out, "    ({name:?}, {normal:?}, {ominous:?}),");
        }
        self.out.push_str("];

");
    }

    fn labelled(&self, class: &str, label: &str) -> Vec<Token> {
        let tokens = self.tokens(class);
        let start = tokens.iter().position(|token| token.string() == Some(label)).unwrap_or_else(|| panic!("{class}: {label:?} not found")) + 1;
        let mut depth = 0i32;
        for (offset, token) in tokens[start..].iter().enumerate() {
            match token {
                Token::Punct('(' | '{' | '[') => depth += 1,
                Token::Punct(')' | '}' | ']') => depth -= 1,
                _ => {}
            }
            if depth < 0 {
                return tokens[start..start + offset].to_vec();
            }
        }
        panic!("{class}: the call around {label:?} has no end")
    }

    fn labelled_pairs(&mut self, name: &str, class: &str, label: &str, key: Kind, value: Kind) {
        let body = self.labelled(class, label);
        let entries: Vec<(String, String)> = (0..body.len().saturating_sub(5))
            .filter(|&i| is_put(&body[i]) && body[i + 1].is('(') && body[i + 3].is(',') && body[i + 5].is(')'))
            .filter_map(|i| Some((literal(&body[i + 2], key)?, literal(&body[i + 4], value)?)))
            .collect();
        assert!(!entries.is_empty(), "{class} {label:?}: no entries");
        self.emit_pairs(name, &entries, key, value);
    }

    fn labelled_ids(&mut self, name: &str, class: &str, label: &str) {
        let body = self.labelled(class, label);
        let entries: Vec<&str> = body.iter().filter_map(Token::string).filter(|text| text.starts_with("minecraft:")).collect();
        assert!(!entries.is_empty(), "{class} {label:?}: no ids");
        let _ = writeln!(self.out, "pub static {name}: &[&str] = &[");
        for entry in entries {
            let _ = writeln!(self.out, "    {entry:?},");
        }
        self.out.push_str("];

");
    }

    fn static_puts(&mut self, name: &str, class: &str, field: &str) {
        let tokens = self.tokens(class);
        let call = format!("{field}.put");
        let entries: Vec<(String, String)> = (0..tokens.len().saturating_sub(5))
            .filter(|&i| tokens[i].ident() == Some(call.as_str()) && tokens[i + 1].is('(') && tokens[i + 3].is(',') && tokens[i + 5].is(')'))
            .filter_map(|i| Some((tokens[i + 2].int()?.to_string(), tokens[i + 4].string()?.to_owned())))
            .collect();
        assert!(!entries.is_empty(), "{class} {field}: no entries");
        self.emit_pairs(name, &entries, Kind::Int, Kind::Str);
    }

    fn structure_conversions(&mut self) {
        let tokens = self.tokens("fixes/StructuresBecomeConfiguredFix");
        let body = declaration(&tokens, "CONVERSION_MAP");
        self.out.push_str("pub type StructureConversion = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

pub static STRUCTURE_CONVERSIONS: &[StructureConversion] = &[
");
        let mut count = 0;
        for i in 0..body.len().saturating_sub(3) {
            if !(is_put(&body[i]) && body[i + 1].is('(') && body[i + 3].is(',')) {
                continue;
            }
            let key = body[i + 2].string().expect("structure key");
            let args = &body[i + 4..matching(body, i + 1)];
            let mut mapping = Vec::new();
            let mut fallback = None;
            let mut j = 0;
            while j < args.len() {
                match args[j].ident() {
                    Some("Map.of") => {
                        let close = matching(args, j + 1);
                        let mut k = j + 2;
                        while k < close {
                            if args[k].ident() == Some("List.of") {
                                let end = matching(args, k + 1);
                                let biomes: Vec<&str> = args[k + 2..end].iter().filter_map(Token::string).collect();
                                let id = args[end + 1..close].iter().find_map(Token::string).expect("configured structure id");
                                mapping.extend(biomes.into_iter().map(|biome| (biome.to_owned(), id.to_owned())));
                                k = end + 1;
                            }
                            k += 1;
                        }
                        j = close;
                    }
                    _ => {
                        if fallback.is_none() && let Some(text) = args[j].string() {
                            fallback = Some(text.to_owned());
                        }
                    }
                }
                j += 1;
            }
            let fallback = fallback.expect("structure fallback");
            let _ = writeln!(self.out, "    ({key:?}, {fallback:?}, &[");
            for (biome, id) in mapping {
                let _ = writeln!(self.out, "        ({biome:?}, {id:?}),");
            }
            self.out.push_str("    ]),
");
            count += 1;
        }
        assert!(count > 0, "StructuresBecomeConfiguredFix: no conversions");
        self.out.push_str("];

");
    }

    fn emit_pairs(&mut self, name: &str, entries: &[(String, String)], key: Kind, value: Kind) {
        let _ = writeln!(self.out, "pub static {name}: &[({}, {})] = &[", rust_type(key), rust_type(value));
        for (k, v) in entries {
            let _ = writeln!(self.out, "    ({}, {}),", rust_value(k, key), rust_value(v, value));
        }
        self.out.push_str("];\n\n");
    }

    fn bit_set(&mut self, name: &str, class: &str, setter: &str) {
        let tokens = self.tokens(class);
        let bits: Vec<i64> = (0..tokens.len().saturating_sub(3))
            .filter(|&i| tokens[i].ident() == Some(setter) && tokens[i + 1].is('(') && tokens[i + 3].is(')'))
            .filter_map(|i| tokens[i + 2].int())
            .collect();
        assert!(!bits.is_empty(), "{class} {setter}: no entries");
        let _ = writeln!(self.out, "pub static {name}: &[i32] = &[");
        for bit in bits {
            let _ = writeln!(self.out, "    {bit},");
        }
        self.out.push_str("];\n\n");
    }
}

fn uuid(text: &str) -> u128 {
    let digits: String = text.chars().filter(|c| *c != '-').collect();
    assert_eq!(digits.len(), 32, "uuid {text}");
    u128::from_str_radix(&digits, 16).unwrap_or_else(|_| panic!("uuid {text}"))
}

fn java_value(tokens: &[Token], at: usize) -> (String, usize) {
    match &tokens[at] {
        Token::Ident(call) if (call == "Map.of" || call == "List.of") && tokens[at + 1].is('(') => {
            let mut items = Vec::new();
            let mut i = at + 2;
            while !tokens[i].is(')') {
                let (item, next) = java_value(tokens, i);
                items.push(item);
                i = if tokens[next].is(',') { next + 1 } else { next };
            }
            let text = if call == "List.of" {
                format!("[{}]", items.join(", "))
            } else {
                let pairs: Vec<String> = items.chunks(2).map(|pair| format!("{}: {}", pair[0], pair[1])).collect();
                format!("{{{}}}", pairs.join(", "))
            };
            (text, i + 1)
        }
        Token::Punct('(') if tokens[at + 2].is(')') => {
            let suffix = match tokens[at + 1].ident() {
                Some("byte") => "b",
                Some("short") => "s",
                Some("long") => "L",
                other => panic!("{other:?} is not a config cast"),
            };
            let (number, next) = java_value(tokens, at + 3);
            (format!("{number}{suffix}"), next)
        }
        Token::Str(text) => (format!("{text:?}"), at + 1),
        Token::Int(value) => (value.to_string(), at + 1),
        Token::Ident(literal) if literal.starts_with(|c: char| c.is_ascii_digit()) => {
            let number = literal.trim_end_matches(['F', 'f', 'D', 'd']);
            let suffix = if literal.ends_with(['F', 'f']) { "f" } else { "d" };
            (format!("{number}{suffix}"), at + 1)
        }
        Token::Ident(constant) => {
            let start = (0..tokens.len() - 1)
                .find(|&i| tokens[i].ident() == Some(constant.as_str()) && tokens[i + 1].is('='))
                .unwrap_or_else(|| panic!("the constant {constant} has no definition"));
            (java_value(tokens, start + 2).0, at + 1)
        }
        other => panic!("{other:?} is not a config value"),
    }
}

fn is_put(token: &Token) -> bool {
    token.ident().is_some_and(|name| matches!(name.rsplit('.').next(), Some("put" | "entry")))
}

fn literal(token: &Token, kind: Kind) -> Option<String> {
    match kind {
        Kind::Str => token.string().map(str::to_owned),
        Kind::Int => token.int().map(|value| value.to_string()),
    }
}

fn rust_type(kind: Kind) -> &'static str {
    match kind {
        Kind::Str => "&str",
        Kind::Int => "i32",
    }
}

fn rust_value(value: &str, kind: Kind) -> String {
    match kind {
        Kind::Str => format!("{value:?}"),
        Kind::Int => value.to_owned(),
    }
}

impl Source<'_> {
    fn set_members(&mut self, name: &str, class: &str, field: &str) {
        let tokens = self.tokens(class);
        let call = format!("{field}.add");
        let entries: Vec<String> = (0..tokens.len().saturating_sub(3))
            .filter(|&i| tokens[i].ident() == Some(call.as_str()) && tokens[i + 1].is('(') && tokens[i + 3].is(')'))
            .filter_map(|i| tokens[i + 2].string().map(str::to_owned))
            .collect();
        assert!(!entries.is_empty(), "{class} {field}: no members");
        let _ = writeln!(self.out, "pub static {name}: &[&str] = &[");
        for entry in entries {
            let _ = writeln!(self.out, "    {entry:?},");
        }
        self.out.push_str("];

");
    }

    fn pairs_after(&mut self, name: &str, class: &str, marker: &str) {
        let tokens = self.tokens(class);
        let start = tokens.iter().position(|token| token.string() == Some(marker)).unwrap_or_else(|| panic!("{class}: {marker:?} not found"));
        let end = (start..tokens.len()).find(|&i| tokens[i].ident() == Some("build")).expect("map builder end");
        let body = &tokens[start..end];
        let entries: Vec<(String, String)> = (0..body.len().saturating_sub(5))
            .filter(|&i| is_put(&body[i]) && body[i + 1].is('(') && body[i + 3].is(',') && body[i + 5].is(')'))
            .filter_map(|i| Some((body[i + 2].string()?.to_owned(), body[i + 4].string()?.to_owned())))
            .collect();
        assert!(!entries.is_empty(), "{class} {marker:?}: no entries");
        self.emit_pairs(name, &entries, Kind::Str, Kind::Str);
    }

    fn structure_defaults(&mut self) {
        let tokens = self.tokens("fixes/WorldGenSettingsFix");
        let body = declaration(&tokens, "DEFAULTS");
        let entries: Vec<(String, [i64; 3])> = (0..body.len().saturating_sub(11))
            .filter(|&i| is_put(&body[i]) && body[i + 1].is('(') && body[i + 3].is(',') && body[i + 4].ident() == Some("new") && body[i + 6].is('('))
            .filter_map(|i| Some((body[i + 2].string()?.to_owned(), [body[i + 7].int()?, body[i + 9].int()?, body[i + 11].int()?])))
            .collect();
        assert!(!entries.is_empty(), "WorldGenSettingsFix DEFAULTS: no entries");
        self.out.push_str("pub static STRUCTURE_DEFAULTS: &[(&str, i32, i32, i32)] = &[
");
        for (id, [spacing, separation, salt]) in entries {
            let _ = writeln!(self.out, "    ({id:?}, {spacing}, {separation}, {salt}),");
        }
        self.out.push_str("];

");
    }
}
