"""Pins that an arrow takes to the cell's edge: lowered on placed rows, on
every side, without growing the cell, kept clear of the wires beside them,
checked against the schematic's edges and against the picture's symmetry."""

from __future__ import annotations

import re
import unittest
from collections.abc import Mapping, Sequence
from dataclasses import replace
from unittest import mock

from ledare import units
from ledare.layout import connectivity, pinning
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRows, no_end_pads, row, tap
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.lowering.metric import Unanchored, name_limits
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.pictures import (
    Drawn,
    Expansion,
    Explained,
    PictureError,
    Symmetry,
    contacts,
    draw,
    expand,
    explaining,
    glyphs,
    half_turn,
    mirror_x,
    mirror_y,
    overlay,
    parse,
    stack,
)
from ledare.layout.routing.pictures._design import Design
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import Block, Edge, Netlist, ground, inp, out


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects as this test lowers them, each standing for every
    layer (`lowered.objects_of`, its layers dropped)."""
    return {name: replace(o, layers=()) for name, o in objects_of(native).items()}


_PDKS = ("gf180mcuD", "sky130A")

# The inputs rise from their gates to the top edge, and the outputs fall
# from their drains, over the ground tap's rail, to the bottom edge.
BOTH = """
                  A               B
top               ↑               ↑
                  ║@ina       @inb║
                  ║               ║
           ina.g↑ •               • inb.g↑
pair    [  vss.sd↓ @vss                     ]  # M1 | M2
        [                                   ]
         outa.sd↓ •               • outb.sd↓
ground  [─────────║────── vss ────║─────────]
                  ║@outa     @outb║
bot               ↓               ↓
"""

# The inputs leave their gates on m2 for the left and the right edges.
SIDES = """
                      A                   B
       ←━@ina━━━━━━━━━• ina.g↑     inb.g↑ •━━━━━━━━━@inb━→
pair    [  vss.sd↓ @vss                                  ]  # M1 | M2
ground  [──────────────────────── vss ───────────────────]
"""

# Here the tap is above the pair. Both outputs' pins rise to the top edge:
# outa's from its drain's via, and beside it outb's from a via that m2
# feeds, whose place nothing but the picture's orders bounds on the left.
# They keep outb's pin clear of outa's over its whole height.
BESIDE = """
                  A       C
top               ↑@outa  ↑@outb
                  ║       ║
ground  [─────────║───────║──────── vss ───────────────]
                  ║       •━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━ outb.sd↑
         outa.sd↑ •
pair    [  vss.sd↑ @vss                                ]  # M1 | M2
"""


def _block(pdk: pdks.Pdk, edges: Mapping[str, Edge]) -> Block:
    netlist = Netlist()
    device = pdk.device_class("core").nmos(w=units.um(4), l=units.um(1), fingers=2)
    netlist.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    netlist.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))
    return netlist.build(
        "edge_pins",
        [
            inp("ina", edge=edges.get("ina")),
            inp("inb", edge=edges.get("inb")),
            out("outa", edge=edges.get("outa")),
            out("outb", edge=edges.get("outb")),
            ground("vss"),
        ],
    )


def _placed(
    pdk_name: str, edges: Mapping[str, Edge], picture: str
) -> tuple[Layout, NativeRows]:
    """The pair, with its tap below it, or, for BESIDE, above it."""
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk, edges), pdk)
    ground = tap("vss", name="ground")
    if picture == BESIDE:
        rows = (ground, row("M1 | M2", name="pair", sd="up"))
    else:
        rows = (row("M1 | M2", name="pair", sd="down"), ground)
    return layout, layout.place_rows(*rows, gaps=[2000])


def _expanded(
    pdk_name: str,
    picture: str,
    edges: Mapping[str, Edge] = {},
    symmetry: Sequence[Symmetry] = (),
) -> tuple[Layout, NativeRows, Expansion]:
    layout, native = _placed(pdk_name, edges, picture)
    expansion = expand(parse(picture), native, name="edges", symmetry=symmetry)
    return layout, native, expansion


def _drawn(
    pdk_name: str,
    picture: str,
    edges: Mapping[str, Edge] = {},
    symmetry: Sequence[Symmetry] = (),
) -> tuple[Layout, Drawn]:
    layout, native, expansion = _expanded(pdk_name, picture, edges, symmetry)
    return layout, draw(layout, expansion, native)


def _pin(layout: Layout, net: str) -> Pin:
    (pin,) = [p for p in layout.cell.pins if p.net == net]
    return pin


def _symmetries() -> list[Symmetry]:
    """BOTH's symmetries: left and right, top and bottom, and both."""
    return [
        mirror_x(ina="inb", outa="outb", A="B"),
        mirror_y(
            ina="outa",
            inb="outb",
            within=("top", "bot"),
            about=("pair.ina.g", "pair.outa.sd"),
        ),
        half_turn(
            ina="outb",
            inb="outa",
            A="B",
            within=("top", "bot"),
            about=("pair.ina.g", "pair.outb.sd"),
        ),
    ]


