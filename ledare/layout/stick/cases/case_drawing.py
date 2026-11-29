"""The cases' layouts and rows as the drawing step makes them, for the
cases' tests: a diagram's layout drawn in the test's process (`layout`) and
its reference (`reference`); the rows that a diagram declares, placed on a
layout as the drawing step places them (`rows`); a picture of rows written
as a stick diagram (`picture`); and rows' declarations written as data
(`declarations` and the rows that it takes)."""

from __future__ import annotations

import tempfile
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path
from typing import Any

from ledare.layout.abutment import SIDES
from ledare.layout.drawers import diagram_drawer
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.rows.declarations import RowsError
from ledare.layout.rows.declarations_pb2 import (
    Declarations,
    DeclaredFrame,
    DeclaredRow,
    StatedGap,
    Value,
)
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.stick.expansion import expansion_pb2
from ledare.schematic.schematic import Generator


def layout(schematic: Generator[Any], name: str) -> diagram_drawer.DiagramLayout:
    """`schematic`'s layout drawn from the diagram `name`, one of the test's
    arguments (`fixture_goldens.configured`), in the test's process as a
    tool draws a block's diagram: a drawer of children's cells
    (`child_cells.drawn`) and of finished layouts, as a layout generator of
    Python's was for Ledare's tests. The diagram reads the schematic's own
    parameters, typed by the test's descriptor set, the one that its
    arguments give (`stick_args`' `descriptors`), which holds their
    message."""
    label = f"{fixture_goldens.PACKAGE}:{name.removesuffix('.stk')}"
    return diagram_drawer.DiagramLayout(
        schematic, fixture_goldens.stick(name, label), fixture_goldens.programs()
    )


def reference(drawer: diagram_drawer.DiagramLayout, generator: str) -> str:
    """`drawer`'s reference, as the build writes a block's
    (`DiagramLayout.of`), its schematic generator `generator`,
    "module:function": for a test of what reads the build's arguments, which
    carries the drawing program, as the build's references do (cases.bzl).
    A ValueError for a drawer without one."""
    stick, programs = drawer.diagram, drawer.programs
    if programs.draw is None:
        raise ValueError(
            f"{stick.block}: its drawer has no drawing program, which a reference "
            "names: give the test the cases' arguments (cases.bzl, `stick_args`)"
        )
    fields = {
        "generator": generator,
        "block": stick.block,
        "diagram": stick.path,
        "descriptors": stick.descriptors,
        "pdks": ",".join(stick.pdks),
        "declarations": programs.declarations,
        "expand": programs.expand,
        "pdk_descriptors": programs.pdk_descriptors,
        "draw": programs.draw,
        "subcell_depth": drawer.subcell_depth,
    }
    return diagram_drawer.PREFIX + ";".join(f"{k}={v}" for k, v in fields.items())


