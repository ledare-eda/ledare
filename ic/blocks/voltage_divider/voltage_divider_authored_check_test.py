"""DRC and LVS of the divider's authored construction
(`voltage_divider_authored_layout`, in voltage_divider_authored_layout.py),
which the block keeps beside its pictures, at the sizes that its targets
declare: the parameter files' odd chain and `voltage_divider_units2_2`'s
even one, which turns the first unit over, the two sides of its one choice
that depends on the parameters. It reads them from their parameters
libraries, `:voltage_divider_parameters` and
`:voltage_divider_units2_2_parameters`.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.voltage_divider import (
    voltage_divider_parameters,
    voltage_divider_units2_2_parameters,
)
from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_authored_layout import (
    voltage_divider_authored_layout,
)
from ic.ledare.layout import drc_check, dummies, gds, lvs_check
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""

# The targets whose parameters the test draws, from their parameters
# libraries.
_TARGETS = {
    "voltage_divider": voltage_divider_parameters.parameters,
    "voltage_divider_units2_2": voltage_divider_units2_2_parameters.parameters,
}


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DividerAuthoredCheckTest(unittest.TestCase):
    def test_passes_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for target, parameters in _TARGETS.items():
            with self.subTest(target=target):
                p = parameters(PDK)
                block = voltage_divider(p, pdk)
                cell = voltage_divider_authored_layout(p, pdk)
                directory = root / target
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                spice = directory / "schematic.spice"
                gds.write(cell, Tech(pdk), drawing)
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                drc = drc_check.drc_report(
                    pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
                )
                self.assertEqual(drc.violations, 0, drc)
                lvs = lvs_check.lvs_report(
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
