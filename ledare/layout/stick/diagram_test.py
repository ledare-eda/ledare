"""The steps that draw a block's layout from its stick diagram (diagram.py),
run in the test's process as a tool runs them (`DiagramLayout`), on the
schematic of Ledare's own block drawn from its diagram,
//ledare/tests/stick_block_test:drawn, one transistor below the tap of its
source, which copies no block, and its diagram's copy
(fixtures/transistor.stk) and variants:

- the lowering's failures that name the graph's things, an
  unproven separation, unanchored coordinates, values that the box
  decides and a work limit's open choices, each made of the conflict
  fixture's things and located at its places;
- a drawing that fails leaves the layout exactly as it was given, every
  field of it, as it draws on a copy (`Layout.transaction`): a lowering
  that fails, given the drawing's statement, stated on the copy
  (fixtures/conflict_stated.stk), and a `finish` that fails after it
  finished and wrote fields that the layout never had;
- a subcell's own drawing (`Layout.part`) reads none of the block's pins'
  places nor its edges, and pins a net inside the block that crosses its
  cut;
- the drawer's cache, of a stand-in for the drawing program;
- the parts of a diagram's subcells copied apart for the block's own
  steps, the block's own derived source under the diagram's name where it
  is the diagram itself, else `layout`, and a subcell's named after it;
- a reference reads as the build writes it, and fails naming what it
  lacks;

what a drawer does around the drawing program, its steps' refusals at their
places and what it reads back of the program's drawing among it, being
draw/'s drawers_test's, which may take the program (7c-2b of
proposals/layout_in_rust.md);
- the parameters decode by the descriptor set of their protos, as the
  actions decode them, and a parameters file's header names its message.

    diagram_test --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --parameters-descriptors=<rlocation>
        --stated-descriptors=<rlocation> --fixture=<rlocation> ...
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
from collections.abc import Sequence
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.layout import cell_pb2, layout_state
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.layout_test_pb2 import Pinned, Stated, TwicePinned
from ledare.layout.model.part_pb2 import Part
from ledare.layout.routing import lowered
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowering import messages
from ledare.layout.routing.lowering.failures import (
    Limit,
    OpenChoices,
    OpenPair,
    OrderKinds,
    Unseparated,
)
from ledare.layout.routing.lowering.metric import (
    BoxDependent,
    ConstraintError,
    Unanchored,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import Drawn, Lack, Unproven
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import NativeRows
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.drawer_fixtures import (
    BLOCK,
    DRAWN,
    PIN_NM,
    cut,
    mirrored,
    pinned,
    stated,
    twice_pinned,
)
from ledare.layout.stick.expansion.expansion_pb2 import Expanded
from ledare.parameters_pb2 import EdgePin, SingleCuts
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Generator
from ledare.tests.stick_block_test.drawn import drawn
from ledare.units import nm

_BLOCK = BLOCK
_DRAWN = DRAWN
_PIN_NM = PIN_NM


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


def _layout(name: str, schematic: Generator[Any] = drawn) -> diagram.DiagramLayout:
    """The fixture `name`.stk as the block's diagram, laying out
    `schematic`, typed by its parameters' protos."""
    path = _Files.fixtures[name]
    descriptors = (
        _Files.stated
        if schematic in (stated, mirrored, pinned, twice_pinned, cut)
        else _Files.parameters
    )
    return diagram.DiagramLayout(
        schematic,
        diagram.Diagram(path, descriptors, ("gf180mcuD",), _BLOCK),
        _Files.programs,
    )


def _subcell_drawn(
    name: str,
    schematic: Generator[Any],
    parameters: Message,
    pdk: Pdk,
    ports: Sequence[str] = ("d", "g", "s"),
) -> Layout:
    """The fixture `name`.stk drawn and finished at `parameters` on `pdk` as
    a subcell's own drawing of `schematic`, as the build's draw step draws a
    subcell (`draw --part`): its part, "half", owns the transistor M1, and
    `ports` cross its cut."""
    block = schematic(parameters, pdk)
    part = Part(name="half", devices=["M1"], ports=ports)
    layout = Layout(block, pdk, part=part)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(block, pdk, parameters, work, schematic.name)
        diagram.drawn(
            _Files.programs,
            _layout(name, schematic).diagram,
            variant,
            layout,
            parameters,
            work,
        )
    return layout


def _gf180() -> Pdk:
    return pdk_lib.load("gf180mcuD")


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


