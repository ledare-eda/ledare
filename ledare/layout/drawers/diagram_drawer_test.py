# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The drawer of a block's stick diagram (diagram_drawer.py), around the
programs that it runs, of the schematic of Ledare's own block drawn from its
diagram, //ledare/tests/stick_block_test:drawn, and its diagram's copy
(stick/fixtures/transistor.stk):

- the drawer's cache, of a stand-in for the drawing program;
- what a drawer raises of each way that the drawing program fails
  (`run_drawing`), of a stand-in that writes the program's record of it;
- the children's cells given to the program, a path that holds a bar
  refused;
- a reference reads as the build writes it, and fails naming what it lacks.

What a drawer does around the drawing program itself, its steps' refusals at
their places and what it reads back of the program's drawing, is draw/'s
drawers_test's; the steps' own, stick/'s diagram_test's.

    diagram_drawer_test --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --parameters-descriptors=<rlocation>
        --fixtures="<rlocation> ..."
"""

from __future__ import annotations

import argparse
import copy
import dataclasses
import os
import shlex
import sys
import tempfile
import time
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout import cell_pb2
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError, ProgramError
from ledare.layout.routing.lowering import messages
from ledare.layout.routing.lowering.failures import Limit
from ledare.layout.routing.lowering.metric import WorkLimit
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.schematic import Generator
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters
from ledare.units import nm


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


# The block's label, its generator file and its parameters, as stick/'s
# drawer_fixtures give them: the stick block test's `drawn`, taken by its
# schematic alone and its generator file alone, which carry no target of
# draw/ (`drawn_schematic_alone`, `drawn_generator_alone`), whose generator
# is the block's.
_BLOCK = "//ledare/tests/stick_block_test:drawn"
_GENERATOR = _runfile(
    own_path("ledare/tests/stick_block_test/drawn_generator_alone.binpb")
)
drawn = block_lib.load_generator(_GENERATOR)
_DRAWN = DrawnParameters(w=nm(560), l=nm(280))


class _Files:
    """The test's files, from its arguments."""

    programs: diagram.Programs
    parameters: Path
    fixtures: dict[str, Path]


def _layout(
    name: str, schematic: Generator[Any] = drawn
) -> diagram_drawer.DiagramLayout:
    """The fixture `name`.stk as the block's diagram, laying out
    `schematic`, typed by its parameters' protos."""
    path = _Files.fixtures[name]
    return diagram_drawer.DiagramLayout(
        schematic,
        diagram.Diagram(path, _Files.parameters, ("gf180mcuD",), _BLOCK),
        _Files.programs,
    )


def _gf180() -> Pdk:
    return pdk_testing.load("gf180mcuD")


def _stand_in(library: cell_pb2.Library, directory: Path) -> Path:
    """A stand-in for the drawing program, in `directory`, that writes
    `library` as the cells of every drawing that it is given (`--cells`),
    and what a drawer reads back beside them, an empty Drawing
    (`--drawing`), a lowering that drew nothing and chose nothing
    (`--drawn`, `--choices`) and the rows that it was given as those that it
    drew on (`--lowered-rows`), for a
    test of what a drawer does around the program, as its cache."""
    cells = directory / "stand_in_cells.binpb"
    cells.write_bytes(library.SerializeToString(deterministic=True))
    lowered = directory / "stand_in_drawn.binpb"
    lowered.write_bytes(messages.message_of(Drawn((), (), 0)).SerializeToString())
    program = directory / "draw"
    program.write_text(
        "#!/bin/sh\n"
        'for word in "$@"; do\n'
        '  case "$word" in --rows=*) rows="${word#--rows=}";; esac\n'
        "done\n"
        'for word in "$@"; do\n'
        '  case "$word" in\n'
        f'    --cells=*) cp {shlex.quote(str(cells))} "${{word#--cells=}}";;\n'
        '    --drawing=*) : > "${word#--drawing=}";;\n'
        '    --choices=*) : > "${word#--choices=}";;\n'
        f'    --drawn=*) cp {shlex.quote(str(lowered))} "${{word#--drawn=}}";;\n'
        '    --lowered-rows=*) cp "$rows" "${word#--lowered-rows=}";;\n'
        "  esac\n"
        "done\n"
    )
    program.chmod(0o755)
    return program


