# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The U-shaped diffusion's fixtures (fixture_files.py): cells drawn with the
rows on both PDKs, and rectangles drawn by hand.

- `rows_u_up`, `rows_u_down`: NMOS switches M1 and M2 of one finger 1 um
  wide, and MD1 between them, a dummy switch half as wide, a "~" on each
  side, above the taps of vss, turned up or down, unrouted: a U, shallow,
  its floor MD1's diffusion.
- `rows_step`: the same with one "~", a step between two widths.
- Rectangles of COMP drawn by hand in a cell named `hand`, whose circuit has
  no device: `hand_u`, a U of three rectangles on a net, its walls 600 and
  200 nm deep; `hand_ring`, the same closed into a ring; `hand_letter`, an
  L; `hand_hole`, a ring of taps, its hole 1 um square, with a notch on the
  outside of its top; `hand_one` and `hand_two`, one U on a net, and two;
  `hand_order`, three Us on nets drawn z, a and aa.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture


def _block(pdk: pdk_lib.Pdk) -> Block:
    """NMOS switches of one finger 1 um wide, M1 from a to y and M2 from y
    to b, and MD1 between them, a dummy switch on y half as wide."""
    core = pdk.device_class("core")
    netlist = Netlist()
    switch = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("M1", switch, d="y", g="g1", s="a", b="vss")
    netlist.add(
        "MD1", core.nmos(w=500, l=core.min_length_nm), d="y", g="gd", s="y", b="vss"
    )
    netlist.add("M2", switch, d="y", g="g2", s="b", b="vss")
    ports = [inout(n) for n in ("a", "b", "y", "g1", "g2", "gd")]
    return netlist.build("u_check", [*ports, ground("vss")])


def _rows(names: str, up: bool) -> fixture_files.Case:
    """The row `names` above the taps of vss, turned `up` or the other way,
    unrouted, as the sign-off checks read a cell: placed from a diagram of
    rows alone."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _block(pdk)
        sd = "up" if up else "down"
        placed = placed_rows.rows(
            block,
            "u_shaped.stk",
            pdk,
            placed_rows.frame_of(
                f'row := row("{names}", sd = "{sd}")', 'vss := rail("vss")'
            ),
        )
        placed.cell.freeze()
        return Fixture(placed.cell.library(pdk.name), block.package, pdk)

    return case


def _hand(shapes: list[Shape]) -> fixture_files.Case:
    """`shapes` in a cell named `hand`, whose circuit has no device."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        cell = Cell("hand")
        cell.shapes = list(shapes)
        cell.freeze()
        package = circuit_pb2.Package(top="hand")
        package.modules.add(name="hand").netlist.SetInParent()
        return Fixture(cell.library(pdk.name), package, pdk)

    return case


U = [
    Shape("diff", Rect(0, 0, 3000, 1000), "n"),
    Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
    Shape("tap", Rect(2000, 1000, 3000, 1600), "m"),
]
ONE = [
    Shape("diff", Rect(0, 0, 3000, 1000), "n"),
    Shape("diff", Rect(0, 1000, 1000, 1200), "n"),
    Shape("diff", Rect(2000, 1000, 3000, 1200), "n"),
]
HOLE = [
    Shape("tap", Rect(0, 0, 4000, 1000), "n"),
    Shape("tap", Rect(0, 1000, 1000, 2000), "n"),
    Shape("tap", Rect(2000, 1000, 4000, 2000), "n"),
    Shape("tap", Rect(0, 2000, 4000, 2800), "n"),
    Shape("tap", Rect(0, 2800, 1500, 3000), "n"),
    Shape("tap", Rect(2500, 2800, 4000, 3000), "n"),
]

CASES: dict[str, fixture_files.Case] = {
    "rows_u_up": _rows("M1 ~ MD1 ~ M2", up=True),
    "rows_u_down": _rows("M1 ~ MD1 ~ M2", up=False),
    "rows_step": _rows("M1 ~ MD1 M2", up=True),
    "hand_u": _hand(U),
    "hand_ring": _hand([*U, Shape("diff", Rect(0, 1200, 3000, 2000), "n")]),
    "hand_letter": _hand([U[0], Shape("diff", Rect(0, 1000, 1000, 1500), "n")]),
    "hand_hole": _hand(HOLE),
    "hand_one": _hand(ONE),
    "hand_two": _hand(
        [*ONE, *(Shape(s.layer, s.rect.moved(5000, 0), s.net) for s in ONE)]
    ),
    "hand_order": _hand(
        [
            Shape(s.layer, s.rect.moved(5000 * k, 0), net)
            for k, net in enumerate(("z", "a", "aa"))
            for s in ONE
        ]
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
