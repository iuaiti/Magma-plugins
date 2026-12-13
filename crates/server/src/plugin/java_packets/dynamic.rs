#![forbid(unsafe_code)]
#![deny(clippy::all)]

use wasmtime::component::{Linker, Type, Val};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    java_packets::*,
    player::{HostJavaPlayer, JavaPlayer},
    uuid::Uuid,
};
use crate::plugin::state::PluginState;

trait PacketValue: Sized {
    fn to_val(&self) -> Val;
    fn from_val(value: &Val) -> Option<Self>;
    fn matches_type(ty: &Type) -> bool;
    fn to_guest_val(&self, ty: &Type) -> Option<Val> {
        Self::matches_type(ty).then(|| self.to_val())
    }
}

macro_rules! primitive_values {
    ($($rust:ty => $val:ident),* $(,)?) => {$ (
        impl PacketValue for $rust {
            fn to_val(&self) -> Val { Val::$val(*self) }
            fn from_val(value: &Val) -> Option<Self> {
                match value { Val::$val(value) => Some(*value), _ => None }
            }
            fn matches_type(ty: &Type) -> bool { matches!(ty, Type::$val) }
        }
    )*};
}
primitive_values! {
    bool => Bool, i8 => S8, u8 => U8, i16 => S16, u16 => U16,
    i32 => S32, u32 => U32, i64 => S64, u64 => U64, f32 => Float32, f64 => Float64,
}

impl PacketValue for String {
    fn to_val(&self) -> Val {
        Val::String(self.clone())
    }
    fn from_val(value: &Val) -> Option<Self> {
        match value {
            Val::String(value) => Some(value.clone()),
            _ => None,
        }
    }
    fn matches_type(ty: &Type) -> bool {
        matches!(ty, Type::String)
    }
}

impl<T: PacketValue> PacketValue for Vec<T> {
    fn to_val(&self) -> Val {
        Val::List(self.iter().map(PacketValue::to_val).collect())
    }
    fn from_val(value: &Val) -> Option<Self> {
        let Val::List(values) = value else {
            return None;
        };
        values.iter().map(T::from_val).collect()
    }
    fn matches_type(ty: &Type) -> bool {
        matches!(ty, Type::List(list) if T::matches_type(&list.ty()))
    }
    fn to_guest_val(&self, ty: &Type) -> Option<Val> {
        let Type::List(list) = ty else {
            return None;
        };
        let element = list.ty();
        if self.is_empty() && !T::matches_type(&element) {
            return None;
        }
        Some(Val::List(
            self.iter()
                .map(|value| value.to_guest_val(&element))
                .collect::<Option<_>>()?,
        ))
    }
}

impl<T: PacketValue> PacketValue for Option<T> {
    fn to_val(&self) -> Val {
        Val::Option(self.as_ref().map(|value| Box::new(value.to_val())))
    }
    fn from_val(value: &Val) -> Option<Self> {
        match value {
            Val::Option(Some(value)) => Some(Some(T::from_val(value)?)),
            Val::Option(None) => Some(None),
            _ => None,
        }
    }
    fn matches_type(ty: &Type) -> bool {
        matches!(ty, Type::Option(option) if T::matches_type(&option.ty()))
    }
    fn to_guest_val(&self, ty: &Type) -> Option<Val> {
        let Type::Option(option) = ty else {
            return None;
        };
        Some(Val::Option(match self {
            Some(value) => Some(Box::new(value.to_guest_val(&option.ty())?)),
            None if T::matches_type(&option.ty()) => None,
            None => return None,
        }))
    }
}

macro_rules! tuple_values {
    ($($ty:ident : $index:tt),+ $(,)?) => {
        impl<$($ty: PacketValue),+> PacketValue for ($($ty,)+) {
            fn to_val(&self) -> Val { Val::Tuple(vec![$(self.$index.to_val()),+]) }
            fn from_val(value: &Val) -> Option<Self> {
                let Val::Tuple(values) = value else { return None; };
                let mut values = values.iter();
                let result = ($($ty::from_val(values.next()?)?,)+);
                values.next().is_none().then_some(result)
            }
            fn matches_type(ty: &Type) -> bool {
                let Type::Tuple(tuple) = ty else { return false; };
                let mut types = tuple.types();
                $(if !types.next().is_some_and(|ty| $ty::matches_type(&ty)) { return false; })+
                types.next().is_none()
            }
            fn to_guest_val(&self, ty: &Type) -> Option<Val> {
                let Type::Tuple(tuple) = ty else { return None; };
                let mut types = tuple.types();
                let values = vec![$(self.$index.to_guest_val(&types.next()?)?),+];
                types.next().is_none().then_some(Val::Tuple(values))
            }
        }
    };
}
tuple_values!(A: 0, B: 1);
tuple_values!(A: 0, B: 1, C: 2);
tuple_values!(A: 0, B: 1, C: 2, D: 3);