class CacheTest(unittest.TestCase):
    """The drawer's cache, of a stand-in for the drawing program."""

    def _cached(self, pdk: Pdk) -> diagram_drawer.DiagramLayout:
        """The transistor's layout, its drawing program a stand-in that
        writes a cell of its own, one empty cell of the block's name
        (`_stand_in`): the cache is the drawer's, whatever the program
        draws."""
        layout = _layout("transistor")
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        name = layout.schematic(_DRAWN, pdk).name
        library = cell_pb2.Library(top=name, pdk=pdk.name)
        library.cells.add(name=name).geometry.SetInParent()
        programs = dataclasses.replace(layout.programs, draw=_stand_in(library, work))
        return dataclasses.replace(layout, programs=programs)

    def test_the_cell_is_drawn_once(self) -> None:
        pdk = _gf180()
        layout = self._cached(pdk)
        self.assertIs(layout(_DRAWN, pdk), layout(_DRAWN, pdk))

    def test_a_copy_of_a_descriptor_is_given_a_cell_of_its_own(self) -> None:
        """The cache keys a cell by the Pdk's identity, not by its name nor
        by its descriptor's contents: a copy of the descriptor, as a test
        draws with at another figure (rows/taps/tap_distance_testing.py), is a
        PDK of its own, never given the cell drawn on the PDK that it
        copies, though here it draws the same shapes."""
        pdk = _gf180()
        layout = self._cached(pdk)
        copied = Pdk(copy.deepcopy(pdk.descriptor))
        cell = layout(_DRAWN, pdk)
        drawn_on_copy = layout(_DRAWN, copied)
        self.assertIsNot(drawn_on_copy, cell)
        self.assertIs(layout(_DRAWN, copied), drawn_on_copy)
        self.assertEqual(drawn_on_copy.fingerprint(), cell.fingerprint())


