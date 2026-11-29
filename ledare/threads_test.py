# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests threads.py and threads.bzl: a program that `run` runs, or the
main module that `threads_main` writes of it, loads numpy and scipy with
their threads held to one, in an environment that doesn't hold them, and
one that has loaded either already isn't run."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import unittest

from ledare import threads

# The program, threads_fixture.py, run through `run`, and as its main
# module, which `threads_main` wrote, runs it.
_THROUGH_RUN = (
    "import sys\n"
    "from ledare import threads\n"
    "sys.exit(threads.run('ledare.threads_fixture', sys.argv[1:]))\n"
)


class RunTest(unittest.TestCase):
    def test_the_program_runs_with_one_thread(self) -> None:
        for name, command in (
            ("run", ["-c", _THROUGH_RUN]),
            ("threads_main", ["-m", "ledare.threads_fixture_run"]),
        ):
            with self.subTest(name):
                # The test's own environment holds them (.bazelrc), so the
                # child's doesn't, as `bazel run`'s doesn't.
                env = {k: v for k, v in os.environ.items() if k not in threads.CAPS}
                env["PYTHONPATH"] = os.pathsep.join(sys.path)
                done = subprocess.run(
                    [sys.executable, *command, "a", "--b"],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(done.returncode, 3, done.stderr)
                printed = json.loads(done.stdout)
                self.assertEqual(printed["argv"], ["a", "--b"])
                self.assertEqual(printed["caps"], {name: "1" for name in threads.CAPS})
                # The main thread alone: neither library's BLAS started a
                # pool.
                self.assertEqual(printed["threads"], 1)

    def test_threads_main_keeps_the_programs_name(self) -> None:
        """Its usage and its errors name the program, as when it was its
        binaries' main module, not the module that `threads_main` wrote."""
        env = {k: v for k, v in os.environ.items() if k not in threads.CAPS}
        env["PYTHONPATH"] = os.pathsep.join(sys.path)
        command = [sys.executable, "-m", "ledare.threads_fixture_run"]
        helped = subprocess.run(
            [*command, "--help"], env=env, capture_output=True, text=True, check=False
        )
        self.assertEqual(helped.returncode, 0, helped.stderr)
        self.assertTrue(
            helped.stdout.startswith("usage: threads_fixture.py [-h] [--b] word"),
            helped.stdout,
        )
        refused = subprocess.run(
            command, env=env, capture_output=True, text=True, check=False
        )
        self.assertEqual(refused.returncode, 2)
        self.assertIn(
            "threads_fixture.py: error: the following arguments are required: word",
            refused.stderr,
        )

    def test_not_after_numpy_has_loaded(self) -> None:
        import numpy  # noqa: F401

        with self.assertRaisesRegex(
            RuntimeError, "numpy loaded before their threads were held to one"
        ):
            threads.run("ledare.threads_fixture", [])


if __name__ == "__main__":
    unittest.main()
