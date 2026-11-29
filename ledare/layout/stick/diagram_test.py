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
- a drawing that fails leaves the layout exactly as it was given, every
  field of it, as it draws on a copy (`Layout.transaction`): a lowering
  that fails, given the drawing's statement, stated on the copy
  (fixtures/conflict_stated.stk), and a `finish` that fails after it
  finished and wrote fields that the layout never had;
- a subcell's own drawing (`Layout.part`) reads none of the block's pins'
  places nor its edges, and pins a net inside the block that crosses its
  cut;
- the parts of a diagram's subcells copied apart for the block's own
  steps, the block's own derived source under the diagram's name where it
  is the diagram itself, else `layout`, and a subcell's named after it;

the drawer's cache, what it raises of the program's failures and its
reference being drawers/'s diagram_drawer_test's, and what a drawer does
around the drawing program, its steps' refusals at their places and what it
reads back of the program's drawing among it, draw/'s drawers_test's, which
may take the program (7c-2b of proposals/layout_in_rust.md);
- the parameters decode by the descriptor set of their protos, as the
  actions decode them, and a parameters file's header names its message.

    diagram_test --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --parameters-descriptors=<rlocation>
        --stated-descriptors=<rlocation> --fixture=<rlocation> ...
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.layout import layout_state
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.layout_test_pb2 import Pinned, Stated
from ledare.layout.model.part_pb2 import Part
from ledare.layout.routing import lowered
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
from ledare.layout.routing.lowering.results import Lack, Unproven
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


def _diagram(name: str, schematic: Generator[Any] = drawn) -> diagram.Diagram:
    """The fixture `name`.stk as the block's diagram, of `schematic`, typed
    by its parameters' protos."""
    descriptors = (
        _Files.stated
        if schematic in (stated, mirrored, pinned, twice_pinned, cut)
        else _Files.parameters
    )
    return diagram.Diagram(_Files.fixtures[name], descriptors, ("gf180mcuD",), _BLOCK)


def _gf180() -> Pdk:
    return pdk_lib.load("gf180mcuD")


def _expanded(name: str) -> tuple[diagram.Diagram, Expanded]:
    """The fixture `name`.stk and its `Expanded`, on its rows placed as the
    build places them, of the block's schematic on gf180mcuD."""
    pdk = _gf180()
    block = drawn(_DRAWN, pdk)
    fixture = _diagram(name)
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
    fixture = _diagram(name, schematic)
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
    """The Python's drawing step (`diagram.draw`), its own state: its
    transaction, until the MR that deletes the step deletes them
    (proposals/layout_in_rust.md, "The tests of the Python drawing's own
    state"); a subcell's own `Layout` and its edges; and a call's end in the
    words that a conflict quotes. A subcell's own drawing, of a `Layout.part`, and its
    request, draw/'s draw_test holds of the drawing program
    (`SubcellDrawingTest`)."""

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

    def test_a_subcells_layout_reads_no_edges(self) -> None:
        """A subcell's own `Layout` reads none of the edges that the block's
        ports declare, at which its pins don't stand (`Layout.edges`), the
        Python's `Layout`'s own; draw/'s draw_test holds the drawing
        program's request of a subcell's drawing to name none
        (`SubcellDrawingTest`)."""
        pdk = _gf180()
        block = pinned(Pinned(), pdk)
        self.assertEqual(dict(Layout(block, pdk).edges), {"d": "top", "g": "bottom"})
        layout = Layout(block, pdk, part=Part(name="half", devices=["M1"], ports=["d"]))
        self.assertEqual(dict(layout.edges), {})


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
