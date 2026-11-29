# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit parity test's wire cases: packages that a textproto can't
state, whose encodings are written field by field, known fields and raw
bytes among them, so that both languages' decoders read what Python's
encoder never writes and their encoders write it again
(proposals/done/procedural_schematics.md, "The parity"): unknown fields among a
message's known ones; floats that a textproto writes as no bits, a NaN's
payload, a negative zero, the infinities and a subnormal; enum values that
name none of the enum's, in a packed field and in a scalar; repeated enums
written unpacked; a oneof's empty message and an empty singular message
that is present; fields out of order, a scalar and a message given twice,
and a oneof given twice; and unknown fields where the canonical form copies
a message and where it builds one anew.

Usage (the genrule `wire_cases` in ledare/circuit/parity/BUILD.bazel):

    wire_cases <case>.binpb ...

writes each case to its path, by the file's name, and fails on a name that
names no case, or where a case is left out. Python reads each, which a case
that it couldn't would fail here.
"""

from __future__ import annotations

import struct
import sys
from collections.abc import Callable, Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2

# The wire types.
_VARINT, _I64, _LEN, _I32 = 0, 1, 2, 5


def _varint(value: int) -> bytes:
    """`value` as a varint, a negative one in 64 bits' two's complement."""
    value &= (1 << 64) - 1
    written = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if not value:
            written.append(byte)
            return bytes(written)
        written.append(byte | 0x80)


def _key(number: int, wire: int) -> bytes:
    return _varint(number << 3 | wire)


def _int(number: int, value: int) -> bytes:
    """A varint field: an int, a bool or an enum's value."""
    return _key(number, _VARINT) + _varint(value)


def _message(number: int, *fields: bytes) -> bytes:
    """A length-delimited field of `fields`, a message's or a packed list's."""
    payload = b"".join(fields)
    return _key(number, _LEN) + _varint(len(payload)) + payload


def _string(number: int, text: str) -> bytes:
    return _message(number, text.encode())


def _double(number: int, bits: int) -> bytes:
    """A double field of the bits `bits`."""
    return _key(number, _I64) + bits.to_bytes(8, "little")


def _float(value: float) -> int:
    """The bits of the double `value`."""
    return int.from_bytes(struct.pack("<d", value), "little")


def _packed(number: int, *values: int) -> bytes:
    return _message(number, *(_varint(value) for value in values))


def _unknown(at: int) -> bytes:
    """Unknown fields of each wire type, of numbers that no message of
    circuit.proto has, by `at`."""
    base = 1000 + 10 * at
    return (
        _int(base, 7 + at)
        + _key(base + 1, _I64)
        + bytes(range(at, at + 8))
        + _message(base + 2, _int(1, at), b"\xff")
        + _key(base + 3, _I32)
        + bytes(range(at, at + 4))
        + _int(base + 4, -1)
    )


def _mosfet(polarity: int = circuit_pb2.NMOS) -> list[bytes]:
    """A MOSFET's fields, its nets, its cell and class, its polarity and
    its sizes, in order."""
    return [
        _string(1, "y"),
        _string(2, "a"),
        _string(3, "vss"),
        _string(4, "vss"),
        _string(5, "nfet"),
        _string(6, "core"),
        _int(7, polarity),
        _int(8, 420),
        _int(9, 150),
        _int(10, 1),
        _int(11, 1),
    ]


def unknown_fields() -> bytes:
    """Unknown fields among the known ones of a package, a module, a
    device, its MOSFET, an intent, a matched group, a mirror parasitics and
    its excluded pair."""
    netlist = _message(
        4,
        _string(1, "a"),
        _unknown(1),
        _string(1, "y"),
        _message(
            3,
            _unknown(2),
            _string(1, "M1"),
            _unknown(3),
            _message(10, *_mosfet()[:2], _unknown(4), *_mosfet()[2:], _unknown(5)),
            _unknown(6),
        ),
        _message(
            4,
            _unknown(7),
            _message(
                1,
                _string(1, "M1"),
                _unknown(8),
                _string(1, "M2"),
                _packed(3, 1, 2),
                _unknown(9),
            ),
        ),
        _message(
            4,
            _message(
                4,
                _int(1, 1),
                _unknown(10),
                _string(3, "a"),
                _message(4, _string(1, "a"), _unknown(11), _string(2, "y")),
                _unknown(12),
            ),
            _unknown(13),
        ),
        _unknown(14),
    )
    module = _message(
        1,
        _string(1, "cell"),
        _unknown(15),
        _int(2, circuit_pb2.Module.MANUFACTURABLE),
        _message(3, _string(1, "a"), _unknown(16), _int(2, 1)),
        _unknown(17),
        netlist,
        _unknown(18),
    )
    return _unknown(19) + module + _unknown(20) + _string(2, "cell") + _unknown(21)


