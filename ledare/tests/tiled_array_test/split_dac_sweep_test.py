# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/tiled_array_test:split_dac, the split DAC bit, at
two sizes of unit (`ledare_sweep`, `:split_dac_sizes`): the block's own, 10 um
square, and 12 um, each drawn, extracted and checked by its variant's actions.
The symmetry test compares each member's own drops and the two bits' coupling
of both, with nothing unchecked, and the nominal variant's report is the
block's.

Usage: split_dac_sweep_test.py --report=<rlocation> <the rlocations of
    split_dac_sizes_all>...
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.symmetry import symmetry_report_pb2
from ledare.tests import sweep_record

ARGUMENTS: list[str] = []
REPORT = ""


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(found)


class SplitDacSweepTest(unittest.TestCase):
    def test_sweep(self) -> None:
        variants = {v.name: v for v in sweep_record.record(ARGUMENTS).variants}
        self.assertEqual(sorted(variants), ["larger", "nominal"])
        nominal, larger = variants["nominal"], variants["larger"]
        for variant in (nominal, larger):
            self.assertEqual(variant.error, "", variant.name)
            self.assertEqual(dict(variant.check_errors), {}, variant.name)
            self.assertTrue(
                variant.lvs.netlists_match and variant.lvs.properties_match,
                variant.name,
            )
            (group,) = variant.symmetry.groups
            self.assertEqual(
                (group.group, group.not_checked), ("C6+C7_0+C7_2", ""), variant.name
            )
            rules = {
                rule.rule: (rule.not_checked, rule.compared, len(rule.shortfalls))
                for rule in group.rules
            }
            self.assertEqual(
                rules,
                {
                    "wiring_drop_match": ("", 3, 0),
                    "equal_coupling_per_unit": ("", 1, 0),
                },
                variant.name,
            )
            (coupling,) = [
                r for r in group.rules if r.rule == "equal_coupling_per_unit"
            ]
            self.assertEqual(
                list(coupling.worst.other_devices), ["C7_0", "C7_2"], variant.name
            )
        # The larger units draw a larger array.
        self.assertGreater(
            larger.width_um * larger.height_um, nominal.width_um * nominal.height_um
        )
        built = symmetry_report_pb2.SymmetryReport.FromString(
            _located(REPORT).read_bytes()
        )
        self.assertEqual(list(nominal.symmetry.groups), list(built.groups))
        # Each variant's symmetry column says that every rule holds, the
        # table's columns aligned under its header's words.
        lines = sweep_record.table(ARGUMENTS).splitlines()
        header = next(line for line in lines if line.startswith("variant"))
        at = header.index(" sym ") + 1
        rows = [line for line in lines if line.split()[:1] in (["nominal"], ["larger"])]
        self.assertEqual([row[at:].split()[0] for row in rows], ["ok", "ok"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", required=True)
    known, ARGUMENTS = parser.parse_known_args()
    REPORT = known.report
    del sys.argv[1:]
    unittest.main()
