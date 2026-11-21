"""Straps that are pins drawn to `Layout.finish`, in the test's process as a
tool draws a diagram (`diagram.drawn`), on gf180mcuD and sky130A, on a block
of the test's own (fixtures/strap_pins_drawn.stk): a capacitor's bottom terminal,
on gf180mcuD, whose metal holds a via's pad from the metal above, and a
resistor's, each alone, whose pins are their own metal, and on sky130A, where
the capacitor's bottom terminal holds none, a strap on its own metal to a pin
column; a strap between the
capacitor and the resistor one above the other, and a diode, whose pieces are
pins; and a strap beside a rail, whose piece between two columns is the pin.
`finish` holds every net to one piece and each pin on its net's metal, so the
forms that a strap's pin keeps draw as a block's pins.

Usage: strap_pins_drawn_test.py --stick_declarations=<rlocation>
    --stick_expand=<rlocation> --descriptors=<rlocation>
    --pdk-descriptors=<rlocation> --diagram=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout.layout import Layout
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, out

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
    """A MIM capacitor C1, its top plate on outp and its bottom on cb, a
    resistor R1 from outp to mid on a body of vss, and a diode-connected NMOS
    MD on x: each net a port."""
    netlist = Netlist()
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", cap, a="outp", b="cb")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500), fingers=1)
    netlist.add("MD", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build(
        "strap_pins_drawn",
        [out("outp"), out("cb"), out("mid"), out("x"), ground("vss")],
    )


class StrapPinsDrawnTest(unittest.TestCase):
    def test_straps_that_are_pins_are_the_blocks_pins_through_finish(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name), tempfile.TemporaryDirectory() as temporary:
                work = Path(temporary)
                pdk = pdk_lib.load(name)
                schematic = block(pdk)
                layout = Layout(schematic, pdk)
                parameters = diagram.parameters_of(
                    _file("--descriptors"), PARAMETERS, b""
                )
                variant = diagram.variant_files(
                    schematic, pdk, parameters, work, "fixture"
                )
                programs = diagram.Programs(
                    declarations=_file("--stick_declarations"),
                    expand=_file("--stick_expand"),
                    pdk_descriptors=_file("--pdk-descriptors"),
                )
                stick = diagram.Diagram(
                    _file("--diagram"),
                    _file("--descriptors"),
                    ("gf180mcuD", "sky130A"),
                    "fixture",
                )
                drawn = diagram.drawn(
                    programs, stick, variant, layout, parameters, work
                )
                pinned = {pin.net for pin in drawn.layout.cell.pins}
                self.assertEqual(pinned, {"outp", "cb", "mid", "x", "vss"})


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_declarations",
        "--stick_expand",
        "--descriptors",
        "--pdk-descriptors",
        "--diagram",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.lstrip("-").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