def _plain(picture: str) -> str:
    """The picture without its arrows: columns that leave the picture, and
    tracks that end at their ports. Labels' arrows stand against words."""
    picture = re.sub(r"(?<!\w)[↑↓]", "║", picture)
    return picture.replace("←━", "  ").replace("━→", "  ")


# A picture's first column holds names (here of lines t and b), so what it
# draws starts further right.
WRITTEN = """
t      ^
       |
   <---*--->
       |
b      v
"""

KEPT = """
t      ↑
       ║
   ←━━━•━━━→
       ║
b      ↓
"""


class ParseTest(unittest.TestCase):
    def test_ascii_arrows_are_kept_in_unicode(self) -> None:
        written, kept = parse(WRITTEN), parse(KEPT)
        self.assertEqual(written.formatted(), KEPT.lstrip("\n"))
        self.assertEqual(kept.formatted(), KEPT.lstrip("\n"))
        expected = {(0, 7): "top", (2, 3): "left", (2, 11): "right", (4, 7): "bottom"}
        for picture in (written, kept):
            self.assertEqual(picture.edges, expected)
            # Each arrow is its run's last cell, in the run's layer.
            for cell in expected:
                (run,) = list(picture.runs_at(cell))
                self.assertIn(cell, (run.first, run.last))
                self.assertEqual(run.layer, "m2" if run.horizontal else "m3")
                self.assertIsNone(run.start if cell == run.first else run.end)

    def test_an_arrow_apart_from_a_label_that_ends_a_column_is_refused(
        self,
    ) -> None:
        # It could be the label's arrow, or end the column.
        for text, arrow in (
            ("x      *\n       |\n  x.sd {}\n", "v"),
            ("x      *\n       |\n  x.sd {}\n", "↓"),
            ("x x.sd {}\n       |\n       *\n", "^"),
        ):
            with self.subTest(text.format(arrow)):
                self.assert_error(
                    text.format(arrow),
                    re.escape(
                        f"x.sd {arrow}: an arrow a space after a label, at a "
                        "column's end, could be the label's or the column's: write "
                        "the label's against its word"
                    ),
                )
        # Under a via, it is the label's; two spaces off, the column's.
        picture = parse("x •━━━━•\n  x.sd ↓\n")
        self.assertEqual(picture.edges, {})
        self.assertEqual(picture.labels[0].arrow, "down")
        picture = parse("x       *\n        |\n  x.sd  v\n")
        self.assertEqual(picture.edges, {(2, 8): "bottom"})
        self.assertIsNone(picture.labels[0].arrow)
        # Away from the picture's edge, it can't end the column: the label's.
        for arrow, text, way in (
            ("v", "x      *\n       |\n  x.sd {}\ny  *--*\n", "down"),
            ("↓", "x      *\n       |\n  x.sd {}\ny  *--*\n", "down"),
            ("^", "y  *--*\n  x.sd {}\n       |\nx      *\n", "up"),
            ("↑", "y  *--*\n  x.sd {}\n       |\nx      *\n", "up"),
        ):
            with self.subTest(text.format(arrow)):
                picture = parse(text.format(arrow))
                self.assertEqual(picture.edges, {})
                (label,) = [lb for lb in picture.labels if lb.kind == "bundle"]
                self.assertEqual(label.arrow, way)

    def assert_error(self, text: str, message: str) -> None:
        with self.assertRaisesRegex(PictureError, message):
            parse(text)

    def test_an_arrow_stands_at_the_pictures_edge(self) -> None:
        for text, message in (
            (
                "x @p\n     ^\n     |\n     *",
                "line 2, column 6: ↑ isn't on the picture's first line, line 1",
            ),
            (
                "x    *\n     |\n     v\n  @p",
                "line 3, column 6: ↓ isn't on the picture's last line, line 4",
            ),
            (
                "x @p\n    <--*",
                "line 2, column 5: ← isn't on the picture's leftmost column, column 3",
            ),
            (
                "x *--->\n        @p",
                "line 1, column 7: → isn't on the picture's rightmost column, "
                "column 10",
            ),
        ):
            with self.subTest(text):
                self.assert_error(text, message)
        # In a stack, at the edge of the pictures together.
        with self.assertRaisesRegex(
            PictureError, "line 3, column 4: ↓ isn't on the picture's last line"
        ):
            parse(stack("x  *\n   |\n   v", "y  *--*"))

    def test_an_arrow_points_out_of_its_run(self) -> None:
        for text in ("x  *\n   |\n   ^", "x *\n  ^", "x *-<", "x >--*"):
            with self.subTest(text):
                self.assert_error(text, "points into its run")

    def test_an_arrow_ends_a_run_of_its_direction(self) -> None:
        self.assert_error("x *--^", "↑ ends a horizontal run, whose ends take ← or →")
        self.assert_error(
            "x *\n  |\n  <", "← ends a vertical run, whose ends take ↑ or ↓"
        )

    def test_an_arrow_is_a_runs_last_cell(self) -> None:
        self.assert_error("x *\n  |\n  ^\n  |\n  *", "↑ is in the middle of its run")
        self.assert_error("x  ^", "↑ ends no run: an arrow is a run's last cell")
        self.assert_error("x *-^-*", "a run crosses an arrow")

    def test_an_arrows_run_shows_its_layer(self) -> None:
        self.assert_error(
            "x ^\n  *\n  |\n  *", "line 1, column 3: ↑ says no layer, and no other"
        )

    def test_an_overlays_arrow_stands_at_the_edge_of_both(self) -> None:
        base = parse("x    *-------*\n     |       |\n")
        picture = overlay(base, parse("x                *-4->", horizontal="m4"))
        self.assertEqual(picture.edges, {(0, 21): "right"})
        with self.assertRaisesRegex(
            PictureError,
            "line 2, column 12: with the overlay, → isn't on the picture's "
            "rightmost column, column 14",
        ):
            overlay(base, parse("x\n        *-4>", horizontal="m4"))
        # The refusal locates the overlay's arrow in its own lines: its line
        # 1 is line 3 below.
        three = parse("x    *-------*\n     |       |\ny    *       *\n")
        with self.assertRaisesRegex(
            PictureError, "line 1, column 11: with the overlay, → isn't"
        ):
            overlay(three, parse("y       *4>", horizontal="m4"))
        with self.assertRaisesRegex(PictureError, "arrow stands on metal below"):
            overlay(base, parse("x        <4--*", horizontal="m4"))
        # Nor may an overlay stand or cross on an arrow below.
        below = parse("x    ^\n     |\n     *---*\n")
        with self.assertRaisesRegex(
            PictureError, "line 1, column 6: the overlay's via stands on an arrow"
        ):
            overlay(below, parse("x    *-4-*", horizontal="m4"))
        with self.assertRaisesRegex(
            PictureError, "line 1, column 6: the overlay's run crosses an arrow below"
        ):
            overlay(below, parse("x  *-4-*", horizontal="m4"))


