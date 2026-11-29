"""A row of cells that places a subcell (stick_format.md, "Subcells") on the
Python `Layout` API: `Layout` places the subcell's rows and the block's of
their declarations and statements (`Layout.place_declarations`), through a
request equal byte for byte to `place_rows`', and so in rows equal byte for
byte; and
`Layout.place_rows` enforces the pre-request rules on a subcell with an axis or
a pair's member. The `place_rows` binary's own request, child-order, and
`--part` tests are in `subcells_place_rows_test.py`; drawing the subcell as its
cell, placing it again via `draw_lowering::place_again_of`, and
`draw_finishing::checked` are held in Rust
(`draw/lowering_cases/expansion_e1_tests.rs`,
`subcell_is_drawn_as_its_cell_and_placed_again`).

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
from typing import Any
from unittest import mock

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.layout import Layout, LayoutError, NativeRows
from ledare.layout.rows import native, placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"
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
    """rows/testdata/cells_circuit.txtpb."""
    return text_format.Parse(
        Path(_file("--circuit")).read_text(), circuit_pb2.Package()
    )


def _block() -> Block:
    """The rows' fixture's `top`, of its package, each instance's block its
    module's, as the drawing step makes it (`Block.of_package`)."""
    return Block.of_package(circuit_pb2.Package(top="top", modules=_package().modules))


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


def _first(unit: cell_pb2.Library) -> cell_pb2.Library:
    """`first`'s cells, as its own drawing would draw them: X1's unit at
    its origin, the unit's pins its own on the layout's nets that top joins
    X1's ports to."""
    joins = {
        c.port: c.net
        for i in _package().modules
        if i.name == "top"
        for x in i.netlist.instances
        if x.name == "X1"
        for c in x.connections
    }
    (cell,) = unit.cells
    top = cell_pb2.Cell(name="top/first")
    top.geometry.placements.add(name="X1", cell="unit")
    for pin in cell.geometry.pins:
        top.geometry.pins.add(net=joins[pin.net], layer=pin.layer, rect=pin.rect)
    return cell_pb2.Library(cells=[top, cell], top="top/first", pdk=PDK)


def _rows(placed: NativeRows) -> bytes:
    """The rows that `placed` placed, as place_rows writes them (`--rows`)."""
    assert placed.placed is not None
    return placed.placed.rows.SerializeToString(deterministic=True)


class _Recorder:
    """The rows' extension that `native` calls, recording each request
    that the placement is sent (`native._placement.place`)."""

    def __init__(self, inner: Any) -> None:
        self._inner = inner
        self.requests: list[bytes] = []

    def place(self, request: bytes) -> bytes:
        self.requests.append(request)
        return self._inner.place(request)

    def __getattr__(self, name: str) -> Any:
        return getattr(self._inner, name)


