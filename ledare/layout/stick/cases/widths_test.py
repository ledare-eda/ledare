"""What the widths' cases on Stick draw (widths.py, widths_*.stk), as the
pictures' widths_test.py holds their pictures (stick_blocks.md, 7e3): the
nets' wires as wide as stated from m2 up, or on the metals that a width
names alone; arrays of cuts where wide wires meet, and two cuts where they
don't; the arrays' space where the decks read cuts near each other as one
array; a rail as tall as stated; wide metal's spacing; and `finish`'s and
the lowering's refusals of a width that the cell doesn't hold.

Each test draws a case by the drawing program (`Fixture.drawn`), on its
expansion as `stick_expand` gives it, or with what a test changes of it,
the graph's widths and the statements that go with them, or the rows' gap,
edited between the steps (`Fixture.edited`, `TestEdits`), and reads what
the program wrote: its cell, what its lowering drew (`--drawn`) and the rows
that it drew on (`DrawnLayout`), or its refusal (`DrawingRefused`).

Usage: widths_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import itertools
import re
import sys
import unittest
from collections.abc import Callable, Collection, Sequence
from dataclasses import replace
from pathlib import Path
from unittest import mock

from ledare.layout import statements_messages
from ledare.layout.cell import Shape
from ledare.layout.devices import primitives
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing import graph_messages
from ledare.layout.routing.graph import Width
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.rows import from_message, placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.placed_pb2 import Rows as PlacedRows
from ledare.layout.statements import Widened
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.edited_steps import TestEdits
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from tools.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")

# What a test changes of a case's expansion before it is drawn, and of its
# rows' declarations before they are placed.
Change = Callable[[expansion_pb2.Expanded], None]
Placing = Callable[[Declarations], None]


def case(name: str) -> fixture_goldens.Fixture:
    """The widths' case ``name``."""
    (found,) = (f for f in fixture_goldens.fixtures("widths") if f.name == name)
    return found


def drawn(
    name: str,
    pdk: str,
    change: Change | None = None,
    placing: Placing | None = None,
) -> tuple[diagram.DrawnLayout, Drawn]:
    """The case ``name`` drawn on ``pdk`` and finished by the drawing
    program, with what ``change`` changes of its expansion and ``placing``
    of its rows' declarations, edited between the steps (`Fixture.edited`):
    what the program drew (`DrawnLayout`) and what its lowering drew
    (`--drawn`). A DrawingRefused where it refuses the case."""
    fixture = case(name)
    if change is None and placing is None:
        found = fixture.drawn(pdk)
    else:
        found = fixture.edited(pdk, _edits(change, placing))
    return found, found.lowered


def _edits(change: Change | None, placing: Placing | None) -> TestEdits:
    """``change`` of the expansion and ``placing`` of the rows'
    declarations as the drawing program's data edited between the steps."""

    def declarations(declared: Declarations) -> Declarations:
        assert placing is not None
        placing(declared)
        return declared

    def expanded(found: expansion_pb2.Expanded) -> expansion_pb2.Expanded:
        assert change is not None
        change(found)
        return found

    return TestEdits(
        declarations=declarations if placing is not None else None,
        expanded=expanded if change is not None else None,
    )


def placed(name: str, pdk: str, placing: Placing | None = None) -> NativeRows:
    """The case ``name``'s rows on ``pdk`` as the steps first place them in
    the process, with ``placing`` of their declarations, before a lowering
    places them again where it widens a gap (`diagram.place`)."""
    fixture = case(name)
    steps = fixture.steps(pdk)
    declared = Declarations()
    declared.CopyFrom(steps.declared)
    if placing is not None:
        placing(declared)
    layout = Layout(fixture.block(pdk), fixture.pdk(pdk))
    return diagram.place(
        layout, fixture.on(pdk), declared, steps.statements, fixture.label()
    )


def widths(*stated: Widened, drawn: Sequence[Widened] | None = None) -> Change:
    """A change of the expansion to the widths ``stated``, alone, in place
    of the case's own: the statements' that the layout checks the cell by,
    and the graph's, which the lowering draws, ``drawn`` where given."""
    in_graph = stated if drawn is None else drawn

    def change(expanded: expansion_pb2.Expanded) -> None:
        graph = graph_messages.graph_of_message(expanded.graph)
        sized = tuple(
            Width(str(w), w.nets, w.nm, w.layers, label=str(w)) for w in in_graph
        )
        expanded.graph.CopyFrom(graph_messages.message_of(replace(graph, widths=sized)))
        kept = [m for m in expanded.statements if m.WhichOneof("kind") != "widened"]
        del expanded.statements[:]
        expanded.statements.extend(kept)
        expanded.statements.extend(statements_messages.message_of(w) for w in stated)

    return change


