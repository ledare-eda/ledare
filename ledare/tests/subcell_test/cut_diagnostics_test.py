# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block with subcells says where a step of its own layout fails after
its front end (stick_format.md, "Subcells"): its own layout's derived source,
which those steps read, holds none of its diagram's lines where they stand in
the diagram, so the build names it `layout`, as a subcell's derived source is
named by its def, and its steps name it and a line of it, quoting the line,
never the diagram at a line that holds another statement
(ledare/layout/stick/diagram.py, `declarations`).

On `cut`'s own files on gf180mcuD, as its actions give them: the build's
derived source of its own layout is `layout`; cut.stk with a wire of its own
layout on m1, which lands on a subcell's pin on m3, which the expansion
refuses, run through the build's declarations and expansion steps
(`stick_steps`) as the actions run them, on the rows that the build placed of the same
declarations, and through Stick's programs alone, `stick_declarations`
writing the derived source under its name and `stick_expand` naming it by
its file; cut.stk with the tracks over a subcell in reverse, which its
drawing step's lowering refuses, its rows placed by `place_rows` and drawn
by the drawing program, as the build's action draws them; and
cut.stk with a subcell's rail pinned onto its row, which the subcell's own
drawing's lowering refuses, and with a gap below 0 stated there, pinned or
at the least, which its rows refuse, each through its chain's steps as the
build's level runs them, its drawing the drawing program's, and through a
tool's drawing in its process, by the program too (`drawn_by_program`),
naming the subcell's derived source. And what those places stand on: cut.stk with a
line added to its note, whose subcells' files and expansions, each place
among them, are the build's, byte for byte.

    cut_diagnostics_test --diagram=<rlocation> ... --stick <rlocation>...
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block

ARGUMENTS = argparse.Namespace()

# The wire of cut's own layout that the test moves to m1, below the m3 of the
# subcell `ringed`'s pin of g, where it lands.
_WIRE = 't_ag := track(wire(net("g"), contacts(a), g_col, layer = "m4")),'


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    assert found is not None, rlocation
    return Path(found)


def _built(suffix: str) -> Path:
    """The file or directory of cut's `name_gf180mcuD_stick` that ends with
    `suffix`."""
    found = [p for p in ARGUMENTS.stick if p.endswith(suffix)]
    assert len(found) == 1, (suffix, ARGUMENTS.stick)
    return _located(found[0])


def _parameters_text(work: Path) -> Path:
    """The `# proto-message:` header file that `stick_steps`, `place_rows`,
    and `draw` read as `--parameters-text`."""
    path = work / "parameters_message.txtpb"
    if not path.exists():
        path.write_text(f"# proto-message: {ARGUMENTS.message}\n")
    return path


def _common(work: Path, path: Path) -> list[str]:
    """The flags that each of the build's steps takes of the diagram at
    `path` and the variant, as cut's actions give them."""
    return [
        "--block=//ledare/tests/subcell_test:cut",
        "--variant=cut",
        "--pdk=gf180mcuD",
        f"--diagram={path}",
        f"--descriptors={_located(ARGUMENTS.descriptors)}",
        "--pdks=gf180mcuD,sky130A",
        f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
        f"--parameters-text={_parameters_text(work)}",
        f"--parameters={_located(ARGUMENTS.parameters)}",
        f"--circuit-in={_located(ARGUMENTS.circuit)}",
        f"--images={_located(ARGUMENTS.images)}",
        f"--pdk-descriptor={_located(ARGUMENTS.pdk_descriptor)}",
    ]


