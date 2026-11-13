"""Landings on a tap row's rail (pictures.md, "Landings on a rail"): within
the row's brackets, anywhere along the rail, between the row's straps to
it or over one, unordered against them, as the rail holds the landing's
pad; beyond the brackets, on the rail's m1 taken on to them, and on to the
cell's edge. With the routing IR beneath: a pad that the rail holds, and a
wire that continues the rail on from one that does."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence
from dataclasses import replace
from typing import Literal

from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, single_cuts
from ic.ledare.layout.routing import Design
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.lowered import apply_lowering, objects_of
from ic.ledare.layout.routing.lowering import Object
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.landing_cases import (
    BETWEEN,
    BEYOND,
    CASES,
)
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    edit_outcomes,
    summary,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects as this test lowers them, each standing for every
    layer (`lowered.objects_of`, its layers dropped)."""
    return {name: replace(o, layers=()) for name, o in objects_of(native).items()}


_PDKS = ("gf180mcuD", "sky130A")


def _placed(
    name: str, pdk_name: str = "gf180mcuD", single: Sequence[str] = ()
) -> tuple[Layout, NativeRows]:
    """Case `name` placed, the nets of `single` keeping single cuts."""
    pdk = pdks.load(pdk_name)
    layout = Layout(CASES[name].block(pdk), pdk)
    if single:
        layout.state(
            single_cuts(single, why="the test's subject is the landing, not the cuts")
        )
    return layout, CASES[name].place(layout)


def _expanded(name: str, text: str | None = None) -> Expansion:
    case = CASES[name]
    _, native = _placed(name)
    picture = parse(case.text if text is None else text)
    return expand(picture, native, name=name, symmetry=case.symmetry)


def _drawn(
    name: str, pdk_name: str, single: Sequence[str] = ()
) -> tuple[NativeRows, Drawn]:
    case = CASES[name]
    layout, native = _placed(name, pdk_name, single)
    expansion = expand(case.routing(), native, name=name, symmetry=case.symmetry)
    drawn = draw(layout, expansion, native)
    layout.finish()
    return native, drawn


def _rail(native: NativeRows) -> Rect:
    (rail,) = [r.rail for r in native.rows if r.rail is not None]
    return rail.shape.rect


def _run(drawn: Drawn, *wires: str) -> Rect:
    """The shape of the straight run that ``wires`` make, which the lowering
    draws under its first segment's name."""
    runs = dict(drawn.lowered.runs)
    (head,) = [h for h, members in runs.items() if wires[0] in members]
    assert set(runs[head]) == set(wires), runs[head]
    return dict(drawn.lowered.shapes)[head].rect


def _sources(native: NativeRows, row: str) -> list[int]:
    """The x of ``row``'s vss contacts, which straps to the rail."""
    (found,) = [r for r in native.rows if r.declaration.name == row]
    return [c.shape.rect.cx for c in found.contacts if c.shape.net == "vss"]


class WithinTest(unittest.TestCase):
    def test_between_the_straps_it_is_ordered_against_none_of_them(self) -> None:
        expansion = _expanded("between")
        landings = [
            n
            for n in expansion.graph.nodes
            if isinstance(n, core.Via) and n.name.startswith("vss.landing")
        ]
        # Each on a pin of the rail, whose window holds its pad.
        self.assertEqual(
            [n.at for n in landings], ["vss.landing.pin", "vss.landing.2.pin"]
        )
        self.assertFalse(
            [
                o
                for o in expansion.graph.orders
                if any("landing" in item for item in o.items)
                and any("strap" in item for item in o.items)
            ]
        )
        self.assertIn(
            ((5, 28), "• landing on vss's rail (vss), m1 to m3"), expansion.notes
        )

    def test_the_landings_stand_between_the_straps(self) -> None:
        # As the preamplifier's vss lands between its sources' straps, not
        # beyond them at the rail's ends.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                native, drawn = _drawn("between", pdk)
                at = {n: x for n, x, _ in drawn.lowered.points}
                straps = _sources(native, "tail")
                for landing in ("vss.landing", "vss.landing.2"):
                    x = at[landing]
                    self.assertTrue(min(straps) < x < max(straps), (landing, x))
                self.assertEqual(at["vss.landing"], -at["vss.landing.2"])

    def test_over_a_strap_its_pad_is_the_rails(self) -> None:
        # The lower row's source fixes the landing's x, where the upper
        # row's source is strapped to the rail: the pad and the strap's
        # foot overlap, one conductor with the rail, and finish finds
        # nothing open or short.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                native, drawn = _drawn("over", pdk)
                at = {n: (x, y) for n, x, y in drawn.lowered.points}
                (source,) = _sources(native, "upper")
                self.assertEqual(at["vss.landing"][0], source)
                rail = _rail(native)
                pads = [
                    s.rect
                    for owner, s in drawn.lowered.shapes
                    if owner == "vss.landing" and s.layer == "m1"
                ]
                self.assertTrue(pads)
                for pad in pads:
                    self.assertTrue(rail.contains(pad), (pad, rail))

    def test_near_a_strap_its_pad_needs_no_space_from_it(self) -> None:
        # Within m1's spacing of the straps either side, without touching
        # them: the rail's metal fills the gap, which an order against the
        # straps used to keep (landings_check_test checks it with DRC). vss
        # keeps single cuts, as the subject is the pad's place, not its
        # cuts: on sky130A, the pad of two cuts side by side reaches the
        # straps.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                native, drawn = _drawn("near", pdk, single=("vss",))
                (pad,) = [
                    s.rect
                    for owner, s in drawn.lowered.shapes
                    if owner == "vss.landing" and s.layer == "m1"
                ]
                straps = [
                    s.rect
                    for owner, s in drawn.lowered.shapes
                    if owner.startswith("upper.vss.sd.strap")
                ]
                self.assertEqual(len(straps), 2)
                gaps = [pad.distance(strap) for strap in straps]
                least = Tech(pdks.load(pdk)).space("m1")
                self.assertTrue(all(0 < gap < least for gap in gaps), gaps)


