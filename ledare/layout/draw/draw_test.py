"""The drawing program (`draw`) against the Python's drawing step,
stick_layout.py's `draw` as draw_reference.py keeps it, on the same command
lines (draw_compare.py): what each reads of its arguments and inputs, a
diagram's and a script's, a block's and a subcell's, its children's cells
and its subcells, and each refusal, its exit status and its whole output,
or, where the Python ended in a traceback, its class and the input that
failed; on made command lines and on seeded changes to them.
What the program refuses where the Python took it, which the build never
gives, is held to its own words. And the rows that each places, the
drawing's state field by field, and each refusal of them, of a made
inverter's rows in each form and of seeded changes to them. And a
script's build lines, drawn_nested's, the block's and each level's, a step
at a time and whole, every file written byte for byte."""

from __future__ import annotations

import os
import random
import subprocess
import sys
import tempfile
import unicodedata
import unittest
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import descriptor_pb2, message_factory, text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import parameters_pb2, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, layout_test_pb2
from ledare.layout.cell import CellError
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw import (
    draw_compare,
    draw_expected,
    draw_reference,
    drawing_lines,
    placed_pb2,
)
from ledare.layout.draw.draw_compare import Outcome, held
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.model import part_pb2
from ledare.layout.procedural import script_layout
from ledare.layout.routing import graph_pb2, lowered
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2, messages
from ledare.layout.routing.lowering.failures import Corner, Limit, OpenChoices, OpenPair
from ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Fault,
    Unanchored,
    UnspecifiedGeometry,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import Lack, Unproven
from ledare.layout.rows import declared_messages, native
from ledare.layout.rows import testing as rows_testing
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_pb2 import Statement, Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.drawer_fixtures import cut, pinned, twice_pinned
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Generator
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters
from ledare.units import nm


