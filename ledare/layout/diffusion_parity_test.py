"""The diffusions' figures in Rust held to extraction.py's `_diffusions` on
fixtures that gdstk draws, each a way that a transistor's diffusion lies:
a gate along each axis, cuts on both sides and on one, cuts past the
channel's width, a series stack, a gate that bends, a gate with no cut, a
cut as far as the next gate, and a tap butted to the diffusion."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

import gdstk

from ledare.layout import diffusion_parity, extraction
from ledare.pdk import pdk as pdk_lib

# A rectangle in nm, x0, y0, x1, y1.
Box = tuple[int, int, int, int]


def _layers(pdk: str) -> dict[str, tuple[int, int]]:
    return extraction._diffusion_layers(pdk_lib.load(pdk))


def _library(
    pdk: str, shapes: dict[str, list[Box]]
) -> tuple[gdstk.Library, gdstk.Cell]:
    """A library of one cell of `shapes`, rectangles in nm by their layers'
    names in `_diffusion_layers`, and the cell."""
    layers = _layers(pdk)
    library = gdstk.Library("fixture", unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    for name, boxes in shapes.items():
        layer, datatype = layers[name]
        for x0, y0, x1, y1 in boxes:
            cell.add(
                gdstk.rectangle(
                    (x0 / 1000, y0 / 1000),
                    (x1 / 1000, y1 / 1000),
                    layer=layer,
                    datatype=datatype,
                )
            )
    return library, cell


def _cuts(x0: int, x1: int, ys: list[int]) -> list[Box]:
    return [(x0, y, x1, y + 220) for y in ys]


class FiguresTest(unittest.TestCase):
    def _compare(
        self,
        pdk: str,
        shapes: dict[str, list[Box]],
        points: list[tuple[str, int, int]],
        polygons: Callable[[gdstk.Cell], None] = lambda _: None,
    ) -> None:
        library, cell = _library(pdk, shapes)
        polygons(cell)
        with tempfile.TemporaryDirectory() as work:
            gds = Path(work) / "fixture.gds"
            library.write_gds(str(gds))
            self.assertEqual(diffusion_parity.compare(gds, points, pdk), [])

    def test_a_gate_upright_with_cuts_on_both_sides(self) -> None:
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, 0, 3000, 2000)],
                "poly": [(1400, -300, 1600, 2300)],
                "contact": _cuts(400, 620, [200, 900, 1600]) + _cuts(2300, 2520, [500]),
            },
            [("X0", 1400, 0)],
        )

    def test_a_gate_along_x_with_cuts_on_one_side(self) -> None:
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, 0, 2000, 3000)],
                "poly": [(-300, 1400, 2300, 1600)],
                "contact": [(300, 400, 520, 620), (1200, 300, 1420, 520)],
            },
            [("X0", 0, 1400)],
        )

    def test_cuts_past_the_channels_width(self) -> None:
        # The diffusion wider on the left than the channel, its cuts beyond
        # the channel's ends.
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, -1000, 1400, 3000), (1400, 0, 3000, 2000)],
                "poly": [(1400, -1200, 1600, 3200)],
                "contact": _cuts(400, 620, [-800, 900, 2600])
                + _cuts(2200, 2420, [900]),
            },
            [("X0", 1400, 0)],
        )

    def test_a_series_stack(self) -> None:
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, 0, 5000, 2000)],
                "poly": [(1400, -300, 1600, 2300), (2600, -300, 2800, 2300)],
                "contact": _cuts(400, 620, [900]) + _cuts(4000, 4220, [400, 1300]),
            },
            [("X0", 1400, 0), ("X1", 2600, 0)],
        )

    def test_a_gate_that_bends_and_one_with_no_cut(self) -> None:
        def bend(cell: gdstk.Cell) -> None:
            layer, datatype = _layers("gf180mcuD")["poly"]
            cell.add(
                gdstk.Polygon(
                    [
                        (1.4, -0.3),
                        (1.6, -0.3),
                        (1.6, 1.0),
                        (2.4, 1.0),
                        (2.4, 2.3),
                        (2.2, 2.3),
                        (2.2, 1.2),
                        (1.4, 1.2),
                    ],
                    layer=layer,
                    datatype=datatype,
                )
            )

        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, 0, 4000, 2000), (0, 3000, 2000, 4000)],
                "poly": [(800, 2700, 1000, 4300)],
                "contact": _cuts(300, 520, [500]),
            },
            [("X0", 1400, 0), ("X1", 800, 3000)],
            bend,
        )

    def test_a_gate_that_ends_inside_the_diffusion(self) -> None:
        # Diffusion beside its left, its right and its top: no one length
        # and width.
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, 0, 3000, 2000)],
                "poly": [(1400, -300, 1600, 1500)],
                "contact": _cuts(400, 620, [900]) + _cuts(2300, 2520, [900]),
            },
            [("X0", 1400, 0)],
        )

    def test_a_cut_past_the_width_capped_by_the_stretchs_other_side(self) -> None:
        # Within the width a cut near the gate at its top; past the width's
        # bottom end a cut far from it, whose distance the top's potential
        # caps.
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, -1200, 1400, 2000), (1400, 0, 3000, 2000)],
                "poly": [(1400, -1400, 1600, 2300)],
                "contact": [(0, -1000, 220, -780), (1100, 1600, 1320, 1820)]
                + _cuts(2300, 2520, [900]),
            },
            [("X0", 1400, 0)],
        )

    def test_a_cut_past_the_width_nearer_than_those_within(self) -> None:
        # The wide-contact reading reads the cuts within the width alone.
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, -1200, 1400, 2000), (1400, 0, 3000, 2000)],
                "poly": [(1400, -1400, 1600, 2300)],
                "contact": [(1100, -1000, 1320, -780), (100, 900, 320, 1120)]
                + _cuts(2300, 2520, [900]),
            },
            [("X0", 1400, 0)],
        )

    def test_a_side_of_two_pieces_of_diffusion(self) -> None:
        # The gate's low side borders two regions apart, of other depths.
        self._compare(
            "gf180mcuD",
            {
                "diff": [
                    (300, 0, 1000, 800),
                    (0, 1200, 1000, 2000),
                    (1000, 0, 3000, 2000),
                ],
                "poly": [(1000, -300, 1200, 2300)],
                "contact": [(500, 200, 720, 420), (200, 1500, 420, 1720)]
                + _cuts(2200, 2420, [900]),
            },
            [("X0", 1000, 0)],
        )

    def test_a_gate_beside_the_piece_but_past_the_width(self) -> None:
        # The piece right of the gate runs up past its width, where another
        # gate crosses it: that gate doesn't bound the first's.
        self._compare(
            "gf180mcuD",
            {
                "diff": [(0, 0, 3000, 2000), (1600, 2000, 3000, 4000)],
                "poly": [(1400, -300, 1600, 2300), (1500, 3000, 3100, 3200)],
                "contact": _cuts(400, 620, [900]) + _cuts(2200, 2420, [900, 2400]),
            },
            [("X0", 1400, 0), ("X1", 1600, 3000)],
        )

    def test_a_cut_on_a_branch_at_the_next_gates_distance(self) -> None:
        # The first gate's drain branches in two; the next gate crosses the
        # lower branch, and a cut on the upper one starts at that gate's
        # distance, 1,200 nm: a cut as far as the next gate still counts.
        self._compare(
            "gf180mcuD",
            {
                "diff": [
                    (0, 0, 2500, 3600),
                    (2500, 0, 5000, 1400),
                    (2500, 2200, 4300, 3600),
                ],
                "poly": [(1400, -300, 1600, 3900), (2800, -300, 3000, 1700)],
                "contact": [
                    (500, 800, 720, 1020),
                    (2800, 2600, 3020, 2820),
                    (4000, 500, 4220, 720),
                ],
            },
            [("X0", 1400, 0), ("X1", 2800, 0)],
        )

    def test_a_tap_butted_to_the_diffusion(self) -> None:
        self._compare(
            "sky130A",
            {
                "diff": [(0, 0, 3000, 2000)],
                "tap": [(3000, 0, 3600, 2000)],
                "poly": [(1400, -300, 1600, 2300)],
                "contact": _cuts(400, 620, [900]) + _cuts(2300, 2520, [900]),
            },
            [("X0", 1400, 0)],
        )


if __name__ == "__main__":
    unittest.main()
