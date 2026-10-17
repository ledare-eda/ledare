"""SI prefixes of the units of spec measurements, as reports print them."""

from __future__ import annotations

import re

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
