"""Tests the lowering's first vias above a matched device's metal
(cuts.py): which vias the graph joins to it on its layer
(`_joined_vias`), which of a layout's vias are held and how
(`matched_vias`), how far an array's region grows for the PDK's figure
along a wire and across a rail (`arrays`), and the metal that a matched
via's filled cuts stand in (`_on_line`, `_joined`)."""

from __future__ import annotations

import unittest

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, resistors
from ic.ledare.layout.routing.graph import (
    Graph,
    Junction,
    NativeAccess,
    Pin,
    Segment,
    Via,
)
from ic.ledare.layout.routing.lowering.cuts import (
    _joined,
    _joined_vias,
    _on_line,
    matched_vias,
)
from ic.ledare.layout.routing.lowering.widths import arrays
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Netlist, inp, out

GF180_PDK = pdks.load("gf180mcuD")
GF180 = Tech(GF180_PDK)

# gf180mcuD's figure for a matched device's first via1, by m1 and by m2.
FIGURES = {"via1": {"m1": 120, "m2": 120}}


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
        around, within = matched_vias(layout.snapshot(), graph, nodes, pins)
        self.assertEqual(
            around,
            {"v": {"via1": {"m2": 120}}, "x": {"via1": {"m1": 120, "m2": 120}}},
        )
        self.assertEqual(within, {"h": [Rect(-250, -250, 250, 250)]})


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


if __name__ == "__main__":
    unittest.main()
