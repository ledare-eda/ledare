// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The key of a `Library` by which children are the same: two libraries
//! have one key where Python's protobuf (upb, of protobuf 33.4,
//! python/message.c's `PyUpb_Message_IsEqual`) holds them equal, and,
//! but in one thing that no writer of the build's files writes, only
//! there, so that `Children` finds a child by its key alone, as the Python
//! compared it with each before it.
//!
//! upb compares (upb/message/compare.c, internal/compare_unknown.c):
//!
//! - **The known fields that each sets,** in the schema's order: a scalar
//!   by its bits, so that a NaN equals a NaN of its bits and -0.0 isn't 0.0;
//!   a string or bytes by their bytes; a message as a whole message; a
//!   repeated field element by element, in order. buffa writes each set
//!   field so, once, in one order, a double by its bits, which the key
//!   keeps as buffa writes them, each message's by its own key.
//! - **The unknown fields of each message,** read as fields, a varint by
//!   its value, a length-delimited one by its bytes, a group by its fields
//!   in turn, each list sorted by tag where it isn't already, then compared
//!   field by field. The sort is upb's merge sort, which, where the first
//!   half of a merge ends before the second, copies the rest of the second
//!   from where the first ended: a field sorted after another may stand in
//!   for it, so that two libraries whose unknown fields differ in it are
//!   equal. The key sorts as upb sorts, that copy and all, which
//!   cell_tree_test.py's `UpbTest` pins of the hermetic interpreter's
//!   protobuf, so that an upgrade that drops the copy fails there first.
//!   Once step 7 leaves no Python's `ChildCells` to agree with, children
//!   compare by their bytes, or by a key that sorts correctly.
//! - **Where the field that stands in is a group,** the sorted list holds
//!   its fields twice, which upb compares twice. The key writes them once,
//!   the second time an empty group, so that two libraries that differ
//!   only in the second are one key where upb finds them unequal: the one
//!   thing in which the key departs from upb, of unknown groups, which no
//!   proto3 writer writes, and so of a file that only corrupting makes, of
//!   the class of buffa's three (decisions/pdks_and_tools.md). Writing them
//!   twice would write a group copied within a group copied, to any depth,
//!   as often as upb compares it, exponentially; child_cells_tests.rs pins
//!   a pair so.
//! - **No more than 100 groups within groups** of one message's unknown
//!   fields: past that the comparison fails, and two libraries so are
//!   never equal, but where they are one message, which no two children
//!   are. Such a library has no key.
//!
//! The schema is cell.proto's, as the build compiled it (its descriptor
//! set), so that a field added to it is known to the key as it is to
//! buffa; it has no maps nor groups, which the key would need to read as
//! upb compares them: the schema refuses one, and a test builds it.

use buffa_descriptor::{DescriptorPool, FieldKind, MessageIndex, SingularKind};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The descriptor set of cell.proto and of what it imports.
pub(crate) static DESCRIPTORS: &[u8] = include_bytes!(env!("CELL_DESCRIPTORS"));

/// How many groups within groups upb reads of a message's unknown fields
/// before its comparison fails (`_upb_Message_UnknownFieldsAreEqual`'s
/// `max_depth`).
const GROUPS: usize = 100;

/// What the key reads of a known field: a message, whose key it writes, or
/// any other field, which it writes as buffa wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Message(MessageIndex),
    Other,
}

/// The fields of each message that a `Library` holds, by number.
pub(crate) struct Schema {
    library: MessageIndex,
    fields: HashMap<MessageIndex, HashMap<u32, Kind>>,
}

impl Schema {
    /// The schema of `ledare.Library` in `descriptors`: refused, in words,
    /// where a message that it holds has a map or a group.
    pub(crate) fn of(descriptors: &[u8]) -> Result<Schema, String> {
        let pool = DescriptorPool::decode_with_options(descriptors, &build_decode::options())
            .map_err(|error| error.to_string())?;
        let library = pool
            .message_index("ledare.Library")
            .ok_or("the descriptors hold no ledare.Library")?;
        let mut fields = HashMap::new();
        let mut pending = vec![library];
        while let Some(message) = pending.pop() {
            if fields.contains_key(&message) {
                continue;
            }
            let descriptor = pool.message(message);
            let mut known = HashMap::new();
            for field in descriptor.fields() {
                let kind = match field.kind() {
                    FieldKind::Map { .. } => {
                        return Err(format!(
                            "{}.{} is a map, which the key doesn't read",
                            descriptor.full_name(),
                            field.name()
                        ));
                    }
                    _ if field.is_delimited() => {
                        return Err(format!(
                            "{}.{} is a group, which the key doesn't read",
                            descriptor.full_name(),
                            field.name()
                        ));
                    }
                    FieldKind::Singular(SingularKind::Message(inner))
                    | FieldKind::List(SingularKind::Message(inner)) => {
                        pending.push(inner);
                        Kind::Message(inner)
                    }
                    _ => Kind::Other,
                };
                known.insert(field.number(), kind);
            }
            fields.insert(message, known);
        }
        Ok(Schema { library, fields })
    }

