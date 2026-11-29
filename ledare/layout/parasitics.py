# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Extracted wiring capacitance, shared by mirror checks and characterization.

Values exclude intrinsic device capacitances. RC nodes are grouped using the
schematic's known flat net names, including hierarchical and dotted names.
This is a measurement primitive, not an aggressor declaration or a budget.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection

from ledare.circuit.external_spice import Spice
from ledare.layout import names


def capacitances(spice: Spice, nets: Collection[str]) -> dict[frozenset[str], float]:
    """Total wiring capacitance for each unordered net pair, in farads, of
    `spice`, an extracted netlist, parsed (ledare/circuit/external_spice.py).

    Includes substrate (usually node 0) and within-net capacitors; callers
    measuring cross-coupling exclude pairs with only one distinct net.
    """
    totals: dict[frozenset[str], float] = defaultdict(float)
    for a, b, femtofarads in names.capacitors(spice):
        totals[frozenset((names.net(a, nets), names.net(b, nets)))] += femtofarads
    return {pair: value * 1e-15 for pair, value in totals.items()}
