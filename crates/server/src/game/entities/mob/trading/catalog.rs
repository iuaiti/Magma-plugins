use std::sync::{Arc, RwLock};

use calcite_codec::json::{self, Members};
use calcite_codec::{DataResult, Fields};
use calcite_items::{ItemStack, Patch, decode_exact_components};
use calcite_java::json::{JsonElement, parse_strict};
use calcite_loot::decode::LootDecoder;
use calcite_loot::decode::holders::{identifier, item, tag_key};
use calcite_loot::validate::{Part, Problem, parts, report};
use calcite_loot::{IntProvider, LootCondition, LootData, LootFloat, LootFunction};

const VILLAGER_TRADES: &str = "minecraft:villager_trade";
const TRADE_SETS: &str = "minecraft:trade_set";
const ENCHANTMENTS: &str = "minecraft:enchantment";
const TRADE_PARAMS: &str = "minecraft:villager_trade";
const DEFAULT_MAX_USES: i32 = 4;
const DEFAULT_XP: i32 = 1;

pub enum HolderSet {
    Tag(String),
    Listed(Vec<u32>),
}

pub struct TradeCost {
    pub item: u32,
    pub count: IntProvider,
    pub components: Patch,
}

pub struct VillagerTrade {
    pub wants: TradeCost,
    pub additional_wants: Option<TradeCost>,
    pub gives: ItemStack,
    pub max_uses: IntProvider,
    pub xp: IntProvider,
    pub reputation_discount: LootFloat,
    pub merchant_predicate: Option<LootCondition>,
    pub given_item_modifier: Option<LootFunction>,
    pub double_trade_price_enchantments: Option<HolderSet>,
}

pub struct TradeSet {
    pub trades: HolderSet,
    pub amount: IntProvider,
    pub allow_duplicates: bool,
    pub random_sequence: Option<String>,
}

#[derive(Default)]
pub struct Catalog {
    pub trades: Vec<Arc<VillagerTrade>>,
    sets: Vec<(&'static str, Arc<TradeSet>)>,
}

pub struct Failure {
    pub registry: &'static str,
    pub id: &'static str,
    pub message: String,
}

impl Catalog {
    pub fn set(&self, name: &str) -> Option<Arc<TradeSet>> {
        self.sets.iter().find(|(id, _)| *id == name).map(|(_, set)| Arc::clone(set))
    }
}

impl HolderSet {
    pub fn members(&self, registry: &str) -> Vec<u32> {
        match self {
            HolderSet::Tag(tag) => calcite_data::tags().get(registry, tag).map(<[u32]>::to_vec).unwrap_or_default(),
            HolderSet::Listed(listed) => listed.clone(),
        }
    }
}

fn holder_set<'a>(input: &'a JsonElement, element: impl Fn(&'a JsonElement) -> DataResult<'a, u32> + Copy + 'a) -> DataResult<'a, HolderSet> {
    if let DataResult::Success(tag) = tag_key(input) {
        return DataResult::Success(HolderSet::Tag(tag));
    }
    if matches!(input, JsonElement::Array(_)) {
        return json::list(input, element).map(HolderSet::Listed);
    }
    element(input).map(|single| HolderSet::Listed(vec![single]))
}

fn registry_element<'a>(registry: &'static str, names: &'a [&'static str], input: &'a JsonElement) -> DataResult<'a, u32> {
    identifier(input).flat_map(move |id| match names.iter().position(|name| *name == id) {
        Some(index) => DataResult::Success(index as u32),
        None => DataResult::error(move || format!("Failed to get element {id} from registry {registry}")),
    })
}

fn enchantment(input: &JsonElement) -> DataResult<'_, u32> {
    identifier(input).flat_map(move |id| match calcite_data::entry_id(ENCHANTMENTS, &id) {
        Some(index) => DataResult::Success(index),
        None => DataResult::error(move || format!("Failed to get element {id} from registry {ENCHANTMENTS}")),
    })
}

fn components(input: &JsonElement) -> DataResult<'_, Patch> {
    match calcite_codec::json_nbt::decode_json(input, decode_exact_components) {
        Ok(patch) => DataResult::Success(patch),
        Err(message) => DataResult::error(move || message),
    }
}

fn exactly(value: i32) -> IntProvider {
    IntProvider::Constant(value)
}

fn trade_cost<'a>(input: &'a JsonElement, decoder: &LootDecoder) -> DataResult<'a, TradeCost> {
    json::map(input).flat_map(|members: &'a Members| {
        let mut fields = Fields::new();
        let item = fields.take(json::field(members, "id", item));
        let count = fields.take(json::optional_field(members, "count", |count| decoder.int_provider(count)));
        let components = fields.take(json::optional_field(members, "components", components));
        fields.finish(|| Some(TradeCost { item: item?, count: count?.unwrap_or(exactly(1)), components: components?.unwrap_or_default() }))
    })
}

fn template(input: &JsonElement) -> DataResult<'_, ItemStack> {
    calcite_codec::json_nbt::decode_json(input, |tag| ItemStack::decode_template_reported(tag).detach())
}

