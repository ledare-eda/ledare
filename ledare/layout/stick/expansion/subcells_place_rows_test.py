# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Subcell rows placed by the `stick_declarations` and `place_rows` programs
(stick_format.md, "Subcells"), with no Python `Layout`:

- `place_rows` carries the subcell's part and cells (`PlaceRequest.subcells`)
  for the block, and none for the subcell's own rows (`--part`, on the block's
  whole circuit);
- children's cells given in another order change the request's bytes but place
  the same rows byte for byte;
- `place_rows --part` places a subcell's rows without the block's own stated
  pins, which refuse the block's rows without `--part`.

The block is the rows' fixture's top (rows/testdata/cells_circuit.txtpb):
X1, drawn apart in `first`, whose cell is X1's unit at its origin, its pins
X1's on the layout's nets, as its own drawing would draw it; and X2, X3 and
X4 in the block's own row below.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, layout_test_pb2
from ledare.layout.rows import placement_pb2

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"
# Parameters that state the block's pins (layout_test.proto).
PINNED = "ledare.layout_test.Pinned"
PDK = "sky130A"

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}


def _file(flag: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return path


def _package() -> circuit_pb2.Package:
    """rows/testdata/cells_circuit.txtpb with `top` as top module."""
    package = text_format.Parse(
        Path(_file("--circuit")).read_text(), circuit_pb2.Package()
    )
    package.top = "top"
    return package


def _libraries() -> list[cell_pb2.Library]:
    """The children's cells, rows/testdata/cells.txtpb's double, with unit,
    and unit's and wide's own, on the test's PDK."""
    double = text_format.Parse(Path(_file("--cells")).read_text(), cell_pb2.Library())
    double.pdk = PDK
    found = [double]
    for name in ("unit", "wide"):
        alone = cell_pb2.Library(pdk=PDK, top=name)
        alone.cells.extend(c for c in double.cells if c.name == name)
        found.append(alone)
    return found


def _first(unit: cell_pb2.Library, package: circuit_pb2.Package) -> cell_pb2.Library:
    """`first`'s cells, as its own drawing would draw them: X1's unit at
    its origin, the unit's pins its own on the layout's nets that top joins
    X1's ports to."""
    joins = {
        c.port: c.net
        for m in package.modules
        if m.name == "top"
        for x in m.netlist.instances
        if x.name == "X1"
        for c in x.connections
    }
    (cell,) = unit.cells
    top = cell_pb2.Cell(name="top/first")
    top.geometry.placements.add(name="X1", cell="unit")
    for pin in cell.geometry.pins:
        top.geometry.pins.add(net=joins[pin.net], layer=pin.layer, rect=pin.rect)
    return cell_pb2.Library(cells=[top, cell], top="top/first", pdk=PDK)


class SubcellsPlaceRowsTest(unittest.TestCase):
    # What `place_rows` placed of the subcell and of the block.
    first_request: bytes
    request: bytes
    rows: bytes
    # The block's placed with its children's cells given in reverse.
    reversed_request: bytes
    reversed_rows: bytes
    # The subcell's rows placed by the binary at parameters that state a
    # pin at 0.0005 um, without `--part` and with it.
    pinned: tuple[subprocess.CompletedProcess[str], subprocess.CompletedProcess[str]]

    @classmethod
    def setUpClass(cls) -> None:
        package = _package()
        libraries = _libraries()
        with tempfile.TemporaryDirectory() as temporary:
            work = Path(temporary)
            circuit = work / "circuit.binpb"
            circuit.write_bytes(package.SerializeToString())
            (work / "images.binpb").write_bytes(b"")
            (work / "parameters.binpb").write_bytes(b"")
            (work / "parameters.txtpb").write_text(
                "# proto-file: ledare/layout/stick/expansion/expansion_test.proto\n"
                f"# proto-message: {PARAMETERS}\n"
            )
            files = [work / f"{n}.binpb" for n in ("parameters", "circuit", "images")]
            variant = ":".join(["fixture", PDK, *map(str, files), _file("--pdk")])
            subcells = work / "subcells"
            subprocess.run(
                [
                    _file("--stick_declarations"),
                    f"--diagram={_file('--diagram')}",
                    f"--descriptors={_file('--descriptors')}",
                    f"--message={PARAMETERS}",
                    "--pdks=gf180mcuD,sky130A",
                    f"--pdk-descriptors={_file('--pdk-descriptors')}",
                    f"--variant={variant}",
                    f"--output={work / 'declarations.binpb'}",
                    f"--statements={work / 'statements.binpb'}",
                    f"--subcells={subcells}",
                    f"--source={work / 'source'}",
                ],
                check=True,
            )
            cells: list[str] = []
            for k, library in enumerate([libraries[1], libraries[0], libraries[2]]):
                path = work / f"cells{k}.binpb"
                path.write_bytes(library.SerializeToString())
                cells.append(f"--cells={path}")
            unit = libraries[1]
            (work / "unit.binpb").write_bytes(unit.SerializeToString())
            drawn = work / "drawn" / "first"
            drawn.mkdir(parents=True)
            (drawn / "cells.binpb").write_bytes(
                _first(unit, package).SerializeToString()
            )

            def place_rows(name: str, *flags: str) -> tuple[bytes, bytes]:
                rows, request = work / f"{name}_rows.binpb", work / f"{name}.binpb"
                subprocess.run(
                    [
                        _file("--place_rows"),
                        "--block=top",
                        f"--pdk={PDK}",
                        "--diagram=subcells.stk",
                        f"--descriptors={_file('--descriptors')}",
                        f"--parameters-text={work / 'parameters.txtpb'}",
                        f"--parameters={work / 'parameters.binpb'}",
                        f"--circuit={circuit}",
                        f"--pdk-descriptor={_file('--pdk')}",
                        *flags,
                        f"--output={rows}",
                        f"--request={request}",
                    ],
                    check=True,
                )
                return request.read_bytes(), rows.read_bytes()

            level = subcells / "level_1" / "first"
            cls.first_request, _ = place_rows(
                "first",
                f"--declarations={level / 'declarations.binpb'}",
                f"--statements={level / 'rows_statements.binpb'}",
                f"--cells={work / 'unit.binpb'}",
                f"--part={level / 'part.binpb'}",
            )
            # The subcell's rows through the binary, of parameters that state
            # a pin of the block's at 0.0005 um, no whole number of nm.
            pinned = text_format.Parse(
                'pins { port: "in" at { um: 0.0005 } }', layout_test_pb2.Pinned()
            )
            (work / "pinned.binpb").write_bytes(pinned.SerializeToString())
            (work / "pinned.txtpb").write_text(
                "# proto-file: ledare/layout/layout_test.proto\n"
                f"# proto-message: {PINNED}\n"
            )

            def pinned_rows(*flags: str) -> subprocess.CompletedProcess[str]:
                return subprocess.run(
                    [
                        _file("--place_rows"),
                        "--block=top",
                        f"--pdk={PDK}",
                        "--diagram=subcells.stk",
                        f"--descriptors={_file('--stated')}",
                        f"--parameters-text={work / 'pinned.txtpb'}",
                        f"--parameters={work / 'pinned.binpb'}",
                        f"--circuit={circuit}",
                        f"--pdk-descriptor={_file('--pdk')}",
                        f"--declarations={level / 'declarations.binpb'}",
                        f"--statements={level / 'rows_statements.binpb'}",
                        f"--cells={work / 'unit.binpb'}",
                        *flags,
                        f"--output={work / 'pinned_rows.binpb'}",
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )

            cls.pinned = (
                pinned_rows(),
                pinned_rows(f"--part={level / 'part.binpb'}"),
            )
            cls.request, cls.rows = place_rows(
                "block",
                f"--declarations={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
                *cells,
                f"--subcells={subcells}",
                f"--subcell-cells={work / 'drawn'}",
            )
            cls.reversed_request, cls.reversed_rows = place_rows(
                "reversed",
                f"--declarations={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
                *reversed(cells),
                f"--subcells={subcells}",
                f"--subcell-cells={work / 'drawn'}",
            )

    def test_the_request_carries_the_subcells_part_and_cells(self) -> None:
        request = placement_pb2.PlaceRequest.FromString(self.request)
        (subcell,) = request.subcells
        self.assertEqual(
            (
                subcell.part.name,
                list(subcell.part.instances),
                list(subcell.part.ports),
                subcell.part.axis,
                subcell.cells.top,
            ),
            ("first", ["X1"], ["in", "mid", "vdd", "vss"], False, "top/first"),
        )
        self.assertEqual(
            [r.instances.left for r in request.declarations.frames[0].rows],
            [["first"], ["X2", "X3", "X4"]],
        )
        # The subcell's own rows' request carries none, of the block's
        # whole circuit.
        first = placement_pb2.PlaceRequest.FromString(self.first_request)
        self.assertEqual(list(first.subcells), [])
        self.assertEqual(first.circuit.name, "top")

    def test_reordered_child_cells_place_the_same_rows(self) -> None:
        # The children's cells given in another order: another request,
        # byte for byte, but the same rows, which the drawing step checks.
        self.assertNotEqual(self.reversed_request, self.request)
        self.assertEqual(self.reversed_rows, self.rows)

    def test_place_rows_places_a_subcells_rows_without_the_blocks_pins(self) -> None:
        # Through the binary: a pin that the block's parameters state at
        # 0.0005 um, no whole number of nm, refuses the rows placed as the
        # block's, without `--part`, and not as the subcell's, with it, a
        # subcell's pins being its part's ports.
        block, subcell = self.pinned
        self.assertEqual(block.returncode, 1, block.stderr)
        self.assertIn("0.0005 um is not a whole number of nanometers", block.stderr)
        self.assertEqual(subcell.returncode, 0, subcell.stderr)


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = (
        "--stick_declarations",
        "--place_rows",
        "--descriptors",
        "--pdk-descriptors",
        "--pdk",
        "--diagram",
        "--circuit",
        "--cells",
        "--stated",
    )
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.removeprefix("--").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
