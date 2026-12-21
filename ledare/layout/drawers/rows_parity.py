# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A drawer's rows step held to the build's (diagram_drawer.py's `placed_rows`, the
rows' extension, against place_rows, the program of the build's rows step):
within `held`, each rows step that a drawer runs in its process is run
again by place_rows, on the same inputs, written as the build gives them,
and the two held to each other, so that the drawer's path, which no build
action takes, can't drift from the build's (proposals/done/layout_in_rust.md,
step 8, the drawers without a Python `Layout`); and `held_to_build` holds
a drawer's rows steps of a block that the build draws to the rows files
that the build wrote. A testonly library, for the tests that draw: draw/'s
drawers_test, stick/cases' rows_parity_test, and the fixtures' build tests
(stick_block_test's and subcell_test's drawer_rows_build_test)."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from collections.abc import Callable, Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from unittest import mock

from ledare.layout.child_cells import ChildCells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.model import part_pb2
from ledare.layout.rows import placement_pb2
from ledare.layout.stick import diagram


@contextmanager
def held(test: unittest.TestCase, place_rows: Path) -> Iterator[list[str]]:
    """Within it, each rows step that a drawer runs (`diagram_drawer.placed_rows`)
    run by `place_rows` too, the build's program, on the same inputs: the
    variant's files, its parameters' header (all that it reads of their
    text), the declarations and the statements, the children's cells, a
    `--cells` each, and the subcells, a subcell's part and its callees, a
    `--callee` each, or the block's, their parts' and cells' directories, as
    the build gives them; and `test` holding the two alike: the rows that
    they write byte for byte, or, where place_rows refuses them, exit 1,
    the drawer's error in the words that place_rows prints after its banner.
    A script's rows, which no build step places, it leaves to the drawing
    program, which holds them to its own placement. It yields what each held
    of what it placed, "<block>" or the subcell's name, then ": placed" or
    ": refused", or "<script>: not held", for the test to check that it held
    the steps that it meant to."""
    run = diagram_drawer.placed_rows
    found: list[str] = []

    def both(
        stick: diagram.Diagram,
        variant: diagram.Variant,
        declarations: Path,
        statements: Path,
        output: Path,
        children: ChildCells | None,
        part: Path | None = None,
        subcells: Sequence[placement_pb2.Subcell] = (),
    ) -> placement_pb2.Placed:
        if stick.script:
            # A script's rows, which a test's edits place again: no build
            # step places them so, its host does, and the drawing program
            # holds them to its own placement byte for byte (draw_rows.rs,
            # `same_rows`).
            found.append("<script>: not held")
            return run(
                stick,
                variant,
                declarations,
                statements,
                output,
                children,
                part,
                subcells,
            )
        ran = place_rows_ran(
            place_rows,
            stick,
            variant,
            declarations,
            statements,
            children,
            part,
            subcells,
        )
        name = part_pb2.Part.FromString(part.read_bytes()).name if part else ""
        what = name or "<block>"
        test.assertIn(ran.status, (0, 1), ran.said)
        if ran.rows is not None:
            placed = run(
                stick,
                variant,
                declarations,
                statements,
                output,
                children,
                part,
                subcells,
            )
            test.assertEqual(output.read_bytes(), ran.rows, what)
            found.append(f"{what}: placed")
            return placed
        words = ran.said.rstrip("\n").split("\n", 1)[1]
        with test.assertRaises(Exception) as refused:
            run(
                stick,
                variant,
                declarations,
                statements,
                output,
                children,
                part,
                subcells,
            )
        test.assertEqual(str(refused.exception), words, what)
        found.append(f"{what}: refused")
        raise refused.exception

    with mock.patch.object(diagram_drawer, "placed_rows", both):
        yield found


@dataclass(frozen=True)
class PlaceRowsRan:
    """A run of place_rows: its exit status, what it printed to its stderr,
    and the rows that it wrote, where it exited 0."""

    status: int
    said: str
    rows: bytes | None


