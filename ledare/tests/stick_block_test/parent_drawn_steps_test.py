"""The steps that draw a diagram that places a block
(ledare/layout/stick/stick_layout.py), on `parent_drawn`'s own files as its
actions read them.

What the drawing step makes of it before its graph is lowered: its front
end's declarations, and its rows placed by `place_rows` with its child's
cells, as its rows' action places them, then placed again in a `Layout` of
its circuit's blocks given its child's cells (`--child-cells`), as `draw`
places them. The two placements are byte for byte alike, which `draw`
holds; the child stands as an instance of the parent's cell, of its own
module's cell, where the rows put it; and without the child's cells the
row is refused at the diagram's line.

And a row of cells' statement whose output no step draws yet,
`pass_through` or `exclude_fill`, written in a copy of the diagram: the
build's steps, run one after another as its actions run them, fail at the
statement's line, and the drawing is never written, so that a diagram never
builds with the statement dropped.

Its arguments name the files, by their rlocations, and Stick's and the
rows' programs."""

from __future__ import annotations

import argparse
import contextlib
import io
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram, stick_layout
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block

_BLOCK = "//ledare/tests/stick_block_test:parent_drawn"
_CHILD = "//ledare/tests/stick_block_test:drawn_opened"

ARGUMENTS = argparse.Namespace()


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    assert found is not None, rlocation
    return Path(found)


