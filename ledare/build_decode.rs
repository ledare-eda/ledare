// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! How Ledare's Rust programs decode every protobuf input: the files that its
//! build writes, the messages that a program holds in its own memory, a PDK's
//! descriptor and the rest (decisions/pdks_and_tools.md, "Ledare's Rust decodes
//! every protobuf input ..."). They grow with the layout's shapes.

use buffa::{DecodeError, DecodeOptions, Message};

/// How deep the message's messages and groups may nest: protobuf's own
/// depth, past which it refuses where its oversize option isn't set.
pub const DEPTH: u32 = 100;

/// buffa's decoding options for every input: protobuf's depth (`DEPTH`) and no
/// bound of buffa's own on unknown fields or on the elements that a message
/// makes, which protobuf hasn't, so that a message is read at any count of
/// shapes, where buffa's defaults refuse one of more than 32 MiB of elements,
/// some 200,000 shapes, or of more than 1,000,000 unknown fields. What buffa
/// still bounds is the input as a whole and each length-delimited field in it,
/// to the 2 GiB less a byte that a protobuf message can be
/// (`DecodeError::MessageTooLarge`).
pub fn options() -> DecodeOptions {
    DecodeOptions::new()
        .with_recursion_limit(DEPTH)
        .with_unknown_field_limit(usize::MAX)
        .with_element_memory_limit(usize::MAX)
}

/// `bytes` decoded as the message `M` with `options`.
///
/// # Errors
///
/// buffa's, of bytes that aren't an `M` that it reads.
pub fn decode<M: Message>(bytes: &[u8]) -> Result<M, DecodeError> {
    options().decode_from_slice(bytes)
}