fn field<'a>(fields: &'a [(String, Val)], name: &str) -> Option<&'a Val> {
    fields
        .iter()
        .find_map(|(key, value)| (key == name).then_some(value))
}

// One schema drives canonical values, guest-name reflection, and lifting.
// Exhaustive Rust matches make additions to the frozen packet variants visible.
macro_rules! packet_schema {
    (
        records { $($record:ident { $($field:ident: $field_ty:ty => $field_name:literal),* $(,)? })* }
        enums { $($enum:ident { $($case:ident => $case_name:literal),* $(,)? })* }
        variants { $($variant:ident { $($vcase:ident $(($binding:ident: $payload:ty))? => $vname:literal),* $(,)? })* }
    ) => {
        $(impl PacketValue for $record {
            fn to_val(&self) -> Val {
                Val::Record(vec![$(($field_name.to_owned(), self.$field.to_val())),*])
            }
            fn from_val(value: &Val) -> Option<Self> {
                let Val::Record(fields) = value else { return None; };
                if fields.len() != [$(stringify!($field)),*].len()
                    || ![$($field_name),*].iter().all(|name| fields.iter().filter(|(key, _)| key.as_str() == *name).count() == 1)
                {
                    return None;
                }
                Some(Self { $($field: <$field_ty>::from_val(field(fields, $field_name)?)?),* })
            }
            fn matches_type(ty: &Type) -> bool {
                let Type::Record(record) = ty else { return false; };
                record.fields().len() == [$(stringify!($field)),*].len()
                    && record.fields().all(|field| match field.name {
                        $($field_name => <$field_ty>::matches_type(&field.ty),)*
                        _ => false,
                    })
            }
            fn to_guest_val(&self, ty: &Type) -> Option<Val> {
                let Type::Record(record) = ty else { return None; };
                if record.fields().len() != [$(stringify!($field)),*].len() { return None; }
                Some(Val::Record(record.fields().map(|field| {
                    let value = match field.name {
                        $($field_name => self.$field.to_guest_val(&field.ty)?,)*
                        _ => return None,
                    };
                    Some((field.name.to_owned(), value))
                }).collect::<Option<_>>()?))
            }
        })*
        $(impl PacketValue for $enum {
            fn to_val(&self) -> Val { Val::Enum(match self { $(Self::$case => $case_name,)* }.to_owned()) }
            fn from_val(value: &Val) -> Option<Self> {
                let Val::Enum(name) = value else { return None; };
                match name.as_str() { $($case_name => Some(Self::$case),)* _ => None }
            }
            fn matches_type(ty: &Type) -> bool {
                let Type::Enum(ty) = ty else { return false; };
                [$($case_name),*].iter().all(|name| ty.names().any(|guest| guest == *name))
            }
            fn to_guest_val(&self, ty: &Type) -> Option<Val> {
                let Type::Enum(ty) = ty else { return None; };
                let value = self.to_val();
                let Val::Enum(name) = &value else { return None; };
                ty.names().any(|guest| guest == name).then_some(value)
            }
        })*
        $(impl PacketValue for $variant {
            fn to_val(&self) -> Val {
                match self { $(Self::$vcase $(($binding))? => {
                    let payload = packet_schema!(@value $($binding)?);
                    Val::Variant($vname.to_owned(), payload)
                },)* }
            }
            fn from_val(value: &Val) -> Option<Self> {
                let Val::Variant(name, value) = value else { return None; };
                match name.as_str() { $($vname => packet_schema!(@lift Self::$vcase, value $(, $payload)?),)* _ => None }
            }
            fn matches_type(ty: &Type) -> bool {
                let Type::Variant(ty) = ty else { return false; };
                [$($vname),*].iter().all(|name| ty.cases().any(|case| case.name == *name))
                    && ty.cases().all(|case| match case.name {
                        $($vname => packet_schema!(@type case.ty $(, $payload)?),)*
                        _ => true,
                    })
            }
            fn to_guest_val(&self, ty: &Type) -> Option<Val> {
                let Type::Variant(ty) = ty else { return None; };
                match self { $(Self::$vcase $(($binding))? => {
                    let case = ty.cases().find(|case| case.name == $vname)?;
                    let payload = packet_schema!(@guest case.ty $(, $binding)?);
                    Some(Val::Variant($vname.to_owned(), payload))
                },)* }
            }
        })*
    };
    (@value $value:ident) => { Some(Box::new($value.to_val())) };
    (@value) => { None };
    (@lift $case:path, $value:ident, $ty:ty) => { Some($case(<$ty>::from_val($value.as_deref()?)?)) };
    (@lift $case:path, $value:ident) => { $value.is_none().then_some($case) };
    (@type $ty:expr, $payload:ty) => { $ty.is_some_and(|ty| <$payload>::matches_type(&ty)) };
    (@type $ty:expr) => { $ty.is_none() };
    (@guest $ty:expr, $value:expr) => { Some(Box::new($value.to_guest_val(&$ty?)?)) };
    (@guest $ty:expr) => { { if $ty.is_some() { return None; } None } };
}