def _variant() -> diagram.Variant:
    return diagram.Variant(
        name="parent_drawn",
        pdk="gf180mcuD",
        message=diagram.message_of(
            _located(ARGUMENTS.parameters_text).read_text(), "parameters"
        ),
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
    declarations: Declarations
    statements: Statements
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
                f"--parameters-text={_located(ARGUMENTS.parameters_text)}",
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
        cls.declarations = Declarations.FromString(declared.read_bytes())
        cls.statements = Statements.FromString(statements.read_bytes())
        cls.rows = rows.read_bytes()

    @classmethod
    def tearDownClass(cls) -> None:
        cls._work.cleanup()

    def _layout(self, *children: str) -> Layout:
        """A layout of the parent's circuit, as `draw` makes it, given
        `children` as its `--child-cells`."""
        variant = _variant()
        package = circuit_pb2.Package.FromString(variant.circuit.read_bytes())
        pdk = Pdk(pdk_pb2.Pdk.FromString(variant.descriptor.read_bytes()))
        return Layout(
            Block.of_package(package), pdk, stick_layout.children_of(children)
        )

    def _placed(self, layout: Layout) -> NativeRows:
        """The rows placed again on `layout`, as `draw` places them."""
        variant = _variant()
        decoded = diagram.parameters_of(
            _located(ARGUMENTS.descriptors),
            variant.message,
            variant.parameters.read_bytes(),
        )
        return diagram.place(
            layout, decoded, self.declarations, self.statements, _BLOCK
        )

    def test_the_child_stands_where_place_rows_put_it(self) -> None:
        layout = self._layout(f"{_CHILD}|{_located(ARGUMENTS.child_cells)}")
        native = self._placed(layout)
        self.assertEqual(diagram.rows_of(native), self.rows)
        (instance,) = layout.cell.instances
        self.assertEqual(instance.name, "X1")
        self.assertEqual(instance.cell.name, layout.schematic.instance("X1").name)
        # Its pins, where the instance stands, are the rows' contacts of
        # the parent's nets, which the expansion's joins land on.
        for net in ("d", "g", "s"):
            with self.subTest(net=net):
                contacts = [
                    shape
                    for name, shape in native.pins.items()
                    if name.startswith(f"x1.X1.{net}")
                ]
                self.assertTrue(contacts)
                self.assertEqual(
                    {c.rect for c in contacts},
                    {p.rect for p in instance.pins(net)},
                )
        # The child's shapes, with the parent's nets, which the lowering
        # moves with the row, are read through the circuit's blocks.
        self.assertTrue(layout.snapshot().cell_shapes())

    def test_a_row_of_cells_without_the_childs_cells_is_refused(self) -> None:
        with self.assertRaisesRegex(
            LayoutError, r"parent_drawn\.stk:9:.*no cells of its module"
        ):
            self._placed(self._layout())

    def test_a_childs_cells_are_its_target_and_its_path(self) -> None:
        with self.assertRaisesRegex(ValueError, "<target>|<path>"):
            stick_layout.children_of([str(_located(ARGUMENTS.child_cells))])


def _common(path: Path) -> list[str]:
    """The flags that each of `stick_layout`'s steps takes of the diagram
    at `path` and the variant, as the parent's actions give them."""
    variant = _variant()
    return [
        f"--block={_BLOCK}",
        "--variant=parent_drawn",
        "--pdk=gf180mcuD",
        f"--diagram={path}",
        f"--descriptors={_located(ARGUMENTS.descriptors)}",
        "--pdks=gf180mcuD,sky130A",
        f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
        f"--parameters-text={_located(ARGUMENTS.parameters_text)}",
        f"--parameters={variant.parameters}",
        f"--circuit-in={variant.circuit}",
        f"--images={variant.images}",
        f"--pdk-descriptor={variant.descriptor}",
    ]


def _stick_layout(argv: list[str]) -> tuple[int, str]:
    """`stick_layout`'s main run with `argv`: its status and what it
    printed of the failure."""
    said = io.StringIO()
    with contextlib.redirect_stderr(said):
        code = stick_layout.main(argv)
    return code, said.getvalue()


def _built(text: str, work: Path) -> tuple[str, int, str]:
    """The diagram `text`, written as parent_drawn.stk in `work`, built by
    the parent's steps one after another, as its actions run them, until
    one fails: that step's name, its status and what it printed; "draw"
    and 0 where every step passes."""
    path = work / "parent_drawn.stk"
    path.write_text(text)
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    code, said = _stick_layout(
        [
            "declarations",
            *_common(path),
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
            f"--parameters-text={_located(ARGUMENTS.parameters_text)}",
            f"--parameters={variant.parameters}",
            f"--circuit={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            f"--declarations={declared}",
            f"--statements={statements}",
            f"--cells={_located(ARGUMENTS.child_cells)}",
            f"--output={rows}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if placed.returncode:
        return "rows", placed.returncode, placed.stdout + placed.stderr
    expanded = work / "expanded.binpb"
    code, said = _stick_layout(
        [
            "expand",
            *_common(path),
            f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
            f"--rows={rows}",
            f"--output={expanded}",
            f"--text={work / 'expanded.txt'}",
        ]
    )
    if code:
        return "expand", code, said
    code, said = _stick_layout(
        [
            "draw",
            *_common(path),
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
                    ("spice", "drawn.spice"),
                    ("circuit", "circuit.binpb"),
                )
            ),
            f"--child-cells={_CHILD}|{_located(ARGUMENTS.child_cells)}",
        ]
    )
    return "draw", code, said


class StatementsTest(unittest.TestCase):
    """A row of cells' statement whose output no step draws yet fails the
    build at its line, never dropped."""

    def _refused(self, text: str, statement: str) -> None:
        """`text`, the parent's diagram with `statement` written among its
        statements, fails a step, which names the statement's line."""
        written = text.replace(
            "    statements = [\n", f"    statements = [\n        {statement},\n", 1
        )
        self.assertNotEqual(written, text)
        line = written.splitlines().index(f"        {statement},") + 1
        with tempfile.TemporaryDirectory() as work:
            step, code, said = _built(written, Path(work))
        self.assertEqual(code, 1, f"{step}: {said}")
        self.assertRegex(said, rf"parent_drawn\.stk:{line}:\d+: ", f"{step}: {said}")

    def test_the_parents_own_diagram_builds(self) -> None:
        """The diagram as it is passes every step, which the cases below
        change by a statement alone."""
        with tempfile.TemporaryDirectory() as work:
            step, code, said = _built(
                _located(ARGUMENTS.diagram).read_text(), Path(work)
            )
        self.assertEqual((step, code), ("draw", 0), said)

    def test_exclude_fill_is_refused_at_its_line(self) -> None:
        self._refused(
            _located(ARGUMENTS.diagram).read_text(),
            'exclude_fill(x1, why = "the child keeps the fill out")',
        )

    def test_pass_through_is_refused_at_its_line(self) -> None:
        """With g's track unpinned, so that `pass_through` passes g."""
        text = _located(ARGUMENTS.diagram).read_text()
        unpinned = re.sub(
            r'(contacts\(x1, "g"\),\n\s*layer = "m4",\n\s*to = \["left", "right"\],\n)'
            r"(\s*)pin = True,\n",
            r"\1",
            text,
        )
        self.assertNotEqual(unpinned, text)
        self._refused(unpinned, "pass_through(x1)")


def _main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--diagram",
        "--descriptors",
        "--parameters-text",
        "--parameters",
        "--circuit",
        "--images",
        "--pdk-descriptor",
        "--pdk-descriptors",
        "--child-cells",
        "--stick-declarations",
        "--stick-expand",
        "--place-rows",
    ):
        parser.add_argument(flag, required=True)
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
