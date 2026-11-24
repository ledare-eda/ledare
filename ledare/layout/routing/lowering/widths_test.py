"""A graph's widths (graph.py's `Width`) as the lowering takes them from a
graph written by hand, on a switch's rows of the test's own: what it refuses
of a width, a layer that no width sizes, a width under its layer's least or
of an odd number of grid steps, a segment of another width, a net sized
twice or that the graph lacks, and a width that the layout states
otherwise; no array of the width's at a via's terminal, an array above it;
and one statement sizing a net that two lowerings draw, each on its own metal,
which `finish`'s check of the whole cell finds sized. What the lowering
refuses of a width as written, and the arrays where wide wires meet, the
crate's tests hold (widths_tests.rs); these hold that the Python entry
raises them in those words."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare import units
from ledare.layout import cell_pb2, techniques
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows, width
from ledare.layout.routing.graph import (
    Boundary,
    Direction,
    Graph,
    Pin,
    Segment,
    Side,
    Via,
    Width,
)
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout


def _switch() -> tuple[Layout, NativeRows]:
    """An NMOS switch of two fingers, M0, from out to vss, gated by g, above
    a tap of vss, on gf180mcuD."""
    pdk = pdks.load("gf180mcuD")
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M0",
        core.nmos(w=units.um(4), l=core.min_length_nm, fingers=2),
        d="out",
        g="g",
        s="vss",
        b="vss",
    )
    block = netlist.build("switch", [inout("out"), inout("g"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("switch", "M0", sd="down"),
            case_drawing.taps("vss", "vss"),
            gaps=[1000],
        )
    )
    return layout, native


def _pad(layout: Layout, native: NativeRows, k: int) -> Shape:
    """A pad of out's m1 above the rows, the ``k``-th from the left, drawn
    before the routing, as a contact's metal that isn't the routing's."""
    box = native.bbox
    pad = Rect(-1500 + 6000 * k, box.y1 + 2000, 1500 + 6000 * k, box.y1 + 5000)
    layout.cell.add("m1", pad, "out", cell_pb2.Shape.BLOCK)
    return Shape("m1", pad, "out")


def _run(k: int, layer: str, side: Side, direction: Direction, *widths: Width) -> Graph:
    """A via from the ``k``-th pad up to ``layer`` and a wire on it, going
    ``direction``, to the cell's ``side`` edge, with ``widths``."""
    return Graph(
        nodes=(
            Pin(f"c{k}", f"pad{k}"),
            Via(f"v{k}", "m1", layer, at=f"c{k}"),
            Boundary(f"edge{k}", layer, side),
        ),
        segments=(Segment(f"run{k}", layer, f"v{k}", f"edge{k}", direction),),
        widths=widths,
    )


