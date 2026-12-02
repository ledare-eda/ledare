# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The current mirror (blocks/current_mirror) as a specimen of native
placement and the routing that a stick diagram states.

The block's own layout, drawn from its diagram
(blocks/current_mirror/current_mirror.stk), and a variant of the diagram
that the block doesn't draw: its output collected on m3 rather than m2,
the diagram changed in memory, over the block's schematic and placement,
at the block's parameters (`params`), from its parameters library. Each is
drawn in the test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the files that the
test's arguments give (`Files.parse`).
"""

from __future__ import annotations

import argparse
import tempfile
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

from python.runfiles import runfiles

from blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ledare import block as block_lib
from ledare.layout import golden_pb2
from ledare.layout.cell import Cell
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.lowering.rows import Rows
from ledare.layout.stick import diagram
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block

CURRENT_MIRROR = block_lib.load("//blocks/current_mirror:current_mirror")
current_mirror = CURRENT_MIRROR.generator

BLOCK = "//blocks/current_mirror:current_mirror"

# The diagram's output collector, and the variant's on m3.
COLLECTOR = 't_iout := track(wire("iout", contacts(mirror, "iout"), pin = True)),'
COLLECTOR_M3 = (
    't_iout := track(wire("iout", contacts(mirror, "iout"), layer = "m3", pin = True)),'
)

LAYERS: tuple[Literal["m2", "m3"], ...] = ("m2", "m3")


# The block's processes.
PROCESSES = CURRENT_MIRROR.processes


def params(pdk: str) -> CurrentMirrorParameters:
    """The block's parameters on `pdk`, one of PROCESSES."""
    return CURRENT_MIRROR.parameters(pdk, CurrentMirrorParameters)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class Files:
    """The block's diagram, the descriptors of its code's protos and
    Stick's programs, which draw it."""

    diagram: Path
    descriptors: Path
    programs: diagram.Programs

    @staticmethod
    def parse(argv: Sequence[str]) -> tuple[Files, list[str]]:
        """The files that `argv` gives by their rlocation paths,
        `--diagram`, `--descriptors`, `--stick-declarations`,
        `--stick-expand`, `--pdk-descriptors` and `--draw`, and the rest of
        `argv`."""
        p = argparse.ArgumentParser(add_help=False)
        for flag in (
            "--diagram",
            "--descriptors",
            "--stick-declarations",
            "--stick-expand",
            "--pdk-descriptors",
            "--draw",
        ):
            p.add_argument(flag, required=True)
        args, rest = p.parse_known_args(argv)
        return (
            Files(
                _runfile(args.diagram),
                _runfile(args.descriptors),
                diagram.Programs(
                    _runfile(args.stick_declarations),
                    _runfile(args.stick_expand),
                    _runfile(args.pdk_descriptors),
                    _runfile(args.draw),
                ),
            ),
            rest,
        )


def text(files: Files, layer: Literal["m2", "m3"] = "m2") -> str:
    """The block's diagram, with its output collected on `layer`."""
    written = files.diagram.read_text()
    assert written.count(COLLECTOR) == 1, COLLECTOR
    return written if layer == "m2" else written.replace(COLLECTOR, COLLECTOR_M3)


@dataclass(frozen=True)
class Case:
    """The mirror drawn by the drawing program: its block, its cell, the
    rows as the program drew them, in the lowering's own types, what it drew
    of each transistor, its fingers, and the rows' description, as the
    Drawing holds them; and the Drawing that the program wrote of it, a
    golden's entry."""

    block: Block
    cell: Cell
    native: Rows
    fingers: dict[str, int]
    description: str
    drawing: golden_pb2.Drawing


def build(
    files: Files,
    pdk: Pdk,
    p: CurrentMirrorParameters,
    *,
    layer: Literal["m2", "m3"] = "m2",
) -> Case:
    """The mirror drawn from `p`: the block's own layout, or with its output
    on m3, from the diagram so changed, saved under its name."""
    path = files.diagram
    if layer == "m3":
        path = Path(tempfile.mkdtemp()) / "current_mirror.stk"
        path.write_text(text(files, layer))
    drawn = diagram_drawer.DiagramLayout(
        current_mirror,
        diagram.Diagram(path, files.descriptors, tuple(PROCESSES), BLOCK),
        files.programs,
    ).draw(p, pdk)
    assert drawn.rows is not None
    return Case(
        drawn.schematic,
        drawn.cell,
        drawn.rows,
        drawn.fingers,
        drawn.describe(),
        drawn.drawing,
    )
