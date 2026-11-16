"""Tests the lowering's first vias above a matched device's metal
(cuts.py): which vias the graph joins to it on its layer
(`_joined_vias`), which of a layout's vias are held and how
(`matched_vias`), how far an array's region grows for the PDK's figure
along a wire and across a rail (`arrays`), and the metal that a matched
via's filled cuts stand in (`_on_line`, `_joined`), which keeps its one
cut where metal of its net would leave a gap beside it that no join as
wide as the layer's least width closes (`_unjoined`, `contact_cuts`), or
where it would stand nearer another net's metal than the space that the
separation proof holds between them, the drawn space or a spacing's
(`_keeps_space`, `_apart`)."""

from __future__ import annotations

import unittest
from typing import Any
from unittest import mock

from ic.ledare import units
from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Pin as CellPin
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, resistors, row, shield, single_cuts, tap
from ic.ledare.layout.routing.graph import (
    Boundary,
    Graph,
    Junction,
    NativeAccess,
    Pin,
    Segment,
    Spacing,
    Via,
)
from ic.ledare.layout.routing.lowered import apply_lowering, objects_of, request_of
from ic.ledare.layout.routing.lowering import assembly, cut_room, passes
from ic.ledare.layout.routing.lowering.cuts import (
    _apart,
    _Contact,
    _joined,
    _joined_vias,
    _on_line,
    _unjoined,
    contact_cuts,
    matched_vias,
)
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.spacings import (
    Asked,
    SpacesAsked,
    asked,
    spaces_asked,
)
from ic.ledare.layout.routing.lowering.widths import arrays
from ic.ledare.layout.routing.orders import bottom_to_top
from ic.ledare.layout.statements import LeastSpaces, Shielded
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Netlist, ground, inout, inp, out

GF180_PDK = pdks.load("gf180mcuD")
GF180 = Tech(GF180_PDK)

# gf180mcuD's figure for a matched device's first via1, by m1 and by m2.
FIGURES = {"via1": {"m1": 120, "m2": 120}}


# A matched via v at the origin, its one via1 cut and its m1 and m2 pads,
# along an m1 bar and an m2 wire of its net n, which `_matched` gives
# `contact_cuts` with metal drawn before the routing.
_PAD = Rect(-250, -250, 250, 250)
_BAR = Shape("m1", Rect(-2000, -250, 2000, 250), "n")
_WIRE = Rect(-2000, -250, 2000, 250)


def _matched(
    base: tuple[Shape, ...], wire: Rect = _WIRE, spaced: SpacesAsked | None = None
) -> list[Shape]:
    """What `contact_cuts` draws of the matched via v on ``base``, its m2
    wire at ``wire``, the spaces between nets that the proof holds
    ``spaced``."""

    def at_v(layer: str, rect: Rect) -> Footprint:
        return Footprint(
            "v",
            layer,
            "n",
            Expr("v.x", rect.x0),
            Expr("v.y", rect.y0),
            Expr("v.x", rect.x1),
            Expr("v.y", rect.y1),
            frozenset({"v"}),
        )

    half = GF180.cut_between("m1", "m2").size_nm // 2
    footprints = [
        at_v("via1", Rect(-half, -half, half, half)),
        at_v("m1", _PAD),
        at_v("m2", _PAD),
        Footprint(
            "wire",
            "m2",
            "n",
            Expr("$zero", wire.x0),
            Expr("$zero", wire.y0),
            Expr("$zero", wire.x1),
            Expr("$zero", wire.y1),
        ),
    ]
    points = {"$zero": 0, "v.x": 0, "v.y": 0}
    return [
        f.shape(points)
        for f in contact_cuts(
            GF180,
            Graph((Via("v", bottom="m1", top="m2"),), ()),
            {"v": "n"},
            footprints,
            base,
            lambda f: f.shape(points),
            {"v": FIGURES},
            spaced,
        )
    ]


