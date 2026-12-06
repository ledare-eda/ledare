# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A value of a module's body of cards (circuit.proto's `Cards`), as its
readers read it (ledare/circuit/cards.rs's `number`, which it agrees with).

A value, of a resistor's or a capacitor's card or of a device's parameter,
is a number as the extraction wrote it: at most 21 digits, with one "."
between two of them or none, then perhaps an exponent, "e", a sign and one
or two digits, then perhaps a scale's suffix, "f", "p", "n", "u" or "m", all
in lower case, as Magic's ext2spice chooses it by the value's magnitude
(`esSIvalue`). Ledare reads it as Python reads its digits and exponent,
times its suffix's scale, which is ngspice's reading of an X card's
parameter, to the bit, and within 2e-15 of its reading of a card's value
(ledare/sim/cards_ngspice_test.py). Which values a card may give, and where,
is the simulator's to check where it writes the cards
(ledare/toolbox/ngspice/compile/body.rs).
"""

from __future__ import annotations

import re

_NUMBER = re.compile(r"(\d+)(?:\.(\d+))?(?:e[+-]\d\d?)?(f|p|n|u|m)?", re.ASCII)
# The most digits of a number.
_DIGITS = 21
# Each suffix's power of ten.
_POWERS = {"": 0, "m": -3, "u": -6, "n": -9, "p": -12, "f": -15}


class NotANumber(ValueError):
    """A card's value that isn't a number."""


def number(value: str, power: int = 0) -> float:
    """`value`, a number of a card, as Ledare reads it, in units of
    10**`power`: its digits and its exponent as Python reads them, times
    the power of ten that its suffix leaves; NotANumber of what isn't one."""
    found = _NUMBER.fullmatch(value)
    if found is None or len(found.group(1)) + len(found.group(2) or "") > _DIGITS:
        raise NotANumber(f"{value!r} isn't a number")
    suffix = found.group(3) or ""
    mantissa = value[: len(value) - len(suffix)]
    return float(mantissa) * float(f"1e{_POWERS[suffix] - power}")
