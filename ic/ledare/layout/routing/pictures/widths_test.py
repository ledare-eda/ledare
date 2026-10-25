"""A picture's widths (``width(nets, nm)``): what the lowering draws, the
nets' wires that wide from m2 up, with arrays of cuts where they meet, a
rail of a stated width (``place_rows(..., rail_widths=...)``), wide metal's
spacing; and what the expansion, the lowering, the layout and native
placement refuse."""

from __future__ import annotations

import unittest
from dataclasses import replace
from typing import cast

from ic.ledare.layout import primitives, techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ic.ledare.layout.layout import width as layout_width
from ic.ledare.layout.routing import Design
from ic.ledare.layout.routing.graph import Graph, Width
from ic.ledare.layout.routing.lowering import DrawnGraph, lower
from ic.ledare.layout.routing.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
    PictureError,
    crossing_cases,
    draw,
    expand,
    width,
)
from ic.ledare.layout.routing.pictures.width_cases import CASES, Case, switch
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

_PDKS = ("gf180mcuD", "sky130A")


def _drawn(pdk: str, case: Case) -> tuple[Layout, DrawnGraph]:
    p = pdks.load(pdk)
    layout = Layout(switch(p), p)
    native = case.place(layout)
    expansion = expand(
        case.routing(), native, name="w", techniques=case.techniques(layout.tech)
    )
    return layout, draw(layout, expansion, native).lowered


class WidthsTest(unittest.TestCase):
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

    def test_wide_wires_meet_through_arrays_and_contacts_keep_one_cut(self) -> None:
        for pdk, count in (("gf180mcuD", 16), ("sky130A", 36)):
            with self.subTest(pdk=pdk):
                layout, drawn = _drawn(pdk, CASES["arrays"])
                cell = layout.finish()
                via2 = [
                    s.rect for s in cell.shapes if s.layer == "via2" and s.net == "out"
                ]
                self.assertEqual(len(via2), count)
                # The drains' vias, one a contact, as before widths.
                via1 = [s for s in cell.shapes if s.layer == "via1" and s.net == "out"]
                self.assertEqual(len(via1), 16)
                if pdk == "gf180mcuD":
                    # A 4 x 4 array keeps V*.2b's 0.36 um between its cuts.
                    xs = sorted({r.x0 for r in via2})
                    self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {620})

    def test_the_rail_is_as_tall_as_stated_and_its_landing_fills_it(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                p = pdks.load(pdk)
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
        # The rows and the picture without a statement draw single cuts
        # at least widths, as before widths.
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
                self.assertEqual(len(via2), 1)


class RefusalsTest(unittest.TestCase):
    def _graph(self, pdk: str, nm: int = 2400) -> tuple[Layout, Graph, NativeRows]:
        p = pdks.load(pdk)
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
        lower(layout, graph, native.pins, native.objects, native.object_layers)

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
        # Wide wires over a rail at its least: the landing's arrays' pads
        # stand out of the rail into the drains' track's room, and the
        # conflict says what makes them so big and how tall the rail is.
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
        self.assertIn(
            'at the end of a wire 2.4 um wide by width(("out", "vss"), 2400)', message
        )
        self.assertIn("native.vss.rail 0.38 um tall", message)

    def test_a_via_at_a_terminal_keeps_one_cut_there(self) -> None:
        # Authored routing's via at a terminal that isn't a rail, whose
        # metal isn't the routing's: one cut at the terminal's layer, an
        # array above it, where only stated widths meet.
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
        drawn = lower(
            layout, d.finish().graph(), pins, native.objects, native.object_layers
        )
        cuts = [shape.layer for owner, shape in drawn.shapes if owner == "v"]
        self.assertEqual(cuts.count("via1"), 1)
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
        written: tuple[tuple[str | tuple[str, ...], object, str], ...] = (
            ((), 600, "name a net"),
            ("out", 0, "a width is a whole number of nm"),
            ("out", 1.5, "a width is a whole number of nm"),
        )
        for nets, nm, message in written:
            with self.subTest(nets=nets, nm=nm):
                with self.assertRaisesRegex(PictureError, message):
                    width(nets, cast(int, nm))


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

    def test_finish_checks_a_width_drawn_narrower(self) -> None:
        # A width that the layout states, but the picture doesn't draw: the
        # drains' track at its least, which finish refuses.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                p = pdks.load(pdk)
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
                tap("vss", name="vss"),
                gaps=[0],
                rail_widths={"vss": rail_width},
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
                    tap("vss", name="vss"),
                    rail_widths={"vss": 2400},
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
                self.assertEqual(dict(again.rail_widths), {"vss": 2400})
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