class JoinedViasTest(unittest.TestCase):
    def _graph(self) -> Graph:
        """A strap's pin p and a second pin p2 of the same metal, a rail's
        pin r: a landing a, which an m1 chain through a junction joins to b,
        c on m2 beyond a, e at p2 and d at the rail."""
        return Graph(
            nodes=(
                Pin("p", source="strap"),
                Pin("p2", source="strap"),
                Pin("r", source="rail"),
                Via("a", bottom="m1", top="m2"),
                Junction("j", layer="m1"),
                Via("b", bottom="m1", top="m2"),
                Via("c", bottom="m1", top="m2"),
                Via("d", bottom="m1", top="m3", at="r"),
                Via("e", bottom="m1", top="m2", at="p2"),
            ),
            segments=(
                Segment("s1", "m1", "a", "j", "right"),
                Segment("s2", "m1", "j", "b", "up"),
                Segment("s3", "m2", "a", "c", "right"),
            ),
            accesses=(NativeAccess("acc", "p", "a", "up"),),
        )

    def test_the_vias_on_the_metal_that_joins_the_strap_are_held(self) -> None:
        """The landing, a via that an m1 chain joins to it, and one at
        another pin of the strap's metal are held; one that only m2 joins,
        and one at a rail that nothing joins to the strap, aren't."""
        graph = self._graph()
        nodes = {n.name: n for n in graph.nodes}
        held = _joined_vias(graph, nodes, frozenset({"strap"}), frozenset({"m1"}))
        self.assertEqual(held, {"a", "b", "e"})

    def test_a_rail_joined_to_the_strap_holds_its_via(self) -> None:
        """Where the rail is joined to the strap's metal, its via is held
        too."""
        graph = self._graph()
        nodes = {n.name: n for n in graph.nodes}
        held = _joined_vias(
            graph, nodes, frozenset({"strap", "rail"}), frozenset({"m1"})
        )
        self.assertEqual(held, {"a", "b", "d", "e"})


def _chain() -> tuple[Layout, dict[str, Shape]]:
    """Two moderately matched resistors of gf180mcuD in a resistor row, R1
    and R2, placed, and the rows' pins by name."""
    netlist = Netlist()
    unit = GF180_PDK.resistor_class("poly_high").resistor(l=5000)
    netlist.add("R1", unit, a="a", b="m", body="b")
    netlist.add("R2", unit, a="m", b="z", body="b")
    netlist.add_intents(*moderate_match(("R1", "R2")))
    block = netlist.build("chain", [inp("a"), out("m"), out("z"), inp("b")])
    layout = Layout(block, GF180_PDK)
    native = layout.place_rows(resistors("R1 R2", name="chain"))
    return layout, dict(native.pins)


