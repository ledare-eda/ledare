"""What fill_pattern_test.py needs of the fill on the PDKs' own generators,
as fill_testing.rs holds it for fill_generators_test.rs: a block's plan as
the fill reads it (`Plan`), and a drawn library filled by the fill's
program, run as the layout's fill action runs it, of cells and a circuit
that state each block's plan (`filled`), read back with gdstk, a check of
what the program wrote apart from its own reading of GDS."""

from __future__ import annotations

import subprocess
import tempfile
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout import gds as gds_lib

# The fill's program, by its path in the runfiles.
PROGRAM = "_main/ledare/layout/fill/fill_program"


@dataclass(frozen=True)
class Plan:
    """How a block's cell is filled: the layers that it leaves open, and
    whether its fill is mirrored across its axis, and across its middle row
    too (fill.rs's `Plan`)."""

    open: frozenset[str] = frozenset()
    mirrored: bool = False
    across_middle: bool = False


def _cell(top: gdstk.Cell, name: str) -> gdstk.Cell:
    """The cell `name`: `top`, or one that it places, at any depth."""
    if top.name == name:
        return top
    (found,) = [c for c in top.dependencies(True) if c.name == name]
    assert isinstance(found, gdstk.Cell)
    return found


def stated(
    top: gdstk.Cell, planned: Mapping[str, Plan]
) -> tuple[cell_pb2.Library, circuit_pb2.Package]:
    """Cells and a circuit that state `planned`, each block's plan, as the
    fill reads them: each block a cell that places the blocks under it,
    leaves open its plan's layers and, mirrored across its middle row, is
    drawn top to bottom; and a module that declares a symmetric pair where
    its plan is mirrored."""
    library = cell_pb2.Library(top=top.name)
    package = circuit_pb2.Package(top=top.name)
    for name, plan in sorted(planned.items()):
        children = sorted(
            {c.name for c in _cell(top, name).dependencies(True) if c.name in planned}
        )
        geometry = cell_pb2.Geometry(
            placements=[
                cell_pb2.Placement(name=f"X{k}", cell=child)
                for k, child in enumerate(children)
            ],
            top_to_bottom=plan.across_middle,
        )
        if plan.open:
            geometry.open_layers.add(layers=sorted(plan.open), why="the test's")
        library.cells.add(name=name, geometry=geometry)
        module = package.modules.add(name=name)
        module.netlist.SetInParent()
        if plan.mirrored:
            module.netlist.intents.add(symmetry=circuit_pb2.SymmetryPair(a="L", b="R"))
    return library, package


def filled(
    top: gdstk.Cell,
    planned: Mapping[str, Plan],
    pdk: str,
    klayout: Path,
    magic: Path,
) -> gdstk.Library:
    """`top`, and what it places, filled on `pdk` by the fill's program, as
    `planned` says, by `klayout` and `magic`, read back by gdstk; an
    AssertionError of the program's words where it fails."""
    files = runfiles.Create()
    program = files.Rlocation(PROGRAM) if files is not None else None
    assert program is not None, f"{PROGRAM} is not in the runfiles"
    library, package = stated(top, planned)
    with tempfile.TemporaryDirectory() as directory:
        at = Path(directory)
        drawn = gdstk.Library(unit=gds_lib.UNIT, precision=gds_lib.PRECISION)
        drawn.add(top, *top.dependencies(True))
        drawn.write_gds(str(at / "drawn.gds"), timestamp=gds_lib.TIMESTAMP)
        (at / "cells.binpb").write_bytes(library.SerializeToString())
        (at / "circuit.binpb").write_bytes(package.SerializeToString())
        done = subprocess.run(
            [
                program,
                f"--drawn={at / 'drawn.gds'}",
                f"--cells={at / 'cells.binpb'}",
                f"--circuit={at / 'circuit.binpb'}",
                f"--pdk={pdk}",
                f"--klayout={klayout}",
                f"--magic={magic}",
                f"--gds={at / 'out.gds'}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        assert done.returncode == 0, done.stderr
        return gdstk.read_gds(str(at / "out.gds"), unit=gds_lib.UNIT)
