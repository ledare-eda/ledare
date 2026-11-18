"""Conversions between the unit messages of units.proto and plain numbers."""

from __future__ import annotations

from fractions import Fraction

from google.protobuf.message import Message

from ic.ledare import units_pb2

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
    is, but 37575 * 1e-9 is 3.7575000000000005e-05. A spec's limit on a
    length (`length_m`) and the layout's size that it measures
    (`Spec.layout_size`) are both converted here, so that a cell exactly
    as wide as its limit meets it."""
    return value / _NM_PER_M


def length_m(length: units_pb2.Length) -> float:
    """Returns `length` in meters, as `nm_to_m` converts its whole
    nanometers, as a spec compares it with the layout's size.

    Raises ValueError as `length_nm` does.
    """
    return nm_to_m(length_nm(length))


# The unit messages that hold one value, by type: the field that holds it,
# and its unit as a spec's report states it. A length, which holds whole
# nanometers or micrometers, is a quantity in meters (`length_m`); a ratio,
# an exact fraction of sizes, isn't one.
_QUANTITIES: dict[type[Message], tuple[str, str]] = {
    units_pb2.Voltage: ("volts", "V"),
    units_pb2.Current: ("amperes", "A"),
    units_pb2.Resistance: ("ohms", "ohm"),
    units_pb2.Capacitance: ("farads", "F"),
    units_pb2.Inductance: ("henries", "H"),
    units_pb2.Charge: ("coulombs", "C"),
    units_pb2.Frequency: ("hertz", "Hz"),
    units_pb2.Duration: ("seconds", "s"),
    units_pb2.Temperature: ("celsius", "degC"),
    units_pb2.Energy: ("joules", "J"),
    units_pb2.Area: ("square_meters", "m^2"),
    units_pb2.Angle: ("degrees", "deg"),
}


def quantity(message: Message) -> tuple[float, str]:
    """The value that a unit message holds, and its unit as a spec's
    report states it: `Voltage(volts=0.9)` is (0.9, "V"), and a length is
    in meters, as `length_m` converts it.

    Raises TypeError for a message that holds no one quantity, as a ratio
    or a block's own message, and ValueError as `length_m` does.
    """
    if isinstance(message, units_pb2.Length):
        return length_m(message), "m"
    found = _QUANTITIES.get(type(message))
    if found is None:
        raise TypeError(
            f"a {type(message).__name__} isn't a quantity: a unit message of "
            "ic/ledare/units.proto that holds one value is"
        )
    field, unit = found
    return getattr(message, field), unit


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
