"""Layout generator for the folded-cascode OTA."""

from __future__ import annotations

from ic.blocks.folded_cascode.folded_cascode import folded_cascode
from ic.blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ic.ledare.layout.layout import Layout, layout, tap


@layout(schematic=folded_cascode)
def folded_cascode_layout(p: FoldedCascodeParameters, layout: Layout) -> None:
    """The mirrored pairs in mirror image about a vertical axis, as the
    current flows from the supply down: the PMOS mirror and the PMOS
    cascodes in the supply tap's well, the NMOS cascodes, the sinks, and
    the PMOS input pair in a well of its own, on `tail`, which a substrate
    tap row keeps from the well of the tail below it. Each of the mirror,
    the sinks and the input pair has a quarter of each half's fingers in
    each of four places around one centroid: the mirror in one row,
    `M9 M10 M10 M9 | M10 M9 M9 M10`, whose mirrored places are each a
    mirrored pair (`M9 M10 | M10 M9` would make each transistor its own
    mirror image), and the sinks and the input pair, whose rows would be
    twice as wide, as cross-coupled quads in two rows.

    Each bias device is split either side of the axis at the ends of a row:
    MB7 and MB9 with the PMOS cascodes they bias, MB5 and MB8 with the NMOS
    cascodes, MB1, the sinks' diode, with the sinks, MB3, the tail's, with
    the tail, and the copies MB2, MB4 and MB6 with the transistors beside
    them. MB2 and MB6 are in the NMOS cascodes' row, the narrowest NMOS
    row, rather than with MB1 in the sinks', which would be the cell's
    widest row: 48.1 rather than 40.7 um on gf180mcuD.

    The tap rows between the PMOS and NMOS cascodes are there for the
    latch-up distance: without them, the PMOS cascodes are 21.83 um from
    their tap on gf180mcuD (which allows 20 um). The substrate tap row is
    between the sinks' rows rather than between the sinks and the input
    pair, where the cell is 0.6 um taller (and where it left the upper sink
    row 19.3 um from it on sky130A, which allows 15 um).

    The mirror's gates are x on both sides, so x and the output have no
    mirror image; the rows route them as twins. See README.md for what
    these rows cost and what they can't say.
    """
    layout.rows(
        tap("vdd"),
        "M9 M10 M10 M9 | M10 M9 M9 M10",
        "MB9 MB7 M7 | M8 MB7 MB9",
        tap("vdd"),
        tap("vss"),
        "MB6 MB2 MB8 MB5 M5 | M6 MB5 MB8 MB2 MB6",
        "M3 M4 | M3 M4",
        tap("vss"),
        "MB1 M4 M3 | M4 M3 MB1",
        "M1 M2 | M1 M2",
        "M2 M1 | M2 M1",
        tap("tail"),
        tap("vss"),
        "MB4 MB3 M0 | M0 MB3 MB4",
        tap("vdd"),
    )
