# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests programs.py: what a program writes that it failed with, raised again
of its class and with its words, a builtin's, a module's and a KeyError of
its key, and a ProgramError of a class that Python doesn't find; and a
program run, the voltage check's (voltages_report.rs), on files that it
can't read and on a command line that it can't, and its temporary
directory removed after."""

from __future__ import annotations

import os
import subprocess
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf.message import DecodeError

from ledare.circuit import circuit_pb2
from ledare.pdk import answers_files
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import PdkError
from ledare.runfiles import own_path
from ledare.signoff import programs
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.voltages import voltages_program


class RaisedTest(unittest.TestCase):
    def test_of_its_class_with_its_words(self) -> None:
        found = programs.raised("ValueError: no figure\nof core, nor why")
        self.assertIs(type(found), ValueError)
        self.assertEqual(str(found), "no figure\nof core, nor why")
        found = programs.raised("ledare.pdk.pdk.PdkError: misplaced")
        self.assertIs(type(found), PdkError)
        self.assertEqual(str(found), "misplaced")
        found = programs.raised("google.protobuf.message.DecodeError: Error parsing")
        self.assertIsInstance(found, DecodeError)
        # Words that hold the separator themselves, to the end.
        self.assertEqual(str(programs.raised("ValueError: a: b: ")), "a: b: ")

    def test_a_class_alone_of_no_args(self) -> None:
        """A class alone, as a traceback writes one raised bare, as `next`
        raises StopIteration: of no args; a line of no class a
        ProgramError."""
        for written in ("StopIteration", "StopIteration\n"):
            with self.subTest(written=written):
                found = programs.raised(written)
                self.assertIs(type(found), StopIteration)
                self.assertEqual(found.args, ())
        self.assertIsInstance(
            programs.raised("Segmentation fault"), programs.ProgramError
        )
        self.assertIsInstance(programs.raised("NoSuchError"), programs.ProgramError)

    def test_a_key_error_of_its_key(self) -> None:
        for written, key in (("KeyError: 'M1'", "M1"), ("KeyError: 32000", 32000)):
            with self.subTest(written=written):
                found = programs.raised(written)
                self.assertIs(type(found), KeyError)
                self.assertEqual(found.args, (key,))
                self.assertEqual(str(found), str(KeyError(key)))

    def test_a_key_error_of_no_literal(self) -> None:
        """A key that no literal writes, as a Rect's: its words as the
        program wrote them, as str() of the Python's KeyError gave them."""
        words = "Rect(x0=1, y0=2, x1=3, y1=4)"
        found = programs.raised(f"KeyError: {words}")
        self.assertIs(type(found), KeyError)
        self.assertEqual(str(found), words)
        # A stand-in of the key, which no process gives another: the one
        # departure of its args.
        self.assertEqual(repr(found.args[0]), words)

    def test_a_decode_error_of_its_fields(self) -> None:
        """A UnicodeDecodeError of one byte and of several, of its codec,
        its place and its reason, of a stand-in object that holds the byte
        that its words name: its str() and its fields the Python's."""
        for data in (b"ab\xff", b"ab\xf0\x9f\x98A"):
            with self.assertRaises(UnicodeDecodeError) as python:
                data.decode("utf-8")
            expected = python.exception
            with self.subTest(words=str(expected)):
                found = programs.raised(f"UnicodeDecodeError: {expected}")
                self.assertIs(type(found), UnicodeDecodeError)
                assert isinstance(found, UnicodeDecodeError)
                self.assertEqual(str(found), str(expected))
                self.assertEqual(
                    (found.encoding, found.start, found.end, found.reason),
                    (expected.encoding, expected.start, expected.end, expected.reason),
                )
                if found.end == found.start + 1:
                    self.assertEqual(
                        found.object[found.start], expected.object[expected.start]
                    )

    def test_an_encode_error_of_its_fields(self) -> None:
        """A UnicodeEncodeError of one character, of each width of its
        escape, and of several, of its codec, its place and its reason, of
        a stand-in str that holds the character that its words name: its
        str() and its fields the Python's, as LVS's program writes one of a
        path whose bytes aren't UTF-8."""
        for text, codec in (
            ("ab\udcff", "utf-8"),
            ("ab\udce2\udc82c", "utf-8"),
            ("aé", "ascii"),
            ("a€", "latin-1"),
            ("a\U0001f600", "latin-1"),
        ):
            with self.assertRaises(UnicodeEncodeError) as python:
                text.encode(codec)
            expected = python.exception
            with self.subTest(words=str(expected)):
                found = programs.raised(f"UnicodeEncodeError: {expected}")
                self.assertIs(type(found), UnicodeEncodeError)
                assert isinstance(found, UnicodeEncodeError)
                self.assertEqual(str(found), str(expected))
                self.assertEqual(
                    (found.encoding, found.start, found.end, found.reason),
                    (expected.encoding, expected.start, expected.end, expected.reason),
                )
                if found.end == found.start + 1:
                    self.assertEqual(
                        found.object[found.start], expected.object[expected.start]
                    )

    def test_a_class_whose_constructor_takes_more(self) -> None:
        """UnicodeTranslateError takes four arguments, of words that name
        none of them: made bare, its args the words."""
        found = programs.raised("UnicodeTranslateError: words")
        self.assertIs(type(found), UnicodeTranslateError)
        self.assertEqual(found.args, ("words",))

    def test_an_os_error_of_its_words(self) -> None:
        """An OSError and its subclasses are constructed directly from their
        Rust `<path>: <io::Error>` or runfiles words."""
        for cls, words in (
            (IsADirectoryError, "/tmp/a dir: Is a directory (os error 21)"),
            (FileNotFoundError, "it's\ufffd: No such file or directory (os error 2)"),
            (PermissionError, 'say "x": Permission denied (os error 13)'),
            (OSError, "Input/output error (os error 5)"),
            (FileNotFoundError, "_main/ledare/pdk/x.binpb is not in the runfiles"),
        ):
            with self.subTest(words=words):
                found = programs.raised(f"{cls.__name__}: {words}")
                self.assertIs(type(found), cls)
                assert isinstance(found, OSError)
                self.assertEqual(str(found), words)
                self.assertEqual(found.args, (words,))

    def test_rust_os_error_and_overlong_errno_are_not_parsed_as_legacy(self) -> None:
        """A Rust `<path>: <words> (os error N)` message whose path starts with
        `[Errno ...]` is kept whole without rebuilding a legacy errno, and an
        overlong errno-like prefix never triggers Python's int-digit limit."""
        for words in (
            "[Errno 123] missing: No such file or directory (os error 2)",
            f"[Errno {'9' * 4301}] missing",
            f"[Errno {'9' * 4301}] missing: File name too long (os error 36)",
        ):
            with self.subTest(words=words[:40]):
                found = programs.raised(f"FileNotFoundError: {words}")
                self.assertIs(type(found), FileNotFoundError)
                assert isinstance(found, FileNotFoundError)
                self.assertEqual(str(found), words)
                self.assertEqual(found.args, (words,))
                self.assertIsNone(found.errno)
                self.assertIsNone(found.filename)

    def test_the_words_with_a_newline_after_or_none(self) -> None:
        """The words run to the end, but the newline that ends a traceback's
        line, which a program may leave out: words that end with a newline
        of their own end with two."""
        self.assertEqual(str(programs.raised("ValueError: words")), "words")
        self.assertEqual(str(programs.raised("ValueError: words\n")), "words")
        self.assertEqual(str(programs.raised("ValueError: a\nb\n\n")), "a\nb\n")

    def test_what_names_no_exception(self) -> None:
        for written in (
            "no colon",
            "NoSuchError: words",
            "ledare.no_such_module.Error: words",
            "str: a class but no exception's",
        ):
            with self.subTest(written=written):
                found = programs.raised(written)
                self.assertIs(type(found), programs.ProgramError)
                self.assertEqual(str(found), written)


