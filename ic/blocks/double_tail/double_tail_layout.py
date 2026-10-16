"""Layout generator for the double-tail comparator."""

from __future__ import annotations

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare.layout.layout import Layout, layout, tap


@layout(schematic=double_tail)
def double_tail_layout(p: DoubleTailParams, layout: Layout) -> None:
    """The two stages one above the other, in mirror image about a
    vertical axis, with the ground's tap row between them: the latch stage
    at the top, its tail M11 at the ends of the PMOS latch's row so that
    they share tail2's diffusion, then the latch's NMOS and the switches;
    below the tap, the input stage upside down, its tail M0 in the middle
    of the input pair's row, and the precharge switches at the bottom,
    next to a tap row of their own. Only the latch's outputs cross the
    axis, in the channel above the top row, next to the latch.

    The input pair is a plain mirrored pair, not the common-centroid quad
    that it would be drawn as by hand: the rows would cross the quad's nets
    above the latch, which costs more area, time and kickback than the quad
    saves here. It is at the ends of its row, and M0 in the middle. On
    gf180mcuD that puts the inputs' columns outside fn's and fp's, away
    from the outputs' near the axis, which with the pair in the middle ran
    beside them and coupled the outputs' swing into the inputs. On sky130A,
    whose pair's row is shorter, the inputs' columns are still next to the
    outputs', but to the other output's on each side, which halves the
    difference between the two couplings. See README.md.
    """
    layout.rows(
        tap("vdd"),
        "M11 M9 | M10 M11",
        "M7 M5 | M6 M8",
        tap("vss"),
        "M1 M0 | M0 M2",
        "M3 | M4",
        tap("vdd"),
    )
