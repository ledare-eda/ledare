"""Tests threads.py: a program that `run` runs loads numpy and scipy with
their threads held to one, in an environment that doesn't hold them, and
one that has loaded either already isn't run."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import unittest
from collections.abc import Sequence

import psutil

from ic.ledare import threads


def main(argv: Sequence[str]) -> int:
    """The main of the program that the child process runs through `run`:
    it loads numpy and scipy, has their BLAS multiply and factor matrices
    large enough to spread over threads, and prints its arguments, the
    variables of `threads.CAPS` and its process's threads."""
    import numpy
    import scipy.linalg

    a = numpy.ones((400, 400))
    scipy.linalg.lu_factor(a @ a + numpy.eye(400))
    caps = {name: os.environ.get(name) for name in threads.CAPS}
    count = psutil.Process().num_threads()
    print(json.dumps({"argv": list(argv), "caps": caps, "threads": count}))
    return 3


class RunTest(unittest.TestCase):
    def test_the_program_runs_with_one_thread(self) -> None:
        # The test's own environment holds them (.bazelrc), so the child's
        # doesn't, as `bazel run`'s doesn't.
        env = {k: v for k, v in os.environ.items() if k not in threads.CAPS}
        env["PYTHONPATH"] = os.pathsep.join(sys.path)
        code = (
            "import sys\n"
            "from ic.ledare import threads\n"
            "sys.exit(threads.run('ic.ledare.threads_test', sys.argv[1:]))\n"
        )
        done = subprocess.run(
            [sys.executable, "-c", code, "a", "--b"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(done.returncode, 3, done.stderr)
        printed = json.loads(done.stdout)
        self.assertEqual(printed["argv"], ["a", "--b"])
        self.assertEqual(printed["caps"], {name: "1" for name in threads.CAPS})
        # The main thread alone: neither library's BLAS started a pool.
        self.assertEqual(printed["threads"], 1)

    def test_not_after_numpy_has_loaded(self) -> None:
        import numpy  # noqa: F401

        with self.assertRaisesRegex(
            RuntimeError, "numpy loaded before their threads were held to one"
        ):
            threads.run("ic.ledare.threads_test", [])


if __name__ == "__main__":
    unittest.main()
