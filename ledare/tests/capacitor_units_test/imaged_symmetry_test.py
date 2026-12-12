# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that PR #72's row-image capacitor unit fixtures (`pair_imaged_single`,
`pair_imaged`, `pair_half_turn`), and a pair of rows of units paired by a
stick diagram's `mirror_y` (`diagram_pair_imaged`), declare
`parasitic_symmetry()` and produce
genuine passing symmetry reports on both PDKs, with the exact expected
comparison counts (3, 6, 6), `bn`/`bp` coupling to `top` and `vss`, `C1`/`C2`
terminal resistances, and no mismatches.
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

_EXPECTED_COUNTS = {
    "pair_imaged_single": 3,
    "pair_imaged": 6,
    "pair_half_turn": 6,
    "diagram_pair_imaged": 3,
}


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class ImagedSymmetryTest(unittest.TestCase):
    def test_each_imaged_fixture_compares_the_pair_and_passes_on_both_pdks(
        self,
    ) -> None:
        for key in ARGUMENTS.keys:
            fixture = key.rsplit("_", 1)[0]
            with self.subTest(fixture=key):
                package = circuit_pb2.Package.FromString(
                    _file(ARGUMENTS.circuits[key]).read_bytes()
                )
                (module,) = [m for m in package.modules if m.name == package.top]
                asked = [
                    i.mirror_parasitics
                    for i in module.netlist.intents
                    if i.HasField("mirror_parasitics")
                ]
                self.assertEqual(
                    [
                        (
                            a.capacitance,
                            a.resistance,
                            list(a.nets),
                            len(a.exclude_capacitances),
                        )
                        for a in asked
                    ],
                    [(True, True, [], 0)],
                )

                report = symmetry_report_pb2.SymmetryReport.FromString(
                    _file(ARGUMENTS.reports[key]).read_bytes()
                )
                self.assertTrue(report.symmetric, f"{key}: report not symmetric")
                self.assertEqual(
                    report.compared,
                    _EXPECTED_COUNTS[fixture],
                    f"{key}: expected {_EXPECTED_COUNTS[fixture]} comparisons, got {report.compared}",
                )
                self.assertEqual(
                    len(report.mismatches),
                    0,
                    f"{key}: mismatches {list(report.mismatches)}",
                )
                self.assertEqual(list(report.unmirrored), [], f"{key}: unmirrored")

                cap_pairs = {
                    frozenset((frozenset(c.nets), frozenset(c.mirror_nets)))
                    for c in report.comparisons
                    if c.unit == "fF"
                }
                self.assertIn(
                    frozenset((frozenset(("bn", "top")), frozenset(("bp", "top")))),
                    cap_pairs,
                    f"{key}: missing bn+bp-to-top capacitance comparison: {cap_pairs}",
                )
                self.assertIn(
                    frozenset((frozenset(("bn", "vss")), frozenset(("bp", "vss")))),
                    cap_pairs,
                    f"{key}: missing bn+bp-to-vss capacitance comparison: {cap_pairs}",
                )
                res_devices = [
                    frozenset((frozenset(c.devices), frozenset(c.mirror_devices)))
                    for c in report.comparisons
                    if c.unit == "ohm"
                ]
                self.assertIn(
                    frozenset((frozenset(("C1",)), frozenset(("C2",)))),
                    res_devices,
                    f"{key}: missing C1+C2 terminal resistance comparison: {res_devices}",
                )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--circuit", action="append", required=True)
    parser.add_argument("--symmetry", action="append", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    ARGUMENTS.circuits = dict(item.split("|", 1) for item in args.circuit)
    ARGUMENTS.reports = dict(item.split("|", 1) for item in args.symmetry)
    ARGUMENTS.keys = sorted(ARGUMENTS.reports)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