class WholeColumnTest(unittest.TestCase):
    def test_a_mark_on_no_column_is_refused(self) -> None:
        """A port marked ↕ exports the whole column that it is on, so expand
        refuses the mark on a track, inline in it or at its end, on a
        rail's name and after an annotation's label."""
        track = "the port is on a track"
        cases = {
            "inline in a track": (SIDES.replace("←━@ina━", "←━@ina↕"), track),
            "at a track's end": (SIDES.replace("←━@ina━", "  @ina↕"), track),
            "on a rail's name": (
                SIDES.replace("──── vss ────", "──── @vss↕───"),
                "it names ground's rail",
            ),
            "after an annotation's label": (
                SIDES.replace("vss.sd↓ @vss ", "vss.sd↓ @vss↕"),
                "the port is on the straps of vss.sd↓",
            ),
        }
        for case, (picture, why) in cases.items():
            with self.subTest(case):
                self.assertNotEqual(picture, SIDES)
                with self.assertRaisesRegex(
                    PictureError,
                    r"@\w+↕ exports the whole column that its port is on, from "
                    rf"end to end, but {re.escape(why)}$",
                ):
                    _expanded("gf180mcuD", picture)


# On sky130A, each input's gate access via stands above its output's
# metal on the row, and its access's escape, on m1, which the expansion
# doesn't order: the completion takes the relation that keeps them apart.
_ABOVE_THE_ROW = {
    "gf180mcuD": [],
    "sky130A": [
        ("bottom_to_top", (f"metal.pair.out{s}", f"pair.in{s}.gate.access.via"))
        for s in "ab"
    ],
}


