"""Supplies' and edges' wires as the lowering takes them from a graph written
by hand, on a pair's row above its tap of the test's own: a wire that
continues the rail to the edge, as tall as the rail, and only one marked
to; a wire as wide as its terminal that meets nothing unmarked; a rail
continued along it alone; a wire under its layer's least width refused; a
run's export, its whole run; a tie between an escape and the edge,
which takes the smaller cell; and a run or a column that ends at a port
alone, which its shortening places, beside the same run or column taken
on to the cell's edge, which changes nothing but its pin's own metal. As
the pictures' supplies_test and edges_test held them (stick_blocks.md,
7e5); a diagram can't write a run or a column that ends at a port
alone."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare import units
from ledare.layout.cell import Pin as CellPin
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing import Unproven
from ledare.layout.routing.graph import (
    Boundary,
    Export,
    Graph,
    Junction,
    NativeAccess,
    Node,
    Pin,
    Segment,
    Via,
)
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import Netlist, ground, inp, out

_PDKS = ("gf180mcuD", "sky130A")


def _placed(pdk_name: str) -> tuple[Layout, NativeRows]:
    """A pair, M1 | M2, its sources and bulks on vss, above a tap of vss,
    2 um apart."""
    pdk = pdks.load(pdk_name)
    device = pdk.device_class("core").nmos(w=units.um(4), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    netlist.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))
    block = netlist.build(
        "supplies",
        [inp("ina"), inp("inb"), out("outa"), out("outb"), ground("vss")],
    )
    layout = Layout(block, pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("pair", "M1", sd="down", right=["M2"]),
            case_drawing.taps("ground", "vss"),
            gaps=[2000],
        )
    )
    return layout, native


def _rail(native: NativeRows) -> tuple[str, Rect]:
    """The tap row's rail: its pin's name and its rectangle."""
    (rail,) = [r.rail for r in native.rows if r.rail is not None]
    return rail.name, rail.shape.rect


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects, each standing for every layer (`objects_of`, its
    layers dropped)."""
    return {name: replace(o, layers=()) for name, o in objects_of(native).items()}


def _pins(layout: Layout, net: str) -> list[CellPin]:
    return [p for p in layout.cell.pins if p.net == net]


def _lower(layout: Layout, native: NativeRows, graph: Graph) -> None:
    apply_lowering(layout, graph, native.pins, _layerless(native))