def _testbench(*devices: bytes) -> bytes:
    """A package of a testbench module `tb` of `devices`."""
    return _message(
        1,
        _string(1, "tb"),
        _int(2, circuit_pb2.Module.TESTBENCH),
        _message(4, _string(1, "a"), _string(1, "b"), *devices),
    ) + _string(2, "tb")


def _ideal(name: str, number: int, *fields: bytes) -> bytes:
    """A device `name` of the ideal kind of field `number`, on a and b."""
    return _message(
        3, _string(1, name), _message(number, _string(1, "a"), _string(2, "b"), *fields)
    )


def _source(name: str, number: int, *value: bytes) -> bytes:
    """A source `name` of the field `number`, from a to b, of `value`."""
    return _message(
        3,
        _string(1, name),
        _message(number, _string(1, "a"), _string(2, "b"), _message(3, *value)),
    )


def floats() -> bytes:
    """Floats in ideal elements that a textproto writes as no bits: NaNs
    with payloads, quiet and signalling, negative zeros, the infinities,
    the least subnormal and the greatest."""
    return _testbench(
        _ideal("R1", 20, _double(3, 0x7FF8_0000_DEAD_BEEF)),
        _ideal("R2", 20, _double(3, 0xFFF0_0000_0000_0001)),
        _ideal("C1", 21, _double(3, _float(-0.0))),
        _ideal("L1", 22, _double(3, _float(float("inf")))),
        _message(
            3,
            _string(1, "E1"),
            _message(
                25, _string(1, "a"), _string(2, "b"), _double(5, _float(-float("inf")))
            ),
        ),
        _message(
            3,
            _string(1, "G1"),
            _message(26, _string(1, "a"), _string(2, "b"), _double(5, 1)),
        ),
        _source(
            "V1",
            23,
            _double(1, 0x7FF0_0000_0000_0001),
            _double(2, 0x000F_FFFF_FFFF_FFFF),
            _double(3, _float(-0.0)),
            _message(4, _double(1, _float(-0.0)), _double(7, 0x7FFF_FFFF_FFFF_FFFF)),
        ),
        _source(
            "I1",
            24,
            _message(
                6,
                _message(
                    1, _double(1, _float(-0.0)), _double(2, 0x7FF8_0000_0000_0042)
                ),
                _message(1, _double(1, 1), _double(2, _float(float("inf")))),
            ),
        ),
    )


def unknown_enums() -> bytes:
    """Enum values that name none of their enum's: in a packed field, a
    matched group's properties, positive and negative, and in scalars, a
    module's kind, a port's direction and role, and a MOSFET's polarity."""
    return _message(
        1,
        _string(1, "cell"),
        _int(2, 9),
        _message(3, _string(1, "a"), _int(2, 42), _int(3, -3), _int(4, 7)),
        _message(
            4,
            _string(1, "a"),
            _message(3, _string(1, "M1"), _message(10, *_mosfet(5))),
            _message(3, _string(1, "M2"), _message(10, *_mosfet(-2))),
            _message(
                4,
                _message(
                    1,
                    _string(1, "M1"),
                    _string(1, "M2"),
                    _packed(3, 1, 99, -1, 18),
                    _packed(4, 7, 2),
                ),
            ),
        ),
    ) + _string(2, "cell")


def unpacked_enums() -> bytes:
    """A matched group's properties written unpacked, one field each, and
    packed and unpacked in turn, which both decoders read into one list."""
    group = _message(
        1,
        _string(1, "M1"),
        _string(1, "M2"),
        _int(3, 1),
        _int(3, 9),
        _packed(3, 2, 3),
        _int(3, 4),
        _int(4, 1),
        _int(3, 99),
        _int(4, 2),
    )
    return _message(1, _string(1, "cell"), _message(4, _message(4, group))) + _string(
        2, "cell"
    )


def empty_messages() -> bytes:
    """A oneof's empty message, which is present, of a device, a module's
    body, an intent and a source's waveform; and an empty singular message
    that is present, a source's value."""
    return (
        _message(
            1,
            _string(1, "tb"),
            _int(2, circuit_pb2.Module.TESTBENCH),
            _message(
                4,
                _message(3, _string(1, "M1"), _message(10)),
                _message(3, _string(1, "R1"), _message(20)),
                _message(3, _string(1, "V1"), _message(23, _message(3))),
                _message(3, _string(1, "V2"), _message(23, _message(3, _message(4)))),
                _message(3, _string(1, "I1"), _message(24, _message(3, _message(6)))),
                _message(4, _message(2)),
                _message(4, _message(1)),
            ),
        )
        + _message(1, _string(1, "empty"), _message(4))
        + _message(1, _string(1, "spice"), _message(5))
        + _string(2, "tb")
    )