def _runfile(variable: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(os.environ[variable])
    assert path is not None
    return path


Argv = list[bytes]

# descriptor_pb2 has no stubs.
_PROTOS: Any = descriptor_pb2


def _words(*given: str | bytes) -> Argv:
    return [os.fsencode(word) for word in given]


# The test's recorded expectations of the program (draw_expected.py), made
# in `main`, of its arguments.
_RECORDER: draw_expected.Recorder | None = None


def _recorder() -> draw_expected.Recorder:
    assert _RECORDER is not None, "draw_test's expectations are made in `main`"
    return _RECORDER


def _alike(expected: Outcome, found: Outcome, failing: str | None = None) -> list[str]:
    """How the program's outcome `found` differs from the Python's,
    `expected` (`draw_compare.differences`), the program's run recorded as
    the comparison sees it."""
    _recorder().record(found)
    return draw_compare.differences(expected, found, failing)


def _written_alike(
    expected: Outcome,
    found: Outcome,
    python: dict[str, draw_compare.Left],
    rust: dict[str, draw_compare.Left],
    argv: Argv,
) -> list[str]:
    """How the program's run whole differs from the Python's
    (`draw_compare.written_differences`), the program's run and the files
    that it left recorded."""
    _recorder().record(found, rust)
    return draw_compare.written_differences(expected, found, python, rust, argv)


def _placed_alike(expected: placed_pb2.Placed, found: Outcome) -> list[str]:
    """How the state of the program's run `found` differs from the
    Python's, `expected` (`draw_compare.placed_differences`), the program's
    run recorded."""
    _recorder().record(found)
    assert found.placed is not None, found
    return draw_compare.placed_differences(expected, found.placed)


class _Expected(unittest.TestCase):
    """A test whose runs of the program are held to the golden file of its
    expectations (draw_expected.py), after it."""

    def setUp(self) -> None:
        _recorder().begin(self.id())

    def tearDown(self) -> None:
        lines = _recorder().end(self.id())
        if lines:
            self.fail("\n".join(lines))


def _recorded_whole(work: Path, argv: Argv) -> DrawFailure:
    """The program's record of its failure (`--failure`), `argv` run whole
    in `work`, into a directory of its own, on the Python's runs of the
    lowering, apart from any comparison, as the record's run writes what its
    lowering drew before a refusal of `finish`, which the Python's step
    writes none of."""
    runs: dict[bytes, draw_compare.Ran] = {}
    draw_compare.python_lowered(argv, runs)
    into = Path(tempfile.mkdtemp(dir=work)) / "recorded"
    into.mkdir()
    written = work / "failure.binpb"
    written.unlink(missing_ok=True)
    draw_compare.rust_lowered(
        _runfile("DRAW"),
        [*draw_compare.written_into(argv, into), b"--failure=" + os.fsencode(written)],
        work,
        runs,
        flag=None,
    )
    return DrawFailure.FromString(written.read_bytes())


class DrawTest(_Expected):
    """Command lines of every form, each read alike or refused alike."""

    def setUp(self) -> None:
        super().setUp()
        self.work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        protos = _PROTOS
        self.files = protos.FileDescriptorSet()
        params = self.files.file.add(
            name="test/params.proto", package="test", syntax="proto3"
        )
        params.message_type.add(name="Params").field.add(
            name="x", number=1, type=protos.FieldDescriptorProto.TYPE_INT32
        )
        self.descriptors(self.files)
        message = message_factory.GetMessages(list(self.files.file))["test.Params"]
        (self.work / "parameters.binpb").write_bytes(message(x=3).SerializeToString())
        self.text("# proto-message: test.Params\nx: 3\n")
        self.circuit(circuit_pb2.Package(top="top", modules=[{"name": "top"}]))
        for name, data in [
            ("declarations.binpb", Declarations().SerializeToString()),
            ("statements.binpb", Statements().SerializeToString()),
            ("rows.binpb", b""),
            ("expanded.binpb", b""),
            ("block.stk", b""),
            ("block.stk.star", b""),
            ("images.binpb", b""),
            ("pdk_descriptors.binpb", b""),
            ("empty.binpb", b""),
        ]:
            (self.work / name).write_bytes(data)
        for top in ["inv", "nand"]:
            self.library(f"{top}.binpb", top)
        for name in ["ring", "rung", "alpha"]:
            self.part(f"{name}.part", name)
            self.library(f"{name}.cells", name)
        self.part("outer.part", "outer", "alpha", "ring")

    def text(self, text: str) -> None:
        (self.work / "parameters.txtpb").write_text(text)

    def descriptors(self, files: Any, file: str = "descriptors.binpb") -> None:
        (self.work / file).write_bytes(files.SerializeToString())

    def circuit(self, package: circuit_pb2.Package) -> None:
        (self.work / "circuit.binpb").write_bytes(package.SerializeToString())

    def library(self, file: str, top: str) -> None:
        library = cell_pb2.Library(top=top, pdk="sky130A")
        library.cells.add(name=top)
        (self.work / file).write_bytes(library.SerializeToString())

    def part(self, file: str, name: str, *subcells: str) -> None:
        part = part_pb2.Part(name=name, subcells=list(subcells))
        (self.work / file).write_bytes(part.SerializeToString())

    def at(self, name: str) -> str:
        return str(self.work / name)

    def line(
        self, *more: str | bytes, script: bool = False, block: bool = True
    ) -> Argv:
        """A `draw` step's command line, of a diagram or a script, writing
        the block's own files or a subcell's, then `more`."""
        argv = [
            "draw",
            "--block=//blocks/b:b",
            "--variant=default",
            "--pdk=sky130A",
            f"--descriptors={self.at('descriptors.binpb')}",
            "--pdks=sky130A",
            f"--parameters-text={self.at('parameters.txtpb')}",
            f"--parameters={self.at('parameters.binpb')}",
            f"--circuit-in={self.at('circuit.binpb')}",
            f"--pdk-descriptor={_runfile('PDK')}",
            f"--declarations={self.at('declarations.binpb')}",
            f"--statements={self.at('statements.binpb')}",
            f"--rows={self.at('rows.binpb')}",
            f"--expanded={self.at('expanded.binpb')}",
            f"--cells={self.at('out_cells.binpb')}",
            f"--drawing={self.at('out_drawing.binpb')}",
        ]
        if script:
            argv.append(f"--script={self.at('block.stk.star')}")
        else:
            argv += [
                f"--diagram={self.at('block.stk')}",
                f"--pdk-descriptors={self.at('pdk_descriptors.binpb')}",
                f"--images={self.at('images.binpb')}",
            ]
        if block:
            argv += [
                f"--gds={self.at('out.gds')}",
                f"--drawn-circuit={self.at('out_drawn_circuit.binpb')}",
                f"--circuit={self.at('out_circuit.binpb')}",
            ]
        return _words(*argv, *more)

    def outcomes(self, argv: Argv) -> tuple[Outcome, Outcome]:
        return (
            draw_compare.python(argv),
            draw_compare.rust(_runfile("DRAW"), argv, self.work),
        )

    def assertAlike(  # noqa: N802
        self, argv: Argv, read: bool, failing: str | None = None
    ) -> Outcome:
        """`argv` read alike, or refused alike; `failing`, the input that a
        traceback ends on, where the Python's error doesn't name it."""
        expected, found = self.outcomes(argv)
        self.assertEqual(_alike(expected, found, failing), [], argv)
        self.assertEqual(expected.read is not None, read, expected)
        return found

    def assertDeparted(self, argv: Argv, words: str) -> None:  # noqa: N802
        """`argv`, which the Python took, refused by the program, which
        prints `words`."""
        expected, found = self.outcomes(argv)
        self.assertNotEqual(_alike(expected, found), [])
        self.assertEqual(found.stderr.decode("utf-8"), words)

    def test_every_form_reads_alike(self) -> None:
        children = [
            f"--child-cells=//blocks/inv:inv|{self.at('inv.binpb')}",
            f"--child-cells=//blocks/nand:nand|{self.at('nand.binpb')}",
            f"--child-cells=//blocks/inv:inv|{self.at('inv.binpb')}",
        ]
        callees = [
            f"--callee={self.at('ring.part')}|{self.at('ring.cells')}",
            f"--callee={self.at('alpha.part')}|{self.at('alpha.cells')}",
        ]
        subcells = self.work / "subcells" / "level_1"
        cells = self.work / "subcell_cells"
        for name in ["rung", "alpha"]:
            (subcells / name).mkdir(parents=True)
            (subcells / name / "part.binpb").write_bytes(
                (self.work / f"{name}.part").read_bytes()
            )
            (cells / name).mkdir(parents=True)
            (cells / name / "cells.binpb").write_bytes(
                (self.work / f"{name}.cells").read_bytes()
            )
        derived = self.work / "derived"
        derived.mkdir()
        (derived / "layout").write_bytes(b"")
        lines = [
            self.line(),
            self.line(*children),
            self.line(f"--subcells={subcells.parent}", f"--subcell-cells={cells}"),
            self.line(f"--part={self.at('outer.part')}", *callees, block=False),
            self.line(*children, script=True),
            self.line(
                f"--part={self.at('outer.part')}", *callees, script=True, block=False
            ),
            [*self.line(), _words(f"--diagram={derived}")[0]],
            self.line(f"--choices={self.at('choices.txtpb')}", "--subcell-depth=2"),
            # Paths as `pathlib` holds them, a slash after a file's name.
            self.line(f"--parameters={self.at('parameters.binpb')}/"),
        ]
        for argv in lines:
            with self.subTest(argv=argv[-1]):
                self.assertAlike(argv, read=True)
        # The children kept once, the subcells sorted by name.
        found = draw_compare.rust(_runfile("DRAW"), self.line(*children), self.work)
        assert found.read is not None
        self.assertEqual(
            [c.source for c in found.read.children],
            ["//blocks/inv:inv's layout", "//blocks/nand:nand's layout"],
        )

    def test_every_refusal_is_alike(self) -> None:
        lines = [
            # argparse's.
            self.line()[:1] + self.line()[2:],
            self.line("--nothing=1"),
            # run's, before any file.
            self.line(f"--part={self.at('outer.part')}", f"--subcells={self.work}"),
            self.line(f"--callee={self.at('ring.part')}|{self.at('ring.cells')}"),
            self.line(f"--choices={self.at('c')}", script=True),
            # A file that the step writes, or that a subcell's doesn't.
            [a for a in self.line() if not a.startswith(b"--rows=")],
            [a for a in self.line(script=True) if not a.startswith(b"--gds=")],
            self.line(f"--part={self.at('outer.part')}"),
            self.line(f"--part={self.at('outer.part')}", script=True),
            # The inputs' refusals, in the banner's words.
            self.line("--child-cells=no-bar"),
            self.line("--child-cells=//a|"),
            self.line(f"--part={self.at('outer.part')}", "--callee=x", block=False),
            self.line(f"--subcells={self.work}"),
            self.line(
                f"--part={self.at('outer.part')}",
                f"--callee={self.at('ring.part')}|{self.at('ring.cells')}",
                block=False,
            ),
            # A file that isn't there.
            self.line("--child-cells=//a|nowhere.binpb"),
            self.line(f"--part={self.at('nowhere.part')}", block=False),
        ]
        for argv in lines:
            with self.subTest(argv=argv[-1]):
                self.assertAlike(argv, read=False)

    def test_argparses_words_are_alike(self) -> None:
        base = self.line()
        lines = {
            "a flag takes no flag as its value": [
                *base,
                *_words("--choices", "--gds=new"),
            ],
            "nor an unknown one": [*base, *_words("--choices", "--nonsense")],
            "nor a word of one dash": [*base, *_words("--choices", "-abc")],
            "a missing value at the end": [*base, b"--choices"],
            "an unknown flag and a value apart": [*base, *_words("--nonsense", "x")],
            "an ambiguous abbreviation": [*base, b"--subcell=2"],
            "an abbreviation of every flag": [*base, b"-=x"],
            "a step refused before a later flag": [
                b"bad",
                *base[1:],
                b"--subcell-depth=x",
            ],
            "an unknown word of one dash first": [b"-z", *base],
            "an int of a quote": [*base, b"--subcell-depth=it's"],
            "an int of another numeral": [*base, os.fsencode("--subcell-depth=²")],
            "an int of too many digits": [*base, b"--subcell-depth=" + b"1" * 4301],
            "an argument after the step": [*base, b"extra"],
        }
        for name, argv in lines.items():
            with self.subTest(name):
                found = self.assertAlike(argv, read=False)
                self.assertEqual(found.status, 2, found)
        values = {
            "negative numbers are values": [*base, *_words("--subcell-depth", "-1")],
            "a hyphen alone is a value": [*base, *_words("--choices", "-")],
            "an empty word is a value": [*base, *_words("--choices", "")],
            "a word with a space is a value": [*base, *_words("--choices", "-a b")],
            "an int of any size": [*base, b"--subcell-depth=9223372036854775808"],
            "an int of underscores": [*base, b"--subcell-depth=1_000"],
            "an int of Unicode's digits": [
                *base,
                os.fsencode("--subcell-depth= ٣٤\N{EM SPACE}"),
            ],
        }
        for name, argv in values.items():
            with self.subTest(name):
                self.assertAlike(argv, read=True)

    def test_every_decimal_digit_is_an_ints(self) -> None:
        # Every character of Unicode's that `str.isdecimal` counts, in one
        # int: the program's table holds each (python_text.rs), and, of
        # 680, no more, which its own test counts.
        digits = [
            chr(c)
            for c in range(0x110000)
            if not 0xD800 <= c < 0xE000 and chr(c).isdecimal()
        ]
        self.assertEqual(len(digits), 680)
        self.assertEqual(unicodedata.unidata_version, "15.0.0")
        argv = [*self.line(), os.fsencode("--subcell-depth=" + "".join(digits))]
        self.assertAlike(argv, read=True)

    def test_a_word_of_no_utf8_reads_as_pythons_str_of_it(self) -> None:
        base = self.line()
        lines = [
            [*base, b"--choices=\xff"],
            [b"draw", b"--block=\xfe//b", *base[2:]],
            [*base, b"--child-cells=//\xe2\x82|" + os.fsencode(self.at("inv.binpb"))],
        ]
        for argv in lines:
            with self.subTest(argv=argv[-1]):
                self.assertAlike(argv, read=True)
        refused = [
            [*base, b"--subcell-depth=\xff"],
            [*base, b"--\xff"],
            [b"dr\xffaw", *base[1:]],
            [*base, b"--child-cells=no bar \xff"],
            [*base, b"--parameters=" + os.fsencode(self.at("nowhere")) + b"\xff"],
        ]
        for argv in refused:
            with self.subTest(argv=argv[-1]):
                self.assertAlike(argv, read=False)

    def test_abbreviations_and_dashes_are_read_alike(self) -> None:
        base = self.line()
        lines = [
            [*base, b"--subcell-de=2"],
            [*base, *_words("--choi", "x")],
            [*base[1:], *_words("--", "draw")],
        ]
        for argv in lines:
            with self.subTest(argv=argv[-1]):
                self.assertAlike(argv, read=True)
        refused = [
            [*base, b"--"],
            [*base, *_words("--", "--rows=r")],
            [*base[1:], b"--"],
            [*base[1:], *_words("--", "--", "draw")],
            [*base, b"--help=x"],
            [*base, b"-h-x"],
            [*base, b"--subcell-de=x"],
        ]
        for argv in refused:
            with self.subTest(argv=argv[-1]):
                self.assertAlike(argv, read=False)

    def test_the_help_the_program_refuses_in_its_words(self) -> None:
        base = self.line()
        for given in ["-h", "--help", "--he", "-hx"]:
            with self.subTest(given):
                self.assertDeparted(
                    [*base, os.fsencode(given)],
                    f"{draw_reference.parser().format_usage()}"
                    f"stick_layout: error: unrecognized arguments: {given}\n",
                )

    def test_the_parameters_are_read_in_the_pythons_order(self) -> None:
        # Both files missing: the parameters' bytes are read first.
        self.assertAlike(
            self.line(
                f"--parameters={self.at('nowhere-parameters')}",
                f"--descriptors={self.at('nowhere-descriptors')}",
            ),
            read=False,
        )
        self.assertAlike(
            self.line(
                f"--parameters={self.at('nowhere-parameters')}",
                f"--descriptors={self.at('nowhere-descriptors')}",
                script=True,
            ),
            read=False,
        )
        # A file given twice, the last of its name kept: first without the
        # message, then with it.
        files: Any = _PROTOS.FileDescriptorSet()
        files.file.add(name="test/params.proto", package="test", syntax="proto3")
        files.file.add().CopyFrom(self.files.file[0])
        self.descriptors(files, "twice.binpb")
        self.assertAlike(
            self.line(f"--descriptors={self.at('twice.binpb')}"), read=True
        )
        files.file[0].CopyFrom(self.files.file[0])
        del files.file[1].message_type[:]
        self.descriptors(files, "twice.binpb")
        self.assertAlike(
            self.line(f"--descriptors={self.at('twice.binpb')}"), read=False
        )
        # A nested message is no message that the descriptors give.
        nested: Any = _PROTOS.FileDescriptorSet()
        nested.CopyFrom(self.files)
        nested.file[0].message_type[0].nested_type.add(name="Nested")
        self.descriptors(nested, "nested.binpb")
        self.text("# proto-message: test.Params.Nested\n")
        self.assertAlike(
            self.line(
                f"--descriptors={self.at('nested.binpb')}",
                f"--parameters={self.at('empty.binpb')}",
            ),
            read=False,
        )
        self.text("# proto-message: test.Params\n")
        # Descriptors that build no pool: a TypeError, of the descriptors.
        broken: Any = _PROTOS.FileDescriptorSet()
        broken.CopyFrom(self.files)
        broken.file[0].dependency.append("nowhere.proto")
        self.descriptors(broken, "broken.binpb")
        self.assertAlike(
            self.line(f"--descriptors={self.at('broken.binpb')}"),
            read=False,
            failing=held(self.at("broken.binpb")),
        )
        # A cycle of imports, of no type that a field names: a TypeError.
        cycle: Any = _PROTOS.FileDescriptorSet()
        cycle.CopyFrom(self.files)
        cycle.file[0].dependency.append("aux.proto")
        cycle.file.add(
            name="aux.proto",
            package="aux",
            syntax="proto3",
            dependency=["test/params.proto"],
        )
        self.descriptors(cycle, "cycle.binpb")
        self.assertAlike(
            self.line(f"--descriptors={self.at('cycle.binpb')}"),
            read=False,
            failing=held(self.at("cycle.binpb")),
        )
        # A chain of imports, the last file importing the one before it, as
        # `GetMessages` takes the last first: of 250, read; of 2,000, past
        # Python's recursion and the program's bound, a RecursionError.
        for length, read in [(250, True), (2000, False)]:
            chain: Any = _PROTOS.FileDescriptorSet()
            chain.CopyFrom(self.files)
            for at in range(length):
                imports = [f"chain{at - 1}.proto"] if at > 0 else []
                chain.file.add(
                    name=f"chain{at}.proto",
                    package=f"chain{at}",
                    syntax="proto3",
                    dependency=imports,
                )
            self.descriptors(chain, "chain.binpb")
            with self.subTest(length=length):
                self.assertAlike(
                    self.line(f"--descriptors={self.at('chain.binpb')}"),
                    read=read,
                    failing=held(self.at("chain.binpb")),
                )
        # Parameters that don't decode: a DecodeError, of the parameters.
        (self.work / "bad.binpb").write_bytes(b"\xff")
        self.assertAlike(
            self.line(f"--parameters={self.at('bad.binpb')}"),
            read=False,
            failing=held(self.at("bad.binpb")),
        )

    def test_the_parameters_header_is_refused_alike(self) -> None:
        self.text("x: 3\n")
        self.assertAlike(self.line(), read=False)
        self.assertAlike(self.line(script=True), read=False)
        # A Path's, as `pathlib` writes it, of a script's.
        self.assertAlike(
            self.line(
                f"--parameters-text={self.work}//./parameters.txtpb", script=True
            ),
            read=False,
        )
        self.text("# proto-message: test.Nope\n")
        self.assertAlike(self.line(), read=False)
        for data in [b"\xff", b"# proto-message: test.Params\n\xe2\x82"]:
            with self.subTest(data=data):
                (self.work / "parameters.txtpb").write_bytes(data)
                self.assertAlike(self.line(), read=False)
                self.assertAlike(self.line(script=True), read=False)

    def test_the_circuit_and_the_pdk_are_checked_as_the_layout_checked_them(
        self,
    ) -> None:
        circuit = self.at("circuit.binpb")
        # A PDK of no layout rules, refused before the front end's files are
        # read.
        empty = self.at("empty.binpb")
        self.assertAlike(self.line(f"--pdk-descriptor={empty}"), read=False)
        self.assertAlike(
            self.line(
                f"--pdk-descriptor={empty}", f"--declarations={self.at('nowhere')}"
            ),
            read=False,
        )
        self.assertAlike(
            self.line(f"--pdk-descriptor={empty}", script=True), read=False
        )
        packages = {
            "a module that isn't there": circuit_pb2.Package(
                top="top",
                modules=[
                    {
                        "name": "top",
                        "netlist": {"instances": [{"name": "X1", "module": "a"}]},
                    },
                    {
                        "name": "a",
                        "netlist": {"instances": [{"name": "X1", "module": "m"}]},
                    },
                ],
            ),
            "a block that places itself": circuit_pb2.Package(
                top="top",
                modules=[
                    {
                        "name": "top",
                        "netlist": {"instances": [{"name": "X1", "module": "a"}]},
                    },
                    {
                        "name": "a",
                        "netlist": {"instances": [{"name": "X1", "module": "a"}]},
                    },
                ],
            ),
            "no top": circuit_pb2.Package(top="top", modules=[{"name": "other"}]),
            "blocks nested past the levels": self.chain(600),
        }
        for name, package in packages.items():
            with self.subTest(name):
                self.circuit(package)
                self.assertAlike(self.line(), read=False, failing=held(circuit))
                self.assertAlike(
                    self.line(script=True), read=False, failing=held(circuit)
                )
        self.circuit(self.chain(300))
        self.assertAlike(self.line(), read=True)

    def chain(self, depth: int) -> circuit_pb2.Package:
        """A circuit of `depth` blocks, each placing the next."""
        package = circuit_pb2.Package(top="m0")
        for at in range(depth + 1):
            module = package.modules.add(name=f"m{at}")
            module.netlist.SetInParent()
            if at < depth:
                module.netlist.instances.add(name="X1", module=f"m{at + 1}")
        return package

    def test_a_childs_cells_are_given_as_the_python_gave_them(self) -> None:
        # An empty library, and one whose top cell isn't there, which no row
        # places, are given; one that doesn't decode is refused.
        (self.work / "absent.binpb").write_bytes(
            cell_pb2.Library(top="absent").SerializeToString()
        )
        self.assertAlike(
            self.line(
                f"--child-cells=//e:e|{self.at('empty.binpb')}",
                f"--child-cells=//a:a|{self.at('absent.binpb')}",
            ),
            read=True,
        )
        (self.work / "bad.binpb").write_bytes(b"\xff")
        self.assertAlike(
            self.line(f"--child-cells=//b:b|{self.at('bad.binpb')}"),
            read=False,
            failing=held(self.at("bad.binpb")),
        )

    def test_a_subcell_of_another_name_than_its_directory_is_refused_alike(
        self,
    ) -> None:
        subcells = self.work / "subcells" / "level_1" / "ring"
        subcells.mkdir(parents=True)
        (subcells / "part.binpb").write_bytes((self.work / "rung.part").read_bytes())
        argv = self.line(
            f"--subcells={self.work / 'subcells'}//", f"--subcell-cells={self.work}"
        )
        self.assertAlike(argv, read=False)

    def test_a_derived_source_of_two_files_ends_both(self) -> None:
        derived = self.work / "two"
        derived.mkdir()
        (derived / "layout").write_bytes(b"")
        (derived / "other").write_bytes(b"")
        self.assertAlike(
            [*self.line(), *_words(f"--diagram={derived}")],
            read=False,
            failing=held(derived),
        )

    def test_a_field_of_another_wire_type_is_refused_in_its_words(self) -> None:
        # A part whose name is a varint, which protobuf keeps as unknown and
        # buffa refuses: one of the three things that only a corrupted file
        # holds (decisions/pdks_and_tools.md, buffa's entry).
        (self.work / "mistyped.part").write_bytes(b"\x08\x01")
        argv = self.line(f"--part={self.at('mistyped.part')}", block=False)
        self.assertDeparted(
            argv,
            f"draw: {held(self.at('mistyped.part'))}: DecodeError: Error parsing "
            "message with type 'ledare.stick.Part'\n",
        )

    def test_seeded_command_lines_are_read_alike(self) -> None:
        # The made command line with words added, taken out or changed, as
        # argparse, run and the inputs read them: each alike.
        rng = random.Random(1242)
        tokens = [
            "--flags",
            "--flags=",
            "--choices",
            "--choices=",
            "--rows",
            "--rows=other",
            "--subcell-depth",
            "--subcell-depth=2",
            "--subcell-depth=1_000",
            "--subcell-depth=x",
            "",
            "-1",
            "-a",
            "-",
            "-=",
            "--=x",
            "--subcell=2",
            "--subcell-de=2",
            "--choi",
            "--",
            "--help=x",
            "other",
            "draw",
            "--callee",
            "--part",
            f"--part={self.at('outer.part')}",
            f"--child-cells=//a:a|{self.at('inv.binpb')}",
            "--child-cells=//a:a|",
            f"--parameters={self.at('nowhere')}",
            f"--descriptors={self.at('nowhere')}",
            f"--part={self.at('nowhere.part')}",
            f"--child-cells=//n:n|{self.at('nowhere')}",
            f"--declarations={self.at('nowhere')}",
            f"--circuit-in={self.at('empty.binpb')}",
            f"--pdk-descriptor={self.at('empty.binpb')}",
            f"--script={self.at('block.stk.star')}",
            "--gds",
        ]
        met = {"read": 0, "refused": 0, "traceback": 0}
        for _ in range(800):
            argv = self.line()
            for _ in range(rng.randrange(1, 4)):
                change = rng.random()
                at = rng.randrange(len(argv) + 1)
                if change < 0.6:
                    argv.insert(at, os.fsencode(rng.choice(tokens)))
                elif change < 0.8 and argv:
                    del argv[min(at, len(argv) - 1)]
                elif argv:
                    argv[min(at, len(argv) - 1)] = os.fsencode(rng.choice(tokens))
            expected, found = self.outcomes(argv)
            self.assertEqual(_alike(expected, found), [], argv)
            kind = (
                "read"
                if expected.read is not None
                else "traceback"
                if expected.failed is not None
                else "refused"
            )
            met[kind] += 1
        self.assertGreater(min(met.values()), 10, met)

    # --- The rows placed -------------------------------------------------

    def inverter(self) -> None:
        """An inverter's circuit, its top's, and its rows' declarations, as
        Stick's front end writes them: a tap row of vdd, MP, MN and a tap row
        of vss, each transistor row's sd up; no statements; and the part of
        a subcell of it, `inv.part`, which draws both transistors."""
        devices = rows_testing.inverter(self.pdk())
        module = rows_testing.module(devices, grounds=["vss"])
        module.name = "top"
        module.ports.add(name="vdd", role=circuit_pb2.Port.SUPPLY)
        for port in ["a", "y"]:
            module.ports.add(name=port)
        module.netlist.nets.extend(["a", "y", "vdd", "vss"])
        self.circuit(circuit_pb2.Package(top="top", modules=[module]))
        rows = rows_testing.rows_of(rows_testing.INVERTER, "up")
        self.declare(native.declarations(rows))
        self.statements()
        part = part_pb2.Part(
            name="inv", devices=["MP", "MN"], ports=["a", "y", "vdd", "vss"]
        )
        (self.work / "inv.part").write_bytes(part.SerializeToString())

    def pdk(self) -> Pdk:
        return Pdk(pdk_pb2.Pdk.FromString(Path(_runfile("PDK")).read_bytes()))

    def declare(self, declarations: Declarations) -> None:
        (self.work / "declarations.binpb").write_bytes(declarations.SerializeToString())

    def statements(self, *statements: Statement) -> None:
        (self.work / "statements.binpb").write_bytes(
            Statements(statements=statements).SerializeToString()
        )

    def placed_rows(
        self, *, script: bool, part: bool, children: Sequence[str] = ()
    ) -> None:
        """Writes the rows that the Python places of the inputs, a script's
        where `script` is, the subcell's where `part` is, given the cells of
        `children`, each `<target>|<path>`, into the rows' file, as the build
        placed them; or empty bytes where it can't."""
        package = circuit_pb2.Package.FromString(
            (self.work / "circuit.binpb").read_bytes()
        )
        cut = part_pb2.Part.FromString((self.work / "inv.part").read_bytes())
        layout = Layout(
            Block.of_package(package),
            self.pdk(),
            draw_reference.children_of(list(children)),
            part=cut if part else None,
        )
        parameters = diagram.parameters_of(
            self.work / "descriptors.binpb",
            "test.Params",
            (self.work / "parameters.binpb").read_bytes(),
        )
        place = script_layout.placed if script else diagram.place
        try:
            placed = place(
                layout,
                parameters,
                Declarations.FromString(
                    (self.work / "declarations.binpb").read_bytes()
                ),
                Statements.FromString((self.work / "statements.binpb").read_bytes()),
                "//blocks/b:b",
            )
        except (ValueError, OverflowError):
            rows = b""
        else:
            rows = diagram.rows_of(placed)
        (self.work / "rows.binpb").write_bytes(rows)

    def forms(self) -> dict[str, tuple[Argv, bool, bool]]:
        """A command line of each form, a diagram's and a script's, of the
        block's own layout and of the subcell `inv`, by name, with whether
        it is a script's and a subcell's."""
        part = f"--part={self.at('inv.part')}"
        return {
            "a diagram's": (self.line(), False, False),
            "a script's": (self.line(script=True), True, False),
            "a diagram's subcell's": (self.line(part, block=False), False, True),
            "a script's subcell's": (
                self.line(part, script=True, block=False),
                True,
                True,
            ),
        }

    def assertPlacedAlike(  # noqa: N802
        self, argv: Argv, failing: str | None = None
    ) -> tuple[Outcome, Outcome]:
        """`argv` placed alike, or refused alike; `failing`, the input that a
        traceback ends on, where the Python's error doesn't name it."""
        expected = draw_compare.python_placed(argv)
        found = draw_compare.rust_placed(_runfile("DRAW"), argv, self.work)
        self.assertEqual(_alike(expected, found, failing), [], argv)
        return expected, found

    def test_the_rows_are_placed_alike_in_every_form(self) -> None:
        self.inverter()
        for name, (argv, script, part) in self.forms().items():
            with self.subTest(name):
                self.placed_rows(script=script, part=part)
                expected, _ = self.assertPlacedAlike(argv)
                placed = expected.placed
                assert placed is not None, expected
                self.assertTrue(placed.cell.shapes)
                self.assertEqual(
                    {c.name for c in placed.drawn}, {"MP", "MN"}, placed.drawn
                )
                self.assertEqual(
                    list(placed.native_at), [0, len(placed.cell.shapes), 0]
                )

    def test_the_statements_are_stated_alike(self) -> None:
        self.inverter()
        widths = cell_pb2.RelaxationStatement(nets=["y"], layers=["m1"], why="DFM")
        self.statements(Statement(least_widths=widths), Statement(least_widths=widths))
        for name, (argv, script, part) in self.forms().items():
            with self.subTest(name):
                self.placed_rows(script=script, part=part)
                expected, _ = self.assertPlacedAlike(argv)
                assert expected.placed is not None, expected
                self.assertEqual(len(expected.placed.stated), 1)

    def test_the_rows_refusals_are_alike(self) -> None:
        self.inverter()
        poly = cell_pb2.RelaxationStatement(nets=["y"], layers=["poly"], why="DFM")
        refusals = {
            "a statement of no kind": ([Statement()], None),
            "a statement that its check refuses": (
                [Statement(least_spaces=poly)],
                None,
            ),
            "a row of a device that the circuit lacks": (
                [],
                rows_testing.rows_of("tap vdd\nMP M9\ntap vss", "up"),
            ),
        }
        for refusal, (statements, rows) in refusals.items():
            self.statements(*statements)
            if rows is not None:
                self.declare(native.declarations(rows))
            for name, (argv, _, _) in self.forms().items():
                with self.subTest(refusal, form=name):
                    expected, _ = self.assertPlacedAlike(argv)
                    self.assertEqual(expected.status, 1, expected)
                    self.assertIn(b"can't be placed", expected.stderr)
            self.inverter()

    def test_every_declarations_message_is_read_alike(self) -> None:
        # Messages of values that the front end never writes, each refused
        # in the same words in each form, or placed into the same rows: the
        # program reads them as the rows step does (rows/from_message.rs).
        self.inverter()
        inverter = Declarations.FromString(
            (self.work / "declarations.binpb").read_bytes()
        )
        placed = set()
        for message, change in declared_messages.MESSAGES.items():
            declarations = Declarations()
            declarations.CopyFrom(inverter)
            change(declarations)
            self.declare(declarations)
            for name, (argv, script, part) in self.forms().items():
                with self.subTest(message, form=name):
                    self.placed_rows(script=script, part=part)
                    expected, _ = self.assertPlacedAlike(argv)
                    if expected.placed is not None:
                        placed.add(message)
        self.assertEqual(len(placed), declared_messages.PLACED, placed)

    def test_rows_that_differ_from_the_builds_are_a_fault_alike(self) -> None:
        self.inverter()
        # Rows of other bytes, given by a path that `pathlib` holds without
        # its `.`: the diagram's step names it as given, the script's as
        # held.
        (self.work / "rows.binpb").write_bytes(b"\x0a\x00")
        rows = f"{self.work}/./rows.binpb"
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name):
                given = [*argv, os.fsencode(f"--rows={rows}")]
                expected, found = self.assertPlacedAlike(given, failing=held(rows))
                self.assertEqual(expected.failed, ("RuntimeError", None), expected)
                self.assertIsNotNone(found.said)
        # A rows' file that isn't there.
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name, rows="nowhere"):
                given = [*argv, os.fsencode(f"--rows={self.at('nowhere')}")]
                expected, _ = self.assertPlacedAlike(given)
                self.assertEqual(
                    expected.failed,
                    ("FileNotFoundError", held(self.at("nowhere"))),
                )

    def test_rows_of_cells_are_refused_alike_where_the_python_refused_them(
        self,
    ) -> None:
        # A row of cells of an instance that the schematic lacks, refused
        # by the placement; and before it, a statement of no kind and a row
        # that its message holds wrong, refused first, as they were.
        self.inverter()
        declared = native.declarations(
            rows_testing.rows_of(rows_testing.INVERTER, "up")
        )
        cells = declared.frames[0].rows.add().instances
        cells.left.append("X1")
        cells.name.str = "cells"
        self.declare(declared)
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name, refused="an instance"):
                expected, _ = self.assertPlacedAlike(argv)
                self.assertIn(b"X1 is no instance of the schematic", expected.stderr)
        self.statements(Statement())
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name, refused="a statement"):
                expected, _ = self.assertPlacedAlike(argv)
                self.assertIn(b"its kind is unset", expected.stderr)
        self.statements()
        declared.frames[0].rows[1].transistors.ClearField("sd")
        self.declare(declared)
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name, refused="a row"):
                expected, _ = self.assertPlacedAlike(argv)
                self.assertIn(b"sd is None", expected.stderr)

    def cells(self) -> list[str]:
        """cells_circuit.txtpb's circuit, its top a layout of unit, double,
        which places unit twice, and wide, and their cells
        (rows/testdata/cells.txtpb), each block's apart, as its own layout
        drew them: the `--child-cells` that give them."""
        self.circuit(
            circuit_pb2.Package.FromString(Path(_runfile("CELLS_CIRCUIT")).read_bytes())
        )
        cells = cell_pb2.Library.FromString(Path(_runfile("CELLS")).read_bytes())
        given = []
        for top in ["double", "unit", "wide"]:
            library = cell_pb2.Library(top=top, pdk=cells.pdk)
            library.cells.extend(
                c for c in cells.cells if c.name == top or top == "double"
            )
            path = self.work / f"{top}_cells.binpb"
            path.write_bytes(library.SerializeToString())
            given.append(f"//blocks/{top}:{top}|{path}")
        self.statements()
        part = part_pb2.Part(
            name="inv", instances=["X1", "X3"], ports=["in", "out", "vdd", "vss"]
        )
        (self.work / "inv.part").write_bytes(part.SerializeToString())
        return given

    def test_rows_of_cells_are_placed_alike(self) -> None:
        # X1, unit, and X3, double, which places unit twice, as U1 and U2:
        # each instance of its cell, and each cell as placed, its shapes at
        # every depth named by the layout's nets.
        children = self.cells()
        rows = [
            native.instances("X1 X3", name="stages"),
            native.instances("X4", name="wide"),
        ]
        self.declare(native.declarations(rows))
        given = [f"--child-cells={c}" for c in children]
        for name, (argv, script, part) in self.forms().items():
            with self.subTest(name):
                self.placed_rows(script=script, part=part, children=children)
                expected, _ = self.assertPlacedAlike([*argv, *_words(*given)])
                placed = expected.placed
                assert placed is not None, expected
                self.assertEqual([i.name for i in placed.instances], ["X1", "X3", "X4"])
                nets = {s.net for c in placed.row_cells for s in c.shapes}
                self.assertIn("X3/m", nets)
                self.assertEqual(
                    [lib.top for lib in placed.libraries], ["unit", "double", "wide"]
                )
        # Mirrored, and turned; and the two halves of a row of an axis,
        # which the schematic doesn't pair, refused alike.
        for row, placements in {
            "X1 X2": [("X1", True, 270), ("X2", False, 90)],
            "X1 | X2": [],
        }.items():
            with self.subTest(row):
                cells = native.instances(
                    row, name="pair", mirrored=["X1"], turned={"X1": 90, "X2": 90}
                )
                self.declare(native.declarations([cells]))
                argv = [*self.line(), *_words(*given)]
                self.placed_rows(script=False, part=False, children=children)
                expected, _ = self.assertPlacedAlike(argv)
                placed = expected.placed
                found = [] if placed is None else placed.cell.placements
                self.assertEqual(
                    [(p.name, p.mirror, p.rotation) for p in found], placements
                )

    def test_a_cell_drawn_elsewhere_in_a_row_of_cells_is_refused_alike(self) -> None:
        # A cell drawn elsewhere, a GDS's cell that states a drawn cell's
        # shapes of a net as its pins, whose shapes the placement doesn't
        # read: as a row's cell, X4's, and below one, double's unit in X3's,
        # refused alike.
        children = self.cells()
        for top, row in {"wide": "X4", "double": "X3"}.items():
            path = self.work / f"{top}_cells.binpb"
            library = cell_pb2.Library.FromString(path.read_bytes())
            at, drawn = next(
                (n, c)
                for n, c in enumerate(library.cells)
                if c.name == ("unit" if top == "double" else top)
            )
            external = cell_pb2.Cell(name=drawn.name)
            external.external_gds.gds = b"GDS"
            external.external_gds.cell = drawn.name
            for shape in drawn.geometry.shapes:
                if shape.net:
                    external.external_gds.pins.add(
                        net=shape.net, layer=shape.layer, rect=shape.rect
                    )
            self.assertTrue(external.external_gds.pins)
            library.cells[at].CopyFrom(external)
            path.write_bytes(library.SerializeToString())
            self.declare(native.declarations([native.instances(row, name="cells")]))
            given = _words(*(f"--child-cells={c}" for c in children))
            for name, (argv, script, part) in self.forms().items():
                if part:
                    continue
                with self.subTest(top, form=name):
                    self.placed_rows(script=script, part=part, children=children)
                    expected, _ = self.assertPlacedAlike([*argv, *given])
                    self.assertEqual(expected.status, 1, expected)
                    self.assertIn(
                        f"its cell {drawn.name} is drawn elsewhere".encode(),
                        expected.stderr,
                    )

    def cell_chain(self, levels: int) -> list[str]:
        """A circuit whose top places C<levels>, of a chain of blocks within
        blocks down to C0, each a shape on its net n, and the chain's cells
        as a child's own layout drew them: the `--child-cells` that give
        them. The top places each block of the chain too, leaf first, so
        that `Block.of_package` makes each of blocks made already, and the
        walk of the cells, not of the circuit, meets the depth."""
        circuit = circuit_pb2.Package(top="top")
        top = circuit.modules.add(name="top")
        library = cell_pb2.Library(top=f"C{levels}", pdk="sky130A")
        for i in range(levels + 1):
            module = circuit.modules.add(name=f"C{i}")
            cell = library.cells.add(name=module.name)
            rect = cell.geometry.shapes.add(layer="m1", net="n").rect
            rect.x1 = rect.y1 = 300
            if i:
                module.netlist.instances.add(name="inside", module=f"C{i - 1}")
                cell.geometry.placements.add(name="inside", cell=f"C{i - 1}", x=500)
            else:
                module.netlist.nets.append("n")
            top.netlist.instances.add(name=f"warm{i}", module=module.name)
        top.netlist.instances.add(name="X0", module=library.top)
        self.circuit(circuit)
        path = self.work / "chain_cells.binpb"
        path.write_bytes(library.SerializeToString())
        self.statements()
        part = part_pb2.Part(name="inv", instances=["X0"], ports=[])
        (self.work / "inv.part").write_bytes(part.SerializeToString())
        self.declare(native.declarations([native.instances("X0", name="chain")]))
        return [f"//blocks/chain:chain|{path}"]

    def test_a_hierarchy_of_cells_is_walked_to_the_programs_limit(self) -> None:
        # A row's cell of cells within cells: placed alike below the
        # program's limit of levels (row_cells.rs's `LEVELS`, 300); refused
        # by the program at it, where the Python placed it, a departure that
        # no block of the build comes near; and past the Python's own
        # recursion limit, refused alike, a RecursionError of its words.
        for levels, alike in ((299, True), (300, False), (1100, True)):
            with self.subTest(levels=levels):
                children = self.cell_chain(levels)
                limit = sys.getrecursionlimit()
                try:
                    # The rows as the build placed them, whose Python
                    # places them past its own limit too.
                    sys.setrecursionlimit(max(limit, 3 * levels))
                    self.placed_rows(script=False, part=False, children=children)
                finally:
                    sys.setrecursionlimit(limit)
                argv = [
                    *self.line(),
                    *_words(*(f"--child-cells={c}" for c in children)),
                ]
                if alike:
                    expected, _ = self.assertPlacedAlike(argv)
                    if levels < 300:
                        assert expected.placed is not None, expected
                        self.assertEqual(len(expected.placed.row_cells), 1)
                    else:
                        self.assertEqual(
                            expected.failed and expected.failed[0], "RecursionError"
                        )
                    continue
                expected = draw_compare.python_placed(argv)
                self.assertIsNotNone(expected.placed, expected)
                found = draw_compare.rust_placed(_runfile("DRAW"), argv, self.work)
                self.assertEqual(found.failed and found.failed[0], "RecursionError")
                self.assertEqual(found.said, "maximum recursion depth exceeded")

    def test_a_coordinate_past_64_bits_is_refused_alike(self) -> None:
        # A second cell of unit's name in double's cells, which the drawing
        # takes, its shape at the far right, which double places further
        # right: an OverflowError of the same words in both, and, just
        # inside 64 bits, placed alike.
        children = self.cells()
        path = self.work / "double_cells.binpb"
        double = cell_pb2.Library.FromString(path.read_bytes())
        unit = next(c for c in double.cells if c.name == "unit")
        hidden = double.cells.add()
        hidden.CopyFrom(unit)
        shape = hidden.geometry.shapes[0]
        shape.rect.x0 = (1 << 63) - 1000
        shape.rect.x1 = (1 << 63) - 1
        self.declare(native.declarations([native.instances("X3", name="overflow")]))
        argv = [*self.line(), *_words(*(f"--child-cells={c}" for c in children))]
        for moved, past in ((0, True), (-2500, False)):
            with self.subTest(past=past):
                shape.rect.x0 = (1 << 63) - 1000 + moved
                shape.rect.x1 = (1 << 63) - 1 + moved
                path.write_bytes(double.SerializeToString())
                self.placed_rows(script=False, part=False, children=children)
                expected, _ = self.assertPlacedAlike(argv)
                if past:
                    self.assertEqual(
                        expected.failed and expected.failed[0], "OverflowError"
                    )
                else:
                    self.assertIsNotNone(expected.placed, expected)

    def test_rows_of_cells_refusals_are_alike(self) -> None:
        children = self.cells()
        self.declare(native.declarations([native.instances("X1 X3", name="stages")]))
        unit = self.work / "unit_cells.binpb"
        other = cell_pb2.Library.FromString(unit.read_bytes())
        other.cells[0].geometry.shapes.add(layer="m1", net="a").rect.x1 = 2
        (self.work / "other_unit.binpb").write_bytes(other.SerializeToString())
        gf180 = cell_pb2.Library()
        gf180.CopyFrom(other)
        gf180.pdk = "gf180mcuD"
        (self.work / "gf180_unit.binpb").write_bytes(gf180.SerializeToString())
        given = {
            "no cells of a module": [
                c for c in children if not c.startswith("//blocks/unit")
            ],
            "two cells of a module that differ": [
                *children,
                f"//blocks/other:unit|{self.work / 'other_unit.binpb'}",
            ],
            "cells drawn on another PDK": [
                *(c for c in children if not c.startswith("//blocks/unit")),
                f"//blocks/unit:unit|{self.work / 'gf180_unit.binpb'}",
            ],
        }
        for case, cells in given.items():
            for name, (argv, _, _) in self.forms().items():
                with self.subTest(case, form=name):
                    words = _words(*(f"--child-cells={c}" for c in cells))
                    expected, _ = self.assertPlacedAlike([*argv, *words])
                    self.assertEqual(expected.status, 1, expected)
                    self.assertIn(b"can't be placed", expected.stderr)

    def test_a_subcell_that_stands_alone_among_cells_is_refused_alike(self) -> None:
        # A subcell of an axis of its own, which stands alone in its row,
        # beside X1: refused before the placement, alike.
        children = self.cells()
        level = self.work / "alone" / "level_1" / "core"
        level.mkdir(parents=True)
        core = part_pb2.Part(name="core", axis=True, ports=["in", "out"])
        (level / "part.binpb").write_bytes(core.SerializeToString())
        cells = self.work / "alone_cells" / "core"
        cells.mkdir(parents=True)
        library = cell_pb2.Library(top="b/core", pdk="sky130A")
        library.cells.add(name="b/core")
        (cells / "cells.binpb").write_bytes(library.SerializeToString())
        self.declare(native.declarations([native.instances("core X1", name="stages")]))
        argv = self.line(
            f"--subcells={self.work / 'alone'}",
            f"--subcell-cells={self.work / 'alone_cells'}",
            *(f"--child-cells={c}" for c in children),
        )
        expected, _ = self.assertPlacedAlike(argv)
        self.assertIn(b"stands among other cells of the row", expected.stderr)

    def test_a_relaxations_vias_are_read_as_the_python_read_them(self) -> None:
        # A least_widths with vias, which only a no_end_pads holds, is the
        # least_widths without them, placed alike.
        self.inverter()
        widths = cell_pb2.RelaxationStatement(
            nets=["y"], layers=["m1"], why="DFM", at=["v1"]
        )
        self.statements(Statement(least_widths=widths))
        for name, (argv, script, part) in self.forms().items():
            with self.subTest(name):
                self.placed_rows(script=script, part=part)
                expected, _ = self.assertPlacedAlike(argv)
                self.assertIsNotNone(expected.placed, expected)

    def test_a_subcell_of_an_empty_name_is_refused_alike(self) -> None:
        self.inverter()
        (self.work / "inv.part").write_bytes(
            part_pb2.Part(
                devices=["MP", "MN"], ports=["a", "y", "vdd", "vss"]
            ).SerializeToString()
        )
        self.statements(Statement())
        for name, (argv, _, part) in self.forms().items():
            if part:
                with self.subTest(name):
                    expected, _ = self.assertPlacedAlike(argv)
                    self.assertEqual(expected.status, 1, expected)

    def test_a_tracebacks_words_are_compared_of_every_class(self) -> None:
        # Two tracebacks of one class and input, of other words, differ;
        # of the same words, are alike.
        def ended(said: str) -> tuple[Outcome, Outcome]:
            python = Outcome(1, b"", b"", failed=("KeyError", None), said="'a'")
            program = Outcome(
                1,
                b"",
                f"draw: x: KeyError: {said}\n".encode(),
                failed=("KeyError", "x"),
                said=said,
            )
            return python, program

        self.assertEqual(_alike(*ended("'a'"), "x"), [])
        self.assertNotEqual(_alike(*ended("'b'"), "x"), [])

    def test_a_key_errors_words_are_the_pythons(self) -> None:
        # A KeyError's words, as Python's `str()` gives them, its words'
        # repr, quoted and escaped: of a block's module that the circuit
        # lacks, its name of a quote and a character past ASCII, in each
        # form, the words compared too, as every traceback's are.
        self.inverter()
        circuit = circuit_pb2.Package(
            top="top",
            modules=[
                {
                    "name": "top",
                    "netlist": {"instances": [{"name": "X1", "module": "m'é"}]},
                }
            ],
        )
        self.circuit(circuit)
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name):
                expected, found = self.assertPlacedAlike(
                    argv, failing=held(self.at("circuit.binpb"))
                )
                self.assertEqual(expected.failed, ("KeyError", None), expected)
                self.assertEqual(found.said, "'no module named \"m\\'é\"'")

    def test_a_placements_fault_ends_as_the_pythons(self) -> None:
        # A PDK of no grid, which the placement divides by: Python's
        # ZeroDivisionError, the program's of the same class.
        self.inverter()
        descriptor = pdk_pb2.Pdk.FromString(Path(_runfile("PDK")).read_bytes())
        descriptor.grid_nm = 0
        (self.work / "gridless.binpb").write_bytes(descriptor.SerializeToString())
        for name, (argv, _, _) in self.forms().items():
            with self.subTest(name):
                given = [
                    *argv,
                    os.fsencode(f"--pdk-descriptor={self.at('gridless.binpb')}"),
                ]
                expected, found = self.assertPlacedAlike(given)
                self.assertEqual(expected.failed, ("ZeroDivisionError", None), expected)
                assert found.failed is not None, found
                self.assertEqual(found.failed[0], "ZeroDivisionError")

    def test_seeded_rows_are_placed_alike(self) -> None:
        # The inverter's rows and statements changed: gaps stated, rows
        # dropped, devices moved, unknown or doubled, a tap's net changed,
        # statements added; each placed or refused alike, in each form, the
        # rows' file the Python's rows of the change where it places them.
        rng = random.Random(6201)
        widths = [
            Statement(
                least_widths=cell_pb2.RelaxationStatement(
                    nets=[net], layers=[layer], why="DFM"
                )
            )
            for net in ["y", "a", "vdd", "nowhere"]
            for layer in ["m1", "poly", "m9"]
        ]
        # Pictures that place, twice as often as those that don't.
        placing = [
            "tap vdd\nMP\nMN\ntap vss",
            "MP\ntap vdd\ntap vss\nMN",
            "tap vdd\nMP\ntap vss\nMN",
        ]
        pictures = [
            *placing,
            *placing,
            "tap vdd\nMP MN\ntap vss",
            "tap vdd\nMP M9\nMN\ntap vss",
            "tap vdd\nMP\nMN MN\ntap vss",
            "tap y\nMP\nMN\ntap vss",
            "tap vdd\nMP\nMN",
        ]
        met = {"placed": 0, "refused": 0}
        self.inverter()
        forms = list(self.forms().values())
        for _ in range(64):
            rows = rows_testing.rows_of(rng.choice(pictures), "up")
            declared = native.declarations(rows)
            # Every gap auto half the time, else each stated: at least a
            # length, or pinned, near or far.
            if rng.random() < 0.4:
                for _ in range(len(rows) - 1):
                    gap = rng.choice([None, None, 0, 120, 2000, -5])
                    frame = declared.frames[0]
                    if gap is None:
                        frame.gaps.add(at_least=rng.choice([0, 300, -1]))
                    else:
                        frame.gaps.add(nm=gap)
            self.declare(declared)
            self.statements(*rng.sample(widths, rng.choice([0, 0, 0, 1, 2])))
            argv, script, part = rng.choice(forms)
            self.placed_rows(script=script, part=part)
            expected, _ = self.assertPlacedAlike(argv)
            met["placed" if expected.placed is not None else "refused"] += 1
        self.assertGreater(min(met.values()), 5, met)

    def test_an_instance_that_a_subcell_or_a_child_owns_is_refused_alike(
        self,
    ) -> None:
        # A child block `unit`, of one rectangle, placed as `X1` by a subcell
        # `held` of the block's or by the drawing itself, its rows of cells
        # each case's: each refused alike, the normal command run whole by
        # both on the Python's runs of the lowering, which no build line
        # reaches (!1358's review; 6f). A paired subcell among other cells;
        # an instance placed by the cell and by a subcell whose part owns
        # it; one placed by a subcell's own drawing whose part doesn't own
        # it; one owned and not placed; two subcells placing one instance,
        # which the flatten names twice; a subcell's own drawing whose child
        # places a subcell's cell, which the Drawing refuses after the cells
        # are written; and a subcell placing a child of nothing drawn.
        for kind, words in (
            ("paired", b"stands among other cells"),
            ("twice", b"is placed both"),
            ("unowned", b"doesn't own it"),
            ("unplaced", b"instance X1 is not placed"),
            ("flatten", b"already has an instance X1"),
            ("drawing", b"it places the subcell X1/leaf"),
            ("empty child", b"its cell places 'X1', whose cell, 'unit', draws nothing"),
        ):
            with self.subTest(kind):
                self.setUp()
                expected, python, record = self.child_owned(kind)
                self.assertEqual(expected.status, 1, expected)
                self.assertIn(words, expected.stderr)
                if kind == "flatten":
                    # The flatten's CellError, at `finish`, which the
                    # program's record names (Sol's re-check of !1517).
                    self.assertEqual(
                        (record.stage, record.refusal_class),
                        (DrawFailure.FINISH, "CellError"),
                    )
                written = [f for f in draw_compare.WRITTEN if python[f] is not None]
                self.assertEqual(written, ["--cells"] if kind == "drawing" else [])

    def child_owned(
        self, kind: str
    ) -> tuple[Outcome, dict[str, draw_compare.Left], DrawFailure]:
        """The case `kind` of `test_an_instance_that_a_subcell_or_a_child_
        owns_is_refused_alike` run whole by both, alike: the Python's
        outcome and files, and the program's record of its failure
        (`_recorded_whole`)."""
        names = ("X1", "X2") if kind == "paired" else ("X1",)
        parent = circuit_pb2.Module(name="top")
        for name in names:
            parent.netlist.instances.add(name=name, module="unit")
        if kind == "paired":
            parent.netlist.intents.add().symmetry.CopyFrom(
                circuit_pb2.SymmetryPair(a="X1", b="X2")
            )
        unit = circuit_pb2.Module(name="unit")
        unit.netlist.SetInParent()
        leaf = circuit_pb2.Module(name="leaf")
        leaf.netlist.SetInParent()
        if kind == "drawing":
            unit.netlist.instances.add(name="leaf", module="leaf")
        if kind == "unplaced":
            parent.netlist.instances.add(name="X2", module="unit")
        package = circuit_pb2.Package(top="top", modules=[parent, unit, leaf])
        self.circuit(package)
        library = cell_pb2.Library(top="unit", pdk="sky130A")
        geometry = library.cells.add(name="unit").geometry
        if kind == "empty child":
            geometry.SetInParent()
        else:
            geometry.shapes.add(layer="nplus").rect.CopyFrom(
                cell_pb2.Rect(x1=1000, y1=1000)
            )
        if kind == "drawing":
            geometry.placements.add(name="leaf", cell="leaf", x=2000)
            marked = library.cells.add(name="leaf").geometry
            marked.subcell = True
            marked.shapes.add(layer="nplus").rect.CopyFrom(
                cell_pb2.Rect(x1=1000, y1=1000)
            )
        child = self.work / "unit.cells"
        child.write_bytes(library.SerializeToString())
        child_arg = f"//test:unit|{child}"
        given: list[str] = []
        # Of the Drawing's case, the child's cells that place a subcell's cell
        # are no child's, which the reading refuses, but a callee's, `inner`,
        # whose own drawing would have flattened it: the subcell's own
        # drawing calls it, and places what it placed.
        callees: list[str] = []
        if kind == "drawing":
            inner_part = self.work / "inner.part"
            inner_part.write_bytes(
                part_pb2.Part(name="inner", instances=["X1"]).SerializeToString()
            )
            inner = cell_pb2.Library(top="top/inner", pdk="sky130A")
            inner.cells.extend(library.cells)
            inner_top = inner.cells.add(name=inner.top).geometry
            inner_top.subcell = True
            inner_top.placements.add(name="X1", cell="unit")
            inner_cells = self.work / "inner.cells"
            inner_cells.write_bytes(inner.SerializeToString())
            callees.append(f"--callee={inner_part}|{inner_cells}")
            given += callees
        subcells = {
            "flatten": ("held", "other"),
            "paired": ("held",),
            "twice": ("held",),
            "empty child": ("held",),
        }.get(kind, ())
        for name in subcells:
            part_at = self.work / "parts" / "level_1" / name
            cell_at = self.work / "subcell_cells" / name
            part_at.mkdir(parents=True)
            cell_at.mkdir(parents=True)
            part = part_pb2.Part(name=name, instances=["X1"])
            (part_at / "part.binpb").write_bytes(part.SerializeToString())
            cut = cell_pb2.Library(top=f"top/{name}", pdk="sky130A")
            cut.cells.extend(library.cells)
            cut_top = cut.cells.add(name=cut.top).geometry
            cut_top.subcell = True
            cut_top.placements.add(name="X1", cell="unit")
            if kind == "empty child":
                cut_top.shapes.add(layer="nplus").rect.CopyFrom(
                    cell_pb2.Rect(x1=1000, y1=1000)
                )
            (cell_at / "cells.binpb").write_bytes(cut.SerializeToString())
        if subcells:
            given += [
                f"--subcells={self.work / 'parts'}",
                f"--subcell-cells={self.work / 'subcell_cells'}",
            ]
        current = None
        if kind in ("unowned", "unplaced", "drawing"):
            owned = {"unplaced": ["X1", "X2"]}.get(kind, [])
            called = ["inner"] if kind == "drawing" else []
            current = part_pb2.Part(name="active", instances=owned, subcells=called)
            part_path = self.work / "active.part"
            part_path.write_bytes(current.SerializeToString())
            given.append(f"--part={part_path}")
        rows = {
            "paired": ["held X2"],
            "twice": ["held", "X1"],
            "unowned": ["X1"],
            "unplaced": ["X2"],
            "flatten": ["held other"],
            "drawing": ["inner"],
            "empty child": ["held"],
        }[kind]
        declared = native.declarations(
            [native.instances(row, name=f"row_{i}") for i, row in enumerate(rows)]
        )
        self.declare(declared)
        # What the build's line carries besides: of a block's own drawing
        # the choices, what the lowering drew and its rows; of a subcell's
        # own the choices.
        snapshots = [f"--choices={self.work / 'out_choices.txtpb'}"]
        if current is None:
            snapshots += [
                f"--drawn={self.work / 'out_drawn.binpb'}",
                f"--lowered-rows={self.work / 'out_lowered_rows.binpb'}",
            ]
        children_given = [] if kind == "drawing" else [f"--child-cells={child_arg}"]
        argv = self.line(*given, *children_given, *snapshots, block=current is None)
        if kind not in ("paired", "empty child"):
            # The rows as the build's own step places them, which the two
            # place again and hold to.
            children = draw_reference.children_of(
                [] if kind == "drawing" else [child_arg]
            )
            placed_subcells = (
                diagram.subcells(self.work / "parts", self.work / "subcell_cells")
                if subcells
                else diagram.callees([c.removeprefix("--callee=") for c in callees])
            )
            parameters = diagram.parameters_of(
                self.work / "descriptors.binpb",
                "test.Params",
                (self.work / "parameters.binpb").read_bytes(),
            )
            layout = Layout(
                Block.of_package(package),
                self.pdk(),
                children,
                placed_subcells,
                current,
            )
            placed = diagram.place(
                layout, parameters, declared, Statements(), "//blocks/b:b"
            )
            (self.work / "rows.binpb").write_bytes(diagram.rows_of(placed))
        runs: dict[bytes, draw_compare.Ran] = {}
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        return expected, python, _recorded_whole(self.work, argv)


