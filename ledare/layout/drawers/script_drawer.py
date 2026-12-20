# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's procedural layout drawn in a tool's or a test's process
(`ScriptLayout`), by the same two steps as the build's actions
(ledare/layout/procedural/script_layout.py): the host, `script_layout`, as
a process of its own, and the drawing program, given `--script=` in place of
`--diagram=`, each given by its path, the drawing read back as a diagram's
is (`diagram_drawer.read_drawn`). The build names a block's procedural
layout to a tool by a reference, `script:` (`ScriptLayout.of`,
ledare/layout/references.py), given the children's cells drawn first, as a
diagram's `DiagramLayout` is.

A script with subcells is drawn so too (`drawn_by_program`): the host's plan
first, which writes each subcell's part at its level; then each level, the
deepest first, each subcell's host run and drawing; then the block's own
layout, given level 1's parts and cells; as the build draws them
(ledare/layout/layout.bzl, `_script_actions`, `_subcells_level`).

The drawers stand after stick/ and procedural/, whose steps they run, and
depend on no target of draw/, whose program their callers give them
(proposals/done/layout_in_rust.md, "Where today's files go").
"""

from __future__ import annotations

import tempfile
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from google.protobuf.message import Message

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import ChildCells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.model import part_pb2
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator


def drawn_by_program(
    host: Path,
    program: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    work: Path,
    subcell_depth: int = 1,
    deadline: float | None = None,
) -> diagram_drawer.DrawnLayout:
    """The cells' Library of the variant drawn from `script` in `variant`,
    given `children`, in `work`, by the build's steps: the host's plan
    (`planned`), at the block's `subcell_depth`, which writes each
    subcell's part at its level, each subcell's run and drawing level by
    level, the deepest first, each given its callees' parts and cells, and
    then the block's own, each drawing the drawing program's, `program`
    (diagram_drawer.py, `run_drawing`), on the command line that the build's
    action gives it (ledare/layout/layout.bzl, `_script_subcell` and
    `_script_actions`), read back from what it wrote
    (`diagram_drawer.read_drawn`), the rules that the host placed the rows
    by of its statements (`diagram_drawer.drawn_tech`): no rows are placed
    or drawn on a Python `Layout`. Each run of the host and of the drawing
    program stops at `deadline`, a tool's, in seconds of wall-clock time,
    where given (`diagram.bounded`)."""
    plan = work / "subcells"
    parts_of_level_one = work / "parts"
    script_layout.planned(
        host,
        script,
        variant,
        work,
        plan,
        subcell_depth,
        parts_of_level_one,
        deadline=deadline,
    )
    depth = f"--subcell-depth={subcell_depth}"
    written = diagram.levels(plan, subcell_depth)
    variant_words = diagram_drawer.drawing_variant(
        script,
        variant,
        diagram_drawer.parameters_text(
            variant, parameters, work / "drawing_parameters.txtpb"
        ),
    )
    child_words = diagram_drawer.children_given(children, work)
    for level in range(len(written), 0, -1):
        cells = work / f"level_{level}_cells"
        bindings_dir = work / f"level_{level}_bindings"
        below = work / f"level_{level + 1}_cells"
        below_bindings = work / f"level_{level + 1}_bindings"
        for at in written[level - 1]:
            parts = [
                plan / f"level_{level + 1}" / name / "part.binpb"
                for name in diagram.callees_of(at)
            ]
            callees = [
                f"--callee={path}|{below / path.parent.name / 'cells.binpb'}"
                for path in parts
            ]
            callee_bindings = [
                f"--callee-bindings={path.parent.name}|{below_bindings / path.parent.name / 'drawing_bindings.binpb'}"
                for path in parts
            ]
            part = part_pb2.Part.FromString((at / "part.binpb").read_bytes())
            out = work / f"subcell_{part.name}"
            out.mkdir()
            outputs = script_layout.evaluated(
                host,
                script,
                variant,
                out,
                children,
                [f"--part={at / 'part.binpb'}", *callees, depth],
                deadline=deadline,
            )
            drawn_cells = cells / part.name / "cells.binpb"
            drawn_cells.parent.mkdir(parents=True)
            drawn_bindings = bindings_dir / part.name / "drawing_bindings.binpb"
            drawn_bindings.parent.mkdir(parents=True)
            diagram_drawer.run_drawing(
                program,
                [
                    "draw",
                    *variant_words,
                    *child_words,
                    f"--part={at / 'part.binpb'}",
                    f"--declarations={outputs.declarations}",
                    f"--statements={outputs.statements}",
                    f"--rows={outputs.rows}",
                    f"--expanded={outputs.expanded}",
                    f"--cells={drawn_cells}",
                    f"--drawing={out / 'drawing.binpb'}",
                    f"--drawing-bindings={drawn_bindings}",
                    *callees,
                    *callee_bindings,
                ],
                deadline,
            )
    level_one = work / "level_1_cells"
    level_one.mkdir(exist_ok=True)
    level_one_bindings = work / "level_1_bindings"
    level_one_bindings.mkdir(exist_ok=True)
    outputs = script_layout.evaluated(
        host,
        script,
        variant,
        work,
        children,
        [
            f"--subcells={parts_of_level_one}",
            f"--subcell-cells={level_one}",
            depth,
        ],
        deadline=deadline,
    )
    drawn = work / "drawn"
    drawn.mkdir()
    diagram_drawer.run_drawing(
        program,
        [
            "draw",
            *variant_words,
            f"--subcells={parts_of_level_one}",
            f"--subcell-cells={level_one}",
            f"--subcell-bindings={level_one_bindings}",
            f"--declarations={outputs.declarations}",
            f"--statements={outputs.statements}",
            f"--rows={outputs.rows}",
            f"--expanded={outputs.expanded}",
            *diagram_drawer.block_outputs(drawn, choices=False),
            *child_words,
        ],
        deadline,
    )
    return diagram_drawer.read_drawn(
        drawn,
        block,
        diagram_drawer.drawn_tech(pdk, outputs.statements),
        outputs.rows,
        None,
        outputs.expanded,
        choices=None,
    )


# The reference's prefix, by which ledare/layout/references.py tells a
# procedural layout's reference from a diagram's.
PREFIX = "script:"


# The reference's fields, in its order.
_FIELDS = (
    "generator",
    "block",
    "script",
    "descriptors",
    "pdks",
    "host",
    "draw",
    "subcell_depth",
)


@dataclass
class ScriptLayout:
    """A block's procedural layout drawn in a tool's or a test's process
    (`child_cells.Drawer`):
    `schematic`, the block's schematic generator, `script`, the script and
    its schema, `host`, the host's program, and `draw_program`, the drawing
    program. It writes the variant's files from the schematic and the
    parameters and runs the build's two steps on them, its drawings the
    drawing program's, as the build's actions draw it (`drawn_by_program`):
    its cell (`__call__`) and its drawing read back from what the program
    wrote (`draw`, `drawn`, a `diagram_drawer.DrawnLayout`). A script that
    places blocks, in its rows of cells, is given their cells, as a
    diagram's `DiagramLayout` is (`child_cells.drawn`, which draws them
    first in the process). Cells are cached by the parameters, the Pdk's
    identity and the children's cells, as a diagram's are."""

    schematic: Generator[Any]
    script: diagram.Diagram
    host: Path
    # The block's `subcell_depth`, the levels of its script's subcells,
    # which the host's plan holds them to (`ledare_block`).
    subcell_depth: int = 1
    # The drawing program, `draw` (ledare/layout/draw), which `__call__`
    # runs as the build's drawing actions do; None where only `draw`,
    # `drawn` and `written` are called.
    draw_program: Path | None = None
    # A tool's deadline, in seconds of wall-clock time, of each run of the
    # host and of the drawing program, which every drawing holds to, so that
    # a tool that draws a parent bounds its children's drawings too; None,
    # unbounded, as a test's.
    deadline: float | None = None
    _cache: dict[tuple[bytes, int, bytes], tuple[Pdk, Cell]] = field(
        default_factory=dict, repr=False, compare=False
    )

    @property
    def name(self) -> str:
        """The script's name, which errors name."""
        return f"{self.script.block}'s {self.script.name}"

    @staticmethod
    def of(reference: str, locate: Callable[[str], Path] = Path) -> ScriptLayout:
        """The layout that `reference` names, as the build writes it
        (ledare/ledare.bzl, `_drawer_reference`): `script:` and then
        `field=value` pairs joined by `;`, its generator file's path, its
        label, its script's and its descriptor set's paths, its PDKs,
        joined by commas, the host's path and the
        drawing program's, each path found by `locate`, as a test's
        runfiles find their rlocation paths, and the block's
        `subcell_depth`, the levels of its script's subcells, which it
        draws as the build does. A ValueError where it isn't one."""
        if not reference.startswith(PREFIX):
            raise ValueError(f"{reference} is no procedural layout's")
        given: dict[str, str] = {}
        for pair in reference.removeprefix(PREFIX).split(";"):
            key, equals, value = pair.partition("=")
            if not equals or key not in _FIELDS or key in given:
                raise ValueError(f"{reference}: {pair!r} is no field of it")
            given[key] = value
        if set(given) != set(_FIELDS):
            missing = ", ".join(f for f in _FIELDS if f not in given)
            raise ValueError(f"{reference} lacks {missing}")
        depth = given["subcell_depth"]
        if not depth.isdigit():
            raise ValueError(
                f"{reference}: subcell_depth={depth} is no number of levels"
            )
        return ScriptLayout(
            diagram_drawer.schematic_generator(given["generator"], locate),
            diagram.Diagram(
                locate(given["script"]),
                locate(given["descriptors"]),
                tuple(given["pdks"].split(",")),
                given["block"],
                script=True,
            ),
            locate(given["host"]),
            int(depth),
            locate(given["draw"]),
        )

    def __call__(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, given `children`, by
        the drawing program, as the build's actions draw it (`library`),
        once for each set of children's cells: every call is checked as
        `draw` checks it, a drawn cell or not."""
        self._check(self.schematic(parameters, pdk), pdk, children)
        key = (
            parameters.SerializeToString(deterministic=True),
            id(pdk),
            diagram_drawer.children_digest(children),
        )
        entry = self._cache.get(key)
        if entry is None:
            entry = (pdk, from_library(self.library(parameters, pdk, children)))
            self._cache[key] = entry
        return entry[1]

    def library(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> cell_pb2.Library:
        """The cells' Library drawn afresh from the script at `parameters`
        on `pdk`, given `children`, as `drawn` draws it."""
        return self.drawn(parameters, pdk, children).library

    def draw(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> diagram_drawer.DrawnLayout:
        """The layout drawn afresh from the script at `parameters` on
        `pdk`, and finished, given `children`, the cells of the blocks that
        its schematic places, as `drawn` draws it: a LayoutError, naming
        what to pass, for a schematic that places blocks without the cells
        of each of their modules."""
        return self.drawn(parameters, pdk, children)

    def written(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> script_layout.Written:
        """What the host writes of the script at `parameters` on `pdk`,
        given `children`, read, the build's first step alone, without the
        drawing: for a tool or a test that reads the script's rows,
        statements or graph, as the double tail's parity test reads them, or
        draws them itself. A ScriptError where the host refuses the
        variant, as it refuses a script with subcells, whose block's run
        places the cells that their drawings draw (`drawn`)."""
        block = self.schematic(parameters, pdk)
        self._check(block, pdk, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            return script_layout.evaluated(
                self.host, self.script, variant, work, children
            ).read()

    def drawn(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> diagram_drawer.DrawnLayout:
        """The layout drawn afresh by the build's two steps, the drawing
        program's drawings among them, and read back from what it wrote
        (`drawn_by_program`): its subcells first, level by level, then the
        block, as the build's actions draw them, at the block's
        `subcell_depth`, with the host's `Expanded` and what the lowering
        drew of the block's own layout, for a tool or a test that reads the
        routing or inspects the routes. A LayoutError where it has no
        drawing program."""
        if self.draw_program is None:
            raise LayoutError(
                f"{self.script.block}: a procedural layout is drawn in a tool's "
                "process by the drawing program, which it lacks: give "
                "`draw_program`, //ledare/layout/draw:draw, as the block's "
                "reference does"
            )
        block = self.schematic(parameters, pdk)
        self._check(block, pdk, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            return drawn_by_program(
                self.host,
                self.draw_program,
                self.script,
                variant,
                block,
                pdk,
                children,
                parameters,
                work,
                self.subcell_depth,
                self.deadline,
            )

    def _check(self, block: Block, pdk: Pdk, children: ChildCells | None) -> None:
        """A LayoutError, naming what to pass, where `children` lack the
        cells of a module that `block` places (`diagram_drawer.missing_children`)
        or violate child field bindings, checked interface contracts, or PDK
        rules digests (`diagram_drawer.validate_child_bindings`)."""
        missing = diagram_drawer.missing_children(block, children)
        if missing:
            raise LayoutError(
                f"{self.script.block}: {block.name} places {', '.join(missing)}, "
                "whose cells a procedural layout drawn in a tool's process is "
                "given, as the build gives its actions the cells that the "
                "children's layout actions drew: pass `children`, the children's "
                "cells drawn first (ledare.layout.child_cells.drawn, by the layouts "
                "of the children that the block's target declares)"
            )
        diagram_drawer.validate_child_bindings(block, pdk, children)
