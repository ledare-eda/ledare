"""DRC, LVS and the parasitic-symmetry check of the double tail's authored
construction (`double_tail_authored_layout`, in
double_tail_authored_layout.py), which the block keeps beside its pictures,
at its own sizes, which its BUILD file gives (on sky130A the switches in
one finger, where the parameter file has two); and DRC and LVS of the size
variants that take the other side of each of its routes that depend on the
parameters, which its own sizes don't reach, and of the parameter file's
sizes where they differ (`VARIANTS`).

The layout is drawn, checked and extracted once, LVS and the extraction one
after the other (tests run with one worker, LEDARE_WORKERS=1 in .bazelrc).
The symmetry check is the one that the block's :double_tail_<pdk>_symmetry
runs on the pictures' layout (`check symmetry` in ic/ledare/layout/check.py),
on this layout's extraction, with the drops that its BUILD file gives as
`--known`: the double tail's spec names no operating point, so the check
needs no simulation.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import (
    double_tail_authored_layout,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare import parameters
from ic.ledare.layout import check, dummies, extracted, gds, verification_pb2
from ic.ledare.layout.block_golden import CHANGES
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Block

PDK = PARAMS = MAGIC = NETGEN = KLAYOUT = ""
KNOWN: list[str] = []

# The smallest set of the golden's size variants, of the construction's own
# sizes, that takes the other side of each choice that those sizes take one
# side of (a variant as block_golden names it: a size field and a change),
# by PDK; and on sky130A the parameter file's sizes. Its own sizes land
# each supply's via on its rail, beside the outer strap, approach the
# latch's gates between them, and join two rows' ground straps at one point
# on the axis.
VARIANTS = {
    "gf180mcuD": {
        # The rail has no room beyond the PMOS row's outer strap: an m1
        # extension to a landing beyond it, beside which the lowering fills
        # a notch; and the feedback's branches from the axis side.
        ("latch_p", "fingers*2"): "m1 rail extension, axis-side feedback",
        # The extension with the feedback's branches between the gates.
        ("tail2", "fingers*2"): "m1 rail extension",
        # Three pairs of the two stages' ground straps meet the rail at one
        # x, two of them off the axis.
        ("tail1", "multiplier*2"): "ground joints off the axis",
    },
    "sky130A": {
        # The feedback's branches from the axis side, the supplies' vias on
        # their rails.
        ("latch_p", "length*2"): "axis-side feedback",
        # A width that the pictures can't draw: an m1 rail extension.
        ("tail2", "width*3/2"): "m1 rail extension",
        # The parameter file's switches, two fingers rather than its own
        # one, at which its symmetry check would fail (BUILD.bazel).
        ("switches", "fingers*2"): "the parameter file's sizes",
    },
}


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

    @classmethod
    def setUpClass(cls) -> None:
        pdk = pdks.load(PDK)
        cls.params = runfile(PARAMS)
        p = parameters.parse(cls.params.read_text(), DoubleTailParams)
        cell = double_tail_authored_layout(p, pdk)
        block = double_tail(p, pdk)
        cls.directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        drawing = cls.directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        cls.circuit = cls.directory / "circuit.binpb"
        cls.circuit.write_bytes(block.package.SerializeToString(deterministic=True))
        cls.drc = check.drc_report(
            pdk, drawing, cls.directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
        )
        try:
            post = check.extract_verified(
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

    def test_variants_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        for (field, change), branch in VARIANTS[PDK].items():
            with self.subTest(variant=f"{field} {change}", branch=branch):
                p = parameters.parse(self.params.read_text(), DoubleTailParams)
                CHANGES[change](getattr(p, field), pdk.grid_nm)
                cell = double_tail_authored_layout(p, pdk)
                name = f"{field}_{change}".replace("*", "x").replace("/", "_")
                self.verify(double_tail(p, pdk), cell, self.directory / name)

    def verify(self, block: Block, cell: Cell, directory: Path) -> None:
        pdk = pdks.load(PDK)
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        spice = directory / "schematic.spice"
        gds.write(cell, Tech(pdk), drawing)
        spice.write_text(
            dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
        )
        drc = check.drc_report(
            pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
        )
        self.assertEqual(drc.violations, 0, drc)
        lvs = check.lvs_report(
            runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, directory / "lvs"
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_mirror_images_have_the_same_parasitics(self) -> None:
        # The schematic's ParasiticSymmetry, and the matched groups'
        # parasitic rules but for those that KNOWN lists.
        self.assertIsNotNone(self.netlist, "no extraction: the layout fails LVS")
        assert self.netlist is not None
        status = check.main(
            [
                "symmetry",
                f"--extracted={self.netlist}",
                f"--circuit={self.circuit}",
                f"--pdk={PDK}",
                "--generator=ic.blocks.double_tail.double_tail:double_tail",
                "--spec=ic.blocks.double_tail.double_tail_spec:DoubleTailSpec",
                f"--params={self.params}",
                *KNOWN,
            ]
        )
        self.assertEqual(status, 0, "see symmetry_report.textproto")


if __name__ == "__main__":
    PDK, PARAMS, MAGIC, NETGEN, KLAYOUT = sys.argv[1:6]
    KNOWN = [arg for arg in sys.argv[6:] if arg.startswith("--known=")]
    del sys.argv[1:]
    unittest.main()
