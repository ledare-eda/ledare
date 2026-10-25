"""A lowering on native rows that can't hold says what room between the
rows its constraints need (routing.md, "When constraints contradict"): the
least gaps at which they hold, every row's order and x kept, or that no
gaps would. Drawn on landing_cases.py's TRACK, whose channels the picture
needs room in: a track below each row, and the tail's columns between."""

from __future__ import annotations

import copy
import dataclasses
import unittest
from collections.abc import Sequence
from functools import partial
from unittest import mock

from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import Design, lower, lowering
from ic.ledare.layout.routing.metric import ConstraintError, Room, RowGap
from ic.ledare.layout.routing.pictures import draw, expand
from ic.ledare.layout.routing.pictures.expansion import _by_line
from ic.ledare.layout.routing.pictures.landing_cases import CASES
from ic.ledare.pdk import pdk as pdks

_CASE = CASES["track"]

# The least gaps that the picture draws in, between the upper row and the
# tail and between the tail and vss's tap, in nm.
_LEAST = {"gf180mcuD": (395, 445), "sky130A": (495, 500)}


def _placed(pdk: pdks.Pdk, gaps: Sequence[int]) -> tuple[Layout, NativeRows]:
    layout = Layout(_CASE.block(pdk), pdk)
    native = layout.place_rows(
        row("M1 | M1", name="upper", sd="down"),
        row("M5 M0 | M0 M5", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )
    return layout, native


def _draw(pdk: pdks.Pdk, gaps: Sequence[int]) -> Layout:
    layout, native = _placed(pdk, gaps)
    expansion = expand(_CASE.routing(), native, name="track", symmetry=_CASE.symmetry)
    draw(layout, expansion, native)
    layout.finish()
    return layout


def _refused(
    test: unittest.TestCase, pdk: pdks.Pdk, gaps: Sequence[int]
) -> ConstraintError:
    with test.assertRaises(ConstraintError) as caught:
        _draw(pdk, gaps)
    return caught.exception


class RoomTest(unittest.TestCase):
    def test_rows_too_near_report_the_least_gaps_that_fit(self) -> None:
        # Placed as near as the rules let them, the rows leave the tracks
        # no room; the error gives the least gaps that the constraints
        # need, as placed, which the picture then draws in.
        for name in _LEAST:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                error = _refused(self, pdk, (0, 0))
                assert error.room is not None and error.room.gaps is not None
                _, native = _placed(pdk, (0, 0))
                upper, tail, vss = native.rows
                placed = (
                    upper.envelope.y0 - tail.envelope.y1,
                    tail.envelope.y0 - vss.envelope.y1,
                )
                self.assertEqual(
                    error.room.gaps,
                    (
                        RowGap("upper", "tail", placed[0], _LEAST[name][0]),
                        RowGap("tail", "vss", placed[1], _LEAST[name][1]),
                    ),
                )
                least = _LEAST[name]
                self.assertTrue(
                    str(error).endswith(
                        "\nMore room between the rows would let them all hold, at "
                        f"the least upper to tail {least[0]} nm (placed {placed[0]}) "
                        f"and tail to vss {least[1]} nm (placed {placed[1]}): "
                        f"Layout.place_rows's gaps=[{least[0]}, {least[1]}] nm, top "
                        "to bottom."
                    ),
                    str(error),
                )
                _draw(pdk, _LEAST[name])

    def test_a_grid_step_less_needs_that_step(self) -> None:
        # Each gap a grid step narrower than the least: the error asks for
        # the step back, between those two rows alone.
        for name, least in _LEAST.items():
            pdk = pdks.load(name)
            grid = pdk.descriptor.grid_nm
            for i, pair in enumerate((("upper", "tail"), ("tail", "vss"))):
                with self.subTest(pdk=name, between=pair):
                    gaps = list(least)
                    gaps[i] -= grid
                    error = _refused(self, pdk, gaps)
                    assert error.room is not None and error.room.gaps is not None
                    wider = [
                        (g.upper, g.lower, g.least - g.placed)
                        for g in error.room.gaps
                        if g.least > g.placed
                    ]
                    self.assertEqual(wider, [(*pair, grid)])

    def test_the_room_is_found_once_it_is_asked_for(self) -> None:
        # Finding the room is a solve of its own, which a caller that
        # recovers from the error, as draw does by turning orders, doesn't
        # pay for: the lowering finds it when the error's room or its
        # message is asked for, once.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        expansion = expand(
            _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
        )
        with mock.patch.object(lowering, "_room", wraps=lowering._room) as found:
            with self.assertRaises(ConstraintError) as caught:
                lower(
                    layout,
                    expansion.graph,
                    native.pins,
                    native.objects,
                    native.object_layers,
                )
            self.assertEqual(found.call_count, 0)
            self.assertIn("More room between the rows", str(caught.exception))
            self.assertIsNotNone(caught.exception.room)
            self.assertEqual(found.call_count, 1)

    def test_a_conflict_across_x_says_nothing_of_the_rows(self) -> None:
        # Two vias at the tail's outer drains, the right one ordered left
        # of the left one: no gap between the rows moves either, so the
        # error lists the conflict alone, as before rows reported room.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        tail = native.row(native.rows[1].declaration)
        left, right = (tail.sources("tail", kind="sd")[i] for i in (0, -1))
        d = Design("across")
        vias = []
        for side, source in (("left", left), ("right", right)):
            pin = d.pin(f"{side}_pin", source=source)
            via = d.via(f"{side}_via", bottom="m1", top="m2", at=pin)
            vias.append(via)
        d.wire("link", vias[0], vias[1], layer="m2", direction="right")
        d.order("crossed", "left_to_right", [vias[1], vias[0]])
        with self.assertRaises(ConstraintError) as caught:
            lower(layout, d.finish().graph(), native.pins, native.objects)
        self.assertIsNone(caught.exception.room)
        self.assertNotIn("room", str(caught.exception))

    def test_where_no_gaps_would_do_the_error_says_so(self) -> None:
        # A via on the tail's drain ordered above the tail's own bound:
        # moving rows apart moves the via with its row.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        tail = native.rows[1]
        (source, *_) = tail.sources("tail", kind="sd")
        d = Design("within")
        via = d.via("via", bottom="m1", top="m2", at=d.pin("pin", source=source))
        d.wire(
            "stub", via, d.junction("end", layer="m2"), layer="m2", direction="right"
        )
        d.order("above", "bottom_to_top", [d.obstacle(tail.obstacle), via])
        with self.assertRaises(ConstraintError) as caught:
            lower(layout, d.finish().graph(), native.pins, native.objects)
        room = caught.exception.room
        assert room is not None
        self.assertIsNone(room.gaps)
        self.assertTrue(
            str(caught.exception).endswith(
                "\nMore room between the rows wouldn't let them all hold."
            )
        )

    def test_a_room_by_line_that_cant_be_found_is_said(self) -> None:
        # Where draw's turns fail too, its error's room is that of the
        # orders by line (_by_line); a fault in finding that is said too.
        def broken() -> Room | None:
            raise KeyError("$row.tail")

        turning = ConstraintError("turned", None, broken)
        later = ConstraintError("x conflict", None, partial(_by_line, turning))
        self.assertIsNone(later.room)
        self.assertEqual(
            str(later),
            "x conflict\nThe room between the rows that they need couldn't be "
            "found: KeyError: '$row.tail'",
        )

    def test_the_cells_edges_move_with_the_rows_at_the_top_and_bottom(self) -> None:
        # A wire from the upper row's gate up to the cell's top edge, and one
        # from vss's rail down to its bottom edge: each edge is beyond what
        # is drawn before the lowering, which the top row, upper, and the
        # bottom one, vss, set, so the lowering states each from that row's
        # offset. (The edges bound nothing that the room's solve minimises,
        # so where they stand changes no room: this pins what moves with
        # the rows.)
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (600, 600))
        upper, _, vss = native.rows
        assert vss.rail is not None
        (gate, *_) = upper.sources("x", kind="gate")
        d = Design("edges")
        up = d.access("up", d.pin("gate", source=gate), layer="m2", side="up")
        d.wire(
            "to_top",
            up.landing,
            d.boundary("top", layer="m2", side="top"),
            layer="m2",
            direction="up",
        )
        rail = d.via(
            "rail_via", bottom="m1", top="m2", at=d.pin("rail", source=vss.rail.name)
        )
        d.wire(
            "to_bottom",
            rail,
            d.boundary("bottom", layer="m2", side="bottom"),
            layer="m2",
            direction="down",
        )
        made: list[lowering._Made] = []
        lowering._lower(
            layout, d.finish().graph(), native.pins, native.objects, None, made
        )
        stated = [
            (arguments[0], arguments[1])
            for method, arguments in made[0][0].added
            if method == "add" and "shapes drawn before" in str(arguments[3])
        ]
        self.assertEqual(
            sorted(stated), [("$bottom", "$row.vss"), ("$row.upper", "$top")]
        )

    def test_the_latch_up_distance_keeps_the_rows_within_reach_of_their_tap(
        self,
    ) -> None:
        # With a latch-up distance just short of what the upper row is from
        # vss's tap at the least gaps, those gaps would put the row out of
        # reach, and no others fit; with that distance, they do.
        pdk = pdks.load("gf180mcuD")
        _, native = _placed(pdk, _LEAST[pdk.name])
        upper, _, vss = native.rows
        # From the middle of the tap to the far edge of the row's diffusion.
        far = upper.active.y1 - vss.active.cy
        for limit, fits in ((far - pdk.descriptor.grid_nm, False), (far, True)):
            with self.subTest(limit=limit):
                descriptor = copy.deepcopy(pdk.descriptor)
                descriptor.layout.max_tap_distance_nm = limit
                varied = dataclasses.replace(pdk, descriptor=descriptor)
                error = _refused(self, varied, (0, 0))
                assert error.room is not None
                if fits:
                    assert error.room.gaps is not None
                    self.assertEqual(
                        tuple(g.least for g in error.room.gaps), _LEAST[pdk.name]
                    )
                else:
                    self.assertIsNone(error.room.gaps)


if __name__ == "__main__":
    unittest.main()
