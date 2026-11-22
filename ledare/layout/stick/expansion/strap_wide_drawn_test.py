"""A strap at the wide metal's width and one just under it, drawn to
`Layout.finish` in the test's process as a tool draws a diagram
(`diagram.drawn`), on sky130A, whose wide metal (HugeM) is at least 3 um wide
and long, from 3.000 um inclusive (decisions/routing.md, the wide metal's
space): a ground strap on m2 from a row's tap rail's end out to a column
beyond it, under a wire of another net on m2, on the track above the rail,
which runs on over the strap to a column of its own and which the solve
pulls down to it. At 3000 nm the strap is wide metal, and the lowering holds
the wire's metal at least the wide space from it, 280 nm; at 2990 nm it
isn't, and the wire's metal stands at least m2's least space from it,
140 nm, the wide one 140 nm further. Each finishes,
its routed metal no narrower than its layer's least width and no nearer
another net's than the layout draws them (`connectivity`).

Usage: strap_wide_drawn_test.py --stick_declarations=<rlocation>
    --stick_expand=<rlocation> --descriptors=<rlocation>
    --pdk-descriptors=<rlocation> --wide=<rlocation> --narrower=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout import connectivity
from ledare.layout.layout import Layout
from ledare.layout.routing.lowered import Routed
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"
PDK = "sky130A"

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}


def _file(flag: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return Path(path)


def block(pdk: pdk_lib.Pdk) -> Block:
    """Two diode-connected NMOS M1 and M2, their drains and gates on x and
    their sources on vss, the port."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500))
    netlist.add("M1", nmos, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build("strap_wide_drawn", [ground("vss")])


def drawn(flag: str) -> diagram.Drawn:
    """The block drawn on sky130A from the diagram that `flag` names, and
    finished."""
    pdk = pdk_lib.load(PDK)
    schematic = block(pdk)
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        layout = Layout(schematic, pdk)
        parameters = diagram.parameters_of(_file("--descriptors"), PARAMETERS, b"")
        variant = diagram.variant_files(schematic, pdk, parameters, work, "fixture")
        programs = diagram.Programs(
            declarations=_file("--stick_declarations"),
            expand=_file("--stick_expand"),
            pdk_descriptors=_file("--pdk-descriptors"),
        )
        stick = diagram.Diagram(
            _file(flag), _file("--descriptors"), ("gf180mcuD", "sky130A"), "fixture"
        )
        return diagram.drawn(programs, stick, variant, layout, parameters, work)


class StrapWideDrawnTest(unittest.TestCase):
    def sound(self, routed: Routed) -> None:
        """`routed`'s metal no narrower than its layer's least width and no
        nearer another net's than the layout draws two nets' metal apart."""
        everything = (*routed.snapshot.shapes, *routed.shapes)
        tech = routed.snapshot.tech
        problems = [
            *connectivity.narrow(routed.shapes, everything, tech),
            *connectivity.unspaced(
                routed.shapes, everything, tech, lambda a, b, layer: False
            ),
        ]
        self.assertEqual([p.message for p in problems], [])

    def gap(self, found: diagram.Drawn) -> tuple[int, int]:
        """The strap's width across on m2, and the gap from its top edge up
        to x's metal on m2 above it, its wire's and its vias' pads."""
        shapes = found.lowered.shapes
        strap = [
            s.rect for o, s in shapes if o.startswith("strap.vss.") and s.layer == "m2"
        ]
        wire = [s.rect for o, s in shapes if o.startswith("t.x/") and s.layer == "m2"]
        self.assertTrue(strap and wire, sorted({o for o, _ in shapes}))
        top = max(r.y1 for r in strap)
        across = max(r.y1 - r.y0 for r in strap)
        return across, min(r.y0 for r in wire) - top

    def test_a_wide_strap_keeps_the_wide_space_and_one_under_it_the_least(
        self,
    ) -> None:
        # x's metal above each strap, the pads of its wire's vias, which the
        # solve pulls down to it, stands no nearer than the PDK's space for
        # the strap's width, 280 nm from the wide strap and 140 nm from the
        # other, and the wide strap 140 nm further, the wide space's excess
        # over the least: the lowering holds the wide space where the strap
        # is wide metal, and the least where it is a grid step under. Each
        # gap stands a grid step or two over its rule, as the vias' pads and
        # the strap stand on their points' grid, alike for both.
        tech = Tech(pdk_lib.load(PDK))
        least, wide = tech.space("m2"), tech.wide_space("m2", 3000)
        self.assertEqual((least, wide, tech.wide_space("m2", 2990)), (140, 280, 0))
        gaps: dict[int, int] = {}
        for flag, width, rule in (("--wide", 3000, wide), ("--narrower", 2990, least)):
            with self.subTest(width=width):
                found = drawn(flag)
                self.sound(found.lowered.routed)
                across, gap = self.gap(found)
                self.assertEqual(across, width)
                self.assertGreaterEqual(gap, rule)
                gaps[width] = gap
        self.assertEqual(gaps[3000] - gaps[2990], wide - least, gaps)


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_declarations",
        "--stick_expand",
        "--descriptors",
        "--pdk-descriptors",
        "--wide",
        "--narrower",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.lstrip("-").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
