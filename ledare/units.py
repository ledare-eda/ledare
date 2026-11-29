# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Conversions between the exact sizes of units.proto, `Length` and
`Ratio`, and plain numbers."""

from __future__ import annotations

from fractions import Fraction

from ledare import units_pb2

_NM_PER_UM = 1000
_NM_PER_M = 1e9


def nm(value: int) -> units_pb2.Length:
    """A length of `value` nanometers."""
    return units_pb2.Length(nm=value)


def um(value: float) -> units_pb2.Length:
    """A length of `value` micrometers, which must be whole nanometers."""
    length = units_pb2.Length(um=value)
    length_nm(length)
    return length


def length_nm(length: units_pb2.Length) -> int:
    """Returns `length` in integer nanometers.

    Raises ValueError if the length is unset or not a whole number of
    nanometers.
    """
    which = length.WhichOneof("value")
    if which == "nm":
        return length.nm
    if which == "um":
        scaled = length.um * _NM_PER_UM
        rounded = round(scaled)
        if abs(scaled - rounded) > 1e-6:
            raise ValueError(f"{length.um} um is not a whole number of nanometers")
        return rounded
    raise ValueError("length is unset")


def nm_to_m(value: int) -> float:
    """`value` nanometers in meters: the double nearest to them, which
    dividing by 1e9 gives, as 1e9 is exact. Multiplying by 1e-9, which
    isn't, may not: 37575 nm is 37.575e-6 here, as its literal in meters
    is, but 37575 * 1e-9 is 3.7575000000000005e-05. The layout's size that
    a spec reads (`layout().area`, ledare/spec/dut's `layout_size`) is
    converted here, so that a cell exactly as wide as a limit of 37.575 um
    meets it."""
    return value / _NM_PER_M


def fraction(ratio: units_pb2.Ratio) -> Fraction:
    """Returns `ratio` as an exact fraction.

    Raises ValueError if its denominator isn't positive, as an unset one
    isn't.
    """
    if ratio.denominator <= 0:
        raise ValueError(
            f"a ratio's denominator is positive, got {ratio.numerator}/"
            f"{ratio.denominator}"
        )
    return Fraction(ratio.numerator, ratio.denominator)
