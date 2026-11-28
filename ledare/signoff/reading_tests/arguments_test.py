"""Tests of what a block's arguments say, as the tests' program's `arguments`
mode reads them for the Python that reads them (arguments.py): each kind in
its arguments' order, the opt-outs of a listing and of a child's, and each
refusal in listing.py's class and words."""

from __future__ import annotations

import errno
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.signoff.reading_tests import arguments


def _directory() -> Path:
    return Path(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))


def _takes_undecodable_names(directory: bytes) -> bool:
    """Whether the file system takes, in `directory`, a name that holds a
    byte of no UTF-8, found by making one. Linux's file systems take any
    bytes, so there a refusal fails the test rather than skipping its case,
    which a skip's pass would hide. Elsewhere a refusal is the name's
    encoding only where an ASCII name in the same place is made and the
    other is refused with EPERM, as APFS refuses it, or EILSEQ, as a file
    system that holds names to UTF-8 does; any other error is raised."""
    plain = directory + b"/probe-ascii"
    os.mkdir(plain)
    os.rmdir(plain)
    undecodable = directory + b"/probe-\xff"
    try:
        os.mkdir(undecodable)
    except OSError as refused:
        if sys.platform.startswith("linux"):
            raise
        if refused.errno in (errno.EPERM, errno.EILSEQ):
            return False
        raise
    os.rmdir(undecodable)
    return True


