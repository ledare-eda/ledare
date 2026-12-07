# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that `parallel_caps`, a parent placing two `cap_leaf` children whose
MIM capacitors its nets join in parallel, deals the exact same mismatch unit
identities from its real Magic-extracted netlist as before layout on each PDK,
and that its matching report passes cleanly with no error.

    parallel_caps_units_test <pdk>|<circuit>|<cells>|<extraction>|<lvs>|<matching> ...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.signoff.lvs import lvs_report_pb2
from ledare.signoff.matching import matching_report_pb2
from ledare.spec.dut import program
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import netlister_testing

_PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class ParallelCapsUnitsTest(unittest.TestCase):
    def test_extracted_parallel_children_deal_same_units_and_pass_matching(
        self,
    ) -> None:
        seen: list[str] = []
        for argument in sys.argv[1:]:
            (
                pdk_name,
                circuit_loc,
                cells_loc,
                extraction_loc,
                lvs_loc,
                matching_loc,
            ) = argument.split("|")
            seen.append(pdk_name)
            with self.subTest(pdk=pdk_name):
                pdk = pdk_testing.load(pdk_name)
                package = circuit_pb2.Package.FromString(
                    _runfile(circuit_loc).read_bytes()
                )
                schematic = Block(package)
                bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
                bench.add(
                    "DUT",
                    schematic,
                    top="top",
                    b0="gnd",
                    b1="gnd",
                    vss="gnd",
                )
                before = {
                    unit
                    for draw in netlister_testing.dealt(
                        bench.build("units", [ground("gnd")]).package, pdk
                    )
                    for unit in draw
                }
                extraction = extraction_pb2.Extraction.FromString(
                    _runfile(extraction_loc).read_bytes()
                )
                lvs = lvs_report_pb2.LvsReport.FromString(
                    _runfile(lvs_loc).read_bytes()
                )
                built = program.block_under_test(
                    label="//ledare/tests/parallel_passives_test:parallel_caps",
                    parameters=NoParameters(),
                    requirements=NoRequirements(),
                    pdk=pdk,
                    schematic=package,
                    extraction=extraction,
                    lvs=lvs,
                    cells=_runfile(cells_loc),
                    area=False,
                    coupling=False,
                    cases=False,
                )
                dealt = built.dut.annotated[0].units.units
                self.assertEqual(len(dealt), 4)
                self.assertEqual(len({u.instance for u in dealt}), 4)
                self.assertEqual(
                    {(u.device, u.index) for u in dealt},
                    {
                        ("X1/C0", 0),
                        ("X1/C1", 0),
                        ("X2/C0", 0),
                        ("X2/C1", 0),
                    },
                )
                parameters = {
                    c.cell: [
                        *c.parameters,
                        *([c.added.parameter] if c.HasField("added") else []),
                    ]
                    for c in simulation_lib.simulation_of(pdk).mismatch_cells
                }
                after = {
                    f"DUT/{u.device}#{u.index}:{param}"
                    for u in dealt
                    for param in parameters[u.cell]
                }
                self.assertGreater(len(before), 0)
                self.assertEqual(before, after)

                report = matching_report_pb2.MatchingReport.FromString(
                    _runfile(matching_loc).read_bytes()
                )
                self.assertEqual(report.error, "")
                self.assertEqual(list(report.unknown), [])
                self.assertEqual(list(report.untested), [])
        self.assertEqual(sorted(seen), sorted(_PDKS))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
