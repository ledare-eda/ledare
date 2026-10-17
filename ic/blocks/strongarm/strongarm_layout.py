"""Layout generator for the StrongARM comparator."""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.layout.layout import (
    Layout,
    layout,
    pins_from_proto,
    reach_from_proto,
    tap,
)


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParams, layout: Layout) -> None:
    """The two sides of the comparator in mirror image about a vertical
    axis, so that their nets have the same parasitics: the PMOS reset
    switches and latch in one row at the top, in the well of the supply's
    tap, sharing diffusion where neighbours have fingers of one width (on
    gf180mcuD, the 2 um latch stands apart from the 1 um switches); below
    them the NMOS latch, the input pair and the tail, above the ground's
    tap. All the PMOS in one row keeps the outputs' wiring to two rows next
    to each other (see README.md).

    The parameters choose how far the outputs' and the inputs' pins reach,
    toward the edges where the schematic says that the SAR logic and the
    DAC join them, and whether each output has a pin on one side of the
    axis or on both.
    """
    plan = layout.plan_rows(
        tap("vdd"),
        "M9 M7 M5 | M6 M8 M10",
        "M3       | M4",
        "M1       | M2",
        "M0       | M0",
        tap("vss"),
    )
    if p.HasField("outputs_reach"):
        reach = reach_from_proto(p.outputs_reach)
        plan = plan.port("outp", reach=reach).port("outn", reach=reach)
    if p.HasField("inputs_reach"):
        reach = reach_from_proto(p.inputs_reach)
        plan = plan.port("inp", reach=reach).port("inn", reach=reach)
    if p.HasField("outputs_pins"):
        plan = plan.crossing("outn", pins=pins_from_proto(p.outputs_pins))
    layout.rows(plan)
