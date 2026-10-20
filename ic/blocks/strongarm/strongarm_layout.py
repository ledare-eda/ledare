"""Layout generator for the StrongARM comparator."""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.layout.layout import (
    CrossingPlace,
    Item,
    Layout,
    Stack,
    columns_from_proto,
    crossing,
    group,
    layout,
    pins_from_proto,
    reach_from_proto,
    style_from_proto,
    tap,
)


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParams, layout: Layout) -> None:
    """The two sides of the comparator in mirror image about a vertical
    axis, with parasitic matching where the schematic requires it: the PMOS reset
    switches and latch in one row at the top, in the well of the supply's
    tap, sharing diffusion where neighbours have fingers of one width (on
    gf180mcuD, the 2 um latch stands apart from the 1 um switches); below
    them the NMOS latch, the input pair and the tail, above the ground's
    tap. All the PMOS in one row keeps the outputs' wiring to two rows next
    to each other (see README.md).

    The parameters choose how far the outputs' and the inputs' pins reach,
    toward the edges where the schematic says that the SAR logic and the
    DAC join them, and whether each output has a pin on one side of the
    axis or on both. And they choose how the input pair is drawn: by
    default a plain mirrored pair, or a cross-coupled quad, below a
    substrate tap row that keeps the NMOS latch within the latch-up
    distance of a tap, whose inputs and drains (the internal nodes, M1.d
    and M10.d) cross the axis above the rows, as the rows engine crosses
    every pair, between the quad's rows, or below them; and whether the
    pair's rows keep other nets' columns beside them, in a group whose
    columns are clear (the clock's and the supply's, whose pins span the
    cell). The outputs may cross on two tracks rather than four, by
    `outputs_crossing`; the parameter files choose two on GF180 and four
    on SKY130 under the same electrical contract.
    See README.md.
    """
    core = _rows(p, layout)
    if p.HasField("outputs_reach"):
        reach = reach_from_proto(p.outputs_reach)
        core = core.port("outp", reach=reach).port("outn", reach=reach)
    if p.HasField("inputs_reach"):
        reach = reach_from_proto(p.inputs_reach)
        core = core.port("inp", reach=reach).port("inn", reach=reach)
    if p.HasField("outputs_pins"):
        core = core.crossing("outn", pins=pins_from_proto(p.outputs_pins))
    if p.HasField("outputs_crossing"):
        core = core.crossing("outn", style=style_from_proto(p.outputs_crossing))
    layout.rows(core)


def _pair(p: StrongArmParams, *rows: Item) -> tuple[Item, ...]:
    """The input pair's `rows`, in a group named "pair" whose columns are
    as the parameters choose, if they choose clear; as they are, without
    a group, otherwise, so that the layout is the one drawn before groups."""
    if p.HasField("input_pair_columns"):
        columns = columns_from_proto(p.input_pair_columns)
        if columns == "clear":
            return (group(name="pair", columns=columns, rows=rows),)
    return rows


def _rows(p: StrongArmParams, layout: Layout) -> Stack:
    """The rows' plan, with the input pair as the parameters choose."""
    if p.input_pair != StrongArmParams.CROSS_COUPLED_QUAD:
        core = layout.stack(
            tap("vdd"),
            "M9 M7 M5 | M6 M8 M10",
            "M3       | M4",
            *_pair(p, "M1       | M2"),
            "M0       | M0",
            tap("vss"),
        )
        # Retain the characterized plain pair's clock routing. The default
        # aggressor-last order changes its clock/load cancellation (README.md,
        # "Electrical contract and crossing choice"). These are ordinary plan
        # edits, so the same validation and drawing rules still apply.
        return (
            core.with_columns("inn outn(L) outn(R) M1.d clk vdd vss tail")
            .with_tracks(4, "inp clk inn")
            .with_tracks(
                2,
                "outp(L) outn(R) clk"
                if layout.pdk.name == "sky130A"
                else "clk outp(L) outn(R)",
            )
        )
    # The inputs' and the drains' crossings, between the quad's rows or
    # below them; above the rows, by the rows engine, if neither.
    places = (crossing("inp"), crossing("M1.d"))
    between: tuple[CrossingPlace, ...] = ()
    below: tuple[CrossingPlace, ...] = ()
    if p.quad_crossings == StrongArmParams.BETWEEN_QUAD_ROWS:
        between = places
    elif p.quad_crossings == StrongArmParams.BELOW_QUAD:
        below = places
    return layout.stack(
        tap("vdd"),
        "M9 M7 M5 | M6 M8 M10",
        "M3       | M4",
        tap("vss"),
        *_pair(p, "M1 M2    | M1 M2", *between, "M2 M1    | M2 M1"),
        *below,
        "M0       | M0",
        tap("vss"),
    )
