# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the landings' cases on Stick draw (landings_*.stk), as the pictures'
landings_test.py and track_landings_test.py hold their pictures
(stick_blocks.md, 7e5): landings on a rail between its straps, ordered
against none of them, over a strap its pad the rail's, near one needing no
space from it, and beyond the rail's ends, the rail's m1 taken on to each
landing and the edge as tall as the rail; and a landing on a collector's
track, where its column stands, its cut on a contact's where vias stack,
refused where a process doesn't stack them, and what the lowering refuses
of a landing on no track.

Each test draws its case by the drawing program (`Fixture.drawn`, or
`Fixture.edited` with `TestEdits` where it varies the expansion or PDK) and
reads `DrawnLayout.lowered`, `DrawnLayout.lowered_rows`, `DrawnLayout.expanded`
and `DrawnLayout.cell`, or `DrawingRefused`.

Usage: landings_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
    --draw=<rlocation>
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Sequence
from dataclasses import replace

from ledare.layout.cell import Shape
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import graph as core
from ledare.layout.routing import graph_messages
from ledare.layout.rows import placed_pb2
from ledare.layout.statements import SingleCuts
from ledare.layout.statements_messages import message_of
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from third_party.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")


def _case(name: str) -> fixture_goldens.Fixture:
    """The landings' case ``name``."""
    (found,) = (f for f in fixture_goldens.fixtures("landings") if f.name == name)
    return found


def _rail(rows: placed_pb2.Rows | None) -> Rect:
    """The tap row's rail, read from the program's `--lowered-rows`."""
    assert rows is not None
    (rail,) = [r.rail for r in rows.rows if r.HasField("rail")]
    r = rail.shape.rect
    return Rect(r.x0, r.y0, r.x1, r.y1)


def _points(drawing: diagram_drawer.DrawnLayout) -> dict[str, tuple[int, int]]:
    """Where the lowering put each of the graph's points, by name."""
    return {name: (x, y) for name, x, y in drawing.lowered.points}


def _xs(at: dict[str, tuple[int, int]], prefix: str) -> list[int]:
    """The x of every point whose name starts with ``prefix``."""
    return sorted(x for name, (x, _) in at.items() if name.startswith(prefix))


def _rects(shapes: Sequence[tuple[str, Shape]], owner: str, layer: str) -> list[Rect]:
    return [s.rect for o, s in shapes if o == owner and s.layer == layer]


