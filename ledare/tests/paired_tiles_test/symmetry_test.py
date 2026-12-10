# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The symmetric pair C1 and C2 drawn in two tiles about the block's axis
(docs/proposals/done/parallel_passives.md, step 3b), `paired` with the tiles in
a column of the block's own layout and `paired_through` with them in a
subcell that the block places, declares `parasitic_symmetry()` and passes
symmetry on gf180mcuD: its report compares bn's and bp's capacitances to
top and to vss and C1's and C2's terminal resistances, and finds no
mismatch and nothing unmirrored, in six comparisons, as of a mirrored row
of two units of each (capacitor_units_test's `pair_double`). So do the two
drawn from stick diagrams, whose subcells hold the rows of units
(`diagram_paired`, `diagram_paired_through`; proposals/done/frame_fill.md, step
6), on both PDKs.

    symmetry_test --circuit=<fixture>_<pdk>|<rlocation>
        --symmetry=<fixture>_<pdk>|<rlocation> ...
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.signoff.symmetry import symmetry_report_pb2

ARGUMENTS = argparse.Namespace()


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class SymmetryTest(unittest.TestCase):
    def test_each_drawing_compares_the_pair_and_passes(self) -> None:
        self.assertEqual(
            sorted(ARGUMENTS.reports),
            [
                "diagram_paired_gf180mcuD",
                "diagram_paired_sky130A",
                "diagram_paired_through_gf180mcuD",
                "diagram_paired_through_sky130A",
                "paired_gf180mcuD",
                "paired_through_gf180mcuD",
            ],
        )
        for fixture in sorted(ARGUMENTS.reports):
            with self.subTest(fixture=fixture):
                package = circuit_pb2.Package.FromString(
                    _file(ARGUMENTS.circuits[fixture]).read_bytes()
                )
                (module,) = [m for m in package.modules if m.name == package.top]
                asked = [
                    i.mirror_parasitics
                    for i in module.netlist.intents
                    if i.HasField("mirror_parasitics")
                ]
                self.assertEqual(
                    [(a.capacitance, a.resistance, list(a.nets)) for a in asked],
                    [(True, True, [])],
                )

                report = symmetry_report_pb2.SymmetryReport.FromString(
                    _file(ARGUMENTS.reports[fixture]).read_bytes()
                )
                self.assertTrue(report.symmetric, list(report.mismatches))
                self.assertEqual(report.compared, 6)
                self.assertEqual(list(report.mismatches), [])
                self.assertEqual(list(report.unmirrored), [])
                capacitances = {
                    frozenset((frozenset(c.nets), frozenset(c.mirror_nets)))
                    for c in report.comparisons
                    if c.unit == "fF"
                }
                for other in ("top", "vss"):
                    self.assertIn(
                        frozenset((frozenset(("bn", other)), frozenset(("bp", other)))),
                        capacitances,
                    )
                resistances = {
                    frozenset((frozenset(c.devices), frozenset(c.mirror_devices)))
                    for c in report.comparisons
                    if c.unit == "ohm"
                }
                self.assertIn(
                    frozenset((frozenset(("C1",)), frozenset(("C2",)))),
                    resistances,
                )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--circuit", action="append", required=True)
    parser.add_argument("--symmetry", action="append", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    ARGUMENTS.circuits = dict(item.split("|", 1) for item in args.circuit)
    ARGUMENTS.reports = dict(item.split("|", 1) for item in args.symmetry)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
