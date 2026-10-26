"""Tests golden_update.py with a stand-in for bazel ($BAZEL) that logs its
commands, finds two golden tests (none if $EMPTY is set), and fails the
command that names $FAIL."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ic.ledare.layout import golden_update

BAZEL = """#!/bin/sh
printf '%s\\n' "$*" >> "$LOG"
case "$*" in *"$FAIL"*) [ -n "$FAIL" ] && exit 3 ;; esac
[ "$1" = query ] && [ -z "$EMPTY" ] && printf '//ic/a:a_layout_golden\\n//ic/b:b_layout_golden\\n'
exit 0
"""

TESTS = ["//ic/a:a_layout_golden", "//ic/b:b_layout_golden"]

# Sharded tests run unsharded, as `bazel run` refuses them.
UNSHARDED = "--test_sharding_strategy=disabled"


class GoldenUpdateTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        bazel = self.directory / "bazel"
        bazel.write_text(BAZEL)
        bazel.chmod(0o755)
        self.log = self.directory / "log"
        self.enterContext(
            mock.patch.dict(
                os.environ,
                {
                    "BAZEL": str(bazel),
                    "BUILD_WORKSPACE_DIRECTORY": str(self.directory),
                    "LOG": str(self.log),
                    "FAIL": "",
                    "EMPTY": "",
                },
            )
        )

    def _main(self, *argv: str) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = golden_update.main(argv)
        return status, out.getvalue()

    def test_builds_and_updates_every_golden_test(self) -> None:
        status, out = self._main("--local_resources=cpu=4")
        self.assertEqual(status, 0)
        self.assertEqual(
            self.log.read_text().splitlines(),
            [
                'query attr(tags, "\\blayout_golden\\b", tests(//ic/...))',
                f"build {UNSHARDED} --local_resources=cpu=4 {' '.join(TESTS)}",
                f"run {UNSHARDED} --local_resources=cpu=4 {TESTS[0]} -- --update",
                f"run {UNSHARDED} --local_resources=cpu=4 {TESTS[1]} -- --update",
            ],
        )
        self.assertIn("Updated the golden files of 2 tests:", out)

    def test_updates_the_golden_tests_under_the_patterns(self) -> None:
        # Words that start with `-` are options, the others patterns.
        status, _ = self._main("//ic/a/...", "--local_resources=cpu=4", "//ic/b:b")
        self.assertEqual(status, 0)
        self.assertEqual(
            self.log.read_text().splitlines()[:2],
            [
                'query attr(tags, "\\blayout_golden\\b", tests(//ic/a/... + //ic/b:b))',
                f"build {UNSHARDED} --local_resources=cpu=4 {' '.join(TESTS)}",
            ],
        )

    def test_takes_away_the_patterns_after_a_minus_in_order(self) -> None:
        for argv, expression in (
            (
                ["//ic/a/...", "-//ic/a/b/...", "//ic/a/b:c"],
                "//ic/a/... - //ic/a/b/... + //ic/a/b:c",
            ),
            # A pattern after `-` first takes away from //ic/....
            (["-//ic/b/...", "--keep_going"], "//ic/... - //ic/b/..."),
        ):
            with self.subTest(argv=argv):
                self.log.unlink(missing_ok=True)
                status, _ = self._main(*argv)
                self.assertEqual(status, 0)
                query, build = self.log.read_text().splitlines()[:2]
                self.assertEqual(
                    query,
                    f'query attr(tags, "\\blayout_golden\\b", tests({expression}))',
                )
                options = [a for a in argv if a == "--keep_going"]
                self.assertEqual(
                    build, " ".join(["build", UNSHARDED, *options, *TESTS])
                )

    def test_says_where_it_found_no_golden_tests(self) -> None:
        os.environ["EMPTY"] = "1"
        status, out = self._main("//ic/a/...")
        self.assertEqual(status, 1)
        self.assertIn("No golden tests found under //ic/a/...", out)
        self.assertEqual(len(self.log.read_text().splitlines()), 1)

    def test_stops_at_a_build_that_fails(self) -> None:
        os.environ["FAIL"] = "build"
        status, out = self._main()
        self.assertEqual(status, 3)
        self.assertIn(f"build {UNSHARDED} {' '.join(TESTS)} failed", out)
        self.assertEqual(len(self.log.read_text().splitlines()), 2)

    def test_stops_at_an_update_that_fails(self) -> None:
        os.environ["FAIL"] = f"run {UNSHARDED} {TESTS[0]}"
        status, out = self._main()
        self.assertEqual(status, 3)
        self.assertIn(f"run {UNSHARDED} {TESTS[0]} -- --update failed", out)
        self.assertNotIn("Updated", out)
        self.assertEqual(
            self.log.read_text().splitlines()[2:],
            [f"run {UNSHARDED} {TESTS[0]} -- --update"],
        )

    def test_needs_bazel_run(self) -> None:
        del os.environ["BUILD_WORKSPACE_DIRECTORY"]
        status, out = self._main()
        self.assertEqual(status, 2)
        self.assertIn("bazel run", out)


if __name__ == "__main__":
    unittest.main()
