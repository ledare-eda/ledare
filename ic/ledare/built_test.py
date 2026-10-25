"""Tests for the built parameter files that BUILD passes tests and
binaries."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ic.ledare import built, parameters, units
from ic.ledare.parameters_pb2 import MosfetSize


class TakeTest(unittest.TestCase):
    def test_takes_the_files_and_leaves_the_rest_in_order(self) -> None:
        argv = [
            "test.py",
            "sky130A",
            "--parameters-file=gf180mcuD=_main/a/gf180mcuD.textproto",
            "--known=x",
            "--parameters-file=units2:sky130A=_main/a/b=c.textproto",
        ]
        files = built.take(argv)
        self.assertEqual(argv, ["test.py", "sky130A", "--known=x"])
        self.assertEqual(files.keys(), ["gf180mcuD", "units2:sky130A"])
        self.assertEqual(
            dict(files.rlocations),
            {
                "gf180mcuD": "_main/a/gf180mcuD.textproto",
                "units2:sky130A": "_main/a/b=c.textproto",
            },
        )

    def test_malformed(self) -> None:
        for argument in (
            "--parameters-file=sky130A",
            "--parameters-file==x.textproto",
            "--parameters-file=sky130A=",
        ):
            with self.subTest(argument=argument):
                with self.assertRaisesRegex(ValueError, "expected"):
                    built.take([argument])

    def test_the_last_of_a_key_wins(self) -> None:
        # As `bazel run <binary> -- --parameters-file=...` gives it after
        # BUILD's.
        files = built.take(
            ["--parameters-file=sky130A=a", "--parameters-file=sky130A=/b"]
        )
        self.assertEqual(dict(files.rlocations), {"sky130A": "/b"})


class ParameterFilesTest(unittest.TestCase):
    def setUp(self) -> None:
        built.parameter_files.cache_clear()
        self.addCleanup(built.parameter_files.cache_clear)

    def test_takes_them_from_sys_argv_once(self) -> None:
        argv = ["test.py", "--parameters-file=sky130A=_main/a.textproto", "-v"]
        with mock.patch.object(sys, "argv", argv):
            files = built.parameter_files()
            self.assertEqual(sys.argv, ["test.py", "-v"])
            self.assertEqual(dict(files.rlocations), {"sky130A": "_main/a.textproto"})
            # Later calls, as from other modules, get the same files, though
            # sys.argv no longer has them.
            self.assertIs(built.parameter_files(), files)
            self.assertEqual(sys.argv, ["test.py", "-v"])

    def test_takes_requirements_apart(self) -> None:
        built.requirement_files.cache_clear()
        self.addCleanup(built.requirement_files.cache_clear)
        argv = [
            "test.py",
            "--parameters-file=sky130A=_main/p.textproto",
            "--requirements-file=sky130A=_main/r.textproto",
        ]
        with mock.patch.object(sys, "argv", argv):
            requirements = built.requirement_files()
            self.assertEqual(
                sys.argv, ["test.py", "--parameters-file=sky130A=_main/p.textproto"]
            )
            files = built.parameter_files()
            self.assertEqual(sys.argv, ["test.py"])
        self.assertEqual(
            dict(requirements.rlocations), {"sky130A": "_main/r.textproto"}
        )
        self.assertEqual(dict(files.rlocations), {"sky130A": "_main/p.textproto"})
        with self.assertRaisesRegex(built.NotPassedError, "--requirements-file=gf"):
            requirements.path("gf180mcuD")


class ReadTest(unittest.TestCase):
    def test_reads_afresh(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "sky130A.textproto"
            path.write_text("w { um: 2 } l { um: 0.15 }")
            files = built.take([f"--parameters-file=sky130A={path}"])
            self.assertEqual(files.path("sky130A"), path)
            size = files.read("sky130A", MosfetSize)
            self.assertEqual(units.length_nm(size.w), 2000)
            size.w.um = 4
            again = files.read("sky130A", MosfetSize)
            self.assertEqual(units.length_nm(again.w), 2000)

    def test_required_fields_are_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "sky130A.textproto"
            path.write_text("w { um: 2 }")
            files = built.take([f"--parameters-file=sky130A={path}"])
            with self.assertRaisesRegex(parameters.ParameterError, "sky130A.textproto"):
                files.read("sky130A", MosfetSize)

    def test_a_key_not_passed(self) -> None:
        files = built.take(["--parameters-file=sky130A=_main/a.textproto"])
        with self.assertRaises(built.NotPassedError) as raised:
            files.path("gf180mcuD")
        self.assertEqual(
            str(raised.exception),
            "BUILD passes no --parameters-file=gf180mcuD=...; it passes sky130A "
            "(see ic/ledare/built.py)",
        )

    def test_a_file_not_in_the_runfiles(self) -> None:
        files = built.take(["--parameters-file=sky130A=_main/no/such.textproto"])
        with self.assertRaisesRegex(FileNotFoundError, "_main/no/such.textproto"):
            files.path("sky130A")


if __name__ == "__main__":
    unittest.main()
