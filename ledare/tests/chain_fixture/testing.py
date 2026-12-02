# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The shared chain of two stages as Ledare's tests read it: what its
build wrote on each process (`built`), its built parameters there, from
its parameters library (`parameters`), and its diagram and its stage's,
drawn in the test's process as a sweep draws a variant
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), at those parameters or
at others (`draw`).

The files' paths in the runfiles and the layouts' references are those
that the build gives them (`built_files`, BUILD.bazel): each reference the
one that it writes of the block's layout (`<name>_<pdk>_layout_reference`),
which names the diagram, its descriptors, Stick's programs and the drawing
program."""

from __future__ import annotations

import functools
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout import child_cells
from ledare.layout.drawers.diagram_drawer import DiagramLayout, DrawnLayout
from ledare.pdk import pdk as pdk_lib
from ledare.tests.chain_fixture import built_files
from ledare.tests.chain_fixture.chain_fixture_pb2 import ChainParameters

CHAIN = block_lib.load("//ledare/tests/chain_fixture:chain")

PDKS = tuple(CHAIN.processes)


def runfile(rlocation: str) -> Path:
    """The file at `rlocation` in the runfiles."""
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class Built:
    """What the build wrote of one of the fixture's blocks on a process:
    its layout action's cells (a binary Library), circuit (a binary
    Package) and golden Drawing, its filled GDS, which its checks read,
    LVS's netlist, and its schematic's circuit, which the schematic's own
    action wrote."""

    cells: Path
    circuit: Path
    drawing: Path
    gds: Path
    spice: Path
    schematic_circuit: Path


def built(block: str, pdk: str) -> Built:
    """What the build wrote of `block`, "chain", "stage" or "stage_x2", on
    `pdk`."""

    def written(output: str) -> Path:
        return runfile(built_files.FILES[f"{block}_{pdk}{output}"])

    return Built(
        cells=written("_cells.binpb"),
        circuit=written("_circuit.binpb"),
        drawing=written("_drawing.binpb"),
        gds=written(".gds"),
        spice=written(".spice"),
        schematic_circuit=written("_schematic_circuit.binpb"),
    )


def parameters(pdk: str) -> ChainParameters:
    """The chain's built parameters on `pdk`: its stages 2 and 1 um wide,
    filled in from their targets."""
    return CHAIN.parameters(pdk, ChainParameters)


@functools.cache
def chain_layout() -> DiagramLayout:
    """The chain's layout, its stick diagram (chain.stk): one object, whose
    cache of drawn cells every test of a process shares."""
    return DiagramLayout.of(built_files.CHAIN_LAYOUT, runfile)


@functools.cache
def stage_layout() -> DiagramLayout:
    """The stage's layout, its stick diagram (stage.stk), which the
    chain's targets both lay out by: one object, as `chain_layout`."""
    return DiagramLayout.of(built_files.STAGE_LAYOUT, runfile)


def draw(pdk: pdk_lib.Pdk, p: ChainParameters | None = None) -> DrawnLayout:
    """The chain drawn afresh and finished from its diagram at `p` on
    `pdk`, by default at its built parameters, by the drawing program, its
    stages drawn first from theirs (`child_cells.drawn`)."""
    layout = chain_layout()
    given = p if p is not None else parameters(pdk.name)
    return layout.draw(
        given,
        pdk,
        child_cells.drawn(layout.schematic(given, pdk), pdk, [stage_layout()]),
    )