class MatchedViasTest(unittest.TestCase):
    def test_a_via_at_a_matched_head_keeps_its_cut_within_it(self) -> None:
        """A via at a matched resistor's head has its m2 pad at the figure
        and its cut within the head by the figure, about the pin's point; a
        via that m1 joins to the head has both its pads at the figure; one
        at the body's rail, which nothing joins to the head, isn't held."""
        layout, pins = _chain()
        graph = Graph(
            nodes=(
                Pin("h", source="chain.R1.a"),
                Pin("r", source="chain.rail"),
                Via("v", bottom="m1", top="m2", at="h"),
                Via("x", bottom="m1", top="m2"),
                Via("w", bottom="m1", top="m2", at="r"),
            ),
            segments=(Segment("s", "m1", "v", "x", "right"),),
        )
        nodes = {n.name: n for n in graph.nodes}
        around, within = matched_vias(
            request_of(layout.snapshot(), graph, pins),
            graph,
            nodes,
            pins,
            tech=layout.tech,
        )
        self.assertEqual(
            around,
            {"v": {"via1": {"m2": 120}}, "x": {"via1": {"m1": 120, "m2": 120}}},
        )
        self.assertEqual(within, {"h": [Rect(-250, -250, 250, 250)]})

    def test_a_square_left_empty_is_refused(self) -> None:
        """Where the head's figure by m1 is half the cut, 130 nm, below 0,
        or the cut has no size, the square within the head would be empty,
        refused before `Rect` raises; at 125 nm below 0 it is 10 nm wide."""
        layout, pins = _chain()
        graph = Graph(
            nodes=(
                Pin("h", source="chain.R1.a"),
                Via("v", bottom="m1", top="m2", at="h"),
            ),
            segments=(),
        )
        nodes = {n.name: n for n in graph.nodes}
        request = request_of(layout.snapshot(), graph, pins)

        def tech(figure: int, size: int = 260) -> Tech:
            edited = pdk_pb2.Pdk()
            edited.CopyFrom(layout.tech.pdk.descriptor)
            for e in edited.signoff.matched_cuts.limits.enclosures:
                if e.layer == "m1":
                    e.enclosure_nm = figure
            for cut in edited.layout.cuts:
                if cut.name == "via1":
                    cut.size_nm = size
            return Tech(Pdk(edited))

        _, within = matched_vias(request, graph, nodes, pins, tech=tech(-125))
        self.assertEqual(within, {"h": [Rect(-5, -5, 5, 5)]})
        for figure, size, said in (
            (
                -130,
                260,
                "v: its via1 cut held within its pin by -130 nm on every side, the "
                "PDK's figure for a matched device's cuts by m1, which leaves no room",
            ),
            (120, 0, "v: its via1 cut 0 nm wide, which no square holds"),
        ):
            with self.subTest(figure=figure, size=size):
                with self.assertRaises(LayoutError) as caught:
                    matched_vias(request, graph, nodes, pins, tech=tech(figure, size))
                self.assertEqual(str(caught.exception), said)