class DiagnosticsTest(unittest.TestCase):
    def test_the_blocks_own_derived_source_is_named_layout(self) -> None:
        """The build names cut's own layout's derived source `layout`, as
        it isn't the diagram, whose subcells and note it leaves out."""
        source = _built("_stick_source")
        self.assertEqual([p.name for p in source.iterdir()], [diagram.ROOT])
        self.assertNotEqual(
            (source / diagram.ROOT).read_bytes(),
            _located(ARGUMENTS.diagram).read_bytes(),
        )

    def test_a_refusal_of_its_own_layout_names_its_derived_source(self) -> None:
        """The expansion's refusal of a wire of cut's own layout names
        `layout` and the line of its derived source that holds the wire,
        and quotes it, where cut.stk holds a line of a subcell's; and the
        step says that it is the diagram's own layout that fails."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            self.assertEqual(text.count(_WIRE), 1)
            edited = work / "cut.stk"
            edited.write_text(text.replace(_WIRE, _WIRE.replace('"m4"', '"m1"')))
            declarations = work / "declarations.binpb"
            source = work / "source"
            code, _ = _steps(
                [
                    "declarations",
                    *_common(work, edited),
                    f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
                    f"--output={declarations}",
                    f"--statements={work / 'statements.binpb'}",
                    "--subcell-depth=1",
                    f"--subcells={work / 'subcells'}",
                    f"--parts={work / 'parts'}",
                    f"--source={source}",
                ]
            )
            self.assertEqual(code, 0)
            self.assertEqual([p.name for p in source.iterdir()], [diagram.ROOT])
            # A wire's layer is no row's: the rows that the build placed are
            # those of these declarations.
            self.assertEqual(
                declarations.read_bytes(),
                _built("_stick_declarations.binpb").read_bytes(),
            )
            code, message = _steps(
                [
                    "expand",
                    *_common(work, source),
                    f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
                    f"--rows={_built('_stick_rows.binpb')}",
                    f"--output={work / 'expanded.binpb'}",
                    f"--text={work / 'expanded.txt'}",
                    f"--subcells={_built('_stick_parts')}",
                ]
            )
            self.assertEqual(code, 1)
            derived = (source / diagram.ROOT).read_text().splitlines()
            wire = _WIRE.replace('"m4"', '"m1"')
            line = next(i for i, t in enumerate(derived, 1) if t.strip() == wire)
            self.assertIn(
                "can't be drawn from its stick diagram's own layout, apart from its "
                "subcells (step expand)",
                message,
            )
            self.assertIn(
                f'layout:{line}:54: `a`\'s pins of "g" are on m3, above the layer of '
                'the wire of "g" on `t_ag`, m1',
                message,
            )
            self.assertIn(f"\n{derived[line - 1]}\n", message)
            self.assertNotIn("cut.stk:", message)
            # The diagram's own line of that number is another statement's,
            # which naming the diagram there would have cited.
            self.assertNotEqual(text.splitlines()[line - 1].strip(), wire)

    def test_stick_s_programs_alone_name_its_derived_source(self) -> None:
        """Stick's programs, run as a tool runs them without the build's
        steps: `stick_declarations` writes cut's own layout's derived source
        under the name that its sources give it, `layout`, into the
        directory `--source`, and `stick_expand`, which names a derived
        source by its file, refuses the wire on m1 at a line of `layout`,
        never of cut.stk."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            edited = work / "cut.stk"
            edited.write_text(text.replace(_WIRE, _WIRE.replace('"m4"', '"m1"')))
            source = work / "source"
            ran = _program(
                "stick_declarations",
                edited,
                f"--output={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
                f"--subcells={work / 'subcells'}",
                f"--source={source}",
            )
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            self.assertEqual([p.name for p in source.iterdir()], [diagram.ROOT])
            derived = source / diagram.ROOT
            ran = _program(
                "stick_expand",
                derived,
                f"--rows={_built('_stick_rows.binpb')}",
                f"--output={work / 'expanded.binpb'}",
                f"--subcells={_built('_stick_parts')}",
            )
            self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
            wire = _WIRE.replace('"m4"', '"m1"')
            line = next(
                i
                for i, t in enumerate(derived.read_text().splitlines(), 1)
                if t.strip() == wire
            )
            self.assertIn(f'layout:{line}:54: `a`\'s pins of "g"', ran.stdout)
            self.assertNotIn("cut.stk:", ran.stdout)

    def test_a_conflict_of_its_own_layouts_lowering_names_its_derived_source(
        self,
    ) -> None:
        """cut's tracks over `a` in reverse, which land on its pins of d at
        its bottom and of g at its top: its front end and its rows' and
        expansion's steps accept them, and its drawing step's lowering
        refuses them, naming each thing of its own layout's at a line of
        `layout`, which it quotes, never of cut.stk, and saying that it is
        the diagram's own layout that fails."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            # The tracks over `a` in reverse, g's lowest: its pins of d
            # stand at its bottom, and of g at its top.
            tracks = [
                'track(wire(net("g"), contacts(a), g_col, layer = "m4"))',
                'track(wire(net("d"), d_col, contacts(a), layer = "m4"))',
            ]
            for track in tracks:
                self.assertEqual(text.count(track), 1)
            edited = work / "cut.stk"
            edited.write_text(
                text.replace(tracks[0], "SWAP")
                .replace(tracks[1], tracks[0])
                .replace("SWAP", tracks[1])
            )
            source, parts = work / "source", work / "parts"
            declarations, statements = (
                work / "declarations.binpb",
                work / "statements.binpb",
            )
            code, _ = _steps(
                [
                    "declarations",
                    *_common(work, edited),
                    f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
                    f"--output={declarations}",
                    f"--statements={statements}",
                    "--subcell-depth=1",
                    f"--subcells={work / 'subcells'}",
                    f"--parts={parts}",
                    f"--source={source}",
                ]
            )
            self.assertEqual(code, 0)
            cells = _built("_stick_level_1_cells")
            rows = work / "rows.binpb"
            placed = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    "--block=//ledare/tests/subcell_test:cut",
                    "--pdk=gf180mcuD",
                    f"--diagram={edited}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={_parameters_text(work)}",
                    f"--parameters={_located(ARGUMENTS.parameters)}",
                    f"--circuit={_located(ARGUMENTS.circuit)}",
                    f"--pdk-descriptor={_located(ARGUMENTS.pdk_descriptor)}",
                    f"--declarations={declarations}",
                    f"--statements={statements}",
                    f"--subcells={parts}",
                    f"--subcell-cells={cells}",
                    f"--output={rows}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(placed.returncode, 0, placed.stdout + placed.stderr)
            expanded = work / "expanded.binpb"
            code, _ = _steps(
                [
                    "expand",
                    *_common(work, source),
                    f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
                    f"--rows={rows}",
                    f"--output={expanded}",
                    f"--text={work / 'expanded.txt'}",
                    f"--subcells={parts}",
                ]
            )
            self.assertEqual(code, 0)
            drawn = _drawing(
                [
                    *_common(work, source),
                    f"--declarations={declarations}",
                    f"--statements={statements}",
                    f"--rows={rows}",
                    f"--expanded={expanded}",
                    f"--subcells={parts}",
                    f"--subcell-cells={cells}",
                    *(
                        f"--{output}={work / output}"
                        for output in (
                            "gds",
                            "cells",
                            "drawing",
                            "drawn-circuit",
                            "circuit",
                        )
                    ),
                ]
            )
            self.assertEqual(drawn.returncode, 1, drawn.stderr)
            message = drawn.stderr
            self.assertIn(
                "can't be drawn from its stick diagram's own layout, apart from its "
                "subcells (step draw)",
                message,
            )
            self.assertIn("Where the diagram writes them:\nlayout:", message)
            self.assertNotIn("cut.stk:", message)

    def test_a_lowering_failure_of_a_subcell_names_its_derived_source(self) -> None:
        """`ringed`'s rail pinned onto its row, too near for the track of g
        between them: its chain's steps, as the build's level runs them,
        place its rows of its part and expand its derived source, and its
        own drawing's lowering refuses it, naming each thing of the def's at
        a line of its derived source, `ringed`, which it quotes, never of
        cut.stk, the row's metal and the ring's rail, which only the
        lowering's order completion names, among them at their bands'
        definitions; with the room that it needs said by the def's statement
        that pins the gap, at its line; and saying that it is the subcell
        that fails. The tool's drawing in its process (`drawn_by_program`)
        says the same, the drawing program's refusal."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            edited = _ringed_with(work, "exact_gap(ring_top, m, 0)")
            failed, message = _subcell_chain(work, edited)
            self.assertEqual(failed, "draw")
            self.assertIn(
                "can't be drawn from its stick diagram's subcell ringed (step draw)",
                message,
            )
            source = work / "subcells" / "level_1" / "ringed" / "source.stk"
            words = message.split("\n", 1)[1].rstrip("\n")
            in_process = _in_process(work, edited)
            self.assertIsInstance(in_process, diagram_drawer.DrawingRefused)
            self.assertEqual(str(in_process), words)
            for said in (message, words):
                self.assertIn("Where the diagram writes them:\nringed:", said)
                self.assertNotIn("cut.stk:", said)
                for name, band in (
                    ("metal.m.d", "m := row("),
                    ("native.ring_top.rail", "ring_top := rail("),
                ):
                    at = _at(source, band)
                    self.assertIn(f"{name} ({at})", said)
                    self.assertIn(f"{at}: {name}: ", said)
                statement = "exact_gap(ring_top, m, 0)"
                self.assertIn(f"\n{_at(source, statement)}: {statement}: ", said)
                self.assertNotIn("rows' gaps=", said)
            # Each place's line is the derived source's, which it quotes.
            lines = source.read_text().splitlines()
            cited = re.findall(r"^ringed:(\d+):\d+: .*\n(.*)$", message, re.MULTILINE)
            self.assertTrue(cited, message)
            for line, quoted in cited:
                self.assertEqual(lines[int(line) - 1], quoted)

    def test_a_rows_refusal_of_a_subcell_names_its_derived_source(self) -> None:
        """`ringed`'s rail stated a gap of -1 nm above its row, which the
        rows' placement refuses: its rows' step, as the build's level runs
        it, names the subcell by its def and the gap at the line of the
        subcell's derived source that states it (`StatedGap.source`), never
        cut.stk, whose path the step is given; and the tool's drawing in its
        process (`drawn_by_program`) alike, which places the rows in the
        process. Of cut's `ringed` at level 1,
        and of cut_nested's, at level 2, as each level's chain places its
        subcells' rows alike."""
        for level in (1, 2):
            with self.subTest(level=level):
                self._refused_at_its_statement(
                    level,
                    "exact_gap(ring_top, m, -1)",
                    "place_rows gaps must be nonnegative integer nanometres",
                )

    def test_a_gap_at_least_below_0_of_a_subcell_names_its_statement(self) -> None:
        """`ringed`'s rail stated a gap at least -1 nm above its row, which
        the rows refuse as they decode it, before they place (`AtLeast`):
        named alike at its statement's line, by the rows' step, which the
        rows' crate decodes (rows/messages.rs, `gaps_declared`), and by the
        tool's drawing in its process, which Python's placement decodes
        first (rows/from_message.py, `_gap`). At levels 1 and 2."""
        for level in (1, 2):
            with self.subTest(level=level):
                self._refused_at_its_statement(
                    level,
                    "least_gap(ring_top, m, -1)",
                    "at_least(-1): a gap is nonnegative integer nanometres",
                )

    def _refused_at_its_statement(self, level: int, statement: str, words: str) -> None:
        """`ringed` at `level` with `statement`, a gap that the rows refuse
        with `words`: refused by its chain's rows step and by its drawing in
        the test's process alike, at the statement's line of the subcell's
        derived source."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            edited = _ringed_with(work, statement, nested=level == 2)
            failed, message = _subcell_chain(work, edited, level)
            self.assertEqual(failed, "rows")
            source = work / "subcells" / f"level_{level}" / "ringed" / "source.stk"
            line = _at(source, statement).rsplit(":", 1)[0]
            gap = f"{line}: {words}"
            self.assertIn(
                "can't be drawn from its stick diagram's subcell ringed (step rows)",
                message,
            )
            self.assertIn(
                "the rows that its stick diagram's subcell ringed declares can't be placed",
                message,
            )
            self.assertIn(gap, message)
            self.assertIn("-1", message)
            self.assertNotIn("cut.stk", message)
            self.assertNotIn("cut_nested.stk", message)
            in_process = _in_process(work, edited, level)
            assert isinstance(in_process, diagram.DiagramError), in_process
            self.assertEqual(
                (in_process.stage, in_process.subcell), ("placement", "ringed")
            )
            self.assertIn(
                "the rows that its stick diagram's subcell ringed declares can't be placed",
                str(in_process),
            )
            self.assertIn(gap, str(in_process))
            self.assertNotIn("cut.stk", str(in_process))
            self.assertNotIn("cut_nested.stk", str(in_process))


# The gap that cut's `ringed` states, which the cases write over.
_GAP = "least_gap(ring_top, m, 0)"


def _ringed_with(work: Path, statement: str, nested: bool = False) -> Path:
    """cut.stk with `statement` in place of `ringed`'s gap's, `_GAP`, saved
    in `work`; or, `nested`, cut_nested.stk with it among the statements of
    its `ringed`, a subcell of level 2, which states no gap."""
    if nested:
        text = _located(ARGUMENTS.nested).read_text()
        statements = '            single_cuts([net("d"), net("g"), net("s")]),\n        ],\n    )\n\n\ndef held():'
        assert text.count(statements) == 1
        edited = work / "cut_nested.stk"
        edited.write_text(
            text.replace(statements, f"            {statement},\n" + statements)
        )
        return edited
    text = _located(ARGUMENTS.diagram).read_text()
    assert text.count(_GAP) == 1
    edited = work / "cut.stk"
    edited.write_text(text.replace(_GAP, statement))
    return edited


def _at(source: Path, start: str) -> str:
    """`ringed:line:column` of the first line of `source`, a subcell's
    derived source, whose text starts with `start`, at that start, as the
    diagnostics name a place."""
    for line, text in enumerate(source.read_text().splitlines(), 1):
        if text.strip().startswith(start):
            return f"ringed:{line}:{len(text) - len(text.lstrip()) + 1}"
    raise AssertionError(f"{source} has no line that starts with {start}")


def _subcell_chain(work: Path, edited: Path, level: int = 1) -> tuple[str, str]:
    """`edited`, cut.stk changed, through the front end and `ringed`'s
    chain's steps, as the build's level runs them: its rows placed of its
    part by `place_rows`, its derived source expanded by `stick_steps`
    and drawn by the drawing program; of `ringed` at `level`, 2 of
    cut_nested.stk, at
    the depth that it needs. Of the first step that fails, its name,
    "rows", "expand" or "draw", and what it printed; ("", "") where none
    does."""
    subcells = work / "subcells"
    code, _ = _steps(
        [
            "declarations",
            *_common(work, edited),
            f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
            f"--output={work / 'declarations.binpb'}",
            f"--statements={work / 'statements.binpb'}",
            f"--subcell-depth={level}",
            f"--subcells={subcells}",
            f"--parts={work / 'parts'}",
            f"--source={work / 'source'}",
        ]
    )
    assert code == 0
    ringed = subcells / f"level_{level}" / "ringed"
    source, part = ringed / "source.stk", ringed / "part.binpb"
    rows = work / "rows.binpb"
    placed = subprocess.run(
        [
            str(_located(ARGUMENTS.place_rows)),
            "--block=//ledare/tests/subcell_test:cut",
            "--pdk=gf180mcuD",
            f"--diagram={edited}",
            f"--descriptors={_located(ARGUMENTS.descriptors)}",
            f"--parameters-text={_parameters_text(work)}",
            f"--parameters={_located(ARGUMENTS.parameters)}",
            f"--circuit={_located(ARGUMENTS.circuit)}",
            f"--pdk-descriptor={_located(ARGUMENTS.pdk_descriptor)}",
            f"--declarations={ringed / 'declarations.binpb'}",
            f"--statements={ringed / 'rows_statements.binpb'}",
            f"--part={part}",
            f"--output={rows}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if placed.returncode:
        assert placed.returncode == 1, placed.stdout + placed.stderr
        return "rows", placed.stderr
    expanded = work / "expanded.binpb"
    common = [*_common(work, source), f"--part={part}"]
    code, said = _steps(
        [
            "expand",
            *common,
            f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
            f"--rows={rows}",
            f"--output={expanded}",
            f"--text={work / 'expanded.txt'}",
        ]
    )
    if code:
        return "expand", said
    drawn = _drawing(
        [
            *common,
            f"--declarations={ringed / 'declarations.binpb'}",
            f"--statements={ringed / 'rows_statements.binpb'}",
            f"--rows={rows}",
            f"--expanded={expanded}",
            f"--cells={work / 'cells.binpb'}",
            f"--drawing={work / 'drawing.binpb'}",
        ]
    )
    if drawn.returncode:
        return "draw", drawn.stderr
    return "", ""


def _child_cells(block: Block) -> ChildCells:
    """The cells of the blocks that `block` places, X1's, as the build's
    drawing of the subcell `held`, which places it, holds them beside its
    own (`Layout.cell.library`), as its child's own layout action drew
    them, which the build gives its steps: each module's cell, and with it
    the other cells of that Library but held's."""
    held = cell_pb2.Library.FromString(
        (_built("_stick_level_1_cells") / "held" / "cells.binpb").read_bytes()
    )
    modules = {b.name for b in block.blocks.values()}
    rest = [c for c in held.cells if c.name != held.top]
    return ChildCells(
        [
            ChildCell.of_library(
                cell_pb2.Library(pdk=held.pdk, top=c.name, cells=rest),
                f"{c.name} as the build's drawing of held holds it",
            )
            for c in held.cells
            if c.name in modules
        ]
    )


