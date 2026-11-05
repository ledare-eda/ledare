"""Tests that GF180MCU's own LVS deck, KLayout's, extracts a MIM capacitor
that Ledare draws as drawn: at its top plate's area and perimeter where the
plate carries MIM_L_MK, and no capacitor where it doesn't, as its deck
takes FuseTop for a MIM only where it meets CAP_MK and MIM_L_MK (MIMTM.12;
mimcap_derivations.lvs). The deck compares a MIM by its area and
perimeter alone, from which its width and length follow, though not which
is which. Ledare's own LVS is Magic's and netgen's (lvs_check.py), whose
extraction reads no MIM_L_MK. The deck runs with no host tool on its
PATH but the bash that strmrun's launcher starts.

Usage: foundry_lvs_test.py <strmrun rlocation> <PDK_ROOT rlocation>
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ic.ledare import units
from ic.ledare.layout import gds
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist, inout

STRMRUN = ""
PDK_ROOT = ""

# The deck's options for gf180mcuD: five metals, the 11 kA top metal, MIM
# option B at 2 fF/um^2 (the descriptor's `mim` class).
_OPTIONS = {
    "metal_level": "5LM",
    "metal_top": "11K",
    "mim_option": "B",
    "mim_cap": "2",
    "run_mode": "flat",
}


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


class FoundryLvsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.tech = Tech(self.pdk)
        self.strmrun = _runfile(STRMRUN)
        self.root = _runfile(PDK_ROOT).parent
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())
        # The deck runs with bash alone on its PATH, for strmrun's launcher:
        # the pinned deck's logger ran `pmap | tail`, which
        # tools/pdk/gf180mcu_klayout_lvs.patch replaces by KLayout's own
        # figure, so that no host tool decides whether it runs.
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        bash = shutil.which("bash")
        assert bash is not None
        (Path(temporary.name) / "bash").symlink_to(bash)
        self.path = temporary.name
        for tool in ("pmap", "tail"):
            self.assertIsNone(shutil.which(tool, path=self.path), tool)

    def _cell(self, width_um: float, length_um: float) -> Cell:
        """A capacitor from top to bottom, its terminals the ports' pins."""
        capacitor = self.pdk.capacitor_class("mim").capacitor(
            w=units.um(width_um), l=units.um(length_um)
        )
        netlist = Netlist()
        netlist.add("C", capacitor, a="top", b="bottom")
        block = netlist.build("capacitor", [inout("top"), inout("bottom")])
        layout = Layout(block, self.pdk)
        c = layout.capacitor("C").orient(180, mirror=True)
        for terminal, net in (("a", "top"), ("b", "bottom")):
            shape = c.terminal("C", terminal)
            layout.pin(net, shape.layer, shape.rect)
        return layout.finish()

    def _lvs(
        self, name: str, cell: Cell, width_um: float, length_um: float, drop: str = ""
    ) -> tuple[bool, str]:
        """Runs the deck on `cell`, without its shapes on layer `drop` if
        given, against a schematic of one capacitor `width_um` by
        `length_um`, as the PDK's own CDL writes one. Returns whether the
        netlists match, and the extracted netlist."""
        directory = self.outputs / name
        directory.mkdir(parents=True)
        layout = directory / f"{name}.gds"
        library = gds.library(cell, self.tech)
        if drop:
            pair = self.tech.layer(drop).gds
            for each in library.cells:
                if isinstance(each, gdstk.Cell):
                    each.filter([(pair.layer, pair.datatype)])
        library.write_gds(str(layout), timestamp=gds.TIMESTAMP)
        schematic = directory / f"{name}.cdl"
        schematic.write_text(
            f".SUBCKT {cell.name} top bottom\n"
            f"C0 top bottom {self.pdk.descriptor.capacitor_classes[0].cell} "
            f"M=1 l={length_um}u w={width_um}u\n"
            ".ENDS\n"
        )
        extracted = directory / f"{name}.cir"
        deck = self.root / "gf180mcuD/libs.tech/klayout/tech/lvs/gf180mcu.lvs"
        options = {
            "input": layout,
            "topcell": cell.name,
            "schematic": schematic,
            "report": directory / f"{name}.lvsdb",
            "target_netlist": extracted,
            **_OPTIONS,
        }
        command = [str(self.strmrun), str(deck)]
        for key, value in options.items():
            command += ["-v", f"{key}={value}"]
        run = subprocess.run(
            command,
            cwd=directory,
            env={
                **os.environ,
                "PATH": self.path,
                "HOME": str(directory),
                "TZ": "UTC",
            },
            capture_output=True,
            text=True,
            timeout=600,
        )
        (directory / "lvs.log").write_text(run.stdout + run.stderr)
        self.assertEqual(run.returncode, 0, run.stdout[-2000:] + run.stderr[-2000:])
        matched = "Congratulations! Netlists match." in run.stdout
        if not matched:
            self.assertIn("Netlists don't match", run.stdout, run.stdout[-2000:])
        return matched, extracted.read_text()

    def _capacitors(self, netlist: str) -> list[tuple[float, float]]:
        """The area (um^2) and perimeter (um) of each MIM in `netlist`,
        which KLayout writes in metres with SI suffixes, after the model
        ("C$1 bottom top 1.6e-13 cap_mim_2f0fF A=80P P=36U")."""
        cell = self.pdk.descriptor.capacitor_classes[0].cell
        scale = {"P": 1e-12, "U": 1e-6, "": 1.0}
        found = []
        for line in netlist.splitlines():
            fields = line.split()
            if fields and fields[0].startswith("C") and cell in fields:
                values = {}
                for field in fields[fields.index(cell) + 1 :]:
                    match = re.fullmatch(r"(\w+)=([-\d.e]+)([PU]?)", field, re.I)
                    if match:
                        key, number, suffix = match.groups()
                        values[key.upper()] = float(number) * scale[suffix.upper()]
                found.append(
                    (round(values["A"] * 1e12, 6), round(values["P"] * 1e6, 6))
                )
        return found

    def test_the_marker_makes_the_plate_a_capacitor(self) -> None:
        """With MIM_L_MK the deck extracts the plate at 10 x 8 um, 80 um^2
        with a perimeter of 36 um, and the netlists match; without it,
        none, and they don't."""
        width, length = 10, 8
        cell = self._cell(width, length)
        marker = self.tech.rules.capacitors[0].length_marker.layer
        self.assertTrue(any(s.layer == marker for s in cell.shapes))
        matched, netlist = self._lvs("marked", cell, width, length)
        self.assertEqual(self._capacitors(netlist), [(80.0, 36.0)])
        self.assertTrue(matched)
        matched, netlist = self._lvs("unmarked", cell, width, length, marker)
        self.assertEqual(self._capacitors(netlist), [])
        self.assertFalse(matched)


if __name__ == "__main__":
    STRMRUN, PDK_ROOT = sys.argv[1:3]
    del sys.argv[1:3]
    unittest.main()
