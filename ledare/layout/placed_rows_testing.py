# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Shared test-only runner that places stick rows and draws procedural
scripts through Ledare's Rust binaries (`stick_declarations`, `place_rows`,
`script_layout`, `draw`), so `ledare/layout` and `ledare/signoff` tests and
fixtures carry neither Python's `Layout` nor `case_drawing`/`script_rows`
(proposals/done/layout_in_rust.md, step 17).

Callers supply each fixture's Bazel label and parameter descriptor set
(`label`, `descriptors`) so this library stays free of package-specific
descriptors."""

from __future__ import annotations

import subprocess
import tempfile
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, net_images
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.rows import placed_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block

PDKS = ("gf180mcuD", "sky130A")

_STICK_DECLARATIONS = own_path("ledare/layout/stick/expansion/stick_declarations")
_PLACE_ROWS = own_path("ledare/layout/rows/place_rows")
_SCRIPT_LAYOUT = own_path("ledare/layout/procedural/script_layout")
_DRAW = own_path("ledare/layout/draw/draw")
_PDK_DESCRIPTORS = own_path("ledare/layout/stick/frontend/pdk_descriptors.binpb")


def runfile(rlocation: str) -> Path:
    """Resolves `rlocation` in the test's runfiles tree."""
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def run(command: Sequence[str], step: str) -> None:
    """Runs one Rust layout binary step, raising `LayoutError` on failure."""
    ran = subprocess.run(command, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        output = (ran.stderr or ran.stdout).strip()
        raise LayoutError(f"{step} exited {ran.returncode}: {output}")


def _write_children(
    work: Path, pdk: Pdk, children: Sequence[Cell]
) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """Writes each child's Library into `work` and returns the flags for
    `place_rows` (`--cells=<path>`) and `draw` (`--child-cells=<name>|<path>`).
    `stick_declarations` and `stick_expand` take no child-cells flag."""
    if children and "|" in str(work):
        raise ValueError(
            f"{work}: temporary directory path contains `|`, which `draw` uses to "
            "split `--child-cells=<target>|<path>`"
        )
    place_flags: list[str] = []
    draw_flags: list[str] = []
    seen: set[int] = set()
    for index, child in enumerate(children):
        if id(child) in seen:
            continue
        seen.add(id(child))
        child_path = work / f"child_{index}.cells.binpb"
        child_path.write_bytes(
            child.library(pdk.name).SerializeToString(deterministic=True)
        )
        place_flags.append(f"--cells={child_path}")
        draw_flags.append(f"--child-cells={child.name}|{child_path}")
    return tuple(place_flags), tuple(draw_flags)


def _write_variant(
    work: Path, block: Block, pdk: Pdk, parameters: Message | None
) -> tuple[str, Path, Path, Path, Path, Path]:
    given = parameters if parameters is not None else NoParameters()
    assert given.DESCRIPTOR is not None
    message = given.DESCRIPTOR.full_name
    parameters_path = work / "parameters.binpb"
    parameters_path.write_bytes(given.SerializeToString(deterministic=True))
    parameters_text = work / "parameters.txtpb"
    parameters_text.write_text(
        f"# proto-message: {message}\n{text_format.MessageToString(given)}"
    )
    circuit_path = work / "circuit.binpb"
    circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
    images_path = work / "images.binpb"
    images_path.write_bytes(
        net_images.images(block.package, block.module.name).SerializeToString(
            deterministic=True
        )
    )
    descriptor_path = work / "descriptor.binpb"
    descriptor_path.write_bytes(pdk.descriptor.SerializeToString(deterministic=True))
    return (
        message,
        parameters_path,
        parameters_text,
        circuit_path,
        images_path,
        descriptor_path,
    )


def frame_of(*rows: str, statements: Sequence[str] = ()) -> str:
    """A diagram of rows alone, one frame of `rows`, each a row's or a
    rail's binding as a diagram writes it (`nmos := row("MN", sd = "down")`,
    `vss := rail(net("vss"), contact_rows = 2)`), from the top down, with every
    row's ends, and the layout's `statements` (`exact_gap(nring, n, 2000)`)."""
    names = ", ".join(row.split(":=")[0].strip() for row in rows)
    listed = "".join(f"                {row},\n" for row in rows)
    stated = "".join(f"        {statement},\n" for statement in statements)
    return (
        "layout(\n    frames = [\n        frame(\n            columns = [\n"
        f"                left_end({names}),\n                right_end({names}),\n"
        f"            ],\n            rows = [\n{listed}            ],\n"
        "        ),\n    ],\n"
        + (f"    statements = [\n{stated}    ],\n" if statements else "")
        + ")\n"
    )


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
    """A picture of rows (`rows/testing.py`'s `rows_of`), from the top down,
    as a stick diagram of rows alone: each line a row named after its line
    (`line3`), a tap line `tap <net>` a rail; each row of transistors turned
    `sd`, or alternating when `alternate` is set; with `dummies`,
    `contact_rows`, `butted` row indices, and `rings` (top and bottom rail
    indices)."""
    names: list[str] = []
    lines: list[str] = []
    for number, line in enumerate(text.splitlines(), start=1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        words = line.split()
        if words[0] == "tap" and len(words) != 2:
            raise LayoutError(f"line {number}: a tap row is `tap <net>`")
        if words.count("|") > 1:
            raise LayoutError(f"line {number}: a row has at most one `|`")
        names.append(f"line{number}")
        lines.append(line)
    for i, (top, bottom) in enumerate(rings):
        where = f"ring{i}, rows {top} to {bottom}"
        if not 0 <= top < bottom < len(lines):
            raise LayoutError(
                f"{where}: a ring's top and bottom are two of the {len(lines)} "
                "rows, its top above its bottom"
            )
        for end in (top, bottom):
            if not lines[end].startswith("tap "):
                raise LayoutError(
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
            options = [f'net("{words[1]}")']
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
    return frame_of(*written)


@dataclass(frozen=True)
class PreparedStick:
    """Variant inputs and `stick_declarations` + `place_rows` outputs in a
    working directory, ready for `draw --placed` (and follow-up tools such as
    `finish_placed --records`) or `stick_expand` + `draw`."""

    diagram: Path
    descriptors: Path
    pdk_descriptors: Path
    parameters: Path
    parameters_text: Path
    circuit: Path
    images: Path
    descriptor: Path
    declared: Path
    statements: Path
    rows: Path
    label: str
    variant: str
    message: str
    pdks_arg: str
    variant_flag: str
    place_child_flags: tuple[str, ...] = ()
    draw_child_flags: tuple[str, ...] = ()


@dataclass(frozen=True)
class PlacedRun:
    """Outputs of `stick_declarations` -> `place_rows` -> `draw --placed` in
    a caller-owned working directory, with the parsed `Placed` message and
    the paths (`placed_path`, `prepared`) needed by follow-up steps such as
    `finish_placed --records`."""

    placed: draw_placed_pb2.Placed
    placed_path: Path
    prepared: PreparedStick


def prepare_stick(
    work: Path,
    block: Block,
    pdk: Pdk,
    *,
    label: str,
    descriptors: Path,
    path: Path | None = None,
    text: str | None = None,
    name: str = "rows.stk",
    parameters: Message | None = None,
    children: Sequence[Cell] = (),
    pdks: Sequence[str] = PDKS,
    allow_unpinned_ports: bool = False,
) -> PreparedStick:
    """Writes variant inputs into `work` and runs `stick_declarations`
    (`--subcell-depth=1`) and `place_rows` for `block` on `pdk` using the
    caller's fixture `label` and parameter `descriptors`. No `--subcells`
    directory is passed, so `stick_declarations` refuses any diagram declaring
    `def` subcells."""
    if (path is None) == (text is None):
        raise ValueError("give exactly one of path and text")
    declarations_bin = runfile(_STICK_DECLARATIONS)
    place_rows_bin = runfile(_PLACE_ROWS)
    pdk_descriptors = runfile(_PDK_DESCRIPTORS)
    variant = name.removesuffix(".stk")
    pdks_arg = ",".join(pdks)

    if text is not None:
        diagram_path = work / name
        diagram_path.write_text(text)
    else:
        assert path is not None
        diagram_path = path

    (
        message,
        parameters_path,
        parameters_text,
        circuit_path,
        images_path,
        descriptor_path,
    ) = _write_variant(work, block, pdk, parameters)
    declared_path = work / "declarations.binpb"
    statements_path = work / "statements.binpb"
    rows_path = work / "rows.binpb"
    place_child_flags, draw_child_flags = _write_children(work, pdk, children)
    variant_flag = "--variant=" + ":".join(
        [
            block.name,
            pdk.name,
            str(parameters_path),
            str(circuit_path),
            str(images_path),
            str(descriptor_path),
        ]
    )
    run(
        [
            str(declarations_bin),
            f"--diagram={diagram_path}",
            f"--descriptors={descriptors}",
            f"--message={message}",
            f"--pdks={pdks_arg}",
            f"--pdk-descriptors={pdk_descriptors}",
            variant_flag,
            f"--output={declared_path}",
            f"--statements={statements_path}",
            "--subcell-depth=1",
            *(("--allow-unpinned-ports",) if allow_unpinned_ports else ()),
        ],
        f"stick_declarations on {name}",
    )
    run(
        [
            str(place_rows_bin),
            f"--block={label}",
            f"--pdk={pdk.name}",
            f"--diagram={diagram_path}",
            f"--descriptors={descriptors}",
            f"--parameters-text={parameters_text}",
            f"--parameters={parameters_path}",
            f"--circuit={circuit_path}",
            f"--pdk-descriptor={descriptor_path}",
            f"--declarations={declared_path}",
            f"--statements={statements_path}",
            *place_child_flags,
            f"--output={rows_path}",
        ],
        f"place_rows on {name}",
    )
    return PreparedStick(
        diagram=diagram_path,
        descriptors=descriptors,
        pdk_descriptors=pdk_descriptors,
        parameters=parameters_path,
        parameters_text=parameters_text,
        circuit=circuit_path,
        images=images_path,
        descriptor=descriptor_path,
        declared=declared_path,
        statements=statements_path,
        rows=rows_path,
        label=label,
        variant=variant,
        message=message,
        pdks_arg=pdks_arg,
        variant_flag=variant_flag,
        place_child_flags=place_child_flags,
        draw_child_flags=draw_child_flags,
    )


def run_stick_placed(
    work: Path,
    block: Block,
    pdk: Pdk,
    *,
    label: str,
    descriptors: Path,
    path: Path | None = None,
    text: str | None = None,
    name: str = "rows.stk",
    parameters: Message | None = None,
    children: Sequence[Cell] = (),
    pdks: Sequence[str] = PDKS,
) -> PlacedRun:
    """Places the rows declared by a stick diagram (`path` or `text`, named
    `name`) in `work` for `block` on `pdk` at `parameters`, running
    `stick_declarations`, `place_rows`, and `draw --placed` with the caller's
    fixture `label` and parameter `descriptors`."""
    draw_bin = runfile(_DRAW)
    prepared = prepare_stick(
        work,
        block,
        pdk,
        label=label,
        descriptors=descriptors,
        path=path,
        text=text,
        name=name,
        parameters=parameters,
        children=children,
        pdks=pdks,
        allow_unpinned_ports=True,
    )
    placed_path = work / "placed.binpb"
    run(
        [
            str(draw_bin),
            "draw",
            f"--block={prepared.label}",
            f"--variant={prepared.variant}",
            f"--pdk={pdk.name}",
            f"--diagram={prepared.diagram}",
            f"--descriptors={prepared.descriptors}",
            f"--pdks={prepared.pdks_arg}",
            f"--pdk-descriptors={prepared.pdk_descriptors}",
            f"--parameters-text={prepared.parameters_text}",
            f"--parameters={prepared.parameters}",
            f"--circuit-in={prepared.circuit}",
            f"--images={prepared.images}",
            f"--pdk-descriptor={prepared.descriptor}",
            f"--declarations={prepared.declared}",
            f"--statements={prepared.statements}",
            f"--rows={prepared.rows}",
            f"--expanded={work / 'unused_expanded.binpb'}",
            *prepared.draw_child_flags,
            f"--gds={work / 'unused.gds'}",
            f"--cells={work / 'unused_cells.binpb'}",
            f"--drawing={work / 'unused_drawing.binpb'}",
            f"--drawn-circuit={work / 'unused_drawn.binpb'}",
            f"--circuit={work / 'unused_circuit.binpb'}",
            f"--placed={placed_path}",
        ],
        f"draw --placed on {name}",
    )
    return PlacedRun(
        placed=draw_placed_pb2.Placed.FromString(placed_path.read_bytes()),
        placed_path=placed_path,
        prepared=prepared,
    )


def stick_placed(
    block: Block,
    pdk: Pdk,
    *,
    label: str,
    descriptors: Path,
    path: Path | None = None,
    text: str | None = None,
    name: str = "rows.stk",
    parameters: Message | None = None,
    pdks: Sequence[str] = PDKS,
) -> draw_placed_pb2.Placed:
    """Places the rows declared by a stick diagram (`path` or `text`, named
    `name`) for `block` on `pdk` at `parameters`, running
    `stick_declarations`, `place_rows`, and `draw --placed`."""
    with tempfile.TemporaryDirectory() as directory:
        return run_stick_placed(
            Path(directory),
            block,
            pdk,
            label=label,
            descriptors=descriptors,
            path=path,
            text=text,
            name=name,
            parameters=parameters,
            pdks=pdks,
        ).placed


def draw_script(
    block: Block,
    pdk: Pdk,
    text: str,
    *,
    label: str,
    descriptors: Path,
    name: str = "layout.stk.star",
    parameters: Message | None = None,
    pdks: Sequence[str] = PDKS,
) -> tuple[Cell, placed_pb2.Rows]:
    """Evaluates and draws the procedural layout `text` (named `name`) for
    `block` on `pdk` at `parameters`, running `script_layout` and `draw`
    through `finish`, returning the finished `Cell` and `--lowered-rows`."""
    script_bin = runfile(_SCRIPT_LAYOUT)
    draw_bin = runfile(_DRAW)
    variant_name = name.removesuffix(".stk.star")
    pdks_arg = ",".join(pdks)

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        script_path = work / name
        script_path.write_text(text)
        (
            _,
            parameters_path,
            parameters_text,
            circuit_path,
            _,
            descriptor_path,
        ) = _write_variant(work, block, pdk, parameters)
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"
        lowered_rows_path = work / "lowered_rows.binpb"
        run(
            [
                str(script_bin),
                f"--script={script_path}",
                f"--name={name}",
                f"--descriptors={descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--rows-statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--text={work / 'text.txt'}",
            ],
            f"script_layout on {name}",
        )
        run(
            [
                str(draw_bin),
                "draw",
                f"--block={label}",
                f"--variant={variant_name}",
                f"--pdk={pdk.name}",
                f"--script={script_path}",
                f"--descriptors={descriptors}",
                f"--pdks={pdks_arg}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit_drawn.binpb'}",
                f"--drawn={work / 'drawn.binpb'}",
                f"--lowered-rows={lowered_rows_path}",
            ],
            f"draw on {name}",
        )
        library = cell_pb2.Library.FromString(cells_path.read_bytes())
        lowered_rows = placed_pb2.Rows.FromString(lowered_rows_path.read_bytes())
        return from_library(library), lowered_rows


def cell_of_placed(block: Block, placed: draw_placed_pb2.Placed) -> Cell:
    """A frozen `Cell` of `block` holding `placed`'s shapes and dummies."""
    cell = Cell(block.name)
    for shape in placed.cell.shapes:
        cell.add(shape.layer, Rect.of(shape.rect), shape.net, shape.source)
    for k, mosfet in enumerate(placed.dummies, start=1):
        cell.dummy(circuit_pb2.Device(name=f"dummy{k}", mosfet=mosfet))
    cell.freeze()
    return cell