def _expanded(name: str) -> tuple[diagram.Diagram, Expanded]:
    """The fixture `name`.stk and its `Expanded`, on its rows placed as the
    build places them, of the block's schematic on gf180mcuD."""
    pdk = _gf180()
    block = drawn(_DRAWN, pdk)
    fixture = _layout(name).diagram
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(block, pdk, _DRAWN, work, drawn.name)
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(_Files.programs, fixture, variant, declared, stated)
        native = diagram.place(
            Layout(block, pdk),
            _DRAWN,
            Declarations.FromString(declared.read_bytes()),
            Statements.FromString(stated.read_bytes()),
            fixture.block,
        )
        rows = work / "rows.binpb"
        rows.write_bytes(diagram.rows_of(native))
        output = work / "expanded.binpb"
        diagram.expand(_Files.programs, fixture, variant, rows, output)
        return fixture, Expanded.FromString(output.read_bytes())


def _placed(
    name: str, schematic: Generator[Any] = drawn, parameters: Message = _DRAWN
) -> tuple[Layout, NativeRows, Expanded, diagram.Diagram]:
    """The layout of `schematic`'s block at `parameters` on gf180mcuD, its
    rows declared from fixtures/<name>.stk, placed and expanded as the
    build's steps do before `draw`; the rows, the expansion and the
    diagram."""
    pdk = _gf180()
    block = schematic(parameters, pdk)
    layout = Layout(block, pdk)
    fixture = _layout(name, schematic).diagram
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(block, pdk, parameters, work, schematic.name)
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(_Files.programs, fixture, variant, declared, stated)
        native = diagram.place(
            layout,
            parameters,
            Declarations.FromString(declared.read_bytes()),
            Statements.FromString(stated.read_bytes()),
            fixture.block,
        )
        rows = work / "rows.binpb"
        rows.write_bytes(diagram.rows_of(native))
        output = work / "expanded.binpb"
        diagram.expand(_Files.programs, fixture, variant, rows, output)
        expanded = Expanded.FromString(output.read_bytes())
    return layout, native, expanded, fixture


