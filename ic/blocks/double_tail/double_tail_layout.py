"""Layout generator for the double-tail comparator."""

from __future__ import annotations

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare.layout.layout import CrossingPlace, Layout, crossing, layout, tap


def _automatic_rows(p: DoubleTailParams, layout: Layout) -> None:
    """The two stages one above the other, in mirror image about a
    vertical axis, with the ground's tap row between them: the latch stage
    at the top, its tail M11 at the ends of the PMOS latch's row so that
    they share tail2's diffusion, then the latch's NMOS and the switches;
    below the tap, the input stage upside down, and the precharge switches
    at the bottom, next to a tap row of their own. The latch's outputs
    cross the axis in the channel above the top row, next to the latch.

    The parameters choose how the input pair is drawn. By default it is a
    plain mirrored pair, at the ends of its row, with its tail M0 in the
    middle: on gf180mcuD that puts the inputs' columns outside fn's and
    fp's, away from the outputs' near the axis, which with the pair in the
    middle ran beside them and coupled the outputs' swing into the inputs.
    On sky130A, whose pair's row is shorter, the inputs' columns are still
    next to the outputs', but to the other output's on each side, which
    halves the difference between the two couplings. Or it is a
    cross-coupled quad below its tail, whose inputs and drains cross the
    axis above the rows, as the rows engine crosses every pair, between
    the quad's rows, or below them; with a substrate tap row below it,
    which only the crossings between its rows need on sky130A, to keep its
    lower row within the latch-up distance, and which every variant draws
    so that they compare alike. See README.md.
    """
    if p.input_pair != DoubleTailParams.CROSS_COUPLED_QUAD:
        core = layout.stack(
            tap("vdd"),
            "M11 M9 | M10 M11",
            "M7 M5 | M6 M8",
            tap("vss"),
            "M1 M0 | M0 M2",
            "M3 | M4",
            tap("vdd"),
        )
        # Preserve the characterized plain pair's input/clock routing as an
        # explicit design choice when the framework's default order changes.
        core = core.with_columns("inn outn(L) outn(R) fn clk clkb vdd vss")
        core = core.with_tracks(5, "inp clk inn")
        layout.rows(core)
        return
    # The inputs' and the drains' crossings, between the quad's rows or
    # below them; above the rows, by the rows engine, if neither.
    places = (crossing("inp"), crossing("fn"))
    between: tuple[CrossingPlace, ...] = ()
    below: tuple[CrossingPlace, ...] = ()
    if p.quad_crossings == DoubleTailParams.BETWEEN_QUAD_ROWS:
        between = places
    elif p.quad_crossings == DoubleTailParams.BELOW_QUAD:
        below = places
    layout.rows(
        tap("vdd"),
        "M11 M9 | M10 M11",
        "M7 M5 | M6 M8",
        tap("vss"),
        "M0    | M0",
        "M1 M2 | M1 M2",
        *between,
        "M2 M1 | M2 M1",
        *below,
        tap("vss"),
        "M3 | M4",
        tap("vdd"),
    )


@layout(schematic=double_tail)
def automatic_double_tail_layout(p: DoubleTailParams, layout: Layout) -> None:
    """Previous automatic construction, retained for comparisons and quad layouts."""
    _automatic_rows(p, layout)


@layout(schematic=double_tail)
def double_tail_layout(p: DoubleTailParams, layout: Layout) -> None:
    """Author the plain pair's complete routing; retain the explicit quad choice."""
    if p.input_pair == DoubleTailParams.CROSS_COUPLED_QUAD:
        _automatic_rows(p, layout)
    else:
        draw_double_tail(p, layout)
