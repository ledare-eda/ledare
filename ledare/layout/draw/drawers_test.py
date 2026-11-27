"""The drawers in a test's process (`child_cells.Drawer`), a stick
diagram's (`DiagramLayout`) and a procedural layout's (`ScriptLayout`),
drawing by the drawing program as the build's actions draw (7c-1, 7c-2a
of proposals/layout_in_rust.md): what each does around the program, the
steps that it runs in the process and their refusals, and what it reads
back of the program's drawing (`DrawnLayout`), the program's refusals in
their words among it; and its steps run with a test's edits of the
program's data between them (stick/edited_steps.py,
procedural/edited_steps.py). Moved from stick/'s diagram_test and procedural/'s
script_test, and from stick/expansion's strap_pins_drawn_test and
pass_through_drawn_test, which may not depend on the program (7c-2b), on
their fixtures: stick/'s diagrams (fixtures/), procedural/'s scripts
(drawing/) and the expansion's (expansion/fixtures/), on blocks that copy
no block (stick/drawer_fixtures.py, procedural/script_fixtures.py, and the
expansion's fixtures' own, below).

    drawers_test --draw=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --parameters-descriptors=<rlocation> --stated-descriptors=<rlocation>
        --host=<rlocation> --fixtures <rlocation>... --scripts <rlocation>...
        --expansion-descriptors=<rlocation> --expanded-fixtures <rlocation>...
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import single_cuts
from ledare.layout.layout_test_pb2 import Pinned, Stated, TwicePinned
from ledare.layout.procedural import edited_steps as script_edits
from ledare.layout.procedural import script_fixtures as scripts
from ledare.layout.procedural import script_layout
from ledare.layout.routing.derived_gaps import placed
from ledare.layout.rows.declarations_pb2 import Declarations, StatedGap
from ledare.layout.statements import SingleCuts as StatedSingleCuts
from ledare.layout.stick import diagram
from ledare.layout.stick import drawer_fixtures as diagrams
from ledare.layout.stick import edited_steps as diagram_edits
from ledare.layout.stick.edited_steps import TestEdits
from ledare.parameters_pb2 import EdgePin, NoParameters, SingleCuts
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator, Netlist, ground, inp, out
from ledare.tests.stick_block_test.drawn import drawn
from ledare.units import nm, um

_BLOCK = diagrams.BLOCK
_DRAWN = diagrams.DRAWN
_PIN_NM = diagrams.PIN_NM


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
    host: Path
    scripts: dict[str, Path]
    expansion_descriptors: Path
    expanded_fixtures: dict[str, Path]


def _diagram(name: str, schematic: Generator[Any] = drawn) -> diagram.DiagramLayout:
    """The fixture `name`.stk as the block's diagram, laying out
    `schematic`, typed by its parameters' protos, drawn by the program."""
    typed = (
        diagrams.stated,
        diagrams.mirrored,
        diagrams.pinned,
        diagrams.twice_pinned,
        diagrams.cut,
    )
    descriptors = _Files.stated if schematic in typed else _Files.parameters
    return diagram.DiagramLayout(
        schematic,
        diagram.Diagram(_Files.fixtures[name], descriptors, ("gf180mcuD",), _BLOCK),
        _Files.programs,
    )


def _script(
    name: str, schematic: Generator[Any] = scripts.stated
) -> script_layout.ScriptLayout:
    """The script drawing/`name`.stk.star as the block's procedural layout,
    laying out `schematic`, its parameters read by layout_test.proto's
    descriptors, drawn by the program."""
    return script_layout.ScriptLayout(
        schematic,
        diagram.Diagram(
            _Files.scripts[name],
            _Files.stated,
            ("gf180mcuD",),
            scripts.BLOCK,
            script=True,
        ),
        _Files.host,
        draw_program=_Files.programs.draw,
    )


def _gf180() -> Pdk:
    return pdk_lib.load("gf180mcuD")


