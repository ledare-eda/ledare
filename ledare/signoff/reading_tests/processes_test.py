# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the tests' programs run as processes (processes.py): a test's
status and what it printed, what the program raised, raised in its class,
a command line that it refused, argparse's SystemExit, and any other
failure a ProgramError of its status or signal and what it wrote."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ledare.signoff import programs, reports_pb2
from ledare.signoff.reading_tests import processes


def _directory() -> Path:
    return Path(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))


def _undecodable(test: unittest.TestCase) -> Path:
    """A new directory whose name ends in a byte that isn't UTF-8, 0xff, as
    Python names it (`os.fsdecode`); the test skipped where the file
    system refuses such a name."""
    parent = tempfile.mkdtemp(dir=_directory())
    name = os.path.join(os.fsencode(parent), b"t\xff")
    try:
        os.mkdir(name)
    except OSError as refused:
        test.skipTest(f"the file system refuses a name that isn't UTF-8: {refused}")
    return Path(os.fsdecode(name))


def _lvs(directory: Path, matching: bool) -> list[str]:
    """The LVS test's command line of a report, in `directory`, whose
    netlists match or don't."""
    netgen = directory / "lvs.report"
    netgen.write_text("netgen\n")
    report = directory / "lvs_report.binpb"
    report.write_bytes(
        reports_pb2.LvsReport(
            cell="inv",
            pdk="sky130A",
            netlists_match=matching,
            properties_match=True,
        ).SerializeToString()
    )
    return ["lvs", f"--report={report}", f"--netgen_report={netgen}"]


def _stand_in(name: str, script: str) -> Path:
    """A program of `script`, a shell's, in the test's directory."""
    stand_in = _directory() / name
    stand_in.write_text(f"#!/bin/sh\n{script}")
    stand_in.chmod(0o755)
    return stand_in


