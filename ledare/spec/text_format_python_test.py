# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The expectation core's text format (ledare/spec/text_format.rs) against
Python's protobuf's, `text_format.MessageToString`, with which the runner
wrote reports before it: on random reports, through `ledare.spec._reports`
and reports.py, which the runner calls, and on random messages of every
kind of field of proto3 and of an edition (text_format_test.proto,
text_format_editions_test.proto), through a test's extension of the same
crate. Their values reach what a writer must tell apart: NaNs of either
sign and any payload, infinities, signed zeros, subnormals and the
extremes, doubles of every bit pattern, floats that need up to nine
digits, strings of every plane with ASCII's controls, quotes and
backslashes, bytes of every value, open enums' unknown numbers, empty
messages and nested ones, maps of every kind of key, `optional`, oneofs,
extensions, and fields set to their defaults or left unset.

Each test checks `TEXT_FORMAT_MESSAGES` messages, by default 2,000, of a
fixed seed; `--test_env=TEXT_FORMAT_MESSAGES=200000` checks more."""

import math
import os
import random
import struct
import unittest
from collections.abc import Callable
from typing import Any, TypeVar

from google.protobuf import descriptor, descriptor_pb2, message_factory, text_format
from google.protobuf.message import Message

from ledare.spec import (
    _reports,
    _text_format_testing,
    reports,
    spec_report_pb2,
    text_format_editions_test_pb2,
    text_format_test_pb2,
)

_COUNT = int(os.environ.get("TEXT_FORMAT_MESSAGES", "2000"))

_M = TypeVar("_M", bound=Message)

# A descriptor set. (descriptor_pb2 has no stubs, so the class comes from
# its descriptor, and what it holds is Any.)
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)

_FIELD = descriptor.FieldDescriptor

_DOUBLES = [
    0.0,
    -0.0,
    math.nan,
    -math.nan,
    math.inf,
    -math.inf,
    5e-324,
    -5e-324,
    2.2250738585072014e-308,
    2.225073858507201e-308,
    1.7976931348623157e308,
    1e16,
    9999999999999998.0,
    1e-5,
    0.0001,
    1e22,
    1e23,
    0.1,
    0.1 + 0.2,
    2227192530308166.2,
    123456789.0,
    -40.0,
]

_FLOATS = [
    0.0,
    -0.0,
    math.nan,
    math.inf,
    -math.inf,
    1.401298464324817e-45,
    1.1754943508222875e-38,
    3.4028234663852886e38,
    0.1,
    0.3,
    16777216.0,
    16777218.0,
    1e-5,
]

# Characters that a writer escapes, or keeps though Python's `repr`
# wouldn't: ASCII's controls, quotes and backslashes, Latin-1's C1
# controls, separators, a byte-order mark and characters beyond the basic
# plane.
_SPECIAL_CHARACTERS = [
    "\0",
    "\x01",
    "\t",
    "\n",
    "\r",
    "\x1b",
    "\x7f",
    '"',
    "'",
    "\\",
    "?",
    "\x80",
    "\x85",
    "\xa0",
    "\xff",
    "µ",
    "°",
    " ",
    "​",
    "﻿",
    "\U0001f600",
    "\U000e0080",
]


def _double(rng: random.Random) -> float:
    choice = rng.random()
    if choice < 0.3:
        return rng.choice(_DOUBLES)
    if choice < 0.6:
        # Every bit pattern: NaNs of any payload, subnormals among them.
        return struct.unpack("<d", rng.randbytes(8))[0]
    if choice < 0.7:
        # A subnormal.
        bits = rng.getrandbits(52) | (rng.getrandbits(1) << 63)
        return struct.unpack("<d", bits.to_bytes(8, "little"))[0]
    # A decimal of up to 17 digits, at any exponent.
    digits = "".join(str(rng.randint(0, 9)) for _ in range(rng.randint(0, 16)))
    sign = rng.choice(["", "-"])
    return float(f"{sign}{rng.randint(1, 9)}.{digits}e{rng.randint(-330, 310)}")


def _float(rng: random.Random) -> float:
    if rng.random() < 0.3:
        return rng.choice(_FLOATS)
    return struct.unpack("<f", rng.randbytes(4))[0]


def _character(rng: random.Random) -> str:
    choice = rng.random()
    if choice < 0.4:
        return chr(rng.randint(0x20, 0x7E))
    if choice < 0.55:
        return rng.choice(_SPECIAL_CHARACTERS)
    if choice < 0.65:
        return chr(rng.randint(0, 0x1F))
    if choice < 0.75:
        return chr(rng.randint(0x80, 0xFF))
    if choice < 0.9:
        code = rng.randint(0x100, 0xFFFF)
        # No lone surrogate, which protobuf's strings can't hold.
        return chr(code) if not 0xD800 <= code < 0xE000 else "x"
    return chr(rng.randint(0x10000, 0x10FFFF))


def _string(rng: random.Random) -> str:
    return "".join(_character(rng) for _ in range(rng.randint(0, 12)))


def _integer(rng: random.Random, bits: int, signed: bool) -> int:
    if signed:
        low, high = -(1 << (bits - 1)), (1 << (bits - 1)) - 1
    else:
        low, high = 0, (1 << bits) - 1
    if rng.random() < 0.4:
        return rng.choice([low, high, 0, 1, high - 1] + ([-1] if signed else []))
    return rng.randint(low, high)


# Each integer type's bits and whether it is signed.
_INTEGERS: dict[int, tuple[int, bool]] = {
    _FIELD.TYPE_INT32: (32, True),
    _FIELD.TYPE_SINT32: (32, True),
    _FIELD.TYPE_SFIXED32: (32, True),
    _FIELD.TYPE_INT64: (64, True),
    _FIELD.TYPE_SINT64: (64, True),
    _FIELD.TYPE_SFIXED64: (64, True),
    _FIELD.TYPE_UINT32: (32, False),
    _FIELD.TYPE_FIXED32: (32, False),
    _FIELD.TYPE_UINT64: (64, False),
    _FIELD.TYPE_FIXED64: (64, False),
}


def _default(field: descriptor.FieldDescriptor) -> object:
    """The default of a field that isn't a message, as a value to set."""
    if field.type == _FIELD.TYPE_STRING:
        return ""
    if field.type == _FIELD.TYPE_BYTES:
        return b""
    if field.type == _FIELD.TYPE_BOOL:
        return False
    if field.type in (_FIELD.TYPE_DOUBLE, _FIELD.TYPE_FLOAT):
        return 0.0
    return 0


