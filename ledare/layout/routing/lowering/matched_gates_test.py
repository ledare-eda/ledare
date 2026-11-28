"""What the lowering keeps off a matched group's gates, on
ledare/layout/matched_pair_case.py's pair, as the pictures' same_metal_test
and unrelated_conductors_test held their pictures (stick_blocks.md, 7e2):
the remaining `MatchingTest`, `KeepOffTest`, and `PlacedGatesTest` (`LoweringTest`,
`BranchTest`, and `EqualTest` moved to
`//ledare/layout/draw/lowering_cases:matched_gates_test`).

The column cases lower the pictures' graphs kept as text
(ledare/layout/testdata/matched_free.txtpb and matched_fixed.txtpb): x rises
from the lower row's drain on the column T over the pair to the top edge,
its x the solve's or the drain's."""

from __future__ import annotations

import os
import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2, matched_pair_case, statements, techniques
from ledare.layout import layout as layout_lib
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing import graph as core
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import (
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.signoff.matching import matching_program

_PDKS = ("gf180mcuD", "sky130A")

KEPT = layout_lib.same_metal("M1", "M2", coverage="none")
WHY = "the column of x stands where its contact does"


def _kept(name: str) -> Path:
    """The graph kept as text ``name`` in ledare/layout/testdata."""
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(f"_main/ledare/layout/testdata/{name}.txtpb")
    assert found is not None and os.path.exists(found), name
    return Path(found)


def _placed(pdk_name: str, *, matched: bool = True) -> tuple[Layout, NativeRows]:
    """The pair, a group from the moderate preset up, which asks for the
    same metal (or, unmatched, the minimal preset, which doesn't), on
    `drawn_cuts_pdk`."""
    match = moderate_match if matched else minimal_match
    pdk = matched_pair_case.drawn_cuts_pdk(pdk_name)
    return matched_pair_case.placed(pdk, match, "kept" if matched else "unkept")


def _unrelated(pdk_name: str, *, precise: bool = True) -> tuple[Layout, NativeRows]:
    """The pair, a precise group, which asks for no unrelated conductors
    (or a moderate one, which doesn't), on `fixture_pdk`."""
    match = precise_match if precise else moderate_match
    name = "unrelated" if precise else "related"
    return matched_pair_case.placed(fixture_pdk(pdk_name), match, name)


def _same_metals(*stated: layout_lib.SameMetal) -> tuple[core.SameMetal, ...]:
    """``stated`` as the routing IR's same metals, as an expansion gives
    them to the lowering, named by the statement's text."""
    return tuple(core.SameMetal(str(s), s.members, s.coverage) for s in stated)


def _column(
    pdk_name: str,
    name: str,
    *stated: layout_lib.SameMetal,
    placed: tuple[Layout, NativeRows] | None = None,
) -> Layout:
    """The kept graph ``name`` lowered on the pair's rows on ``pdk_name``
    with ``stated``, stated by the layout and given to the lowering, as a
    drawing step lowers its expansion's graph with them."""
    layout, native = placed or _placed(pdk_name)
    layout.state(*stated)
    graph = replace(graph_texts.read(_kept(name)), same_metals=_same_metals(*stated))
    apply_lowering(layout, graph, native.pins, objects_of(native))
    return layout


def _gates(layout: Layout) -> dict[str, list[Rect]]:
    return techniques.gates(layout.cell.shapes, KEPT, layout._mosfets())


def _columns(layout: Layout) -> list[Rect]:
    """x's m3, T."""
    return [s.rect for s in layout.cell.shapes if s.net == "x" and s.layer == "m3"]


def _over(rects: Sequence[Rect], gates: dict[str, list[Rect]]) -> bool:
    return any(r.overlaps(g) for r in rects for c in gates.values() for g in c)


def _x_shares(layout: Layout) -> dict[str, float]:
    """Each member's share of its gate area under x's metal."""
    x = [
        s.rect
        for s in layout.cell.shapes
        if s.net == "x" and s.layer in ("m1", "m2", "m3")
    ]
    out: dict[str, float] = {}
    for member, channels in _gates(layout).items():
        area = sum(c.width * c.height for c in channels)
        under = 0
        for c in channels:
            for r in x:
                x0, y0 = max(r.x0, c.x0), max(r.y0, c.y0)
                x1, y1 = min(r.x1, c.x1), min(r.y1, c.y1)
                if x0 < x1 and y0 < y1:
                    under += (x1 - x0) * (y1 - y0)
        out[member] = under / area
    return out


class MatchingTest(unittest.TestCase):
    def test_what_the_statement_counts_is_what_the_matching_test_reads(self) -> None:
        self.assertEqual(techniques.COVERING, matching_program.METALS)
        self.assertEqual(techniques.EQUAL_METAL, matching_program.METAL)

    def test_the_drawn_cell_meets_the_matching_tests_same_metal(self) -> None:
        # Without the statement, T over one of M2's gates fails the same
        # metal; with it, nothing is over either member's gates.
        for pdk_name in _PDKS:
            for stated, held in (((), False), ((KEPT,), True)):
                with self.subTest(pdk=pdk_name, stated=bool(stated)):
                    layout = _column(pdk_name, "matched_free", *stated)
                    cell = layout.finish()
                    report = matching_program.report(
                        cell, layout.schematic.package, pdks.load(pdk_name)
                    )
                    (group,) = report.groups
                    (rule,) = (r for r in group.rules if r.rule == "same metal")
                    self.assertEqual(rule.passed, held)
                    if held:
                        self.assertEqual(rule.detail, "no metal over the gates")


class KeepOffTest(unittest.TestCase):
    def test_other_nets_routing_stays_off_the_gates_within_the_rule(self) -> None:
        # x's column, which stands over a gate of the pair where the group
        # asks for nothing of it, stands off them where it asks for no
        # unrelated conductors: each member's gates under x's metal within
        # 1 % of their area, as the matching test measures it.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                plain = _column(
                    pdk_name, "matched_free", placed=_unrelated(pdk_name, precise=False)
                )
                self.assertTrue(_over(_columns(plain), _gates(plain)))
                kept = _column(pdk_name, "matched_free", placed=_unrelated(pdk_name))
                self.assertTrue(all(s <= 0.01 for s in _x_shares(kept).values()))
                cell = kept.finish()
                report = matching_program.report(
                    cell, kept.schematic.package, pdks.load(pdk_name)
                )
                (group,) = report.groups
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                self.assertTrue(rule.passed, rule.detail)
                self.assertEqual(list(group.waivers), [])

    def test_a_column_that_no_place_keeps_off_names_the_conflict(self) -> None:
        for pdk_name in _PDKS:
            with (
                self.subTest(pdk=pdk_name),
                self.assertRaises(ConstraintError) as raised,
            ):
                _column(pdk_name, "matched_fixed", placed=_unrelated(pdk_name))
            self.assertIn(
                "no unrelated conductors over M1/M2: wire.T", str(raised.exception)
            )

    def test_the_waiver_lets_the_routing_cross_and_is_reported(self) -> None:
        # Allowed, x's column stands over the gate where its contact puts
        # it; the matching test measures the group as before and reports
        # the waiver with it, which the sign-off table names.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout, native = _unrelated(pdk_name)
                layout.state(layout_lib.allow_unrelated_conductors("M2", "M1", why=WHY))
                graph = graph_texts.read(_kept("matched_fixed"))
                apply_lowering(layout, graph, native.pins, objects_of(native))
                self.assertTrue(_over(_columns(layout), _gates(layout)))
                cell = layout.finish()
                report = matching_program.report(
                    cell, layout.schematic.package, pdks.load(pdk_name)
                )
                (group,) = report.groups
                self.assertEqual(
                    [(w.drawing, w.why) for w in group.waivers], [("", WHY)]
                )
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                self.assertFalse(rule.passed)


