# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's procedural layout host steps run in a tool's or a test's process
(proposals/done/procedural_layouts.md, step 4; decisions/routing.md, "A
block's procedural layout is drawn by two build actions, ..." and "A tool
that draws a diagram block at parameters that no target declares runs the
same steps in its process, ...").

A leaf block's BUILD names its procedural layout, a Starlark script
(`ledare_block(layout = "<block>.stk.star")`), and the build draws each
declared variant on each of its PDKs in two actions (ledare/layout/
layout.bzl, `_script_actions`): the host's, `script_layout`, a program of
Rust's, which evaluates the script in the variant and writes the rows'
declarations, the statements that they draw by, the rows placed and the
`Expanded`; and the drawing, the drawing program's (ledare/layout/draw),
given `--script=` in place of `--diagram=`.

A tool or a test that draws the block at parameters that no target
declares, as a sweep does, or a child of a Python parent there, runs the
same two steps in its process, the host as a process of its own, through
`ScriptLayout` (ledare/layout/drawers/script_drawer.py), which the build
names to it by a reference, `script:` (`ScriptLayout.of`,
ledare/layout/references.py), given the children's cells drawn first, as a
diagram's `DiagramLayout` is. This module holds the host's steps that the
drawer runs (`evaluated`, `planned`), the outputs it reads (`Outputs`,
`Written`), `ScriptError`, and `name_of`.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format

from ledare.layout.child_cells import ChildCells, effective_target_label
from ledare.layout.errors import LayoutError
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2


class ScriptError(LayoutError):
    """A procedural layout that its host refuses in a variant: its errors at
    the script's places, as the host prints them (`diagnostics`), each with
    its line, carets and callers."""

    def __init__(self, block: str, diagnostics: str) -> None:
        self.diagnostics = diagnostics
        super().__init__(
            f"{block}: its procedural layout fails in the variant:\n"
            f"{diagnostics.rstrip()}"
        )


@dataclass(frozen=True)
class Outputs:
    """What the host wrote of a variant that the drawing reads, by their
    paths: the rows' declarations, the statements that they draw by, the
    rows placed and the `Expanded`, in binary."""

    declarations: Path
    statements: Path
    rows: Path
    expanded: Path

    def read(self) -> Written:
        """The outputs, read as their messages."""
        return Written(
            Declarations.FromString(self.declarations.read_bytes()),
            Statements.FromString(self.statements.read_bytes()),
            Rows.FromString(self.rows.read_bytes()),
            expansion_pb2.Expanded.FromString(self.expanded.read_bytes()),
        )


@dataclass(frozen=True)
class Written:
    """What the host wrote of a variant, read (`Outputs.read`): the rows'
    declarations, the statements that they draw by, the rows placed and
    the `Expanded`."""

    declarations: Declarations
    statements: Statements
    rows: Rows
    expanded: expansion_pb2.Expanded


def name_of(script: diagram.Diagram) -> str:
    """The path that the host names `script` by in its errors, as the
    build's action names it, the script's in the source tree: its block's
    package and its file's name, `blocks/x/x.stk.star`, wherever a tool
    finds it."""
    package = script.block.partition("//")[2].partition(":")[0]
    return f"{package}/{script.name}" if package else script.name


def _hosted(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    children: ChildCells | None,
    flags: Sequence[str],
    deadline: float | None = None,
) -> None:
    """`host` run on `script` in `variant`, as `evaluated` runs it, with
    `flags` after the inputs: the parameters as text and each child's cells
    written into `work`, a ScriptError at exit 1 and a RuntimeError at
    exit 2; stopped at `deadline`, a tool's, in seconds of wall-clock time,
    where given, a `diagram.Stopped` (`diagram.bounded`)."""
    parameters_text = work / "parameters.txtpb"
    message = diagram.parameters_of(
        script.descriptors, variant.message, variant.parameters.read_bytes()
    )
    # The header that names the message, as the build writes it at the head
    # of every block's parameters, which the host reads the message's name
    # from, and the parameters as text, as they are in binary.
    parameters_text.write_text(
        f"# proto-message: {variant.message}\n" + text_format.MessageToString(message)
    )
    cells: list[str] = []
    child_list = list(children or ())
    for k, child in enumerate(child_list):
        path = work / f"child_{k}_cells.binpb"
        path.write_bytes(child.library.SerializeToString(deterministic=True))
        cells.append(f"--cells={path}")
    has_bindings = any(
        child.field is not None
        or child.physical_interface is not None
        or child.expected_identity is not None
        for child in child_list
    )
    if has_bindings:
        for k, child in enumerate(child_list):
            field_name = child.field or ""
            target_label = effective_target_label(child) or child.source.removesuffix(
                "'s layout"
            )
            if child.physical_interface is not None:
                if child.expected_identity is None:
                    raise LayoutError(
                        f"{target_label}: a child's physical interface requires a "
                        "producer-supplied expected_identity"
                    )
                if "|" in str(work):
                    raise LayoutError(
                        f"{work}: checked child bindings are written here for the script "
                        "host, whose `--child-binding` paths hold no `|`: draw in a "
                        "directory whose path holds none"
                    )
                iface_path = work / f"child_{k}_interface.binpb"
                iface_path.write_bytes(
                    child.physical_interface.SerializeToString(deterministic=True)
                )
                expected_path = work / f"child_{k}_expected_identity.binpb"
                expected_path.write_bytes(
                    child.expected_identity.SerializeToString(deterministic=True)
                )
                cells.append(
                    f"--child-binding=checked|{field_name}|{iface_path}|{expected_path}|{target_label}"
                )
            else:
                cells.append(f"--child-binding=legacy|{field_name}|{target_label}")
    bindings_flag = (
        [f"--schematic-bindings={variant.bindings}"]
        if variant.bindings is not None
        else []
    )
    ran = diagram.bounded(
        [
            str(host),
            f"--script={script.path}",
            f"--name={name_of(script)}",
            f"--descriptors={script.descriptors}",
            f"--parameters-text={parameters_text}",
            f"--parameters={variant.parameters}",
            f"--circuit={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            *bindings_flag,
            *flags,
            *cells,
        ],
        deadline,
        f"`{host.name}` on {script.path.name}",
    )
    if ran.returncode == 1:
        raise ScriptError(script.block, ran.stdout)
    if ran.returncode:
        raise RuntimeError(f"{host.name} on {script.path}: {ran.stderr}")


def evaluated(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    children: ChildCells | None = None,
    cut: Sequence[str] = (),
    deadline: float | None = None,
) -> Outputs:
    """`script`, a procedural layout's (`script.script`), evaluated in
    `variant` by `host`, the host's program, `script_layout`, as the build's
    action runs it, given the cells of `children`, which its rows of cells
    place, each written into `work` for its `--cells`, its outputs written
    into `work`: a ScriptError with the script's errors at their places
    where the host refuses it (exit 1), a RuntimeError where its inputs
    don't read (exit 2). `cut` are the host's flags of the cut that the run
    draws, of a script with subcells: a subcell's `--part` and its
    `--callee`s, or the block's `--subcells` and `--subcell-cells`, with the
    block's `--subcell-depth` (script_layout.rs). A tool's `deadline` stops
    the host there (`_hosted`)."""
    outputs = Outputs(
        work / "declarations.binpb",
        work / "rows_statements.binpb",
        work / "rows.binpb",
        work / "expanded.binpb",
    )
    _hosted(
        host,
        script,
        variant,
        work,
        children,
        [
            f"--declarations={outputs.declarations}",
            f"--rows-statements={outputs.statements}",
            f"--rows={outputs.rows}",
            f"--expanded={outputs.expanded}",
            f"--text={work / 'outputs.txt'}",
            *cut,
        ],
        deadline,
    )
    return outputs


def planned(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    directory: Path,
    subcell_depth: int,
    parts: Path | None = None,
    deadline: float | None = None,
) -> None:
    """The plan of `script`'s subcells in `variant` written into
    `directory` by `host` (`--plan`), at the block's `subcell_depth`, as
    Stick's front end writes a diagram's: each subcell's part and its calls,
    `level_<k>/<subcell>/part.binpb` and `call.<callee>`, none for a script
    without subcells (procedural_layouts.md, "Subcells"); and level 1's
    parts apart into `parts`, where given (`--parts`), as the build's plan
    writes them for the block's own steps. A ScriptError where the host
    refuses its call tree, as `evaluated`, and a tool's `deadline` stops the
    host there (`_hosted`)."""
    _hosted(
        host,
        script,
        variant,
        work,
        None,
        [
            f"--plan={directory}",
            f"--subcell-depth={subcell_depth}",
            *([f"--parts={parts}"] if parts is not None else []),
        ],
        deadline,
    )
