"""Tests golden_update.py with a stand-in for bazel ($BAZEL) that logs its
commands, finds two golden tests (none if $EMPTY is set), fails the
command that names $FAIL, and builds both tests but the one that $BROKEN
names, whose layout action fails, printing $STDERR's file, which the
build's events (--build_event_json_file) say."""

from __future__ import annotations

import contextlib
import io
import os
import re
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare.layout import golden_update

BAZEL = """#!/bin/sh
printf '%s\\n' "$*" >> "$LOG"
case "$*" in *"$FAIL"*) [ -n "$FAIL" ] && exit 3 ;; esac
[ "$1" = query ] && [ -z "$EMPTY" ] && printf '//blocks/a:a_layout_golden\\n//blocks/b:b_layout_golden\\n'
if [ "$1" = build ]; then
  for argument in "$@"; do
    case "$argument" in --build_event_json_file=*) events="${argument#*=}" ;; esac
  done
  for test in //blocks/a:a_layout_golden //blocks/b:b_layout_golden; do
    if [ "$test" = "$BROKEN" ]; then
      printf '{"id": {"actionCompleted": {"label": "//blocks/b:b_gf180mcuD_layout"}}, "action": {"label": "//blocks/b:b_gf180mcuD_layout", "type": "LedareLayout", "stderr": {"uri": "file://%s"}}}\\n' "$STDERR" >> "$events"
      printf '{"id": {"targetCompleted": {"label": "%s"}}, "children": [{"actionCompleted": {"label": "//blocks/b:b_gf180mcuD_layout"}}], "completed": {}}\\n' "$test" >> "$events"
    else
      printf '{"id": {"targetCompleted": {"label": "%s", "aspect": "ty"}}, "completed": {"success": true}}\\n' "$test" >> "$events"
      printf '{"id": {"targetCompleted": {"label": "%s"}}, "completed": {"success": true}}\\n' "$test" >> "$events"
    fi
  done
  [ -n "$BROKEN" ] && exit 1
fi
exit 0
"""

TESTS = ["//blocks/a:a_layout_golden", "//blocks/b:b_layout_golden"]

# Sharded tests run unsharded, as `bazel run` refuses them.
UNSHARDED = "--test_sharding_strategy=disabled"

# The build goes on past a test that fails to build, and writes its events
# into a file of the tool's, whose path the log shows as <events>.
BUILD = f"build --keep_going --build_event_json_file=<events> {UNSHARDED}"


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
                    "BROKEN": "",
                    "STDERR": "",
                },
            )
        )

    def _main(self, *argv: str) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = golden_update.main(argv)
        return status, out.getvalue()

    def _log(self) -> list[str]:
        """The commands run, with the file of the build's events as
        <events>."""
        text = self.log.read_text()
        return re.sub(
            r"--build_event_json_file=\S+", "--build_event_json_file=<events>", text
        ).splitlines()

    def test_builds_and_updates_every_golden_test(self) -> None:
        status, out = self._main("--local_resources=cpu=4")
        self.assertEqual(status, 0)
        self.assertEqual(
            self._log(),
            [
                'query attr(tags, "\\blayout_golden\\b", tests(//...))',
                f"{BUILD} --local_resources=cpu=4 {' '.join(TESTS)}",
                f"run {UNSHARDED} --local_resources=cpu=4 {TESTS[0]} -- --update",
                f"run {UNSHARDED} --local_resources=cpu=4 {TESTS[1]} -- --update",
            ],
        )
        self.assertIn("Updated the golden files of 2 tests:", out)

    def test_updates_the_golden_tests_under_the_patterns(self) -> None:
        # Words that start with `-` are options, the others patterns.
        status, _ = self._main(
            "//blocks/a/...", "--local_resources=cpu=4", "//blocks/b:b"
        )
        self.assertEqual(status, 0)
        self.assertEqual(
            self._log()[:2],
            [
                'query attr(tags, "\\blayout_golden\\b", tests(//blocks/a/... + //blocks/b:b))',
                f"{BUILD} --local_resources=cpu=4 {' '.join(TESTS)}",
            ],
        )

    def test_takes_away_the_patterns_after_a_minus_in_order(self) -> None:
        for argv, expression in (
            (
                ["//blocks/a/...", "-//blocks/a/b/...", "//blocks/a/b:c"],
                "//blocks/a/... - //blocks/a/b/... + //blocks/a/b:c",
            ),
            # A pattern after `-` first takes away from //....
            (["-//blocks/b/...", "--keep_going"], "//... - //blocks/b/..."),
        ):
            with self.subTest(argv=argv):
                self.log.unlink(missing_ok=True)
                status, _ = self._main(*argv)
                self.assertEqual(status, 0)
                query, build = self._log()[:2]
                self.assertEqual(
                    query,
                    f'query attr(tags, "\\blayout_golden\\b", tests({expression}))',
                )
                options = [a for a in argv if a == "--keep_going"]
                self.assertEqual(build, " ".join([BUILD, *options, *TESTS]))

    def test_says_where_it_found_no_golden_tests(self) -> None:
        os.environ["EMPTY"] = "1"
        status, out = self._main("//blocks/a/...")
        self.assertEqual(status, 1)
        self.assertIn("No golden tests found under //blocks/a/...", out)
        self.assertEqual(len(self._log()), 1)

    def test_stops_at_a_build_that_builds_nothing(self) -> None:
        os.environ["FAIL"] = "build"
        status, out = self._main()
        self.assertEqual(status, 3)
        self.assertIn(f"{UNSHARDED} {' '.join(TESTS)} failed", out)
        self.assertIn(f"{TESTS[0]}: failed to build: see the build's output", out)
        self.assertEqual(len(self._log()), 2)

    def test_updates_those_that_built_and_names_those_that_didnt(self) -> None:
        """A test whose layout action can't draw the layout fails to build:
        the others are updated, and it is named, with the action's error,
        and the tool fails."""
        stderr = self.directory / "stderr"
        stderr.write_text(
            "Traceback (most recent call last):\n  ...\n"
            "ledare.layout.layout.LayoutError: b: no tap\n\n"
        )
        os.environ["BROKEN"] = TESTS[1]
        os.environ["STDERR"] = str(stderr)
        status, out = self._main()
        self.assertEqual(status, 1)
        self.assertEqual(
            self._log()[1:],
            [
                f"{BUILD} {' '.join(TESTS)}",
                f"run {UNSHARDED} {TESTS[0]} -- --update",
            ],
        )
        self.assertEqual(
            out.splitlines(),
            [
                "Updated the golden files of 1 test:",
                f"  {TESTS[0]}",
                "Didn't update the golden files of 1 test, which failed to build:",
                f"  {TESTS[1]}:",
                "    //blocks/b:b_gf180mcuD_layout (LedareLayout) failed: "
                "ledare.layout.layout.LayoutError: b: no tap",
            ],
        )

    def test_stops_at_an_update_that_fails(self) -> None:
        os.environ["FAIL"] = f"run {UNSHARDED} {TESTS[0]}"
        status, out = self._main()
        self.assertEqual(status, 3)
        self.assertIn(f"run {UNSHARDED} {TESTS[0]} -- --update failed", out)
        self.assertNotIn("Updated", out)
        self.assertEqual(
            self._log()[2:],
            [f"run {UNSHARDED} {TESTS[0]} -- --update"],
        )

    def test_needs_bazel_run(self) -> None:
        del os.environ["BUILD_WORKSPACE_DIRECTORY"]
        status, out = self._main()
        self.assertEqual(status, 2)
        self.assertIn("bazel run", out)


if __name__ == "__main__":
    unittest.main()
