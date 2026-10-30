"""DRC, LVS and the parasitic-symmetry check for the alternative to the
StrongARM's default layout, on its PDK's parameters: the picture whose
outputs cross on four tracks (strongarm_four_tracks_layout.py), or the
layout that `--layout=module:function` names.

The layout is drawn, checked and extracted once, LVS and the extraction one
after the other (tests run with one worker, LEDARE_WORKERS=1 in .bazelrc).
The symmetry check is the one that the default layout's
:strongarm_<pdk>_symmetry_report and :strongarm_<pdk>_symmetry run
(`check symmetry-report` in ic/ledare/layout/check.py and `reading symmetry`
in ic/ledare/layout/reading.py), on this layout's extraction: the action's
measurement, then the test's judgement by what the block's target lists
for the check, which its BUILD file gives as `--known` and `--unchecked`:
the opt-out of the drops. That action also reads the simulations of its
calibration (`--simulation-manifest` and `--simulation-results`), which
measure the operating point that a spec names for its groups' drops; the
StrongARM's spec names none, so without them the check is the same, and
if it named one, the check would measure it itself
(`operating_point.measure`).
"""

from __future__ import annotations

import importlib
import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_layout import (
    strongarm_four_tracks_layout,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.layout import (
    check,
    drc_check,
    dummies,
    extracted,
    gds,
    lvs_check,
    reading,
    verification_pb2,
)
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""
LAYOUT: LayoutGenerator[StrongArmParameters] = strongarm_four_tracks_layout
LISTED: list[str] = []


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class StrongArmAlternativeCheckTest(unittest.TestCase):
    directory: Path
    drc: verification_pb2.DrcReport
    lvs: verification_pb2.LvsReport
    netlist: Path | None
    circuit: Path
    params: Path
    requirements: Path

    @classmethod
    def setUpClass(cls) -> None:
        pdk = pdks.load(PDK)
        cls.params = strongarm_parameters.parameters_file(PDK)
        cls.requirements = strongarm_parameters.requirements_file(PDK)
        p = strongarm_parameters.parameters(PDK)
        cell = LAYOUT(p, pdk)
        block = strongarm(p, pdk)
        cls.directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        drawing = cls.directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        cls.circuit = cls.directory / "circuit.binpb"
        cls.circuit.write_bytes(block.package.SerializeToString(deterministic=True))
        cls.drc = drc_check.drc_report(
            pdk, drawing, cls.directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
        )
        try:
            post = lvs_check.extract_verified(
                runfile(MAGIC),
                runfile(NETGEN),
                pdk,
                drawing,
                block,
                cls.directory,
                dummies.by_module(cell),
            )
        except extracted.UnverifiedError as error:
            cls.lvs, cls.netlist = error.lvs, None
        else:
            cls.lvs, cls.netlist = post.lvs, post.netlist

    def test_passes_drc(self) -> None:
        self.assertEqual(self.drc.violations, 0, self.drc)

    def test_passes_lvs(self) -> None:
        self.assertTrue(self.lvs.netlists_match and self.lvs.properties_match, self.lvs)

    def test_mirror_images_have_the_same_parasitics(self) -> None:
        # The schematic's ParasiticSymmetry, but for the outputs' capacitances
        # to the supplies, which it excludes, and the matched groups'
        # parasitic rules, judged by what LISTED lists: the drops' opt-out.
        self.assertIsNotNone(self.netlist, "no extraction: the layout fails LVS")
        assert self.netlist is not None
        # The action measures, without what the block lists; the test reads
        # its report and judges it by LISTED.
        report = self.directory / "symmetry_report.binarypb"
        status = check.main(
            [
                "symmetry-report",
                f"--extracted={self.netlist}",
                f"--circuit={self.circuit}",
                f"--pdk={PDK}",
                "--generator=ic.blocks.strongarm.strongarm:strongarm",
                "--spec=ic.blocks.strongarm.strongarm_spec:StrongArmSpec",
                f"--parameters-file={self.params}",
                f"--requirements-file={self.requirements}",
                f"--report={report}",
            ]
        )
        self.assertEqual(status, 0)
        status = reading.main(["symmetry", f"--report={report}", *LISTED])
        self.assertEqual(status, 0, "see symmetry_report.textproto")


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    LISTED = [
        arg for arg in sys.argv[5:] if arg.startswith(("--known=", "--unchecked="))
    ]
    for arg in sys.argv[5:]:
        if arg.startswith("--layout="):
            module, _, function = arg.removeprefix("--layout=").partition(":")
            LAYOUT = getattr(importlib.import_module(module), function)
    del sys.argv[1:]
    unittest.main()
