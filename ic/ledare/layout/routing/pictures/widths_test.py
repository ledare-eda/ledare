"""A picture's widths (``width(nets, nm)``): what the lowering draws, the
nets' wires that wide from m2 up, or on the metals that ``layers=`` names,
with arrays of cuts where they meet, a rail of a stated width
(``tap(..., rail_width=...)``), wide metal's spacing; what the
expansion, the lowering, the layout and native placement refuse; and that
the edit tool reads and edits a picture beside a width as before."""

from __future__ import annotations

import contextlib
import io
import itertools
import re
import tempfile
import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from typing import cast

from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ic.ledare.layout.layout import width as layout_width
from ic.ledare.layout.routing import Design
from ic.ledare.layout.routing.graph import Graph, Width
from ic.ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
    PictureError,
    crossing_cases,
    draw,
    edit,
    expand,
    explaining,
    parse,
    width,
)
from ic.ledare.layout.routing.pictures.editing import insert_columns, insert_lines
from ic.ledare.layout.routing.pictures.width_cases import (
    CASES,
    ROUTING,
    STACKED_ROUTING,
    Case,
    switch,
)
from ic.ledare.layout.taps.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

_PDKS = ("gf180mcuD", "sky130A")


def _drawn(pdk: str, case: Case) -> tuple[Layout, DrawnGraph]:
    # The switch's rows are 6.65 um from their taps on sky130A, and 7.72 um
    # in one case, beyond its 6 um, so the width cases draw it at Magic's
    # 15 um (decisions/rows.md, "A fixture of Ledare's whose subject isn't
    # the tap distance ..."), as do the tests below that place it with
    # widths on sky130A; drawn without widths, it holds 6 um
    # (`test_without_widths_nothing_changes`).
    p = fixture_pdk(pdk)
    layout = Layout(switch(p, case.fingers), p)
    native = case.place(layout)
    expansion = expand(
        case.routing(), native, name="w", techniques=case.techniques(layout.tech)
    )
    return layout, draw(layout, expansion, native).lowered