class SubcellsRowsTest(unittest.TestCase):
    # The block, its children's cells, its subcells and the PDK.
    block: Block
    libraries: list[cell_pb2.Library]
    subcells: list[placement_pb2.Subcell]
    pdk: pdk_lib.Pdk
    # What `stick_declarations` wrote of the subcell and of the block, and
    # the requests and the rows that `place_rows` placed of each.
    first: Declarations
    first_statements: statements_pb2.Statements
    first_request: bytes
    first_rows: bytes
    declared: Declarations
    statements: statements_pb2.Statements
    request: bytes
    rows: bytes

    @classmethod
    def setUpClass(cls) -> None:
        """The diagram's declarations by `stick_declarations`, and the
        subcell's rows and the block's placed by `place_rows`, once for
        every case."""
        block = _block()
        libraries = _libraries()
        with tempfile.TemporaryDirectory() as temporary:
            work = Path(temporary)
            circuit = work / "circuit.binpb"
            circuit.write_bytes(block.package.SerializeToString())
            # No net's image matters to the declarations, nor a parameter.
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
            # Each child's cells in the order in which the block's rows
            # place them, X2's unit, X3's double and X4's wide, as a
            # layout's request lists them (`Layout._row_children`), so that
            # the requests are one, byte for byte.
            cells: list[str] = []
            for k, library in enumerate([libraries[1], libraries[0], libraries[2]]):
                path = work / f"cells{k}.binpb"
                path.write_bytes(library.SerializeToString())
                cells.append(f"--cells={path}")
            unit = libraries[1]
            (work / "unit.binpb").write_bytes(unit.SerializeToString())
            drawn = work / "drawn" / "first"
            drawn.mkdir(parents=True)
            (drawn / "cells.binpb").write_bytes(_first(unit).SerializeToString())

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
            cls.first_request, cls.first_rows = place_rows(
                "first",
                f"--declarations={level / 'declarations.binpb'}",
                f"--statements={level / 'rows_statements.binpb'}",
                f"--cells={work / 'unit.binpb'}",
                f"--part={level / 'part.binpb'}",
            )
            cls.request, cls.rows = place_rows(
                "block",
                f"--declarations={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
                *cells,
                f"--subcells={subcells}",
                f"--subcell-cells={work / 'drawn'}",
            )
            cls.first = Declarations.FromString(
                (level / "declarations.binpb").read_bytes()
            )
            cls.first_statements = statements_pb2.Statements.FromString(
                (level / "rows_statements.binpb").read_bytes()
            )
            cls.declared = Declarations.FromString(
                (work / "declarations.binpb").read_bytes()
            )
            cls.statements = statements_pb2.Statements.FromString(
                (work / "statements.binpb").read_bytes()
            )
            cls.subcells = diagram.subcells(subcells, work / "drawn")
        cls.block, cls.libraries = block, libraries
        cls.pdk = pdk_lib.load(PDK)

    def layout(self, subcells: bool = True) -> Layout:
        """A layout of the block, with its children's cells and, where
        `subcells`, its subcell's, nothing drawn."""
        return Layout(
            self.block,
            self.pdk,
            ChildCells(
                ChildCell.of_library(c, f"//test:{c.top}") for c in self.libraries
            ),
            self.subcells if subcells else (),
        )

    def place(
        self,
        layout: Layout,
        declared: Declarations,
        statements: statements_pb2.Statements,
    ) -> tuple[list[bytes], NativeRows]:
        """`declared` placed on `layout` (`Layout.place_declarations`), the
        statements that the rows draw by, `statements`, stated first, as
        place_rows takes them, and the requests that the placement was
        sent."""
        layout.state(*(statement_of_message(m) for m in statements.statements))
        recorder = _Recorder(native._placement)
        with mock.patch.object(native, "_placement", recorder):
            placed = layout.place_declarations(declared)
        return recorder.requests, placed

    def test_the_blocks_rows_are_placed_alike_by_place_rows_and_in_python(self) -> None:
        requests, placed = self.place(self.layout(), self.declared, self.statements)
        self.assertEqual(requests, [self.request])
        self.assertEqual(_rows(placed), self.rows)

    def test_a_subcell_with_an_axis_stands_alone_in_its_row(self) -> None:
        # first, which has no axis of its own and draws no member of a pair,
        # beside X2, X3 and X4: placed, as a placed block's cell would be,
        # as a script's row may place it (a diagram's front end places a
        # subcell alone in its row, whatever it draws).
        recorder = _Recorder(native._placement)
        with mock.patch.object(native, "_placement", recorder):
            self.layout().place_rows(native.instances("first X2 X3 X4", name="rest"))
        self.assertEqual(len(recorder.requests), 1)
        # With an axis of its own: refused before any request is sent, as
        # the row's centring would move its axis off the row's.
        axis = []
        for given in self.subcells:
            copy = placement_pb2.Subcell()
            copy.CopyFrom(given)
            copy.part.axis = True
            axis.append(copy)
        layout = Layout(
            self.block,
            self.pdk,
            ChildCells(
                ChildCell.of_library(c, f"//test:{c.top}") for c in self.libraries
            ),
            axis,
        )
        recorder = _Recorder(native._placement)
        with (
            mock.patch.object(native, "_placement", recorder),
            self.assertRaisesRegex(
                LayoutError,
                r"instances\('first X2 X3 X4', name='rest'\): the subcell first stands "
                "among other cells of the row: a subcell with an axis of its own, or one "
                "that draws a member of a pair of the schematic's, stands alone in its row",
            ),
        ):
            layout.place_rows(native.instances("first X2 X3 X4", name="rest"))
        self.assertEqual(recorder.requests, [])

    def test_a_subcell_that_draws_a_pairs_member_stands_alone_in_its_row(self) -> None:
        # first, without an axis, drawing X1, a member of the pair X1 and X2
        # that `top` declares here, whose X2 stands beside it: refused before
        # any request is sent, as its row keeps its place against the block's
        # axis, which the pair's symmetry rests on.
        modules = list(_package().modules)
        for module in modules:
            if module.name == "top":
                pair = module.netlist.intents.add().symmetry
                pair.a, pair.b = "X1", "X2"
        layout = Layout(
            Block.of_package(circuit_pb2.Package(top="top", modules=modules)),
            self.pdk,
            ChildCells(
                ChildCell.of_library(c, f"//test:{c.top}") for c in self.libraries
            ),
            self.subcells,
        )
        recorder = _Recorder(native._placement)
        with (
            mock.patch.object(native, "_placement", recorder),
            self.assertRaisesRegex(
                LayoutError,
                r"instances\('first X2 X3 X4', name='rest'\): the subcell first stands "
                "among other cells of the row: a subcell with an axis of its own, or one "
                "that draws a member of a pair of the schematic's, stands alone in its row",
            ),
        ):
            layout.place_rows(native.instances("first X2 X3 X4", name="rest"))
        self.assertEqual(recorder.requests, [])

    def test_the_subcells_rows_are_placed_alike_by_place_rows_and_in_python(
        self,
    ) -> None:
        requests, placed = self.place(
            self.layout(subcells=False), self.first, self.first_statements
        )
        self.assertEqual(requests, [self.first_request])
        self.assertEqual(_rows(placed), self.first_rows)

    def test_without_its_subcells_the_blocks_rows_are_refused(self) -> None:
        with self.assertRaisesRegex(
            LayoutError, "first is no instance of the schematic"
        ):
            self.place(self.layout(subcells=False), self.declared, self.statements)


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
    )
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.removeprefix("--").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