def _drawn_parameters(pdk: pdk_lib.Pdk) -> DrawnParameters:
    """The drawn block's parameters on `pdk`, which ledare/layout/stick's
    fixtures' diagrams draw."""
    return DrawnParameters(w=nm(560), l=nm(pdk.device_class("core").min_length_nm))


# The rows' fixture's DAC, as stick/expansion/cells_drawn_test.py draws it:
# a comparator, latch.txtpb's cell, over two arrays, half.txtpb's, its
# meets and its pass-through between them.
_DAC = """layout(
    frames = [
        frame(
            columns = [
                left_end(comparator, arrays),
                right_end(comparator, arrays),
            ],
            rows = [
                comparator := cells("XC"),
                arrays := cells("XP | XN", mirrored = ["XP"]),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
        meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
        pass_through(comparator, arrays),
    ],
)
"""


def _fixture(name: str) -> Path:
    """ledare/layout/stick's fixtures/<name>.stk, in the runfiles."""
    found = runfiles.Create()
    assert found is not None
    for given in os.environ["STICK_FIXTURES"].split():
        if given.endswith(f"/fixtures/{name}.stk"):
            path = found.Rlocation(given)
            assert path is not None
            return Path(path)
    raise FileNotFoundError(name)


class LoweringTest(_Expected):
    """The program's lowering against the Python's on the `draw` step's
    command lines of ledare/layout/stick's fixtures' diagrams, each drawn
    through the build's steps before `draw`: each request that each hands
    the lowering's program, byte for byte, the program's from a stand-in
    that replays the Python's runs of them (draw_compare.py's
    `rust_lowered`), and its outcome."""

    def setUp(self) -> None:
        super().setUp()
        self.work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))

    def line(
        self, fixture: str, written: str | None = None, pdk_name: str = "gf180mcuD"
    ) -> Argv:
        """The `draw` step's command line of fixtures/<fixture>.stk, or of
        the diagram `written`, as the diagram of the drawn block at its
        parameters on `pdk_name`, and its inputs as the build's steps write
        them before `draw`: the variant's files, the front end's
        declarations and statements, the rows that `place_rows` placed and
        the expansion."""
        work = self.work
        pdk = pdk_lib.load(pdk_name)
        drawn_p = _drawn_parameters(pdk)
        block = drawn(drawn_p, pdk)
        descriptors = Path(_runfile("DRAWN_DESCRIPTORS"))
        if written is None:
            path = _fixture(fixture)
        else:
            path = work / f"{fixture}.stk"
            path.write_text(written)
        diagram_ = diagram.Diagram(
            path, descriptors, (pdk_name,), "//ledare/tests/stick_block_test:drawn"
        )
        programs = diagram.Programs(
            Path(_runfile("STICK_DECLARATIONS")),
            Path(_runfile("STICK_EXPAND")),
            Path(_runfile("PDK_DESCRIPTORS")),
        )
        variant = diagram.variant_files(block, pdk, drawn_p, work, drawn.name)
        text = work / "parameters.txtpb"
        text.write_text(
            f"# proto-message: {variant.message}\n"
            + text_format.MessageToString(drawn_p)
        )
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(programs, diagram_, variant, declared, stated)
        placed = diagram.place(
            Layout(block, pdk),
            drawn_p,
            Declarations.FromString(declared.read_bytes()),
            Statements.FromString(stated.read_bytes()),
            diagram_.block,
        )
        rows = work / "rows.binpb"
        rows.write_bytes(diagram.rows_of(placed))
        expanded = work / "expanded.binpb"
        diagram.expand(programs, diagram_, variant, rows, expanded)
        words = [
            "draw",
            f"--block={diagram_.block}",
            f"--variant={drawn.name}",
            f"--pdk={pdk_name}",
            f"--descriptors={descriptors}",
            f"--pdks={pdk_name}",
            f"--parameters-text={text}",
            f"--parameters={variant.parameters}",
            f"--circuit-in={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            f"--diagram={path}",
            f"--pdk-descriptors={programs.pdk_descriptors}",
            f"--images={variant.images}",
            f"--declarations={declared}",
            f"--statements={stated}",
            f"--rows={rows}",
            f"--expanded={expanded}",
            f"--gds={work / 'out.gds'}",
            f"--cells={work / 'out_cells.binpb'}",
            f"--drawing={work / 'out_drawing.binpb'}",
            f"--drawn-circuit={work / 'out_drawn_circuit.binpb'}",
            f"--circuit={work / 'out_circuit.binpb'}",
            f"--choices={work / 'out_choices.txtpb'}",
            f"--drawn={work / 'out_drawn.binpb'}",
            f"--lowered-rows={work / 'out_lowered_rows.binpb'}",
        ]
        return [os.fsencode(word) for word in words]

    def subcells_line(
        self, fixture: str, depth: int, pdk_name: str = "gf180mcuD"
    ) -> tuple[Argv, Path]:
        """The block's own `draw` step's command line of fixtures/<fixture>.stk,
        whose subcells, `depth` levels of them, are drawn first, each level's
        as the build's template draws it (`diagram.drawn_with_subcells`); and
        the directory of the level-1 subcells' cells that it reads, for a
        test to seed."""
        work = self.work
        pdk = pdk_lib.load(pdk_name)
        drawn_p = _drawn_parameters(pdk)
        block = drawn(drawn_p, pdk)
        descriptors = Path(_runfile("DRAWN_DESCRIPTORS"))
        diagram_ = diagram.Diagram(
            _fixture(fixture),
            descriptors,
            (pdk_name,),
            "//ledare/tests/stick_block_test:drawn",
        )
        programs = diagram.Programs(
            Path(_runfile("STICK_DECLARATIONS")),
            Path(_runfile("STICK_EXPAND")),
            Path(_runfile("PDK_DESCRIPTORS")),
        )
        variant = diagram.variant_files(block, pdk, drawn_p, work, drawn.name)
        text = work / "parameters.txtpb"
        text.write_text(
            f"# proto-message: {variant.message}\n"
            + text_format.MessageToString(drawn_p)
        )
        diagram.drawn_with_subcells(
            programs, diagram_, variant, block, pdk, None, drawn_p, work, depth
        )
        words = [
            "draw",
            f"--block={diagram_.block}",
            f"--variant={drawn.name}",
            f"--pdk={pdk_name}",
            f"--descriptors={descriptors}",
            f"--pdks={pdk_name}",
            f"--parameters-text={text}",
            f"--parameters={variant.parameters}",
            f"--circuit-in={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            f"--diagram={work / 'source'}",
            f"--pdk-descriptors={programs.pdk_descriptors}",
            f"--images={variant.images}",
            f"--declarations={work / 'declarations.binpb'}",
            f"--statements={work / 'statements.binpb'}",
            f"--rows={work / 'rows.binpb'}",
            f"--expanded={work / 'expanded.binpb'}",
            f"--subcells={work / 'parts'}",
            f"--subcell-cells={work / 'level_1_cells'}",
            f"--gds={work / 'out.gds'}",
            f"--cells={work / 'out_cells.binpb'}",
            f"--drawing={work / 'out_drawing.binpb'}",
            f"--drawn-circuit={work / 'out_drawn_circuit.binpb'}",
            f"--circuit={work / 'out_circuit.binpb'}",
            # What the build's line of a block's own drawing carries besides.
            f"--choices={work / 'out_choices.txtpb'}",
            f"--drawn={work / 'out_drawn.binpb'}",
            f"--lowered-rows={work / 'out_lowered_rows.binpb'}",
        ]
        return [os.fsencode(word) for word in words], work / "level_1_cells"

    def test_subcells_are_flattened_alike(self) -> None:
        # nested.stk on gf180mcuD, its transistor two levels deep: the
        # block's own layout flattening `held`, which flattened `single`
        # before, alike through `finish`, its records and scopes; and with
        # `held`'s own records seeded, as its library holds them: a quarter
        # and a half turn, a statement of matched enclosures without its
        # `why`, two dummies of one kind, which join, and its scope of
        # `single` turned a quarter, whose place composes with `held`'s
        # (Opus's review of !1334). A partial same metal of a subcell's the
        # block's own checks refuse here, the block stating no group whole,
        # so finishing_tests.rs holds its scope.
        argv, cells = self.subcells_line("nested", 2)
        expected = self.assertCheckedAlike(argv)
        self.assertEqual(expected.status, 0, expected)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.terminal, "freeze")
        self.assertTrue(expected.placed.cell.subcells, expected.placed.cell)
        held = cells / "held" / "cells.binpb"
        drawn_library = cell_pb2.Library.FromString(held.read_bytes())

        def seeded(change: Callable[[Any], None]) -> None:
            library = cell_pb2.Library()
            library.CopyFrom(drawn_library)
            top = next(c for c in library.cells if c.name == library.top)
            change(top.geometry)
            held.write_bytes(library.SerializeToString(deterministic=True))

        def records(geometry: Any) -> None:
            for device, rotation in (("C9", 90), ("C8", 180)):
                plate = geometry.turned.add(
                    device=device, rotation=rotation
                ).plates.add()
                plate.x0, plate.y0, plate.x1, plate.y1 = 0, 0, 10, 20
            geometry.no_matched_enclosures.add(devices=["M1"])
            for _ in range(2):
                dummy = geometry.dummies.add(name="dummy7")
                dummy.mosfet.CopyFrom(
                    circuit_pb2.Mosfet(
                        d="s", g="s", s="s", b="s", cell="nfet_03v3", fingers=1
                    )
                )
            self.assertTrue(geometry.subcells, geometry)
            geometry.subcells[0].rotation = 90

        seeded(records)
        expected = self.assertCheckedAlike(argv)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.terminal, "freeze", expected.placed.refusal)
        cell = expected.placed.cell if expected.placed else cell_pb2.Geometry()
        self.assertEqual([t.device for t in cell.turned], ["C9"])
        self.assertEqual([d.mosfet.fingers for d in cell.dummies], [2])

        # A turn of none of the four, which both refuse at the flatten.
        def unturned(geometry: Any) -> None:
            geometry.turned.add(device="C7", rotation=1)

        seeded(unturned)
        expected = self.assertCheckedAlike(argv)
        self.assertEqual(expected.status, 1, expected)
        self.assertIn(
            "rotation must be a multiple of 90, not 1", expected.stderr.decode()
        )

    def assertRefusedWholeAlike(self, argv: Argv) -> Outcome:  # noqa: N802
        """`argv` drawn through `finish` alike (`assertCheckedAlike`), and
        run whole by both, the normal command, each writing into a
        directory of its own on the Python's runs of the lowering: alike,
        outcome and files, refused, status 1, and no file written, as
        every refusal before `generate.write` leaves none; the Python's
        whole outcome."""
        self.assertCheckedAlike(argv)
        runs: dict[bytes, draw_compare.Ran] = {}
        draw_compare.python_lowered(argv, runs)
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        self.assertEqual(expected.status, 1, expected)
        self.assertEqual([f for f in python if python[f] is not None], [])
        return expected

    def test_a_subcells_cells_that_no_build_draws_are_refused_alike(self) -> None:
        # nested.stk on gf180mcuD, `held`'s cells seeded as no build draws
        # them, each refused alike where the rows of the block's own layout
        # place `held`, which read its cells before its flatten would (6f):
        # a dummy of no MOSFET's, which `Cell.dummy` refuses, and a cell of
        # nothing drawn. The flatten's own refusals of them follow the rows'
        # in both, so that neither reaches them. Each through `finish` and
        # whole, writing no file.
        argv, cells = self.subcells_line("nested", 2)
        held = cells / "held" / "cells.binpb"
        drawn_library = cell_pb2.Library.FromString(held.read_bytes())

        def no_mosfet(geometry: Any) -> None:
            geometry.dummies.add(name="dummy7")

        def nothing(geometry: Any) -> None:
            for field in ("shapes", "pins", "placements"):
                geometry.ClearField(field)

        for name, change, words in (
            (
                "no MOSFET",
                no_mosfet,
                b"dummy dummy7 of drawn_4904cf8cd96f/held is not a MOSFET",
            ),
            (
                "nothing drawn",
                nothing,
                b"its cell, drawn_4904cf8cd96f/held, draws nothing",
            ),
        ):
            with self.subTest(name):
                library = cell_pb2.Library()
                library.CopyFrom(drawn_library)
                top = next(c for c in library.cells if c.name == library.top)
                change(top.geometry)
                held.write_bytes(library.SerializeToString(deterministic=True))
                expected = self.assertRefusedWholeAlike(argv)
                self.assertIn(
                    b"the rows that its stick diagram declares can't be placed",
                    expected.stderr,
                )
                self.assertIn(words, expected.stderr)

    def test_a_subcells_device_that_its_part_doesnt_own_is_refused_alike(self) -> None:
        # nested.stk on gf180mcuD, `single`'s own drawing, its part seeded
        # without M1, which its rows draw: `finish`'s `fingers` refuses the
        # device drawn that the subcell doesn't own, alike, through `finish`
        # and whole (!1358's review; 6f).
        argv, _ = self.subcells_line("nested", 2)
        work = self.work
        at = work / "subcells" / "level_2" / "single"
        part_path = at / "part.binpb"
        part = part_pb2.Part.FromString(part_path.read_bytes())
        self.assertIn("M1", part.devices)
        part.devices.remove("M1")
        part_path.write_bytes(part.SerializeToString())
        kept = (
            b"--block=",
            b"--variant=",
            b"--pdk=",
            b"--descriptors=",
            b"--pdks=",
            b"--parameters-text=",
            b"--parameters=",
            b"--circuit-in=",
            b"--pdk-descriptor=",
            b"--pdk-descriptors=",
            b"--images=",
        )
        words = [
            *(w for w in argv if w.startswith(kept)),
            *_words(
                f"--diagram={at / 'source.stk'}",
                f"--part={part_path}",
                f"--declarations={at / 'declarations.binpb'}",
                f"--statements={at / 'rows_statements.binpb'}",
                f"--rows={work / 'single_rows.binpb'}",
                f"--expanded={work / 'single_expanded.binpb'}",
                f"--cells={work / 'single_cells.binpb'}",
                f"--drawing={work / 'single_drawing.binpb'}",
                f"--choices={work / 'single_choices.txtpb'}",
            ),
        ]
        line = [b"draw", *words]
        expected = self.assertRefusedWholeAlike(line)
        self.assertIn(
            b"M1 is drawn, but the part of the subcell drawn_4904cf8cd96f/single "
            b"doesn't own it",
            expected.stderr,
        )

    def test_a_subcells_records_past_64_bits_are_refused_alike(self) -> None:
        # nested_turned.stk on gf180mcuD, `held` placed turned a quarter, its
        # cells seeded with each record at the edge of 64 bits, or of 32,
        # which its flatten refuses alike, through `finish` and whole, as
        # no build draws them (6f; !1358's review): a turned record, a G13
        # finding's line, a G13 outcome's line and an end pad's cut, each of
        # the whole 64-bit range, which the turn moves past it; `held`'s
        # scope of `single` at the edges, and turned by no quarter; and two
        # dummies of one kind, of 2^31 - 1 fingers and of 1, whose join is
        # past 32 bits.
        argv, cells = self.subcells_line("nested_turned", 2)
        held = cells / "held" / "cells.binpb"
        original = held.read_bytes()
        least, most = -(1 << 63), (1 << 63) - 1

        def whole(rect: Any) -> None:
            rect.x0, rect.y0, rect.x1, rect.y1 = least, least, most, most

        def turned(geometry: Any) -> None:
            whole(geometry.turned.add(device="C9", rotation=90).plates.add())

        def recorded(kind: str) -> Callable[[Any], None]:
            def seeded(geometry: Any) -> None:
                record = getattr(geometry, kind).add()
                shape = record.cut if kind == "end_pad_outcomes" else record.line
                shape.layer = "m1"
                whole(shape.rect)

            return seeded

        def scope(geometry: Any) -> None:
            geometry.subcells[0].x, geometry.subcells[0].y = most, least

        def unturned(geometry: Any) -> None:
            geometry.subcells[0].rotation = 1

        def dummies(geometry: Any) -> None:
            for fingers in ((1 << 31) - 1, 1):
                geometry.dummies.add(name="dummy7").mosfet.CopyFrom(
                    circuit_pb2.Mosfet(
                        d="s", g="s", s="s", b="s", cell="nfet_03v3", fingers=fingers
                    )
                )

        overflow = "a coordinate past the 64 bits that a Rect or a Transform holds"
        for name, change, refused in (
            ("turned", turned, None),
            ("G13 finding", recorded("g13_lines"), None),
            ("G13 outcome", recorded("g13_outcomes"), None),
            ("end pad", recorded("end_pad_outcomes"), None),
            ("scope", scope, None),
            ("unturned scope", unturned, b"rotation must be a multiple of 90, not 1"),
            ("dummies", dummies, b"Value out of range: 2147483648"),
        ):
            with self.subTest(name):
                library = cell_pb2.Library.FromString(original)
                top = next(c for c in library.cells if c.name == library.top)
                change(top.geometry)
                held.write_bytes(library.SerializeToString(deterministic=True))
                expected = self.assertRefusedWholeAlike(argv)
                if refused is None:
                    # An OverflowError, which the step doesn't catch.
                    self.assertEqual(
                        expected.failed and expected.failed[0], "OverflowError"
                    )
                    self.assertEqual(expected.said, overflow)
                else:
                    self.assertIn(refused, expected.stderr)
                    # The program's record: the rows' step's refusal of a
                    # scope turned otherwise, which names no class; and at
                    # `finish`, protobuf's ValueError of a dummy past its
                    # field's range, which it names (Sol's re-check of
                    # !1517).
                    record = _recorded_whole(self.work, argv)
                    self.assertEqual(
                        (record.kind, record.stage, record.refusal_class),
                        (DrawFailure.REFUSED, DrawFailure.ROWS, "")
                        if name == "unturned scope"
                        else (DrawFailure.REFUSED, DrawFailure.FINISH, "ValueError"),
                    )

    def test_a_fill_exclusion_names_a_subcell_alike(self) -> None:
        # nested.stk on gf180mcuD, its block's own layout keeping the fill out
        # of `held`'s area by its name, which `exclude_fill` takes as a block
        # of the layout's, a subcell: `finish` then refuses it alike, as
        # `held` states no area of its own, through `finish` and whole,
        # writing no file (6f).
        argv, _ = self.subcells_line("nested", 2)
        self.expansion(
            lambda e: e.fill_exclusions.add(
                members=["held"], why="Keep the fill out of the held transistor"
            )
        )
        expected = self.assertCheckedAlike(argv)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.terminal, "refuse")
        self.assertIn(b"held states no area of its own", expected.placed.refusal)
        expected = self.assertRefusedWholeAlike(argv)
        self.assertIn(b"held states no area of its own", expected.stderr)

    def dac_line(self) -> tuple[Argv, Any]:
        """The `draw` step's command line of the rows' fixture's DAC
        (`_DAC`), its blocks each of its module alone and its children's
        cells latch.txtpb's and half.txtpb's, given as the children's, on
        gf180mcuD, its inputs as the build's steps write them before
        `draw`; and its rows as placed."""
        work = self.work
        package = circuit_pb2.Package.FromString(
            Path(_runfile("CELLS_CIRCUIT")).read_bytes()
        )
        modules = {m.name: m for m in package.modules}

        def alone(name: str) -> Block:
            return Block(circuit_pb2.Package(top=name, modules=[modules[name]]))

        block = Block(
            circuit_pb2.Package(top="dac", modules=package.modules),
            _blocks={i.name: alone(i.module) for i in modules["dac"].netlist.instances},
        )
        libraries = []
        for key in ("LATCH", "HALF"):
            library = text_format.Parse(
                Path(_runfile(key)).read_text(), cell_pb2.Library()
            )
            library.pdk = "gf180mcuD"
            libraries.append(library)
        pdk = pdk_lib.load("gf180mcuD")
        drawn_p = _drawn_parameters(pdk)
        descriptors = Path(_runfile("DRAWN_DESCRIPTORS"))
        programs = diagram.Programs(
            Path(_runfile("STICK_DECLARATIONS")),
            Path(_runfile("STICK_EXPAND")),
            Path(_runfile("PDK_DESCRIPTORS")),
        )
        variant = diagram.variant_files(block, pdk, drawn_p, work, "dac")
        path = work / "dac.stk"
        path.write_text(_DAC)
        diagram_ = diagram.Diagram(path, descriptors, ("gf180mcuD",), "//test:dac")
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(programs, diagram_, variant, declared, stated)
        children = []
        for library in libraries:
            cells = work / f"{library.top}.cells"
            cells.write_bytes(library.SerializeToString())
            children.append(f"--child-cells=//test:{library.top}|{cells}")
        given = ChildCells(
            ChildCell.of_library(lib, f"//test:{lib.top}") for lib in libraries
        )
        placed = diagram.place(
            Layout(block, pdk, given),
            drawn_p,
            Declarations.FromString(declared.read_bytes()),
            Statements.FromString(stated.read_bytes()),
            diagram_.block,
        )
        rows = work / "rows.binpb"
        rows.write_bytes(diagram.rows_of(placed))
        expanded = work / "expanded.binpb"
        diagram.expand(programs, diagram_, variant, rows, expanded)
        text = work / "parameters.txtpb"
        text.write_text(
            f"# proto-message: {variant.message}\n"
            + text_format.MessageToString(drawn_p)
        )
        words = [
            "draw",
            "--block=//test:dac",
            "--variant=dac",
            "--pdk=gf180mcuD",
            "--pdks=gf180mcuD",
            f"--descriptors={descriptors}",
            f"--parameters-text={text}",
            f"--parameters={variant.parameters}",
            f"--circuit-in={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            f"--diagram={path}",
            f"--pdk-descriptors={programs.pdk_descriptors}",
            f"--images={variant.images}",
            f"--declarations={declared}",
            f"--statements={stated}",
            f"--rows={rows}",
            f"--expanded={expanded}",
            *children,
            *(
                f"--{name}={work / ('out-' + name)}"
                for name in (
                    "gds",
                    "cells",
                    "drawing",
                    "drawn-circuit",
                    "circuit",
                    "choices",
                    "drawn",
                    "lowered-rows",
                )
            ),
        ]
        return [os.fsencode(word) for word in words], placed

    def assertLoweredAlike(self, argv: Argv) -> Outcome:  # noqa: N802
        """`argv` lowered alike, each request byte for byte, or refused
        alike; the Python's outcome."""
        runs: dict[bytes, draw_compare.Ran] = {}
        expected = draw_compare.python_lowered(argv, runs)
        found = draw_compare.rust_lowered(_runfile("DRAW"), argv, self.work, runs)
        self.assertEqual(_alike(expected, found), [], expected)
        return expected

    def assertRecordedAlike(  # noqa: N802
        self, argv: Argv
    ) -> tuple[Outcome, DrawFailure]:
        """`argv` refused alike (`assertLoweredAlike`), the program given its
        failure's record too (`--failure`), which changes nothing that it
        writes before `finish`, where the comparison stops it: the Python's
        outcome and the program's record."""
        runs: dict[bytes, draw_compare.Ran] = {}
        expected = draw_compare.python_lowered(argv, runs)
        written = self.work / "failure.binpb"
        written.unlink(missing_ok=True)
        found = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [*argv, b"--failure=" + os.fsencode(written)],
            self.work,
            runs,
        )
        self.assertEqual(_alike(expected, found), [], expected)
        return expected, DrawFailure.FromString(written.read_bytes())

    def given(self, argv: Argv, flag: str) -> Path:
        """The file that `argv` gives as `--<flag>`."""
        prefix = f"--{flag}=".encode()
        return Path(
            os.fsdecode(next(w[len(prefix) :] for w in argv if w.startswith(prefix)))
        )

    def test_what_the_statements_check_raises_ends_alike(self) -> None:
        # transistor.stk on gf180mcuD: what the check of statements raises,
        # where the rows are placed on the diagram's statements and where
        # the lowering's step states the expansion's, ends both alike, in
        # the Python's class and words, where the lowering is compared
        # (Sol's re-check of !1317 and review of !1329): the circuit's
        # symmetry of a part that the package lacks, a KeyError, or of a
        # device of no kind, a ValueError, which the step says after its
        # banner; a width on a PDK of no metals, an IndexError; and the
        # matched devices' enclosures on a PDK of no matched cuts' figures,
        # the rules' TechError, a ValueError too. A statement's value's own
        # failure no statement of a message's reaches.
        def missing(package: circuit_pb2.Package) -> None:
            mirror = package.modules[0].netlist.intents.add().mirrored
            mirror.a, mirror.b = "M1", "M9"

        def kindless(package: circuit_pb2.Package) -> None:
            package.modules[0].netlist.devices.add(name="X9")
            mirror = package.modules[0].netlist.intents.add().mirrored
            mirror.a, mirror.b = "M1", "X9"

        def no_metals(pdk: pdk_pb2.Pdk) -> None:
            pdk.layout.ClearField("metals")

        def no_matched_cuts(pdk: pdk_pb2.Pdk) -> None:
            pdk.signoff.ClearField("matched_cuts")

        def relaxed(stated: Any) -> None:
            added = stated.statements.add().no_end_pads
            added.nets.append("d")
            added.why = "the symmetry read"

        def widened(stated: Any) -> None:
            added = stated.statements.add().widened
            added.nets.append("d")
            added.nm = 400
            added.layers.append("m2")

        def declined(stated: Any) -> None:
            added = stated.statements.add().no_matched_enclosures
            added.devices.append("M1")
            added.why = "the rules read"

        def kindless_statement(stated: Any) -> None:
            stated.statements.add()

        # The diagram stating nothing, so that the rows are placed on no
        # statement and the expansion's are the first that the check reads.
        single = '        single_cuts(["d", "s"]),\n'
        text = _fixture("transistor").read_text()
        self.assertIn(single, text)
        bare = text.replace(single, "")
        Change = Callable[[Any], None] | None
        cases: tuple[tuple[str, bool, Change, Change, Change, Change, Any], ...] = (
            # Each its name, whether the diagram states nothing, its changes
            # of the circuit, the PDK, the rows' statements and the
            # expansion, and the Python's traceback, None of a refusal.
            (
                "a missing part, rows",
                False,
                missing,
                None,
                None,
                None,
                ("KeyError", None),
            ),
            ("a kindless device, rows", False, kindless, None, None, None, None),
            (
                "a missing part, expansion",
                True,
                missing,
                None,
                None,
                relaxed,
                ("KeyError", None),
            ),
            ("a kindless device, expansion", True, kindless, None, None, relaxed, None),
            # A statement of no kind, which `statement_of_message` refuses, a
            # ValueError too.
            (
                "a statement of no kind, expansion",
                True,
                None,
                None,
                None,
                kindless_statement,
                None,
            ),
            (
                "no metals, expansion",
                True,
                None,
                no_metals,
                None,
                widened,
                ("IndexError", None),
            ),
            (
                "no matched cuts, rows",
                True,
                None,
                no_matched_cuts,
                declined,
                None,
                None,
            ),
            # The matched devices' enclosures declined once the rows are
            # drawn, which `Layout.state` refuses, a LayoutError.
            (
                "enclosures declined late, expansion",
                True,
                None,
                None,
                None,
                declined,
                None,
            ),
        )
        # The program's record of each, which a drawer in a tool's process
        # reads (draw_failure.proto): the step that failed and, of a refusal
        # that the lowering's step raised as another class than LayoutError
        # itself, that class, `statement_of_message`'s and the check's
        # ValueError, not `Layout.state`'s LayoutError (Sol's review of
        # !1517); the rows' step's of none, as the harness gives a refusal
        # there no kind.
        recorded = {
            "a missing part, rows": (DrawFailure.ROWS, ""),
            "a kindless device, rows": (DrawFailure.ROWS, ""),
            "a missing part, expansion": (DrawFailure.LOWERING, ""),
            "a kindless device, expansion": (DrawFailure.LOWERING, "ValueError"),
            "a statement of no kind, expansion": (DrawFailure.LOWERING, "ValueError"),
            "no metals, expansion": (DrawFailure.LOWERING, ""),
            "no matched cuts, rows": (DrawFailure.ROWS, ""),
            "enclosures declined late, expansion": (DrawFailure.LOWERING, ""),
        }
        self.assertEqual(sorted(recorded), sorted(c[0] for c in cases))
        for name, stating_nothing, circuit, pdk, rows, expansion, failed in cases:
            with self.subTest(name):
                argv = (
                    self.line("bare", bare)
                    if stating_nothing
                    else self.line("transistor")
                )
                stated = Statements.FromString(
                    self.given(argv, "statements").read_bytes()
                )
                self.assertEqual(not stated.statements, stating_nothing, stated)
                for flag, kind, change in (
                    ("circuit-in", circuit_pb2.Package, circuit),
                    ("pdk-descriptor", pdk_pb2.Pdk, pdk),
                    ("statements", Statements, rows),
                ):
                    if change is not None:
                        path = self.given(argv, flag)
                        message = kind.FromString(path.read_bytes())
                        change(message)
                        path.write_bytes(message.SerializeToString())
                if expansion is not None:
                    self.expansion(expansion)
                expected, record = self.assertRecordedAlike(argv)
                self.assertEqual(
                    (expected.status, expected.failed), (1, failed), expected
                )
                self.assertEqual(
                    (record.kind, record.stage, record.refusal_class),
                    (
                        DrawFailure.RAISED if failed else DrawFailure.REFUSED,
                        *recorded[name],
                    ),
                    expected.stderr,
                )

    def test_a_diagram_is_lowered_alike(self) -> None:
        # transistor.stk: each request alike, and the drawing's state once
        # what it drew is applied, field by field; and once with the
        # lowering's program itself, which the program finds in its
        # runfiles and runs as `result_of` runs it, its state alike too.
        argv = self.line("transistor")
        expected = self.assertLoweredAlike(argv)
        self.assertEqual(expected.status, 0, expected)
        self.assertTrue(expected.requests)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.lowerings, 1)
        real = draw_compare.rust_lowered(_runfile("DRAW"), argv, self.work, None)
        self.assertEqual((real.status, real.stderr), (0, b""), real)
        self.assertEqual(_placed_alike(expected.placed, real), [])

    def test_rows_placed_again_at_a_decision_are_drawn_on_alike(self) -> None:
        # conflict.stk with its gap free: the first request's solve moves
        # the rows apart, its decision, and the rows placed again there are
        # drawn on, the drawing request alike too.
        text = _fixture("conflict").read_text()
        free = text.replace("        exact_gap(ground, m1, 0),\n", "")
        self.assertNotEqual(free, text)
        expected = self.assertLoweredAlike(self.line("widened", free))
        self.assertEqual(expected.status, 0, expected)
        kinds = [
            lowering_pb2.LoweringRequest.FromString(r).WhichOneof("request")
            for r in expected.requests
        ]
        self.assertEqual(kinds, ["first", "drawing"])

    def test_the_expansions_statements_are_stated_alike(self) -> None:
        # conflict_stated.stk with its gap free: its `no_end_pads`, which
        # the drawing states, stated before the lowering, which its first
        # request carries, alike.
        text = _fixture("conflict_stated").read_text()
        free = text.replace("        exact_gap(ground, m1, 0),\n", "")
        self.assertNotEqual(free, text)
        expected = self.assertLoweredAlike(self.line("stated", free))
        self.assertEqual(expected.status, 0, expected)
        first = lowering_pb2.LoweringRequest.FromString(expected.requests[0]).first
        self.assertEqual(
            [m.WhichOneof("kind") for m in first.stated].count("no_end_pads"), 1
        )

    def changed(
        self,
        argv: Argv,
        change: Callable[[lowering_pb2.Result], None],
        at: int = 0,
        more: Argv | None = None,
    ) -> tuple[Outcome, Outcome]:
        """`argv` lowered once, then again by both with the result of its
        `at`th request changed by `change`: the Python's outcome and the
        program's, each given the same results, the program `more` of its
        own flags."""
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs)
        request = first.requests[at]
        status, out, said = runs[request]
        result = lowering_pb2.Result.FromString(out)
        change(result)
        runs[request] = (status, result.SerializeToString(), said)
        expected = draw_compare.python_lowered(argv, runs)
        found = draw_compare.rust_lowered(
            _runfile("DRAW"), [*argv, *(more or [])], self.work, runs
        )
        return expected, found

    def test_a_result_that_the_messages_refuse_is_refused_alike(self) -> None:
        # A drawing of nothing, a result that names no limits, and a
        # conflict between the rows that its messages refuse, which the
        # Python refuses before it asks for its room: each a ProgramError
        # in the messages' words, alike, and no room asked for.
        def nothing(result: lowering_pb2.Result) -> None:
            result.drawn.CopyFrom(lowering_pb2.Drawn())

        def unlimited(result: lowering_pb2.Result) -> None:
            result.ClearField("limits")

        def conflict(result: lowering_pb2.Result) -> None:
            failed = result.failure.conflict
            failed.conflict.SetInParent()
            failed.crossings.SetInParent()

        argv = self.line("transistor")
        written = self.work / "failure.binpb"
        for change in (nothing, unlimited, conflict):
            with self.subTest(change.__name__):
                written.unlink(missing_ok=True)
                expected, found = self.changed(
                    argv, change, more=[b"--failure=" + os.fsencode(written)]
                )
                self.assertEqual(_alike(expected, found), [])
                self.assertEqual(expected.failed and expected.failed[0], "ProgramError")
                self.assertEqual(len(found.requests), 1, found)
                # The program's record of it, each part apart, which a drawer
                # in a tool's process raises again as lowered.py's
                # ProgramError (Sol's re-check of !1379).
                record = DrawFailure.FromString(written.read_bytes())
                self.assertEqual(record.kind, DrawFailure.RAISED)
                self.assertEqual(record.error_class, "ProgramError")
                self.assertEqual(record.words, expected.said)

    def test_a_conflicts_room_is_said_alike_of_every_result(self) -> None:
        # conflict.stk, whose diagram pins its rows' gap, so that the room
        # is found as the conflict's words are said; and the same diagram
        # with the gap free, its first request's result that conflict, so
        # that the room is found at once and the conflict led by what can't
        # hold whatever the gaps (lowered.py's `_failed`): the room's
        # request given each kind of result, the room as found, no room, a
        # work limit, named or not, other failures, a drawing's kind, a
        # room whatever the gaps or undetermined, one that the messages
        # refuse, and the program's own ends; each said alike, byte for
        # byte, after the same requests. And the program's record of each,
        # which a drawer in a tool's process reads (draw_failure.proto): the
        # lowering's failure that its words say, the limits that the first
        # request was solved at, and the room as found, none, or why it
        # couldn't be found; of a work limit met finding it as the words ask
        # for it, the conflict, as the Python's ConstraintError whose words
        # say the limit, and that limit apart (Sol's review of !1517); of one
        # met finding it at once, that limit, and of the conflict led by what
        # no gaps fix that conflict, each with no room, as the error that the
        # Python raised in its place holds none; and of each, the lowering's
        # step, of no class.
        free = (
            _fixture("conflict")
            .read_text()
            .replace("        exact_gap(ground, m1, 0),\n", "")
        )
        widened = self.line("widened", free)
        widened_runs: dict[bytes, draw_compare.Ran] = {}
        decided = draw_compare.python_lowered(widened, widened_runs)
        decision = lowering_pb2.Result.FromString(widened_runs[decided.requests[0]][1])
        self.assertEqual(decision.WhichOneof("result"), "decision")
        # Each diagram's inputs in the work's same files: the pinned one's
        # written last, and the freed one's rewritten for its own cases.
        pinned = self.line("conflict")
        runs: dict[bytes, draw_compare.Ran] = {}
        said = draw_compare.python_lowered(pinned, runs)
        first, room = said.requests
        conflict = lowering_pb2.Result.FromString(runs[first][1])
        self.assertEqual(conflict.failure.WhichOneof("failure"), "conflict")

        def failure(error: Exception) -> lowering_pb2.Result:
            found = lowering_pb2.Result(failure=messages.failure_of(error))
            found.limits.CopyFrom(conflict.limits)
            return found

        def result(**given: Any) -> lowering_pb2.Result:
            found = lowering_pb2.Result(**given)
            found.limits.CopyFrom(conflict.limits)
            return found

        # The room's own conflict, whatever the gaps: the first request's
        # rows in the other order, each with its factor, so that a record of
        # the first request's rows, where the words lead with the room's,
        # shows.
        own = type(conflict.failure.conflict.conflict)()
        own.CopyFrom(conflict.failure.conflict.conflict)
        rows = list(own.rows)
        del own.rows[:]
        own.rows.extend(reversed(rows))
        own.factors.factors[:] = list(reversed(own.factors.factors))
        self.assertNotEqual(own, conflict.failure.conflict.conflict)
        whatever = result(room=lowering_pb2.Room(conflict=own))
        framed = result(room=lowering_pb2.Room(conflict=own, framed=True))
        unproven = Unproven(
            Corner("native.ground.rail", "m1.d", "m1", "s", 100, "width", 140),
            [Lack("native.ground.rail", "m1", "m1.d", "m2", "", "")],
            0,
            None,
        )
        undetermined = result(room=lowering_pb2.Room(framed=True))
        undetermined.room.undetermined.unanchored.names.append("t_d.y")
        refused = result(
            room=lowering_pb2.Room(conflict=conflict.failure.conflict.conflict)
        )
        refused.room.conflict.factors.factors[:] = ["x"] * len(
            refused.room.conflict.rows
        )
        limit = WorkLimit.of("room", "level 1", Limit("work", 10.0), [], None)
        named = WorkLimit.of(
            "room",
            "level 1",
            Limit("work", 10.0),
            [],
            OpenChoices(
                pairs=(OpenPair(("native.ground.rail", "t_d.d/m1.d.sd.1.via"), 1),)
            ),
        )
        # A limit whose words can't be said, an open pair of no items, which
        # locating it raises an IndexError of (Sol's review of !1507): of a
        # room found when its words ask, the room couldn't be found, by that
        # error, after the conflict's words; at once, that error.
        unsayable = WorkLimit.of(
            "room",
            "level 1",
            Limit("work", 10.0),
            [],
            OpenChoices(pairs=(OpenPair((), 1),)),
        )
        given: dict[str, draw_compare.Ran | None] = {
            "found": None,
            "no room": (0, result(no_room=True).SerializeToString(), b""),
            "a work limit": (0, failure(limit).SerializeToString(), b""),
            "a work limit that names its pairs": (
                0,
                failure(named).SerializeToString(),
                b"",
            ),
            "a work limit that can't be said": (
                0,
                failure(unsayable).SerializeToString(),
                b"",
            ),
            "a refusal": (
                0,
                failure(LayoutError("a refusal")).SerializeToString(),
                b"",
            ),
            "unanchored": (0, failure(Unanchored(["m1.y"])).SerializeToString(), b""),
            "box dependent": (
                0,
                failure(BoxDependent(["m1.y"])).SerializeToString(),
                b"",
            ),
            "unproven": (0, failure(unproven).SerializeToString(), b""),
            "unspecified": (
                0,
                failure(UnspecifiedGeometry("u")).SerializeToString(),
                b"",
            ),
            "a fault": (0, failure(Fault("f")).SerializeToString(), b""),
            "a cell's": (0, failure(CellError("c")).SerializeToString(), b""),
            "a PDK's": (0, failure(TechError("t")).SerializeToString(), b""),
            "a conflict": (0, conflict.SerializeToString(), b""),
            "a decision": (
                0,
                result(decision=decision.decision).SerializeToString(),
                b"",
            ),
            "whatever the gaps": (0, whatever.SerializeToString(), b""),
            "whatever the gaps between frames": (0, framed.SerializeToString(), b""),
            "undetermined": (0, undetermined.SerializeToString(), b""),
            "refused by the messages": (0, refused.SerializeToString(), b""),
            "a panic": (3, b"", b"thread 'main' panicked\n"),
            "malformed": (1, b"", b"lower: - is malformed: a request's words\n"),
            "its I/O": (4, b"", b"lower: its I/O\n"),
            "undecodable": (0, b"\xff", b""),
        }
        words: dict[str, bytes] = {}
        records: dict[str, DrawFailure] = {}
        written = self.work / "failure.binpb"

        def each(
            argv: Argv, base: dict[bytes, draw_compare.Ran], asked: bytes, at: str
        ) -> None:
            for name, ran in given.items():
                with self.subTest(name + at):
                    changed = dict(base)
                    if ran is not None:
                        changed[asked] = ran
                    expected = draw_compare.python_lowered(argv, changed)
                    written.unlink(missing_ok=True)
                    found = draw_compare.rust_lowered(
                        _runfile("DRAW"),
                        [*argv, b"--failure=" + os.fsencode(written)],
                        self.work,
                        changed,
                    )
                    self.assertEqual(_alike(expected, found), [], expected)
                    self.assertEqual(len(expected.requests), 2, expected)
                    self.assertEqual(expected.status, 1, expected)
                    words[name + at] = expected.stderr
                    records[name + at] = DrawFailure.FromString(written.read_bytes())

        each(pinned, runs, room, "")
        widened = self.line("widened", free)
        status, _, ran = widened_runs[decided.requests[0]]
        widened_runs[decided.requests[0]] = (status, conflict.SerializeToString(), ran)
        at_once = draw_compare.python_lowered(widened, widened_runs)
        self.assertEqual(len(at_once.requests), 2, at_once)
        each(widened, widened_runs, at_once.requests[1], " at once")
        self.assertIn(b"which the diagram pins nearer", words["found"])
        self.assertIn(b"conflict.stk", words["found"])
        self.assertIn(
            b"whatever the gaps, every row's order", words["whatever the gaps"]
        )
        self.assertIn(
            b"constraints, whatever the gaps between the rows, every",
            words["whatever the gaps at once"],
        )
        self.assertIn(
            b"whatever the gaps between the rows and the frames, every row's order",
            words["whatever the gaps between frames"],
        )
        self.assertIn(
            b"constraints, whatever the gaps between the rows and the frames, every",
            words["whatever the gaps between frames at once"],
        )
        self.assertIn(b"could not be determined", words["undetermined"])
        self.assertIn(b"the room's metric solve", words["a work limit"])
        self.assertIn(b"the room's metric solve", words["a work limit at once"])
        self.assertIn(
            b"The pairs whose order", words["a work limit that names its pairs"]
        )
        # Each said whole after the drawing step's whole banner, of its
        # diagram, the pinned gap's and the one whose room is found at once:
        # what room_test held of stick_layout's `main`, of a limit met
        # finding the room, until step 8c-2 of proposals/layout_in_rust.md,
        # as stick/cases may not depend on draw/; and that limit, which
        # names its pairs, located at the diagram's places.
        for name, said in words.items():
            if name == "a work limit that can't be said at once":
                # Raised, as the Python raised it, of no banner.
                continue
            diagram_ = "widened.stk" if name.endswith(" at once") else "conflict.stk"
            banner = (
                b"The layout of //ledare/tests/stick_block_test:drawn on gf180mcuD "
                b"can't be drawn from its stick diagram, "
                + diagram_.encode()
                + b" (step draw): nothing that reads the layout can be built until "
                b"it can.\n"
            )
            self.assertTrue(said.startswith(banner), (name, said))
            self.assertTrue(said.endswith(b"\n") and len(said) > len(banner), name)
        for at, diagram_ in (("", "conflict.stk"), (" at once", "widened.stk")):
            said = words["a work limit that names its pairs" + at]
            self.assertIn(diagram_.encode() + b":", said)
        unfound_words = [
            ("a refusal", b"LayoutError: a refusal"),
            ("unanchored", b"Unanchored: no lower anchor"),
            ("box dependent", b"BoxDependent: the values"),
            ("unproven", b"Unproven: "),
            ("unspecified", b"UnspecifiedGeometry: u"),
            ("a fault", b"Fault: f"),
            ("a cell's", b"CellError: c"),
            ("a PDK's", b"TechError: t"),
            ("a conflict", b"ConstraintError: contradictory geometry constraints"),
            ("a decision", b"ProgramError: the room's request gave a Decision"),
            ("refused by the messages", b"ProgramError: the lowering wrote a result"),
            ("a panic", b"ProgramError: thread 'main' panicked"),
            ("malformed", b"LayoutError: a request's words"),
            ("its I/O", b"OSError: lower: its I/O"),
            ("undecodable", b"ProgramError: the lowering wrote a result that doesn't"),
        ]
        for name, said in unfound_words:
            for at_once_ in ("", " at once"):
                self.assertIn(
                    b"couldn't be found: " + said,
                    words[name + at_once_],
                    name + at_once_,
                )
        self.assertNotIn(b"couldn't be found", words["no room"])
        unsaid = b"couldn't be found: IndexError: list index out of range\n"
        self.assertTrue(words["a work limit that can't be said"].endswith(unsaid))
        unfound = [name for name, _ in unfound_words]
        for name, record in records.items():
            with self.subTest(record=name):
                case = name.removesuffix(" at once")
                at_once = name.endswith(" at once")
                if name == "a work limit that can't be said at once":
                    # Raised, as the Python raised it: no refusal's parts.
                    self.assertEqual(
                        (record.kind, record.error_class),
                        (DrawFailure.RAISED, "IndexError"),
                    )
                    self.assertFalse(record.HasField("lowering"))
                    continue
                self.assertEqual(record.kind, DrawFailure.REFUSED)
                self.assertEqual(
                    (record.stage, record.refusal_class), (DrawFailure.LOWERING, "")
                )
                self.assertTrue(record.words, name)
                self.assertIn(record.words.encode(), words[name])
                self.assertEqual(record.limits, conflict.limits)
                kind = record.lowering.WhichOneof("failure")
                room = record.WhichOneof("room_found")
                if case == "a work limit that can't be said":
                    # The words say the conflict and why its room couldn't
                    # be found, which the record says: not the limit.
                    self.assertEqual((kind, room), ("conflict", "room_unfound"))
                    self.assertEqual(
                        record.room_unfound, "IndexError: list index out of range"
                    )
                    continue
                if case.startswith("a work limit") and at_once:
                    self.assertEqual((kind, room), ("work_limit", None))
                    continue
                if case.startswith("a work limit"):
                    self.assertEqual((kind, room), ("conflict", "room_limit"))
                    met = limit if case == "a work limit" else named
                    self.assertEqual(record.room_limit, messages.failure_of(met))
                    # The conflict alone, as `ConstraintError.of` asks its room.
                    self.assertEqual(
                        record.lowering.conflict.lead,
                        lowering_pb2.ConstraintFailure.CONFLICT,
                    )
                    self.assertEqual(
                        record.lowering.conflict.conflict,
                        conflict.failure.conflict.conflict,
                    )
                    continue
                self.assertEqual(kind, "conflict")
                lead = record.lowering.conflict.lead
                if case.startswith("whatever the gaps") and at_once:
                    # Led by what no gaps fix, of the room's conflict, its
                    # frames' where it stands frames side by side.
                    framed = case.endswith("between frames")
                    self.assertEqual(
                        lead,
                        lowering_pb2.ConstraintFailure.FRAMES
                        if framed
                        else lowering_pb2.ConstraintFailure.ROWS,
                    )
                    # The room's conflict, its rows its own.
                    self.assertEqual(record.lowering.conflict.conflict, own)
                    self.assertIsNone(room)
                    continue
                # The conflict alone, as `ConstraintError.of` asks its room.
                self.assertEqual(lead, lowering_pb2.ConstraintFailure.CONFLICT)
                self.assertEqual(
                    record.lowering.conflict.conflict,
                    conflict.failure.conflict.conflict,
                )
                if case == "no room":
                    self.assertEqual(room, "no_room")
                    self.assertTrue(record.no_room)
                elif case in unfound:
                    self.assertEqual(room, "room_unfound")
                    (said,) = [s for n, s in unfound_words if n == case]
                    self.assertTrue(record.room_unfound.encode().startswith(said), name)
                else:
                    self.assertEqual(room, "room", name)
                    self.assertIn(
                        case,
                        (
                            "found",
                            "whatever the gaps",
                            "whatever the gaps between frames",
                            "undetermined",
                        ),
                    )
        # Each case's record, of both diagrams, as many as said.
        self.assertEqual(len(records), 2 * len(given))

    def test_a_diagram_renamed_as_its_room_is_found_keeps_its_words(self) -> None:
        # conflict.stk, its room's request meeting a work limit whose words
        # can't be said, the diagram renamed while the room is found (Sol's
        # re-check of !1507): the words, of the text read before the room is
        # asked for, say that the room couldn't be found, and the record
        # says so too, of that text, which nothing reads again.
        argv = self.line("conflict", _fixture("conflict").read_text())
        runs: dict[bytes, draw_compare.Ran] = {}
        first, room = draw_compare.python_lowered(argv, runs).requests
        conflict = lowering_pb2.Result.FromString(runs[first][1])
        unsayable = WorkLimit.of(
            "room",
            "level 1",
            Limit("work", 10.0),
            [],
            OpenChoices(pairs=(OpenPair((), 1),)),
        )
        limit = lowering_pb2.Result(failure=messages.failure_of(unsayable))
        limit.limits.CopyFrom(conflict.limits)
        runs[room] = (0, limit.SerializeToString(), b"")
        given = self.work / "conflict.stk"
        written = self.work / "failure.binpb"
        found = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [*argv, b"--failure=" + os.fsencode(written)],
            self.work,
            runs,
            renames={1: (given, given.with_name("renamed.stk"))},
        )
        self.assertFalse(given.exists())
        self.assertTrue(
            found.stderr.endswith(
                b"couldn't be found: IndexError: list index out of range\n"
            ),
            found.stderr,
        )
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(
            (record.lowering.WhichOneof("failure"), record.WhichOneof("room_found")),
            ("conflict", "room_unfound"),
        )
        self.assertEqual(record.room_unfound, "IndexError: list index out of range")

    def test_the_lowerings_limits_reach_each_request_the_rooms_too(self) -> None:
        # conflict.stk, whose first request's result is a conflict, whose
        # room's request follows: the program given its flags of the
        # lowering's limits (draw_arguments.rs's `LIMITS`) passes them on to
        # each request, in their order, the room's too, as a tool's room was
        # found at the tool's limits (decisions/routing.md, "Budget the
        # metric solve's work ..."); and given none, none, at a build's.
        # Each run alike of the Python's, its requests among it, recorded as
        # an expectation (Sol's review of !1630).
        argv = self.line("conflict")
        runs: dict[bytes, draw_compare.Ran] = {}
        said = draw_compare.python_lowered(argv, runs)
        self.assertEqual(len(said.requests), 2, said)
        flags = [
            "--work-limit=20.0",
            "--conflict-limit=200000",
            "--budget=220.0",
            "--workers=2",
        ]
        for given in (flags, []):
            with self.subTest(given=given):
                found = draw_compare.rust_lowered(
                    _runfile("DRAW"),
                    [*argv, *(os.fsencode(f) for f in given)],
                    self.work,
                    runs,
                )
                self.assertEqual(_alike(said, found), [], said)
                passed = [
                    (self.work / "runfiles" / "flags" / str(n)).read_text().split()
                    for n in range(len(found.requests))
                ]
                self.assertEqual(passed, [given, given])

    def test_a_held_conflict_that_cant_be_written_asks_for_no_room(self) -> None:
        # conflict.stk, its first request's conflict of a kind held, the
        # run-cycle's, and of factors whose excess is past a float's range:
        # asked anew of no kind, it can't be written, a LayoutError where
        # `ConstraintError.of` makes it (`Unwritable`), before any room's
        # request (Sol's review of !1362).
        argv = self.line("conflict")
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs).requests[0]
        status, out, said = runs[first]
        result = lowering_pb2.Result.FromString(out)
        failed = result.failure.conflict
        failed.held = lowering_pb2.ConstraintFailure.RUN_CYCLE
        conflict = failed.conflict
        conflict.ClearField("stopped")
        conflict.chooses = conflict.off_grid = False
        conflict.grid = 5
        conflict.rows[0].lower = 1000
        conflict.factors.factors[:] = ["9" * 400] + ["0"] * (len(conflict.rows) - 1)
        runs[first] = (status, result.SerializeToString(), said)
        expected = draw_compare.python_lowered(argv, runs)
        written = self.work / "failure.binpb"
        found = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [*argv, b"--failure=" + os.fsencode(written)],
            self.work,
            runs,
        )
        self.assertEqual(_alike(expected, found), [], expected)
        self.assertEqual(len(expected.requests), 1, expected)
        self.assertIn(b"add up to an excess past a float", expected.stderr)
        # A refusal of the error that the conflict makes, not the lowering's
        # own: its record holds its words alone, none of what the lowering's
        # refusal's are made from (draw_failure.proto).
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(record.kind, DrawFailure.REFUSED)
        self.assertIn(b"add up to an excess past a float", record.words.encode())
        self.assertFalse(record.HasField("lowering"))
        self.assertFalse(record.HasField("limits"))
        self.assertIsNone(record.WhichOneof("room_found"))
        # The lowering's step's, of its class, metric.py's `Unwritable`, a
        # subclass of LayoutError's (Sol's review of !1517).
        self.assertEqual(
            (record.stage, record.refusal_class), (DrawFailure.LOWERING, "Unwritable")
        )

    def test_a_diagram_that_cant_be_read_again_ends_as_the_pythons(self) -> None:
        # conflict.stk, gone after the build's steps before `draw` read it:
        # the conflict's words, which name its places in the diagram's text,
        # can't be said, as the text can't be read again, Python's
        # FileNotFoundError, alike, class and words; and the program's record
        # of it, its errno and its filename apart, which a drawer in a
        # tool's process raises again as that error (Sol's second re-check
        # of !1379).
        argv = self.line("conflict", _fixture("conflict").read_text())
        runs: dict[bytes, draw_compare.Ran] = {}
        draw_compare.python_lowered(argv, runs)
        gone = self.work / "conflict.stk"
        gone.unlink()
        written = self.work / "failure.binpb"
        expected = draw_compare.python_lowered(argv, runs)
        found = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [*argv, b"--failure=" + os.fsencode(written)],
            self.work,
            runs,
        )
        self.assertEqual(_alike(expected, found), [], found)
        self.assertEqual(
            expected.failed and expected.failed[0], "FileNotFoundError", expected
        )
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(
            (record.kind, record.error_class, record.errno, record.filename),
            (DrawFailure.RAISED, "FileNotFoundError", 2, os.fsencode(gone)),
        )
        self.assertEqual(record.words, expected.said)

    def test_a_program_that_cant_be_run_is_named_by_its_errors_class(self) -> None:
        # conflict.stk, the lowering's program unable to run after it gave
        # the first request's conflict, as its file loses its execute bit:
        # the room couldn't be found, by the PermissionError that
        # `subprocess` raises of its errno, as CPython names an OSError by
        # its errno (Sol's review of !1362).
        argv = self.line("conflict")
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs).requests[0]
        given = {first: runs[first]}
        unrunnable = self.work / "unrunnable"
        unrunnable.write_text("")
        unrunnable.chmod(0o644)
        with mock.patch.object(lowered, "program", return_value=str(unrunnable)):
            expected = draw_compare.python_lowered(argv, given)
        # The stand-in's launcher, which runs it, made unrunnable as it
        # gives the conflict.
        losing = draw_compare._STAND_IN.replace(  # noqa: SLF001
            "sys.exit(code)", "os.chmod(launcher, 0o644)\nsys.exit(code)"
        )
        with mock.patch.object(draw_compare, "_STAND_IN", losing):
            found = draw_compare.rust_lowered(_runfile("DRAW"), argv, self.work, given)
        self.assertEqual((found.status, found.requests), (1, (first,)), found)
        self.assertEqual(expected.status, 1, expected)
        said = b"couldn't be found: PermissionError: [Errno 13] Permission denied: "
        self.assertIn(said, expected.stderr)
        self.assertIn(said, found.stderr)

    def test_a_drawing_requests_conflict_asks_for_the_room_of_the_first(self) -> None:
        # conflict.stk with its gap free, its first request's decision drawn
        # by a drawing request whose result is the pinned diagram's
        # conflict: the room's request holds the first request, as
        # lowered.py's `_failed` makes it of the request that `lower` made
        # first, alike (Sol's review of !1362).
        pinned = self.line("conflict")
        pinned_runs: dict[bytes, draw_compare.Ran] = {}
        pinned_first = draw_compare.python_lowered(pinned, pinned_runs).requests[0]
        conflict = pinned_runs[pinned_first][1]
        free = (
            _fixture("conflict")
            .read_text()
            .replace("        exact_gap(ground, m1, 0),\n", "")
        )
        argv = self.line("widened", free)
        runs: dict[bytes, draw_compare.Ran] = {}
        first, drawing = draw_compare.python_lowered(argv, runs).requests
        self.assertEqual(
            lowering_pb2.LoweringRequest.FromString(drawing).WhichOneof("request"),
            "drawing",
        )
        status, _, said = runs[drawing]
        runs[drawing] = (status, conflict, said)
        expected = draw_compare.python_lowered(argv, runs)
        found = draw_compare.rust_lowered(_runfile("DRAW"), argv, self.work, runs)
        self.assertEqual(_alike(expected, found), [], expected)
        self.assertEqual(len(expected.requests), 3, expected)
        room = lowering_pb2.LoweringRequest.FromString(expected.requests[2])
        self.assertEqual(room.WhichOneof("request"), "room")
        self.assertEqual(
            room.room.request, lowering_pb2.LoweringRequest.FromString(first).first
        )

    def test_a_statement_in_a_strings_line_is_quoted_alike(self) -> None:
        # conflict.stk, its pinned gap's statement after a triple-quoted
        # string's last line, which a bracket opens, on the same line: the
        # statement's place from the line's first character, its words
        # alike (Sol's review of !1362).
        text = (
            _fixture("conflict")
            .read_text()
            .replace(
                "        exact_gap(ground, m1, 0),",
                '        require(True, why = """Accept this fixture.\n'
                '        ((((((((((("""), exact_gap(ground, m1, 0),',
            )
        )
        expected = self.assertLoweredAlike(self.line("scanned", text))
        self.assertIn(b"which the diagram pins nearer", expected.stderr)
        self.assertIn(b'((((((((((("""), exact_gap(ground, m1, 0)', expected.stderr)

    def test_a_conflict_is_asked_anew_of_its_room(self) -> None:
        # conflict.stk, its first request's conflict given its own lead, a
        # note, an order and crossings out of their order: the room's
        # request holds the order written again and the crossings sorted,
        # and the conflict is said anew, of its default lead and without
        # the note, as `ConstraintError.of` makes it (lowered.py's
        # `_failed`); alike, byte for byte.
        argv = self.line("conflict")
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs).requests[0]
        status, out, said = runs[first]
        result = lowering_pb2.Result.FromString(out)
        failed = result.failure.conflict
        failed.lead = lowering_pb2.ConstraintFailure.ROWS
        failed.notes.append("a note of the lowering's")
        failed.orders.add(
            direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT,
            items=["m1", "ground"],
            name="o",
            layers=["m1"],
            own=True,
            label="an order",
        )
        for owner, y0 in (("b", 5), ("a", 7), ("a", 3)):
            failed.crossings.crossings.add(
                owner=owner,
                layer="m1",
                band=lowering_pb2.Band(
                    statement="s", row="$zero", y0=y0, y1=9, frame="f"
                ),
            )
        runs[first] = (status, result.SerializeToString(), said)
        expected = draw_compare.python_lowered(argv, runs)
        found = draw_compare.rust_lowered(_runfile("DRAW"), argv, self.work, runs)
        self.assertEqual(_alike(expected, found), [], expected)
        room = lowering_pb2.LoweringRequest.FromString(expected.requests[1]).room
        self.assertEqual(
            [(c.owner, c.band.y0) for c in room.crossings],
            [("a", 3), ("a", 7), ("b", 5)],
        )
        self.assertEqual(room.orders[-1].label, "an order")
        self.assertEqual(len(room.orders), len(failed.orders))
        self.assertNotIn(b"a note of the lowering's", expected.stderr)
        self.assertIn(b"contradictory geometry constraints: ", expected.stderr)

    def test_a_decision_is_written_again_as_python_writes_it(self) -> None:
        # A decision's `stated` out of order, which the drawing request
        # carries sorted, as `_decision_message` writes the decision that it
        # read: its drawing request alike.
        text = _fixture("conflict").read_text()
        free = text.replace("        exact_gap(ground, m1, 0),\n", "")

        def unsorted(result: lowering_pb2.Result) -> None:
            result.decision.stated[:] = ["zz", "aa"]

        expected, found = self.changed(self.line("widened", free), unsorted)
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(len(expected.requests), 2)

    def expansion(self, change: Callable[[Any], None]) -> None:
        """The test's expansion, changed by `change`."""
        path = self.work / "expanded.binpb"
        expanded = expansion_pb2.Expanded.FromString(path.read_bytes())
        change(expanded)
        path.write_bytes(expanded.SerializeToString())

    def test_the_graph_is_read_as_python_reads_it(self) -> None:
        # Before the cell's edges: a node of no kind and an edge of no
        # cell's, the node's refusal alike; and a field that graph.proto
        # doesn't know, which the request leaves out, as graph_messages.py
        # writes the graph that it read.
        argv = self.line("transistor")

        def unkind(expanded: Any) -> None:
            expanded.graph.nodes[0].ClearField("kind")
            expanded.abut[:] = ["diagonal"]

        self.expansion(unkind)
        expected, record = self.assertRecordedAlike(argv)
        self.assertIn(b"graph.nodes[0]", expected.stderr)
        # `graph_of_message`'s ValueError, which its record names.
        self.assertEqual(
            (record.stage, record.refusal_class), (DrawFailure.LOWERING, "ValueError")
        )
        argv = self.line("transistor")
        self.expansion(lambda e: e.graph.MergeFromString(b"\x98\x06\x01"))
        expected = self.assertLoweredAlike(argv)
        self.assertEqual(expected.status, 0, expected)

    def test_a_pins_length_is_read_as_python_reads_it(self) -> None:
        # d's pin at the top edge, its place unset, or no whole number of
        # nm: refused alike, before the lowering is asked.
        for at, words in (
            (units_pb2.Length(), b"length is unset"),
            (units_pb2.Length(um=0.0001), b"0.0001 um is not a whole number of"),
        ):
            with self.subTest(at=str(at)):
                argv = self.line("transistor")
                circuit = self.work / "circuit.binpb"
                package = circuit_pb2.Package.FromString(circuit.read_bytes())
                top = next(m for m in package.modules if m.name == package.top)
                next(p for p in top.ports if p.name == "d").edge = circuit_pb2.Port.TOP
                circuit.write_bytes(package.SerializeToString())

                def placed(expanded: Any, at: Any = at) -> None:
                    del expanded.pins_at[:]
                    expanded.pins_at.add(port="d").at.CopyFrom(at)

                self.expansion(placed)
                expected, record = self.assertRecordedAlike(argv)
                self.assertEqual(expected.requests, ())
                self.assertIn(words, expected.stderr)
                # units.py's ValueError, which its record names.
                self.assertEqual(
                    (record.stage, record.refusal_class),
                    (DrawFailure.LOWERING, "ValueError"),
                )

    def test_a_within_by_its_points_is_refused_before_the_request(self) -> None:
        # A within that holds its item's points at an end, or on layers,
        # which graph_messages.py's `_within_message` refuses as the first
        # request is set, after the cell's edges, pins and statements:
        # refused alike, before the lowering is asked.
        def at_end(within: Any) -> None:
            within.end = graph_pb2.Within.LEFT

        def on_layers(within: Any) -> None:
            within.layers.append("m1")

        for change, words in (
            (at_end, b"within w: a within by its points takes no end, left"),
            (on_layers, b"within w: a within by its points names no layers, m1"),
        ):
            with self.subTest(change.__name__):
                argv = self.line("transistor")

                def added(expanded: Any, change: Any = change) -> None:
                    within = expanded.graph.withins.add(
                        name="w",
                        item=expanded.graph.segments[0].name,
                        object="row.m1",
                        end=graph_pb2.Within.NEITHER,
                        points=True,
                    )
                    change(within)

                self.expansion(added)
                expected, record = self.assertRecordedAlike(argv)
                self.assertEqual(expected.requests, ())
                self.assertIn(words, expected.stderr)
                # A LayoutError, of no class in its record.
                self.assertEqual(
                    (record.stage, record.refusal_class), (DrawFailure.LOWERING, "")
                )

    def test_an_infinite_stated_pin_ends_alike(self) -> None:
        # The parameters' pin of d at infinite µm, or at µm whose nm overflow
        # a double: `round`'s OverflowError, which ended the Python before
        # it placed the rows, alike, class and words; and the program's
        # record of it, which a drawer in a tool's process raises again as
        # the OverflowError (Sol's second re-check of !1379).
        argv = self.line("transistor")
        descriptors = _runfile("STATED_DESCRIPTORS")
        written = self.work / "failure.binpb"
        for um in (float("inf"), float("-inf"), 1e306):
            with self.subTest(um=um):
                pinned = layout_test_pb2.Pinned(
                    pins=[parameters_pb2.EdgePin(port="d", at=units_pb2.Length(um=um))]
                )
                binary = self.work / "pinned.binpb"
                binary.write_bytes(pinned.SerializeToString())
                text = self.work / "pinned.txtpb"
                text.write_text("# proto-message: ledare.layout_test.Pinned\n")
                words = [
                    os.fsencode(f"--descriptors={descriptors}")
                    if w.startswith(b"--descriptors=")
                    else os.fsencode(f"--parameters-text={text}")
                    if w.startswith(b"--parameters-text=")
                    else os.fsencode(f"--parameters={binary}")
                    if w.startswith(b"--parameters=")
                    else w
                    for w in argv
                ]
                expected = self.assertLoweredAlike(words)
                self.assertEqual(
                    (expected.failed and expected.failed[0], expected.said),
                    ("OverflowError", "cannot convert float infinity to integer"),
                )
                written.unlink(missing_ok=True)
                ran = subprocess.run(
                    [_runfile("DRAW"), *words, b"--failure=" + os.fsencode(written)],
                    capture_output=True,
                    check=False,
                )
                self.assertEqual(ran.returncode, 1, ran.stderr)
                record = DrawFailure.FromString(written.read_bytes())
                (block,) = (w[8:] for w in words if w.startswith(b"--block="))
                self.assertEqual(
                    (record.kind, record.error_class, record.at, record.words),
                    (
                        DrawFailure.RAISED,
                        "OverflowError",
                        block,
                        "cannot convert float infinity to integer",
                    ),
                )
                with self.assertRaises(OverflowError) as caught:
                    diagram.run_drawing(
                        Path(_runfile("DRAW")), [os.fsdecode(w) for w in words]
                    )
                self.assertEqual(str(caught.exception), expected.said)

    def test_an_apply_that_fails_partway_ends_alike(self) -> None:
        # What the lowering drew applied step by step, each as the Python's
        # `_Applying` writes it, the first that fails stopping the rest:
        # a shape of a net that the schematic lacks after those it has; a
        # shape on no layer of the PDK's before an end room on none, whose
        # refusal wins; and an end room on no layer of the PDK's alone.
        def shape_of_no_net(result: lowering_pb2.Result) -> None:
            added = result.drawn.shapes.add(owner="x")
            added.shape.CopyFrom(result.drawn.shapes[0].shape)
            added.shape.net = "zz"

        def shape_before_room(result: lowering_pb2.Result) -> None:
            added = result.drawn.shapes.add(owner="x")
            added.shape.CopyFrom(result.drawn.shapes[0].shape)
            added.shape.layer = "m9"
            room = result.drawn.end_rooms.add(owner="x")
            room.shape.CopyFrom(result.drawn.shapes[0].shape)
            room.shape.layer = "m8"

        def room_alone(result: lowering_pb2.Result) -> None:
            room = result.drawn.end_rooms.add(owner="x")
            room.shape.CopyFrom(result.drawn.shapes[0].shape)
            room.shape.layer = "m8"

        argv = self.line("transistor")
        written = self.work / "failure.binpb"
        # Each failure's record names `apply`'s step and, of the rules'
        # refusal, its TechError; a refused write, a LayoutError, no class.
        for change, words, refusal_class in (
            (shape_of_no_net, b"has no net 'zz'", ""),
            (shape_before_room, b"no layer 'm9'", ""),
            (room_alone, b"m8", "TechError"),
        ):
            with self.subTest(change.__name__):
                written.unlink(missing_ok=True)
                expected, found = self.changed(
                    argv, change, at=-1, more=[b"--failure=" + os.fsencode(written)]
                )
                self.assertEqual(_alike(expected, found), [])
                self.assertEqual(expected.status, 1, expected)
                self.assertIn(words, expected.stderr)
                record = DrawFailure.FromString(written.read_bytes())
                self.assertEqual(
                    (record.stage, record.refusal_class),
                    (DrawFailure.APPLY, refusal_class),
                )
                # The state that the steps before the failing one wrote, on
                # the copy that the Python's transaction drops, compared
                # field by field: the shapes before the refused one among
                # them.
                assert expected.placed is not None, expected
                self.assertTrue(expected.placed.cell.shapes)

    def test_an_end_room_past_64_bits_ends_as_the_pythons_overflow(self) -> None:
        # transistor.stk, its lowering's last result keeping an end pad's
        # room at the far right, on a layer whose room G13's widening grows,
        # so that the room less its growth has an edge past 64 bits: the
        # Python's OverflowError, alike; and the program's record of it, of
        # its class, which a drawer in a tool's process raises again as the
        # OverflowError (Sol's second re-check of !1379).
        tech = Tech(pdk_lib.load("gf180mcuD"))
        layer = next(
            name for name in ("m1", "m2", "m3", "m4") if tech.end_room_growth(name)
        )

        def far(result: lowering_pb2.Result) -> None:
            room = result.drawn.end_rooms.add(owner="x")
            room.shape.CopyFrom(result.drawn.shapes[0].shape)
            room.shape.layer = layer
            room.shape.rect.x0 = (1 << 63) - 2
            room.shape.rect.x1 = (1 << 63) - 1

        argv = self.line("transistor")
        written = self.work / "failure.binpb"
        expected, found = self.changed(
            argv, far, at=-1, more=[b"--failure=" + os.fsencode(written)]
        )
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(
            expected.failed and expected.failed[0], "OverflowError", expected.said
        )
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(
            (record.kind, record.error_class, record.words),
            (DrawFailure.RAISED, "OverflowError", expected.said),
        )

    def assertCheckedAlike(  # noqa: N802
        self,
        argv: Argv,
        change: Callable[[lowering_pb2.Result], None] | None = None,
    ) -> Outcome:
        """`argv` drawn through `finish`'s checks alike: each check's
        problems, the refusal's words and the state then, field by field,
        given the Python's runs of the lowering, its last result changed by
        `change` where given; the Python's outcome."""
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs)
        if change is not None:
            request = first.requests[-1]
            status, out, said = runs[request]
            result = lowering_pb2.Result.FromString(out)
            change(result)
            runs[request] = (status, result.SerializeToString(), said)
        expected = draw_compare.python_checked(argv, runs)
        found = draw_compare.rust_checked(_runfile("DRAW"), argv, self.work, runs)
        self.assertEqual(_alike(expected, found), [], expected)
        return expected

    def ndmy(self, *xs: int, x1: int = 0) -> Callable[[lowering_pb2.Result], None]:
        """A change of a result: gf180mcuD's fill exclusion, its marker
        "ndmy", drawn 10 um square at each of `xs`, or out to `x1`."""

        def drawn(result: lowering_pb2.Result) -> None:
            for x in xs:
                added = result.drawn.shapes.add(owner="x")
                added.shape.CopyFrom(result.drawn.shapes[0].shape)
                added.shape.layer = "ndmy"
                added.shape.rect.x0 = x
                added.shape.rect.x1 = x1 or x + 10_000
                added.shape.rect.y0 = 50_000
                added.shape.rect.y1 = 60_000

        return drawn

    def checked_alike(
        self, argv: Argv, change: Callable[[lowering_pb2.Result], None]
    ) -> tuple[Outcome, Outcome]:
        """`argv` drawn through `finish`'s checks by both, its last result
        changed by `change`: the Python's outcome and the program's."""
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs)
        request = first.requests[-1]
        status, out, said = runs[request]
        result = lowering_pb2.Result.FromString(out)
        change(result)
        runs[request] = (status, result.SerializeToString(), said)
        found = draw_compare.rust_checked(_runfile("DRAW"), argv, self.work, runs)
        expected = draw_compare.python_checked(argv, runs)
        return expected, found

    def test_a_refusal_of_finish_writes_what_its_lowering_drew_for_a_record(
        self,
    ) -> None:
        # transistor.stk on gf180mcuD, two markers of the fill exclusion
        # 10 um apart, which `finish` refuses (`crowded`): run whole, the
        # program writes none of the files, as the Python's step wrote none;
        # given its failure's record too (`--failure`), which a caller in a
        # tool's or a test's process asks for and no build line does, it
        # writes first what its lowering chose and drew, as a drawing writes
        # them, which a drawer reads (`diagram.drawn_before_refusal`), and still
        # no cell, its record naming `finish` (Sol's review of !1517).
        argv = self.line("transistor")
        runs: dict[bytes, draw_compare.Ran] = {}
        request = draw_compare.python_lowered(argv, runs).requests[-1]
        status, out, said = runs[request]
        result = lowering_pb2.Result.FromString(out)
        self.ndmy(100_000, 120_000)(result)
        runs[request] = (status, result.SerializeToString(), said)
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        self.assertEqual(expected.status, 1, expected)
        self.assertEqual([f for f, left in rust.items() if left is not None], [])
        written = self.work / "failure.binpb"
        recorded = into / "recorded"
        recorded.mkdir()
        again = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [
                *draw_compare.written_into(argv, recorded),
                b"--failure=" + os.fsencode(written),
            ],
            self.work,
            runs,
            flag=None,
        )
        self.assertEqual((again.status, again.stderr), (found.status, found.stderr))
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(
            (record.kind, record.stage, record.refusal_class),
            (DrawFailure.REFUSED, DrawFailure.FINISH, ""),
        )
        left = draw_compare.files_of(recorded)
        self.assertEqual(
            [f for f, given in left.items() if given is not None],
            ["--choices", "--drawn"],
        )
        drawn = left["--drawn"]
        assert isinstance(drawn, bytes)
        self.assertEqual(
            [s.shape.layer for s in lowering_pb2.Drawn.FromString(drawn).shapes].count(
                "ndmy"
            ),
            2,
        )
        # Read as a drawer reads them, by `block_outputs`' names.
        (recorded / "drawn").rename(recorded / "drawn.binpb")
        (recorded / "choices").rename(recorded / "choices.txtpb")
        lowered, chose = diagram.drawn_before_refusal(recorded)
        self.assertIsNotNone(lowered)
        self.assertIsNotNone(chose)

    def test_a_crowded_fill_exclusion_is_found_alike(self) -> None:
        # transistor.stk on gf180mcuD, two markers of the fill exclusion
        # 10 um apart: `crowded`'s finding, G13's finishing after it and the
        # refusal, alike (Sol's review of !1310, where the program stopped
        # at G13 before 6d-2).
        expected, found = self.checked_alike(
            self.line("transistor"), self.ndmy(100_000, 120_000)
        )
        self.assertEqual(_alike(expected, found), [])
        assert found.placed is not None, found
        self.assertEqual(found.placed.terminal, "refuse")
        steps = {c.step: list(c.problems) for c in found.placed.checked}
        self.assertTrue(steps["crowded"], found.placed.checked)
        self.assertIn("relax", steps)

    def test_a_check_that_fails_at_once_ends_alike(self) -> None:
        # transistor.stk on gf180mcuD, a marker of the fill exclusion out
        # past KLayout's 32 bits: `crowded` fails at once, a TypeError, which
        # ends both, the state then and the step at which they stopped
        # alike (Sol's review of !1310).
        expected, found = self.checked_alike(
            self.line("transistor"), self.ndmy(100_000, x1=1 << 31)
        )
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(expected.status, 1, expected)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.terminal, "crowded")

    def test_a_problems_words_are_carried_as_pythons_bytes(self) -> None:
        # A check's problem of a lone surrogate, which no protobuf str holds:
        # carried as the bytes of Python's str, as `finish_order` reads it.
        argv = self.line("transistor", pdk_name="sky130A")
        runs: dict[bytes, draw_compare.Ran] = {}
        draw_compare.python_lowered(argv, runs)
        steps = draw_compare.layout_module._Finishing  # noqa: SLF001
        with mock.patch.object(steps, "ports_pinned", lambda _: ["lone \ud800"]):
            expected = draw_compare.python_checked(argv, runs)
        assert expected.placed is not None, expected
        found = {c.step: list(c.problems) for c in expected.placed.checked}
        self.assertEqual(found["ports_pinned"], [b"lone \xed\xa0\x80"])
        self.assertIn(b"lone \xed\xa0\x80", expected.placed.refusal)

    def test_g13s_finishing_is_drawn_alike(self) -> None:
        # transistor.stk and conflict.stk on gf180mcuD, which relaxes
        # least-width lines: G13's finishing, its strips, pads and caps and
        # its records, and the checks after it, alike.
        # Each drawn and compared in turn, as `line` writes the inputs of
        # each where the other's stood, the first failure ending the test
        # (Sol's reviews of !1317).
        text = _fixture("conflict").read_text()
        free = text.replace("        exact_gap(ground, m1, 0),\n", "")
        drawn = []
        for fixture, written in (("transistor", None), ("widened", free)):
            expected = self.assertCheckedAlike(self.line(fixture, written))
            self.assertEqual(expected.status, 0, (fixture, expected))
            assert expected.placed is not None, (fixture, expected)
            steps = [c.step for c in expected.placed.checked]
            self.assertIn("relax", steps, fixture)
            drawn.append(expected.placed.cell)
        self.assertNotEqual(drawn[0], drawn[1])

    def drawn_m1(
        self, *shapes: tuple[str, tuple[int, int, int, int]]
    ) -> Callable[[lowering_pb2.Result], None]:
        """A change of a result: m1 drawn of each net and rectangle of
        `shapes`."""

        def drawn(result: lowering_pb2.Result) -> None:
            for net, (x0, y0, x1, y1) in shapes:
                added = result.drawn.shapes.add(owner="x").shape
                added.layer, added.net = "m1", net
                added.rect.x0, added.rect.y0 = x0, y0
                added.rect.x1, added.rect.y1 = x1, y1

        return drawn

    def test_a_line_between_another_nets_is_widened_alike(self) -> None:
        # transistor.stk on gf180mcuD, a 230 nm line of net d's flanked by
        # wider bars of net g's 255 nm from it: the width pass reads them
        # as obstacles, which leave it room for no strips, and records its
        # outcome, alike (Sol's review of !1317, where a pass that left net
        # g's m1 out of its obstacles passed every test).
        expected = self.assertCheckedAlike(
            self.line("transistor"),
            self.drawn_m1(
                ("d", (10_000, 4_000, 16_000, 4_230)),
                ("g", (10_000, 3_300, 16_000, 3_745)),
                ("g", (10_000, 4_485, 16_000, 5_000)),
            ),
        )
        assert expected.placed is not None, expected
        cell = expected.placed.cell
        line = [o for o in cell.g13_outcomes if o.line.rect.y0 == 4_000]
        self.assertTrue(line, cell.g13_outcomes)
        strips = [
            s
            for s in cell.shapes
            if s.relaxed_strip and s.net == "d" and 3_745 <= s.rect.y0 < 4_485
        ]
        self.assertEqual(strips, [])

    def test_a_separation_past_64_bits_ends_alike(self) -> None:
        # transistor.stk on gf180mcuD, its nets d and g spaced 2**63 - 1
        # times: the separation, exact, past the 64 bits that the room
        # reads, ends both, in its words and the state then (Sol's review
        # of !1317).
        argv = self.line("transistor")

        def spaced(expanded: Any) -> None:
            added = expanded.statements.add().spaced
            added.a.append("d")
            added.b.append("g")
            added.times = (1 << 63) - 1

        self.expansion(spaced)
        expected = self.assertCheckedAlike(argv)
        self.assertEqual(expected.status, 1, expected)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.terminal, "relax")
        self.assertIn(
            "a separation is 2582544170319337225960, past the 64 bits of a "
            "length in nm",
            expected.said or "",
        )

    def test_finishs_checks_find_problems_alike(self) -> None:
        # transistor.stk on sky130A, what its lowering drew changed so that
        # a check finds a problem: each check's problems alike and the
        # refusal's words, `finish`'s, alike.
        argv = self.line("transistor", pdk_name="sky130A")

        def unpinned(result: lowering_pb2.Result) -> None:
            del result.drawn.pins[:]

        def off_grid(result: lowering_pb2.Result) -> None:
            added = result.drawn.shapes.add(owner="x")
            added.shape.CopyFrom(result.drawn.shapes[0].shape)
            added.shape.rect.x0 += 1

        def floating(result: lowering_pb2.Result) -> None:
            added = result.drawn.shapes.add(owner="x")
            added.shape.CopyFrom(result.drawn.shapes[0].shape)
            added.shape.layer = "m2"
            added.shape.rect.x0 += 100_000
            added.shape.rect.x1 += 100_000

        def short(result: lowering_pb2.Result) -> None:
            added = result.drawn.shapes.add(owner="x")
            added.shape.CopyFrom(result.drawn.shapes[0].shape)
            added.shape.net = next(
                s.shape.net
                for s in result.drawn.shapes
                if s.shape.net != added.shape.net
            )

        for change, step in (
            (unpinned, "ports_pinned"),
            (off_grid, "off_grid"),
            (floating, "connectivity"),
            (short, "connectivity"),
        ):
            with self.subTest(change.__name__):
                expected = self.assertCheckedAlike(argv, change)
                assert expected.placed is not None, expected
                found = {c.step: list(c.problems) for c in expected.placed.checked}
                self.assertTrue(found.get(step), found)
                self.assertTrue(expected.placed.refusal, expected)

    def test_what_the_layout_states_is_checked_alike(self) -> None:
        # transistor.stk on sky130A, its edges abutting its neighbours, its
        # nets d and g spaced, and d widened: each of the checks that they
        # ask for runs, alike.
        argv = self.line("transistor", pdk_name="sky130A")

        def abutted(expanded: Any) -> None:
            expanded.abut.extend(["top", "left"])

        def spaced(expanded: Any) -> None:
            added = expanded.statements.add().spaced
            added.a.append("d")
            added.b.append("g")
            added.times = 3

        def widened(expanded: Any) -> None:
            added = expanded.statements.add().widened
            added.nets.append("d")
            added.nm = 800

        original = (self.work / "expanded.binpb").read_bytes()
        for change, step in (
            (abutted, "abutment"),
            (spaced, "spaced"),
            (widened, "widened"),
        ):
            with self.subTest(change.__name__):
                (self.work / "expanded.binpb").write_bytes(original)
                self.expansion(change)
                expected = self.assertCheckedAlike(argv)
                assert expected.placed is not None, expected
                steps = [c.step for c in expected.placed.checked]
                self.assertIn(step, steps, expected.stderr)

    def test_finishs_records_are_written_alike(self) -> None:
        # transistor.stk on sky130A and on gf180mcuD: every check passed,
        # each of `finish`'s records written into the cell alike, the
        # named dummies, the rows' records and the single cuts that it
        # states among them, and the step at which both stopped the last,
        # `freeze`.
        for pdk_name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk_name):
                argv = self.line("transistor", pdk_name=pdk_name)
                expected = self.assertCheckedAlike(argv)
                self.assertEqual(expected.status, 0, expected)
                assert expected.placed is not None, expected
                self.assertEqual(expected.placed.terminal, "freeze")
                cell = expected.placed.cell
                self.assertTrue(cell.transistor_rows, cell)
                self.assertTrue(cell.single_cuts, cell)

    def test_the_files_are_written_alike(self) -> None:
        # transistor.stk on sky130A and on gf180mcuD, run whole: the GDS, the
        # cells, the Drawing, the circuit as drawn and the circuit that each
        # writes (generate.py's `write`), what its lowering chose in the
        # diagram's names, what the lowering drew and the rows that it drew
        # on, byte for byte.
        for pdk_name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk_name):
                python = self.assertWrittenAlike(
                    self.line("transistor", pdk_name=pdk_name)
                )
                for flag in draw_compare.WRITTEN:
                    self.assertIsInstance(python[flag], bytes, flag)
        # Its g column labelled `Ᲊ`, U+1C89, which Stick's front end reads
        # as an identifier, by a newer Unicode than Python 3.12's: the via
        # at it given no join in its choices, alike (Sol's review of !1346,
        # where the program wrote one).
        with self.subTest("newer identifier"):
            text = _fixture("transistor").read_text().replace("g_col", "\u1c89")
            python = self.assertWrittenAlike(self.line("transistor", written=text))
            self.assertTrue(python["--choices"])

    def test_a_file_that_cant_be_written_ends_both_alike(self) -> None:
        # transistor.stk on gf180mcuD, run whole with a directory where the
        # GDS goes, the first file, and then where the circuit goes, the last
        # of generate.py's: each run ends in the OSError of the file that it
        # couldn't write, in the Python's words, `IsADirectoryError: [Errno
        # 21] Is a directory: '<path>'`, the files before it written, alike
        # (!1353's review, where the program said it in its own words).
        argv = self.line("transistor")
        runs: dict[bytes, draw_compare.Ran] = {}
        draw_compare.python_lowered(argv, runs)
        for flag in ("--gds", "--circuit"):
            with self.subTest(flag):
                into = Path(tempfile.mkdtemp(dir=self.work))
                blocked = into / flag.lstrip("-")

                def fresh() -> None:
                    for path in into.iterdir():
                        if path.is_file():
                            path.unlink()
                    blocked.mkdir(exist_ok=True)

                fresh()
                expected, python = draw_compare.python_written(argv, runs, into)
                fresh()
                found, rust = draw_compare.rust_written(
                    _runfile("DRAW"), argv, self.work, runs, into
                )
                self.assertEqual(
                    _written_alike(expected, found, python, rust, argv),
                    [],
                )
                self.assertEqual(expected.status, 1, expected)
                self.assertEqual(
                    expected.failed and expected.failed[0], "IsADirectoryError"
                )
                before = draw_compare.WRITTEN[: draw_compare.WRITTEN.index(flag)]
                self.assertEqual(
                    [f for f in draw_compare.WRITTEN if isinstance(rust[f], bytes)],
                    list(before),
                )
                self.assertEqual(rust[flag], draw_compare.DIRECTORY)

    def test_the_drawn_is_written_again_as_python_writes_it(self) -> None:
        # transistor.stk, its drawing's result replayed with two vias found
        # out of their order: what the lowering drew written of the values
        # that the Python read, sorted, alike (Sol's review of !1346, where
        # the program wrote the lowering's own bytes).
        argv = self.line("transistor")
        runs: dict[bytes, draw_compare.Ran] = {}
        request = draw_compare.python_lowered(argv, runs).requests[-1]
        status, out, said = runs[request]
        result = lowering_pb2.Result.FromString(out)
        result.drawn.vias_found[:] = ["zz_review", "aa_review"]
        runs[request] = (status, result.SerializeToString(), said)
        python = self.assertWrittenAlike(argv, runs)
        drawn = lowering_pb2.Drawn.FromString(python["--drawn"] or b"")
        self.assertEqual(list(drawn.vias_found), ["aa_review", "zz_review"])

    def test_a_place_within_a_character_is_refused_alike(self) -> None:
        # transistor.stk, its g column labelled `Ᲊ`, three bytes, and the
        # expansion's origin of its via on t_g a byte into it: the Python's
        # strict decoding of the line before the place fails, a ValueError
        # that the step says after its banner as it writes the choices, so
        # that both write the files before them, and neither the choices
        # nor what the lowering drew nor its rows (Sol's review of !1346,
        # where the program replaced the bytes and wrote all three).
        text = _fixture("transistor").read_text().replace("g_col", "\u1c89")
        argv = self.line("transistor", written=text)

        def within(expanded: Any) -> None:
            found = [o for o in expanded.provenance if o.name == "\u1c89@t_g"]
            self.assertTrue(found, [o.name for o in expanded.provenance])
            for origin in found:
                origin.start += 1

        self.expansion(within)
        runs: dict[bytes, draw_compare.Ran] = {}
        draw_compare.python_lowered(argv, runs)
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        self.assertEqual(expected.status, 1, expected)
        self.assertIn(b"'utf-8' codec can't decode", expected.stderr)
        for flag in ("--cells", "--drawing", "--drawn-circuit", "--circuit"):
            self.assertIsInstance(rust[flag], bytes, flag)
        for flag in ("--choices", "--drawn", "--lowered-rows"):
            self.assertIsNone(rust[flag], flag)
        # Its record names the choices' step and the strict decoding's
        # UnicodeDecodeError; and asking for it, the program writes what its
        # lowering drew first, as of a refusal of `finish`, which a drawer
        # reads, and nothing else that it didn't write (Sol's review of !1517
        # and its re-check).
        written = self.work / "failure.binpb"
        recorded = into / "recorded"
        recorded.mkdir()
        again = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [
                *draw_compare.written_into(argv, recorded),
                b"--failure=" + os.fsencode(written),
            ],
            self.work,
            runs,
            flag=None,
        )
        self.assertEqual((again.status, again.stderr), (found.status, found.stderr))
        left = draw_compare.files_of(recorded)
        drawn = left.pop("--drawn")
        self.assertEqual(left, {f: r for f, r in rust.items() if f != "--drawn"})
        assert isinstance(drawn, bytes), drawn
        (recorded / "drawn").rename(recorded / "drawn.binpb")
        lowered, chose = diagram.drawn_before_refusal(recorded)
        self.assertIsNotNone(lowered)
        self.assertIsNone(chose)
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(
            (record.kind, record.stage, record.refusal_class),
            (DrawFailure.REFUSED, DrawFailure.CHOICES, "UnicodeDecodeError"),
        )

    def test_a_rooms_choice_is_placed_before_its_vias(self) -> None:
        # transistor.stk, its g column labelled `Ᲊ` after a docstring of
        # `é`; its drawing's result replayed with its first room's choice
        # named as an object that the expansion traces and no room names;
        # and the expansion's origins of the choice a byte into `Ᲊ` and of
        # the room's via a byte into `é`: the choice's place refused first,
        # its byte 0xe1, alike, as the Python evaluates the room's choice
        # before its vias (the re-check of !1346, which no test held).
        text = '"""é"""\n\n\n' + _fixture("transistor").read_text().replace(
            "g_col", "\u1c89"
        )
        argv = self.line("transistor", written=text)
        runs: dict[bytes, draw_compare.Ran] = {}
        request = draw_compare.python_lowered(argv, runs).requests[-1]
        status, out, said = runs[request]
        result = lowering_pb2.Result.FromString(out)
        room = result.drawn.choices.rooms[0]
        taken = {r.choice for r in result.drawn.choices.rooms}
        taken |= {v.via for r in result.drawn.choices.rooms for v in r.vias}
        traced = expansion_pb2.Expanded.FromString(
            (self.work / "expanded.binpb").read_bytes()
        ).provenance
        room.choice = min(o.name for o in traced if o.name not in taken)
        runs[request] = (status, result.SerializeToString(), said)
        written = text.encode()
        inside = {
            room.choice: written.index("\u1c89".encode()) + 1,
            room.vias[0].via: written.index("é".encode()) + 1,
        }
        self.assertEqual(len(inside), 2, room)

        def split(expanded: Any) -> None:
            names = {o.name for o in expanded.provenance}
            self.assertLessEqual(set(inside), names, room)
            for origin in expanded.provenance:
                if origin.name in inside:
                    origin.start = inside[origin.name]

        self.expansion(split)
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        self.assertEqual(expected.status, 1, expected)
        self.assertIn(b"'utf-8' codec can't decode byte 0xe1", expected.stderr)

    def test_a_subcells_own_drawing_writes_its_files_alike(self) -> None:
        # nested.stk on gf180mcuD, its subcell `held` drawn alone as its
        # level's action draws it, given `single`, which it flattens: its
        # cells, its Drawing and its choices, under its def's name, alike;
        # and neither what the lowering drew nor its rows, which no
        # subcell's drawing writes (`_subcell_drawn`), though given.
        argv, _ = self.subcells_line("nested", 2)
        work = self.work
        at = work / "subcells" / "level_1" / "held"
        below = work / "subcells" / "level_2" / "single"
        kept = (
            b"--block=",
            b"--variant=",
            b"--pdk=",
            b"--descriptors=",
            b"--pdks=",
            b"--parameters-text=",
            b"--parameters=",
            b"--circuit-in=",
            b"--pdk-descriptor=",
            b"--pdk-descriptors=",
            b"--images=",
        )
        words = [
            "draw",
            *(os.fsdecode(w) for w in argv if w.startswith(kept)),
            f"--diagram={at / 'source.stk'}",
            f"--part={at / 'part.binpb'}",
            f"--declarations={at / 'declarations.binpb'}",
            f"--statements={at / 'rows_statements.binpb'}",
            f"--rows={work / 'held_rows.binpb'}",
            f"--expanded={work / 'held_expanded.binpb'}",
            f"--cells={work / 'held_cells.binpb'}",
            f"--drawing={work / 'held_drawing.binpb'}",
            f"--choices={work / 'held_choices.txtpb'}",
            f"--drawn={work / 'held_drawn.binpb'}",
            f"--lowered-rows={work / 'held_lowered_rows.binpb'}",
            f"--callee={below / 'part.binpb'}|{work / 'level_2_cells' / 'single' / 'cells.binpb'}",
        ]
        python = self.assertWrittenAlike([os.fsencode(word) for word in words])
        for flag in ("--cells", "--drawing", "--choices"):
            self.assertIsInstance(python[flag], bytes, flag)
        self.assertIn(b"held", python["--choices"] or b"")
        for flag in ("--drawn", "--lowered-rows"):
            self.assertIsNone(python[flag], flag)

    def test_a_scripts_build_lines_are_drawn_alike_level_by_level(self) -> None:
        # drawn_nested on gf180mcuD (ledare/tests/script_layout_test), a
        # script whose own layout places `outer`, which places `pair`: each
        # of the build's own drawing lines, level 2's `pair`, level 1's
        # `outer` and the block's, as its actions ran them, read where the
        # runfiles hold their files (drawing_lines.py), run by both a step
        # at a time, read, placed, lowered and checked alike, and whole,
        # every file that each writes byte for byte: each subcell's cells
        # and Drawing, and the block's GDS, cells, Drawing, circuits, what
        # its lowering drew and the rows that it drew on (Sol's review of
        # !1439, as 7a's comparison held a script's levels until 8a).
        found = runfiles.Create()
        assert found is not None
        lines = drawing_lines.lines_of(Path(_runfile("DRAWN_NESTED_LINES")), found)
        program = _runfile("DRAW")
        drawn = []
        for line in lines:
            part = [w for w in line if w.startswith("--part=")]
            name = Path(part[0]).parent.name if part else "block"
            drawn.append(name)
            argv = [os.fsencode(word) for word in line]
            with self.subTest(name):
                self.assertIn(b"--script", b" ".join(argv))
                for python, rust in (
                    (draw_compare.python, draw_compare.rust),
                    (draw_compare.python_placed, draw_compare.rust_placed),
                ):
                    expected = python(argv)
                    self.assertEqual(
                        _alike(expected, rust(program, argv, self.work)),
                        [],
                    )
                    self.assertEqual(expected.status, 0, expected)
                runs: dict[bytes, draw_compare.Ran] = {}
                expected = draw_compare.python_lowered(argv, runs)
                outcome = draw_compare.rust_lowered(program, argv, self.work, runs)
                self.assertEqual(_alike(expected, outcome), [])
                self.assertTrue(expected.requests, name)
                expected = draw_compare.python_checked(argv, runs)
                outcome = draw_compare.rust_checked(program, argv, self.work, runs)
                self.assertEqual(_alike(expected, outcome), [])
                python = self.assertWrittenAlike(argv, runs)
                for flag in ("--cells", "--drawing"):
                    self.assertIsInstance(python[flag], bytes, flag)
                for flag in ("--gds", "--circuit", "--drawn", "--lowered-rows"):
                    if part:
                        self.assertIsNone(python[flag], flag)
                    else:
                        self.assertIsInstance(python[flag], bytes, flag)
                # A script's lowering chooses in no diagram's names.
                self.assertIsNone(python["--choices"])
        self.assertEqual(drawn, ["block", "outer", "pair"])

    def test_the_gds_is_written_first_and_refused_before_any_file(self) -> None:
        # transistor.stk on gf180mcuD, its drawing's result replayed with a
        # pin of its own on a gate's poly, a shape of the pin's net, which
        # `finish` takes and the GDS, the first file, refuses, as poly has
        # no pin layers: a ValueError after the step's banner, so that
        # neither writes any file, as `generate.write` writes the GDS first
        # (the re-check of !1340, where the program wrote the cells before
        # the file that refused).
        argv = self.line("transistor")
        runs: dict[bytes, draw_compare.Ran] = {}
        request = draw_compare.python_lowered(argv, runs).requests[-1]
        status, out, said = runs[request]
        result = lowering_pb2.Result.FromString(out)
        checked = draw_compare.python_checked(argv, runs).placed
        assert checked is not None
        gate = next(s for s in checked.cell.shapes if s.layer == "poly" and s.net)
        pin = result.drawn.pins.add(net=gate.net)
        pin.shape.CopyFrom(gate)
        runs[request] = (status, result.SerializeToString(), said)
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        self.assertEqual(expected.status, 1, expected)
        self.assertIn(b"gf180mcuD has no pin layers for poly", expected.stderr)
        self.assertEqual([flag for flag in rust if rust[flag] is not None], [])

    def assertWrittenAlike(  # noqa: N802
        self, argv: Argv, runs: dict[bytes, draw_compare.Ran] | None = None
    ) -> dict[str, draw_compare.Left]:
        """`argv` run whole by both, each writing its files into a directory
        of its own, the lowering's runs `runs`, else the Python's: alike,
        outcome and files, and successful; the files that the Python
        wrote."""
        if runs is None:
            runs = {}
            draw_compare.python_lowered(argv, runs)
        into = Path(tempfile.mkdtemp(dir=self.work))
        expected, python = draw_compare.python_written(argv, runs, into / "python")
        found, rust = draw_compare.rust_written(
            _runfile("DRAW"), argv, self.work, runs, into / "program"
        )
        self.assertEqual(_written_alike(expected, found, python, rust, argv), [])
        self.assertEqual(expected.status, 0, expected)
        return python

    def test_the_files_are_written_where_the_comparison_puts_them(self) -> None:
        # Each file that the step writes moved into the run's own directory
        # in either of argparse's forms, `--cells=PATH` and `--cells PATH`;
        # and a file that a successful run names but wrote nowhere apart
        # (Sol's review of !1340, where `--cells PATH` wrote PATH).
        into = self.work / "into"
        argv = [
            b"draw",
            b"--cells",
            b"/build/cells",
            b"--drawing=/build/drawing",
            b"--rows=r",
        ]
        self.assertEqual(
            draw_compare.written_into(argv, into),
            [
                b"draw",
                b"--cells",
                bytes(into / "cells"),
                b"--drawing=" + bytes(into / "drawing"),
                b"--rows=r",
            ],
        )
        ran = Outcome(0, b"", b"")
        files = dict.fromkeys(draw_compare.WRITTEN)
        self.assertEqual(
            _written_alike(ran, ran, files, files, argv),
            [
                "--cells: given, but a run wrote none where it was put",
                "--drawing: given, but a run wrote none where it was put",
            ],
        )
        # A directory where one run's file goes, which the other left
        # nothing at, apart, a run that failed before it as the other did
        # (!1353's re-check, where a directory counted as no file).
        left = {}
        for side, made in (("python", False), ("program", True)):
            place = into / side
            place.mkdir(parents=True)
            if made:
                (place / "cells").mkdir()
            left[side] = draw_compare.files_of(place)
        self.assertEqual(left["program"]["--cells"], draw_compare.DIRECTORY)
        failed = Outcome(1, b"", b"")
        self.assertEqual(
            _written_alike(failed, failed, left["python"], left["program"], argv),
            ["--cells: the Python left nothing, the program a directory"],
        )

    def test_what_the_layout_states_is_recorded_alike(self) -> None:
        # transistor.stk on gf180mcuD, each statement that a record carries
        # stated: the record written alike.
        argv = self.line("transistor")

        def relaxed(kind: str, **fields: Any) -> Callable[[Any], None]:
            def stated(expanded: Any) -> None:
                added = getattr(expanded.statements.add(), kind)
                for name, value in fields.items():
                    if isinstance(value, list):
                        getattr(added, name).extend(value)
                    else:
                        setattr(added, name, value)

            return stated

        original = (self.work / "expanded.binpb").read_bytes()
        for change, record in (
            (
                relaxed("least_widths", nets=["d"], layers=["m1"], why="w"),
                "least_widths",
            ),
            (relaxed("no_end_pads", nets=["d"], why="p"), "no_end_pads"),
        ):
            with self.subTest(record):
                (self.work / "expanded.binpb").write_bytes(original)
                self.expansion(change)
                expected = self.assertCheckedAlike(argv)
                assert expected.placed is not None, expected
                self.assertEqual(expected.placed.terminal, "freeze", expected.stderr)
                self.assertTrue(
                    getattr(expected.placed.cell, record), expected.placed.cell
                )
        # The rows' least figures, which the diagram states before the rows
        # are drawn.
        least = (
            _fixture("transistor")
            .read_text()
            .replace(
                '        single_cuts(["d", "s"]),\n',
                '        single_cuts(["d", "s"]),\n'
                '        least_spaces(layers = ["poly"], why = "the rows\' least"),\n',
            )
        )
        expected = self.assertCheckedAlike(self.line("least", least))
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.terminal, "freeze", expected.stderr)
        self.assertTrue(expected.placed.cell.least_rows, expected.placed.cell)

    def test_finishs_checks_find_alike(self) -> None:
        # transistor.stk on sky130A: each of `finish`'s checks, in its
        # order, finding nothing, alike, and the state after them field by
        # field.
        expected = self.assertCheckedAlike(self.line("transistor", pdk_name="sky130A"))
        self.assertEqual(expected.status, 0, expected)
        assert expected.placed is not None, expected
        self.assertEqual(expected.placed.checked[0].step, "owned")

    def test_a_meets_seam_crossed_across_every_coordinate_is_no_neck(self) -> None:
        # The DAC's first meet, its net's metal on its layer drawn across
        # the seam from the least x to the greatest: a stretch of 2^64 - 1
        # nm, no neck, accepted alike (Sol's review of !1300: its length
        # wrapped in 64 bits).
        argv, placed = self.dac_line()
        expanded = expansion_pb2.Expanded.FromString(
            (self.work / "expanded.binpb").read_bytes()
        )
        meet = expanded.meets[0]
        pin, other = placed.pins[meet.a[0]], placed.pins[meet.b[0]]
        seam = pin.rect.y0 if pin.rect.y0 == other.rect.y1 else pin.rect.y1

        def wide(result: lowering_pb2.Result) -> None:
            shape = result.drawn.shapes.add(owner="wide").shape
            shape.net = meet.net
            shape.layer = pin.layer
            shape.rect.x0 = -(1 << 63)
            shape.rect.x1 = (1 << 63) - 1
            shape.rect.y0 = seam - 500
            shape.rect.y1 = seam + 500

        expected, found = self.changed(argv, wide, at=-1)
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(expected.status, 0, expected)

    def test_an_unread_inputs_record_holds_its_parts_whatever_its_path(self) -> None:
        # transistor.stk, its rows' file missing under a name that holds a
        # quote, a backslash, a line's end and a class's words: the program's
        # record of the FileNotFoundError holds its class, its errno, its
        # strerror and its filename apart, the filename's bytes as Python's
        # `open` named it, and the words that the Python's traceback ended
        # in, which its error output prints alike (Sol's re-check of !1379).
        argv = self.line("transistor")
        missing = os.fsencode(self.work / "a'b\\c\nd: Tag: e")
        given = [b"--rows=" + missing if w.startswith(b"--rows=") else w for w in argv]
        self.assertNotEqual(given, argv)
        # Read where the rows are placed again. Its words name the path
        # whole, which no reader of them could take apart, as the record
        # does.
        expected = draw_compare.python_placed(given)
        self.assertEqual(expected.failed and expected.failed[0], "FileNotFoundError")
        assert expected.said is not None, expected
        written = self.work / "failure.binpb"
        ran = subprocess.run(
            [_runfile("DRAW"), *given, b"--failure=" + os.fsencode(written)],
            capture_output=True,
            check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(
            ran.stderr,
            b"draw: "
            + missing
            + b": FileNotFoundError: "
            + os.fsencode(expected.said)
            + b"\n",
        )
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual(record.kind, DrawFailure.RAISED)
        self.assertEqual(record.error_class, "FileNotFoundError")
        self.assertEqual(record.at, missing)
        self.assertEqual(record.errno, 2)
        self.assertEqual(record.strerror, "No such file or directory")
        self.assertEqual(record.filename, missing)
        self.assertEqual(record.words, expected.said)

    def test_a_childs_target_that_holds_a_bar_is_read_alike(self) -> None:
        # The DAC, its child half given under a label that holds a `|`, as a
        # child drawn in a tool's process is named by its source (Sol's
        # review of !1379): its argument read at its last `|`, as no path
        # that the build gives holds one, by both programs, the label named
        # alike.
        argv, _ = self.dac_line()
        given = [
            w.replace(b"--child-cells=//test:half|", b"--child-cells=fixture | memory|")
            for w in argv
        ]
        self.assertNotEqual(given, argv)
        expected = draw_compare.python(given)
        found = draw_compare.rust(_runfile("DRAW"), given, self.work)
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(expected.status, 0, expected)
        assert expected.read is not None, expected
        self.assertIn(
            "fixture | memory's layout", [c.source for c in expected.read.children]
        )

    def test_a_childs_cells_that_hold_a_subcells_cell_are_refused_alike(self) -> None:
        # The DAC, half's cells holding a cell flagged a subcell's, which no
        # child's layout writes, as a child's own layout flattens its
        # subcells: its top, or a cell `leaf` that its unflagged top places
        # (Sol's review of !1368). Each refused alike as the children's
        # cells are read, and as the normal command run whole, writing no
        # file. Before, the two handed the lowering different requests, the
        # Python taking the cell for a subcell of the layout's own and
        # naming its nets as its placer's, `top` for `topp` (!1353's review;
        # the proposal's follow-ups).
        argv, _ = self.dac_line()
        cells = self.work / "half.cells"
        original = cells.read_bytes()
        for kind, flagged in (("top", "half"), ("placed", "leaf")):
            with self.subTest(kind):
                library = cell_pb2.Library.FromString(original)
                top = next(c for c in library.cells if c.name == library.top)
                if kind == "top":
                    top.geometry.subcell = True
                else:
                    leaf = library.cells.add(name="leaf").geometry
                    leaf.shapes.add().CopyFrom(top.geometry.shapes[0])
                    leaf.subcell = True
                    top.geometry.placements.add(name="Xleaf", cell="leaf")
                cells.write_bytes(library.SerializeToString())
                expected = draw_compare.python(argv)
                found = draw_compare.rust(_runfile("DRAW"), argv, self.work)
                self.assertEqual(_alike(expected, found), [])
                self.assertEqual(expected.status, 1, expected)
                self.assertIn(
                    b"its cells hold a subcell's cell, "
                    + flagged.encode()
                    + b", which a child's own layout flattens",
                    expected.stderr,
                )
                runs: dict[bytes, draw_compare.Ran] = {}
                into = Path(tempfile.mkdtemp(dir=self.work))
                expected, python = draw_compare.python_written(
                    argv, runs, into / "python"
                )
                found, rust = draw_compare.rust_written(
                    _runfile("DRAW"), argv, self.work, runs, into / "program"
                )
                self.assertEqual(
                    _written_alike(expected, found, python, rust, argv),
                    [],
                )
                self.assertEqual(expected.status, 1, expected)
                self.assertEqual([f for f in python if python[f] is not None], [])
                self.assertEqual([f for f in rust if rust[f] is not None], [])

    def test_a_pass_through_of_no_contact_is_refused_alike(self) -> None:
        # The DAC's pass-through of a contact that no row has: refused after
        # the drawing's banner in `NativeRows.contact`'s words, alike.
        argv, _ = self.dac_line()
        self.expansion(
            lambda e: e.passed.add(port="topp", contacts=["comparator.XC.missing"])
        )
        expected, record = self.assertRecordedAlike(argv)
        self.assertEqual(expected.status, 1, expected)
        self.assertIn(
            b"no row of this placement has contact 'comparator.XC.missing'",
            expected.stderr,
        )
        # The expansion's sayings' step, `NativeRows.contact`'s RowsError.
        self.assertEqual(
            (record.stage, record.refusal_class), (DrawFailure.SAID, "RowsError")
        )

    def test_a_meet_on_another_net_is_refused_where_it_stands(self) -> None:
        # A meet of the first request's first pin with itself on a net that
        # isn't the pin's: the drawn cell refuses it at its place, alike
        # (Sol's review of !1300: no test missed `met` gone).
        argv = self.line("transistor")
        runs: dict[bytes, draw_compare.Ran] = {}
        first = draw_compare.python_lowered(argv, runs)
        pin = lowering_pb2.LoweringRequest.FromString(first.requests[0]).first.pins[0]
        self.expansion(
            lambda e: e.meets.add(a=[pin.name], b=[pin.name], net="wrong", name="probe")
        )
        expected = draw_compare.python_lowered(argv, runs)
        written = self.work / "failure.binpb"
        found = draw_compare.rust_lowered(
            _runfile("DRAW"),
            [*argv, b"--failure=" + os.fsencode(written)],
            self.work,
            runs,
        )
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(expected.status, 1, expected)
        self.assertIn(b"probe: its pins don't meet on 'wrong'", expected.stderr)
        # The expansion's sayings' step, a LayoutError of no class.
        record = DrawFailure.FromString(written.read_bytes())
        self.assertEqual((record.stage, record.refusal_class), (DrawFailure.SAID, ""))

    def test_a_choice_of_cuts_out_of_order_is_held_as_python_holds_it(self) -> None:
        # A room's via whose cuts the result gives out of order: held sorted,
        # as `_choices_message` writes the values that the Python read
        # (Sol's review of !1300).
        def unsorted(result: lowering_pb2.Result) -> None:
            room = result.drawn.choices.rooms.add(choice="probe", way=1, mode=1)
            room.vias.add(via="probe", net="g", cuts=["z", "a"])

        expected, found = self.changed(self.line("transistor"), unsorted, at=-1)
        self.assertEqual(_alike(expected, found), [])
        assert expected.placed is not None, expected
        self.assertEqual(
            list(expected.placed.choices[-1].rooms[-1].vias[0].cuts), ["a", "z"]
        )

    def test_a_coordinate_near_64_bits_is_applied_alike(self) -> None:
        # A drawn shape at the far right, written as it is; and an end room
        # there on each metal, whose pad, less its growth where the PDK
        # relaxes the layer's width, the Python's `Rect` held or refused
        # past 64 bits: alike, and at least one refused so.
        far = (1 << 63) - 1

        def drawn_far(result: lowering_pb2.Result) -> None:
            added = result.drawn.shapes.add(owner="x")
            added.shape.CopyFrom(result.drawn.shapes[0].shape)
            added.shape.rect.x0 = far - 1000
            added.shape.rect.x1 = far

        argv = self.line("transistor")
        expected, found = self.changed(argv, drawn_far, at=-1)
        self.assertEqual(_alike(expected, found), [])
        self.assertEqual(expected.status, 0, expected)
        overflowed = []
        for layer in ("m1", "m2", "m3", "m4", "m5"):

            def room_far(result: lowering_pb2.Result, layer: str = layer) -> None:
                room = result.drawn.end_rooms.add(owner="x")
                room.shape.CopyFrom(result.drawn.shapes[0].shape)
                room.shape.layer = layer
                # Its right edge one past the least of 64 bits, which its
                # growth takes below it.
                room.shape.rect.x0 = -far - 1
                room.shape.rect.x1 = -far

            with self.subTest(layer=layer):
                expected, found = self.changed(argv, room_far, at=-1)
                self.assertEqual(_alike(expected, found), [])
                if expected.failed and expected.failed[0] == "OverflowError":
                    overflowed.append(layer)
        self.assertTrue(overflowed)

    def test_single_cuts_stated_after_the_rows_place_them_again_alike(self) -> None:
        # The expansion's statement of g's single cuts, which the front end
        # didn't state before the rows were placed: the rows placed again
        # where they stand, their heads on g drawing one cut, the first
        # request alike, byte for byte. diagram.py's `draw` gives the
        # lowering the pins and objects of the rows as first placed, which
        # it refuses where the rows placed again moved them, alike.
        argv = self.line("transistor")

        def stated(expanded: Any) -> None:
            added = expanded.statements.add()
            added.single_cuts.nets.append("g")
            added.single_cuts.why = "a test's"

        self.expansion(stated)
        expected = self.assertLoweredAlike(argv)
        self.assertEqual(len(expected.requests), 1)
        self.assertIn(b"before a lowering placed the rows again", expected.stderr)

    def test_a_result_left_unwritten_is_apart(self) -> None:
        # A successful outcome that lacks its result differs; and outcomes
        # of other requests, the room's among them, differ.
        written = Outcome(0, b"", b"", placed=placed_pb2.Placed())
        self.assertNotEqual(_alike(written, replace(written, placed=None)), [])
        room = lowering_pb2.LoweringRequest(room=lowering_pb2.RoomRequest())
        first = lowering_pb2.LoweringRequest(first=lowering_pb2.Request())
        asked = Outcome(
            1, b"", b"", requests=(first.SerializeToString(), room.SerializeToString())
        )
        self.assertNotEqual(
            _alike(asked, replace(asked, requests=asked.requests[:1])),
            [],
        )

    def test_a_conflict_is_said_with_its_room(self) -> None:
        # conflict.stk: the lowering's ConstraintError between the rows,
        # whose words the Python says with its room, a request of its own
        # (6e-2): the first request and the room's alike, and the words.
        argv = self.line("conflict")
        expected = self.assertLoweredAlike(argv)
        self.assertEqual(expected.status, 1, expected)
        self.assertEqual(
            [
                lowering_pb2.LoweringRequest.FromString(r).WhichOneof("request")
                for r in expected.requests
            ],
            ["first", "room"],
        )
        self.assertIn(b"contradictory geometry constraints", expected.stderr)


@schematic_script(parameters=layout_test_pb2.Stated)
def cut_at_edges(p: layout_test_pb2.Stated, pdk: Pdk) -> str:
    """stick/drawer_fixtures.py's `cut`, its two transistors in a chain, M1's
    drain on mid, M2's gate, its drain's and gate's ports at the edges that
    `EDGE_PORTS` takes them to: a subcell that draws M1 alone crosses its
    cut on mid, g and s, and M2, outside it, stays in the block's
    netlist."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inout("d", edge = "top"), inp("g", edge = "bottom"), ground("s")])
        nmos("M1", "core", d = "mid", g = "g", s = "s", b = "s", w = {2 * length}, l = {length})
        nmos("M2", "core", d = "d", g = "mid", s = "s", b = "s", w = {2 * length}, l = {length})
    """


def _stated_drawer(name: str, schematic: Generator[Any]) -> diagram.DiagramLayout:
    """ledare/layout/stick's fixture `name`.stk as the drawn block's diagram,
    laying out `schematic`, one of stick/drawer_fixtures.py's, typed by its
    parameters' protos, drawn by the drawing program."""
    return diagram.DiagramLayout(
        schematic,
        diagram.Diagram(
            _fixture(name),
            Path(_runfile("STATED_DESCRIPTORS")),
            ("gf180mcuD",),
            "//ledare/tests/stick_block_test:drawn",
        ),
        diagram.Programs(
            Path(_runfile("STICK_DECLARATIONS")),
            Path(_runfile("STICK_EXPAND")),
            Path(_runfile("PDK_DESCRIPTORS")),
            Path(_runfile("DRAW")),
        ),
    )


class SubcellDrawingTest(_Expected):
    """A subcell's own drawing (`draw --part`), the drawing program's, of
    ledare/layout/stick's fixtures: its part, "half", owns the transistor
    M1, and the ports that it names cross its cut (moved from stick's
    diagram_test, which drew it by the Python's drawing step, at 3c-3 of
    proposals/layout_in_rust.md's follow-ups): it reads none of the block's
    pins' places nor its edges, and exports against its part's ports."""

    def setUp(self) -> None:
        super().setUp()
        self.work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))

    def part_line(
        self,
        fixture: str,
        schematic: Generator[Any],
        parameters: Message,
        ports: Sequence[str],
    ) -> tuple[Argv, Block]:
        """The `draw` step's command line of the part "half" of
        fixtures/<fixture>.stk, owning M1, `ports` crossing its cut, as the
        diagram of `schematic` at `parameters` on gf180mcuD, and its inputs
        as the build's steps write them before `draw`: the variant's files,
        the front end's declarations and statements, the rows placed on the
        part's layout and the part's expansion, which holds the diagram's
        pins to the part's ports, as the build expands a subcell's
        (`--part`); and the block."""
        work = self.work
        pdk = pdk_lib.load("gf180mcuD")
        block = schematic(parameters, pdk)
        drawer = _stated_drawer(fixture, schematic)
        variant = diagram.variant_files(block, pdk, parameters, work, schematic.name)
        text = work / "parameters.txtpb"
        text.write_text(
            f"# proto-message: {variant.message}\n"
            + text_format.MessageToString(parameters)
        )
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(drawer.programs, drawer.diagram, variant, declared, stated)
        part = part_pb2.Part(name="half", devices=["M1"], ports=list(ports))
        part_path = work / "half.part"
        part_path.write_bytes(part.SerializeToString())
        placed = diagram.place(
            Layout(block, pdk, part=part),
            parameters,
            Declarations.FromString(declared.read_bytes()),
            Statements.FromString(stated.read_bytes()),
            drawer.diagram.block,
        )
        rows = work / "rows.binpb"
        rows.write_bytes(diagram.rows_of(placed))
        expanded = work / "expanded.binpb"
        diagram.expand(
            drawer.programs, drawer.diagram, variant, rows, expanded, part=part_path
        )
        words = [
            "draw",
            f"--block={drawer.diagram.block}",
            f"--variant={schematic.name}",
            "--pdk=gf180mcuD",
            f"--descriptors={drawer.diagram.descriptors}",
            "--pdks=gf180mcuD",
            f"--parameters-text={text}",
            f"--parameters={variant.parameters}",
            f"--circuit-in={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            f"--diagram={drawer.diagram.path}",
            f"--pdk-descriptors={drawer.programs.pdk_descriptors}",
            f"--images={variant.images}",
            f"--part={part_path}",
            f"--declarations={declared}",
            f"--statements={stated}",
            f"--rows={rows}",
            f"--expanded={expanded}",
            f"--cells={work / 'out_cells.binpb'}",
            f"--drawing={work / 'out_drawing.binpb'}",
            f"--choices={work / 'out_choices.txtpb'}",
        ]
        return [os.fsencode(word) for word in words], block

    def drawn_part(self, argv: Argv) -> cell_pb2.Cell:
        """The top cell that the drawing program draws of the part's line
        `argv`, by the lowering's program itself: drawn, status 0."""
        found = draw_compare.rust_lowered(
            _runfile("DRAW"), argv, self.work, None, flag=None
        )
        self.assertEqual((found.status, found.stderr), (0, b""), found)
        library = cell_pb2.Library.FromString(
            (self.work / "out_cells.binpb").read_bytes()
        )
        (top,) = [c for c in library.cells if c.name == library.top]
        return top

    def test_a_subcells_drawing_reads_none_of_the_blocks_pins_places(self) -> None:
        # Parameters whose pins the block's placement refuses, stated in two
        # fields, and whose pin its drawing refuses, at a place off the grid,
        # draw the subcell whose part owns the transistor alike, and as the
        # block draws without pins stated.
        pdk = pdk_lib.load("gf180mcuD")
        twice = layout_test_pb2.TwicePinned(
            first=[parameters_pb2.EdgePin(port="d", at=nm(560))],
            second=[parameters_pb2.EdgePin(port="d", at=nm(560))],
        )
        off_grid = layout_test_pb2.Pinned(
            pins=[parameters_pb2.EdgePin(port="d", at=nm(561))]
        )
        with self.assertRaisesRegex(LayoutError, r"2 fields of stated pins"):
            _stated_drawer("transistor", twice_pinned).draw(twice, pdk)
        with self.assertRaisesRegex(
            LayoutError, r"d's pin is stated at 561 nm, off the \d+ nm grid"
        ):
            _stated_drawer("pinned", pinned).draw(off_grid, pdk)
        unpinned = _stated_drawer("transistor", pinned).draw(
            layout_test_pb2.Pinned(), pdk
        )
        (block_cell,) = [
            c for c in unpinned.library.cells if c.name == unpinned.library.top
        ]
        for schematic, parameters in ((twice_pinned, twice), (pinned, off_grid)):
            with self.subTest(schematic=schematic.name):
                argv, _ = self.part_line(
                    "transistor", schematic, parameters, ("d", "g", "s")
                )
                top = self.drawn_part(argv)
                self.assertTrue(top.name.endswith("/half"), top.name)
                self.assertCountEqual(top.geometry.shapes, block_cell.geometry.shapes)

    def test_a_subcell_pins_a_net_inside_the_block_that_crosses_its_cut(
        self,
    ) -> None:
        # The lowering takes a subcell's exports against its part's ports,
        # the nets that cross its cut, not the block's: fixtures/cut.stk pins
        # mid, a net inside the block, which the block's own drawing refuses
        # to export, and the subcell that owns M1 draws.
        pdk = pdk_lib.load("gf180mcuD")
        with self.assertRaisesRegex(LayoutError, r"export .*mid.*module port"):
            _stated_drawer("cut", cut).draw(layout_test_pb2.Stated(), pdk)
        argv, _ = self.part_line(
            "cut", cut, layout_test_pb2.Stated(), ("g", "mid", "s")
        )
        top = self.drawn_part(argv)
        self.assertIn("mid", {p.net for p in top.geometry.pins})

    def test_a_subcells_request_names_no_edges(self) -> None:
        # The first request of a subcell's own drawing, as the program hands
        # it the lowering's program (through the shared stand-in,
        # lower_stand_in, which records each request and forwards it to the
        # lowering's program itself, no run of the Python's replayed), of
        # fixtures/cut.stk's M1 in the block of two transistors whose drain
        # and gate ports stand at its top and bottom edges: its module's
        # ports its part's, the nets that cross its cut, g among them, at no
        # edge, as the block's ports' edges stand where its pins don't; and
        # its netlist whole, M2 outside the part among it, for the pairs'
        # checks.
        argv, block = self.part_line(
            "cut", cut_at_edges, layout_test_pb2.Stated(), ("g", "mid", "s")
        )
        self.assertEqual(
            {p.name: p.edge for p in block.module.ports if p.edge},
            {"d": circuit_pb2.Port.TOP, "g": circuit_pb2.Port.BOTTOM},
        )
        files, record = self.work / "lower_files", self.work / "lower_record"
        lower_stand_in.proxy(files, record)
        written = self.work / "lowered.binpb"
        ran = subprocess.run(
            [_runfile("DRAW"), b"--lowered=" + os.fsencode(written), *argv],
            env=lower_stand_in.env_for(files),
            capture_output=True,
            check=False,
        )
        self.assertEqual(ran.returncode, 0, ran.stderr)
        requests = lower_stand_in.recorded_requests(record)
        self.assertTrue(requests, ran.stderr)
        first = requests[0].first
        module = first.circuit.module
        self.assertEqual([(e.port, e.edge) for e in first.circuit.edges], [])
        self.assertEqual(
            [(p.name, p.edge) for p in module.ports],
            [("g", 0), ("mid", 0), ("s", 0)],
        )
        self.assertEqual(module.netlist, block.module.netlist)
        self.assertEqual(sorted(d.name for d in module.netlist.devices), ["M1", "M2"])


