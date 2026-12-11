# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""derived_gaps.py's `orders_within`, which `compared` asks whether the
drawing at stated gaps took an order that the drawing at derived gaps
didn't (`Compared.same_orders`), on orders written by hand: a lowering may
report one pair and relation more than once, on different layers, and each
of its scopes counts, whatever the order of the records; its
`pinned_declarations`, which pins the gaps in the rows' declarations, on
declarations written by hand; and its `unstated_alike`, which `compared`
compares two drawings' cells by, on cells written by hand."""

from __future__ import annotations

import unittest

from ledare.layout import cell_pb2
from ledare.layout.choices import Choices, RoomTaken, RoomVia
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.derived_gaps import (
    CHOSEN,
    Gaps,
    chosen,
    orders_within,
    pinned_declarations,
    unstated_alike,
)
from ledare.layout.rows.declarations_pb2 import Declarations, StatedGap
from ledare.layout.statements import Ordered, two_cuts


def below(*layers: str) -> Ordered:
    return Ordered("a", "b", "below", layers)


class OrdersWithinTest(unittest.TestCase):
    def test_an_order_within_any_scope_of_its_pair(self) -> None:
        # The last record of the pair is the narrower scope: the wider
        # one still holds the order taken.
        among = [below("m2", "m3"), below("m2")]
        self.assertTrue(orders_within([below("m2", "m3")], among))
        self.assertTrue(orders_within([below("m2", "m3")], among[::-1]))

    def test_an_order_on_a_layer_that_no_scope_holds(self) -> None:
        # m4 is new, though the pair's last record, m3, is held.
        among = [below("m2"), below("m3")]
        for taken in ([below("m4"), below("m3")], [below("m3"), below("m4")]):
            with self.subTest(taken=taken):
                self.assertFalse(orders_within(taken, among))
                self.assertFalse(orders_within(taken, among[::-1]))

    def test_an_empty_scope_holds_every_layer(self) -> None:
        self.assertTrue(orders_within([below("m4")], [below("m2"), below()]))
        self.assertTrue(orders_within([below()], [below()]))
        # Every layer isn't within some of them.
        self.assertFalse(orders_within([below()], [below("m2", "m3")]))

    def test_another_pair_or_relation_is_another_order(self) -> None:
        among = [below("m2")]
        self.assertFalse(orders_within([Ordered("b", "a", "below", ("m2",))], among))
        self.assertFalse(orders_within([Ordered("a", "b", "above", ("m2",))], among))
        self.assertTrue(orders_within([], among))


def _declared(
    *frames: list[StatedGap], between: list[StatedGap] | None = None
) -> Declarations:
    """Declarations of `frames`, each its rows' gaps as stated, its rows
    left out, which `pinned_declarations` doesn't read; and the gaps between
    the frames, `between`, where some are named. A frame of no name where
    `between` is None, as `place_rows` declares its rows."""
    out = Declarations()
    for i, gaps in enumerate(frames):
        frame = out.frames.add(name="" if between is None else f"f{i}")
        frame.gaps.extend(gaps)
    out.gaps.extend(between or [])
    return out


def _gaps(declared: Declarations) -> list[list[str]]:
    """Each frame's gaps, then the frames', each as its oneof's text."""

    def text(gaps: list[StatedGap]) -> list[str]:
        return [
            f"{g.WhichOneof('gap')}={getattr(g, g.WhichOneof('gap'))}" for g in gaps
        ]

    return [*(text(list(f.gaps)) for f in declared.frames), text(list(declared.gaps))]


