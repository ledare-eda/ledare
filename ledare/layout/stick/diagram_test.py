# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The steps that draw a block's layout from its stick diagram (diagram.py),
run in the test's process as a tool runs them, on the schematic of Ledare's
own block drawn from its diagram,
//ledare/tests/stick_block_test:drawn, one transistor below the tap of its
source, which copies no block, and its diagram's copy
(fixtures/transistor.stk) and variants:

- the lowering's failures that name the graph's things, an
  unproven separation, unanchored coordinates, values that the box
  decides and a work limit's open choices, each made of the conflict
  fixture's things and located at its places;
- the parts of a diagram's subcells copied apart for the block's own
  steps, the block's own derived source under the diagram's name where it
  is the diagram itself, else `layout`, and a subcell's named after it;

the drawer's cache, what it raises of the program's failures and its
reference being drawers/'s diagram_drawer_test's, and what a drawer does
around the drawing program, its steps' refusals at their places and what it
reads back of the program's drawing among it, draw/'s drawers_test's, which
may take the program (7c-2b of proposals/done/layout_in_rust.md);
- the parameters decode by the descriptor set of their protos, as the
  actions decode them, and a parameters file's header names its message;
- a program whose deadline passes as it exits is stopped, though its
  group, of exited processes alone, refuses the signal; where a group
  that refuses it holds a process on, the refusal is raised, after a
  bounded wait, and nothing waits for that process.

    diagram_test --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --parameters-descriptors=<rlocation>
        --stated-descriptors=<rlocation> --fixture=<rlocation> ...
"""

from __future__ import annotations

import argparse
import errno
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout.layout_test_pb2 import Stated
from ledare.layout.model.part_pb2 import Part
from ledare.layout.routing.lowering.failures import (
    Limit,
    OpenChoices,
    OpenPair,
    OrderKinds,
    Unseparated,
)
from ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Unanchored,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import Lack, Unproven
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.layout.stick.drawer_fixtures import BLOCK, DRAWN
from ledare.layout.stick.expansion.expansion_pb2 import Expanded
from ledare.parameters_pb2 import SingleCuts
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk

drawn = block_lib.load("//ledare/tests/stick_block_test:drawn").generator

_BLOCK = BLOCK
_DRAWN = DRAWN


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments."""

    programs: diagram.Programs
    parameters: Path
    stated: Path
    fixtures: dict[str, Path]


def _diagram(name: str) -> diagram.Diagram:
    """The fixture `name`.stk as the drawn block's diagram, typed by its
    parameters' protos."""
    return diagram.Diagram(
        _Files.fixtures[name], _Files.parameters, ("gf180mcuD",), _BLOCK
    )


def _gf180() -> Pdk:
    return pdk_testing.load("gf180mcuD")


def _expanded(name: str) -> tuple[diagram.Diagram, Expanded]:
    """The fixture `name`.stk and its `Expanded`, on its rows placed as the
    build places them, by the crate that place_rows runs, in this process
    (rows/inputs.py, `placed_rows`), of the block's schematic on gf180mcuD."""
    pdk = _gf180()
    block = drawn(_DRAWN, pdk)
    fixture = _diagram(name)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(block, pdk, _DRAWN, work, drawn.name)
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(_Files.programs, fixture, variant, declared, stated)
        placed = rows_inputs.placed_rows(
            block=fixture.block,
            message=variant.message,
            descriptors=fixture.descriptors.read_bytes(),
            parameters=variant.parameters.read_bytes(),
            circuit=variant.circuit.read_bytes(),
            pdk=variant.descriptor.read_bytes(),
            declarations=declared.read_bytes(),
            statements=stated.read_bytes(),
        )
        assert isinstance(placed, rows_inputs.RowsPlaced), placed
        rows = work / "rows.binpb"
        rows.write_bytes(placed.rows)
        output = work / "expanded.binpb"
        diagram.expand(_Files.programs, fixture, variant, rows, output)
        return fixture, Expanded.FromString(output.read_bytes())


