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
from collections.abc import Callable, Sequence
from dataclasses import replace
from unittest import mock

from ic.ledare.layout.layout import Snapshot
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.metric import ConstraintError, Room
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


class PinnedSecondCutTest(unittest.TestCase):
    """Rows placed at gaps that a lowering derived, and the same rows with
    those gaps pinned, draw alike where a via's second cut meets a conflict
    that wider rows would mend: drawn pinned, the lowering finds its room
    as if the gaps were free and passes it up, for draw to turn orders, as
    on the free rows (lowering._lower_doubled)."""

    def test_a_second_cuts_conflict_draws_alike_pinned(self) -> None:
        # The capacitors' "among" fixture on gf180mcuD, whose second cuts
        # meet such a conflict at G13's relaxed spaces.
        (fixture,) = [
            f for f in fixture_goldens.fixtures("capacitors") if f.name == "among"
        ]
        derived = fixture.drawn("gf180mcuD")
        native = derived.native_rows
        assert native is not None and native.any_free
        gaps = placed(native)
        freed: list[bool] = []
        room = lowering._second_cut_room

        def counted(
            snapshot: Snapshot,
            made: lowering._Made | None,
            error: ConstraintError,
            rank: Callable[[str], tuple[object, ...]],
            alike: Sequence[Sequence[int]] = (),
            **kwargs: bool,
        ) -> Room | None:
            found = room(snapshot, made, error, rank, alike, **kwargs)
            rows = snapshot.native_rows
            freed.append(found is not None and rows is not None and not rows.any_free)
            return found

        with (
            stated(gaps),
            mock.patch.object(lowering, "_second_cut_room", counted),
        ):
            pinned = fixture.drawn("gf180mcuD")
        self.assertIn(True, freed)
        result = compared(derived, pinned, "gf180mcuD")
        self.assertTrue(result.same_completed)
        self.assertTrue(result.same_cells, result.unlike)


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
