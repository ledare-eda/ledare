# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The steps that draw a diagram that places a block
(the declarations' and the expansion's, `stick_steps`, the rows' and the
drawing program,
//ledare/layout/draw), on `parent_drawn`'s own files as its actions read
them.

What the drawing step makes of it before its graph is lowered: its front
end's declarations, and its rows placed by `place_rows` with its child's
cells, as its rows' action places them, then placed again by
`diagram_drawer.placed_rows` (`rows_step`) and assembled by `draw --placed`
with its child's cells. The placements are byte for byte alike; the child
stands as an instance of the parent's assembled cell geometry, of its own
module's cell, where the rows put it, with its transformed pins, mapped
shapes, and channels matching exactly; and without the child's cells both
`placed_rows` and `draw --placed` refuse the row at the diagram's line.

And a row of cells' statement, `pass_through` or `exclude_fill`, written
in a copy of the diagram, built by the build's steps one after another as
its actions run them: the parent's pins of the port passed, copies of its
child's, and the fill kept out of the child where the child states its
area, as `Layout.exclude_fill` keeps it, and refused where it states none.
And two rows of the child, the lower mirrored, in a copy of the parent's
circuit that places it twice, which the lowering places again further
apart: the pins that `pass_through` passes, of both rows, are the cells'
where their instances stand at last, and of a port that the schematic places
at an edge, those that reach it alone.

Its arguments name the files, by their rlocations, and Stick's, the rows'
and the drawing program."""

from __future__ import annotations

import argparse
import hashlib
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, physical_interface_pb2
from ledare.layout.cell import from_library
from ledare.layout.cell_pb2 import Library, Rect
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect as Box
from ledare.layout.geometry import Transform
from ledare.layout.model import _physical_interface
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.stick import diagram
from ledare.schematic.schematic import Block

_BLOCK = "//ledare/tests/stick_block_test:parent_drawn"
_CHILD = "//ledare/tests/stick_block_test:drawn_opened"

ARGUMENTS = argparse.Namespace()


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    assert found is not None, rlocation
    return Path(found)


def _parameters_text(work: Path) -> Path:
    """The `# proto-message:` header file that `stick_steps`, `place_rows`,
    and `draw` read as `--parameters-text`."""
    path = work / "parameters_message.txtpb"
    if not path.exists():
        path.write_text(f"# proto-message: {ARGUMENTS.message}\n")
    return path


def _variant() -> diagram.Variant:
    return diagram.Variant(
        name="parent_drawn",
        pdk="gf180mcuD",
        message=ARGUMENTS.message,
        parameters=_located(ARGUMENTS.parameters),
        circuit=_located(ARGUMENTS.circuit),
        images=_located(ARGUMENTS.images),
        descriptor=_located(ARGUMENTS.pdk_descriptor),
    )


def _diagram() -> diagram.Diagram:
    return diagram.Diagram(
        _located(ARGUMENTS.diagram),
        _located(ARGUMENTS.descriptors),
        ("gf180mcuD",),
        _BLOCK,
    )


class PlacedTest(unittest.TestCase):
    _work: tempfile.TemporaryDirectory[str]
    declared_path: Path
    statements_path: Path
    rows_path: Path
    rows: bytes

    @classmethod
    def setUpClass(cls) -> None:
        """The front end's declarations and statements, and the rows that
        `place_rows` placed of them with the child's cells, as the
        parent's actions write them."""
        cls._work = tempfile.TemporaryDirectory()
        work = Path(cls._work.name)
        declared, statements = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(
            diagram.Programs(
                _located(ARGUMENTS.stick_declarations),
                Path(),
                _located(ARGUMENTS.pdk_descriptors),
            ),
            _diagram(),
            _variant(),
            declared,
            statements,
        )
        rows = work / "rows.binpb"
        variant = _variant()
        subprocess.run(
            [
                str(_located(ARGUMENTS.place_rows)),
                f"--block={_BLOCK}",
                "--pdk=gf180mcuD",
                f"--diagram={_located(ARGUMENTS.diagram)}",
                f"--descriptors={_located(ARGUMENTS.descriptors)}",
                f"--parameters-text={_parameters_text(work)}",
                f"--parameters={variant.parameters}",
                f"--circuit={variant.circuit}",
                f"--pdk-descriptor={variant.descriptor}",
                f"--declarations={declared}",
                f"--statements={statements}",
                f"--cells={_located(ARGUMENTS.child_cells)}",
                f"--output={rows}",
            ],
            check=True,
        )
        cls.declared_path = declared
        cls.statements_path = statements
        cls.rows_path = rows
        cls.rows = rows.read_bytes()

    @classmethod
    def tearDownClass(cls) -> None:
        cls._work.cleanup()

    def _placed(self, *children: str) -> tuple[bytes, placement_pb2.Placed]:
        """The rows placed again through `diagram_drawer.placed_rows`
        (`rows_step`), given `children`, each "<target>|<path>" as
        `--child-cells` gives it."""
        given = ChildCells(
            ChildCell.of_library(
                Library.FromString(Path(path).read_bytes()), f"{target}'s layout"
            )
            for target, _, path in (child.rpartition("|") for child in children)
        )
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "rows.binpb"
            placed = diagram_drawer.placed_rows(
                _diagram(),
                _variant(),
                self.declared_path,
                self.statements_path,
                output,
                given,
            )
            return output.read_bytes(), placed

    def _draw_placed(
        self, *children: str
    ) -> tuple[int, str, draw_placed_pb2.Placed | None]:
        """Runs `draw --placed` with `children`, each "<target>|<path>" as
        `--child-cells` takes it, returning `(returncode, stderr, state)`."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            placed_path = work / "placed.binpb"
            ran = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    *_common(work, _located(ARGUMENTS.diagram)),
                    f"--declarations={self.declared_path}",
                    f"--statements={self.statements_path}",
                    f"--rows={self.rows_path}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--placed={placed_path}",
                    *(
                        f"--{output}={work / name}"
                        for output, name in (
                            ("gds", "drawn.gds"),
                            ("cells", "cells.binpb"),
                            ("drawing", "drawing.binpb"),
                            ("drawn-circuit", "drawn_circuit.binpb"),
                            ("circuit", "circuit.binpb"),
                        )
                    ),
                    *(f"--child-cells={child}" for child in children),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            state = (
                draw_placed_pb2.Placed.FromString(placed_path.read_bytes())
                if placed_path.exists()
                else None
            )
            return ran.returncode, ran.stderr, state

    def test_the_child_stands_where_place_rows_put_it(self) -> None:
        child_path = _located(ARGUMENTS.child_cells)
        drawer_rows, rows_placed = self._placed(f"{_CHILD}|{child_path}")
        self.assertEqual(drawer_rows, self.rows)

        code, stderr, state = self._draw_placed(f"{_CHILD}|{child_path}")
        self.assertEqual(code, 0, stderr)
        assert state is not None
        self.assertEqual(state.rows.rows.SerializeToString(), self.rows)
        self.assertEqual(
            state.rows.SerializeToString(), rows_placed.SerializeToString()
        )

        package = circuit_pb2.Package.FromString(_variant().circuit.read_bytes())
        block = Block.of_package(package)
        child_cell = from_library(Library.FromString(child_path.read_bytes()))
        # X1 stands in the assembled parent cell geometry with the exact
        # module cell and transform that `place_rows` placed it at.
        (placement,) = state.cell.placements
        (row_instance,) = state.instances
        (rows_placement,) = [
            p for row in state.rows.placed_rows for p in row.placements
        ]
        self.assertEqual(placement.name, "X1")
        self.assertEqual(placement.cell, block.instance("X1").name)
        self.assertEqual(placement, rows_placement)
        self.assertEqual(row_instance, placement)
        transform = Transform(
            placement.x, placement.y, placement.rotation, placement.mirror
        )

        (top_module,) = [m for m in package.modules if m.name == package.top]
        (x1_inst,) = [i for i in top_module.netlist.instances if i.name == "X1"]
        connections = {c.port: c.net for c in x1_inst.connections}

        def _mapped_net(net: str) -> str:
            if not net:
                return ""
            return connections.get(net, f"X1/{net}")

        # Its pins, where the assembled cell's instance stands, are the exact
        # multiset of rows' contacts of each port (with layer, mapped parent
        # net, and rectangle).
        for port in ("d", "g", "s"):
            with self.subTest(port=port):
                contacts = sorted(
                    (pin.shape.layer, pin.shape.net, Box.of(pin.shape.rect))
                    for pin in state.rows.rows.pins
                    if pin.name.startswith(f"x1.X1.{port}")
                )
                expected_pins = sorted(
                    (p.layer, _mapped_net(p.net), transform.rect(p.rect))
                    for p in child_cell.pins
                    if p.net == port
                )
                self.assertTrue(contacts)
                self.assertEqual(contacts, expected_pins)

        # The child's shapes, with the parent's nets, reach lowering through
        # `state.row_cells` as an exact multiset (keeping multiplicity), and
        # its diffusion channels match the exact transformed multiset.
        (row_cell,) = state.row_cells
        self.assertEqual(row_cell.name, "X1")
        self.assertEqual(row_cell.row, "x1")
        self.assertEqual(Box.of(row_cell.bbox), child_cell.bbox)
        actual_shapes = sorted(
            (s.layer, s.net, Box.of(s.rect)) for s in row_cell.shapes
        )
        expected_shapes = sorted(
            (s.layer, _mapped_net(s.net), s.rect) for s in child_cell.shapes
        )
        self.assertTrue(actual_shapes)
        self.assertEqual(actual_shapes, expected_shapes)

        (channels,) = state.rows.rows.placed_channels
        self.assertEqual(channels.instance, "X1")
        self.assertEqual(channels.row, "x1")
        expected_channels = sorted(
            transform.rect(s.rect)
            for s in child_cell.shapes
            if s.layer == "diff" and s.net == ""
        )
        self.assertTrue(expected_channels)
        self.assertEqual(
            sorted(Box.of(r) for r in channels.channels), expected_channels
        )

    def test_a_row_of_cells_without_the_childs_cells_is_refused(self) -> None:
        package = circuit_pb2.Package.FromString(_variant().circuit.read_bytes())
        block = Block.of_package(package)
        child_module = block.instance("X1").name
        expected_rows_error = (
            f"{_BLOCK}: the rows that its stick diagram declares can't be placed:\n"
            f"{package.top}: parent_drawn.stk:12: instances('X1', name='x1'): "
            f"no cells are given of X1's module, {child_module}: a row of "
            "cells places a block as the cell that the block's own layout "
            "drew, given as data and found by its module's name; name the "
            "block's target in the parent's `children` (ledare_block), whose "
            "layout's cells the build then gives the rows' placement and the "
            "drawing"
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            self._placed()
        self.assertIs(type(raised.exception), diagram.DiagramError)
        self.assertEqual(raised.exception.stage, "placement")
        self.assertEqual(str(raised.exception), expected_rows_error)

        # And the drawing program without `--child-cells` refuses at the same
        # diagram line through `ChildCells`.
        expected_draw_error = (
            f"The layout of {_BLOCK} on gf180mcuD can't be drawn from its stick "
            "diagram, parent_drawn.stk (step draw): nothing that reads the layout "
            "can be built until it can.\n"
            f"{_BLOCK}: the rows that its stick diagram declares can't be placed:\n"
            f"{package.top}: parent_drawn.stk:12: instances('X1', name='x1'): "
            f"X1: no cells of its module, {child_module}, are given. A "
            "layout places a block as the cell that the block's own layout "
            "drew, given to it as data, found by its module's name in a row "
            "of cells: name the block's target in the parent's `children` "
            "(ledare_block), whose layout's cells the build then gives the "
            "parent's layout\n"
        )
        code, stderr, state = self._draw_placed()
        self.assertEqual(code, 1, stderr)
        self.assertIsNone(state)
        self.assertEqual(stderr, expected_draw_error)


def _common(work: Path, path: Path, circuit: Path | None = None) -> list[str]:
    """The flags that each of the build's steps takes of the diagram
    at `path` and the variant, as the parent's actions give them, its
    circuit `circuit` where given."""
    variant = _variant()
    return [
        f"--block={_BLOCK}",
        "--variant=parent_drawn",
        "--pdk=gf180mcuD",
        f"--diagram={path}",
        f"--descriptors={_located(ARGUMENTS.descriptors)}",
        "--pdks=gf180mcuD,sky130A",
        f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
        f"--parameters-text={_parameters_text(work)}",
        f"--parameters={variant.parameters}",
        f"--circuit-in={circuit or variant.circuit}",
        f"--images={variant.images}",
        f"--pdk-descriptor={variant.descriptor}",
    ]


def _steps(argv: list[str]) -> tuple[int, str]:
    """`stick_steps`, the build's declarations and expansion steps, run with
    `argv` as the actions run it: its status and what it printed of the
    failure, stick_layout's words."""
    ran = subprocess.run(
        [str(_located(ARGUMENTS.stick_steps)), *argv],
        capture_output=True,
        text=True,
        check=False,
    )
    return ran.returncode, ran.stderr


def _built(
    text: str, work: Path, child: Path | None = None, circuit: Path | None = None
) -> tuple[str, int, str]:
    """The diagram `text`, written as parent_drawn.stk in `work`, built by
    the parent's steps one after another, as its actions run them, its
    drawing the drawing program's, until one fails: that step's name, its
    status and what it printed; "draw" and 0 where every step passes. The child's cells are `child`, its own
    target's where None, and the parent's circuit `circuit`, its own where
    None."""
    cells = child if child is not None else _located(ARGUMENTS.child_cells)
    path = work / "parent_drawn.stk"
    path.write_text(text)
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    code, said = _steps(
        [
            "declarations",
            *_common(work, path, circuit),
            f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
            f"--output={declared}",
            f"--statements={statements}",
        ]
    )
    if code:
        return "declarations", code, said
    rows = work / "rows.binpb"
    variant = _variant()
    placed = subprocess.run(
        [
            str(_located(ARGUMENTS.place_rows)),
            f"--block={_BLOCK}",
            "--pdk=gf180mcuD",
            f"--diagram={path}",
            f"--descriptors={_located(ARGUMENTS.descriptors)}",
            f"--parameters-text={_parameters_text(work)}",
            f"--parameters={variant.parameters}",
            f"--circuit={circuit or variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            f"--declarations={declared}",
            f"--statements={statements}",
            f"--cells={cells}",
            f"--output={rows}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if placed.returncode:
        return "rows", placed.returncode, placed.stdout + placed.stderr
    expanded = work / "expanded.binpb"
    code, said = _steps(
        [
            "expand",
            *_common(work, path, circuit),
            f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
            f"--rows={rows}",
            f"--output={expanded}",
            f"--text={work / 'expanded.txt'}",
        ]
    )
    if code:
        return "expand", code, said
    drawn = subprocess.run(
        [
            str(_located(ARGUMENTS.draw)),
            "draw",
            *_common(work, path, circuit),
            f"--declarations={declared}",
            f"--statements={statements}",
            f"--rows={rows}",
            f"--expanded={expanded}",
            *(
                f"--{output}={work / name}"
                for output, name in (
                    ("gds", "drawn.gds"),
                    ("cells", "cells.binpb"),
                    ("drawing", "drawing.binpb"),
                    ("drawn-circuit", "drawn_circuit.binpb"),
                    ("circuit", "circuit.binpb"),
                )
            ),
            f"--child-cells={_CHILD}|{cells}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    return "draw", drawn.returncode, drawn.stderr


class StatementsTest(unittest.TestCase):
    """A row of cells' statements, written in a copy of the parent's
    diagram, drawn by the build's steps: the pins that `pass_through`
    passes, and the cells that `exclude_fill` names."""

    def _written(self, text: str, statement: str) -> str:
        """`text`, the parent's diagram, with `statement` written among its
        statements."""
        written = text.replace(
            "    statements = [\n", f"    statements = [\n        {statement},\n", 1
        )
        self.assertNotEqual(written, text)
        return written

    def _drawn(
        self, text: str, statement: str, child: Library | None = None
    ) -> tuple[Library, Rows]:
        """`text`, the parent's diagram with `statement` written among its
        statements, built by every step, its child's cells `child` where
        given: the cells that it drew and the rows that `place_rows`
        placed."""
        written = self._written(text, statement)
        with tempfile.TemporaryDirectory() as work:
            given = None
            if child is not None:
                given = Path(work) / "child.binpb"
                given.write_bytes(child.SerializeToString())
            step, code, said = _built(written, Path(work), given)
            self.assertEqual((step, code), ("draw", 0), said)
            cells = Library.FromString((Path(work) / "cells.binpb").read_bytes())
            rows = Rows.FromString((Path(work) / "rows.binpb").read_bytes())
        return cells, rows

    def test_the_parents_own_diagram_builds(self) -> None:
        """The diagram as it is passes every step, which the cases below
        change by a statement alone."""
        with tempfile.TemporaryDirectory() as work:
            step, code, said = _built(
                _located(ARGUMENTS.diagram).read_text(), Path(work)
            )
        self.assertEqual((step, code), ("draw", 0), said)

    def test_pass_through_pins_the_childs_pin_as_the_port(self) -> None:
        """With g's track unpinned, so that `pass_through` passes g: the
        parent's pins of g are a copy of each of its child's pins of g,
        where the rows placed them, and metal of g under each."""
        text = _located(ARGUMENTS.diagram).read_text()
        unpinned = re.sub(
            r'(contacts\(x1, "g"\),\n\s*layer = "m4",\n\s*to = \["left", "right"\],\n)'
            r"(\s*)pin = True,\n",
            r"\1",
            text,
        )
        self.assertNotEqual(unpinned, text)
        cells, rows = self._drawn(unpinned, "pass_through(x1)")
        (top,) = [c for c in cells.cells if c.name == cells.top]

        def box(r: Rect) -> tuple[int, int, int, int]:
            return (r.x0, r.y0, r.x1, r.y1)

        contacts = [
            (c.shape.layer, box(c.shape.rect))
            for row in rows.rows
            for c in row.contacts
            if c.name.startswith("x1.X1.") and c.shape.net == "g"
        ]
        self.assertTrue(contacts)
        pins = [(p.layer, box(p.rect)) for p in top.geometry.pins if p.net == "g"]
        self.assertEqual(sorted(pins), sorted(contacts))
        drawn = [(s.layer, box(s.rect)) for s in top.geometry.shapes if s.net == "g"]
        for pin in contacts:
            self.assertIn(pin, drawn)

    def test_exclude_fill_of_a_child_that_states_its_area_is_drawn(self) -> None:
        """Of a child that states an area fill-sensitive, as one of
        capacitors states its own, here the child's cells with its box
        stated so (gf180mcuD's PMNDMY): drawn, the statement stated as
        `Layout.exclude_fill` states a block, which `finish` holds. A block
        alone keeps the fill out by its own area, so the parent draws no
        exclusion of its own, as `Layout.exclude_fill` draws none for one
        block; the refusal below shows that the statement is stated."""
        child = Library.FromString(_located(ARGUMENTS.child_cells).read_bytes())
        (cell,) = [c for c in child.cells if c.name == child.top]
        rects = [s.rect for s in cell.geometry.shapes]
        area = cell.geometry.shapes.add(layer="pmndmy")
        area.rect.x0 = min(r.x0 for r in rects)
        area.rect.y0 = min(r.y0 for r in rects)
        area.rect.x1 = max(r.x1 for r in rects)
        area.rect.y1 = max(r.y1 for r in rects)
        cells, _ = self._drawn(
            _located(ARGUMENTS.diagram).read_text(),
            'exclude_fill(x1, why = "the child keeps the fill out")',
            child,
        )
        (top,) = [c for c in cells.cells if c.name == cells.top]
        self.assertFalse([s for s in top.geometry.shapes if s.layer == "ndmy"])

    def test_exclude_fill_of_a_child_that_states_no_area_is_refused(self) -> None:
        """As `Layout.exclude_fill` refuses a block member whose own layout
        states no area, at the drawing's `finish`."""
        written = self._written(
            _located(ARGUMENTS.diagram).read_text(),
            'exclude_fill(x1, why = "the child keeps the fill out")',
        )
        with tempfile.TemporaryDirectory() as work:
            step, code, said = _built(written, Path(work))
        self.assertEqual((step, code), ("draw", 1), said)
        self.assertIn("X1 states no area of its own", said)


# Two rows of the child, X1 over X2 mirrored, in a copy of the parent's
# circuit that places X2 too, from d2 and g2 to s: each row's d and g pins
# on wires over it, and s, of both, joined through an m5 column beside the
# rows and passed through; and between the rows an m3 wire of s, which the
# child fills, so that the lowering widens the gap and places the upper row
# again higher.
_TWO_ROWS = """layout(
    frames = [
        frame(
            columns = [
                s_left := column("s", layer = "m5"),
                left_end(x1, x2),
                right_end(x1, x2),
                s_right := column("s", layer = "m5"),
            ],
            rows = [
                x1 := cells(
                    "X1",
                    above = [
                        t_d := track(
                            wire(
                                "d",
                                contacts(x1, "d"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                        t_s := track(wire("s", contacts(x1, "s"), s_right, layer = "m4")),
                        t_g := track(
                            wire(
                                "g",
                                contacts(x1, "g"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                    ],
                ),
                t_between := track(wire("s", s_left, s_right, layer = "m3")),
                x2 := cells(
                    "X2",
                    mirrored = ["X2"],
                    above = [
                        t_d2 := track(
                            wire(
                                "d2",
                                contacts(x2, "d2"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                        t_s2 := track(wire("s", contacts(x2, "s"), s_right, layer = "m4")),
                        t_g2 := track(
                            wire(
                                "g2",
                                contacts(x2, "g2"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        single_cuts(["d", "d2", "g", "g2", "s"]),
        pass_through(x1, x2),
    ],
)
"""


def _two_rows(
    work: Path,
    edge: circuit_pb2.Port.Edge | None = None,
    *,
    apart: tuple[str, ...] = (),
) -> Library:
    """The cells that `_TWO_ROWS` draws by every step, in `work`, in a copy
    of the parent's circuit that places X2 too, its port s at `edge` where
    given, and where `apart` names the rows, a `pass_through` for each, in
    that order, in place of the one for both; with the rows that
    `place_rows` placed beside them, `rows.binpb`."""
    package = circuit_pb2.Package.FromString(_variant().circuit.read_bytes())
    (module,) = [m for m in package.modules if m.name == package.top]
    for port in ("d", "g"):
        (written,) = [p for p in module.ports if p.name == port]
        added = module.ports.add()
        added.CopyFrom(written)
        added.name = f"{port}2"
        module.netlist.nets.append(f"{port}2")
    if edge is not None:
        (s,) = [p for p in module.ports if p.name == "s"]
        s.edge = edge
    (x1,) = module.netlist.instances
    x2 = module.netlist.instances.add()
    x2.CopyFrom(x1)
    x2.name = "X2"
    for connection in x2.connections:
        if connection.net in ("d", "g"):
            connection.net += "2"
    circuit = work / "circuit.binpb"
    circuit.write_bytes(package.SerializeToString())
    diagram = _TWO_ROWS
    if apart:
        both = "        pass_through(x1, x2),\n"
        assert diagram.count(both) == 1
        diagram = diagram.replace(
            both, "".join(f"        pass_through({row}),\n" for row in apart)
        )
    step, code, said = _built(diagram, work, circuit=circuit)
    if (step, code) != ("draw", 0):
        raise AssertionError(said)
    return Library.FromString((work / "cells.binpb").read_bytes())


class TwoRowsTest(unittest.TestCase):
    def test_passed_pins_are_the_cells_where_they_stand_at_last(self) -> None:
        """s's pins of both rows, the mirrored row's too, passed through:
        the parent's pins of s are exactly the cells' as their instances
        stand once the lowering placed the rows again, each with the
        parent's metal of s under it, on m3, which the child fills, where
        only the child's own pins let a parent's metal stand."""
        with tempfile.TemporaryDirectory() as work:
            cells = _two_rows(Path(work))
            rows = Rows.FromString((Path(work) / "rows.binpb").read_bytes())
        top = from_library(cells)
        self.assertTrue(
            next(i for i in top.instances if i.name == "X2").transform.mirror
        )
        expected = sorted(
            (pin.layer, pin.rect) for i in top.instances for pin in i.pins("s")
        )
        # On m3.
        self.assertEqual({layer for layer, _ in expected}, {"m3"})
        self.assertEqual(len(expected), 2)
        # Where `place_rows` first put them, before the lowering placed the
        # rows again: elsewhere.
        first = sorted(
            (c.shape.layer, Box(r.x0, r.y0, r.x1, r.y1))
            for row in rows.rows
            for c in row.contacts
            if c.shape.net == "s"
            for r in (c.shape.rect,)
        )
        self.assertEqual(len(first), len(expected))
        self.assertNotEqual(first, expected, "the lowering placed no row again")
        pins = sorted((p.layer, p.rect) for p in top.pins if p.net == "s")
        self.assertEqual(pins, expected)
        own = {(shape.layer, shape.rect) for shape in top.shapes if shape.net == "s"}
        for pin in expected:
            self.assertIn(pin, own)

    def test_a_port_at_an_edge_passes_its_pins_at_that_edge(self) -> None:
        """With s placed at the bottom edge, where a parent joins it: of the
        cells' pins of s, which span each child from its bottom edge to its
        top, `pass_through` passes the lower row's alone, which reaches the
        parent's bottom edge, and not the upper row's, which stands inside
        the cell, as the DAC comparator passes its arrays' top plates' pins
        and not the comparator's inputs that they meet: whether one
        statement passes both rows or one statement each, in either order,
        as the port's pins are taken together."""
        for apart in ((), ("x1", "x2"), ("x2", "x1")):
            with self.subTest(apart=apart), tempfile.TemporaryDirectory() as work:
                cells = _two_rows(Path(work), circuit_pb2.Port.BOTTOM, apart=apart)
                top = from_library(cells)
                placed = {i.name: i for i in top.instances}
                lower = sorted((p.layer, p.rect) for p in placed["X2"].pins("s"))
                upper = sorted((p.layer, p.rect) for p in placed["X1"].pins("s"))
                self.assertTrue(lower and upper)
                self.assertEqual(min(r.y0 for _, r in lower), top.bbox.y0)
                self.assertGreater(min(r.y0 for _, r in upper), top.bbox.y0)
                pins = sorted((p.layer, p.rect) for p in top.pins if p.net == "s")
                self.assertEqual(pins, lower)

    def test_schematic_bindings_enforce_child_field_and_disambiguate_identical_geometry(
        self,
    ) -> None:
        """Replaying parent_drawn with --schematic-bindings fails loudly when a
        wrong child field name is supplied, and resolves X1 unambiguously via
        its declared `drawn` field when a second child with identical geometry
        and a different physical interface policy is also provided."""
        child_lib_path = _located(ARGUMENTS.child_cells)
        child_lib_bytes = child_lib_path.read_bytes()
        child_lib = Library.FromString(child_lib_bytes)
        child_cell = from_library(child_lib)
        child_fp = child_cell.fingerprint()
        bindings_path = _located(ARGUMENTS.bindings)
        variant = _variant()

        pdk_rules_digest = hashlib.sha256(variant.descriptor.read_bytes()).hexdigest()

        def write_checked_policy(
            work: Path,
            name: str,
            target: str,
            can_leave_open: bool,
            *,
            rules_digest: str = pdk_rules_digest,
            mutate_after_expected: bool = False,
        ) -> tuple[Path, Path]:
            iface = physical_interface_pb2.PhysicalInterface(
                format_version=1,
                semantics_version=1,
                identity=physical_interface_pb2.InterfaceIdentity(
                    target_label=target,
                    pdk="gf180mcuD",
                    pdk_rules_digest=rules_digest,
                    top_cell=child_lib.top,
                    cell_fingerprint=child_fp,
                    declarations_digest=f"decl-{name}",
                    unchecked=False,
                ),
                outline=cell_pb2.Rect(x0=0, y0=0, x1=100, y1=100),
                ports=[
                    physical_interface_pb2.InterfacePort(
                        name="d",
                        can_leave_open=can_leave_open,
                        sites=[
                            physical_interface_pb2.Site(
                                key="d:0",
                                layer="m3",
                                region=physical_interface_pb2.CanonicalRegion(
                                    slabs=[
                                        physical_interface_pb2.RegionSlab(
                                            x0=0,
                                            x1=100,
                                            y_intervals=[
                                                physical_interface_pb2.YInterval(
                                                    y0=0, y1=100
                                                )
                                            ],
                                        )
                                    ]
                                ),
                            )
                        ],
                    )
                ],
            )
            iface_bytes = iface.SerializeToString(deterministic=True)
            expected = physical_interface_pb2.ExpectedInterfaceIdentity(
                target_label=target,
                pdk="gf180mcuD",
                interface_digest=_physical_interface.interface_digest(iface_bytes),
                top_cell=child_lib.top,
                cell_fingerprint=child_fp,
            )
            if mutate_after_expected:
                iface.ports[0].can_leave_open = not can_leave_open
                iface_bytes = iface.SerializeToString(deterministic=True)
            iface_path = work / f"{name}_iface.binpb"
            expected_path = work / f"{name}_expected.binpb"
            iface_path.write_bytes(iface_bytes)
            expected_path.write_bytes(expected.SerializeToString(deterministic=True))
            return iface_path, expected_path

        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            declared = work / "declarations.binpb"
            statements = work / "statements.binpb"
            diagram.declarations(
                diagram.Programs(
                    _located(ARGUMENTS.stick_declarations),
                    Path(),
                    _located(ARGUMENTS.pdk_descriptors),
                ),
                _diagram(),
                variant,
                declared,
                statements,
            )
            rows_out = work / "rows.binpb"
            params_text = _parameters_text(work)

            # (a) Replaying place_rows with --schematic-bindings and a wrong
            # child field name MUST fail loudly.
            bad_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    "--child-binding=legacy|wrong_field|@@//ledare/tests/stick_block_test:drawn_opened",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(bad_rows.returncode, 0)
            self.assertIn("drawn", bad_rows.stderr)

            # (b) Adding a second child with identical geometry and a different
            # physical interface policy resolves unambiguously for X1 via X1's
            # `drawn` field in BOTH place_rows and draw.
            drawn_iface, drawn_expected = write_checked_policy(
                work,
                "drawn",
                "@@//ledare/tests/stick_block_test:drawn_a",
                can_leave_open=False,
            )
            alt_iface, alt_expected = write_checked_policy(
                work,
                "alt",
                "@@//ledare/tests/stick_block_test:drawn_b",
                can_leave_open=True,
            )
            ok_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    f"--cells={child_lib_path}",
                    f"--child-binding=checked|drawn|{drawn_iface}|{drawn_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--child-binding=checked|alternate|{alt_iface}|{alt_expected}|@@//ledare/tests/stick_block_test:drawn_b",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(ok_rows.returncode, 0, ok_rows.stderr)

            # Same replay through `draw --placed`: wrong field fails, explicit
            # `drawn` + competing `alternate` succeeds unambiguously.
            placed_out = work / "placed.binpb"
            bad_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'bad.gds'}",
                    f"--cells={work / 'bad_cells.binpb'}",
                    f"--drawing={work / 'bad_drawing.binpb'}",
                    f"--drawn-circuit={work / 'bad_dc.binpb'}",
                    f"--circuit={work / 'bad_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_opened|{child_lib_path}",
                    "--child-binding=legacy|wrong_field|@@//ledare/tests/stick_block_test:drawn_opened",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(bad_draw.returncode, 0)
            self.assertIn("drawn", bad_draw.stderr)

            ok_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'ok.gds'}",
                    f"--cells={work / 'ok_cells.binpb'}",
                    f"--drawing={work / 'ok_drawing.binpb'}",
                    f"--drawn-circuit={work / 'ok_dc.binpb'}",
                    f"--circuit={work / 'ok_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_a|{child_lib_path}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_b|{child_lib_path}",
                    f"--child-binding=checked|drawn|{drawn_iface}|{drawn_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--child-binding=checked|alternate|{alt_iface}|{alt_expected}|@@//ledare/tests/stick_block_test:drawn_b",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(ok_draw.returncode, 0, ok_draw.stderr)

            # (c) Checked child published under a modified PDK descriptor (stale
            # pdk_rules_digest) is rejected by BOTH place_rows and draw.
            stale_iface, stale_expected = write_checked_policy(
                work,
                "stale_pdk",
                "@@//ledare/tests/stick_block_test:drawn_a",
                can_leave_open=False,
                rules_digest=hashlib.sha256(b"modified-gf180mcuD-rules").hexdigest(),
            )
            stale_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    f"--child-binding=checked|drawn|{stale_iface}|{stale_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(stale_rows.returncode, 0)
            self.assertIn("pdk_rules_digest", stale_rows.stderr)

            stale_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'stale.gds'}",
                    f"--cells={work / 'stale_cells.binpb'}",
                    f"--drawing={work / 'stale_drawing.binpb'}",
                    f"--drawn-circuit={work / 'stale_dc.binpb'}",
                    f"--circuit={work / 'stale_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_a|{child_lib_path}",
                    f"--child-binding=checked|drawn|{stale_iface}|{stale_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(stale_draw.returncode, 0)
            self.assertIn("pdk_rules_digest", stale_draw.stderr)

            # (d) Even when --schematic-bindings is omitted (unqualified of_module),
            # mutating `can_leave_open` while retaining the original expectation is
            # rejected by BOTH place_rows and draw.
            mutated_iface, orig_expected = write_checked_policy(
                work,
                "mutated_unqual",
                "@@//ledare/tests/stick_block_test:drawn_a",
                can_leave_open=False,
                mutate_after_expected=True,
            )
            unqual_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    f"--child-binding=checked|drawn|{mutated_iface}|{orig_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(unqual_rows.returncode, 0)
            self.assertIn("interface_digest", unqual_rows.stderr)

            unqual_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'unqual.gds'}",
                    f"--cells={work / 'unqual_cells.binpb'}",
                    f"--drawing={work / 'unqual_drawing.binpb'}",
                    f"--drawn-circuit={work / 'unqual_dc.binpb'}",
                    f"--circuit={work / 'unqual_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_a|{child_lib_path}",
                    f"--child-binding=checked|drawn|{mutated_iface}|{orig_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(unqual_draw.returncode, 0)
            self.assertIn("interface_digest", unqual_draw.stderr)

            # (e) Calling place_rows and draw with --schematic-bindings and unqualified
            # --cells / --child-cells (no --child-binding) succeeds cleanly.
            unqual_with_bindings_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(
                unqual_with_bindings_rows.returncode,
                0,
                unqual_with_bindings_rows.stderr,
            )
            unqual_with_bindings_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--schematic-bindings={bindings_path}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'ub.gds'}",
                    f"--cells={work / 'ub_cells.binpb'}",
                    f"--drawing={work / 'ub_drawing.binpb'}",
                    f"--drawn-circuit={work / 'ub_dc.binpb'}",
                    f"--circuit={work / 'ub_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_opened|{child_lib_path}",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(
                unqual_with_bindings_draw.returncode,
                0,
                unqual_with_bindings_draw.stderr,
            )

            # (f) Empty-field checked 4-part --child-binding=|target|iface|expected
            # without --schematic-bindings succeeds when valid and rejects tampered
            # interfaces in BOTH place_rows and draw.
            empty_ok_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    f"--child-binding=checked||{drawn_iface}|{drawn_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(empty_ok_rows.returncode, 0, empty_ok_rows.stderr)

            empty_ok_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'ef.gds'}",
                    f"--cells={work / 'ef_cells.binpb'}",
                    f"--drawing={work / 'ef_drawing.binpb'}",
                    f"--drawn-circuit={work / 'ef_dc.binpb'}",
                    f"--circuit={work / 'ef_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_a|{child_lib_path}",
                    f"--child-binding=checked||{drawn_iface}|{drawn_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(empty_ok_draw.returncode, 0, empty_ok_draw.stderr)

            empty_bad_rows = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    f"--block={_BLOCK}",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit={variant.circuit}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--cells={child_lib_path}",
                    f"--child-binding=checked||{mutated_iface}|{orig_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--output={rows_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(empty_bad_rows.returncode, 0)
            self.assertIn("interface_digest", empty_bad_rows.stderr)

            empty_bad_draw = subprocess.run(
                [
                    str(_located(ARGUMENTS.draw)),
                    "draw",
                    f"--block={_BLOCK}",
                    "--variant=parent_drawn",
                    "--pdk=gf180mcuD",
                    f"--diagram={_located(ARGUMENTS.diagram)}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    "--pdks=gf180mcuD",
                    f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
                    f"--parameters-text={params_text}",
                    f"--parameters={variant.parameters}",
                    f"--circuit-in={variant.circuit}",
                    f"--images={variant.images}",
                    f"--pdk-descriptor={variant.descriptor}",
                    f"--declarations={declared}",
                    f"--statements={statements}",
                    f"--rows={rows_out}",
                    f"--expanded={work / 'unused_expanded.binpb'}",
                    f"--gds={work / 'ef_bad.gds'}",
                    f"--cells={work / 'ef_bad_cells.binpb'}",
                    f"--drawing={work / 'ef_bad_drawing.binpb'}",
                    f"--drawn-circuit={work / 'ef_bad_dc.binpb'}",
                    f"--circuit={work / 'ef_bad_c.binpb'}",
                    f"--child-cells=@@//ledare/tests/stick_block_test:drawn_a|{child_lib_path}",
                    f"--child-binding=checked||{mutated_iface}|{orig_expected}|@@//ledare/tests/stick_block_test:drawn_a",
                    f"--placed={placed_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(empty_bad_draw.returncode, 0)
            self.assertIn("interface_digest", empty_bad_draw.stderr)


def _main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--diagram",
        "--descriptors",
        "--message",
        "--parameters",
        "--circuit",
        "--bindings",
        "--images",
        "--pdk-descriptor",
        "--pdk-descriptors",
        "--child-cells",
        "--stick-declarations",
        "--stick-expand",
        "--stick-steps",
        "--place-rows",
        "--draw",
    ):
        parser.add_argument(flag, required=True)
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