class DiagramDrawerTest(unittest.TestCase):
    def test_the_block_draws_from_its_diagram(self) -> None:
        layout = _diagram("transistor").draw(_DRAWN, _gf180())
        # Its pins, which the diagram makes, one for each port.
        self.assertEqual(sorted(p.net for p in layout.cell.pins), ["d", "g", "s"])

    def test_a_front_end_diagnostic_is_reported_at_its_place(self) -> None:
        with self.assertRaises(diagram.DiagramError) as raised:
            _diagram("diagnostic").draw(_DRAWN, _gf180())
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertEqual(
            str(raised.exception),
            "//ledare/tests/stick_block_test:drawn: its stick diagram fails in the "
            "variant:\n"
            'diagnostic.stk:15:55: `d_col` is on "d", where a wire on "g" lists '
            "only columns of its own net (in drawn on gf180mcuD)\n"
            '                t_g := track(wire("g", gate(m1, "g"), d_col, g_col)),\n'
            "                                                      ^^^^^",
        )

    def test_an_expansion_refusal_is_reported_at_its_place(self) -> None:
        with self.assertRaises(diagram.DiagramError) as raised:
            _diagram("refusal").draw(_DRAWN, _gf180())
        self.assertEqual(raised.exception.stage, "expansion")
        self.assertEqual(
            str(raised.exception),
            "//ledare/tests/stick_block_test:drawn: Stick's expansion refuses its "
            "diagram on the rows placed:\n"
            'refusal.stk:13:40: `m1`\'s contacts of "d" escape on m1 to a via up '
            "to the wire's layer, which m1 isn't above (in drawn on gf180mcuD)\n"
            '                t_d := track(wire("d", contacts(m1, "d"), d_col, '
            'layer = "m1")),\n'
            "                                       ^^^^^^^^^^^^^^^^^",
        )

    def test_a_lowering_conflict_names_the_diagrams_places(self) -> None:
        """The gap between the tap and the row pinned at 0, too narrow for
        the drains' track: each thing of the diagram's in the conflict is
        named with its place, and each place's line shown after it, a
        row's bound by its band's definition."""
        with self.assertRaises(diagram.DrawingRefused) as raised:
            _diagram("conflict").draw(_DRAWN, _gf180())
        said = str(raised.exception)
        for named in (
            "row.m1 (conflict.stk:14:17)",
            "t_d.d/m1.d.sd.1-d_col (conflict.stk:13:30)",
            "t_d.d/m1.d.sd.1.via (conflict.stk:13:40)",
            # The tap's rail, which only the order completion names, at its
            # band's definition, as the provenance traces every rows' object.
            "native.ground.rail (conflict.stk:12:17)",
        ):
            self.assertIn(named, said)
        self.assertIn(
            "Where the diagram writes them:\n"
            "conflict.stk:14:17: row.m1: the bound of `m1`, as the rows place it\n"
            '                m1 := row("M1", sd = "up"),\n'
            "                ^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
            "conflict.stk:13:30: t_d.d/m1.d.sd.1-d_col: a piece of the wire of "
            '"d" on `t_d`\n'
            '                t_d := track(wire("d", contacts(m1, "d"), d_col)),\n'
            "                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
            "conflict.stk:13:40: t_d.d/m1.d.sd.1.via: the via of the wire of "
            '"d" on `t_d` over one of `m1`\'s contacts of "d"\n'
            '                t_d := track(wire("d", contacts(m1, "d"), d_col)),\n'
            "                                       ^^^^^^^^^^^^^^^^^\n",
            said,
        )
        self.assertIn(
            "conflict.stk:12:17: native.ground.rail: the rail of `ground`, as the rows "
            "place it\n"
            '                ground := rail("s", contacts(m1, "s"), s_col),\n',
            said,
        )
        # A name in a statement that a reason quotes keeps its words.
        self.assertIn("at='t_d.d/m1.d.sd.1.via', why=...", said)
        # The order has no place, which its rows name as their source: the
        # diagram labels it by its text, which their reasons quote.
        self.assertIn("above(t_d, m1): t_d.d/m1.d.sd.1-d_col", said)
        self.assertNotIn(": the order of ", said)
        # The room that it needs, said by the diagram's statement that pins
        # the gap, at its line, the least that would hold and where it
        # stands placed, in place of Layout.place_rows' gaps.
        self.assertIn(
            "More room between the rows would let them all hold, at the least these, "
            "which the diagram pins nearer: raise each, or remove it to let the "
            "lowering derive the gap:\n"
            "conflict.stk:20:9: exact_gap(ground, m1, 0): 515 nm at the least "
            "(placed 160)\n"
            "        exact_gap(ground, m1, 0),\n"
            "        ^^^^^^^^^^^^^^^^^^^^^^^^\n",
            said + "\n",
        )
        self.assertNotIn("Layout.place_rows", said)

    def test_a_wrapped_gap_statement_is_quoted_whole(self) -> None:
        """The conflict's diagram with its `exact_gap`'s length a formula of
        0 nm too long for a line, which the formatter wraps, one argument to
        a line, so that the copy is canonical and its own derived source:
        the room names the statement at its first line, its arguments all
        quoted, on one line."""
        text = _Files.fixtures["conflict"].read_text()
        stated = "        exact_gap(ground, m1, 0),\n"
        self.assertEqual(text.count(stated), 1)
        term = '{"gf180mcuD": 0}[pdk()]'
        length = f"{term} + {term} + {term}"
        wrapped = (
            "        exact_gap(\n"
            "            ground,\n"
            "            m1,\n"
            f"            {length},\n"
            "        ),\n"
        )
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "wrapped.stk"
            path.write_text(text.replace(stated, wrapped))
            layout = diagram.DiagramLayout(
                drawn,
                diagram.Diagram(path, _Files.parameters, ("gf180mcuD",), _BLOCK),
                _Files.programs,
            )
            with self.assertRaises(diagram.DrawingRefused) as raised:
                layout.draw(_DRAWN, _gf180())
        self.assertIn(
            f"wrapped.stk:20:9: exact_gap(ground, m1, {length}): 515 nm "
            "at the least (placed 160)\n"
            "        exact_gap(\n"
            "        ^^^^^^^^^^\n",
            str(raised.exception) + "\n",
        )

    def test_parameters_that_state_single_cuts_are_refused(self) -> None:
        """A diagram states its single cuts, and its exceptions file their
        reasons, so parameters that state them too are refused, before the
        rows are placed; parameters that state none draw."""
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        with self.assertRaisesRegex(
            LayoutError,
            r"//ledare/tests/stick_block_test:drawn: its parameters state single cuts "
            r"\(`single_cuts`\), but it draws from its stick diagram, which "
            r"states them itself",
        ):
            _diagram("transistor", diagrams.stated).draw(given, _gf180())
        _diagram("transistor", diagrams.stated).draw(Stated(), _gf180())

    def test_the_stated_pins_are_held_in_nm(self) -> None:
        """The parameters' pins' places, which the diagram gives to
        `pins_at`, are held to the expansion's by their places in nm, as it
        writes them: 1 um is the place of 1000 nm, and the layouts are the
        same. A diagram that places no pins where the parameters state
        some is refused."""
        pdk = _gf180()
        cells = [
            _diagram("pinned", diagrams.pinned).draw(
                Pinned(pins=[EdgePin(port="d", at=at)]), pdk
            )
            for at in (nm(_PIN_NM), um(_PIN_NM / 1000))
        ]
        self.assertEqual(cells[0].cell.fingerprint(), cells[1].cell.fingerprint())
        with self.assertRaisesRegex(
            LayoutError,
            r"//ledare/tests/stick_block_test:drawn: the parameters state where its "
            r"pins stand, but its stick diagram, transistor.stk, doesn't place "
            r"them there",
        ):
            _diagram("transistor", diagrams.pinned).draw(
                Pinned(pins=[EdgePin(port="d", at=um(_PIN_NM / 1000))]), pdk
            )

    def test_parameters_that_state_pins_in_two_fields_are_refused(self) -> None:
        """Parameters that state their pins' places in two fields are
        refused before the rows are placed, as a procedural layout's are,
        rather than one field read and the other ignored: here the
        first is empty, and the diagram places no pins."""
        given = TwicePinned(second=[EdgePin(port="d", at=nm(_PIN_NM))])
        with self.assertRaisesRegex(
            LayoutError,
            r"//ledare/tests/stick_block_test:drawn: the parameters have 2 fields of "
            r"stated pins \(first, second\)",
        ):
            _diagram("transistor", diagrams.twice_pinned).draw(given, _gf180())

    def test_a_whole_frames_mirror_y_marks_the_cell_top_to_bottom(self) -> None:
        """A diagram whose one frame is its own image top to bottom as a
        whole, by a `mirror_y` without `within` (fixtures/mirrored.stk),
        marks its cell so, for its fill;
        the same diagram whose `mirror_y` is within its rows alone
        (fixtures/mirrored_within.stk), and one without a `mirror_y`, don't.
        The mark is in the `Library` that the drawing program writes, as
        the fill reads it from there: read again, each cell's mark is as
        drawn."""
        pdk = _gf180()
        whole = _diagram("mirrored", diagrams.mirrored).draw(Stated(), pdk)
        within = _diagram("mirrored_within", diagrams.mirrored).draw(Stated(), pdk)
        bare = _diagram("transistor").draw(_DRAWN, pdk)
        for layout, marked in ((whole, True), (within, False), (bare, False)):
            with self.subTest(layout.cell.name):
                self.assertEqual(layout.cell.top_to_bottom, marked)
                library = cell_pb2.Library.FromString(
                    layout.library.SerializeToString(deterministic=True)
                )
                (geometry,) = [
                    c.geometry for c in library.cells if c.name == layout.cell.name
                ]
                self.assertEqual(geometry.top_to_bottom, marked)
                self.assertEqual(from_library(library).top_to_bottom, marked)

    def test_a_parent_is_refused_without_its_childrens_cells(self) -> None:
        pdk = _gf180()
        other = cell_pb2.Library(pdk=pdk.name, top="other")
        for children in (None, ChildCells([ChildCell.of_library(other, "a test")])):
            with (
                self.subTest(children=children),
                self.assertRaisesRegex(
                    LayoutError,
                    "placing\\S* places drawn\\S*, whose cells a stick diagram drawn in a "
                    "tool's process is given, .*: pass `children`, the children's "
                    "cells drawn first",
                ),
            ):
                _diagram("transistor", diagrams.placing).draw(
                    NoParameters(), pdk, children
                )

    def test_drawn_gives_the_layout_with_what_the_lowering_drew(self) -> None:
        made = _diagram("transistor").drawn(_DRAWN, _gf180())
        self.assertEqual(sorted(p.net for p in made.cell.pins), ["d", "g", "s"])
        self.assertTrue(made.lowered.shapes)
        self.assertIsNotNone(made.lowered_rows)

    def test_the_reference_carries_its_depth_to_the_drawing_in_process(
        self,
    ) -> None:
        """A block's diagram drawn in a tool's process at the depth that its
        reference gives, read from the reference as the build writes it,
        which the front end reads: a diagram whose subcells nest two levels
        deep, `held` placing `single`, is refused at a depth of 1, at the
        call that would nest deeper, naming the depth that it needs, as the
        build's front end refuses it; and a diagram without subcells draws
        the same cell at a depth of 2, its levels empty."""

        def at(name: str, depth: int) -> diagram.DiagramLayout:
            layout = _diagram(name)
            reference = (
                "stick:generator=ledare.tests.stick_block_test.drawn:drawn;"
                f"block={_BLOCK};diagram={layout.diagram.path};"
                f"descriptors={layout.diagram.descriptors};pdks=gf180mcuD;"
                f"declarations={layout.programs.declarations};"
                f"expand={layout.programs.expand};"
                f"pdk_descriptors={layout.programs.pdk_descriptors};"
                f"draw={layout.programs.draw};"
                f"subcell_depth={depth}"
            )
            return diagram.DiagramLayout.of(reference)

        self.assertEqual(at("nested", 2).subcell_depth, 2)
        with self.assertRaises(diagram.DiagramError) as caught:
            at("nested", 1).draw(_DRAWN, _gf180())
        self.assertEqual(caught.exception.stage, "declarations")
        self.assertIn(
            "nested.stk:17:32: `single()` is called from the subcell `held`, at "
            "level 2 of the block's subcells, but the block's `subcell_depth` is "
            "1, the levels that its build draws: nesting 2 levels deep needs "
            "`subcell_depth = 2` on the block (`ledare_block`)",
            caught.exception.diagnostics,
        )
        flat = at("transistor", 1).draw(_DRAWN, _gf180())
        deeper = at("transistor", 2).draw(_DRAWN, _gf180())
        self.assertEqual(
            deeper.library.SerializeToString(deterministic=True),
            flat.library.SerializeToString(deterministic=True),
        )

    def test_a_tree_that_isnt_whole_is_refused_in_process(self) -> None:
        """The front end writes the tree whole, each callee a level below its
        caller and none below the deepest level, so that a `call.<callee>`
        marker whose callee the level below lacks is a fault of Ledare's:
        the drawing in a tool's process refuses it before it draws any
        subcell, as the build's level does, at the deepest level as at
        another."""
        written = diagram.declarations

        def calling(*args: Any, **kwargs: Any) -> None:
            written(*args, **kwargs)
            subcells = args[6]
            marker = subcells.directory / "level_1" / "half" / "call.ghost"
            marker.parent.mkdir(parents=True)
            marker.touch()

        for depth in (1, 2):
            layout = _diagram("transistor")
            layout.subcell_depth = depth
            with (
                self.subTest(depth=depth),
                mock.patch.object(diagram, "declarations", calling),
                self.assertRaisesRegex(
                    RuntimeError,
                    "the subcell half of level 1 calls ghost, but no level of the "
                    "drawing below it holds them",
                ),
            ):
                layout.draw(_DRAWN, _gf180())

    def test_a_mirrored_subcell_under_one_turned_a_quarter_composes_both(
        self,
    ) -> None:
        """`single` mirrored in `held`, which the block's own layout turns a
        quarter, drawn by the program in a process at a depth of 2: the flat
        cell keeps `held`'s scope turned 90 and `single`'s, `held/single`,
        mirrored and turned as the two compose, its transistor row's
        diffusion, which its scope records in its own frame, standing where
        that composed placement puts it, on the diffusion that `single`
        drew."""
        layout = _diagram("nested_turned")
        pdk = _gf180()
        block = drawn(_DRAWN, pdk)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(block, pdk, _DRAWN, work, drawn.name)
            found = diagram.drawn_by_program(
                layout.programs,
                layout.diagram,
                variant,
                block,
                pdk,
                None,
                _DRAWN,
                work,
                2,
            )
        cell = found.cell
        scopes = {s.path: s for s in cell.subcells}
        self.assertEqual(sorted(scopes), ["held", "held/single"])
        held, single = scopes["held"], scopes["held/single"]
        self.assertEqual((held.transform.rotation, held.transform.mirror), (90, False))
        # Mirrored left to right, a mirror about x and a half turn, then
        # turned a quarter more.
        self.assertEqual(
            (single.transform.rotation, single.transform.mirror), (270, True)
        )
        (row,) = single.transistor_rows
        active = single.transform.rect(row.active)
        diffusion = [
            s.rect
            for s in cell.shapes
            if s.scope == "held/single" and s.layer == "diff" and s.net
        ]
        self.assertTrue(diffusion)
        self.assertTrue(all(active.contains(d) for d in diffusion), (active, diffusion))
        # Placed as `held` alone stands it, unturned, its row would lie
        # elsewhere: the check reads the composed turn.
        lost = Transform(single.transform.x, single.transform.y)
        self.assertFalse(all(lost.rect(row.active).contains(d) for d in diffusion))

    def test_a_variant_that_drops_a_nested_call_draws_no_level_of_it(self) -> None:
        """A variant whose `when` drops its one call of level 2, `held`'s of
        `single`, the closed block's (`p().open` unset), with `held` drawing
        M1 itself: drawn by the program at a depth of 2, the front end
        writes no level 2, neither its directory nor a marker in `held`'s,
        and evaluates nothing of `single`, whose `require` fails there, and
        the flat cell holds `held`'s scope alone; and at a depth of 1 the
        call is refused all the same, by name, as the file's calls are a
        variant's bound."""
        layout = _diagram("nested_dropped")
        pdk = _gf180()
        block = drawn(_DRAWN, pdk)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(block, pdk, _DRAWN, work, drawn.name)
            found = diagram.drawn_by_program(
                layout.programs,
                layout.diagram,
                variant,
                block,
                pdk,
                None,
                _DRAWN,
                work,
                2,
            )
            written = work / "subcells"
            self.assertEqual(sorted(p.name for p in written.iterdir()), ["level_1"])
            self.assertEqual(
                sorted(p.name for p in (written / "level_1" / "held").iterdir()),
                [
                    "declarations.binpb",
                    "part.binpb",
                    "rows_statements.binpb",
                    "source.stk",
                ],
            )
            self.assertEqual(sorted(f"{s.path}" for s in found.cell.subcells), ["held"])
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(block, pdk, _DRAWN, work, drawn.name)
            with self.assertRaises(diagram.DiagramError) as caught:
                diagram.drawn_by_program(
                    layout.programs,
                    layout.diagram,
                    variant,
                    block,
                    pdk,
                    None,
                    _DRAWN,
                    work,
                    1,
                )
        self.assertIn(
            "`single()` is called from the subcell `held`, at level 2 of the block's "
            "subcells, but the block's `subcell_depth` is 1",
            caught.exception.diagnostics,
        )


