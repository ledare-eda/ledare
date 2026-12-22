# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests `exclude_fill` as `finish` draws and holds it:
the PDK's fill exclusions over every MIM capacitor's bottom plate and over
the areas that a block states, by its own fixtures, turned and mirrored too,
and nothing else; blocks' areas merged where their fill isn't; a statement's
box held apart from another block's exclusion; and what each statement
refuses. The checks' own answers on shapes alone are the crate
`fill_exclusion`'s tests' (finish/fill_exclusion_tests.rs).

The fixtures' passives are passive rows placed through `script_layout` +
`draw --placed`, `testdata/capacitor_over.txtpb` lowered onto its rows-only
diagram through `stick_declarations` -> `place_rows` -> `draw --lowered`, and
every fixture finished through `//ledare/layout/draw:finish_placed` (with child
blocks supplied via `--child-cells`). A capacitor mirrored about the x axis,
which no row states, is the crate's Rust tests' (finish/fill_exclusion_tests.rs),
on the shapes that `Layout`'s own `capacitor` drew before rows replaced it."""

from __future__ import annotations

import functools
import subprocess
import tempfile
import unittest
from collections.abc import Mapping
from dataclasses import dataclass, replace
from pathlib import Path

from google.protobuf import text_format

from ledare import units, units_pb2
from ledare.layout import cell_pb2, passive_shapes, placed_rows_testing
from ledare.layout.cell import (
    Cell,
    Instance,
    Shape,
    Shapes,
    from_library,
)
from ledare.layout.devices import passives
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect, Transform
from ledare.layout.routing import graph_pb2
from ledare.layout.stick.cases import capacitors
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist, ground, inout

GF = pdk_testing.load("gf180mcuD")
NDMY = GF.descriptor.layout.fill_exclusion
(PMNDMY,) = GF.descriptor.layout.stated_fill_exclusions
WHY = "its parasitics would change"

_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_CAPACITOR_OVER_GRAPH = own_path("ledare/layout/fill/testdata/capacitor_over.txtpb")
_SCRIPT_LAYOUT = own_path("ledare/layout/procedural/script_layout")
_DRAW = own_path("ledare/layout/draw/draw")
_FINISH_PLACED = own_path("ledare/layout/draw/finish_placed")

# The capacitor's row above the resistor's, as a diagram of rows alone
# (formerly ledare/layout/capacitor_case.py's `_ROWS`), which
# `testdata/capacitor_over.txtpb` routes.
_CAPACITOR_OVER_ROWS = """layout(
    frames = [
        frame(
            columns = [left_end(cc, rz, body), right_end(cc, rz, body)],
            rows = [
                cc := capacitors("CC", contacts = "left"),
                rz := resistors("RZ", body := rail(net("vss")), tap = "down", turned = [part("RZ")]),
            ],
        ),
    ],
)
"""


@dataclass(frozen=True)
class _Finished:
    """A finished cell, its deterministic Library bytes for `--child-cells`,
    and its GDS bytes when finished through `finish_placed`."""

    cell: Cell
    library_bytes: bytes
    gds_bytes: bytes = b""


@dataclass
class _PlacedCase:
    """An unfinished drawing ready for `finish_placed`."""

    block: Block
    pdk: Pdk
    placed: draw_placed_pb2.Placed
    declarations: bytes | None = None
    children: tuple[_Finished, ...] = ()

    def clone(self) -> _PlacedCase:
        copied = draw_placed_pb2.Placed()
        copied.CopyFrom(self.placed)
        return _PlacedCase(
            self.block, self.pdk, copied, self.declarations, self.children
        )

    def exclude_fill(self, *members: str, why: str) -> None:
        self.placed.fill_exclusions.add(members=list(members), why=why)

    def add_shape(
        self,
        layer: str,
        rect: Rect,
        net: str = "",
        source: cell_pb2.Shape.Source.ValueType = cell_pb2.Shape.BLOCK,
    ) -> None:
        _add_shape(self.placed, layer, rect, net, source)

    def finish(self) -> _Finished:
        return _finish(self)


def _add_shape(
    placed: draw_placed_pb2.Placed,
    layer: str,
    rect: Rect,
    net: str,
    source: cell_pb2.Shape.Source.ValueType = cell_pb2.Shape.BLOCK,
) -> None:
    shape = placed.cell.shapes.add(layer=layer, net=net, source=source)
    shape.rect.CopyFrom(cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1))


def _add_pin(placed: draw_placed_pb2.Placed, net: str, layer: str, rect: Rect) -> None:
    pin = placed.cell.pins.add(net=net, layer=layer)
    pin.rect.CopyFrom(cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1))


def _place_child(
    placed: draw_placed_pb2.Placed,
    name: str,
    child: _Finished,
    transform: Transform,
    suffix: str,
) -> Rect:
    """Places `child` as `name` at `transform`, exports its pins onto
    `placed.cell` with `suffix`, and returns its placed bounding box."""
    placed.cell.placements.add(
        name=name,
        cell=child.cell.name,
        x=transform.x,
        y=transform.y,
        rotation=transform.rotation,
        mirror=transform.mirror,
    )
    for pin in child.cell.pins:
        rect = transform.rect(pin.rect)
        net = pin.net + suffix
        _add_shape(placed, pin.layer, rect, net)
        _add_pin(placed, net, pin.layer, rect)
    return transform.rect(child.cell.bbox)


def _finish(case: _PlacedCase) -> _Finished:
    """Finishes `case` through `//ledare/layout/draw:finish_placed`, raising
    `LayoutError` with the binary's exact refusal words on non-zero exit."""
    finish_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        placed_path = work / "placed.binpb"
        circuit_path = work / "circuit.binpb"
        descriptor_path = work / "descriptor.binpb"
        cells_path = work / "cells.binpb"
        gds_path = work / "cell.gds"
        placed_path.write_bytes(case.placed.SerializeToString())
        circuit_path.write_bytes(
            case.block.package.SerializeToString(deterministic=True)
        )
        descriptor_path.write_bytes(
            case.pdk.descriptor.SerializeToString(deterministic=True)
        )
        command = [
            str(finish_bin),
            f"--placed={placed_path}",
            f"--circuit-in={circuit_path}",
            f"--pdk-descriptor={descriptor_path}",
            f"--cells={cells_path}",
            f"--gds={gds_path}",
        ]
        if case.declarations is not None:
            decl_path = work / "declarations.binpb"
            decl_path.write_bytes(case.declarations)
            command.append(f"--declarations={decl_path}")
        seen: set[str] = set()
        for k, child in enumerate(case.children):
            if child.cell.name in seen:
                continue
            seen.add(child.cell.name)
            child_path = work / f"child_{k}.binpb"
            child_path.write_bytes(child.library_bytes)
            command.append(f"--child-cells={child.cell.name}|{child_path}")
        ran = subprocess.run(command, capture_output=True, text=True, check=False)
        if ran.returncode != 0:
            output = (ran.stderr or ran.stdout).strip()
            if ran.returncode != 1 or output.startswith("finish_placed:"):
                raise RuntimeError(f"finish_placed exited {ran.returncode}: {output}")
            raise LayoutError(output)
        raw = cells_path.read_bytes()
        return _Finished(
            from_library(cell_pb2.Library.FromString(raw)),
            raw,
            gds_path.read_bytes(),
        )