class DrawTest(unittest.TestCase):
    """The Python's drawing step (`diagram.draw`, `drawn_by_python`), its own
    state: its transaction, a subcell's own drawing of a `Layout.part` and
    the lowering's request of it, until "The tests of the Python drawing's
    own state" (proposals/layout_in_rust.md) moves them; a call's end in the
    words that a conflict quotes; and the drawer's cache, of a stand-in for
    the program."""

    def test_a_call_ends_past_an_escaped_quote(self) -> None:
        """A wrapped call whose argument holds a string with an escaped
        quote before a bracket ends at its own closing parenthesis: the
        escaped quote doesn't close the string, so the bracket in it isn't
        counted, in a plain string and in a triple-quoted one."""
        call = b'exact_gap(\n    ground,\n    m1,\n    {"gf180mcuD": 0, "\\"(": 0}[pdk()],\n)'
        self.assertEqual(diagram._call_end(call + b",\n", 0), len(call))
        noted = (
            b'least_gap(\n    a,\n    b,\n    0,\n    why = """a \\""" ( note""",\n)'
        )
        self.assertEqual(diagram._call_end(noted + b",\n", 0), len(noted))

    def test_a_failed_lowering_leaves_the_layout_as_given(self) -> None:
        """The conflict's diagram with a statement of the drawing's own, a
        `no_end_pads` (fixtures/conflict_stated.stk), drawn on rows placed
        as the build places them: `draw` states the statement on the copy
        of the layout that it draws on (`Layout.transaction`), which the
        lowering is given, and the lowering's failure leaves the layout
        exactly as it was given, every field of it, its edges, pins'
        places, statements and rows among them (`layout_state.state`)."""
        layout, native, expanded, fixture = _placed("conflict_stated")
        # The drawing's own statement, which `draw` states, not the rows'.
        self.assertEqual(
            [m.WhichOneof("kind") for m in expanded.statements], ["no_end_pads"]
        )
        before = layout_state.state(layout)
        with (
            mock.patch.object(lowered, "lower", wraps=lowered.lower) as lowering,
            self.assertRaises(ConstraintError),
        ):
            diagram.draw(layout, _DRAWN, native, expanded, fixture)
        # The lowering that failed was given the statement, stated of the
        # copy that it drew on, and the layout was not.
        (snapshot, *_), _ = lowering.call_args
        self.assertIn("NoEndPads", [type(s).__name__ for s in snapshot.stated])
        self.assertIs(layout.native_rows, native)
        self.assertEqual(layout_state.state(layout), before)

    def test_a_failure_leaves_the_edges_and_pins_unstated(self) -> None:
        """The pinned diagram, its drain's pin's place stated by the
        parameters, its expansion given the edges where its ports' pins
        stand to abut at, as a diagram's `abut` gives them, drawn to its
        `finish`, which fails: the lowering read both, stated of the copy
        before it, and the layout keeps neither, nor anything else."""
        given = Pinned(pins=[EdgePin(port="d", at=nm(_PIN_NM))])
        layout, native, expanded, fixture = _placed("pinned", pinned, given)
        self.assertEqual(len(expanded.pins_at), 1)
        expanded.abut[:] = ["top", "bottom"]
        before = layout_state.state(layout)
        with (
            mock.patch.object(lowered, "lower", wraps=lowered.lower) as lowering,
            mock.patch.object(Layout, "finish", side_effect=LayoutError("refused")),
            self.assertRaisesRegex(LayoutError, "refused"),
        ):
            diagram.draw(layout, given, native, expanded, fixture)
        (snapshot, *_), _ = lowering.call_args
        self.assertEqual(snapshot.abutting, frozenset({"top", "bottom"}))
        self.assertEqual(set(snapshot.pin_positions), {"d"})
        self.assertEqual((layout._abutting, layout._positions), (frozenset(), {}))
        self.assertEqual(layout_state.state(layout), before)

    def test_a_failed_finish_leaves_the_layout_as_given(self) -> None:
        """The transistor's diagram drawn to its end, its `finish` made to
        fail once it has finished, after it wrote its records and froze the
        cell, and after it wrote what no field of the layout's held before,
        as a later change of the step might: the layout is left exactly as
        it was given, every field of it, whatever was written, and draws
        again, once `finish` succeeds, as it would have."""
        layout, native, expanded, fixture = _placed("transistor")
        before = layout_state.state(layout)
        finish = Layout.finish

        def failing(drawing: Layout) -> None:
            finish(drawing)
            drawing.__dict__["_written_later"] = ["a field of a later change"]
            drawing.tech.least_rows.add("nmos")
            # The statements, the layout's own state's: their list is a copy,
            # so the state changes as a list assigned whole changes it.
            drawing._stated = []
            raise LayoutError("refused after finishing")

        with (
            mock.patch.object(Layout, "finish", failing),
            self.assertRaisesRegex(LayoutError, "refused after finishing"),
        ):
            diagram.draw(layout, _DRAWN, native, expanded, fixture)
        self.assertEqual(layout_state.state(layout), before)
        self.assertNotIn("_written_later", vars(layout))
        self.assertFalse(layout.cell.frozen)
        diagram.draw(layout, _DRAWN, native, expanded, fixture)
        self.assertTrue(layout.cell.frozen)
        self.assertNotEqual(layout_state.state(layout), before)

    def test_a_subcells_drawing_reads_none_of_the_blocks_pins_places(self) -> None:
        """A subcell's own drawing (`Layout.part`) reads none of the
        parameters' pins' places, which stand at the block's edges and at
        none of its subcell's: parameters whose pins the block's placement
        refuses, stated in two fields, and whose pin its drawing refuses,
        at a place off the grid, draw the subcell whose part owns the
        transistor alike, and as the block draws without pins stated."""
        pdk = _gf180()
        twice = TwicePinned(
            first=[EdgePin(port="d", at=nm(_PIN_NM))],
            second=[EdgePin(port="d", at=nm(_PIN_NM))],
        )
        off_grid = Pinned(pins=[EdgePin(port="d", at=nm(_PIN_NM + 1))])
        with self.assertRaisesRegex(LayoutError, r"2 fields of stated pins"):
            _layout("transistor", twice_pinned).drawn_by_python(twice, pdk)
        with self.assertRaisesRegex(
            LayoutError, r"d's pin is stated at 561 nm, off the \d+ nm grid"
        ):
            _layout("pinned", pinned).drawn_by_python(off_grid, pdk)
        unpinned = (
            _layout("transistor", pinned)
            .drawn_by_python(Pinned(), pdk)
            .layout.cell.proto()
        )
        for schematic, parameters in ((twice_pinned, twice), (pinned, off_grid)):
            drawing = _subcell_drawn("transistor", schematic, parameters, pdk)
            self.assertTrue(drawing.cell.name.endswith("/half"), drawing.cell.name)
            self.assertCountEqual(
                drawing.cell.proto().geometry.shapes, unpinned.geometry.shapes
            )

    def test_a_subcell_pins_a_net_inside_the_block_that_crosses_its_cut(
        self,
    ) -> None:
        """The lowering takes a subcell's exports against its part's ports,
        the nets that cross its cut, not the block's (`Layout.part`):
        fixtures/cut.stk pins mid, a net inside the block, which the block's
        own drawing refuses to export, and the subcell that owns M1
        draws."""
        pdk = _gf180()
        with self.assertRaisesRegex(LayoutError, r"export .*mid.*module port"):
            _layout("cut", cut).drawn_by_python(Stated(), pdk)
        drawing = _subcell_drawn("cut", cut, Stated(), pdk, ("mid", "g", "s"))
        self.assertIn("mid", {p.net for p in drawing.cell.pins})

    def test_a_subcells_drawing_reads_no_edges(self) -> None:
        """A subcell's own drawing reads none of the edges that the block's
        ports declare, at which its pins don't stand: neither its checks
        (`Layout.edges`) nor its lowering's request, whose module's ports
        are its part's, the nets that cross its cut, and whose netlist
        stays whole, for the pairs' checks."""
        pdk = _gf180()
        block = pinned(Pinned(), pdk)
        self.assertEqual(dict(Layout(block, pdk).edges), {"d": "top", "g": "bottom"})
        layout = Layout(block, pdk, part=Part(name="half", devices=["M1"], ports=["d"]))
        self.assertEqual(dict(layout.edges), {})
        request = lowered.request_of(
            layout.snapshot(), Graph(nodes=(), segments=()), {}
        )
        self.assertEqual(dict(request.circuit.edges), {})
        self.assertEqual([p.name for p in request.circuit.module.ports], ["d"])
        self.assertEqual(request.circuit.module.ports[0].edge, 0)
        self.assertEqual(request.circuit.module.netlist, block.module.netlist)

    def _cached(self, pdk: Pdk) -> diagram.DiagramLayout:
        """The transistor's layout, its drawing program a stand-in that
        writes the cell that the Python draws (`_stand_in`): the cache is
        the drawer's, whatever the program draws."""
        layout = _layout("transistor")
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        library = layout.drawn_by_python(_DRAWN, pdk).layout.cell.library(pdk.name)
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