class SupplyWiresTest(unittest.TestCase):
    def test_a_wire_that_continues_the_rail_to_the_edge(self) -> None:
        # From the rail's end, at its height, as tall as it: no coordinate
        # but the rail's.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed(pdk)
                name, rail = _rail(native)
                graph = Graph(
                    nodes=(Pin("end", name), Boundary("edge", "m1", "left")),
                    segments=(
                        Segment("rail", "m1", "end", "edge", "left", continues=True),
                    ),
                    exports=(Export("vss", "rail"),),
                )
                drawn = apply_lowering(layout, graph, native.pins, _layerless(native))
                at = {n: (x, y) for n, x, y in drawn.points}
                half = rail.height // 2
                self.assertEqual(at["end"], (rail.x0 + half, rail.y0 + half))
                (pin,) = _pins(layout, "vss")
                self.assertEqual((pin.rect.y0, pin.rect.y1), (rail.y0, rail.y1))
                self.assertEqual(pin.rect.x0, layout.cell.bbox.x0)

    def _strapped(self, native: NativeRows, width: int, continues: bool) -> Graph:
        """The rail taken on to the left edge, of ``width`` (0 for its
        layer's least), marked to continue the rail where ``continues``,
        beside the pair's first source strapped down to the rail."""
        name, _ = _rail(native)
        (pair,) = [r for r in native.rows if r.rail is None]
        return Graph(
            nodes=(
                Pin("end", name),
                Boundary("edge", "m1", "left"),
                Pin("source", pair.sources("vss", kind="sd")[0]),
                Pin("tap", name),
            ),
            segments=(
                Segment(
                    "rail",
                    "m1",
                    "end",
                    "edge",
                    "left",
                    width=width,
                    continues=continues,
                ),
                Segment("strap", "m1", "source", "tap", "down"),
            ),
        )

    def test_only_a_wire_marked_to_continue_the_rail_continues_it(self) -> None:
        # Marked to continue the rail, the wire is as wide as it, and what
        # touches the rail joins it through the rail's metal. Unmarked,
        # whatever its width, the proof lacks the separation between it and
        # the strap; and a width other than the rail's can't continue it.
        layout, native = _placed("gf180mcuD")
        _, rail = _rail(native)
        half = rail.height // 2
        narrow = 2 * half - 4 * layout.tech.grid
        self.assertGreaterEqual(narrow, layout.tech.width("m1"))
        for width in (narrow, 2 * half):
            with self.subTest(width=width), self.assertRaisesRegex(Unproven, "rail"):
                layout, native = _placed("gf180mcuD")
                _lower(layout, native, self._strapped(native, width, False))
        layout, native = _placed("gf180mcuD")
        drawn = dict(
            apply_lowering(
                layout,
                self._strapped(native, 0, True),
                native.pins,
                _layerless(native),
            ).shapes
        )
        self.assertEqual(drawn["rail"].rect.height, rail.height)
        layout, native = _placed("gf180mcuD")
        with self.assertRaisesRegex(
            LayoutError, "rail: continues .*, which is .* um across it, but is"
        ):
            _lower(layout, native, self._strapped(native, narrow, True))

    def _up(self, native: NativeRows, width: int, continues: bool = False) -> Graph:
        """A wire from ina's gate to the top edge on the gate's layer."""
        gate = native.pins["pair.ina.gate.0"]
        return Graph(
            nodes=(
                Pin("gate", "pair.ina.gate.0"),
                Boundary("top", gate.layer, "top"),
            ),
            segments=(
                Segment(
                    "up",
                    gate.layer,
                    "gate",
                    "top",
                    "up",
                    width=width,
                    continues=continues,
                ),
            ),
        )

    def test_a_wire_as_wide_as_its_terminal_meets_nothing_unmarked(self) -> None:
        # Neither exported nor marked to continue the gate: where the cell
        # abuts its neighbours there, nothing of a neighbour's meets it, and
        # finish refuses it, as it refuses the same wire of the layer's
        # least width.
        layout, native = _placed("gf180mcuD")
        across = native.pins["pair.ina.gate.0"].rect.width
        for width in (across, 0):
            with self.subTest(width=width):
                layout, native = _placed("gf180mcuD")
                layout.abut("top")
                _lower(layout, native, self._up(native, width))
                with self.assertRaisesRegex(
                    LayoutError,
                    "ina is 0 um from the cell's top edge, where the cell abuts",
                ):
                    layout.finish()

    def test_only_a_rail_along_it_is_continued(self) -> None:
        # The same wire from the input's gate, marked to continue it: the
        # gate is no rail; and a rail is continued along it, left or right,
        # not across it.
        layout, native = _placed("gf180mcuD")
        with self.assertRaisesRegex(
            LayoutError, "up: continues pair.ina.gate.0, which is no rail"
        ):
            _lower(layout, native, self._up(native, 0, continues=True))
        layout, native = _placed("gf180mcuD")
        name, _ = _rail(native)
        across = Graph(
            nodes=(Pin("end", name), Boundary("bottom", "m1", "bottom")),
            segments=(Segment("down", "m1", "end", "bottom", "down", continues=True),),
        )
        with self.assertRaisesRegex(
            LayoutError,
            f"down: continues {name} down, across it: a rail is continued along "
            "it, left or right".replace(".", r"\."),
        ):
            _lower(layout, native, across)

    def test_a_wire_narrower_than_its_layer_allows_is_refused(self) -> None:
        layout, native = _placed("sky130A")
        graph = Graph(
            nodes=(Pin("a", next(iter(native.pins))), Junction("b", "m1")),
            segments=(Segment("w", "m1", "a", "b", "right", width=100),),
        )
        with self.assertRaisesRegex(
            LayoutError, "w: 0.1 um wide, under m1's least width, 0.14 um"
        ):
            _lower(layout, native, graph)

    def test_a_runs_export_is_its_whole_run(self) -> None:
        layout, native = _placed("gf180mcuD")
        name, _ = _rail(native)
        graph = Graph(
            nodes=(
                Pin("tap", name),
                Via("landing", "m1", "m3", at="tap"),
                Boundary("top", "m3", "top"),
                Boundary("bottom", "m3", "bottom"),
            ),
            segments=(
                Segment("upper", "m3", "landing", "top", "up"),
                Segment("lower", "m3", "landing", "bottom", "down"),
            ),
            exports=(Export("vss", "upper", run=True),),
        )
        drawn = apply_lowering(layout, graph, native.pins, _layerless(native))
        x = {n: x for n, x, _ in drawn.points}["landing"]
        (pin,) = _pins(layout, "vss")
        box = layout.cell.bbox
        self.assertEqual((pin.rect.y0, pin.rect.y1), (box.y0, box.y1))
        self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * x)

    def test_a_tie_between_an_escape_and_the_edge_takes_the_smaller_cell(
        self,
    ) -> None:
        # vss rises from the ground tap's rail to a via, whose m3 runs down
        # past the rail to the bottom edge. On sky130A, while the m3's least
        # area sets the edge, raising the via lengthens its escape as much
        # as it raises the edge, so the wire length ties; the lowering takes
        # the smaller cell, the one that the rows set.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed(pdk)
                before = layout._extent()
                name, _ = _rail(native)
                (pair,) = [r for r in native.rows if r.declaration.name == "pair"]
                graph = Graph(
                    nodes=(
                        Pin("tap", name, native_area=True),
                        Via("via", "m1", "m3"),
                        Boundary("down", "m3", "bottom"),
                    ),
                    segments=(
                        Segment("escape", "m1", "tap", "via", "up"),
                        Segment("pin", "m3", "via", "down", "down"),
                    ),
                    orders=(
                        SpatialOrder("bottom_to_top", ("via", pair.obstacle), "under"),
                    ),
                    exports=(Export("vss", "pin"),),
                )
                _lower(layout, native, graph)
                box = layout.cell.bbox
                self.assertEqual(box.y0, before.y0)
                self.assertEqual(_pins(layout, "vss")[0].rect.y0, box.y0)