def picture(
    text: str,
    *,
    sd: str = "up",
    alternate: bool = False,
    dummies: Mapping[int, int] | None = None,
    contact_rows: Mapping[int, int] | None = None,
    butted: Collection[int] = (),
    rings: Sequence[tuple[int, int]] = (),
) -> str:
    """A picture of rows (rows/testing.py's `rows_of`), from the top down,
    as a stick diagram of rows alone, which `rows` takes as its `text`:
    each line a row, named after its line ("line3"), a tap line `tap <net>`
    a rail; each row of transistors turned `sd`, or, where `alternate`, the
    other way from the one above it, the first `sd`; with `dummies` at the
    ends of rows and `contact_rows` in rails, by each row's index among
    the rows, the rows of transistors that are `butted`, and the guard
    `rings`, each the indices of its top and bottom rails. It refuses, with
    a RowsError, what `rows_of` and `ring` refused: a tap line that isn't
    `tap <net>`, a row of more than one `|`, and a ring whose ends aren't
    two rails, its top above its bottom, rather than write a diagram
    without them."""
    names: list[str] = []
    lines: list[str] = []
    for number, line in enumerate(text.splitlines(), start=1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        words = line.split()
        if words[0] == "tap" and len(words) != 2:
            raise RowsError(f"line {number}: a tap row is `tap <net>`")
        if words.count("|") > 1:
            raise RowsError(f"line {number}: a row has at most one `|`")
        names.append(f"line{number}")
        lines.append(line)
    for i, (top, bottom) in enumerate(rings):
        where = f"ring{i}, rows {top} to {bottom}"
        if not 0 <= top < bottom < len(lines):
            raise RowsError(
                f"{where}: a ring's top and bottom are two of the {len(lines)} "
                "rows, its top above its bottom"
            )
        for end in (top, bottom):
            if not lines[end].startswith("tap "):
                raise RowsError(
                    f"{where}: a ring's top and bottom are rails, but row {end} "
                    f"({names[end].replace('line', 'line ')}) is a row of transistors"
                )
    dummies, contact_rows = dummies or {}, contact_rows or {}
    tops = {bottom: top for top, bottom in rings}
    other = {"up": "down", "down": "up"}
    written: list[str] = []
    turned = 0
    for k, (name, line) in enumerate(zip(names, lines, strict=True)):
        words = line.split()
        if words[0] == "tap":
            options = [f'"{words[1]}"']
            if k in contact_rows:
                options.append(f"contact_rows = {contact_rows[k]}")
            if k in tops:
                options.append(f"ring = {names[tops[k]]}")
            written.append(f"{name} := rail({', '.join(options)})")
            continue
        side = other[sd] if alternate and turned % 2 else sd
        options = [f'"{line}"', f'sd = "{side}"']
        if dummies.get(k):
            options.append(f"dummies = {dummies[k]}")
        if k in butted:
            options.append("butted = True")
        written.append(f"{name} := row({', '.join(options)})")
        turned += 1
    ends = ", ".join(names)
    body = "".join(f"                {line},\n" for line in written)
    return (
        "layout(\n    frames = [\n        frame(\n            columns = [\n"
        f"                left_end({ends}),\n                right_end({ends}),\n"
        f"            ],\n            rows = [\n{body}            ],\n"
        "        ),\n    ],\n)\n"
    )


def rows(
    layout: Layout,
    name: str,
    parameters: CaseParameters | None = None,
    text: str | None = None,
    expanded: bool = False,
    label: str | None = None,
) -> NativeRows:
    """The rows that the diagram `name`, one of the test's arguments
    (`fixture_goldens.configured`), declares for `layout`'s schematic at
    `parameters`, placed on `layout` as the Python's drawing step placed
    them (`_place`), its statements stated, and nothing routed or
    finished: for a test that reads rows as placed, as `Layout.place_rows`
    placed the rows that it wrote in Python. The diagram reads its options
    from `parameters`, the cases' own (cases.proto), which say nothing of
    the schematic, whose own parameters `layout`'s schematic was made
    from. Given `text`, the diagram is that text, named `name`, which a
    test writes of a picture of rows, and no argument of the test's. Where
    `expanded`, the layout states what the diagram's expansion on the
    placed rows states before the drawing step lowers, its edges that abut,
    its pins' places and its statements, for a test that routes the rows
    itself. Its errors name `label`, the
    diagram's package's label, by default the cases'."""
    given = parameters if parameters is not None else CaseParameters()
    schematic = layout.schematic
    label = label or f"{fixture_goldens.PACKAGE}:{name.removesuffix('.stk')}"
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        path = None
        if text is not None:
            path = work / name
            path.write_text(text)
        stick = fixture_goldens.stick(name, label, path)
        variant = diagram.variant_files(
            schematic, layout.pdk, given, work, schematic.name
        )
        declared_path, statements_path = (
            work / "declarations.binpb",
            work / "statements.binpb",
        )
        diagram.declarations(
            fixture_goldens.programs(), stick, variant, declared_path, statements_path
        )
        declared = Declarations.FromString(declared_path.read_bytes())
        statements = Statements.FromString(statements_path.read_bytes())
        native = _place(layout, declared, statements, label)
        if expanded:
            assert native.placed is not None
            placed, output = work / "rows.binpb", work / "expanded.binpb"
            placed.write_bytes(native.placed.rows.SerializeToString(deterministic=True))
            diagram.expand(fixture_goldens.programs(), stick, variant, placed, output)
            expansion = expansion_pb2.Expanded.FromString(output.read_bytes())
            if expansion.abut:
                layout.abut(*(e for w in expansion.abut for e in SIDES if e == w))
            if expansion.pins_at:
                layout.pins_at(expansion.pins_at)
            layout.state(*(statement_of_message(m) for m in expansion.statements))
    return native


def _place(
    layout: Layout, declared: Declarations, statements: Statements, label: str
) -> NativeRows:
    """The rows that `declared` declares placed on `layout`
    (`Layout.place_declarations`), after the statements that the rows draw
    by, `statements`, are stated: their errors a DiagramError at the stage
    `placement` naming `label`, as the build's rows step's are. The part of
    the Python's drawing step's `place` that `rows` needs, moved here, into
    its one caller, when that step went from diagram.py, as the cases'
    parameters state no pins, cuts or enclosures; it goes with `rows` and
    the Python `Layout` (proposals/layout_in_rust.md, step 17, MR 10)."""
    try:
        layout.state(*(statement_of_message(m) for m in statements.statements))
        return layout.place_declarations(declared)
    except ValueError as error:
        raise diagram.DiagramError("placement", label, str(error)) from error


def declarations(
    *rows: DeclaredRow, gaps: Sequence[int | StatedGap] = ()
) -> Declarations:
    """`rows`, from the top down, as one frame of the rows' declarations,
    `gaps` apart, each a number of nm or as `least` states it, as a stick
    diagram's are written (`stick_declarations`) and
    `Layout.place_declarations` places them: for a test whose rows of
    cells name a subcell's part that it draws itself, which a diagram
    names only by a subcell of its own, and for a case or a test that
    places rows without a diagram's programs."""
    found = Declarations()
    found.frames.append(frame("", *rows, gaps=gaps))
    return found


def least(nm: int = 0) -> StatedGap:
    """A gap of at least `nm` nm, as a declaration states it: `auto` where
    `nm` is 0, the rows' least."""
    return StatedGap(at_least=nm)


def _gap(gap: int | StatedGap) -> StatedGap:
    """`gap`, a number of nm or a gap as stated, as stated."""
    return gap if isinstance(gap, StatedGap) else StatedGap(nm=gap)


def frame(
    name: str, *rows: DeclaredRow, gaps: Sequence[int | StatedGap] = ()
) -> DeclaredFrame:
    """A frame `name` of `rows`, from the top down, `gaps` apart, as
    `declarations` takes them, which `frames` places beside others."""
    found = DeclaredFrame(name=name)
    found.rows.extend(rows)
    found.gaps.extend(_gap(g) for g in gaps)
    return found


def frames(
    *framed: DeclaredFrame,
    gaps: Sequence[int | StatedGap] = (),
    align: str | Sequence[str],
) -> Declarations:
    """`framed`, from left to right, `gaps` apart, as `declarations` takes
    them, aligned at `align`, which placement requires, as
    `Layout.place_frames` takes it: "top", their top rows' tops level,
    "bottom", their bottom rows' bottoms level, or the names of rows with
    rails, one in each frame, left to right, a tap row or a resistor row
    with its tap, the middles of whose rails stand level."""
    found = Declarations()
    found.frames.extend(framed)
    found.gaps.extend(_gap(g) for g in gaps)
    if isinstance(align, str):
        found.align.str = align
    else:
        found.align.tuple.items.extend(Value(str=name) for name in align)
    return found


def resistors(name: str, *left: str) -> DeclaredRow:
    """A row of resistors `name` (`resistors`): `left`, from left to right,
    no axis, none flipped, each on the tap of its body below it, the row's
    rail."""
    row = DeclaredRow()
    row.resistors.left.extend(left)
    row.resistors.name.str = name
    row.resistors.flipped.tuple.SetInParent()
    return row


def capacitors(name: str, *names: str, contacts: str) -> DeclaredRow:
    """A row of a capacitor `name` (`capacitors`): `names`, its contacts
    on its `contacts` side."""
    row = DeclaredRow()
    row.capacitors.names.extend(names)
    row.capacitors.name.str = name
    row.capacitors.contacts.str = contacts
    return row


def instances(
    name: str,
    *left: str,
    mirrored: Sequence[str] = (),
    turned: Mapping[str, int] | None = None,
) -> DeclaredRow:
    """A row of cells `name` (`cells`): the instances or subcells' parts
    `left`, from left to right, those `mirrored` and those `turned`, by
    their turns."""
    row = DeclaredRow()
    row.instances.left.extend(left)
    row.instances.name.str = name
    row.instances.mirrored.extend(mirrored)
    for instance, degrees in (turned or {}).items():
        row.instances.turned.add(instance=instance, degrees=degrees)
    return row


def taps(name: str, net: str) -> DeclaredRow:
    """A row of taps `name` on `net` (`rail`), of one row of contacts."""
    row = DeclaredRow()
    row.taps.name, row.taps.net = name, net
    row.taps.rail_width.SetInParent()
    row.taps.contact_rows.int = 1
    row.taps.width.SetInParent()
    return row


def transistors(
    name: str,
    *left: str,
    sd: str,
    right: Sequence[str] | None = None,
    dummies: int = 0,
) -> DeclaredRow:
    """A row of transistors `name` (`row`): `left`, from left to right,
    and, where given, `right`, the other half of a mirrored row, from left
    to right, beyond its axis; turned `sd`, with `dummies` at each end and
    nothing butted."""
    row = DeclaredRow()
    row.transistors.name = name
    row.transistors.left.extend(left)
    if right is not None:
        row.transistors.right.names.extend(right)
    row.transistors.sd.str = sd
    row.transistors.dummies.int = dummies
    row.transistors.butted.bool = False
    return row