class WidthsTest(unittest.TestCase):
    def test_a_layer_that_no_width_sizes_is_refused(self) -> None:
        # m1, the contacts' stubs and straps and the rails, a cut, and a
        # layer that isn't one of the PDK's metals, naming the width, its
        # statement, its net and the layer.
        for layer, message in (
            ("m1", r"m1 is no layer that a width sizes"),
            ("via2", r"via2 is a cut, not a metal"),
            ("m9", r"m9 is no metal of gf180mcuD"),
        ):
            with self.subTest(layer=layer):
                layout, native = _switch()
                pad = _pad(layout, native, 0)
                graph = _run(0, "m3", "top", "up", Width("w", ("out",), 2400, (layer,)))
                with self.assertRaisesRegex(
                    LayoutError,
                    f'^width w: width\\("out", 2400, layers="{layer}"\\): {message}',
                ):
                    apply_lowering(
                        layout, graph, {**native.pins, "pad0": pad}, objects_of(native)
                    )

    def test_a_width_stated_otherwise_to_the_layout(self) -> None:
        layout, native = _switch()
        pad = _pad(layout, native, 0)
        layout.state(width("out", 1000))
        graph = _run(0, "m3", "top", "up", Width("w", ("out",), 2400))
        with self.assertRaisesRegex(LayoutError, "out is already 1 um wide"):
            apply_lowering(
                layout, graph, {**native.pins, "pad0": pad}, objects_of(native)
            )

    def _refused(self, graph: Graph, message: str) -> None:
        """``graph`` lowered on a switch's rows above its pad refused in
        ``message``."""
        layout, native = _switch()
        pad = _pad(layout, native, 0)
        with self.assertRaisesRegex(LayoutError, message):
            apply_lowering(
                layout, graph, {**native.pins, "pad0": pad}, objects_of(native)
            )

    def test_a_width_under_a_layers_least(self) -> None:
        self._refused(
            _run(0, "m3", "top", "up", Width("w", ("out",), 200)),
            "under m3's least width, 0.28 um",
        )

    def test_an_odd_number_of_grid_steps(self) -> None:
        self._refused(
            _run(0, "m3", "top", "up", Width("w", ("out",), 2405)),
            "odd number of gf180mcuD's 5 nm grid",
        )

    def test_a_segment_of_another_width(self) -> None:
        graph = _run(0, "m3", "top", "up", Width("w", ("out",), 2400))
        (segment,) = graph.segments
        self._refused(
            replace(graph, segments=(replace(segment, width=1000),)),
            "by its own width, not 2.4 um",
        )

    def test_a_net_sized_twice_or_unknown(self) -> None:
        for widths, message in (
            (
                (Width("a", ("out",), 2400), Width("b", ("out",), 1000)),
                "out is sized by a too",
            ),
            ((Width("a", ("nothing",), 2400),), "nothing is no net"),
        ):
            with self.subTest(message=message):
                self._refused(_run(0, "m3", "top", "up", *widths), message)

    def test_a_via_at_a_terminal_has_no_widths_array_there(self) -> None:
        # A via at a terminal that isn't a rail, whose metal isn't the
        # routing's: at the terminal's layer, no array of the width's but
        # the room of two cuts that the solve chooses there, as at any via
        # of the lowering's, around which the realization adds none
        # (cuts.rs's `contact_cuts`); an array above it, where only stated
        # widths meet.
        layout, native = _switch()
        pad = _pad(layout, native, 0)
        drawn = apply_lowering(
            layout,
            _run(0, "m3", "top", "up", Width("w", ("out",), 2400)),
            {**native.pins, "pad0": pad},
            objects_of(native),
        )
        cuts = [shape.layer for owner, shape in drawn.shapes if owner == "v0"]
        self.assertEqual(cuts.count("via1"), 2)
        self.assertEqual(cuts.count("via2"), 16)

    def test_two_lowerings_of_a_net_share_its_width(self) -> None:
        # One statement sizes a net that two lowerings draw, one on m2 and
        # the other on m3: neither refuses the layer that it doesn't draw,
        # and finish's check of the whole cell finds both sized; with one
        # lowering alone, it finds m3 unsized. The first's run leaves its
        # pad away from the second's via, whose m2 pad the proof holds
        # apart from the net's metal that the routing doesn't join there.
        layout, native = _switch()
        stated = techniques.widened("out", 2400, ("m2", "m3"))
        pads = {f"pad{k}": _pad(layout, native, k) for k in range(2)}
        sized = Width("w", ("out",), 2400, ("m2", "m3"))
        runs: tuple[tuple[str, Side, Direction], ...] = (
            ("m2", "left", "left"),
            ("m3", "top", "up"),
        )
        for k, (layer, side, direction) in enumerate(runs):
            apply_lowering(
                layout,
                _run(k, layer, side, direction, sized),
                {**native.pins, **pads},
                objects_of(native),
            )
            unsized = techniques.narrow_wires(layout.tech, layout.cell.shapes, [stated])
            if k == 0:
                self.assertEqual(
                    unsized,
                    [
                        'width("out", 2400, layers=("m2", "m3")): out has no metal on '
                        "m3 to size"
                    ],
                )
        self.assertEqual(unsized, [])


if __name__ == "__main__":
    unittest.main()
