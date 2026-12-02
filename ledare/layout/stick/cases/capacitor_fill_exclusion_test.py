# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's `exclude_fill` on passive rows (capacitor pairs step 1a):
two unpaired MIM capacitor rows drawn through `stick_declarations`,
`place_rows`, `stick_expand`, `draw`, DRC and LVS on gf180mcuD and sky130A.

- Neighbouring rows without `exclude_fill`: on gf180mcuD the stacking keeps
  20 um (DE.4) between their bottom plates' NDMY exclusions, so the top plates
  stand past 20 um; on sky130A no waffle drops are drawn.
- Neighbouring rows under one `exclude_fill(c1, c2, why = ...)`: on gf180mcuD
  the stacking waives NDMY space across the gap, `finish` draws NDMY and PMNDMY
  over both rows' bounding box, the top plates stand within 20 um, and DRC and
  LVS pass; on sky130A all seven waffle-drop layers cover both rows' bounding
  box and DRC and LVS pass.
- The same two rows with a substrate-tie rail between them, without and with
  `exclude_fill(c1, c2, why = ...)`.

Usage: capacitor_fill_exclusion_test.py <pdk> <magic rlocation>
    <netgen rlocation> --diagram=... --descriptors=...
    --stick-declarations=... --stick-expand=... --stick-check=...
    --pdk-descriptors=... --draw=...
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import dummies, gds
from ledare.layout.cell import Cell
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check
from third_party.python import sharded_unittest

PDK = MAGIC = NETGEN = ""

_TWO_CAPS_NO_RAIL = """
ports([inout("a1"), inout("a2"), inout("b1"), inout("b2")])
capacitor("C1", "mim", a = "a1", b = "b1", w = 6000, l = 5000)
capacitor("C2", "mim", a = "a2", b = "b2", w = 6000, l = 5000)
"""

_TWO_CAPS_WITH_RAIL = """
ports([inout("a1"), inout("a2"), inout("b1"), inout("b2"), ground("vss", no_connect = True)])
capacitor("C1", "mim", a = "a1", b = "b1", w = 6000, l = 5000)
capacitor("C2", "mim", a = "a2", b = "b2", w = 6000, l = 5000)
"""

two_caps = schematic_script(
    "two_caps",
    _TWO_CAPS_NO_RAIL,
    parameters=CaseParameters,
    module=__name__,
)

two_caps_with_rail = schematic_script(
    "two_caps_with_rail",
    _TWO_CAPS_WITH_RAIL,
    parameters=CaseParameters,
    module=__name__,
)


def _diagram(with_rail: bool, exclude: bool, rail_gap_nm: int | None = None) -> str:
    bands = "c1, tie, c2" if with_rail else "c1, c2"
    rows = (
        '                c1 := capacitors("C1", contacts = "right"),\n'
        '                tie := rail("vss", pin = True),\n'
        '                c2 := capacitors("C2", contacts = "right"),\n'
        if with_rail
        else '                c1 := capacitors("C1", contacts = "right"),\n'
        '                c2 := capacitors("C2", contacts = "right"),\n'
    )
    entries: list[str] = []
    if rail_gap_nm is not None:
        assert with_rail
        entries.append(f"        least_gap(c1, tie, {rail_gap_nm}),\n")
        entries.append(f"        least_gap(tie, c2, {rail_gap_nm}),\n")
    if exclude:
        entries.append(
            '        exclude_fill(c1, c2, why = "two capacitor rows kept within matching proximity"),\n'
        )
    statements = (
        "    statements = [\n" + "".join(entries) + "    ],\n" if entries else ""
    )
    return (
        'top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]\n'
        "\n"
        "layout(\n"
        "    frames = [\n"
        "        frame(\n"
        "            columns = [\n"
        '                a1_pin := column("a1", to = "top", pin = True),\n'
        '                a2_pin := column("a2", to = "bottom", pin = True),\n'
        f"                left_end({bands}),\n"
        f"                right_end({bands}),\n"
        '                b1_pin := column("b1", to = "top", pin = True),\n'
        '                b2_pin := column("b2", to = "bottom", pin = True),\n'
        "            ],\n"
        "            rows = [\n"
        f"{rows}"
        "            ],\n"
        "            straps = [\n"
        '                strap("a1", a1_pin, contacts(c1, "a1"), layer = top),\n'
        '                strap("a2", a2_pin, contacts(c2, "a2"), layer = top),\n'
        '                strap("b1", contacts(c1, "b1"), b1_pin, layer = top),\n'
        '                strap("b2", contacts(c2, "b2"), b2_pin, layer = top),\n'
        "            ],\n"
        "        ),\n"
        "    ],\n"
        f"{statements}"
        ")\n"
    )


