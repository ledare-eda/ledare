"""Behavior of a single core across bends, branches, vias and spatial edits."""

from __future__ import annotations

import unittest
from collections import Counter
from collections.abc import Callable, Sequence
from dataclasses import replace
from itertools import combinations, pairwise, product
from typing import cast
from unittest.mock import patch

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.layout import Layout, LayoutError, single_cuts
from ic.ledare.layout.routing import segment_cases as cases
from ic.ledare.layout.routing.graph import (
    Correspondence,
    Direction,
    Export,
    Graph,
    Junction,
    Leg,
    Pin,
    Segment,
    Via,
    path,
)
from ic.ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ic.ledare.layout.routing.lowering import Object, straight_runs
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.proofs import (
    _check_separation,
    facing,
    separated,
)
from ic.ledare.layout.routing.orders import SpatialOrder, bottom_to_top, left_to_right
from ic.ledare.layout.spacing import layer_space
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

KINDS: tuple[cases.Kind, ...] = ("bend", "transition", "branch", "dogleg")


class SegmentsTest(unittest.TestCase):
    def test_path_proofs_reject_contradictions_even_after_a_cached_query(self) -> None:
        constraints = Constraints(1)
        constraints.equal("a", "b", "shared collector track")
        self.assertEqual(constraints.from_variable("a")["b"], 0)
        # The contradiction is in a disconnected component. No clearance proof
        # should use paths from an already inconsistent system of orders.
        constraints.add("x", "y", 1, "x before y")
        constraints.add("y", "x", 1, "y before x")
        with self.assertRaisesRegex(ConstraintError, "x before y") as error:
            constraints.from_variable("a")
        self.assertIn("y before x", str(error.exception))

    def test_native_area_requires_existing_qualified_metal(self) -> None:
        for pdk_name in ("sky130A", "gf180mcuD"):
            pdk = pdks.load(pdk_name)
            fixture = cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            half = -(-tech.width("m2") // (2 * tech.grid)) * tech.grid
            gap = 2 * tech.grid
            pins = {
                "a": Shape("m2", Rect(-half, -half, half, half), "link"),
                "b": Shape("m2", Rect(gap - half, -half, gap + half, half), "link"),
            }
            graph = Graph(
                (Pin("a", "a", native_area=True), Pin("b", "b")),
                (Segment("short_escape", "m2", "a", "b", "right"),),
            )
            for kind in (
                "missing",
                "wrong_net",
                "wrong_layer",
                "small",
                "valid",
                "blocked",
            ):
                layout = Layout(fixture.block, pdk)
                if kind != "missing":
                    layout.add(
                        "m3" if kind == "wrong_layer" else "m2",
                        pins["a"].rect
                        if kind == "small"
                        else Rect(-2000, -2000, half, 2000),
                        "b0" if kind == "wrong_net" else "link",
                    )
                if kind == "blocked":
                    layout.add("m2", pins["b"].rect, "b0")
                before = tuple(layout.cell.shapes)
                if kind == "valid":
                    drawn = apply_lowering(layout, graph, pins)
                    wire = next(
                        s for owner, s in drawn.shapes if owner == "short_escape"
                    )
                    self.assertLess(wire.rect.area, tech.area("m2"))
                else:
                    with self.assertRaisesRegex(
                        LayoutError,
                        "separation" if kind == "blocked" else "native area",
                    ):
                        apply_lowering(layout, graph, pins)
                    self.assertEqual(tuple(layout.cell.shapes), before)

    def test_automatic_native_area_credit_falls_back_to_sized_access(self) -> None:
        for name in ("sky130A", "gf180mcuD"):
            pdk = pdks.load(name)
            fixture = cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            half = -(-tech.width("m2") // (2 * tech.grid)) * tech.grid
            pin = Shape("m2", Rect(-half, -half, half, half), "link")
            graph = Graph(
                (Pin("a", "a", native_area="auto"), Junction("b", "m2")),
                (Segment("escape", "m2", "a", "b", "right"),),
            )
            for qualified in (False, True):
                with self.subTest(pdk=name, qualified=qualified):
                    layout = Layout(fixture.block, pdk)
                    layout.add(
                        "m2",
                        Rect(-2000, -2000, half, 2000) if qualified else pin.rect,
                        "link",
                    )
                    drawn = apply_lowering(layout, graph, {"a": pin})
                    wire = next(s for owner, s in drawn.shapes if owner == "escape")
                    if qualified:
                        self.assertLess(wire.rect.area, tech.area("m2"))
                    else:
                        self.assertGreaterEqual(wire.rect.area, tech.area("m2"))

    def test_connected_via_pads_close_only_subspacing_run_notches(self) -> None:
        for name in ("sky130A", "gf180mcuD"):
            pdk = pdks.load(name)
            fixture = cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            pads = primitives.via(tech, "m1", "m2", 0, 0, "link", landed={"m1", "m2"})
            native = next(s.rect for s in pads if s.layer == "m1")
            upper = next(s.rect for s in pads if s.layer == "m2")
            for direction in ("right", "up"):
                for close in (True, False):
                    with self.subTest(pdk=name, direction=direction, close=close):
                        space = tech.space("m2")
                        gap = space - tech.grid if close else space + tech.grid
                        distance = (
                            upper.width if direction == "right" else upper.height
                        ) + gap
                        dx, dy = (
                            (distance, 0) if direction == "right" else (0, distance)
                        )
                        layout = Layout(fixture.block, pdk)
                        layout.add("m1", Rect(-2000, -2000, 4000, 4000), "link")
                        graph = Graph(
                            (
                                Pin("a", "a", True),
                                Pin("b", "b", True),
                                Via("va", "m1", "m2", "a"),
                                Via("vb", "m1", "m2", "b"),
                            ),
                            (
                                Segment("bridge", "m2", "va", "vb", direction),
                                Segment("native_bridge", "m1", "va", "vb", direction),
                            ),
                        )
                        pins = {
                            "a": Shape("m1", native, "link"),
                            "b": Shape(
                                "m1",
                                Rect(
                                    native.x0 + dx,
                                    native.y0 + dy,
                                    native.x1 + dx,
                                    native.y1 + dy,
                                ),
                                "link",
                            ),
                        }
                        drawn = apply_lowering(layout, graph, pins)
                        fills = [
                            s
                            for owner, s in drawn.shapes
                            if owner.startswith("$pad_join:") and s.layer == "m2"
                        ]
                        self.assertEqual(len(fills), int(close))
                        if fills:
                            rect = fills[0].rect
                            self.assertEqual(
                                (rect.width, rect.height),
                                (gap, upper.height)
                                if direction == "right"
                                else (upper.width, gap),
                            )

    def test_a_runs_minimum_area_counts_the_pads_at_its_ends(self) -> None:
        # An m2 run from a via at an m1 pin, as an access lands, to a via up
        # to m3, as a column rises, which nothing but the run holds: the
        # vias' pads are one conductor with the wire, so the run is as short
        # as the three together meet m2's minimum area, nearer than a wire of
        # that area alone, and the pads overlap. On sky130A the m3 via's m2
        # pad meets it alone. The vias keep one cut: two cuts' m2 pad meets
        # the area alone on both PDKs, which leaves no run to shorten.
        for name, direction in product(("sky130A", "gf180mcuD"), ("right", "up")):
            with self.subTest(pdk=name, direction=direction):
                tech, drawn = _joined_vias(name, direction, single=True)
                grid, wide = tech.grid, tech.width("m2")
                at = {n: (x, y) for n, x, y in drawn.points}
                axis = 0 if direction == "right" else 1
                length = at["vb"][axis] - at["va"][axis]
                alone = -(-tech.area("m2") // wide) - wide
                self.assertLess(length, alone)
                m2 = {o: s.rect for o, s in drawn.shapes if s.layer == "m2"}
                self.assertEqual(set(m2), {"va", "vb", "link"})
                self.assertTrue(m2["va"].overlaps(m2["vb"]))
                self.assertGreaterEqual(union_area(m2.values()), tech.area("m2"))
                if length > grid:
                    # One grid step nearer, they wouldn't.
                    dx, dy = (-grid, 0) if direction == "right" else (0, -grid)
                    wire = m2["link"]
                    nearer = [
                        m2["va"],
                        m2["vb"].moved(dx, dy),
                        Rect(wire.x0, wire.y0, wire.x1 + dx, wire.y1 + dy),
                    ]
                    self.assertLess(union_area(nearer), tech.area("m2"))
                else:
                    self.assertGreaterEqual(
                        max(r.area for r in (m2["va"], m2["vb"])), tech.area("m2")
                    )

    def test_vias_that_a_run_joins_merge_without_a_notch_or_a_neck(self) -> None:
        # The run's vias held so that their m2 pads overlap, touch, nearly
        # touch or stand a spacing apart: within the spacing, the lowering
        # fills the gap across the smaller pad, so that the metal is one
        # conductor at least that wide all along, with no notch beside the
        # wire, which is narrower than the pads on sky130A along a track
        # and on both PDKs along a column.
        for name, direction in product(("sky130A", "gf180mcuD"), ("right", "up")):
            tech = Tech(pdks.load(name))
            space = tech.space("m2")
            for gap in (-tech.grid, 0, space - tech.grid, space):
                with self.subTest(pdk=name, direction=direction, gap=gap):
                    _, drawn = _joined_vias(name, direction, gap)
                    m2 = [(o, s.rect) for o, s in drawn.shapes if s.layer == "m2"]
                    pads = {o: r for o, r in m2 if o in ("va", "vb")}
                    a, b = pads["va"], pads["vb"]
                    horizontal = direction == "right"
                    self.assertEqual(b.x0 - a.x1 if horizontal else b.y0 - a.y1, gap)
                    fills = [o for o, _ in m2 if o.startswith("$pad_join:")]
                    self.assertEqual(len(fills), int(0 < gap < space))
                    rects = [r for _, r in m2]
                    self.assertGreaterEqual(union_area(rects), tech.area("m2"))
                    across = (
                        min(a.height, b.height) if horizontal else min(a.width, b.width)
                    )
                    least = across if gap < space else tech.width("m2")
                    start, stop = (a.x0, b.x1) if horizontal else (a.y0, b.y1)
                    for low, high, spans in _sections(rects, horizontal, start, stop):
                        self.assertEqual(len(spans), 1, (low, high, spans))
                        ((lo, hi),) = spans
                        self.assertGreaterEqual(hi - lo, least, (low, high))

    def test_a_pad_just_past_its_native_metal_closes_only_a_subspacing_notch(
        self,
    ) -> None:
        # An m1 wire leaves a rail's pin and lifts to m2 past the rail's end,
        # as far past it as an order against a wall puts the via: within the
        # spacing, the pad and the rail leave a slot above the wire, which
        # the lowering fills; beyond it, nothing.
        for name in ("sky130A", "gf180mcuD"):
            pdk = pdks.load(name)
            fixture = cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            space = tech.space("m1")
            rail = Rect(-4000, 0, 0, 400)
            # The via's pads, two cuts along the wire as the lowering draws
            # them, with m1 landed: the wall keeps the leftmost of them its
            # drawn space away (`Tech.drawn_space`, m1's, the graph's only
            # metal), which is the m2 pad where it is wider.
            pads = primitives.via(
                tech,
                "m1",
                "m2",
                0,
                0,
                "link",
                landed={"m1"},
                regions=primitives.row_regions(tech, "m1", "m2", 2, "x"),
            )
            m1 = next(p.rect for p in pads if p.layer == "m1")
            behind = m1.x0 - min(p.rect.x0 for p in pads)
            for close in (True, False):
                with self.subTest(pdk=name, close=close):
                    gap = space - tech.grid if close else space + tech.grid
                    layout = Layout(fixture.block, pdk)
                    layout.add("m1", rail, "link")
                    graph = Graph(
                        (Pin("a", "a"), Via("v", "m1", "m2")),
                        (Segment("extension", "m1", "a", "v", "right"),),
                        (left_to_right(["wall", "v"]),),
                    )
                    wall = Rect(
                        -6000,
                        2000,
                        rail.x1 + gap - tech.drawn_space("m1") - behind,
                        2400,
                    )
                    drawn = apply_lowering(
                        layout,
                        graph,
                        {"a": Shape("m1", rail, "link")},
                        {"wall": Object(wall)},
                    )
                    pad = next(
                        s.rect for o, s in drawn.shapes if o == "v" and s.layer == "m1"
                    )
                    self.assertEqual(pad.x0 - rail.x1, gap)
                    fills = [
                        s
                        for owner, s in drawn.shapes
                        if owner.startswith("$native_end:")
                    ]
                    self.assertEqual(len(fills), int(close))
                    if fills:
                        (fill,) = fills
                        self.assertEqual(
                            (fill.layer, fill.net, fill.rect),
                            (
                                "m1",
                                "link",
                                Rect(
                                    rail.x1,
                                    max(rail.y0, pad.y0),
                                    pad.x0,
                                    min(rail.y1, pad.y1),
                                ),
                            ),
                        )

    def test_the_fill_joins_the_straps_on_its_native_metal(self) -> None:
        # Another strap lands on the rail at a pin of its own, a grid step
        # in from the rail's end and a space above the extension: the pad,
        # which is taller than the wire, puts the fill nearer than a space
        # below the strap. Both touch the rail, so the fill joins the pins
        # that the rail holds, and isn't checked against the strap.
        for name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                fixture = cases.prepare(pdk, "bend")
                tech = fixture.layout.tech
                space, width = tech.space("m1"), tech.width("m1")
                rail = Rect(-4000, 0, 0, 2000)
                pads = primitives.via(tech, "m1", "m2", 0, 0, "link", landed={"m1"})
                m1 = next(p.rect for p in pads if p.layer == "m1")
                behind = m1.x0 - min(p.rect.x0 for p in pads)
                gap = space - tech.grid
                layout = Layout(fixture.block, pdk)
                layout.add("m1", rail, "link")
                top = rail.y0 + width + space
                strap = Rect(
                    rail.x1 - tech.grid - width, top, rail.x1 - tech.grid, 3000
                )
                # The strap and v's m1 pad are one net that only the fill,
                # drawn after the solve, joins, which the order completion's
                # search doesn't see: unordered, the completion would keep
                # the strap a space above v's pad. The test states the
                # relation that it draws, the strap left of v on m1.
                graph = Graph(
                    (Pin("a", "a"), Pin("b", "b"), Pin("c", "c"), Via("v", "m1", "m2")),
                    (
                        Segment("extension", "m1", "a", "v", "right"),
                        Segment("strap", "m1", "c", "b", "down"),
                    ),
                    (
                        left_to_right(["wall", "v"]),
                        SpatialOrder("left_to_right", ("strap", "v"), layers=("m1",)),
                    ),
                )
                pins = {
                    # The extension leaves the rail's bottom, the strap
                    # lands a space above it.
                    "a": Shape(
                        "m1", Rect(rail.x0, rail.y0, rail.x1, rail.y0 + width), "link"
                    ),
                    "b": Shape("m1", Rect(rail.x0, top, rail.x1, rail.y1), "link"),
                    "c": Shape(
                        "m1", Rect(strap.x0, 3000 - width, strap.x1, 3000), "link"
                    ),
                }
                # The wall keeps the pads m1's drawn space away.
                wall = Rect(
                    -6000,
                    4000,
                    rail.x1 + gap - tech.drawn_space("m1") - behind,
                    4400,
                )
                # One cut's pad, which the test is of: two would make room.
                layout.state(single_cuts("link", at="v", why="the test's subject"))
                drawn = apply_lowering(layout, graph, pins, {"wall": Object(wall)})
                shapes = {o: s.rect for o, s in drawn.shapes if s.layer == "m1"}
                (fill,) = [r for o, r in shapes.items() if o.startswith("$native_end:")]
                self.assertEqual(shapes["strap"].y0, top)
                # Nearer than a space to the strap, along both axes.
                self.assertLess(fill.x0 - shapes["strap"].x1, space)
                self.assertLess(shapes["strap"].y0 - fill.y1, space)

    def test_cheap_separation_checks_all_axes_before_metric_queries(self) -> None:
        constraints = Constraints(1)
        constraints.add("a.y", "b.y", 5, "above")

        def box(name: str) -> Footprint:
            return Footprint(
                name,
                "m2",
                name,
                Expr(name + ".x", 0),
                Expr(name + ".y", 0),
                Expr(name + ".x", 2),
                Expr(name + ".y", 2),
            )

        with patch.object(
            constraints, "bound", side_effect=AssertionError("unnecessary metric query")
        ):
            self.assertTrue(separated(constraints, box("a"), box("b"), 3))

    def test_only_shapes_on_facing_layers_are_paired_in_the_proofs_order(
        self,
    ) -> None:
        # The proof keeps apart shapes on one layer, or on two that the
        # rules space: on gf180mcuD a contact from a tap (CO.8) and poly
        # from diffusion (PL.5a), and m1 from m2 not at all. The pairs that
        # it is asked are those, in the order that combinations and the
        # product of two lists give.
        tech = Tech(pdks.load("gf180mcuD"))
        layers = ("m1", "contact", "tap", "via1", "m2", "via1", "poly", "contact")
        layers += ("diff", "m1", "tap", "m2")
        zero = Expr("$zero", 0)
        footprints = [
            Footprint(f"f{i}", layer, "n", zero, zero, zero, zero)
            for i, layer in enumerate(layers)
        ]

        def faces(a: Footprint, b: Footprint) -> bool:
            return a.layer == b.layer or layer_space(tech, a.layer, b.layer) > 0

        pairs = [p for p in combinations(footprints, 2) if faces(*p)]
        self.assertEqual(list(facing(tech, footprints)), pairs)
        self.assertLess(len(pairs), len(list(combinations(footprints, 2))))
        self.assertIn((footprints[1], footprints[2]), pairs)  # contact, tap
        first, second = footprints[:6], footprints[6:]
        self.assertEqual(
            list(facing(tech, first, second)),
            [p for p in product(first, second) if faces(*p)],
        )

    def test_a_proof_is_sought_only_where_the_chosen_coordinates_keep_it(
        self,
    ) -> None:
        # The metric solver's optimum is a bound that only its point checks
        # exactly. A sound proof holds at every point that meets the
        # constraints, the chosen one among them, so the proof asks only the
        # sides on which the drawn shapes are apart: a wrong bound there
        # can't claim a clearance that they lack, as it isn't asked.
        layout = cases.prepare(pdks.load("gf180mcuD"), "dogleg").layout
        constraints = Constraints(layout.tech.grid)

        def box(name: str) -> Footprint:
            return Footprint(
                name,
                "m2",
                name,
                Expr(name + ".x", 0),
                Expr(name + ".y", 0),
                Expr(name + ".x", 500),
                Expr(name + ".y", 500),
            )

        a, b = box("a"), box("b")
        # Overlapping where they are drawn, apart only to the right.
        for x, asked in ((0, []), (5000, [("a.x", "b.x")])):
            coordinates = {"a.x": 0, "a.y": 0, "b.x": x, "b.y": 0}
            with (
                self.subTest(x=x),
                patch.object(constraints, "bound", return_value=10**6) as bound,
            ):
                lacks = _check_separation(layout.tech, constraints, coordinates, a, b)
                self.assertEqual([call.args for call in bound.call_args_list], asked)
                self.assertEqual(len(lacks), 0 if asked else 1)

    def test_split_each_segment_keeps_bends_branches_and_vias(self) -> None:
        for pdk_name, kind in product(("sky130A", "gf180mcuD"), KINDS):
            pdk = pdks.load(pdk_name)
            old = cases.build(pdk, kind)
            graph = old.graph
            for original in graph.segments:
                joint = Junction(original.name + ".split", original.layer)
                pieces = (
                    replace(original, end=joint.name),
                    replace(original, name=original.name + ".rest", start=joint.name),
                )
                split = replace(
                    graph,
                    nodes=(*graph.nodes, joint),
                    segments=tuple(s for s in graph.segments if s is not original)
                    + pieces,
                )
                prepared = cases.prepare(pdk, kind)
                drawn = apply_lowering(
                    prepared.layout, split, prepared.pins, prepared.objects
                )
                self.assertEqual(
                    Counter(s for _, s in drawn.shapes),
                    Counter(s for _, s in old.drawn.shapes),
                )
                self.assertIn(joint.name, {n for n, _, _ in drawn.points})
                # Exports retain the selected authored portion, even when metal
                # is emitted as a single run. Other segment references survive.
                self.assertGreaterEqual(
                    next(
                        set(members)
                        for _, members in drawn.runs
                        if original.name in members
                    ),
                    {original.name, original.name + ".rest"},
                )

    def test_reversing_endpoint_spelling_preserves_physical_geometry(self) -> None:
        opposite: dict[Direction, Direction] = {
            "up": "down",
            "down": "up",
            "left": "right",
            "right": "left",
        }
        for pdk_name, kind in product(("sky130A", "gf180mcuD"), KINDS):
            pdk = pdks.load(pdk_name)
            original = cases.build(pdk, kind)
            graph = replace(
                original.graph,
                segments=tuple(
                    replace(
                        s, start=s.end, end=s.start, direction=opposite[s.direction]
                    )
                    for s in original.graph.segments
                ),
            )
            prepared = cases.prepare(pdk, kind)
            drawn = apply_lowering(
                prepared.layout, graph, prepared.pins, prepared.objects
            )
            self.assertEqual(
                Counter(s for _, s in drawn.shapes),
                Counter(s for _, s in original.drawn.shapes),
            )
            self.assertEqual(
                Counter(prepared.layout.finish().pins), Counter(original.cell.pins)
            )
        # Two arms authored outward from a common contact form one straight run.
        arms = (
            Segment("down", "m1", "contact", "low", "down"),
            Segment("up", "m1", "contact", "high", "up"),
        )
        runs = straight_runs(arms, {n: n for n in ("contact", "low", "high")})
        self.assertEqual([[s.name for s in r] for r in runs], [["down", "up"]])

    def test_run_area_still_rejects_a_too_short_split_wire(self) -> None:
        for pdk_name in ("sky130A", "gf180mcuD"):
            pdk = pdks.load(pdk_name)
            fixture = cases.prepare(pdk, "bend")
            layout = Layout(fixture.block, pdk)
            grid = layout.tech.grid
            width = -(-layout.tech.width("m2") // (2 * grid)) * 2 * grid
            half = width // 2
            gap = 2 * grid
            pins = {
                "a": Shape("m2", Rect(-half, -half, half, half), "link"),
                "b": Shape("m2", Rect(gap - half, -half, gap + half, half), "link"),
            }
            graph = Graph(
                (Pin("a", "a"), Pin("b", "b"), Junction("joint", "m2")),
                (
                    Segment("one", "m2", "a", "joint", "right"),
                    Segment("two", "m2", "joint", "b", "right"),
                ),
            )
            with self.assertRaisesRegex(ConstraintError, "minimum area"):
                apply_lowering(layout, graph, pins)
            self.assertEqual(len(layout.cell.shapes), 0)

    def test_normalization_preserves_intermediate_branch_and_via_identity(self) -> None:
        segments = (
            Segment("one", "m2", "a", "joint", "right"),
            Segment("two", "m2", "via", "b", "right"),
            Segment("branch", "m2", "joint", "c", "up"),
            Segment("lift", "m3", "via", "d", "up"),
        )
        aliases = {n: n for n in ("a", "b", "c", "d", "joint", "via")}
        aliases["via"] = "joint"
        runs = straight_runs(segments, aliases)
        self.assertIn((segments[0], segments[1]), runs)
        self.assertIn((segments[2],), runs)
        self.assertIn((segments[3],), runs)
        # A same-direction fork is not a selected straight continuation.
        fork = Segment("fork", "m2", "joint", "c", "right")
        self.assertTrue(
            all(len(run) == 1 for run in straight_runs((*segments, fork), aliases))
        )

    def test_interior_joint_keeps_branch_via_order_and_export(self) -> None:
        for pdk_name in ("sky130A", "gf180mcuD"):
            pdk = pdks.load(pdk_name)
            fixture = cases.prepare(pdk, "bend")
            layout = Layout(fixture.block, pdk)
            pins: dict[str, Shape] = {}
            for name, layer, x, y in (
                ("a", "m2", 0, 0),
                ("b", "m2", 4000, 0),
                ("c", "m2", 2000, 4000),
                ("d", "m3", 2000, -4000),
            ):
                half = (
                    -(-layout.tech.width(layer) // (2 * layout.tech.grid))
                    * layout.tech.grid
                )
                pins[name] = Shape(
                    layer, Rect(x - half, y - half, x + half, y + half), "link"
                )
            graph = Graph(
                (
                    *(Pin(n, n) for n in pins),
                    Junction("joint", "m2"),
                    Via("via", "m2", "m3", at="joint"),
                ),
                (
                    Segment("one", "m2", "a", "joint", "right"),
                    Segment("two", "m2", "via", "b", "right"),
                    Segment("branch", "m2", "joint", "c", "up"),
                    Segment("lift", "m3", "via", "d", "down"),
                ),
                (left_to_right(["limit", "joint"]),),
                (Export("link", "two"),),
            )
            drawn = apply_lowering(
                layout, graph, pins, {"limit": Object(Rect(0, 10000, 500, 11000))}
            )
            points = {n: (x, y) for n, x, y in drawn.points}
            self.assertEqual(points["joint"], (2000, 0))
            self.assertEqual(points["via"], points["joint"])
            self.assertIn(("one", ("one", "two")), drawn.runs)
            self.assertTrue(any(owner == "via" for owner, _ in drawn.shapes))
            # A foreign-net obstacle inside the run must still be rejected.
            blocked = Layout(fixture.block, pdk)
            blocked.add("m2", Rect(900, -100, 1100, 100), "b0")
            before = tuple(blocked.cell.shapes)
            with self.assertRaisesRegex(UnspecifiedGeometry, "separation"):
                apply_lowering(
                    blocked, graph, pins, {"limit": Object(Rect(0, 10000, 500, 11000))}
                )
            self.assertEqual(tuple(blocked.cell.shapes), before)

    def test_native_pin_mirror_axes_and_a_completed_obstacle_order(self) -> None:
        for transform in ("mirror_x", "mirror_y"):
            f = cases.prepare(pdks.load("gf180mcuD"), "dogleg")
            relation = Correspondence(
                "native_centre", (("a", "a"),), ("a", "a"), transform
            )
            graph = replace(cases.program("dogleg"), correspondences=(relation,))
            drawn = apply_lowering(f.layout, graph, f.pins, f.objects)
            a = next((x, y) for n, x, y in drawn.points if n == "a")
            axis = 0 if transform == "mirror_x" else 1
            self.assertEqual(
                a[axis], (f.pins["R0.a"].rect.cx, f.pins["R0.a"].rect.cy)[axis]
            )
        f = cases.prepare(pdks.load("gf180mcuD"), "dogleg")
        # Without the dogleg's order, the proof can't keep the spine from R1
        # unordered: the order completion relates them, as every lowering
        # completes the orders that its graph leaves open, and the drawing
        # keeps the spine's m1 m1's space left of R1, an object that stands
        # for every layer.
        drawn = apply_lowering(f.layout, replace(graph, orders=()), f.pins, f.objects)
        self.assertIn(
            ("left_to_right", ("link.spine", "R1"), ("m1",)),
            {(o.direction, o.items, o.layers) for o in drawn.orders},
        )
        spine = Rect.bounding(
            [s.rect for o, s in drawn.shapes if o == "link.spine" and s.layer == "m1"]
        )
        space = f.layout.tech.space("m1")
        self.assertLessEqual(spine.x1 + space, f.objects["R1"].rect.x0)

    def test_reflected_constraints_against_integer_enumeration(self) -> None:
        for grid, total, gap in product((1, 5), range(-2, 3), range(3)):
            feasible = [
                (a, b)
                for a, b in product(range(-2, 3), repeat=2)
                if a + b == total and b >= a + gap
            ]
            c = Constraints(grid)
            for n in ("a", "b"):
                c.add("$zero", n, -2 * grid, "lower")
                c.add(n, "$zero", -2 * grid, "upper")
            c.add("a", "b", gap * grid, "order")
            c.reflected("a", "b", total * grid, "counterparts")
            # Exercise an objective whose optimum is not the lexicographic one.
            c.objective = {"a": -1, "b": 1}
            if not feasible:
                with self.assertRaises(ConstraintError):
                    c.solve()
                continue
            values = c.solve()
            expected = min(feasible, key=lambda ab: (ab[1] - ab[0], ab[0], ab[1]))
            self.assertEqual(
                (values["a"], values["b"]), tuple(v * grid for v in expected)
            )
            # Proofs quantify over every feasible placement, before compaction.
            self.assertEqual(c.bound("a", "b"), min(b - a for a, b in feasible) * grid)
            self.assertEqual(c.bound("b", "a"), min(a - b for a, b in feasible) * grid)

    def test_reflection_does_not_choose_an_unspecified_side(self) -> None:
        c = Constraints(5)
        c.add("$zero", "a", -10, "lower")
        c.add("a", "$zero", -10, "upper")
        c.reflected("a", "b", 0, "counterparts")
        values = c.solve()
        self.assertLess(values["a"], values["b"])
        self.assertLess(c.bound("a", "b") or 0, 0)
        self.assertLess(c.bound("b", "a") or 0, 0)
        # A point that is its own image on a centre off the grid: refused as
        # it is stated (constraints_test.py).
        with self.assertRaisesRegex(ConstraintError, "half a grid step"):
            Constraints(5).reflected("a", "a", 5, "self-reflection")
        with self.assertRaisesRegex(ConstraintError, "grid"):
            Constraints(5).reflected("a", "b", 3, "off grid")

    def test_reflections_about_a_free_centre_share_it(self) -> None:
        # Two pairs about one centre that nothing fixes but the pairs: a
        # crossing's tracks about their middle, which no contacts give.
        c = Constraints(5)
        for name, value in (("a", 0), ("b", 50), ("p", 10)):
            c.add("$zero", name, value, "at")
            c.add(name, "$zero", -value, "at")
        c.reflected_about("a", "b", "m", "first pair")
        c.reflected_about("p", "q", "m", "second pair")
        values = c.solve()
        self.assertEqual((values["m"], values["q"]), (25, 40))
        # An odd sum has no centre on the grid.
        odd = Constraints(5)
        odd.add("$zero", "a", 0, "at")
        odd.add("a", "$zero", 0, "at")
        odd.add("$zero", "b", 5, "at")
        odd.add("b", "$zero", -5, "at")
        odd.reflected_about("a", "b", "m", "odd")
        with self.assertRaises(ConstraintError):
            odd.solve()

    def test_a_gap_at_least_apart_draws_two_points_together(self) -> None:
        # As far apart as an order makes them, and no further.
        for grid in (1, 5):
            c = Constraints(grid)
            c.add("$zero", "a", -10 * grid, "low")
            c.add("b", "$zero", -10 * grid, "high")
            c.add("a", "b", 3 * grid, "order")
            c.reflected("a", "b", 0, "mirror")
            c.at_least_apart("gap", "a", "b", "reach")
            c.objective = {"gap": 1}
            values = c.solve()
            self.assertEqual(values["b"] - values["a"], 4 * grid)  # even about 0

    def test_a_reaching_junction_ends_one_segment_that_a_counterpart_holds(
        self,
    ) -> None:
        f = cases.prepare(pdks.load("gf180mcuD"), "bend")
        graph = cases.program("bend")
        joint = next(n for n in graph.nodes if isinstance(n, Junction))
        reaching = replace(joint, reaching=True)
        nodes = tuple(reaching if n is joint else n for n in graph.nodes)
        with self.assertRaisesRegex(LayoutError, "ends one segment"):
            apply_lowering(f.layout, replace(graph, nodes=nodes), f.pins, f.objects)
        # An end of one segment that no correspondence pairs isn't held.
        end = Junction("link.end", joint.layer, reaching=True)
        first = next(s for s in graph.segments if joint.name in (s.start, s.end))
        stub = Segment("stub", joint.layer, joint.name, end.name, first.direction)
        loose = replace(
            graph, nodes=(*graph.nodes, end), segments=(*graph.segments, stub)
        )
        with self.assertRaisesRegex(LayoutError, "needs a counterpart"):
            apply_lowering(f.layout, loose, f.pins, f.objects)

    def test_same_core_and_path_expansion_on_both_pdks(self) -> None:
        for pdk_name in ("sky130A", "gf180mcuD"):
            for kind in KINDS:
                with self.subTest(pdk=pdk_name, kind=kind):
                    pdk = pdks.load(pdk_name)
                    explicit = cases.build(pdk, kind)
                    sugar = cases.build(pdk, kind, sugar=True)
                    self.assertEqual(explicit.graph, sugar.graph)
                    self.assertEqual(explicit.cell.proto(), sugar.cell.proto())
                    namespace: dict[str, object] = {}
                    exec(explicit.graph.python(), namespace)
                    self.assertEqual(
                        cast(Callable[[], Graph], namespace["build"])(), explicit.graph
                    )
                    self.assertEqual(
                        sum(isinstance(n, Via) for n in explicit.graph.nodes),
                        2 if kind == "transition" else 0,
                    )

    def test_reordering_declarations_does_not_change_geometry(self) -> None:
        pdk = pdks.load("gf180mcuD")
        reference = cases.build(pdk, "dogleg")
        f = cases.prepare(pdk, "dogleg")
        graph = replace(
            reference.graph,
            nodes=reference.graph.nodes[::-1],
            segments=reference.graph.segments[::-1],
        )
        apply_lowering(f.layout, graph, f.pins, f.objects)
        self.assertEqual(f.layout.finish().proto(), reference.cell.proto())

    def test_bend_direction_conflict_names_segment_and_pins(self) -> None:
        f = cases.prepare(pdks.load("gf180mcuD"), "bend")
        graph = cases.program("bend")
        bad = replace(graph.segments[0], direction="down")
        with self.assertRaisesRegex(ConstraintError, "contradictory geometry") as error:
            apply_lowering(
                f.layout,
                replace(graph, segments=(bad, graph.segments[1])),
                f.pins,
                f.objects,
            )
        self.assertIn("link.rise", str(error.exception))
        self.assertIn("pin window", str(error.exception))

    def test_layer_change_requires_explicit_via(self) -> None:
        f = cases.prepare(pdks.load("gf180mcuD"), "bend")
        graph = cases.program("bend")
        with self.assertRaisesRegex(LayoutError, "declare a Via"):
            apply_lowering(
                f.layout,
                replace(
                    graph,
                    segments=(
                        replace(graph.segments[0], layer="m3"),
                        graph.segments[1],
                    ),
                ),
                f.pins,
            )

    def test_cross_net_branch_is_rejected(self) -> None:
        f = cases.prepare(pdks.load("gf180mcuD"), "bend")
        f.pins["R1.a"] = replace(f.pins["R1.a"], net="wrong")
        with self.assertRaisesRegex(LayoutError, "exactly one named net"):
            apply_lowering(f.layout, cases.program("bend"), f.pins)

    def test_obstacle_needs_a_selected_side(self) -> None:
        f = cases.prepare(pdks.load("gf180mcuD"), "dogleg")
        a, b = f.pins["R0.a"].rect, f.pins["R1.a"].rect
        gap = f.objects["R1"].rect.x0 - f.objects["R0"].rect.x1
        x = f.objects["R0"].rect.x1 + gap // 2
        obstacle = Rect(x, a.y1 + gap // 2, x + gap // 4, b.y0 - gap // 2)
        f.layout.add("m1", obstacle, "b0")
        graph = replace(cases.program("dogleg"), orders=())
        before = tuple(f.layout.cell.shapes)
        with self.assertRaisesRegex(UnspecifiedGeometry, "separation"):
            apply_lowering(f.layout, graph, f.pins, f.objects)
        self.assertEqual(tuple(f.layout.cell.shapes), before)
        f.objects["obstacle"] = Object(obstacle)
        # No emission on failure; the same Layout can accept a selected repair.
        graph = replace(
            graph, orders=(left_to_right(["R0", "link.spine", "obstacle", "R1"]),)
        )
        apply_lowering(f.layout, graph, f.pins, f.objects)
        # The artificial obstacle exercises compilation, not a qualified circuit.

    def test_an_object_on_layers_keeps_their_spacing_and_a_grid(self) -> None:
        # The lift right of R0 keeps the graph's largest space, m3's, from
        # R0 standing for every layer; standing for m1, only its m1 pad
        # keeps m1's, and its other pads a grid: they stay on their side.
        # Standing for diffusion, which no rule spaces any routing layer
        # from, every pad keeps a grid: the order still puts it right of R0.
        pdk = pdks.load("sky130A")
        graph = cases.program("transition")
        apart: dict[str, dict[str, int]] = {}
        for on in ((), ("m1",), ("diff",)):
            f = cases.prepare(pdk, "transition")
            objects = {n: replace(o, layers=on) for n, o in f.objects.items()}
            drawn = apply_lowering(f.layout, graph, f.pins, objects)
            pads = {s.layer: s.rect for o, s in drawn.shapes if o == "a_lift"}
            apart[str(on)] = {
                layer: r.x0 - f.objects["R0"].rect.x1 for layer, r in pads.items()
            }
        tech = f.layout.tech
        self.assertLess(tech.space("m1"), tech.space("m3"))
        every, m1 = apart["()"], apart["('m1',)"]
        self.assertEqual(min(every.values()), tech.space("m3"), every)
        self.assertEqual(m1["m1"], tech.space("m1"), m1)
        self.assertGreaterEqual(min(m1.values()), tech.grid, m1)
        self.assertLess(m1["m1"], every["m1"])
        self.assertEqual(min(apart["('diff',)"].values()), tech.grid, apart)
        f = cases.prepare(pdk, "transition")
        with self.assertRaisesRegex(LayoutError, "R0 has no shape on m2"):
            apply_lowering(
                f.layout,
                replace(
                    graph,
                    orders=(replace(left_to_right(["R0", "a_lift"]), layers=("m2",)),),
                ),
                f.pins,
                {**f.objects, "R0": replace(f.objects["R0"], layers=("m1",))},
            )

    def test_path_exposes_named_segments_and_turns(self) -> None:
        route = path(
            "signal",
            "a",
            "b",
            layer="m3",
            legs=[Leg("across", "right"), Leg("drop", "down")],
        )
        self.assertEqual(route.segment("drop"), "signal.drop")
        self.assertEqual(route.turn("across"), "signal.after_across")
        with self.assertRaisesRegex(LayoutError, "no turn"):
            route.turn("drop")

    def test_small_constraint_systems_against_integer_enumeration(self) -> None:
        for ab, ba in product(range(-2, 3), repeat=2):
            feasible = [
                (a, b)
                for a, b in product(range(-2, 3), repeat=2)
                if b >= a + ab and a >= b + ba
            ]
            c = Constraints(1)
            for name in ("a", "b"):
                c.add("$zero", name, -2, "lower")
                c.add(name, "$zero", -2, "upper")
            c.add("a", "b", ab, "ab")
            c.add("b", "a", ba, "ba")
            with self.subTest(ab=ab, ba=ba):
                if not feasible:
                    with self.assertRaises(ConstraintError):
                        c.solve()
                else:
                    solution = c.solve()
                    self.assertIn((solution["a"], solution["b"]), feasible)
                    self.assertEqual(solution["a"], min(a for a, _ in feasible))
                    self.assertEqual(solution["b"], min(b for _, b in feasible))
                    # Check relational proof bounds against the same oracle.
                    bound = c.from_variable("a")["b"]
                    self.assertEqual(bound, min(b - a for a, b in feasible))

    def test_grid_bounds_and_missing_anchor(self) -> None:
        c = Constraints(5)
        c.add("$zero", "a", -13, "low")
        c.add("a", "$zero", -7, "high")
        self.assertEqual(c.solve()["a"], -10)
        c.add("free", "a", 0, "one-sided bound")
        with self.assertRaisesRegex(UnspecifiedGeometry, "free"):
            c.solve()

    def test_direct_via_landing_must_fit_native_terminal(self) -> None:
        f = cases.prepare(pdks.load("gf180mcuD"), "bend")
        original = cases.program("bend")
        graph = replace(
            original,
            nodes=(original.nodes[0], Via("lift", "m1", "m3", at="a")),
            segments=(),
            exports=(),
        )
        # The via's m1 pad is taller than the pin's window, which says so.
        with self.assertRaisesRegex(
            ConstraintError,
            r"a: native m1 pin window lower y \(the m1 that lands on it, "
            r"0\.38 um tall, is taller than the window, 0\.23 um\)",
        ):
            apply_lowering(f.layout, graph, f.pins)
        # Turned on its side, the window is too narrow instead.
        source = cast(Pin, original.nodes[0]).source
        pin = f.pins[source].rect
        turned = Rect(pin.cx - 115, pin.cy - 1000, pin.cx + 115, pin.cy + 1000)
        f = cases.prepare(pdks.load("gf180mcuD"), "bend")
        pins = {**f.pins, source: replace(f.pins[source], rect=turned)}
        with self.assertRaisesRegex(
            ConstraintError,
            r"a: native m1 pin window lower x \(the m1 that lands on it, "
            r"0\.26 um wide, is wider than the window, 0\.23 um\)",
        ):
            apply_lowering(f.layout, graph, pins)

    def test_via_area_is_shared_only_on_incident_segment_layers(self) -> None:
        pdk = pdks.load("gf180mcuD")
        fixture = cases.prepare(pdk, "transition")
        tech = fixture.layout.tech
        # The lifts keep one cut: two cuts' pads meet every metal's minimum
        # area alone, which leaves no pad for the area to grow, and the
        # subject here is which pads it grows, not the cuts.
        fixture.layout.state(
            single_cuts("link", why="the test's subject is the pads' area")
        )
        drawn = apply_lowering(
            fixture.layout,
            cases.program("transition"),
            fixture.pins,
            fixture.objects,
        )
        pads = {s.layer: s.rect for owner, s in drawn.shapes if owner == "a_lift"}
        # M1 joins a long native arm; M2 is only an intermediate stack pad.
        self.assertLess(pads["m1"].area, tech.area("m1"))
        self.assertGreaterEqual(pads["m2"].area, tech.area("m2"))
        arm = next(s for owner, s in drawn.shapes if owner == "native_a")
        self.assertGreaterEqual(arm.rect.area, tech.area("m1"))

    def test_difference_constraints_are_joint_not_draw_order(self) -> None:
        c = Constraints(5)
        c.add("a", "b", 20, "a before b")
        c.add("$zero", "a", 10, "anchor a")
        c.add("b", "$zero", -50, "limit b")
        self.assertEqual(c.solve(), {"$zero": 0, "a": 10, "b": 30})
        c.add("b", "a", 5, "b before a")
        with self.assertRaisesRegex(ConstraintError, "b before a"):
            c.solve()


def _joined_vias(
    pdk_name: str, direction: Direction, gap: int | None = None, single: bool = False
) -> tuple[Tech, DrawnGraph]:
    """An m2 run, ``direction`` from a via at an m1 pin at the origin, m1 to
    m2, to a via from m2 to m3 that only the run holds; or, with ``gap``,
    that a wall holds so far off that their m2 pads' facing edges are
    ``gap`` apart. With ``single``, the run's net keeps single cuts."""
    pdk = pdks.load(pdk_name)
    fixture = cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    layout = Layout(fixture.block, pdk)
    if single:
        layout.state(single_cuts("link", why="the test's subject is the pads' area"))
    low = primitives.via(tech, "m1", "m2", 0, 0, "link", landed={"m1", "m2"})
    pins = {"a": next(s for s in low if s.layer == "m1")}
    orders: tuple[SpatialOrder, ...] = ()
    objects: dict[str, Object] = {}
    if gap is not None:
        # The upper via's shapes about its point, two cuts, as the lowering
        # draws it where only the run holds it.
        _, free = _joined_vias(pdk_name, direction)
        x, y = next((x, y) for n, x, y in free.points if n == "vb")
        high = [
            Shape(s.layer, s.rect.moved(-x, -y)) for o, s in free.shapes if o == "vb"
        ]
        a = next(s.rect for s in low if s.layer == "m2")
        b = next(s.rect for s in high if s.layer == "m2")
        horizontal = direction == "right"
        # The wall keeps every shape of the via the graph's largest drawn
        # space, m2's (`Tech.drawn_space`), from it.
        nearest = min(s.rect.x0 if horizontal else s.rect.y0 for s in high)
        at = (a.x1 - b.x0 if horizontal else a.y1 - b.y0) + gap
        edge = at + nearest - tech.drawn_space("m2")
        if horizontal:
            objects["wall"] = Object(Rect(-6000, 2000, edge, 2400))
            orders = (left_to_right(["wall", "vb"]),)
        else:
            objects["wall"] = Object(Rect(2000, -6000, 2400, edge))
            orders = (bottom_to_top(["wall", "vb"]),)
    graph = Graph(
        (Pin("a", "a"), Via("va", "m1", "m2", "a"), Via("vb", "m2", "m3")),
        (Segment("link", "m2", "va", "vb", direction),),
        orders,
    )
    return tech, apply_lowering(layout, graph, pins, objects)


def _sections(
    rects: Sequence[Rect], horizontal: bool, start: int, stop: int
) -> list[tuple[int, int, list[tuple[int, int]]]]:
    """Cross sections of ``rects`` along x (``horizontal``) or y from
    ``start`` to ``stop``: each stretch between their edges, and the spans
    across that their union covers there."""
    edges = sorted(
        {start, stop}
        | {e for r in rects for e in ((r.x0, r.x1) if horizontal else (r.y0, r.y1))}
    )
    found: list[tuple[int, int, list[tuple[int, int]]]] = []
    for low, high in pairwise(e for e in edges if start <= e <= stop):
        spans: list[tuple[int, int]] = []
        for r in rects:
            along = (r.x0, r.x1) if horizontal else (r.y0, r.y1)
            if along[0] <= low and high <= along[1]:
                spans.append((r.y0, r.y1) if horizontal else (r.x0, r.x1))
        merged: list[tuple[int, int]] = []
        for lo, hi in sorted(spans):
            if merged and lo <= merged[-1][1]:
                merged[-1] = (merged[-1][0], max(merged[-1][1], hi))
            else:
                merged.append((lo, hi))
        found.append((low, high, merged))
    return found


if __name__ == "__main__":
    unittest.main()
