//! Strictly bounded Minecraft 1.8.9 NBT (Named Binary Tag) decoder and encoder.
//!
//! Enforces section 5.3 safety limits against malicious server payloads:
//! - Maximum nesting depth (`MAX_NBT_DEPTH = 64`)
//! - Maximum cumulative element/node budget (`MAX_NBT_ELEMENTS = 65_536`)
//! - Maximum string length (`MAX_NBT_STRING_BYTES = 32_767`)
//! - Maximum input payload size (`MAX_NBT_BYTES = 2 MiB`)

use std::collections::BTreeMap;

use crate::ProtocolError;
use crate::codec::{PacketReader, PacketWriter};

/// Maximum nested Compound/List depth allowed when parsing untrusted NBT.
pub const MAX_NBT_DEPTH: usize = 64;
/// Maximum total elements/nodes parsed in a single NBT tree.
pub const MAX_NBT_ELEMENTS: usize = 65_536;
/// Maximum UTF-8 byte length of any single NBT string or tag name.
pub const MAX_NBT_STRING_BYTES: usize = 32_767;
/// Maximum serialized byte size of a single NBT payload (2 MiB).
pub const MAX_NBT_BYTES: usize = 2 * 1024 * 1024;

/// Minecraft 1.8.9 NBT value representation (tags `1..=11`, deterministic `BTreeMap` compounds).
#[derive(Debug, Clone, PartialEq)]
pub enum NbtTag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List {
        element_type: u8,
        items: Vec<NbtTag>,
    },
    Compound(BTreeMap<String, NbtTag>),
    IntArray(Vec<i32>),
}

/// Named root NBT document (used for 1.8.9 item slots, tile entities, and entity NBT).
#[derive(Debug, Clone, PartialEq)]
pub struct NamedNbt {
    pub root_name: String,
    pub root: NbtTag,
}

impl NbtTag {
    pub const fn type_id(&self) -> u8 {
        match self {
            Self::Byte(_) => 1,
            Self::Short(_) => 2,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::Float(_) => 5,
            Self::Double(_) => 6,
            Self::ByteArray(_) => 7,
            Self::String(_) => 8,
            Self::List { .. } => 9,
            Self::Compound(_) => 10,
            Self::IntArray(_) => 11,
        }
    }
}

/// Decodes an optional named NBT document (`0x00` = `Ok(None)` as used in 1.8.9 Slot packets).
pub fn decode_named_nbt(input: &[u8]) -> Result<Option<(NamedNbt, usize)>, ProtocolError> {
    if input.len() > MAX_NBT_BYTES {
        return Err(ProtocolError::LengthExceedsLimit {
            actual: input.len(),
            limit: MAX_NBT_BYTES,
        });
    }
    let mut reader = PacketReader::new(input);
    let tag_id = reader.read_u8()?;
    if tag_id == 0 {
        return Ok(None);
    }
    if tag_id != 10 {
        return Err(ProtocolError::InvalidNbtTag(tag_id));
    }

    let root_name = read_nbt_string(&mut reader)?;
    let mut budget = MAX_NBT_ELEMENTS;
    let root = read_payload(&mut reader, tag_id, 0, &mut budget)?;
    let consumed = input.len() - reader.remaining();
    Ok(Some((NamedNbt { root_name, root }, consumed)))
}

/// Encodes an optional named NBT document (`None` writes a single `0x00` TAG_End byte).
pub fn encode_named_nbt(doc: Option<&NamedNbt>) -> Result<Vec<u8>, ProtocolError> {
    let mut writer = PacketWriter::default();
    let Some(doc) = doc else {
        writer.write_u8(0);
        return Ok(writer.into_bytes());
    };
    if doc.root.type_id() != 10 {
        return Err(ProtocolError::InvalidNbtTag(doc.root.type_id()));
    }
    writer.write_u8(10);
    write_nbt_string(&mut writer, &doc.root_name)?;
    write_payload(&mut writer, &doc.root, 0)?;
    Ok(writer.into_bytes())
}

fn consume_budget(budget: &mut usize, count: usize) -> Result<(), ProtocolError> {
    if count > *budget {
        return Err(ProtocolError::NbtElementLimitExceeded);
    }
    *budget -= count;
    Ok(())
}

fn read_nbt_string(reader: &mut PacketReader<'_>) -> Result<String, ProtocolError> {
    let len = usize::from(reader.read_u16()?);
    if len > MAX_NBT_STRING_BYTES {
        return Err(ProtocolError::LengthExceedsLimit {
            actual: len,
            limit: MAX_NBT_STRING_BYTES,
        });
    }
    let raw = reader.read_bytes(len)?;
    let text = std::str::from_utf8(raw).map_err(|_| ProtocolError::InvalidUtf8)?;
    Ok(text.to_string())
}

fn write_nbt_string(writer: &mut PacketWriter, s: &str) -> Result<(), ProtocolError> {
    if s.len() > MAX_NBT_STRING_BYTES {
        return Err(ProtocolError::LengthExceedsLimit {
            actual: s.len(),
            limit: MAX_NBT_STRING_BYTES,
        });
    }
    writer.write_u16(s.len() as u16);
    writer.write_bytes(s.as_bytes());
    Ok(())
}

