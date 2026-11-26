"""The drawing program (`draw`) against stick_layout.py's `draw` step, on the
same command lines (draw_compare.py): what each reads of its arguments and
inputs, a diagram's and a script's, a block's and a subcell's, its
children's cells and its subcells, and each refusal, its exit status and its
whole output, or, where the Python ended in a traceback, its class and the
input that failed; on made command lines and on seeded changes to them.
What the program refuses where the Python took it, which the build never
gives, is held to its own words."""

from __future__ import annotations

import os
import random
import sys
import tempfile
import unicodedata
import unittest
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.draw import draw_compare
from ledare.layout.draw.draw_compare import Outcome, held
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import stick_layout
from ledare.layout.stick.frontend import part_pb2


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


class DrawTest(unittest.TestCase):
    """Command lines of every form, each read alike or refused alike."""

    def setUp(self) -> None:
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
                f"--spice={self.at('out.spice')}",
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
        self.assertEqual(draw_compare.differences(expected, found, failing), [], argv)
        self.assertEqual(expected.read is not None, read, expected)
        return found

    def assertDeparted(self, argv: Argv, words: str) -> None:  # noqa: N802
        """`argv`, which the Python took, refused by the program, which
        prints `words`."""
        expected, found = self.outcomes(argv)
        self.assertNotEqual(draw_compare.differences(expected, found), [])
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
                    f"{stick_layout._parser().format_usage()}"  # noqa: SLF001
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
            f"draw: {held(self.at('mistyped.part'))}: DecodeError: wire type mismatch on "
            "field 1: expected 2, got 0\n",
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
            self.assertEqual(draw_compare.differences(expected, found), [], argv)
            kind = (
                "read"
                if expected.read is not None
                else "traceback"
                if expected.failed is not None
                else "refused"
            )
            met[kind] += 1
        self.assertGreater(min(met.values()), 10, met)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