# Every edit of BEYOND that the tools accept, and every move and swap of its
# columns, on gf180mcuD: none changes its routing, and those that the
# symmetry check reports move one of mirror_x's pairs and not its image. A
# column inserted between a bracket and the rail taken on beyond it (before
# columns 17 and 66) grows the rail across the bracket, and the rail's cell
# within a bracket (columns 18 and 64) is its middle, which a deletion may
# take.
BEYOND_EDITS = """
BEYOND
  BEYOND: 13 same, 82 symmetry
    moves and swaps: 10 symmetry
    symmetry: insert_columns 10-73, delete_columns 10 11 18 29 36 38 47-55 64 71 72, move_column 12>(10 11 14-16) 70>(67-69 72 73)
"""


class BeyondTest(unittest.TestCase):
    def test_the_rail_is_taken_on_to_each_landing_and_the_edge(self) -> None:
        expansion = _expanded("beyond")
        segments = {s.name: s for s in expansion.graph.segments}
        for side, first, edge in (
            ("left", "vss.landing", "edge.vss.left"),
            ("right", "vss.landing.2", "edge.vss.right"),
        ):
            to_landing = segments[f"rail.vss.{side}"]
            on = segments[f"rail.vss.{side}.2"]
            self.assertEqual(
                (to_landing.start, to_landing.end, to_landing.layer),
                (f"vss.rail.{side}.end", first, "m1"),
            )
            self.assertEqual((on.start, on.end), (first, edge))
            self.assertTrue(to_landing.continues and on.continues)
            self.assertEqual(to_landing.direction, side)
        # The landings stand on no pin: the m1 taken on holds them.
        vias = {n.name: n for n in expansion.graph.nodes if isinstance(n, core.Via)}
        self.assertIsNone(vias["vss.landing"].at)
        # Exported, the rail's pin on each side is the whole of its m1
        # beyond its end, through the landing.
        runs = {e.segment: e.run for e in expansion.graph.exports if e.net == "vss"}
        self.assertEqual(runs["rail.vss.left.2"], True)
        self.assertIn(
            (
                (6, 11),
                "• landing on vss's rail (vss) beyond its bracket, m1 to m3: "
                "rail.vss.left takes the rail on to it, m1",
            ),
            expansion.notes,
        )

    def test_a_landing_beyond_the_brackets_is_not_ordered_against_its_row(
        self,
    ) -> None:
        # It lands on the tap row's rail, as the column that ends at it
        # does; the column is ordered against the transistor row beside it.
        orders = [o.items for o in _expanded("beyond").graph.orders]
        self.assertFalse([items for items in orders if "row.vss" in items])
        self.assertIn(("wire.V.top-vss", "row.tail"), orders)

    def test_a_column_beyond_the_brackets_is_ordered_against_its_row(
        self,
    ) -> None:
        # tail's column T stands within the row's brackets on each of its
        # lines, between the row and vss's right column W: the row is
        # ordered against W past it, as against V, its neighbour on the
        # left, and against nothing within its brackets.
        text = BEYOND.replace(
            "           ║    [ ibias.sd+g @ibias     ║                       ]    ║\n",
            "           ║    [ ibias.sd+g @ibias     ║  vss.sd↓              ]    ║\n",
        ).replace(
            "           ║    [ vss.sd↓                                       ]    ║\n",
            "",
        )
        self.assertNotEqual(text, BEYOND)
        orders = [o.items for o in _expanded("beyond", text).graph.orders]
        self.assertIn(("wire.V.top-vss", "row.tail"), orders)
        self.assertIn(("row.tail", "wire.W.top-vss"), orders)
        self.assertFalse(
            [
                items
                for items in orders
                if "row.tail" in items and "wire.T" in str(items)
            ]
        )

    def test_the_rails_m1_reaches_the_landings_as_tall_as_the_rail(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                native, drawn = _drawn("beyond", pdk)
                rail = _rail(native)
                at = {n: x for n, x, _ in drawn.lowered.points}
                self.assertLess(at["vss.landing"], min(_sources(native, "tail")))
                # One run of m1 from the rail's end, past the landing, to
                # the edge.
                rect = _run(drawn, "rail.vss.left", "rail.vss.left.2")
                self.assertEqual((rect.y0, rect.y1), (rail.y0, rail.y1))
                self.assertEqual(rect.x1, rail.x0 + rail.height)
                # The landing's pad on it, which it reaches past on both
                # sides: its two cuts stand one above the other, so the pad
                # is taller than the rail.
                (pad,) = [
                    s.rect
                    for o, s in drawn.lowered.shapes
                    if o == "vss.landing" and s.layer == "m1"
                ]
                self.assertTrue(rect.x0 <= pad.x0 and pad.x1 <= rect.x1, (pad, rect))
                self.assertTrue(rect.overlaps(pad), (pad, rect))

    def test_a_rail_drawn_beyond_its_bracket_ends_where_it_says(self) -> None:
        lines = BEYOND.split("\n")
        rail = next(i for i, line in enumerate(lines) if line.startswith("vss"))

        def redrawn(line: str) -> str:
            return "\n".join([*lines[:rail], line, *lines[rail + 1 :]])

        refused = {
            # A gap between the bracket and the landing.
            "vss     ←──•── ─[──────────────────── @vss ─────────────────────]────•──→": (
                "line 7, column 15: vss's rail beyond its bracket is broken here: "
                "draw its m1 on to L7C9"
            ),
            # On past the last landing, to no edge.
            "vss     ───•────[──────────────────── @vss ─────────────────────]────•───": (
                "line 7, column 9: vss's rail beyond its bracket goes on past its "
                "last landing to nothing"
            ),
        }
        for line, message in refused.items():
            with (
                self.subTest(line=line),
                self.assertRaisesRegex(PictureError, re.escape(message)),
            ):
                _expanded("beyond", redrawn(line))
        # Beyond its bracket with neither a landing nor an arrow.
        between = BETWEEN.replace("vss     [", "vss   ──[")
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 6, column 7: vss's rail beyond its bracket goes on to "
                "nothing: end it at a landing there, or take it on to the cell's "
                "left edge with ←"
            ),
        ):
            _expanded("between", between)

    def test_every_accepted_edit_keeps_the_rail_beyond_its_brackets(self) -> None:
        _, native = _placed("beyond")

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="beyond", symmetry=symmetry)

        composition = Composition(("BEYOND",))
        outcomes = edit_outcomes(
            [Source("BEYOND", BEYOND)],
            composition,
            expanded,
            CASES["beyond"].symmetry,
        )
        self.assertEqual(summary(composition, outcomes), BEYOND_EDITS.lstrip("\n"))

    def test_a_landing_of_m1_alone_is_refused(self) -> None:
        # A via joins layers: an m1 column on the rail would be a short of
        # m1 to m1, which the picture draws as a column instead.
        lowered = """
tail    [                                   ]  # M5 M0 | M0 M5
        [ vss.sd↓                           ]
vss     [────────────── vss ──•─────────────]
                              │
bottom                        ↓
"""
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 3, column 31: a landing on vss's rail joins m1 alone, "
                "which a via can't"
            ),
        ):
            _expanded("between", lowered)


