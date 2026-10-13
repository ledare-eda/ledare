"""Conversions between the unit messages of units.proto and plain numbers."""

from __future__ import annotations

from ic.ledare.proto import units_pb2

_NM_PER_UM = 1000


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
