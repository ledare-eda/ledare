# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that `parallel_caps`, a parent placing two `cap_leaf` children whose
MIM capacitors its nets join in parallel, deals the exact same mismatch unit
identities from its real Magic-extracted netlist as before layout on each PDK,
and that its matching report passes cleanly with no error.

    parallel_caps_units_test <pdk>|<circuit>|<extracted>|<extraction>|<matching> ...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, external_spice, extraction_pb2
from ledare.layout import places
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.signoff.matching import matching_report_pb2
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
            pdk_name, circuit_loc, extracted_loc, extraction_loc, matching_loc = (
                argument.split("|")
            )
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
                parsed = external_spice.parse(
                    package.top,
                    _runfile(extracted_loc).read_text(),
                    external_spice.vocabulary(pdk),
                )
                # The sizes that the extraction measured of each passive, by
                # its card, its typed result's (`Device.size`).
                extraction = extraction_pb2.Extraction.FromString(
                    _runfile(extraction_loc).read_bytes()
                )
                sizes = {
                    card.name: (card.device.size.width_nm, card.device.size.length_nm)
                    for card in extraction.cards
                    if card.WhichOneof("element") == "device"
                    and card.device.HasField("size")
                }
                dealt = places.units(parsed, package, pdk, (), (), sizes)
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
                    for c in pdk_lib.simulation_of(pdk).mismatch_cells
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