mod schema;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

pub(crate) fn serverbound_to_val(packet: &ServerboundPacket) -> Val {
    packet.to_val()
}
pub(crate) fn clientbound_to_val(packet: &ClientboundPacket) -> Val {
    packet.to_val()
}
pub(crate) fn serverbound_from_val(value: &Val) -> Option<ServerboundPacket> {
    ServerboundPacket::from_val(value)
}
pub(crate) fn clientbound_from_val(value: &Val) -> Option<ClientboundPacket> {
    ClientboundPacket::from_val(value)
}

pub(crate) fn serverbound_to_guest_val(packet: &ServerboundPacket, ty: &Type) -> Option<Val> {
    packet.to_guest_val(ty)
}
pub(crate) fn clientbound_to_guest_val(packet: &ClientboundPacket, ty: &Type) -> Option<Val> {
    packet.to_guest_val(ty)
}

/// Reorder named fields against the guest, never against host declaration order.
pub(crate) fn adapt_to_type(value: &Val, ty: &Type) -> Option<Val> {
    match (value, ty) {
        (Val::Record(values), Type::Record(record)) if values.len() == record.fields().len() => {
            Some(Val::Record(
                record
                    .fields()
                    .map(|f| {
                        Some((
                            f.name.to_owned(),
                            adapt_to_type(field(values, f.name)?, &f.ty)?,
                        ))
                    })
                    .collect::<Option<_>>()?,
            ))
        }
        (Val::Variant(name, payload), Type::Variant(variant)) => {
            let case = variant.cases().find(|case| case.name == name)?;
            let payload = match (payload, case.ty) {
                (None, None) => None,
                (Some(value), Some(ty)) => Some(Box::new(adapt_to_type(value, &ty)?)),
                _ => return None,
            };
            Some(Val::Variant(name.clone(), payload))
        }
        (Val::Enum(name), Type::Enum(ty)) if ty.names().any(|guest| guest == name) => {
            Some(value.clone())
        }
        (Val::List(values), Type::List(list)) => Some(Val::List(
            values
                .iter()
                .map(|value| adapt_to_type(value, &list.ty()))
                .collect::<Option<_>>()?,
        )),
        (Val::Tuple(values), Type::Tuple(tuple)) if values.len() == tuple.types().len() => {
            Some(Val::Tuple(
                values
                    .iter()
                    .zip(tuple.types())
                    .map(|(value, ty)| adapt_to_type(value, &ty))
                    .collect::<Option<_>>()?,
            ))
        }
        (Val::Option(None), Type::Option(_)) => Some(value.clone()),
        (Val::Option(Some(value)), Type::Option(option)) => Some(Val::Option(Some(Box::new(
            adapt_to_type(value, &option.ty())?,
        )))),
        (Val::Resource(resource), Type::Own(ty) | Type::Borrow(ty)) if resource.ty() == *ty => {
            Some(value.clone())
        }
        (Val::Bool(_), Type::Bool)
        | (Val::S8(_), Type::S8)
        | (Val::U8(_), Type::U8)
        | (Val::S16(_), Type::S16)
        | (Val::U16(_), Type::U16)
        | (Val::S32(_), Type::S32)
        | (Val::U32(_), Type::U32)
        | (Val::S64(_), Type::S64)
        | (Val::U64(_), Type::U64)
        | (Val::Float32(_), Type::Float32)
        | (Val::Float64(_), Type::Float64)
        | (Val::String(_), Type::String) => Some(value.clone()),
        _ => None,
    }
}

/// Keep the generated player interface, replacing only this evolving signature.
pub(crate) fn register_send_packet(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    linker.allow_shadowing(true);
    let result = linker.instance("pumpkin:plugin/player@0.1.0")?.func_new(
        "[method]java-player.send-packet",
        |mut store, function, params, results| {
            let [Val::Resource(player), packet] = params else {
                wasmtime::bail!("java-player.send-packet: invalid arguments");
            };
            if !results.is_empty() {
                wasmtime::bail!("java-player.send-packet: invalid result type");
            }
            let packet_type = function.params().nth(1).map(|(_, ty)| ty).ok_or_else(|| {
                wasmtime::format_err!("java-player.send-packet: missing packet parameter")
            })?;
            let packet = clientbound_from_val(packet)
                .filter(|packet| clientbound_to_guest_val(packet, &packet_type).is_some())
                .ok_or_else(|| {
                    wasmtime::format_err!("java-player.send-packet: unsupported packet schema")
                })?;
            let player = player.try_into_resource::<JavaPlayer>(&mut store)?;
            HostJavaPlayer::send_packet(store.data_mut(), player, packet)
        },
    );
    linker.allow_shadowing(false);
    result
}
