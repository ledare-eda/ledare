"""Holds the sign-off program in Rust (program.rs, main.rs), run as the action
runs it, a process on files, to main.py's `main`, `measure` and
`measure_circuit`, until step 15g6b of proposals/layout_in_rust.md deletes
main.py: every conformance fixture's report the same bytes on both PDKs, by
each PDK's answers file; each fixture's circuit's alone the same; and an
error that main.py let through, the program's, with status 1, in the class
and the words that Python raised, of the same command line."""

from __future__ import annotations

import io
import os
import shutil
import subprocess
import tempfile
import traceback
import unittest
from collections.abc import Iterator, Sequence
from contextlib import contextmanager, redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import model_bins, pdk_pb2, signoff_answers, signoff_answers_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import fixtures, main, report_pb2

PDKS = ("gf180mcuD", "sky130A")


def _runfile(path: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    located = found.Rlocation(path)
    assert located is not None
    return Path(located)


PROGRAM = _runfile("_main/ledare/signoff/program/signoff")


# Each PDK's answers file, found before a test stages runfiles of its own.
ANSWERS = {
    pdk: _runfile(f"_main/ledare/pdk/{pdk}_signoff_answers.binpb") for pdk in PDKS
}


def _answers(pdk: str) -> Path:
    return ANSWERS[pdk]


def _run(command: str, files: dict[str, bytes], pdk: str) -> tuple[bytes | None, str]:
    """The report that the program writes of `files` on `pdk`, or None and
    what it says on its error, which ends it with status 1."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        where = Path(directory)
        argv = [str(PROGRAM), command]
        for name, data in files.items():
            (where / name).write_bytes(data)
            argv.append(f"--{name}={where / name}")
        report = where / "report"
        argv += [f"--pdk={pdk}", f"--answers={_answers(pdk)}", f"--report={report}"]
        done = subprocess.run(argv, capture_output=True, check=False)
        if done.returncode == 0:
            return report.read_bytes(), ""
        assert done.returncode == 1, (done.returncode, done.stderr)
        return None, done.stderr.decode()


def _varint(value: int) -> bytes:
    written = bytearray()
    while value >= 0x80:
        written.append(value & 0x7F | 0x80)
        value >>= 7
    written.append(value)
    return bytes(written)


def _field(number: int, data: bytes) -> bytes:
    return _varint(number << 3 | 2) + _varint(len(data)) + data


def _number(message: type[Message], name: str) -> int:
    """The number of `message`'s field `name`."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return descriptor.fields_by_name[name].number


# What a command line gives: the report's bytes, or the status and the last
# line of the error.
Given = bytes | tuple[int, str] | None


@contextmanager
def _runfiles_of(descriptors: dict[str, bytes]) -> Iterator[Path]:
    """Runfiles of their own, the program's and main.py's, by RUNFILES_DIR:
    each PDK's descriptor and models' bins, and `descriptors` by their
    names."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        pdks = Path(directory) / "_main/ledare/pdk"
        pdks.mkdir(parents=True)
        for name in PDKS:
            for suffix in (".binpb", "_model_bins.binpb"):
                copied = _runfile(f"_main/ledare/pdk/{name}{suffix}").read_bytes()
                (pdks / f"{name}{suffix}").write_bytes(copied)
        for name, data in descriptors.items():
            (pdks / f"{name}.binpb").write_bytes(data)
        environment = {
            k: v for k, v in os.environ.items() if k != "RUNFILES_MANIFEST_FILE"
        }
        environment["RUNFILES_DIR"] = directory
        with mock.patch.dict(os.environ, environment, clear=True):
            pdk_lib.load.cache_clear()
            model_bins.load.cache_clear()
            try:
                yield pdks
            finally:
                pdk_lib.load.cache_clear()
                model_bins.load.cache_clear()


def _both(argv: Sequence[str | bytes], report: Path) -> tuple[Given, Given]:
    """What main.py's `main` and the program each give of `argv`, the
    report's bytes, or the status and the last line of the error: Python's
    traceback's, and the program's stderr; or, of a command line that the
    parser ends, its status alone, 0 of the help and 2 of a refusal, whose
    words are each parser's own."""

    def given() -> Given:
        if report.exists():
            found = report.read_bytes()
            report.unlink()
            return found
        return None

    pdk_lib.load.cache_clear()
    model_bins.load.cache_clear()
    try:
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            main.main([os.fsdecode(a) for a in argv])
        python: Given = given()
    except SystemExit as ended:
        assert isinstance(ended.code, int)
        python = (ended.code, "")
    except Exception as error:  # noqa: BLE001
        python = (1, traceback.format_exception_only(error)[-1])
    done = subprocess.run([PROGRAM, *argv], capture_output=True, check=False)
    if done.returncode == 2:
        rust: Given = (2, "")
    elif done.returncode:
        rust = (done.returncode, done.stderr.decode())
    else:
        rust = given()
        if rust is None:
            rust = (0, "")
    return python, rust


class ProgramTest(unittest.TestCase):
    def setUp(self) -> None:
        self.where = Path(
            tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR"))  # removed below
        )
        self.addCleanup(shutil.rmtree, self.where)
        self.pdk = pdk_lib.load("gf180mcuD")
        self.fixture = fixtures.FIXTURES["tap_distance"](self.pdk)

    def _argv(
        self,
        cells: bytes | None = None,
        circuit: bytes | None = None,
        answers: bytes | None = None,
        pdk: str = "gf180mcuD",
        paths: dict[str, str | bytes] | None = None,
    ) -> list[str | bytes]:
        """The command line of a report, of these files' bytes or the
        fixture's, and of `paths` in place of their files' and the report's:
        a str the path, bytes the whole argument."""
        paths = paths or {}
        files = {
            "cells": cells
            if cells is not None
            else self.fixture.cell.library("gf180mcuD").SerializeToString(),
            "circuit": circuit
            if circuit is not None
            else self.fixture.circuit.SerializeToString(),
            "answers": answers
            if answers is not None
            else _answers("gf180mcuD").read_bytes(),
        }
        argv: list[str | bytes] = ["report"]
        for name, data in files.items():
            (self.where / name).write_bytes(data)
            given = paths.get(name, str(self.where / name))
            argv.append(given if isinstance(given, bytes) else f"--{name}={given}")
        report = paths.get("report", str(self.where / "report"))
        argv.append(report if isinstance(report, bytes) else f"--report={report}")
        argv.insert(3, f"--pdk={pdk}")
        return argv

    def assertSame(
        self, argv: Sequence[str | bytes], report: Path | None = None
    ) -> Given:
        python, rust = _both(argv, report or self.where / "report")
        self.assertEqual(rust, python)
        return python

    def test_every_fixture_s_report_is_main_s(self) -> None:
        for pdk_name in PDKS:
            pdk = pdk_lib.load(pdk_name)
            filled = signoff_answers.read(_answers(pdk_name))
            for name, make in fixtures.FIXTURES.items():
                with self.subTest(pdk_name, fixture=name):
                    fixture = make(pdk)
                    library = fixture.cell.library(pdk_name)
                    expected = main.measure(
                        library, fixture.circuit, pdk, filled=filled
                    )
                    found, said = _run(
                        "report",
                        {
                            "cells": library.SerializeToString(),
                            "circuit": fixture.circuit.SerializeToString(),
                        },
                        pdk_name,
                    )
                    self.assertEqual(said, "")
                    self.assertEqual(
                        found, expected.SerializeToString(deterministic=True)
                    )

    def test_a_circuit_s_report_alone_is_main_s(self) -> None:
        for pdk_name in PDKS:
            pdk = pdk_lib.load(pdk_name)
            for name in (
                "well_bias",
                "device_sizes",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ):
                with self.subTest(pdk_name, fixture=name):
                    circuit = fixtures.FIXTURES[name](pdk).circuit
                    expected = main.measure_circuit(circuit, pdk)
                    found, said = _run(
                        "circuit", {"circuit": circuit.SerializeToString()}, pdk_name
                    )
                    self.assertEqual(said, "")
                    self.assertEqual(
                        found, expected.SerializeToString(deterministic=True)
                    )

    def test_an_error_crosses_in_python_s_class_and_words(self) -> None:
        """A circuit of another top than the cells': main.py's ValueError,
        and the program's, `<class>: <words>`, with status 1."""
        other = circuit_pb2.Package()
        other.CopyFrom(self.fixture.circuit)
        other.top = "another"
        found = self.assertSame(self._argv(circuit=other.SerializeToString()))
        self.assertEqual(
            found,
            (
                1,
                f"ValueError: the cells are of {self.fixture.circuit.top}, the circuit of another\n",
            ),
        )

    def test_the_first_of_competing_errors_is_main_s(self) -> None:
        """Each file read and refused where main.py read it: the cells
        before the circuit, the descriptor before the answers, the answers
        before the tops are compared."""
        other = circuit_pb2.Package()
        other.CopyFrom(self.fixture.circuit)
        other.top = "another"
        for label, argv in (
            ("cells, circuit", self._argv(cells=b"\x0a", circuit=b"\x0a")),
            ("descriptor, answers", self._argv(pdk="missing", answers=b"\x0a")),
            (
                "answers, tops",
                self._argv(answers=b"\x0a", circuit=other.SerializeToString()),
            ),
        ):
            with self.subTest(label):
                found = self.assertSame(argv)
                self.assertIsInstance(found, tuple)

    def test_a_command_line_is_read_as_main_s_parser_reads_it(self) -> None:
        """Each line as main.py's argparse parser reads it: an option's value
        after an `=` or as the next argument, the last of an option given
        twice, an option by a prefix of its name alone; and refused where
        it refuses, with status 2: an unknown option, an ambiguous prefix,
        an option required or its value missing, and what follows a `--`;
        the help with status 0. Each line's files are the fixture's, a
        missing one where a value that the parser reads would show."""
        line = self._argv()
        full = [str(a) for a in line[1:]]
        value = {a.split("=", 1)[0][2:]: a.split("=", 1)[1] for a in full}
        missing = str(self.where / "missing")
        spaced = [
            part for name, given in value.items() for part in (f"--{name}", given)
        ]
        cases = {
            "spaced": ["report", *spaced],
            "the last given": ["report", f"--cells={missing}", *full],
            "the last given missing": ["report", *full, f"--cells={missing}"],
            "prefixes": ["report", *(f"--{n[:3]}={v}" for n, v in value.items())],
            "prefixes spaced": [
                "report",
                *(p for n, v in value.items() for p in (f"--{n[:3]}", v)),
            ],
            "ambiguous": ["report", "--c=x", *full],
            "ambiguous before the help": ["report", "--c", "-h"],
            "every option's prefix": ["report", "--=x", *full],
            "unknown": ["report", *full, "--bogus"],
            "unknown of a space": ["report", *full, "--x=y z"],
            "unknown short": ["report", "-c", "x", *full],
            "another case": ["report", "--CELLS=x", *full[1:]],
            "an argument": ["report", *full, "extra"],
            "required": ["report", *full[1:]],
            "no value": ["report", *full, "--cells"],
            "an option as the value": ["report", "--cells", "--circuit", *full],
            "a short option as the value": ["report", "--cells", "-x", *full[1:]],
            "a dash as the value": ["report", "--cells", "-", *full[1:]],
            "a negative number as the value": ["report", "--cells", "-5", *full[1:]],
            "a decimal as the value": ["report", "--cells", "-.5", *full[1:]],
            "a negative number of a newline": ["report", "--cells", "-5\n", *full[1:]],
            "a negative number in other digits": [
                "report",
                "--cells",
                "-\u0663",
                *full[1:],
            ],
            "a value of a space": ["report", "--cells", "--x y", *full[1:]],
            "an empty value": ["report", "--cells=", *full[1:]],
            "a value after an =": ["report", "--cells=a=b", *full[1:]],
            "a -- as the value": ["report", "--cells", "--", "x", *full[1:]],
            "after a --": ["report", *full, "--", "x"],
            "a -- last": ["report", *full, "--"],
            "a -- before the command": ["--", *line],
            "a -- before the help": ["--", "-h"],
            "no command": [],
            "another command": ["rep", *full],
            "unknown before the command": ["--bogus", *line],
            "the help": ["-h"],
            "the help's prefix": ["--he"],
            "the command's help": ["report", "-h"],
            "the help after an unknown": ["--bogus", "report", "-h"],
            "the help of a value": ["report", "--help=x"],
            "the help of a short value": ["report", "-h=x"],
            "the help twice": ["report", "-hh"],
            "the help of a tail": ["report", "-hx"],
            "the help of a dash's tail": ["report", "-h-x"],
            "the help as a value": ["report", "--cells", "-h", *full[1:]],
            "the help after values": ["report", *full, "-h"],
        }
        for label, argv in cases.items():
            with self.subTest(label):
                self.assertSame(argv)

    def test_a_command_line_it_does_not_read_ends_it_with_status_2(self) -> None:
        for argv in (
            [],
            ["measure"],
            ["report", "--cells=x"],
            ["report", "--nothing=x"],
        ):
            with self.subTest(argv):
                done = subprocess.run(
                    [PROGRAM, *argv], capture_output=True, check=False
                )
                self.assertEqual(done.returncode, 2)
                self.assertIn(b"usage: signoff report", done.stderr)

    def test_a_report_of_errors_unchecked_hazards_and_fills_is_main_s(self) -> None:
        """A layout whose fingers aren't the circuit's: the checks that read
        them errored; a hazard answered as unchecked; fills of an errored
        check, of an unchecked hazard and of no hazard of the catalogue."""
        library = self.fixture.cell.library(self.pdk.name)
        for cell in library.cells:
            if cell.HasField("geometry"):
                kept = [s for s in cell.geometry.shapes if s.layer != "poly"]
                del cell.geometry.shapes[:]
                cell.geometry.shapes.extend(kept)
        changed = signoff_answers_pb2.SignoffAnswers.FromString(
            _answers("gf180mcuD").read_bytes()
        )
        changed.answers.tap_contacts.limits.SetInParent()
        changed.answers.butted_taps.unchecked.reason = "Unchecked by the test."
        changed.fills.add(hazard="tap_contacts", estimate="errored", held=-2)
        changed.fills.add(hazard="butted_taps", estimate="unchecked", held=89)
        changed.fills.add(hazard="absent", estimate="absent", held=91)
        found = self.assertSame(
            self._argv(
                cells=library.SerializeToString(), answers=changed.SerializeToString()
            )
        )
        assert isinstance(found, bytes)
        report = report_pb2.SignoffReport.FromString(found)
        self.assertIn("tap_contacts", [e.hazard for e in report.errors])
        self.assertIn("butted_taps", [u.hazard for u in report.unchecked])
        self.assertIn(
            ("tap_contacts", 0), [(e.hazard, e.held) for e in report.estimated]
        )

    def test_a_circuit_of_its_fields_in_another_order_reports_the_same(self) -> None:
        """A circuit whose top comes first: protobuf decodes the same
        message, of which main.py wrote its report, and so does the
        program."""
        top = _number(circuit_pb2.Package, "top")
        rest = circuit_pb2.Package()
        rest.CopyFrom(self.fixture.circuit)
        rest.ClearField("top")
        permuted = (
            _field(top, self.fixture.circuit.top.encode()) + rest.SerializeToString()
        )
        self.assertEqual(circuit_pb2.Package.FromString(permuted), self.fixture.circuit)
        self.assertIsInstance(self.assertSame(self._argv(circuit=permuted)), bytes)

    def test_a_descriptor_of_a_rule_given_twice_reports_the_same(self) -> None:
        """A descriptor whose layout rule is given twice, the same value:
        protobuf decodes the same message, of which main.py wrote its
        report, and so does the program, on a fixture of resistors, whose
        check reads the rules."""
        resistor = fixtures.FIXTURES["routing_over_resistors"](self.pdk)
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        rule = _number(pdk_pb2.LayoutRules, "relaxed_line_width_percent")
        self.assertNotEqual(descriptor.layout.relaxed_line_width_percent, 0)
        scalar = _varint(rule << 3) + _varint(
            descriptor.layout.relaxed_line_width_percent
        )
        rules = descriptor.layout.SerializeToString()
        descriptor.ClearField("layout")
        layout = _number(pdk_pb2.Pdk, "layout")
        twice = descriptor.SerializeToString() + _field(layout, scalar + rules + scalar)
        self.assertEqual(pdk_pb2.Pdk.FromString(twice), self.pdk.descriptor)
        with _runfiles_of({"gf180mcuD": twice}):
            found = self.assertSame(
                self._argv(
                    cells=resistor.cell.library(self.pdk.name).SerializeToString(),
                    circuit=resistor.circuit.SerializeToString(),
                )
            )
        self.assertIsInstance(found, bytes)

    def test_a_pdk_is_found_as_rlocation_finds_it(self) -> None:
        """A name of a `..` or a doubled slash refused, as rules_python
        refuses it; and the models' bins of the PDK that a descriptor names,
        whatever its file's name."""
        descriptor = self.pdk.descriptor.SerializeToString()
        with _runfiles_of({"alias": descriptor}) as pdks:
            (pdks / "subdir").mkdir()
            for name in (
                "subdir/../gf180mcuD",
                "..",
                "subdir//missing",
                "subdir/missing",
            ):
                with self.subTest(name):
                    found = self.assertSame(self._argv(pdk=name))
                    self.assertIsInstance(found, tuple)
            with self.subTest("alias"):
                self.assertIsInstance(self.assertSame(self._argv(pdk="alias")), bytes)
            bins = pdks / "gf180mcuD_model_bins.binpb"
            bins.unlink()
            bins.mkdir()
            with self.subTest("bins a directory"):
                found = self.assertSame(self._argv())
                assert isinstance(found, tuple)
                self.assertEqual(found[0], 1)
                self.assertTrue(found[1].startswith("IsADirectoryError: "))
            bins.rmdir()
            with self.subTest("no bins"):
                found = self.assertSame(self._argv())
                assert isinstance(found, tuple)
                self.assertIn(
                    "model bins are //ledare/pdk:gf180mcuD_model_bins", found[1]
                )

    def test_a_manifest_is_read_as_the_runfiles_library_reads_it(self) -> None:
        """A manifest that names the PDKs' directory, by RUNFILES_MANIFEST_FILE:
        read whole, each line once decoded, and bytes that aren't UTF-8
        refused in CPython's words, of their place in the chunk of 8,192
        bytes that they are decoded of."""
        with _runfiles_of({}) as pdks:
            mapping = f"_main/ledare/pdk {pdks}\n".encode()
            cut = (mapping + b"a ").ljust(8191, b"a") + "\u20ac\n b \u00ff".encode()
            for label, manifest in (
                ("valid", mapping),
                ("an invalid start byte", mapping + b"x \xff\n"),
                ("an invalid continuation byte", mapping + b"x \xf0\x9f\x98A\n"),
                ("a sequence cut by the end", mapping + b"x \xe2\x82"),
                (
                    "a line's error first",
                    (mapping + b"alone\n").ljust(9000, b"a") + b" \xff\n",
                ),
                ("a sequence cut by a chunk", cut + b"\xff\n"),
                ("a later chunk", mapping + "a \u00e9\n".encode() * 5000 + b"\xff"),
            ):
                with self.subTest(label):
                    listed = self.where / "MANIFEST"
                    listed.write_bytes(manifest)
                    with mock.patch.dict(
                        os.environ, {"RUNFILES_MANIFEST_FILE": str(listed)}
                    ):
                        found = self.assertSame(self._argv())
                    if label == "valid":
                        self.assertIsInstance(found, bytes)
                    else:
                        self.assertIsInstance(found, tuple)

    def test_a_runfile_that_the_system_refuses_is_python_s_error(self) -> None:
        """A descriptor under a directory that may not be searched:
        `Path.exists()` raises the PermissionError, which isn't missing."""
        with _runfiles_of({}) as pdks:
            locked = pdks / "locked"
            locked.mkdir()
            (locked / "gf180mcuD.binpb").write_bytes(
                self.pdk.descriptor.SerializeToString()
            )
            locked.chmod(0)
            try:
                if os.access(locked / "gf180mcuD.binpb", os.F_OK):
                    self.skipTest("this user may search every directory")
                found = self.assertSame(self._argv(pdk="locked/gf180mcuD"))
            finally:
                locked.chmod(0o700)
        assert isinstance(found, tuple)
        self.assertTrue(found[1].startswith("PermissionError: [Errno 13]"), found)

    def test_a_file_s_path_is_python_s(self) -> None:
        """A path as `pathlib.Path` takes it and the system's error of it in
        Python's class, of bytes that aren't UTF-8 as `os.fsdecode` decodes
        them."""
        (self.where / "a file").write_bytes(b"")
        through = self.where / "a file" / "report"
        undecodable = os.fsencode(self.where) + b"/report\xff"
        missing = os.fsencode(self.where) + b"/missing\xff/report"
        for label, argv, report in (
            ("through a file", self._argv(paths={"report": str(through)}), through),
            ("empty", self._argv(paths={"cells": ""}), self.where / "report"),
            (
                "undecodable",
                self._argv(paths={"report": b"--report=" + undecodable}),
                Path(os.fsdecode(undecodable)),
            ),
            (
                "missing",
                self._argv(paths={"report": b"--report=" + missing}),
                Path(os.fsdecode(missing)),
            ),
        ):
            with self.subTest(label):
                self.assertSame(argv, report)


if __name__ == "__main__":
    unittest.main()