class ScriptDrawerTest(unittest.TestCase):
    def test_the_block_draws_from_its_script(self) -> None:
        layout = _script("transistor").draw(Stated(), _gf180())
        self.assertEqual(sorted(p.net for p in layout.cell.pins), ["d", "g", "s"])

    def test_a_rail_continued_to_both_edges_is_one_pin(self) -> None:
        """A tap row's rail continued from each of its ends, each a terminal
        of its own, to the cell's left and right edges: the continuations
        take the rail's height and width, and the rail and its pieces are
        the source's one pin from edge to edge, the rectangle that the
        export's `parts` make (drawing/railed.stk.star)."""
        layout = _script("railed").draw(Stated(), _gf180())
        assert layout.native_rows is not None
        rail = layout.native_rows.pins["ground.rail"].rect
        box = layout.cell.bbox
        (pin,) = [p for p in layout.cell.pins if p.net == "s"]
        self.assertEqual(pin.layer, "m1")
        self.assertEqual(pin.rect, Rect(box.x0, rail.y0, box.x1, rail.y1))
        pieces = [
            s.rect
            for s in layout.cell.shapes
            if s.layer == "m1"
            and s.net == "s"
            and s.rect.x0 in (box.x0, rail.x1)
            and s.rect.y0 <= rail.y0
            and rail.y1 <= s.rect.y1
        ]
        self.assertTrue(pieces)
        for rect in pieces:
            self.assertEqual((rect.y0, rect.y1), (rail.y0, rail.y1), rect)

    def test_the_parameters_single_cuts_are_stated(self) -> None:
        """A script's block states its single cuts in its parameters, which
        the host states before the script runs and the drawing states with
        the rows' statements: the cell records them, where a diagram's
        parameters that state them are refused."""
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        layout = _script("transistor").draw(given, _gf180())
        self.assertEqual(
            [(list(s.nets), s.why) for s in layout.cell.single_cuts],
            [(["d"], "narrow")],
        )

    def test_a_refusal_of_the_hosts_is_reported_at_its_place(self) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _script("refused").draw(Stated(), _gf180())
        self.assertEqual(
            str(raised.exception),
            "//ledare/layout/procedural:transistor: its procedural layout fails in "
            "the variant:\n"
            "ledare/layout/procedural/refused.stk.star:7:12: `width` is -1: a "
            "segment's width is a whole number of nm from 0, 0 for its layer's "
            "least\n"
            "    return segment(\n"
            "           ^^^^^^^^\n"
            "ledare/layout/procedural/refused.stk.star:24:5: called here\n"
            '    _column("d_column", drain.landing, -1)\n'
            "    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
        )

    def test_a_lowering_conflict_names_the_scripts_places_and_callers(self) -> None:
        """The drain's and the gate's columns, made by a function of the
        script's, ordered both ways round by another: each thing in the
        conflict is named with its place, and after the notes each place's
        line is shown with the call of the function that made it, `called
        here`, the orders' among them, which the lowering's rows name as
        their source."""
        with self.assertRaises(diagram.DrawingRefused) as raised:
            _script("conflict").draw(Stated(), _gf180())
        said = str(raised.exception)
        self.assertIn(
            "order there: d_column (conflict.stk.star:10:12) left of g_column "
            "(conflict.stk.star:10:12) on m3",
            said,
        )
        column = 'segment(name, start, edge, layer = "m3", direction = direction)'
        d_call = '_column("d_column", drain.landing, "top", "up")'
        both = "_both_ways(d_column, g_column)"

        self.assertIn(
            "Where the script writes them:\n"
            "conflict.stk.star:10:12: d_column: the segment `d_column` on m3, from "
            "`d_reach.via` up to `d_column_edge`\n"
            f"    return {column}\n"
            f"           {'^' * len(column)}\n"
            "conflict.stk.star:28:16: called here\n"
            f"    d_column = {d_call}\n"
            f"               {'^' * len(d_call)}\n"
            "conflict.stk.star:10:12: g_column: the segment `g_column` on m3, from "
            "`g_reach.via` down to `g_column_edge`\n",
            said,
        )
        for name, line, call in (
            ("there", 14, 'left_of(one, other, layers = ["m3"], name = "there")'),
            ("back", 15, 'left_of(other, one, layers = ["m3"], name = "back")'),
        ):
            with self.subTest(order=name):
                self.assertIn(
                    f"conflict.stk.star:{line}:5: {name}: the order `{name}` of ",
                    said,
                )
                self.assertIn(
                    f"    {call}\n"
                    f"    {'^' * len(call)}\n"
                    "conflict.stk.star:37:5: called here\n"
                    f"    {both}\n"
                    f"    {'^' * len(both)}",
                    said,
                )

    def test_the_stated_pins_are_held_to_the_scripts(self) -> None:
        """The parameters' pins' places, which the script gives to
        `pins_at`, are those that the drawing places; a script that places
        no pins where the parameters state some is refused, in a script's
        words."""
        pdk = _gf180()
        given = Pinned(pins=[EdgePin(port="d", at=nm(scripts.PIN_NM))])
        layout = _script("pinned", scripts.pinned).draw(given, pdk)
        (pin,) = [p for p in layout.cell.pins if p.net == "d"]
        self.assertEqual(pin.rect.cx, scripts.PIN_NM)
        with self.assertRaisesRegex(
            LayoutError,
            r"//ledare/layout/procedural:transistor: the parameters state where "
            r"its pins stand, but its procedural layout, transistor.stk.star, doesn't "
            r"place them there \(`pins_at`\): give the parameters' pins to the "
            r"script's `pins_at`",
        ):
            _script("transistor", scripts.pinned).draw(given, pdk)

    def test_a_parent_is_given_its_childrens_cells(self) -> None:
        """A script whose schematic places blocks, drawn without their
        cells, is refused before anything runs, naming what to pass, as a
        diagram's `DiagramLayout` is; its rows of cells place the cells that
        the children's own layouts drew, given to it (`child_cells.drawn`),
        as script_layout_test's parent draws them."""
        for draw in (
            lambda layout: layout.draw(NoParameters(), _gf180()),
            lambda layout: layout(NoParameters(), _gf180()),
            lambda layout: layout.written(NoParameters(), _gf180()),
        ):
            with self.assertRaisesRegex(
                LayoutError,
                r"placing_\w+ places stated_\w+, whose cells a procedural layout "
                r"drawn in a tool's process is given, .*: pass `children`",
            ):
                draw(_script("transistor", scripts.placing))

    def test_the_drawing_gives_its_graph_and_what_the_lowering_drew(self) -> None:
        """The layout, finished, with the host's `Expanded`, the one that
        `written` reads, and what the lowering drew of it: each of its
        shapes by the name of the graph's thing that drew it, and the rows
        that it drew on."""
        pdk = _gf180()
        layout = _script("transistor")
        drawn = layout.drawn(Stated(), pdk)
        self.assertEqual(drawn.expanded, layout.written(Stated(), pdk).expanded)
        self.assertEqual(sorted(p.net for p in drawn.cell.pins), ["d", "g", "s"])
        names = {
            getattr(n, n.WhichOneof("kind")).name for n in drawn.expanded.graph.nodes
        } | {s.name for s in drawn.expanded.graph.segments}
        self.assertTrue(drawn.lowered.shapes)
        self.assertTrue(
            {owner for owner, _ in drawn.lowered.shapes} <= names,
            {owner for owner, _ in drawn.lowered.shapes} - names,
        )
        self.assertIsNotNone(drawn.lowered_rows)

    def test_facing_gate_straps_share_one_via_on_the_axis(self) -> None:
        """The two rows' facing gate straps escape to one via, the upper
        one's, which the lower one's access lands on, which their lane holds
        on the rows' axis; a column lands on the wire that runs to it from a
        via held left of the rows, between the two; and the correspondence,
        which pairs each via with itself, holds the column's on the axis,
        x = 0, where the same script without it leaves the column left of
        it."""
        pdk = _gf180()
        drawn = _script("facing", scripts.facing).drawn(Stated(), pdk)
        graph = drawn.expanded.graph
        gates = [a for a in graph.accesses if a.name in ("shared", "lower_reach")]
        self.assertEqual([a.landing for a in gates], ["shared.via", "shared.via"])
        points = {name: (x, y) for name, x, y in drawn.lowered.points}
        self.assertEqual(points["shared.via"][0], 0)
        self.assertEqual(points["lift"][0], 0)
        self.assertLess(points["end"][0], points["lift"][0])
        self.assertEqual(sorted(p.net for p in drawn.cell.pins), ["bias", "vss"])
        text = _Files.scripts["facing"].read_text()
        free = text[: text.index("    correspondence(")]
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "facing.stk.star"
            path.write_text(free)
            unpaired = script_layout.ScriptLayout(
                scripts.facing,
                diagram.Diagram(
                    path, _Files.stated, ("gf180mcuD",), scripts.BLOCK, script=True
                ),
                _Files.host,
                draw_program=_Files.programs.draw,
            ).drawn(Stated(), pdk)
        moved = {name: (x, y) for name, x, y in unpaired.lowered.points}
        self.assertLess(moved["end"][0], moved["lift"][0])
        # Where the solve places it on gf180mcuD, the one PDK drawn here.
        self.assertEqual(moved["lift"][0], -1090)

    def test_frames_stand_side_by_side_aligned_at_their_bottoms(self) -> None:
        """The left frame's rows stand left of the right frame's, their
        boxes at least the stated gap apart, and the two frames' bottom
        rows' boxes at one height, as `align = "bottom"` says."""
        layout = _script("frames", scripts.framed).draw(Stated(), _gf180())
        native = layout.native_rows
        assert native is not None
        left, right = native.frames
        self.assertEqual((left.name, right.name), ("left", "right"))
        self.assertGreaterEqual(right.envelope.x0 - left.envelope.x1, 400)
        self.assertEqual(left.envelope.y0, right.envelope.y0)
        self.assertEqual(
            sorted(p.net for p in layout.cell.pins), ["n_g", "p_g", "vdd", "vss"]
        )

    def test_a_conflict_places_a_frames_offset_with_its_callers(self) -> None:
        """The PMOS's row ordered left of the NMOS's, which stands in the
        frame left of it: the conflict's record of the right frame right of
        the left one names its offset, which the report places among the
        script's places, at the call of `frame` that declared it, in the
        script's function, and the call of that function, `called here`."""
        with self.assertRaises(diagram.DrawingRefused) as raised:
            _script("frames_conflict", scripts.framed).draw(Stated(), _gf180())
        said = str(raised.exception)
        self.assertIn("  frame right right of frame left: $frame.right >= ", said)
        call = 'right = _frame("right", [rail("supply", "vdd"), row("p", "M2", sd = "down")])'
        self.assertIn(
            "frames_conflict.stk.star:16:12: $frame.right: the offset of the frame `right`, "
            "as the rows place it\n"
            "    return frame(name, rows)\n"
            f"           {'^' * len('frame(name, rows)')}\n"
            "frames_conflict.stk.star:41:13: called here\n"
            f"    {call}\n",
            said,
        )