def _runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _draw(
    name: str, with_rail: bool, exclude: bool, rail_gap_nm: int | None = None
) -> tuple[
    pdks.Pdk,
    Block,
    diagram_drawer.DrawnLayout,
]:
    pdk = pdks.load(PDK)
    schematic = two_caps_with_rail if with_rail else two_caps
    parameters = CaseParameters()
    block = schematic(parameters, pdk)
    programs = fixture_goldens.programs()
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / f"{name}.stk"
        path.write_text(
            _diagram(with_rail=with_rail, exclude=exclude, rail_gap_nm=rail_gap_nm)
        )
        stick = fixture_goldens.stick(
            path.name, f"{fixture_goldens.PACKAGE}:{name}", path
        )
        layout = diagram_drawer.DiagramLayout(schematic, stick, programs)
        drawn = layout.drawn(parameters, pdk)
    return pdk, block, drawn


def _plates(drawing: diagram_drawer.DrawnLayout) -> tuple[list[Rect], list[Rect]]:
    """The two capacitors' top plates and bottom plates, sorted bottom to top."""
    (rules,) = drawing.tech.rules.capacitors
    tops = sorted(
        (s.rect for s in drawing.cell.shapes if s.layer == rules.plate),
        key=lambda r: r.y0,
    )
    bottoms = sorted(
        (
            s.rect
            for s in drawing.cell.shapes
            if s.layer == rules.bottom and any(s.rect.contains(t) for t in tops)
        ),
        key=lambda r: r.y0,
    )
    return tops, bottoms


def _vertical_gap(lower: Rect, upper: Rect) -> int:
    return upper.y0 - lower.y1


def _row_boxes(drawing: diagram_drawer.DrawnLayout) -> dict[str, Rect]:
    """Each placed row's bounding box of owned shapes, by row name."""
    assert drawing.lowered_rows is not None
    rows = drawing.lowered_rows
    by_row: dict[str, list[Rect]] = {}
    for owner in rows.owners:
        r = rows.shapes[owner.shape].rect
        by_row.setdefault(owner.row, []).append(Rect(r.x0, r.y0, r.x1, r.y1))
    return {name: Rect.bounding(rects) for name, rects in by_row.items()}


def _rects(cell: Cell, layer: str) -> list[Rect]:
    return sorted(
        (s.rect for s in cell.shapes if s.layer == layer),
        key=lambda r: (r.x0, r.y0, r.x1, r.y1),
    )


def _drc_rules(name: str, pdk: pdks.Pdk, cell: Cell) -> dict[str, int]:
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    directory = root / f"{PDK}_{name}"
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(cell, Tech(pdk), drawing)
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    return {rule.name: rule.violations for rule in drc.rules if rule.violations > 0}


def _check_drc_and_lvs(name: str, pdk: pdks.Pdk, block: Block, cell: Cell) -> None:
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    directory = root / f"{PDK}_{name}"
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(cell, Tech(pdk), drawing)
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    assert drc.violations == 0, f"{name} on {PDK} failed DRC:\n{drc}"
    spice = directory / "schematic.spice"
    spice.write_text(
        dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
    )
    lvs = lvs_check.lvs_report(
        _runfile(MAGIC),
        _runfile(NETGEN),
        pdk,
        drawing,
        spice,
        directory / "lvs",
    )
    assert lvs.netlists_match and lvs.properties_match, (
        f"{name} on {PDK} failed LVS:\n{lvs}"
    )