class ArgumentsTest(unittest.TestCase):
    def test_the_estimates_and_figures_in_their_order(self) -> None:
        self.assertEqual(
            list(arguments.declined(["b|why b", "a|why a"]).items()),
            [("b", "why b"), ("a", "why a")],
        )
        self.assertEqual(
            arguments.overridden(["gf|e|ours", "sky|e|theirs", "gf|f|more"]),
            {"gf": {"e": "ours", "f": "more"}, "sky": {"e": "theirs"}},
        )
        self.assertEqual(
            arguments.transient_figures(["gf|io|1.5|0.25|the pads|ring"]),
            {"gf": {"io": arguments.TransientFigure(1.5, 0.25, "the pads|ring")}},
        )
        self.assertEqual(arguments.declined([]), {})

    def test_a_refusal_is_listing_s(self) -> None:
        with self.assertRaisesRegex(
            ValueError, r"^could not convert string to float: 'x'$"
        ):
            arguments.transient_figures(["gf|io|x|1|w"])
        with self.assertRaises(ValueError):
            arguments.declined(["nobar"])

    def test_the_opt_outs_of_a_listing_and_of_a_child(self) -> None:
        directory = Path(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))
        listing = directory / "opted_out.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration", unchecked_why="no layout"
            ).SerializeToString()
        )
        self.assertEqual(
            arguments.opted_out([f"electromigration|{listing}"], ("electromigration",)),
            {"electromigration": "no layout"},
        )
        self.assertEqual(
            arguments.children_opted_out(
                [f"//a:b|electromigration|{listing}"], ("electromigration",)
            ),
            {"//a:b": {"electromigration": "no layout"}},
        )
        # A check that the caller doesn't read, refused in listing.py's
        # words, which end in a space.
        with self.assertRaises(ValueError) as raised:
            arguments.opted_out([f"electromigration|{listing}"], ())
        self.assertTrue(
            str(raised.exception).endswith("it reads "), str(raised.exception)
        )
        with self.assertRaises(ValueError):
            arguments.opted_out(
                ["electromigration|_main/no/listing"], ("electromigration",)
            )

    def test_a_reason_of_any_length_or_character(self) -> None:
        # More than an argument of the command line may hold, and a NUL,
        # which none may, as listing.py kept them.
        long = "x" * 131_072
        self.assertEqual(arguments.declined([f"e|{long}"]), {"e": long})
        self.assertEqual(arguments.declined(["e|a\0b"]), {"e": "a\0b"})
        self.assertEqual(
            arguments.overridden(["gf|e|a\nb\rc"]), {"gf": {"e": "a\nb\rc"}}
        )

    def test_a_refusal_of_several_lines_in_its_words(self) -> None:
        for given in ("a\nb", "a\rb", "a\r\nb\n"):
            with self.assertRaises(ValueError) as raised:
                arguments.declined([given])
            self.assertEqual(
                str(raised.exception),
                f"--declined-estimate={given} isn't <estimate>|<why>",
            )

    def test_a_listing_s_refusal_from_its_cause(self) -> None:
        corrupt = _directory() / "corrupt.binpb"
        corrupt.write_bytes(b"\x0a\xff")
        missing = "_main/no/listing"
        for read in (
            lambda listed: arguments.opted_out([listed], ("electromigration",)),
            lambda listed: arguments.children_opted_out(
                [f"//a:b|{listed}"], ("electromigration",)
            ),
        ):
            with self.assertRaises(ValueError) as raised:
                read(f"electromigration|{missing}")
            self.assertEqual(
                str(raised.exception),
                f"cannot read CheckExceptions for electromigration from {missing}: "
                f"{missing} is not in the runfiles",
            )
            cause = raised.exception.__cause__
            self.assertIs(type(cause), FileNotFoundError)
            self.assertEqual(str(cause), f"{missing} is not in the runfiles")
            self.assertTrue(raised.exception.__suppress_context__)
            with self.assertRaises(ValueError) as raised:
                read(f"electromigration|{corrupt}")
            self.assertTrue(
                str(raised.exception).startswith(
                    "corrupt CheckExceptions for electromigration in "
                ),
                str(raised.exception),
            )
            cause = raised.exception.__cause__
            self.assertIs(type(cause), DecodeError)
            self.assertEqual(str(raised.exception).rpartition(": ")[2], str(cause))

    def test_the_program_of_the_helper_s_own_repository(self) -> None:
        # Of Ledare as a module of another's build, the program is in its
        # repository's runfiles, not in the main repository's: a manifest
        # of it there alone.
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation("_main/ledare/signoff/reading_tests/reading")
        assert program is not None
        manifest = _directory() / "other_repository.manifest"
        manifest.write_text(f"mic+/ledare/signoff/reading_tests/reading {program}\n")
        environment = {
            name: value
            for name, value in os.environ.items()
            if name not in ("RUNFILES_DIR", "RUNFILES_MANIFEST_FILE")
        }
        environment["RUNFILES_MANIFEST_FILE"] = str(manifest)
        with (
            mock.patch.dict(os.environ, environment, clear=True),
            mock.patch.object(arguments, "_repository", lambda: "mic+"),
        ):
            self.assertEqual(arguments.declined(["e|w"]), {"e": "w"})
        # Of the main repository, its canonical name the runfiles' "_main".
        self.assertEqual(arguments._repository(), "")
        self.assertEqual(
            arguments._program(""), "_main/ledare/signoff/reading_tests/reading"
        )
        self.assertEqual(
            arguments._program("mic+"), "mic+/ledare/signoff/reading_tests/reading"
        )

    def test_a_lone_surrogate_as_listing_read_it(self) -> None:
        # A str's code points, a lone surrogate among them, read as
        # listing.py read them, and refused in their place in the order.
        self.assertEqual(arguments.declined(["e|\udcff"]), {"e": "\udcff"})
        self.assertEqual(arguments.declined(["\ud800|w"]), {"\ud800": "w"})
        self.assertEqual(arguments.overridden(["gf|e|\udfff"]), {"gf": {"e": "\udfff"}})
        with self.assertRaises(ValueError) as raised:
            arguments.declined(["bad_first", "e|\ud800"])
        self.assertEqual(
            str(raised.exception),
            "--declined-estimate=bad_first isn't <estimate>|<why>",
        )
        with self.assertRaises(ValueError) as raised:
            arguments.declined(["a\ud800"])
        self.assertEqual(
            str(raised.exception),
            "--declined-estimate=a\ud800 isn't <estimate>|<why>",
        )

    def test_a_listing_s_os_error_of_its_fields(self) -> None:
        # A listing that is a directory: from the IsADirectoryError of its
        # read, of its errno, its words and its file, raised in its handler.
        directory = _directory() / "a_directory"
        directory.mkdir(exist_ok=True)
        with self.assertRaises(ValueError) as raised:
            arguments.opted_out(
                [f"electromigration|{directory}"], ("electromigration",)
            )
        cause = raised.exception.__cause__
        self.assertIs(type(cause), IsADirectoryError)
        assert isinstance(cause, OSError)
        self.assertEqual(
            (cause.errno, cause.strerror, cause.filename),
            (21, "Is a directory", str(directory)),
        )
        self.assertIs(raised.exception.__context__, cause)
        self.assertEqual(
            str(raised.exception),
            f"cannot read CheckExceptions for electromigration from {directory}: "
            f"{cause}",
        )
        # One that the runfiles don't hold, of no errno, as listing.py's own.
        with self.assertRaises(ValueError) as raised:
            arguments.opted_out(
                ["electromigration|_main/no/listing"], ("electromigration",)
            )
        cause = raised.exception.__cause__
        assert isinstance(cause, OSError)
        self.assertIs(type(cause), FileNotFoundError)
        self.assertEqual((cause.errno, cause.filename), (None, None))
        self.assertIs(raised.exception.__context__, cause)

    def test_a_failed_program_by_its_own_words(self) -> None:
        # A program that failed after writing part of its file: its own
        # words, not the part's.
        def failed(
            command: list[str], **_: object
        ) -> subprocess.CompletedProcess[bytes]:
            out = next(a for a in command if a.startswith("--out="))
            Path(out.removeprefix("--out=")).write_bytes(b"\x0a\x05\x0a")
            return subprocess.CompletedProcess(
                command, 1, b"", b"OSError: [Errno 27] File too large\n"
            )

        with mock.patch.object(arguments.subprocess, "run", failed):
            with self.assertRaises(RuntimeError) as raised:
                arguments.declined(["e|w"])
        self.assertIn("OSError: [Errno 27] File too large", str(raised.exception))

    def test_a_relative_runfiles_manifest(self) -> None:
        # A RUNFILES_MANIFEST_FILE relative to the caller's directory, of
        # absolute paths: the program, which runs elsewhere, reads it as the
        # caller saw it.
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation("_main/ledare/signoff/reading_tests/reading")
        assert program is not None
        listing = _directory() / "relative_manifest.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration", unchecked_why="no layout"
            ).SerializeToString()
        )
        manifest = _directory() / "relative.manifest"
        manifest.write_text(
            f"_main/ledare/signoff/reading_tests/reading {program}\n"
            f"_main/fixture/listing {listing}\n"
        )
        environment = {
            name: value
            for name, value in os.environ.items()
            if name not in ("RUNFILES_DIR", "RUNFILES_MANIFEST_FILE")
        }
        environment["RUNFILES_MANIFEST_FILE"] = os.path.relpath(manifest)
        with mock.patch.dict(os.environ, environment, clear=True):
            self.assertEqual(
                arguments.opted_out(
                    ["electromigration|_main/fixture/listing"], ("electromigration",)
                ),
                {"electromigration": "no layout"},
            )

    def test_a_temporary_directory_of_any_name(self) -> None:
        # A TMPDIR whose name isn't UTF-8, as a system's may be: the mode's
        # files named in it, as listing.py read them in process.
        root = os.fsencode(_directory())
        if not _takes_undecodable_names(root):
            self.skipTest(
                "the file system refuses a name that isn't UTF-8, as APFS does, "
                "where Linux's take any bytes, and takes an ASCII one"
            )
        undecodable = root + b"/arguments-\xff"
        os.makedirs(undecodable, exist_ok=True)
        listing = _directory() / "tmpdir.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(check="postlayout").SerializeToString()
        )
        with mock.patch.object(tempfile, "tempdir", os.fsdecode(undecodable)):
            self.assertEqual(arguments.declined(["e|w"]), {"e": "w"})
            self.assertEqual(
                arguments.listed_entries([f"postlayout|{listing}"], ("postlayout",)),
                {"postlayout": {}},
            )

    def test_a_listing_s_os_error_of_its_lookup(self) -> None:
        # A listing's name too long for the file system: the OSError of
        # `Path.exists`, of its errno, its words and its file, as listing.py
        # raised it from.
        listing = str(_directory() / ("a" * 256))
        with self.assertRaises(ValueError) as raised:
            arguments.opted_out([f"electromigration|{listing}"], ("electromigration",))
        cause = raised.exception.__cause__
        assert isinstance(cause, OSError)
        self.assertEqual(
            (type(cause), cause.errno, cause.strerror, cause.filename),
            (OSError, errno.ENAMETOOLONG, os.strerror(errno.ENAMETOOLONG), listing),
        )

    def test_one_launch_of_every_kind_and_none_of_none(self) -> None:
        # The declines, the overrides and the entries of one call in one
        # run of the program; none of a call that gives none of them.
        run = subprocess.run
        launched: list[list[str]] = []

        def counted(
            command: list[str], **kwargs: Any
        ) -> subprocess.CompletedProcess[bytes]:
            launched.append(command)
            return run(command, **kwargs)

        listing = _directory() / "one_launch.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="postlayout",
                items=[exceptions_pb2.ExtractedItem(name="delay: energy", why="slow")],
            ).SerializeToString()
        )
        with mock.patch.object(arguments.subprocess, "run", counted):
            found = arguments.listing_of(
                listed=[f"postlayout|{listing}"],
                checks=("postlayout",),
                declined=["e|w"],
                overridden=["gf|e|ours"],
            )
            self.assertEqual(len(launched), 1)
            self.assertEqual(found.declined, {"e": "w"})
            self.assertEqual(found.overridden, {"gf": {"e": "ours"}})
            self.assertEqual(
                found.entries,
                {"postlayout": {"delay: energy": arguments.Entry("slow")}},
            )
            empty = arguments.listing_of(checks=("postlayout",))
            self.assertEqual(len(launched), 1)
            self.assertEqual(
                (empty.declined, empty.overridden, empty.entries),
                ({}, {}, {"postlayout": {}}),
            )
            self.assertEqual(arguments.declined([]), {})
            self.assertEqual(len(launched), 1)
        # The listing's refusal before the declines', as spec/reading.py read
        # the listing first.
        with self.assertRaisesRegex(ValueError, "--listed=nothing"):
            arguments.listing_of(
                listed=["nothing"], checks=("postlayout",), declined=["nobar"]
            )

    def test_the_entries_of_a_listing(self) -> None:
        # Each check's entries in the listing's order, of its why and its
        # pin, an empty dict of a check that it lists none of, as
        # listing.py's `listed` gave them.
        listing = _directory() / "entries.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="postlayout",
                items=[
                    exceptions_pb2.ExtractedItem(name="delay: energy", why="slow"),
                    exceptions_pb2.ExtractedItem(name="gain: dc", why="w", at_most=2.5),
                ],
            ).SerializeToString()
        )
        found = arguments.listed_entries(
            [f"postlayout|{listing}"], ("postlayout", "electromigration")
        )
        self.assertEqual(
            list(found["postlayout"].items()),
            [
                ("delay: energy", arguments.Entry("slow", None)),
                ("gain: dc", arguments.Entry("w", 2.5)),
            ],
        )
        self.assertEqual(found["electromigration"], {})
        self.assertEqual(
            arguments.listed_entries([], ("postlayout",)), {"postlayout": {}}
        )
        # A listing of a check that isn't read, refused as listing.py refused it.
        with self.assertRaises(ValueError):
            arguments.listed_entries([f"postlayout|{listing}"], ("electromigration",))
        # A check of a lone surrogate, as listing.py's binding refused it.
        with self.assertRaises(UnicodeEncodeError):
            arguments.listed_entries([f"postlayout|{listing}"], ("post\udcff",))

    def test_a_listing_at_a_path_of_any_bytes(self) -> None:
        # A path that isn't UTF-8, as `os.fsdecode` gives it, read by its
        # bytes, as listing.py read it.
        if not _takes_undecodable_names(os.fsencode(_directory())):
            self.skipTest(
                "the file system refuses a name that isn't UTF-8, as APFS "
                "does, where Linux's take any bytes, and takes an ASCII one"
            )
        listing = os.fsdecode(os.fsencode(_directory()) + b"/listing\xff.binpb")
        Path(listing).write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration", unchecked_why="no layout"
            ).SerializeToString()
        )
        self.assertEqual(
            arguments.opted_out([f"electromigration|{listing}"], ("electromigration",)),
            {"electromigration": "no layout"},
        )
        self.assertEqual(
            arguments.children_opted_out(
                [f"//a:b|electromigration|{listing}"], ("electromigration",)
            ),
            {"//a:b": {"electromigration": "no layout"}},
        )
        # One that doesn't decode, named by its path's str.
        corrupt = os.fsdecode(os.fsencode(_directory()) + b"/corrupt\xff.binpb")
        Path(corrupt).write_bytes(b"\x0a\xff")
        with self.assertRaises(ValueError) as raised:
            arguments.opted_out([f"electromigration|{corrupt}"], ("electromigration",))
        self.assertTrue(
            str(raised.exception).startswith(
                f"corrupt CheckExceptions for electromigration in {corrupt}: "
            ),
            ascii(str(raised.exception)),
        )

    def test_a_path_of_a_surrogate_that_escapes_no_byte(self) -> None:
        # No file, as `Path.exists` finds none of a path that doesn't
        # encode: the FileNotFoundError of listing.py's own, of no errno, by
        # directory runfiles and of an absolute path.
        directory = os.environ.get("RUNFILES_DIR") or os.environ["TEST_SRCDIR"]
        environment = {
            name: value
            for name, value in os.environ.items()
            if name != "RUNFILES_MANIFEST_FILE"
        }
        environment["RUNFILES_DIR"] = directory
        for listed in ("_main/entry-\ud800", "/no/entry-\ud800"):
            with mock.patch.dict(os.environ, environment, clear=True):
                with self.assertRaises(ValueError) as raised:
                    arguments.opted_out(
                        [f"electromigration|{listed}"], ("electromigration",)
                    )
            cause = raised.exception.__cause__
            assert isinstance(cause, OSError)
            self.assertIs(type(cause), FileNotFoundError)
            self.assertEqual(str(cause), f"{listed} is not in the runfiles")
            self.assertEqual((cause.errno, cause.filename), (None, None))

    def test_a_path_of_a_surrogate_not_normalized(self) -> None:
        # Refused as the runfiles refuse it, before it is looked up.
        listed = "_main/../entry-\ud800"
        with self.assertRaises(ValueError) as raised:
            arguments.opted_out([f"electromigration|{listed}"], ("electromigration",))
        self.assertEqual(str(raised.exception), f'path is not normalized: "{listed}"')
        self.assertIsNone(raised.exception.__cause__)

    def test_a_check_of_a_lone_surrogate_as_listing_refused_it(self) -> None:
        # The UnicodeEncodeError of the binding's str, before any listing is
        # read.
        for read in (arguments.opted_out, arguments.children_opted_out):
            with self.assertRaises(UnicodeEncodeError) as raised:
                read(["electromigration|_main/no/listing"], ("electro\udcff",))
            self.assertEqual(
                str(raised.exception),
                "'utf-8' codec can't encode character '\\udcff' in position 7: "
                "surrogates not allowed",
            )

    def test_an_exception_of_its_class(self) -> None:
        self.assertIsInstance(
            arguments._raised("FileNotFoundError", "x"), FileNotFoundError
        )
        self.assertEqual(str(arguments._raised("ValueError", "x ")), "x ")
        self.assertIsInstance(
            arguments._raised("google.protobuf.message.DecodeError", "x"), DecodeError
        )
        self.assertIsInstance(arguments._raised("NoSuchError", "x"), RuntimeError)
        self.assertIsInstance(arguments._raised("print", "x"), RuntimeError)

    def test_standalone_binary_reads_absolute_listing_without_runfiles(self) -> None:
        # Standalone `reading arguments` with a valid absolute listing path and
        # no runfiles env vars or sibling `.runfiles` directory reads the file.
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation("_main/ledare/signoff/reading_tests/reading")
        assert program is not None
        isolated = Path(tempfile.mkdtemp(dir=_directory(), prefix="standalone_"))
        standalone = isolated / "reading"
        standalone.write_bytes(Path(program).read_bytes())
        standalone.chmod(0o755)
        listing = isolated / "opted.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration", unchecked_why="standalone"
            ).SerializeToString()
        )
        out = isolated / "out.binpb"
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("RUNFILES_DIR", "RUNFILES_MANIFEST_FILE", "TEST_SRCDIR")
        }
        done = subprocess.run(
            [
                str(standalone),
                "arguments",
                f"--out={out}",
                "--check=electromigration",
                f"--listed=electromigration|{listing}",
            ],
            capture_output=True,
            env=env,
            check=False,
        )
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", "replace"))
        parsed = arguments.listing_arguments_pb2.ListingArguments.FromString(
            out.read_bytes()
        )
        self.assertEqual(
            [(o.check, o.why) for o in parsed.opted_out],
            [(b"electromigration", b"standalone")],
        )


if __name__ == "__main__":
    unittest.main()
