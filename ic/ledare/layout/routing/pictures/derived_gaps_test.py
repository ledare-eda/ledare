"""Rows with derived gaps draw the cells that they draw stated, on Ledare's
picture fixtures (fixture_goldens.py's families, as their goldens draw
them): each whose rows leave a gap to the lowering (`FAMILIES`) drawn,
then again with the gaps between its rows, and between its frames,
pinned where the first draw placed them (derived_gaps.py), and the two
compared: their cells, byte for byte, the orders that `draw` completed
and the gaps where each placed the rows. ic/framework_tests/derived_gaps_test.py holds the blocks'
layouts to the same, and the two complement each other (derived_gaps.py
says how)."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.routing.pictures.derived_gaps import compared, placed, stated
from tools.python import sharded_unittest


class DerivedGapsTest(unittest.TestCase):
    """A family's fixtures, each drawn at its derived gaps and at them
    stated."""

    family: str

    def test_fixtures_draw_the_cells_that_their_gaps_draw_stated(self) -> None:
        checked = 0
        for fixture in fixture_goldens.fixtures(self.family):
            for pdk in fixture_goldens.PDKS:
                derived = fixture.drawn(pdk)
                native = derived.native_rows
                if native is None or not native.any_free:
                    continue
                checked += 1
                with self.subTest(fixture=fixture.name, pdk=pdk):
                    gaps = placed(native)
                    with stated(gaps) as changed:
                        pinned = fixture.drawn(pdk)
                    self.assertEqual(len(changed), 1, changed)
                    result = compared(derived, pinned, pdk)
                    self.assertEqual(result.stated_gaps, replace(gaps, free=False))
                    self.assertTrue(result.same_completed)
                    self.assertTrue(result.same_cells, f"at {gaps}: {result.unlike}")
        # Each family has fixtures whose rows leave a gap to the lowering.
        self.assertGreater(checked, 0)


# The families with fixtures whose rows leave a gap to the lowering; every
# fixture of crossings and widths pins its gaps.
FAMILIES = (
    "capacitors",
    "dummies",
    "dummy_switches",
    "frames",
    "landings",
    "resistors",
)

for _family in FAMILIES:
    _name = "DerivedGaps_" + _family
    globals()[_name] = type(_name, (DerivedGapsTest,), {"family": _family})
del DerivedGapsTest

if __name__ == "__main__":
    sharded_unittest.main()
