"""The drawn bank is kept formatted, draws what draw_bank draws, and keeps
its routing through every edit that the edit tools accept, on both PDKs, but
for the edits that change what its symmetry check finds, which it pins; and
the edit tool swaps its output columns.

On GF180MCU the geometry is identical. On SKY130 the two lower outer output
tracks sit 135 nm higher: the picture orders the vss feed below the output
feed that passes over its column, which the authored code leaves to the row
and the accesses' bounds (see proposals/routing_pictures.md). The DRC/LVS
check covers both PDKs.
"""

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
    draw_bank_picture,
    routing,
)
from ic.ledare import parameters
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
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
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> MirrorBankParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/mirror_bank/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), MirrorBankParams)


def geometry(
    cell: Cell,
) -> tuple[Counter[tuple[str, Rect, str]], Counter[tuple[str, str, Rect]]]:
    shapes = Counter((s.layer, s.rect, s.net) for s in cell.shapes)
    pins = Counter((p.net, p.layer, p.rect) for p in cell.pins)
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
EDITS = """
ROUTING
  ROUTING: 96 same, 47 symmetry
    moves and swaps: 13 same, 24 symmetry
    symmetry: insert_columns 26-41 43-57, delete_columns 48-51, insert_lines 13-18 21-26, move_column 41>(19-24 31-38 43 48-52 59 60), swap_columns 29>41 57>67
    tolerated: insert_lines 7: wire.L4C83 left of wire.L7C86
    tolerated: insert_lines 10: wire.L2C74 left of wire.L10C77
    tolerated: insert_lines 11: wire.L10C77 left of wire.L11C80
    tolerated: insert_lines 28: wire.L11C74 left of wire.L28C77
    tolerated: insert_lines 29: wire.L28C77 left of wire.L29C80
    tolerated: swap_columns 74>77: lost wire.L10C74 left of via.L10C80, lost wire.L28C74 left of via.L28C80, row.tap1 left of wire.L28C74, row.tap2 left of wire.L10C74
    tolerated: swap_columns 77>80: lost wire.L11C77 left of wire.L27C83, wire.L10C80 left of via.L10C83, wire.L28C80 left of via.L28C83
"""


class BankPictureTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_draws_what_the_authored_bank_draws(self) -> None:
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        authored = Layout(mirror_bank(p, pdk), pdk)
        draw_bank(p, authored)
        drawn = Layout(mirror_bank(p, pdk), pdk)
        # The picture's orders suffice: draw() completes none.
        self.assertEqual(draw_bank_picture(p, drawn).completed, ())
        self.assertEqual(geometry(drawn.cell), geometry(authored.cell))

    def test_layered_orders_draw_the_bank_on_both_pdks(self) -> None:
        # On SKY130 the solver's presolve once called one of the tie-breaks
        # infeasible, which read as orders contradicting the symmetry (see
        # metric.py). The layered orders need no completion on either PDK.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk.name)
                layout = Layout(mirror_bank(p, pdk), pdk)
                native, _ = place_bank(p, layout)
                expansion = expand(
                    routing(),
                    native,
                    name="bank",
                    symmetry=SYMMETRY,
                    layered_orders=True,
                )
                self.assertTrue(any(o.layers for o in expansion.graph.orders))
                self.assertEqual(draw(layout, expansion, native).completed, ())
                layout.finish()

    def test_only_the_output_crossover_is_asymmetric(self) -> None:
        # Its two feeds (lines 18 and 20) and their ports are drawn as the
        # authored bank draws them, which no declared symmetry maps.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        native, _ = place_bank(p, Layout(mirror_bank(p, pdk), pdk))
        expansion = expand(parse(ROUTING), native, name="bank", symmetry=SYMMETRY)
        self.assertTrue(expansion.asymmetric)
        for problem in expansion.asymmetric:
            self.assertRegex(problem, r"^L(18|20)C")

    def test_the_edit_tool_swaps_the_output_columns(self) -> None:
        # The agent test's column task, done by the edit tool: outc's and
        # outd's columns swap places, and each row's feeds still reach their
        # own net's column, whose port goes along with it.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        native, _ = place_bank(p, Layout(mirror_bank(p, pdk), pdk))
        swapped = parse(swap_columns(ROUTING, "C", "D"))
        self.assertLess(swapped.column("D"), swapped.column("C"))
        graph = expand(swapped, native, name="bank", symmetry=SYMMETRY).graph
        exported = {export.segment: export.net for export in graph.exports}
        segments = {segment.name: segment for segment in graph.segments}

        def at(cell: tuple[int, int]) -> str:
            return f"L{cell[0] + 1}C{cell[1] + 1}"

        for name, net in (("C", "outc"), ("D", "outd")):
            col = swapped.column(name)
            (column,) = [
                r for r in swapped.runs if not r.horizontal and r.first[1] == col
            ]
            self.assertEqual(exported[f"wire.{at(column.first)}"], net)
            feeds = [
                r
                for r in swapped.runs
                if r.horizontal and r.end is not None and r.end[1] == col
            ]
            self.assertEqual(len(feeds), 2)
            for feed in feeds:
                assert feed.end is not None
                segment = segments[f"wire.{at(feed.first)}"]
                self.assertIn(f".{net}.sd.collect.", segment.start)
                self.assertEqual(segment.end, f"via.{at(feed.end)}")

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


if __name__ == "__main__":
    unittest.main()