class RailLandingsTest(unittest.TestCase):
    def test_between_the_straps_it_is_ordered_against_none_of_them(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                graph = graph_messages.graph_of_message(
                    _case("between").drawn(pdk).expanded.graph
                )
                landings = {
                    n.name: n
                    for n in graph.nodes
                    if isinstance(n, core.Via)
                    and n.name in ("v_pin@taps", "w_pin@taps")
                }
                # Each on a pin of the rail, whose window holds its pad.
                self.assertEqual(sorted(landings), ["v_pin@taps", "w_pin@taps"])
                self.assertTrue(all(n.at for n in landings.values()))
                self.assertFalse(
                    [
                        o
                        for o in graph.orders
                        if any(item in landings for item in o.items)
                        and any("strap" in item for item in o.items)
                    ]
                )

    def test_the_landings_stand_between_the_straps(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                at = _points(_case("between").drawn(pdk))
                straps = _xs(at, "tail.vss.sd.")
                for landing in ("v_pin@taps", "w_pin@taps"):
                    x = at[landing][0]
                    self.assertTrue(min(straps) < x < max(straps), (landing, x))
                self.assertEqual(at["v_pin@taps"][0], -at["w_pin@taps"][0])

    def test_over_a_strap_its_pad_is_the_rails(self) -> None:
        # The lower row's source fixes the landing's x, where the upper
        # row's source is strapped to the rail: the pad and the strap's foot
        # overlap, one conductor with the rail, and finish finds nothing
        # open or short.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = _case("over").drawn(pdk)
                at = _points(drawing)
                (source,) = _xs(at, "upper.vss.sd.")
                self.assertEqual(at["t_col@taps"][0], source)
                rail = _rail(drawing.lowered_rows)
                pads = _rects(drawing.lowered.shapes, "t_col@taps", "m1")
                self.assertTrue(pads)
                for pad in pads:
                    self.assertTrue(rail.contains(pad), (pad, rail))

    def test_near_a_strap_its_pad_needs_no_space_from_it(self) -> None:
        # Within m1's spacing of the straps either side, without touching
        # them: the rail's metal fills the gap. vss keeps single cuts, as
        # the subject is the pad's place, not its cuts.
        def single(expanded: expansion_pb2.Expanded) -> expansion_pb2.Expanded:
            expanded.statements.append(
                message_of(SingleCuts(("vss",), "the subject is the pad's place"))
            )
            return expanded

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = _case("near").edited(pdk, TestEdits(expanded=single))
                (pad,) = _rects(drawing.lowered.shapes, "t_col@taps", "m1")
                straps = [
                    s.rect
                    for owner, s in drawing.lowered.shapes
                    if owner.startswith("taps/upper.vss.sd.") and s.layer == "m1"
                ]
                self.assertEqual(len(straps), 2)
                gaps = [pad.distance(strap) for strap in straps]
                least = Tech(pdk_testing.load(pdk)).space("m1")
                self.assertTrue(all(0 < gap < least for gap in gaps), gaps)

    def test_beyond_its_ends_the_rail_is_taken_on_to_each_landing_and_the_edge(
        self,
    ) -> None:
        # The landings beyond the rail's ends stand on no pin: the rail's
        # m1, taken on from its end past each landing to the cell's edge as
        # one run, holds them; as tall as the rail, it reaches past the
        # landing's pad on both sides.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = _case("beyond").drawn(pdk)
                rail = _rail(drawing.lowered_rows)
                at = _points(drawing)
                graph = graph_messages.graph_of_message(drawing.expanded.graph)
                vias = {n.name: n for n in graph.nodes if isinstance(n, core.Via)}
                continued = [s for s in graph.segments if s.continues]
                self.assertEqual(
                    sorted(s.direction for s in continued),
                    ["left", "left", "right", "right"],
                )
                box = drawing.cell.bbox
                for landing, edge in (("v_pin@taps", box.x0), ("w_pin@taps", box.x1)):
                    self.assertIsNone(vias[landing].at)
                    x = at[landing][0]
                    self.assertTrue(x < rail.x0 or x > rail.x1, (landing, x, rail))
                    (pad,) = _rects(drawing.lowered.shapes, landing, "m1")
                    runs = [
                        s.rect
                        for _, s in drawing.lowered.shapes
                        if s.layer == "m1"
                        and s.net == "vss"
                        and (s.rect.y0, s.rect.y1) == (rail.y0, rail.y1)
                        and s.rect.x0 <= pad.x0
                        and pad.x1 <= s.rect.x1
                        and edge in (s.rect.x0, s.rect.x1)
                    ]
                    self.assertTrue(runs, (landing, pad))


_TRACK = "t_tail.tail/tail.tail.sd."
_LANDINGS = ("l_col@t_tail", "r_col@t_tail")


class TrackLandingsTest(unittest.TestCase):
    def test_it_stands_on_the_track_where_its_column_does(self) -> None:
        # On the track's line, at the x of its column, which rises to the
        # upper row's track, between the track's second and fourth
        # contacts; its pad joins the track's m2, one conductor with it.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = _case("track").drawn(pdk)
                at = _points(drawing)
                taps = sorted(at[f"{_TRACK}{k}.via"] for k in range(3, 9))
                left, right = (at[name] for name in _LANDINGS)
                self.assertEqual({left[1], right[1]}, {taps[0][1]})
                self.assertEqual(left[0], at["l_col@t_upper"][0])
                self.assertEqual(left[0], -right[0])
                self.assertTrue(taps[1][0] < left[0] < taps[3][0])
                graph = graph_messages.graph_of_message(drawing.expanded.graph)
                landing = next(n for n in graph.nodes if n.name == _LANDINGS[0])
                assert isinstance(landing, core.Via)
                self.assertIsNotNone(landing.on)

    def test_its_cut_stands_on_a_contacts_where_vias_stack(self) -> None:
        # The landing's via2, two cuts along x, overlaps a contact's via1,
        # which neither process's rules forbid: its column over the upper
        # row's outer contacts (landings_track_stacked.stk), so that it
        # stands over a contact of the track's on both PDKs, the landing
        # still on the track (`Via.on`). On `track` itself, sky130A's column
        # stands between two contacts.
        stacked = replace(
            _case("track"),
            name="track (landings_track_stacked.stk)",
            diagram="landings_track_stacked.stk",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = stacked.drawn(pdk)
                graph = graph_messages.graph_of_message(drawing.expanded.graph)
                landing = next(n for n in graph.nodes if n.name == _LANDINGS[0])
                assert isinstance(landing, core.Via)
                self.assertIsNotNone(landing.on)
                shapes = drawing.lowered.shapes
                cuts = _rects(shapes, _LANDINGS[0], "via2")
                self.assertEqual(len(cuts), 2)
                contacts = [
                    s.rect
                    for o, s in shapes
                    if o.startswith(_TRACK) and o.endswith(".via") and s.layer == "via1"
                ]
                self.assertTrue(
                    any(c.overlaps(r) for c in cuts for r in contacts), (cuts, contacts)
                )

    def test_where_vias_dont_stack_it_is_refused(self) -> None:
        # gf180mcuD with a rule that keeps via2 0.26 um from via1, as on a
        # process that doesn't stack them: the landing would stand in one of
        # the gaps between contacts, which nothing says.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)
        descriptor.layout.rules.add(layer="via2", other="via1", space_nm=260)
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _case("track").edited("gf180mcuD", TestEdits(), on=pdks.Pdk(descriptor))
        refused = raised.exception
        self.assertEqual(refused.stage, DrawFailure.LOWERING)
        self.assertIs(type(refused.lowering), LayoutError)
        expected = (
            f"{_LANDINGS[0]}: gf180mcuD's rules keep via2 0.26 um from via1, so "
            f"this landing's via2 can't stand on {_TRACK}3.via's via1, as it may "
            "anywhere along its track: a landing stands where its column does, in "
            "whichever gap between contacts, which the routing doesn't say and "
            "the lowering doesn't choose. Land the column on a contact's via "
            "instead"
        )
        self.assertEqual(str(refused.lowering), expected)
        self.assertEqual(str(refused), expected)

    def test_the_lowering_refuses_a_landing_on_no_track(self) -> None:
        # The routing IR's landing, a Via on two of a track's vias, as the
        # expansion writes it, changed into what the lowering refuses.
        track = _case("track")
        graph = graph_messages.graph_of_message(track.drawn("gf180mcuD").expanded.graph)
        pin = next(n.name for n in graph.nodes if isinstance(n, core.Pin))
        landing = next(n for n in graph.nodes if n.name == _LANDINGS[0])
        assert isinstance(landing, core.Via) and landing.on is not None
        first = landing.on[0]
        for changes, message in (
            (
                {"at": pin},
                "a landing stands on a track between two of its vias, at no pin "
                "or junction",
            ),
            (
                {"on": (pin, first)},
                "a landing stands on a track between two of its vias, at no pin "
                "or junction",
            ),
            (
                {"bottom": "m3", "top": "m4"},
                f"lands on a track of m3, which {first} doesn't reach",
            ),
            (
                {"on": (first, "t_upper.tail/upper.tail.sd.1.via")},
                f"lands on a track of m2 from {first} to "
                "t_upper.tail/upper.tail.sd.1.via, but no straight run of m2 "
                "joins them",
            ),
        ):
            with self.subTest(changes=changes):
                changed = replace(
                    graph,
                    nodes=tuple(
                        replace(n, **changes) if n.name == _LANDINGS[0] else n
                        for n in graph.nodes
                    ),
                )

                def mutate(
                    expanded: expansion_pb2.Expanded,
                    updated: core.Graph = changed,
                ) -> expansion_pb2.Expanded:
                    expanded.graph.CopyFrom(graph_messages.message_of(updated))
                    return expanded

                with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                    track.edited("gf180mcuD", TestEdits(expanded=mutate))
                refused = raised.exception
                self.assertEqual(refused.stage, DrawFailure.LOWERING)
                self.assertIs(type(refused.lowering), LayoutError)
                expected = f"{_LANDINGS[0]}: {message}"
                self.assertEqual(str(refused.lowering), expected)
                self.assertEqual(str(refused), expected)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