class LocatedTest(unittest.TestCase):
    """The lowering's failures other than a conflict located at the
    diagram's places (`located`), each made of the conflict fixture's
    things, as no diagram's draw is known to give them: each name of the
    graph's, each rows' object and each of the lowering's own variables that
    the expansion records followed by its place, and each place's line
    shown after; the failure of its class, with its records, which the
    lowering's message refuses as a client's (`messages.failure_of`)."""

    fixture: diagram.Diagram
    expanded: Expanded

    @classmethod
    def setUpClass(cls) -> None:
        cls.fixture, cls.expanded = _expanded("conflict")

    def _where(self, said: str, *named: tuple[str, str]) -> None:
        """That `said` lists each of `named`, a name and its place, after
        "Where the diagram writes them:", in that order, each with its
        line."""
        lead = "Where the diagram writes them:\n"
        self.assertIn(lead, said)
        listed = said.split(lead, 1)[1]
        at = [listed.index(f"{place}: {name}: ") for name, place in named]
        self.assertEqual(at, sorted(at), listed)

    def test_unanchored_coordinates_are_placed_by_their_points(self) -> None:
        names = ["t_d.d/m1.d.sd.1.via.y", "$row.m1", "native.ground.rail.x"]
        error = Unanchored(names)
        found = diagram.located(error, self.fixture, self.expanded)
        self.assertIs(type(found), Unanchored)
        assert isinstance(found, Unanchored)
        self.assertEqual((found.names, found.points), (error.names, error.points))
        said = str(found)
        self.assertTrue(
            said.startswith(
                "no lower anchor for [$row.m1 (conflict.stk:14:17), "
                "native.ground.rail.x (conflict.stk:12:17), "
                "t_d.d/m1.d.sd.1.via.y (conflict.stk:13:40)]; add a spatial relation"
            ),
            said,
        )
        self._where(
            said,
            ("$row.m1", "conflict.stk:14:17"),
            ("native.ground.rail", "conflict.stk:12:17"),
            ("t_d.d/m1.d.sd.1.via", "conflict.stk:13:40"),
        )
        self.assertIn("the offset of the row `m1`, as the rows place it", said)
        with self.assertRaisesRegex(TypeError, "a client's"):
            messages.failure_of(found)
        messages.failure_of(error)

    def test_values_that_the_box_decides_are_placed_by_their_points(self) -> None:
        error = BoxDependent(["t_d.d/m1.d.sd.1.via.x", "row.m1"])
        found = diagram.located(error, self.fixture, self.expanded)
        self.assertIs(type(found), BoxDependent)
        said = str(found)
        self.assertTrue(
            said.startswith(
                "the values that the metric solve found for "
                "[t_d.d/m1.d.sd.1.via.x (conflict.stk:13:40), "
                "row.m1 (conflict.stk:14:17)] hold only"
            ),
            said,
        )
        self._where(
            said,
            ("t_d.d/m1.d.sd.1.via", "conflict.stk:13:40"),
            ("row.m1", "conflict.stk:14:17"),
        )
        self.assertEqual(
            [
                (p.name, p.line, p.column)
                for p in diagram.placed(error, self.fixture, self.expanded)
            ],
            [("t_d.d/m1.d.sd.1.via", 13, 40), ("row.m1", 14, 17)],
        )

    def test_an_unproven_separation_places_each_lacks_shapes(self) -> None:
        via, piece = "t_d.d/m1.d.sd.1.via", "t_d.d/m1.d.sd.1-d_col"
        lacking = Unseparated(via, "via1", "d", "native.ground.rail", "m1", "s")
        lacks = (
            Lack(via, "via1", "native.ground.rail", "m1"),
            Lack(piece, "m2", "row.m1", "m2"),
        )
        error = Unproven(lacking, lacks, others=1)
        found = diagram.located(error, self.fixture, self.expanded)
        self.assertIs(type(found), Unproven)
        assert isinstance(found, Unproven)
        self.assertEqual(found.lacking, lacking)
        said = str(found)
        self.assertTrue(
            said.startswith(
                f"{via} (conflict.stk:13:40) (via1, d) and native.ground.rail "
                "(conflict.stk:12:17) (m1, s) lack a proven separation"
            ),
            said,
        )
        self.assertIn(
            "The pairs of shapes that the proof lacks a separation between:\n"
            f"  {via} (conflict.stk:13:40) (via1) and native.ground.rail "
            "(conflict.stk:12:17) (m1)\n"
            f"  {piece} (conflict.stk:13:30) (m2) and row.m1 (conflict.stk:14:17) (m2)\n",
            said,
        )
        self._where(
            said,
            (via, "conflict.stk:13:40"),
            ("native.ground.rail", "conflict.stk:12:17"),
            (piece, "conflict.stk:13:30"),
            ("row.m1", "conflict.stk:14:17"),
        )

    def test_a_work_limit_lists_its_open_pairs_by_tracks_and_columns(self) -> None:
        """What its pass left open, after its words, which count it: each
        pair by the tracks and columns that hold its items, the most pairs
        first, and each room by its group's first via."""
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
        found = diagram.located(error, self.fixture, self.expanded)
        self.assertIs(type(found), WorkLimit)
        assert isinstance(found, WorkLimit)
        self.assertEqual((found.open_, found.limit), (open_, error.limit))
        said = str(found)
        self.assertTrue(said.startswith(str(error) + "\n"), said)
        self.assertIn(
            "The pairs whose order it left open, by the tracks and the columns of the "
            "diagram that hold their items, the most pairs first:\n"
            "  between the track `t_d` and what no track or column holds, 2 pairs:\n"
            f"    {via} (conflict.stk:13:40) and native.ground.rail "
            "(conflict.stk:12:17)\n"
            f"    {via} (conflict.stk:13:40) and row.m1 (conflict.stk:14:17)\n"
            "  between the track `t_d` and the column `d_col`, 1 pair:\n"
            f"    {via} (conflict.stk:13:40) and {top} (conflict.stk:6:17)\n"
            "The choices of vias' cuts that it left open, each named by the first via "
            "of its group, which stands for the vias that choose their cuts with it: "
            f"{via} (conflict.stk:13:40).\n",
            said,
        )
        self._where(
            said,
            (via, "conflict.stk:13:40"),
            ("native.ground.rail", "conflict.stk:12:17"),
            ("row.m1", "conflict.stk:14:17"),
            (top, "conflict.stk:6:17"),
        )
        with self.assertRaisesRegex(TypeError, "a client's"):
            messages.failure_of(found)

    def test_a_failure_that_names_nothing_placed_is_as_it_is(self) -> None:
        error = Unanchored(["nowhere.x"])
        self.assertIs(diagram.located(error, self.fixture, self.expanded), error)
        self.assertEqual(diagram.placed(error, self.fixture, self.expanded), ())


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
    the signal named, the program's words carried (Sol's review of !1379,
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
            diagram.run_drawing(program, ["draw"])

    def test_a_refusal_is_the_drawings_own(self) -> None:
        with self.assertRaises(diagram.DrawingRefused) as caught:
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
        # Sol's review of !1517).
        with self.assertRaises(diagram.DrawingRefused) as caught:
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
        with self.assertRaises(diagram.DrawingRefused) as caught:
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
        # (Sol's review of !1517).
        with tempfile.TemporaryDirectory() as directory:
            started = Path(directory) / "started"
            program = Path(directory) / "draw"
            program.write_text(
                f"#!/bin/sh\nsleep 60 &\necho $! > {shlex.quote(str(started))}\nwait\n"
            )
            program.chmod(0o755)
            with self.assertRaises(diagram.DrawingStopped) as caught:
                diagram.run_drawing(program, ["draw"], deadline=0.5)
            self.assertEqual(caught.exception.deadline, 0.5)
            self.assertEqual(
                str(caught.exception),
                "the drawing program was stopped at its deadline, 0.5 s of "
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
        with self.assertRaises(lowered.ProgramError) as caught:
            self._run(
                DrawFailure(
                    kind=DrawFailure.RAISED,
                    error_class="ProgramError",
                    words="the lowering was stopped by SIGKILL: ",
                    at=b"_main/ledare/layout/routing/lowering/program/lower",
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
        # re-check of !1379).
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
        re-check of !1379)."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "has|bar"
            work.mkdir()
            children = ChildCells(
                [ChildCell.of_library(cell_pb2.Library(top="c"), "//b:c's layout")]
            )
            with self.assertRaisesRegex(LayoutError, r"has\|bar") as caught:
                diagram.children_given(children, work)
            self.assertIn("`|`", str(caught.exception))
            given = diagram.children_given(children, Path(directory))
            self.assertEqual(
                given,
                [f"--child-cells=//b:c|{Path(directory) / 'child_0_cells.binpb'}"],
            )


class ReferenceTest(unittest.TestCase):
    def test_a_reference_reads_as_the_build_writes_it(self) -> None:
        reference = (
            "stick:generator=ledare.tests.stick_block_test.drawn:drawn;"
            "block=//ledare/tests/stick_block_test:drawn;diagram=d.stk;"
            "descriptors=p.binpb;pdks=gf180mcuD,sky130A;declarations=decl;"
            "expand=exp;pdk_descriptors=pdk.binpb;draw=drw;subcell_depth=1"
        )
        found = diagram.DiagramLayout.of(reference, lambda p: Path("/r") / p)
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
            diagram.DiagramLayout.of(reference.replace("=1", "=one"))

    def test_a_reference_that_lacks_a_field_fails(self) -> None:
        with self.assertRaisesRegex(ValueError, "lacks descriptors, pdks"):
            diagram.DiagramLayout.of(
                "stick:generator=ledare.tests.stick_block_test.drawn:drawn;block=b;"
                "diagram=d;declarations=a;expand=b;pdk_descriptors=c"
            )
        with self.assertRaisesRegex(ValueError, "'colour=red' is no field of it"):
            diagram.DiagramLayout.of("stick:colour=red")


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
        fixture = _Files.fixtures["transistor"]
        noted = '"""A note."""\n\n' + fixture.read_text()
        for text, name in (
            (fixture.read_text(), "transistor.stk"),
            (noted, diagram.ROOT),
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
                self.assertEqual(found.read_text(), fixture.read_text())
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

    def test_a_parameters_files_header_names_its_message(self) -> None:
        text = "# proto-file: ledare/parameters.proto\n# proto-message: ledare.NoParameters\n"
        self.assertEqual(diagram.message_of(text, "p.txtpb"), "ledare.NoParameters")
        with self.assertRaisesRegex(ValueError, "p.txtpb has no `# proto-message:`"):
            diagram.message_of("w { nm: 1 }\n", "p.txtpb")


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