class RunDrawingTest(unittest.TestCase):
    """What a drawer raises of each way that the drawing program fails
    (`run_drawing`), each of a stand-in that writes the program's record of
    it (`--failure`, draw_failure.proto) and prints words beside it, which
    the drawer never reads: its refusal, as its own LayoutError; an input
    that it couldn't read, as the error that the Python's drawing raised of
    it, of its errno and path whatever they hold; the lowering's program
    stopped, as lowered.py's ProgramError; its SystemExit of a line that it
    refuses, a signal that stops it and a failure of no record, an empty
    one, one that doesn't decode or one of no kind, as a fault of Ledare's,
    the signal named, the program's words carried (commit d5eedcf6d,
    and its re-checks)."""

    def _run(
        self,
        record: DrawFailure | bytes | None = None,
        said: str = "",
        status: int = 1,
        signal: str = "",
    ) -> None:
        """The drawing run on a stand-in that writes `record`, or those
        bytes, where it is told (`--failure`), prints `said` to its error
        output and exits `status`, or that `signal` stops."""
        with tempfile.TemporaryDirectory() as directory:
            words = Path(directory) / "said"
            words.write_text(said)
            written = Path(directory) / "record"
            if record is not None:
                written.write_bytes(
                    record if isinstance(record, bytes) else record.SerializeToString()
                )
            program = Path(directory) / "draw"
            program.write_text(
                "#!/bin/sh\n"
                + (
                    'for word in "$@"; do\n'
                    '  case "$word" in --failure=*) '
                    f'cp {shlex.quote(str(written))} "${{word#--failure=}}";; esac\n'
                    "done\n"
                    if record is not None
                    else ""
                )
                + f"cat {shlex.quote(str(words))} >&2\n"
                + (f"kill -{signal} $$\n" if signal else f"exit {status}\n")
            )
            program.chmod(0o755)
            diagram_drawer.run_drawing(program, ["draw"])

    def test_a_refusal_is_the_drawings_own(self) -> None:
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.REFUSED, words="b: it places the subcell X1/leaf"
                ),
                "The layout of //b:b on gf180mcuD can't be drawn from its stick "
                "diagram, b.stk (step draw): nothing that reads the layout can be "
                "built until it can.\nb: it places the subcell X1/leaf\n",
            )
        self.assertEqual(str(caught.exception), "b: it places the subcell X1/leaf")
        self.assertEqual(caught.exception.stage, DrawFailure.STAGE_UNSPECIFIED)
        self.assertEqual(caught.exception.refusal_class, "")
        self.assertIsNone(caught.exception.room_limit)

    def test_a_refusals_step_and_class_and_its_rooms_limit_are_its_records(
        self,
    ) -> None:
        # The step that refused and the class that the Python raised the
        # refusal as, as the record names them; and of a conflict whose
        # room's finding met a work limit as its words asked for it, the
        # lowering's failure, here a refusal's for short, and that limit
        # apart, each decoded as the lowering's caller decodes its result's
        # (draw_failure.proto's `stage`, `refusal_class` and `room_limit`;
        # Commit 40db0c9a9).
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.REFUSED,
                    words="no row of this placement has contact 'x'",
                    stage=DrawFailure.SAID,
                    refusal_class="RowsError",
                ),
            )
        self.assertEqual(
            (caught.exception.stage, caught.exception.refusal_class),
            (DrawFailure.SAID, "RowsError"),
        )
        self.assertIsNone(caught.exception.lowering)
        limit = WorkLimit.of("room", "level 1", Limit("work", 10.0), [], None)
        record = DrawFailure(
            kind=DrawFailure.REFUSED,
            words="b.stk:3: the room's metric solve met its work limit",
            stage=DrawFailure.LOWERING,
            lowering=messages.failure_of(LayoutError("the conflict's")),
            room_limit=messages.failure_of(limit),
        )
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            self._run(record)
        self.assertEqual(caught.exception.stage, DrawFailure.LOWERING)
        self.assertEqual(str(caught.exception.lowering), "the conflict's")
        met = caught.exception.room_limit
        assert isinstance(met, WorkLimit), met
        self.assertEqual(messages.failure_of(met), record.room_limit)
        self.assertIsNone(caught.exception.room)

    def test_a_tools_deadline_stops_the_drawing_with_what_it_started(self) -> None:
        # A stand-in that starts a process of its own, as the program starts
        # the lowering's, and waits: stopped at the deadline, a
        # DrawingStopped naming it, and the process that it started with it
        # (commit 40db0c9a9). Allow startup time under a full build before
        # the deadline stops the process whose cleanup this case checks.
        with tempfile.TemporaryDirectory() as directory:
            started = Path(directory) / "started"
            program = Path(directory) / "draw"
            program.write_text(
                f"#!/bin/sh\nsleep 60 &\necho $! > {shlex.quote(str(started))}\nwait\n"
            )
            program.chmod(0o755)
            with self.assertRaises(diagram_drawer.DrawingStopped) as caught:
                diagram_drawer.run_drawing(program, ["draw"], deadline=5.0)
            self.assertEqual(caught.exception.deadline, 5.0)
            self.assertEqual(
                str(caught.exception),
                "the drawing program was stopped at its deadline, 5 s of "
                "wall-clock time",
            )
            child = int(started.read_text())
        # Gone, or a zombie until its new parent reaps it.
        for _ in range(100):
            try:
                state = Path(f"/proc/{child}/stat").read_text().rpartition(")")[2]
            except FileNotFoundError:
                break
            if state.split()[0] == "Z":
                break
            time.sleep(0.05)
        else:
            self.fail(f"the stand-in's process {child} still runs")

    def test_an_input_unread_is_raised_as_its_error_whatever_its_path(self) -> None:
        # Each path as the re-check gave it: a quote, a backslash, a line's
        # end and a class's words among it, the error Python's `open` raises.
        for path in ("/a'b", "/a\\b", "/a\nb", "/a: Tag: b"):
            with self.subTest(path=path):
                with self.assertRaises(FileNotFoundError) as base:
                    Path(path).read_bytes()
                record = DrawFailure(
                    kind=DrawFailure.RAISED,
                    error_class="FileNotFoundError",
                    words=str(base.exception),
                    at=os.fsencode(path),
                    errno=2,
                    strerror="No such file or directory",
                    filename=os.fsencode(path),
                )
                with self.assertRaises(FileNotFoundError) as caught:
                    self._run(
                        record, f"draw: {path}: FileNotFoundError: {base.exception}\n"
                    )
                self.assertEqual(caught.exception.errno, base.exception.errno)
                self.assertEqual(caught.exception.filename, base.exception.filename)
                self.assertEqual(str(caught.exception), str(base.exception))

    def test_the_lowering_stopped_is_its_program_error(self) -> None:
        with self.assertRaises(ProgramError) as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.RAISED,
                    error_class="ProgramError",
                    words="the lowering was stopped by SIGKILL: ",
                    at=own_path(
                        "ledare/layout/routing/lowering/program/lower"
                    ).encode(),
                ),
                "draw: lower: ProgramError: the lowering was stopped by SIGKILL: \n",
            )
        self.assertEqual(str(caught.exception), "the lowering was stopped by SIGKILL: ")

    def test_a_key_error_is_raised_of_its_key_whatever_was_printed(self) -> None:
        # The error output cut short, as the re-check's was: the record is
        # whole.
        with self.assertRaises(KeyError) as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.RAISED, error_class="KeyError", words="'truncated'"
                ),
                "draw: /a: KeyError: 'truncat",
            )
        self.assertEqual(caught.exception.args, ("truncated",))

    def test_words_that_end_as_the_banner_are_no_refusal(self) -> None:
        with self.assertRaises(RuntimeError) as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.RAISED,
                    error_class="RuntimeError",
                    words="detail: nothing that reads the layout can be built until it can.",
                ),
                "draw: /a: RuntimeError: detail: nothing that reads the layout can be "
                "built until it can.\n",
            )
        self.assertNotIsInstance(caught.exception, LayoutError)

    def test_its_own_words_of_a_line_are_a_fault_of_ledares(self) -> None:
        with self.assertRaisesRegex(RuntimeError, "give --expanded, --cells") as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.EXIT,
                    words="stick_layout draw: give --expanded, --cells",
                ),
                "stick_layout draw: give --expanded, --cells\n",
            )
        self.assertNotIsInstance(caught.exception, LayoutError)

    def test_a_signal_is_named(self) -> None:
        with self.assertRaisesRegex(RuntimeError, "stopped by SIGKILL"):
            self._run(signal="9")

    def test_a_failure_of_no_record_is_a_fault_of_ledares(self) -> None:
        # No record, an empty one, one byte that doesn't decode, and a
        # record of no kind: a RuntimeError of the status and the program's
        # own words, never the record's decoding error (Sol's second
        # re-check of commit d5eedcf6d).
        for name, record in (
            ("none", None),
            ("empty", b""),
            ("undecodable", b"\xff"),
            ("of no kind", DrawFailure(words="the record's")),
        ):
            with self.subTest(name):
                with self.assertRaises(RuntimeError) as caught:
                    self._run(record, "draw: original failure\n")
                self.assertIs(type(caught.exception), RuntimeError)
                self.assertEqual(
                    str(caught.exception), "draw exited 1: draw: original failure"
                )


