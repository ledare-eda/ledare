"""Procedural layouts with subcells drawn in the test's process, as a tool
draws them (ledare/layout/procedural/script_layout.py, `ScriptLayout`,
`drawn_with_subcells`), on both PDKs, at the block `drawn`'s schematic and
parameters: the host's plan, each subcell's run and drawing, the deepest
first, then the block's own layout, placing its level 1's cells.

- drawn_cut.stk.star draws the pair of drawn.stk.star apart, as the subcell
  `pair`, which its own layout places mirrored and whose pins it passes
  through: its cell draws, its pins the block's ports, the pair's pins
  standing at their mirror places, M1's gate right of M2's, where the
  block's own script stands it left;
- drawn_nested.stk.star places `pair` one level deeper, in the subcell
  `outer`, which the block places in its turn, its own layout stating the
  same metal over the pair's gates, which a subcell draws: at a
  `subcell_depth` of 2, at a schematic like drawn's whose matched group asks
  for the same metal too (`matched`), it draws the cell's pins where
  drawn_cut's stand and records the same metal, and at 1 the plan refuses
  it, naming the depth that the block needs.

    subcells_test --host=<rlocation> --descriptors=<rlocation>
        --script=<rlocation> ... --parameters=<pdk>=<rlocation> ...
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout.layout import Layout
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import EqualMetalCoverage, Symmetric, minimal_match
from ledare.schematic.schematic import (
    Generator,
    Netlist,
    generator,
    ground,
    inout,
    inp,
)
from ledare.tests.script_layout_test.drawn import drawn
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters

_BLOCK = "//ledare/tests/script_layout_test:drawn"

_PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments."""

    host: Path
    descriptors: Path
    scripts: dict[str, Path]
    parameters: dict[str, Path]


@generator(
    parameters=DrawnParameters,
    ports=[inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")],
)
def matched(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    """drawn's pair, its matched group asking for the same metal over its
    gates too, which a statement of the same metal serves."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="outn", g="inp", s="vss", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="vss", b="vss")
    pair = ("M1", "M2")
    netlist.add_intents(
        Symmetric(pair), *minimal_match(pair), EqualMetalCoverage(members=pair)
    )


def _layout(
    name: str, subcell_depth: int = 1, schematic: Generator[DrawnParameters] = drawn
) -> script_layout.ScriptLayout:
    """The script `name`.stk.star as the procedural layout of `schematic`'s
    block, at the block's `subcell_depth`."""
    return script_layout.ScriptLayout(
        schematic,
        diagram.Diagram(
            _Files.scripts[name],
            _Files.descriptors,
            _PDKS,
            _BLOCK,
            script=True,
        ),
        _Files.host,
        subcell_depth,
    )


def _parameters(pdk: str) -> DrawnParameters:
    """The block's built parameters on `pdk`."""
    return text_format.Parse(_Files.parameters[pdk].read_text(), DrawnParameters())


# A pin as the test compares it: its net, its layer and its rectangle.
type _Pin = tuple[str, str, int, int, int, int]


def _pins(layout: Layout) -> list[_Pin]:
    """The cell's pins, sorted."""
    return sorted(
        (p.net, p.layer, p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1)
        for p in layout.cell.pins
    )


def _x(layout: Layout, net: str) -> int:
    """The centre across of the cell's leftmost pin of `net`."""
    return min(p.rect.cx for p in layout.cell.pins if p.net == net)


class SubcellsTest(unittest.TestCase):
    def test_a_subcell_is_drawn_apart_and_placed_mirrored(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                leaf = _layout("drawn").draw(_parameters(name), pdk)
                cut = _layout("drawn_cut").draw(_parameters(name), pdk)
                self.assertEqual(
                    sorted({p.net for p in cut.cell.pins}),
                    ["inn", "inp", "outn", "outp", "vss"],
                )
                # The block's own script stands M1's gate left of M2's; the
                # mirrored subcell stands it right.
                self.assertLess(_x(leaf, "inp"), _x(leaf, "inn"))
                self.assertGreater(_x(cut, "inp"), _x(cut, "inn"))

    def test_a_subcell_two_levels_deep_is_drawn_where_one_level_deep_stands(
        self,
    ) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                cut = _layout("drawn_cut").draw(_parameters(name), pdk)
                nested = _layout("drawn_nested", 2, matched).drawn(
                    _parameters(name), pdk
                )
                self.assertEqual(_pins(nested.layout), _pins(cut))
                # The block's own layout's same metal of the pair that its
                # subcell draws, in its `Expanded`, which the drawing stated
                # and `finish` held on the cell.
                self.assertEqual(
                    [list(s.members) for s in nested.expanded.graph.same_metals],
                    [["M1", "M2"]],
                )

    def test_a_subcell_deeper_than_the_blocks_depth_is_refused(self) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _layout("drawn_nested").draw(
                _parameters("gf180mcuD"), pdk_lib.load("gf180mcuD")
            )
        self.assertIn(
            "the subcell `pair` is placed by the subcell `outer`, at level 2 of the "
            "block's subcells, but the block's `subcell_depth` is 1",
            str(raised.exception),
        )
        self.assertIn("needs `subcell_depth = 2` on the block", str(raised.exception))


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--descriptors"):
        parser.add_argument(flag, required=True)
    parser.add_argument("--script", action="append", default=[])
    parser.add_argument("--parameters", action="append", default=[])
    args, rest = parser.parse_known_args()
    _Files.host = _runfile(args.host)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.scripts = {
        Path(f).name.removesuffix(".stk.star"): _runfile(f) for f in args.script
    }
    _Files.parameters = {
        pdk: _runfile(path)
        for pdk, _, path in (given.partition("=") for given in args.parameters)
    }
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
