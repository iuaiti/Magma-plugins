#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::super::{wire::*, wit};
use calcite_protocol::PacketWriter;
use wit::ArgumentType as A;

fn parser_write(w: &mut PacketWriter, p: &A) -> Result<()> {
    let name = match p {
        A::Bool => "minecraft:bool",
        A::GameProfile => "minecraft:game_profile",
        A::BlockPos => "minecraft:block_pos",
        A::ColumnPos => "minecraft:column_pos",
        A::BlockState => "minecraft:block_state",
        A::BlockPredicate => "minecraft:block_predicate",
        A::ItemStack => "minecraft:item_stack",
        A::ItemPredicate => "minecraft:item_predicate",
        A::Color => "minecraft:team_color",
        A::HexColor => "minecraft:hex_color",
        A::Component => "minecraft:component",
        A::Style => "minecraft:style",
        A::Message => "minecraft:message",
        A::NbtCompound => "minecraft:nbt_compound_tag",
        A::NbtTag => "minecraft:nbt_tag",
        A::NbtPath => "minecraft:nbt_path",
        A::Objective => "minecraft:objective",
        A::ObjectiveCriteria => "minecraft:objective_criteria",
        A::Operation => "minecraft:operation",
        A::Particle => "minecraft:particle",
        A::Angle => "minecraft:angle",
        A::Rotation => "minecraft:rotation",
        A::ScoreboardSlot => "minecraft:scoreboard_slot",
        A::Swizzle => "minecraft:swizzle",
        A::Team => "minecraft:team",
        A::ItemSlot => "minecraft:item_slot",
        A::ItemSlots => "minecraft:item_slots",
        A::ResourceLocation => "minecraft:resource_location",
        A::Function => "minecraft:function",
        A::EntityAnchor => "minecraft:entity_anchor",
        A::IntRange => "minecraft:int_range",
        A::FloatRange => "minecraft:float_range",
        A::Dimension => "minecraft:dimension",
        A::Gamemode => "minecraft:gamemode",
        A::TemplateMirror => "minecraft:template_mirror",
        A::TemplateRotation => "minecraft:template_rotation",
        A::Heightmap => "minecraft:heightmap",
        A::Dialog => "minecraft:dialog",
        A::Uuid => "minecraft:uuid",
        A::Float(_) => "minecraft:float",
        A::Double(_) => "minecraft:double",
        A::Integer(_) => "minecraft:integer",
        A::Long(_) => "minecraft:long",
        A::String(p) => match p {
            wit::StringProtoArgBehavior::SingleWord => "minecraft:word",
            wit::StringProtoArgBehavior::QuotablePhrase => "minecraft:quoted_string",
            wit::StringProtoArgBehavior::GreedyPhrase => "minecraft:greedy_string",
        },
        A::Entity(_) => "minecraft:entity",
        A::ScoreHolder(_) => "minecraft:score_holder",
        A::Time(_) => "minecraft:time",
        A::ResourceOrTag(_) => "minecraft:resource_or_tag",
        A::Resource(_) => "minecraft:resource",
        A::ResourceSelector => "minecraft:resource_selector",
        A::Vec2 => "minecraft:vec2",
        A::Vec3 => "minecraft:vec3",
        A::LootTable => "minecraft:loot_table",
        A::LootPredicate => "minecraft:loot_predicate",
        A::LootModifier => "minecraft:loot_modifier",
        A::ResourceOrTagKey(_) | A::ResourceKey(_) => {
            return Err("26.4 removed resource-or-tag-key/resource-key parsers".to_owned());
        }
    };
    w.varint(registry_id("minecraft:command_argument_type", name)?);
    macro_rules! bounds {
        ($p:expr,$write:ident) => {{
            let p = $p;
            ensure(
                p.min.zip(p.max).is_none_or(|(min, max)| min <= max),
                "inverted argument bounds",
            )?;
            w.u8(u8::from(p.min.is_some()) | u8::from(p.max.is_some()) << 1);
            if let Some(v) = p.min {
                w.$write(v);
            }
            if let Some(v) = p.max {
                w.$write(v);
            }
        }};
    }
    match p {
        A::Float(p) => bounds!(p, f32),
        A::Double(p) => bounds!(p, f64),
        A::Integer(p) => bounds!(p, i32),
        A::Long(p) => bounds!(p, i64),
        A::Entity(p) => {
            ensure(p.flags & !3 == 0, "invalid entity parser flags")?;
            w.u8(p.flags);
        }
        A::ScoreHolder(p) => {
            ensure(p.flags & !1 == 0, "invalid score-holder parser flags")?;
            w.u8(p.flags);
        }
        A::Time(p) => {
            w.u8(1).i32(p.min);
        }
        A::ResourceOrTag(p) => identifier(w, &p.identifier)?,
        A::Resource(p) => identifier(w, &p.identifier)?,
        // Frozen unit cases omit their new fields: vanilla auto-center, test-instance registry, empty context.
        A::Vec2 | A::Vec3 => {
            w.bool(true);
        }
        A::ResourceSelector => identifier(w, "minecraft:test_instance")?,
        A::LootTable | A::LootPredicate | A::LootModifier => {
            w.varint(0);
        }
        _ => {}
    }
    Ok(())
}
fn parser_read(r: &mut R) -> Result<A> {
    let id = r.vi()?;
    let name = registry_name("minecraft:command_argument_type", id)?;
    macro_rules! bounds {
        ($ty:ident,$read:ident) => {{
            let flags = r.u8()?;
            ensure(flags & !3 == 0, "invalid argument bound flags")?;
            let min = if flags & 1 != 0 {
                Some(r.$read()?)
            } else {
                None
            };
            let max = if flags & 2 != 0 {
                Some(r.$read()?)
            } else {
                None
            };
            wit::$ty { min, max }
        }};
    }
    Ok(match name.as_str() {
        "minecraft:bool" => A::Bool,
        "minecraft:game_profile" => A::GameProfile,
        "minecraft:block_pos" => A::BlockPos,
        "minecraft:column_pos" => A::ColumnPos,
        "minecraft:block_state" => A::BlockState,
        "minecraft:block_predicate" => A::BlockPredicate,
        "minecraft:item_stack" => A::ItemStack,
        "minecraft:item_predicate" => A::ItemPredicate,
        "minecraft:team_color" => A::Color,
        "minecraft:hex_color" => A::HexColor,
        "minecraft:component" => A::Component,
        "minecraft:style" => A::Style,
        "minecraft:message" => A::Message,
        "minecraft:nbt_compound_tag" => A::NbtCompound,
        "minecraft:nbt_tag" => A::NbtTag,
        "minecraft:nbt_path" => A::NbtPath,
        "minecraft:objective" => A::Objective,
        "minecraft:objective_criteria" => A::ObjectiveCriteria,
        "minecraft:operation" => A::Operation,
        "minecraft:particle" => A::Particle,
        "minecraft:angle" => A::Angle,
        "minecraft:rotation" => A::Rotation,
        "minecraft:scoreboard_slot" => A::ScoreboardSlot,
        "minecraft:swizzle" => A::Swizzle,
        "minecraft:team" => A::Team,
        "minecraft:item_slot" => A::ItemSlot,
        "minecraft:item_slots" => A::ItemSlots,
        "minecraft:resource_location" => A::ResourceLocation,
        "minecraft:function" => A::Function,
        "minecraft:entity_anchor" => A::EntityAnchor,
        "minecraft:int_range" => A::IntRange,
        "minecraft:float_range" => A::FloatRange,
        "minecraft:dimension" => A::Dimension,
        "minecraft:gamemode" => A::Gamemode,
        "minecraft:template_mirror" => A::TemplateMirror,
        "minecraft:template_rotation" => A::TemplateRotation,
        "minecraft:heightmap" => A::Heightmap,
        "minecraft:dialog" => A::Dialog,
        "minecraft:uuid" => A::Uuid,
        "minecraft:float" => A::Float(bounds!(ArgumentTypeFloat, f32)),
        "minecraft:double" => A::Double(bounds!(ArgumentTypeDouble, f64)),
        "minecraft:integer" => A::Integer(bounds!(ArgumentTypeInteger, i32)),
        "minecraft:long" => A::Long(bounds!(ArgumentTypeLong, i64)),
        "minecraft:word" => A::String(wit::StringProtoArgBehavior::SingleWord),
        "minecraft:quoted_string" => A::String(wit::StringProtoArgBehavior::QuotablePhrase),
        "minecraft:greedy_string" => A::String(wit::StringProtoArgBehavior::GreedyPhrase),
        "minecraft:entity" => A::Entity(wit::ArgumentTypeEntity { flags: r.u8()? }),
        "minecraft:score_holder" => A::ScoreHolder(wit::ArgumentTypeScoreHolder { flags: r.u8()? }),
        "minecraft:time" => {
            let flags = r.u8()?;
            ensure(flags == 1, "non-default time bounds not representable")?;
            A::Time(wit::ArgumentTypeTime { min: r.i32()? })
        }
        "minecraft:resource_or_tag" => A::ResourceOrTag(wit::ArgumentTypeResourceOrTag {
            identifier: r.id()?,
        }),
        "minecraft:resource" => A::Resource(wit::ArgumentTypeResource {
            identifier: r.id()?,
        }),
        "minecraft:vec2" | "minecraft:vec3" => {
            ensure(
                r.boolean()?,
                "non-auto-centered vector parser not representable",
            )?;
            if name == "minecraft:vec2" {
                A::Vec2
            } else {
                A::Vec3
            }
        }
        "minecraft:resource_selector" => {
            ensure(
                r.id()? == "minecraft:test_instance",
                "resource-selector registry not representable",
            )?;
            A::ResourceSelector
        }
        "minecraft:loot_table" | "minecraft:loot_predicate" | "minecraft:loot_modifier" => {
            ensure(r.vi()? == 0, "loot argument context not representable")?;
            match name.as_str() {
                "minecraft:loot_table" => A::LootTable,
                "minecraft:loot_predicate" => A::LootPredicate,
                _ => A::LootModifier,
            }
        }
        _ => return Err("26.4 command parser not representable in v0.1".to_owned()),
    })
}
fn suggestion_write(w: &mut PacketWriter, p: wit::SuggestionProviders) -> Result<()> {
    let name = match p {
        wit::SuggestionProviders::AskServer => "minecraft:ask_server",
        wit::SuggestionProviders::AvailableSounds => "minecraft:available_sounds",
        wit::SuggestionProviders::SummonableEntities => "minecraft:summonable_entities",
        wit::SuggestionProviders::AllRecipes => {
            return Err("26.4 removed all-recipes suggestion provider".to_owned());
        }
    };
    w.varint(registry_id("minecraft:command_suggestion_type", name)?);
    Ok(())
}
fn suggestion_read(r: &mut R) -> Result<wit::SuggestionProviders> {
    let id = r.vi()?;
    match registry_name("minecraft:command_suggestion_type", id)?.as_str() {
        "minecraft:ask_server" => Ok(wit::SuggestionProviders::AskServer),
        "minecraft:available_sounds" => Ok(wit::SuggestionProviders::AvailableSounds),
        "minecraft:summonable_entities" => Ok(wit::SuggestionProviders::SummonableEntities),
        _ => Err("suggestion provider not representable".to_owned()),
    }
}
fn index(value: i32, len: usize) -> Result<()> {
    ensure(
        usize::try_from(value).is_ok_and(|i| i < len),
        "command node index out of bounds",
    )
}
pub(crate) fn commands_write(w: &mut PacketWriter, p: &wit::CCommands) -> Result<()> {
    index(p.root_node_index, p.nodes.len())?;
    ensure(
        matches!(
            p.nodes[p.root_node_index as usize].node_type,
            wit::ProtoNodeType::Root
        ),
        "root index does not name root node",
    )?;
    count(w, p.nodes.len())?;
    for node in &p.nodes {
        let (kind, name, executable, redirect, restricted, suggestion) = match &node.node_type {
            wit::ProtoNodeType::Root => (0, None, false, None, false, None),
            wit::ProtoNodeType::Literal(p) => (
                1,
                Some(&p.name),
                p.is_executable,
                p.redirect_target,
                p.restricted,
                None,
            ),
            wit::ProtoNodeType::Argument(p) => (
                2,
                Some(&p.name),
                p.is_executable,
                p.redirect_target,
                p.restricted,
                p.override_suggestion_type,
            ),
        };
        w.u8(kind
            | u8::from(executable) << 2
            | u8::from(redirect.is_some()) << 3
            | u8::from(suggestion.is_some()) << 4
            | u8::from(restricted) << 5);
        count(w, node.children.len())?;
        for child in &node.children {
            index(*child, p.nodes.len())?;
            w.varint(*child);
        }
        if let Some(target) = redirect {
            index(target, p.nodes.len())?;
            w.varint(target);
        }
        if let Some(name) = name {
            text(w, name)?;
        }
        if let wit::ProtoNodeType::Argument(p) = &node.node_type {
            parser_write(w, &p.parser)?;
        }
        if let Some(p) = suggestion {
            suggestion_write(w, p)?;
        }
    }
    w.varint(p.root_node_index);
    Ok(())
}
pub(crate) fn commands_read(r: &mut R) -> Result<wit::CCommands> {
    let nodes = r.list(2, |r| {
        let flags = r.u8()?;
        ensure(
            flags & !63 == 0 && flags & 3 <= 2,
            "invalid command node flags",
        )?;
        let children = r.list(1, R::vi)?;
        let redirect_target = if flags & 8 != 0 { Some(r.vi()?) } else { None };
        let is_executable = flags & 4 != 0;
        let restricted = flags & 32 != 0;
        let node_type = match flags & 3 {
            0 => {
                ensure(flags == 0, "root flags not representable")?;
                wit::ProtoNodeType::Root
            }
            1 => {
                ensure(flags & 16 == 0, "literal suggestion flag")?;
                wit::ProtoNodeType::Literal(wit::ProtoNodeTypeLiteral {
                    name: r.string()?,
                    is_executable,
                    redirect_target,
                    restricted,
                })
            }
            2 => {
                let name = r.string()?;
                let parser = parser_read(r)?;
                let override_suggestion_type = if flags & 16 != 0 {
                    Some(suggestion_read(r)?)
                } else {
                    None
                };
                wit::ProtoNodeType::Argument(wit::ProtoNodeTypeArgument {
                    name,
                    is_executable,
                    redirect_target,
                    restricted,
                    parser,
                    override_suggestion_type,
                })
            }
            _ => return Err("invalid command node type".to_owned()),
        };
        Ok(wit::ProtoNode {
            children,
            node_type,
        })
    })?;
    Ok(wit::CCommands {
        nodes,
        root_node_index: r.vi()?,
    })
}
