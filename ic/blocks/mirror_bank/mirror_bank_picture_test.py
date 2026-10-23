"""The drawn bank is kept formatted, draws draw_bank's pins and nets within
its box, and keeps its routing through every edit that the edit tools accept,
on both PDKs, but for the edits that change what its symmetry check finds,
which it pins; and the edit tool swaps its output columns.

It doesn't draw exactly what draw_bank draws. Its orders separate items only
on the layers where they face, so on GF180MCU its box is 0.7 % smaller, and
on SKY130 the two lower outer output tracks sit 135 nm higher: the picture
orders the vss feed below the output feed that passes over its column, which
the authored code leaves to the row and the accesses' bounds (see
proposals/routing_pictures.md). The DRC/LVS check covers both PDKs.
"""

import re
import textwrap
import unittest
from collections import Counter
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank import mirror_bank_picture
from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import draw_bank, place_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.blocks.mirror_bank.mirror_bank_picture import (
    ROUTING,
    SYMMETRY,
    TECHNIQUES,
    draw_bank_picture,
    routing,
)
from ic.ledare import parameters
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.editing import swap_columns
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> MirrorBankParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/mirror_bank/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), MirrorBankParams)


def nets(cell: Cell) -> tuple[set[tuple[str, str]], Counter[tuple[str, str]]]:
    """The layers each net is drawn on, and the pins by net and layer."""
    shapes = {(s.layer, s.net) for s in cell.shapes}
    pins = Counter((p.net, p.layer) for p in cell.pins)
    return shapes, pins


# How many edits the tools accept on the picture, and what they do. The
# symmetry check finds otherwise after these:
# - a line inserted in the crossing between r3 and r2 (lines 13 to 26), but
#   beside its middle line, 19: mirror_y's axis moves half a line, and vias
#   under the half turns lose their images;
# - a column inserted between W and X, or Y and Z: it moves one column of a
#   named pair and not the other, so the half turns can't place their centre;
# - a column inserted or deleted between X and Y, right of the ibias
#   accesses at column 41: the half turns' axis moves half a column off
#   them, and the second loses their pair, which mirror_y still matches, so
#   the report stays the same.
# A line inserted above r4 or beside tap2 or tap1 adds an order between two
# columns that then face each other, which the orders before imply only
# where a column stands at its ends.
# Moves and swaps of columns: column 41, the ibias accesses' vias, moved
# off the half turns' axis loses their pair, as a column inserted there does;
# the swaps of W (29) with 41 and of Z (57) with 67 move one column of a
# named pair and not the other. The swaps of S with I and of I with T trade
# orders between those columns, the tap rows and V, which the orders before
# and after imply only where a column stands at its ends.
# The swap of I (74) with V (77) changes the routing, as the picture says it
# would: the rows face the other column of the two, on every layer, and the
# one that moved away follows from them only through the two columns' order
# on m3, which keeps their pads on other layers unordered against the rows.
# It loses 8 orders between the rows and that column, and gains 12 with the
# other.
EDITS = """
ROUTING
  ROUTING: 96 same, 47 symmetry
    moves and swaps: 12 same, 24 symmetry, 1 changed
    symmetry: insert_columns 26-41 43-57, delete_columns 48-51, insert_lines 13-18 21-26, move_column 41>(19-24 31-38 43 48-52 59 60), swap_columns 29>41 57>67
    changed: swap_columns 74>77 (orders lost 8, gained 12)
    tolerated: insert_lines 7: wire.V.r5-r4 left of wire.C.r5+3-r1+2
    tolerated: insert_lines 10: wire.S.tap3-tap2 left of wire.I.r4+2-tap2+1
    tolerated: insert_lines 11: wire.I.r4+2-tap2+2 left of wire.T.tap2-tap1
    tolerated: insert_lines 28: wire.S.tap2-tap1 left of wire.I.r2+5-tap1+1
    tolerated: insert_lines 29: wire.I.r2+5-tap1+2 left of wire.T.tap1-tap0
    tolerated: swap_columns 77>80: lost wire.T.tap2-tap1 left of wire.V.r2+4-tap1, wire.I.r2+5-tap1+1 left of via.V.tap1, wire.I.r4+2-tap2+1 left of via.V.tap2
"""


class BankPictureTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_draws_the_authored_banks_pins_and_nets_within_its_box(self) -> None:
        # Not the authored geometry: the picture's orders separate items only
        # on the layers where they face, which the authored code's don't.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk.name)
                authored = Layout(mirror_bank(p, pdk), pdk)
                draw_bank(p, authored)
                drawn = Layout(mirror_bank(p, pdk), pdk)
                # draw() completes orders on m2 alone: in r1 and r5, the
                # output's collector, on the row's edge, below the ground's,
                # over the row, each of its vias and its bus against the
                # other's, which the row, on its own layers, no longer keeps
                # a spacing apart (the authored bank orders their spines).
                completed = draw_bank_picture(p, drawn).completed
                self.assertEqual({o.layers for o in completed}, {("m2",)})
                for row, out in (("r1", "outc"), ("r5", "outd")):
                    self.assertIn(
                        (f"{row}.{out}.sd.collect.bus0", f"{row}.vss.sd.collect.bus0"),
                        [o.items for o in completed],
                    )
                self.assertEqual(
                    len(completed), {"gf180mcuD": 17, "sky130A": 15}[pdk_name]
                )
                self.assertEqual(nets(drawn.cell), nets(authored.cell))
                self.assertTrue(authored.cell.bbox.contains(drawn.cell.bbox))
                # It checks the picture's shield in the drawn cell too.
                drawn.finish()

    def test_states_its_shield_which_a_swap_of_its_columns_breaks(self) -> None:
        # expand checks the shield against the picture: S and T flank I.
        # The edit tool's swap of S and I keeps the routing, but puts ibias's
        # column outermost, with no vss column on its left.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        native, _ = place_bank(p, Layout(mirror_bank(p, pdk), pdk))

        def expanded(text: str) -> Expansion:
            return expand(
                parse(text),
                native,
                name="bank",
                symmetry=SYMMETRY,
                techniques=TECHNIQUES,
            )

        self.assertEqual(
            [str(verdict) for verdict in expanded(ROUTING).techniques],
            [
                'shield("ibias", by="vss"): holds: ibias\'s column at L2–36C77 '
                "flanked along each line by vss's metal of its layer, nearest on "
                "both sides, landing on vss's rails or being its port, with no other "
                "net's column over it or between them on a neighbouring layer"
            ],
        )
        with self.assertRaisesRegex(
            PictureError,
            "^"
            + re.escape(
                'shield("ibias", by="vss"): ibias\'s column at L2C74 has no vss '
                "column on its left (ibias's column at L2–36C74 flanked along "
            ),
        ):
            expanded(swap_columns(ROUTING, "S", "I"))

    def test_finish_checks_the_shield_in_the_drawn_cell(self) -> None:
        # Metal of outc between I and T, drawn after the picture.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        drawn = Layout(mirror_bank(p, pdk), pdk)
        draw_bank_picture(p, drawn)
        ibias = [
            s.rect for s in drawn.cell.shapes if s.layer == "m3" and s.net == "ibias"
        ]
        column = max(ibias, key=lambda r: r.height)
        shields = [
            s.rect
            for s in drawn.cell.shapes
            if s.layer == "m3" and s.net == "vss" and s.rect.x0 >= column.x1
        ]
        right = min(shields, key=lambda r: r.x0)
        grid = drawn.tech.grid
        between = Rect(column.x1 + grid, column.y0, right.x0 - grid, column.y1)
        drawn.cell.add("m3", between, "outc")
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f'shield("ibias", by="vss"): ibias\'s m3 column at x = '
                f"{column.cx / 1000:g} um has outc's m3 nearest on its right"
            ),
        ):
            drawn.finish()

    def test_only_the_output_crossover_is_asymmetric(self) -> None:
        # Its two feeds (lines 18 and 20, r3+6 and r3+8), their vias and
        # their ports are drawn as the authored bank draws them, which no
        # declared symmetry maps.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        native, _ = place_bank(p, Layout(mirror_bank(p, pdk), pdk))
        expansion = expand(parse(ROUTING), native, name="bank", symmetry=SYMMETRY)
        self.assertTrue(expansion.asymmetric)
        for problem in expansion.asymmetric:
            self.assertRegex(
                problem, r"^(via\.[A-Z]\.|port @out[ab] on wire\.)r3\+[68]\b"
            )

    def test_the_edit_tool_swaps_the_output_columns(self) -> None:
        # The agent test's column task, done by the edit tool: outc's and
        # outd's columns swap places, and each row's feeds still reach their
        # own net's column, whose port goes along with it.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        native, _ = place_bank(p, Layout(mirror_bank(p, pdk), pdk))
        swapped = parse(swap_columns(ROUTING, "C", "D"))
        self.assertLess(swapped.column("D"), swapped.column("C"))
        expansion = expand(swapped, native, name="bank", symmetry=SYMMETRY)
        exported = {export.segment: export.net for export in expansion.graph.exports}
        segments = {segment.name: segment for segment in expansion.graph.segments}
        # Each column keeps its name, as its header name goes along with it.
        for name, net, column in (
            ("C", "outc", "wire.C.r5+3-r1+2"),
            ("D", "outd", "wire.D.r5+1-r1+4"),
        ):
            self.assertEqual(exported[column], net)
            col = swapped.column(name)
            feeds = [
                r
                for r in swapped.runs
                if r.horizontal and r.end is not None and r.end[1] == col
            ]
            self.assertEqual(len(feeds), 2)
            for feed in feeds:
                assert feed.end is not None
                segment = segments[expansion.wires[feed.index]]
                self.assertIn(f".{net}.sd.collect.", segment.start)
                self.assertEqual(segment.end, expansion.points[feed.end])

    def test_accepted_edits_keep_the_routing(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        p = params(pdk.name)
        native, _ = place_bank(p, Layout(mirror_bank(p, pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="bank", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            mirror_bank_picture,
            [(Composition(("ROUTING",)), routing())],
            expanded,
            symmetry=SYMMETRY,
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graphs of the bank's picture and of its
        # authored layout the same whatever their objects are called
        # (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(mirror_bank(p, pdk), pdk)
                return layout, place_bank(p, layout)[0]

            layout, native = placed()
            expansion = expand(routing(), native, name="bank", symmetry=SYMMETRY)
            picture = drawn(layout, expansion, native)
            authored = draw_bank(p, Layout(mirror_bank(p, pdk), pdk)).routing.graph()
            for name, graph in (("picture", picture), ("authored", authored)):
                with self.subTest(pdk=pdk_name, layout=name):
                    first, renamed = fingerprints(placed, graph)
                    self.assertEqual(renamed, first)

    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns and lines relabelled so that their names
        # sort the other way round draw the same layout
        # (ic/ledare/layout/routing/renaming.py).
        names = relabelling(ROUTING)
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def draws(texts: Sequence[str], symmetry: Sequence[Symmetry]) -> str:
                layout = Layout(mirror_bank(p, pdk), pdk)
                native = place_bank(p, layout)[0]
                (text,) = texts
                expansion = expand(parse(text), native, name="bank", symmetry=symmetry)
                draw(layout, expansion, native)
                return layout.cell.fingerprint()

            with self.subTest(pdk=pdk_name):
                first, relabelled = relabelled_fingerprints(
                    draws, [ROUTING], SYMMETRY, names
                )
                self.assertEqual(relabelled, first)


if __name__ == "__main__":
    unittest.main()