def _parts(pdk: Pdk, *, transistor: bool = False) -> Block:
    """Capacitors C1 and C2, 6 um square, and resistors R1 and R2 of
    poly_high, 5 um long, each on nets of its own, their bodies on vss;
    and with `transistor`, an NMOS M1."""
    netlist = Netlist()
    mim = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(6))
    for name in ("C1", "C2"):
        netlist.add(name, mim, a=f"{name.lower()}a", b=f"{name.lower()}b")
    poly = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    for name in ("R1", "R2"):
        netlist.add(name, poly, a=f"{name.lower()}a", b=f"{name.lower()}b", body="vss")
    if transistor:
        core = pdk.device_class("core")
        netlist.add(
            "M1",
            core.nmos(w=units.um(1), l=core.min_length_nm),
            d="r1a",
            g="r1b",
            s="vss",
            b="vss",
        )
    nets = ["c1a", "c1b", "c2a", "c2b", "r1a", "r1b", "r2a", "r2b"]
    return netlist.build("parts", [*(inout(n) for n in nets), ground("vss")])


def _place_script(
    block: Block, pdk: Pdk, rows: Mapping[str, str], gaps: str = ""
) -> tuple[_PlacedCase, dict[str, Rect]]:
    """Places the passive rows that `rows` declares by name, with `gaps`, for
    `block` on `pdk` through `script_layout` + `draw --placed`, pins every row
    contact and rail on `placed.cell`, and returns the unfinished `_PlacedCase`
    with each row's owned shapes' bounding box."""
    declared = "".join(f"    {name} = {row}\n" for name, row in rows.items())
    listed = ", ".join(rows)
    script = f"def layout():\n{declared}    place_rows([{listed}], gaps = [{gaps}])\n"
    script_bin = placed_rows_testing.runfile(_SCRIPT_LAYOUT)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        script_path = work / "parts.stk.star"
        script_path.write_text(script)
        params = NoParameters()
        parameters_path = work / "parameters.binpb"
        parameters_path.write_bytes(params.SerializeToString(deterministic=True))
        parameters_text = work / "parameters.txtpb"
        parameters_text.write_text("# proto-message: ledare.NoParameters\n")
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        placed_path = work / "placed.binpb"
        placed_rows_testing.run(
            [
                str(script_bin),
                f"--script={script_path}",
                "--name=parts.stk.star",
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
                "--allow-unpinned-ports",
            ],
            "script_layout on parts.stk.star",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block=//ledare/layout/fill:{block.name}",
                f"--variant={block.name}",
                f"--pdk={pdk.name}",
                f"--script={script_path}",
                f"--descriptors={descriptors}",
                f"--pdks={','.join(placed_rows_testing.PDKS)}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'unused.gds'}",
                f"--cells={work / 'unused_cells.binpb'}",
                f"--drawing={work / 'unused_drawing.binpb'}",
                f"--drawn-circuit={work / 'unused_drawn.binpb'}",
                f"--circuit={work / 'unused_circuit.binpb'}",
                f"--placed={placed_path}",
            ],
            "draw --placed on parts.stk.star",
        )
        pb = draw_placed_pb2.Placed.FromString(placed_path.read_bytes())
        declarations = declarations_path.read_bytes()
    for row in pb.rows.rows.rows:
        for contact in [*row.contacts, *([row.rail] if row.HasField("rail") else [])]:
            shape = contact.shape
            _add_pin(pb, shape.net, shape.layer, Rect.of(shape.rect))
    by_row: dict[str, list[Rect]] = {}
    for owner in pb.rows.rows.owners:
        by_row.setdefault(owner.row, []).append(
            Rect.of(pb.rows.rows.shapes[owner.shape].rect)
        )
    areas = {name: Rect.bounding(rects) for name, rects in by_row.items()}
    return _PlacedCase(block, pdk, pb, declarations), areas


@functools.cache
def _drawn_cached(
    pdk_name: str, transistor: bool, rotation: int
) -> tuple[_PlacedCase, tuple[Rect, Rect, Rect]]:
    pdk = pdk_testing.load(pdk_name)
    block = _parts(pdk, transistor=transistor)
    turned = f', turned = {{part("C1"): {rotation}}}' if rotation else ""
    case, areas = _place_script(
        block,
        pdk,
        {
            "rs": 'resistors("rs", "R1 R2", tap = "down")',
            "c1": f'capacitors("c1", "C1", contacts = "right"{turned})',
            "c2": 'capacitors("c2", "C2", contacts = "right")',
        },
        gaps="least_gap(rs, c1, 30000), least_gap(c1, c2, 22340)",
    )
    return case, (areas["c1"], areas["c2"], areas["rs"])


def _drawn(
    pdk: Pdk, *, transistor: bool = False, rotation: int = 0
) -> tuple[_PlacedCase, list[Rect]]:
    """`_parts` laid out: R1 and R2 side by side in a row at least 30 um
    above C1, C1 turned `rotation`, in a row of its own at least 22.34 um
    above C2's row, past GF's 20 um between fill exclusions that don't merge
    (DE.4), each pinned, R1 and R2's tap rail vss's pin; with each row's
    area, C1's, C2's and the resistors'."""
    case, areas = _drawn_cached(pdk.name, transistor, rotation)
    return case.clone(), list(areas)