class PinnedDeclarationsTest(unittest.TestCase):
    def test_one_frames_gaps_are_pinned_without_their_statements(self) -> None:
        # Every gap pinned, the one stated at least too, and none names the
        # statement that stated it.
        declared = _declared(
            [StatedGap(at_least=0), StatedGap(at_least=300, source="a.stk:3")]
        )
        pinned = pinned_declarations(declared, Gaps(((400, 500),), None, True))
        self.assertEqual(_gaps(pinned), [["nm=400", "nm=500"], []])
        self.assertEqual([g.source for g in pinned.frames[0].gaps], ["", ""])
        self.assertEqual(_gaps(declared), [["at_least=0", "at_least=300"], []])

    def test_frames_and_the_gaps_between_them_are_pinned(self) -> None:
        declared = _declared([], [StatedGap(at_least=0)], between=[])
        pinned = pinned_declarations(declared, Gaps(((), (700,)), (900,), True))
        self.assertEqual(_gaps(pinned), [[], ["nm=700"], ["nm=900"]])

    def test_only_one_gap_pinned_keeps_the_others_as_declared(self) -> None:
        # Places count each frame's rows' gaps in turn, then the frames':
        # the second frame's second gap is place 2, an omitted one auto.
        declared = _declared([StatedGap(nm=100)], [StatedGap(at_least=50)], between=[])
        pinned = pinned_declarations(
            declared, Gaps(((400,), (600, 650)), (900,), True), only=2
        )
        self.assertEqual(
            _gaps(pinned), [["nm=100"], ["at_least=50", "nm=650"], ["at_least=0"]]
        )

    def test_least_states_each_gap_at_least_its_value(self) -> None:
        declared = _declared([StatedGap(nm=100), StatedGap(nm=200)])
        pinned = pinned_declarations(
            declared, Gaps(((400, 500),), None, True), least=True
        )
        self.assertEqual(_gaps(pinned), [["at_least=400", "at_least=500"], []])


def _cut(via: str, x0: int) -> cell_pb2.NamedCut:
    return cell_pb2.NamedCut(
        via=via,
        cut=cell_pb2.Shape(
            layer="via1", net="a", rect=cell_pb2.Rect(x0=x0, y0=0, x1=x0 + 10, y1=10)
        ),
    )


def _library(pinned: bool, child_x0: int) -> cell_pb2.Library:
    """A parent whose via `v1` drew a cut alone, stated by `chosen` where
    ``pinned``, beside a child whose own via of that name drew one at
    ``child_x0``."""
    top = cell_pb2.Cell(name="top")
    top.geometry.named_cuts.append(_cut("v1", 0))
    if pinned:
        top.geometry.single_cuts.add(nets=["a"], why=CHOSEN, at=["v1"])
    child = cell_pb2.Cell(name="child")
    child.geometry.named_cuts.append(_cut("v1", child_x0))
    return cell_pb2.Library(top="top", cells=[top, child])


class UnstatedAlikeTest(unittest.TestCase):
    def test_a_chosen_via_s_records_go_in_its_own_cell_alone(self) -> None:
        derived, pinned = unstated_alike(_library(False, 100), _library(True, 100))
        self.assertEqual(derived, pinned)
        self.assertEqual(len(derived.cells[0].geometry.named_cuts), 0)
        self.assertEqual(len(derived.cells[1].geometry.named_cuts), 1)
        # A child's record that moved is a difference, whatever its name.
        derived, pinned = unstated_alike(_library(False, 100), _library(True, 200))
        self.assertNotEqual(derived, pinned)


def _site_with_via(site_name: str, alt_name: str, via_name: str) -> graph_pb2.Site:
    alt = graph_pb2.Alternative(
        name=alt_name,
        nodes=[graph_pb2.Node(via=graph_pb2.Via(name=via_name))],
    )
    return graph_pb2.Site(name=site_name, alternatives=[alt])


def _room(choice: str, via: str, way: str) -> RoomTaken:
    return RoomTaken(
        choice,
        (RoomVia(via, "n", frozenset({"via1"})),),
        way,
        "auto",
        choice,
        False,
    )


class ChosenTest(unittest.TestCase):
    def test_each_lowering_uses_its_own_sites_for_private_items(self) -> None:
        # Two lowerings both choose ("s", "alt"), but their graphs declare
        # different private vias ("v_first" in the first, "v_second" in the
        # second). Each lowering's own private via is omitted while the other
        # lowering's name — public in this lowering — is pinned.
        sites_first = (_site_with_via("s", "alt", "v_first"),)
        sites_second = (_site_with_via("s", "alt", "v_second"),)
        first = Choices(
            rooms=(
                _room("r1", "v_first", "x"),
                _room("r2", "v_second", "x"),
            ),
            sites=(("s", "alt"),),
        )
        second = Choices(
            rooms=(
                _room("r3", "v_second", "y"),
                _room("r4", "v_first", "y"),
            ),
            sites=(("s", "alt"),),
        )
        pins = chosen((first, second), sites=(sites_first, sites_second))
        self.assertEqual(
            pins.rooms,
            (two_cuts("v_second", along="x"), two_cuts("v_first", along="y")),
        )

    def test_mismatched_sites_length_raises(self) -> None:
        sites = (_site_with_via("s", "alt", "v_first"),)
        with self.assertRaises(ValueError):
            chosen((Choices(), Choices()), sites=(sites,))


if __name__ == "__main__":
    unittest.main()