def _in_process(work: Path, edited: Path, depth: int = 1) -> BaseException | None:
    """What `edited`, cut.stk changed, raises drawn in the test's process
    as a tool draws it (`diagram_drawer.drawn_by_program`), each subcell level by
    level, then the block, by the drawing program, of the variant's built
    files, its child X1's
    cells those that its own layout action drew, as the build's drawing of
    `held` holds them (`_child_cells`), at the subcells' `depth`; None where
    it draws."""
    message = ARGUMENTS.message
    descriptors = _located(ARGUMENTS.descriptors)
    variant = diagram.Variant(
        "cut",
        "gf180mcuD",
        message,
        _located(ARGUMENTS.parameters),
        _located(ARGUMENTS.circuit),
        _located(ARGUMENTS.images),
        _located(ARGUMENTS.pdk_descriptor),
    )
    process = work / "in_process"
    process.mkdir()
    block = Block.of_package(
        circuit_pb2.Package.FromString(variant.circuit.read_bytes())
    )
    try:
        diagram_drawer.drawn_by_program(
            diagram.Programs(
                _located(ARGUMENTS.stick_declarations),
                _located(ARGUMENTS.stick_expand),
                _located(ARGUMENTS.pdk_descriptors),
                _located(ARGUMENTS.draw),
            ),
            diagram.Diagram(
                edited,
                descriptors,
                ("gf180mcuD", "sky130A"),
                "//ledare/tests/subcell_test:cut",
            ),
            variant,
            block,
            Pdk(pdk_pb2.Pdk.FromString(variant.descriptor.read_bytes())),
            _child_cells(block),
            diagram.parameters_of(
                descriptors, message, variant.parameters.read_bytes()
            ),
            process,
            depth,
        )
    except ValueError as error:
        return error
    return None


