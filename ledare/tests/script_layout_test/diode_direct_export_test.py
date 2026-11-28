"""Checks that a diode row whose cathode (`g`) and tap rail (`vss`) are
exported directly on the native terminals finishes cleanly through
`script_layout` + `draw_for_tests` on both PDKs (the finish half of
`ledare/layout/rows/diode_rows_test.py`).

Usage: diode_direct_export_test --host=<rlocation> --draw=<rlocation>
    --descriptors=<rlocation> --script=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout.geometry import Rect
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, generator, ground, inout

_PDKS = ("gf180mcuD", "sky130A")
_BLOCK = "//ledare/tests/script_layout_test:diode_direct_export"


class _Files:
    """The test's script and tool runfiles, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    script: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@generator(parameters=NoParameters, ports=[inout("g"), ground("vss")])
def diode_direct_export(_p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An N+ diode 1 um square, D1, from vss, the substrate, to g."""
    diode = pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
    netlist.add("D1", diode, a="vss", c="g")


class DiodeDirectExportTest(unittest.TestCase):
    def test_direct_terminal_exports_finish_on_both_pdks(self) -> None:
        layout = script_layout.ScriptLayout(
            diode_direct_export,
            diagram.Diagram(
                _Files.script,
                _Files.descriptors,
                _PDKS,
                _BLOCK,
                script=True,
            ),
            _Files.host,
            draw_program=_Files.draw,
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawn = layout.draw(NoParameters(), pdk_lib.load(pdk))
                self.assertEqual(
                    [(d.device, d.count) for d in drawn.drawing.devices],
                    [("D1", 1)],
                )
                rows = drawn.lowered_rows
                assert rows is not None
                native_pins = {p.name: p.shape for p in rows.pins}
                cathode = native_pins["guard.D1.c"]
                rail = native_pins["guard.rail"]
                pins = {p.net: p for p in drawn.cell.pins}
                self.assertEqual(sorted(p.net for p in drawn.cell.pins), ["g", "vss"])
                self.assertEqual(
                    (pins["g"].layer, pins["g"].rect),
                    (cathode.layer, Rect.of(cathode.rect)),
                )
                self.assertEqual(
                    (pins["vss"].layer, pins["vss"].rect),
                    (rail.layer, Rect.of(rail.rect)),
                )


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--draw", "--descriptors", "--script"):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    _Files.host = _runfile(args.host)
    _Files.draw = _runfile(args.draw)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.script = _runfile(args.script)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