    /// cell.proto's, built once.
    pub(crate) fn cells() -> &'static Schema {
        static SCHEMA: OnceLock<Schema> = OnceLock::new();
        SCHEMA.get_or_init(|| {
            Schema::of(DESCRIPTORS)
                .unwrap_or_else(|error| panic!("the build's descriptor set of cell.proto: {error}"))
        })
    }

    fn kind(&self, message: MessageIndex, number: u32) -> Option<Kind> {
        self.fields.get(&message)?.get(&number).copied()
    }
}

/// The key of a library, `encoded` as buffa wrote it, which equal libraries
/// share and no others do: None for one that equals no other.
pub(crate) fn key(schema: &Schema, encoded: &[u8]) -> Option<Vec<u8>> {
    message(schema, schema.library, encoded)
}

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for count in 0..10 {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << (7 * count);
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn put_varint(written: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        written.push((value as u8) | 0x80);
        value >>= 7;
    }
    written.push(value as u8);
}

/// The range of `length` bytes at `at`, past which `at` moves.
fn taken(bytes: &[u8], at: &mut usize, length: usize) -> Option<std::ops::Range<usize>> {
    let end = at.checked_add(length).filter(|&end| end <= bytes.len())?;
    let range = *at..end;
    *at = end;
    Some(range)
}

/// The key of the message `of`, `bytes` as buffa wrote it: its known
/// fields, as buffa wrote them, each message's by its own key, their length
/// first; then its unknown fields, as upb compares them (`Unknown`).
fn message(schema: &Schema, of: MessageIndex, bytes: &[u8]) -> Option<Vec<u8>> {
    let mut known = Vec::new();
    let mut unknown = Unknown {
        bytes,
        lists: vec![Vec::new()],
        sorted: vec![true],
    };
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let tag = varint(bytes, &mut at)?;
        let number = u32::try_from(tag >> 3).ok()?;
        let wire = tag & 7;
        match schema.kind(of, number) {
            Some(Kind::Message(inner)) if wire == 2 => {
                known.extend_from_slice(&bytes[start..at]);
                let length = usize::try_from(varint(bytes, &mut at)?).ok()?;
                let range = taken(bytes, &mut at, length)?;
                let inner = message(schema, inner, &bytes[range])?;
                put_varint(&mut known, inner.len() as u64);
                known.extend_from_slice(&inner);
            }
            Some(_) => {
                skip(bytes, &mut at, wire)?;
                known.extend_from_slice(&bytes[start..at]);
            }
            None => unknown.field(0, tag, &mut at, 0)?,
        }
    }
    let mut written = Vec::with_capacity(known.len() + 16);
    put_varint(&mut written, known.len() as u64);
    written.extend_from_slice(&known);
    unknown.write(0, &mut written);
    Some(written)
}

/// Past a known field's value, of wire type `wire`.
fn skip(bytes: &[u8], at: &mut usize, wire: u64) -> Option<()> {
    match wire {
        0 => {
            varint(bytes, at)?;
        }
        1 => {
            taken(bytes, at, 8)?;
        }
        2 => {
            let length = usize::try_from(varint(bytes, at)?).ok()?;
            taken(bytes, at, length)?;
        }
        5 => {
            taken(bytes, at, 4)?;
        }
        _ => return None,
    }
    Some(())
}

/// An unknown field's value, as upb reads it to compare it.
#[derive(Clone, Copy, Debug)]
enum Value {
    Varint(u64),
    Fixed64(u64),
    Fixed32(u32),
    /// The range of its bytes.
    Delimited(usize, usize),
    /// The list of its fields.
    Group(usize),
}

#[derive(Clone, Copy, Debug)]
struct Field {
    tag: u32,
    value: Value,
}

/// A message's unknown fields, as upb reads them to compare them
/// (`upb_UnknownFields_Build`): a list of its fields, in order, and a list
/// of each group's, each with whether its tags never fall
/// (`builder->sorted`).
struct Unknown<'b> {
    bytes: &'b [u8],
    lists: Vec<Vec<Field>>,
    sorted: Vec<bool>,
}

