# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows with derived gaps draw the cells that they draw stated, on Ledare's
cases on Stick (fixture_goldens.py's families, as their goldens draw
them), each case on the PDKs that it draws on: each whose rows leave a
gap to the lowering (`FAMILIES`) drawn, then again with the gaps between
its rows, and between its frames, pinned where its lowerings reported that
they stood them (derived_gaps.py's `chosen`, routing/pins.py's `pinning`),
and again with the rooms of its vias' cuts and the open orders that the
solve took, as reported, stated too (`two_cuts`, `single_cuts`, `order`),
each compared with the first: their cells, byte for byte, the orders that
the lowerings took and the gaps where each placed the rows; the orders'
candidates and the arrays' rule's vias that the lowerings find, the same
with the gaps pinned and with each stated at least its value (`at_least`),
not empty in each family, so that a recording that lists nothing fails;
and every family's cases with the rooms of their cuts stated alone, the
gaps and the orders left to the lowering, which takes the orders that it
took. And each lowering of every family's cases, as first drawn, draws at
the wire length and the bounded edges' reach that its decide pass reached
at its own point, but for the cases that `LEVELS_UNLIKE` lists, which it
holds to the list both ways, and draws each node at that pass's point,
with no exception.

Each case is drawn by the drawing program (`Fixture.drawn`), and drawn
again with its rows' gaps pinned in their declarations or its choices
stated before its `Expanded`'s statements, by the same steps with the
program's data edited between them (`Fixture.edited`); what its lowering
drew and found is read from what the program wrote (`--drawn`,
`DrawnLayout.lowered`). It imports derived_gaps.py from
ledare/layout/routing. Its arguments give the diagrams, Stick's programs
and the drawing program (fixture_goldens.configured).
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Callable, Iterator
from dataclasses import replace

from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits
from ledare.layout.routing.derived_gaps import (
    Drawing,
    Gaps,
    candidates_found,
    chosen,
    compared,
    discovery_of,
    levels_unlike,
    orders_taken,
    pinned_declarations,
    pinned_gaps,
    points_decided,
    points_unlike,
    vias_held,
    ways_taken,
)
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick.cases import fixture_goldens
from third_party.python import sharded_unittest