def _lowered_capacitor_over() -> tuple[_PlacedCase, list[Rect]]:
    """`capacitors.over(GF)` placed on `_CAPACITOR_OVER_ROWS` through
    `stick_declarations` -> `place_rows`, then lowered on the authored graph
    `testdata/capacitor_over.txtpb` through `draw --lowered`, with `rz` and
    `cc`'s owned shape rectangles."""
    block = capacitors.over(GF)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)
    graph_path = placed_rows_testing.runfile(_CAPACITOR_OVER_GRAPH)
    graph = text_format.Parse(graph_path.read_text(), graph_pb2.Graph())
    expanded = expansion_pb2.Expanded(graph=graph)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = placed_rows_testing.prepare_stick(
            work,
            block,
            GF,
            label="//ledare/layout/fill:capacitor_over",
            descriptors=descriptors,
            text=_CAPACITOR_OVER_ROWS,
            name="capacitor_case.stk",
            allow_unpinned_ports=True,
        )
        expanded_path = work / "expanded.binpb"
        expanded_path.write_bytes(expanded.SerializeToString(deterministic=True))
        lowered_path = work / "lowered.binpb"
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--lowered={lowered_path}",
                f"--block={prep.label}",
                f"--variant={prep.variant}",
                f"--pdk={GF.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'unused.gds'}",
                f"--cells={work / 'unused_cells.binpb'}",
                f"--drawing={work / 'unused_drawing.binpb'}",
                f"--drawn-circuit={work / 'unused_drawn.binpb'}",
                f"--circuit={work / 'unused_circuit.binpb'}",
            ],
            "draw --lowered on testdata/capacitor_over.txtpb",
        )
        pb = draw_placed_pb2.Placed.FromString(lowered_path.read_bytes())
        declarations = prep.declared.read_bytes()
    owned = [
        Rect.of(pb.rows.rows.shapes[owner.shape].rect)
        for owner in pb.rows.rows.owners
        if owner.row in ("rz", "cc")
    ]
    return _PlacedCase(block, GF, pb, declarations), owned


def _gap(a: Rect, b: Rect) -> int:
    """How far apart `a` and `b` stand, along the axis that separates them
    most; 0 or less where they touch or overlap."""
    return max(b.x0 - a.x1, a.x0 - b.x1, b.y0 - a.y1, a.y0 - b.y1)


def _rects(cell: Cell, layer: str) -> list[Rect]:
    return sorted(s.rect for s in cell.shapes if s.layer == layer)


def _bottom_plates(shapes: list[Shape] | tuple[Shape, ...] | Shapes) -> list[Rect]:
    """The bottom plate of each MIM capacitor among `shapes`, by gf180mcuD's
    capacitor layouts: each shape of a layout's bottom plate layer, of a
    net, that encloses a top plate, once, in the order of the shapes."""
    found, _ = passive_shapes.plates(shapes, GF.descriptor.layout)
    under = {
        k
        for plate in found
        for k in plate.bottoms
        if shapes[k].rect.contains(shapes[plate.top].rect)
    }
    return [shapes[k].rect for k in sorted(under)]


def _bottoms(cell: Cell) -> list[Rect]:
    return _bottom_plates(cell.shapes)


def _stated_areas(instance: Instance) -> list[Rect]:
    """The areas that the block placed as `instance` states fill-sensitive,
    where they are in the cell that places it: the shapes of gf180mcuD's
    stated fill exclusion, PMNDMY, at whatever depth."""
    return [
        instance.transform.rect(shape.rect)
        for _, shape in instance.cell.flat()
        if shape.layer == PMNDMY
    ]


@schematic_script(parameters=units_pb2.Length)
def capacitor(p: units_pb2.Length, pdk: Pdk) -> str:
    """A MIM capacitor `p` wide and long."""
    del pdk
    side = units.length_nm(p)
    return f"""
        ports([inout("top"), inout("bottom")])
        capacitor("C", "mim", a = net("top"), b = net("bottom"), w = {side}, l = {side})
    """


def _capacitor(block: Block, margin: int | None) -> _Finished:
    """The capacitor C of `block`, a capacitor row placed from a procedural
    layout of the row alone, with its terminals' pins; with a `margin`,
    strips of its terminal b's plate from its corner `margin` nm left of and
    below the capacitor, so that the cell's edges stand that far from its
    drawing there, and it stated fill-sensitive. Finished."""
    case, areas = _place_script(
        block, GF, {"c": 'capacitors("c", "C", contacts = "right")'}
    )
    if margin is not None:
        plate = next(p.shape for p in case.placed.rows.rows.pins if p.name == "c.C.b")
        box, rect, net = areas["c"], Rect.of(plate.rect), plate.net
        x, y = rect.x0 + 300, rect.y0 + 300
        case.add_shape(plate.layer, Rect(box.x0 - margin, rect.y0, x, y), net)
        case.add_shape(plate.layer, Rect(rect.x0, box.y0 - margin, x, y), net)
        case.exclude_fill("C", why=WHY)
    return case.finish()


@functools.cache
def capacitor_cell(margin: int | None = 4000) -> _Finished:
    """`capacitor`'s cell, 6 um square: by default stated, 4 um inside its
    cell's left and bottom edges, the ring of GF's diffusion fill, the
    least of its rings; 5000 wider than the ring; None stating nothing."""
    return _capacitor(capacitor(units.um(6), GF), margin)


@schematic_script(parameters=units_pb2.Length)
def plain_capacitor(p: units_pb2.Length, pdk: Pdk) -> str:
    """A MIM capacitor `p` wide and long, a module of its own."""
    del pdk
    side = units.length_nm(p)
    return f"""
        ports([inout("top"), inout("bottom")])
        capacitor("C", "mim", a = net("top"), b = net("bottom"), w = {side}, l = {side})
    """


@functools.cache
def plain_capacitor_cell() -> _Finished:
    """`plain_capacitor`'s cell, 6 um square, stating nothing: its own NDMY
    over its bottom plate."""
    return _capacitor(plain_capacitor(units.um(6), GF), None)


# `capacitor` placed twice, as X1 and X2, and `plain_capacitor` as X3.
beside = schematic_script(
    "beside",
    """
    ports([
        inout("top"),
        inout("bottom"),
        inout("top2"),
        inout("bottom2"),
        inout("top3"),
        inout("bottom3"),
    ])
    instance("X1", child("cap"), top = net("top"), bottom = net("bottom"))
    instance("X2", child("cap"), top = net("top2"), bottom = net("bottom2"))
    instance("X3", child("plain"), top = net("top3"), bottom = net("bottom3"))
    """,
    parameters=units_pb2.Length,
    children={"cap": capacitor, "plain": plain_capacitor},
    module=__name__,
)

# `capacitor` placed twice, as X1 and X2, and a MIM capacitor C of its own,
# 6 um square.
mixed = schematic_script(
    "mixed",
    """
    ports([
        inout("top"),
        inout("bottom"),
        inout("top2"),
        inout("bottom2"),
        inout("ca"),
        inout("cb"),
    ])
    instance("X1", child("cap"), top = net("top"), bottom = net("bottom"))
    instance("X2", child("cap"), top = net("top2"), bottom = net("bottom2"))
    capacitor("C", "mim", a = net("ca"), b = net("cb"), w = 6000, l = 6000)
    """,
    parameters=units_pb2.Length,
    children={"cap": capacitor},
    module=__name__,
)

# `capacitor` placed twice, as X1 and X2.
placed = schematic_script(
    "placed",
    """
    ports([inout("top"), inout("bottom"), inout("top2"), inout("bottom2")])
    instance("X1", child("cap"), top = net("top"), bottom = net("bottom"))
    instance("X2", child("cap"), top = net("top2"), bottom = net("bottom2"))
    """,
    parameters=units_pb2.Length,
    children={"cap": capacitor},
    module=__name__,
)


