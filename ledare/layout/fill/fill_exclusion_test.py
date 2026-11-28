"""Tests fill_exclusion.py, `exclude_fill` and `leave_open`: the PDK's fill
exclusions over every MIM capacitor's bottom plate and over the areas that a
block states, by its own fixtures, turned and mirrored too, and nothing else;
blocks' areas merged where their fill isn't; and a parent's shapes over a
block only where its own fill isn't, or on a layer that it leaves open.

The fixtures' passives are passive rows placed through `script_layout` +
`draw --placed`, `testdata/capacitor_over.txtpb` lowered onto its rows-only
diagram through `stick_declarations` -> `place_rows` -> `draw --lowered`, and
every fixture finished through `//ledare/layout/draw:finish_placed` (with child
blocks supplied via `--child-cells`). A capacitor mirrored about the x axis,
which no row states, is the crate's Rust tests' (finish/fill_exclusion_tests.rs),
on the shapes that `Layout`'s own `capacitor` drew before rows replaced it."""

from __future__ import annotations

import functools
import re
import subprocess
import tempfile
import unittest
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any, cast

from google.protobuf import text_format

from ledare import units, units_pb2
from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.cell import (
    Cell,
    CellError,
    OpenLayersStatement,
    Shape,
    from_library,
)
from ledare.layout.devices import passives
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.fill import fill_exclusion
from ledare.layout.fill.fill_exclusion import FillExclusion
from ledare.layout.geometry import Rect, Transform
from ledare.layout.routing import graph_pb2
from ledare.layout.stick.cases import capacitors
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist, ground, inout

GF = pdk_lib.load("gf180mcuD")
NDMY = GF.descriptor.layout.fill_exclusion
(PMNDMY,) = GF.descriptor.layout.stated_fill_exclusions
WHY = "its parasitics would change"

_CASES_DESCRIPTORS = "_main/ledare/layout/stick/cases/cases_descriptors.binpb"
_CAPACITOR_OVER_GRAPH = "_main/ledare/layout/fill/testdata/capacitor_over.txtpb"
_SCRIPT_LAYOUT = "_main/ledare/layout/procedural/script_layout"
_DRAW = "_main/ledare/layout/draw/draw"
_FINISH_PLACED = "_main/ledare/layout/draw/finish_placed"

# The capacitor's row above the resistor's, as a diagram of rows alone
# (formerly ledare/layout/capacitor_case.py's `_ROWS`), which
# `testdata/capacitor_over.txtpb` routes.
_CAPACITOR_OVER_ROWS = """layout(
    frames = [
        frame(
            columns = [left_end(cc, rz, body), right_end(cc, rz, body)],
            rows = [
                cc := capacitors("CC", contacts = "left"),
                rz := resistors("RZ", body := rail("vss"), turned = ["RZ"]),
            ],
        ),
    ],
)
"""


