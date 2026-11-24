"""`finish`'s check of the same metal over a matched group's gates
(`same_metal`) against the drawn cell: metal drawn after the routing over a
member's gate, which the lowering didn't draw, refused by coverage "none",
and shares that it parts refused by "equal". On matched_pair_case.py's
pair, lowered from the graph kept as text from the pictures
(testdata/matched_free.txtpb), as the pictures' same_metal_test held its
picture (stick_blocks.md, 7e2)."""

from __future__ import annotations

import unittest
from dataclasses import replace
from pathlib import Path

from ledare.layout import cell_pb2, matched_pair_case, techniques
from ledare.layout.layout import Layout, LayoutError, SameMetal, same_metal
from ledare.layout.routing import graph as core
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.schematic.intents import moderate_match

_FREE = Path(__file__).parent / "testdata" / "matched_free.txtpb"


def _drawn(stated: SameMetal) -> Layout:
    """x's column T over the pair on gf180mcuD, its x the solve's, with
    ``stated`` stated by the layout and given to the lowering, as a drawing
    step lowers its expansion's graph with it."""
    pdk = matched_pair_case.drawn_cuts_pdk("gf180mcuD")
    layout, native = matched_pair_case.placed(pdk, moderate_match, "kept")
    layout.state(stated)
    off = (core.SameMetal(str(stated), stated.members, stated.coverage),)
    graph = replace(graph_texts.read(_FREE), same_metals=off)
    apply_lowering(layout, graph, native.pins, objects_of(native))
    return layout


class FinishTest(unittest.TestCase):
    def test_finish_refuses_shares_that_metal_drawn_after_the_routing_parts(
        self,
    ) -> None:
        # With equal coverage: the m4 over one of M2's gates leaves M2's
        # share of m4 50 %, M1's none.
        equal = same_metal("M1", "M2", coverage="equal")
        _drawn(equal).finish()
        layout = _drawn(equal)
        layout.cell.add(
            "m4",
            techniques.gates(layout.cell.shapes, equal, layout._mosfets())["M2"][0],
            "a",
            cell_pb2.Shape.BLOCK,
        )
        with self.assertRaisesRegex(
            LayoutError,
            r'same_metal\("M1", "M2", coverage="equal"\): m4 over 50 % of M2\'s, 0 % '
            "of M1's gate area, 50 % apart, past 1 %",
        ):
            layout.finish()

    def test_finish_refuses_metal_drawn_over_a_gate_after_the_routing(self) -> None:
        # An m4 rectangle of a over M2's first gate, drawn after the
        # routing: the lowering didn't draw it, finish names it.
        kept = same_metal("M1", "M2", coverage="none")
        layout = _drawn(kept)
        layout.cell.add(
            "m4",
            techniques.gates(layout.cell.shapes, kept, layout._mosfets())["M2"][0],
            "a",
            cell_pb2.Shape.BLOCK,
        )
        with self.assertRaisesRegex(
            LayoutError,
            r'same_metal\("M1", "M2", coverage="none"\): m4 of a over 50 % of '
            "M2's gate area",
        ):
            layout.finish()


if __name__ == "__main__":
    unittest.main()
