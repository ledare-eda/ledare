# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LVS's netlist of a layout whose cells report a dummy, as the layout's
action of its own writes it of the circuit as drawn
(ledare/toolbox/lvs/reference_netlist.rs), against
`reference_netlist.netlist` of the cells
and the circuit that the layout's drawing wrote: the current DAC at five
bits, whose cells report a dummy on each PDK. Ledare's shared chain reports
none, so that a writer that dropped the dummies passed generate_test.py
(commit c72ed83ea)."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, dummies, reference_netlist, turned
from ledare.layout.cell import from_library
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path


class ReferenceNetlistTest(unittest.TestCase):
    def test_lvss_netlist_holds_the_cells_dummies(self) -> None:
        files = runfiles.Create()
        assert files is not None
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):

                def built(suffix: str, pdk_name: str = pdk_name) -> Path:
                    found = files.Rlocation(
                        own_path(
                            f"framework_tests/private/current_dac_bits_{pdk_name}{suffix}"
                        )
                    )
                    assert found is not None
                    return Path(found)

                library = cell_pb2.Library.FromString(
                    built("_cells.binpb").read_bytes()
                )
                by_module = dummies.by_module(from_library(library))
                named = [d.name for devices in by_module.values() for d in devices]
                self.assertTrue(named, "the layout's cells report a dummy")
                spice = built(".spice").read_text()
                package = circuit_pb2.Package.FromString(
                    built("_circuit.binpb").read_bytes()
                )
                self.assertEqual(
                    spice,
                    reference_netlist.netlist(
                        package,
                        by_module,
                        pdk_testing.load(pdk_name).descriptor,
                        turned.by_module(library),
                    ),
                )
                for name in named:
                    self.assertTrue(
                        any(
                            line.startswith(f"X{name} ") for line in spice.splitlines()
                        ),
                        name,
                    )


if __name__ == "__main__":
    unittest.main()