def main() -> int:
    """The tests, their runs held to the golden file of their expectations,
    or, with `--update` through `bazel run`, written into it
    (draw_expected.py); the exit status."""
    global _RECORDER
    args, rest = draw_expected.parser().parse_known_args(sys.argv[1:])
    golden = None
    if args.golden:
        found = runfiles.Create()
        located = found.Rlocation(args.golden) if found is not None else None
        golden = Path(located) if located is not None else None
    _RECORDER = draw_expected.Recorder(args, golden)
    program = unittest.main(argv=[sys.argv[0], *rest], exit=False)
    result = program.result
    # Every test of the module, by a loader of its own, which no `-k` given
    # to `unittest.main` filters, so that a filtered run holds no test of the
    # golden file gone.
    every = [
        test.id()
        for test in _flattened(
            unittest.TestLoader().loadTestsFromModule(sys.modules[__name__])
        )
    ]
    finished = _RECORDER.finish(_RECORDER.made, every, result.wasSuccessful())
    return finished or (0 if result.wasSuccessful() else 1)


def _flattened(suite: unittest.TestSuite) -> list[unittest.TestCase]:
    """Each test of `suite`."""
    found: list[unittest.TestCase] = []
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            found += _flattened(test)
        else:
            found.append(test)
    return found


if __name__ == "__main__":
    sys.exit(main())
