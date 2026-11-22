"""A column that passes a net through its cell, drawn to `Layout.finish` in the
test's process as a tool draws a diagram (`diagram.drawn`), on gf180mcuD and
sky130A, on a block of the test's own (fixtures/pass_through_drawn.stk): a
column of `thru` from the top edge to the bottom, its pin, which nothing joins,
as a subcell passes a strap through (stick_format.md), beside a diode-connected
NMOS. The column's metal reaches no terminal, and the lowering takes its net
from its export (decisions/routing.md, "The lowering takes the net of a graph's
component from its terminals, or, where it has none, from its exports").
`finish` holds every net to one piece and each pin on its net's metal, so the
pass-through draws as the block's pin from edge to edge.

The same column with no pin (fixtures/pass_through_unpinned.stk) is floating
metal, which names no net, and the front end refuses it at its place
(decisions/routing.md, "Everything in a stick diagram is written out").

Usage: pass_through_drawn_test.py --stick_declarations=<rlocation>
    --stick_expand=<rlocation> --descriptors=<rlocation>
    --pdk-descriptors=<rlocation> --pinned=<rlocation> --unpinned=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inp, out

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}


def _file(flag: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return Path(path)


def block(pdk: pdk_lib.Pdk) -> Block:
    """A diode-connected NMOS MD, its drain and gate on x and its source on
    vss, and thru, a port that no device has (`no_connect`), as a net
    that a cell passes through is: each net a port."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500), fingers=1)
    netlist.add("MD", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build(
        "pass_through_drawn", [out("x"), inp("thru", no_connect=True), ground("vss")]
    )


def drawn(flag: str, name: str) -> diagram.Drawn:
    """The block drawn on `name` from the diagram that `flag` names, and
    finished."""
    pdk = pdk_lib.load(name)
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


class PassThroughDrawnTest(unittest.TestCase):
    def test_a_column_that_nothing_joins_is_its_exports_pin_through_finish(
        self,
    ) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                cell = drawn("--pinned", name).layout.cell
                self.assertEqual({pin.net for pin in cell.pins}, {"x", "thru", "vss"})
                # The pass-through's pin runs from the cell's top edge to its
                # bottom, and is all of the column's metal, on the pin's layer
                # alone: G13's strips beside it, on gf180mcuD, widen the metal
                # past the pin (`relaxed_strip`).
                (pin,) = [p for p in cell.pins if p.net == "thru"]
                box = cell.bbox
                self.assertEqual((pin.rect.y0, pin.rect.y1), (box.y0, box.y1))
                metal = [s for s in cell.shapes if s.net == "thru"]
                self.assertTrue(metal)
                self.assertEqual({s.layer for s in metal}, {pin.layer})
                own = [s for s in metal if not s.relaxed_strip]
                self.assertTrue(own)
                self.assertTrue(all(pin.rect.contains(s.rect) for s in own), own)

    def test_a_column_that_nothing_joins_or_pins_is_refused(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with (
                self.subTest(pdk=name),
                self.assertRaisesRegex(
                    LayoutError,
                    r"`thru` joins nothing: no wire, rail or strap lists it, "
                    r"and it has no pin, so it is floating metal",
                ),
            ):
                drawn("--unpinned", name)


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_declarations",
        "--stick_expand",
        "--descriptors",
        "--pdk-descriptors",
        "--pinned",
        "--unpinned",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.lstrip("-").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