impl Unknown<'_> {
    /// The field of `tag`, its value at `at`, added to list `list`, `depth`
    /// groups within groups: None past `GROUPS`.
    fn field(&mut self, list: usize, tag: u64, at: &mut usize, depth: usize) -> Option<()> {
        let bytes = self.bytes;
        let tag = u32::try_from(tag).ok()?;
        let value = match tag & 7 {
            0 => Value::Varint(varint(bytes, at)?),
            1 => {
                let range = taken(bytes, at, 8)?;
                Value::Fixed64(u64::from_le_bytes(bytes[range].try_into().ok()?))
            }
            2 => {
                let length = usize::try_from(varint(bytes, at)?).ok()?;
                let range = taken(bytes, at, length)?;
                Value::Delimited(range.start, range.end)
            }
            3 => {
                if depth >= GROUPS {
                    return None;
                }
                let group = self.lists.len();
                self.lists.push(Vec::new());
                self.sorted.push(true);
                loop {
                    let tag = varint(bytes, at)?;
                    if tag & 7 == 4 {
                        break;
                    }
                    self.field(group, tag, at, depth + 1)?;
                }
                Value::Group(group)
            }
            5 => {
                let range = taken(bytes, at, 4)?;
                Value::Fixed32(u32::from_le_bytes(bytes[range].try_into().ok()?))
            }
            _ => return None,
        };
        if self.lists[list].last().is_some_and(|last| tag < last.tag) {
            self.sorted[list] = false;
        }
        self.lists[list].push(Field { tag, value });
        Some(())
    }

    /// List `list` written into `written`, sorted as upb sorts it where its
    /// tags fall, each field its tag and its value, a group's its list in
    /// turn, so that two lists are written alike where upb finds them
    /// equal (`upb_UnknownFields_IsEqual`). A list is written once: a group
    /// that upb's copy puts twice in a list is written empty the second
    /// time (the module's one departure).
    fn write(&mut self, list: usize, written: &mut Vec<u8>) {
        let mut fields = std::mem::take(&mut self.lists[list]);
        if !self.sorted[list] {
            sorted(&mut fields);
        }
        written.extend_from_slice(&(fields.len() as u64).to_le_bytes());
        for field in &fields {
            written.extend_from_slice(&field.tag.to_le_bytes());
            match field.value {
                Value::Varint(value) | Value::Fixed64(value) => {
                    written.extend_from_slice(&value.to_le_bytes());
                }
                Value::Fixed32(value) => written.extend_from_slice(&value.to_le_bytes()),
                Value::Delimited(start, end) => {
                    written.extend_from_slice(&((end - start) as u64).to_le_bytes());
                    written.extend_from_slice(&self.bytes[start..end]);
                }
                Value::Group(group) => self.write(group, written),
            }
        }
    }
}

/// `fields` sorted by tag as upb's merge sort sorts them
/// (`upb_UnknownFields_SortRecursive`), its merge's copy as it is.
fn sorted(fields: &mut [Field]) {
    fn merge(fields: &mut [Field], start: usize, mid: usize, end: usize, spare: &mut [Field]) {
        spare[..end - start].copy_from_slice(&fields[start..end]);
        let (mut first, first_end) = (0, mid - start);
        let (mut second, second_end) = (mid - start, end - start);
        let mut out = start;
        while first < first_end && second < second_end {
            if spare[first].tag <= spare[second].tag {
                fields[out] = spare[first];
                first += 1;
            } else {
                fields[out] = spare[second];
                second += 1;
            }
            out += 1;
        }
        if first < first_end {
            let left = first_end - first;
            fields[out..out + left].copy_from_slice(&spare[first..first_end]);
        } else if second < second_end {
            // upb's `memcpy(out, ptr1, (end2 - ptr2) * sizeof(*out))`: the
            // rest of the second half's count, from where the first ended.
            let left = second_end - second;
            fields[out..out + left].copy_from_slice(&spare[first..first + left]);
        }
    }
    fn sort(fields: &mut [Field], start: usize, end: usize, spare: &mut [Field]) {
        if end - start > 1 {
            let mid = start + (end - start) / 2;
            sort(fields, start, mid, spare);
            sort(fields, mid, end, spare);
            merge(fields, start, mid, end, spare);
        }
    }
    let mut spare = fields.to_vec();
    let length = fields.len();
    sort(fields, 0, length, &mut spare);
}