class LoweringTest(unittest.TestCase):
    """The routing IR: a pad that the rail holds, and a wire that continues
    the rail on from one that does."""

    def test_a_pad_that_the_rail_holds_needs_no_space_from_its_straps(
        self,
    ) -> None:
        # A via at a pin of the rail and a strap from a source to another,
        # with no order between them: the pin's window holds the via's pad
        # within the rail, which joins the pad and the strap's foot.
        layout, native = _placed("between")
        (tail,) = [r for r in native.rows if r.rail is None]
        (tap,) = [r for r in native.rows if r.rail is not None]
        assert tap.rail is not None
        d = Design("held")
        sources = tail.sources("vss", kind="sd")
        for k, source in enumerate(sources):
            d.wire(
                f"strap{k}",
                d.pin(f"source{k}", source=source),
                d.pin(f"foot{k}", source=tap.rail.name),
                layer="m1",
                direction="down",
            )
        landing = d.via(
            "landing", bottom="m1", top="m2", at=d.pin("tap", source=tap.rail.name)
        )
        d.wire(
            "up",
            landing,
            d.boundary("top", layer="m2", side="top"),
            layer="m2",
            direction="up",
        )
        drawn = apply_lowering(
            layout, d.finish().graph(), native.pins, _layerless(native)
        )
        (pad,) = [s.rect for o, s in drawn.shapes if o == "landing" and s.layer == "m1"]
        self.assertTrue(_rail(native).contains(pad))

    def _continued(self, direction: Literal["left", "right"] = "left") -> Design:
        """The rail taken on to a landing beyond its left end, and on from
        there to the cell's left edge."""
        _, native = _placed("between")
        (tap,) = [r for r in native.rows if r.rail is not None]
        assert tap.rail is not None
        d = Design("continued")
        end = d.pin("end", source=tap.rail.name)
        landing = d.via("landing", bottom="m1", top="m2")
        d.wire("to", end, landing, layer="m1", direction="left", continues=True)
        edge = d.boundary("edge", layer="m1", side=direction)
        on = d.wire(
            "on", landing, edge, layer="m1", direction=direction, continues=True
        )
        d.export("vss_port", "vss", on, run=True)
        d.wire(
            "up",
            landing,
            d.boundary("top", layer="m2", side="top"),
            layer="m2",
            direction="up",
        )
        return d

    def test_a_wire_continues_the_rail_on_from_one_that_does(self) -> None:
        layout, native = _placed("between")
        graph = self._continued().finish().graph()
        drawn = apply_lowering(layout, graph, native.pins, _layerless(native))
        rail = _rail(native)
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
        layout, native = _placed("between")
        graph = self._continued().finish().graph()
        segments = {s.name: s for s in graph.segments}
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
            "on: continues vss.rail, a rail on m1, on m2: a rail is continued "
            "on its own layer": [
                segments["to"],
                replace(segments["on"], layer="m2"),
                segments["up"],
            ],
        }
        for message, chosen in refused.items():
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(LayoutError, re.escape(message)),
            ):
                apply_lowering(
                    layout,
                    replace(graph, segments=tuple(chosen)),
                    native.pins,
                    _layerless(native),
                )
        # Nor does Design.wire take it on another layer.
        _, native = _placed("between")
        (tap,) = [r for r in native.rows if r.rail is not None]
        assert tap.rail is not None
        d = Design("layered")
        landing = d.via("landing", bottom="m1", top="m2")
        end = d.pin("end", source=tap.rail.name)
        d.wire("to", end, landing, layer="m1", direction="left", continues=True)
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                "on: continues on m2 a wire that continues a rail on m1: a rail "
                "is continued on its own layer"
            ),
        ):
            d.wire(
                "on",
                landing,
                d.boundary("edge", layer="m2", side="left"),
                layer="m2",
                direction="left",
                continues=True,
            )

    def test_it_goes_on_one_way_from_a_wire_that_continues_the_rail(
        self,
    ) -> None:
        layout, native = _placed("between")
        graph = self._continued("right").finish().graph()
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                "on: continues vss.rail right, from the end of a segment that "
                "continues it left: a rail is continued along it, one way"
            ),
        ):
            apply_lowering(layout, graph, native.pins, _layerless(native))
        # Nothing but a rail's pin or such a wire's end starts one.
        d = Design("loose")
        free = d.via("free", bottom="m1", top="m2")
        with self.assertRaisesRegex(
            LayoutError, "a wire continues the terminal at its start, or a wire"
        ):
            d.wire(
                "loose",
                free,
                d.boundary("edge", layer="m1", side="left"),
                layer="m1",
                direction="left",
                continues=True,
            )


if __name__ == "__main__":
    unittest.main()
