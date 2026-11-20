"""That stick_pictures.py's normal form (`said`) tells apart what a port
must not change unnoticed, and reads alike what differs only in how a
graph is written, on the lowering's first requests of some of the blocks'
pictures (`stick_pictures.picture`), changed in memory:

- it reads a single cut at one via fewer, an access moved to another
  layer with its vias, and one of two like exports taken away, as a
  review's probes changed them, which its first form read alike; a cell
  that isn't its own image top to bottom where the picture's is, as the
  mirror bank's diagram drew it once before it drew from its own, a layer
  left open, edges abutted
  at and pins' places other than the request's, a statement, an
  order among them, stated after the request, and a substrate tap drawn
  after it: what a draw sets outside
  the request, each set after the lowering, as a block's Python could
  set it after its picture's `draw`, and read by the draw's capture
  (`stick_pictures.picture`); and the kinds of difference that
  `EXPECTED` pins explain a line only in the variants that they name,
  so that a single cut pinned for gf180mcuD is unexplained on sky130A;
- it reads alike a segment split in two, an exported one among them, the
  graph's names all renamed, and a stack of vias drawn as two vias, one
  on the other, as a picture's via from m1 to m3 and a diagram's two.

Its arguments are stick_pictures_test's, of which it reads `--variant`:
the variants, by their rlocation paths (`stick_layouts.Variant`). It probes
the resistor preamplifier's picture besides, which no argument gives, as
the block has no diagram (`_RESISTOR_PREAMP`)."""

from __future__ import annotations

import argparse
import dataclasses
import functools
import sys
import unittest
from collections.abc import Callable
from unittest import mock

from python.runfiles import runfiles

from framework_tests import stick_layouts
from framework_tests.stick_pictures import (
    EXPECTED,
    Asked,
    Difference,
    picture,
    said,
    sort_out,
)
from ledare.layout.layout import Layout, Routed, order
from ledare.layout.routing.graph import (
    Boundary,
    Graph,
    Junction,
    Node,
    Pin,
    Segment,
    Via,
)
from ledare.layout.routing.lowering.request import Request
from ledare.layout.statements import NoEndPads, Sided, SingleCuts, Stated, TwoCuts
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import EdgePin
from ledare.pdk import pdk as pdk_lib
from ledare.units import nm

_VARIANTS: dict[str, stick_layouts.Variant] = {}

# The resistor preamplifier on sky130A, its one PDK: the last block whose
# port waits, for Stick's hierarchy (proposals/stick_blocks.md, step 5), so
# its picture stays while the others' go, and the cases probe it where they
# probed a block that has left the pictures. It has no diagram, so
# stick_pictures_test's arguments give no variant of it: the test makes
# its own, of which `picture` reads the block, the name and the PDK alone.
_RESISTOR_PREAMP = "resistor_preamp on sky130A"


@functools.cache
def _picture(label: str) -> Asked:
    """What the picture of the variant `label` asks of the lowering."""
    return picture(_VARIANTS[label])


def _said(label: str, asked: Asked) -> frozenset[str]:
    """What `asked` says in the normal form, on the PDK of the variant
    `label`."""
    return said(asked, Tech(pdk_lib.load(_VARIANTS[label].pdk)).conductors)


def _drawn_after(label: str, after: Callable[[Layout], None]) -> Asked:
    """What the picture of the variant `label` asks, drawn as the layout
    action draws it, but with `after` called on its layout once the
    lowering's drawing is applied to it, as a block's Python could change
    the layout after its picture's `draw` lowers."""
    apply = Layout.apply

    def applied(layout: Layout, routed: Routed) -> None:
        apply(layout, routed)
        after(layout)

    with mock.patch.object(Layout, "apply", applied):
        return picture(_VARIANTS[label])


def _changed(asked: Asked, change: Callable[[Request], Request]) -> Asked:
    """`asked`, its request changed by `change`."""
    return dataclasses.replace(asked, request=change(asked.request))


def _graph(request: Request, **fields: object) -> Request:
    """`request`, its graph's `fields` replaced."""
    return dataclasses.replace(
        request, graph=dataclasses.replace(request.graph, **fields)
    )


