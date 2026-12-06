// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded protobuf encoding for runner and view call files: fails with the
//! message's whole encoded size rather than panicking when a message exceeds
//! protobuf's 2 GiB limit (`buffa::MAX_MESSAGE_BYTES`).

use buffa::{MAX_MESSAGE_BYTES, Message, SizeCache};

use crate::protocol;

/// A message's encoded size: its bytes, or, where buffa's count of a part
/// of it stopped at its most, `u32::MAX`, at least them.
pub struct Size {
    /// Counted encoded bytes.
    pub bytes: u64,
    /// Whether every part fit within buffa's `u32` size counter.
    pub exact: bool,
}

impl Size {
    /// The size that buffa counts of `message`, which is exact to 4 GiB
    /// and stops there.
    pub fn of<M: Message>(message: &M) -> Size {
        let counted = message.compute_size(&mut SizeCache::new());
        Size {
            bytes: u64::from(counted),
            exact: counted < u32::MAX,
        }
    }
}

/// Why `what`, of `size` encoded, can't be written: it is more than one
/// protobuf message holds, which buffa refuses to write, as no reader would
/// read it back.
pub fn oversize(what: &str, size: &Size) -> String {
    format!(
        "{what}: {}{} bytes, more than one protobuf message holds ({MAX_MESSAGE_BYTES} bytes)",
        if size.exact { "" } else { "at least " },
        size.bytes
    )
}

/// The bytes of `message`, `what`, or why it can't be one protobuf
/// (`oversize`), its whole encoded size as buffa counts it: so that a
/// message that the data makes too large fails the action, saying so,
/// where `encode_to_vec` would panic.
pub fn encoded<M: Message>(what: &str, message: &M) -> Result<Vec<u8>, String> {
    message
        .try_encode_to_vec()
        .map_err(|_| oversize(what, &Size::of(message)))
}

/// The bytes of `value` as a varint.
fn varint(value: u64) -> u64 {
    u64::from((64 - (value | 1).leading_zeros()).div_ceil(7))
}

/// The bytes of a length-delimited field numbered `number` of `size` bytes:
/// its tag's, its length's and its own.
fn delimited(number: u64, size: u64) -> u64 {
    varint((number << 3) | 2) + varint(size) + size
}

/// The size that `calls` encode to, counted past the 4 GiB at which
/// buffa's count of a message stops: each request (`Requests.requests`, 1)
/// and each view's map entry (`views`, 2: its key, 1, and its view, 2), the
/// request's and the view's of buffa's count, which `encode_to_vec` is held
/// to (`a_types_calls_are_counted_as_they_encode`).
pub fn calls_size(calls: &protocol::Requests) -> Size {
    let mut size = Size {
        bytes: 0,
        exact: true,
    };
    for request in &calls.requests {
        let counted = Size::of(request);
        size.bytes += delimited(1, counted.bytes);
        size.exact &= counted.exact;
    }
    for (name, view) in &calls.views {
        let counted = Size::of(view);
        size.bytes += delimited(
            2,
            delimited(1, name.len() as u64) + delimited(2, counted.bytes),
        );
        size.exact &= counted.exact;
    }
    size
}

/// The bytes of `calls`, named `what`, or why they can't be one protobuf
/// (`oversize`), naming `what` and their whole encoded size (`calls_size`).
pub fn requests_bytes(what: &str, calls: &protocol::Requests) -> Result<Vec<u8>, String> {
    calls
        .try_encode_to_vec()
        .map_err(|_| oversize(what, &calls_size(calls)))
}

/// The bytes of `calls`, the calls of the type `name`, or why they can't
/// be one protobuf (`oversize`), naming the type and their whole encoded
/// size (`calls_size`).
pub fn calls_bytes(name: &str, calls: &protocol::Requests) -> Result<Vec<u8>, String> {
    requests_bytes(&format!("{name}'s calls"), calls)
}

#[cfg(test)]
mod tests {
    use buffa::Message;

    use super::{MAX_MESSAGE_BYTES, Size, calls_size, oversize};
    use crate::protocol;

    /// A type's calls are counted as buffa encodes them, its views' map
    /// entries among them, an empty name's too, and requests of lengths
    /// whose varints take one, two and three bytes.
    #[test]
    fn a_types_calls_are_counted_as_they_encode() {
        let request = |id: &str, payload: usize| protocol::Request {
            id: id.to_string(),
            parameters: buffa::MessageField::some(protocol::Packed {
                type_name: "test.parameters".to_string(),
                payload: vec![7; payload],
                ..Default::default()
            }),
            fixture: "bench".to_string(),
            ..Default::default()
        };
        let view = |nets: usize| protocol::FixtureView {
            nets: (0..nets).map(|net| format!("n{net}")).collect(),
            ground: "gnd".to_string(),
            ..Default::default()
        };
        let calls = protocol::Requests {
            requests: vec![request("a", 3), request("b", 200), request("c", 20_000)],
            views: [
                ("bench".to_string(), view(3)),
                (String::new(), view(0)),
                ("wide".to_string(), view(5_000)),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let size = calls_size(&calls);
        assert!(size.exact);
        assert_eq!(size.bytes, calls.encode_to_vec().len() as u64);
        assert_eq!(calls_size(&protocol::Requests::default()).bytes, 0);
    }

    /// The words of a refusal name the size, of a count that stopped as
    /// at least it.
    #[test]
    fn an_oversize_message_is_named_with_its_size() {
        let past = u64::from(MAX_MESSAGE_BYTES) + 1;
        assert_eq!(
            oversize(
                "t's calls",
                &Size {
                    bytes: past,
                    exact: true
                }
            ),
            "t's calls: 2147483648 bytes, more than one protobuf message holds (2147483647 bytes)"
        );
        assert_eq!(
            oversize(
                "t's calls",
                &Size {
                    bytes: u64::from(u32::MAX),
                    exact: false
                }
            ),
            "t's calls: at least 4294967295 bytes, more than one protobuf message holds \
             (2147483647 bytes)"
        );
    }
}