class PlacedGatesTest(unittest.TestCase):
    """The keep-off of a placed block's matched gates and the layers that it
    counts (decisions/routing.md, "The lowering keeps other nets' routing
    off a placed block's matched gates, ..."), apart from the tests above,
    which read the matching test's report."""

    def test_the_lowering_counts_the_conductors_that_the_matching_test_counts(
        self,
    ) -> None:
        self.assertEqual(statements.COVERING, matching_program.METALS)
        self.assertEqual(statements.UNDER_COVERING, matching_program.UNDER_METALS)

    def test_one_predicate_selects_what_the_matching_tests_rules_read(self) -> None:
        # The same metal reads its metals of every net; no unrelated
        # conductors its metals, and its conductors below them of a net, of
        # other nets than the member's own (Measured's `metal` and `under`,
        # `unrelated_conductors`).
        own = {"a", "g"}
        layers = (*matching_program.METALS, *matching_program.UNDER_METALS, "nwell")
        for layer in (*layers, "contact"):
            for net in ("", "x", "a"):
                with self.subTest(layer=layer, net=net):
                    self.assertEqual(
                        statements.counts_over_gate(layer, net),
                        layer in matching_program.METALS,
                    )
                    read = layer in matching_program.METALS or (
                        layer in matching_program.UNDER_METALS and bool(net)
                    )
                    self.assertEqual(
                        statements.counts_over_gate(layer, net, own),
                        read and net not in own,
                    )

    def test_the_lowering_and_finish_refuse_one_fixture(self) -> None:
        # Another net's m1, drawn before the routing in the middle of M1's
        # first gate, which no routing moves: under coverage "none", the
        # lowering refuses it where the drawing stands it, and `finish`'s
        # check of the same metal refuses it too, by one predicate.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout, native = _placed(pdk_name)
                gate = min(_gates(layout)["M1"], key=lambda r: (r.x0, r.y0))
                cx, cy = (gate.x0 + gate.x1) // 2, (gate.y0 + gate.y1) // 2
                layout.cell.add(
                    "m1",
                    Rect(cx - 50, cy - 50, cx + 50, cy + 50),
                    "x",
                    cell_pb2.Shape.BLOCK,
                )
                found = techniques.covered_gates(
                    [layout.cell.shapes], layout.cell.shapes, [KEPT], layout._mosfets()
                )
                self.assertEqual(len(found), 1)
                self.assertIn("m1 of x over", found[0])
                self.assertIn("of M1's gate area", found[0])
                with self.assertRaises(layout_lib.LayoutError) as raised:
                    _column(pdk_name, "matched_free", KEPT, placed=(layout, native))
                text = str(raised.exception)
                self.assertIn("a shape (m1, x) at", text)
                self.assertIn("drawn before the routing, stands over M1's gate", text)


if __name__ == "__main__":
    unittest.main()
