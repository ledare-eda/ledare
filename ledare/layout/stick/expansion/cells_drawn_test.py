"""A row of cells' statements drawn by the drawing step, `diagram.draw`,
on gf180mcuD, each diagram's rows declared by `stick_declarations`, placed
by `place_rows` with the children's cells, expanded by `stick_expand` and
drawn in a `Layout` of its block given those cells, as the build's steps
draw a parent:

the DAC of the rows' fixtures (rows/testdata/cells_circuit.txtpb's `dac`: a
comparator XC, latch.txtpb's cell, over two arrays XP and XN, half.txtpb's,
mirror images): its two `meet`s checked on the drawn cell, a crossed one
refused at its place, leaving the layout exactly as it was given, and a
meet's half deciding which of a net's pins on
both halves it checks; and its arrays, given areas that they state
fill-sensitive, kept from the fill together, the parent's exclusion
spanning the gap between them.

The fixture's cells are pins and the metal that they block, with no
devices, so where a case is drawn to its end, `finish`, which holds every
net to one piece, it draws them without their inner nets' shapes, and each
array's ground on a port of its own (`_dac(clean=True)`); the pins that a
`pass_through` passes, through rows that a lowering moves, are
ledare/tests/stick_block_test's, on a child drawn from its own diagram.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from types import SimpleNamespace
from typing import cast

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, layout_state, statements_pb2
from ledare.layout.cell import Pin, Shape
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.fill import fill_exclusion
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"
PDK = "gf180mcuD"

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}


def _file(flag: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return path


def _text(flag: str, message: cell_pb2.Library) -> cell_pb2.Library:
    text_format.Parse(Path(_file(flag)).read_text(), message)
    return message


@dataclass(frozen=True)
class Chain:
    """What the build's steps before the drawing make of a diagram: its
    declarations and the statements that its rows draw by, its rows placed
    in binary, and its expansion on them."""

    declared: Declarations
    statements: statements_pb2.Statements
    rows: bytes
    expanded: expansion_pb2.Expanded


def chain(
    text: str,
    block: Block,
    libraries: Sequence[cell_pb2.Library],
    *,
    expand: str | None = None,
) -> Chain:
    """The diagram `text` of `block` through `stick_declarations`,
    `place_rows` with the children's cells `libraries` and `stick_expand`,
    which reads `expand` in its place where given, on the rows that `text`
    places."""
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        written = work / "diagram.stk"
        written.write_text(text)
        circuit = work / "circuit.binpb"
        circuit.write_bytes(block.package.SerializeToString())
        # No net's image matters here, nor a parameter.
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
        variant = ":".join(["fixture", PDK, *map(str, files), _file("--pdk")])
        common = [
            f"--descriptors={_file('--descriptors')}",
            f"--message={PARAMETERS}",
            "--pdks=gf180mcuD,sky130A",
            f"--pdk-descriptors={_file('--pdk-descriptors')}",
            f"--variant={variant}",
        ]
        declarations = work / "declarations.binpb"
        statements = work / "statements.binpb"
        subprocess.run(
            [
                _file("--stick_declarations"),
                f"--diagram={written}",
                *common,
                f"--output={declarations}",
                f"--statements={statements}",
            ],
            check=True,
        )
        rows = work / "rows.binpb"
        subprocess.run(
            [
                _file("--place_rows"),
                "--block=fixture",
                f"--pdk={PDK}",
                f"--diagram={written}",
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
        if expand is not None:
            written.write_text(expand)
        expanded = work / "expanded.binpb"
        subprocess.run(
            [
                _file("--stick_expand"),
                f"--diagram={written}",
                *common,
                f"--rows={rows}",
                f"--output={expanded}",
            ],
            check=True,
        )
        return Chain(
            Declarations.FromString(declarations.read_bytes()),
            statements_pb2.Statements.FromString(statements.read_bytes()),
            rows.read_bytes(),
            expansion_pb2.Expanded.FromString(expanded.read_bytes()),
        )


def placed(block: Block, libraries: Sequence[cell_pb2.Library], found: Chain) -> Layout:
    """`found`'s rows placed again in a layout of `block` given the
    children's cells `libraries`, as the drawing step places them, nothing
    else drawn."""
    layout = Layout(
        block,
        pdk_lib.load(PDK),
        ChildCells(ChildCell.of_library(c, f"//test:{c.top}") for c in libraries),
    )
    parameters = diagram.parameters_of(Path(_file("--descriptors")), PARAMETERS, b"")
    diagram.place(layout, parameters, found.declared, found.statements, "fixture")
    return layout


def drawn(
    text: str,
    block: Block,
    libraries: Sequence[cell_pb2.Library],
    found: Chain,
    expanded: expansion_pb2.Expanded | None = None,
    moved: list[bool] | None = None,
    given: list[tuple[Layout, object]] | None = None,
) -> Layout:
    """`found`'s rows placed again in a layout of `block` given the
    children's cells `libraries`, as the drawing step places them, and
    drawn there from `expanded`, `found`'s where None, by `diagram.draw`,
    the diagram `text`, named diagram.stk. Into `moved`, where given,
    whether the lowering moved each instance from where the rows first
    placed it; into `given`, where given, the layout as it was given to
    `draw`, with its every field (`layout_state.state`)."""
    layout = Layout(
        block,
        pdk_lib.load(PDK),
        ChildCells(ChildCell.of_library(c, f"//test:{c.top}") for c in libraries),
    )
    parameters = diagram.parameters_of(Path(_file("--descriptors")), PARAMETERS, b"")
    native = diagram.place(
        layout, parameters, found.declared, found.statements, "fixture"
    )
    assert diagram.rows_of(native) == found.rows
    first = {i.name: i.transform for i in layout.cell.instances}
    if given is not None:
        given.append((layout, layout_state.state(layout)))
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary) / "diagram.stk"
        path.write_text(text)
        stick = diagram.Diagram(path, Path(_file("--descriptors")), (PDK,), "fixture")
        diagram.draw(
            layout,
            parameters,
            native,
            found.expanded if expanded is None else expanded,
            stick,
        )
    if moved is not None:
        moved.extend(i.transform != first[i.name] for i in layout.cell.instances)
    return layout


# The DAC's diagram: the comparator over the arrays, their top plates meeting
# its inputs, its ports' pins the cells' own; and the line of the first
# meet, which a refusal names.
_DAC = """layout(
    frames = [
        frame(
            columns = [
                left_end(comparator, arrays),
                right_end(comparator, arrays),
            ],
            rows = [
                comparator := cells("XC"),
                arrays := cells("XP | XN", mirrored = ["XP"]),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
        meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
        pass_through(comparator, arrays),
    ],
)
"""
_MEET_LINE = 16


def _with(text: str, statement: str) -> str:
    """`text` with `statement` last among its statements."""
    found = text.replace("    ],\n)\n", f"        {statement},\n    ],\n)\n")
    assert found != text
    return found


def _dac(*, clean: bool = False) -> tuple[Block, list[cell_pb2.Library]]:
    """The rows' fixture's `dac`, with its instances' blocks, each of its
    module alone, and its children's cells, latch.txtpb's and half.txtpb's;
    where `clean`, as `finish` can hold it: each array's vss on a port of
    its own, which its `pass_through` pins, and the cells without the
    shapes of their nets that no port is, which reach no device in a
    fixture that draws none."""
    package = circuit_pb2.Package()
    text_format.Parse(Path(_file("--circuit")).read_text(), package)
    modules = {m.name: m for m in package.modules}
    if clean:
        dac_module = modules["dac"]
        for instance in dac_module.netlist.instances:
            for connection in instance.connections:
                if instance.name != "XC" and connection.net == "vss":
                    connection.net = f"vss_{instance.name}"
                    dac_module.netlist.nets.append(connection.net)
                    (ground,) = [p for p in dac_module.ports if p.name == "vss"]
                    port = dac_module.ports.add()
                    port.CopyFrom(ground)
                    port.name = connection.net

    def alone(name: str) -> Block:
        return Block(circuit_pb2.Package(top=name, modules=[modules[name]]))

    dac = circuit_pb2.Package(top="dac", modules=package.modules)
    instances = modules["dac"].netlist.instances
    block = Block(dac, _blocks={i.name: alone(i.module) for i in instances})
    libraries = []
    for flag in ("--latch", "--half"):
        library = _text(flag, cell_pb2.Library())
        library.pdk = PDK
        if clean:
            for cell in library.cells:
                ports = {p.name for p in modules[cell.name].ports}
                kept = [
                    shape
                    for shape in cell.geometry.shapes
                    if not shape.net or shape.net in ports
                ]
                del cell.geometry.shapes[:]
                cell.geometry.shapes.extend(kept)
        libraries.append(library)
    return block, libraries


class _Drawn:
    """What `diagram.met` reads of a drawn layout, given: its rows' pins by
    name, its shapes on its nets, and gf180mcuD's rules."""

    def __init__(self, pins: dict[str, Pin], shapes: list[Shape]) -> None:
        self.native_rows = SimpleNamespace(pins=pins)
        self.tech = Tech(pdk_lib.load(PDK))
        self._shapes = shapes

    def flat_shapes(self) -> list[Shape]:
        return self._shapes


class NeckTest(unittest.TestCase):
    def _met(self, shapes: list[Shape]) -> None:
        """`diagram.met` of a meet of topp's pins on m3, a comparator's over
        an array's, each from x = 200 to 300 nm, meeting at y = 1000, the
        drawn cell's metal `shapes`."""
        expanded = expansion_pb2.Expanded()
        meet = expanded.meets.add(
            net="topp", name="meet(topp)", start=0, end=4, a=["c.inp"], b=["a.top"]
        )
        assert meet.name
        pins = {
            "c.inp": Pin("topp", "m3", Rect(200, 1000, 300, 1400)),
            "a.top": Pin("topp", "m3", Rect(200, 600, 300, 1000)),
        }
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "diagram.stk"
            path.write_text("meet\n")
            stick = diagram.Diagram(
                path, Path(_file("--descriptors")), (PDK,), "fixture"
            )
            diagram.met(cast(Layout, _Drawn(pins, shapes)), expanded, stick)

    def test_met_reads_the_nets_merged_metal_across_the_seam(self) -> None:
        # A route of topp 1.1 um wide across the seam, over the pins, and a
        # pad of it ending at the seam from below within the route, under
        # one starting there above, 100 nm of edge between them: the merged
        # metal crosses the seam 1.1 um wide, and the pads add no neck.
        m3 = lambda x0, y0, x1, y1, net="topp": Shape("m3", Rect(x0, y0, x1, y1), net)  # noqa: E731
        self._met(
            [
                m3(-400, 500, 700, 1500),
                m3(200, 800, 300, 1000),
                m3(150, 1000, 350, 1100),
                # Another net's bar across the seam beside it is no metal
                # of the meet's.
                m3(900, 900, 1000, 1100, "x"),
            ]
        )
        # Two bars offset so that they share the pins' 100 nm, below from
        # -700 and above to 1200: a neck under M3.1's 280 nm, which another
        # net's bar across the seam beside it, read as the meet's metal,
        # would hide.
        with self.assertRaisesRegex(
            LayoutError,
            r"fixture: diagram\.stk:1:1: meet\(topp\): its pins' metal joins in a "
            r"neck in the drawn cell: c\.inp and a\.top meet on m3 only from x = 200 "
            r"to 300 nm at y = 1000 nm, 100 nm, under its least width of 280 nm",
        ):
            self._met(
                [
                    m3(-700, 600, 300, 1000),
                    m3(200, 1000, 1200, 1400),
                    m3(300, 900, 600, 1100, "x"),
                ]
            )

    def test_metal_that_meets_across_a_seam_under_the_width_is_a_neck(self) -> None:
        # The drawing step's check of a meet's join (`diagram.necks`): an m3
        # bar below the seam from 0 to 1000 nm and one above it from 900 to
        # 1900 share 100 nm, under gf180mcuD's M3.1 of 280; sharing 280, or
        # more over two bars below that meet edge to edge, none.
        def bars(*rects: tuple[int, int, int, int]) -> list[Rect]:
            return [Rect(*r) for r in rects]

        self.assertEqual(
            diagram.necks(bars((0, 0, 1000, 400), (900, 400, 1900, 800)), 400, 280),
            [(900, 1000)],
        )
        self.assertEqual(
            diagram.necks(bars((0, 0, 1000, 400), (720, 400, 1720, 800)), 400, 280),
            [],
        )
        self.assertEqual(
            diagram.necks(
                bars((0, 0, 200, 400), (200, 0, 500, 400), (0, 400, 500, 800)), 400, 280
            ),
            [],
        )


class DacTest(unittest.TestCase):
    def test_its_meets_are_checked_on_the_drawn_cell(self) -> None:
        block, libraries = _dac(clean=True)
        found = chain(_DAC, block, libraries)
        drawn(_DAC, block, libraries, found)
        # A meet whose pins don't touch, the comparator's topp input over
        # the right array's top plate, is refused at its place.
        crossed = expansion_pb2.Expanded()
        crossed.CopyFrom(found.expanded)
        crossed.meets[0].b[:] = ["arrays.XN.top"]
        given: list[tuple[Layout, object]] = []
        with self.assertRaisesRegex(
            LayoutError,
            rf"fixture: diagram\.stk:{_MEET_LINE}:9: meet\(.*\): its pins don't meet "
            r"on 'topp' in the drawn cell: arrays\.XN\.top is on 'topn'; "
            r"comparator\.XC\.inp touches no pin of the other set",
        ):
            drawn(_DAC, block, libraries, found, crossed, given=given)
        # Refused after the lowering, the meet leaves the layout exactly as
        # it was given, every field of it: the drawing step drew the
        # routing, its statements and its marks on a copy of the layout
        # (`Layout.transaction`).
        ((layout, before),) = given
        self.assertEqual(layout_state.state(layout), before)

    def test_a_meets_half_chooses_the_pins_that_it_checks(self) -> None:
        # vss is a pin of both arrays: a meet of the left half's checks the
        # left array's alone, which touches none of the comparator's, as it
        # stands at the arrays' bottom; the right array's is never named.
        block, libraries = _dac()
        expand = _with(
            _DAC,
            'meet(contact_set(comparator, "vss"), contact_set(left(arrays), "vss"))',
        )
        found = chain(_DAC, block, libraries, expand=expand)
        vss = found.expanded.meets[2]
        self.assertEqual(
            (list(vss.a), list(vss.b)), (["comparator.XC.vss"], ["arrays.XP.vss"])
        )
        with self.assertRaises(LayoutError) as refused:
            drawn(expand, block, libraries, found)
        said = str(refused.exception)
        self.assertIn(
            f"diagram.stk:{_MEET_LINE + 3}:9: "
            'meet(contact_set(comparator, "vss"), contact_set(left(arrays), "vss"))',
            said,
        )
        self.assertIn("arrays.XP.vss touches no pin of the other set", said)
        self.assertNotIn("XN", said)

    def test_its_arrays_are_kept_from_the_fill_together(self) -> None:
        # Each array states its box fill-sensitive (PMNDMY), as an array of
        # capacitors states its own, and draws NDMY over it, the diffusion
        # fill's exclusion, which keeps 20 um from another's (DE.4): the two
        # areas, nearer each other than the exclusion's space, merge over
        # the gap between them, and the rows' placement, grouping the
        # arrays (`Declarations.fill_groups`), keeps no NDMY space between
        # them, which the drawing step's places them by too.
        block, libraries = _dac(clean=True)
        for library in libraries:
            if library.top != "half":
                continue
            (cell,) = library.cells
            rects = [s.rect for s in cell.geometry.shapes]
            for layer in ("pmndmy", "ndmy"):
                area = cell.geometry.shapes.add(layer=layer)
                area.rect.x0 = min(r.x0 for r in rects)
                area.rect.y0 = min(r.y0 for r in rects)
                area.rect.x1 = max(r.x1 for r in rects)
                area.rect.y1 = max(r.y1 for r in rects)
        text = _with(_DAC, 'exclude_fill(arrays, why = "the arrays keep the fill out")')
        found = chain(text, block, libraries)
        self.assertEqual(
            [(list(f.members), f.why) for f in found.expanded.fill_exclusions],
            [(["XP", "XN"], "the arrays keep the fill out")],
        )
        self.assertEqual(
            [list(g.instances) for g in found.declared.fill_groups], [["XP", "XN"]]
        )
        # Placed again alike: by the drawing step, by the snapshot that a
        # lowering reads, and in the layout.
        again = placed(block, libraries, found)
        native = again.native_rows
        assert native is not None
        self.assertEqual(diagram.rows_of(native), found.rows)
        widened = again.snapshot().widened([0])
        assert widened.native_rows is not None
        self.assertEqual(diagram.rows_of(widened.native_rows), found.rows)
        self.assertEqual(diagram.rows_of(again._widened([0])), found.rows)
        # Without the group, the arrays' NDMY keeps its space, which the
        # meets can't give them: refused, or placed otherwise.
        ungrouped = Chain(Declarations(), found.statements, found.rows, found.expanded)
        ungrouped.declared.CopyFrom(found.declared)
        del ungrouped.declared.fill_groups[:]
        other: bytes | None = None
        try:
            redrawn = placed(block, libraries, ungrouped).native_rows
            if redrawn is not None:
                other = diagram.rows_of(redrawn)
        except LayoutError:
            pass
        self.assertNotEqual(other, found.rows)
        layout = drawn(text, block, libraries, found)
        rules = pdk_lib.load(PDK).descriptor.layout
        areas = [
            a
            for i in layout.cell.instances
            if i.name in ("XP", "XN")
            for a in fill_exclusion.stated_areas(i, rules)
        ]
        self.assertEqual(len(areas), 2)
        span = Rect.bounding(areas)
        for layer in ("ndmy", "pmndmy"):
            with self.subTest(layer=layer):
                own = [s.rect for s in layout.cell.shapes if s.layer == layer]
                self.assertEqual(own, [span])


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = (
        "--stick_declarations",
        "--stick_expand",
        "--place_rows",
        "--descriptors",
        "--pdk-descriptors",
        "--pdk",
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
