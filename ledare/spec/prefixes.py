# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""SI prefixes of the units of spec measurements, as reports print them: of
a quantity, the library's choice (`quantity_text`); a functional check's
number, of no unit, as recorded (`joined`)."""

from __future__ import annotations

from ledare.quantity import quantity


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
