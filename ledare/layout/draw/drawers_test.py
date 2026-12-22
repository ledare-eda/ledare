# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The drawers in a test's process (`child_cells.Drawer`), a stick
diagram's (`DiagramLayout`) and a procedural layout's (`ScriptLayout`),
drawing by the drawing program as the build's actions draw (7c-1, 7c-2a
of proposals/done/layout_in_rust.md): what each does around the program, the
steps that it runs in the process and their refusals, and what it reads
back of the program's drawing (`DrawnLayout`), the program's refusals in
their words among it; and its steps run with a test's edits of the
program's data between them (drawers/diagram_edits.py,
drawers/script_edits.py). Moved from stick/'s diagram_test and procedural/'s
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
import dataclasses
import re
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import block as block_lib
from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, connectivity
from ledare.layout.cell import Cell, Instance, Shape, from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw import placed_pb2
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import (
    diagram_drawer,
    diagram_edits,
    rows_parity,
    script_drawer,
    script_edits,
)
from ledare.layout.drawers.diagram_edits import TestEdits
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect, Transform, regions
from ledare.layout.layout_test_pb2 import Pinned, Stated, TwicePinned
from ledare.layout.procedural import script_fixtures as scripts
from ledare.layout.procedural import script_layout
from ledare.layout.routing.derived_gaps import placed
from ledare.layout.routing.lowering.rows import Rows as LoweredRows
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations, StatedGap
from ledare.layout.rows.placed_pb2 import Rows as PlacedRows
from ledare.layout.statements import SingleCuts as StatedSingleCuts
from ledare.layout.statements import single_cuts
from ledare.layout.stick import diagram
from ledare.layout.stick import drawer_fixtures as diagrams
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import EdgePin, NoParameters, SingleCuts
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import Block, Generator, Netlist, ground, inp, out
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters
from ledare.units import nm, um

_DRAWN_BLOCK = block_lib.load("//ledare/tests/stick_block_test:drawn")
drawn = _DRAWN_BLOCK.generator
# Its generator file, as a reference names it.
_DRAWN_GENERATOR = _DRAWN_BLOCK.generator_file()

_BLOCK = diagrams.BLOCK
_DRAWN = diagrams.DRAWN
_PIN_NM = diagrams.PIN_NM

# The drawn block's parameters on each PDK: sky130A's least finger is wider
# than half of gf180mcuD's transistor, and its channel sky130A's least
# length, 0.15 um, as draw_test gives it.
_SIZED = {"gf180mcuD": _DRAWN, "sky130A": DrawnParameters(w=nm(1680), l=nm(150))}


def _rows_of(drawn: diagram_drawer.DrawnLayout) -> LoweredRows:
    """The rows that the drawing program drew `drawn` on, in the lowering's
    own types (`DrawnLayout.rows`), of a layout that places rows."""
    rows = drawn.rows
    assert rows is not None, "a layout that places rows"
    return rows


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
    # The rows' fixtures (rows/testdata/): their circuit, and the cells of
    # its comparator and its arrays.
    rows_circuit: Path
    latch: Path
    half: Path
    # The build's rows step, place_rows, which the drawer's is held to.
    place_rows: Path


def _diagram(
    name: str, schematic: Generator[Any] = drawn, pdks: tuple[str, ...] = ("gf180mcuD",)
) -> diagram_drawer.DiagramLayout:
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
    return diagram_drawer.DiagramLayout(
        schematic,
        diagram.Diagram(_Files.fixtures[name], descriptors, pdks, _BLOCK),
        _Files.programs,
    )