def _placed(
    rotation: int = 0,
    mirror: bool = False,
    *,
    margin: int | None = 4000,
    rise: int = 0,
) -> _PlacedCase:
    """`placed`'s X1, turned by `rotation` and mirrored if `mirror`, and
    X2, as turned, 1 um right of it and `rise` nm higher, each
    `capacitor_cell(margin)` placed, their pins their parent's, and stated
    together."""
    block = placed(units.um(6), GF)
    child = capacitor_cell(margin)
    pb = draw_placed_pb2.Placed()
    t1 = Transform(7000, 3000, rotation, mirror)
    b1 = _place_child(pb, "X1", child, t1, "")
    b2_origin = Transform(0, 0, rotation, mirror).rect(child.cell.bbox)
    t2 = Transform(
        b1.x1 + 1000 - b2_origin.x0, b1.y0 + rise - b2_origin.y0, rotation, mirror
    )
    _place_child(pb, "X2", child, t2, "2")
    case = _PlacedCase(block, GF, pb, children=(child,))
    case.exclude_fill("X1", "X2", why=WHY)
    return case


class DrawnTest(unittest.TestCase):
    """The exclusions as `finish_placed` draws them on gf180mcuD and sky130A."""

    def test_a_stated_area_gets_both_layers(self) -> None:
        """A stated capacitor's area, its drawing's bounding box, gets the
        diffusion fill's exclusion and the poly and metal fill's; the
        unstated one only the first, over its bottom plate."""
        case, (c1, c2, _) = _drawn(GF)
        case.exclude_fill("C1", why=WHY)
        cell = case.finish().cell
        self.assertEqual(_rects(cell, PMNDMY), [c1])
        self.assertEqual(_rects(cell, NDMY), sorted([c1, *_bottoms(cell)]))
        (unstated,) = [b for b in _bottoms(cell) if not c1.contains(b)]
        self.assertTrue(c2.contains(unstated))

    def test_unstated_areas_get_nothing(self) -> None:
        """Without a statement, only the bottom plates are covered, and
        resistors are not."""
        case, _ = _drawn(GF)
        cell = case.finish().cell
        self.assertEqual(_rects(cell, PMNDMY), [])
        self.assertEqual(_rects(cell, NDMY), sorted(_bottoms(cell)))
        self.assertEqual(len(_bottoms(cell)), 2)

    def test_stated_resistors(self) -> None:
        """Resistors that one call draws are stated together, their
        drawing's bounding box one area."""
        case, (_, _, row) = _drawn(GF)
        case.exclude_fill("R1", "R2", why=WHY)
        cell = case.finish().cell
        self.assertEqual(_rects(cell, PMNDMY), [row])
        self.assertIn(row, _rects(cell, NDMY))

    def test_one_area_a_statement(self) -> None:
        """Members stated together are one area, their bounding box, over
        the gap between them, though it is wider than the space that
        keeps exclusions apart where they don't merge (DE.4, 20 um)."""
        case, (c1, c2, _) = _drawn(GF)
        self.assertGreater(_gap(c1, c2), 20000)
        case.exclude_fill("C1", "C2", why=WHY)
        cell = case.finish().cell
        self.assertEqual(_rects(cell, PMNDMY), [Rect.bounding([c1, c2])])

    def test_passive_rows(self) -> None:
        """A device of a passive row is stated by its row's shapes, among
        native rows routed from `testdata/capacitor_over.txtpb`. The MIM
        capacitor's row stands the resistor's clearance, 0.42 um, over the
        resistor's, whose areas' fill exclusions DE.4 holds 20 um apart or
        merged, so the statement names both, and its area is both rows'
        shapes; the resistor's alone would stand its exclusion 0.835 um from
        the capacitor's bottom plate's, which `finish` refuses."""
        base, owned = _lowered_capacitor_over()
        rz_only = base.clone()
        rz_only.exclude_fill("RZ", why=WHY)
        with self.assertRaisesRegex(
            LayoutError, rf"{NDMY} .* face each other 0.835 um apart"
        ):
            rz_only.finish()
        both = base.clone()
        both.exclude_fill("RZ", "CC", why=WHY)
        cell = both.finish().cell
        self.assertEqual(_rects(cell, PMNDMY), [Rect.bounding(owned)])
        self.assertEqual(
            _rects(cell, NDMY), sorted([Rect.bounding(owned), *_bottoms(cell)])
        )

    def test_capacitor_units_bottom_plates(self) -> None:
        """Every unit's bottom plate is covered, as a capacitor's."""
        (device,) = [d for d in _parts(GF).module.netlist.devices if d.name == "C1"]
        unit = passives.capacitor_unit(Tech(GF), "C1", device.pdk_capacitor)
        (shape,) = [s for s in unit.shapes if s.layer == NDMY]
        (bottom,) = [t.shape for t in unit.terminals if t.name == "b"]
        self.assertEqual(shape.rect, bottom.rect)

    def test_turned_and_mirrored(self) -> None:
        """A capacitor turned keeps its bottom plate covered (mirrored too,
        which no row states, in finish/fill_exclusion_tests.rs); blocks
        placed turned and mirrored, stated together, get the exclusions over
        the bounding box of the areas that they state, and their own over
        their bottom plates where they land."""
        for rotation in (0, 90, 180, 270):
            with self.subTest(rotation=rotation):
                case, _ = _drawn(GF, rotation=rotation)
                cell = case.finish().cell
                self.assertEqual(_rects(cell, NDMY), sorted(_bottoms(cell)))
            for mirror in (False, True):
                with self.subTest(rotation=rotation, mirror=mirror):
                    parent = _placed(rotation, mirror)
                    cell = parent.finish().cell
                    x1, x2 = cell.instances
                    areas = [a for x in (x1, x2) for a in _stated_areas(x)]
                    self.assertEqual(len(areas), 2)
                    self.assertEqual(_rects(cell, NDMY), [Rect.bounding(areas)])
                    self.assertEqual(_rects(cell, PMNDMY), [Rect.bounding(areas)])
                    flat = [s for _, s in cell.flat()]
                    plates = _bottom_plates(flat)
                    own = [s.rect for s in flat if s.layer == NDMY]
                    self.assertEqual(len(plates), 2)
                    for plate in plates:
                        self.assertIn(plate, own)

    def test_a_marker_beyond_the_areas_fails(self) -> None:
        """Either exclusion drawn beyond the bottom plates and the stated
        areas fails `finish`: a marker of C1's size 30 um left of it, in
        clear space, more than 20 um from every shape of the cell."""
        for layer in (NDMY, PMNDMY):
            with self.subTest(layer=layer):
                case, (c1, _, _) = _drawn(GF)
                case.exclude_fill("C1", why=WHY)
                marker = c1.moved(-(c1.x1 - c1.x0) - 30000, 0)
                for shape in case.placed.cell.shapes:
                    self.assertGreater(_gap(marker, Rect.of(shape.rect)), 20000)
                case.add_shape(layer, marker, "")
                with self.assertRaisesRegex(LayoutError, f"{layer} at .* reaches"):
                    case.finish()

    def test_sky130a_waffle_drops(self) -> None:
        """On a PDK whose exclusions cover the stated areas alone, as
        SKY130's waffle drops, each covers a statement's area, and nothing
        covers a capacitor that no statement names."""
        sky = pdk_testing.load("sky130A")
        rules = sky.descriptor.layout
        self.assertEqual(rules.fill_exclusion, "")
        self.assertEqual(len(rules.stated_fill_exclusions), 7)
        case, (c1, _, _) = _drawn(sky)
        case.exclude_fill("C1", why=WHY)
        cell = case.finish().cell
        for layer in rules.stated_fill_exclusions:
            with self.subTest(layer=layer):
                self.assertEqual(_rects(cell, layer), [c1])
        case, _ = _drawn(sky)
        cell = case.finish().cell
        drawn = {s.layer for s in cell.shapes}
        self.assertEqual(drawn & set(rules.stated_fill_exclusions), set())


