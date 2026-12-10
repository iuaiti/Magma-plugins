use jiff::Timestamp;
use calcite_codec::DataResult;
use calcite_codec::json::{Members, boolean, field, get, int, lenient_field, list, map, object_text, optional_field, string};
use calcite_data::{GameRuleKind, game_rules, identifier};
use calcite_world::RuleValue;
use calcite_codec::Fields;
use calcite_java::json::JsonElement;
use calcite_java::uuid::parse_uuid;

use super::instant::parse_iso_instant;

pub struct PlayerRef {
    pub id: Option<u128>,
    pub name: Option<String>,
}

pub struct BanRequest {
    pub player: PlayerRef,
    pub reason: Option<String>,
    pub source: Option<String>,
    pub expires: Option<Timestamp>,
}

pub struct IpBanRequest {
    pub ip: String,
    pub reason: Option<String>,
    pub source: Option<String>,
    pub expires: Option<Timestamp>,
}

pub struct IncomingIpBan {
    pub player: Option<PlayerRef>,
    pub ip: Option<String>,
    pub reason: Option<String>,
    pub source: Option<String>,
    pub expires: Option<Timestamp>,
}

pub struct OperatorRequest {
    pub player: PlayerRef,
    pub level: Option<i32>,
    pub bypasses: Option<bool>,
}

pub struct Message {
    pub literal: Option<String>,
    pub translatable: Option<String>,
    pub params: Option<Vec<String>>,
}

pub struct Kick {
    pub player: PlayerRef,
    pub message: Option<Message>,
}

pub struct SystemMessage {
    pub message: Message,
    pub overlay: bool,
    pub receivers: Option<Vec<PlayerRef>>,
}

pub fn finish<T>(result: DataResult<'_, T>) -> Result<T, String> {
    result.into_result()
}

pub fn text(input: &JsonElement) -> DataResult<'_, String> {
    string(input).map(str::to_owned)
}

pub fn uuid(input: &JsonElement) -> DataResult<'_, u128> {
    string(input).flat_map(|text| match parse_uuid(text) {
        Ok(id) => DataResult::Success(id),
        Err(message) => DataResult::error(move || format!("Invalid UUID {text}: {message}")),
    })
}

pub fn instant(input: &JsonElement) -> DataResult<'_, Timestamp> {
    string(input).flat_map(|text| match parse_iso_instant(text) {
        Ok(time) => DataResult::Success(time),
        Err(message) => DataResult::error(move || message),
    })
}

pub fn player(input: &JsonElement) -> DataResult<'_, PlayerRef> {
    map(input).flat_map(player_fields)
}

fn player_fields(members: &Members) -> DataResult<'_, PlayerRef> {
    let mut fields = Fields::new();
    let id = fields.take(optional_field(members, "id", uuid));
    let name = fields.take(optional_field(members, "name", text));
    fields.finish(|| Some(PlayerRef { id: id?, name: name? }))
}

pub fn players(input: &JsonElement) -> DataResult<'_, Vec<PlayerRef>> {
    list(input, player)
}

pub fn ban(input: &JsonElement) -> DataResult<'_, BanRequest> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let player = fields.take(field(members, "player", player));
        let reason = fields.take(optional_field(members, "reason", text));
        let source = fields.take(optional_field(members, "source", text));
        let expires = fields.take(optional_field(members, "expires", instant));
        fields.finish(|| Some(BanRequest { player: player?, reason: reason?, source: source?, expires: expires? }))
    })
}

pub fn ip_ban(input: &JsonElement) -> DataResult<'_, IpBanRequest> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let ip = fields.take(field(members, "ip", text));
        let reason = fields.take(optional_field(members, "reason", text));
        let source = fields.take(optional_field(members, "source", text));
        let expires = fields.take(optional_field(members, "expires", instant));
        fields.finish(|| Some(IpBanRequest { ip: ip?, reason: reason?, source: source?, expires: expires? }))
    })
}

