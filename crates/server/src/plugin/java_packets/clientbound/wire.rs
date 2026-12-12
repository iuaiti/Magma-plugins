#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::wit;
use calcite_nbt::{Accounter, Tag};
use calcite_protocol::{PacketWriter, Reader};

pub(super) type Result<T> = std::result::Result<T, String>;
pub(super) fn ensure(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(message.to_owned()) }
}
pub(super) fn count(w: &mut PacketWriter, n: usize) -> Result<()> {
    w.varint(i32::try_from(n).map_err(|_| "too many entries")?);
    Ok(())
}
pub(super) fn text(w: &mut PacketWriter, s: &str) -> Result<()> {
    w.utf(s, 32767)
        .map_err(|e| format!("invalid string: {e:?}"))?;
    Ok(())
}
pub(super) fn identifier(w: &mut PacketWriter, s: &str) -> Result<()> {
    ensure(
        calcite_data::identifier::parse(s).is_some(),
        "invalid identifier",
    )?;
    text(w, s)
}
pub(super) fn blob(w: &mut PacketWriter, bytes: &[u8]) -> Result<()> {
    count(w, bytes.len())?;
    w.bytes(bytes);
    Ok(())
}
pub(super) fn uuid(w: &mut PacketWriter, id: &wit::Uuid) {
    w.uuid((u128::from(id.high) << 64) | u128::from(id.low));
}
pub(super) fn pos(w: &mut PacketWriter, p: (i32, i32, i32)) -> Result<()> {
    ensure(
        (-33_554_432..33_554_432).contains(&p.0)
            && (-2048..2048).contains(&p.1)
            && (-33_554_432..33_554_432).contains(&p.2),
        "block position out of range",
    )?;
    w.i64(calcite_protocol::play::pack_position([p.0, p.1, p.2]));
    Ok(())
}
pub(super) fn vec3(w: &mut PacketWriter, p: (f64, f64, f64)) {
    w.f64(p.0).f64(p.1).f64(p.2);
}
pub(super) fn parse_tag(s: &str) -> Result<Tag> {
    let mut r = calcite_brigadier::StringReader::new(s);
    let tag = calcite_snbt::parse::<calcite_snbt::Problem>(&mut r).map_err(|_| "invalid SNBT")?;
    ensure(
        s.get(r.cursor()..)
            .is_some_and(|rest| rest.trim().is_empty()),
        "trailing SNBT",
    )?;
    Ok(tag)
}
pub(super) fn nbt(w: &mut PacketWriter, tag: &Tag) -> Result<()> {
    w.checked_nbt(tag)
        .map_err(|e| format!("invalid NBT: {e:?}"))?;
    Ok(())
}
pub(super) fn component(w: &mut PacketWriter, s: &str) -> Result<()> {
    nbt(w, &parse_tag(s)?)
}
pub(super) fn nbt_bytes(w: &mut PacketWriter, bytes: &[u8]) -> Result<()> {
    let mut r = R::new(bytes);
    r.tag_optional()?;
    r.finish()?;
    w.bytes(bytes);
    Ok(())
}
pub(super) fn optional<T>(
    w: &mut PacketWriter,
    v: Option<&T>,
    f: impl FnOnce(&mut PacketWriter, &T) -> Result<()>,
) -> Result<()> {
    w.bool(v.is_some());
    if let Some(v) = v {
        f(w, v)?;
    }
    Ok(())
}
pub(super) fn stack(s: &str) -> Result<Option<calcite_items::ItemStack>> {
    let tag = parse_tag(s)?;
    if matches!(&tag, Tag::Compound(c) if c.is_empty()) {
        return Ok(None);
    }
    calcite_items::ItemStack::decode_reported(&tag)
        .into_result()
        .map(Some)
}
pub(super) fn item(w: &mut PacketWriter, s: &str) -> Result<()> {
    let stack = stack(s)?;
    let mut bytes = Vec::new();
    calcite_items::ItemStack::write_optional(stack.as_ref(), &mut bytes);
    w.bytes(&bytes);
    Ok(())
}
pub(super) fn raw_text(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::from("wire:");
    for byte in bytes {
        let _ = write!(s, "{byte:02x}");
    }
    s
}
pub(super) fn raw(s: &str) -> Result<Vec<u8>> {
    let s = s.strip_prefix("wire:").ok_or("expected wire:<hex>")?;
    ensure(s.len().is_multiple_of(2), "odd hex length")?;
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digit = |b: u8| {
                (b as char)
                    .to_digit(16)
                    .ok_or_else(|| "invalid hex".to_owned())
            };
            Ok(((digit(pair[0])? << 4) | digit(pair[1])?) as u8)
        })
        .collect()
}
pub(super) fn registry_id(registry: &str, name: &str) -> Result<i32> {
    calcite_data::entry_id(registry, name)
        .and_then(|id| i32::try_from(id).ok())
        .ok_or_else(|| format!("unknown {registry}: {name}"))
}
pub(super) fn registry_name(registry: &str, id: i32) -> Result<String> {
    let index = usize::try_from(id).map_err(|_| "negative registry ID")?;
    calcite_data::registry(registry)
        .and_then(|r| r.name_of(index))
        .or_else(|| {
            calcite_data::synchronized_entries(registry)
                .and_then(|entries| entries.get(index).copied())
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("unknown {registry} ID: {id}"))
}

pub(super) struct R<'a> {
    pub(super) bytes: &'a [u8],
}
impl<'a> R<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }
    pub(super) fn finish(&self) -> Result<()> {
        ensure(self.bytes.is_empty(), "trailing packet bytes")
    }
    pub(super) fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (bytes, rest) = self.bytes.split_at_checked(n).ok_or("truncated packet")?;
        self.bytes = rest;
        Ok(bytes)
    }
    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?
            .try_into()
            .map_err(|_| "truncated packet".to_owned())
    }
    pub(super) fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    pub(super) fn boolean(&mut self) -> Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err("invalid boolean".to_owned()),
        }
    }
    pub(super) fn i16(&mut self) -> Result<i32> {
        Ok(i32::from(i16::from_be_bytes(self.array()?)))
    }
    pub(super) fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.array()?))
    }
    pub(super) fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.array()?))
    }
    pub(super) fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_be_bytes(self.array()?))
    }
    pub(super) fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_be_bytes(self.array()?))
    }
    pub(super) fn vi(&mut self) -> Result<i32> {
        let mut value = 0u32;
        for shift in (0..35).step_by(7) {
            let byte = self.u8()?;
            ensure(shift != 28 || byte & 0xf0 == 0, "overflowing VarInt")?;
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value as i32);
            }
        }
        Err("overflowing VarInt".to_owned())
    }
    pub(super) fn vl(&mut self) -> Result<i64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = self.u8()?;
            ensure(shift != 63 || byte & 0xfe == 0, "overflowing VarLong")?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value as i64);
            }
        }
        Err("overflowing VarLong".to_owned())
    }
    pub(super) fn len(&mut self, min_bytes: usize) -> Result<usize> {
        let n = usize::try_from(self.vi()?).map_err(|_| "negative count")?;
        ensure(
            n <= self.bytes.len() / min_bytes.max(1),
            "count exceeds remaining bytes",
        )?;
        Ok(n)
    }
    pub(super) fn list<T>(
        &mut self,
        min_bytes: usize,
        mut f: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let n = self.len(min_bytes)?;
        (0..n).map(|_| f(self)).collect()
    }
    pub(super) fn string(&mut self) -> Result<String> {
        self.utf(32767)
    }
    pub(super) fn utf(&mut self, max: usize) -> Result<String> {
        let n = self.len(1)?;
        ensure(n <= max.saturating_mul(3), "string too long")?;
        let s = std::str::from_utf8(self.take(n)?).map_err(|_| "invalid UTF-8")?;
        ensure(s.encode_utf16().count() <= max, "string too long")?;
        Ok(s.to_owned())
    }
    pub(super) fn id(&mut self) -> Result<String> {
        let s = self.string()?;
        ensure(
            calcite_data::identifier::parse(&s).is_some(),
            "invalid identifier",
        )?;
        Ok(s)
    }
    pub(super) fn blob(&mut self) -> Result<Vec<u8>> {
        let n = self.len(1)?;
        Ok(self.take(n)?.to_vec())
    }
    pub(super) fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes).to_vec()
    }
    pub(super) fn uuid(&mut self) -> Result<wit::Uuid> {
        let id = u128::from_be_bytes(self.array()?);
        Ok(wit::Uuid {
            high: (id >> 64) as u64,
            low: id as u64,
        })
    }
    pub(super) fn pos(&mut self) -> Result<(i32, i32, i32)> {
        let [x, y, z] = calcite_protocol::play::unpack_block_position(self.i64()?);
        Ok((x, y, z))
    }
    pub(super) fn vec3(&mut self) -> Result<(f64, f64, f64)> {
        Ok((self.f64()?, self.f64()?, self.f64()?))
    }
    pub(super) fn tag_optional(&mut self) -> Result<Option<Tag>> {
        let mut a = Accounter::with_max_depth(2_097_152, 64);
        let (tag, size) = calcite_nbt::read_any_prefix(self.bytes, &mut a)
            .map_err(|e| format!("invalid NBT: {e:?}"))?;
        self.take(size)?;
        Ok(tag)
    }
    pub(super) fn component(&mut self) -> Result<String> {
        self.tag_optional()?
            .map(|t| t.to_string())
            .ok_or_else(|| "missing component".to_owned())
    }
    pub(super) fn nbt_bytes(&mut self) -> Result<Vec<u8>> {
        let start = self.bytes;
        self.tag_optional()?;
        Ok(start[..start.len() - self.bytes.len()].to_vec())
    }
    pub(super) fn optional<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<Option<T>> {
        if self.boolean()? {
            Ok(Some(f(self)?))
        } else {
            Ok(None)
        }
    }
    pub(super) fn item(&mut self) -> Result<String> {
        let start = self.bytes;
        let count = self.vi()?;
        ensure(count >= 0, "negative item count")?;
        if count == 0 {
            return Ok("{}".to_owned());
        }
        let id = self.vi()?;
        registry_name("minecraft:item", id)?;
        let mut reader = Reader::new(self.bytes);
        let patch = calcite_items::ItemStack::read_wire_patch(&mut reader)
            .map_err(|e| format!("invalid item: {e:?}"))?;
        let used = self.bytes.len() - reader.remaining();
        self.take(used)?;
        let stack = calcite_items::ItemStack::new(id as u32, count, patch);
        let tag = stack.encode();
        ensure(
            calcite_items::ItemStack::decode_error(&tag).is_none(),
            "invalid item stack",
        )?;
        let mut canonical = Vec::new();
        calcite_items::ItemStack::write_optional(Some(&stack), &mut canonical);
        ensure(
            canonical == start[..start.len() - self.bytes.len()],
            "noncanonical item encoding",
        )?;
        Ok(tag.to_string())
    }
}