def _scalar(rng: random.Random, field: descriptor.FieldDescriptor) -> object:
    """A random value of a field that isn't a message, and its default at
    times, as a spec sets one."""
    if rng.random() < 0.1:
        return _default(field)
    kind = field.type
    if kind == _FIELD.TYPE_DOUBLE:
        return _double(rng)
    if kind == _FIELD.TYPE_FLOAT:
        return _float(rng)
    if kind == _FIELD.TYPE_BOOL:
        return rng.random() < 0.5
    if kind == _FIELD.TYPE_STRING:
        return _string(rng)
    if kind == _FIELD.TYPE_BYTES:
        return rng.randbytes(rng.randint(0, 12))
    if kind == _FIELD.TYPE_ENUM:
        # An open enum takes any number, a closed one only its own.
        if not field.enum_type.is_closed and rng.random() < 0.2:
            return _integer(rng, 32, True)
        return rng.choice([value.number for value in field.enum_type.values])
    bits, signed = _INTEGERS[kind]
    return _integer(rng, bits, signed)


def _fill(rng: random.Random, message: Message, depth: int) -> None:
    """Sets a random part of `message`'s fields: each at times, a oneof's
    one member, an empty message or one of its own, repeated fields and
    maps of up to three, each at its default at times."""
    chosen: set[str] = set()
    declared = message.DESCRIPTOR
    assert declared is not None
    for field in declared.fields:
        if rng.random() < 0.5:
            continue
        oneof = field.containing_oneof
        if oneof is not None:
            if oneof.name in chosen:
                continue
            chosen.add(oneof.name)
        value = getattr(message, field.name)
        is_message = field.type in (_FIELD.TYPE_MESSAGE, _FIELD.TYPE_GROUP)
        if is_message and field.message_type.GetOptions().map_entry:
            key_field = field.message_type.fields_by_name["key"]
            value_field = field.message_type.fields_by_name["value"]
            for _ in range(rng.randint(0, 3)):
                key = _scalar(rng, key_field)
                if value_field.type == _FIELD.TYPE_MESSAGE:
                    entry = value[key]
                    if depth > 0:
                        _fill(rng, entry, depth - 1)
                else:
                    value[key] = _scalar(rng, value_field)
        elif field.is_repeated:
            for _ in range(rng.randint(0, 3)):
                if is_message:
                    element = value.add()
                    if depth > 0:
                        _fill(rng, element, depth - 1)
                else:
                    value.append(_scalar(rng, field))
        elif is_message:
            value.SetInParent()
            if depth > 0:
                _fill(rng, value, depth - 1)
        else:
            setattr(message, field.name, _scalar(rng, field))