class BridgeTest(unittest.TestCase):
    """A statement's box over its blocks' areas, held to the fill
    exclusion's space from another block's, as `finish` draws and checks it.
    Sol's case of the checks alone is the crate's
    (`a_statement_draws_over_each_cluster_of_its_areas_and_its_box_keeps_the_space`)."""

    def test_finish_refuses_a_statements_box_near_another_blocks_exclusion(
        self,
    ) -> None:
        # X1 and X2 stated together, 1 um apart, under the box over their
        # areas; X3, in no statement, its own NDMY over its bottom plate, 5
        # um above the box: refused, naming the statement and X3's NDMY;
        # 25 um above it, finished.
        def placed_with(rise: int) -> _PlacedCase:
            block = beside(units.um(6), GF)
            stated = capacitor_cell()
            plain = plain_capacitor_cell()
            pb = draw_placed_pb2.Placed()
            b1 = _place_child(pb, "X1", stated, Transform(7000, 3000), "")
            b2_origin = stated.cell.bbox
            _place_child(
                pb,
                "X2",
                stated,
                Transform(b1.x1 + 1000 - b2_origin.x0, b1.y0 - b2_origin.y0),
                "2",
            )
            b3_origin = plain.cell.bbox
            _place_child(
                pb,
                "X3",
                plain,
                Transform(b1.x0 - b3_origin.x0, b1.y1 + rise - b3_origin.y0),
                "3",
            )
            case = _PlacedCase(block, GF, pb, children=(stated, plain))
            case.exclude_fill("X1", "X2", why=WHY)
            return case

        placed_with(25000).finish()
        with self.assertRaises(LayoutError) as refused:
            placed_with(5000).finish()
        said = str(refused.exception)
        self.assertIn(f'the {NDMY} that exclude_fill("X1", "X2"', said)
        self.assertRegex(said, rf"{NDMY} at .* of X3")
        self.assertIn("face each other 5 um apart", said)


class CrowdedTest(unittest.TestCase):
    """The fill exclusion's space on every shape of it that a cell and its
    blocks draw, merged, as the deck reads it (`crowded`)."""

    def _mixed(
        self,
        *,
        members: tuple[str, ...],
        apart: int,
        blocks_apart: int = 1000,
    ) -> tuple[_PlacedCase, Rect, Rect, Rect]:
        """`mixed`: C a capacitor row of the cell's own, placed from a
        procedural layout of the row alone, and X1 and X2 `blocks_apart` nm
        apart (by bbox), X1's area `apart` nm right of C, level with it, each
        pinned, `members` stated; returns the case and the boxes of C, X1's
        stated area and X2's stated area."""
        block = mixed(units.um(6), GF)
        case, areas = _place_script(
            block, GF, {"c": 'capacitors("c", "C", contacts = "right")'}
        )
        c = areas["c"]
        child = capacitor_cell()
        (area,) = _stated_areas(Cell("tmp").place("X1", child.cell))
        t1 = Transform(c.x1 + apart - area.x0, c.y0 - area.y0)
        b1 = _place_child(case.placed, "X1", child, t1, "")
        b2_origin = child.cell.bbox
        t2 = Transform(b1.x1 + blocks_apart - b2_origin.x0, b1.y0 - b2_origin.y0)
        _place_child(case.placed, "X2", child, t2, "2")
        case.children = (child,)
        case.exclude_fill(*members, why=WHY)
        return case, c, t1.rect(area), t2.rect(area)

    def test_a_statements_box_near_the_cells_own_exclusion(self) -> None:
        # The box over X1's and X2's areas, and C's own NDMY over its bottom
        # plate, of the cell's own, 5 um left of it: refused, naming both.
        case, _, _, _ = self._mixed(members=("X1", "X2"), apart=5000)
        with self.assertRaises(LayoutError) as refused:
            case.finish()
        said = str(refused.exception)
        self.assertIn(f'the {NDMY} that exclude_fill("X1", "X2"', said)
        self.assertIn("of the cell's own", said)

    def test_a_statement_of_blocks_and_a_device_joins_them(self) -> None:
        # X1, X2 and C stated together: one box over their areas and C,
        # which covers the 5 um between X1's and X2's areas and C's bottom
        # plate's NDMY, so the merged exclusion has no gap: finished.
        case, _, _, _ = self._mixed(members=("X1", "X2", "C"), apart=5000)
        case.finish()

    def test_a_mixed_statement_draws_one_box_over_distant_blocks_and_device(
        self,
    ) -> None:
        # X1 and X2 more than 20 um apart, and C 25 um left of X1: a
        # blocks-only statement clusters by distance and draws no box at all,
        # whereas a mixed statement naming X1, X2 and C draws one bounding
        # box over both blocks' stated areas and C's row.
        blocks_only, _, _, _ = self._mixed(
            members=("X1", "X2"), apart=25000, blocks_apart=25000
        )
        self.assertEqual(_rects(blocks_only.finish().cell, PMNDMY), [])

        mixed_case, c_box, x1_area, x2_area = self._mixed(
            members=("X1", "X2", "C"), apart=25000, blocks_apart=25000
        )
        expected = Rect.bounding([c_box, x1_area, x2_area])
        finished = mixed_case.finish().cell
        self.assertEqual(_rects(finished, PMNDMY), [expected])
        self.assertIn(expected, _rects(finished, NDMY))


