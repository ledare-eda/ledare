"""Rows with derived gaps draw the cells that they draw stated, on Ledare's
picture fixtures (fixture_goldens.py's families, as their goldens draw
them): each whose rows leave a gap to the lowering (`FAMILIES`) drawn,
then again with the gaps between its rows, and between its frames,
pinned where its lowerings reported that they stood them (derived_gaps.py's
`chosen`, routing/pins.py's `pinning`), and again with the rooms of its
vias' cuts and the open orders that the solve took, as reported, stated
too (`two_cuts`, `single_cuts`, `order`), each compared with the first:
their cells, byte for byte, the orders that `draw` completed and the gaps
where each placed the rows; the orders' candidates and the arrays' rule's
vias that the lowerings find, the same with the gaps pinned and with each
stated at least its value (`at_least`), and on the widths fixtures, whose
arrays the rule holds; and every family's fixtures with the rooms of
their cuts stated alone, the gaps and the orders left to the lowering,
which takes the orders that it took.
framework_tests/derived_gaps_test.py holds the blocks' layouts to the
same, and the two complement each other (derived_gaps.py says how)."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare.layout.layout import Layout
from ledare.layout.routing.pictures import fixture_goldens
from ledare.layout.routing.pictures.derived_gaps import (
    chosen,
    compared,
    discovered,
    orders_taken,
    pinned_gaps,
    stated,
    ways_taken,
)
from tools.python import sharded_unittest


class DerivedGapsTest(unittest.TestCase):
    """A family's fixtures, each drawn at its derived gaps and at them
    stated."""

    family: str
    baselines: dict[tuple[str, str], tuple[Layout, list[tuple[str, object]]]]

    @classmethod
    def setUpClass(cls) -> None:
        # Only the unchanged baseline is shared. Draws under stated() must
        # run afresh, even for the same fixture and PDK.
        cls.baselines = {}
        for fixture in fixture_goldens.fixtures(cls.family):
            for pdk in fixture_goldens.PDKS:
                with discovered() as found:
                    derived = fixture.drawn(pdk)
                cls.baselines[fixture.name, pdk] = derived, found

    def test_fixtures_draw_the_cells_that_their_gaps_draw_stated(self) -> None:
        if self.family not in FAMILIES:
            self.skipTest("every fixture of the family pins its gaps")
        checked = 0
        for fixture in fixture_goldens.fixtures(self.family):
            for pdk in fixture_goldens.PDKS:
                derived, found = self.baselines[fixture.name, pdk]
                native = derived.native_rows
                if native is None or not native.any_free:
                    continue
                checked += 1
                with self.subTest(fixture=fixture.name, pdk=pdk):
                    pins = chosen(derived)
                    gaps = pinned_gaps(pins, native)
                    with stated(gaps) as changed, discovered() as found_pinned:
                        pinned = fixture.drawn(pdk)
                    self.assertEqual(len(changed), 1, changed)
                    result = compared(derived, pinned, pdk)
                    self.assertEqual(result.stated_gaps, replace(gaps, free=False))
                    self.assertTrue(result.same_orders)
                    self.assertTrue(result.same_cells, f"at {gaps}: {result.unlike}")
                    # The discovery is the statements' to leave alone.
                    self.assertEqual(found_pinned, found)
                    with stated(gaps, least=True), discovered() as found_least:
                        fixture.drawn(pdk)
                    self.assertEqual(found_least, found)
                    with stated(gaps, pins.statements):
                        fixed = fixture.drawn(pdk)
                    result = compared(derived, fixed, pdk)
                    self.assertTrue(result.same_orders)
                    self.assertTrue(
                        result.same_cells,
                        f"with the cuts stated too, at {gaps}: {result.unlike}",
                    )
                    self.assertEqual(ways_taken(fixed), ways_taken(derived))
        # Each family has fixtures whose rows leave a gap to the lowering.
        self.assertGreater(checked, 0)

    def test_the_arrays_rule_selects_its_vias_whatever_the_gaps_stated(
        self,
    ) -> None:
        # The widths fixtures, whose gaps are pinned, the arrays' rule
        # holding vias apart on gf180mcuD, with each gap stated at least
        # its value instead: the vias that the rule holds, and the orders'
        # candidates, are the same.
        if self.family != "widths":
            self.skipTest("the widths fixtures are the ones whose arrays it holds")
        held = 0
        for fixture in fixture_goldens.fixtures(self.family):
            for pdk in fixture_goldens.PDKS:
                with self.subTest(fixture=fixture.name, pdk=pdk):
                    derived, found = self.baselines[fixture.name, pdk]
                    native = derived.native_rows
                    assert native is not None
                    gaps = pinned_gaps(chosen(derived), native)
                    with stated(gaps, least=True), discovered() as freed:
                        fixture.drawn(pdk)
                    self.assertEqual(freed, found)
                    held += sum(
                        len(getattr(f, "pairs", ()))
                        for kind, f in found
                        if kind == "arrays"
                    )
        self.assertGreater(held, 0)

    def test_fixtures_draw_the_cells_that_their_cuts_draw_stated(self) -> None:
        # With the rooms that the solve took stated alone, as reported,
        # each group's whole, two cuts by `two_cuts` and one by
        # `single_cuts`, the gaps and the orders left to the lowering, as a
        # block that states its rooms does: pins of whole choices at the
        # solve's values keep every other choice, so the solve takes the
        # orders that it took with the rooms open
        # (decisions/authored_routing.md, "The lowering's input, the IR and
        # the statements, ...").
        for fixture in fixture_goldens.fixtures(self.family):
            for pdk in fixture_goldens.PDKS:
                derived, _ = self.baselines[fixture.name, pdk]
                native = derived.native_rows
                pins = chosen(derived)
                if native is None or not pins.rooms:
                    continue
                with self.subTest(fixture=fixture.name, pdk=pdk):
                    gaps = pinned_gaps(pins, native)
                    with stated(gaps, pins.rooms, pin=False):
                        alone = fixture.drawn(pdk)
                    result = compared(derived, alone, pdk)
                    self.assertTrue(
                        result.same_cells, f"with the cuts stated: {result.unlike}"
                    )
                    self.assertEqual(orders_taken(alone), orders_taken(derived))


# The families with fixtures whose rows leave a gap to the lowering, which
# the gaps' check reads; every fixture of crossings and widths pins its
# gaps. The cuts' check reads every family.
FAMILIES = (
    "capacitors",
    "dummies",
    "dummy_switches",
    "frames",
    "landings",
    "resistors",
)

for _family in fixture_goldens.FAMILIES:
    _name = "DerivedGaps_" + _family
    globals()[_name] = type(_name, (DerivedGapsTest,), {"family": _family})
del DerivedGapsTest

if __name__ == "__main__":
    sharded_unittest.main()
