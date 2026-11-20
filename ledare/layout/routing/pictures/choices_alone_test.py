"""Pins of whole choices keep every other choice
(decisions/authored_routing.md, "The lowering's input, the IR and the
statements, ..."), on some of Ledare's picture fixtures: each drawn, then
again with each whole choice that its solve made stated alone at the value
that the solve took, as its lowering reported it pinned (derived_gaps.py's
`chosen`, routing/pins.py's `pinning`), every other left to the lowering,
each compared with the first, cell for cell: a group's room (`two_cuts`,
or `single_cuts` at each of its vias), an open order (`order`) and a gap
between its rows or its frames (pinned). derived_gaps_test.py pins them
all together on every fixture, as framework_tests/derived_gaps_test.py
does the blocks'; this pins each alone, which costs a draw a choice, on
the fixtures whose solve gives a group of several vias one cut's room,
which a statement of single cuts splits into a choice of one via each
(`one_cut`), on frames with gaps between their rows and between them and
orders, and on stacks of rows with gaps that the lowering may widen."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Sequence

from ledare.layout.layout import Layout, Stated
from ledare.layout.routing.pictures import fixture_goldens
from ledare.layout.routing.pictures.derived_gaps import (
    Gaps,
    chosen,
    compared,
    orders_taken,
    pinned_gaps,
    stated,
    ways_taken,
)
from ledare.layout.routing.pins import Pins
from ledare.layout.techniques import SingleCuts
from tools.python import sharded_unittest

# Each case: a fixture's family and name, a PDK, whether its solve gives a
# group of several vias one cut's room, which the test checks it still
# does, and the kinds of its choices that it states alone, one case a class
# of its fixture and PDK. Frames top on sky130A's open orders alone, a draw
# each; each gap of top, wide and level,
# between rows and between frames, and of the capacitors' stacks, pinned
# alone, as the decide pass finds its orders and the arrays' rule's vias
# with every gap free (decisions/authored_routing.md, "The lowering's
# input, the IR and the statements, ...").
EVERY = frozenset({"groups", "orders", "gaps"})
# A common multiple of 4, 6 and 8 gives each candidate shard count an equal
# share of every kind's buckets, including the 99-order frame case. Discovery
# needs no draw; each bucket strides over the choices that chosen() returns.
CHOICE_BUCKETS = 24
# The last field pins the active inventory (rooms, orders, free gaps). A
# changed solve must not silently remove the individual-choice coverage. On
# gf180mcuD the rooms of the end pads add orders' candidates of their own
# (decisions/authored_routing.md, "The lowering keeps the room of the end
# pad ..."): the latch's 53 to 113 (119 before the rooms read the metal at
# G13's far stations), the mirrored frames' 0 to 5.
CASES = (
    ("crossings", "latch", "gf180mcuD", True, EVERY, (12, 113, 0)),
    ("crossings", "latch", "sky130A", True, EVERY, (12, 53, 0)),
    ("frames", "mirrored gaps=auto", "gf180mcuD", False, EVERY, (10, 5, 3)),
    ("frames", "mirrored gaps=auto", "sky130A", False, EVERY, (10, 8, 3)),
    ("frames", "bottom gaps=at_least_2500_1000", "sky130A", False, EVERY, (27, 31, 9)),
    (
        "frames",
        "top gaps=auto",
        "sky130A",
        False,
        frozenset({"orders", "gaps"}),
        (0, 99, 9),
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
    derived: Layout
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
        cls.pins = chosen(cls.derived)
        native = cls.derived.native_rows
        assert native is not None
        cls.gaps = pinned_gaps(cls.pins, native)
        cls.ways = ways_taken(cls.derived)
        cls.orders = orders_taken(cls.derived)

    def assert_drawn_alike(
        self,
        what: str,
        statements: Sequence[Stated] = (),
        only: int | None = None,
    ) -> Layout:
        """The fixture drawn with ``statements``, a room's or an order's, or
        the gap at place ``only``, stated alone (`stated`), its cell the one
        that the fixture draws open, and the ways of the cuts and the orders
        that its solve took those that the open solve took."""
        with stated(
            self.gaps,
            statements,
            pin=only is not None,
            only=only,
        ) as changed:
            alone = self.fixture.drawn(self.pdk)
        self.assertEqual(len(changed), 1, f"{what}: {changed}")
        result = compared(self.derived, alone, self.pdk)
        self.assertTrue(result.same_cells, f"{what} stated alone: {result.unlike}")
        self.assertEqual(ways_taken(alone), self.ways, what)
        self.assertEqual(orders_taken(alone), self.orders, what)
        return alone

    def stating(self, kind: str) -> None:
        """Skip the test unless the case states its choices of ``kind``
        alone."""
        if kind not in self.kinds:
            self.skipTest(f"the case states its {', '.join(sorted(self.kinds))} alone")

    def free_gaps(self) -> tuple[int, ...]:
        native = self.derived.native_rows
        assert native is not None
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
    sharded_unittest.main(by_test=True)