fn read_payload(
    reader: &mut PacketReader<'_>,
    tag_id: u8,
    depth: usize,
    budget: &mut usize,
) -> Result<NbtTag, ProtocolError> {
    if depth > MAX_NBT_DEPTH {
        return Err(ProtocolError::NbtDepthExceeded);
    }
    consume_budget(budget, 1)?;

    match tag_id {
        1 => Ok(NbtTag::Byte(reader.read_i8()?)),
        2 => Ok(NbtTag::Short(reader.read_i16()?)),
        3 => Ok(NbtTag::Int(reader.read_i32()?)),
        4 => Ok(NbtTag::Long(reader.read_i64()?)),
        5 => Ok(NbtTag::Float(reader.read_f32()?)),
        6 => Ok(NbtTag::Double(reader.read_f64()?)),
        7 => {
            let len_i32 = reader.read_i32()?;
            if len_i32 < 0 {
                return Err(ProtocolError::NegativeLength(len_i32));
            }
            let len = len_i32 as usize;
            consume_budget(budget, len)?;
            let raw = reader.read_bytes(len)?;
            Ok(NbtTag::ByteArray(raw.iter().map(|&b| b as i8).collect()))
        }
        8 => Ok(NbtTag::String(read_nbt_string(reader)?)),
        9 => {
            let elem_type = reader.read_u8()?;
            let len_i32 = reader.read_i32()?;
            if len_i32 < 0 {
                return Err(ProtocolError::NegativeLength(len_i32));
            }
            let len = len_i32 as usize;
            if len == 0 {
                return Ok(NbtTag::List {
                    element_type: elem_type,
                    items: Vec::new(),
                });
            }
            if elem_type == 0 || elem_type > 11 {
                return Err(ProtocolError::InvalidNbtTag(elem_type));
            }
            consume_budget(budget, len)?;
            let mut items = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                items.push(read_payload(reader, elem_type, depth + 1, budget)?);
            }
            Ok(NbtTag::List {
                element_type: elem_type,
                items,
            })
        }
        10 => {
            let mut map = BTreeMap::new();
            loop {
                let child_id = reader.read_u8()?;
                if child_id == 0 {
                    break;
                }
                if child_id > 11 {
                    return Err(ProtocolError::InvalidNbtTag(child_id));
                }
                let name = read_nbt_string(reader)?;
                let value = read_payload(reader, child_id, depth + 1, budget)?;
                map.insert(name, value);
            }
            Ok(NbtTag::Compound(map))
        }
        11 => {
            let len_i32 = reader.read_i32()?;
            if len_i32 < 0 {
                return Err(ProtocolError::NegativeLength(len_i32));
            }
            let len = len_i32 as usize;
            consume_budget(budget, len)?;
            let mut ints = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                ints.push(reader.read_i32()?);
            }
            Ok(NbtTag::IntArray(ints))
        }
        other => Err(ProtocolError::InvalidNbtTag(other)),
    }
}

fn write_payload(
    writer: &mut PacketWriter,
    tag: &NbtTag,
    depth: usize,
) -> Result<(), ProtocolError> {
    if depth > MAX_NBT_DEPTH {
        return Err(ProtocolError::NbtDepthExceeded);
    }

    match tag {
        NbtTag::Byte(v) => writer.write_i8(*v),
        NbtTag::Short(v) => writer.write_i16(*v),
        NbtTag::Int(v) => writer.write_i32(*v),
        NbtTag::Long(v) => writer.write_i64(*v),
        NbtTag::Float(v) => writer.write_f32(*v),
        NbtTag::Double(v) => writer.write_f64(*v),
        NbtTag::ByteArray(arr) => {
            writer.write_i32(arr.len() as i32);
            for &b in arr {
                writer.write_i8(b);
            }
        }
        NbtTag::String(s) => write_nbt_string(writer, s)?,
        NbtTag::List {
            element_type,
            items,
        } => {
            writer.write_u8(*element_type);
            writer.write_i32(items.len() as i32);
            for item in items {
                if item.type_id() != *element_type {
                    return Err(ProtocolError::InvalidNbtTag(item.type_id()));
                }
                write_payload(writer, item, depth + 1)?;
            }
        }
        NbtTag::Compound(map) => {
            for (k, v) in map {
                writer.write_u8(v.type_id());
                write_nbt_string(writer, k)?;
                write_payload(writer, v, depth + 1)?;
            }
            writer.write_u8(0);
        }
        NbtTag::IntArray(ints) => {
            writer.write_i32(ints.len() as i32);
            for &n in ints {
                writer.write_i32(n);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_rich_compound_nbt() {
        let mut root_map = BTreeMap::new();
        root_map.insert("name".to_string(), NbtTag::String("Toco Sword".to_string()));
        root_map.insert("damage".to_string(), NbtTag::Short(12));
        root_map.insert("unbreakable".to_string(), NbtTag::Byte(1));
        root_map.insert("ench_ids".to_string(), NbtTag::IntArray(vec![16, 19, 34]));
        root_map.insert(
            "lore".to_string(),
            NbtTag::List {
                element_type: 8,
                items: vec![NbtTag::String("1.8.9 PvP".to_string())],
            },
        );
        let doc = NamedNbt {
            root_name: "tag".to_string(),
            root: NbtTag::Compound(root_map),
        };

        let encoded = encode_named_nbt(Some(&doc));
        assert!(encoded.is_ok());
        if let Ok(bytes) = encoded {
            let decoded = decode_named_nbt(&bytes);
            assert_eq!(decoded, Ok(Some((doc, bytes.len()))));
        }

        assert_eq!(encode_named_nbt(None), Ok(vec![0]));
        assert_eq!(decode_named_nbt(&[0]), Ok(None));
    }

    #[test]
    fn rejects_excessive_nbt_nesting_depth() {
        let mut evil = Vec::new();
        // 70 nested empty-named Compounds (depth limit is 64)
        for _ in 0..70 {
            evil.push(10); // TAG_Compound
            evil.extend_from_slice(&[0, 0]); // empty name
        }
        evil.extend(std::iter::repeat_n(0, 70)); // TAG_End
        assert_eq!(
            decode_named_nbt(&evil),
            Err(ProtocolError::NbtDepthExceeded)
        );
    }
}