class PlacedTest(unittest.TestCase):
    """The lowering's failures' places (`placed`), each made of the conflict
    fixture's things: each name of the graph's, each rows' object and each
    of the lowering's own variables that the expansion records, at its line
    and column, in the order first named."""

    fixture: diagram.Diagram
    expanded: Expanded

    @classmethod
    def setUpClass(cls) -> None:
        cls.fixture, cls.expanded = _expanded("conflict")

    def test_unanchored_coordinates_are_placed_by_their_points(self) -> None:
        names = ["t_d.d/m1.d.sd.1.via.y", "$row.m1", "native.ground.rail.x"]
        error = Unanchored(names)
        self.assertEqual(
            [
                (p.name, p.line, p.column)
                for p in diagram.placed(error, self.fixture, self.expanded)
            ],
            [
                ("$row.m1", 24, 17),
                ("native.ground.rail", 22, 17),
                ("t_d.d/m1.d.sd.1.via", 23, 40),
            ],
        )

    def test_values_that_the_box_decides_are_placed_by_their_points(self) -> None:
        error = BoxDependent(["t_d.d/m1.d.sd.1.via.x", "row.m1"])
        self.assertEqual(
            [
                (p.name, p.line, p.column)
                for p in diagram.placed(error, self.fixture, self.expanded)
            ],
            [("t_d.d/m1.d.sd.1.via", 23, 40), ("row.m1", 24, 17)],
        )

    def test_an_unproven_separation_places_each_lacks_shapes(self) -> None:
        via, piece = "t_d.d/m1.d.sd.1.via", "t_d.d/m1.d.sd.1-d_col"
        lacking = Unseparated(via, "via1", "d", "native.ground.rail", "m1", "s")
        lacks = (
            Lack(via, "via1", "native.ground.rail", "m1"),
            Lack(piece, "m2", "row.m1", "m2"),
        )
        error = Unproven(lacking, lacks, others=1)
        self.assertEqual(
            [
                (p.name, p.line, p.column)
                for p in diagram.placed(error, self.fixture, self.expanded)
            ],
            [
                (via, 23, 40),
                ("native.ground.rail", 22, 17),
                (piece, 23, 30),
                ("row.m1", 24, 17),
            ],
        )

    def test_a_work_limit_places_its_open_pairs_and_rooms(self) -> None:
        frame = self.expanded.frames[0]
        (wire,) = next(t for t in frame.tracks if t.label == "t_d").wires
        column = next(c for c in frame.columns if c.label == "d_col")
        via = wire.stops[0]
        top = next(n for n in column.nodes if n not in wire.stops)
        pairs = (
            OpenPair((via, "native.ground.rail"), 2),
            OpenPair((via, top), 2),
            OpenPair((via, "row.m1"), 2),
        )
        open_ = OpenChoices(
            rooms=(via,),
            order_kinds=(OrderKinds("via", "rail", 3, 6),),
            pairs=pairs,
        )
        error = WorkLimit("decide", "the wire length", Limit("work", 0.05), (), open_)
        self.assertEqual(
            [
                (p.name, p.line, p.column)
                for p in diagram.placed(error, self.fixture, self.expanded)
            ],
            [
                (via, 23, 40),
                ("native.ground.rail", 22, 17),
                ("row.m1", 24, 17),
                (top, 16, 17),
            ],
        )

    def test_a_failure_that_names_nothing_placed_is_empty(self) -> None:
        error = Unanchored(["nowhere.x"])
        self.assertEqual(diagram.placed(error, self.fixture, self.expanded), ())


