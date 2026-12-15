# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The compiler (binary_proto.cc) against Python's protobuf, whose
compiler it replaced: that it writes what `text_format.Parse` and
`SerializeToString(deterministic=True)` write, on random messages of every
kind of field of proto3 (binary_proto_test.proto) and of a message of
edition 2023 with required, explicit and implicit fields, closed enums and
delimited messages, as the blocks' requirements are
(binary_proto_test_editions.proto), and on texts that reach where the two
parsers could part (`_EDGES`, `_EDITIONS_EDGES`), each map's entries put in
protobuf's C++ order, which isn't Python's (`_in_key_order`); that it
refuses what Python refuses there; each refusal of its own, where C++'s
parser alone would write something else than the text says, with the place
that it names and what Python did (`_REFUSALS`); each listed difference from
Python's parser, which protobuf's C++ parser defines, so that an upgrade
that changes one is noticed (`_DIFFERENCES`); that comments and field order
leave its bytes the same; that the rule compiles a file of a message whose
fields are of an imported file; and its diagnostics' form.

The random messages are written by Python's `text_format.MessageToString`
in each of its forms, which never writes the spellings where the parsers
part: those are the edges', the refusals' and the differences' alone. The
random tests check `BINARY_PROTO_MESSAGES` messages of proto3, by default
1,000, and a fifth as many of the edition's, of a fixed seed;
`--test_env=BINARY_PROTO_MESSAGES=100000` checks more."""

import math
import os
import random
import struct
import subprocess
import tempfile
import time
import unittest
from pathlib import Path
from typing import Any

from google.protobuf import descriptor, descriptor_pb2, message_factory, text_format
from google.protobuf.message import EncodeError, Message
from python.runfiles import runfiles

from tools.proto import (
    binary_proto_test_editions_pb2,
    binary_proto_test_messageset_pb2,
    binary_proto_test_pb2,
)

_COUNT = int(os.environ.get("BINARY_PROTO_MESSAGES", "1000"))


def _runfile(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(path)
    assert found is not None, path
    return found


_COMPILER = _runfile(os.environ["BINARY_PROTO"])
_DESCRIPTOR_SETS = [_runfile(path) for path in os.environ["DESCRIPTOR_SETS"].split()]
_MESSAGE = "tools.proto.binary_proto_test.Proto3"
_SOURCE = "example/input.txtpb"

_FIELD = descriptor.FieldDescriptor
_Proto3 = binary_proto_test_pb2.Proto3
_Editions = binary_proto_test_editions_pb2.Editions


def _declared() -> descriptor.Descriptor:
    found = _Proto3.DESCRIPTOR
    assert found is not None
    return found


_DESCRIPTOR = _declared()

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
    1.7976931348623157e308,
    1e16,
    9999999999999998.0,
    1e-5,
    1e22,
    1e23,
    0.1,
    0.1 + 0.2,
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
    16777217.0,
    1e-5,
]

# Characters that a writer escapes: ASCII's controls, quotes and
# backslashes, Latin-1's, a byte-order mark and characters beyond the basic
# plane.
_SPECIAL_CHARACTERS = [
    "\0",
    "\t",
    "\n",
    "\r",
    "\x7f",
    '"',
    "'",
    "\\",
    "?",
    "\x80",
    "\xff",
    "µ",
    "﻿",
    "\U0001f600",
]


def _double(rng: random.Random) -> float:
    choice = rng.random()
    if choice < 0.3:
        return rng.choice(_DOUBLES)
    if choice < 0.7:
        # Every bit pattern: NaNs of any payload and subnormals among them.
        return struct.unpack("<d", rng.randbytes(8))[0]
    digits = "".join(str(rng.randint(0, 9)) for _ in range(rng.randint(0, 16)))
    sign = rng.choice(["", "-"])
    return float(f"{sign}{rng.randint(1, 9)}.{digits}e{rng.randint(-330, 310)}")


def _float(rng: random.Random) -> float:
    if rng.random() < 0.3:
        return rng.choice(_FLOATS)
    return struct.unpack("<f", rng.randbytes(4))[0]


def _character(rng: random.Random) -> str:
    choice = rng.random()
    if choice < 0.5:
        return chr(rng.randint(0x20, 0x7E))
    if choice < 0.7:
        return rng.choice(_SPECIAL_CHARACTERS)
    if choice < 0.9:
        code = rng.randint(0x80, 0xFFFF)
        # No lone surrogate, which protobuf's strings can't hold.
        return chr(code) if not 0xD800 <= code < 0xE000 else "x"
    return chr(rng.randint(0x10000, 0x10FFFF))


def _integer(rng: random.Random, bits: int, signed: bool) -> int:
    if signed:
        low, high = -(1 << (bits - 1)), (1 << (bits - 1)) - 1
    else:
        low, high = 0, (1 << bits) - 1
    if rng.random() < 0.4:
        return rng.choice([low, high, 0, 1] + ([-1] if signed else []))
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


def _scalar(rng: random.Random, field: descriptor.FieldDescriptor) -> object:
    """A random value of a field that isn't a message, its default at
    times."""
    kind = field.type
    if kind == _FIELD.TYPE_DOUBLE:
        return 0.0 if rng.random() < 0.1 else _double(rng)
    if kind == _FIELD.TYPE_FLOAT:
        return 0.0 if rng.random() < 0.1 else _float(rng)
    if kind == _FIELD.TYPE_BOOL:
        return rng.random() < 0.5
    if kind == _FIELD.TYPE_STRING:
        return "".join(_character(rng) for _ in range(rng.randint(0, 10)))
    if kind == _FIELD.TYPE_BYTES:
        return rng.randbytes(rng.randint(0, 10))
    if kind == _FIELD.TYPE_ENUM:
        # An open enum takes any number, a closed one its values alone.
        if not field.enum_type.is_closed and rng.random() < 0.2:
            return _integer(rng, 32, True)
        return rng.choice([value.number for value in field.enum_type.values])
    bits, signed = _INTEGERS[kind]
    return 0 if rng.random() < 0.1 else _integer(rng, bits, signed)


def _fill(rng: random.Random, message: Message, depth: int) -> None:
    """Sets a random part of `message`'s fields: each at times, a oneof's
    one member, an empty message or one of its own, repeated fields and
    maps of up to three."""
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
        # A delimited message is a group on the wire, and in Python's types.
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


def _varint(data: bytes, at: int) -> tuple[int, int]:
    """The varint at `at` in `data`, and where it ends."""
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, at


def _group_end(data: bytes, at: int, number: int) -> int:
    """Where the group of field `number` whose fields start at `at` ends,
    after its end tag."""
    while True:
        tag, at = _varint(data, at)
        kind = tag & 7
        if kind == 4:
            assert tag >> 3 == number
            return at
        if kind == 0:
            _, at = _varint(data, at)
        elif kind == 1:
            at += 8
        elif kind == 5:
            at += 4
        elif kind == 3:
            at = _group_end(data, at, tag >> 3)
        else:
            size, at = _varint(data, at)
            at += size


def _in_key_order(data: bytes, declared: descriptor.Descriptor) -> bytes:
    """`data`, a message of `declared`, with each map's entries in its keys'
    order, as protobuf's C++ writes a map deterministically: numbers by
    value, false before true, strings by their bytes. Python's (upb's)
    deterministic order is its sort's reversed, as its encoder writes from
    the end: numbers' largest first, and of two strings of which one starts
    the other, the longer first."""
    records: list[tuple[descriptor.FieldDescriptor | None, object, bytes]] = []
    at = 0
    while at < len(data):
        start = at
        tag, at = _varint(data, at)
        field = declared.fields_by_number.get(tag >> 3)
        kind = tag & 7
        key: object = None
        if kind == 0:
            _, at = _varint(data, at)
        elif kind == 1:
            at += 8
        elif kind == 5:
            at += 4
        elif kind == 3:
            # A group, a delimited message, kept as it is: no map is one.
            at = _group_end(data, at, tag >> 3)
        else:
            size, body = _varint(data, at)
            at = body + size
            if field is not None and field.type == _FIELD.TYPE_MESSAGE:
                ordered = _in_key_order(data[body:at], field.message_type)
                if field.message_type.GetOptions().map_entry:
                    entry = message_factory.GetMessageClass(field.message_type)
                    key = entry.FromString(ordered).key
                records.append((field, key, data[start:body] + ordered))
                continue
        records.append((field, key, data[start:at]))
    out = []
    index = 0
    while index < len(records):
        field = records[index][0]
        end = index + 1
        while (
            records[index][1] is not None
            and end < len(records)
            and (records[end][0] is field)
        ):
            end += 1
        run = records[index:end]
        if run[0][1] is not None:
            run = sorted(run, key=lambda record: _sort_key(record[1]))
        out += [record[2] for record in run]
        index = end
    return b"".join(out)


def _sort_key(key: object) -> bytes | int:
    """A map's key as protobuf's C++ orders keys: strings by their bytes."""
    if isinstance(key, str):
        return key.encode()
    assert isinstance(key, int), key
    return key


def _keys(data: bytes, name: str) -> list[object]:
    """The keys of the map `name` of `data`, a Proto3, in their entries'
    order in `data`."""
    field = _DESCRIPTOR.fields_by_name[name]
    entry = message_factory.GetMessageClass(field.message_type)
    found: list[object] = []
    at = 0
    while at < len(data):
        tag, at = _varint(data, at)
        kind = tag & 7
        if kind == 0:
            _, at = _varint(data, at)
        elif kind == 1:
            at += 8
        elif kind == 5:
            at += 4
        else:
            size, body = _varint(data, at)
            at = body + size
            if tag >> 3 == field.number:
                found.append(entry.FromString(data[body:at]).key)
    return found


def _python(data: bytes, kind: type[Message] = _Proto3) -> bytes | None:
    """What the Python compiler wrote of a file of `data`, a message of
    `kind`, each map's entries in its keys' order (`_in_key_order`): its
    text read as `Path.read_text` reads it, parsed and serialized
    deterministically, or None where it refused it."""
    try:
        text = data.decode("utf-8").replace("\r\n", "\n").replace("\r", "\n")
        written = text_format.Parse(text, kind()).SerializeToString(deterministic=True)
    except (UnicodeDecodeError, text_format.ParseError, EncodeError):
        # Python's parser takes a message without its required fields,
        # which its serialization refuses.
        return None
    declared = kind.DESCRIPTOR
    assert declared is not None
    return _in_key_order(written, declared)


class _Compiled:
    def __init__(self, returncode: int, out: bytes | None, stderr: str) -> None:
        self.returncode = returncode
        self.out = out
        self.stderr = stderr


def _compile(
    data: bytes,
    message: str = _MESSAGE,
    descriptor_sets: list[str] | None = None,
    out_name: str = "output.binpb",
    out_is_directory: bool = False,
    allow_partial: bool = False,
    allow_extensions: bool = False,
) -> _Compiled:
    """The compiler's run on a file of `data`, with the test's descriptor
    sets or `descriptor_sets`, writing `out_name` in a directory of its own,
    which it leaves holding nothing else."""
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "input.txtpb"
        out = Path(directory) / out_name
        source.write_bytes(data)
        if out_is_directory:
            out.mkdir()
        result = subprocess.run(
            [
                _COMPILER,
                "--message=" + message,
                "--source=" + _SOURCE,
                *(["--allow_partial"] if allow_partial else []),
                *(["--allow_extensions"] if allow_extensions else []),
                *(
                    "--descriptor_set=" + path
                    for path in descriptor_sets or _DESCRIPTOR_SETS
                ),
                str(source),
                str(out),
            ],
            capture_output=True,
            check=False,
        )
        left = sorted(path.name for path in Path(directory).iterdir())
        assert left in (["input.txtpb"], ["input.txtpb", out.name]), left
        return _Compiled(
            result.returncode,
            out.read_bytes() if out.is_file() else None,
            result.stderr.decode(errors="backslashreplace"),
        )


def _bytes(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


# Texts where the two parsers could part, each the compiler holds to
# Python's verdict and bytes: what both take and what both refuse.
_EDGES = [
    # Duplicates: a singular field twice (twice where the first is the
    # default of a field without presence is a refusal of the compiler's
    # own), a message twice, two members of a oneof.
    "int32_field: 1 int32_field: 2",
    "int32_field: 2 int32_field: 0",
    "optional_double: 0 optional_double: 1",
    "child {} child {}",
    "chosen_double: 1 chosen_string: 'a'",
    "chosen_string: 'a' chosen_string: 'b'",
    "imported { fields { key: 'a' value { null_value: NULL_VALUE } } }",
    # Repeated keys of a map: the last's value.
    "string_ints { key: 'a' value: 1 } string_ints { key: 'a' value: 2 }",
    "int_messages { key: 1 value { int32_field: 1 } }"
    " int_messages { key: 1 value { int64_field: 2 } }",
    # Unknown and reserved names, field numbers, unknown enum values: an
    # open enum's number is taken, a name that it hasn't is refused.
    "unknown: 1",
    "retired: 1",
    "nested { retired_in_nested: 'x' }",
    "1: 2",
    "kind: TWO",
    "kind: 7",
    "kind: -7",
    "kind: THREE",
    "kinds: [ONE, 9]",
    "deprecated_field: 3",
    # UTF-8: a string's value must be UTF-8, a byte string's needn't.
    "string_field: '\\xff'",
    "string_field: '\\303\\251'",
    "string_field: 'é'",
    "string_field: '\\u00e9'",
    "string_field: '\\U0001F600'",
    "string_field: '\\ud800'",
    "strings: ['a', '\\377']",
    "bool_strings { key: true value: '\\377' }",
    "chosen_message { nested { name: '\\377' } }",
    "bytes_field: '\\xff\\0'",
    # Numbers' spellings.
    "double_field: inf",
    "double_field: -inf",
    "double_field: Infinity",
    "double_field: -Infinity",
    "double_field: nan",
    "double_field: -nan",
    "double_field: NaN",
    "double_field: -1e-400",
    "double_field: 1.5f",
    "double_field: 1.5F",
    "double_field: -0",
    "double_field: -0.0",
    "double_field: .5",
    "double_field: 5.",
    "double_field: 1",
    "double_field: 0x10",
    "double_field: 9223372036854775808",
    "double_field: 18446744073709551616",
    "float_field: 3.4028235e38",
    "float_field: 1e-46",
    "float_field: 0.1",
    "int32_field: 0x7fffffff",
    "int32_field: -0x80000000",
    "int32_field: 2147483648",
    "int32_field: 017",
    "int32_field: 08",
    "int32_field: 1.0",
    "int32_field: -0",
    "uint32_field: -1",
    "uint64_field: 18446744073709551615",
    "uint64_field: 18446744073709551616",
    "int64_field: -9223372036854775808",
    "sint64_field: -9223372036854775808",
    "bool_field: t",
    "bool_field: True",
    "bool_field: 1",
    "bool_field: 2",
    "bool_field: yes",
    # Syntax: separators, angle brackets, lists, colons, concatenation,
    # comments, line ends.
    "int32_field: 1; int64_field: 2,",
    "child < int32_field: 1 >",
    "child: { int32_field: 1 }",
    "doubles: [1, 2.5] doubles: 3",
    "children: [{}, { int32_field: 1 }]",
    "doubles: []",
    "int32_field 1",
    "child: 1",
    "string_field: 'a' \"b\" 'c'",
    "string_field: 'a\nb'",
    "# a comment\nint32_field: 1  # another\n",
    "int32_field: 1\r\nint64_field: 2\r\n",
    "\ufeffint32_field: 1",
    "child {",
    "}",
    "",
    # What the parsers refuse loudly or take as it is: control characters
    # and a NUL outside a string, one within a string as it is, an
    # unterminated string, an unknown extension, text after the last
    # field, integers past 2^53 and a number below a double's range, which
    # round.
    "int32_field: \x01 1",
    "int32_field: 1\x00",
    "string_field: 'a\x01\tb'",
    "string_field: 'abc",
    "[tools.proto.binary_proto_test.unknown]: 1",
    "int32_field: 1 garbage",
    "int32_field: 1 }",
    "double_field: 9007199254740993",
    "int64_field: 9007199254740993",
    "double_field: 1e-400",
    # An Any by its fields, which is bytes.
    "any { type_url: 'type.example.com/a.B' value: '\\001\\377' }",
]

# The edition's texts where the parsers could part: required fields missing
# or at their defaults, explicit and implicit fields at their defaults, a
# closed enum's unknown number, delimited messages.
_EDITIONS_EDGES = [
    "",
    "required_double: 0",
    "required_double: 0 required_int: 0",
    "required_double: 1 required_int: 2 explicit_double: 0 explicit_int: 0"
    " explicit_bool: false explicit_string: '' explicit_float: 0"
    " explicit_bytes: ''",
    "required_double: 1 required_int: 2 implicit_int: 0",
    "required_double: 1 required_int: 2 implicit_int: 3",
    "required_double: 1 required_int: 2 open: 7",
    "required_double: 1 required_int: 2 closed: CLOSED_TWO",
    "required_double: 1 required_int: 2 closed: 2",
    "required_double: 1 required_int: 2 closed: 7",
    "required_double: 1 required_int: 2 closeds: [CLOSED_ONE, 7]",
    "required_double: 1 required_int: 2 doubles: [1, 0, -0.0] sint64s: [-1]",
    "required_double: 1 required_int: 2 group { value: 0 inner {} }",
    "required_double: 1 required_int: 2 groups { name: 'a' } groups {}",
    "required_double: 1 required_int: 2 Part { value: 1 }",
    "required_double: 1 required_int: 2 required_int: 3",
    "required_double: 1 required_int: 2 part {} part {}",
]


# A FileDescriptorSet's class. (descriptor_pb2 has no stubs, so the class
# comes from its descriptor, as in ledare/descriptor_set.py.)
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def _with_any(type_url: str, value: bytes) -> _Proto3:
    """A Proto3 whose Any holds `value` of `type_url`."""
    message = _Proto3()
    message.any.type_url = type_url
    message.any.value = value
    return message


def _extended(value: float) -> _Editions:
    """An Editions of its required fields, its extension `value`."""
    message = _Editions(required_double=1, required_int=1)
    message.Extensions[binary_proto_test_editions_pb2.extended_float] = value
    return message


_PROTO3_URL = "type.googleapis.com/tools.proto.binary_proto_test.Proto3"

# The compiler's refusals of its own, where protobuf's C++ parser alone
# would write something other than what the text plainly says, or drop part
# of it, without an error: each text, the message's kind, the diagnostic,
# and what Python's compiler wrote of it (None for a refusal).
_REFUSALS: list[tuple[bytes, type[Message], str, bytes | None]] = [
    # A carriage return alone: the comment would swallow the next field.
    (
        b"string_field: 'a'\n# a comment\rint32_field: 5\n",
        _Proto3,
        "2:12: A carriage return without a line feed.",
        _bytes(_Proto3(string_field="a", int32_field=5)),
    ),
    (
        b"int32_field: 5\r",
        _Proto3,
        "1:15: A carriage return without a line feed.",
        _bytes(_Proto3(int32_field=5)),
    ),
    (
        b"string_field: 'a\rb'",
        _Proto3,
        "1:17: A carriage return without a line feed.",
        None,
    ),
    # Escapes that the parser wraps, writes as their text, or encodes as
    # bytes that aren't UTF-8.
    (
        b"bytes_field: '\\400'",
        _Proto3,
        "1:15: The escape \\400 is above \\377, the largest byte.",
        None,
    ),
    (
        b"bytes_field: '\\U00110000'",
        _Proto3,
        "1:15: The escape \\U00110000 is beyond U+10FFFF, the last code point.",
        None,
    ),
    (
        b"bytes_field: 'a\\ud800'",
        _Proto3,
        "1:16: The escape \\ud800 is a surrogate without its pair.",
        None,
    ),
    (
        b"bytes_field: '\\udc00'",
        _Proto3,
        "1:15: The escape \\udc00 is a surrogate without its pair.",
        None,
    ),
    # Numbers that the parser writes as infinity.
    (
        b"double_field: 1e400",
        _Proto3,
        "1:15: The number 1e400 is beyond the range of a double.",
        _bytes(_Proto3(double_field=math.inf)),
    ),
    (
        b"doubles: [1, -1e400]",
        _Proto3,
        "1:15: The number 1e400 is beyond the range of a double.",
        _bytes(_Proto3(doubles=[1, -math.inf])),
    ),
    (
        b"float_field: 1e39",
        _Proto3,
        '1:14: The value of float field "float_field" is beyond a float\'s range.',
        _bytes(_Proto3(float_field=math.inf)),
    ),
    (
        b"float_field: 3.4028236e38",
        _Proto3,
        '1:14: The value of float field "float_field" is beyond a float\'s range.',
        _bytes(_Proto3(float_field=math.inf)),
    ),
    (
        b"sint_floats { key: 1 value: -1e39 }",
        _Proto3,
        '1:30: The value of float field "value" is beyond a float\'s range.',
        _bytes(_Proto3(sint_floats={1: -math.inf})),
    ),
    # The place is the value's own: in a list, in the second of two lists,
    # in a message of a repeated field, in a map's second entry.
    (
        b"floats: [0.1,\n  1e39]\nfloats: [2, 3]",
        _Proto3,
        '2:3: The value of float field "floats" is beyond a float\'s range.',
        _bytes(_Proto3(floats=[0.1, math.inf, 2, 3])),
    ),
    (
        b"floats: [] floats: [1e39]",
        _Proto3,
        '1:21: The value of float field "floats" is beyond a float\'s range.',
        _bytes(_Proto3(floats=[math.inf])),
    ),
    (
        b"floats: [1]\nfloats: [2, -1e39]",
        _Proto3,
        '2:14: The value of float field "floats" is beyond a float\'s range.',
        _bytes(_Proto3(floats=[1, 2, -math.inf])),
    ),
    (
        b"children {}\nchildren { floats: [1, 1e39] }",
        _Proto3,
        '2:24: The value of float field "floats" is beyond a float\'s range.',
        _bytes(_Proto3(children=[_Proto3(), _Proto3(floats=[1, math.inf])])),
    ),
    (
        b"sint_floats { key: 1 value: 1 }\nsint_floats { key: 2 value: 1e39 }",
        _Proto3,
        '2:29: The value of float field "value" is beyond a float\'s range.',
        _in_key_order(_bytes(_Proto3(sint_floats={1: 1, 2: math.inf})), _DESCRIPTOR),
    ),
    # A singular field given twice, the first at a field's default that has
    # no presence, which the parser takes, keeping the last.
    (
        b"int32_field: 0\nint32_field: 2",
        _Proto3,
        '2:1: Non-repeated field "int32_field" is specified multiple times.',
        _bytes(_Proto3(int32_field=2)),
    ),
    (
        b"child { string_field: '' string_field: 'a' }",
        _Proto3,
        '1:26: Non-repeated field "string_field" is specified multiple times.',
        _bytes(_Proto3(child=_Proto3(string_field="a"))),
    ),
    (
        b"string_ints { key: '' key: 'a' value: 1 }",
        _Proto3,
        '1:23: Non-repeated field "key" is specified multiple times.',
        _bytes(_Proto3(string_ints={"a": 1})),
    ),
    (
        b"required_double: 1 required_int: 1 implicit_int: 0 implicit_int: 4",
        _Editions,
        '1:52: Non-repeated field "implicit_int" is specified multiple times.',
        _bytes(_Editions(required_double=1, required_int=1, implicit_int=4)),
    ),
    # An extension and an expanded Any, which no compiled message has and
    # whose insides the checks after the parse don't reach.
    (
        b"required_double: 1 required_int: 1\n"
        b"[tools.proto.binary_proto_test.extended_float]: 1e39",
        _Editions,
        "2:1: The build's compiler takes no extension, as"
        " [tools.proto.binary_proto_test.extended_float]: no compiled message"
        " has one, and its checks don't reach inside one.",
        _bytes(_extended(math.inf)),
    ),
    (
        b"any { [" + _PROTO3_URL.encode() + b"] { int32_field: 0 int32_field: 5 } }",
        _Proto3,
        "1:7: The build's compiler takes no Any in its expanded form: no"
        " compiled message has one, and its checks don't reach inside one."
        " Give its type_url and value.",
        _bytes(_with_any(_PROTO3_URL, _bytes(_Proto3(int32_field=5)))),
    ),
    (
        b"child { any { [" + _PROTO3_URL.encode() + b"] { float_field: 1e39 } } }",
        _Proto3,
        "1:15: The build's compiler takes no Any in its expanded form: no"
        " compiled message has one, and its checks don't reach inside one."
        " Give its type_url and value.",
        _bytes(
            _Proto3(child=_with_any(_PROTO3_URL, _bytes(_Proto3(float_field=math.inf))))
        ),
    ),
    (
        b'any { type_url: "" [' + _PROTO3_URL.encode() + b"] { float_field: 1e39 } }",
        _Proto3,
        "1:20: The build's compiler takes no Any in its expanded form: no"
        " compiled message has one, and its checks don't reach inside one."
        " Give its type_url and value.",
        _bytes(_with_any(_PROTO3_URL, _bytes(_Proto3(float_field=math.inf)))),
    ),
]

# Where the compiler, which protobuf's C++ parser defines, parts from
# Python's, whose compiler it replaced: each text, the message's kind, what
# the compiler writes and what Python's wrote (None for a refusal). The
# text-format specification (protobuf.dev, "Text Format Language
# Specification") allows a bool's value to be any unsigned integer spelling
# of 0 or 1, whitespace and comments between a minus and its number, and
# `\?`; it has no leading plus. Its surrogates' escapes are C++'s alone.
_DIFFERENCES: list[tuple[bytes, type[Message], bytes | None, bytes | None]] = [
    (b"bool_field: 0x1", _Proto3, _bytes(_Proto3(bool_field=True)), None),
    (b"bool_field: 01", _Proto3, _bytes(_Proto3(bool_field=True)), None),
    (b"bool_field: 00", _Proto3, b"", None),
    (b"double_field: - 1e-14", _Proto3, _bytes(_Proto3(double_field=-1e-14)), None),
    (
        b"double_field: - # a comment\n 1",
        _Proto3,
        _bytes(_Proto3(double_field=-1)),
        None,
    ),
    (b"double_field: +1e-14", _Proto3, None, _bytes(_Proto3(double_field=1e-14))),
    (
        b"string_field: 'a\\?b'",
        _Proto3,
        _bytes(_Proto3(string_field="a?b")),
        _bytes(_Proto3(string_field="a\\?b")),
    ),
    (
        b"string_field: '\\ud83d\\ude00'",
        _Proto3,
        _bytes(_Proto3(string_field="\U0001f600")),
        None,
    ),
    (
        b"string_field: '\\U0000d83d\\ude00'",
        _Proto3,
        _bytes(_Proto3(string_field="\U0001f600")),
        None,
    ),
]


class BinaryProtoTest(unittest.TestCase):
    def _hold(self, data: bytes, what: str, kind: type[Message] = _Proto3) -> bool:
        """That the compiler takes `data`, a message of `kind`, as Python's
        does, writing its bytes, or refuses it as Python's does, in the
        diagnostics' form; whether they took it."""
        expected = _python(data, kind)
        declared = kind.DESCRIPTOR
        assert declared is not None
        found = _compile(data, declared.full_name)
        if expected is None:
            self.assertEqual(found.returncode, 1, f"{what} {data!r}: {found.stderr}")
            self.assertIsNone(found.out, what)
            self.assertRegex(found.stderr, r"^example/input\.txtpb(:\d+:\d+)?: ", what)
            return False
        self.assertEqual(found.returncode, 0, f"{what} {data!r}: {found.stderr}")
        self.assertEqual(found.out, expected, f"{what} {data!r}")
        return True

    def test_random_messages(self) -> None:
        rng = random.Random(1)
        for index in range(_COUNT):
            message = _Proto3()
            _fill(rng, message, depth=2)
            text = text_format.MessageToString(
                message,
                as_utf8=rng.random() < 0.5,
                as_one_line=rng.random() < 0.3,
                use_short_repeated_primitives=rng.random() < 0.3,
                use_index_order=rng.random() < 0.3,
            )
            self._hold(text.encode(), f"message {index}")

    def test_random_editions(self) -> None:
        rng = random.Random(2)
        taken = 0
        for index in range(_COUNT // 5):
            message = _Editions()
            _fill(rng, message, depth=2)
            # Without its required fields Python's parser refuses a text,
            # as the compiler does (test_editions_edges): most are whole.
            if rng.random() < 0.9:
                if not message.HasField("required_double"):
                    message.required_double = _double(rng)
                if not message.HasField("required_int"):
                    message.required_int = _integer(rng, 32, True)
            text = text_format.MessageToString(
                message,
                as_utf8=rng.random() < 0.5,
                as_one_line=rng.random() < 0.3,
                use_short_repeated_primitives=rng.random() < 0.3,
                use_index_order=rng.random() < 0.3,
            )
            taken += self._hold(text.encode(), f"edition's message {index}", _Editions)
        self.assertGreater(taken, _COUNT // 10)

    def test_edges(self) -> None:
        for text in _EDGES:
            self._hold(text.encode(), "edge")

    def test_editions_edges(self) -> None:
        for text in _EDITIONS_EDGES:
            self._hold(text.encode(), "edition's edge", _Editions)

    def test_refusals(self) -> None:
        for data, kind, diagnostic, python in _REFUSALS:
            declared = kind.DESCRIPTOR
            assert declared is not None
            found = _compile(data, declared.full_name)
            self.assertEqual(found.returncode, 1, data)
            self.assertIsNone(found.out, data)
            self.assertEqual(found.stderr, f"{_SOURCE}:{diagnostic}\n", data)
            self.assertEqual(_python(data, kind), python, data)

    def test_differences(self) -> None:
        for data, kind, compiled, python in _DIFFERENCES:
            declared = kind.DESCRIPTOR
            assert declared is not None
            found = _compile(data, declared.full_name)
            self.assertEqual(found.out, compiled, f"{data!r}: {found.stderr}")
            if compiled is None:
                self.assertEqual(found.returncode, 1, data)
                self.assertRegex(found.stderr, r"^example/input\.txtpb:\d+:\d+: ")
            self.assertEqual(_python(data, kind), python, data)

    def test_many_values_take_no_long_search(self) -> None:
        # A value's place is sought only for one that is refused: a long
        # file of valid floats compiles in a moment (a search for every
        # value read the tokens from their start each time).
        data = b"floats: 1.5\n" * 200_000
        began = time.monotonic()
        found = _compile(data)
        self.assertEqual(found.returncode, 0, found.stderr)
        self.assertEqual(found.out, _bytes(_Proto3(floats=[1.5] * 200_000)))
        self.assertLess(time.monotonic() - began, 30)

    def test_line_ends_crlf_as_lf(self) -> None:
        text = "# A comment\nint32_field: 1\nchild {\n  string_field: 'a'\n}\n"
        crlf = _compile(text.replace("\n", "\r\n").encode())
        self.assertEqual(crlf.returncode, 0, crlf.stderr)
        self.assertEqual(crlf.out, _compile(text.encode()).out)

    def test_missing_required_fields(self) -> None:
        found = _compile(b"part {}", "tools.proto.binary_proto_test.Editions")
        self.assertEqual(found.returncode, 1)
        self.assertEqual(
            found.stderr,
            f"{_SOURCE}: Message missing required fields: required_double,"
            " required_int\n",
        )

    def test_allow_partial_accepts_missing_required_fields_and_keeps_refusals(
        self,
    ) -> None:
        partial = _compile(
            b"part {}\nexplicit_int: 0\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
        )
        self.assertEqual(partial.returncode, 0, partial.stderr)
        assert partial.out is not None
        decoded = _Editions()
        decoded.ParseFromString(partial.out)
        self.assertTrue(decoded.HasField("part"))
        self.assertTrue(decoded.HasField("explicit_int"))
        self.assertEqual(decoded.explicit_int, 0)
        self.assertFalse(decoded.HasField("required_double"))
        self.assertFalse(decoded.HasField("required_int"))
        expected = _Editions(explicit_int=0)
        expected.part.SetInParent()
        self.assertEqual(
            partial.out,
            expected.SerializePartialToString(deterministic=True),
        )

        # Comments and field order still produce identical bytes in partial mode.
        reordered = _compile(
            b"# comment\nexplicit_int: 0\n# another\npart {}\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
        )
        self.assertEqual(reordered.returncode, 0, reordered.stderr)
        self.assertEqual(reordered.out, partial.out)

        # Strict refusals (unknown fields, duplicate fields) still apply.
        unknown = _compile(
            b"unknown_field: 1\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
        )
        self.assertEqual(unknown.returncode, 1)
        self.assertIn('has no field named "unknown_field"', unknown.stderr)

    def test_allow_extensions_accepts_and_checks_extensions(self) -> None:
        # Valid scalar, repeated, and nested message extensions compile identically
        # to Python's deterministic output, including in partial overlay mode.
        text = (
            b"[tools.proto.binary_proto_test.extended_float]: 1.5\n"
            b"[tools.proto.binary_proto_test.extended_floats]: [2.0, -3.5]\n"
            b"[tools.proto.binary_proto_test.extended_string]: 'ok'\n"
            b"[tools.proto.binary_proto_test.extended_proto3] {\n"
            b"  int32_field: 7\n"
            b"  string_ints { key: 'b' value: 2 }\n"
            b"  string_ints { key: 'a' value: 1 }\n"
            b"}\n"
        )
        compiled = _compile(
            text,
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
            allow_extensions=True,
        )
        self.assertEqual(compiled.returncode, 0, compiled.stderr)
        assert compiled.out is not None
        decoded = _Editions()
        decoded.ParseFromString(compiled.out)
        self.assertEqual(
            decoded.Extensions[binary_proto_test_editions_pb2.extended_float], 1.5
        )
        self.assertEqual(
            list(decoded.Extensions[binary_proto_test_editions_pb2.extended_floats]),
            [2.0, -3.5],
        )
        self.assertEqual(
            decoded.Extensions[binary_proto_test_editions_pb2.extended_string], "ok"
        )
        nested = decoded.Extensions[binary_proto_test_editions_pb2.extended_proto3]
        self.assertEqual(nested.int32_field, 7)
        self.assertEqual(dict(nested.string_ints), {"a": 1, "b": 2})

        # Float overflow inside a scalar extension points to the value.
        overflow = _compile(
            b"required_double: 1 required_int: 1\n"
            b"[tools.proto.binary_proto_test.extended_float]: 1e39\n",
            "tools.proto.binary_proto_test.Editions",
            allow_extensions=True,
        )
        self.assertEqual(overflow.returncode, 1)
        self.assertEqual(
            overflow.stderr,
            f"{_SOURCE}:2:49: The value of float field "
            '"[tools.proto.binary_proto_test.extended_float]" '
            "is beyond a float's range.\n",
        )

        # Float overflow inside a repeated extension list points to the bad item.
        list_overflow = _compile(
            b"[tools.proto.binary_proto_test.extended_floats]: [1.0, 1e39]\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
            allow_extensions=True,
        )
        self.assertEqual(list_overflow.returncode, 1)
        self.assertEqual(
            list_overflow.stderr,
            f"{_SOURCE}:1:56: The value of float field "
            '"[tools.proto.binary_proto_test.extended_floats]" '
            "is beyond a float's range.\n",
        )

        # Invalid UTF-8 inside a string extension is still refused.
        bad_utf8 = _compile(
            b"[tools.proto.binary_proto_test.extended_string]: '\\377'\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
            allow_extensions=True,
        )
        self.assertEqual(bad_utf8.returncode, 1)
        self.assertEqual(
            bad_utf8.stderr,
            f"{_SOURCE}:1:1: String field "
            '"[tools.proto.binary_proto_test.extended_string]" '
            "holds invalid UTF-8.\n",
        )

        # Duplicate implicit-presence singular field inside an extension message is refused.
        dup_nested = _compile(
            b"[tools.proto.binary_proto_test.extended_proto3] {\n"
            b"  int32_field: 0\n"
            b"  int32_field: 2\n"
            b"}\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
            allow_extensions=True,
        )
        self.assertEqual(dup_nested.returncode, 1)
        self.assertEqual(
            dup_nested.stderr,
            f'{_SOURCE}:3:3: Non-repeated field "int32_field" '
            "is specified multiple times.\n",
        )

        # Expanded Any inside a message extension is still refused.
        any_in_ext = _compile(
            b"[tools.proto.binary_proto_test.extended_proto3] {\n"
            b"  any { [" + _PROTO3_URL.encode() + b"] { int32_field: 1 } }\n"
            b"}\n",
            "tools.proto.binary_proto_test.Editions",
            allow_partial=True,
            allow_extensions=True,
        )
        self.assertEqual(any_in_ext.returncode, 1)
        self.assertIn("takes no Any in its expanded form", any_in_ext.stderr)

    def test_messageset_schema_and_extensions(self) -> None:
        # An ordinary message in a file containing a MessageSet with
        # `extensions 4 to max` compiles cleanly even in default mode.
        sibling = _compile(
            b"value: 42\n",
            "tools.proto.binary_proto_test.MessageSetSibling",
        )
        self.assertEqual(sibling.returncode, 0, sibling.stderr)
        assert sibling.out is not None
        self.assertEqual(
            binary_proto_test_messageset_pb2.MessageSetSibling.FromString(
                sibling.out
            ).value,
            42,
        )

        # Setting a MessageSet extension is still refused in default mode.
        default_refused = _compile(
            b"[tools.proto.binary_proto_test.MessageSetItem] { float_field: 1.5 }\n",
            "tools.proto.binary_proto_test.MessageSetHolder",
        )
        self.assertEqual(default_refused.returncode, 1)
        self.assertIn("takes no extension", default_refused.stderr)

        # Under `--allow_extensions`, MessageSet type-name spelling compiles
        # cleanly (including extension numbers > 2^29 - 1 and nested maps).
        compiled = _compile(
            b"[tools.proto.binary_proto_test.MessageSetItem] {\n"
            b"  float_field: 1.5\n"
            b"  string_field: 'ok'\n"
            b"  proto3_field {\n"
            b"    int32_field: 9\n"
            b"    string_ints { key: 'b' value: 2 }\n"
            b"    string_ints { key: 'a' value: 1 }\n"
            b"  }\n"
            b"}\n",
            "tools.proto.binary_proto_test.MessageSetHolder",
            allow_extensions=True,
        )
        self.assertEqual(compiled.returncode, 0, compiled.stderr)
        assert compiled.out is not None
        holder = binary_proto_test_messageset_pb2.MessageSetHolder.FromString(
            compiled.out
        )
        item = holder.Extensions[
            binary_proto_test_messageset_pb2.MessageSetItem.message_set_extension
        ]
        self.assertEqual(item.float_field, 1.5)
        self.assertEqual(item.string_field, "ok")
        self.assertEqual(item.proto3_field.int32_field, 9)
        self.assertEqual(dict(item.proto3_field.string_ints), {"a": 1, "b": 2})

        # Nested MessageSet extension compiles cleanly under `--allow_extensions`.
        nested_ms = _compile(
            b"[tools.proto.binary_proto_test.NestedMessageSetItem] { float_field: 2.5 }\n",
            "tools.proto.binary_proto_test.NestedMessageSetContainer.InnerSet",
            allow_extensions=True,
        )
        self.assertEqual(nested_ms.returncode, 0, nested_ms.stderr)
        assert nested_ms.out is not None
        inner = binary_proto_test_messageset_pb2.NestedMessageSetContainer.InnerSet.FromString(
            nested_ms.out
        )
        self.assertEqual(
            inner.Extensions[
                binary_proto_test_messageset_pb2.NestedMessageSetItem.message_set_extension
            ].float_field,
            2.5,
        )

        # Float overflow inside a MessageSet extension is refused with exact line:col.
        ms_overflow = _compile(
            b"[tools.proto.binary_proto_test.MessageSetItem] {\n"
            b"  float_field: 1e39\n"
            b"}\n",
            "tools.proto.binary_proto_test.MessageSetHolder",
            allow_extensions=True,
        )
        self.assertEqual(ms_overflow.returncode, 1)
        self.assertEqual(
            ms_overflow.stderr,
            f'{_SOURCE}:2:16: The value of float field "float_field" '
            "is beyond a float's range.\n",
        )

        # Duplicate implicit-presence field inside a MessageSet extension is refused.
        ms_dup = _compile(
            b"[tools.proto.binary_proto_test.MessageSetItem] {\n"
            b"  proto3_field { int32_field: 0 int32_field: 2 }\n"
            b"}\n",
            "tools.proto.binary_proto_test.MessageSetHolder",
            allow_extensions=True,
        )
        self.assertEqual(ms_dup.returncode, 1)
        self.assertEqual(
            ms_dup.stderr,
            f'{_SOURCE}:2:33: Non-repeated field "int32_field" '
            "is specified multiple times.\n",
        )

        # Invalid UTF-8 and expanded Any inside a MessageSet extension are refused.
        ms_utf8 = _compile(
            b"[tools.proto.binary_proto_test.MessageSetItem] {\n"
            b"  string_field: '\\377'\n"
            b"}\n",
            "tools.proto.binary_proto_test.MessageSetHolder",
            allow_extensions=True,
        )
        self.assertEqual(ms_utf8.returncode, 1)
        self.assertEqual(
            ms_utf8.stderr,
            f'{_SOURCE}:2:3: String field "string_field" holds invalid UTF-8.\n',
        )

        ms_any = _compile(
            b"[tools.proto.binary_proto_test.MessageSetItem] {\n"
            b"  proto3_field { any { ["
            + _PROTO3_URL.encode()
            + b"] { int32_field: 1 } } }\n"
            b"}\n",
            "tools.proto.binary_proto_test.MessageSetHolder",
            allow_extensions=True,
        )
        self.assertEqual(ms_any.returncode, 1)
        self.assertIn("takes no Any in its expanded form", ms_any.stderr)

    def test_descriptor_sets_that_differ(self) -> None:
        """A file that two descriptor sets define differently is refused;
        one that they define alike is taken once."""
        own = _DESCRIPTOR_SETS[0]
        found = _compile(b"int32_field: 1", descriptor_sets=[*_DESCRIPTOR_SETS, own])
        self.assertEqual(found.returncode, 0, found.stderr)
        changed = _FILE_SET.FromString(Path(own).read_bytes())
        changed.file[0].message_type[0].field[0].name = "renamed"
        with tempfile.TemporaryDirectory() as directory:
            other = Path(directory) / "other.binpb"
            other.write_bytes(changed.SerializeToString())
            found = _compile(
                b"int32_field: 1", descriptor_sets=[*_DESCRIPTOR_SETS, str(other)]
            )
        self.assertEqual(found.returncode, 1)
        self.assertIn(
            f"{other} defines {changed.file[0].name} differently from an earlier"
            " descriptor set",
            found.stderr,
        )

    def test_failed_write_leaves_nothing(self) -> None:
        found = _compile(b"int32_field: 1", out_name="missing/output.binpb")
        self.assertEqual(found.returncode, 1)
        self.assertIsNone(found.out)
        self.assertIn("binary_proto: can't write ", found.stderr)

    def test_failed_rename_leaves_nothing(self) -> None:
        """A directory at the output's path: the file beside it is written,
        its rename fails, and it is removed (`_compile` sees nothing left)."""
        found = _compile(b"int32_field: 1", out_is_directory=True)
        self.assertEqual(found.returncode, 1)
        self.assertIsNone(found.out)
        self.assertIn("binary_proto: can't write ", found.stderr)

    def test_files_not_utf8(self) -> None:
        for data in [
            b"# \xff\nint32_field: 1\n",
            b"string_field: '\xc3'\n",
            b"string_field: '\xed\xa0\x80'\n",
        ]:
            self._hold(data, "file")
        found = _compile(b"int32_field: 1\n# \xff\n")
        self.assertIn("example/input.txtpb:2:3: The file isn't UTF-8.", found.stderr)

    def test_comments_and_order_leave_the_bytes(self) -> None:
        first = "imported { fields { key: 'a' value { number_value: 1 } } }\n"
        second = "string_ints { key: 'b' value: 2 }\nint32_field: 3\n"
        original = _compile((first + second).encode())
        self.assertEqual(original.returncode, 0, original.stderr)
        reordered = _compile(
            ("# proto-message: Proto3\n" + second + "# Why.\n" + first).encode()
        )
        self.assertEqual(reordered.out, original.out)
        changed = _compile((first.replace("1", "4") + second).encode())
        self.assertNotEqual(changed.out, original.out)

    def test_parse_error(self) -> None:
        found = _compile(b"# A comment\nunknown: 1\n")
        self.assertEqual(found.returncode, 1)
        self.assertIsNone(found.out)
        self.assertRegex(
            found.stderr,
            r"^example/input\.txtpb:2:\d+: Message type "
            r'"tools\.proto\.binary_proto_test\.Proto3" has no field named '
            r'"unknown"\.\n$',
        )

    def test_reserved_name_error(self) -> None:
        found = _compile(b"int32_field: 1\nnested {\n  retired_in_nested: 'x'\n}\n")
        self.assertEqual(found.returncode, 1)
        self.assertIn("example/input.txtpb:3:", found.stderr)
        self.assertIn('has no field named "retired_in_nested"', found.stderr)

    def test_string_error_names_its_line(self) -> None:
        found = _compile(b"int32_field: 1\nchild {\n  string_field: '\\377'\n}\n")
        self.assertEqual(found.returncode, 1)
        self.assertEqual(
            found.stderr,
            'example/input.txtpb:3:3: String field "string_field" holds '
            "invalid UTF-8.\n",
        )

    def test_maps_in_their_keys_order(self) -> None:
        """Each map's entries sorted by their keys, whatever their order in
        the text, each key once with its last value: protobuf's C++ order,
        not Python's (`_in_key_order`)."""
        text = (
            "int_messages { key: 562416782 value {} }"
            " int_messages { key: -1 value {} }"
            " int_messages { key: 0 value { int32_field: 1 } }"
            " int_messages { key: 0 value { int64_field: 2 } }"
            " string_ints { key: 'ab' } string_ints { key: 'a' }"
            " string_ints { key: 'b' }"
        )
        found = _compile(text.encode())
        self.assertEqual(found.returncode, 0, found.stderr)
        assert found.out is not None
        written = _Proto3.FromString(found.out)
        self.assertEqual(
            written,
            text_format.Parse(text, _Proto3()),
        )
        order = _Proto3()
        for key in (-1, 0, 562416782):
            order.int_messages[key].SetInParent()
        order.int_messages[0].int64_field = 2
        for key in ("a", "ab", "b"):
            order.string_ints[key] = 0
        self.assertEqual(
            found.out, _in_key_order(order.SerializeToString(), _DESCRIPTOR)
        )
        self.assertEqual(_keys(found.out, "int_messages"), [-1, 0, 562416782])
        self.assertEqual(_keys(found.out, "string_ints"), ["a", "ab", "b"])

    def test_unknown_message(self) -> None:
        found = _compile(b"", message="tools.proto.binary_proto_test.Unknown")
        self.assertEqual(found.returncode, 1)
        self.assertIn("no message tools.proto.binary_proto_test.Unknown", found.stderr)

    def test_the_rules_output(self) -> None:
        source = Path(_runfile(os.environ["EXAMPLE_TXTPB"])).read_bytes()
        compiled = Path(_runfile(os.environ["EXAMPLE_BINPB"])).read_bytes()
        self.assertEqual(compiled, _python(source))
        self.assertTrue(_Proto3.FromString(compiled).imported.fields)


if __name__ == "__main__":
    unittest.main()