pub fn incoming_ip_ban(input: &JsonElement) -> DataResult<'_, IncomingIpBan> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let player = fields.take(optional_field(members, "player", player));
        let ip = fields.take(optional_field(members, "ip", text));
        let reason = fields.take(optional_field(members, "reason", text));
        let source = fields.take(optional_field(members, "source", text));
        let expires = fields.take(optional_field(members, "expires", instant));
        fields.finish(|| Some(IncomingIpBan { player: player?, ip: ip?, reason: reason?, source: source?, expires: expires? }))
    })
}

pub fn operator(input: &JsonElement) -> DataResult<'_, OperatorRequest> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let player = fields.take(field(members, "player", player));
        let level = fields.take(optional_field(members, "permissionLevel", int));
        let bypasses = fields.take(optional_field(members, "bypassesPlayerLimit", boolean));
        fields.finish(|| Some(OperatorRequest { player: player?, level: level?, bypasses: bypasses? }))
    })
}

pub fn message(input: &JsonElement) -> DataResult<'_, Message> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let literal = fields.take(optional_field(members, "literal", text));
        let translatable = fields.take(optional_field(members, "translatable", text));
        let params = fields.take(lenient_field(members, "translatableParams", || None, |value| list(value, text).map(Some)));
        fields.finish(|| Some(Message { literal: literal?, translatable: translatable?, params: params? }))
    })
}

pub fn kick(input: &JsonElement) -> DataResult<'_, Kick> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let player = fields.take(field(members, "player", player));
        let message = fields.take(optional_field(members, "message", message));
        fields.finish(|| Some(Kick { player: player?, message: message? }))
    })
}

pub fn system_message(input: &JsonElement) -> DataResult<'_, SystemMessage> {
    map(input).flat_map(|members| {
        let mut fields = Fields::new();
        let message = fields.take(field(members, "message", message));
        let overlay = fields.take(field(members, "overlay", boolean));
        let receivers = fields.take(lenient_field(members, "receivingPlayers", || None, |value| players(value).map(Some)));
        fields.finish(|| Some(SystemMessage { message: message?, overlay: overlay?, receivers: receivers? }))
    })
}

pub fn choice<'a>(input: &'a JsonElement, names: &'a [&'a str]) -> DataResult<'a, usize> {
    string(input).flat_map(move |name| match names.iter().position(|known| *known == name) {
        Some(index) => DataResult::Success(index),
        None => DataResult::error(move || format!("Unknown element name: {name}")),
    })
}

pub fn rule_update(input: &JsonElement) -> DataResult<'_, (usize, RuleValue)> {
    map(input).flat_map(|members| match get(members, "key") {
        None => DataResult::error(move || format!("No key key in MapLike[{}]", object_text(members))),
        Some(key) => rule_key(key).flat_map(|id| field(members, "value", move |value| rule_value(id, value)).map(move |value| (id, value))),
    })
}

fn rule_key(input: &JsonElement) -> DataResult<'_, usize> {
    string(input).flat_map(|text| match identifier::read(text) {
        Err(message) => DataResult::error(move || format!("Not a valid resource location: {text} {message}")),
        Ok(id) => match game_rules().iter().position(|rule| identifier::parse(rule.name).as_deref() == Some(id.as_str())) {
            Some(index) => DataResult::Success(index),
            None => DataResult::error(move || format!("Unknown registry key in ResourceKey[minecraft:root / minecraft:game_rule]: {id}")),
        },
    })
}

fn rule_value(id: usize, input: &JsonElement) -> DataResult<'_, RuleValue> {
    match game_rules()[id].kind {
        GameRuleKind::Bool { .. } => boolean(input).map(RuleValue::Bool),
        GameRuleKind::Int(rule) => int(input).flat_map(move |value| DataResult::from_result(rule.check(value))).map(RuleValue::Int),
    }
}