class StatementTest(unittest.TestCase):
    """What `exclude_fill` refuses, held in exact words through
    `draw_lowering::applied::said` inside `finish_placed`."""

    def test_refused(self) -> None:
        base, _ = _drawn(GF, transistor=True)
        name = base.block.module.name
        cases: tuple[tuple[tuple[str, ...], str, str], ...] = (
            (
                (),
                WHY,
                f"{name}: exclude_fill(, why={WHY!r}): name the devices or blocks "
                "whose area keeps the fill out",
            ),
            (
                ("C1", "C1"),
                WHY,
                f'{name}: exclude_fill("C1", "C1", why={WHY!r}): names C1 twice',
            ),
            (
                ("C1",),
                " ",
                f"{name}: exclude_fill(\"C1\", why=' '): say why the area keeps the "
                "fill out (why=...), as fill is kept out only where it is needed",
            ),
            (
                ("C9",),
                WHY,
                f'{name}: exclude_fill("C9", why={WHY!r}): C9 is not a resistor, '
                f"capacitor or block of {name}",
            ),
            (
                ("M1",),
                WHY,
                f'{name}: exclude_fill("M1", why={WHY!r}): M1 is not a resistor, '
                f"capacitor or block of {name}",
            ),
        )
        for members, why, expected in cases:
            with self.subTest(members=members):
                case = base.clone()
                case.exclude_fill(*members, why=why)
                with self.assertRaises(LayoutError) as refused:
                    case.finish()
                self.assertEqual(str(refused.exception), expected)
        twice = base.clone()
        twice.exclude_fill("C1", why=WHY)
        twice.exclude_fill("C2", "C1", why=WHY)
        with self.assertRaises(LayoutError) as refused:
            twice.finish()
        self.assertEqual(
            str(refused.exception),
            f'{name}: exclude_fill("C2", "C1", why={WHY!r}): C1 is in '
            f'exclude_fill("C1", why={WHY!r})\'s area already',
        )

    def test_blocks_merge_only_where_their_fill_isnt(self) -> None:
        """Blocks stated together merge their areas over the gap between
        them and the strips between those and their edges, as wide as
        their fill's least ring and no wider; an area that reaches a
        block's corner beyond its strips, or a strip wider than the ring,
        and a block that states no area of its own, fail."""
        _placed().finish()
        with self.assertRaisesRegex(
            LayoutError, "reaches into X2 .* where its own fill"
        ):
            _placed(rise=3000).finish()
        with self.assertRaisesRegex(
            LayoutError, "reaches into X2 .* where its own fill"
        ):
            _placed(margin=5000).finish()
        with self.assertRaisesRegex(LayoutError, "X1 states no area of its own"):
            _placed(margin=None).finish()

    def test_a_block_drawn_elsewhere_states_no_area(self) -> None:
        """A block drawn elsewhere, an external GDS, whose shapes Ledare
        doesn't read, states no area, so no statement draws a box over it:
        X3, `plain_capacitor`'s cell as its pins alone, stated with X1,
        fails. Its own fill exclusion is the block's DRC's to hold at
        sign-off, which reads the written GDS (layout_library.md, "A block
        states where the foundry's fill is kept out, ...")."""
        block = beside(units.um(6), GF)
        stated = capacitor_cell()
        drawn = plain_capacitor_cell().cell
        external_cell = Cell.from_gds(drawn.name, b"GDS", drawn.pins)
        external = _Finished(
            external_cell,
            external_cell.library(GF.name).SerializeToString(deterministic=True),
        )
        pb = draw_placed_pb2.Placed()
        b1 = _place_child(pb, "X1", stated, Transform(7000, 3000), "")
        b2_origin = stated.cell.bbox
        b2 = _place_child(
            pb,
            "X2",
            stated,
            Transform(b1.x1 + 1000 - b2_origin.x0, b1.y0 - b2_origin.y0),
            "2",
        )
        b3_origin = external.cell.bbox
        _place_child(
            pb,
            "X3",
            external,
            Transform(b2.x1 + 1000 - b3_origin.x0, b1.y0 - b3_origin.y0),
            "3",
        )
        case = _PlacedCase(block, GF, pb, children=(stated, external))
        case.exclude_fill("X1", "X3", why=WHY)
        with self.assertRaisesRegex(LayoutError, "X3 states no area of its own"):
            case.finish()

    def test_a_drawing_is_stated_whole(self) -> None:
        """A resistor drawn with another names it too."""
        case, _ = _drawn(GF)
        case.exclude_fill("R1", why=WHY)
        with self.assertRaisesRegex(LayoutError, "R1 is drawn with R2"):
            case.finish()


