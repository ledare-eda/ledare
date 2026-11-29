# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The messages that key the symmetry check's calibration, held to the
fields whose encoding the crate's test has checked.

The Rust check (calibration.rs) looks a unit's spread up by buffa's
encoding of the unit, a `Mosfet`, or a `Device` of a `PdkResistor` or a
`PdkCapacitor`, where Python looked it up by
`SerializeToString(deterministic=True)`: the same bytes while the messages
hold no map, whose entries a deterministic serialization sorts, and no
float, whose -0.0 and NaN tell bytes from values apart, and declare their
fields in their numbers' order, as groups_tests.rs's
`a_unit_s_key_is_python_s_deterministic_serialization` holds them to
Python's. A field added to any of them fails this test, until that test's
bytes are checked again with it set and this test's lists updated."""

from __future__ import annotations

import unittest

from google.protobuf.descriptor import Descriptor, FieldDescriptor

from ledare.circuit import circuit_pb2

_STRING = FieldDescriptor.TYPE_STRING
_INT64 = FieldDescriptor.TYPE_INT64
_INT32 = FieldDescriptor.TYPE_INT32
_ENUM = FieldDescriptor.TYPE_ENUM

# Each key's message, by its fields: name, number and type, in their order.
KEYS: dict[str, list[tuple[str, int, int]]] = {
    "ledare.Mosfet": [
        ("d", 1, _STRING),
        ("g", 2, _STRING),
        ("s", 3, _STRING),
        ("b", 4, _STRING),
        ("cell", 5, _STRING),
        ("device_class", 6, _STRING),
        ("polarity", 7, _ENUM),
        ("finger_width_nm", 8, _INT64),
        ("length_nm", 9, _INT64),
        ("fingers", 10, _INT32),
        ("multiplier", 11, _INT32),
    ],
    "ledare.PdkResistor": [
        ("a", 1, _STRING),
        ("b", 2, _STRING),
        ("body", 3, _STRING),
        ("cell", 4, _STRING),
        ("device_class", 5, _STRING),
        ("width_nm", 6, _INT64),
        ("length_nm", 7, _INT64),
        ("multiplier", 8, _INT32),
    ],
    "ledare.PdkCapacitor": [
        ("a", 1, _STRING),
        ("b", 2, _STRING),
        ("cell", 3, _STRING),
        ("device_class", 4, _STRING),
        ("width_nm", 5, _INT64),
        ("length_nm", 6, _INT64),
        ("multiplier", 7, _INT32),
    ],
}

# A passive unit's Device: its fields outside its kind, and the kinds that
# key a unit, each a message of KEYS.
DEVICE = [("name", 1, _STRING)]
PASSIVE_KINDS = [
    ("pdk_resistor", 11, "ledare.PdkResistor"),
    ("pdk_capacitor", 12, "ledare.PdkCapacitor"),
]


def _fields(message: Descriptor) -> list[tuple[str, int, int]]:
    return [(f.name, f.number, f.type) for f in message.fields]


def _descriptor(message: Descriptor | None) -> Descriptor:
    assert message is not None, "a generated message has its descriptor"
    return message


class UnitKeysTest(unittest.TestCase):
    def test_the_keys_messages_hold_the_fields_whose_encoding_is_checked(
        self,
    ) -> None:
        for message in (
            _descriptor(circuit_pb2.Mosfet.DESCRIPTOR),
            _descriptor(circuit_pb2.PdkResistor.DESCRIPTOR),
            _descriptor(circuit_pb2.PdkCapacitor.DESCRIPTOR),
        ):
            self.assertEqual(_fields(message), KEYS[message.full_name])
        device = _descriptor(circuit_pb2.Device.DESCRIPTOR)
        kind = device.oneofs_by_name["kind"]
        self.assertEqual(
            [
                (f.name, f.number, f.type)
                for f in device.fields
                if f.containing_oneof is not kind
            ],
            DEVICE,
        )
        for name, number, message_name in PASSIVE_KINDS:
            field = device.fields_by_name[name]
            self.assertIs(field.containing_oneof, kind)
            self.assertEqual(field.number, number)
            self.assertEqual(field.message_type.full_name, message_name)

    def test_the_keys_encode_alike_in_both_languages(self) -> None:
        """No map, no float, no message but the kinds, and each field in
        its number's order, which upb's deterministic serialization and
        buffa's encoding write alike."""
        for name, fields in KEYS.items():
            numbers = [number for _, number, _ in fields]
            self.assertEqual(numbers, sorted(numbers), name)
            for field, _, kind in fields:
                self.assertIn(kind, (_STRING, _INT64, _INT32, _ENUM), (name, field))
        numbers = [1] + [number for _, number, _ in PASSIVE_KINDS]
        self.assertEqual(numbers, sorted(numbers))


if __name__ == "__main__":
    unittest.main()
