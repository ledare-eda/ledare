"""DRC, LVS and the parasitic-symmetry check of the DAC and the comparator
composed (dac_comparator_layout.py), on one PDK; that the comparator's inputs
meet the arrays' top plates by abutment; and that the arrays are mirror
images about its axis.

The parameters are :dac_comparator_<pdk>_parameters: the capacitor array's
own and the StrongARM's, so that the cells placed here are the ones that
the blocks' own tests check. The layout is
drawn, checked and extracted once, LVS and the extraction one after the
other. The symmetry check is the one that a block's
:<block>_<pdk>_symmetry runs (`check symmetry` in
ic/ledare/layout/check.py), on this layout's extraction: the composed
module declares no matched groups of its own, so it needs no operating
point.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.dac_comparator.dac_comparator import dac_comparator
from ic.blocks.dac_comparator.dac_comparator_layout import dac_comparator_layout
from ic.blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParameters
from ic.ledare import built
from ic.ledare.layout import check, dummies, extracted, gds, verification_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

# The composed parameters on the test's PDK, which BUILD passes.
_PARAMETER_FILES = built.parameter_files()

PDK = MAGIC = NETGEN = KLAYOUT = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DacComparatorCheckTest(unittest.TestCase):
    directory: Path
    cell: Cell
    drc: verification_pb2.DrcReport
    lvs: verification_pb2.LvsReport
    netlist: Path | None
    circuit: Path

    @classmethod
    def setUpClass(cls) -> None:
        pdk = pdks.load(PDK)
        p = _PARAMETER_FILES.read(PDK, DacComparatorParameters)
        cls.cell = dac_comparator_layout(p, pdk)
        block = dac_comparator(p, pdk)
        cls.directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        (cls.directory / "parameters.textproto").write_text(
            text_format.MessageToString(p)
        )
        drawing = cls.directory / "layout.gds"
        gds.write(cls.cell, Tech(pdk), drawing)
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
                dummies.by_module(cls.cell),
            )
        except extracted.UnverifiedError as error:
            cls.lvs, cls.netlist = error.lvs, None
        else:
            cls.lvs, cls.netlist = post.lvs, post.netlist

    def test_the_inputs_meet_the_top_plates_by_abutment(self) -> None:
        # Each input's pin ends at the comparator's bottom edge, where the
        # array's top plate's column ends, under it.
        placed = {i.name: i for i in self.cell.instances}
        for array, port in (("XP", "inp"), ("XN", "inn")):
            with self.subTest(port=port):
                pin = placed["XC"].pin(port)
                top = placed[array].pin("top")
                self.assertEqual(pin.layer, top.layer)
                self.assertEqual(pin.rect.y0, top.rect.y1)
                self.assertEqual(pin.rect.x0 + pin.rect.x1, top.rect.x0 + top.rect.x1)
                self.assertEqual(top.rect.y1, placed[array].bbox.y1)
                self.assertEqual(pin.rect.y0, placed["XC"].bbox.y0)

    def test_the_arrays_are_mirror_images_about_the_comparators_axis(self) -> None:
        # The symmetry check compares the nets' capacitances, which an
        # array moved a little along the seam leaves alike: what makes the
        # halves mirror images is checked here, from the placement.
        placed = {i.name: i for i in self.cell.instances}
        self.assertEqual(placed["XC"].transform.x, 0)
        left, right = placed["XP"], placed["XN"]
        self.assertIs(left.cell, right.cell)
        self.assertEqual((left.transform.rotation, left.transform.mirror), (180, True))
        self.assertEqual((right.transform.rotation, right.transform.mirror), (0, False))
        self.assertEqual(
            (left.bbox.x0, left.bbox.x1, left.bbox.y0, left.bbox.y1),
            (-right.bbox.x1, -right.bbox.x0, right.bbox.y0, right.bbox.y1),
        )

    def test_passes_drc(self) -> None:
        self.assertEqual(self.drc.violations, 0, self.drc)

    def test_passes_lvs(self) -> None:
        self.assertTrue(self.lvs.netlists_match and self.lvs.properties_match, self.lvs)

    def test_mirror_images_have_the_same_parasitics(self) -> None:
        # The composed module's ParasiticSymmetry: each half's nets, the
        # arrays' and the comparator's own, against the other's.
        self.assertIsNotNone(self.netlist, "no extraction: the layout fails LVS")
        assert self.netlist is not None
        status = check.main(
            [
                "symmetry",
                f"--extracted={self.netlist}",
                f"--circuit={self.circuit}",
                f"--pdk={PDK}",
            ]
        )
        self.assertEqual(status, 0, "see symmetry_report.textproto")


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:]
    unittest.main()
