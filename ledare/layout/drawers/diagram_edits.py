# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A stick diagram's layout drawn by the build's steps in a test's process,
as `DiagramLayout.drawn` draws it (diagram_drawer.py, `drawn_by_program`), with a
test's edits of the files that one step hands the next (`TestEdits`): the
rows' declarations before the rows are placed, and statements added to the
`Expanded` that the drawing program states. For the tests that patched the
Python drawing's own placement and stated on its `Layout`, which edit the
program's data instead (proposals/done/layout_in_rust.md, "The tests of the
Python drawing's own state"): the rows' gaps pinned
(routing/derived_gaps.py's `pinned_declarations`) and the lowering's
choices stated (`chosen`). It adds no input to the drawing program, which
reads the edited files as it reads the build's.

A testonly library, so that no block's build can depend on it; of a layout
without subcells alone, refused else, as no test that edits draws one."""

from __future__ import annotations

import tempfile
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import Message

from ledare.layout.child_cells import ChildCells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Stated
from ledare.layout.statements_messages import message_of
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk.pdk import Pdk


@dataclass(frozen=True)
class TestEdits:
    """What a test edits of the files that the build's steps hand on:
    `declarations`, of the rows' declarations as the front end or the host
    wrote them, edited before the rows are placed and given to the drawing
    program as edited, None to keep them; and `statements`, stated once the
    rows are placed and before the layout's own, as the Python's tests
    stated them on its `Layout` as its placement returned: put before the
    `Expanded`'s statements, which the drawing program states. They are
    statements of the graph's things, as a lowering's choices pinned are
    (routing/pins.py, `pinning`: rooms at their vias, orders, sides): one
    that the rows read too, as a net's single cuts, which its gates' heads
    keep, would change the rows that the program places past the pins of
    the `Expanded`, which the lowering refuses, as the drawing program
    states the `Expanded`'s statements with the rows' own; and `expanded`,
    of the `Expanded` that the expansion wrote, edited before the
    statements are put in, as distances added to its graph, None to keep
    it."""

    declarations: Callable[[Declarations], Declarations] | None = None
    statements: Sequence[Stated] = ()
    expanded: Callable[[expansion_pb2.Expanded], expansion_pb2.Expanded] | None = None


def declarations_edited(path: Path, edits: TestEdits) -> None:
    """The rows' declarations at `path` edited as `edits` says, in place."""
    if edits.declarations is not None:
        declared = Declarations.FromString(path.read_bytes())
        path.write_bytes(edits.declarations(declared).SerializeToString())


def expanded_edited(path: Path, edits: TestEdits) -> None:
    """The `Expanded` at `path` edited as `edits` says, then with its
    statements before its own, in place."""
    if edits.expanded is None and not edits.statements:
        return
    expanded = expansion_pb2.Expanded.FromString(path.read_bytes())
    if edits.expanded is not None:
        expanded = edits.expanded(expanded)
    own = list(expanded.statements)
    del expanded.statements[:]
    expanded.statements.extend(message_of(s) for s in edits.statements)
    expanded.statements.extend(own)
    path.write_bytes(expanded.SerializeToString())


def no_subcells(levels: Sequence[Sequence[Path]], block: str) -> None:
    """A LayoutError where the front end or the host wrote subcells, whose
    steps a test's edits don't reach."""
    if any(levels):
        raise LayoutError(
            f"{block}: a layout drawn with a test's edits has no subcells, whose "
            "own steps the edits don't reach"
        )


def drawn_with_test_edits(
    drawer: diagram_drawer.DiagramLayout,
    parameters: Message,
    pdk: Pdk,
    edits: TestEdits,
    children: ChildCells | None = None,
    limits: Limits | None = None,
) -> diagram_drawer.DrawnLayout:
    """`drawer`'s layout at `parameters` on `pdk`, given `children`, drawn
    as `DiagramLayout.drawn` draws one without subcells, by the build's
    steps, the drawing program's drawing among them, and read back from what
    it wrote, with `edits` (`TestEdits`): the declarations edited after the
    front end wrote them, before the rows are placed in the process and
    the drawing program is given them, and the statements before the
    `Expanded`'s; its lowering at `limits`, a build's where None
    (`diagram_drawer.limit_words`). A LayoutError, as `drawn`'s, of a
    fixture's edited layout, of children missing and of a drawer with no
    drawing program, and of subcells (`no_subcells`)."""
    programs, stick = drawer.programs, drawer.diagram
    if drawer.edited:
        raise LayoutError(diagram_drawer.edited_refusal(stick.block, pdk.name))
    if programs.draw is None:
        raise LayoutError(f"{stick.block}: a test's edits need the drawing program")
    block = drawer.schematic(parameters, pdk)
    missing = diagram_drawer.missing_children(block, children)
    if missing:
        raise LayoutError(
            f"{stick.block}: {block.name} places {', '.join(missing)}, whose cells "
            "a test's edited drawing is given: pass `children`"
        )
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(
            block, pdk, parameters, work, drawer.schematic.name
        )
        given = diagram.Subcells(work / "subcells", work / "parts", work / "source")
        declared, statements = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(
            programs,
            stick,
            variant,
            declared,
            statements,
            drawer.subcell_depth,
            given,
        )
        no_subcells(diagram.levels(given.directory, drawer.subcell_depth), stick.block)
        declarations_edited(declared, edits)
        variant_words = diagram_drawer.drawing_variant(
            stick,
            variant,
            diagram_drawer.parameters_text(
                variant, parameters, work / "parameters.txtpb"
            ),
            programs,
        )
        child_words = diagram_drawer.children_given(children, work)
        level_one = work / "level_1_cells"
        level_one.mkdir()
        own = diagram.Diagram(
            diagram.derived_source(given.source),
            stick.descriptors,
            stick.pdks,
            stick.block,
        )
        rows = work / "rows.binpb"
        placed = diagram_drawer.placed_rows(
            stick,
            variant,
            declared,
            statements,
            rows,
            children,
            subcells=diagram.subcells(given.parts, level_one),
        )
        expanded = work / "expanded.binpb"
        diagram.expand(programs, own, variant, rows, expanded, subcells=given.parts)
        expanded_edited(expanded, edits)
        drawn = work / "drawn"
        drawn.mkdir()
        diagram_drawer.run_drawing(
            programs.draw,
            [
                "draw",
                *variant_words,
                f"--diagram={given.source}",
                f"--declarations={declared}",
                f"--statements={statements}",
                f"--subcells={given.parts}",
                f"--subcell-cells={level_one}",
                f"--rows={rows}",
                f"--expanded={expanded}",
                *diagram_drawer.block_outputs(drawn),
                *child_words,
                *diagram_drawer.limit_words(limits),
            ],
        )
        return diagram_drawer.read_drawn(
            drawn,
            block,
            diagram_drawer.drawn_tech(pdk, statements),
            rows,
            placed,
            expanded,
            [],
        )