def _descriptors(*files: descriptor.FileDescriptor) -> bytes:
    """A FileDescriptorSet of `files`, its bytes."""
    found = _FILE_SET()
    for file in files:
        file.CopyToProto(found.file.add())
    return found.SerializeToString()


_TEST_DESCRIPTORS = _descriptors(
    text_format_test_pb2.DESCRIPTOR, text_format_editions_test_pb2.DESCRIPTOR
)


def _report(rng: random.Random) -> spec_report_pb2.SpecReport:
    report = spec_report_pb2.SpecReport()
    _fill(rng, report, depth=4)
    return report


def _written(name: str) -> Callable[[Message], str]:
    """The crate's text of a message of the tests' `name`."""
    return lambda message: _text_format_testing.text(
        _TEST_DESCRIPTORS,
        f"ledare.text_format_test.{name}",
        message.SerializeToString(),
    )


class TextFormatPythonTest(unittest.TestCase):
    def _hold(
        self,
        make: Callable[[random.Random], _M],
        written: Callable[[_M], str],
        seed: int,
    ) -> None:
        """That the crate writes each of `_COUNT` messages that `make`
        makes of `seed` as Python's protobuf writes it."""
        rng = random.Random(seed)
        for index in range(_COUNT):
            message = make(rng)
            expected = text_format.MessageToString(message)
            found = written(message)
            if found != expected:
                self.fail(
                    f"message {index} of seed {seed}, "
                    f"{message.SerializeToString().hex()}:\n"
                    f"the crate writes {found!r}\nPython writes {expected!r}"
                )

    def test_random_reports(self) -> None:
        self._hold(_report, lambda r: _reports.text(r.SerializeToString()), seed=1)

    def test_random_reports_through_the_runners_api(self) -> None:
        self._hold(_report, reports.text, seed=2)

    def test_random_messages_of_proto3(self) -> None:
        def make(rng: random.Random) -> Message:
            message = text_format_test_pb2.Proto3()
            _fill(rng, message, depth=2)
            return message

        self._hold(make, _written("Proto3"), seed=3)

    def test_random_messages_of_an_edition(self) -> None:
        editions = text_format_editions_test_pb2

        def make(rng: random.Random) -> Message:
            message = editions.Edition()
            _fill(rng, message, depth=2)
            if rng.random() < 0.3:
                message.Extensions[editions.extra] = _integer(rng, 32, True)
            if rng.random() < 0.3:
                message.Extensions[editions.extra_string] = _string(rng)
            return message

        self._hold(make, _written("Edition"), seed=4)

    def test_maps_in_later_messages_match_python(self) -> None:
        proto3 = text_format_test_pb2.LaterProto3()
        proto3.string_strings[""] = ""
        proto3.string_strings["b"] = "two"
        proto3.string_strings["a"] = "one"
        proto3.nested.string_ints[""] = 0
        proto3.nested.string_ints["k"] = 3
        self.assertEqual(
            _written("LaterProto3")(proto3),
            text_format.MessageToString(proto3),
        )
        edition = text_format_editions_test_pb2.LaterEdition()
        edition.string_ints[""] = 0
        edition.string_ints["k"] = 3
        self.assertEqual(
            _written("LaterEdition")(edition),
            text_format.MessageToString(edition),
        )

    def test_a_closed_enums_unknown_number_is_left_out_as_python_leaves_it(
        self,
    ) -> None:
        # The open enum's 1, and the closed one's 5, which Python reads as
        # an unknown field.
        message = text_format_editions_test_pb2.Edition.FromString(
            bytes([0x20, 0x05, 0x28, 0x01])
        )
        self.assertEqual(
            _written("Edition")(message), text_format.MessageToString(message)
        )
        self.assertEqual(_written("Edition")(message), "open: OPEN_ONE\n")

    def test_a_report_that_doesnt_decode_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "a report doesn't decode"):
            _reports.text(b"\xff")


if __name__ == "__main__":
    unittest.main()