class LoweringTest(unittest.TestCase):
    def test_pins_reach_the_top_and_bottom_edges(self) -> None:
        edges: dict[str, Edge] = {
            "ina": "top",
            "inb": "top",
            "outa": "bottom",
            "outb": "bottom",
        }
        for name in _PDKS:
            for symmetry in ((), (mirror_x(ina="inb", outa="outb", A="B"),)):
                with self.subTest(pdk=name, symmetric=bool(symmetry)):
                    layout, drawn = _drawn(name, BOTH, edges, symmetry)
                    escapes = {
                        "gf180mcuD": [],
                        "sky130A": [
                            (
                                "bottom_to_top",
                                (
                                    f"pair.out{s}.sd.access.escape",
                                    f"pair.in{s}.gate.access.via",
                                ),
                            )
                            for s in "ab"
                        ],
                    }[name]
                    self.assertEqual(
                        sorted((o.direction, o.items) for o in drawn.completed),
                        sorted([*escapes, *_ABOVE_THE_ROW[name]]),
                    )
                    box = layout.cell.bbox
                    self.assertEqual(
                        pinning.unreached(layout.cell.pins, box, edges), []
                    )
                    # The column reaches from its via to the edge.
                    for net in ("ina", "inb"):
                        self.assertEqual(_pin(layout, net).rect.y1, box.y1)
                    for net in ("outa", "outb"):
                        self.assertEqual(_pin(layout, net).rect.y0, box.y0)
                    self.assertEqual(
                        connectivity.check(layout.cell.shapes, layout.tech), []
                    )

    def test_pins_reach_the_left_and_right_edges(self) -> None:
        edges: dict[str, Edge] = {"ina": "left", "inb": "right"}
        for name in _PDKS:
            for symmetry in ((), (mirror_x(ina="inb", A="B"),)):
                with self.subTest(pdk=name, symmetric=bool(symmetry)):
                    layout, drawn = _drawn(name, SIDES, edges, symmetry)
                    self.assertEqual(
                        sorted((o.direction, o.items) for o in drawn.completed),
                        _ABOVE_THE_ROW[name],
                    )
                    box = layout.cell.bbox
                    self.assertEqual(
                        pinning.unreached(layout.cell.pins, box, edges), []
                    )
                    self.assertEqual(_pin(layout, "ina").rect.x0, box.x0)
                    self.assertEqual(_pin(layout, "inb").rect.x1, box.x1)
                    self.assertEqual(
                        connectivity.check(layout.cell.shapes, layout.tech), []
                    )

    def test_only_a_pins_own_metal_reaches_past_the_rest(self) -> None:
        """A pin reaches the extreme of everything else drawn, or, where its
        via is the outermost shape, as far as its minimum area needs: only
        pin metal is beyond the rest."""
        for name in _PDKS:
            for picture in (BOTH, SIDES):
                for symmetric in (False, True):
                    with self.subTest(pdk=name, sides=picture == SIDES, s=symmetric):
                        symmetry = (
                            [mirror_x(ina="inb", outa="outb", A="B")]
                            if symmetric
                            else []
                        )
                        layout, _ = _drawn(name, picture, symmetry=symmetry)
                        pins = layout.cell.pins

                        def pin_metal(s: Shape) -> bool:
                            return any(
                                p.net == s.net
                                and p.layer == s.layer
                                and p.rect.contains(s.rect)
                                for p in pins
                            )

                        rest = Rect.bounding(
                            s.rect for s in layout.cell.shapes if not pin_metal(s)
                        )
                        beyond = [
                            s for s in layout.cell.shapes if not rest.contains(s.rect)
                        ]
                        self.assertTrue(all(map(pin_metal, beyond)), beyond)

    def test_a_pin_changes_nothing_but_its_own_metal(self) -> None:
        """The same picture without its arrows draws the same cell: its
        columns' free ends take their minimum area too. (Symmetric, as free
        ends at the bottom or left need the metric solve.)"""
        symmetry = [mirror_x(ina="inb", outa="outb", A="B")]
        for name in _PDKS:
            for picture in (BOTH, SIDES):
                with self.subTest(pdk=name, sides=picture == SIDES):
                    reaching, _ = _drawn(name, picture, symmetry=symmetry)
                    short, _ = _drawn(name, _plain(picture), symmetry=symmetry)
                    self.assertEqual(reaching.cell.bbox, short.cell.bbox)
                    # Everything but the pins' own metal is where it was.
                    pins = {(p.net, p.layer) for p in reaching.cell.pins}

                    def others(layout: Layout) -> list[tuple[str, Rect, str]]:
                        return sorted(
                            (s.layer, s.rect, s.net)
                            for s in layout.cell.shapes
                            if (s.net, s.layer) not in pins
                        )

                    self.assertEqual(others(reaching), others(short))
                    for pin in reaching.cell.pins:
                        (before,) = [p for p in short.cell.pins if p.net == pin.net]
                        self.assertTrue(pin.rect.contains(before.rect))

    def test_pins_reach_the_edges_under_each_symmetry(self) -> None:
        """mirror_y and half_turn pair a top arrow with a bottom one, which
        the lowering doesn't reflect across the edges."""
        edges: dict[str, Edge] = {
            "ina": "top",
            "inb": "top",
            "outa": "bottom",
            "outb": "bottom",
        }
        for name in _PDKS:
            for symmetry in _symmetries():
                with self.subTest(pdk=name, symmetry=symmetry.transform):
                    layout, _ = _drawn(name, BOTH, edges, [symmetry])
                    box = layout.cell.bbox
                    self.assertEqual(
                        pinning.unreached(layout.cell.pins, box, edges), []
                    )
                    plain, _ = _drawn(name, _plain(BOTH), symmetry=[symmetry])
                    self.assertEqual(box, plain.cell.bbox)

    def test_finish_refuses_what_extends_the_cell_past_a_pin(self) -> None:
        layout, _ = _drawn("gf180mcuD", BOTH)
        box = layout.cell.bbox
        layout.add("nwell", Rect(box.x0, box.y1, box.x0 + 1000, box.y1 + 1000))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f"wire.A.top-top+3 (m3, ina) was routed to the cell's top edge, at y = "
                f"{box.y1 / 1000:g} um, but the cell now ends at y = "
                f"{(box.y1 + 1000) / 1000:g} um: draw what extends it before the "
                "routing"
            ),
        ):
            layout.finish()
        _drawn("gf180mcuD", BOTH)[0].finish()
        # SIDES leaves the outputs unpinned, which finish refuses on its own;
        # its arrows' pins reach the left and right edges until something
        # extends the cell past the left one.
        for extend in (False, True):
            layout, _ = _drawn("gf180mcuD", SIDES)
            box = layout.cell.bbox
            if extend:
                layout.add("nwell", Rect(box.x0 - 1000, box.y0, box.x0, box.y0 + 1000))
            with self.assertRaisesRegex(LayoutError, "port outa, outb has no pin") as e:
                layout.finish()
            self.assertEqual(
                "routed to the cell's" in str(e.exception),
                extend,
                str(e.exception),
            )
            if extend:
                self.assertIn(
                    f"wire.L1.C8-A (m2, ina) was routed to the cell's left edge, at "
                    f"x = {box.x0 / 1000:g} um, but the cell now ends at x = "
                    f"{(box.x0 - 1000) / 1000:g} um",
                    str(e.exception),
                )

    def _within_pad(
        self, layout: Layout, drawn: Drawn, net: str, owner: str, layer: str
    ) -> None:
        """`net`'s pin stands within the pad on `layer` of the via that
        `owner` names, which the lowering drew."""
        pin = _pin(layout, net).rect
        (pad,) = [
            s.rect for o, s in drawn.lowered.shapes if o == owner and s.layer == layer
        ]
        self.assertTrue(
            pad.x0 <= pin.x0
            and pin.x1 <= pad.x1
            and pad.y0 <= pin.y0
            and pin.y1 <= pad.y1,
            f"{net}'s pin {pin} within {owner}'s {pad}",
        )

    def test_a_run_that_ends_at_a_port_alone_is_placed_by_its_shortening(
        self,
    ) -> None:
        """Without its arrow, ina's run ends at its port, which holds
        nothing in place, and nothing that is placed stands left of it: the
        wire's length, which the lowering's solve makes least, places it, as
        near its via as the wire can be, as it places inb's end right of its
        via (decisions/routing.md, "A run may end at a port alone ..."). So
        on sky130A each pin stands on its gate's via, on the run's m2. On
        gf180mcuD the pin, m2's least width, 280 nm, holds a via2's pad
        across, so the lowering holds it the pad's 380 nm long, from the
        via outward ("A block whose pins a parent lands on draws its pin
        columns a via's pad wide, ..."): it stands from within the via's
        pad to past its outer edge, as short as that allows."""
        alone = SIDES.replace("←━@ina", "  @ina").replace("@inb━→", "@inb  ")
        for net in ("ina", "inb"):
            layout, drawn = _drawn("sky130A", alone)
            self._within_pad(layout, drawn, net, f"pair.{net}.gate.access.via", "m2")
        layout, drawn = _drawn("gf180mcuD", alone)
        for net, outward in (("ina", -1), ("inb", 1)):
            with self.subTest(net=net):
                pin = _pin(layout, net).rect
                (pad,) = [
                    s.rect
                    for o, s in drawn.lowered.shapes
                    if o == f"pair.{net}.gate.access.via" and s.layer == "m2"
                ]
                self.assertEqual((pin.x1 - pin.x0, pin.y1 - pin.y0), (380, 280))
                self.assertTrue(pad.y0 <= pin.y0 and pin.y1 <= pad.y1, f"{pin} {pad}")
                if outward < 0:
                    self.assertTrue(pin.x0 < pad.x0 < pin.x1 <= pad.x1, f"{pin} {pad}")
                else:
                    self.assertTrue(pad.x0 <= pin.x0 < pad.x1 < pin.x1, f"{pin} {pad}")

    def test_an_end_that_the_lowering_leaves_free_is_named_where_the_picture_draws_it(
        self,
    ) -> None:
        """Where the lowering leaves a run's free end unplaced, `draw` names
        the end at its picture's cell, with its port and what would place
        it, in place of the lowering's Unanchored, naming its limits. No
        picture's run reaches it since the lowering places what the wire
        length places: each free end's segment is in the wire length, and a
        run that only the cell's edge holds joins no terminal, which the
        lowering refuses first. So the lowering's failure for ina's end at
        its port, without its arrow, stands in for it here."""
        alone = SIDES.replace("←━@ina", "  @ina").replace("@inb━→", "@inb  ")
        layout, native, expansion = _expanded("gf180mcuD", alone)
        self.assertEqual(expansion.free_ends.get("end.C14.L1"), "@ina")
        error = Unanchored(["end.C14.L1.x"])
        name_limits(error, Limits(10.0, 100_000, 110.0))
        with (
            mock.patch(
                "ledare.layout.routing.pictures.expansion.lower", side_effect=error
            ),
            self.assertRaisesRegex(
                PictureError,
                re.escape(
                    "line 1, column 14: nothing places the run's end at @ina "
                    "(end.C14.L1) left to right: a port holds nothing in place"
                ),
            ) as raised,
        ):
            draw(layout, expansion, native)
        self.assertIn("arrow at the cell's edge", str(raised.exception))
        self.assertEqual(
            lowered.limits_of(raised.exception), Limits(10.0, 100_000, 110.0)
        )

    def test_a_column_that_ends_at_a_port_alone_is_placed_by_its_shortening(
        self,
    ) -> None:
        """BOTH without its arrows: the outputs' columns end below the
        ground's rail at their ports, which nothing placed lies below, and
        the wire's least length raises each to its drain's via, where its pin
        stands, on the column's m3, and no longer crosses the rail."""
        alone = (
            BOTH.replace("top               ↑               ↑\n", "")
            .replace(
                "                  ║@ina       @inb║\n",
                "                @ina            @inb\n",
            )
            .replace(
                "                  ║@outa     @outb║\nbot               ↓               ↓\n",
                "                  ║               ║\n                @outa           @outb\n",
            )
        )
        self.assertFalse(
            any(line.startswith(("top", "bot")) for line in alone.split("\n"))
        )
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, drawn = _drawn(name, alone)
                for net in ("outa", "outb"):
                    self._within_pad(
                        layout, drawn, net, f"pair.{net}.sd.access.via", "m3"
                    )

    def test_a_run_to_the_edge_through_a_via_lowers_alone(self) -> None:
        """Without a reflection: the via between the pin and its contact is
        held only by the wires on either side of it."""
        through = SIDES.replace("←━@ina━━━━━━━━━•", "←━@ina━•┅┅┅┅┅┅┅•").replace(
            "•━━━━━━━━━@inb━→", "•┅┅┅┅┅┅┅•━@inb━→"
        )
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, drawn = _drawn(name, through)
                box = layout.cell.bbox
                self.assertEqual(_pin(layout, "ina").rect.x0, box.x0)
                self.assertEqual(_pin(layout, "inb").rect.x1, box.x1)
                self.assertEqual(
                    connectivity.check(layout.cell.shapes, layout.tech), []
                )

    def test_a_tie_between_an_escape_and_the_edge_takes_the_smaller_cell(
        self,
    ) -> None:
        """vss rises from the ground tap's rail to a via, whose m3 runs down
        past the rail to the bottom edge. On sky130A, while the m3's minimum
        area sets the edge, raising the via lengthens its escape as much as
        it raises the edge, so the wire length ties over 345 nm; the
        lowering takes the smaller cell, the one that the rows set. (On
        gf180mcuD the rail is tall enough that the escape doesn't tie.)"""
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, native = _placed(name, {}, BOTH)
                before = layout._extent()
                (rail,) = [r.rail for r in native.rows if r.rail is not None]
                (pair,) = [r for r in native.rows if r.declaration.name == "pair"]
                d = Design("tie")
                tap_contact = d.pin("tap", source=rail.name, native_area=True)
                via = d.via("via", bottom="m1", top="m3")
                d.wire("escape", tap_contact, via, layer="m1", direction="up")
                down = d.boundary("down", layer="m3", side="bottom")
                pin = d.wire("pin", via, down, layer="m3", direction="down")
                d.order("under", "bottom_to_top", [via, d.obstacle(pair.obstacle)])
                d.export("vss_port", "vss", pin)
                apply_lowering(
                    layout,
                    d.finish().graph(),
                    native.pins,
                    _layerless(native),
                )
                box = layout.cell.bbox
                self.assertEqual(box.y0, before.y0)
                self.assertEqual(_pin(layout, "vss").rect.y0, box.y0)

    def test_a_wire_beside_a_pin_keeps_clear_of_it(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, native, expansion = _expanded(
                    name, BESIDE, {"outa": "top", "outb": "top"}
                )
                # The rooms of the end pads add candidates of their own
                # (decisions/routing.md, "The lowering keeps the
                # room of the end pad ..."): the test's subject is the
                # picture's orders.
                layout.state(no_end_pads(why="the test's subject is the orders"))
                # The picture states it: A's column, to its arrow, is left
                # of C's, on the lines where both are drawn.
                self.assertIn(
                    ("wire.A.top-ground+2", "wire.C.top-ground+1"),
                    [o.items for o in expansion.graph.orders],
                )
                drawn = draw(layout, expansion, native)
                # A's column is left of C's via on m3, where they face, which
                # doesn't keep outa's access via, at A's foot, apart from C's
                # via and the track it leaves on m2: on gf180mcuD they may come
                # close diagonally, and the solve takes an order between them,
                # for each of the two, by line, the access via, the earlier in
                # the graph's order, above them, as nothing else decides,
                # though the picture draws it a line below. So do outb's
                # collector's via and escape and the row's ground rail and
                # inb's metal, which the expansion doesn't order.
                collector = [
                    (
                        "bottom_to_top",
                        ("pair.outb.sd.collect.via0", "native.ground.rail"),
                    ),
                    ("bottom_to_top", ("metal.pair.inb", "pair.outb.sd.collect.via0")),
                    (
                        "bottom_to_top",
                        ("pair.outb.sd.collect.escape0", "native.ground.rail"),
                    ),
                ]
                completed = {
                    "gf180mcuD": [
                        *collector,
                        (
                            "bottom_to_top",
                            ("via.C.ground+1", "pair.outa.sd.access.via"),
                        ),
                        (
                            "bottom_to_top",
                            ("wire.ground+1.C-C+21", "pair.outa.sd.access.via"),
                        ),
                    ],
                    "sky130A": collector,
                }[name]
                self.assertEqual(
                    [(o.direction, o.items) for o in drawn.completed], completed
                )
                box = layout.cell.bbox
                pin, beside = _pin(layout, "outa").rect, _pin(layout, "outb").rect
                self.assertEqual((pin.y1, beside.y1), (box.y1, box.y1))
                # outb's pin runs beside outa's to the edge, a layer's space to
                # its right.
                self.assertLess(max(pin.y0, beside.y0), min(pin.y1, beside.y1))
                self.assertGreaterEqual(beside.x0 - pin.x1, layout.tech.space("m3"))
                self.assertEqual(
                    connectivity.check(layout.cell.shapes, layout.tech), []
                )


class SchematicTest(unittest.TestCase):
    def test_a_ports_edge_needs_an_arrow_there(self) -> None:
        for edge, glyph, how in (
            ("bottom", "↓", "column to the picture's last line"),
            ("left", "←", "track to the picture's leftmost column"),
        ):
            with self.subTest(edge=edge):
                layout, native, expansion = _expanded("gf180mcuD", BOTH, {"ina": edge})
                with self.assertRaisesRegex(
                    PictureError,
                    re.escape(
                        f"the schematic says that a parent joins ina at the {edge} "
                        f"edge, but its pin, wire.A.top-top+3 (L1C19), ends at no {glyph}: draw "
                        f"its pin's {how} and end it with {glyph}"
                    ),
                ):
                    draw(layout, expansion, native)

    def test_an_arrow_needs_no_edge_in_the_schematic(self) -> None:
        layout, drawn = _drawn("gf180mcuD", BOTH)
        self.assertEqual(_pin(layout, "ina").rect.y1, layout.cell.bbox.y1)

    def test_a_port_on_another_wire_of_the_pin_is_moved_onto_it(self) -> None:
        # ina's track changes from m2 to m4 at a via, and its port is on the
        # m4 wire, which ends at that via, not at the arrow.
        moved = SIDES.replace("←━@ina━━━━━━━━━•", "←━━━━━•┅@ina┅┅┅┅•")
        layout, native, expansion = _expanded("gf180mcuD", moved, {"ina": "left"})
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "the schematic says that a parent joins ina at the left edge, but "
                "its pin, wire.L1.C14-A+1 (L1C15), ends at no ←: wire.L1.C8-C14 (L1C8) "
                "does: move the port onto it"
            ),
        ):
            draw(layout, expansion, native)
        # Without the edge, the picture lowers: the m2 wire reaches the left
        # edge, and the port's m4 wire stops at its via.
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout, _ = _drawn(name, moved)
                box = layout.cell.bbox
                edge = [
                    s.rect
                    for s in layout.cell.shapes
                    if s.layer == "m2" and s.net == "ina"
                ]
                self.assertEqual(min(r.x0 for r in edge), box.x0)
                self.assertGreater(_pin(layout, "ina").rect.x0, box.x0)

    def test_a_port_the_picture_doesnt_export_is_left_to_finish(self) -> None:
        picture = BOTH.replace("@outa", "     ")
        layout, _ = _drawn("gf180mcuD", picture, {"outa": "top"})
        self.assertEqual([p for p in layout.cell.pins if p.net == "outa"], [])


