# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the passives' cases on Stick draw (resistors_*.stk,
capacitors_*.stk), as the pictures' terminals_test.py and
capacitor_terminals_test.py hold their pictures (stick_blocks.md, 7e5):
landings and runs within a resistor's terminals, each drawn once, a
mirrored pair's vdd on the axis where the rows are placed again wider, and
a capacitor's bottom plate kept its space from other nets' metal of its
layer by the row's own space. Drawn by the drawing program
(`Fixture.drawn`). The lowering's own checks of the capacitor's space moved
to `ledare/layout/draw/lowering_cases/stick_passives_tests.rs`.

Usage: passives_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.cell import Shape
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.rows import placed_pb2
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.runfiles import own_path
from third_party.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")
_PLACE_ROWS = own_path("ledare/layout/rows/place_rows")


def _placed(family: str, name: str, pdk_name: str) -> placed_pb2.Rows:
    """The initial rows of ``family``'s ``name`` on ``pdk_name`` as
    `place_rows` places them before lowering."""
    files = runfiles.Create()
    assert files is not None
    place_rows = files.Rlocation(_PLACE_ROWS)
    assert place_rows is not None and Path(place_rows).exists()
    fixture = fixture_goldens.case(family, name)
    pdk = fixture.pdk(pdk_name)
    parameters = fixture.on(pdk_name)
    block = fixture.schematic(parameters, pdk)
    programs = fixture_goldens.programs()
    stick = fixture.stick()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(
            block, pdk, parameters, work, fixture.schematic.name
        )
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        diagram.declarations(programs, stick, variant, declared_path, statements_path)
        parameters_text = diagram_drawer.parameters_text(
            variant, parameters, work / "parameters.txtpb"
        )
        rows_path = work / "rows.binpb"
        ran = subprocess.run(
            [
                place_rows,
                f"--block={stick.block}",
                f"--pdk={pdk.name}",
                f"--diagram={stick.path}",
                f"--descriptors={stick.descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={variant.parameters}",
                f"--circuit={variant.circuit}",
                f"--pdk-descriptor={variant.descriptor}",
                f"--declarations={declared_path}",
                f"--statements={statements_path}",
                f"--output={rows_path}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if ran.returncode != 0:
            raise RuntimeError(
                f"place_rows on {family}/{name} ({pdk_name}) exited {ran.returncode}: "
                f"{(ran.stderr or ran.stdout).strip()}"
            )
        return placed_pb2.Rows.FromString(rows_path.read_bytes())


def _apart(a: Rect, b: Rect) -> int:
    """How far apart two rectangles are, along the axis that parts them
    more; negative where they overlap."""
    return max(a.x0 - b.x1, b.x0 - a.x1, a.y0 - b.y1, b.y0 - a.y1)


def _points(drawing: diagram_drawer.DrawnLayout) -> dict[str, tuple[int, int]]:
    """Where the lowering put each of the graph's points, by name."""
    return {name: (x, y) for name, x, y in drawing.lowered.points}


def _terminal_rect(row: placed_pb2.Row, device: str, terminal: str) -> Rect:
    """The metal rectangle of ``device``'s ``terminal`` on passive ``row``."""
    name = f"{row.name}.{device}.{terminal}"
    (contact,) = [
        c
        for c in row.contacts
        if c.kind == placed_pb2.Contact.TERMINAL and c.name == name
    ]
    r = contact.shape.rect
    return Rect(r.x0, r.y0, r.x1, r.y1)


def _plate(drawing: diagram_drawer.DrawnLayout) -> Shape:
    """The capacitor's bottom plate among the drawing's shapes: on its
    layer, under the top plate."""
    (rules,) = drawing.tech.rules.capacitors
    (top,) = [s.rect for s in drawing.cell.shapes if s.layer == rules.plate]
    (plate,) = [
        s
        for s in drawing.cell.shapes
        if s.layer == rules.bottom and s.rect.contains(top)
    ]
    return plate


class ResistorsTest(unittest.TestCase):
    def test_landings_and_runs_stand_within_their_terminals(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = fixture_goldens.case("resistors", "chain").drawn(pdk)
                at = _points(drawing)
                assert drawing.lowered_rows is not None
                (placed,) = drawing.lowered_rows.rows
                for pin, source in (
                    ("chain.R0.a", ("R0", "a")),
                    ("chain.R0.b", ("R0", "b")),
                    ("chain.R1.a", ("R1", "a")),
                ):
                    rect = _terminal_rect(placed, *source)
                    x, y = at[pin]
                    self.assertTrue(
                        rect.x0 < x < rect.x1 and rect.y0 < y < rect.y1,
                        (pin, rect, x, y),
                    )
                # The landing's m1 pad within R0.a's metal.
                terminal = _terminal_rect(placed, "R0", "a")
                pads = [
                    shape
                    for name, shape in drawing.lowered.shapes
                    if name == "vin_pin@strap.vin.chain-vin_pin" and shape.layer == "m1"
                ]
                self.assertTrue(pads)
                for pad in pads:
                    self.assertTrue(terminal.contains(pad.rect), (pad, terminal))
                self.assertEqual(drawing.drawn, {"R0": 1, "R1": 1, "R2": 1, "R3": 1})

    def test_the_loads_vdd_stands_on_the_axis(self) -> None:
        # vdd's column over the loads' vdd contacts, paired with itself,
        # on the axis; the routing widened the gap below the loads, which
        # moved with the rows placed again: its landing stands at R1.a's
        # height there.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                first = _placed("resistors", "pair", pdk)
                drawing = fixture_goldens.case("resistors", "pair").drawn(pdk)
                x, y = _points(drawing)["vdd_pin@strap.vdd.loads-vdd_pin"]
                self.assertEqual(x, 0)
                assert drawing.lowered_rows is not None
                rows = drawing.lowered_rows
                gap = rows.rows[0].envelope.y0 - rows.rows[1].envelope.y1
                placed = first.rows[0].envelope.y0 - first.rows[1].envelope.y1
                self.assertGreater(gap, placed)
                terminal = _terminal_rect(rows.rows[0], "R1", "a")
                self.assertTrue(terminal.y0 < y < terminal.y1)


class CapacitorsTest(unittest.TestCase):
    def test_the_bottom_plate_keeps_its_space(self) -> None:
        # Other nets' shapes on the bottom plate's layer stand the capacitor
        # rules' space from it: the row's own space, which the orders
        # against its bound keep, holds them there.
        for pdk in _PDKS:
            for name in ("over", "among"):
                with self.subTest(pdk=pdk, case=name):
                    drawing = fixture_goldens.case("capacitors", name).drawn(pdk)
                    (rules,) = drawing.tech.rules.capacitors
                    plate = _plate(drawing)
                    others = [
                        s.rect
                        for s in drawing.cell.shapes
                        if s.layer == rules.bottom and s.net != plate.net
                    ]
                    self.assertTrue(others)
                    nearest = min(_apart(r, plate.rect) for r in others)
                    self.assertGreaterEqual(nearest, rules.space_nm)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
