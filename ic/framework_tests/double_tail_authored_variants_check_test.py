"""DRC and LVS of the double tail's authored construction
(`double_tail_authored_layout`, ic/blocks/double_tail) at the size variants
of its own sizes (which its block states: on sky130A one switch finger)
that take the other side of each of its routes that depend on the
parameters (`VARIANTS`), which its own sizes don't reach: the authored
routing API's branches by the sizes, at sizes that no block uses. The
block's own :double_tail_authored_check_test_<pdk> checks the construction
at its own sizes and at the parameter files'.

The layouts are drawn and checked one after the other (tests run with one
worker, LEDARE_WORKERS=1 in .bazelrc).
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
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare import built
from ic.ledare.layout import check, dummies, gds
from ic.ledare.layout.block_golden import CHANGES
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

# The construction's own sizes on the test's PDK, which BUILD passes.
_PARAMETER_FILES = built.parameter_files()

PDK = MAGIC = NETGEN = KLAYOUT = ""

# The smallest set of size variants of the construction's own sizes that
# takes the other side of each choice that those sizes take one side of (a
# variant as block_golden names it: a size field and a change), by PDK.
# Its own sizes land each supply's via on its rail, beside the outer
# strap, approach the latch's gates between them, and join two rows'
# ground straps at one point on the axis.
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
    },
}


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DoubleTailAuthoredVariantsCheckTest(unittest.TestCase):
    def test_variants_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for (field, change), branch in VARIANTS[PDK].items():
            with self.subTest(variant=f"{field} {change}", branch=branch):
                p = _PARAMETER_FILES.read(PDK, DoubleTailParameters)
                CHANGES[change](getattr(p, field), pdk.grid_nm)
                cell = double_tail_authored_layout(p, pdk)
                block = double_tail(p, pdk)
                name = f"{field}_{change}".replace("*", "x").replace("/", "_")
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                spice = directory / "schematic.spice"
                gds.write(cell, Tech(pdk), drawing)
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                drc = check.drc_report(
                    pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
                )
                self.assertEqual(drc.violations, 0, drc)
                lvs = check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:]
    unittest.main()
