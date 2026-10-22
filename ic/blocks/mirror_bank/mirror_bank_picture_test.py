"""The drawn bank is kept formatted and draws what draw_bank draws.

On GF180MCU the geometry is identical. On SKY130 the two lower outer output
tracks sit 135 nm higher: the picture orders the vss feed below the output
feed that passes over its column, which the authored code leaves to the row
and the accesses' bounds (see proposals/routing_pictures.md). The DRC/LVS
check covers both PDKs.
"""

import textwrap
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import draw_bank, place_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.blocks.mirror_bank.mirror_bank_picture import (
    ROUTING,
    SYMMETRY,
    draw_bank_picture,
)
from ic.ledare import parameters
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import expand, parse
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


if __name__ == "__main__":
    unittest.main()
