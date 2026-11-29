"""A stick diagram's `meet`s on the Python `Layout` API: testdata/meets.stk's
rows placed by `place_rows`, the build's rows step, are, byte for byte, those
that a `Layout` places of the same declarations and statements
(`Layout.place_declarations`), after a refused second placement and after the
message is changed. Its `Declarations.meets`, `Expanded.meets`, and placement
again through `draw_lowering::place_again_of` are held in Rust
(`draw/lowering_cases/expansion_e1_tests.rs`, `rows_placed_again_keep_their_meets`).
That the drawn cell's pins meet, and a crossed meet's refusal at its place,
draw/'s drawers_test holds of the drawing program (`CellsDrawnTest`;
proposals/layout_in_rust.md, "The tests of the Python drawing's own state"),
as this package may not depend on it.

The block is the rows' fixture's DAC (rows/testdata/cells_circuit.txtpb's
`dac`): a comparator XC, the cell of rows/testdata/latch.txtpb, over two
arrays XP and XN, mirror images, each the cell of half.txtpb, whose top
plates' pins meet the comparator's inputs.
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
from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.layout import Layout, LayoutError, NativeRows
from ledare.layout.rows.declarations_pb2 import Declarations, PinSet
from ledare.layout.statements_messages import statement_of_message
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"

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


def _library(flag: str) -> cell_pb2.Library:
    """The Library of the text that `flag` names."""
    return text_format.Parse(Path(_file(flag)).read_text(), cell_pb2.Library())


def _block() -> Block:
    """The rows' fixture's `dac`, with its instances' blocks, each of its
    module alone, as a row of cells flattens their cells."""
    package = _package()
    modules = {m.name: m for m in package.modules}

    def alone(name: str) -> Block:
        return Block(circuit_pb2.Package(top=name, modules=[modules[name]]))

    dac = circuit_pb2.Package(top="dac", modules=package.modules)
    instances = modules["dac"].netlist.instances
    return Block(dac, _blocks={i.name: alone(i.module) for i in instances})


def _libraries(pdk: str) -> list[cell_pb2.Library]:
    """The children's cells, latch.txtpb's and half.txtpb's, on `pdk`."""
    found = []
    for flag in ("--latch", "--half"):
        library = _library(flag)
        library.pdk = pdk
        found.append(library)
    return found


def _rows(native: NativeRows) -> bytes:
    """The rows that `native` placed, as place_rows writes them (`--rows`)."""
    assert native.placed is not None
    return native.placed.rows.SerializeToString(deterministic=True)


class MeetsTest(unittest.TestCase):
    # The block, its children's cells and the PDK, on sky130A.
    block: Block
    libraries: list[cell_pb2.Library]
    pdk: pdk_lib.Pdk
    # What `stick_declarations` wrote of the diagram, and the rows that
    # `place_rows` placed of it, in binary.
    declared: Declarations
    statements: statements_pb2.Statements
    placed: bytes

    @classmethod
    def setUpClass(cls) -> None:
        """The diagram's declarations by `stick_declarations`, and its rows
        placed by `place_rows`, once for every case."""
        pdk_name = "sky130A"
        pdk = pdk_lib.load(pdk_name)
        block = _block()
        libraries = _libraries(pdk_name)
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
            cells = []
            for k, library in enumerate(libraries):
                path = work / f"cells{k}.binpb"
                path.write_bytes(library.SerializeToString())
                cells.append(f"--cells={path}")
            files = [work / f"{n}.binpb" for n in ("parameters", "circuit", "images")]
            variant = ":".join(["fixture", pdk_name, *map(str, files), _file("--pdk")])
            declarations = work / "declarations.binpb"
            statements = work / "statements.binpb"
            subprocess.run(
                [
                    _file("--stick_declarations"),
                    f"--diagram={_file('--diagram')}",
                    f"--descriptors={_file('--descriptors')}",
                    f"--message={PARAMETERS}",
                    "--pdks=gf180mcuD,sky130A",
                    f"--pdk-descriptors={_file('--pdk-descriptors')}",
                    f"--variant={variant}",
                    f"--output={declarations}",
                    f"--statements={statements}",
                ],
                check=True,
            )
            declared = Declarations.FromString(declarations.read_bytes())
            rows = work / "rows.binpb"
            subprocess.run(
                [
                    _file("--place_rows"),
                    "--block=dac",
                    f"--pdk={pdk_name}",
                    "--diagram=meets.stk",
                    f"--descriptors={_file('--descriptors')}",
                    f"--parameters-text={work / 'parameters.txtpb'}",
                    f"--parameters={work / 'parameters.binpb'}",
                    f"--circuit={circuit}",
                    f"--pdk-descriptor={_file('--pdk')}",
                    f"--declarations={declarations}",
                    f"--statements={statements}",
                    *cells,
                    f"--output={rows}",
                ],
                check=True,
            )
            cls.placed = rows.read_bytes()
            cls.statements = statements_pb2.Statements.FromString(
                statements.read_bytes()
            )
        cls.block, cls.libraries, cls.pdk = block, libraries, pdk
        cls.declared = declared

    def layout(self) -> Layout:
        """A layout of the block, with its children's cells, nothing drawn."""
        return Layout(
            self.block,
            self.pdk,
            ChildCells(
                ChildCell.of_library(c, f"//test:{c.top}") for c in self.libraries
            ),
        )

    def place(self, layout: Layout, declared: Declarations) -> NativeRows:
        """`declared` placed on `layout` (`Layout.place_declarations`), the
        statements that the rows draw by stated first, as place_rows takes
        them."""
        layout.state(*(statement_of_message(m) for m in self.statements.statements))
        return layout.place_declarations(declared)

    def test_a_diagrams_meets_place_alike_in_place_rows_and_in_python(self) -> None:
        self.assertEqual(_rows(self.place(self.layout(), self.declared)), self.placed)
        # Without the meets the rows aren't placed so, or not at all: the
        # bytes that Python placed are the meets'.
        without = Declarations()
        without.CopyFrom(self.declared)
        del without.meets[:]
        try:
            other: bytes | None = _rows(self.layout().place_declarations(without))
        except LayoutError:
            other = None
        self.assertNotEqual(other, self.placed)

    def test_a_refused_placement_leaves_the_meets_placed_before(self) -> None:
        layout = self.layout()
        self.place(layout, self.declared)
        without = Declarations()
        without.CopyFrom(self.declared)
        del without.meets[:]
        with self.assertRaisesRegex(LayoutError, "draw one set of rows per cell"):
            layout.place_declarations(without)
        self.assertEqual(_rows(layout._widened([0])), self.placed)

    def test_the_meets_are_the_declarations_as_placed(self) -> None:
        # Changing the message after it is placed changes no meet.
        declared = Declarations()
        declared.CopyFrom(self.declared)
        layout = self.layout()
        self.place(layout, declared)
        for meet in declared.meets:
            meet.b.half = PinSet.WHOLE
        del declared.meets[1:]
        self.assertEqual(_rows(layout._widened([0])), self.placed)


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
        "--latch",
        "--half",
    )
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.removeprefix("--").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
