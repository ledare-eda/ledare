// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic protobuf binary serialization matching protobuf C++
//! `SerializeToString(deterministic=True)` and `binary_proto`'s
//! `CanonicalizeMaps`.
//!
//! Fields (including extensions) are serialized in ascending field-number
//! order, map entries are sorted in canonical key order (with both key and
//! value fields written in each entry), and MessageSet `Item` groups (if any)
//! are serialized in ascending `type_id` order with recursively canonicalized
//! payloads.

use std::collections::BTreeMap;

use buffa::encoding::{Tag, WireType, encode_varint};
use buffa::types::{
    encode_bool, encode_bytes, encode_double, encode_fixed32, encode_fixed64, encode_float,
    encode_int32, encode_int64, encode_sfixed32, encode_sfixed64, encode_sint32, encode_sint64,
    encode_string, encode_uint32, encode_uint64,
};
use buffa::{UnknownField, UnknownFieldData};
use buffa_descriptor::reflect::{DynamicMessage, MapKeyRef, ReflectMessage as _, ValueRef};
use buffa_descriptor::{FieldDescriptor, FieldKind, ScalarType, SingularKind};

use crate::ParamError;
use crate::schema::Schema;

/// Deterministically encodes `msg` into protobuf wire bytes.
pub fn encode_deterministic(schema: &Schema, msg: &DynamicMessage) -> Result<Vec<u8>, ParamError> {
    let mut out = Vec::new();
    encode_message(schema, msg, &mut out)?;
    Ok(out)
}

/// Encodes `msg`'s known fields together with known MessageSet extensions (in
/// ascending `type_id` order) and preserved unknown fields (in original
/// insertion order and multiplicity).
pub(crate) fn encode_with_messageset_items(
    schema: &Schema,
    msg: &DynamicMessage,
    known_items: &BTreeMap<u32, Vec<u8>>,
    preserved_unknowns: &[UnknownField],
) -> Result<Vec<u8>, ParamError> {
    let mut out = Vec::new();
    encode_known_fields(schema, msg, &mut out)?;
    for (&type_id, payload) in known_items {
        encode_messageset_item(type_id, payload, &mut out);
    }
    encode_preserved_messageset_unknowns(preserved_unknowns, &mut out);
    Ok(out)
}

fn encode_message(
    schema: &Schema,
    msg: &DynamicMessage,
    out: &mut Vec<u8>,
) -> Result<(), ParamError> {
    encode_known_fields(schema, msg, out)?;

    if schema.is_message_set(msg.message_index()) {
        // 1. Emit known MessageSet extensions in ascending `type_id` order with
        //    recursively canonicalized payloads, matching C++ protobuf
        //    `WireFormat::_InternalSerialize`.
        for (ext, sub) in schema.decode_messageset_extensions(msg)? {
            let mut sub_bytes = Vec::new();
            encode_message(schema, &sub, &mut sub_bytes)?;
            encode_messageset_item(ext.number, &sub_bytes, out);
        }
        // 2. Preserve unknown MessageSet items and any other unknown fields in
        //    their exact original insertion order and multiplicity.
        let preserved = schema.preserved_messageset_unknowns(msg);
        encode_preserved_messageset_unknowns(&preserved, out);
    } else if !msg.unknown_fields().is_empty() {
        msg.unknown_fields().write_to(out);
    }

    Ok(())
}

fn encode_preserved_messageset_unknowns(unknowns: &[UnknownField], out: &mut Vec<u8>) {
    for uf in unknowns {
        match Schema::classify_messageset_group(uf) {
            crate::schema::MessageSetGroup::Complete { type_id, payload } => {
                encode_messageset_item(type_id, payload, out);
            }
            crate::schema::MessageSetGroup::Incomplete => {}
            crate::schema::MessageSetGroup::Other => {
                encode_unknown_slice(std::slice::from_ref(uf), out);
            }
        }
    }
}

fn encode_known_fields(
    schema: &Schema,
    msg: &DynamicMessage,
    out: &mut Vec<u8>,
) -> Result<(), ParamError> {
    // `DynamicMessage::for_each_set` iterates its `BTreeMap<u32, Value>` in
    // ascending field-number order, covering both declared fields and
    // registered non-MessageSet extensions.
    let mut err: Option<ParamError> = None;
    msg.for_each_set(&mut |fd, val| {
        if err.is_some() {
            return;
        }
        if let Err(e) = encode_field(schema, fd, val, out) {
            err = Some(e);
        }
    });
    if let Some(e) = err {
        return Err(e);
    }
    Ok(())
}

