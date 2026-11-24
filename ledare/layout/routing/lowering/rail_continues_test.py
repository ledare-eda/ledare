"""A rail's landings as the lowering takes them from a graph written by
hand, on a tail's row above its tap of the test's own: a pad that the rail
holds, which needs no space from the straps to it; and a wire that
continues the rail beyond its end, on to a landing and from there to the
cell's edge, one run as tall as the rail and the port's pin, and what the
lowering refuses of one. The crate's tests hold the refusals' words
(proofs_tests.rs); these hold that the Python entry raises them, as the
pictures' landings_test held them (stick_blocks.md, 7e5)."""

from __future__ import annotations

import unittest
from dataclasses import replace
from typing import Literal

from ledare import units
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.graph import (
    Boundary,
    Export,
    Graph,
    Pin,
    Segment,
    Via,
)
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout


def _placed() -> tuple[Layout, NativeRows]:
    """A tail, M0 of twelve fingers beside its diode, M5, of two, split
    about the axis, above a tap of vss, on gf180mcuD."""
    pdk = pdks.load("gf180mcuD")
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M0",
        core.nmos(w=units.um(24), l=units.um(1), fingers=12),
        d="tail",
        g="ibias",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M5",
        core.nmos(w=units.um(4), l=units.um(1), fingers=2),
        d="ibias",
        g="ibias",
        s="vss",
        b="vss",
    )
    block = netlist.build("rail_tail", [inout("tail"), inout("ibias"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("tail", "M5", "M0", sd="down", right=["M0", "M5"]),
            case_drawing.taps("taps", "vss"),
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


def _continued(native: NativeRows, side: Literal["left", "right"] = "left") -> Graph:
    """The rail taken on to a landing beyond its left end, and on from there
    to the cell's ``side`` edge, the port's pin the whole run, and a column
    up from the landing to the top edge."""
    rail, _ = _rail(native)
    return Graph(
        nodes=(
            Pin("end", rail),
            Via("landing", "m1", "m2"),
            Boundary("edge", "m1", side),
            Boundary("top", "m2", "top"),
        ),
        segments=(
            Segment("to", "m1", "end", "landing", "left", continues=True),
            Segment("on", "m1", "landing", "edge", side, continues=True),
            Segment("up", "m2", "landing", "top", "up"),
        ),
        exports=(Export("vss", "on", run=True),),
    )


class RailContinuesTest(unittest.TestCase):
    def test_a_pad_that_the_rail_holds_needs_no_space_from_its_straps(
        self,
    ) -> None:
        # A via at a pin of the rail and a strap from each source to
        # another, with no order between them: the pin's window holds the
        # via's pad within the rail, which joins the pad and the straps'
        # feet.
        layout, native = _placed()
        (tail,) = [r for r in native.rows if r.rail is None]
        rail, rect = _rail(native)
        nodes: list[Pin | Via | Boundary] = []
        segments: list[Segment] = []
        for k, source in enumerate(tail.sources("vss", kind="sd")):
            nodes += [Pin(f"source{k}", source), Pin(f"foot{k}", rail)]
            segments.append(
                Segment(f"strap{k}", "m1", f"source{k}", f"foot{k}", "down")
            )
        nodes += [
            Pin("tap", rail),
            Via("landing", "m1", "m2", at="tap"),
            Boundary("top", "m2", "top"),
        ]
        segments.append(Segment("up", "m2", "landing", "top", "up"))
        drawn = apply_lowering(
            layout,
            Graph(nodes=tuple(nodes), segments=tuple(segments)),
            native.pins,
            _layerless(native),
        )
        (pad,) = [s.rect for o, s in drawn.shapes if o == "landing" and s.layer == "m1"]
        self.assertTrue(rect.contains(pad))

    def test_a_wire_continues_the_rail_on_from_one_that_does(self) -> None:
        layout, native = _placed()
        _, rail = _rail(native)
        drawn = apply_lowering(
            layout, _continued(native), native.pins, _layerless(native)
        )
        runs = dict(drawn.runs)
        (head,) = [h for h, members in runs.items() if "to" in members]
        self.assertEqual(set(runs[head]), {"to", "on"})
        rect = dict(drawn.shapes)[head].rect
        self.assertEqual((rect.y0, rect.y1), (rail.y0, rail.y1))
        # Its pin is the whole run, from the rail's end to the edge.
        (pin,) = [p for p in layout.cell.pins if p.net == "vss"]
        self.assertEqual(pin.rect, rect)
        self.assertEqual(pin.rect.x0, layout.cell.bbox.x0)

    def test_it_goes_on_from_such_a_wire_only(self) -> None:
        layout, native = _placed()
        graph = _continued(native)
        segments = {s.name: s for s in graph.segments}
        rail, _ = _rail(native)
        refused = {
            # Its start isn't the end of a wire that continues the rail.
            "on: continues a rail, but its start, landing, is no terminal's "
            "pin, nor the end of a segment that continues one": [
                replace(segments["to"], continues=False),
                segments["on"],
                segments["up"],
            ],
            # Two go on from one point.
            "landing: starts two segments that continue a rail": [
                *segments.values(),
                replace(segments["on"], name="on.2"),
            ],
            # On m2, where the rail joins nothing.
            f"on: continues {rail}, a rail on m1, on m2: a rail is continued "
            "on its own layer": [
                segments["to"],
                replace(segments["on"], layer="m2"),
                segments["up"],
            ],
        }
        for message, chosen in refused.items():
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(LayoutError, message.replace(".", r"\.")),
            ):
                apply_lowering(
                    layout,
                    replace(graph, segments=tuple(chosen)),
                    native.pins,
                    _layerless(native),
                )

    def test_it_goes_on_one_way_from_a_wire_that_continues_the_rail(
        self,
    ) -> None:
        layout, native = _placed()
        rail, _ = _rail(native)
        with self.assertRaisesRegex(
            LayoutError,
            (
                f"on: continues {rail} right, from the end of a segment that "
                "continues it left: a rail is continued along it, one way"
            ).replace(".", r"\."),
        ):
            apply_lowering(
                layout, _continued(native, "right"), native.pins, _layerless(native)
            )


if __name__ == "__main__":
    unittest.main()
