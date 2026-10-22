"""The drawn OTA is kept formatted and draws exactly what draw_ota draws."""

import textwrap
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_picture import ROUTING, SYMMETRY, draw_ota_picture
from ic.blocks.ota.ota_routing_layout import draw_ota, place_ota
from ic.ledare import parameters
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import PictureError, expand, mirror_x, parse
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> OtaParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/ota/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), OtaParams)


def geometry(
    cell: Cell,
) -> tuple[Counter[tuple[str, Rect, str]], Counter[tuple[str, str, Rect]]]:
    shapes = Counter((s.layer, s.rect, s.net) for s in cell.shapes)
    pins = Counter((p.net, p.layer, p.rect) for p in cell.pins)
    return shapes, pins


def without_stub(net: str) -> str:
    """ROUTING without the input stub of ``net``: its gate label, riser,
    via, run and port."""
    lines = ROUTING.split("\n")
    i = next(i for i, line in enumerate(lines) if f"{net}.g" in line)
    start = lines[i].index(f"{net}.g")
    col = next(c for c in range(start, start + 5) if lines[i + 1][c] == "│")
    at = lines[i + 2].index(f"@{net}")
    first, last = (at, col) if at < col else (col, at + len(net))
    for line, (a, b) in (
        (i, (start, start + 4)),
        (i + 1, (col, col)),
        (i + 2, (first, last)),
    ):
        lines[line] = lines[line][:a] + " " * (b - a + 1) + lines[line][b + 1 :]
    return "\n".join(lines)


class OtaPictureTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_draws_what_the_authored_ota_draws(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                authored = Layout(ota(p, pdk), pdk)
                draw_ota(p, authored)
                drawn = Layout(ota(p, pdk), pdk)
                # The picture's orders suffice: draw() completes none.
                self.assertEqual(draw_ota_picture(drawn).completed, ())
                self.assertEqual(geometry(drawn.cell), geometry(authored.cell))

    def asymmetric(self, picture: str) -> tuple[str, ...]:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(ota(params(pdk.name), pdk), pdk)
        expansion = expand(
            parse(picture), place_ota(layout), name="ota", symmetry=[SYMMETRY]
        )
        return expansion.asymmetric

    def test_only_the_diode_and_the_output_port_are_asymmetric(self) -> None:
        self.assertEqual(
            self.asymmetric(ROUTING),
            (
                "L6C28 pair.x.sd.collect.via2 is drawn unlike its image "
                "pair.out.sd.collect.via0",
                "L6C39 load.x.gate.access.via (x) is its own image, "
                "but x pairs with out",
                "L5C51 port @out (out) has no image",
            ),
        )

    def test_a_stub_on_either_side_alone_is_asymmetric(self) -> None:
        for net, kept in (("inp", "inn"), ("inn", "inp")):
            with self.subTest(removed=net):
                problems = self.asymmetric(without_stub(net))
                self.assertIn(f"{kept}.gate.access.via has no image", str(problems))

    def test_about_names_contacts_by_row_and_label(self) -> None:
        pdk = pdks.load("gf180mcuD")
        native = place_ota(Layout(ota(params(pdk.name), pdk), pdk))
        stated = mirror_x(x="out", inp="inn", X="O", about=("pair.x.sd", "pair.out.sd"))
        expand(parse(ROUTING), native, name="ota", symmetry=[stated])
        with self.assertRaisesRegex(PictureError, "no drawn bundle pair.y.sd"):
            stated = mirror_x(
                x="out", inp="inn", X="O", about=("pair.y.sd", "pair.out.sd")
            )
            expand(parse(ROUTING), native, name="ota", symmetry=[stated])
        for about in (("pair.x", "pair.out"), ("x.sd", "out.sd")):
            with (
                self.subTest(about),
                self.assertRaisesRegex(PictureError, "isn't row.net.sd or row.net.g"),
            ):
                stated = mirror_x(x="out", inp="inn", X="O", about=about)
                expand(parse(ROUTING), native, name="ota", symmetry=[stated])


if __name__ == "__main__":
    unittest.main()