class DerivedGapsTest(unittest.TestCase):
    """A family's fixtures, each drawn at its derived gaps and at them
    stated."""

    family: str
    # The case of the family that the class draws alone, where its family
    # is dealt to the shards a case a class (`BY_CASE`); every case where
    # None.
    case: str | None = None
    # And its PDK, where it draws on one alone; every one of the case's
    # where None.
    pdk: str | None = None
    baselines: dict[
        tuple[str, str], tuple[diagram_drawer.DrawnLayout, list[tuple[str, object]]]
    ]
    # Each baseline's drawings' levels that differ from their decide
    # passes' (`levels_unlike`), and how many of its lowerings' decide
    # passes solved.
    levels: dict[tuple[str, str], tuple[tuple[tuple[int, int], ...], int]]
    # Each baseline's nodes drawn elsewhere than at their decide passes'
    # points (`points_unlike`), and how many nodes those passes placed.
    points: dict[tuple[str, str], tuple[tuple[object, ...], int]]

    @classmethod
    def setUpClass(cls) -> None:
        # Only the unchanged baseline is shared. Edited draws run afresh,
        # even for the same fixture and PDK.
        cls.baselines = {}
        cls.levels = {}
        cls.points = {}
        for fixture, pdk in _drawn(cls.family, cls.case, cls.pdk):
            derived = fixture.drawn(pdk)
            drawn = (derived.lowered,)
            cls.baselines[fixture.name, pdk] = derived, discovery_of(drawn)
            cls.levels[fixture.name, pdk] = (
                levels_unlike(drawn),
                sum(d.decided is not None for d in drawn),
            )
            cls.points[fixture.name, pdk] = (
                points_unlike(drawn),
                points_decided(drawn),
            )

    def test_each_drawing_reaches_its_decide_passs_levels(self) -> None:
        # Each lowering's wire length and bounded edges' reach at what it
        # drew are its decide pass's at that pass's point, but for the
        # fixtures that `LEVELS_UNLIKE` lists, each with its differences:
        # a listed fixture that agrees fails, as an unlisted one that
        # differs does, so that the list neither grows nor goes stale
        # unseen.
        solved = 0
        for fixture, pdk in _drawn(self.family, self.case, self.pdk):
            with self.subTest(fixture=fixture.name, pdk=pdk):
                unlike, decided = self.levels[fixture.name, pdk]
                solved += decided
                expected = LEVELS_UNLIKE.get((self.family, fixture.name, pdk), ())
                self.assertEqual(
                    unlike,
                    expected,
                    f"{fixture.name} on {pdk}: its drawings' wire length and "
                    "bounded edges less its decide passes', where they "
                    "differ: update LEVELS_UNLIKE",
                )
        # Each family has fixtures whose decide pass solves.
        self.assertGreater(solved, 0)

    def test_each_drawing_draws_its_decide_passs_point(self) -> None:
        # Each lowering draws each node where its decide pass's point puts
        # it (docs/proposals/done/lowering_objective.md, "The invariant"), with
        # no list of exceptions: the drawing request checks that point and
        # draws it, solving nothing.
        decided = 0
        for fixture, pdk in _drawn(self.family, self.case, self.pdk):
            with self.subTest(fixture=fixture.name, pdk=pdk):
                unlike, placed = self.points[fixture.name, pdk]
                decided += placed
                self.assertEqual(
                    unlike,
                    (),
                    f"{fixture.name} on {pdk}: nodes drawn elsewhere than at "
                    "their decide passes' points",
                )
        # Each family has fixtures whose decide pass places nodes.
        self.assertGreater(decided, 0)

    def test_fixtures_draw_the_cells_that_their_gaps_draw_stated(self) -> None:
        if self.family not in FAMILIES:
            self.skipTest("every fixture of the family pins its gaps")
        checked = 0
        # The orders' candidates in the discoveries that it compares.
        listed = 0
        for fixture, pdk in _drawn(self.family, self.case, self.pdk):
            derived, found = self.baselines[fixture.name, pdk]
            native = derived.rows
            if native is None or not native.any_free:
                continue
            checked += 1
            with self.subTest(fixture=fixture.name, pdk=pdk):
                pins = chosen(
                    (derived.lowered.choices,), sites=(derived.expanded.graph.sites,)
                )
                gaps = pinned_gaps(pins, native)
                pinned = fixture.edited(pdk, TestEdits(declarations=_pinning(gaps)))
                result = compared(
                    Drawing.of_program(derived), Drawing.of_program(pinned), pdk
                )
                self.assertEqual(result.stated_gaps, replace(gaps, free=False))
                self.assertTrue(result.same_orders)
                self.assertTrue(result.same_cells, f"at {gaps}: {result.unlike}")
                # The discovery is the statements' to leave alone.
                self.assertEqual(discovery_of((pinned.lowered,)), found)
                listed += candidates_found(found)
                least = fixture.edited(
                    pdk, TestEdits(declarations=_pinning(gaps, least=True))
                )
                self.assertEqual(discovery_of((least.lowered,)), found)
                fixed = fixture.edited(
                    pdk,
                    TestEdits(declarations=_pinning(gaps), statements=pins.statements),
                )
                result = compared(
                    Drawing.of_program(derived), Drawing.of_program(fixed), pdk
                )
                self.assertTrue(result.same_orders)
                self.assertTrue(
                    result.same_cells,
                    f"with the cuts stated too, at {gaps}: {result.unlike}",
                )
                self.assertEqual(
                    ways_taken((fixed.lowered.choices,)),
                    ways_taken((derived.lowered.choices,)),
                )
        # Each family has fixtures whose rows leave a gap to the lowering,
        # and what it compares of their discoveries is not empty, so that a
        # recording that lists nothing fails: of a family dealt a case a
        # class (`BY_CASE`), each case, as every frames case leaves its
        # rows' gaps free, even where the gaps between its frames are
        # pinned. A case that lost its free gaps fails here, not skips.
        self.assertGreater(checked, 0)
        self.assertGreater(listed, 0)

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
        for fixture, pdk in _drawn(self.family, self.case, self.pdk):
            with self.subTest(fixture=fixture.name, pdk=pdk):
                derived, found = self.baselines[fixture.name, pdk]
                native = derived.rows
                assert native is not None
                gaps = pinned_gaps(
                    chosen(
                        (derived.lowered.choices,),
                        sites=(derived.expanded.graph.sites,),
                    ),
                    native,
                )
                freed = fixture.edited(
                    pdk, TestEdits(declarations=_pinning(gaps, least=True))
                )
                self.assertEqual(discovery_of((freed.lowered,)), found)
                held += vias_held(found)
        self.assertGreater(held, 0)

    def test_fixtures_draw_the_cells_that_their_cuts_draw_stated(self) -> None:
        # With the rooms that the solve took stated alone, as reported,
        # each group's whole, two cuts by `two_cuts` and one by
        # `single_cuts`, the gaps and the orders left to the lowering, as a
        # block that states its rooms does: pins of whole choices at the
        # solve's values keep every other choice, so the solve takes the
        # orders that it took with the rooms open
        # (decisions/routing.md, "The lowering's input, the IR and
        # the statements, ...").
        for fixture, pdk in _drawn(self.family, self.case, self.pdk):
            derived, _ = self.baselines[fixture.name, pdk]
            pins = chosen(
                (derived.lowered.choices,), sites=(derived.expanded.graph.sites,)
            )
            if not pins.rooms:
                continue
            with self.subTest(fixture=fixture.name, pdk=pdk):
                alone = fixture.edited(pdk, TestEdits(statements=pins.rooms))
                result = compared(
                    Drawing.of_program(derived), Drawing.of_program(alone), pdk
                )
                self.assertTrue(
                    result.same_cells, f"with the cuts stated: {result.unlike}"
                )
                self.assertEqual(
                    orders_taken((alone.lowered.choices,)),
                    orders_taken((derived.lowered.choices,)),
                )


