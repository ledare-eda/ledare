"""SI prefixes of the units of spec measurements, as reports print them: of
a quantity, the library's choice (`quantity_text`); of a number with the
unit that its spec stated, the tables' own, on the units that take one
(`power`, `unprefixed`)."""

from __future__ import annotations

import re

from ic.ledare.quantity import quantity

# A unit's first symbol and its power, e.g. "m^2" or the "V^2" of "V^2/Hz".
_FIRST_SYMBOL_POWER = re.compile(r"[A-Za-z]+\^(\d+)")


def power(unit: str) -> int:
    """The power that a prefix of `unit` is raised to: the power of the
    unit's first symbol, as a prefix belongs to the symbol after it and that
    symbol's power applies to both (1 µm^2 is 1e-12 m^2). So 2 for m^2 and
    V^2/Hz, and 1 for A/V^2, whose prefix is the ampere's, and for units
    without a power."""
    match = _FIRST_SYMBOL_POWER.match(unit)
    return int(match.group(1)) if match else 1


def unprefixed(value: float, unit: str) -> tuple[float, str] | None:
    """`value` in `unit` written in the unit that a table prefixes to suit
    it, the unit without its leading symbol's prefix (`quantity.unprefixed`),
    as (value, unit): (5e-4, "V") of 0.5 mV. None where the table writes it
    as recorded: of a unit that takes no prefix there, as dBm, dB, V/V and
    LSB, so that 0.5 dBm isn't 500 mdBm (proposals/units.md, "What stays
    out"), and of a unit that the registry doesn't read. A unit without a
    prefix, as "V", "m^2" or "s", keeps its value as it is."""
    try:
        base = quantity.unprefixed(unit)
    except quantity.QuantityError:
        return None
    if base is None:
        return None
    return (value if base == unit else quantity.convert(value, unit, base)), base


def quantity_text(value: float, unit: str, digits: int, space: str = " ") -> str:
    """A quantity's figure as a table writes it: with the prefix that the
    library chooses for its unit (`quantity.with_prefix`), or as recorded
    where none applies, to `digits` significant digits, but its digits
    before the point, as of 12345 um^2, with `space` before its unit:
    "500 uV" of 0.5 mV, "0.5 dBm" of 0.5 dBm, "0.002 m^(1/2)" as it is."""
    shown, written = quantity.with_prefix(value, unit)
    text = f"{shown:.0f}" if 10**digits <= abs(shown) < 1e15 else f"{shown:.{digits}g}"
    return joined(text, written, space)


def joined(text: str, unit: str, space: str = " ") -> str:
    """A figure's `text` and its `unit` as reports and tables join them: no
    unit where it has none or is a number's, "1", as "0.025" of 0.025 in 1;
    a space before a unit that starts with a digit, as "0.5 1/K", which
    "0.51/K" would misread; else `space`, " " or "" as the table writes
    them."""
    if unit in ("", "1"):
        return text
    return f"{text}{' ' if unit[0].isdigit() else space}{unit}"