def merged() -> bytes:
    """Fields out of order, a scalar given twice, of which the last
    stands, a message given twice, which merge, and a oneof given twice, of
    which the last stands."""
    module = _message(
        1,
        _message(
            4,
            _message(
                3,
                _message(10, _string(1, "y"), _int(8, 420)),
                _string(1, "M0"),
                _message(10, _string(2, "a"), _int(8, 840)),
            ),
            _message(
                3,
                _string(1, "X1"),
                _message(10, _string(1, "y")),
                _message(11, _string(1, "a"), _string(2, "b")),
            ),
            _string(1, "y"),
            _string(1, "a"),
        ),
        _int(2, circuit_pb2.Module.MANUFACTURABLE),
        _string(1, "first"),
        _string(1, "cell"),
    )
    return _string(2, "top") + module + _string(2, "cell")


def canonical_unknown_fields() -> bytes:
    """Unknown fields where the canonical form copies a message, which
    keeps them, and where it builds one anew, which drops them
    (proposals/done/procedural_schematics.md, "Byte for byte"). Kept: in an
    instance and its connection, a symmetric pair and its intent, a
    sensitive net stated with them and without, which are two statements,
    a matched group of no property and its intent, and a mirror parasitics
    of a net that the module lacks, which is kept as stated, but not its
    intent; and in the netlist, the modules and the package, but for the
    package in a closure, which is built anew. Dropped: in the pieces of a
    matched group that it merges, and in a mirror parasitics that it
    unites."""
    netlist = _message(
        4,
        _string(1, "y"),
        _string(1, "a"),
        _message(
            2,
            _string(1, "X1"),
            _unknown(1),
            _string(2, "child"),
            _message(3, _string(1, "p"), _unknown(2), _string(2, "a")),
        ),
        _message(3, _string(1, "M2"), _message(10, *_mosfet())),
        _message(3, _string(1, "M1"), _message(10, *_mosfet())),
        _message(
            4, _message(2, _string(1, "M2"), _unknown(3), _string(2, "M1")), _unknown(4)
        ),
        _message(4, _message(5, _string(1, "a"))),
        _message(4, _message(5, _string(1, "a"), _unknown(5))),
        _message(4, _message(5, _string(1, "a"))),
        _message(
            4, _unknown(6), _message(1, _string(1, "M2"), _unknown(7), _string(1, "M1"))
        ),
        _message(
            4,
            _message(1, _string(1, "M2"), _string(1, "M1"), _packed(3, 3), _unknown(8)),
            _unknown(9),
        ),
        _message(
            4,
            _message(
                1, _string(1, "M1"), _string(1, "M2"), _packed(3, 1), _unknown(10)
            ),
            _unknown(11),
        ),
        _message(4, _message(4, _int(1, 1), _unknown(12)), _unknown(13)),
        _message(
            4, _unknown(14), _message(4, _int(2, 1), _string(3, "typo"), _unknown(15))
        ),
        _unknown(16),
    )
    cell = _message(
        1,
        _string(1, "cell"),
        _unknown(17),
        _int(2, circuit_pb2.Module.MANUFACTURABLE),
        netlist,
    )
    child = _message(
        1,
        _string(1, "child"),
        _int(2, circuit_pb2.Module.MANUFACTURABLE),
        _message(5, _string(1, "child"), _unknown(18)),
        _unknown(19),
    )
    return _unknown(20) + child + cell + _string(2, "cell")


# Each case by its file's name.
CASES: dict[str, Callable[[], bytes]] = {
    "unknown_fields": unknown_fields,
    "floats": floats,
    "unknown_enums": unknown_enums,
    "unpacked_enums": unpacked_enums,
    "empty_messages": empty_messages,
    "merged": merged,
    "canonical_unknown_fields": canonical_unknown_fields,
}


def main(argv: Sequence[str]) -> int:
    paths = [Path(arg) for arg in argv]
    names = {path.stem for path in paths}
    unknown = sorted(names - CASES.keys())
    missing = sorted(CASES.keys() - names)
    if unknown or missing:
        print(
            f"wire_cases: no case is named {unknown}; not written: {missing}",
            file=sys.stderr,
        )
        return 2
    for path in paths:
        data = CASES[path.stem]()
        package = circuit_pb2.Package()
        package.MergeFromString(data)
        path.write_bytes(data)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