def place_rows_ran(
    place_rows: Path,
    stick: diagram.Diagram,
    variant: diagram.Variant,
    declarations: Path,
    statements: Path,
    children: ChildCells | None,
    part: Path | None = None,
    subcells: Sequence[placement_pb2.Subcell] = (),
) -> PlaceRowsRan:
    """`place_rows`, the build's program, run on the inputs of a drawer's
    rows step (`diagram_drawer.placed_rows`'s), as the build's rows step is given
    them (`_line`), writing its rows into a directory of its own."""
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        line = _line(place_rows, stick, variant, work, children, part, subcells)
        written = work / "rows.binpb"
        ran = subprocess.run(
            [
                *line,
                f"--declarations={declarations}",
                f"--statements={statements}",
                f"--output={written}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        rows = written.read_bytes() if ran.returncode == 0 else None
        return PlaceRowsRan(ran.returncode, ran.stderr, rows)


def held_to_build(
    test: unittest.TestCase, draw: Callable[[], object], built: Sequence[Path]
) -> list[str]:
    """`draw`, a drawer's drawing of a block that the build draws, each rows
    step that it runs (`diagram_drawer.placed_rows`) held byte for byte to the rows
    that the build's rows step wrote of the same scope, among `built`, the
    files of the layout's `_stick` group: the block's
    `<name>_stick_rows.binpb`, and a subcell's `<def>/rows.binpb` of its
    level's `<name>_stick_level_<k>_work`. So the drawer's path is held end
    to end to the build's, the inputs that it writes among it. Each scope
    held, "<block>" or "level_<k>/<def>", sorted."""
    run = diagram_drawer.placed_rows
    placed: dict[str, bytes] = {}

    def kept(
        stick: diagram.Diagram,
        variant: diagram.Variant,
        declarations: Path,
        statements: Path,
        output: Path,
        children: ChildCells | None,
        part: Path | None = None,
        subcells: Sequence[placement_pb2.Subcell] = (),
    ) -> placement_pb2.Placed:
        found = run(
            stick, variant, declarations, statements, output, children, part, subcells
        )
        scope = (
            "<block>"
            if part is None
            else f"{part.parent.parent.name}/{part.parent.name}"
        )
        placed[scope] = output.read_bytes()
        return found

    with mock.patch.object(diagram_drawer, "placed_rows", kept):
        draw()
    for scope, data in placed.items():
        if scope == "<block>":
            (file,) = [p for p in built if p.name.endswith("_stick_rows.binpb")]
        else:
            level, name = scope.split("/")
            (work,) = [p for p in built if p.name.endswith(f"_stick_{level}_work")]
            file = work / name / "rows.binpb"
        test.assertEqual(data, file.read_bytes(), scope)
    return sorted(placed)


def _line(
    place_rows: Path,
    stick: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    children: ChildCells | None,
    part: Path | None,
    subcells: Sequence[placement_pb2.Subcell],
) -> list[str]:
    """place_rows' command line of the rows step on `stick` in `variant`,
    but for the declarations, the statements and the output, its files
    written into `work` where the drawer holds them as messages: the
    parameters' header, the children's cells, and the subcells' parts and
    cells, as the build's rows step is given them (ledare/layout/layout.bzl,
    `_stick_actions`, `_diagram_subcell`)."""
    text = work / "parameters.txtpb"
    text.write_text(f"# proto-message: {variant.message}\n")
    cells: list[str] = []
    for k, child in enumerate(children or ()):
        path = work / f"child_{k}_cells.binpb"
        path.write_bytes(child.library.SerializeToString(deterministic=True))
        cells.append(f"--cells={path}")
    given: list[str] = []
    if part is not None:
        given.append(f"--part={part}")
        for s in subcells:
            at = work / "callees" / s.part.name
            at.mkdir(parents=True)
            (at / "part.binpb").write_bytes(s.part.SerializeToString())
            (at / "cells.binpb").write_bytes(s.cells.SerializeToString())
            if s.HasField("interface"):
                (at / "interface.binpb").write_bytes(s.interface.SerializeToString())
                given.append(
                    f"--callee={at / 'part.binpb'}|{at / 'cells.binpb'}|{at / 'interface.binpb'}"
                )
            else:
                given.append(f"--callee={at / 'part.binpb'}|{at / 'cells.binpb'}")
    else:
        parts, drawn = work / "subcells", work / "subcell_cells"
        for s in subcells:
            at = parts / "level_1" / s.part.name
            at.mkdir(parents=True)
            (at / "part.binpb").write_bytes(s.part.SerializeToString())
            (drawn / s.part.name).mkdir(parents=True)
            (drawn / s.part.name / "cells.binpb").write_bytes(
                s.cells.SerializeToString()
            )
            if s.HasField("interface"):
                (drawn / s.part.name / "interface.binpb").write_bytes(
                    s.interface.SerializeToString()
                )
        parts.mkdir(exist_ok=True)
        drawn.mkdir(exist_ok=True)
        given += [f"--subcells={parts}", f"--subcell-cells={drawn}"]
    return [
        str(place_rows),
        f"--block={stick.block}",
        f"--pdk={variant.pdk}",
        f"--diagram={stick.path}",
        f"--descriptors={stick.descriptors}",
        f"--parameters-text={text}",
        f"--parameters={variant.parameters}",
        f"--circuit={variant.circuit}",
        f"--pdk-descriptor={variant.descriptor}",
        *cells,
        *given,
    ]