def runs(drawn: Drawn) -> set[str]:
    """The names of the lowering's runs, whose shapes are the routing's
    wires."""
    return {first for first, _ in drawn.runs}


def cuts(
    shapes: Collection[Shape], nets: Sequence[str], layers: Sequence[str]
) -> dict[tuple[str, str], int]:
    """How many cuts of each of ``layers`` each of ``nets`` has."""
    return {
        (net, layer): sum(s.layer == layer and s.net == net for s in shapes)
        for net in nets
        for layer in layers
    }


def widths_by_layer(drawn: Drawn) -> dict[tuple[str, str], set[int]]:
    """The widths of out's and vss's routed wires, by net and layer, from
    m2 up."""
    found: dict[tuple[str, str], set[int]] = {}
    routed = runs(drawn)
    for owner, shape in drawn.shapes:
        if owner in routed and shape.net in ("out", "vss") and shape.layer != "m1":
            found.setdefault((shape.net, shape.layer), set()).add(
                min(shape.rect.width, shape.rect.height)
            )
    return found


class WidthsTest(unittest.TestCase):
    """What a case with its widths draws."""

    def test_g13_lowered_route_cuts_gain_end_pads_only_on_gf(self) -> None:
        # The m3 case, whose lowered cuts end narrow lines on gf180mcuD.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, lowered = drawn("layers", pdk)
                recorded = {
                    (shape.layer, shape.net, shape.rect)
                    for _, shape in lowered.shapes
                    if layout.tech.is_cut(shape.layer)
                }
                pads = [o for o in layout.cell.end_pad_outcomes if o.drawn]
                self.assertEqual(bool(pads), pdk == "gf180mcuD")
                if pads:
                    self.assertTrue(
                        any(
                            (o.cut.layer, o.cut.net, o.cut.rect) in recorded
                            for o in pads
                        )
                    )

    def test_the_nets_wires_from_m2_up_are_that_wide(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, lowered = drawn("arrays", pdk)
                routed = runs(lowered)
                wires = [
                    shape
                    for owner, shape in lowered.shapes
                    if owner in routed and shape.net in ("out", "vss")
                ]
                upper = [s for s in wires if s.layer in ("m2", "m3")]
                self.assertTrue(upper)
                for shape in upper:
                    self.assertEqual(min(shape.rect.width, shape.rect.height), 2400)
                # The escapes from the contacts, on m1, keep its least.
                least = layout.tech.width("m1")
                for shape in (s for s in wires if s.layer == "m1"):
                    self.assertLess(min(shape.rect.width, shape.rect.height), 2 * least)

    def test_wide_wires_meet_through_arrays_and_contacts_keep_two_cuts(self) -> None:
        for pdk, count in (("gf180mcuD", 16), ("sky130A", 36)):
            with self.subTest(pdk=pdk):
                layout, _ = drawn("arrays", pdk)
                shapes = layout.cell.shapes
                via2 = [s.rect for s in shapes if s.layer == "via2" and s.net == "out"]
                self.assertEqual(len(via2), count)
                # The drains' vias, two cuts a contact, as without widths:
                # no array.
                via1 = [s for s in shapes if s.layer == "via1" and s.net == "out"]
                self.assertEqual(len(via1), 32)
                if pdk == "gf180mcuD":
                    # A 4 x 4 array keeps V*.2b's 0.36 um between its cuts.
                    xs = sorted({r.x0 for r in via2})
                    self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {620})

    def test_two_landings_arrays_keep_the_arrays_space(self) -> None:
        """vss's landings on two tap rows a row apart, each with an array of
        via2 of 4 x 4 at V*.2b's 0.36 um, keep that space between them on
        gf180mcuD, where the deck reads cuts near each other as one
        array."""
        layout, _ = drawn("neighbours", "gf180mcuD")
        shapes = layout.cell.shapes
        via2 = [s.rect for s in shapes if s.layer == "via2" and s.net == "vss"]
        ys = sorted({r.y0 for r in via2})
        self.assertEqual(len(via2), 32)
        self.assertEqual(min(b - a for a, b in zip(ys, ys[1:])) - 260, 360)

    def test_four_small_landings_keep_out_of_one_array(self) -> None:
        """vss's two columns, each landing on both taps through 2 x 2 cuts
        of via2 at their space, which gf180mcuD's decks, joining cuts within
        0.40 um, could read as one array of 16 cuts under V2.2b's 0.36 um:
        the lowering keeps them apart, so that the decks read no cluster of
        16 cuts, which an array needs."""
        for name in ("square", "square_small"):
            with self.subTest(case=name):
                layout, _ = drawn(name, "gf180mcuD")
                via2 = [
                    s.rect
                    for s in layout.cell.shapes
                    if s.layer == "via2" and s.net == "vss"
                ]
                self.assertEqual(len(via2), 16)
                self.assertLess(max(len(c) for c in _clusters(via2, 400)), 16)

    def test_the_small_square_draws_the_squares_landings_on_each_pdk(self) -> None:
        """`square_small`, the square on a switch of 6 fingers, draws on
        each PDK, its vss landings through as many cuts of via2 as the
        square's."""
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                counts = []
                for name in ("square", "square_small"):
                    layout, _ = drawn(name, pdk)
                    counts.append(
                        sum(
                            s.layer == "via2" and s.net == "vss"
                            for s in layout.cell.shapes
                        )
                    )
                self.assertEqual(counts[1], counts[0])
                self.assertGreater(counts[0], 0)

    def test_the_rail_is_as_tall_as_stated_and_its_landing_fills_it(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, _ = drawn("arrays", pdk)
                native = layout.rows
                assert native is not None
                rail = next(r.rail for r in native.rows if r.rail is not None)
                self.assertEqual(rail.shape.rect.height, 2400)
                landing = [
                    s.rect
                    for s in layout.cell.shapes
                    if s.layer == "via1" and s.net == "vss"
                ]
                self.assertGreater(len({r.y0 for r in landing}), 1)
                for r in landing:
                    self.assertTrue(rail.shape.rect.contains(r))

    def test_wide_metal_keeps_its_space(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, lowered = drawn("wide", pdk)
                tech = layout.tech
                routed = runs(lowered)
                columns = {
                    shape.net: shape.rect
                    for owner, shape in lowered.shapes
                    if owner in routed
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

    def test_without_widths_nothing_changes(self) -> None:
        # The case's graph without a width draws two cuts, as every via of
        # the lowering's, at least widths: no array.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, _ = drawn("arrays", pdk, widths())
                via2 = [
                    s
                    for s in layout.cell.shapes
                    if s.layer == "via2" and s.net == "out"
                ]
                self.assertEqual(len(via2), 2)


class LayersTest(unittest.TestCase):
    """What a width on some metals alone draws, and refuses."""

    def test_a_width_on_some_metals_sizes_those_alone(self) -> None:
        # On m3 alone: the columns 2.4 um wide, out's track on m2 at its
        # least, the via where out's column meets it two cuts, as without
        # the width; vss's column lands on the rail through two cuts at each
        # level too, as its only m2, the landing's pad, is on a layer that
        # the width leaves out.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, lowered = drawn("layers", pdk)
                tech = layout.tech
                self.assertEqual(
                    widths_by_layer(lowered),
                    {
                        ("out", "m2"): {tech.width("m2")},
                        ("out", "m3"): {2400},
                        ("vss", "m3"): {2400},
                    },
                )
                self.assertEqual(
                    cuts(layout.cell.shapes, ("out", "vss"), ("via1", "via2")),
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
        tech = Tech(case("stacked").pdk("gf180mcuD"))
        for layers, arrays in (
            (("m2",), False),
            (("m4",), False),
            (("m2", "m4"), False),
            ((), True),
        ):
            with self.subTest(layers=layers):
                layout, _ = drawn(
                    "stacked", "gf180mcuD", widths(Widened(("out",), 2400, layers))
                )
                shapes = layout.cell.shapes
                found = cuts(shapes, ("out",), ("via2", "via3"))
                # G13's relaxed enclosures are strips of their own.
                pads = [
                    s.rect
                    for s in shapes
                    if s.layer == "m3" and s.net == "out" and not s.relaxed_strip
                ]
                if arrays:
                    self.assertEqual(found, {("out", "via2"): 16, ("out", "via3"): 16})
                    continue
                self.assertEqual(found, {("out", "via2"): 2, ("out", "via3"): 2})
                # The pad of the via of two cuts at each level, along the
                # axis that the lowering stood them on.
                regions: dict[str, Rect] = {}
                for low, high, cut in (("m2", "m3", "via2"), ("m3", "m4", "via3")):
                    ys = {
                        s.rect.y0 for s in shapes if s.layer == cut and s.net == "out"
                    }
                    along = "x" if len(ys) == 1 else "y"
                    regions |= primitives.row_regions(tech, low, high, 2, along)
                least = primitives.via(tech, "m2", "m4", 0, 0, "out", regions=regions)
                (pad,) = [s.rect for s in least if s.layer == "m3"]
                self.assertEqual(
                    [(r.width, r.height) for r in pads], [(pad.width, pad.height)]
                )

    def test_a_via_pad_alone_on_the_named_layers_sizes_nothing(self) -> None:
        # out's column on m4 over its track on m2: its only m3 is the via's
        # pad between them, which a width on m3 alone would size only as an
        # array that sized wires meeting it hold, and none does: the
        # lowering refuses a width that sizes nothing.
        with self.assertRaisesRegex(
            LayoutError, re.escape("out has no segment on m3, so it sizes nothing")
        ):
            drawn("stacked", "gf180mcuD", widths(Widened(("out",), 2400, ("m3",))))

    def test_a_landings_pads_on_named_layers_are_sized_as_the_default_does(
        self,
    ) -> None:
        # vss's column on m3 lands on the rail through a via whose only m2
        # is its pad: naming m2 and m3, which are every metal that the nets
        # are drawn on, draws `arrays`' cell, the landing's cuts arrays as
        # the rail and the wide column hold them.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                cells = [
                    drawn(name, pdk)[0].cell.fingerprint()
                    for name in ("arrays", "pads")
                ]
                self.assertEqual(cells[0], cells[1])

    def test_a_column_on_a_metal_left_out_stays_narrow(self) -> None:
        # `stacked_pads`, out sized on m2 and m3: out's track wide, the via
        # from it to out's column on m4 an array to its pad on m3 and two
        # cuts above it, as every via of the lowering's, the column at its
        # least.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, lowered = drawn("stacked_pads", pdk)
                found = widths_by_layer(lowered)
                self.assertEqual(found[("out", "m4")], {layout.tech.width("m4")})
                self.assertEqual(found[("out", "m2")], {2400})
                counted = cuts(layout.cell.shapes, ("out",), ("via2", "via3"))
                self.assertGreater(counted[("out", "via2")], 2)
                self.assertEqual(counted[("out", "via3")], 2)

    def test_a_net_that_a_width_sizes_no_wire_of_is_refused(self) -> None:
        # vss's only m2 and m3 are its landing's pads, which no sized wire
        # of vss meets, so a width that names vss on those metals sizes
        # nothing of it, and finish refuses it: under `stacked`, its column
        # on m4, and under `arrays` named on m2 alone, its column on m3 left
        # at its least.
        for name, layers in (("stacked", ("m2", "m3")), ("arrays", ("m2",))):
            for pdk in _PDKS:
                with self.subTest(case=name, pdk=pdk):
                    stated = Widened(("out", "vss"), 2400, layers)
                    with self.assertRaisesRegex(
                        LayoutError,
                        f"vss has no wire on {', '.join(layers)} to size",
                    ):
                        drawn(name, pdk, widths(stated))

    def test_finish_checks_a_width_drawn_narrower(self) -> None:
        # A width that the layout states, but the graph doesn't draw: the
        # drains' track at its least, which finish refuses.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                out, vss = Widened(("out",), 2400, ()), Widened(("vss",), 2400, ())
                with self.assertRaisesRegex(
                    LayoutError,
                    r'width\("out", 2400\): out\'s m2 at .* less than 2\.4 um',
                ):
                    drawn("arrays", pdk, widths(out, vss, drawn=[vss]))


class RailsTest(unittest.TestCase):
    """A rail's stated width where the lowering places the rows again."""

    def test_rows_placed_again_wider_keep_their_rail_widths(self) -> None:
        # `arrays`, its gap between the switch's row and its taps' left to
        # the lowering (`auto`) rather than stated: the wide track needs more
        # room than the rules leave, so the lowering places the rows again,
        # wider, the tap's declaration as it was and its rail as tall as
        # stated there too, and the cell finishes (the drawing program ends
        # by `finish`, which would refuse it). The program's rows carry no
        # declaration, so the tap's is the one of its name among the
        # declarations that the program drew from; and the request that
        # placed them again (`--placed-again`, which the drawer places again
        # and holds the rows drawn on to) carries the declarations as given,
        # the tap's among them, whole (Sol's second review of !1578).
        def placing(declared: Declarations) -> None:
            declared.frames[0].gaps[0].at_least = 0

        run = diagram.run_drawing
        requests: list[placement_pb2.PlaceRequest] = []

        def kept(
            program: Path, line: Sequence[str], deadline: float | None = None
        ) -> None:
            run(program, line, deadline)
            words = dict(w.partition("=")[::2] for w in line if w.startswith("--"))
            again = Path(words["--placed-again"])
            if again.exists():
                requests.append(
                    placement_pb2.PlaceRequest.FromString(again.read_bytes())
                )

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                first = placed("arrays", pdk, placing)
                requests.clear()
                with mock.patch.object(diagram, "run_drawing", kept):
                    found = drawn("arrays", pdk, placing=placing)[0]
                again, written = found.rows, found.lowered_rows
                assert again is not None and written is not None
                self.assertNotEqual(
                    written.SerializeToString(deterministic=True),
                    diagram.rows_of(first),
                )
                rails = [r.rail for r in again.rows if r.rail is not None]
                self.assertEqual([r.shape.rect.height for r in rails], [2400])
                declared = Declarations()
                declared.CopyFrom(case("arrays").steps(pdk).declared)
                placing(declared)
                given = from_message.declared(declared).rows
                assert given is not None
                (own,) = [d for d in given if d.name == again.rows[-1].name]
                self.assertEqual(own, first.rows[-1].declaration)
                (request,) = requests
                self.assertEqual(request.declarations, declared)
                self.assertGreater(
                    again.rows[0].envelope.y0 - again.rows[1].envelope.y1,
                    first.rows[0].envelope.y0 - first.rows[1].envelope.y1,
                )

    def test_rows_placed_again_are_those_that_their_request_places(self) -> None:
        # The same `arrays`, the rows that the program drew on
        # (`--lowered-rows`) held whole to those that its request to place
        # them again places (`--placed-again`, which it writes): one row's
        # offset moved by 17 nm without its geometry is refused (Sol's review
        # of !1578).
        def placing(declared: Declarations) -> None:
            declared.frames[0].gaps[0].at_least = 0

        run = diagram.run_drawing
        requested: list[bool] = []

        def moved(
            program: Path, line: Sequence[str], deadline: float | None = None
        ) -> None:
            run(program, line, deadline)
            words = dict(w.partition("=")[::2] for w in line if w.startswith("--"))
            requested.append(Path(words["--placed-again"]).exists())
            written = Path(words["--lowered-rows"])
            rows = PlacedRows.FromString(written.read_bytes())
            rows.rows[0].offset += 17
            written.write_bytes(rows.SerializeToString())

        for pdk in _PDKS:
            with (
                self.subTest(pdk=pdk),
                mock.patch.object(diagram, "run_drawing", moved),
                self.assertRaisesRegex(
                    LayoutError, r"aren't those that its request to place them again"
                ),
            ):
                drawn("arrays", pdk, placing=placing)
        self.assertEqual(requested, [True] * len(_PDKS))


class RefusalsTest(unittest.TestCase):
    """What the lowering refuses of a case's widths."""

    def test_a_width_that_doesnt_fit_names_the_widths_and_the_rail(self) -> None:
        # Wide wires over a rail at its least (`neighbours`'), the gap
        # between the row and the rail narrowed to the wires' width, as the
        # picture's test placed it: the drains' collector, at
        # the end of a wire as wide, can't stand clear of the rail, which
        # the order that the solve takes between them keeps it, and the
        # conflict says what makes it so big and how tall the rail is.
        def placing(declared: Declarations) -> None:
            # The gap between the switch's row and its taps', which the
            # diagram states exactly, at the wires' width alone.
            declared.frames[0].gaps[0].nm = 2400

        with self.assertRaises(diagram.DrawingRefused) as raised:
            drawn("neighbours", "gf180mcuD", placing=placing)
        self.assertIsInstance(raised.exception.lowering, ConstraintError)
        message = str(raised.exception)
        # The width as the diagram writes it.
        self.assertIn('2.4 um wide by width(["out", "vss"], p().width)', message)
        self.assertIn("in a rail 0.38 um tall", message)


def _clusters(rects: Sequence[Rect], reach: int) -> list[list[Rect]]:
    """``rects`` grouped as the DRC package's deck holds cuts together:
    within ``reach`` of each other either way."""
    clusters = [[r] for r in rects]
    merged = True
    while merged:
        merged = False
        for a, b in itertools.combinations(range(len(clusters)), 2):
            if any(
                max(s.x0 - r.x1, r.x0 - s.x1, s.y0 - r.y1, r.y0 - s.y1) <= reach
                for r in clusters[a]
                for s in clusters[b]
            ):
                clusters[a] += clusters.pop(b)
                merged = True
                break
    return clusters


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