class EditedStepsTest(unittest.TestCase):
    """The drawers' steps run with a test's edits of the program's data
    between them (stick/edited_steps.py, procedural/edited_steps.py), for
    the tests that patched the Python drawing's placement (framework_tests'
    derived_gaps_test): unedited, the drawer's own drawing, byte for byte;
    with the rows' gaps pinned in the declarations and a statement before
    the `Expanded`'s, drawn so; and a layout with subcells refused, whose
    steps the edits don't reach."""

    def test_a_diagram_unedited_is_its_drawers_drawing(self) -> None:
        layout, pdk = _diagram("transistor"), _gf180()
        edited = diagram_edits.drawn_with_test_edits(layout, _DRAWN, pdk, TestEdits())
        self.assertEqual(
            edited.library.SerializeToString(deterministic=True),
            layout.drawn(_DRAWN, pdk).library.SerializeToString(deterministic=True),
        )

    def test_a_diagrams_gap_and_statement_are_drawn_as_edited(self) -> None:
        # Its rail and its row, the gap between them derived, pinned 200 nm
        # wider; and one cut at the vias of a room that its lowering chose,
        # for a reason of the test's.
        layout, pdk = _diagram("transistor"), _gf180()
        derived = layout.drawn(_DRAWN, pdk)
        ((gap,),) = placed(derived.native_rows).rows
        cut = _one_cut(derived)
        edits = TestEdits(
            declarations=lambda declared: _gaps_pinned(declared, [gap + 200]),
            statements=(cut,),
        )
        edited = diagram_edits.drawn_with_test_edits(layout, _DRAWN, pdk, edits)
        self.assertEqual(placed(edited.native_rows).rows, ((gap + 200,),))
        self.assertIn(
            (list(cut.nets), "a test's"),
            [(list(c.nets), c.why) for c in edited.cell.single_cuts],
        )

    def test_a_diagram_with_subcells_is_refused(self) -> None:
        layout = _diagram("nested_turned")
        deeper = diagram.DiagramLayout(
            layout.schematic, layout.diagram, layout.programs, subcell_depth=2
        )
        with self.assertRaisesRegex(LayoutError, "has no subcells"):
            diagram_edits.drawn_with_test_edits(deeper, _DRAWN, _gf180(), TestEdits())

    def test_a_nets_single_cuts_are_refused_past_the_expandeds_pins(self) -> None:
        # A statement that the rows read too, one cut on each via of a net,
        # which its gates' heads keep: the program places the rows past the
        # pins that the `Expanded` holds, which the lowering refuses, in its
        # words, as `TestEdits` says. A room's, at its vias alone, draws
        # (`test_a_diagrams_gap_and_statement_are_drawn_as_edited`).
        edits = TestEdits(statements=(single_cuts("g", why="a test's"),))
        with self.assertRaisesRegex(
            diagram.DrawingRefused,
            r"^drawn_[0-9a-f]+: m1\.g\.gate\.0 is where a native row stood before a "
            r"lowering placed the rows again, wider: take the pins and objects from "
            r"layout\.native_rows, as the rows stand now$",
        ):
            diagram_edits.drawn_with_test_edits(
                _diagram("transistor"), _DRAWN, _gf180(), edits
            )
        with self.assertRaisesRegex(
            diagram.DrawingRefused,
            r"^stated_[0-9a-f]+: m1\.g\.gate\.0 is where a native row stood before a "
            r"lowering placed the rows again, wider: take the pins and objects from "
            r"layout\.native_rows, as the rows stand now$",
        ):
            script_edits.drawn_with_test_edits(
                _script("transistor"), Stated(), _gf180(), edits
            )

    def test_a_script_with_subcells_is_refused(self) -> None:
        # The transistor's script its subcell, `unit`, which a row of cells
        # of the block's own layout places: refused once the host's plan has
        # written it, as the edits reach none of its steps.
        source = _Files.scripts["transistor"].read_text()
        assert source.count("def layout():") == 1
        text = (
            source.replace("def layout():", "def unit():")
            + '\ndef layout():\n    place_rows([cells("units", subcell(unit))])\n'
        )
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "transistor.stk.star"
            path.write_text(text)
            layout = script_layout.ScriptLayout(
                scripts.stated,
                diagram.Diagram(
                    path, _Files.stated, ("gf180mcuD",), scripts.BLOCK, script=True
                ),
                _Files.host,
                draw_program=_Files.programs.draw,
            )
            with self.assertRaisesRegex(LayoutError, "has no subcells"):
                script_edits.drawn_with_test_edits(
                    layout, Stated(), _gf180(), TestEdits()
                )

    def test_a_script_unedited_is_its_drawers_drawing(self) -> None:
        layout, pdk = _script("transistor"), _gf180()
        edited = script_edits.drawn_with_test_edits(layout, Stated(), pdk, TestEdits())
        self.assertEqual(
            edited.library.SerializeToString(deterministic=True),
            layout.drawn(Stated(), pdk).library.SerializeToString(deterministic=True),
        )

    def test_a_scripts_frames_gap_and_statement_are_drawn_as_edited(self) -> None:
        # The two frames, at least 400 nm apart as the script states, pinned
        # 1000 nm apart, and the rows placed again so from the host's
        # declarations; and one cut at the vias of a room that its lowering
        # chose.
        layout, pdk = _script("frames", scripts.framed), _gf180()
        cut = _one_cut(layout.drawn(Stated(), pdk))

        def apart(declared: Declarations) -> Declarations:
            out = Declarations()
            out.CopyFrom(declared)
            del out.gaps[:]
            out.gaps.append(StatedGap(nm=1000))
            return out

        edits = TestEdits(declarations=apart, statements=(cut,))
        edited = script_edits.drawn_with_test_edits(layout, Stated(), pdk, edits)
        self.assertEqual(placed(edited.native_rows).frames, (1000,))
        self.assertIn(
            (list(cut.nets), "a test's"),
            [(list(c.nets), c.why) for c in edited.cell.single_cuts],
        )


