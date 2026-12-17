# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compare a Bazel sweep with explicitly declared parent and child variants.

Changing the child's matching level leaves its geometry unchanged. The parent
must inherit the selected variant's wiring result. The sweep counts only
shortfalls that the parent introduces or worsens."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.signoff.matching import matching_evidence_pb2, matching_report_pb2
from ledare.sweep import sweep_pb2

_ARGS = argparse.Namespace()

_PACKAGE = "//ledare/tests/inheritance_test"
_GROUP = "X1/M1+M2"
_MEMBERS = ["M1", "M2"]


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


def _evidence(rlocations: list[str]) -> matching_evidence_pb2.MatchingEvidence:
    """Select the evidence file from a target that also supplies its index."""
    (rlocation,) = [p for p in rlocations if p.endswith("_matching_evidence.binpb")]
    return matching_evidence_pb2.MatchingEvidence.FromString(
        _located(rlocation).read_bytes()
    )


def _report(rlocation: str) -> matching_report_pb2.MatchingReport:
    return matching_report_pb2.MatchingReport.FromString(
        _located(rlocation).read_bytes()
    )


def _drawn(rlocations: list[str]) -> cell_pb2.Library:
    """Clear target-specific names so we can compare the drawings."""
    (rlocation,) = [p for p in rlocations if p.endswith("_cells.binpb")]
    found = cell_pb2.Library.FromString(_located(rlocation).read_bytes())
    found.ClearField("top")
    for cell in found.cells:
        cell.ClearField("name")
    return found


def _group(
    found: matching_evidence_pb2.MatchingEvidence, path: str
) -> matching_evidence_pb2.MatchingGroupEvidence:
    (group,) = [
        g for g in found.groups if g.path == path and list(g.members) == _MEMBERS
    ]
    return group


def _rules(
    group: matching_evidence_pb2.MatchingGroupEvidence
    | matching_report_pb2.MatchingGroup,
) -> dict[str, Any]:
    return {rule.rule: rule for rule in group.rules}


def _reported(
    found: matching_report_pb2.MatchingReport,
) -> matching_report_pb2.MatchingGroup:
    (group,) = [g for g in found.groups if g.name == _GROUP]
    return group


def _unnamed(
    found: matching_report_pb2.MatchingReport,
) -> matching_report_pb2.MatchingReport:
    """`found` without the names of its cell and modules, which carry the
    target that drew them."""
    copied = matching_report_pb2.MatchingReport()
    copied.CopyFrom(found)
    copied.ClearField("cell")
    for group in copied.groups:
        group.ClearField("module")
    return copied


