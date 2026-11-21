"""A stick diagram's `meet`s, from the text to the placed rows: the rows'
declarations that `stick_declarations` writes of testdata/meets.stk hold
its meets (`Declarations.meets`), and its rows placed by `place_rows`, the
build's rows step, are, byte for byte, those that the drawing step places
again in a `Layout` (`Layout.place_declarations`, through
`diagram.place`), which carries the meets to the placement's request
beside the rows, as `stick_layout draw` holds them to be; and those that
it places again, where a lowering's solve leaves the gap, by the snapshot
that the lowering reads and in the layout, after a second placement that
is refused and after the message is changed.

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
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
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
    # What `stick_expand` wrote on those rows.
    expanded: expansion_pb2.Expanded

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
            expanded = work / "expanded.binpb"
            subprocess.run(
                [
                    _file("--stick_expand"),
                    f"--diagram={_file('--diagram')}",
                    f"--descriptors={_file('--descriptors')}",
                    f"--message={PARAMETERS}",
                    "--pdks=gf180mcuD,sky130A",
                    f"--pdk-descriptors={_file('--pdk-descriptors')}",
                    f"--variant={variant}",
                    f"--rows={rows}",
                    f"--output={expanded}",
                ],
                check=True,
            )
            cls.expanded = expansion_pb2.Expanded.FromString(expanded.read_bytes())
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
        """`declared` placed on `layout` as the drawing step places it."""
        parameters = diagram.parameters_of(
            Path(_file("--descriptors")), PARAMETERS, b""
        )
        return diagram.place(layout, parameters, declared, self.statements, "dac")

    def test_the_declarations_hold_the_diagrams_meets(self) -> None:
        self.assertEqual(
            [
                (m.a.row, m.a.half, m.b.row, m.b.half, m.a.net, m.source)
                for m in self.declared.meets
            ],
            [
                (
                    "comparator",
                    PinSet.WHOLE,
                    "arrays",
                    PinSet.LEFT,
                    "topp",
                    "meets.stk:16",
                ),
                (
                    "comparator",
                    PinSet.WHOLE,
                    "arrays",
                    PinSet.RIGHT,
                    "topn",
                    "meets.stk:17",
                ),
            ],
        )

    def test_a_diagrams_meets_place_alike_in_place_rows_and_in_python(self) -> None:
        self.assertEqual(
            diagram.rows_of(self.place(self.layout(), self.declared)), self.placed
        )
        # Without the meets the rows aren't placed so, or not at all: the
        # bytes that Python placed are the meets'.
        without = Declarations()
        without.CopyFrom(self.declared)
        del without.meets[:]
        try:
            other: bytes | None = diagram.rows_of(
                self.layout().place_declarations(without)
            )
        except LayoutError:
            other = None
        self.assertNotEqual(other, self.placed)

    def test_the_rows_placed_again_keep_their_meets(self) -> None:
        # At the stated gap, 0, where a lowering's solve leaves it: by the
        # snapshot that the lowering reads, and in the layout.
        layout = self.layout()
        self.place(layout, self.declared)
        widened = layout.snapshot().widened([0])
        assert widened.native_rows is not None
        self.assertEqual(diagram.rows_of(widened.native_rows), self.placed)
        self.assertEqual(diagram.rows_of(layout._widened([0])), self.placed)

    def test_a_refused_placement_leaves_the_meets_placed_before(self) -> None:
        layout = self.layout()
        self.place(layout, self.declared)
        without = Declarations()
        without.CopyFrom(self.declared)
        del without.meets[:]
        with self.assertRaisesRegex(LayoutError, "draw one set of rows per cell"):
            layout.place_declarations(without)
        self.assertEqual(diagram.rows_of(layout._widened([0])), self.placed)

    def test_the_meets_are_the_declarations_as_placed(self) -> None:
        # Changing the message after it is placed changes no meet.
        declared = Declarations()
        declared.CopyFrom(self.declared)
        layout = self.layout()
        self.place(layout, declared)
        for meet in declared.meets:
            meet.b.half = PinSet.WHOLE
        del declared.meets[1:]
        self.assertEqual(diagram.rows_of(layout._widened([0])), self.placed)

    def test_the_expansion_gives_each_meets_pins(self) -> None:
        self.assertEqual(
            [(m.net, list(m.a), list(m.b)) for m in self.expanded.meets],
            [
                ("topp", ["comparator.XC.inp"], ["arrays.XP.top"]),
                ("topn", ["comparator.XC.inn"], ["arrays.XN.top"]),
            ],
        )
        self.assertEqual(
            [m.name for m in self.expanded.meets],
            [
                'meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp"))',
                'meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn"))',
            ],
        )

    def test_the_drawn_cells_pins_meet(self) -> None:
        layout = self.layout()
        self.place(layout, self.declared)
        stick = diagram.Diagram(
            Path(_file("--diagram")), Path(_file("--descriptors")), ("sky130A",), "dac"
        )
        diagram.met(layout, self.expanded, stick)
        # A meet whose pins don't touch, the comparator's topp input over
        # the right array's top plate, is refused at its place.
        crossed = expansion_pb2.Expanded()
        crossed.CopyFrom(self.expanded)
        crossed.meets[0].b[:] = ["arrays.XN.top"]
        with self.assertRaisesRegex(
            LayoutError,
            r"dac: meets\.stk:16:9: meet\(.*\): its pins don't meet on 'topp' in "
            r"the drawn cell: arrays\.XN\.top is on 'topn'; comparator\.XC\.inp "
            r"touches no pin of the other set",
        ):
            diagram.met(layout, crossed, stick)


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = (
        "--stick_declarations",
        "--stick_expand",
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
