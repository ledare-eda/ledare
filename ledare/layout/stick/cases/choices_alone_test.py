# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Pins of whole choices keep every other choice
(decisions/routing.md, "The lowering's input, the IR and the
statements, ..."), on some of Ledare's cases on Stick (fixture_goldens.py),
as the pictures' choices_alone_test.py holds their fixtures: each drawn, then
again with each whole choice that its solve made stated alone at the value
that the solve took, as its lowering reported it pinned (derived_gaps.py's
`chosen`, routing/pins.py's `pinning`), every other left to the lowering,
each compared with the first, cell for cell: a group's room (`two_cuts`,
or `single_cuts` at each of its vias), an open order (`order`) and a gap
between its rows or its frames (pinned). derived_gaps_test.py pins them
all together on every fixture, as framework_tests/private/derived_gaps_test.py
does the blocks'; this pins each alone, which costs a draw a choice, on
the fixtures whose solve gives a group of several vias one cut's room,
which a statement of single cuts splits into a choice of one via each
(`one_cut`), on frames with gaps between their rows and between them and
orders, and on stacks of rows with gaps that the lowering may widen.

Its cases are the pictures' list's, each with its inventory measured anew
on the case (proposals/done/stick_blocks.md, 7d); choices_alone_sharding_test.py
holds that the buckets deal every choice to one shard. Each is drawn by the
drawing program (`Fixture.drawn`), and again with a choice stated, or a
gap pinned in its rows' declarations, by the same steps with the program's
data edited between them (`Fixture.edited`), which must have drawn with
the gap pinned or the choice stated (`assert_requested`), as a drawing that
missed the edit draws the cell that the test expects. Its arguments give the
diagrams, Stick's programs and the drawing program
(fixture_goldens.configured).
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Callable, Sequence

from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits
from ledare.layout.routing.derived_gaps import (
    Drawing,
    Gaps,
    chosen,
    compared,
    orders_taken,
    pinned_declarations,
    pinned_gaps,
    ways_taken,
)
from ledare.layout.routing.lowering.rows import Rows
from ledare.layout.routing.pins import Pins
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Ordered, SingleCuts, Stated, TwoCuts
from ledare.layout.stick.cases import fixture_goldens
from third_party.python import sharded_unittest

# Each case: a fixture's family and name, a PDK, whether its solve gives a
# group of several vias one cut's room, which the test checks it still
# does, and the kinds of its choices that it states alone, one case a class
# of its fixture and PDK. Frames top on sky130A's open orders alone, a draw
# each; each gap of top, wide and level,
# between rows and between frames, and of the capacitors' stacks, pinned
# alone, as the decide pass finds its orders and the arrays' rule's vias
# with every gap free (decisions/routing.md, "The lowering's
# input, the IR and the statements, ...").
EVERY = frozenset({"groups", "orders", "gaps"})
# A common multiple of 4, 6 and 8 gives each candidate shard count an equal
# share of every kind's buckets, including the 99-order frame case. Discovery
# needs no draw; each bucket strides over the choices that chosen() returns.
CHOICE_BUCKETS = 24
# The last field pins the active inventory (rooms, orders, free gaps),
# measured on each case. A changed solve must not silently remove the
# individual-choice coverage.
CASES = (
    ("crossings", "latch", "gf180mcuD", True, EVERY, (14, 134, 0)),
    ("crossings", "latch", "sky130A", True, EVERY, (14, 134, 0)),
    ("frames", "mirrored gaps=auto", "gf180mcuD", False, EVERY, (14, 28, 3)),
    ("frames", "mirrored gaps=auto", "sky130A", False, EVERY, (14, 33, 3)),
    ("frames", "bottom gaps=at_least_2500_1000", "sky130A", False, EVERY, (27, 203, 9)),
    (
        "frames",
        "top gaps=auto",
        "sky130A",
        False,
        frozenset({"orders", "gaps"}),
        (0, 110, 9),
    ),
    ("frames", "top gaps=auto", "gf180mcuD", False, frozenset({"gaps"}), (0, 0, 9)),
    ("frames", "wide gaps=auto", "gf180mcuD", False, frozenset({"gaps"}), (0, 0, 9)),
    ("frames", "wide gaps=auto", "sky130A", False, frozenset({"gaps"}), (0, 0, 9)),
    ("frames", "level gaps=auto", "gf180mcuD", False, frozenset({"gaps"}), (0, 0, 9)),
    ("frames", "level gaps=auto", "sky130A", False, frozenset({"gaps"}), (0, 0, 9)),
    ("capacitors", "over", "gf180mcuD", False, frozenset({"gaps"}), (0, 0, 1)),
    ("capacitors", "over", "sky130A", False, frozenset({"gaps"}), (0, 0, 1)),
    ("capacitors", "among", "gf180mcuD", False, frozenset({"gaps"}), (0, 0, 4)),
    ("capacitors", "among", "sky130A", False, frozenset({"gaps"}), (0, 0, 4)),
)


def _rows_of(drawn: diagram_drawer.DrawnLayout) -> Rows:
    """The rows that the drawing program drew `drawn` on, in the lowering's
    own types (`DrawnLayout.rows`), of a case that places rows."""
    rows = drawn.rows
    assert rows is not None, "a case that places rows"
    return rows


class ChoicesAloneTest(unittest.TestCase):
    """A case's fixture drawn, and again with each of its choices stated
    alone."""

    family: str
    name: str
    pdk: str
    several_at_one: bool
    kinds: frozenset[str]
    counts: tuple[int, int, int]
    fixture: fixture_goldens.Fixture
    derived: diagram_drawer.DrawnLayout
    pins: Pins
    gaps: Gaps
    ways: dict[str, str]
    orders: list[str]

    @classmethod
    def setUpClass(cls) -> None:
        cls.fixture = next(
            f for f in fixture_goldens.fixtures(cls.family) if f.name == cls.name
        )
        cls.derived = cls.fixture.drawn(cls.pdk)
        lowered_choices = (cls.derived.lowered.choices,)
        cls.pins = chosen(lowered_choices, sites=(cls.derived.expanded.graph.sites,))
        cls.gaps = pinned_gaps(cls.pins, _rows_of(cls.derived))
        cls.ways = ways_taken(lowered_choices)
        cls.orders = orders_taken(lowered_choices)

    def assert_drawn_alike(
        self,
        what: str,
        statements: Sequence[Stated] = (),
        only: int | None = None,
    ) -> diagram_drawer.DrawnLayout:
        """The fixture drawn with ``statements``, a room's or an order's, or
        the gap at place ``only`` pinned in its rows' declarations
        (`pinned_declarations`), alone (`Fixture.edited`), its cell the one
        that the fixture draws open, and the ways of the cuts and the orders
        that its solve took those that the open solve took."""
        gaps = self.gaps

        def pinned(declared: Declarations) -> Declarations:
            return pinned_declarations(declared, gaps, only=only)

        edits = TestEdits(
            declarations=pinned if only is not None else None, statements=statements
        )
        alone = self.fixture.edited(self.pdk, edits)
        self.assert_requested(what, alone, statements, only)
        result = compared(
            Drawing.of_program(self.derived), Drawing.of_program(alone), self.pdk
        )
        self.assertTrue(result.same_cells, f"{what} stated alone: {result.unlike}")
        choices = (alone.lowered.choices,)
        self.assertEqual(ways_taken(choices), self.ways, what)
        self.assertEqual(orders_taken(choices), self.orders, what)
        return alone

    def assert_requested(
        self,
        what: str,
        alone: diagram_drawer.DrawnLayout,
        statements: Sequence[Stated],
        only: int | None,
    ) -> None:
        """That ``alone`` drew with what was asked of it: the gap at place
        ``only`` pinned in its rows as placed, a room of ``statements``
        stated at each via that it names and an order stated, as its
        lowering reported them, which the open drawing reports as its
        solve's choices (`chosen`), so that a drawing that missed the edit,
        whose cell is the open one, fails."""
        if only is not None:
            native = _rows_of(alone)
            self.assertFalse(
                (*native.free, *native.frames_free)[only],
                f"{what} isn't pinned in the rows as placed",
            )
        choices = alone.lowered.choices
        stated_vias = {v.via for r in choices.rooms if r.stated for v in r.vias}
        stated_orders = [o.order for o in choices.orders if o.stated]
        for statement in statements:
            if isinstance(statement, SingleCuts | TwoCuts):
                missing = sorted(set(statement.at) - stated_vias)
                self.assertFalse(missing, f"{what}: {missing} not reported stated")
            elif isinstance(statement, Ordered):
                self.assertIn(statement, stated_orders, f"{what} not reported stated")
            else:
                self.fail(f"{what}: neither a room nor an order")

    def stating(self, kind: str) -> None:
        """Skip the test unless the case states its choices of ``kind``
        alone."""
        if kind not in self.kinds:
            self.skipTest(f"the case states its {', '.join(sorted(self.kinds))} alone")

    def free_gaps(self) -> tuple[int, ...]:
        native = _rows_of(self.derived)
        return tuple(i for i, f in enumerate((*native.free, *native.frames_free)) if f)

    def test_choice_inventory(self) -> None:
        self.assertEqual(
            tuple(
                len(choices) if kind in self.kinds else 0
                for kind, choices in (
                    ("groups", self.pins.rooms),
                    ("orders", self.pins.orders),
                    ("gaps", self.free_gaps()),
                )
            ),
            self.counts,
            "active choices (groups, orders, gaps)",
        )

    def check_groups(self, bucket: int) -> None:
        self.stating("groups")
        # Each room that no statement gave, a group's whole, as its
        # statement pins it, `two_cuts` or `single_cuts` at its vias.
        rooms = self.pins.rooms
        self.assertTrue(rooms)
        self.assertEqual(
            any(isinstance(r, SingleCuts) and len(r.at) > 1 for r in rooms),
            self.several_at_one,
        )
        for i in range(bucket, len(rooms), CHOICE_BUCKETS):
            room = rooms[i]
            with self.subTest(choice=i, room=str(room)):
                self.assert_drawn_alike(str(room), (room,))

    def check_orders(self, bucket: int) -> None:
        self.stating("orders")
        # Each open order that no statement gave, as reported: the order
        # stated is held at its side among the open orders, which are
        # found without it (`_held_open`), so the solve takes every order
        # that it took open, the stated one too.
        taken = self.pins.orders
        if not taken:
            self.skipTest("the fixture's solve leaves no order open")
        for i in range(bucket, len(taken), CHOICE_BUCKETS):
            order = taken[i]
            with self.subTest(choice=i, order=str(order)):
                self.assert_drawn_alike(str(order), (order,))

    def check_gaps(self, bucket: int) -> None:
        self.stating("gaps")
        free = self.free_gaps()
        if not free:
            self.skipTest("the fixture pins its gaps")
        for i in free[bucket::CHOICE_BUCKETS]:
            with self.subTest(gap=i):
                self.assert_drawn_alike(f"gap {i}", only=i)


def _bucket_test[Case: unittest.TestCase](
    check: Callable[[Case, int], None], bucket: int
) -> Callable[[Case], None]:
    def test(self: Case) -> None:
        check(self, bucket)

    return test


for _kind in sorted(EVERY):
    for _bucket in range(CHOICE_BUCKETS):
        setattr(
            ChoicesAloneTest,
            f"test_each_{_kind}_bucket_{_bucket:02d}",
            _bucket_test(getattr(ChoicesAloneTest, "check_" + _kind), _bucket),
        )


for _family, _name, _pdk, _several, _kinds, _counts in CASES:
    _class = "ChoicesAlone_" + "_".join(
        "".join(c if c.isalnum() else "_" for c in part)
        for part in (_family, _name, _pdk)
    )
    # A fixture and PDK listed twice would replace the first case's class.
    assert _class not in globals(), f"{_class} is listed twice"
    globals()[_class] = type(
        _class,
        (ChoicesAloneTest,),
        {
            "family": _family,
            "name": _name,
            "pdk": _pdk,
            "several_at_one": _several,
            "kinds": _kinds,
            "counts": _counts,
        },
    )
del ChoicesAloneTest

if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    # A target a family (`--family=...`), so that each shard draws the
    # baselines of its family's classes alone, as a shard that deals the
    # tests of every class draws every class's: the module's other classes
    # dropped before the tests are found.
    # And a target a case where a family's draws are many (`--case=...`, the
    # case's name's first word, as the gaps that a frames case's name gives
    # follow a space).
    families = [a.removeprefix("--family=") for a in rest if a.startswith("--family=")]
    names = [a.removeprefix("--case=") for a in rest if a.startswith("--case=")]
    rest = [a for a in rest if not a.startswith(("--family=", "--case="))]
    for _name in [n for n in globals() if n.startswith("ChoicesAlone_")]:
        found = globals()[_name]
        if (families and found.family not in families) or (
            names and found.name.split()[0] not in names
        ):
            del globals()[_name]
    # The loop's last class would be found as a test of the module's too.
    del found
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