class WidthsTest(unittest.TestCase):
    def test_g13_lowered_route_cuts_gain_end_pads_only_on_gf(self) -> None:
        # The m3 case, whose lowered cuts end narrow lines on gf180mcuD.
        for pdk_name in _PDKS:
            layout, drawn = _drawn(pdk_name, CASES["layers"])
            recorded = {
                (shape.layer, shape.net, shape.rect)
                for _, shape in drawn.shapes
                if layout.tech.is_cut(shape.layer)
            }
            cell = layout.finish()
            pads = [o for o in cell.end_pad_outcomes if o.drawn]
            self.assertEqual(bool(pads), pdk_name == "gf180mcuD")
            if pads:
                self.assertTrue(
                    any((o.cut.layer, o.cut.net, o.cut.rect) in recorded for o in pads)
                )

    def test_the_nets_wires_from_m2_up_are_that_wide(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, drawn = _drawn(pdk, CASES["arrays"])
                runs = {first for first, _ in drawn.runs}
                wires = [
                    shape
                    for owner, shape in drawn.shapes
                    if owner in runs and shape.net in ("out", "vss")
                ]
                upper = [s for s in wires if s.layer in ("m2", "m3")]
                self.assertTrue(upper)
                for shape in upper:
                    self.assertEqual(min(shape.rect.width, shape.rect.height), 2400)
                # The escapes from the contacts, on m1, keep its least.
                least = layout.tech.width("m1")
                for shape in (s for s in wires if s.layer == "m1"):
                    self.assertLess(min(shape.rect.width, shape.rect.height), 2 * least)
                layout.finish()

    def test_wide_wires_meet_through_arrays_and_contacts_keep_two_cuts(self) -> None:
        for pdk, count in (("gf180mcuD", 16), ("sky130A", 36)):
            with self.subTest(pdk=pdk):
                layout, drawn = _drawn(pdk, CASES["arrays"])
                cell = layout.finish()
                via2 = [
                    s.rect for s in cell.shapes if s.layer == "via2" and s.net == "out"
                ]
                self.assertEqual(len(via2), count)
                # The drains' vias, two cuts a contact, as without widths:
                # no array.
                via1 = [s for s in cell.shapes if s.layer == "via1" and s.net == "out"]
                self.assertEqual(len(via1), 32)
                if pdk == "gf180mcuD":
                    # A 4 x 4 array keeps V*.2b's 0.36 um between its cuts.
                    xs = sorted({r.x0 for r in via2})
                    self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {620})

    def test_two_landings_arrays_keep_the_arrays_space(self) -> None:
        """vss's landings on two tap rows a row apart, each with an array of
        via2 of 4 x 4 at V*.2b's 0.36 um, keep that space between them on
        gf180mcuD, where the deck reads cuts near each other as one array:
        the lowering placed them by via2's own 0.26 um, held by their m2
        pads' space, 0.30 um apart."""
        layout, _ = _drawn("gf180mcuD", CASES["neighbours"])
        cell = layout.finish()
        via2 = [s.rect for s in cell.shapes if s.layer == "via2" and s.net == "vss"]
        ys = sorted({r.y0 for r in via2})
        self.assertEqual(len(via2), 32)
        self.assertEqual(min(b - a for a, b in zip(ys, ys[1:])) - 260, 360)

    def test_four_small_landings_keep_out_of_one_array(self) -> None:
        """vss's two columns, each landing on both taps through 2 x 2 cuts
        of via2 at their space, could stand 0.30 and 0.40 um apart, which
        gf180mcuD's decks, joining cuts within 0.40 um, read as one array
        of 16 cuts under V2.2b's 0.36 um, though no two of them make one:
        the lowering keeps them apart, so that the decks read no cluster of
        16 cuts, which an array needs."""
        for name in ("square", "square_small"):
            with self.subTest(case=name):
                self.assert_four_small_landings(name)

    def assert_four_small_landings(self, name: str) -> None:
        layout, _ = _drawn("gf180mcuD", CASES[name])
        cell = layout.finish()
        via2 = [s.rect for s in cell.shapes if s.layer == "via2" and s.net == "vss"]
        self.assertEqual(len(via2), 16)
        # What the DRC package's deck holds together: cuts within 0.40 um
        # of each other either way.
        clusters = [[r] for r in via2]
        merged = True
        while merged:
            merged = False
            for a, b in itertools.combinations(range(len(clusters)), 2):
                if any(
                    max(s.x0 - r.x1, r.x0 - s.x1, s.y0 - r.y1, r.y0 - s.y1) <= 400
                    for r in clusters[a]
                    for s in clusters[b]
                ):
                    clusters[a] += clusters.pop(b)
                    merged = True
                    break
        self.assertLess(max(len(c) for c in clusters), 16)

    def test_the_small_square_draws_the_squares_landings_on_each_pdk(self) -> None:
        """SQUARE_SMALL, the square on a switch of 6 fingers, which the
        lowering's curated corpus holds, draws on each PDK, its vss landings
        through as many cuts of via2 as the square's."""
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                counts = []
                for name in ("square", "square_small"):
                    layout, _ = _drawn(pdk, CASES[name])
                    cell = layout.finish()
                    counts.append(
                        sum(s.layer == "via2" and s.net == "vss" for s in cell.shapes)
                    )
                self.assertEqual(counts[1], counts[0])
                self.assertGreater(counts[0], 0)

    def test_the_rail_is_as_tall_as_stated_and_its_landing_fills_it(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                p = fixture_pdk(pdk)
                layout = Layout(switch(p), p)
                native = CASES["arrays"].place(layout)
                rail = next(r.rail for r in native.rows if r.rail is not None)
                self.assertEqual(rail.shape.rect.height, 2400)
                expansion = expand(
                    CASES["arrays"].routing(),
                    native,
                    name="w",
                    techniques=CASES["arrays"].techniques(layout.tech),
                )
                draw(layout, expansion, native)
                cell = layout.finish()
                landing = [
                    s.rect for s in cell.shapes if s.layer == "via1" and s.net == "vss"
                ]
                self.assertGreater(len({r.y0 for r in landing}), 1)
                for r in landing:
                    self.assertTrue(rail.shape.rect.contains(r))

    def test_wide_metal_keeps_its_space(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, drawn = _drawn(pdk, CASES["wide"])
                tech = layout.tech
                runs = {first for first, _ in drawn.runs}
                columns = {
                    shape.net: shape.rect
                    for owner, shape in drawn.shapes
                    if owner in runs
                    and shape.layer == "m3"
                    and shape.rect.height > shape.rect.width
                }
                # The gate's column between them, its wide neighbours each
                # the wide metal's space from it.
                apart = min(
                    columns["g"].x0 - columns["vss"].x1,
                    columns["out"].x0 - columns["g"].x1,
                )
                wide = tech.layer("m3").wide_space_nm
                self.assertGreater(wide, tech.space("m3"))
                self.assertGreaterEqual(apart, wide)
                layout.finish()

    def test_without_widths_nothing_changes(self) -> None:
        # The rows and the picture without a statement draw two cuts, as
        # every via of the lowering's, at least widths, as before widths:
        # no array.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                p = pdks.load(pdk)
                layout = Layout(switch(p), p)
                native = layout.place_rows(
                    row("M0", name="switch", sd="down"),
                    tap("vss", name="vss"),
                    gaps=[1200],
                )
                draw(
                    layout, expand(CASES["arrays"].routing(), native, name="w"), native
                )
                cell = layout.finish()
                via2 = [s for s in cell.shapes if s.layer == "via2" and s.net == "out"]
                self.assertEqual(len(via2), 2)


def _cuts(
    shapes: Sequence[Shape], nets: Sequence[str], layers: Sequence[str]
) -> dict[tuple[str, str], int]:
    """How many cuts of each of ``layers`` each of ``nets`` has."""
    return {
        (net, layer): sum(s.layer == layer and s.net == net for s in shapes)
        for net in nets
        for layer in layers
    }


def _widths_by_layer(
    layout: Layout, drawn: DrawnGraph
) -> dict[tuple[str, str], set[int]]:
    """The widths of out's and vss's routed wires, by net and layer."""
    runs = {first for first, _ in drawn.runs}
    found: dict[tuple[str, str], set[int]] = {}
    for owner, shape in drawn.shapes:
        if owner in runs and shape.net in ("out", "vss") and shape.layer != "m1":
            found.setdefault((shape.net, shape.layer), set()).add(
                min(shape.rect.width, shape.rect.height)
            )
    return found


class LayersTest(unittest.TestCase):
    def test_a_width_on_some_metals_sizes_those_alone(self) -> None:
        # On m3 alone: the columns 2.4 um wide, out's track on m2 at its
        # least, the via where out's column meets it two cuts, as without
        # the width; vss's column lands on the rail through two cuts at each
        # level too, as its only m2, the landing's pad, is on a layer that
        # the width leaves out.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, drawn = _drawn(pdk, CASES["layers"])
                tech = layout.tech
                self.assertEqual(
                    _widths_by_layer(layout, drawn),
                    {
                        ("out", "m2"): {tech.width("m2")},
                        ("out", "m3"): {2400},
                        ("vss", "m3"): {2400},
                    },
                )
                cell = layout.finish()
                self.assertEqual(
                    _cuts(cell.shapes, ("out", "vss"), ("via1", "via2")),
                    {
                        ("out", "via1"): 32,  # the drains' vias, two a contact
                        ("out", "via2"): 2,
                        ("vss", "via1"): 2,
                        ("vss", "via2"): 2,
                    },
                )

    def test_a_stacked_vias_pad_on_a_layer_left_out_is_two_cuts(self) -> None:
        # out's column on m4 over its track on m2, the via between them
        # with only its own pad on m3: on a layer that the width leaves out,
        # that pad stays two cuts', as every via of the lowering's is, and
        # so do the cuts on both its sides; with every metal sized (no
        # layers named), every cut there is an array.
        p = pdks.load("gf180mcuD")
        tech = Tech(p)
        for layers, arrays in (
            (("m2",), False),
            (("m4",), False),
            (("m2", "m4"), False),
            (None, True),
        ):
            with self.subTest(layers=layers):
                layout = Layout(switch(p), p)
                native = CASES["stacked"].place(layout)
                expansion = expand(
                    parse(STACKED_ROUTING),
                    native,
                    name="w",
                    techniques=(width("out", 2400, layers=layers),),
                )
                draw(layout, expansion, native)
                cell = layout.finish()
                cuts = _cuts(cell.shapes, ("out",), ("via2", "via3"))
                # G13's relaxed enclosures are strips of their own.
                pads = [
                    s.rect
                    for s in cell.shapes
                    if s.layer == "m3" and s.net == "out" and not s.relaxed_strip
                ]
                if arrays:
                    self.assertEqual(cuts, {("out", "via2"): 16, ("out", "via3"): 16})
                else:
                    self.assertEqual(cuts, {("out", "via2"): 2, ("out", "via3"): 2})
                    # The pad of the via of two cuts at each level, along
                    # the axis that the lowering stood them on.
                    regions: dict[str, Rect] = {}
                    for low, high, cut in (("m2", "m3", "via2"), ("m3", "m4", "via3")):
                        ys = {
                            s.rect.y0
                            for s in cell.shapes
                            if s.layer == cut and s.net == "out"
                        }
                        along = "x" if len(ys) == 1 else "y"
                        regions |= primitives.row_regions(tech, low, high, 2, along)
                    least = primitives.via(
                        tech, "m2", "m4", 0, 0, "out", regions=regions
                    )
                    (pad,) = [s.rect for s in least if s.layer == "m3"]
                    self.assertEqual(
                        [(r.width, r.height) for r in pads], [(pad.width, pad.height)]
                    )

    def test_the_statement_reads_one_way(self) -> None:
        # Its layers sorted, whatever collection names them, one bare.
        stated = width(("vss", "out"), 2400, layers=("m3", "m2"))
        self.assertEqual(
            str(stated), 'width(("out", "vss"), 2400, layers=("m2", "m3"))'
        )
        for layers in (
            ["m2", "m3"],
            {"m3", "m2"},
            frozenset(("m2", "m3")),
            (k for k in ("m3", "m2")),
            ("m3", "m2", "m3"),
        ):
            with self.subTest(layers=layers):
                self.assertEqual(width(("out", "vss"), 2400, layers=layers), stated)
        self.assertEqual(
            str(width("out", 2400, layers="m3")), 'width("out", 2400, layers="m3")'
        )
        self.assertEqual(
            width("out", 2400, layers=("m3",)), width("out", 2400, layers="m3")
        )
        # Without layers, as before.
        self.assertEqual(str(width("out", 2400)), 'width("out", 2400)')
        self.assertEqual(width("out", 2400, layers=None).layers, ())

    def test_layers_that_name_no_layer_are_refused(self) -> None:
        # An empty collection would read as the default, every metal from
        # m2 up, and isn't taken for it, nor is what isn't a layer's name:
        # by the picture's statement, the layout's and Design.width alike.
        for layers, written in (
            ((), "()"),
            ([], "()"),
            (set(), "()"),
            (frozenset(), "()"),
            (iter(()), "()"),
            (("m3", 3), '("m3", 3)'),
            (("m3", ""), '("m3", "")'),
            (3, "3"),
        ):
            with self.subTest(layers=layers):
                message = re.escape(
                    f"layers={written}: name a metal, or metals, from m2 up"
                )
                with self.assertRaisesRegex(PictureError, message):
                    width("out", 2400, layers=cast(tuple[str, ...], layers))
                with self.assertRaisesRegex(LayoutError, message):
                    layout_width("out", 2400, layers=cast(tuple[str, ...], layers))
                with self.assertRaisesRegex(LayoutError, f"width w: {message}"):
                    Design("d").width(
                        "w", "out", 2400, layers=cast(tuple[str, ...], layers)
                    )

    def test_design_width_takes_layers(self) -> None:
        # The routing IR's width, written in Python, takes layers as the
        # picture's does, sorted.
        d = Design("d")
        for layers, taken in (
            ("m3", ("m3",)),
            (["m3", "m2"], ("m2", "m3")),
            ({"m4"}, ("m4",)),
            (None, ()),
        ):
            with self.subTest(layers=layers):
                stated = d.width(f"w{len(taken)}{taken}", "out", 2400, layers=layers)
                self.assertEqual(stated.layers, taken)

    def test_a_layer_that_no_width_sizes_is_refused(self) -> None:
        # m1, the contacts' stubs and straps and the rails, a cut, and a
        # layer that isn't one of the PDK's metals, by the layout and the
        # lowering alike, naming the statement, its net and the layer.
        for layer, message in (
            ("m1", r"m1 is no layer that a width sizes"),
            ("via2", r"via2 is a cut, not a metal"),
            ("m9", r"m9 is no metal of gf180mcuD"),
        ):
            with self.subTest(layer=layer):
                p = pdks.load("gf180mcuD")
                layout = Layout(switch(p), p)
                CASES["arrays"].place(layout)
                with self.assertRaisesRegex(
                    LayoutError, f'width\\("out", 1000, layers="{layer}"\\): {message}'
                ):
                    layout.state(layout_width("out", 1000, layers=layer))
            with self.subTest(lowering=layer):
                layout, graph, native = self._graph()
                graph = replace(graph, widths=(Width("w", ("out",), 2400, (layer,)),))
                with self.assertRaisesRegex(
                    LayoutError,
                    f'^width w: width\\("out", 2400, layers="{layer}"\\): {message}',
                ):
                    apply_lowering(layout, graph, native.pins, objects_of(native))

    def test_a_layer_where_a_net_has_no_metal_is_refused(self) -> None:
        # The picture doesn't show a via's pads, which a width on their
        # layer sizes, so the expansion takes a layer on which a net has no
        # run, and finish, reading the cell, refuses one on which it has no
        # metal at all; the expansion refuses a layer that isn't a metal
        # that a picture draws from m2 up.
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = CASES["arrays"].place(layout)
        stated = width("out", 2400, layers=("m3", "m4"))
        draw(
            layout,
            expand(CASES["arrays"].routing(), native, name="w", techniques=(stated,)),
            native,
        )
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(f"{stated}: out has no metal on m4 to size"),
        ):
            layout.finish()
        with self.assertRaisesRegex(
            PictureError, "m1 and via2 are no metal that a width"
        ):
            expand(
                CASES["arrays"].routing(),
                native,
                name="w",
                techniques=(width("out", 2400, layers=("m1", "via2")),),
            )

    def test_a_via_pad_alone_on_the_named_layers_sizes_nothing(self) -> None:
        # out's column on m4 over its track on m2: its only m3 is the via's
        # pad between them, which a width on m3 alone would size only as an
        # array that sized wires meeting it hold, and none does: the
        # expansion takes it, as the picture doesn't show the pad, and the
        # lowering refuses a width that sizes nothing.
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = CASES["stacked"].place(layout)
        expansion = expand(
            parse(STACKED_ROUTING),
            native,
            name="w",
            techniques=(width("out", 2400, layers="m3"),),
        )
        with explaining():
            listed = expansion.explain()
        # Explain says that it holds, as the picture shows no via's pads:
        # framework_feedback.md, "A picture's via shows only the layers of
        # the runs that it joins". Once the expansion gives each via its
        # stack's layers, it can say that this sizes nothing: flip this.
        self.assertIn('width("out", 2400, layers="m3"): holds', listed)
        with self.assertRaisesRegex(
            LayoutError, re.escape("out has no segment on m3, so it sizes nothing")
        ):
            draw(layout, expansion, native)

    def test_a_landings_pads_on_named_layers_are_sized_as_the_default_does(
        self,
    ) -> None:
        # vss's column on m3 lands on the rail through a via whose only m2
        # is its pad: naming m2 and m3, which are every metal that the nets
        # are drawn on, draws ARRAYS' cell, the landing's cuts arrays as
        # the rail and the wide column hold them.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                cells = []
                for name in ("arrays", "pads"):
                    layout, _ = _drawn(pdk, CASES[name])
                    cells.append(layout.finish().fingerprint())
                self.assertEqual(cells[0], cells[1])

    def test_a_column_on_a_metal_left_out_stays_narrow(self) -> None:
        # STACKED_ROUTING, out sized on m2 and m3: out's track wide, the via
        # from it to out's column on m4 an array to its pad on m3 and two
        # cuts above it, as every via of the lowering's, the column at its
        # least.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, drawn = _drawn(pdk, CASES["stacked_pads"])
                tech = layout.tech
                self.assertEqual(
                    _widths_by_layer(layout, drawn)[("out", "m4")],
                    {tech.width("m4")},
                )
                self.assertEqual(_widths_by_layer(layout, drawn)[("out", "m2")], {2400})
                cell = layout.finish()
                cuts = _cuts(cell.shapes, ("out",), ("via2", "via3"))
                self.assertGreater(cuts[("out", "via2")], 2)
                self.assertEqual(cuts[("out", "via3")], 2)

    def test_a_net_that_a_width_sizes_no_wire_of_is_refused(self) -> None:
        # vss's only m2 and m3 are its landing's pads, which no sized wire
        # of vss meets, so a width that names vss on those metals sizes
        # nothing of it, and finish refuses it: under STACKED_ROUTING, its
        # column on m4, and under ROUTING named on m2 alone, its column on
        # m3 left at its least.
        for routing, layers in ((STACKED_ROUTING, ("m2", "m3")), (ROUTING, ("m2",))):
            for pdk in _PDKS:
                with self.subTest(pdk=pdk, layers=layers):
                    p = fixture_pdk(pdk)
                    layout = Layout(switch(p), p)
                    native = CASES["stacked"].place(layout)
                    stated = width(("out", "vss"), 2400, layers=layers)
                    draw(
                        layout,
                        expand(parse(routing), native, name="w", techniques=(stated,)),
                        native,
                    )
                    with self.assertRaisesRegex(
                        LayoutError,
                        re.escape(
                            f"{stated}: vss has no wire on {', '.join(layers)} to size"
                        ),
                    ):
                        layout.finish()

    def test_two_lowerings_of_a_net_share_its_width(self) -> None:
        # One statement sizes a net that two lowerings draw, one on m2 and
        # the other on m3: neither refuses the layer that it doesn't draw,
        # and finish's check of the whole cell finds both sized; with one
        # lowering alone, it finds m3 unsized. The first's run leaves its
        # pad away from the second's via, whose m2 pad the proof holds
        # apart from the net's metal that the routing doesn't join there.
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = layout.place_rows(
            row("M0", name="switch", sd="down"),
            tap("vss", name="vss"),
            gaps=[1000],
        )
        box = native.bbox
        stated = techniques.widened("out", 2400, ("m2", "m3"))
        pads: dict[str, Shape] = {}
        for k in range(2):
            pad = Rect(-1500 + 6000 * k, box.y1 + 2000, 1500 + 6000 * k, box.y1 + 5000)
            layout.add("m1", pad, "out")
            pads[f"pad{k}"] = Shape("m1", pad, "out")
            d = Design(f"lowering{k}")
            contact = d.pin("c", source=f"pad{k}")
            if k == 0:
                via = d.via("v", bottom="m1", top="m2", at=contact)
                edge = d.boundary("edge", layer="m2", side="left")
                d.wire("run", via, edge, layer="m2", direction="left")
            else:
                via = d.via("v", bottom="m1", top="m3", at=contact)
                edge = d.boundary("edge", layer="m3", side="top")
                d.wire("run", via, edge, layer="m3", direction="up")
            d.width("w", "out", 2400, layers=("m2", "m3"))
            apply_lowering(
                layout,
                d.finish().graph(),
                {**native.pins, **pads},
                objects_of(native),
            )
            unsized = techniques.narrow_wires(layout.tech, layout.cell.shapes, [stated])
            if k == 0:
                self.assertEqual(
                    unsized,
                    [
                        'width("out", 2400, layers=("m2", "m3")): out has no metal on m3 '
                        "to size"
                    ],
                )
        self.assertEqual(unsized, [])

    def test_the_layout_refuses_a_net_sized_on_other_layers(self) -> None:
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        CASES["arrays"].place(layout)
        layout.state(layout_width("out", 1000))
        with self.assertRaisesRegex(
            LayoutError, "out is already sized on every metal from m2 up"
        ):
            layout.state(layout_width("out", 1000, layers=("m3",)))
        # The same statement again is the one statement.
        layout.state(layout_width("out", 1000))

    def test_finish_checks_the_named_layers_alone(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
        stated = techniques.widened("a", 1000, ("m3",))
        wide = Shape("m3", Rect(0, 0, 1000, 10_000), "a")
        narrow_m2 = Shape("m2", Rect(0, 5000, 10_000, 5280), "a")
        narrow_m3 = Shape("m3", Rect(5000, 0, 5280, 10_000), "a")
        self.assertEqual(techniques.narrow_wires(tech, [wide, narrow_m2], [stated]), [])
        problems = techniques.narrow_wires(tech, [wide, narrow_m3], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("a's m3 at", problems[0])
        bare = techniques.narrow_wires(
            tech, [narrow_m2], [techniques.widened("a", 1000, ("m2", "m3"))]
        )
        self.assertEqual(len(bare), 2)
        self.assertIn(
            'width("a", 1000, layers=("m2", "m3")): a has no metal on m3 to size', bare
        )
        # A via's pad is metal on its layer, which the width sizes as the
        # array that sized wires meeting it hold, or leaves one cut's; but a
        # net with pads alone on the layers that it names, which no sized
        # wire meets, is one that it sizes nothing of.
        pad = Shape("m3", Rect(0, 0, 380, 380), "a")
        cut = Shape("via2", Rect(60, 60, 320, 320), "a")
        self.assertEqual(
            techniques.narrow_wires(tech, [pad, cut, narrow_m2], [stated]),
            ['width("a", 1000, layers="m3"): a has no wire on m3 to size'],
        )
        self.assertEqual(techniques.narrow_wires(tech, [pad, cut, wide], [stated]), [])

    def test_the_edit_tool_keeps_what_a_width_sizes(self) -> None:
        # check reads the picture beside its width as before, an edit writes
        # it back and leaves the statement, and the edited picture sizes the
        # same wires: the statement names no position in the picture.
        source = (
            '"""A block\'s picture, with a width on m3."""\n\n'
            "from ic.ledare.layout.routing.pictures import parse, width\n\n"
            f'ROUTING = """{ROUTING}"""\n\n'
            'WIDTH = width(("out", "vss"), 2400, layers=("m3",))\n\n\n'
            "def routing():\n    return parse(ROUTING)\n"
        )
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "w_layout.py"
            file.write_text(source)
            for argv in (
                ["check", str(file)],
                ["insert-columns", str(file), "ROUTING", "O", "2"],
                ["check", str(file)],
            ):
                out, err = io.StringIO(), io.StringIO()
                with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                    status = edit.main(argv)
                self.assertEqual(status, 0, out.getvalue() + err.getvalue())
            self.assertIn("ROUTING: reads, kept", out.getvalue())
            self.assertIn(
                'WIDTH = width(("out", "vss"), 2400, layers=("m3",))', file.read_text()
            )
        before = _widths_by_layer(*_drawn("gf180mcuD", CASES["layers"]))
        for edited in (insert_columns(ROUTING, "O", 2), insert_lines(ROUTING, 5, 1)):
            with self.subTest(edited=edited):
                p = pdks.load("gf180mcuD")
                layout = Layout(switch(p), p)
                native = CASES["layers"].place(layout)
                expansion = expand(
                    parse(edited),
                    native,
                    name="w",
                    techniques=CASES["layers"].techniques(layout.tech),
                )
                drawn = draw(layout, expansion, native).lowered
                self.assertEqual(_widths_by_layer(layout, drawn), before)
                layout.finish()

    def _graph(self) -> tuple[Layout, Graph, NativeRows]:
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = CASES["arrays"].place(layout)
        expansion = expand(
            CASES["arrays"].routing(),
            native,
            name="w",
            techniques=(width(("out", "vss"), 2400),),
        )
        return layout, expansion.graph, native


class RefusalsTest(unittest.TestCase):
    def _graph(self, pdk: str, nm: int = 2400) -> tuple[Layout, Graph, NativeRows]:
        p = fixture_pdk(pdk)
        layout = Layout(switch(p), p)
        native = CASES["arrays"].place(layout)
        expansion = expand(
            CASES["arrays"].routing(),
            native,
            name="w",
            techniques=(width(("out", "vss"), nm),),
        )
        return layout, expansion.graph, native

    def _lower(self, layout: Layout, graph: Graph, native: NativeRows) -> None:
        apply_lowering(layout, graph, native.pins, objects_of(native))

    def test_a_width_under_a_layers_least(self) -> None:
        layout, graph, native = self._graph("sky130A", 200)
        with self.assertRaisesRegex(LayoutError, "under m3's least width, 0.3 um"):
            self._lower(layout, graph, native)

    def test_an_odd_number_of_grid_steps(self) -> None:
        layout, graph, native = self._graph("sky130A", 2405)
        with self.assertRaisesRegex(LayoutError, "odd number of sky130A's 5 nm grid"):
            self._lower(layout, graph, native)

    def test_a_segment_of_another_width(self) -> None:
        layout, graph, native = self._graph("gf180mcuD")
        segments = list(graph.segments)
        k = next(
            i
            for i, s in enumerate(segments)
            if s.layer == "m2" and s.name.startswith("switch.out")
        )
        segments[k] = replace(segments[k], width=1000)
        graph = replace(graph, segments=tuple(segments))
        with self.assertRaisesRegex(LayoutError, "by its own width, not 2.4 um"):
            self._lower(layout, graph, native)

    def test_a_net_sized_twice_or_unknown(self) -> None:
        for widths, message in (
            (
                (Width("a", ("out",), 2400), Width("b", ("out",), 1000)),
                "out is sized by a too",
            ),
            ((Width("a", ("nothing",), 2400),), "nothing is no net"),
        ):
            with self.subTest(message=message):
                layout, graph, native = self._graph("gf180mcuD")
                graph = replace(graph, widths=widths)
                with self.assertRaisesRegex(LayoutError, message):
                    self._lower(layout, graph, native)

    def test_a_width_stated_otherwise_to_the_layout(self) -> None:
        layout, graph, native = self._graph("gf180mcuD")
        layout.state(layout_width("out", 1000))
        with self.assertRaisesRegex(LayoutError, "out is already 1 um wide"):
            self._lower(layout, graph, native)

    def test_a_width_that_doesnt_fit_names_the_widths_and_the_rail(self) -> None:
        # Wide wires over a rail at its least: the drains' collector, at the
        # end of a wire as wide, can't stand clear of the rail, which the
        # order that the solve takes between them keeps it, and the
        # conflict says what makes it so big and how tall the rail is.
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = layout.place_rows(
            row("M0", name="switch", sd="down"),
            tap("vss", name="vss"),
            gaps=[2400],
        )
        expansion = expand(
            CASES["arrays"].routing(),
            native,
            name="w",
            techniques=(width(("out", "vss"), 2400),),
        )
        with self.assertRaises(ConstraintError) as raised:
            draw(layout, expansion, native)
        message = str(raised.exception)
        self.assertIn('2.4 um wide by width(("out", "vss"), 2400)', message)
        self.assertIn("in a rail 0.38 um tall", message)

    def test_a_via_at_a_terminal_has_no_widths_array_there(self) -> None:
        # Authored routing's via at a terminal that isn't a rail, whose
        # metal isn't the routing's: at the terminal's layer, no array of
        # the width's but the room of two cuts that the solve chooses there,
        # as at any via of the lowering's, around which the realization
        # adds none (`lowering.cuts.contact_cuts`); an array above it, where
        # only stated widths meet.
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = layout.place_rows(
            row("M0", name="switch", sd="down"),
            tap("vss", name="vss"),
            gaps=[1000],
        )
        # A pad of m1 above the rows, which the via lands on, as on a
        # contact's metal that isn't the routing's.
        box = native.bbox
        pad = Rect(-1500, box.y1 + 2000, 1500, box.y1 + 5000)
        layout.add("m1", pad, "out")
        d = Design("contact")
        contact = d.pin("c", source="pad")
        via = d.via("v", bottom="m1", top="m3", at=contact)
        top = d.boundary("top", layer="m3", side="top")
        d.wire("up", via, top, layer="m3", direction="up")
        d.width("w", "out", 2400)
        pins = {**native.pins, "pad": Shape("m1", pad, "out")}
        drawn = apply_lowering(layout, d.finish().graph(), pins, objects_of(native))
        cuts = [shape.layer for owner, shape in drawn.shapes if owner == "v"]
        self.assertEqual(cuts.count("via1"), 2)
        self.assertEqual(cuts.count("via2"), 16)

    def test_the_expansion_refuses_a_net_not_drawn_from_m2_up(self) -> None:
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        native = CASES["arrays"].place(layout)
        with self.assertRaisesRegex(PictureError, "nothing has no metal on m2"):
            expand(
                CASES["arrays"].routing(),
                native,
                name="w",
                techniques=(width("nothing", 600),),
            )

    def test_a_widths_image_is_as_wide(self) -> None:
        case = crossing_cases.CASES["latch"]
        p = pdks.load("gf180mcuD")
        layout = Layout(case.block(p), p)
        native = case.place(layout)
        with self.assertRaisesRegex(
            PictureError, r"q's image under .*, qb, is drawn at its layers' least width"
        ):
            expand(
                case.routing("gf180mcuD"),
                native,
                name="latch",
                symmetry=case.symmetry,
                techniques=(width("q", 600),),
            )
        expansion = expand(
            case.routing("gf180mcuD"),
            native,
            name="latch",
            symmetry=case.symmetry,
            techniques=(width(("q", "qb"), 600),),
        )
        self.assertIn('width(("q", "qb"), 600): holds', expansion.explain())

    def test_statements_written_wrongly(self) -> None:
        written: tuple[tuple[str | tuple[str, ...], object, object, str], ...] = (
            ((), 600, None, "name a net"),
            ("out", 0, None, "a width is a whole number of nm"),
            ("out", 1.5, None, "a width is a whole number of nm"),
            ("out", 600, ("",), "name a metal, or metals, from m2 up"),
            ("out", 600, (3,), "name a metal, or metals, from m2 up"),
        )
        for nets, nm, layers, message in written:
            with self.subTest(nets=nets, nm=nm, layers=layers):
                with self.assertRaisesRegex(PictureError, message):
                    width(
                        nets,
                        cast(int, nm),
                        layers=cast("tuple[str, ...] | None", layers),
                    )


class FinishTest(unittest.TestCase):
    def test_narrow_wires(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
        stated = techniques.widened("a", 1000)
        wide = Shape("m2", Rect(0, 0, 10_000, 1000), "a")
        pad = Shape("m2", Rect(0, 0, 380, 280), "a")
        cut = Shape("via1", Rect(60, 10, 320, 270), "a")
        narrow = Shape("m2", Rect(0, 5000, 10_000, 5280), "a")
        covered = Shape("m2", Rect(100, 300, 9000, 600), "a")
        self.assertEqual(
            techniques.narrow_wires(tech, [wide, pad, cut, covered], [stated]), []
        )
        problems = techniques.narrow_wires(tech, [wide, narrow], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("a's m2 at", problems[0])
        self.assertIn("0.28 um wide, less than 1 um", problems[0])
        bare = techniques.narrow_wires(
            tech, [Shape("m1", Rect(0, 0, 9000, 230), "a")], [stated]
        )
        self.assertIn("a has no metal on m2", bare[0])
        # A track of the least width with a via at each end: the cuts are two
        # groups, which no pad spans.
        track = Shape("m2", Rect(0, 0, 19_500, 280), "a")
        ends = [Shape("via1", Rect(x, 10, x + 260, 270), "a") for x in (60, 19_180)]
        problems = techniques.narrow_wires(tech, [wide, track, *ends], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("19.5", problems[0])
        # An array's pad, a group of cuts at their space, is no wire.
        array = [
            Shape("via1", Rect(60 + 520 * i, 60, 320 + 520 * i, 320), "a")
            for i in range(3)
        ]
        pad = Shape("m2", Rect(0, 50, 1420, 330), "a")
        self.assertEqual(
            techniques.narrow_wires(tech, [wide, pad, *array], [stated]), []
        )

    def test_a_stacks_pad_grown_to_its_least_area_is_no_wire(self) -> None:
        """A landing's stack under a column on a metal that the width leaves
        out, as a rail's one via1 cut and two via2 cuts above it, draws its
        m2 pad as the via1 cut's, lengthened along x to m2's least area,
        and the two via2 cuts', together: a pad, which the width doesn't
        size, though wider than the cuts and their enclosure."""
        tech = Tech(pdks.load("gf180mcuD"))
        stated = techniques.widened("a", 4000, layers=("m2", "m3"))
        wide = [
            Shape(layer, Rect(0, 2000, 10_000, 6000), "a") for layer in ("m2", "m3")
        ]
        stack = [
            Shape("via1", Rect(0, 50, 260, 310), "a"),
            Shape("via2", Rect(0, -210, 260, 50), "a"),
            Shape("via2", Rect(0, 310, 260, 570), "a"),
            Shape("m2", Rect(-130, -220, 390, 580), "a"),
        ]
        self.assertEqual(techniques.narrow_wires(tech, [*wide, *stack], [stated]), [])
        # Longer than that, it is a wire.
        longer = Shape("m2", Rect(-130, -220, 390, 1580), "a")
        problems = techniques.narrow_wires(tech, [*wide, *stack[:3], longer], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("0.52 um wide, less than 4 um", problems[0])

    def test_finish_checks_a_width_drawn_narrower(self) -> None:
        # A width that the layout states, but the picture doesn't draw: the
        # drains' track at its least, which finish refuses.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                p = fixture_pdk(pdk)
                layout = Layout(switch(p), p)
                native = CASES["arrays"].place(layout)
                layout.state(layout_width("out", 2400))
                expansion = expand(
                    CASES["arrays"].routing(),
                    native,
                    name="w",
                    techniques=(width("vss", 2400),),
                )
                draw(layout, expansion, native)
                with self.assertRaisesRegex(
                    LayoutError,
                    r'width\("out", 2400\): out\'s m2 at .* less than 2\.4 um',
                ):
                    layout.finish()

    def test_the_layout_refuses(self) -> None:
        p = pdks.load("gf180mcuD")
        layout = Layout(switch(p), p)
        CASES["arrays"].place(layout)
        with self.assertRaisesRegex(LayoutError, "nothing is not a net"):
            layout.state(layout_width("nothing", 1000))
        layout.state(layout_width("out", 1000))
        with self.assertRaisesRegex(LayoutError, "out is already 1 um wide"):
            layout.state(layout_width(("out", "vss"), 2000))


class RailsTest(unittest.TestCase):
    def test_native_placement_refuses_a_rail_width(self) -> None:
        p = pdks.load("sky130A")
        for rail_width in (100, 1505):
            with self.subTest(rail_width=rail_width):
                layout = Layout(switch(p), p)
                with self.assertRaisesRegex(LayoutError, "a rail_width of"):
                    layout.place_rows(
                        row("M0", name="switch", sd="down"),
                        tap("vss", name="vss"),
                        rail_widths={"vss": rail_width},
                    )

    def test_a_wide_rail_keeps_the_wide_metals_space_from_the_row(self) -> None:
        # With no gap, the rail's m1 and the row's set the rows' distance:
        # the layer's space below its wide width, the wide space from it.
        p = pdks.load("sky130A")
        tech = Tech(p)
        apart: dict[int, int] = {}
        for rail_width in (3000, 3010):
            layout = Layout(switch(p), p)
            native = layout.place_rows(
                row("M0", name="switch", sd="down"),
                tap("vss", name="vss", rail_width=rail_width),
                gaps=[0],
            )
            rail = native.rows[1].rail
            assert rail is not None
            envelope = native.rows[0].envelope
            lowest = min(
                s.rect.y0
                for s in native.shapes
                if s.layer == "m1"
                and s.net != "vss"
                and envelope.y0 <= s.rect.y0 <= envelope.y1
            )
            apart[rail_width] = lowest - rail.shape.rect.y1
        self.assertGreaterEqual(apart[3000], tech.space("m1"))
        self.assertLess(apart[3000], tech.layer("m1").wide_space_nm)
        self.assertGreaterEqual(apart[3010], tech.layer("m1").wide_space_nm)

    def test_rows_placed_again_wider_keep_their_rail_widths(self) -> None:
        # With the gap auto, the wide track needs more room than the rules
        # leave, so the lowering places the rows again, wider: the rail as
        # tall as stated there too.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                p = pdks.load(pdk)
                layout = Layout(switch(p), p)
                first = layout.place_rows(
                    row("M0", name="switch", sd="down"),
                    tap("vss", name="vss", rail_width=2400),
                )
                expansion = expand(
                    CASES["arrays"].routing(),
                    first,
                    name="w",
                    techniques=(width(("out", "vss"), 2400),),
                )
                draw(layout, expansion, first)
                again = layout.native_rows
                assert again is not None
                self.assertIsNot(again, first)
                rails = [r.rail for r in again.rows if r.rail is not None]
                self.assertEqual([r.shape.rect.height for r in rails], [2400])
                self.assertEqual(dict(again.rail_widths), {})
                self.assertEqual(again.rows[-1].declaration, first.rows[-1].declaration)
                self.assertGreater(
                    again.rows[0].envelope.y0 - again.rows[1].envelope.y1,
                    first.rows[0].envelope.y0 - first.rows[1].envelope.y1,
                )
                layout.finish()

    def test_a_rail_width_of_no_tap(self) -> None:
        p = pdks.load("sky130A")
        for widths, message in (
            ({"switch": 2000}, "names 'switch', which is no tap row's name"),
            ({"vss": 0}, "a rail's width is a whole number of nanometres"),
        ):
            with self.subTest(widths=widths):
                layout = Layout(switch(p), p)
                with self.assertRaisesRegex(LayoutError, message):
                    layout.place_rows(
                        row("M0", name="switch", sd="down"),
                        tap("vss", name="vss"),
                        rail_widths=widths,
                    )


class ArraysTest(unittest.TestCase):
    def test_a_via_fills_a_region_with_cuts(self) -> None:
        for pdk, count, pitch in (("gf180mcuD", 16, 620), ("sky130A", 36, 400)):
            with self.subTest(pdk=pdk):
                tech = Tech(pdks.load(pdk))
                region = Rect(-1200, -1200, 1200, 1200)
                shapes = primitives.via(
                    tech, "m2", "m3", 0, 0, "n", regions={"via2": region}
                )
                cuts = [s.rect for s in shapes if s.layer == "via2"]
                self.assertEqual(len(cuts), count)
                xs = sorted({r.x0 for r in cuts})
                self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {pitch})
                for pad in (s.rect for s in shapes if s.layer in ("m2", "m3")):
                    self.assertTrue(region.contains(pad))
                single = primitives.via(tech, "m2", "m3", 0, 0, "n")
                self.assertEqual(len([s for s in single if s.layer == "via2"]), 1)

    def test_a_small_array_keeps_the_least_space(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
        cuts = primitives.cuts(tech, "via2", Rect(0, 0, 1300, 1300), "n")
        # 3 x 3 at V2.2a's 0.26 um: no array of 4 x 4 or more.
        self.assertEqual(len(cuts), 9)
        xs = sorted({c.rect.x0 for c in cuts})
        self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {520})


if __name__ == "__main__":
    unittest.main()