class ProcessesTest(unittest.TestCase):
    def test_a_test_s_status_and_words(self) -> None:
        # The LVS test of a report whose netlists match passes; of one whose
        # don't, fails, printing why; each writing its own report to the
        # outputs given, a directory of each case's.
        for matching, status in ((True, 0), (False, 1)):
            outputs = Path(tempfile.mkdtemp(dir=_directory()))
            code, printed = processes.run(
                processes.READING,
                _lvs(Path(tempfile.mkdtemp(dir=_directory())), matching),
                outputs,
            )
            self.assertEqual(code, status, printed)
            self.assertTrue(printed.startswith("Report: "), printed)
            written = text_format.Parse(
                (outputs / "lvs_report.txtpb").read_text(), reports_pb2.LvsReport()
            )
            self.assertEqual(written.netlists_match, matching)

    def test_a_path_that_isnt_utf_8(self) -> None:
        # A report under a directory whose name isn't UTF-8, which the
        # Python's `main` took and the program refuses, its departure: a
        # ProgramError of the program's words and its status, not
        # argparse's exit.
        with self.assertRaises(programs.ProgramError) as raised:
            processes.run(
                processes.READING, _lvs(_undecodable(self), True), _directory()
            )
        self.assertEqual(raised.exception.status, 2)
        self.assertRegex(
            str(raised.exception),
            r'^reading: error: an argument isn\'t UTF-8: "--report=',
        )
        self.assertIn("\ufffd", str(raised.exception))
        self.assertNotIn("\\udcff", str(raised.exception))

    def test_a_relative_path_in_the_runfiles(self) -> None:
        # A manifest's entry "./reader", relative to the directory that the
        # test runs in, is launched as that file, not looked up on PATH,
        # which holds no directory relative to it here, as Bazel's test's
        # holds ".".
        directory = Path(tempfile.mkdtemp(dir=_directory()))
        (directory / "reader").write_text("#!/bin/sh\necho ran\n")
        (directory / "reader").chmod(0o755)
        manifest = directory / "MANIFEST"
        manifest.write_text(f"{processes.READING} ./reader\n")
        environment = {
            key: value
            for key, value in os.environ.items()
            if key not in ("RUNFILES_DIR", "RUNFILES_MANIFEST_FILE")
        }
        environment["RUNFILES_MANIFEST_FILE"] = str(manifest)
        environment["PATH"] = os.pathsep.join(
            entry
            for entry in os.environ.get("PATH", os.defpath).split(os.pathsep)
            if os.path.isabs(entry)
        )
        before = os.getcwd()
        os.chdir(directory)
        try:
            with mock.patch.dict(os.environ, environment, clear=True):
                self.assertEqual(
                    processes.run(processes.READING, [], directory), (0, "ran\n")
                )
        finally:
            os.chdir(before)

    def test_what_it_printed_that_isnt_utf_8(self) -> None:
        # A byte that isn't UTF-8, as Python's capture names it.
        stand_in = _stand_in("byte.sh", "printf 'a\\377\\n'\n")
        with mock.patch.object(programs, "located", return_value=stand_in):
            self.assertEqual(
                processes.run(processes.READING, [], _directory()), (0, "a\udcff\n")
            )

    def test_what_it_raised_raised(self) -> None:
        # A report that isn't there: the FileNotFoundError that the Python
        # raised; of the answers program too.
        missing = str(_directory() / "no_such_report.binpb")
        for program, command in (
            (processes.READING, ["lvs", f"--report={missing}", "--netgen_report=x"]),
            (
                processes.ANSWERS,
                ["signoff", f"--report={missing}", "--pdk-manifest=x"],
            ),
        ):
            with self.assertRaises(FileNotFoundError) as raised:
                processes.run(program, command, _directory())
            self.assertIn("no_such_report.binpb", str(raised.exception))

    def test_a_refused_command_line_exits_as_argparse_does(self) -> None:
        # The usage's words to stderr, and SystemExit(2).
        said = io.StringIO()
        with contextlib.redirect_stderr(said), self.assertRaises(SystemExit) as raised:
            processes.run(processes.READING, ["lvs"], _directory())
        self.assertEqual(raised.exception.code, 2)
        self.assertIn("missing --report, --netgen_report", said.getvalue())

    def test_python_startup_and_text_io_env_vars_are_ignored(self) -> None:
        # Both programs ignore CPython's startup and text-I/O environment
        # variables and run normally on UTF-8 standard streams, printing
        # non-ASCII output paths verbatim even under PYTHONIOENCODING=ascii.
        env = {
            "PYTHONUTF8": "2",
            "PYTHONINTMAXSTRDIGITS": "100",
            "PYTHONIOENCODING": "ascii",
            "PYTHONCOERCECLOCALE": "0",
            "PYTHONUNBUFFERED": "1",
            "LC_ALL": "C",
            "LC_CTYPE": "C",
        }
        outputs = Path(tempfile.mkdtemp(dir=_directory())) / "výstup"
        outputs.mkdir()
        expected_report = outputs / "lvs_report.txtpb"
        missing = str(outputs / "no_such_report.binpb")
        with mock.patch.dict(os.environ, env):
            code, printed = processes.run(
                processes.READING,
                _lvs(Path(tempfile.mkdtemp(dir=_directory())), True),
                outputs,
            )
            self.assertEqual(code, 0, printed)
            self.assertIn(f"Report: {expected_report}\n", printed)
            with self.assertRaises(FileNotFoundError) as raised:
                processes.run(
                    processes.ANSWERS,
                    ["signoff", f"--report={missing}", "--pdk-manifest=x"],
                    _directory(),
                )
            self.assertIn(str(outputs / "no_such_report.binpb"), str(raised.exception))

    def test_a_program_that_says_what_no_test_says(self) -> None:
        # A program that wrote to stderr and exited 0, exited with a status
        # of its own, wrote what is no error's and exited 1, or what is no
        # usage of its own and exited 2, or was stopped by a signal, saying
        # nothing: a ProgramError of its status, and of
        # what it wrote or the signal, where no test's program exits so.
        for name, script, status, words in (
            ("warned.sh", "echo warned >&2\nexit 0\n", 0, "warned"),
            ("three.sh", "exit 3\n", 3, "exited with 3"),
            ("garbled.sh", "echo garbled >&2\nexit 1\n", 1, "garbled"),
            # Words shaped as a usage's, but not the program's own: of
            # another's usage or error, or of neither.
            (
                "quota.sh",
                "printf 'usage: exhausted disk quota\\nwriter: error: write failed\\n' >&2"
                "\nexit 2\n",
                2,
                "write failed",
            ),
            (
                "writer.sh",
                "printf 'usage: reading lvs\\nwriter: error: write failed\\n' >&2\nexit 2\n",
                2,
                "write failed",
            ),
            (
                "usage.sh",
                "printf 'usage: writer lvs\\nreading lvs: error: write failed\\n' >&2\nexit 2\n",
                2,
                "write failed",
            ),
            ("stopped.sh", "kill -TERM $$\n", -15, "SIGTERM"),
        ):
            stand_in = _stand_in(name, script)
            with mock.patch.object(programs, "located", return_value=stand_in):
                with self.assertRaises(programs.ProgramError) as raised:
                    processes.run(processes.READING, [], _directory())
            self.assertEqual(raised.exception.status, status, name)
            self.assertIn(words, str(raised.exception), name)


if __name__ == "__main__":
    unittest.main()