@dataclass(frozen=True)
class _Finished:
    """A finished cell and its deterministic Library bytes for `--child-cells`."""

    cell: Cell
    library_bytes: bytes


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

    def leave_open(self, *layers: str, why: str) -> None:
        self.placed.cell.open_layers.add(layers=list(layers), why=why)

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
        return _Finished(from_library(cell_pb2.Library.FromString(raw)), raw)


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
    block: Block, pdk: Pdk, *rows: str, gaps: str = ""
) -> tuple[_PlacedCase, dict[str, Rect]]:
    """Places passive `rows` with `gaps` for `block` on `pdk` through
    `script_layout` + `draw --placed`, pins every row contact and rail on
    `placed.cell`, and returns the unfinished `_PlacedCase` with each row's
    owned shapes' bounding box."""
    listed = "".join(f"        {row},\n" for row in rows)
    script = f"def layout():\n    place_rows([\n{listed}    ], gaps = [{gaps}])\n"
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
    pdk = pdk_lib.load(pdk_name)
    block = _parts(pdk, transistor=transistor)
    turned = f', turned = {{"C1": {rotation}}}' if rotation else ""
    case, areas = _place_script(
        block,
        pdk,
        'resistors("rs", "R1 R2")',
        f'capacitors("c1", "C1", contacts = "right"{turned})',
        'capacitors("c2", "C2", contacts = "right")',
        gaps='least_gap("rs", "c1", 30000), least_gap("c1", "c2", 22340)',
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


def _bottoms(cell: Cell) -> list[Rect]:
    return fill_exclusion.bottom_plates(cell.shapes, GF.descriptor.layout)


@schematic_script(parameters=units_pb2.Length)
def capacitor(p: units_pb2.Length, pdk: Pdk) -> str:
    """A MIM capacitor `p` wide and long."""
    del pdk
    side = units.length_nm(p)
    return f"""
        ports([inout("top"), inout("bottom")])
        capacitor("C", "mim", a = "top", b = "bottom", w = {side}, l = {side})
    """


def _capacitor(block: Block, margin: int | None) -> _Finished:
    """The capacitor C of `block`, a capacitor row placed from a procedural
    layout of the row alone, with its terminals' pins; with a `margin`,
    strips of its terminal b's plate from its corner `margin` nm left of and
    below the capacitor, so that the cell's edges stand that far from its
    drawing there, and it stated fill-sensitive. Finished."""
    case, areas = _place_script(block, GF, 'capacitors("c", "C", contacts = "right")')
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
        capacitor("C", "mim", a = "top", b = "bottom", w = {side}, l = {side})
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
    instance("X1", child("cap"), top = "top", bottom = "bottom")
    instance("X2", child("cap"), top = "top2", bottom = "bottom2")
    instance("X3", child("plain"), top = "top3", bottom = "bottom3")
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
    instance("X1", child("cap"), top = "top", bottom = "bottom")
    instance("X2", child("cap"), top = "top2", bottom = "bottom2")
    capacitor("C", "mim", a = "ca", b = "cb", w = 6000, l = 6000)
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
    instance("X1", child("cap"), top = "top", bottom = "bottom")
    instance("X2", child("cap"), top = "top2", bottom = "bottom2")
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
                    areas = [
                        a
                        for x in (x1, x2)
                        for a in fill_exclusion.stated_areas(x, GF.descriptor.layout)
                    ]
                    self.assertEqual(len(areas), 2)
                    self.assertEqual(_rects(cell, NDMY), [Rect.bounding(areas)])
                    self.assertEqual(_rects(cell, PMNDMY), [Rect.bounding(areas)])
                    flat = [s for _, s in cell.flat()]
                    plates = fill_exclusion.bottom_plates(flat, GF.descriptor.layout)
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
        sky = pdk_lib.load("sky130A")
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
    """Where a statement of blocks draws the fill exclusion over their
    stated areas (`bridges`), and the fill exclusion's space on what is
    drawn (`crowded`): Sol's case, three blocks' areas, each 5 um square
    under its own NDMY, at x = 0 to 5, 10 to 15 and 75 to 80 um on one
    baseline, and another block's NDMY in no statement at 40 to 45 um, 5 um
    above them."""

    def test_a_statement_draws_over_each_cluster_of_its_areas(self) -> None:
        um = 1000
        rules = GF.descriptor.layout
        space = 20 * um
        areas = [
            Rect(0, 0, 5 * um, 5 * um),
            Rect(10 * um, 0, 15 * um, 5 * um),
            Rect(75 * um, 0, 80 * um, 5 * um),
        ]
        statement = FillExclusion(("X1", "X2", "X3"), WHY)

        def drawn(other: Rect, boxes: list[Rect]) -> list[tuple[str, Shape]]:
            found = [(f"X{k + 1}", Shape(NDMY, a)) for k, a in enumerate(areas)]
            found.append(("X4", Shape(NDMY, other)))
            return found + [("", Shape(NDMY, b)) for b in boxes]

        # Over the first two, 5 um apart, not the third, 60 um on.
        bridged = fill_exclusion.bridges(areas, space)
        self.assertEqual(bridged, [Rect(0, 0, 15 * um, 5 * um)])
        far = Rect(40 * um, 10 * um, 45 * um, 15 * um)
        stated = [(statement, b) for b in bridged]
        self.assertEqual(fill_exclusion.crowded(drawn(far, bridged), stated, rules), [])
        # One box over all three, as a statement drew it, stands 5 um under
        # X4's NDMY, which clears every block's own: the check finds it.
        whole = [Rect.bounding(areas)]
        (problem,) = fill_exclusion.crowded(
            drawn(far, whole), [(statement, b) for b in whole], rules
        )
        self.assertIn(f"the {NDMY} that {statement} draws over its members'", problem)
        self.assertIn(f"{NDMY} at {far} of X4", problem)
        self.assertIn("face each other 5 um apart", problem)
        # X4 5 um right of the first two's box and 5 um above it, under the
        # space from the box: the check, the backstop of the rows'
        # placement, which can't foresee the box, names the statement.
        near = Rect(20 * um, 10 * um, 25 * um, 15 * um)
        # Each edge pair under the space, as the deck's Euclidean check
        # reports them: corner to corner, at 7.071 um the nearest.
        found = fill_exclusion.crowded(drawn(near, bridged), stated, rules)
        self.assertTrue(found)
        for problem in found:
            self.assertIn(
                f"the {NDMY} that {statement} draws over its members'", problem
            )
            self.assertIn(f"{NDMY} at {near} of X4", problem)
        self.assertIn(f"meet corner to corner {50**0.5:.3f} um apart", found[0])
        # Two clusters whose boxes would stand nearer than the space, though
        # their areas don't: one box over both.
        apart = [
            Rect(0, 0, 5 * um, 30 * um),
            Rect(10 * um, 0, 15 * um, 5 * um),
            Rect(34 * um, 0, 39 * um, 5 * um),
            Rect(44 * um, 0, 49 * um, 30 * um),
        ]
        self.assertEqual(
            fill_exclusion.bridges(apart, space), [Rect(0, 0, 49 * um, 30 * um)]
        )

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

    def test_a_notch_within_one_piece(self) -> None:
        # The deck fixture's U (drc/gf180mcuD/deck_fixtures.py, "notch"):
        # three rectangles merged into one, its mouth 19.995 um, under
        # DE.4's 20, which the deck refuses; at 20 um, none.
        um = 1000
        rules = GF.descriptor.layout
        for mouth, refused in ((19995, True), (20000, False)):
            with self.subTest(mouth=mouth):
                u = [
                    Rect(0, 0, 2 * um + mouth, 1 * um),
                    Rect(0, 1 * um, 1 * um, 5 * um),
                    Rect(1 * um + mouth, 1 * um, 2 * um + mouth, 5 * um),
                ]
                found = fill_exclusion.crowded(
                    [("X1", Shape(NDMY, r)) for r in u], (), rules
                )
                if refused:
                    (problem,) = found
                    self.assertIn("face each other 19.995 um apart", problem)
                else:
                    self.assertEqual(found, [])

    def _mixed(self, *, members: tuple[str, ...], apart: int) -> _PlacedCase:
        """`mixed`: C a capacitor row of the cell's own, placed from a
        procedural layout of the row alone, and X1 and X2 1 um apart, their
        areas 5 um apart, X1's area `apart` nm right of C, level with it,
        each pinned, `members` stated."""
        block = mixed(units.um(6), GF)
        case, areas = _place_script(
            block, GF, 'capacitors("c", "C", contacts = "right")'
        )
        c = areas["c"]
        child = capacitor_cell()
        (area,) = fill_exclusion.stated_areas(
            Cell("tmp").place("X1", child.cell), GF.descriptor.layout
        )
        b1 = _place_child(
            case.placed,
            "X1",
            child,
            Transform(c.x1 + apart - area.x0, c.y0 - area.y0),
            "",
        )
        b2_origin = child.cell.bbox
        _place_child(
            case.placed,
            "X2",
            child,
            Transform(b1.x1 + 1000 - b2_origin.x0, b1.y0 - b2_origin.y0),
            "2",
        )
        case.children = (child,)
        case.exclude_fill(*members, why=WHY)
        return case

    def test_a_statements_box_near_the_cells_own_exclusion(self) -> None:
        # The box over X1's and X2's areas, and C's own NDMY over its bottom
        # plate, of the cell's own, 5 um left of it: refused, naming both.
        with self.assertRaises(LayoutError) as refused:
            self._mixed(members=("X1", "X2"), apart=5000).finish()
        said = str(refused.exception)
        self.assertIn(f'the {NDMY} that exclude_fill("X1", "X2"', said)
        self.assertIn("of the cell's own", said)

    def test_a_statement_of_blocks_and_a_device_joins_them(self) -> None:
        # X1, X2 and C stated together: one box over their areas and C,
        # which covers the 5 um between X1's and X2's areas and C's bottom
        # plate's NDMY, so the merged exclusion has no gap: finished.
        self._mixed(members=("X1", "X2", "C"), apart=5000).finish()

    def test_bridges_take_a_lone_area_near_a_clusters_box(self) -> None:
        # Two areas 5 um apart, their box from 0 to 15 um, and a third 19
        # um above the box but 20.6 um from each area, corner to corner:
        # near the box, it joins, and one box spans the three.
        um = 1000
        areas = [
            Rect(0, 0, 5 * um, 5 * um),
            Rect(10 * um, 0, 15 * um, 5 * um),
            Rect(5 * um + 500, 24 * um, 9 * um + 500, 28 * um),
        ]
        self.assertEqual(
            fill_exclusion.bridges(areas, 20 * um), [Rect(0, 0, 15 * um, 28 * um)]
        )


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


class UnexcludedTest(unittest.TestCase):
    """`unexcluded` on shapes alone."""

    def test_uncovered(self) -> None:
        """A bottom plate, or a stated area, that an exclusion doesn't
        cover; and one beyond them."""
        rules = GF.descriptor.layout
        top = Shape("capm", Rect(0, 0, 6000, 6000), "a")
        bottom = Shape("m4", Rect(-600, -600, 6600, 6600), "b")
        area = Rect(-1000, -1000, 7000, 7000)
        stated = [(FillExclusion(("C1",), WHY), area)]
        self.assertEqual(
            fill_exclusion.unexcluded([top, bottom], rules, ()),
            [f"{NDMY} doesn't cover the bottom plate at {bottom.rect}"],
        )
        found = fill_exclusion.unexcluded([top, bottom], rules, stated)
        self.assertEqual(len(found), 3)
        self.assertTrue(all("doesn't cover" in p for p in found))
        covering = [
            top,
            bottom,
            Shape(NDMY, area),
            Shape(PMNDMY, area),
        ]
        self.assertEqual(fill_exclusion.unexcluded(covering, rules, stated), [])
        # Pieces that together cover the area are as good.
        halves = [
            top,
            bottom,
            Shape(NDMY, Rect(-1000, -1000, 3000, 7000)),
            Shape(NDMY, Rect(3000, -1000, 7000, 7000)),
            Shape(PMNDMY, area),
        ]
        self.assertEqual(fill_exclusion.unexcluded(halves, rules, stated), [])
        beyond = [*covering, Shape(PMNDMY, Rect(6000, 6000, 8000, 8000))]
        (problem,) = fill_exclusion.unexcluded(beyond, rules, stated)
        self.assertIn("reaches beyond the areas that the block states", problem)
        # The bottom plate alone, without a statement, may carry the
        # diffusion fill's exclusion, not the other.
        self.assertEqual(
            fill_exclusion.unexcluded(
                [top, bottom, Shape(NDMY, bottom.rect)], rules, ()
            ),
            [],
        )
        (problem,) = fill_exclusion.unexcluded(
            [top, bottom, Shape(NDMY, bottom.rect), Shape(PMNDMY, bottom.rect)],
            rules,
            (),
        )
        self.assertIn(f"{PMNDMY} at", problem)

    def test_a_pdk_without_the_layers_holds_nothing(self) -> None:
        rules = pdk_pb2.LayoutRules()
        rules.CopyFrom(Tech(pdk_lib.load("sky130A")).rules)
        rules.ClearField("fill_exclusion")
        rules.ClearField("stated_fill_exclusions")
        self.assertEqual(
            fill_exclusion.unexcluded(
                [Shape("m1", Rect(0, 0, 100, 100), "a")],
                rules,
                [(FillExclusion(("C1",), WHY), Rect(0, 0, 50, 50))],
            ),
            [],
        )


def _child(*opened: str) -> Cell:
    """A block's cell 30 um square with an m1 pin at its left edge,
    leaving `opened` open."""
    child = Cell("child")
    child.add("m3", Rect(0, 0, 30000, 30000), "a")
    child.add("m1", Rect(0, 14000, 3000, 16000), "a")
    child.pin("a", "m1", Rect(0, 14000, 3000, 16000))
    if opened:
        child.open_layers.append(OpenLayersStatement(opened, WHY))
    child.freeze()
    return child


# The rings of GF180MCU's metal fill.
RINGS = {f.layer: f.edge_nm for f in GF.descriptor.verification.fill.layers}


def _stated(depth: int) -> Cell:
    """A block's cell 40 um wide and 20 um tall, an m3 frame giving it its
    box, whose stated area, PMNDMY 20 um wide and 3 um tall, narrower than
    every ring, stands `depth` nm inside its left edge."""
    child = Cell("stated")
    for x0, y0 in ((0, 0), (39000, 0), (0, 19000), (39000, 19000)):
        child.add("m3", Rect(x0, y0, x0 + 1000, y0 + 1000), "a")
    child.add(PMNDMY, Rect(depth, 8000, depth + 20000, 11000))
    child.freeze()
    return child


class MergedAreaTest(unittest.TestCase):
    """`reaching_fill` on cells alone: a parent's area that merges a
    block's stated area with another's, beside it, across the strip
    between the block's area and its edge."""

    def _reaching(self, depth: int) -> list[str]:
        parent = Cell("parent")
        x1 = parent.place("X1", _stated(depth))
        x1.move(10000, 0)
        # From another's area, 1 um left of X1's box, to X1's own.
        area = Rect(9000, 8000, 10000 + depth + 20000, 11000)
        return fill_exclusion.reaching_fill(
            [(FillExclusion(("X0", "X1"), WHY), area)],
            parent.instances,
            GF.descriptor.layout,
            RINGS,
        )

    def test_a_strip_within_the_ring(self) -> None:
        """3 um deep, within the least ring, 4 um, of GF's diffusion fill."""
        self.assertEqual(self._reaching(3000), [])

    def test_a_narrow_strip_deeper_than_the_ring(self) -> None:
        """16 um deep, though only 3 um tall: the block's fill may stand
        in it, 4 um from the edge."""
        (problem,) = self._reaching(16000)
        self.assertRegex(problem, r"reaches into X1 \(stated\) where its own fill")


class ReservedTest(unittest.TestCase):
    """`over_reserved` on cells alone: a parent's shapes over a block on a
    layer that it fills, beyond its fill's ring, its own shapes and its
    pins."""

    def _over(self, child: Cell, *shapes: Shape) -> list[str]:
        parent = Cell("parent")
        parent.place("X1", child).move(10000, 0)
        parent.shapes.extend(shapes)
        return fill_exclusion.over_reserved(parent, RINGS)

    def test_over_a_filled_layer(self) -> None:
        (problem,) = self._over(
            _child(), Shape("m2", Rect(15000, 10000, 35000, 11000), "b")
        )
        self.assertRegex(
            problem, r"^m2 at .* is over X1 \(child\), whose own fill is on m2"
        )

    def test_where_its_fill_isnt(self) -> None:
        """On a layer that it leaves open; within its fill's ring, 6 um on
        GF's metals; over its own shapes and pins; beside it; and on a layer
        that the PDK doesn't fill."""
        for child, shape in (
            (_child("m2"), Shape("m2", Rect(15000, 10000, 35000, 11000), "b")),
            (_child(), Shape("m2", Rect(10000, 10000, 15900, 11000), "b")),
            (_child(), Shape("m3", Rect(15000, 10000, 35000, 11000), "a")),
            (_child(), Shape("m1", Rect(10000, 14000, 13000, 16000), "a")),
            (_child(), Shape("m2", Rect(0, 10000, 10000, 11000), "b")),
            (_child(), Shape("via1", Rect(15000, 10000, 16000, 11000), "b")),
        ):
            with self.subTest(shape=shape):
                self.assertEqual(self._over(child, shape), [])

    def test_an_open_layer_over_three_levels(self) -> None:
        """A wrapper that leaves m2 open over a leaf block that fills m2
        fails, which would hide the leaf's fill from a grandparent's m2
        over the wrapper; where the leaf leaves m2 open too, the wrapper
        passes, and so does the grandparent's m2 over both."""

        def wrapper(leaf: Cell) -> Cell:
            cell = Cell("wrapper")
            cell.place("X1", leaf)
            cell.open_layers.append(OpenLayersStatement(("m2",), WHY))
            return cell

        filling = wrapper(_child())
        (problem,) = fill_exclusion.open_over_blocks(filling, RINGS)
        self.assertRegex(
            problem, r"^it leaves m2 open, but X1 \(child\) has its own fill on m2"
        )
        opened = wrapper(_child("m2"))
        self.assertEqual(fill_exclusion.open_over_blocks(opened, RINGS), [])
        opened.freeze()
        grandparent = Cell("grandparent")
        grandparent.place("X1", opened).move(10000, 0)
        grandparent.shapes.append(Shape("m2", Rect(15000, 10000, 35000, 11000), "b"))
        self.assertEqual(fill_exclusion.over_reserved(grandparent, RINGS), [])
        # And a layer that the PDK doesn't fill asks nothing of the leaf.
        self.assertEqual(
            fill_exclusion.open_over_blocks(wrapper(_child()), {"m3": 6000}), []
        )

    def test_overlapping_blocks(self) -> None:
        parent = Cell("parent")
        parent.place("X1", _child())
        parent.place("X2", _child()).move(29000, 0)
        (problem,) = fill_exclusion.over_reserved(parent, RINGS)
        self.assertEqual(
            problem, "X1 (child) and X2 (child) overlap, each with its own fill"
        )

    def test_leave_open_as_written(self) -> None:
        """leave_open names drawn layers, once each, with a reason."""
        base, _ = _drawn(GF)
        name = base.block.module.name
        cases: tuple[tuple[tuple[str, ...], str, str], ...] = (
            ((), WHY, f"{name}: leave_open: name each layer once"),
            (("m9",), WHY, f"{name}: leave_open: gf180mcuD draws no m9"),
            (("m4", "m4"), WHY, f"{name}: leave_open: name each layer once"),
            (
                ("m4",),
                " ",
                f"{name}: leave_open(m4): say why the layers stay open (why=...)",
            ),
        )
        for layers, why, expected in cases:
            with self.subTest(layers=layers):
                case = base.clone()
                case.leave_open(*layers, why=why)
                with self.assertRaises(LayoutError) as refused:
                    case.finish()
                self.assertEqual(str(refused.exception), expected)
        opened = base.clone()
        opened.leave_open("m4", "m5", why=WHY)
        cell = opened.finish().cell
        self.assertEqual(cell.opened(), {"m4", "m5"})

    def test_a_ring_less_than_0_and_a_box_past_64_bits(self) -> None:
        """A ring less than 0, which no PDK gives, grows the block's box, as
        `Rect.grown` did, which refused its negation or an edge past 64 bits
        in its own words; a box past 64 bits wide is narrower than twice
        the ring by its height, as Python's ints measured it."""
        low, high = -(2**63), 2**63 - 1
        child = Cell("small")
        child.add("m4", Rect(0, 0, 10, 10), "n")
        child.freeze()
        parent = Cell("parent")
        parent.place("X1", child).move(high - 10, 0)
        parent.add("m1", Rect(high - 8, 2, high - 2, 8), "n")
        for ring, words in (
            (-5, "a coordinate past the 64 bits that a Rect or a Transform holds"),
            (low, "Python int too large to convert to C long"),
        ):
            with (
                self.subTest(ring=ring),
                self.assertRaisesRegex(OverflowError, f"^{re.escape(words)}$"),
            ):
                fill_exclusion.over_reserved(parent, {"m1": ring})
        wide = Cell("wide")
        wide.add("m1", Rect(low, 0, high, 1), "n")
        wide.freeze()
        parent = Cell("parent")
        parent.place("X1", wide)
        parent.add("m1", Rect(0, 0, 10, 1), "n")
        self.assertEqual(fill_exclusion.over_reserved(parent, {"m1": 1}), [])


class EmptyBlockTest(unittest.TestCase):
    """A block that draws nothing, which `Cell.place` places, has no box,
    which a check reads only where the Python read it."""

    def _parent(self) -> Cell:
        """An empty block placed as X1, its parent leaving m1 open."""
        child = Cell("empty")
        child.freeze()
        parent = Cell("parent")
        parent.place("X1", child)
        parent.open_layers.append(OpenLayersStatement(("m1",), WHY))
        return parent

    def test_open_over_blocks(self) -> None:
        (problem,) = fill_exclusion.open_over_blocks(
            self._parent(), {"m1": 1000, "m2": 1000}
        )
        self.assertEqual(
            problem,
            "it leaves m1 open, but X1 (empty) has its own fill on m1, which "
            "what places this cell could route over: leave it open in X1 too "
            "(Layout.leave_open), or not here",
        )

    def test_reaching_fill(self) -> None:
        """Without a statement, nothing is read of the block; with one, its
        box is, which an empty block hasn't."""
        instances = self._parent().instances
        rules = GF.descriptor.layout
        rings = {"m1": 1000}
        self.assertEqual(fill_exclusion.reaching_fill([], instances, rules, rings), [])
        area = (FillExclusion(("X1",), WHY), Rect(0, 0, 10, 10))
        with self.assertRaisesRegex(CellError, "^empty is empty$"):
            fill_exclusion.reaching_fill([area], instances, rules, rings)


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class ExactTypesTest(unittest.TestCase):
    """The checks take exactly what fill_exclusion.py states, each refused
    otherwise with a TypeError that names its type and calls nothing of it,
    names that are valid Unicode text and lengths of 64 bits."""

    def test_each_value_of_another_type_is_refused(self) -> None:
        rules = GF.descriptor.layout
        box = Rect(0, 0, 1000, 1000)
        statement = FillExclusion(("X1",), WHY)
        top = Cell("top")
        child = Cell("child")
        child.add("m1", box, "n")
        child.freeze()
        instance = top.place("X1", child)
        odd: Any = Unprintable()
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "shapes must be Shapes, not Unprintable",
                lambda: fill_exclusion.unexcluded([odd], rules, []),
            ),
            (
                TypeError,
                "areas must be pairs of a FillExclusion and a Rect, not Unprintable",
                lambda: fill_exclusion.unexcluded([], rules, [odd]),
            ),
            (
                TypeError,
                "areas must be pairs of a FillExclusion and a Rect, not a tuple of 3 items",
                lambda: fill_exclusion.unexcluded(
                    [], rules, cast(Any, [(statement, box, box)])
                ),
            ),
            (
                TypeError,
                "areas must be pairs of a FillExclusion and a Rect, not one of a Unprintable",
                lambda: fill_exclusion.unexcluded([], rules, [(odd, box)]),
            ),
            (
                TypeError,
                "a FillExclusion's member must be a str, not Unprintable",
                lambda: fill_exclusion.unexcluded(
                    [], rules, [(FillExclusion((odd,), WHY), box)]
                ),
            ),
            (
                TypeError,
                "a FillExclusion's members must be a tuple of strs, not list",
                lambda: fill_exclusion.unexcluded(
                    [], rules, [(FillExclusion(cast(Any, ["X1"]), WHY), box)]
                ),
            ),
            (
                TypeError,
                "a FillExclusion's why must be a str, not Unprintable",
                lambda: fill_exclusion.unexcluded(
                    [], rules, [(FillExclusion(("X1",), odd), box)]
                ),
            ),
            (
                TypeError,
                "an area's rectangle must be a Rect, not Unprintable",
                lambda: fill_exclusion.unexcluded([], rules, [(statement, odd)]),
            ),
            (
                TypeError,
                "rules must be a LayoutRules, not Unprintable",
                lambda: fill_exclusion.unexcluded([], odd, []),
            ),
            (
                TypeError,
                "cell must be a Cell, not Unprintable",
                lambda: fill_exclusion.over_reserved(odd, {}),
            ),
            (
                TypeError,
                "edges must be a dict of str to int, not Unprintable",
                lambda: fill_exclusion.over_reserved(top, odd),
            ),
            (
                TypeError,
                "edges must be a dict of str to int, not one with a key of type "
                "Unprintable",
                lambda: fill_exclusion.over_reserved(top, {odd: 1}),
            ),
            (
                TypeError,
                "edges must be a dict of str to int, not one that maps 'm1' to a "
                "value of type Unprintable",
                lambda: fill_exclusion.open_over_blocks(top, {"m1": odd}),
            ),
            (
                OverflowError,
                "edges['m1'] is 18446744073709551616, past the 64 bits of a length in nm",
                lambda: fill_exclusion.over_reserved(top, {"m1": 2**64}),
            ),
            (
                TypeError,
                "areas must be a list, not tuple",
                lambda: fill_exclusion.bridges(cast(Any, (box,)), 1),
            ),
            (
                TypeError,
                "an area must be a Rect, not Unprintable",
                lambda: fill_exclusion.bridges([odd], 1),
            ),
            (
                TypeError,
                "space must be an int, not Unprintable",
                lambda: fill_exclusion.bridges([box], odd),
            ),
            (
                OverflowError,
                "space is -9223372036854775809, past the 64 bits of a length in nm",
                lambda: fill_exclusion.bridges([box], -(2**63) - 1),
            ),
            (
                ValueError,
                "the fill exclusion's space, 67108864 nm, is 2^26 nm or more, where a "
                "distance compared with it exactly isn't proven the same as glibc's "
                "pow measured it, which the fill exclusions drawn hold",
                lambda: fill_exclusion.bridges([box, box], 2**26),
            ),
            (
                TypeError,
                "shapes must be pairs of a path and a Shape, not Unprintable",
                lambda: fill_exclusion.crowded([odd], [], rules),
            ),
            (
                TypeError,
                "a shape's path must be a str, not Unprintable",
                lambda: fill_exclusion.crowded([(odd, Shape("ndmy", box))], [], rules),
            ),
            (
                TypeError,
                "shapes must be Shapes, not Unprintable",
                lambda: fill_exclusion.crowded([("", odd)], [], rules),
            ),
            (
                TypeError,
                "Value out of range: 2147483648, max value is 2147483647 for "
                "argument #3 ('right') in Box.__init__",
                lambda: fill_exclusion.crowded(
                    [("", Shape("ndmy", Rect(0, 0, 2**31, 1)))], [], rules
                ),
            ),
            (
                TypeError,
                "instances must be Instances, not Unprintable",
                lambda: fill_exclusion.reaching_fill([], [odd], rules, {}),
            ),
            (
                TypeError,
                "rings must be a dict of str to int, not Unprintable",
                lambda: fill_exclusion.reaching_fill([], [instance], rules, odd),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: fill_exclusion.unexcluded(
                    [], rules, [(FillExclusion(("X\ud800",), WHY), box)]
                ),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: fill_exclusion.over_reserved(top, {"m\ud800": 1}),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))


if __name__ == "__main__":
    unittest.main()