class ChildrenGivenTest(unittest.TestCase):
    def test_a_childs_cells_path_that_holds_a_bar_is_refused(self) -> None:
        """A child's cells written where a `|` is in the path, which the
        drawing program's `--child-cells`, split at its last `|`, would cut,
        as no path that the build gives holds one: refused, naming it (Sol's
        re-check of commit d5eedcf6d)."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "has|bar"
            work.mkdir()
            children = ChildCells(
                [ChildCell.of_library(cell_pb2.Library(top="c"), "//b:c's layout")]
            )
            with self.assertRaisesRegex(LayoutError, r"has\|bar") as caught:
                diagram_drawer.children_given(children, work)
            self.assertIn("`|`", str(caught.exception))
            given = diagram_drawer.children_given(children, Path(directory))
            self.assertEqual(
                given,
                [f"--child-cells=//b:c|{Path(directory) / 'child_0_cells.binpb'}"],
            )


class ReferenceTest(unittest.TestCase):
    def test_a_reference_reads_as_the_build_writes_it(self) -> None:
        reference = (
            f"stick:generator={_GENERATOR};"
            "block=//ledare/tests/stick_block_test:drawn;diagram=d.stk;"
            "descriptors=p.binpb;pdks=gf180mcuD,sky130A;declarations=decl;"
            "expand=exp;pdk_descriptors=pdk.binpb;draw=drw;subcell_depth=1"
        )
        found = diagram_drawer.DiagramLayout.of(reference, lambda p: Path("/r") / p)
        self.assertIs(found.schematic, drawn)
        self.assertEqual(
            found.diagram,
            diagram.Diagram(
                Path("/r/d.stk"),
                Path("/r/p.binpb"),
                ("gf180mcuD", "sky130A"),
                "//ledare/tests/stick_block_test:drawn",
            ),
        )
        self.assertEqual(
            found.programs,
            diagram.Programs(
                Path("/r/decl"), Path("/r/exp"), Path("/r/pdk.binpb"), Path("/r/drw")
            ),
        )
        self.assertEqual(found.name, "//ledare/tests/stick_block_test:drawn's d.stk")
        self.assertEqual(found.subcell_depth, 1)
        with self.assertRaisesRegex(ValueError, "subcell_depth=one is no number"):
            diagram_drawer.DiagramLayout.of(reference.replace("=1", "=one"))

    def test_a_reference_that_lacks_a_field_fails(self) -> None:
        with self.assertRaisesRegex(ValueError, "lacks descriptors, pdks"):
            diagram_drawer.DiagramLayout.of(
                f"stick:generator={_GENERATOR};block=b;"
                "diagram=d;declarations=a;expand=b;pdk_descriptors=c"
            )
        with self.assertRaisesRegex(ValueError, "'colour=red' is no field of it"):
            diagram_drawer.DiagramLayout.of("stick:colour=red")


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--stick-declarations",
        "--stick-expand",
        "--pdk-descriptors",
        "--parameters-descriptors",
    ):
        parser.add_argument(flag, required=True)
    # The fixtures, stick/fixtures/'s, by their rlocation paths, one argument
    # (`$(rlocationpaths)` of their filegroup).
    parser.add_argument("--fixtures", required=True)
    args, rest = parser.parse_known_args()
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
    )
    _Files.parameters = _runfile(args.parameters_descriptors)
    _Files.fixtures = {Path(f).stem: _runfile(f) for f in args.fixtures.split()}
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