def _ports(native: NativeRows, reach: bool, columns: bool) -> Graph:
    """The pictures' edges_test's SIDES or, with ``columns``, BOTH, as
    their pictures expand: with ``columns``, the inputs rise from their
    gates' vias on m3 and the outputs fall from their drains' vias on m3,
    past the ground's rail; else the inputs leave their gates' vias on m2,
    ina to the left and inb to the right. Each run ends at the cell's edge
    where ``reach``, and else at a free end, its port, and is exported."""
    (pair,) = [r for r in native.rows if r.declaration.name == "pair"]
    (rail,) = [r.rail for r in native.rows if r.rail is not None]
    layer = "m3" if columns else "m2"
    nodes: list[Node] = []
    segments: list[Segment] = []
    accesses: list[NativeAccess] = []
    orders: list[SpatialOrder] = []
    exports: list[Export] = []
    runs: dict[str, list[str]] = {}
    nets = ("ina", "inb", "outa", "outb") if columns else ("ina", "inb")
    for net in nets:
        gate = net.startswith("in")
        (source,) = pair.sources(net, kind="gate" if gate else "sd")
        access = f"pair.{net}.access"
        via = f"{access}.via"
        side = "up" if gate else "down"
        nodes += [Pin(source, source), Via(via, "m1", layer)]
        segments.append(Segment(f"{access}.escape", "m1", source, via, side))
        accesses.append(NativeAccess(access, source, via, side))
        if gate:
            orders.append(SpatialOrder("bottom_to_top", (pair.obstacle, via)))
        else:
            orders += [
                SpatialOrder("bottom_to_top", (rail.obstacle, via)),
                SpatialOrder("bottom_to_top", (via, pair.obstacle)),
            ]
        if columns:
            edge = "top" if gate else "bottom"
        else:
            edge = "left" if net == "ina" else "right"
        end = f"end.{net}"
        nodes.append(Boundary(end, layer, edge) if reach else Junction(end, layer))
        run = f"run.{net}"
        if edge == "top":
            segments.append(Segment(run, layer, via, end, "up"))
        elif edge == "bottom":
            segments.append(Segment(run, layer, end, via, "up"))
        elif edge == "left":
            segments.append(Segment(run, layer, end, via, "right"))
        else:
            segments.append(Segment(run, layer, via, end, "right"))
        if not columns:
            orders.append(SpatialOrder("bottom_to_top", (pair.obstacle, run)))
        exports.append(Export(net, run))
        runs.setdefault("in" if gate else "out", []).append(run)
    if columns:
        # Each a run left of the other's, and of its via.
        for kind, (a, b) in runs.items():
            layers = (layer,)
            orders += [
                SpatialOrder("left_to_right", (a, b), layers=layers),
                SpatialOrder(
                    "left_to_right", (a, f"pair.{kind}b.access.via"), layers=layers
                ),
            ]
    return Graph(
        nodes=tuple(nodes),
        segments=tuple(segments),
        orders=tuple(orders),
        exports=tuple(exports),
        accesses=tuple(accesses),
    )


