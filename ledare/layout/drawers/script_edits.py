# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A procedural layout drawn by the build's steps in a test's process, as
`ScriptLayout.drawn` draws it (script_drawer.py, `drawn_by_program`), with
a test's edits of the files that one step hands the next
(drawers/diagram_edits.py's `TestEdits`): the rows' declarations that the host
wrote, edited, and the rows placed again from them in the process, as
the drawing program places them again (diagram_drawer.py's `placed_rows`, the
rows' Rust, no Python `Layout`), since the host placed them at the gaps that the
script gave; and statements added to the `Expanded` that the drawing
program states. The host's `Expanded` stays as it wrote it, of the rows at
the script's gaps, as the derived gaps' test drew the double tail's script,
which writes it alike at any, reading where its rows stand across alone.
It adds no input to the drawing program, which reads the edited files as it
reads the build's.

A testonly library, so that no block's build can depend on it; of a layout
without subcells alone, refused else, as no test that edits draws one."""

from __future__ import annotations

import tempfile
from pathlib import Path

from google.protobuf.message import Message

from ledare.layout.child_cells import ChildCells
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.drawers.diagram_edits import (
    TestEdits,
    declarations_edited,
    expanded_edited,
    no_subcells,
)
from ledare.layout.errors import LayoutError
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.pdk.pdk import Pdk


def drawn_with_test_edits(
    drawer: script_drawer.ScriptLayout,
    parameters: Message,
    pdk: Pdk,
    edits: TestEdits,
    children: ChildCells | None = None,
) -> diagram_drawer.DrawnLayout:
    """`drawer`'s layout at `parameters` on `pdk`, given `children`, drawn
    as `ScriptLayout.drawn` draws one without subcells, by the build's
    steps, the drawing program's drawing among them, and read back from what
    it wrote, with `edits` (`TestEdits`): the host's declarations edited,
    the rows placed again from them in the process (`diagram_drawer.placed_rows`) and the
    drawing program given both, and the statements before the `Expanded`'s.
    A LayoutError, as `drawn`'s, of a drawer with no drawing program, and of
    subcells (`no_subcells`)."""
    script = drawer.script
    if drawer.draw_program is None:
        raise LayoutError(f"{script.block}: a test's edits need the drawing program")
    block = drawer.schematic(parameters, pdk)
    missing = diagram_drawer.missing_children(block, children)
    if missing:
        raise LayoutError(
            f"{script.block}: {block.name} places {', '.join(missing)}, whose cells "
            "a test's edited drawing is given: pass `children`"
        )
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(
            block, pdk, parameters, work, drawer.schematic.name
        )
        plan = work / "subcells"
        parts = work / "parts"
        script_layout.planned(
            drawer.host, script, variant, work, plan, drawer.subcell_depth, parts
        )
        no_subcells(diagram.levels(plan, drawer.subcell_depth), script.block)
        variant_words = diagram_drawer.drawing_variant(
            script,
            variant,
            diagram_drawer.parameters_text(
                variant, parameters, work / "drawing_parameters.txtpb"
            ),
        )
        child_words = diagram_drawer.children_given(children, work)
        level_one = work / "level_1_cells"
        level_one.mkdir()
        outputs = script_layout.evaluated(
            drawer.host,
            script,
            variant,
            work,
            children,
            [
                f"--subcells={parts}",
                f"--subcell-cells={level_one}",
                f"--subcell-depth={drawer.subcell_depth}",
            ],
        )
        declarations_edited(outputs.declarations, edits)
        rows = work / "placed_rows.binpb"
        placed = diagram_drawer.placed_rows(
            script,
            variant,
            outputs.declarations,
            outputs.statements,
            rows,
            children,
            subcells=diagram.subcells(parts, level_one),
        )
        expanded_edited(outputs.expanded, edits)
        drawn = work / "drawn"
        drawn.mkdir()
        diagram_drawer.run_drawing(
            drawer.draw_program,
            [
                "draw",
                *variant_words,
                f"--subcells={parts}",
                f"--subcell-cells={level_one}",
                f"--declarations={outputs.declarations}",
                f"--statements={outputs.statements}",
                f"--rows={rows}",
                f"--expanded={outputs.expanded}",
                *diagram_drawer.block_outputs(drawn, choices=False),
                *child_words,
            ],
        )
        return diagram_drawer.read_drawn(
            drawn,
            block,
            diagram_drawer.drawn_tech(pdk, outputs.statements),
            rows,
            placed,
            outputs.expanded,
            choices=None,
        )
