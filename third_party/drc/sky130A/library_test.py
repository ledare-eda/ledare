# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run own and guideline decks independently on every pinned library top."""

from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from third_party.drc import isolated_klayout
from third_party.drc.resources import locate
from third_party.drc.sky130A import library_checks, library_findings_pb2, pdk_resources

LIBRARY = sys.argv.pop(1)
EXPECTATIONS = sys.argv.pop(1)
GDS_OVERRIDE = next(
    (arg.removeprefix("--gds=") for arg in sys.argv[1:] if arg.startswith("--gds=")),
    "",
)
if GDS_OVERRIDE:
    sys.argv.remove(f"--gds={GDS_OVERRIDE}")


class LibraryTest(unittest.TestCase):
    def test_library(self) -> None:
        """Pin every reported place: new errors and vanished findings both fail."""
        resources = pdk_resources.resources()
        path = (
            locate(GDS_OVERRIDE)
            if GDS_OVERRIDE
            else pdk_resources.pdk_root()
            / f"sky130A/libs.ref/{LIBRARY}/gds/{LIBRARY}.gds"
        )
        self.assertTrue(path.is_file(), f"pin the {LIBRARY} ciel archive first")
        expected = library_findings_pb2.LibraryFindings.FromString(
            locate(EXPECTATIONS).read_bytes()
        )
        self.assertEqual(
            hashlib.sha256(path.read_bytes()).hexdigest(), expected.gds_sha256
        )
        library = isolated_klayout.LibraryInput(path)
        tops = sorted(library.tops)
        self.assertEqual(len(tops), expected.top_cells)
        self.assertFalse(
            {finding.cell for finding in expected.findings} - set(tops),
            "pinned findings name unknown top cells",
        )
        self.assertTrue(all(f.explanation for f in expected.findings))
        shard_count = int(os.environ.get("TEST_TOTAL_SHARDS", "1"))
        shard_index = int(os.environ.get("TEST_SHARD_INDEX", "0"))
        if status_file := os.environ.get("TEST_SHARD_STATUS_FILE"):
            Path(status_file).touch()
        # Deal sorted tops round-robin. Filter their expected findings too,
        # after checking the complete inventory above, so no pin is lost.
        decks = [
            deck
            for deck in pdk_resources.configuration().decks
            if deck.id in ("own", "guidelines")
        ]
        if LIBRARY == "sky130_fd_pr":
            library_checks.check_primitive_inventory(tops, [deck.id for deck in decks])
        selected = library_checks.shard_tops(tops, shard_count, shard_index)
        selected_names = set(selected)
        actual: dict[tuple[str, str, str], list[str]] = {}
        with tempfile.TemporaryDirectory() as directory:
            # A library has multiple tops; check each without fabricating
            # interactions between unrelated cells. Share native startup alone:
            # every deck/top has a fresh fork, engine, layout and report.
            jobs = [
                isolated_klayout.Job(
                    path,
                    cell,
                    deck.klayout_drc,
                    Path(directory) / deck.id / cell,
                )
                for cell in selected
                for deck in decks
            ]
            results = isolated_klayout.run(
                resources, jobs, Path(directory) / "batch", library=library
            )
            for job, rules in zip(jobs, results, strict=True):
                deck_id = next(
                    deck.id for deck in decks if deck.klayout_drc == job.deck
                )
                if LIBRARY == "sky130_fd_pr" and deck_id == "own":
                    library_checks.check_primitive_rules(job.cell, rules)
                for rule in rules:
                    if rule.violations:
                        actual[deck_id, job.cell, rule.name] = sorted(
                            place.value
                            for error in rule.violations
                            for place in error.places
                        )
        pinned = {
            (f.deck or "own", f.cell, f.rule): sorted(f.markers)
            for f in expected.findings
            if f.cell in selected_names
        }
        added = {key: value for key, value in actual.items() if key not in pinned}
        self.assertFalse(added, f"new library findings: {added}")
        vanished = {key: value for key, value in pinned.items() if key not in actual}
        self.assertFalse(vanished, f"vanished library findings: {vanished}")
        changed = {
            key: (pinned[key], actual[key])
            for key in actual.keys() & pinned.keys()
            if actual[key] != pinned[key]
        }
        self.assertFalse(changed, f"changed library markers: {changed}")


if __name__ == "__main__":
    if not sys.flags.isolated:
        # Read physical-library data in isolated Python, including when
        # launched by Bazel. Keep only the launcher's declared import paths.
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call(
                [
                    sys.executable,
                    "-I",
                    "-c",
                    code,
                    LIBRARY,
                    EXPECTATIONS,
                    *([f"--gds={GDS_OVERRIDE}"] if GDS_OVERRIDE else []),
                    *sys.argv[1:],
                ]
            )
        )
    unittest.main()