fn villager_trade<'a>(input: &'a JsonElement, decoder: &'a LootDecoder) -> DataResult<'a, VillagerTrade> {
    json::map(input).flat_map(move |members: &'a Members| {
        let mut fields = Fields::new();
        let wants = fields.take(json::field(members, "wants", |cost| trade_cost(cost, decoder)));
        let additional_wants = fields.take(json::optional_field(members, "additional_wants", |cost| trade_cost(cost, decoder)));
        let gives = fields.take(json::field(members, "gives", template));
        let max_uses = fields.take(json::optional_field(members, "max_uses", |uses| decoder.int_provider(uses)));
        let xp = fields.take(json::optional_field(members, "xp", |xp| decoder.int_provider(xp)));
        let discount = fields.take(json::optional_field(members, "reputation_discount", |discount| decoder.float_provider(discount)));
        let predicate = fields.take(json::optional_field(members, "merchant_predicate", |predicate| decoder.condition(predicate)));
        let modifier = fields.take(json::optional_field(members, "given_item_modifier", |modifier| decoder.item_modifier(modifier)));
        let doubled = fields.take(json::optional_field(members, "double_trade_price_enchantments", |set| holder_set(set, enchantment)));
        fields.finish(|| {
            Some(VillagerTrade {
                wants: wants?,
                additional_wants: additional_wants?,
                gives: gives?,
                max_uses: max_uses?.unwrap_or(exactly(DEFAULT_MAX_USES)),
                xp: xp?.unwrap_or(exactly(DEFAULT_XP)),
                reputation_discount: discount?.unwrap_or(LootFloat::Constant(0.0)),
                merchant_predicate: predicate?,
                given_item_modifier: modifier?,
                double_trade_price_enchantments: doubled?,
            })
        })
    })
    .flat_map(validated)
}

fn validated<'a>(trade: VillagerTrade) -> DataResult<'a, VillagerTrade> {
    let mut checked = vec![("wants.count", Part::Int(&trade.wants.count))];
    if let Some(cost) = &trade.additional_wants {
        checked.push(("additional_wants.count", Part::Int(&cost.count)));
    }
    checked.push(("max_uses", Part::Int(&trade.max_uses)));
    checked.push(("reputation_discount", Part::Float(&trade.reputation_discount)));
    checked.push(("xp", Part::Int(&trade.xp)));
    if let Some(predicate) = &trade.merchant_predicate {
        checked.push(("merchant_predicate", Part::Gate(predicate)));
    }
    if let Some(modifier) = &trade.given_item_modifier {
        checked.push(("given_item_modifier", Part::Function(modifier)));
    }
    let errors: Vec<Problem> = parts(&LootData::default(), TRADE_PARAMS, &checked).into_iter().filter(|problem| problem.error).collect();
    if errors.is_empty() {
        return DataResult::Success(trade);
    }
    let report = report(&errors);
    DataResult::error(move || format!("Validation error: {report}"))
}

fn trade_set<'a>(input: &'a JsonElement, decoder: &'a LootDecoder, trades: &'a [&'static str]) -> DataResult<'a, TradeSet> {
    json::map(input).flat_map(move |members: &'a Members| {
        let mut fields = Fields::new();
        let listed = fields.take(json::field(members, "trades", |set| holder_set(set, |entry| registry_element(VILLAGER_TRADES, trades, entry))));
        let amount = fields.take(json::field(members, "amount", |amount| decoder.int_provider(amount)));
        let duplicates = fields.take(json::optional_field(members, "allow_duplicates", json::boolean));
        let sequence = fields.take(json::optional_field(members, "random_sequence", identifier));
        fields.finish(|| Some(TradeSet { trades: listed?, amount: amount?, allow_duplicates: duplicates?.unwrap_or(false), random_sequence: sequence? }))
    })
}

fn decoded<T>(registry: &'static str, id: &'static str, text: &str, decode: impl for<'a> FnOnce(&'a JsonElement) -> Result<T, String>, failures: &mut Vec<Failure>) -> Option<Arc<T>> {
    let parsed = parse_strict(text).map_err(|error| error.cause()).and_then(|json| decode(&json));
    match parsed {
        Ok(value) => Some(Arc::new(value)),
        Err(message) => {
            failures.push(Failure { registry, id, message });
            None
        }
    }
}

pub fn build() -> Result<Catalog, Vec<Failure>> {
    let decoder = LootDecoder::inline(crate::game::check_loot_path);
    let mut failures = Vec::new();
    let raw_trades = calcite_registries::raw_entries(VILLAGER_TRADES);
    let names: Vec<&'static str> = raw_trades.iter().map(|(id, _)| *id).collect();
    let trades: Vec<Option<Arc<VillagerTrade>>> = raw_trades.iter().map(|(id, text)| decoded(VILLAGER_TRADES, id, text, |json| villager_trade(json, &decoder).into_result(), &mut failures)).collect();
    let sets: Vec<(&'static str, Option<Arc<TradeSet>>)> = calcite_registries::raw_entries(TRADE_SETS)
        .into_iter()
        .map(|(id, text)| (id, decoded(TRADE_SETS, id, text, |json| trade_set(json, &decoder, &names).into_result(), &mut failures)))
        .collect();
    if !failures.is_empty() {
        return Err(failures);
    }
    decoder.note_inline_reads();
    Ok(Catalog { trades: trades.into_iter().flatten().collect(), sets: sets.into_iter().filter_map(|(id, set)| Some((id, set?))).collect() })
}

static CURRENT: RwLock<Option<Arc<Catalog>>> = RwLock::new(None);

pub fn install(catalog: Catalog) {
    *CURRENT.write().expect("the trade catalog lock is never poisoned") = Some(Arc::new(catalog));
}

pub fn catalog() -> Arc<Catalog> {
    CURRENT.read().expect("the trade catalog lock is never poisoned").clone().unwrap_or_default()
}