class IsolationTest(unittest.TestCase):
    def test_a_notes_edit_leaves_each_defs_expansion_the_same_bytes(self) -> None:
        """cut.stk with a line added to its note, above its defs, which moves
        every line of `ringed` and `held` in the file: the front end writes
        each def's derived source, declarations, statements and part as the
        build wrote them, `ringed`'s gap's statement's place among its
        declarations (`StatedGap.source`), at its derived source's line, and
        each def's expansion on the rows that the
        build placed of them is the build's, byte for byte, its provenance,
        every rows' object's among it, and its index's frames, their
        declared names and their definitions' ranges, among it, as a def's
        steps take its derived source's lines, not the file's: so its
        drawing, of the same inputs, stays cached."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            note = "    of cells of the block's own layout, whose tracks join their pins over them on m4.\n"
            self.assertEqual(text.count(note), 1)
            noted = text.replace(
                note,
                note
                + "    A line of the note's alone, which no derived source holds.\n",
            )
            edited = work / "cut.stk"
            edited.write_text(noted)
            subcells = work / "subcells"
            code, _ = _steps(
                [
                    "declarations",
                    *_common(work, edited),
                    f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
                    f"--output={work / 'declarations.binpb'}",
                    f"--statements={work / 'statements.binpb'}",
                    "--subcell-depth=1",
                    f"--subcells={subcells}",
                    f"--parts={work / 'parts'}",
                    f"--source={work / 'source'}",
                ]
            )
            self.assertEqual(code, 0)
            built = _built("_stick_subcells") / "level_1"
            level = _built("_stick_level_1_work")
            defs = sorted(p.name for p in built.iterdir())
            self.assertEqual(defs, ["held", "ringed"])
            for name in defs:
                with self.subTest(subcell=name):
                    ours = subcells / "level_1" / name
                    for file in (
                        "source.stk",
                        "declarations.binpb",
                        "rows_statements.binpb",
                        "part.binpb",
                    ):
                        self.assertEqual(
                            (ours / file).read_bytes(),
                            (built / name / file).read_bytes(),
                            file,
                        )
                    declared = Declarations.FromString(
                        (ours / "declarations.binpb").read_bytes()
                    )
                    if name == "ringed":
                        # The gap below the ring's top rail, `_GAP`, at its
                        # statement's line; the one below M1's row, which no
                        # statement states, at none.
                        at = _at(ours / "source.stk", _GAP).rsplit(":", 1)[0]
                        (frame,) = declared.frames
                        top, below = frame.gaps
                        self.assertEqual(
                            (top.WhichOneof("gap"), top.at_least, top.source),
                            ("at_least", 0, at),
                        )
                        self.assertEqual(below.source, "")
                    output = work / f"{name}_expanded.binpb"
                    code, _ = _steps(
                        [
                            "expand",
                            *_common(work, ours / "source.stk"),
                            f"--part={ours / 'part.binpb'}",
                            f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
                            f"--rows={level / name / 'rows.binpb'}",
                            f"--output={output}",
                            f"--text={work / f'{name}_expanded.txt'}",
                        ]
                    )
                    self.assertEqual(code, 0)
                    self.assertEqual(
                        output.read_bytes(),
                        (level / name / "expanded.binpb").read_bytes(),
                    )
                    # Its rows' objects among its places, at its derived
                    # source's lines, which the text names by the subcell.
                    said = (work / f"{name}_expanded.txt").read_text()
                    self.assertIn(f": {name}:", said)
                    self.assertIn("as the rows place it", said)


def _variant() -> str:
    """The variant's `--variant`, as Stick's programs take it."""
    files = (
        ARGUMENTS.parameters,
        ARGUMENTS.circuit,
        ARGUMENTS.images,
        ARGUMENTS.pdk_descriptor,
    )
    return "--variant=cut:gf180mcuD:" + ":".join(str(_located(f)) for f in files)


def _program(flag: str, diagram: Path, *flags: str) -> subprocess.CompletedProcess[str]:
    """Stick's program `flag` names on `diagram` in the variant, with
    `flags` after its own, as the build's steps run it."""
    return subprocess.run(
        [
            str(_located(getattr(ARGUMENTS, flag))),
            f"--diagram={diagram}",
            f"--descriptors={_located(ARGUMENTS.descriptors)}",
            "--message=ledare.tests.subcell_test.CutParameters",
            "--pdks=gf180mcuD,sky130A",
            f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
            _variant(),
            *flags,
        ],
        capture_output=True,
        text=True,
        check=False,
    )