class BoundedTest(unittest.TestCase):
    """A program past its deadline whose group refuses the signal, as
    Darwin's does (EPERM): `bounded` closes the pipes, unread, and stops it
    where it has exited, waited for, and its group is then gone, else
    raises the refusal after a bounded wait, nothing waiting for it."""

    def _run(
        self, program: str, gone: Callable[[subprocess.Popen[str]], bool]
    ) -> tuple[BaseException, subprocess.Popen[str], int]:
        """What `bounded` raises at a deadline that the program, `-c
        program`, meets at once; its process; and how many times its pipes
        were read after. Its group refuses the kill, and a probe of it, a
        signal of none, finds it gone where `gone` holds of the process,
        else is refused too. A wait for a program that exits at once waits
        however long, so that none races its exit."""
        started: list[subprocess.Popen[str]] = []
        read: list[subprocess.Popen[str]] = []
        communicate = subprocess.Popen.communicate
        wait = subprocess.Popen.wait

        def late(
            process: subprocess.Popen[str],
            input: str | None = None,
            timeout: float | None = None,
        ) -> tuple[str, str]:
            if timeout is not None:
                started.append(process)
                raise subprocess.TimeoutExpired(process.args, timeout)
            read.append(process)
            return communicate(process, input, timeout)

        def waiting(
            process: subprocess.Popen[str], timeout: float | None = None
        ) -> int:
            return wait(process, timeout if program else None)

        def killing(group: int, number: int) -> None:
            if number == 0 and gone(started[0]):
                raise ProcessLookupError(errno.ESRCH, "No such process")
            raise PermissionError(errno.EPERM, "Operation not permitted")

        with (
            mock.patch.object(subprocess.Popen, "communicate", late),
            mock.patch.object(subprocess.Popen, "wait", waiting),
            mock.patch.object(diagram.os, "killpg", killing),
            mock.patch.object(diagram, "_GONE", 0.1),
            self.assertRaises(BaseException) as caught,
        ):
            diagram.bounded([sys.executable, "-c", program], 5.0, "the program")
        process = started[0]
        assert process.stdout is not None and process.stderr is not None
        self.assertTrue(process.stdout.closed and process.stderr.closed)
        return caught.exception, process, len(read)

    def test_a_group_of_exited_processes_alone_is_stopped(self) -> None:
        # The deadline met as the program exits: the kill refused, the
        # group gone once the program is waited for, and not before.
        raised, process, read = self._run("", lambda p: p.returncode is not None)
        assert isinstance(raised, diagram.Stopped), raised
        self.assertEqual(raised.deadline, 5.0)
        self.assertEqual(process.returncode, 0)
        self.assertEqual(read, 0)

    def test_a_group_that_holds_on_after_the_program_exits_is_raised(self) -> None:
        # A process of the group that the signal can't reach outlives the
        # program, which has exited: the probe is refused to the end.
        raised, process, read = self._run("", lambda _: False)
        self.assertIsInstance(raised, PermissionError)
        self.assertEqual(process.returncode, 0)
        self.assertEqual(read, 0)

    def test_a_program_that_runs_on_is_raised_without_waiting_for_it(
        self,
    ) -> None:
        raised, process, read = self._run(
            "import signal; signal.pause()", lambda _: False
        )
        try:
            self.assertIsInstance(raised, PermissionError)
            self.assertIsNone(process.poll())
            self.assertEqual(read, 0)
        finally:
            process.kill()
            process.wait()