fn encode_messageset_item(type_id: u32, payload: &[u8], out: &mut Vec<u8>) {
    Tag::new(1, WireType::StartGroup).encode(out);
    Tag::new(2, WireType::Varint).encode(out);
    encode_varint(u64::from(type_id), out);
    Tag::new(3, WireType::LengthDelimited).encode(out);
    encode_varint(payload.len() as u64, out);
    out.extend_from_slice(payload);
    Tag::new(1, WireType::EndGroup).encode(out);
}

fn encode_unknown_slice(unknowns: &[UnknownField], out: &mut Vec<u8>) {
    let mut uf_set = buffa::UnknownFields::new();
    for uf in unknowns {
        uf_set.push(UnknownField {
            number: uf.number,
            data: match &uf.data {
                UnknownFieldData::Varint(v) => UnknownFieldData::Varint(*v),
                UnknownFieldData::Fixed64(v) => UnknownFieldData::Fixed64(*v),
                UnknownFieldData::Fixed32(v) => UnknownFieldData::Fixed32(*v),
                UnknownFieldData::LengthDelimited(b) => {
                    UnknownFieldData::LengthDelimited(b.clone())
                }
                UnknownFieldData::Group(g) => UnknownFieldData::Group(g.clone()),
            },
        });
    }
    uf_set.write_to(out);
}

fn is_packable(kind: SingularKind) -> bool {
    match kind {
        SingularKind::Scalar(s) => !matches!(s, ScalarType::String | ScalarType::Bytes),
        SingularKind::Enum(_) => true,
        SingularKind::Message(_) => false,
    }
}

fn singular_wire_type(kind: SingularKind, delimited: bool) -> WireType {
    match kind {
        SingularKind::Scalar(s) => match s {
            ScalarType::Double | ScalarType::Fixed64 | ScalarType::Sfixed64 => WireType::Fixed64,
            ScalarType::Float | ScalarType::Fixed32 | ScalarType::Sfixed32 => WireType::Fixed32,
            ScalarType::String | ScalarType::Bytes => WireType::LengthDelimited,
            _ => WireType::Varint,
        },
        SingularKind::Enum(_) => WireType::Varint,
        SingularKind::Message(_) => {
            if delimited {
                WireType::StartGroup
            } else {
                WireType::LengthDelimited
            }
        }
    }
}

fn encode_field(
    schema: &Schema,
    fd: &FieldDescriptor,
    val: ValueRef<'_>,
    out: &mut Vec<u8>,
) -> Result<(), ParamError> {
    match (fd.kind(), val) {
        (FieldKind::Singular(sk), v) => {
            encode_singular_with_tag(schema, fd.number(), sk, fd.is_delimited(), v, out)?;
        }
        (FieldKind::List(sk), ValueRef::List(list)) => {
            if list.is_empty() {
                return Ok(());
            }
            if fd.is_packed() && is_packable(sk) {
                let mut payload = Vec::new();
                list.for_each(&mut |item| {
                    encode_packed_scalar_or_enum(sk, item, &mut payload);
                });
                Tag::new(fd.number(), WireType::LengthDelimited).encode(out);
                encode_varint(payload.len() as u64, out);
                out.extend_from_slice(&payload);
            } else {
                let mut err: Option<ParamError> = None;
                list.for_each(&mut |item| {
                    if err.is_some() {
                        return;
                    }
                    if let Err(e) = encode_singular_with_tag(
                        schema,
                        fd.number(),
                        sk,
                        fd.is_delimited(),
                        item,
                        out,
                    ) {
                        err = Some(e);
                    }
                });
                if let Some(e) = err {
                    return Err(e);
                }
            }
        }
        (
            FieldKind::Map {
                key: key_ty,
                value: val_kind,
            },
            ValueRef::Map(map),
        ) => {
            // `MapValue` iterates in canonical sorted `MapKey` order:
            // Bool (false < true), signed/unsigned numeric value, UTF-8 byte order.
            let mut err: Option<ParamError> = None;
            map.for_each(&mut |k, v| {
                if err.is_some() {
                    return;
                }
                let mut entry_buf = Vec::new();
                Tag::new(1, singular_wire_type(SingularKind::Scalar(key_ty), false))
                    .encode(&mut entry_buf);
                encode_map_key(key_ty, k, &mut entry_buf);
                if let Err(e) =
                    encode_singular_with_tag(schema, 2, val_kind, false, v, &mut entry_buf)
                {
                    err = Some(e);
                    return;
                }
                Tag::new(fd.number(), WireType::LengthDelimited).encode(out);
                encode_varint(entry_buf.len() as u64, out);
                out.extend_from_slice(&entry_buf);
            });
            if let Some(e) = err {
                return Err(e);
            }
        }
        _ => {}
    }
    Ok(())
}

