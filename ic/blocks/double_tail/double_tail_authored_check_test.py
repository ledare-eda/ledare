"""DRC, LVS and the parasitic-symmetry check of the double tail's authored
construction (`double_tail_authored_layout`, in
double_tail_authored_layout.py), which the block keeps beside its pictures,
at its own sizes, which its BUILD file gives (on sky130A the switches in
one finger, where the parameter file has two); and DRC and LVS at the
block's parameters where they differ. It reads both from their parameters
libraries, `:double_tail_authored_parameters` and `:double_tail_parameters`,
and the block's requirements, which the symmetry check's spec reads, from
the block's. DRC and LVS of the size variants that take the other
side of each of its routes that depend on the parameters, which its own
sizes don't reach, are Ledare's tests:
//ic/framework_tests:double_tail_authored_variants_check_test_<pdk>.

The layout is drawn, checked and extracted once, LVS and the extraction one
after the other (tests run with one worker, LEDARE_WORKERS=1 in .bazelrc).
The symmetry check is the one that the block's
:double_tail_<pdk>_symmetry_report and :double_tail_<pdk>_symmetry run on
the pictures' layout (`check symmetry-report` in ic/ledare/layout/check.py
and `reading symmetry` in ic/ledare/layout/reading.py), on this layout's
extraction: the action's measurement, then the test's judgement by the
block's opt-out of the drops, which its BUILD file gives as `--unchecked`,
as the block's target lists it: the double tail's spec refuses DC states,
so the drops have nothing to read, and the check needs no simulation.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail import (
    double_tail_authored_parameters,
    double_tail_parameters,
)
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import (
    double_tail_authored_layout,
)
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
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Block

PDK = MAGIC = NETGEN = KLAYOUT = ""
LISTED: list[str] = []


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DoubleTailAuthoredCheckTest(unittest.TestCase):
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
        cls.params = double_tail_authored_parameters.parameters_file(PDK)
        cls.requirements = double_tail_parameters.requirements_file(PDK)
        p = double_tail_authored_parameters.parameters(PDK)
        cell = double_tail_authored_layout(p, pdk)
        block = double_tail(p, pdk)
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

    def test_the_blocks_parameters_pass_drc_and_lvs(self) -> None:
        # Where they differ from its own sizes: on sky130A, the switches'
        # two fingers rather than one, at which its symmetry check would
        # fail (BUILD.bazel).
        pdk = pdks.load(PDK)
        own = double_tail_authored_parameters.parameters(PDK)
        p = double_tail_parameters.parameters(PDK)
        if p == own:
            return
        cell = double_tail_authored_layout(p, pdk)
        self.verify(double_tail(p, pdk), cell, self.directory / "parameters")

    def verify(self, block: Block, cell: Cell, directory: Path) -> None:
        pdk = pdks.load(PDK)
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        spice = directory / "schematic.spice"
        gds.write(cell, Tech(pdk), drawing)
        spice.write_text(
            dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
        )
        drc = drc_check.drc_report(
            pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
        )
        self.assertEqual(drc.violations, 0, drc)
        lvs = lvs_check.lvs_report(
            runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, directory / "lvs"
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_mirror_images_have_the_same_parasitics(self) -> None:
        # The schematic's ParasiticSymmetry, and the matched groups'
        # parasitic rules, judged by what LISTED lists: the drops'
        # opt-out.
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
                "--generator=ic.blocks.double_tail.double_tail:double_tail",
                "--spec=ic.blocks.double_tail.double_tail_spec:DoubleTailSpec",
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
    del sys.argv[1:]
    unittest.main()