def _one_cut(drawn: diagram.DrawnLayout) -> StatedSingleCuts:
    """One cut at the vias of the first room that `drawn`'s lowering chose,
    which no statement gave, for a reason of the test's: a statement of
    the graph's vias, as a lowering's choices pinned are (routing/pins.py,
    `pinning`), which the rows don't read."""
    room = next(r for r in drawn.lowered.choices.rooms if not r.stated)
    return single_cuts(
        tuple(sorted({v.net for v in room.vias})),
        at=tuple(v.via for v in room.vias),
        why="a test's",
    )


def _gaps_pinned(declared: Declarations, gaps: list[int]) -> Declarations:
    """`declared`, of one frame, with its rows' gaps pinned at `gaps`."""
    out = Declarations()
    out.CopyFrom(declared)
    (frame,) = out.frames
    del frame.gaps[:]
    frame.gaps.extend(StatedGap(nm=g) for g in gaps)
    return out


# The expansion's fixtures' parameters, an empty message of their own.
_EXPANSION_PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"


def _strap_pins(pdk: Pdk) -> Block:
    """A MIM capacitor C1, its top plate on outp and its bottom on cb, a
    resistor R1 from outp to mid on a body of vss, and a diode-connected NMOS
    MD on x: each net a port."""
    netlist = Netlist()
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", cap, a="outp", b="cb")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500), fingers=1)
    netlist.add("MD", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build(
        "strap_pins_drawn",
        [out("outp"), out("cb"), out("mid"), out("x"), ground("vss")],
    )


def _pass_through(pdk: Pdk) -> Block:
    """A diode-connected NMOS MD, its drain and gate on x and its source on
    vss, and thru, a port that no device has (`no_connect`), as a net
    that a cell passes through is: each net a port."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500), fingers=1)
    netlist.add("MD", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build(
        "pass_through_drawn", [out("x"), inp("thru", no_connect=True), ground("vss")]
    )


def _fixture_drawn(name: str, block: Block, pdk_name: str) -> diagram.DrawnLayout:
    """The expansion's fixture `name`.stk drawn by the drawing program as a
    drawer draws it in a tool's process (`drawn_by_program`), its block
    `block` on `pdk_name`, and finished."""
    pdk = pdk_lib.load(pdk_name)
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        parameters = diagram.parameters_of(
            _Files.expansion_descriptors, _EXPANSION_PARAMETERS, b""
        )
        variant = diagram.variant_files(block, pdk, parameters, work, "fixture")
        stick = diagram.Diagram(
            _Files.expanded_fixtures[name],
            _Files.expansion_descriptors,
            ("gf180mcuD", "sky130A"),
            "fixture",
        )
        return diagram.drawn_by_program(
            _Files.programs, stick, variant, block, pdk, None, parameters, work
        )


class FixturesDrawnTest(unittest.TestCase):
    """Blocks of the test's own drawn by the drawing program from the
    expansion's fixtures, to `finish`, which holds every net to one piece
    and each pin on its net's metal (moved from stick/expansion at 7c-2b, as
    it may not depend on the program): straps that are pins
    (fixtures/strap_pins_drawn.stk), and a column that passes a net through
    its cell, with its pin (fixtures/pass_through_drawn.stk) and without
    (fixtures/pass_through_unpinned.stk)."""

    def test_straps_that_are_pins_are_the_blocks_pins_through_finish(self) -> None:
        # A capacitor's bottom terminal, on gf180mcuD, whose metal holds a
        # via's pad from the metal above, and a resistor's, each alone, whose
        # pins are their own metal, and on sky130A, where the capacitor's
        # bottom terminal holds none, a strap on its own metal to a pin
        # column; a strap between the capacitor and the resistor one above
        # the other, and a diode, whose pieces are pins; and a strap beside a
        # rail, whose piece between two columns is the pin.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                block = _strap_pins(pdk_lib.load(name))
                cell = _fixture_drawn("strap_pins_drawn", block, name).cell
                pinned = {pin.net for pin in cell.pins}
                self.assertEqual(pinned, {"outp", "cb", "mid", "x", "vss"})

    def test_a_column_that_nothing_joins_is_its_exports_pin_through_finish(
        self,
    ) -> None:
        # The column's metal reaches no terminal, and the lowering takes its
        # net from its export (decisions/routing.md, "The lowering takes the
        # net of a graph's component from its terminals, or, where it has
        # none, from its exports"), so the pass-through draws as the block's
        # pin from edge to edge.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                block = _pass_through(pdk_lib.load(name))
                cell = _fixture_drawn("pass_through_drawn", block, name).cell
                self.assertEqual({pin.net for pin in cell.pins}, {"x", "thru", "vss"})
                # The pass-through's pin runs from the cell's top edge to its
                # bottom, and is all of the column's metal, on the pin's layer
                # alone: G13's strips beside it, on gf180mcuD, widen the metal
                # past the pin (`relaxed_strip`).
                (pin,) = [p for p in cell.pins if p.net == "thru"]
                box = cell.bbox
                self.assertEqual((pin.rect.y0, pin.rect.y1), (box.y0, box.y1))
                metal = [s for s in cell.shapes if s.net == "thru"]
                self.assertTrue(metal)
                self.assertEqual({s.layer for s in metal}, {pin.layer})
                own = [s for s in metal if not s.relaxed_strip]
                self.assertTrue(own)
                self.assertTrue(all(pin.rect.contains(s.rect) for s in own), own)

    def test_a_column_that_nothing_joins_or_pins_is_refused(self) -> None:
        # Floating metal, which names no net: the front end refuses it at its
        # place (decisions/routing.md, "Everything in a stick diagram is
        # written out").
        for name in ("gf180mcuD", "sky130A"):
            with (
                self.subTest(pdk=name),
                self.assertRaisesRegex(
                    LayoutError,
                    r"`thru` joins nothing: no wire, rail or strap lists it, "
                    r"and it has no pin, so it is floating metal",
                ),
            ):
                _fixture_drawn(
                    "pass_through_unpinned", _pass_through(pdk_lib.load(name)), name
                )


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--draw",
        "--stick-declarations",
        "--stick-expand",
        "--pdk-descriptors",
        "--parameters-descriptors",
        "--stated-descriptors",
        "--host",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--fixtures", nargs="+", required=True)
    parser.add_argument("--scripts", nargs="+", required=True)
    parser.add_argument("--expansion-descriptors", required=True)
    parser.add_argument("--expanded-fixtures", nargs="+", required=True)
    args, rest = parser.parse_known_args()
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    _Files.parameters = _runfile(args.parameters_descriptors)
    _Files.stated = _runfile(args.stated_descriptors)
    _Files.fixtures = {Path(f).stem: _runfile(f) for f in args.fixtures}
    _Files.host = _runfile(args.host)
    _Files.scripts = {
        Path(f).name.removesuffix(".stk.star"): _runfile(f) for f in args.scripts
    }
    _Files.expansion_descriptors = _runfile(args.expansion_descriptors)
    _Files.expanded_fixtures = {
        Path(f).stem: _runfile(f) for f in args.expanded_fixtures
    }
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