def _split(request: Request, name: str) -> Request:
    """`request`, its segment `name` split in two at a new junction, the
    first half keeping its name, and its exports with it."""
    segment = next(s for s in request.graph.segments if s.name == name)
    middle = Junction(f"{name}.middle", segment.layer)
    halves = (
        dataclasses.replace(segment, end=middle.name),
        dataclasses.replace(segment, name=f"{name}.second", start=middle.name),
    )
    return _graph(
        request,
        nodes=(*request.graph.nodes, middle),
        segments=tuple(
            half
            for s in request.graph.segments
            for half in (halves if s.name == name else (s,))
        ),
    )


def _renamed(request: Request) -> Request:
    """`request`, every name of its graph's nodes, segments and accesses
    written otherwise, where the graph and the statements name them; the
    terminals that `Pin` nodes stand on keep theirs, as both sides name
    them alike. The orders, the correspondences and the withins, which the
    normal form doesn't read, are dropped."""
    names = {n.name for n in request.graph.nodes}
    names |= {s.name for s in request.graph.segments}

    def new(name: str) -> str:
        return f"renamed/{name}" if name in names else name

    def node(n: Node) -> Node:
        if isinstance(n, Via):
            return dataclasses.replace(
                n,
                name=new(n.name),
                at=None if n.at is None else new(n.at),
                on=None if n.on is None else (new(n.on[0]), new(n.on[1])),
            )
        assert isinstance(n, (Pin, Junction, Boundary))
        return dataclasses.replace(n, name=new(n.name))

    def statement(s: Stated) -> Stated:
        if isinstance(s, (SingleCuts, TwoCuts, NoEndPads)):
            return dataclasses.replace(s, at=tuple(map(new, s.at)))
        if isinstance(s, Sided):
            return dataclasses.replace(s, via=new(s.via), other=new(s.other))
        return s

    graph = request.graph
    return dataclasses.replace(
        request,
        stated=tuple(map(statement, request.stated)),
        graph=Graph(
            nodes=tuple(map(node, graph.nodes)),
            segments=tuple(
                dataclasses.replace(
                    s, name=new(s.name), start=new(s.start), end=new(s.end)
                )
                for s in graph.segments
            ),
            exports=tuple(
                dataclasses.replace(e, segment=new(e.segment)) for e in graph.exports
            ),
            accesses=tuple(
                dataclasses.replace(
                    a,
                    name=f"renamed/{a.name}",
                    pin=new(a.pin),
                    landing=new(a.landing),
                    envelope=tuple(map(new, a.envelope)),
                )
                for a in graph.accesses
            ),
            spacings=graph.spacings,
            widths=graph.widths,
            same_metals=graph.same_metals,
        ),
    )


def _unstacked(request: Request, name: str, middle: str) -> Request:
    """`request`, its via `name`, which spans `middle`, drawn as two vias,
    the upper landing on the lower alone, as a diagram draws a stack: the
    lower keeps the name, the segments above `middle` meet the upper, and a
    statement that names the via (`at`) names both, as a diagram's join
    names the vias of its stack."""
    via = next(n for n in request.graph.nodes if n.name == name)
    assert isinstance(via, Via)
    lower = dataclasses.replace(via, top=middle)
    upper = Via(f"{name}.upper", middle, via.top, on=(name, name))
    conductors = list(request.graph.nodes)
    conductors[conductors.index(via)] = lower
    conductors.append(upper)

    def above(s: Segment) -> bool:
        return s.layer == via.top

    def statement(s: Stated) -> Stated:
        if isinstance(s, (SingleCuts, TwoCuts, NoEndPads)) and name in s.at:
            return dataclasses.replace(s, at=(*s.at, upper.name))
        return s

    request = dataclasses.replace(request, stated=tuple(map(statement, request.stated)))
    return _graph(
        request,
        nodes=tuple(conductors),
        segments=tuple(
            dataclasses.replace(
                s,
                start=upper.name if s.start == name and above(s) else s.start,
                end=upper.name if s.end == name and above(s) else s.end,
            )
            for s in request.graph.segments
        ),
    )