def _ported(pdk: str, reach: bool, columns: bool) -> tuple[Layout, DrawnGraph]:
    """`_ports`'s graph lowered on the pair's rows on ``pdk``: the layout
    and what it drew."""
    layout, native = _placed(pdk)
    graph = _ports(native, reach, columns)
    return layout, apply_lowering(layout, graph, native.pins, objects_of(native))


def _pad(drawn: DrawnGraph, net: str, layer: str) -> Rect:
    """The pad on ``layer`` of ``net``'s via."""
    (pad,) = [
        s.rect
        for o, s in drawn.shapes
        if o == f"pair.{net}.access.via" and s.layer == layer
    ]
    return pad


class PortsTest(unittest.TestCase):
    def assertWithin(self, pin: Rect, pad: Rect) -> None:
        self.assertTrue(
            pad.x0 <= pin.x0
            and pin.x1 <= pad.x1
            and pad.y0 <= pin.y0 <= pin.y1 <= pad.y1,
            f"{pin} within {pad}",
        )

    def test_a_run_that_ends_at_a_port_alone_is_placed_by_its_shortening(
        self,
    ) -> None:
        # ina's run ends at its port, which holds nothing in place, and
        # nothing that is placed stands left of it: the wire's length, which
        # the solve makes least, places it, as near its via as the wire can
        # be, as it places inb's end right of its via (decisions/routing.md,
        # "The lowering's objective is lexicographic: ..."). On sky130A each
        # pin stands on its gate's via, on the run's m2. On gf180mcuD the
        # pin, m2's least width, 280 nm, holds a via2's pad across, so the
        # lowering holds it the pad's 380 nm long, from the via outward ("A
        # block whose pins a parent lands on draws its pin columns a via's
        # pad wide, ..."): from within the via's pad to past its outer edge,
        # as short as that allows.
        layout, drawn = _ported("sky130A", reach=False, columns=False)
        for net in ("ina", "inb"):
            (pin,) = _pins(layout, net)
            self.assertWithin(pin.rect, _pad(drawn, net, "m2"))
        layout, drawn = _ported("gf180mcuD", reach=False, columns=False)
        for net, outward in (("ina", -1), ("inb", 1)):
            with self.subTest(net=net):
                (pin,) = _pins(layout, net)
                rect, pad = pin.rect, _pad(drawn, net, "m2")
                self.assertEqual((rect.width, rect.height), (380, 280))
                self.assertTrue(pad.y0 <= rect.y0 and rect.y1 <= pad.y1)
                if outward < 0:
                    self.assertTrue(rect.x0 < pad.x0 < rect.x1 <= pad.x1)
                else:
                    self.assertTrue(pad.x0 <= rect.x0 < pad.x1 < rect.x1)

    def test_a_column_that_ends_at_a_port_alone_is_placed_by_its_shortening(
        self,
    ) -> None:
        # The outputs' columns end below the ground's rail at their ports,
        # which nothing placed lies below: the wire's least length raises
        # each to its drain's via, where its pin stands, on the column's
        # m3, and no longer crosses the rail.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, drawn = _ported(pdk, reach=False, columns=True)
                for net in ("outa", "outb"):
                    (pin,) = _pins(layout, net)
                    self.assertWithin(pin.rect, _pad(drawn, net, "m3"))

    def test_a_pin_changes_nothing_but_its_own_metal(self) -> None:
        # The same runs and columns taken on to the cell's edges draw the
        # same cell: every shape but the pins' own metal where it was, each
        # pin over the one that ends at its port, and the cell as large.
        for pdk in _PDKS:
            for columns in (False, True):
                with self.subTest(pdk=pdk, columns=columns):
                    reaching, _ = _ported(pdk, reach=True, columns=columns)
                    short, _ = _ported(pdk, reach=False, columns=columns)
                    self.assertEqual(reaching.cell.bbox, short.cell.bbox)
                    pins = {(p.net, p.layer) for p in reaching.cell.pins}

                    def others(layout: Layout) -> list[tuple[str, Rect, str]]:
                        shapes: list[Shape] = list(layout.cell.shapes)
                        return sorted(
                            (s.layer, s.rect, s.net)
                            for s in shapes
                            if (s.net, s.layer) not in pins
                        )

                    self.assertEqual(others(reaching), others(short))
                    for pin in reaching.cell.pins:
                        (before,) = _pins(short, pin.net)
                        self.assertTrue(pin.rect.contains(before.rect))


if __name__ == "__main__":
    unittest.main()
