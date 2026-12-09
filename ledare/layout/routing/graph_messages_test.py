# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the routing IR's messages (graph.proto, graph_messages.py) both
ways: a graph of every kind of node and record and every field, built by
hand, goes to its message and back to an equal graph, its labels too, and
back to the same message; so does an access's bound; a hand-written
textproto goes to a graph and back to the same message (every case's graph
on Stick is the cases' messages_test's, ledare/layout/stick/cases); and
the way back refuses an unset oneof or required message, an enum
UNSPECIFIED or unknown, and a repeated name where the lowering asks for
unique ones, the distances' among them, naming the field; and the way
there refuses a within by its
points at an end or on layers, in the lowering's words. The blocks' graphs
were framework_tests/private/graph_messages_test.py's while layouts of Python's
lowered, until the last picture's port (proposals/done/stick_blocks.md, step 7)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast

from google.protobuf import text_format

from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import graph_messages, graph_pb2
from ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Correspondence,
    Distance,
    Export,
    Graph,
    HeadPairs,
    Junction,
    NativeAccess,
    Pin,
    SameMetal,
    Segment,
    Spacing,
    Via,
    Width,
    Within,
)
from ledare.layout.routing.orders import SpatialOrder

TEXTPROTO = Path(__file__).parent / "testdata" / "graph.txtpb"


def _every_kind() -> Graph:
    """A graph of every kind of node and record, each field set and left at
    its default somewhere."""
    return Graph(
        nodes=(
            Pin("a", "M1.d"),
            Pin("b", "M2.d", native_area=True),
            Pin("c", "M3.g", native_area="auto"),
            Junction("turn", "m2", joint=True),
            Junction("far", "m2", reaching=True),
            Via("v", "m1", "m2"),
            Via("w", "m1", "m2", at="a"),
            Via("landing", "m2", "m3", on=("turn", "far")),
            Boundary("edge", "m3", "top"),
            Boundary("floor", "m3", "bottom"),
        ),
        segments=(
            Segment("s1", "m2", "v", "turn", "right"),
            Segment("s2", "m2", "turn", "far", "up", width=560),
            Segment("s3", "m1", "a", "w", "left", continues=True),
            Segment("s4", "m3", "landing", "edge", "down"),
        ),
        orders=(
            SpatialOrder("left_to_right", ("s1", "s4")),
            SpatialOrder(
                "bottom_to_top",
                ("s3", "s2"),
                name="lifted",
                layers=("m2", "m3"),
                own=True,
                label="order.s3.s2",
            ),
            SpatialOrder("top_to_bottom", ("edge", "s1")),
        ),
        exports=(Export("x", "s1"), Export("y", "s4", run=True)),
        correspondences=(
            Correspondence("mirror", (("a", "b"), ("c", "c")), ("a", "b"), "mirror_x"),
            Correspondence("turned", (("v", "w"),), ("a", "c"), free=("y", "x")),
            Correspondence("flipped", (), ("b", "c"), "mirror_y"),
        ),
        accesses=(
            NativeAccess("up", "a", "w", "up"),
            NativeAccess("down", "b", "v", "down", ("s1", "s3")),
        ),
        spacings=(
            Spacing("apart", ("x",), ("y", "z"), 2),
            Spacing("stated", ("y",), ("x",), 3, 'spacing("y", "x", times=3)'),
        ),
        widths=(
            Width("wide", ("x",), 4000),
            Width(
                "wide_m2", ("y", "z"), 600, ("m2",), 'width("y", "z", 600, layers="m2")'
            ),
        ),
        same_metals=(
            SameMetal("off", ("M1", "M2"), "none"),
            SameMetal("even", ("M3", "M4"), "equal"),
        ),
        withins=(
            Within("inside", "s1", "row.a"),
            Within("flush", "w", "native.a.rail", "right", ("m1",), "flush(w)"),
            Within("first", "v", "row.a", "left", ("m1", "m2")),
            Within("axis", "s2", "row.a", points=True),
        ),
        distances=(
            Distance("near", "v", "s2", 340),
            Distance("steps", "landing", "turn", 0, "most_gap(a, b, 0)"),
            Distance("level", "turn", "s1", 120, across_y=True),
        ),
        head_pairs=(
            HeadPairs("mirror", (("pair.a.gate.0", "pair.b.gate.1"),)),
            HeadPairs("fill_only", ()),
        ),
    )


