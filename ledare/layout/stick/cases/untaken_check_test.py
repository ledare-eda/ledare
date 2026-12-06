# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The untaken contacts' cases on Stick (fixture_goldens.py's `UNTAKEN`,
untaken.py) on a PDK: two NMOS in series of the narrowest fingers that hold
a contact, whose shared region's contact no wire, rail or strap takes, its
sources and drains down and up. The row draws that contact's pad at its
least area within its region, so that each case passes DRC and LVS with no
track for it; and where its region can't hold the area, on a PDK whose m1
asks more, the rows refuse it at the row's line, naming its net and the
ways out.

Usage: untaken_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import dummies, gds, reference_netlist
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import pdk_pb2
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class UntakenCheckTest(unittest.TestCase):
    def test_an_untaken_contacts_pad_holds_its_area_and_passes_drc_and_lvs(
        self,
    ) -> None:
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for case in fixture_goldens.UNTAKEN:
            with self.subTest(case=case.name):
                pdk = case.pdk(PDK)
                block = case.block(PDK)
                cell = case.drawn(PDK).cell
                tech = Tech(pdk)
                # x's pad, its one piece of m1, holds m1's least area.
                pads = [s.rect for s in cell.shapes if s.layer == "m1" and s.net == "x"]
                self.assertEqual(len(pads), 1, pads)
                self.assertGreaterEqual(pads[0].area, tech.area("m1"), pads)
                directory = root / case.name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, tech, drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                spice = directory / "schematic.spice"
                spice.write_text(
                    reference_netlist.netlist(
                        block.package, dummies.by_module(cell), pdk
                    )
                )
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_a_pad_whose_region_holds_no_area_is_refused_at_its_row(self) -> None:
        # m1's least area raised to 0.2 um^2, more than x's region of
        # diffusion holds at these fingers on either PDK (0.52 by 0.36 um on
        # gf180mcuD, 0.39 by 0.42 um on sky130A).
        (case, _) = fixture_goldens.UNTAKEN
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(case.pdk(PDK).descriptor)
        for layer in descriptor.layout.layers:
            if layer.name == "m1":
                layer.min_area_nm2 = 200_000
        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            case.layout().drawn(case.on(PDK), pdks.Pdk(descriptor))
        area = {"gf180mcuD": "0.0884", "sky130A": "0.0754"}[PDK]
        self.assertIn(
            'untaken_series.stk:16: row("MNA MNB", sd="down", name="nmos"): its contact '
            f"on x, which no wire, rail or strap takes, has m1 of {area} um^2 over it, "
            "under m1's least area, 0.2 um^2, and its region of diffusion holds no more "
            "within the space of the row's other m1: give it room, with wider fingers, "
            'or take it by a wire of its own, `track(wire("x", contacts(nmos, "x")))`',
            str(refused.exception),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
