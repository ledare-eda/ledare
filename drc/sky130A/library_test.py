"""Run the own deck on every top cell in the pinned physical libraries."""

from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from drc import runner
from drc.resources import Resources, configuration, locate
from drc.sky130A import library_checks, library_findings_pb2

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
        resources = Resources.for_pdk("sky130A")
        path = (
            locate(GDS_OVERRIDE)
            if GDS_OVERRIDE
            else resources.pdk_root / f"sky130A/libs.ref/{LIBRARY}/gds/{LIBRARY}.gds"
        )
        self.assertTrue(path.is_file(), f"pin the {LIBRARY} ciel archive first")
        expected = library_findings_pb2.LibraryFindings.FromString(
            locate(EXPECTATIONS).read_bytes()
        )
        self.assertEqual(
            hashlib.sha256(path.read_bytes()).hexdigest(), expected.gds_sha256
        )
        dbu_um, tops = runner.layout_metadata(path)
        tops.sort()
        self.assertEqual(len(tops), expected.top_cells)
        self.assertFalse(
            {finding.cell for finding in expected.findings} - set(tops),
            "pinned findings name unknown top cells",
        )
        self.assertTrue(all(f.explanation for f in expected.findings))
        shard_count = int(os.environ.get("TEST_TOTAL_SHARDS", "1"))
        shard_index = int(os.environ.get("TEST_SHARD_INDEX", "0"))
        self.assertGreater(shard_count, 0)
        self.assertTrue(0 <= shard_index < shard_count)
        if status_file := os.environ.get("TEST_SHARD_STATUS_FILE"):
            Path(status_file).touch()
        # Deal sorted tops round-robin. Filter their expected findings too,
        # after checking the complete inventory above, so no pin is lost.
        selected = tops[shard_index::shard_count]
        selected_names = set(selected)
        decks = [
            deck
            for deck in configuration("sky130A").decks
            if deck.id in ("own", "guidelines")
        ]
        if LIBRARY == "sky130_fd_pr":
            library_checks.check_primitive_inventory(tops, [deck.id for deck in decks])
        actual: dict[tuple[str, str, str], list[str]] = {}
        with tempfile.TemporaryDirectory() as directory:
            # A library has multiple tops; check each without fabricating
            # interactions between unrelated cells in an aggregate layout.
            for cell in selected:
                for deck in decks:
                    rules = runner._klayout(
                        resources,
                        deck.klayout_drc,
                        path,
                        cell,
                        Path(directory) / deck.id / cell,
                        dbu_um=dbu_um,
                    )
                    if LIBRARY == "sky130_fd_pr" and deck.id == "own":
                        library_checks.check_primitive_rules(cell, rules)
                    for rule in rules:
                        if rule.violations:
                            actual[deck.id, cell, rule.name] = sorted(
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