class SymmetryTest(unittest.TestCase):
    def test_a_port_is_reported_by_its_wire_or_where_two_share_it_its_cell(
        self,
    ) -> None:
        # A second @ina on ina's column, which inb's lacks: two ports that
        # export one wire are each reported by its cell.
        lines = BOTH.split("\n")
        lines[4] = lines[4][:19] + "@ina" + lines[4][23:]
        twice = "\n".join(lines)
        for picture, found in (
            (BOTH.replace("@inb", "    "), ["port @ina on wire.A.top-top+3 (ina)"]),
            (twice, ["port @ina at A+1.top+2 (ina)"]),
        ):
            with self.subTest(picture=picture):
                symmetry = [mirror_x(ina="inb", outa="outb", A="B")]
                _, _, expansion = _expanded("gf180mcuD", picture, symmetry=symmetry)
                self.assertEqual(
                    [p for p in expansion.asymmetric if p.startswith("port")],
                    [f"{text} has no image" for text in found],
                )

    def test_an_arrows_image_points_to_the_mirrored_edge(self) -> None:
        for symmetry in _symmetries():
            with self.subTest(symmetry.transform):
                _, _, expansion = _expanded("gf180mcuD", BOTH, symmetry=[symmetry])
                self.assertEqual(expansion.asymmetric, ())

    def test_an_arrow_whose_image_isnt_is_asymmetric(self) -> None:
        # outb's column leaves the picture at the bottom without its arrow.
        lines = BOTH.split("\n")
        lines[-2] = lines[-2][:-1] + "║"
        broken = "\n".join(lines)
        for symmetry in _symmetries():
            with self.subTest(symmetry.transform):
                _, _, expansion = _expanded("gf180mcuD", broken, symmetry=[symmetry])
                self.assertEqual(
                    [p for p in expansion.asymmetric if "drawn unlike its image" in p],
                    [p for p in expansion.asymmetric if "edge." in p],
                )
                self.assertTrue(
                    any("drawn unlike its image" in p for p in expansion.asymmetric),
                    expansion.asymmetric,
                )
        # It still draws: the arrow and the free end are no counterparts.
        for name in _PDKS:
            for symmetry in _symmetries():
                with self.subTest(pdk=name, symmetry=symmetry.transform):
                    layout, _ = _drawn(name, broken, symmetry=[symmetry])
                    self.assertEqual(_pin(layout, "outa").rect.y0, layout.cell.bbox.y0)


