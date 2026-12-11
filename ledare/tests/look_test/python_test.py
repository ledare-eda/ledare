# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's `<name>_python` (proposals/done/looks.md, step 5): it names the look's
tables itself, and runs a line given with `-c`, or a script whose relative
path is the directory's that `bazel run` was started in, there, with the
tables' directory, absolute, as its first argument and the arguments after
it following; and refuses a script that isn't there."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

BINARY = ""


def run(arguments: list[str], started: Path) -> subprocess.CompletedProcess[str]:
    """`<name>_python` run with `arguments`, as `bazel run` would from
    `started`."""
    found_runfiles = runfiles.Create()
    assert found_runfiles is not None
    binary = found_runfiles.Rlocation(BINARY)
    assert binary, BINARY
    environment = dict(os.environ, BUILD_WORKING_DIRECTORY=str(started))
    environment.update(found_runfiles.EnvVars())
    return subprocess.run(
        [binary, *arguments],
        capture_output=True,
        text=True,
        env=environment,
        check=False,
    )


class PythonTest(unittest.TestCase):
    def test_a_line_reads_the_tables_with_pyarrow(self) -> None:
        with tempfile.TemporaryDirectory() as started:
            done = run(
                [
                    "-c",
                    "import sys\n"
                    "from ledare.spec.look.tables import open_tables\n"
                    "print(len(open_tables(sys.argv[1]).calls), sys.argv[2:])",
                    "one",
                    "two",
                ],
                Path(started),
            )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout, "7 ['one', 'two']\n")

    def test_what_a_line_or_a_script_defines_is_in_main(self) -> None:
        # As `python -c` and `python script.py` run them: a class that a
        # command or a script defines is found in `__main__`, as pickle
        # finds it.
        source = (
            "import pickle\n"
            "import sys\n"
            "class Found:\n"
            "    pass\n"
            "print(__name__, sys.modules['__main__'].Found is Found,"
            " type(pickle.loads(pickle.dumps(Found()))).__name__)\n"
        )
        with tempfile.TemporaryDirectory() as started:
            (Path(started) / "found.py").write_text(source)
            for arguments in (["-c", source], ["found.py"]):
                with self.subTest(arguments=arguments[0]):
                    done = run(arguments, Path(started))
                    self.assertEqual(done.returncode, 0, done.stderr)
                    self.assertEqual(done.stdout, "__main__ True Found\n")

    def test_a_script_is_decoded_as_python_decodes_one(self) -> None:
        # A byte-order mark, or a coding declaration, as `python script.py`
        # reads them.
        scripts = {
            "bom.py": b"\xef\xbb\xbfprint('caf\xc3\xa9')\n",
            "latin.py": b"# coding: latin-1\nprint('caf\xe9')\n",
        }
        with tempfile.TemporaryDirectory() as started:
            for name, source in scripts.items():
                (Path(started) / name).write_bytes(source)
                with self.subTest(script=name):
                    done = run([name], Path(started))
                    self.assertEqual(done.returncode, 0, done.stderr)
                    self.assertEqual(done.stdout, "caf\u00e9\n")

    def test_a_script_is_found_and_run_where_bazel_run_started(self) -> None:
        with tempfile.TemporaryDirectory() as started:
            directory = Path(started).resolve()
            (directory / "reads").mkdir()
            (directory / "reads" / "helper.py").write_text("WORD = 'beside'\n")
            (directory / "reads" / "read.py").write_text(
                "import os\n"
                "import sys\n"
                "from pathlib import Path\n"
                "import numpy as np\n"
                "import pyarrow.ipc as ipc\n"
                "from helper import WORD\n"
                "tables = Path(sys.argv[1])\n"
                "plot = ipc.open_file(tables / 'plots' / '0.arrow').read_all()\n"
                "Path('out.txt').write_text(\n"
                "    f'{tables.is_absolute()} {np.asarray(plot[\"v(a)\"])[0]} {WORD} {sys.argv[2]}'\n"
                ")\n"
                "print(os.getcwd())\n"
            )
            done = run(["reads/read.py", "last"], directory)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(Path(done.stdout.strip()).resolve(), directory)
            self.assertEqual(
                (directory / "out.txt").read_text(), "True 1.0 beside last"
            )

    def test_a_script_that_isnt_there_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as started:
            done = run(["missing.py"], Path(started))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("missing.py: no such script", done.stderr)

    def test_nothing_to_run_gives_the_usage(self) -> None:
        with tempfile.TemporaryDirectory() as started:
            done = run([], Path(started))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("usage:", done.stderr)


if __name__ == "__main__":
    # `<name>_python`'s runfiles path.
    BINARY = sys.argv[1]
    del sys.argv[1:]
    unittest.main()