class NormalFormTest(unittest.TestCase):
    def test_a_single_cut_at_one_via_fewer_differs(self) -> None:
        # No picture left states a single cut at some of a net's vias (the
        # resistor preamplifier states vss's whole), so the case states one
        # on its request, at two of inp's vias, and takes one of them away.
        label = _RESISTOR_PREAMP
        named = sorted(
            n.name
            for n in _picture(label).request.graph.nodes
            if isinstance(n, Via) and ".inp." in n.name
        )[:2]
        self.assertEqual(len(named), 2)

        def single(request: Request) -> Request:
            return dataclasses.replace(
                request,
                stated=(*request.stated, SingleCuts(("inp",), why="", at=tuple(named))),
            )

        asked = _changed(_picture(label), single)
        for via in named:
            with self.subTest(via):

                def without(request: Request, via: str = via) -> Request:
                    return dataclasses.replace(
                        request,
                        stated=tuple(
                            dataclasses.replace(
                                s, at=tuple(a for a in s.at if a != via)
                            )
                            if isinstance(s, SingleCuts)
                            else s
                            for s in request.stated
                        ),
                    )

                self.assertNotEqual(
                    _said(label, _changed(asked, without)), _said(label, asked)
                )

    def test_an_access_on_another_layer_differs(self) -> None:
        # The resistor preamplifier's access of inp's gate in its upper quad
        # row to its column E, moved from m2 to m3, its access's via then a
        # stack up to m3: the net has m2 and m3 elsewhere, so its layers
        # alone don't change.
        label = _RESISTOR_PREAMP
        asked = _picture(label)

        def moved(request: Request) -> Request:
            vias = {"quad1.inp.gate.access.via": {"top": "m3"}}
            return _graph(
                request,
                nodes=tuple(
                    dataclasses.replace(n, **vias[n.name]) if n.name in vias else n
                    for n in request.graph.nodes
                ),
                segments=tuple(
                    dataclasses.replace(s, layer="m3")
                    if s.name == "wire.quad1+2.E-S+19"
                    else s
                    for s in request.graph.segments
                ),
            )

        self.assertNotEqual(_said(label, _changed(asked, moved)), _said(label, asked))

    def test_one_of_two_like_exports_fewer_differs(self) -> None:
        # The resistor preamplifier's vdd, exported on a strap each side of
        # the axis, the left one taken away.
        for label, net in ((_RESISTOR_PREAMP, "vdd"),):
            with self.subTest(label):
                asked = _picture(label)
                exports = [e for e in asked.request.graph.exports if e.net == net]
                self.assertEqual(len(exports), 2)
                export = exports[0]

                def without(request: Request, export: object = export) -> Request:
                    return _graph(
                        request,
                        exports=tuple(e for e in request.graph.exports if e != export),
                    )

                self.assertNotEqual(
                    _said(label, _changed(asked, without)), _said(label, asked)
                )

    def test_a_cell_that_differs_top_to_bottom_differs(self) -> None:
        # A picture that is its own image top to bottom as a whole
        # (`mirror_y` without `within`), as the mirror bank's was before it
        # drew from its diagram, has its draw set it on the cell after its
        # lowering, outside the request, for its fill: a diagram's draw
        # that didn't set it differs, on a line that no kind explains, as
        # the mirror bank's once did. No picture left is, so the resistor
        # preamplifier's is marked so in memory.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertFalse(asked.outside.top_to_bottom)
        marked = dataclasses.replace(
            asked, outside=dataclasses.replace(asked.outside, top_to_bottom=True)
        )
        missing = _said(label, marked) - _said(label, asked)
        self.assertEqual(missing, {"cell is its own image top to bottom"})
        self.assertEqual(
            sort_out(label, missing, (), EXPECTED).unexplained,
            ("picture: cell is its own image top to bottom",),
        )

    def test_a_cell_marked_after_the_lowering_is_captured(self) -> None:
        # The resistor preamplifier's picture is no image of itself top to
        # bottom; its cell marked so after the lowering is read at `finish`.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertFalse(asked.outside.top_to_bottom)

        def marked(layout: Layout) -> None:
            layout.cell.top_to_bottom = True

        self.assertEqual(
            _said(label, _drawn_after(label, marked)) - _said(label, asked),
            {"cell is its own image top to bottom"},
        )

    def test_a_layer_left_open_after_the_lowering_is_captured(self) -> None:
        # A layer that the draw leaves open, which the fill reads: a
        # diagram that doesn't leave it open (`leave_open`), where the
        # picture's draw does, differs on a line that no kind explains: the
        # resistor preamplifier's leaves none open, so its draw leaves one
        # open here.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertEqual(asked.outside.open_layers, ())
        opened = _drawn_after(
            label, lambda layout: layout.leave_open("m4", why="a probe")
        )
        missing = _said(label, opened) - _said(label, asked)
        self.assertEqual(missing, {"leaves open m4"})
        self.assertEqual(
            sort_out(label, missing, (), EXPECTED).unexplained,
            ("picture: leaves open m4",),
        )

    def test_an_order_stated_after_the_lowering_is_captured(self) -> None:
        # An order stated after the request, which `finish` checks against
        # the drawn cell, a line by the things that it names, though the
        # request's orders are none of the normal form's.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertEqual(asked.outside.stated_after, ())
        first, second = (s.name for s in asked.request.graph.segments[:2])

        def ordered(layout: Layout) -> None:
            layout.state(order(first, second, "left of"))

        (after,) = _said(label, _drawn_after(label, ordered)) - _said(label, asked)
        self.assertTrue(after.startswith("after the request states order("), after)
        self.assertNotIn(first, after)

    def test_edges_abutted_after_the_lowering_are_captured(self) -> None:
        # The resistor preamplifier abuts at no edge in its request;
        # abutting at its left after the lowering changes what `finish`
        # checks.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertEqual(asked.outside.abutting, None)
        self.assertNotEqual(asked.request.placed.abutting, {"left"})
        abutted = _drawn_after(label, lambda layout: layout.abut("left"))
        self.assertEqual(
            _said(label, abutted) - _said(label, asked),
            {"after the request abuts at left"},
        )

    def test_pins_placed_after_the_lowering_are_captured(self) -> None:
        # The resistor preamplifier's parameters state no pin's place, so its
        # request carries none; a place stated after the lowering is one that
        # `finish` checks. No picture left declares a port's edge, which
        # `pins_at` asks of a port that it places, so that check is left out
        # of this draw, as is the generator's check that it gave the
        # parameters' pins alone (a block whose parameters state them gives
        # them to `pins_at` as stated, which its generator holds after it
        # draws).
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertEqual(asked.outside.pin_positions, ())
        stated = dict(asked.request.placed.pin_positions)
        self.assertNotIn("outp", stated)
        pins = [EdgePin(port=port, at=nm(at)) for port, at in stated.items()]
        with (
            mock.patch("ledare.layout.layout.parameters_pins_field", return_value=None),
            mock.patch("ledare.layout.layout._core.pin_problem", return_value=""),
        ):
            placed = _drawn_after(
                label,
                lambda layout: layout.pins_at([*pins, EdgePin(port="outp", at=nm(0))]),
            )
        self.assertEqual(
            _said(label, placed) - _said(label, asked),
            {"after the request pin outp at 0"},
        )

    def test_a_substrate_tie_drawn_after_the_lowering_is_captured(self) -> None:
        # A substrate tap drawn after the lowering (`layout.substrate_tap`),
        # outside the request, as the power switch's picture's layout drew
        # its own before it drew from its diagram, is read at `finish` with
        # the cell's taps outside wells, so that a diagram's draw without
        # the tie differs, on a line that no kind explains. The resistor
        # preamplifier's rows tie its substrate to vss already, so the tap
        # drawn here ties it to vdd, a net of its schematic, which its rows
        # tie no substrate to, so that the line is the tap's alone.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        self.assertEqual(asked.outside.substrate_ties, ("vss",))

        def tied(layout: Layout) -> None:
            native = layout.native_rows
            assert native is not None
            box = native.bbox
            layout.substrate_tap("vdd", box.x0 - 3000, box.x0 - 1500, box.y0)

        drawn = _drawn_after(label, tied)
        self.assertEqual(drawn.outside.substrate_ties, ("vdd", "vss"))
        missing = _said(label, drawn) - _said(label, asked)
        self.assertEqual(missing, {"cell ties the substrate to vdd"})
        self.assertEqual(
            sort_out(label, missing, (), EXPECTED).unexplained,
            ("picture: cell ties the substrate to vdd",),
        )

    def test_a_difference_pinned_for_one_pdk_is_unexplained_on_another(
        self,
    ) -> None:
        # Two cuts along x at a via, which a kind made here pins for the
        # resistor preamplifier on gf180mcuD alone, as EXPECTED pins none
        # now, stated on it on sky130A, at the first via of its picture's
        # graph.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        via = next(n.name for n in asked.request.graph.nodes if isinstance(n, Via))

        def cut(request: Request) -> Request:
            return dataclasses.replace(
                request,
                stated=(*request.stated, TwoCuts((via,), along="x")),
            )

        added = _said(label, _changed(asked, cut)) - _said(label, asked)
        self.assertEqual(len(added), 1)
        expected = (
            *EXPECTED,
            Difference(
                "its two cuts",
                "Two cuts stated on gf180mcuD alone.",
                ("resistor_preamp on gf180mcuD",),
                picture=(r"states two_cuts along [xy] at via of .+",),
            ),
        )
        self.assertEqual(
            sort_out(label, added, (), expected).unexplained,
            tuple(f"picture: {line}" for line in sorted(added)),
        )
        explained = sort_out("resistor_preamp on gf180mcuD", added, (), expected)
        self.assertEqual(explained.unexplained, ())
        self.assertEqual(list(explained.pinned), ["its two cuts"])

    def test_a_segment_split_in_two_reads_alike(self) -> None:
        # The resistor preamplifier's exported segments of vdd's straps, each
        # split, its run the same.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        segments = [e.segment for e in asked.request.graph.exports if e.net == "vdd"]
        self.assertTrue(segments)
        for segment in segments:
            with self.subTest(segment):
                self.assertEqual(
                    _said(
                        label,
                        _changed(asked, lambda r, s=segment: _split(r, s)),
                    ),
                    _said(label, asked),
                )

    def test_renamed_graph_names_read_alike(self) -> None:
        for label in (_RESISTOR_PREAMP,):
            with self.subTest(label):
                asked = _picture(label)
                self.assertEqual(
                    _said(label, _changed(asked, _renamed)), _said(label, asked)
                )

    def test_a_stack_drawn_as_two_vias_reads_alike(self) -> None:
        # The resistor preamplifier's access of ibias's gate in its
        # reference row, landing its column from m1 to m3.
        label = _RESISTOR_PREAMP
        asked = _picture(label)
        name = "reference.ibias.gate.access.via"
        (via,) = (n for n in asked.request.graph.nodes if n.name == name)
        assert isinstance(via, Via)
        self.assertEqual((via.bottom, via.top), ("m1", "m3"))
        self.assertEqual(
            _said(label, _changed(asked, lambda r: _unstacked(r, name, "m2"))),
            _said(label, asked),
        )


def _runfile(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(rlocation)
    assert found is not None, rlocation
    return found


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stick_expand")
    parser.add_argument("--pdk-descriptors")
    parser.add_argument("--diagram", action="append", default=[])
    parser.add_argument("--variant", action="append", default=[])
    args, rest = parser.parse_known_args()
    for given in args.variant:
        variant = stick_layouts.Variant.parse(given).located(_runfile)
        _VARIANTS[variant.label] = variant
    _VARIANTS[_RESISTOR_PREAMP] = stick_layouts.Variant(
        "resistor_preamp", "resistor_preamp", "sky130A", "", "", "", "", "", ""
    )
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