class NamesTest(unittest.TestCase):
    def test_what_the_pictures_names_name(self) -> None:
        """BOTH's columns are named, and its lines are, or count from one
        above them."""
        _, _, expansion = _expanded("gf180mcuD", BOTH)
        names = {o.name for o in (*expansion.graph.nodes, *expansion.graph.segments)}
        self.assertIn("wire.A.top-top+3", names)
        self.assertIn("edge.B.bottom", names)


class ExplainTest(unittest.TestCase):
    def test_each_arrow_is_noted(self) -> None:
        _, _, expansion = _expanded("gf180mcuD", BOTH)
        text = expansion.explain()
        self.assertIn(
            "L1C19  ↑: wire.A.top-top+3 reaches the cell's top edge, m3", text
        )
        self.assertIn(
            "L10C19  ↓: wire.A.pair+2-bot reaches the cell's bottom edge, m3", text
        )

    def test_a_port_without_an_edge_that_reaches_one_is_noted(self) -> None:
        """A port that the schematic declares no edge for, and whose pin an
        arrow takes to one edge, is noted where its label is; not one with
        an edge, nor one whose pins reach none (supplies_test: nor two)."""
        cases: tuple[tuple[str, dict[str, Edge], dict[str, tuple[str, Edge]]], ...] = (
            (
                BOTH,
                {"ina": "top"},
                {
                    "L2C31": ("@inb", "top"),
                    "L9C20": ("@outa", "bottom"),
                    "L9C30": ("@outb", "bottom"),
                },
            ),
            (
                BOTH,
                {"ina": "top", "inb": "top", "outa": "bottom"},
                {"L9C30": ("@outb", "bottom")},
            ),
            (SIDES, {}, {"L1C10": ("@ina", "left"), "L1C53": ("@inb", "right")}),
            # No pin reaches an edge.
            (_plain(BOTH), {}, {}),
        )
        for i, (picture, edges, found) in enumerate(cases):
            with self.subTest(case=i, edges=edges):
                layout, native, expansion = _expanded("gf180mcuD", picture, edges)
                with explaining(), self.assertRaises(Explained) as caught:
                    draw(layout, expansion, native)
                notes = [
                    (contacts.at(cell), note)
                    for cell, note in caught.exception.expansion.notes
                    if "doesn't declare" in note
                ]
                self.assertEqual(
                    notes,
                    [
                        (
                            at,
                            f"{text}: port {text[1:]}, reaching only the cell's "
                            f"{side} edge, which the schematic doesn't declare: a "
                            f'parent that is to join it there needs edge="{side}"',
                        )
                        for at, (text, side) in found.items()
                    ],
                )

    def test_the_contacts_agree_with_the_arrows_runs(self) -> None:
        """A column to an arrow is in its contact's column; a track to one
        is free in x but for its other end; and the arrows take no contact."""
        for name in _PDKS:
            for label, picture in (
                ("BOTH", BOTH),
                ("SIDES", SIDES),
                ("BESIDE", BESIDE),
            ):
                with self.subTest(pdk=name, picture=label):
                    _, _, expansion = _expanded(name, picture)
                    self.assertEqual(expansion.contradictions(name), ())
                    text = expansion.explain(name)
                    self.assertIn("contradict: none", text)
                    listing = text.split("Contacts")[1].split("Left-to-right")[0]
                    for glyph in glyphs.EDGE_GLYPH.values():
                        self.assertNotIn(glyph, listing)

    def test_a_contradiction_names_an_arrow_as_drawn(self) -> None:
        """A picture's orders name its wires, never an arrow; an order added
        by hand, putting inb's arrow left of ina's, names them as drawn."""
        _, _, expansion = _expanded("gf180mcuD", BOTH)
        order = SpatialOrder("left_to_right", ("edge.B.top", "edge.A.top"))
        graph = replace(expansion.graph, orders=(*expansion.graph.orders, order))
        (found,) = expansion.contradictions("gf180mcuD", graph)
        self.assertIn(
            "ordering the run's ↑ at L1C35 left of the run's ↑ at L1C19, but on "
            "gf180mcuD",
            found,
        )


if __name__ == "__main__":
    unittest.main()