def _with_limit(
    pdk: Pdk,
    area_nm2: int | None,
    *,
    rule: str = "DE.3",
    space_nm: int | None = None,
) -> Pdk:
    """Copy of `pdk` with `fill_exclusion_limit` set to (`rule`, `area_nm2`)
    (or cleared when `area_nm2` is None) and optionally its fill exclusion
    layer's `min_space_nm` overridden for small-fixture geometry tests."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    if area_nm2 is None:
        descriptor.layout.ClearField("fill_exclusion_limit")
    else:
        descriptor.layout.fill_exclusion_limit.rule = rule
        descriptor.layout.fill_exclusion_limit.area_nm2 = area_nm2
    if space_nm is not None:
        for layer in descriptor.layout.layers:
            if layer.name == descriptor.layout.fill_exclusion:
                layer.min_space_nm = space_nm
    return replace(pdk, descriptor=descriptor)


@schematic_script(parameters=units_pb2.Length)
def rect_capacitor(p: units_pb2.Length, pdk: Pdk) -> str:
    """A MIM capacitor 6 um wide and `p` long."""
    del pdk
    length = units.length_nm(p)
    return f"""
        ports([inout("top"), inout("bottom")])
        capacitor("C", "mim", a = net("top"), b = net("bottom"), w = 6000, l = {length})
    """


wrapped_capacitor = schematic_script(
    "wrapped_capacitor",
    """
    ports([inout("top"), inout("bottom")])
    instance("inner", child("cap"), top = net("top"), bottom = net("bottom"))
    """,
    parameters=units_pb2.Length,
    children={"cap": capacitor},
    module=__name__,
)

# `capacitor` as X1 beside `wrapped_capacitor` as X2 (which places `cap` as `inner`).
nested_placed = schematic_script(
    "nested_placed",
    """
    ports([inout("top"), inout("bottom"), inout("top2"), inout("bottom2")])
    instance("X1", child("cap"), top = net("top"), bottom = net("bottom"))
    instance("X2", child("wrap"), top = net("top2"), bottom = net("bottom2"))
    """,
    parameters=units_pb2.Length,
    children={"cap": capacitor, "wrap": wrapped_capacitor},
    module=__name__,
)


def _ndmy_child(name: str, rects: list[Rect]) -> tuple[Block, _Finished]:
    """A minimal finished block whose cell holds a pin on m1 inside its
    first rectangle and the given NDMY rectangles."""
    block = Netlist().build(name, [inout("p", no_connect=True)])
    first = rects[0]
    pin_rect = Rect(first.x0, first.y0, first.x0 + 1000, first.y0 + 1000)
    cell = Cell(block.name)
    cell.add("m1", pin_rect, "p")
    cell.pin("p", "m1", pin_rect)
    for rect in rects:
        cell.add(NDMY, rect, "")
    cell.freeze()
    return block, _Finished(
        cell, cell.library(GF.name).SerializeToString(deterministic=True)
    )


def _place_ndmy_children(
    pdk: Pdk, children: list[tuple[str, list[Rect]]]
) -> _PlacedCase:
    """A parent block placing synthetic NDMY child blocks at the origin."""
    netlist = Netlist()
    ports = []
    built: list[tuple[str, _Finished]] = []
    for k, (inst, rects) in enumerate(children):
        child_block, finished = _ndmy_child(f"ndmy_box_{k}", rects)
        port_name = f"p{k}"
        ports.append(inout(port_name))
        netlist.add(inst, child_block, p=port_name)
        built.append((inst, finished))
    parent = netlist.build("ndmy_parent", ports)
    pb = draw_placed_pb2.Placed()
    for k, (inst, finished) in enumerate(built):
        _place_child(pb, inst, finished, Transform(0, 0), f"_{k}")
        # Rename exported pin/shape to the parent port name.
        for shape in pb.cell.shapes:
            if shape.net == f"p_{k}":
                shape.net = f"p{k}"
        for pin in pb.cell.pins:
            if pin.net == f"p_{k}":
                pin.net = f"p{k}"
    return _PlacedCase(parent, pdk, pb, children=tuple(f for _, f in built))


class LimitTest(unittest.TestCase):
    """The PDK's largest merged fill exclusion (`LayoutRules.fill_exclusion_limit`,
    GF180MCU's DE.3) held by `finish` (`fill_exclusion::oversized`)."""

    def test_pdk_descriptors_state_the_limit(self) -> None:
        self.assertTrue(GF.descriptor.layout.HasField("fill_exclusion_limit"))
        limit = GF.descriptor.layout.fill_exclusion_limit
        self.assertEqual(limit.rule, "DE.3")
        self.assertEqual(limit.area_nm2, 15_000_000_000)

        sky = pdk_testing.load("sky130A")
        self.assertFalse(sky.descriptor.layout.HasField("fill_exclusion_limit"))

    def test_exact_limit_passes_and_one_grid_step_more_is_refused(self) -> None:
        """A piece of exactly the limit passes and one 5 nm grid step more
        is refused, both for an unstated MIM bottom plate and for a stated
        exclusion."""
        exact_block = rect_capacitor(units.nm(6000), GF)
        exact_case, areas = _place_script(
            exact_block, GF, {"c": 'capacitors("c", "C", contacts = "right")'}
        )
        (plate_ndmy,) = [
            Rect.of(s.rect) for s in exact_case.placed.cell.shapes if s.layer == NDMY
        ]
        plate_area = (plate_ndmy.x1 - plate_ndmy.x0) * (plate_ndmy.y1 - plate_ndmy.y0)

        # Unstated capacitor: exactly at the limit passes.
        ok = exact_case.clone()
        ok.pdk = _with_limit(GF, plate_area)
        ok.finish()

        # One 5 nm grid step longer: refused, naming the rule and the cell's own.
        over_block = rect_capacitor(units.nm(6005), GF)
        over_case, _ = _place_script(
            over_block, GF, {"c": 'capacitors("c", "C", contacts = "right")'}
        )
        over_case.pdk = _with_limit(GF, plate_area)
        with self.assertRaises(LayoutError) as refused:
            over_case.finish()
        said = str(refused.exception)
        self.assertIn("DE.3", said)
        self.assertIn("the cell's own", said)

        # Stated capacitor: exactly at the stated box's area passes; 5 nm taller refuses
        # naming the statement.
        box = areas["c"]
        box_area = (box.x1 - box.x0) * (box.y1 - box.y0)
        stated_ok = exact_case.clone()
        stated_ok.pdk = _with_limit(GF, box_area)
        stated_ok.exclude_fill("C", why=WHY)
        stated_ok.finish()

        stated_over = over_case.clone()
        stated_over.pdk = _with_limit(GF, box_area)
        stated_over.exclude_fill("C", why=WHY)
        with self.assertRaises(LayoutError) as refused:
            stated_over.finish()
        said = str(refused.exception)
        self.assertIn("DE.3", said)
        self.assertIn('exclude_fill("C"', said)
        self.assertNotIn("the cell's own", said)

        # Without a limit on the descriptor, the same exclusion passes.
        no_limit = stated_over.clone()
        no_limit.pdk = _with_limit(GF, None)
        no_limit.finish()

    def test_edge_sharing_overlap_corner_and_hole(self) -> None:
        """Two shapes sharing an edge are one piece; two overlapping count
        their union once; two meeting at a corner alone are one piece (as
        GF180MCU's pinned DE.3 deck holds them); and a piece with a hole
        counts no hole."""
        # 1. Edge-sharing: two 10 x 10 um shapes touching along x = 10 um -> 200 um^2.
        edge_rects = [
            ("X1", [Rect(0, 0, 10_000, 10_000)]),
            ("X2", [Rect(10_000, 0, 20_000, 10_000)]),
        ]
        _place_ndmy_children(_with_limit(GF, 200_000_000), edge_rects).finish()
        with self.assertRaises(LayoutError) as refused:
            _place_ndmy_children(_with_limit(GF, 150_000_000), edge_rects).finish()
        said = str(refused.exception)
        self.assertIn("200 um^2", said)
        self.assertIn("DE.3", said)
        self.assertIn("X1 and X2", said)

        # 2. Overlapping: two 10 x 10 um shapes overlapping by 5 um -> union 150 um^2
        # (not 200 um^2); 5 nm wider -> 150.05 um^2 refused.
        overlap_ok = [
            ("X1", [Rect(0, 0, 10_000, 10_000), Rect(5_000, 0, 15_000, 10_000)])
        ]
        _place_ndmy_children(_with_limit(GF, 150_000_000), overlap_ok).finish()
        overlap_over = [
            ("X1", [Rect(0, 0, 10_000, 10_000), Rect(5_005, 0, 15_005, 10_000)])
        ]
        with self.assertRaises(LayoutError) as refused:
            _place_ndmy_children(_with_limit(GF, 150_000_000), overlap_over).finish()
        said = str(refused.exception)
        self.assertIn("150.05 um^2", said)
        self.assertIn("X1", said)

        # 3. Corner-touching: two 10 x 10 um shapes meeting only at (10, 10) um ->
        # one 200 um^2 piece (matching GF180MCU's pinned DE.3); 5 nm apart -> two
        # 100 um^2 pieces, passing at 150 um^2. Space is 0 to isolate DE.3 from DE.4.
        corner = [
            ("X1", [Rect(0, 0, 10_000, 10_000)]),
            ("X2", [Rect(10_000, 10_000, 20_000, 20_000)]),
        ]
        _place_ndmy_children(_with_limit(GF, 200_000_000, space_nm=0), corner).finish()
        with self.assertRaises(LayoutError) as refused:
            _place_ndmy_children(
                _with_limit(GF, 150_000_000, space_nm=0), corner
            ).finish()
        said = str(refused.exception)
        self.assertIn("200 um^2", said)
        self.assertIn("X1 and X2", said)
        corner_apart = [
            ("X1", [Rect(0, 0, 10_000, 10_000)]),
            ("X2", [Rect(10_005, 10_000, 20_005, 20_000)]),
        ]
        _place_ndmy_children(
            _with_limit(GF, 150_000_000, space_nm=0), corner_apart
        ).finish()

        # 4. Piece with a hole: 10 x 10 um outer (100 um^2) with a 4 x 4 um hole
        # (16 um^2) -> net area 84 um^2; passes at 84 um^2 even though its bounding
        # box is 100 um^2, and refuses one 5 nm step wider (84.05 um^2).
        hole = [
            (
                "X1",
                [
                    Rect(0, 0, 10_000, 3_000),
                    Rect(0, 7_000, 10_000, 10_000),
                    Rect(0, 3_000, 3_000, 7_000),
                    Rect(7_000, 3_000, 10_000, 7_000),
                ],
            )
        ]
        _place_ndmy_children(_with_limit(GF, 84_000_000, space_nm=2000), hole).finish()
        hole_over = [
            (
                "X1",
                [
                    Rect(0, 0, 10_005, 3_000),
                    Rect(0, 7_000, 10_005, 10_000),
                    Rect(0, 3_000, 3_000, 7_000),
                    Rect(7_000, 3_000, 10_005, 7_000),
                ],
            )
        ]
        with self.assertRaises(LayoutError) as refused:
            _place_ndmy_children(
                _with_limit(GF, 84_000_000, space_nm=2000), hole_over
            ).finish()
        said = str(refused.exception)
        self.assertIn("84.05 um^2", said)
        self.assertIn("DE.3", said)
        self.assertIn("X1", said)

    def test_a_statements_box_bridging_nested_placed_cells_names_statement_and_paths(
        self,
    ) -> None:
        """A statement's box bridging two placed cells, one nested inside
        another, is one piece with them, and the refusal names the statement
        and both cells' paths."""
        leaf = capacitor_cell()
        # Wrapper placing `leaf` as `inner`.
        wrap_block = wrapped_capacitor(units.um(6), GF)
        wrap_pb = draw_placed_pb2.Placed()
        _place_child(wrap_pb, "inner", leaf, Transform(0, 0), "")
        wrapper = _PlacedCase(wrap_block, GF, wrap_pb, children=(leaf,)).finish()

        # Top placing `leaf` as X1 and `wrapper` as X2 (holding `X2/inner`),
        # 1 um apart, bridged by `exclude_fill("X1", "X2", why=WHY)`.
        top_block = nested_placed(units.um(6), GF)
        pb = draw_placed_pb2.Placed()
        b1 = _place_child(pb, "X1", leaf, Transform(7000, 3000), "")
        b2_origin = wrapper.cell.bbox
        _place_child(
            pb,
            "X2",
            wrapper,
            Transform(b1.x1 + 1000 - b2_origin.x0, b1.y0 - b2_origin.y0),
            "2",
        )
        base = _PlacedCase(top_block, GF, pb, children=(leaf, wrapper))
        base.exclude_fill("X1", "X2", why=WHY)

        # Measure the exact bridged box area under GF's normal limit.
        finished = base.clone().finish().cell
        (bridge,) = _rects(finished, NDMY)
        bridge_area = (bridge.x1 - bridge.x0) * (bridge.y1 - bridge.y0)

        # Exactly the bridged area passes.
        ok = base.clone()
        ok.pdk = _with_limit(GF, bridge_area)
        ok.finish()

        # Without the bridge (placed 25 um apart so no bridge box is drawn),
        # each cell alone is well under `bridge_area - 1` and passes.
        far_pb = draw_placed_pb2.Placed()
        far_b1 = _place_child(far_pb, "X1", leaf, Transform(7000, 3000), "")
        _place_child(
            far_pb,
            "X2",
            wrapper,
            Transform(far_b1.x1 + 25_000 - b2_origin.x0, far_b1.y0 - b2_origin.y0),
            "2",
        )
        far = _PlacedCase(
            top_block,
            _with_limit(GF, bridge_area - 1),
            far_pb,
            children=(leaf, wrapper),
        )
        far.exclude_fill("X1", "X2", why=WHY)
        far.finish()

        # One nm^2 under the bridged area is refused, naming the statement, X1 and X2/inner.
        over = base.clone()
        over.pdk = _with_limit(GF, bridge_area - 1)
        with self.assertRaises(LayoutError) as refused:
            over.finish()
        said = str(refused.exception)
        self.assertIn("DE.3", said)
        self.assertIn(
            f'holds shapes of exclude_fill("X1", "X2", why={WHY!r}), X1 and X2/inner',
            said,
        )

    def test_an_external_cell_has_no_shapes_to_count(self) -> None:
        """A cell drawn elsewhere (external GDS) has no shapes for `finish`
        to read, so its exclusion isn't counted against the limit."""
        real = capacitor_cell(margin=None)
        drawn = real.cell
        (plate_ndmy,) = [s.rect for s in drawn.shapes if s.layer == NDMY]
        plate_area = (plate_ndmy.x1 - plate_ndmy.x0) * (plate_ndmy.y1 - plate_ndmy.y0)

        external_cell = Cell.from_gds(drawn.name, real.gds_bytes, drawn.pins)
        external = _Finished(
            external_cell,
            external_cell.library(GF.name).SerializeToString(deterministic=True),
        )
        block = wrapped_capacitor(units.um(6), GF)
        tight = _with_limit(GF, plate_area - 1)

        # Placing the real cell is refused at plate_area - 1.
        real_pb = draw_placed_pb2.Placed()
        _place_child(real_pb, "inner", real, Transform(0, 0), "")
        with self.assertRaisesRegex(LayoutError, r"DE\.3.*inner"):
            _PlacedCase(block, tight, real_pb, children=(real,)).finish()

        # Placing the same cell as an external GDS has no shapes to count, so passes.
        ext_pb = draw_placed_pb2.Placed()
        _place_child(ext_pb, "inner", external, Transform(0, 0), "")
        _PlacedCase(block, tight, ext_pb, children=(external,)).finish()


if __name__ == "__main__":
    unittest.main()
