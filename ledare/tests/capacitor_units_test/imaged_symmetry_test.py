# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that PR #72's row-image capacitor unit fixtures (`pair_imaged_single`,
`pair_imaged`, `pair_half_turn`) declare `parasitic_symmetry()` and produce
genuine passing symmetry reports on both PDKs, with comparisons above zero,
`bn` and `bp` compared against each other, and no mismatches.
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
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class ImagedSymmetryTest(unittest.TestCase):
    def test_each_imaged_fixture_compares_the_pair_and_passes_on_both_pdks(
        self,
    ) -> None:
        for key in ARGUMENTS.keys:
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
                self.assertGreater(report.compared, 0, f"{key}: compared 0")
                self.assertEqual(
                    len(report.mismatches),
                    0,
                    f"{key}: mismatches {list(report.mismatches)}",
                )
                self.assertEqual(list(report.unmirrored), [], f"{key}: unmirrored")
                pairs = [
                    (tuple(c.nets), tuple(c.mirror_nets)) for c in report.comparisons
                ]
                has_bn_bp = any(
                    ("bn" in nets and "bp" in mirror_nets)
                    or ("bp" in nets and "bn" in mirror_nets)
                    for nets, mirror_nets in pairs
                )
                self.assertTrue(
                    has_bn_bp,
                    f"{key}: bn/bp not among comparisons: {pairs}",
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
