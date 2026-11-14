"""The least gap between two rows of transistors or taps, one above the
other (`least_gap`), which the sign-off check of a source's distance to its
taps reads of the rows that it rebuilds.

The stacking is the rows' crate's (rows/stacking.rs, whose docs say what
holds the rows apart and how their implants and wells are drawn), which
native placement calls whole, and this calls through
ic.ledare.layout.rows._placement with the placement's copy of the PDK's
rules (`building.rules`).
"""

from __future__ import annotations

from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows.building import rules
from ic.ledare.layout.tech import Tech


def least_gap(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """The least gap from row `a`'s `top` to the `bottom` of row `b` above
    it, rows of transistors or taps, with no gap asked for: the rules
    between their shapes, the space between shapes of one layer and the
    rules between layers; between diffusion of different implants or wells;
    and a tap's array of contacts. The sign-off check of a source's
    distance to its taps reads it of the rows that it rebuilds as the rows
    build them (ic/ledare/signoff/source_taps/source_taps.py)."""
    return rules(tech).least_gap(tech.least_rows, a, b)