fn encode_singular_with_tag(
    schema: &Schema,
    number: u32,
    kind: SingularKind,
    delimited: bool,
    val: ValueRef<'_>,
    out: &mut Vec<u8>,
) -> Result<(), ParamError> {
    match (kind, val) {
        (SingularKind::Message(_), ValueRef::Message(sub)) => {
            let sub_dyn = sub.to_dynamic();
            let mut sub_bytes = Vec::new();
            encode_message(schema, &sub_dyn, &mut sub_bytes)?;
            if delimited {
                Tag::new(number, WireType::StartGroup).encode(out);
                out.extend_from_slice(&sub_bytes);
                Tag::new(number, WireType::EndGroup).encode(out);
            } else {
                Tag::new(number, WireType::LengthDelimited).encode(out);
                encode_varint(sub_bytes.len() as u64, out);
                out.extend_from_slice(&sub_bytes);
            }
        }
        (SingularKind::Scalar(ScalarType::String), ValueRef::String(s)) => {
            Tag::new(number, WireType::LengthDelimited).encode(out);
            encode_string(s, out);
        }
        (SingularKind::Scalar(ScalarType::Bytes), ValueRef::Bytes(b)) => {
            Tag::new(number, WireType::LengthDelimited).encode(out);
            encode_bytes(b, out);
        }
        (sk, v) => {
            Tag::new(number, singular_wire_type(sk, delimited)).encode(out);
            encode_packed_scalar_or_enum(sk, v, out);
        }
    }
    Ok(())
}

fn encode_packed_scalar_or_enum(kind: SingularKind, val: ValueRef<'_>, out: &mut Vec<u8>) {
    match (kind, val) {
        (SingularKind::Scalar(ScalarType::Double), ValueRef::F64(v)) => encode_double(v, out),
        (SingularKind::Scalar(ScalarType::Float), ValueRef::F32(v)) => encode_float(v, out),
        (SingularKind::Scalar(ScalarType::Int64), ValueRef::I64(v)) => encode_int64(v, out),
        (SingularKind::Scalar(ScalarType::Uint64), ValueRef::U64(v)) => encode_uint64(v, out),
        (SingularKind::Scalar(ScalarType::Int32), ValueRef::I32(v)) => encode_int32(v, out),
        (SingularKind::Scalar(ScalarType::Fixed64), ValueRef::U64(v)) => encode_fixed64(v, out),
        (SingularKind::Scalar(ScalarType::Fixed32), ValueRef::U32(v)) => encode_fixed32(v, out),
        (SingularKind::Scalar(ScalarType::Bool), ValueRef::Bool(v)) => encode_bool(v, out),
        (SingularKind::Scalar(ScalarType::Uint32), ValueRef::U32(v)) => encode_uint32(v, out),
        (SingularKind::Scalar(ScalarType::Sfixed32), ValueRef::I32(v)) => encode_sfixed32(v, out),
        (SingularKind::Scalar(ScalarType::Sfixed64), ValueRef::I64(v)) => encode_sfixed64(v, out),
        (SingularKind::Scalar(ScalarType::Sint32), ValueRef::I32(v)) => encode_sint32(v, out),
        (SingularKind::Scalar(ScalarType::Sint64), ValueRef::I64(v)) => encode_sint64(v, out),
        (SingularKind::Enum(_), ValueRef::EnumNumber(v)) => encode_int32(v, out),
        _ => {}
    }
}

fn encode_map_key(key_ty: ScalarType, key: MapKeyRef<'_>, out: &mut Vec<u8>) {
    match (key_ty, key) {
        (ScalarType::Bool, MapKeyRef::Bool(v)) => encode_bool(v, out),
        (ScalarType::Int32, MapKeyRef::I32(v)) => encode_int32(v, out),
        (ScalarType::Sint32, MapKeyRef::I32(v)) => encode_sint32(v, out),
        (ScalarType::Sfixed32, MapKeyRef::I32(v)) => encode_sfixed32(v, out),
        (ScalarType::Int64, MapKeyRef::I64(v)) => encode_int64(v, out),
        (ScalarType::Sint64, MapKeyRef::I64(v)) => encode_sint64(v, out),
        (ScalarType::Sfixed64, MapKeyRef::I64(v)) => encode_sfixed64(v, out),
        (ScalarType::Uint32, MapKeyRef::U32(v)) => encode_uint32(v, out),
        (ScalarType::Fixed32, MapKeyRef::U32(v)) => encode_fixed32(v, out),
        (ScalarType::Uint64, MapKeyRef::U64(v)) => encode_uint64(v, out),
        (ScalarType::Fixed64, MapKeyRef::U64(v)) => encode_fixed64(v, out),
        (ScalarType::String, MapKeyRef::String(v)) => encode_string(v, out),
        _ => {}
    }
}