class GraphMessagesTest(unittest.TestCase):
    def assert_both_ways(self, graph: Graph) -> None:
        """``graph`` goes to its message and back to an equal graph, its
        labels too, which no equality reads, and back to the same message."""
        message = graph_messages.message_of(graph)
        back = graph_messages.graph_of_message(message)
        self.assertEqual(back, graph)
        self.assertEqual(repr(back), repr(graph))
        self.assertEqual(graph_messages.message_of(back), message)

    def test_a_graph_of_every_kind_goes_both_ways(self) -> None:
        self.assert_both_ways(_every_kind())

    def test_the_textproto_goes_both_ways(self) -> None:
        # The hand-written message, which the graph built by hand holds too.
        message = text_format.Parse(TEXTPROTO.read_text(), graph_pb2.Graph())
        graph = graph_messages.graph_of_message(message)
        self.assertEqual(graph, _every_kind())
        self.assertEqual(repr(graph), repr(_every_kind()))
        again = graph_messages.message_of(graph)
        self.assertEqual(again, message)
        self.assertEqual(
            again.SerializeToString(deterministic=True),
            message.SerializeToString(deterministic=True),
        )

    def test_a_field_at_its_default_reads_as_given(self) -> None:
        # A default given or left out is the same record and message.
        for given, default in (
            (
                Graph((), (Segment("s", "m2", "a", "b", "up", 0, False),)),
                Graph((), (Segment("s", "m2", "a", "b", "up"),)),
            ),
            (
                Graph((Junction("j", "m2", False, False),), ()),
                Graph((Junction("j", "m2"),), ()),
            ),
            (Graph((Pin("p", "M1.d", False),), ()), Graph((Pin("p", "M1.d"),), ())),
            (
                Graph((Via("v", "m1", "m2", None, None),), ()),
                Graph((Via("v", "m1", "m2"),), ()),
            ),
            (
                Graph((), (), withins=(Within("c", "s", "row", points=False),)),
                Graph((), (), withins=(Within("c", "s", "row"),)),
            ),
            # A distance across x, as every distance read before `across_y`.
            (
                Graph((), (), distances=(Distance("d", "v", "w", 0, across_y=False),)),
                Graph((), (), distances=(Distance("d", "v", "w", 0),)),
            ),
        ):
            with self.subTest(given=given):
                self.assertEqual(
                    graph_messages.message_of(given), graph_messages.message_of(default)
                )
                self.assert_both_ways(given)

    def test_labels_go_both_ways_apart_from_equality(self) -> None:
        # Two graphs equal but for their labels, which no equality reads,
        # have messages that differ by them, and come back each with its own.
        labelled = Graph(
            nodes=(),
            segments=(),
            orders=(SpatialOrder("left_to_right", ("a", "b"), label="order.a.b"),),
            spacings=(Spacing("s", ("x",), ("y",), 2, "spacing(x, y)"),),
            widths=(Width("w", ("x",), 600, label="width(x)"),),
            withins=(Within("c", "s1", "row.a", label="c within row.a"),),
            distances=(Distance("d", "v", "w", 340, "most_gap(v, w, 340)"),),
        )
        bare = Graph(
            nodes=(),
            segments=(),
            orders=(SpatialOrder("left_to_right", ("a", "b")),),
            spacings=(Spacing("s", ("x",), ("y",), 2),),
            widths=(Width("w", ("x",), 600),),
            withins=(Within("c", "s1", "row.a"),),
            distances=(Distance("d", "v", "w", 340),),
        )
        self.assertEqual(labelled, bare)
        self.assertNotEqual(
            graph_messages.message_of(labelled), graph_messages.message_of(bare)
        )
        for graph in (labelled, bare):
            back = graph_messages.graph_of_message(graph_messages.message_of(graph))
            self.assertEqual(
                [o.label for o in back.orders], [o.label for o in graph.orders]
            )
            self.assertEqual(
                [s.label for s in back.spacings], [s.label for s in graph.spacings]
            )
            self.assertEqual(
                [w.label for w in back.widths], [w.label for w in graph.widths]
            )
            self.assertEqual(
                [w.label for w in back.withins], [w.label for w in graph.withins]
            )
            self.assertEqual(
                [d.label for d in back.distances], [d.label for d in graph.distances]
            )

    def test_an_access_bound_goes_both_ways(self) -> None:
        for bound in (
            AccessBound("up", Shape("m1", Rect(0, 0, 280, 1000), "vss"), "above", 870),
            AccessBound(
                "down",
                Shape(
                    "m1",
                    Rect(-10, -20, 30, 40),
                    source=cell_pb2.Shape.GENERATED,
                    relaxed_strip=True,
                ),
                "below",
                -5,
            ),
        ):
            with self.subTest(bound=bound):
                message = graph_messages.access_bound_message(bound)
                back = graph_messages.access_bound_of_message(message)
                self.assertEqual(back, bound)
                self.assertEqual(back.obstacle.source, bound.obstacle.source)
                self.assertEqual(graph_messages.access_bound_message(back), message)

    def test_the_way_back_refuses_what_the_graph_cant_hold(self) -> None:
        def with_(edit: Callable[[graph_pb2.Graph], object]) -> graph_pb2.Graph:
            message = graph_messages.message_of(_every_kind())
            edit(message)
            return message

        for edit, refused in (
            (lambda m: m.nodes.add(), r"graph\.nodes\[10\]: its kind .* is unset"),
            (
                lambda m: setattr(m.nodes[0].pin, "native_area", 0),
                r"graph\.nodes\[0\]\.pin\.native_area: unspecified",
            ),
            (
                lambda m: setattr(m.nodes[8].boundary, "side", 0),
                r"graph\.nodes\[8\]\.boundary\.side: unspecified",
            ),
            (
                lambda m: setattr(m.segments[1], "direction", 0),
                r"graph\.segments\[1\]\.direction: unspecified",
            ),
            (
                lambda m: setattr(m.segments[1], "direction", 9),
                r"graph\.segments\[1\]\.direction: unknown value 9",
            ),
            (
                lambda m: setattr(m.orders[2], "direction", 0),
                r"graph\.orders\[2\]\.direction: unspecified",
            ),
            (
                lambda m: setattr(m.correspondences[0], "transform", 0),
                r"graph\.correspondences\[0\]\.transform: unspecified",
            ),
            (
                lambda m: m.correspondences[1].free.append(0),
                r"graph\.correspondences\[1\]\.free\[2\]: unspecified",
            ),
            (
                lambda m: m.correspondences[2].ClearField("about"),
                r"graph\.correspondences\[2\]\.about: unset",
            ),
            (
                lambda m: setattr(m.accesses[1], "side", 0),
                r"graph\.accesses\[1\]\.side: unspecified",
            ),
            (
                lambda m: setattr(m.same_metals[1], "coverage", 0),
                r"graph\.same_metals\[1\]\.coverage: unspecified",
            ),
            (
                lambda m: setattr(m.segments[0], "name", "turn"),
                r"graph\.nodes and segments: the name 'turn' repeats",
            ),
            (
                lambda m: setattr(m.correspondences[1], "name", "mirror"),
                r"graph\.correspondences: the name 'mirror' repeats",
            ),
            (
                lambda m: setattr(m.accesses[1], "name", "up"),
                r"graph\.accesses: the name 'up' repeats",
            ),
            (
                lambda m: setattr(m.spacings[1], "name", "apart"),
                r"graph\.spacings: the name 'apart' repeats",
            ),
            (
                lambda m: setattr(m.widths[1], "name", "wide"),
                r"graph\.widths: the name 'wide' repeats",
            ),
            (
                lambda m: setattr(m.same_metals[1], "name", "off"),
                r"graph\.same_metals: the name 'off' repeats",
            ),
            (
                lambda m: setattr(m.withins[1], "end", 0),
                r"graph\.withins\[1\]\.end: unspecified",
            ),
            (
                lambda m: setattr(m.withins[2], "end", 7),
                r"graph\.withins\[2\]\.end: unknown value 7",
            ),
            (
                lambda m: setattr(m.withins[2], "name", "inside"),
                r"graph\.withins: the name 'inside' repeats",
            ),
            (
                # A within's end is read with the records, before any
                # kind's names are checked: a check of it after them would
                # refuse the repeated name first.
                lambda m: (
                    setattr(m.same_metals[1], "name", "off"),
                    setattr(m.withins[0], "end", 0),
                ),
                r"graph\.withins\[0\]\.end: unspecified",
            ),
            (
                # And the withins' names after the same metals'.
                lambda m: (
                    setattr(m.withins[2], "name", "inside"),
                    setattr(m.same_metals[1], "name", "off"),
                ),
                r"graph\.same_metals: the name 'off' repeats",
            ),
            (
                lambda m: setattr(m.distances[1], "name", "near"),
                r"graph\.distances: the name 'near' repeats",
            ),
            (
                # And the distances' names after the withins'.
                lambda m: (
                    setattr(m.distances[1], "name", "near"),
                    setattr(m.withins[2], "name", "inside"),
                ),
                r"graph\.withins: the name 'inside' repeats",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, refused):
                    graph_messages.graph_of_message(with_(edit))

        def bound_with(
            edit: Callable[[graph_pb2.AccessBound], object],
        ) -> graph_pb2.AccessBound:
            message = graph_messages.access_bound_message(
                AccessBound("up", Shape("m1", Rect(0, 0, 1, 1)), "above", 0)
            )
            edit(message)
            return message

        for message, refused in (
            (
                bound_with(lambda m: setattr(m, "side", 0)),
                "access bound side: unspecified",
            ),
            (
                bound_with(lambda m: setattr(m, "side", 7)),
                "access bound side: unknown value 7",
            ),
            (
                bound_with(lambda m: m.ClearField("obstacle")),
                "access bound obstacle: unset",
            ),
            (
                bound_with(lambda m: m.obstacle.ClearField("rect")),
                "access bound obstacle.rect: unset",
            ),
            (
                bound_with(lambda m: setattr(m.obstacle.rect, "x1", 0)),
                "access bound obstacle.rect: empty rectangle",
            ),
            (
                bound_with(lambda m: setattr(m.obstacle, "source", 42)),
                "access bound obstacle.source: unknown value 42",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, re.escape(refused)):
                    graph_messages.access_bound_of_message(message)

    def test_what_a_message_cant_hold_is_refused_on_the_way_out(self) -> None:
        for graph, refused in (
            (
                Graph((), (), same_metals=(SameMetal("m", ("M1",), "some"),)),
                "coverage 'some'",
            ),
            (
                Graph((Pin("p", "M1.d", native_area=cast(Any, "yes")),), ()),
                "native_area 'yes'",
            ),
            (
                Graph((), (), withins=(Within("w", "s", "row", cast(Any, "middle")),)),
                "within end 'middle': not one of neither, left, right",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, refused):
                    graph_messages.message_of(graph)
        with self.assertRaisesRegex(ValueError, "obstacle source 42: not one of"):
            graph_messages.access_bound_message(
                AccessBound("up", Shape("m1", Rect(0, 0, 1, 1), source=42), "above", 0)
            )

    def test_a_within_by_its_points_at_an_end_or_on_layers_is_refused_on_the_way_out(
        self,
    ) -> None:
        # The lowering's reading refuses them (proofs.rs, `withins_checked`),
        # and the way there in its words, at the within's label, before the
        # message is set: a point flush with an edge would put half its
        # item past it, and a point has no layer. A check of one end alone,
        # or of no layers, would let one through.
        for within, refused in (
            (
                Within("c", "s", "row", "left", points=True),
                "within c: a within by its points takes no end, left, as a point "
                "flush with row's left edge would put half of s past it",
            ),
            (
                Within("c", "v", "band", "right", label="v in band", points=True),
                "v in band: a within by its points takes no end, right, as a point "
                "flush with band's right edge would put half of v past it",
            ),
            (
                Within("c", "s", "row", layers=("m1", "m2"), points=True),
                "within c: a within by its points names no layers, m1, m2, as it "
                "holds no shape whose layer they would choose",
            ),
            (
                # Of both, the end, as the reading refuses it first.
                Within("c", "s", "row", "left", ("m1",), points=True),
                "within c: a within by its points takes no end, left, as a point "
                "flush with row's left edge would put half of s past it",
            ),
        ):
            with self.subTest(refused=refused):
                with self.assertRaises(LayoutError) as caught:
                    graph_messages.message_of(Graph((), (), withins=(within,)))
                self.assertEqual(str(caught.exception), refused)
        # An end word that the enum doesn't hold is refused first, as a
        # word that the message can't hold (`Unheld`).
        with self.assertRaisesRegex(
            graph_messages.Unheld, "within end 'middle': not one of neither"
        ):
            graph_messages.message_of(
                Graph(
                    (),
                    (),
                    withins=(
                        Within("c", "s", "row", cast(Any, "middle"), points=True),
                    ),
                )
            )
        # Of its item's shapes, an end and layers go both ways.
        self.assert_both_ways(
            Graph((), (), withins=(Within("c", "s", "row", "left", ("m1",)),))
        )

    def test_step1_proto_fields_unheld_by_python_records_are_refused(self) -> None:
        # Python's Graph/Via/Segment records do not carry Landing.layer,
        # Segment.{start,end}_overhang, or Graph.copper_groups yet; decoding a
        # message that sets any of them must raise ValueError rather than
        # silently dropping them on round-trip.
        with_layer = graph_pb2.Graph(
            nodes=[
                graph_pb2.Node(
                    via=graph_pb2.Via(
                        name="v",
                        bottom="m1",
                        top="m2",
                        on=graph_pb2.Landing(first="a", second="b", layer="m2"),
                    )
                )
            ]
        )
        with self.assertRaisesRegex(ValueError, r"graph\.nodes\[0\]\.via\.on\.layer"):
            graph_messages.graph_of_message(with_layer)

        for field_name in ("start_overhang", "end_overhang"):
            seg = graph_pb2.Segment(
                name="s",
                layer="m2",
                start="a",
                end="b",
                direction=graph_pb2.Segment.RIGHT,
            )
            setattr(seg, field_name, True)
            with self.subTest(field_name=field_name):
                with self.assertRaisesRegex(
                    ValueError, rf"graph\.segments\[0\]\.{field_name}"
                ):
                    graph_messages.graph_of_message(graph_pb2.Graph(segments=[seg]))

        with_copper = graph_pb2.Graph(
            copper_groups=[
                graph_pb2.CopperGroup(name="g", net="x", layer="m1", members=["s"])
            ]
        )
        with self.assertRaisesRegex(ValueError, r"graph\.copper_groups"):
            graph_messages.graph_of_message(with_copper)

    def test_construction_sites_unheld_by_python_records_are_refused(self) -> None:
        # Python's Graph holds no Graph.sites (construction choices, step 2);
        # decoding a message that has a site must raise ValueError rather
        # than silently dropping it, and with it the routing that the site's
        # chosen alternative draws.
        with_site = graph_pb2.Graph(
            sites=[
                graph_pb2.Site(
                    name="s",
                    slots=["s.upper_via"],
                    alternatives=[graph_pb2.Alternative(name="aligned")],
                )
            ]
        )
        with self.assertRaisesRegex(ValueError, r"graph\.sites"):
            graph_messages.graph_of_message(with_site)


if __name__ == "__main__":
    unittest.main()