class SubcellsTest(unittest.TestCase):
    def test_the_parts_that_the_block_calls_are_copied_apart(self) -> None:
        """What the front end writes of each subcell, `level_1/<def>/`, gives
        the parts alone, at the same paths, the same bytes, which the
        block's own steps read (`called_parts`), so that an edit of a
        subcell's text alone reruns none of them; a directory without
        `level_1`, of a diagram without subcells, gives an empty one."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            written = work / "subcells"
            for name in ("ringed", "held"):
                at = written / "level_1" / name
                at.mkdir(parents=True)
                (at / "part.binpb").write_bytes(
                    Part(name=name, ports=["d", "s"]).SerializeToString()
                )
                (at / "source.stk").write_text("layout()\n")
                (at / "declarations.binpb").write_bytes(b"")
            parts = work / "parts"
            diagram.called_parts(written, parts)
            self.assertEqual(
                sorted(
                    str(f.relative_to(parts)) for f in parts.rglob("*") if f.is_file()
                ),
                ["level_1/held/part.binpb", "level_1/ringed/part.binpb"],
            )
            for name in ("ringed", "held"):
                copied = parts / "level_1" / name / "part.binpb"
                self.assertEqual(
                    copied.read_bytes(),
                    (written / "level_1" / name / "part.binpb").read_bytes(),
                )
            none = work / "none"
            none.mkdir()
            diagram.called_parts(none, work / "no_parts")
            self.assertEqual(list((work / "no_parts").iterdir()), [])

    def test_the_blocks_own_derived_source_keeps_the_diagrams_name_where_it_is_it(
        self,
    ) -> None:
        """The front end's step, given the subcells' directories, writes the
        block's own layout's derived source under the diagram's name where
        it is the diagram itself, byte for byte, as of a diagram without
        subcells or a note, so that the steps after read the same bytes and
        name the diagram's own lines (`declarations`); and as `layout` where
        it isn't, here the same diagram with a note, which the derived
        source leaves out, so that no step names the diagram at a line of
        the derived source's (cut_diagnostics_test holds one with
        subcells)."""
        pdk = _gf180()
        original = _Files.fixtures["transistor"].read_text()
        header, body = original.split("\n\n", 1)
        noted = f'{header}\n\n"""A note."""\n\n{body}'
        for text, name, expected in (
            (original, "transistor.stk", original),
            (noted, diagram.ROOT, body),
        ):
            with tempfile.TemporaryDirectory() as directory:
                work = Path(directory)
                path = work / "transistor.stk"
                path.write_text(text)
                variant = diagram.variant_files(
                    drawn(_DRAWN, pdk), pdk, _DRAWN, work, drawn.name
                )
                subcells = diagram.Subcells(
                    work / "subcells", work / "parts", work / "source"
                )
                diagram.declarations(
                    _Files.programs,
                    diagram.Diagram(path, _Files.parameters, ("gf180mcuD",), _BLOCK),
                    variant,
                    work / "declarations.binpb",
                    work / "statements.binpb",
                    subcells=subcells,
                )
                found = diagram.derived_source(subcells.source)
                self.assertEqual(found.name, name)
                self.assertEqual(found.read_text(), expected)
                self.assertEqual(list(subcells.parts.iterdir()), [])
                sources = Declarations.FromString(
                    (work / "declarations.binpb").read_bytes()
                )
                self.assertIn(f"{name}:", str(sources))

    def test_a_subcells_derived_source_is_named_after_it(self) -> None:
        """A subcell's derived source is named by its def's name in what its
        steps say, "ringed", as the front end and the expansion name it
        ("ringed:4"); the block's own by its file's name."""
        path = Path("/w/level_1/ringed/source.stk")
        block = "//ledare/tests/subcell_test:cut"
        pdks = ("gf180mcuD", "sky130A")
        self.assertEqual(
            diagram.Diagram(
                path, Path("/w/p.binpb"), pdks, block, subcell="ringed"
            ).name,
            "ringed",
        )
        self.assertEqual(
            diagram.Diagram(Path("/w/cut.stk"), Path("/w/p.binpb"), pdks, block).name,
            "cut.stk",
        )


class ParametersTest(unittest.TestCase):
    def test_parameters_decode_by_their_protos_descriptors(self) -> None:
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        found = diagram.parameters_of(
            _Files.stated, "ledare.layout_test.Stated", given.SerializeToString()
        )
        self.assertEqual(found.SerializeToString(), given.SerializeToString())
        self.assertEqual(list(getattr(found, "single_cuts")[0].nets), ["d"])


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--stick-declarations",
        "--stick-expand",
        "--pdk-descriptors",
        "--parameters-descriptors",
        "--stated-descriptors",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--fixture", action="append", default=[])
    args, rest = parser.parse_known_args()
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
    )
    _Files.parameters = _runfile(args.parameters_descriptors)
    _Files.stated = _runfile(args.stated_descriptors)
    _Files.fixtures = {Path(f).stem: _runfile(f) for f in args.fixture}
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