class RunTest(unittest.TestCase):
    def _run(self, arguments: list[str]) -> dict[str, bytes]:
        return programs.run(
            voltages_program.PROGRAM,
            arguments,
            {
                "circuit": b"\xff",
                "empty": b"",
                "descriptor": pdk_testing.load(
                    "gf180mcuD"
                ).descriptor.SerializeToString(),
            },
            ["report"],
        )

    def test_a_failure_raised_as_the_program_wrote_it(self) -> None:
        before = set(Path(os.environ["TEST_TMPDIR"]).iterdir())
        with self.assertRaises(DecodeError):
            self._run(
                [
                    "report",
                    "--circuit={circuit}",
                    "--pdk=gf180mcuD",
                    "--descriptor={descriptor}",
                    "--block=//t:b",
                    "--readings={empty}",
                    "--pool-answers={empty}",
                    "--config={empty}",
                    "--report={report}",
                ]
            )
        # Its directory is removed after, failed or not.
        self.assertEqual(set(Path(os.environ["TEST_TMPDIR"]).iterdir()), before)

    def test_a_pdk_that_the_descriptor_isnt(self) -> None:
        """A PDK that the action's descriptor isn't, as pdk.py's `load`
        found no descriptor of its name."""
        with self.assertRaises(FileNotFoundError) as raised:
            self._run(
                [
                    "report",
                    "--circuit={circuit}",
                    "--pdk=review-unknown-pdk",
                    "--descriptor={descriptor}",
                    "--block=//t:b",
                    "--readings={empty}",
                    "--pool-answers={empty}",
                    "--config={empty}",
                    "--report={report}",
                ]
            )
        self.assertEqual(
            str(raised.exception),
            "descriptor of 'review-unknown-pdk' is not in the runfiles; is the "
            "PDK a dependency?",
        )

    def test_a_report_that_cant_be_written(self) -> None:
        """A report's path that is a directory: IsADirectoryError, in
        Python's words."""
        directory = Path(os.environ["TEST_TMPDIR"]) / "a_directory"
        directory.mkdir(exist_ok=True)
        package = circuit_pb2.Package(top="top")
        package.modules.add(name="top").netlist.SetInParent()
        with self.assertRaises(IsADirectoryError) as raised:
            programs.run(
                voltages_program.PROGRAM,
                [
                    "report",
                    "--circuit={circuit}",
                    "--pdk=gf180mcuD",
                    "--descriptor={descriptor}",
                    "--block=//t:b",
                    "--readings={readings}",
                    f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                    f"--config={config_files.voltages('gf180mcuD')}",
                    f"--report={directory}",
                ],
                {
                    "circuit": package.SerializeToString(),
                    # Readings of the program's kind (`PoolReadings.kind`).
                    "readings": PoolReadings(kind="voltages").SerializeToString(),
                    "descriptor": pdk_testing.load(
                        "gf180mcuD"
                    ).descriptor.SerializeToString(),
                },
                [],
            )
        expected = f"{directory}: Is a directory (os error 21)"
        self.assertEqual(str(raised.exception), expected)
        self.assertEqual(raised.exception.args, (expected,))

    def test_a_decode_error_of_the_signoff_programs_manifest(self) -> None:
        """The sign-off program's error on a runfiles manifest that isn't
        UTF-8, via `@rules_rust//rust/runfiles`."""
        program = programs.located(own_path("ledare/toolbox/signoff/program/signoff"))
        pdk_manifest = pdk_testing.manifest_path("gf180mcuD")
        root = Path(os.environ["TEST_TMPDIR"])
        manifest = b"_main/ledare/pdk /tmp\nx \xff\n"
        (root / "MANIFEST").write_bytes(manifest)
        (root / "empty").write_bytes(b"")
        environment = {
            key: value
            for key, value in os.environ.items()
            if key not in ("RUNFILES_DIR", "RUNFILES_MANIFEST_FILE")
        }
        environment["RUNFILES_MANIFEST_FILE"] = str(root / "MANIFEST")
        done = subprocess.run(
            [
                str(program),
                "report",
                f"--cells={root / 'empty'}",
                f"--circuit={root / 'empty'}",
                f"--pdk-manifest={pdk_manifest}",
                f"--config={root / 'empty'}",
                f"--report={root / 'report'}",
            ],
            capture_output=True,
            env=environment,
            check=False,
        )
        self.assertEqual(done.returncode, 1)
        found = programs.raised(done.stderr.decode())
        self.assertIs(type(found), OSError)
        self.assertEqual(str(found), "runfiles: stream did not contain valid UTF-8")

    def test_a_command_line_that_it_cant_read(self) -> None:
        with self.assertRaisesRegex(
            programs.ProgramError,
            "exited with 2:\nusage: voltages_report report [^\n]*\n"
            "voltages_report report: error: missing --circuit, ",
        ) as raised:
            self._run(["report", "--block=//t:b"])
        self.assertEqual(raised.exception.status, 2)

    def test_an_input_given_as_a_files_path(self) -> None:
        """A file's path is passed as it is, and nothing is written of it:
        the program reads the file there."""
        given = Path(os.environ["TEST_TMPDIR"]) / "given_circuit.binpb"
        given.write_bytes(b"\xff")
        with self.assertRaises(DecodeError):
            programs.run(
                voltages_program.PROGRAM,
                [
                    "report",
                    "--circuit={circuit}",
                    "--pdk=gf180mcuD",
                    "--descriptor={descriptor}",
                    "--block=//t:b",
                    "--readings={empty}",
                    "--pool-answers={empty}",
                    "--config={empty}",
                    "--report={report}",
                ],
                {
                    "circuit": given,
                    "empty": b"",
                    "descriptor": pdk_testing.load(
                        "gf180mcuD"
                    ).descriptor.SerializeToString(),
                },
                ["report"],
            )
        self.assertEqual(given.read_bytes(), b"\xff")

    def test_a_key_error_of_a_str_key_through_a_program(self) -> None:
        """The voltage program's KeyError of a module that its circuit lacks,
        raised again of the module's name, a str, however it reads as a
        literal: "32000" and "None" too."""
        pdk = pdk_testing.load("gf180mcuD")
        for name in ("lost", "32000", "None", "it's"):
            package = circuit_pb2.Package(top="top")
            package.modules.add(name="top").netlist.instances.add(
                name="X1", module=name
            )
            with self.subTest(name=name):
                with self.assertRaises(KeyError) as raised:
                    programs.run(
                        voltages_program.PROGRAM,
                        [
                            "report",
                            "--circuit={circuit}",
                            "--pdk=gf180mcuD",
                            "--descriptor={descriptor}",
                            "--block=//t:b",
                            "--readings={readings}",
                            f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                            f"--config={config_files.voltages('gf180mcuD')}",
                            "--report={report}",
                        ],
                        {
                            "circuit": package.SerializeToString(),
                            "descriptor": pdk.descriptor.SerializeToString(),
                            # Readings of the program's kind, which it holds
                            # to its own before it reads the circuit.
                            "readings": PoolReadings(
                                kind="voltages"
                            ).SerializeToString(),
                        },
                        ["report"],
                    )
                self.assertEqual(raised.exception.args, (name,))
                self.assertEqual(str(raised.exception), str(KeyError(name)))

    def test_a_program_found_once_for_each_runfiles(self) -> None:
        """A program is looked for once for each runfiles that the
        environment names; a lookup that failed isn't kept."""
        programs._located.cache_clear()
        real = programs.runfiles.Create
        with mock.patch.object(programs.runfiles, "Create", side_effect=real) as create:
            programs.located(voltages_program.PROGRAM)
            programs.located(voltages_program.PROGRAM)
            self.assertEqual(create.call_count, 1)
            with mock.patch.dict(
                os.environ, {"RUNFILES_DIR": os.environ.get("RUNFILES_DIR", "") + "/."}
            ):
                programs.located(voltages_program.PROGRAM)
            self.assertEqual(create.call_count, 2)
            for _ in range(2):
                with self.assertRaises(programs.ProgramError):
                    programs.located("_main/ledare/signoff/no_such_program")
            self.assertEqual(create.call_count, 4)

    def test_a_program_that_isnt_there(self) -> None:
        with self.assertRaisesRegex(programs.ProgramError, "is not in the runfiles"):
            programs.run("_main/ledare/signoff/no_such_program", [], {}, [])


if __name__ == "__main__":
    unittest.main()
