"""Layout generator for the StrongARM comparator."""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.layout.layout import Layout, Port, layout, straight_route


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParams, layout: Layout) -> None:
    """Rows from the bottom: the tail, the input pair, the NMOS latch pair,
    the switches that reset the internal nodes, the PMOS latch pair and the
    switches that reset the outputs, each centred on the vertical axis and
    with its own bulk tie ring. The pairs are matched (`Layout.pair`). The
    nets of the left side (A) run in vertical wires to the left of the rows
    and the right side's (B) in mirror image to the right, so that the two
    sides have the same parasitics. The internal nodes' switches are next to
    the NMOS latch, to keep the internal nodes' wires short.
    """
    g = layout.glayout
    rows = [
        layout.top << layout.mosfet("M0"),
        layout.top << layout.pair("M1", "M2"),
        layout.top << layout.pair("M3", "M4"),
        layout.top << layout.pair("M9", "M10"),
        layout.top << layout.pair("M5", "M6"),
        layout.top << layout.pair("M7", "M8"),
    ]
    tail, inputs, latch_n, reset_mid, latch_p, reset_out = rows
    gap = g.util_max_metal_seperation() + 1.0
    y = 0.0
    for row in rows:
        row.movey(y - row.ymin)
        y = row.ymax + gap

    # Bulk ties: the NMOS rows' rings to each other, and the PMOS rows'.
    layout.top << straight_route(
        g, tail.ports["tie_N_top_met_N"], inputs.ports["welltie_S_top_met_S"]
    )
    for lower, upper in ((inputs, latch_n), (reset_mid, latch_p), (latch_p, reset_out)):
        layout.top << straight_route(
            g, lower.ports["welltie_N_top_met_N"], upper.ports["welltie_S_top_met_S"]
        )
    layout.top << straight_route(
        g, tail.ports["source_W"], tail.ports["tie_W_top_met_E"]
    )
    for row in (reset_mid, latch_p, reset_out):
        for side, x, inward in (("A", "W", "E"), ("B", "E", "W")):
            layout.top << straight_route(
                g,
                row.ports[f"{side}_source_{x}"],
                row.ports[f"welltie_{x}_top_met_{inward}"],
            )

    # Vertical wires beside the rows: the tail, internal node, output and
    # clock of the left side (A) to the left, and the right side's (B) in
    # mirror image to the right. The tail joins the input pair's sources at
    # opposite ends.
    def nets(side: str, other: str, x: str) -> list[list[Port]]:
        return [
            [tail.ports[f"drain_{x}"], inputs.ports[f"{other}_source_{x}"]],
            [
                inputs.ports[f"{side}_drain_{x}"],
                latch_n.ports[f"{side}_source_{x}"],
                reset_mid.ports[f"{side}_drain_{x}"],
            ],
            [
                latch_n.ports[f"{side}_drain_{x}"],
                latch_n.ports[f"{other}_gate_{x}"],
                latch_p.ports[f"{side}_drain_{x}"],
                latch_p.ports[f"{other}_gate_{x}"],
                reset_out.ports[f"{side}_drain_{x}"],
            ],
            [
                tail.ports[f"gate_{x}"],
                reset_mid.ports[f"{side}_gate_{x}"],
                reset_out.ports[f"{side}_gate_{x}"],
            ],
        ]

    layout.wires(nets("A", "B", "W"), mirror=nets("B", "A", "E"))

    layout.pin(inputs.ports["A_gate_W"], "inp")
    layout.pin(inputs.ports["B_gate_E"], "inn")
    layout.pin(reset_mid.ports["A_gate_E"], "clk")
    layout.pin(reset_out.ports["A_drain_E"], "outn")
    layout.pin(reset_out.ports["B_drain_W"], "outp")
    layout.pin(reset_out.ports["welltie_N_top_met_N"], "vdd")
    layout.pin(tail.ports["tie_S_top_met_S"], "vss")