def _pinning(
    gaps: Gaps, *, least: bool = False
) -> Callable[[Declarations], Declarations]:
    """The edit of a case's rows' declarations that pins ``gaps`` in them,
    or with ``least`` states each at least its value (`pinned_declarations`)."""

    def pinned(declared: Declarations) -> Declarations:
        return pinned_declarations(declared, gaps, least=least)

    return pinned


def _drawn(
    family: str, case: str | None = None, pdk_name: str | None = None
) -> Iterator[tuple[fixture_goldens.Fixture, str]]:
    """Each case of ``family``, or its case ``case`` alone, with each PDK
    that it draws on, or ``pdk_name`` alone."""
    for fixture in fixture_goldens.fixtures(family):
        if case is not None and fixture.name != case:
            continue
        for pdk in fixture_goldens.PDKS:
            if pdk in fixture.pdks and pdk_name in (None, pdk):
                yield fixture, pdk


# The families with cases whose rows leave a gap to the lowering, which the
# gaps' check reads, as the pictures' list them: every case of crossings and
# widths pins its gaps. The cuts' check reads every family.
FAMILIES = (
    "capacitors",
    "dummies",
    "dummy_switches",
    "frames",
    "landings",
    "resistors",
    "rings",
)

# The cases whose drawings stand at another wire length or bounded
# edges' reach than their decide passes reached at their own points, by
# family, fixture and PDK, each lowering's two differences in nm, the drawing's
# less the decide pass's, in the order lowered (`levels_unlike`): none, as
# none of the pictures' fixtures is.
LEVELS_UNLIKE: dict[tuple[str, str, str], tuple[tuple[int, int], ...]] = {}


class LevelsUnlikeTest(unittest.TestCase):
    def test_each_listed_fixture_is_one(self) -> None:
        # So that an entry of a fixture renamed or gone shows, as no
        # family's test reads it.
        fixtures = {
            (family, f.name, pdk)
            for family in fixture_goldens.FAMILIES
            for f, pdk in _drawn(family)
        }
        self.assertLessEqual(set(LEVELS_UNLIKE), fixtures)


# The families whose cases are dealt to the shards a case and a PDK a class,
# rather than the family a class, as one class of their cases would hold a shard
# past its size: the crossings', whose two_quads alone draws for most of a
# minute, and the frames', whose 14 drawings are three frames each. Their
# checks of a family's cases hold of each case alone: the crossings leave no
# gap to the lowering, and each frames case leaves one, which it is held to,
# each compared discovery not empty.
BY_CASE = ("crossings", "frames")

for _family in fixture_goldens.FAMILIES:
    if _family in BY_CASE:
        for _fixture in fixture_goldens.fixtures(_family):
            _case = "".join(c if c.isalnum() else "_" for c in _fixture.name)
            for _pdk in _fixture.pdks:
                _name = f"DerivedGaps_{_family}_{_case}_{_pdk}"
                globals()[_name] = type(
                    _name,
                    (DerivedGapsTest,),
                    {"family": _family, "case": _fixture.name, "pdk": _pdk},
                )
        continue
    _name = "DerivedGaps_" + _family
    globals()[_name] = type(_name, (DerivedGapsTest,), {"family": _family})
del DerivedGapsTest

if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(argv=[sys.argv[0], *rest])