class LevelSweepTest(unittest.TestCase):
    def setUp(self) -> None:
        (record,) = [p for p in _ARGS.sweep if p.endswith(".txtpb")]
        self.record = text_format.Parse(
            _located(record).read_text(), sweep_pb2.SweepReport()
        )
        (table,) = [p for p in _ARGS.sweep if p.endswith(".txt")]
        self.table = _located(table).read_text()
        self.variants = {v.name: v for v in self.record.variants}
        self.leaf = _evidence(_ARGS.leaf_evidence)
        self.swept_leaf = _evidence(_ARGS.swept_leaf_evidence)
        self.declared_leaf = _evidence(_ARGS.declared_leaf_evidence)
        self.swept = _evidence(_ARGS.swept_evidence)
        self.declared = _evidence(_ARGS.declared_evidence)
        self.swept_report = _report(_ARGS.swept_report)
        self.declared_report = _report(_ARGS.declared_report)

    def test_the_moderate_point_places_the_child_variant_that_the_sweep_made(
        self,
    ) -> None:
        self.assertEqual(
            dict(self.variants["moderate"].children),
            {"leaf": f"@@{_PACKAGE}:levels_moderate_child_leaf-"},
        )
        self.assertEqual(dict(self.variants["minimal"].children), {})
        self.assertEqual(
            self.swept_leaf.target, f"@@{_PACKAGE}:levels_moderate_child_leaf-"
        )
        self.assertEqual(self.swept.target, f"@@{_PACKAGE}:levels_moderate")

    def test_the_child_is_drawn_alike_at_either_level(self) -> None:
        """Changing the level changes the requested rules but preserves the drawing."""
        drawn = [_drawn(paths) for paths in _ARGS.leaf_cells]
        self.assertEqual(len(drawn), 3)
        self.assertTrue(drawn[0].cells)
        self.assertEqual(drawn[1:], drawn[:1] * 2)
        self.assertEqual(_group(self.leaf, "").level, "minimal")
        self.assertEqual(_group(self.swept_leaf, "").level, "moderate")
        self.assertEqual(_group(self.declared_leaf, "").level, "moderate")
        minimal = _reported(self.variants["minimal"].matching)
        self.assertEqual(minimal.level, "minimal")
        self.assertNotIn("equal_wiring", _rules(minimal))

    def test_point_inherits_wiring_from_selected_child(self) -> None:
        """Both parents inherit the selected child's wiring and label its names."""
        for parent, leaf, report in (
            (self.swept, self.swept_leaf, self.swept_report),
            (self.declared, self.declared_leaf, self.declared_report),
        ):
            with self.subTest(parent.target):
                theirs = _rules(_group(leaf, ""))["equal_wiring"]
                here = _rules(_group(parent, "X1"))["equal_wiring"]
                self.assertEqual(theirs.namespace, "")
                self.assertEqual(here.namespace, "X1")
                self.assertEqual(
                    (here.value, here.passed, here.detail, list(here.parts)),
                    (theirs.value, theirs.passed, theirs.detail, list(theirs.parts)),
                )
                reported = _rules(_reported(report))["equal_wiring"]
                self.assertEqual(
                    (reported.value, reported.passed, reported.inner),
                    (theirs.value, theirs.passed, not theirs.passed),
                )
                self.assertEqual(reported.detail, f"{theirs.detail} (names of X1)")

    def test_the_point_is_the_declared_variant(self) -> None:
        """The sweep record and both parent reports agree after renaming."""
        self.assertEqual(self.variants["moderate"].matching, self.swept_report)
        self.assertEqual(_unnamed(self.swept_report), _unnamed(self.declared_report))

    def test_sweep_counts_only_parent_shortfalls(self) -> None:
        """The parent's m4 tracks worsen only the child's metal coverage shortfall."""
        moderate = _reported(self.swept_report)
        own = {r.rule for r in moderate.rules if not r.passed and not r.inner}
        inner = {r.rule for r in moderate.rules if not r.passed and r.inner}
        theirs = _rules(_group(self.swept_leaf, ""))
        self.assertEqual(own, {"equal_metal_coverage"})
        self.assertGreater(
            _rules(moderate)["equal_metal_coverage"].value,
            theirs["equal_metal_coverage"].value,
        )
        self.assertTrue(inner)
        self.assertEqual(
            inner | own, {r for r, rule in theirs.items() if not rule.passed}
        )
        header, *rows = self.table.splitlines()
        # The size's column, `size µm`, is one word of a row.
        column = header.split().index("match") - 1
        found = {row.split()[0]: row.split()[column] for row in rows[:2]}
        self.assertEqual(found, {"minimal": "ok", "moderate": "1"})


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--sweep", nargs="+", required=True)
    for flag in (
        "--leaf-evidence",
        "--swept-leaf-evidence",
        "--declared-leaf-evidence",
        "--swept-evidence",
        "--declared-evidence",
    ):
        parser.add_argument(flag, nargs="+", required=True)
    parser.add_argument("--leaf-cells", nargs="+", action="append", required=True)
    for flag in ("--swept-report", "--declared-report"):
        parser.add_argument(flag, required=True)
    parser.parse_args(sys.argv[1:], namespace=_ARGS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
