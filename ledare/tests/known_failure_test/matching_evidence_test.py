# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The matching evidence that the mismatched block's and its parent's matching
report actions write beside their reports, as each target's
`name_<pdk>_matching_evidence` gives it: of the target and its cell,
measured, of the report's own measurement, the parent's of the placed
block's groups too, and of inputs of its own where the two targets' differ.
"""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.matching import (
    evidence_testing,
    matching_evidence_pb2,
    matching_report_pb2,
)

_RUNFILES = runfiles.Create()

_PACKAGE = "@@//ledare/tests/known_failure_test"


def _located(rlocation: str) -> Path:
    found = _RUNFILES.Rlocation(rlocation) if _RUNFILES else None
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


def _evidence(variable: str) -> matching_evidence_pb2.MatchingEvidence:
    """The evidence among the files of a target's
    `name_<pdk>_matching_evidence`, its index and its evidence, by their
    rlocations in the environment's `variable`."""
    (rlocation,) = [
        path
        for path in os.environ[variable].split()
        if path.endswith("_matching_evidence.binpb")
    ]
    return matching_evidence_pb2.MatchingEvidence.FromString(
        _located(rlocation).read_bytes()
    )


def _report(variable: str) -> matching_report_pb2.MatchingReport:
    return matching_report_pb2.MatchingReport.FromString(
        _located(os.environ[variable]).read_bytes()
    )


class MatchingEvidenceTest(unittest.TestCase):
    def test_each_target_s_evidence_is_of_its_report_s_measurement(self) -> None:
        for name, prefix in (("mismatched", "CHILD"), ("mismatched_parent", "PARENT")):
            with self.subTest(name):
                report = _report(prefix + "_REPORT")
                evidence = _evidence(prefix + "_EVIDENCE")
                self.assertEqual(evidence_testing.differences(report, evidence), [])
                self.assertEqual(evidence.format, 1)
                self.assertEqual(evidence.target, f"{_PACKAGE}:{name}")
                self.assertEqual(evidence.pdk, "gf180mcuD")
                self.assertTrue(evidence.fingerprint)
                self.assertEqual(
                    evidence.outcome, matching_evidence_pb2.MatchingEvidence.MEASURED
                )
                for field in ("circuit", "descriptor", "configuration", "coverage"):
                    self.assertRegex(
                        getattr(evidence.provenance, field), evidence_testing.DIGEST
                    )

    def test_the_parent_s_evidence_measures_the_placed_block_in_it(self) -> None:
        child = _evidence("CHILD_EVIDENCE")
        parent = _evidence("PARENT_EVIDENCE")
        own = [(g.module, list(g.members)) for g in child.groups if not g.path]
        placed = [(g.module, list(g.members)) for g in parent.groups if g.path]
        self.assertTrue(own)
        self.assertEqual(placed, own)
        # Measured by one PDK's descriptor and configuration, of two
        # circuits and two targets' coverages.
        for field, alike in (
            ("descriptor", True),
            ("configuration", True),
            ("circuit", False),
            ("coverage", False),
        ):
            self.assertEqual(
                getattr(parent.provenance, field) == getattr(child.provenance, field),
                alike,
                field,
            )


if __name__ == "__main__":
    unittest.main()