def _script(
    name: str, schematic: Generator[Any] = scripts.stated
) -> script_drawer.ScriptLayout:
    """The script drawing/`name`.stk.star as the block's procedural layout,
    laying out `schematic`, its parameters read by layout_test.proto's
    descriptors, drawn by the program."""
    return script_drawer.ScriptLayout(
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
    return pdk_testing.load("gf180mcuD")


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
            'diagnostic.stk:25:55: `d_col` is on "d", where a wire on "g" lists '
            "only columns of its own net (in drawn on gf180mcuD)\n"
            '                t_g := track(wire("g", gate(m1, "g"), d_col, g_col)),\n'
            "                                                      ^^^^^",
        )

    def test_a_rail_on_no_net_of_the_schematic_is_refused_by_the_front_end(
        self,
    ) -> None:
        """A tap row's net is one of the schematic's (decisions/rows.md, "A
        tap row's net is one of the schematic's, ..."): Stick's front end
        refuses a diagram's rail on a net that the schematic doesn't name at
        the rail's net, as it refuses every net that a diagram names, on
        both PDKs alike, before the rows, which would refuse it too, are
        placed, in the words in which the rows and the drawing refuse such
        a net, "<module> has no net '<net>'" (decisions/routing.md, "A net
        that the schematic hasn't is refused in one wording, ..."); as
        written, the diagram draws its tap on s on both."""
        both = ("gf180mcuD", "sky130A")
        text = _Files.fixtures["transistor"].read_text()
        rail = 'ground := rail("s", contacts(m1, "s"), s_col),'
        self.assertEqual(text.count(rail), 1)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "transistor.stk"
            path.write_text(text.replace(rail, rail.replace('rail("s"', 'rail("sx"')))
            edited = diagram_drawer.DiagramLayout(
                drawn,
                diagram.Diagram(path, _Files.parameters, both, _BLOCK),
                _Files.programs,
            )
            for name in both:
                with self.subTest(pdk=name):
                    pdk = pdk_testing.load(name)
                    with self.assertRaises(diagram.DiagramError) as raised:
                        edited.drawn(_SIZED[name], pdk)
                    self.assertEqual(raised.exception.stage, "declarations")
                    self.assertRegex(
                        str(raised.exception),
                        rf"transistor\.stk:22:32: drawn_[0-9a-f]+ has no net 'sx' "
                        rf"\(in drawn on {name}\)",
                    )
                    plain = _diagram("transistor", pdks=both).drawn(_SIZED[name], pdk)
                    self.assertEqual(
                        {s.net for s in plain.cell.shapes if s.layer == "tap"}, {"s"}
                    )

    def test_an_expansion_refusal_is_reported_at_its_place(self) -> None:
        with self.assertRaises(diagram.DiagramError) as raised:
            _diagram("refusal").draw(_DRAWN, _gf180())
        self.assertEqual(raised.exception.stage, "expansion")
        self.assertEqual(
            str(raised.exception),
            "//ledare/tests/stick_block_test:drawn: Stick's expansion refuses its "
            "diagram on the rows placed:\n"
            'refusal.stk:23:40: `m1`\'s contacts of "d" escape on m1 to a via up '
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
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _diagram("conflict").draw(_DRAWN, _gf180())
        said = str(raised.exception)
        for named in (
            "row.m1 (conflict.stk:24:17)",
            "t_d.d/m1.d.sd.1-d_col (conflict.stk:23:30)",
            "t_d.d/m1.d.sd.1.via (conflict.stk:23:40)",
            # The tap's rail, which only the order completion names, at its
            # band's definition, as the provenance traces every rows' object.
            "native.ground.rail (conflict.stk:22:17)",
        ):
            self.assertIn(named, said)
        self.assertIn(
            "Where the diagram writes them:\n"
            "conflict.stk:24:17: row.m1: the bound of `m1`, as the rows place it\n"
            '                m1 := row("M1", sd = "up"),\n'
            "                ^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
            "conflict.stk:23:30: t_d.d/m1.d.sd.1-d_col: a piece of the wire of "
            '"d" on `t_d`\n'
            '                t_d := track(wire("d", contacts(m1, "d"), d_col)),\n'
            "                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
            "conflict.stk:23:40: t_d.d/m1.d.sd.1.via: the via of the wire of "
            '"d" on `t_d` over one of `m1`\'s contacts of "d"\n'
            '                t_d := track(wire("d", contacts(m1, "d"), d_col)),\n'
            "                                       ^^^^^^^^^^^^^^^^^\n",
            said,
        )
        self.assertIn(
            "conflict.stk:22:17: native.ground.rail: the rail of `ground`, as the rows "
            "place it\n"
            '                ground := rail("s", contacts(m1, "s"), s_col),\n',
            said,
        )
        # An `on m1` order against the rail separates only m1, at m1's relaxed
        # space, without dragging the via's m2 end-pad room into the conflict.
        self.assertIn(
            "on m1, 0.255 um apart on m1 by Ledare's relaxed space, which "
            "least_spaces(...) would let stand at the least",
            said,
        )
        self.assertNotIn("no_end_pads", said)
        # The order has no place, which its rows name as their source: the
        # diagram labels it by its text, which their reasons quote.
        self.assertIn("above(t_d, m1): t_d.d/m1.d.sd.1-d_col", said)
        self.assertNotIn(": the order of ", said)
        # The room that it needs, said by the diagram's statement that pins
        # the gap, at its line, the least that would hold and where it
        # stands placed, in place of rows' gaps.
        self.assertIn(
            "More room between the rows would let them all hold, at the least these, "
            "which the diagram pins nearer: raise each, or remove it to let the "
            "lowering derive the gap:\n"
            "conflict.stk:30:9: exact_gap(ground, m1, 0): 460 nm at the least "
            "(placed 160)\n"
            "        exact_gap(ground, m1, 0),\n"
            "        ^^^^^^^^^^^^^^^^^^^^^^^^\n",
            said + "\n",
        )
        self.assertNotIn("rows' gaps=", said)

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
            layout = diagram_drawer.DiagramLayout(
                drawn,
                diagram.Diagram(path, _Files.parameters, ("gf180mcuD",), _BLOCK),
                _Files.programs,
            )
            with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                layout.draw(_DRAWN, _gf180())
        self.assertIn(
            f"wrapped.stk:30:9: exact_gap(ground, m1, {length}): 460 nm "
            "at the least (placed 160)\n"
            "        exact_gap(\n"
            "        ^^^^^^^^^^\n",
            str(raised.exception) + "\n",
        )

    def test_parameters_that_state_single_cuts_are_refused(self) -> None:
        """A diagram states its single cuts, and its exceptions file their
        reasons, so parameters that state them too are refused, before the
        rows are placed, a LayoutError of the refusal's kind, not the rows'
        own DiagramError, whatever its words; parameters that state none
        draw."""
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        with self.assertRaisesRegex(
            LayoutError,
            r"//ledare/tests/stick_block_test:drawn: its parameters state single cuts "
            r"\(`single_cuts`\), but it draws from its stick diagram, which "
            r"states them itself",
        ) as refused:
            _diagram("transistor", diagrams.stated).draw(given, _gf180())
        self.assertIs(type(refused.exception), LayoutError)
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
        """A one-frame diagram with a `mirror_y` without `within`
        (fixtures/mirrored.stk) sets `top_to_bottom` on its cell, asking for
        fill mirrored across the middle row; the same diagram whose `mirror_y`
        is within its rows alone (fixtures/mirrored_within.stk), and one
        without a `mirror_y`, don't.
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

    def test_mirrored_rows_heads_keep_their_cuts_alike_whatever_routes_them(
        self,
    ) -> None:
        """`mirrored`'s rows with the upper gate join stating `head_cuts` and
        the lower gate wire run from a column of its own on the left, so that
        the two rows' gate wires leave unlike, and are no images, while the
        rows' own gate straps, which `mirror_y` pairs, stand at each other's
        mirror places: the expansion records the two heads as paired from the
        rows' sets, whatever their joins, and the drawing step refuses them,
        the whole frame mirrored (fixtures/mirrored_head_routes.stk) or its
        rows alone (fixtures/mirrored_head_routes_within.stk); and where the
        drains' and sources' routes, unlike too, leave the whole frame's
        `mirror_y` no node of the routing to pair, so that it makes no
        correspondence, asking for mirrored fill alone
        (fixtures/mirrored_head_pairs_only.stk): its heads are still
        recorded and compared."""
        for name in (
            "mirrored_head_routes",
            "mirrored_head_routes_within",
            "mirrored_head_pairs_only",
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    LayoutError,
                    r"`mirror_y\(.*\)` pairs the heads "
                    r"`(upper\.g\.gate\.0` and `lower\.g\.gate\.0|"
                    r"lower\.g\.gate\.0` and `upper\.g\.gate\.0)` as mirror images: "
                    r"`upper\.g\.gate\.0` keeps "
                    r"one cut, as .* names it, and `lower\.g\.gate\.0` two",
                ),
            ):
                _diagram(name, diagrams.mirrored).draw(Stated(), _gf180())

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

        def at(name: str, depth: int) -> diagram_drawer.DiagramLayout:
            layout = _diagram(name)
            reference = (
                f"stick:generator={_DRAWN_GENERATOR};"
                f"block={_BLOCK};diagram={layout.diagram.path};"
                f"descriptors={layout.diagram.descriptors};pdks=gf180mcuD;"
                f"declarations={layout.programs.declarations};"
                f"expand={layout.programs.expand};"
                f"pdk_descriptors={layout.programs.pdk_descriptors};"
                f"draw={layout.programs.draw};"
                f"subcell_depth={depth}"
            )
            return diagram_drawer.DiagramLayout.of(reference)

        self.assertEqual(at("nested", 2).subcell_depth, 2)
        with self.assertRaises(diagram.DiagramError) as caught:
            at("nested", 1).draw(_DRAWN, _gf180())
        self.assertEqual(caught.exception.stage, "declarations")
        self.assertIn(
            "nested.stk:27:32: `single()` is called from the subcell `held`, at "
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
            found = diagram_drawer.drawn_by_program(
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
        `single`, the block's of one finger (`p().fingers` unset), with `held` drawing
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
            found = diagram_drawer.drawn_by_program(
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
                diagram_drawer.drawn_by_program(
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


def _script_on_both(name: str, schematic: Generator[Any]) -> script_drawer.ScriptLayout:
    """The script drawing/`name`.stk.star, as `_script`, on both PDKs."""
    return script_drawer.ScriptLayout(
        schematic,
        diagram.Diagram(
            _Files.scripts[name],
            _Files.stated,
            ("gf180mcuD", "sky130A"),
            scripts.BLOCK,
            script=True,
        ),
        _Files.host,
        draw_program=_Files.programs.draw,
    )


def _edited_script(
    name: str, schematic: Generator[Any], *edits: tuple[str, str]
) -> script_drawer.ScriptLayout:
    """The script drawing/`name`.stk.star with each of `edits`, an old text
    that it holds once and its new, written apart, on both PDKs."""
    text = _Files.scripts[name].read_text()
    for old, new in edits:
        assert text.count(old) == 1, (name, old)
        text = text.replace(old, new)
    path = Path(tempfile.mkdtemp()) / f"{name}.stk.star"
    path.write_text(text)
    return script_drawer.ScriptLayout(
        schematic,
        diagram.Diagram(
            path, _Files.stated, ("gf180mcuD", "sky130A"), scripts.BLOCK, script=True
        ),
        _Files.host,
        draw_program=_Files.programs.draw,
    )


def _union_area(rects: Sequence[Rect]) -> int:
    """The area of the union of `rects`, each point once: the cells of the
    grid of their edges that one of them covers, summed."""
    xs = sorted({x for r in rects for x in (r.x0, r.x1)})
    ys = sorted({y for r in rects for y in (r.y0, r.y1)})
    return sum(
        (x1 - x0) * (y1 - y0)
        for x0, x1 in zip(xs, xs[1:])
        for y0, y1 in zip(ys, ys[1:])
        if any(r.x0 <= x0 and x1 <= r.x1 and r.y0 <= y0 and y1 <= r.y1 for r in rects)
    )


# The area of the m1 pad of one contact of the cut fixtures' fingers, as the
# rows draw it where nothing grows it, in nm^2.
_BARE_PAD = {"gf180mcuD": 88_400, "sky130A": 75_400}


class UncontactedScriptTest(unittest.TestCase):
    """A script's series pair, M1 and M2 sharing d, which nothing else
    joins (script_fixtures.py's `untaken`), on both PDKs: d's region drawn
    without a contact, recorded with the row's plan; a `contacts` on d
    refused in the script's words; and with `.` between the two
    (untaken.stk.star), d's contact kept and the mark recorded."""

    def test_a_series_node_without_a_contact_and_a_join_on_it(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                drawn = _script_on_both("uncontacted", scripts.untaken).drawn(
                    Stated(), pdk
                )
                ((row, marks),) = [
                    (tuple(r.uncontacted), tuple(r.marks))
                    for r in drawn.cell.transistor_rows
                ]
                self.assertEqual((row, marks), ((0,), ()))
                self.assertEqual(
                    [
                        s
                        for s in drawn.cell.shapes
                        if s.net == "d" and s.layer != "diff"
                    ],
                    [],
                )
                with self.assertRaises(script_layout.ScriptError) as raised:
                    _script_on_both("uncontacted_joined", scripts.untaken).drawn(
                        Stated(), pdk
                    )
                self.assertIn(
                    'the contacts of `m1` on "d" are none: d is drawn without a contact, '
                    "between M1 and M2 in the row `m1`, as nothing but those two "
                    "transistors joins it, so this join finds no contact of it: drop "
                    'this join, or write "." between M1 and M2 in the row\'s string to '
                    "keep its contact",
                    str(raised.exception),
                )
                kept = _script_on_both("untaken", scripts.untaken).drawn(Stated(), pdk)
                ((row, marks),) = [
                    (tuple(r.uncontacted), tuple(r.marks))
                    for r in kept.cell.transistor_rows
                ]
                self.assertEqual((row, marks), ((), (".",)))

    def test_a_bare_regions_contact_named_by_its_placed_name_is_refused(self) -> None:
        # A script names d's contact by its placed name, `m1.d.sd.2`, as a
        # terminal's source and as a support's pin. The rows draw d's region
        # without a contact, so they place no such pin, and each lookup
        # refuses in the region's words; with `.` between the two, the
        # terminal draws its route and the support stands.
        mark = ('"M1 M2"', '"M1 . M2"')
        anchor = '    [g] = gate("m1", "g")\n'
        terminal = (
            anchor,
            '    d = terminal("d_named", source = "m1.d.sd.2")\n'
            '    reach_d = access("d_reach", d, layer = "m4", side = "up")\n'
            '    d_end = boundary("d_end", layer = "m4", side = "top")\n'
            '    segment("d_wire", reach_d.landing, d_end, layer = "m4", direction = "up")\n'
            + anchor,
        )
        support = (anchor, '    support("m1.d.sd.2")\n' + anchor)
        region = (
            "d is drawn without a contact, between M1 and M2 in the row `m1`, as "
            "nothing but those two transistors joins it, so this {by} finds no contact "
            'of it: drop this {by}, or write "." between M1 and M2 in the row\'s string '
            "to keep its contact"
        )
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            for edit, key, by in (
                (terminal, "source", "terminal"),
                (support, "pin", "support"),
            ):
                with self.subTest(pdk=name, by=by):
                    with self.assertRaises(script_layout.ScriptError) as raised:
                        _edited_script("uncontacted", scripts.untaken, edit).drawn(
                            Stated(), pdk
                        )
                    self.assertIn(
                        f'`{key}` is "m1.d.sd.2", which is no pin of the placed rows: '
                        + region.format(by=by),
                        str(raised.exception),
                    )
                    marked = _edited_script("uncontacted", scripts.untaken, edit, mark)
                    drawn = marked.drawn(Stated(), pdk)
                    self.assertEqual(
                        [tuple(r.uncontacted) for r in drawn.cell.transistor_rows], [()]
                    )


class TapNetScriptTest(unittest.TestCase):
    """A tap row's net is one of the schematic's (decisions/rows.md, "A tap
    row's net is one of the schematic's, ..."), on both PDKs: a script's
    rail, its ring's and its second ring's on a net that the schematic
    doesn't name are refused as the rows are placed, at the rail's word, in
    the drawing's words for a shape on such a net, "<module> has no net
    '<net>'", and a subcell's rail too, of its block's module; on the
    schematic's nets, each draws. A diagram's rail on such a net its front
    end refuses first, in these words too (DiagramDrawerTest)."""

    # The rows' words of a tap row on `net`, which the module named by the
    # schematic's function and a hash hasn't.
    _REFUSED = (
        "{tap}: {schematic}_[0-9a-f]+ has no net '{net}'; a tap row is on one of "
        "the schematic's nets: name it as the schematic does"
    )

    def _refused(self, layout: script_drawer.ScriptLayout, pdk: Pdk) -> str:
        with self.assertRaises(script_layout.ScriptError) as raised:
            layout.drawn(Stated(), pdk)
        return str(raised.exception)

    def _taps(self, drawn: Any) -> set[str]:
        return {s.net for s in drawn.cell.shapes if s.layer == "tap"}

    def test_a_rail_on_no_net_of_the_schematic_is_refused(self) -> None:
        typo = ('rail("ground", "s")', 'rail("ground", "sx")')
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                words = self._refused(
                    _edited_script("uncontacted", scripts.untaken, typo), pdk
                )
                self.assertRegex(
                    words,
                    r"uncontacted\.stk\.star:15: "
                    + self._REFUSED.format(
                        tap=re.escape('tap("sx", name="ground")'),
                        schematic="untaken",
                        net="sx",
                    ),
                )
                self.assertNotIn("bulk of no transistor", words)
                drawn = _script_on_both("uncontacted", scripts.untaken).drawn(
                    Stated(), pdk
                )
                self.assertEqual(self._taps(drawn), {"s"})

    def test_a_ring_and_a_second_ring_on_no_net_of_the_schematic_are_refused(
        self,
    ) -> None:
        # MP in a ring of vdd and a second ring of the substrate's taps on
        # s; each ring's two rails written on another net.
        for ring, net, edits, lines in (
            (
                "the second ring",
                "sx",
                (
                    ('rail("outer", "s")', 'rail("outer", "sx")'),
                    ('rail("outer_bottom", "s",', 'rail("outer_bottom", "sx",'),
                    (
                        '            port("s", terminal("s_rail", source = "outer.rail")),\n',
                        "",
                    ),
                ),
                (
                    (16, 'tap("sx", name="outer", ring="outer", around="top")'),
                    (20, 'tap("sx", name="outer_bottom", ring="outer", around="top")'),
                ),
            ),
            (
                "the ring",
                "vddx",
                (
                    ('rail("top", "vdd")', 'rail("top", "vddx")'),
                    ('rail("bottom", "vdd",', 'rail("bottom", "vddx",'),
                ),
                (
                    (17, 'tap("vddx", name="top", ring="top")'),
                    (19, 'tap("vddx", name="bottom", ring="top")'),
                ),
            ),
        ):
            for name in ("gf180mcuD", "sky130A"):
                with self.subTest(ring=ring, pdk=name):
                    pdk = pdk_testing.load(name)
                    words = self._refused(
                        _edited_script("ringed", scripts.ringed, *edits), pdk
                    )
                    for line, tap in lines:
                        self.assertRegex(
                            words,
                            rf"ringed\.stk\.star:{line}: "
                            + self._REFUSED.format(
                                tap=re.escape(tap), schematic="ringed", net=net
                            ),
                        )
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                drawn = _script_on_both("ringed", scripts.ringed).drawn(
                    Stated(), pdk_testing.load(name)
                )
                self.assertEqual(self._taps(drawn), {"s", "vdd"})

    def test_the_reviews_second_rings_are_refused_alike_on_both_pdks(self) -> None:
        # The review's rings: in two frames beside the pair's, MP and MQ
        # each in a ring of vdd and a second ring of "d is in other", which
        # the schematic doesn't name. Placed, as they were, gf180mcuD's
        # `finish` refused a G13 pad on it, sky130A's an open of it and a
        # short through the substrate; the rows now refuse them on both, at
        # the first frame that holds them.
        frames = (
            '    place_rows([\n        rail("ground", "s"),\n        row("m1", "M1 M2", sd = "up"),\n    ])\n',
            "    place_rows([\n"
            '        frame("left", [rail("ground", "s"), row("m1", "M1 M2", sd = "up")]),\n'
            + "".join(
                f'        frame("{side}", [\n'
                f'            rail("otop{k}", "d is in other"),\n'
                f'            rail("rtop{k}", "vdd"),\n'
                f'            row("p{k}", "{device}", sd = "up"),\n'
                f'            rail("rbot{k}", "vdd", ring = "rtop{k}"),\n'
                f'            rail("obot{k}", "d is in other", ring = "otop{k}"),\n'
                "        ]),\n"
                for side, k, device in (("middle", 1, "MP"), ("right", 2, "MQ"))
            )
            + '    ], align = "top")\n',
        )
        vdd = (
            '            port("s", rail_pin),\n',
            '            port("s", rail_pin),\n'
            '            port("vdd", terminal("vdd_rail", source = "rtop1.rail")),\n',
        )
        layout = _edited_script("uncontacted", scripts.untaken_beside, frames, vdd)
        found = {}
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                words = self._refused(layout, pdk_testing.load(name))
                for k, tap in ((17, "otop1"), (21, "obot1")):
                    self.assertRegex(
                        words,
                        rf"uncontacted\.stk\.star:{k}: "
                        + self._REFUSED.format(
                            tap=re.escape(
                                f'tap("d is in other", name="{tap}", ring="otop1", '
                                'around="rtop1")'
                            ),
                            schematic="untaken_beside",
                            net="d is in other",
                        ),
                    )
                self.assertIn("Rows of frame('middle', ...):", words)
                self.assertNotIn("otop2", words)
                found[name] = re.sub(
                    r"untaken_beside_[0-9a-f]+", "untaken_beside", words
                )
        self.assertEqual(found.get("gf180mcuD"), found.get("sky130A"))

    def test_a_subcells_rail_on_no_net_of_its_blocks_schematic_is_refused(
        self,
    ) -> None:
        # `half`'s rail, of the subcell that cut_untaken.stk.star places,
        # on a net that the block's module hasn't: refused in the subcell's
        # run, of the block's module, as the subcell's rows read it.
        typo = ('rail("ground", "s")', 'rail("ground", "sx")')
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                words = self._refused(
                    _edited_script("cut_untaken", scripts.cut_untaken, typo), pdk
                )
                self.assertRegex(
                    words,
                    r"cut_untaken\.stk\.star:17: "
                    + self._REFUSED.format(
                        tap=re.escape('tap("sx", name="ground")'),
                        schematic="cut_untaken",
                        net="sx",
                    ),
                )
                drawn = _script_on_both("cut_untaken", scripts.cut_untaken).drawn(
                    Stated(), pdk
                )
                taps = {
                    s.net
                    for c in drawn.library.cells
                    for s in c.geometry.shapes
                    if s.layer == "tap"
                }
                self.assertEqual(taps, {"s"})


class ShieldNetScriptTest(unittest.TestCase):
    """A script's shield and the net that it shields are the schematic's
    (decisions/routing.md, "A net that the schematic hasn't is refused in
    one wording, ..."), on both PDKs: a shield of a net that the schematic
    doesn't name, or by one, is refused at its call, in the words of every
    step that finds such a net, as Stick's front end refuses a diagram's;
    a shield of d, a net of the schematic's that no column of m3 or above
    carries, passes the call and is refused by the drawing, which finds no
    column of it, as before."""

    # The script's last statement before `return interface(...)`.
    _LAST = '    segment("s_strap", s, rail_pin, layer = "m1", direction = "up")\n'

    def _shielded(self, shield: str) -> script_drawer.ScriptLayout:
        return _edited_script(
            "uncontacted", scripts.untaken, (self._LAST, f"{self._LAST}    {shield}\n")
        )

    def test_a_shield_of_or_by_no_net_of_the_schematic_is_refused_at_its_call(
        self,
    ) -> None:
        for shield, net in (
            ('shield("review_missing_net", by = "s")', "review_missing_net"),
            ('shield("d", by = "sx")', "sx"),
        ):
            for name in ("gf180mcuD", "sky130A"):
                with self.subTest(shield=shield, pdk=name):
                    with self.assertRaises(script_layout.ScriptError) as raised:
                        self._shielded(shield).drawn(Stated(), pdk_testing.load(name))
                    written = re.escape(shield.replace(" = ", "="))
                    self.assertRegex(
                        str(raised.exception),
                        rf"uncontacted\.stk\.star:31:5: untaken_[0-9a-f]+: {written}: "
                        rf"untaken_[0-9a-f]+ has no net '{net}'",
                    )
                    self.assertNotIn("has no column", str(raised.exception))
                    self.assertNotIn("supply or ground", str(raised.exception))

    def test_a_shield_of_a_net_without_a_column_is_refused_by_the_drawing(
        self,
    ) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                    self._shielded('shield("d", by = "s")').drawn(
                        Stated(), pdk_testing.load(name)
                    )
                self.assertIn(
                    'shield("d", by="s"): d has no column, a vertical strip of its '
                    "metal on m3 or ",
                    str(raised.exception),
                )
                self.assertNotIn("has no net", str(raised.exception))


class UntakenScriptTest(unittest.TestCase):
    """A script's contacts that no routing takes: their pads drawn at the
    least area of m1 within their regions, whose placement, the drawing's
    last where the lowering moves no row, the drawer places again by its
    request (`--placed-again`); a contact that an export names alone, which
    draws no metal, as untaken; and the refusal where a region holds no
    such pad, in a script's words."""

    def _d_metal(self, drawn: Any) -> int:
        return sum(
            s.rect.area for s in drawn.cell.shapes if s.layer == "m1" and s.net == "d"
        )

    def test_a_series_pairs_shared_drain_holds_its_area_on_both_pdks(self) -> None:
        layout = _script_on_both("untaken", scripts.untaken)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                drawn = layout.drawn(Stated(), pdk)
                self.assertGreaterEqual(self._d_metal(drawn), Tech(pdk).area("m1"))

    def test_a_drain_that_an_export_names_alone_holds_its_area(self) -> None:
        layout = _script_on_both("exported", scripts.exported)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                drawn = layout.drawn(Stated(), pdk)
                self.assertGreaterEqual(self._d_metal(drawn), Tech(pdk).area("m1"))

    def test_a_subcells_contact_on_a_net_that_crosses_its_cut_grows_in_the_subcell(
        self,
    ) -> None:
        # e crosses the subcell's cut, exported at its contact alone: the
        # subcell's own drawing grows its pad, which the block passes through
        # as its pin, so that the block holds e's pad at its area.
        layout = _script_on_both("cut_untaken", scripts.cut_untaken)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                drawn = layout.drawn(Stated(), pdk)
                metal = [
                    s.rect
                    for s in drawn.cell.shapes
                    if s.layer == "m1" and s.net == "e"
                ]
                # The grown pad, among the finishing's pieces within it.
                self.assertGreaterEqual(
                    max(r.area for r in metal), Tech(pdk).area("m1"), metal
                )

    def test_a_cell_lands_no_via_on_a_subcells_pad_of_one_contact(self) -> None:
        # The block lands on m4 on e's pin, the subcell's contact's window,
        # 0.34 um tall on gf180mcuD and 0.305 um on sky130A as the pad grew,
        # shorter than the m1 that a via lands on it, 0.38 and 0.32 um: the
        # lowering refuses it.
        layout = _script_on_both("cut_landed", scripts.cut_untaken)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                    layout.drawn(Stated(), pdk_testing.load(name))
                self.assertIn("core.half.e", str(raised.exception))
                self.assertIn("is taller than the window", str(raised.exception))

    def test_a_cell_runs_m1_from_a_subcells_grown_pad(self) -> None:
        # The block runs e on m1 from the subcell's pin, the pad that the
        # subcell grew, to its right edge: one piece of m1, which the
        # block's `finish` measures and passes.
        layout = _script_on_both("cut_exported_m1", scripts.cut_untaken)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                drawn = layout.drawn(Stated(), pdk)
                least = Tech(pdk).area("m1")
                metal = [
                    s.rect
                    for s in drawn.cell.shapes
                    if s.layer == "m1" and s.net == "e"
                ]
                self.assertGreaterEqual(_union_area(metal), least, metal)
                # The subcell grew the pad before the block ran on from it:
                # none of e's m1 is a pad of one contact's metal, as drawn
                # without the growth.
                self.assertNotIn(_BARE_PAD[name], [r.area for r in metal], metal)

    def test_a_cell_lands_no_via_on_a_subcells_other_pad_of_a_taken_net(
        self,
    ) -> None:
        # The subcell takes one of d's contacts and exports the other at its
        # contact alone: d is taken in the row, so the other pad keeps its one
        # contact's metal, and the block, which would join it on m4, lands no
        # via on its window: refused.
        layout = _script_on_both("cut_shared", scripts.cut_shared)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                    layout.drawn(Stated(), pdk_testing.load(name))
                self.assertIn("core.half.d", str(raised.exception))
                self.assertIn("is taller than the window", str(raised.exception))

    def test_a_cell_runs_m1_from_a_subcells_other_pad_of_a_taken_net(
        self,
    ) -> None:
        # The same pad, of one contact's metal, which the block runs on m1
        # to a via up to m3 and on to the other drain's column: the block's
        # m1 and the pad are one piece, which holds m1's least area, and the
        # block's `finish` passes it.
        layout = _script_on_both("cut_shared_m1", scripts.cut_shared)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                drawn = layout.drawn(Stated(), pdk)
                least = Tech(pdk).area("m1")
                metal = [
                    s.rect
                    for s in drawn.cell.shapes
                    if s.layer == "m1" and s.net == "d"
                ]
                self.assertTrue(metal)
                for piece in regions(metal):
                    rects = [metal[k] for k in piece]
                    self.assertGreaterEqual(_union_area(rects), least, rects)
                # The subcell grew neither of d's pads, as its routing takes
                # one of them: both are of one contact's metal, under the
                # least, which only the block's run brings the other to.
                self.assertLess(_BARE_PAD[name], least)
                self.assertEqual(
                    [r.area for r in metal].count(_BARE_PAD[name]), 2, metal
                )

    # What two straight runs from `half`'s two pins lack, on each PDK, in the
    # words of the conflict's note.
    _NEAR = {
        "gf180mcuD": ("1.66", "1.91"),
        "sky130A": ("1.13", "1.3"),
    }

    def _assert_near(self, pdk: str, said: str, step: str) -> None:
        """`said` notes once that `half` puts d's and e's pins too near, its
        remedies ending with `step`, before the places."""
        apart, needs = self._NEAR[pdk]
        note = (
            f"The placed cell `half` lets its pins `d` and `e` stand at most {apart} um "
            f"apart across, and a straight run on m4 at each, with its landing, needs "
            f"{needs} um. Moving the pins in the cell, or reordering the tracks that the runs go to, may be the "
            f"better fix. Else {step}, which helps where that pin's own landing clears the "
            "other run.\nWhere the "
        )
        self.assertEqual(said.count(note), 1, said)

    def test_a_script_steps_a_run_aside_from_a_pin_too_near_another(self) -> None:
        # The guide's example ("Stepping a run aside"): as written it draws, and
        # with a straight run at each pin the refusal says what they lack.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                _script_on_both("pins_near_stepped", scripts.cut_untaken).drawn(
                    Stated(), pdk
                )
                straight = _edited_script(
                    "pins_near_stepped",
                    scripts.cut_untaken,
                    ('    d_foot = junction("d_foot", layer = "m4")\n', ""),
                    (
                        '    segment("d_step", d_land, d_foot, layer = "m4", '
                        'direction = "left")\n',
                        "",
                    ),
                    ('"d_run", d_foot,', '"d_run", d_land,'),
                )
                with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                    straight.drawn(Stated(), pdk)
                self._assert_near(
                    name,
                    str(raised.exception),
                    "take one run a short way across on m4 from its pin before it runs up "
                    'or down (procedural_layouts.md, "Stepping a run aside")',
                )

    def test_two_straight_runs_too_near_by_an_end_pads_room_name_its_release(
        self,
    ) -> None:
        # e's pin stepped nearer d's in the child, and the runs of m4's own width:
        # the room of a landing's end pad sets what they need, which the note
        # says, and with both rooms released the straight runs draw.
        near = (
            ('    d_foot = junction("d_foot", layer = "m4")\n', ""),
            (
                '    segment("d_step", d_land, d_foot, layer = "m4", '
                'direction = "left")\n',
                "",
            ),
            ('"d_run", d_foot,', '"d_run", d_land,'),
            ('width = 1600 if pdk() == "gf180mcuD" else 1000', "width = 0"),
            ("min_width = 500", "min_width = 300"),
            (
                '            reach.landing,\n            boundary(net + "_top"',
                '            foot,\n            boundary(net + "_top"',
            ),
            (
                '        reach = access(net + "_reach", drain, layer = "m3", side = "up")\n',
                '        reach = access(net + "_reach", drain, layer = "m3", side = "up")\n'
                "        foot = reach.landing\n"
                '        if net == "e":\n'
                '            foot = junction("e_foot", layer = "m3")\n'
                '            segment("e_in", reach.landing, foot, layer = "m3", '
                'direction = "left")\n'
                "        feet.append(foot)\n",
            ),
            (
                '    for net in ("d", "e"):\n',
                '    feet = []\n    for net in ("d", "e"):\n',
            ),
            (
                "        ports.append(port(net, column))\n    return",
                "        ports.append(port(net, column))\n"
                "    most_gap(feet[0], feet[1], 740)\n    return",
            ),
        )
        pdk = _gf180()
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _edited_script("pins_near_stepped", scripts.cut_untaken, *near).drawn(
                Stated(), pdk
            )
        said = str(raised.exception)
        self.assertIn("which no_end_pads(", said)
        self.assertIn(
            "with its landing and the room of an end pad, which the no_end_pads statement "
            "named above would release, needs 0.77 um.",
            said,
        )
        released = (
            "    left_of(d_run, e_run)\n",
            "    left_of(d_run, e_run)\n"
            '    no_end_pads(at = [d_land, e_land], layers = ["m4"], why = "room")\n',
        )
        _edited_script("pins_near_stepped", scripts.cut_untaken, *near, released).drawn(
            Stated(), pdk
        )

    def test_a_diagram_stands_a_column_beside_a_pin_too_near_another(self) -> None:
        # The same of a diagram ("Two pins too near for a column each"): the
        # column beside its pin draws, and one on each pin is refused.
        both = ("gf180mcuD", "sky130A")
        beside = _Files.fixtures["pins_near_beside"]
        text = beside.read_text()
        column = (
            '                d_col := column("d", layer = "m4", min_width = width, '
            'to = "top"),\n'
        )
        end = "                left_end(y),\n"
        for old, new in (
            (column + end, end + column),
            ('d_col, contacts(y, "d")', '[contacts(y, "d"), d_col]'),
        ):
            self.assertEqual(text.count(old), 1, old)
            text = text.replace(old, new)

        def layout(path: Path) -> diagram_drawer.DiagramLayout:
            return diagram_drawer.DiagramLayout(
                scripts.cut_untaken,
                diagram.Diagram(path, _Files.stated, both, scripts.BLOCK),
                _Files.programs,
            )

        with tempfile.TemporaryDirectory() as directory:
            on = Path(directory) / "pins_near_on.stk"
            on.write_text(text)
            for name in both:
                with self.subTest(pdk=name):
                    pdk = pdk_testing.load(name)
                    layout(beside).drawn(Stated(), pdk)
                    with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                        layout(on).drawn(Stated(), pdk)
                    self._assert_near(
                        name,
                        str(raised.exception),
                        "write one column beside its pin, not on it, so that its wire "
                        'steps across to it (stick_format.md, "Two pins too near for a '
                        'column each")',
                    )

    def test_a_scripts_refusal_says_how_a_script_takes_the_contact(self) -> None:
        # m1's least area raised past what d's region holds on gf180mcuD.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(_gf180().descriptor)
        for layer in descriptor.layout.layers:
            if layer.name == "m1":
                layer.min_area_nm2 = 200_000
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _script_on_both("untaken", scripts.untaken).drawn(Stated(), Pdk(descriptor))
        self.assertIn(
            'row("M1 . M2", sd="up", name="m1"): its contact on M2.d, which no wire, rail '
            "or strap takes, has m1 of 0.0884 um^2 over it, under m1's least area, 0.2 um^2",
            str(raised.exception),
        )
        self.assertIn(
            "or take it by routing of its own, a segment or an access from "
            '`contacts("m1", "M2.d")`',
            str(raised.exception),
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
        rail = _rows_of(layout).pins["ground.rail"].rect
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

    def test_a_head_that_the_parameters_name_keeps_one_cut(self) -> None:
        """A script's block names a head in its parameters' `single_cuts`
        `at` by its gate terminal's pin, as `place_rows`' pins name it,
        `m1.g.gate.0`: the rows draw it with one cut, where it holds two by
        default, one below the other, and the cell records its cut by that
        name, which the statement covers; the routing's vias of g keep their
        room for two."""
        named = Stated(
            single_cuts=[SingleCuts(nets=["g"], at=["m1.g.gate.0"], why="narrow")]
        )
        stated = _script("transistor").draw(named, _gf180()).cell
        plain = _script("transistor").draw(Stated(), _gf180()).cell

        def contacts(cell: Cell) -> int:
            return sum(1 for s in cell.shapes if s.layer == "contact" and s.net == "g")

        self.assertEqual((contacts(stated), contacts(plain)), (1, 2))
        self.assertEqual(
            [(n.via, n.cut.layer, n.head) for n in stated.named_cuts if n.head],
            [("m1.g.gate.0", "contact", True)],
        )
        self.assertEqual(
            [(list(s.nets), list(s.at)) for s in stated.single_cuts],
            [(["g"], ["m1.g.gate.0"])],
        )

    def test_a_head_of_another_net_than_its_statements_is_refused(self) -> None:
        """A head named in the `at` of a statement of other nets, as a via
        of another net is refused by the lowering, is refused by the
        layout's finish."""
        named = Stated(
            single_cuts=[SingleCuts(nets=["d"], at=["m1.g.gate.0"], why="narrow")]
        )
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _script("transistor").draw(named, _gf180())
        self.assertIn(
            "m1.g.gate.0 is a head of g, not of the statement's nets",
            str(raised.exception),
        )

    def test_a_correspondence_pairs_no_heads_that_it_doesnt_pair(self) -> None:
        """The facing rows' gap pinned apart and a half turn about the two
        heads, free across, that pairs the shared via with itself alone: the
        heads stand where the rows put them, no images of each other, and
        the correspondence pairs neither, so the upper head named alone
        draws, one cut on it and two on the lower one. The escapes that meet
        the via from above and below, and the centre's terminals, pair no
        heads (draw/lowering.rs, `heads_paired`)."""
        layout = _edited_script(
            "facing",
            scripts.facing,
            (
                '        rail("ground", "vss"),\n    ])',
                '        rail("ground", "vss"),\n    ], gaps = [exact_gap("upper", "lower", 2400)])',
            ),
            (
                '        "axis",\n'
                "        [(shared.landing, shared.landing), (lift, lift)],\n"
                '        kind = "mirror_x",\n'
                "        about = (upper, upper),\n",
                '        "turn",\n'
                "        [(shared.landing, shared.landing)],\n"
                '        kind = "half_turn",\n'
                "        about = (upper, lower),\n"
                '        free = ["y"],\n',
            ),
        )
        named = Stated(
            single_cuts=[
                SingleCuts(
                    nets=["bias"], at=["upper.bias.gate.0"], why="the upper alone"
                )
            ]
        )
        drawn = layout.drawn(named, _gf180())
        self.assertEqual(len(drawn.expanded.graph.correspondences), 1)
        self.assertEqual(list(drawn.expanded.graph.head_pairs), [])
        self.assertEqual(
            sorted({n.via for n in drawn.cell.named_cuts if n.head}),
            ["upper.bias.gate.0"],
        )

    def test_an_unpaired_subcells_exported_head_is_named_by_its_path(
        self,
    ) -> None:
        """A head of a subcell on a net that the subcell exports (by terminal,
        by column, or via a helper across a nested subcell) is accepted when no
        pairing mirrors that pin with another subcell's, and draws with one
        contact where it draws two unnamed."""
        exported = _edited_script(
            "cut_exported_m1",
            scripts.cut_untaken,
            (
                '    for net in ("g", "h"):\n',
                '    [g] = gate("m", "g")\n'
                '    ports.append(port("g", g))\n'
                '    for net in ("h",):\n',
            ),
            (
                '    ports = [port(net, contacts("core", net)[0]) for net in ("d", "g", "h", "s")]\n',
                '    [g_pin] = contacts("core", "g")\n'
                "    ports = [\n"
                '        port("g", segment("g_run", g_pin, boundary("g_left", layer = "m1", side = "left"), layer = "m1", direction = "left")),\n'
                '    ] + [port(net, contacts("core", net)[0]) for net in ("d", "h", "s")]\n',
            ),
        )
        reached = _script_on_both("cut_exported_m1", scripts.cut_untaken)
        nested = script_drawer.ScriptLayout(
            scripts.two_gates,
            diagram.Diagram(
                _Files.scripts["cut_head_helper"],
                _Files.stated,
                ("gf180mcuD",),
                scripts.BLOCK,
                script=True,
            ),
            _Files.host,
            draw_program=_Files.programs.draw,
            subcell_depth=2,
        )
        cases = (
            (exported, "g", "half", "m.g.gate.0"),
            (reached, "h", "half", "m.h.gate.1"),
            (nested, "g1", "outer", "m.g1.gate.0"),
        )
        for layout, net, path, head in cases:
            with self.subTest(head=f"{path}/{head}"):
                plain = layout.drawn(Stated(), _gf180())
                named = Stated(
                    single_cuts=[
                        SingleCuts(nets=[net], at=[f"{path}/{head}"], why="narrow")
                    ]
                )
                one = layout.drawn(named, _gf180())
                plain_contacts = sum(
                    1
                    for s in plain.cell.shapes
                    if s.scope == path and s.layer == "contact" and s.net == net
                )
                one_contacts = sum(
                    1
                    for s in one.cell.shapes
                    if s.scope == path and s.layer == "contact" and s.net == net
                )
                self.assertEqual((plain_contacts, one_contacts), (2, 1))

    def test_paired_procedural_subcells_compare_head_via_and_whole_net_single_cuts(
        self,
    ) -> None:
        """Two distinct procedural subcells paired by `correspondence` or
        `image` (and nested subcells at depth 2) must keep their stated
        single-cut choices alike across all three statement kinds: whole-net,
        named routing via, and named gate head."""
        pdk = _gf180()
        paired = _script_on_both("cut_paired_heads", scripts.two_gates)
        left_sub = "half(M1,d1,g1,s)"
        right_sub = "half(M2,d2,g2,s)"

        # 1. Named gate head (`at`): one side refused with procedural syntax &
        #    advice; both sides accepted with 1 contact on each gate.
        one_head = Stated(
            single_cuts=[
                SingleCuts(
                    nets=["g1"],
                    at=[f"{left_sub}/m.g1.gate.0"],
                    why="narrow",
                )
            ]
        )
        with self.assertRaises(LayoutError) as raised:
            paired.drawn(one_head, pdk)
        said = str(raised.exception)
        self.assertIn("`gates` pairs", said)
        self.assertIn(
            f'single_cuts {{ nets: ["g1"], at: ["{left_sub}/m.g1.gate.0"] }}',
            said,
        )
        self.assertIn(
            'add the matching head of "g2" to the parameters\' '
            f'`single_cuts {{ nets: ["g2"], at: ["{right_sub}/<head>"], why: "..." }}`',
            said,
        )
        self.assertIn(
            f'remove "{left_sub}/m.g1.gate.0" from the parameters\' `single_cuts` `at` '
            f'(or delete that statement if "{left_sub}/m.g1.gate.0" is its last `at` '
            'entry, since an empty `at` states "g1" whole)',
            said,
        )
        # When the statement carries another `at` entry in another drawing (split
        # by planning), removal advice still removes only the mismatched entry
        # and never tells the author to delete the whole statement unconditionally.
        shared_stmt = Stated(
            single_cuts=[
                SingleCuts(
                    nets=["g1", "d2"],
                    at=[f"{left_sub}/m.g1.gate.0", f"{right_sub}/drain.via"],
                    why="narrow",
                )
            ]
        )
        with self.assertRaises(LayoutError) as raised:
            paired.drawn(shared_stmt, pdk)
        self.assertIn(
            f'remove "{left_sub}/m.g1.gate.0" from the parameters\' `single_cuts` `at` '
            f'(or delete that statement if "{left_sub}/m.g1.gate.0" is its last `at` '
            'entry, since an empty `at` states "g1" whole)',
            str(raised.exception),
        )
        both_heads = Stated(
            single_cuts=[
                SingleCuts(
                    nets=["g1", "g2"],
                    at=[f"{left_sub}/m.g1.gate.0", f"{right_sub}/m.g2.gate.0"],
                    why="narrow",
                )
            ]
        )
        drawn_heads = paired.drawn(both_heads, pdk)
        for scope, net in ((left_sub, "g1"), (right_sub, "g2")):
            self.assertEqual(
                sum(
                    1
                    for s in drawn_heads.cell.shapes
                    if s.scope == scope and s.layer == "contact" and s.net == net
                ),
                1,
            )

        # 2. Whole-net `single_cuts` (without `at`): one side refused; both accepted.
        one_whole = Stated(single_cuts=[SingleCuts(nets=["g1"], why="narrow")])
        with self.assertRaises(LayoutError) as raised:
            paired.drawn(one_whole, pdk)
        said = str(raised.exception)
        self.assertIn("`gates` pairs", said)
        self.assertIn('the parameters\' `single_cuts { nets: ["g1"] }`', said)
        self.assertIn(
            'add "g2" to the parameters\' '
            '`single_cuts { nets: [...], why: "..." }` (without `at`)',
            said,
        )
        self.assertIn(
            'delete the parameters\' `single_cuts` statement for "g1"',
            said,
        )
        both_whole = Stated(single_cuts=[SingleCuts(nets=["g1", "g2"], why="narrow")])
        paired.drawn(both_whole, pdk)

        # 3. Named routing via (`at`): pair `(d1, d2)` in `correspondence`,
        #    naming only `half(M1,d1,g1,s)/drain.via` is refused; both accepted.
        paired_drains = _edited_script(
            "cut_paired_heads",
            scripts.two_gates,
            (
                '    correspondence("gates", [(g1, g2)], kind = "half_turn", about = (g1, g2), free = ["y"])\n'
                "    ports = []\n"
                '    for net in ("d1", "d2", "g1", "g2"):\n'
                '        [pin] = contacts("pair", net)\n'
                '        if net in ("g1", "g2"):\n'
                '            ports.append(port(net, segment("exit_" + net, pin, boundary("edge_" + net, layer = "m1", side = "bottom"), layer = "m1", direction = "down")))\n'
                "        else:\n"
                "            ports.append(port(net, pin))\n",
                '    [d1] = contacts("pair", "d1")\n'
                '    [d2] = contacts("pair", "d2")\n'
                '    correspondence("drains", [(d1, d2)], kind = "half_turn", about = (d1, d2), free = ["y"])\n'
                "    ports = []\n"
                '    for net, pin in (("d1", d1), ("d2", d2)):\n'
                '        ports.append(port(net, segment("exit_" + net, pin, boundary("edge_" + net, layer = "m3", side = "top"), layer = "m3", direction = "up")))\n'
                '    for net, pin in (("g1", g1), ("g2", g2)):\n'
                '        ports.append(port(net, segment("exit_" + net, pin, boundary("edge_" + net, layer = "m1", side = "bottom"), layer = "m1", direction = "down")))\n',
            ),
        )
        one_via = Stated(
            single_cuts=[
                SingleCuts(
                    nets=["d1"],
                    at=[f"{left_sub}/drain.via"],
                    why="narrow",
                )
            ]
        )
        with self.assertRaises(LayoutError) as raised:
            paired_drains.drawn(one_via, pdk)
        said = str(raised.exception)
        self.assertIn("`drains` pairs", said)
        self.assertIn(
            f'single_cuts {{ nets: ["d1"], at: ["{left_sub}/drain.via"] }}',
            said,
        )
        self.assertIn(
            'add the matching via of "d2" to the parameters\' '
            f'`single_cuts {{ nets: ["d2"], at: ["{right_sub}/<via>"], why: "..." }}`',
            said,
        )
        self.assertIn(
            f'remove "{left_sub}/drain.via" from the parameters\' `single_cuts` `at` '
            f'(or delete that statement if "{left_sub}/drain.via" is its last `at` '
            'entry, since an empty `at` states "d1" whole)',
            said,
        )
        both_vias = Stated(
            single_cuts=[
                SingleCuts(
                    nets=["d1", "d2"],
                    at=[f"{left_sub}/drain.via", f"{right_sub}/drain.via"],
                    why="narrow",
                )
            ]
        )
        paired_drains.drawn(both_vias, pdk)

        # 4. Procedural `image(...)` pairing two subcells' gate pins.
        imaged = _edited_script(
            "cut_paired_heads",
            scripts.two_gates,
            (
                '    correspondence("gates", [(g1, g2)], kind = "half_turn", about = (g1, g2), free = ["y"])\n'
                "    ports = []\n"
                '    for net in ("d1", "d2", "g1", "g2"):\n'
                '        [pin] = contacts("pair", net)\n'
                '        if net in ("g1", "g2"):\n'
                '            ports.append(port(net, segment("exit_" + net, pin, boundary("edge_" + net, layer = "m1", side = "bottom"), layer = "m1", direction = "down")))\n'
                "        else:\n"
                "            ports.append(port(net, pin))\n",
                '    e1 = boundary("edge_g1", layer = "m1", side = "left")\n'
                '    s1 = segment("exit_g1", g1, e1, layer = "m1", direction = "left")\n'
                '    img = image("gates_img", [e1, s1], kind = "half_turn", attach = {g1: g2}, about = (g1, g2), free = ["x", "y"])\n'
                '    ports = [port("g1", s1), port("g2", img.counterpart(s1))]\n'
                '    for net in ("d1", "d2"):\n'
                '        [pin] = contacts("pair", net)\n'
                "        ports.append(port(net, pin))\n",
            ),
        )
        with self.assertRaises(LayoutError) as raised:
            imaged.drawn(one_head, pdk)
        self.assertIn("`gates_img` pairs", str(raised.exception))
        imaged.drawn(both_heads, pdk)

        # 5. Nested procedural subcells (`subcell_depth=2`): pairing two outer
        #    subcells whose nested inner subcells hold the gate heads.
        nested_script = (
            _Files.scripts["cut_paired_heads"]
            .read_text()
            .replace(
                "def layout():",
                """def wrap(n, d, g, s):
    inner = subcell(half, n, d, g, s)
    place_rows([cells("inner_row", inner)])
    return interface(ports = [port(net, contacts("inner_row", net)[0]) for net in (d, g, s)])

def layout():""",
            )
            .replace(
                '    left = subcell(half, "M1", "d1", "g1", "s")\n'
                '    right = subcell(half, "M2", "d2", "g2", "s")',
                '    left = subcell(wrap, "M1", "d1", "g1", "s")\n'
                '    right = subcell(wrap, "M2", "d2", "g2", "s")',
            )
        )
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "nested_paired_heads.stk.star"
            path.write_text(nested_script)
            nested_layout = script_drawer.ScriptLayout(
                scripts.two_gates,
                diagram.Diagram(
                    path,
                    _Files.stated,
                    ("gf180mcuD",),
                    scripts.BLOCK,
                    script=True,
                ),
                _Files.host,
                draw_program=_Files.programs.draw,
                subcell_depth=2,
            )
            left_nested = f"wrap(M1,d1,g1,s)/{left_sub}/m.g1.gate.0"
            right_nested = f"wrap(M2,d2,g2,s)/{right_sub}/m.g2.gate.0"
            with self.assertRaises(LayoutError) as raised:
                nested_layout.drawn(
                    Stated(
                        single_cuts=[
                            SingleCuts(nets=["g1"], at=[left_nested], why="narrow")
                        ]
                    ),
                    pdk,
                )
            self.assertIn(f'at: ["{left_nested}"]', str(raised.exception))
            nested_layout.drawn(
                Stated(
                    single_cuts=[
                        SingleCuts(
                            nets=["g1", "g2"],
                            at=[left_nested, right_nested],
                            why="narrow",
                        )
                    ]
                ),
                pdk,
            )

        # 6. Pairing inside a subcell nested at depth 2 (`layout -> outer -> mid`
        #    pairing depth-3 leaves): quotes and advice carry the full path from
        #    the parameters' root (`outer/mid/...`), never just `mid/...`.
        deep_script = (
            _Files.scripts["cut_paired_heads"]
            .read_text()
            .replace("def layout():", "def mid():")
            + """
def outer():
    m = subcell(mid)
    place_rows([cells("mid_row", m)])
    for net in ("d1", "d2", "g1", "g2", "s"):
        [p] = contacts("mid_row", net)
        export(net, p)

def layout():
    o = subcell(outer)
    place_rows([cells("outer_row", o)])
    for net in ("d1", "d2", "g1", "g2", "s"):
        [p] = contacts("outer_row", net)
        export(net, p)
"""
        )
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "deep_paired_heads.stk.star"
            path.write_text(deep_script)
            deep_layout = script_drawer.ScriptLayout(
                scripts.two_gates,
                diagram.Diagram(
                    path,
                    _Files.stated,
                    ("gf180mcuD",),
                    scripts.BLOCK,
                    script=True,
                ),
                _Files.host,
                draw_program=_Files.programs.draw,
                subcell_depth=3,
            )
            left_deep = f"outer/mid/{left_sub}/m.g1.gate.0"
            right_deep = f"outer/mid/{right_sub}/m.g2.gate.0"
            right_drain = f"outer/mid/{right_sub}/drain.via"
            with self.assertRaises(LayoutError) as raised:
                deep_layout.drawn(
                    Stated(
                        single_cuts=[
                            SingleCuts(
                                nets=["g1", "d2"],
                                at=[left_deep, right_drain],
                                why="narrow",
                            )
                        ]
                    ),
                    pdk,
                )
            said = str(raised.exception)
            self.assertIn(f'at: ["{left_deep}"]', said)
            self.assertIn(
                f'at: ["outer/mid/{right_sub}/<head>"], why: "..."',
                said,
            )
            self.assertIn(
                f'remove "{left_deep}" from the parameters\' `single_cuts` `at` '
                f'(or delete that statement if "{left_deep}" is its last `at` '
                'entry, since an empty `at` states "g1" whole)',
                said,
            )
            deep_layout.drawn(
                Stated(
                    single_cuts=[
                        SingleCuts(
                            nets=["g1", "g2"],
                            at=[left_deep, right_deep],
                            why="narrow",
                        )
                    ]
                ),
                pdk,
            )

    def test_paired_stick_subcells_compare_whole_net_via_and_head_single_cuts(
        self,
    ) -> None:
        """Two distinct stick subcells paired by the parent's `mirror_y` (and
        nested stick subcells at depth 2) must keep their stated single-cut
        choices alike across whole-net `single_cuts`, a join's `cuts = "one"`,
        and a `gate` join's `head_cuts = "one"`."""
        pdk = _gf180()
        block = scripts.two_gates(Stated(), pdk)

        def draw_stick(text: str, depth: int = 1) -> diagram_drawer.DrawnLayout:
            with tempfile.TemporaryDirectory() as directory:
                work = Path(directory)
                path = work / "paired_stick.stk"
                path.write_text(text)
                diag = diagram.Diagram(
                    path, _Files.stated, ("gf180mcuD",), scripts.BLOCK
                )
                variant = diagram.variant_files(
                    block, pdk, Stated(), work, scripts.two_gates.name
                )
                return diagram_drawer.drawn_by_program(
                    _Files.programs,
                    diag,
                    variant,
                    block,
                    pdk,
                    None,
                    Stated(),
                    work,
                    depth,
                )

        def stick_source(
            *,
            left_gate_kw: str = "",
            right_gate_kw: str = "",
            left_col_kw: str = "",
            right_col_kw: str = "",
            left_stmts: str = "",
            right_stmts: str = "",
            nested: bool = False,
        ) -> str:
            def half_def(
                fn: str,
                dev: str,
                d: str,
                g: str,
                gate_kw: str,
                col_kw: str,
                stmts: str,
            ) -> str:
                g_join = f'gate(m, "{g}"{gate_kw})'
                c_join = f"via(g_col{col_kw})" if col_kw else "g_col"
                return f'''def {fn}():
    return layout(
        frames = [
            frame(
                columns = [
                    d_col := column("{d}", min_width = 700, to = ["top", "bottom"], pin = True, why = "fixed pin width"),
                    left_end(ground, m),
                    right_end(ground, m),
                    g_col := column("{g}", min_width = 700, to = ["top", "bottom"], pin = True, why = "fixed pin width"),
                    s_col := column("s", min_width = 700, to = ["top", "bottom"], pin = True, why = "fixed pin width"),
                ],
                rows = [
                    ground := rail("s", contacts(m, "s"), s_col),
                    m := row(
                        "{dev}",
                        above = [t_d := track(wire("{d}", d_col, contacts(m, "{d}")))],
                        sd = "up",
                    ),
                    t_g := track(wire("{g}", {g_join}, {c_join})),
                ],
            ),
        ],
        statements = [{stmts}],
    )
'''

            defs = half_def(
                "left_half", "M1", "d1", "g1", left_gate_kw, left_col_kw, left_stmts
            ) + half_def(
                "right_half",
                "M2",
                "d2",
                "g2",
                right_gate_kw,
                right_col_kw,
                right_stmts,
            )
            if nested:
                defs += """def outer_left():
    return layout(
        frames = [
            frame(
                columns = [left_end(inner), right_end(inner)],
                rows = [inner := cells(left_half())],
            ),
        ],
        statements = [pass_through(inner)],
    )

def outer_right():
    return layout(
        frames = [
            frame(
                columns = [left_end(inner), right_end(inner)],
                rows = [inner := cells(right_half())],
            ),
        ],
        statements = [pass_through(inner)],
    )
"""
                top_left, top_right = "outer_left()", "outer_right()"
            else:
                top_left, top_right = "left_half()", "right_half()"
            return (
                defs
                + f"""
layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                s_col := column("s", layer = "m4", to = "top", pin = "top"),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells({top_left}),
                lower := cells({top_right}),
            ],
            straps = [
                strap("s", [contacts(upper, "s"), s_col], layer = "m4"),
                strap("s", [contacts(lower, "s"), s_col], layer = "m4"),
            ],
            symmetry = [
                mirror_y(nets = {{"g1": "g2", "d1": "d2"}}, within = [upper, lower]),
            ],
        ),
    ],
    statements = [pass_through(upper, lower)],
)
"""
            )

        # 1. Stick whole-net `single_cuts(["g1"])` mismatch vs alike.
        with self.assertRaises(LayoutError) as raised:
            draw_stick(stick_source(left_stmts='single_cuts(["g1"], why = "narrow")'))
        said = str(raised.exception)
        self.assertIn('`single_cuts(["g1"])`', said)
        self.assertIn('add `single_cuts(["g2"])` to `right_half`', said)
        draw_stick(
            stick_source(
                left_stmts='single_cuts(["g1"], why = "narrow")',
                right_stmts='single_cuts(["g2"], why = "narrow")',
            )
        )

        # 2. Stick routing via `cuts = "one"` mismatch vs alike.
        with self.assertRaises(LayoutError) as raised:
            draw_stick(stick_source(left_col_kw=', cuts = "one"'))
        said = str(raised.exception)
        self.assertIn('from a join\'s `cuts = "one"`', said)
        self.assertIn(
            'write `cuts = "one"` on the matching join of "g2" in `right_half`',
            said,
        )
        draw_stick(
            stick_source(
                left_col_kw=', cuts = "one"',
                right_col_kw=', cuts = "one"',
            )
        )

        # 3. Stick gate head `head_cuts = "one"` mismatch vs alike.
        with self.assertRaises(LayoutError) as raised:
            draw_stick(stick_source(left_gate_kw=', head_cuts = "one"'))
        said = str(raised.exception)
        self.assertIn('from a `gate` join\'s `head_cuts = "one"`', said)
        self.assertIn(
            'write `head_cuts = "one"` on the matching `gate` join of "g2" in `right_half`',
            said,
        )
        draw_stick(
            stick_source(
                left_gate_kw=', head_cuts = "one"',
                right_gate_kw=', head_cuts = "one"',
            )
        )

        # 4. Nested stick subcells (`subcell_depth=2`): head_cuts in inner
        #    subcell propagated through `outer_left` / `outer_right`.
        with self.assertRaises(LayoutError) as raised:
            draw_stick(
                stick_source(
                    left_gate_kw=', head_cuts = "one"',
                    nested=True,
                ),
                depth=2,
            )
        self.assertIn(
            'from a `gate` join\'s `head_cuts = "one"`', str(raised.exception)
        )
        draw_stick(
            stick_source(
                left_gate_kw=', head_cuts = "one"',
                right_gate_kw=', head_cuts = "one"',
                nested=True,
            ),
            depth=2,
        )

    def test_a_subcells_head_on_a_net_of_its_own_is_named_by_its_path(self) -> None:
        """A head of a subcell's on k, a net that it exports nothing of, which
        no correspondence of the layout that places it reaches: named by its
        path, it draws with one contact where it draws two unnamed."""
        layout = _script("cut_internal_head", scripts.internal_gate)

        def contacts(drawn: diagram_drawer.DrawnLayout) -> int:
            return sum(
                1
                for s in drawn.cell.shapes
                if s.scope == "pair" and s.layer == "contact" and s.net == "k"
            )

        named = Stated(
            single_cuts=[SingleCuts(nets=["k"], at=["pair/m.k.gate.1"], why="narrow")]
        )
        plain = contacts(layout.drawn(Stated(), _gf180()))
        self.assertEqual(contacts(layout.drawn(named, _gf180())), plain - 1)

    def test_a_refusal_of_the_hosts_is_reported_at_its_place(self) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _script("refused").draw(Stated(), _gf180())
        self.assertEqual(
            str(raised.exception),
            "//ledare/layout/procedural:transistor: its procedural layout fails in "
            "the variant:\n"
            "ledare/layout/procedural/refused.stk.star:10:12: `min_width` is -1: a "
            "segment's minimum width is a whole number of nm from 0, 0 for its layer's "
            "least\n"
            "    return segment(\n"
            "           ^^^^^^^^\n"
            "ledare/layout/procedural/refused.stk.star:27:5: called here\n"
            '    _column("d_column", drain.landing, -1)\n'
            "    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
        )

    def test_min_width_below_relaxed_widens_and_least_widths_opts_out(self) -> None:
        """On gf180mcuD, a 290 nm m3 line (between least 280 nm and relaxed
        310 nm) widens monotonically to 310 nm by default in both stick
        diagrams and procedural layouts, and `least_widths(..., why = ...)`
        keeps it at 290 nm with a sign-off record."""
        pdk = _gf180()

        def draw_script(extra: str) -> diagram_drawer.DrawnLayout:
            base = _Files.scripts["transistor"].read_text()
            with tempfile.TemporaryDirectory() as directory:
                work = Path(directory)
                path = work / "transistor.stk.star"
                marker = "    return interface(\n"
                self.assertEqual(base.count(marker), 1)
                path.write_text(base.replace(marker, extra + marker, 1))
                return script_drawer.ScriptLayout(
                    scripts.stated,
                    diagram.Diagram(
                        path, _Files.stated, ("gf180mcuD",), scripts.BLOCK, script=True
                    ),
                    _Files.host,
                    draw_program=_Files.programs.draw,
                ).drawn(Stated(), pdk)

        def draw_stick(extra: str) -> diagram_drawer.DrawnLayout:
            source = f"""layout(
    frames = [
        frame(
            columns = [
                d_col := column("d", to = "top", pin = "top"),
                left_end(ground, m1),
                right_end(ground, m1),
                g_col := column("g", to = "bottom", pin = "bottom"),
            ],
            rows = [
                ground := rail("s", contacts(m1, "s"), pin = True),
                m1 := row(
                    "M1",
                    above = [t_d := track(wire("d", d_col, contacts(m1, "d")))],
                    sd = "up",
                ),
                t_g := track(wire("g", gate(m1, "g"), g_col)),
            ],
        ),
    ],
    statements = [
        min_width(["d"], 290, layers = ["m3"]),
        {extra}
    ],
)
"""
            with tempfile.TemporaryDirectory() as directory:
                work = Path(directory)
                path = work / "transistor.stk"
                path.write_text(source)
                return diagram_drawer.DiagramLayout(
                    scripts.stated,
                    diagram.Diagram(path, _Files.stated, ("gf180mcuD",), scripts.BLOCK),
                    _Files.programs,
                ).drawn(Stated(), pdk)

        def check_pair(
            widened: diagram_drawer.DrawnLayout, kept: diagram_drawer.DrawnLayout
        ) -> None:
            def wire_and_strips(
                drawn: diagram_drawer.DrawnLayout,
            ) -> tuple[Any, list[Any]]:
                m3_d = [
                    s for s in drawn.cell.shapes if s.layer == "m3" and s.net == "d"
                ]
                wires = [
                    s
                    for s in m3_d
                    if not s.relaxed_strip and s.rect.x1 - s.rect.x0 == 290
                ]
                self.assertEqual(len(wires), 1, m3_d)
                wire = wires[0]
                strips = [
                    s
                    for s in m3_d
                    if s.relaxed_strip
                    and s.rect.y0 == wire.rect.y0
                    and s.rect.y1 == wire.rect.y1
                ]
                return wire, strips

            # Default: 290 nm m3 wire widens by 20 nm to 310 nm with G13 strips.
            w_wire, w_strips = wire_and_strips(widened)
            self.assertTrue(w_strips, widened.cell.shapes)
            x0 = min(s.rect.x0 for s in [w_wire, *w_strips])
            x1 = max(s.rect.x1 for s in [w_wire, *w_strips])
            self.assertEqual(x1 - x0, 310)
            self.assertFalse(
                any(
                    f.line.layer == "m3" and f.line.net == "d"
                    for f in widened.cell.g13_lines
                ),
                widened.cell.g13_lines,
            )
            # With least_widths: wire stays at 290 nm, recorded for sign-off.
            _, k_strips = wire_and_strips(kept)
            self.assertFalse(
                k_strips, f"least_widths must leave wire unwidened: {k_strips}"
            )
            d_findings = [
                f
                for f in kept.cell.g13_lines
                if f.line.layer == "m3" and f.line.net == "d"
            ]
            self.assertTrue(d_findings, kept.cell.g13_lines)
            self.assertIn(290, [f.drawn_width_nm for f in d_findings])
            for finding in d_findings:
                self.assertEqual(finding.target_width_nm, 310)
                self.assertEqual(
                    finding.explanation, cell_pb2.RELAXED_EXPLANATION_STATED
                )
                self.assertEqual(finding.why, "capacitance")

        check_pair(
            draw_script('    min_width(["d"], 290, layers = ["m3"])\n'),
            draw_script(
                '    min_width(["d"], 290, layers = ["m3"])\n'
                '    least_widths(nets = ["d"], layers = ["m3"], why = "capacitance")\n'
            ),
        )
        check_pair(
            draw_stick(""),
            draw_stick(
                'least_widths(nets = ["d"], layers = ["m3"], why = "capacitance"),'
            ),
        )

    def test_a_lowering_conflict_names_the_scripts_places_and_callers(self) -> None:
        """The drain's and the gate's columns, made by a function of the
        script's, ordered both ways round by another: each thing in the
        conflict is named with its place, and after the notes each place's
        line is shown with the call of the function that made it, `called
        here`, the orders' among them, which the lowering's rows name as
        their source."""
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _script("conflict").draw(Stated(), _gf180())
        said = str(raised.exception)
        self.assertIn(
            "order there: d_column (conflict.stk.star:13:12) left of g_column "
            "(conflict.stk.star:13:12) on m3",
            said,
        )
        column = 'segment(name, start, edge, layer = "m3", direction = direction)'
        d_call = '_column("d_column", drain.landing, "top", "up")'
        both = "_both_ways(d_column, g_column)"

        self.assertIn(
            "Where the script writes them:\n"
            "conflict.stk.star:13:12: d_column: the segment `d_column` on m3, from "
            "`d_reach.via` up to `d_column_edge`\n"
            f"    return {column}\n"
            f"           {'^' * len(column)}\n"
            "conflict.stk.star:35:16: called here\n"
            f"    d_column = {d_call}\n"
            f"               {'^' * len(d_call)}\n"
            "conflict.stk.star:13:12: g_column: the segment `g_column` on m3, from "
            "`g_reach.via` down to `g_column_edge`\n",
            said,
        )
        for name, line, call in (
            ("there", 17, 'left_of(one, other, layers = ["m3"], name = "there")'),
            ("back", 18, 'left_of(other, one, layers = ["m3"], name = "back")'),
        ):
            with self.subTest(order=name):
                self.assertIn(
                    f"conflict.stk.star:{line}:5: {name}: the order `{name}` of ",
                    said,
                )
                self.assertIn(
                    f"    {call}\n"
                    f"    {'^' * len(call)}\n"
                    "conflict.stk.star:41:5: called here\n"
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
        free = (
            text[: text.index("    correspondence(")]
            + text[text.index("    return interface(") :]
        )
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "facing.stk.star"
            path.write_text(free)
            unpaired = script_drawer.ScriptLayout(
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
        self.assertEqual(moved["lift"][0], -1610)

    def test_frames_stand_side_by_side_aligned_at_their_bottoms(self) -> None:
        """The left frame's rows stand left of the right frame's, their
        boxes at least the stated gap apart, and the two frames' bottom
        rows' boxes at one height, as `align = "bottom"` says."""
        layout = _script("frames", scripts.framed).draw(Stated(), _gf180())
        left, right = _rows_of(layout).frames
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
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _script("frames_conflict", scripts.framed).draw(Stated(), _gf180())
        said = str(raised.exception)
        self.assertIn("  frame right right of frame left: $frame.right >= ", said)
        call = 'right = _frame("right", [rail("supply", "vdd"), row("p", "M2", sd = "down")])'
        self.assertIn(
            "frames_conflict.stk.star:19:12: $frame.right: the offset of the frame `right`, "
            "as the rows place it\n"
            "    return frame(name, rows)\n"
            f"           {'^' * len('frame(name, rows)')}\n"
            "frames_conflict.stk.star:48:13: called here\n"
            f"    {call}\n",
            said,
        )


class DrawerRowsTest(unittest.TestCase):
    """A drawer's rows step, in its process, of the rows' Rust
    (diagram_drawer.py's `placed_rows`, the rows' extension), held to the
    build's, place_rows, on the same inputs (drawers/rows_parity.py): a
    plain diagram's, a diagram's with a subcell, its level 1 and the block's
    own, a script's frames placed again of a test's edits, which the drawing
    program holds to its own, and the rows' refusal and the parameters',
    each in place_rows' words, the rows' a DiagramError at the stage
    "placement", the parameters' a LayoutError."""

    def test_the_rows_are_the_build_steps(self) -> None:
        both = ("gf180mcuD", "sky130A")
        nested = dataclasses.replace(
            _diagram("nested_dropped", pdks=both), subcell_depth=2
        )
        for name in both:
            pdk = pdk_testing.load(name)
            with (
                self.subTest(pdk=name),
                rows_parity.held(self, _Files.place_rows) as held,
            ):
                plain = _diagram("transistor", pdks=both).drawn(_SIZED[name], pdk)
                nested.drawn(_SIZED[name], pdk)
                self.assertEqual(
                    held, ["<block>: placed", "held: placed", "<block>: placed"]
                )
                # The placement's whole result is the drawing's, of the rows
                # that the program drew on, before any lowering placed them
                # again.
                assert plain.placed is not None and plain.lowered_rows is not None
                self.assertEqual(
                    [r.name for r in plain.placed.rows.rows],
                    [r.name for r in plain.lowered_rows.rows],
                )
        framed = _script("frames", scripts.framed)
        with rows_parity.held(self, _Files.place_rows) as held:
            script_edits.drawn_with_test_edits(framed, Stated(), _gf180(), TestEdits())
        self.assertEqual(held, ["<script>: not held"])

    def test_a_refusal_is_the_build_steps(self) -> None:
        # The rows' own refusal, a DiagramError at the stage "placement", on
        # both PDKs; and on gf180mcuD, whose drawer fixtures' schematics
        # these are, the parameters' pins stated in two fields, a
        # LayoutError, and a pin's place of no whole nm, or NaN, a bare
        # ValueError: each of the class that the Python's `place` raised, of
        # the refusal's kind, never its words.
        both = ("gf180mcuD", "sky130A")
        for name in both:
            pdk = pdk_testing.load(name)
            with (
                self.subTest(pdk=name),
                rows_parity.held(self, _Files.place_rows) as held,
                self.assertRaises(diagram.DiagramError) as unplaced,
            ):
                diagram_edits.drawn_with_test_edits(
                    _diagram("transistor", pdks=both),
                    _SIZED[name],
                    pdk,
                    TestEdits(declarations=lambda d: _gaps_pinned(d, [-1])),
                )
            self.assertEqual(held, ["<block>: refused"])
            self.assertEqual(
                (unplaced.exception.stage, unplaced.exception.subcell),
                ("placement", ""),
            )
        pdk = _gf180()
        with rows_parity.held(self, _Files.place_rows) as held:
            twice = TwicePinned(second=[EdgePin(port="d", at=nm(_PIN_NM))])
            with self.assertRaisesRegex(
                LayoutError, r"2 fields of stated pins"
            ) as pins:
                _diagram("transistor", diagrams.twice_pinned).draw(twice, pdk)
            found: list[type[BaseException]] = []
            # Lengths that `units.um` refuses to make, and the schematic's
            # own generator before the rows step, so given to the step alone.
            for given in (0.0005, float("nan")):
                off = Pinned(pins=[EdgePin(port="d", at=units_pb2.Length(um=given))])
                with self.assertRaises(ValueError) as length:
                    _rows_step(_diagram("pinned", diagrams.pinned), Pinned(), off, pdk)
                found.append(type(length.exception))
        self.assertEqual(held, ["<block>: refused"] * 3)
        self.assertIs(type(pins.exception), LayoutError)
        self.assertEqual(found, [ValueError, ValueError])

    def test_a_pdk_whose_rules_make_no_tech_is_refused_as_before(self) -> None:
        # A copy of gf180mcuD's descriptor, the temperature of a column of
        # its electromigration limits unset, which `Tech::new` refuses: the
        # drawer's rows step raises the LayoutError that the Python's
        # `Layout` raised of its `Tech`'s TechError, in its words, whole; and
        # place_rows, on the same inputs, says it as it did, an input that
        # doesn't read, exit 2 (Sol's second commit 9fa4d1a6b).
        pdk = _gf180()
        descriptor = type(pdk.descriptor)()
        descriptor.CopyFrom(pdk.descriptor)
        columns = descriptor.signoff.electromigration.limits.columns
        columns[0].ClearField("temperature")
        broken = dataclasses.replace(pdk, descriptor=descriptor)
        words = (
            "gf180mcuD's descriptor's temperature of a column of electromigration "
            "limits, in °C: a quantity without its value"
        )
        run = diagram_drawer.placed_rows
        said: list[rows_parity.PlaceRowsRan] = []

        def both(
            stick: diagram.Diagram,
            variant: diagram.Variant,
            declarations: Path,
            statements: Path,
            output: Path,
            children: ChildCells | None,
            part: Path | None = None,
            subcells: Sequence[placement_pb2.Subcell] = (),
        ) -> placement_pb2.Placed:
            said.append(
                rows_parity.place_rows_ran(
                    _Files.place_rows,
                    stick,
                    variant,
                    declarations,
                    statements,
                    children,
                    part,
                    subcells,
                )
            )
            return run(
                stick,
                variant,
                declarations,
                statements,
                output,
                children,
                part,
                subcells,
            )

        with (
            mock.patch.object(diagram_drawer, "placed_rows", both),
            self.assertRaises(LayoutError) as refused,
        ):
            _diagram("transistor").drawn(_DRAWN, broken)
        self.assertIs(type(refused.exception), LayoutError)
        self.assertEqual(str(refused.exception), words)
        self.assertEqual(
            said,
            [
                rows_parity.PlaceRowsRan(
                    2, f'place_rows: the PDK\'s rules: Rules("{words}")\n', None
                )
            ],
        )


class DrawnRowsTest(unittest.TestCase):
    """The rows that the program drew on (`--lowered-rows`) held whole
    (`read_drawn`): to those that its last request to place them again
    places (`--placed-again`), placed again through the rows' placement,
    where its lowering placed them again, as transistor.stk's does; else to
    those that the steps placed, as at its gaps pinned where the lowering put
    them. One row's offset moved by 17 nm without its geometry, as no
    placement places it, is refused either way (commit 9fa4d1a6b)."""

    def test_rows_that_no_placement_places_are_refused(self) -> None:
        run = diagram_drawer.run_drawing
        requested: list[bool] = []

        def moved(
            program: Path, line: Sequence[str], deadline: float | None = None
        ) -> None:
            run(program, line, deadline)
            words = dict(w.partition("=")[::2] for w in line if w.startswith("--"))
            requested.append(Path(words["--placed-again"]).exists())
            written = Path(words["--lowered-rows"])
            rows = PlacedRows.FromString(written.read_bytes())
            rows.rows[0].offset += 17
            written.write_bytes(rows.SerializeToString())

        layout, pdk = _diagram("transistor"), _gf180()
        ((gap,),) = placed(_rows_of(layout.drawn(_DRAWN, pdk))).rows
        pinned = TestEdits(declarations=lambda d: _gaps_pinned(d, [gap]))
        for draw, said in (
            (
                lambda: layout.drawn(_DRAWN, pdk),
                "aren't those that its request to place them again places",
            ),
            (
                lambda: diagram_edits.drawn_with_test_edits(
                    layout, _DRAWN, pdk, pinned
                ),
                "aren't those that the steps placed, and no request",
            ),
        ):
            with (
                self.subTest(said=said),
                mock.patch.object(diagram_drawer, "run_drawing", moved),
                self.assertRaisesRegex(LayoutError, said),
            ):
                draw()
        self.assertEqual(requested, [True, False])


def _rows_step(
    layout: diagram_drawer.DiagramLayout, valid: Message, given: Message, pdk: Pdk
) -> placement_pb2.Placed:
    """The drawer's rows step (`diagram_drawer.placed_rows`) of `layout`'s diagram,
    declared at the parameters `valid`, placed at `given`, as the build's
    rows step is given them, which the schematic's own generator, run first
    in a drawing, might refuse."""
    block = layout.schematic(valid, pdk)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(block, pdk, valid, work, layout.schematic.name)
        declared, stated = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(layout.programs, layout.diagram, variant, declared, stated)
        variant.parameters.write_bytes(given.SerializeToString())
        return diagram_drawer.placed_rows(
            layout.diagram, variant, declared, stated, work / "rows.binpb", None
        )


class EditedStepsTest(unittest.TestCase):
    """The drawers' steps run with a test's edits of the program's data
    between them (drawers/diagram_edits.py, drawers/script_edits.py), for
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
        ((gap,),) = placed(_rows_of(derived)).rows
        cut = _one_cut(derived)
        edits = TestEdits(
            declarations=lambda declared: _gaps_pinned(declared, [gap + 200]),
            statements=(cut,),
        )
        edited = diagram_edits.drawn_with_test_edits(layout, _DRAWN, pdk, edits)
        self.assertEqual(placed(_rows_of(edited)).rows, ((gap + 200,),))
        self.assertIn(
            (list(cut.nets), "a test's"),
            [(list(c.nets), c.why) for c in edited.cell.single_cuts],
        )

    def test_a_diagram_with_subcells_is_refused(self) -> None:
        layout = _diagram("nested_turned")
        deeper = diagram_drawer.DiagramLayout(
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
            diagram_drawer.DrawingRefused,
            r"^drawn_[0-9a-f]+: m1\.g\.gate\.0 is where a native row stood before a "
            r"lowering placed the rows again, wider: take the pins and objects from "
            r"layout\.native_rows, as the rows stand now$",
        ):
            diagram_edits.drawn_with_test_edits(
                _diagram("transistor"), _DRAWN, _gf180(), edits
            )
        with self.assertRaisesRegex(
            diagram_drawer.DrawingRefused,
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
            layout = script_drawer.ScriptLayout(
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
        self.assertEqual(placed(_rows_of(edited)).frames, (1000,))
        self.assertIn(
            (list(cut.nets), "a test's"),
            [(list(c.nets), c.why) for c in edited.cell.single_cuts],
        )


def _one_cut(drawn: diagram_drawer.DrawnLayout) -> StatedSingleCuts:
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


def _half_turned_heads(pdk: Pdk) -> Block:
    """NMOS on vss: MA from outp and MB from outn, their gates on bias, of
    four fingers, a finger in each of their rows' groups; and ME from outp
    and MF from outn, off, their gates on vss, of two, which part each
    half's bias heads; MA and MB mirror images, ME and MF too: each net a
    port."""
    netlist = Netlist()
    core = pdk.device_class("core")
    four = core.nmos(w=units.um(4), l=units.nm(500), fingers=4)
    two = core.nmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist.add("MA", four, d="outp", g="bias", s="vss", b="vss")
    netlist.add("MB", four, d="outn", g="bias", s="vss", b="vss")
    netlist.add("ME", two, d="outp", g="vss", s="vss", b="vss")
    netlist.add("MF", two, d="outn", g="vss", s="vss", b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), Symmetric(("ME", "MF")))
    return netlist.build(
        "head_cuts_half_turn_drawn",
        [out("outp"), out("outn"), inp("bias"), ground("vss")],
    )


def _fixture_drawn(
    name: str, block: Block, pdk_name: str, children: ChildCells | None = None
) -> diagram_drawer.DrawnLayout:
    """The expansion's fixture `name`.stk drawn by the drawing program as a
    drawer draws it in a tool's process (`drawn_by_program`), its block
    `block` on `pdk_name`, given the cells `children`, and finished."""
    pdk = pdk_testing.load(pdk_name)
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
        return diagram_drawer.drawn_by_program(
            _Files.programs, stick, variant, block, pdk, children, parameters, work
        )


class FixturesDrawnTest(unittest.TestCase):
    """Blocks of the test's own drawn by the drawing program from the
    expansion's fixtures, to `finish`, which holds every net to one piece
    and each pin on its net's metal (moved from stick/expansion at 7c-2b, as
    it may not depend on the program): straps that are pins
    (fixtures/strap_pins_drawn.stk), a column that passes a net through
    its cell, with its pin (fixtures/pass_through_drawn.stk) and without
    (fixtures/pass_through_unpinned.stk), and two rows' heads that a
    half_turn about two contacts pairs, whose cuts the diagram states unalike
    (fixtures/head_cuts_half_turn_drawn.stk), which the drawing step
    refuses."""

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
                block = _strap_pins(pdk_testing.load(name))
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
                block = _pass_through(pdk_testing.load(name))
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
                    "pass_through_unpinned", _pass_through(pdk_testing.load(name)), name
                )

    def test_heads_that_a_half_turn_about_contacts_pairs_keep_their_cuts_alike(
        self,
    ) -> None:
        # The upper row's outer gate parts state `head_cuts`, the lower's
        # don't, and a half_turn about two contacts pairs each upper head
        # with the lower head at its mirror place, which the text can't see
        # (a point off the axis), so that neither the front end nor the
        # expansion compares their parts: the drawing step refuses the pair
        # among the correspondences that reach it, naming where each side's
        # choice comes from.
        for name in ("gf180mcuD", "sky130A"):
            with (
                self.subTest(pdk=name),
                self.assertRaisesRegex(
                    LayoutError,
                    r"`half_turn\(.*\)` pairs the heads "
                    r"`upper\.bias\.gate\.0` and `lower\.bias\.gate\.2` as mirror images: "
                    r"`upper\.bias\.gate\.0` keeps one cut, as .* names it, and "
                    r"`lower\.bias\.gate\.2` two, as no statement of single cuts names it "
                    r"or states its net whole; mirror images keep their cuts alike",
                ),
            ):
                _fixture_drawn(
                    "head_cuts_half_turn_drawn",
                    _half_turned_heads(pdk_testing.load(name)),
                    name,
                )


def _rows_package() -> circuit_pb2.Package:
    """rows/testdata/cells_circuit.txtpb, the rows' fixtures' circuit."""
    return text_format.Parse(_Files.rows_circuit.read_text(), circuit_pb2.Package())


def _rows_library(path: Path, pdk: str) -> cell_pb2.Library:
    """The rows' fixture's cells at `path`, of rows/testdata/, on `pdk`."""
    library = text_format.Parse(path.read_text(), cell_pb2.Library())
    library.pdk = pdk
    return library


def _dac(pdk: str, *, clean: bool = False) -> tuple[Block, list[cell_pb2.Library]]:
    """The rows' fixture's `dac`, a comparator XC, latch.txtpb's cell, over
    two arrays XP and XN, half.txtpb's, with its instances' blocks, each of
    its module alone, and its children's cells on `pdk`; where `clean`, as
    `finish` can hold it: each array's vss on a port of its own, which its
    `pass_through` pins, and the cells without the shapes of their nets
    that no port is, which reach no device in a fixture that draws none."""
    package = _rows_package()
    modules = {m.name: m for m in package.modules}
    if clean:
        dac_module = modules["dac"]
        for instance in dac_module.netlist.instances:
            for connection in instance.connections:
                if instance.name != "XC" and connection.net == "vss":
                    connection.net = f"vss_{instance.name}"
                    dac_module.netlist.nets.append(connection.net)
                    (ground_port,) = [p for p in dac_module.ports if p.name == "vss"]
                    port = dac_module.ports.add()
                    port.CopyFrom(ground_port)
                    port.name = connection.net

    def alone(name: str) -> Block:
        return Block(circuit_pb2.Package(top=name, modules=[modules[name]]))

    dac = circuit_pb2.Package(top="dac", modules=package.modules)
    instances = modules["dac"].netlist.instances
    block = Block(dac, _blocks={i.name: alone(i.module) for i in instances})
    libraries = []
    for path in (_Files.latch, _Files.half):
        library = _rows_library(path, pdk)
        if clean:
            for cell in library.cells:
                ports = {p.name for p in modules[cell.name].ports}
                kept = [s for s in cell.geometry.shapes if not s.net or s.net in ports]
                del cell.geometry.shapes[:]
                cell.geometry.shapes.extend(kept)
        libraries.append(library)
    return block, libraries


def _children(libraries: list[cell_pb2.Library]) -> ChildCells:
    """The children's cells `libraries`, each by a target of its top's."""
    return ChildCells(ChildCell.of_library(c, f"//test:{c.top}") for c in libraries)


def _expansion_drawn(
    path: Path,
    block: Block,
    pdk_name: str,
    children: ChildCells | None = None,
    edits: TestEdits | None = None,
    label: str = "fixture",
) -> diagram_drawer.DrawnLayout:
    """`block` on `pdk_name` drawn by the drawing program from the
    expansion's diagram at `path`, of the block `label`, given the cells
    `children`, as a drawer draws it in a test's process, its subcells
    first, with `edits` of the program's data where given
    (drawers/diagram_edits.py), which draw none."""
    parameters = diagram.parameters_of(
        _Files.expansion_descriptors, _EXPANSION_PARAMETERS, b""
    )
    stick = diagram.Diagram(
        path, _Files.expansion_descriptors, ("gf180mcuD", "sky130A"), label
    )
    pdk = pdk_testing.load(pdk_name)
    if edits is None:
        with tempfile.TemporaryDirectory() as temporary:
            work = Path(temporary)
            variant = diagram.variant_files(block, pdk, parameters, work, "fixture")
            return diagram_drawer.drawn_by_program(
                _Files.programs, stick, variant, block, pdk, children, parameters, work
            )
    drawer = diagram_drawer.DiagramLayout(
        Generator("fixture", type(parameters), lambda given, pdk: block),
        stick,
        _Files.programs,
    )
    return diagram_edits.drawn_with_test_edits(drawer, parameters, pdk, edits, children)


# The DAC's diagram: the comparator over the arrays, their top plates meeting
# its inputs, its ports' pins the cells' own; and the line of the first
# meet, which a refusal names.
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
_MEET_LINE = 16


def _with(text: str, statement: str) -> str:
    """`text` with `statement` last among its statements."""
    found = text.replace("    ],\n)\n", f"        {statement},\n    ],\n)\n")
    assert found != text
    return found


def _dac_drawn(
    text: str,
    libraries: list[cell_pb2.Library],
    block: Block,
    edits: TestEdits | None = None,
) -> diagram_drawer.DrawnLayout:
    """`block`, the DAC, on gf180mcuD, drawn by the drawing program from the
    diagram `text`, named diagram.stk, given the cells `libraries`, with
    `edits` of the program's data where given."""
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary) / "diagram.stk"
        path.write_text(text)
        return _expansion_drawn(path, block, "gf180mcuD", _children(libraries), edits)


def _crossed(expanded: Any) -> Any:
    """`expanded` with its first meet's second set the right array's top
    plate, which the comparator's topp input doesn't touch."""
    expanded.meets[0].b[:] = ["arrays.XN.top"]
    return expanded


class CellsDrawnTest(unittest.TestCase):
    """A row of cells' statements drawn by the drawing program (moved from
    stick/expansion's cells_drawn_test and meets_test at 3c-2 of
    proposals/done/layout_in_rust.md's follow-ups, as they may not depend on the
    program): the DAC of the rows' fixtures (rows/testdata/cells_circuit.txtpb's
    `dac`: a comparator XC, latch.txtpb's cell, over two arrays XP and XN,
    half.txtpb's, mirror images), its `meet`s checked on the drawn cell, a
    crossed one refused at its place, and a meet's half deciding which of a
    net's pins on both halves it checks; and its arrays, given areas that
    they state fill-sensitive, kept from the fill together, the parent's
    exclusion spanning the gap between them. Its arrays grouped and placed
    again alike are held in Rust (draw/lowering_cases' expansion_e1_tests.rs,
    `grouped_arrays_are_placed_again_alike`). cells_drawn_test, which drew
    the crossed meet by the Python's drawing step, went with that step
    (proposals/done/layout_in_rust.md, "The tests of the Python drawing's own
    state")."""

    def test_its_meets_are_checked_on_the_drawn_cell(self) -> None:
        block, libraries = _dac("gf180mcuD", clean=True)
        _dac_drawn(_DAC, libraries, block)
        # A meet whose pins don't touch, the comparator's topp input over
        # the right array's top plate, is refused at its place, by the
        # expansion's sayings' step.
        with self.assertRaisesRegex(
            diagram_drawer.DrawingRefused,
            rf"fixture: diagram\.stk:{_MEET_LINE}:9: meet\(.*\): its pins don't meet "
            r"on 'topp' in the drawn cell: arrays\.XN\.top is on 'topn'; "
            r"comparator\.XC\.inp touches no pin of the other set",
        ) as refused:
            _dac_drawn(_DAC, libraries, block, TestEdits(expanded=_crossed))
        self.assertEqual(refused.exception.stage, DrawFailure.SAID)

    def test_a_meets_half_chooses_the_pins_that_it_checks(self) -> None:
        # vss is a pin of both arrays: a meet of the left half's checks the
        # left array's alone, which touches none of the comparator's, as it
        # stands at the arrays' bottom; the right array's is never named.
        # The rows are placed of the declarations without it, the diagram's
        # own two meets', so that only the drawing checks it; the meet's two
        # sets as the expansion wrote them, read before the drawing.
        block, libraries = _dac("gf180mcuD")
        expand = _with(
            _DAC,
            'meet(contact_set(comparator, "vss"), contact_set(left(arrays), "vss"))',
        )

        def own_meets(declared: Declarations) -> Declarations:
            kept = Declarations()
            kept.CopyFrom(declared)
            del kept.meets[2:]
            return kept

        sets: list[tuple[list[str], list[str]]] = []

        def read(expanded: Any) -> Any:
            vss = expanded.meets[2]
            sets.append((list(vss.a), list(vss.b)))
            return expanded

        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            _dac_drawn(
                expand,
                libraries,
                block,
                TestEdits(declarations=own_meets, expanded=read),
            )
        self.assertEqual(sets, [(["comparator.XC.vss"], ["arrays.XP.vss"])])
        self.assertEqual(refused.exception.stage, DrawFailure.SAID)
        said = str(refused.exception)
        self.assertIn(
            f"diagram.stk:{_MEET_LINE + 3}:9: "
            'meet(contact_set(comparator, "vss"), contact_set(left(arrays), "vss"))',
            said,
        )
        self.assertIn("arrays.XP.vss touches no pin of the other set", said)
        self.assertNotIn("XN", said)

    def test_its_arrays_are_kept_from_the_fill_together(self) -> None:
        # Each array states its box fill-sensitive (PMNDMY), as an array of
        # capacitors states its own, and draws NDMY over it, the diffusion
        # fill's exclusion, which keeps 20 um from another's (DE.4): the two
        # areas, nearer each other than the exclusion's space, merge over
        # the gap between them, which the rows' placement keeps no NDMY
        # space in, as it groups the arrays (`Declarations.fill_groups`).
        block, libraries = _dac("gf180mcuD", clean=True)
        for library in libraries:
            if library.top != "half":
                continue
            (half,) = library.cells
            rects = [s.rect for s in half.geometry.shapes]
            for layer in ("pmndmy", "ndmy"):
                area = half.geometry.shapes.add(layer=layer)
                area.rect.x0 = min(r.x0 for r in rects)
                area.rect.y0 = min(r.y0 for r in rects)
                area.rect.x1 = max(r.x1 for r in rects)
                area.rect.y1 = max(r.y1 for r in rects)
        text = _with(_DAC, 'exclude_fill(arrays, why = "the arrays keep the fill out")')
        cell = _dac_drawn(text, libraries, block).cell
        rules = pdk_testing.load("gf180mcuD").descriptor.layout
        # Each array's stated area, its first stated fill exclusion's shapes,
        # where the parent places it.
        areas = [
            i.transform.rect(shape.rect)
            for i in cell.instances
            if i.name in ("XP", "XN")
            for _, shape in i.cell.flat()
            if shape.layer == rules.stated_fill_exclusions[0]
        ]
        self.assertEqual(len(areas), 2)
        span = Rect.bounding(areas)
        for layer in ("ndmy", "pmndmy"):
            with self.subTest(layer=layer):
                own = [s.rect for s in cell.shapes if s.layer == layer]
                self.assertEqual(own, [span])

    def test_the_meets_of_a_diagram_of_meets_hold_on_the_drawn_cell(self) -> None:
        # testdata/meets.stk's DAC on sky130A, of its cells as they are: its
        # meets hold on the drawn cell, which `finish` then refuses for its
        # unjoined vss pieces; and a meet whose pins don't touch is
        # refused at its place before it (moved from meets_test).
        block, libraries = _dac("sky130A")
        meets = _Files.expanded_fixtures["meets"]
        children = _children(libraries)
        with self.assertRaisesRegex(
            diagram_drawer.DrawingRefused, "vss is in 3 unconnected pieces"
        ) as finished:
            _expansion_drawn(meets, block, "sky130A", children, label="dac")
        self.assertEqual(finished.exception.stage, DrawFailure.FINISH)
        with self.assertRaisesRegex(
            diagram_drawer.DrawingRefused,
            r"dac: meets\.stk:19:9: meet\(.*\): its pins don't meet on 'topp' in "
            r"the drawn cell: arrays\.XN\.top is on 'topn'; comparator\.XC\.inp "
            r"touches no pin of the other set",
        ) as refused:
            _expansion_drawn(
                meets,
                block,
                "sky130A",
                children,
                TestEdits(expanded=_crossed),
                label="dac",
            )
        self.assertEqual(refused.exception.stage, DrawFailure.SAID)


def _before_finish(
    draw: Callable[[], diagram_drawer.DrawnLayout],
) -> tuple[diagram_drawer.DrawnLayout, list[Shape]]:
    """What `draw` draws by the drawing program, a block without subcells,
    and its drawing as it stood before `finish`, as the program writes it on
    the same command line (`--lowered`): once what its lowering drew is
    applied and the expansion's sayings done, every shape of its cell and of
    the cells that its rows of cells placed, where they are placed, on the
    cell's nets, as the drawing step reads them (applied.rs's
    `flat_shapes`)."""
    states: list[placed_pb2.Placed] = []
    run = diagram_drawer.run_drawing

    def both(program: Path, line: Sequence[str], deadline: float | None = None) -> None:
        with tempfile.TemporaryDirectory() as directory:
            written = Path(directory) / "lowered.binpb"
            subprocess.run(
                [str(program), f"--lowered={written}", *line],
                check=True,
                capture_output=True,
            )
            states.append(placed_pb2.Placed.FromString(written.read_bytes()))
        run(program, line, deadline)

    with mock.patch.object(diagram_drawer, "run_drawing", both):
        drawn = draw()
    (state,) = states
    at = {
        p.name: Transform(p.x, p.y, p.rotation, p.mirror) for p in state.cell.placements
    }

    def rect(r: cell_pb2.Rect) -> Rect:
        return Rect(r.x0, r.y0, r.x1, r.y1)

    flat = [Shape(s.layer, rect(s.rect), s.net) for s in state.cell.shapes]
    for row_cell in state.row_cells:
        moved = at[row_cell.name]
        flat += [
            Shape(s.layer, moved.rect(rect(s.rect)), s.net) for s in row_cell.shapes
        ]
    return drawn, flat


def _sound(
    test: unittest.TestCase, drawn: diagram_drawer.DrawnLayout, before: list[Shape]
) -> None:
    """What `drawn`'s lowering drew no narrower than its layer's least width
    and no nearer another net's metal than the layout draws two nets' metal
    apart (`connectivity`), against the drawing as it stood before `finish`,
    `before` (`_before_finish`), as stick/expansion's tests measured it
    against the placement's snapshot and what the lowering drew: none of
    `finish`'s own metal, an end pad of a net that could hold a narrow piece
    of it wide among it (commit 910a9f296)."""
    routed = [shape for _, shape in drawn.lowered.shapes]
    problems = [
        *connectivity.narrow(routed, before, drawn.tech),
        *connectivity.unspaced(routed, before, drawn.tech, lambda a, b, layer: False),
    ]
    test.assertEqual([p.message for p in problems], [])


def _strap_wide(pdk: Pdk) -> Block:
    """Two diode-connected NMOS M1 and M2, their drains and gates on x and
    their sources on vss, the port."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500))
    netlist.add("M1", nmos, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build("strap_wide_drawn", [ground("vss")])


def _resistors(pdk: Pdk) -> Block:
    """Three resistors R1, from outp to mid, and R2 and R3, from mid to vss,
    on a body of vss, each 6 um long, so that the pin's 3 um across on m2 at
    their top ends stands clear of the vss strap at their bottom: each net a
    port."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(6))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    netlist.add("R2", unit, a="mid", b="vss", body="vss")
    netlist.add("R3", unit, a="mid", b="vss", body="vss")
    return netlist.build("strap_span_drawn", [out("outp"), out("mid"), ground("vss")])


def _transistors(pdk: Pdk) -> Block:
    """Two diode-connected NMOS M1 and M2 of two fingers each, their drains
    and gates on x and their sources on vss, the port: three source
    contacts in one row."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist.add("M1", nmos, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build("wire_pin_drawn", [ground("vss")])


def _resistors_parent(block: Block) -> Block:
    """The resistors' `block` placed as X1, its ports the parent's."""
    netlist = Netlist()
    netlist.add("X1", block, outp="outp", mid="mid", vss="vss")
    return netlist.build("strap_span_parent", [out("outp"), out("mid"), ground("vss")])


def _transistors_parent(block: Block) -> Block:
    """The transistors' `block` placed as X1, its port the parent's."""
    netlist = Netlist()
    netlist.add("X1", block, vss="vss")
    return netlist.build("wire_pin_parent", [ground("vss")])


@dataclass(frozen=True)
class _PinCase:
    """A child whose pin lies between columns landed among three contacts,
    and its parent: the child's block, the parent's block of it, their
    ports, the child's fixture and its parent's, the pin's net, its layer,
    the prefix of its run's pieces and vias, and the pin's width across
    where it has one of its own."""

    block: Callable[[Pdk], Block]
    placing: Callable[[Block], Block]
    ports: frozenset[str]
    child: str
    parent: str
    net: str
    layer: str
    run: str
    across: int | None


# The strap's own width, 3 um: so wide that a parent's landing on it stands
# clear of the child's own landings' pads above it.
_STRAP = _PinCase(
    _resistors,
    _resistors_parent,
    frozenset({"outp", "mid", "vss"}),
    "strap_span_drawn",
    "strap_span_parent",
    "mid",
    "m2",
    "strap.mid.chain-b/",
    3000,
)
_WIRE = _PinCase(
    _transistors,
    _transistors_parent,
    frozenset({"vss"}),
    "wire_pin_drawn",
    "wire_pin_parent",
    "vss",
    "m2",
    "t.vss/",
    None,
)


class StrapsDrawnTest(unittest.TestCase):
    """Straps and wires drawn by the drawing program from the expansion's
    fixtures, to `finish` (moved from stick/expansion's strap_wide_drawn_test
    and, at the order completion's own rule, strap_span_drawn_test, as it
    may not depend on the program; proposals/done/layout_in_rust.md, "The tests
    of the Python drawing's own state"): a strap at the wide metal's width
    and one just under it, on sky130A, whose wide metal is at least 3 um
    wide and long; and pins between columns landed among bracketed sets, on
    gf180mcuD and sky130A, landed on by parents. What the lowering drew of
    each is no narrower than its layer's least width and no nearer another
    net's metal than the layout draws them (`connectivity`)."""

    def test_a_wide_strap_keeps_the_wide_space_and_one_under_it_the_least(
        self,
    ) -> None:
        # A ground strap on m2 from a row's tap rail's end out to a column
        # beyond it, under a wire of x on the track above, which the solve
        # pulls down to it. x's metal above each strap, the pads of its
        # wire's vias, stands no nearer than the PDK's space for the strap's
        # width, 280 nm from the wide strap and 140 nm from the other, and
        # the wide strap 140 nm further, the wide space's excess over the
        # least.
        tech = Tech(pdk_testing.load("sky130A"))
        least, wide = tech.space("m2"), tech.wide_space("m2", 3000)
        self.assertEqual((least, wide, tech.wide_space("m2", 2990)), (140, 280, 0))
        gaps: dict[int, int] = {}
        for width, rule in ((3000, wide), (2990, least)):
            with self.subTest(width=width):
                found, before = _before_finish(
                    lambda: _fixture_drawn(
                        f"strap_wide_{width}",
                        _strap_wide(pdk_testing.load("sky130A")),
                        "sky130A",
                    )
                )
                _sound(self, found, before)
                shapes = found.lowered.shapes
                strap = [
                    s.rect
                    for o, s in shapes
                    if o.startswith("strap.vss.") and s.layer == "m2"
                ]
                wire = [
                    s.rect
                    for o, s in shapes
                    if o.startswith("t.x/") and s.layer == "m2"
                ]
                self.assertTrue(strap and wire, sorted({o for o, _ in shapes}))
                top = max(r.y1 for r in strap)
                self.assertEqual(max(r.y1 - r.y0 for r in strap), width)
                gap = min(r.y0 for r in wire) - top
                self.assertGreaterEqual(gap, rule)
                gaps[width] = gap
        self.assertEqual(gaps[3000] - gaps[2990], wide - least, gaps)

    def pins_between_landings(self, case: _PinCase) -> None:
        """`case`'s child, its pin one rectangle of a port, as a Python
        parent takes it, from the first of the set's vias to the last within
        the run as drawn; and its Stick parent, which lands on it and
        finishes. The order completion's rule reversed, which the drawing
        program takes no input of, is held in Rust (draw/lowering_cases'
        expansion_e1_tests.rs, `check_span_case`)."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                block = case.block(pdk)
                inner, before = _before_finish(
                    lambda: _fixture_drawn(case.child, block, name)
                )
                _sound(self, inner, before)
                pin = Instance("X1", inner.cell, Cell("parent")).pin(case.net)
                self.assertEqual(pin.layer, case.layer)
                vias = [
                    x
                    for n, x, _ in inner.lowered.points
                    if n.startswith(case.run) and n.endswith(".via")
                ]
                self.assertEqual(len(vias), 3, vias)
                self.assertLessEqual(pin.rect.x0, min(vias))
                self.assertGreaterEqual(pin.rect.x1, max(vias))
                runs = [
                    s.rect
                    for o, s in inner.lowered.shapes
                    if o.startswith(case.run) and s.layer == case.layer
                ]
                self.assertTrue(any(r.contains(pin.rect) for r in runs), runs)
                if case.across is not None:
                    self.assertEqual(pin.rect.height, case.across)
                # A Stick parent lands on it, and finishes: its strap joins
                # the child's pin, as `finish` holds each net to one piece.
                cells = ChildCells([ChildCell.of_library(inner.library, case.child)])
                outer, before = _before_finish(
                    lambda: _fixture_drawn(
                        case.parent, case.placing(block), name, cells
                    )
                )
                _sound(self, outer, before)
                self.assertEqual({p.net for p in outer.cell.pins}, case.ports)

    def test_a_straps_pin_over_three_contacts_is_one_pin_for_its_parents(
        self,
    ) -> None:
        self.pins_between_landings(_STRAP)

    def test_a_wires_pin_over_three_contacts_is_one_pin_for_its_parents(
        self,
    ) -> None:
        self.pins_between_landings(_WIRE)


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
    for flag in ("--rows-circuit", "--latch", "--half", "--place-rows"):
        parser.add_argument(flag, required=True)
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
    _Files.rows_circuit = _runfile(args.rows_circuit)
    _Files.latch = _runfile(args.latch)
    _Files.half = _runfile(args.half)
    _Files.place_rows = _runfile(args.place_rows)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