def _steps(words: Sequence[str]) -> tuple[int, str]:
    """`stick_steps`, the build's declarations and expansion steps, on
    `words`, as the build's actions run it: its exit status and what it
    printed to its error output, stick_layout's words."""
    ran = subprocess.run(
        [str(_located(ARGUMENTS.stick_steps)), *words],
        capture_output=True,
        text=True,
        check=False,
    )
    return ran.returncode, ran.stderr


def _drawing(flags: Sequence[str]) -> subprocess.CompletedProcess[str]:
    """The drawing program's `draw` on `flags`, as the build's drawing
    action runs it, what it prints to its error output the Python step's
    words."""
    return subprocess.run(
        [str(_located(ARGUMENTS.draw)), "draw", *flags],
        capture_output=True,
        text=True,
        check=False,
    )


def _main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--diagram",
        "--descriptors",
        "--message",
        "--parameters",
        "--circuit",
        "--images",
        "--pdk-descriptor",
        "--pdk-descriptors",
        "--stick-declarations",
        "--stick-expand",
        "--stick-steps",
        "--place-rows",
        "--draw",
        "--nested",
    ):
        parser.add_argument(flag, required=True)
    # What cut's `name_gf180mcuD_stick` holds, its steps' outputs.
    parser.add_argument("--stick", nargs="+", required=True)
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