class CapacitorFillExclusionTest(unittest.TestCase):
    def test_neighbours_without_exclude_fill(self) -> None:
        pdk, block, drawn = _draw("neighbours_plain", with_rail=False, exclude=False)
        _check_drc_and_lvs("neighbours_plain", pdk, block, drawn.cell)
        tops, bottoms = _plates(drawn)
        self.assertEqual((len(tops), len(bottoms)), (2, 2))
        rules = pdk.descriptor.layout
        if rules.fill_exclusion:
            space = drawn.tech.layer(rules.fill_exclusion).min_space_nm
            self.assertEqual(_vertical_gap(bottoms[0], bottoms[1]), space)
            self.assertGreater(_vertical_gap(tops[0], tops[1]), space)
            for layer in rules.stated_fill_exclusions:
                self.assertEqual(_rects(drawn.cell, layer), [])
            self.assertEqual(
                _rects(drawn.cell, rules.fill_exclusion),
                sorted(bottoms, key=lambda r: (r.x0, r.y0, r.x1, r.y1)),
            )
        else:
            for layer in rules.stated_fill_exclusions:
                self.assertEqual(_rects(drawn.cell, layer), [])

    def test_neighbours_with_exclude_fill(self) -> None:
        pdk, block, drawn = _draw("neighbours_excluded", with_rail=False, exclude=True)
        _check_drc_and_lvs("neighbours_excluded", pdk, block, drawn.cell)
        tops, bottoms = _plates(drawn)
        self.assertEqual((len(tops), len(bottoms)), (2, 2))
        boxes = _row_boxes(drawn)
        expected_box = Rect.bounding([boxes["c1"], boxes["c2"]])
        rules = pdk.descriptor.layout
        if rules.fill_exclusion:
            space = drawn.tech.layer(rules.fill_exclusion).min_space_nm
            self.assertLess(_vertical_gap(tops[0], tops[1]), space)
            self.assertLess(_vertical_gap(bottoms[0], bottoms[1]), space)
            self.assertIn(expected_box, _rects(drawn.cell, rules.fill_exclusion))
        self.assertTrue(rules.stated_fill_exclusions)
        for layer in rules.stated_fill_exclusions:
            with self.subTest(layer=layer):
                self.assertEqual(_rects(drawn.cell, layer), [expected_box])

    def test_with_rail_between_without_exclude_fill(self) -> None:
        # Without `exclude_fill` and with a substrate-tie rail between the two
        # capacitor rows: stacking only spaces adjacent rows when no row of
        # cells is present (`rows/stacking.rs`), and the rail shares no layers
        # with the MIM capacitors, so `c1` and `c2` sit only the rail's height
        # apart. On gf180mcuD `finish` refuses the layout with the fill
        # exclusion's message (`ndmy` facing 0.38 um apart, under 20 um). On
        # sky130A `finish` accepts it (no NDMY layer), and DRC finds the
        # resulting non-adjacent capacitor spacing violations.
        pdk = pdks.load(PDK)
        rules = pdk.descriptor.layout
        if rules.fill_exclusion:
            with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                _draw("rail_plain", with_rail=True, exclude=False)
            self.assertEqual(
                raised.exception.stage, DrawFailure.FINISH, str(raised.exception)
            )
            message = str(raised.exception)
            self.assertIn(rules.fill_exclusion, message)
            self.assertIn("face each other", message)
            self.assertIn("20 um", message)
        else:
            pdk, _, drawn = _draw("rail_plain", with_rail=True, exclude=False)
            for layer in rules.stated_fill_exclusions:
                self.assertEqual(_rects(drawn.cell, layer), [])
            violations = _drc_rules("rail_plain", pdk, drawn.cell)
            self.assertEqual(set(violations), {"capm.2a", "capm.2b", "m3.3cd"})

    def test_with_rail_between_with_exclude_fill(self) -> None:
        # With `exclude_fill(c1, c2)` over the bare `[c1, tie, c2]` frame:
        # `draw` and `finish` succeed on both PDKs, and the stated exclusion
        # box covers both capacitor rows and the rail between them, with zero
        # fill-exclusion DRC violations (`DE.4`, `DCF.*`). However, because
        # `rows/stacking.rs` only checks adjacent rows when no row of cells is
        # present, the two MIM capacitor rows stand only the rail's height
        # apart (0.38 um on gf180mcuD, 0.32 um on sky130A), so DRC fails on
        # capacitor-to-capacitor spacing (`MIMTM.1` on gf180mcuD; `capm.2a`,
        # `capm.2b` and `m3.3cd` on sky130A).
        pdk, _, drawn = _draw("rail_excluded", with_rail=True, exclude=True)
        tops, bottoms = _plates(drawn)
        self.assertEqual((len(tops), len(bottoms)), (2, 2))
        boxes = _row_boxes(drawn)
        expected_box = Rect.bounding([boxes["c1"], boxes["c2"]])
        self.assertTrue(
            expected_box.y0 <= boxes["tie"].y0 and boxes["tie"].y1 <= expected_box.y1
        )
        rules = pdk.descriptor.layout
        if rules.fill_exclusion:
            space = drawn.tech.layer(rules.fill_exclusion).min_space_nm
            self.assertLess(_vertical_gap(tops[0], tops[1]), space)
            self.assertIn(expected_box, _rects(drawn.cell, rules.fill_exclusion))
        self.assertTrue(rules.stated_fill_exclusions)
        for layer in rules.stated_fill_exclusions:
            with self.subTest(layer=layer):
                self.assertEqual(_rects(drawn.cell, layer), [expected_box])
        violations = _drc_rules("rail_excluded", pdk, drawn.cell)
        if rules.fill_exclusion:
            self.assertEqual(set(violations), {"MIMTM.1"})
        else:
            self.assertEqual(set(violations), {"capm.2a", "capm.2b", "m3.3cd"})

    def test_with_rail_between_spaced_and_exclude_fill(self) -> None:
        # Once explicit `least_gap` around the rail keeps the two MIM bottom
        # plates at least 1.2 um apart (still well within 20 um), `[c1, tie, c2]`
        # under `exclude_fill(c1, c2)` draws with the stated exclusion covering
        # both rows and the rail and passes DRC (0 violations) and LVS on both
        # PDKs.
        pdk, block, drawn = _draw(
            "rail_spaced_excluded", with_rail=True, exclude=True, rail_gap_nm=500
        )
        _check_drc_and_lvs("rail_spaced_excluded", pdk, block, drawn.cell)
        tops, bottoms = _plates(drawn)
        self.assertEqual((len(tops), len(bottoms)), (2, 2))
        boxes = _row_boxes(drawn)
        expected_box = Rect.bounding([boxes["c1"], boxes["c2"]])
        self.assertTrue(
            expected_box.y0 <= boxes["tie"].y0 and boxes["tie"].y1 <= expected_box.y1
        )
        rules = pdk.descriptor.layout
        if rules.fill_exclusion:
            space = drawn.tech.layer(rules.fill_exclusion).min_space_nm
            self.assertLess(_vertical_gap(tops[0], tops[1]), space)
            self.assertIn(expected_box, _rects(drawn.cell, rules.fill_exclusion))
        self.assertTrue(rules.stated_fill_exclusions)
        for layer in rules.stated_fill_exclusions:
            with self.subTest(layer=layer):
                self.assertEqual(_rects(drawn.cell, layer), [expected_box])


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