class ArraysTest(unittest.TestCase):
    def _region(self, rail: int, around: bool) -> Rect:
        """The via1 region of a via at a rail `rail` nm tall, where a
        stated 0.9 um wire meets it."""
        via = Via("v", bottom="m1", top="m2", at="pin")
        wire = Segment("w", "m2", "v", "x", "right", width=900)
        regions = arrays(
            GF180,
            via,
            [wire],
            frozenset({"w"}),
            frozenset(),
            {"pin": Shape("m1", Rect(-5000, -rail // 2, 5000, rail // 2), "vdd")},
            {"pin"},
            {},
            (),
            FIGURES if around else None,
        )
        return regions["via1"]

    def test_the_figure_widens_the_region_along_the_wire(self) -> None:
        """Held at the figure, the region is wider by twice its excess over
        the layers' own enclosure, 0.12 um, so that it holds as many cuts as
        another via there."""
        plain = self._region(1020, around=False)
        held = self._region(1020, around=True)
        self.assertEqual((plain.width, plain.height), (900, 900))
        self.assertEqual((held.width, held.height), (1020, 1020))

    def test_across_a_rail_it_is_at_most_as_tall_as_the_rail(self) -> None:
        """Across a rail 0.5 um tall the region stays as tall as the rail,
        whose metal holds the pads."""
        held = self._region(500, around=True)
        self.assertEqual((held.width, held.height), (1020, 500))


class FilledCutsMetalTest(unittest.TestCase):
    def test_a_narrow_track_is_drawn_as_wide_as_the_figure_asks(self) -> None:
        """A track narrower across than the cut and the figure each side is
        made that wide about the cut's line; a wide one stays."""
        cut = Rect(0, 0, 260, 260)
        track = Rect(-1000, -60, 1000, 320)
        (made,) = _on_line([track], cut, 120)
        self.assertEqual(made, Rect(-1000, -120, 1000, 380))
        wide = Rect(-1000, -500, 1000, 760)
        self.assertEqual(_on_line([wide], cut, 120), (wide,))

    def test_metal_of_the_net_nearer_than_the_space_is_joined(self) -> None:
        """Metal of the net that stands nearer than m1's space is joined to
        what was added, a notch that DRC would find; another net's isn't."""
        added = [Shape("m1", Rect(0, 0, 500, 500), "n")]
        base = {
            "m1": [
                Shape("m1", Rect(600, 0, 1100, 500), "n"),
                Shape("m1", Rect(0, 600, 500, 1100), "other"),
            ]
        }
        (join,) = _joined(GF180, added, base, [], lambda f: f.shape({}))
        self.assertEqual(join.shape({"$zero": 0}).rect, Rect(500, 0, 600, 500))

    def test_no_join_is_narrower_than_the_layer_s_width(self) -> None:
        """Metal of the net beside what was added, facing it across m1's
        width, or a grid step less: the first is joined, the second not,
        as a join that narrow would be a width violation."""
        width, grid = GF180.width("m1"), GF180.grid
        added = [Shape("m1", Rect(0, 0, 500, 500), "n")]
        for across in (width, width - grid):
            with self.subTest(across=across):
                near = Shape("m1", Rect(600, 500 - across, 1100, 1000), "n")
                joins = _joined(GF180, added, {"m1": [near]}, [], lambda f: f.shape({}))
                self.assertEqual(
                    [j.shape({"$zero": 0}).rect for j in joins],
                    [Rect(500, 500 - across, 600, 500)] if across == width else [],
                )

    def test_metal_that_no_join_can_close_beside_keeps_one_cut(self) -> None:
        """Matched metal facing metal of its net across less than m1's
        width, which no join as narrow closes, is refused, and so is metal
        whose join would leave a gap of its own beside metal of the net,
        between two joins; metal joined across m1's width is kept."""
        width, grid = GF180.width("m1"), GF180.grid
        metal = {0: [Shape("m1", Rect(0, 0, 500, 500), "n")]}
        right = Shape("m1", Rect(600, 0, 1100, 500), "n")
        cases = {
            "narrow": (
                [Shape("m1", Rect(600, 500 - width + grid, 1100, 1000), "n")],
                {0},
            ),
            "wide": ([right], set()),
            # Below both, across m1's width of each: the join to the right
            # faces it across the gap between them, which no join closes.
            "beside": (
                [right, Shape("m1", Rect(500 - width, -500, 600 + width, -100), "n")],
                {0},
            ),
        }
        for name, (near, refused) in cases.items():
            with self.subTest(name):
                self.assertEqual(
                    _unjoined(GF180, metal, {"m1": near}, {}, lambda f: f.shape({})),
                    refused,
                )

    def test_a_matched_via_beside_a_narrow_notch_keeps_one_cut(self) -> None:
        """A matched via's cuts along an m1 bar and an m2 wire of its net,
        the metal around them at the figure: with metal of the net above the
        bar facing that metal across less than m1's width, the via keeps
        its one cut, and draws no metal around it."""
        shapes = _matched((_BAR,))
        cuts = [s for s in shapes if s.layer == "via1"]
        self.assertGreaterEqual(len(cuts), 2)
        (around,) = [
            s.rect
            for s in shapes
            if s.layer == "m1" and s.rect not in (_BAR.rect, _PAD)
        ]
        width, grid = GF180.width("m1"), GF180.grid
        near = Shape(
            "m1",
            Rect(
                around.x1 - width + grid,
                around.y1 + 100,
                around.x1 + 1000,
                around.y1 + 600,
            ),
            "n",
        )
        shapes = _matched((_BAR, near))
        self.assertEqual(len([s for s in shapes if s.layer == "via1"]), 1)
        self.assertEqual([s.rect for s in shapes if s.layer == "m1"], [_PAD])

    def test_metal_of_the_net_that_covers_a_narrow_gap_leaves_none(self) -> None:
        """Under m1 of the net that covers the matched metal and the gaps
        about it, metal of the net that faces the matched metal across less
        than m1's width leaves no gap, as the cover fills it: the via keeps
        its cuts, as many as without it."""
        cover = Shape("m1", Rect(-2500, -750, 3310, 1350), "n")
        within = Shape("m1", Rect(1585, 350, 2810, 850), "n")
        self.assertTrue(cover.rect.contains(within.rect))
        cuts = [s for s in _matched((_BAR, cover)) if s.layer == "via1"]
        self.assertEqual(len(cuts), 7)
        self.assertEqual(
            [s for s in _matched((_BAR, cover, within)) if s.layer == "via1"], cuts
        )


# An m2 track as wide as m2's least, along which the metal around the cuts,
# as wide as a cut and the figure each side, stands 0.11 um past it.
_TRACK = Rect(-2000, -140, 2000, 140)


def _contact(net: str) -> _Contact:
    """A matched contact of ``net``, for `_apart`, which reads its net."""
    cut = GF180.cut("via1")
    single = Footprint(
        net,
        "via1",
        net,
        Expr("$zero", 0),
        Expr("$zero", 0),
        Expr("$zero", cut.size_nm),
        Expr("$zero", cut.size_nm),
    )
    return _Contact(
        single,
        cut,
        Rect(0, 0, cut.size_nm, cut.size_nm),
        net,
        (),
        (),
        cut_room.Enclosures(below=(0, 0), above=(0, 0)),
    )


class SpacesTest(unittest.TestCase):
    """The metal around a matched via's cuts keeps from another net's
    metal the space that the separation proof holds between their shapes,
    as it keeps the via's pad and its track: the drawn space, where no
    `least_spaces` statement covers the two, and a spacing's distance;
    where it doesn't, the via keeps its one cut."""

    def _drawn(
        self, other: Shape, spaced: SpacesAsked | None
    ) -> tuple[list[Shape], list[Rect]]:
        """The cuts that v draws along the track, and its m2 around them."""
        shapes = _matched((_BAR, other), _TRACK, spaced)
        cuts = [s for s in shapes if s.layer == "via1"]
        metal = [
            s.rect
            for s in shapes
            if s.layer == "m2" and s.net == "n" and s.rect not in (_TRACK, _PAD)
        ]
        return cuts, metal

    def test_it_keeps_the_drawn_space(self) -> None:
        # Another net's m2 above the track's right part, 0.29 um above the
        # metal's top, which m2's least, 0.28 um, lets stand but not the
        # drawn 0.31 um, which the pad and the track keep from it. With
        # m2's least alone, or a statement that lets the two nets stand at
        # it, the metal stands there; at the drawn space, v keeps one cut.
        other = Shape("m2", Rect(600, _PAD.y1 + 290, 2000, 1000), "other")
        least = LeastSpaces(("other",), ("m2",), "a test's")
        for spaced, kept in (
            (Asked(), True),
            (spaces_asked(GF180, [], [least]), True),
            (spaces_asked(GF180, []), False),
        ):
            with self.subTest(kept=kept):
                cuts, metal = self._drawn(other, spaced)
                if kept:
                    self.assertGreaterEqual(len(cuts), 2)
                    (around,) = metal
                    self.assertGreater(around.x1, other.rect.x0)
                    self.assertEqual(other.rect.y0 - around.y1, 290)
                else:
                    self.assertEqual(len(cuts), 1)
                    self.assertEqual(metal, [])

    def test_it_keeps_a_spacing_s_distance(self) -> None:
        # A spacing keeps n twice m2's least, 0.56 um, from other, which the
        # pad and the track keep: the metal, 0.45 um below it, keeps the
        # drawn space but not the spacing's, so v keeps one cut.
        other = Shape("m2", Rect(810, 700, 2000, 1200), "other")
        spacing = Spacing("s", ("n",), ("other",), 2)
        for spaced, kept in (
            (spaces_asked(GF180, []), True),
            (spaces_asked(GF180, [spacing]), False),
        ):
            with self.subTest(kept=kept):
                cuts, metal = self._drawn(other, spaced)
                self.assertEqual(len(cuts) >= 2, kept)
                self.assertEqual(bool(metal), kept)

    def test_the_lowering_hands_the_cuts_its_proof_s_spaces(self) -> None:
        # A via at a matched resistor's head, its first request lowered by
        # the library in this process: the matched vias' cuts read the
        # spaces that the proof holds, gf180mcuD's drawn space between two
        # nets on m2 among them.
        layout, pins = _chain()
        graph = Graph(
            nodes=(
                Pin("h", source="chain.R1.a"),
                Via("v", bottom="m1", top="m2", at="h"),
                Junction("j", layer="m2"),
            ),
            segments=(Segment("s", "m2", "v", "j", "right"),),
        )
        handed: list[SpacesAsked | None] = []

        def cuts(*args: Any, **kwargs: Any) -> list[Footprint]:
            handed.append(args[7] if len(args) > 7 else kwargs.get("spaced"))
            return contact_cuts(*args, **kwargs)

        with mock.patch.object(assembly, "contact_cuts", cuts):
            passes.first(request_of(layout.snapshot(), graph, pins))
        self.assertTrue(handed)
        for spaced in handed:
            self.assertEqual(asked(spaced, "m2", "a", "z"), GF180.drawn_space("m2"))

    def test_two_matched_vias_of_two_nets_keep_the_drawn_space(self) -> None:
        # v of n at the origin and w of o at (3, 0.79) um, each along an m1
        # bar and an m2 track of its net, the two tracks 0.51 um apart and
        # each pad at least the drawn space from the other's metal: the
        # metal around their cuts, 0.11 um past each track, faces the other
        # via's 0.29 um apart, which m2's least lets stand but not the
        # drawn space, so at the drawn space both keep one cut.
        half = GF180.cut("via1").size_nm // 2

        def via(name: str, net: str) -> list[Footprint]:
            """Via ``name``'s cut and pads about its point."""
            return [
                Footprint(
                    name,
                    layer,
                    net,
                    Expr(name + ".x", r.x0),
                    Expr(name + ".y", r.y0),
                    Expr(name + ".x", r.x1),
                    Expr(name + ".y", r.y1),
                    frozenset({name}),
                )
                for layer, r in (
                    ("via1", Rect(-half, -half, half, half)),
                    ("m1", _PAD),
                    ("m2", _PAD),
                )
            ]

        def track(net: str, rect: Rect) -> Footprint:
            """``net``'s m2 track at ``rect``."""
            return Footprint(
                net + ".track",
                "m2",
                net,
                Expr("$zero", rect.x0),
                Expr("$zero", rect.y0),
                Expr("$zero", rect.x1),
                Expr("$zero", rect.y1),
            )

        footprints = [
            *via("v", "n"),
            *via("w", "o"),
            track("n", Rect(-500, -140, 4000, 140)),
            track("o", Rect(-1000, 650, 3500, 930)),
        ]
        base = (
            Shape("m1", Rect(-500, -250, 2000, 250), "n"),
            Shape("m1", Rect(1000, 540, 3500, 1040), "o"),
        )
        points = {"$zero": 0, "v.x": 0, "v.y": 0, "w.x": 3000, "w.y": 790}
        graph = Graph(
            (Via("v", bottom="m1", top="m2"), Via("w", bottom="m1", top="m2")), ()
        )
        for spaced, kept in (
            (Asked(), True),
            (spaces_asked(GF180, []), False),
        ):
            with self.subTest(kept=kept):
                shapes = [
                    f.shape(points)
                    for f in contact_cuts(
                        GF180,
                        graph,
                        {"v": "n", "w": "o"},
                        footprints,
                        base,
                        lambda f: f.shape(points),
                        {"v": FIGURES, "w": FIGURES},
                        spaced,
                    )
                ]
                cuts = [s for s in shapes if s.layer == "via1"]
                self.assertEqual(len(cuts) > 2, kept)
                if kept:
                    up = [s.rect for s in shapes if s.layer == "m2" and s.net == "o"]
                    down = [s.rect for s in shapes if s.layer == "m2" and s.net == "n"]
                    self.assertEqual(
                        min(o.y0 - n.y1 for o in up for n in down if o.y0 > n.y1),
                        290,
                    )

    def test_two_nets_metal_keeps_the_drawn_space(self) -> None:
        # Two nets' matched metal on m2, 0.29 um apart: at m2's least both
        # keep their cuts; at the drawn space, neither does.
        metal = {
            0: [Shape("m2", Rect(0, 0, 500, 500), "a")],
            1: [Shape("m2", Rect(790, 0, 1290, 500), "b")],
        }
        contacts = [_contact("a"), _contact("b")]
        self.assertEqual(_apart(GF180, contacts, metal, Asked()), set())
        self.assertEqual(
            _apart(GF180, contacts, metal, spaces_asked(GF180, [])), {0, 1}
        )


class ShieldsTest(unittest.TestCase):
    def test_matched_metal_keeps_out_of_a_shield_s_gap(self) -> None:
        # A matched pair's strap of a, landed on by v, whose m2 track rises
        # beneath vss's m3, which shields b's m3 column beside it, 0.30 um
        # off. v keeps one cut by its statement, so its cuts are filled
        # after the solve, along the strap: their m2, the figure each side,
        # stands 0.11 um past the track, into the gap between the shield
        # and b's column, which the shield's check refuses. v keeps its one
        # cut instead, and the check finds nothing, as before the routing.
        # An order keeps v above a's gate head, whose corner its pad would
        # otherwise stand 0.13 um from, which the proof lacks.
        core = GF180_PDK.device_class("core")
        pair = core.nmos(w=units.um(4), l=units.um(1))
        netlist = Netlist()
        netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
        netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
        netlist.add_intents(*moderate_match(("M1", "M2")))
        block = netlist.build("kept", [inout("a"), inout("b"), ground("vss")])
        layout = Layout(block, GF180_PDK)
        native = layout.place_rows(
            row("M1 M2", sd="up", name="pair"), tap("vss", name="vss"), gaps=[1000]
        )
        strap = native.pins["pair.a.sd.2"].rect
        # The track's centre, on the strap's.
        x = (strap.x0 + strap.x1) // 2
        # From above v's pad to past the strap's top.
        low, high = strap.y0 + 755, strap.y1 + 105
        shields = [
            Shape("m3", Rect(x - 1000, low, x + 150, high), "vss"),
            Shape("m3", Rect(x + 1030, low, x + 2020, high), "vss"),
        ]
        signal = Shape("m3", Rect(x + 450, low, x + 730, high), "b")
        for shape in (*shields, signal):
            layout.add(shape.layer, shape.rect, shape.net)
        statement = shield("b", by="vss")
        layout.state(statement, single_cuts("a", at="v", why="a test's"))
        landed = [CellPin("vss", s.layer, s.rect) for s in shields]

        def unshielded() -> list[str]:
            shapes = layout.snapshot().shapes
            return techniques.unshielded_columns(
                layout.tech, shapes, landed, [statement]
            )

        self.assertEqual(unshielded(), [])
        graph = Graph(
            (
                Pin("h", source="pair.a.sd.2"),
                Via("v", bottom="m1", top="m2"),
                Boundary("e", layer="m2", side="top"),
            ),
            (
                Segment("esc", "m1", "h", "v", "up"),
                Segment("s", "m2", "v", "e", "up"),
            ),
            (bottom_to_top(["native.pair.a.gate.0", "v"]),),
            accesses=(NativeAccess("acc", "h", "v", "up"),),
        )
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertEqual(unshielded(), [])
        cuts = [s for _, s in drawn.shapes if s.layer == "via1"]
        self.assertEqual(len(cuts), 1)

    def test_the_whole_drawing_keeps_the_shields(self) -> None:
        # Two matched vias of a, v and w, each along an m2 track of a and an
        # m1 bar, under b's m3 column, which vss's m3 shields either side.
        # Each fills two cuts along its track, their metal 1.02 um wide and
        # 0.50 um tall, which alone with what was drawn makes no column of
        # a's m2; but the two, and the joins that close the gaps between
        # them, stand as one strip 1.06 um tall, a column under b's. Each
        # via's metal checked alone, both passed; the whole drawing checked,
        # each keeps its one cut, and the check finds nothing.
        half, y = GF180.cut("via1").size_nm // 2, 560

        def via(name: str) -> list[Footprint]:
            """Via ``name``'s cut and pads, at the figure, about its point."""
            return [
                Footprint(
                    name,
                    layer,
                    "a",
                    Expr(name + ".x", r.x0),
                    Expr(name + ".y", r.y0),
                    Expr(name + ".x", r.x1),
                    Expr(name + ".y", r.y1),
                    frozenset({name}),
                )
                for layer, r in (
                    ("via1", Rect(-half, -half, half, half)),
                    ("m1", _PAD),
                    ("m2", _PAD),
                )
            ]

        def track(name: str, rect: Rect) -> Footprint:
            """a's m2 track ``name`` at ``rect``."""
            return Footprint(
                name,
                "m2",
                "a",
                Expr("$zero", rect.x0),
                Expr("$zero", rect.y0),
                Expr("$zero", rect.x1),
                Expr("$zero", rect.y1),
            )

        footprints = [
            *via("v"),
            *via("w"),
            track("tv", Rect(-250, -140, 770, 140)),
            track("tw", Rect(-250, y - 140, 770, y + 140)),
        ]
        shields = [
            Shape("m3", Rect(-900, -1000, -200, 2000), "vss"),
            Shape("m3", Rect(680, -1000, 1400, 2000), "vss"),
        ]
        base = [
            Shape("m1", Rect(-250, -250, 770, 250), "a"),
            Shape("m1", Rect(-250, y - 250, 770, y + 250), "a"),
            *shields,
            Shape("m3", Rect(100, -1000, 380, 2000), "b"),
        ]
        points = {"$zero": 0, "v.x": 0, "v.y": 0, "w.x": 0, "w.y": y}

        def at(f: Footprint) -> Shape:
            return f.shape(points)

        statement = Shielded("b", "vss")
        landed = [CellPin("vss", s.layer, s.rect) for s in shields]

        def unshielded(shapes: list[Shape]) -> list[str]:
            return techniques.unshielded_columns(
                GF180, [*base, *shapes], landed, [statement]
            )

        drawn = [at(f) for f in footprints]
        self.assertEqual(unshielded(drawn), [])
        graph = Graph(
            (Via("v", bottom="m1", top="m2"), Via("w", bottom="m1", top="m2")), ()
        )
        for stated, kept in (((), False), ((statement,), True)):
            with self.subTest(kept=kept):
                shapes = [
                    at(f)
                    for f in contact_cuts(
                        GF180,
                        graph,
                        {"v": "a", "w": "a"},
                        footprints,
                        base,
                        at,
                        {"v": FIGURES, "w": FIGURES},
                        None,
                        stated,
                    )
                ]
                cuts = [s for s in shapes if s.layer == "via1"]
                if kept:
                    self.assertEqual(unshielded(shapes), [])
                    self.assertEqual(len(cuts), 2)
                    continue
                self.assertEqual(len(cuts), 4)
                self.assertEqual(
                    unshielded(shapes),
                    [
                        'shield("b", by="vss"): b\'s m3 column at x = 0.24 um has '
                        "a's m2 column under it from y = -0.25 to 0.81 um"
                    ],
                )
                # Each via's metal, around its two cuts, drawn alone with what
                # was drawn, makes no column.
                metal = [
                    s
                    for s in shapes
                    if s.layer == "m2" and (s.rect.width, s.rect.height) == (1020, 500)
                ]
                self.assertEqual(len(metal), 2)
                for one in metal:
                    self.assertEqual(unshielded([*drawn, one]), [])


if __name__ == "__main__":
    unittest.main()
