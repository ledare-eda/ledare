# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's `exclude_fill` on passive rows (capacitor pairs step 1a):
unpaired passive rows drawn through `stick_declarations`, `place_rows`,
`stick_expand`, `draw`, DRC and LVS on gf180mcuD and sky130A.

- Neighbouring capacitor rows without `exclude_fill`: on gf180mcuD the stacking
  keeps 20 um (DE.4) between their bottom plates' NDMY exclusions, so the top
  plates stand past 20 um; on sky130A no waffle drops are drawn.
- Neighbouring capacitor rows under one `exclude_fill(c1, c2, why = ...)`: on
  gf180mcuD the stacking waives NDMY space across the gap, `finish` draws NDMY
  and PMNDMY over both rows' bounding box, the top plates stand within 20 um,
  and DRC and LVS pass; on sky130A all seven waffle-drop layers cover both
  rows' bounding box and DRC and LVS pass.
- Two capacitor rows separated by a substrate-tie rail, which shares no layer
  and no rule with them, no gap stated: the stacking keeps a passive row's
  rules from the rows beyond its neighbour (rows/stacking.rs's
  `beyond_passives`), so without `exclude_fill` their NDMY stand 20 um apart on
  gf180mcuD and their bottom plates 1.2 um apart on sky130A, and under one
  `exclude_fill(c1, c2, why = ...)` their bottom plates stand 1.2 um apart on
  both, the stated box over both rows and the rail; DRC and LVS pass.
- Two capacitor rows separated by a substrate-tie rail with explicit
  `least_gap` around the rail: under `exclude_fill(c1, c2)` the stated box
  covers both rows and the rail and DRC and LVS pass on both PDKs; on sky130A
  the spaced control without the statement also passes DRC and LVS with no
  waffle drops.
- A MIM capacitor row directly over a resistor row: on gf180mcuD, excluding the
  resistor alone stands its stated NDMY within 20 um of the capacitor's bottom
  plate's NDMY by construction (the resistor carries no NDMY during stacking),
  so `finish` refuses it with the fill exclusion's message; naming both rows
  together draws one merged exclusion and passes DRC and LVS on both PDKs.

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

from ledare.layout import dummies, gds, reference_netlist
from ledare.layout.cell import Cell
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.rows import placed_pb2
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Generator
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from third_party.python import sharded_unittest

PDK = MAGIC = NETGEN = ""

_TWO_CAPS_NO_RAIL = """
ports([inout("a1"), inout("a2"), inout("b1"), inout("b2")])
capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 6000, l = 5000)
capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 6000, l = 5000)
"""

_TWO_CAPS_WITH_RAIL = """
ports([inout("a1"), inout("a2"), inout("b1"), inout("b2"), ground("vss", no_connect = True)])
capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 6000, l = 5000)
capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 6000, l = 5000)
"""

_CAP_OVER_RESISTOR = """
ports([inout("out"), inout("x"), ground("vss")])
capacitor("CC", "mim", a = net("z"), b = net("out"), w = 6000, l = 5000)
resistor("RZ", "poly_high", a = net("x"), b = net("z"), body = net("vss"), l = 4000)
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

# Two PMOS on vdd in wells between a pair of MIM capacitors, the review's
# case of a passive row's bound beyond its neighbour where a new well's
# space from the last one below folds into a gap too.
_WELLS_BETWEEN_CAPS = """
ports([inp("inn"), out("outp"), out("outn"), ground("vss"), supply("vdd")])
pmos("M1", "core", d = net("outn"), g = net("outn"), s = net("vdd"), b = net("vdd"), w = 1000, l = 1000, fingers = 2)
pmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vdd"), b = net("vdd"), w = 1000, l = 1000, fingers = 2)
capacitor("C1", "mim", a = net("outn"), b = net("vss"), w = 5000, l = 5000)
capacitor("C2", "mim", a = net("outp"), b = net("vss"), w = 5000, l = 5000)
"""

wells_between_caps = schematic_script(
    "wells_between_caps",
    _WELLS_BETWEEN_CAPS,
    parameters=CaseParameters,
    module=__name__,
)

# C1 over a vdd rail over M1 over a substrate tie over M2 over a vdd rail
# over C2, M1 and M2 in wells, the gap below the tie stated 5.5 um and the
# one above it pinned at 0.5 um: as placed the stated gap holds the wells'
# space across the tie, and the pinned gap stands where the rules put it.
_WELLS_BETWEEN_CAPS_DIAGRAM = """top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]

layout(
    interface = interface(
        exports = [
            expose(port("vdd"), rail_u),
            expose(port("outn"), w_on),
            expose(port("vss"), ground),
            expose(port("inn"), w_gn),
            expose(port("outp"), w_op),
        ],
    ),
    frames = [
        frame(
            columns = [
                on_col := column(net("outn")),
                op_col := column(net("outp")),
                left_end(c1, rail_u, upper, ground, lower, rail_l, c2),
                right_end(c1, rail_u, upper, ground, lower, rail_l, c2),
                vss_col := column(net("vss")),
                vdd_col := column(net("vdd")),
            ],
            rows = [
                c1 := capacitors("C1", contacts = "right"),
                rail_u := rail(net("vdd"), contacts(upper), vdd_col),
                t_on := track(
                    w_on := wire(net("outn"), on_col, contacts(upper), to = "left"),
                ),
                upper := row("M1", sd = "up"),
                ground := rail(net("vss"), vss_col),
                t_gn := track(w_gn := wire(net("inn"), gate(lower), to = "left")),
                lower := row("M2", sd = "down"),
                t_op := track(
                    w_op := wire(net("outp"), op_col, contacts(lower), to = "left"),
                ),
                rail_l := rail(net("vdd"), contacts(lower), vdd_col),
                c2 := capacitors("C2", contacts = "right"),
            ],
            straps = [
                strap(net("outn"), contacts(upper), gate(upper)),
                strap(net("outn"), on_col, contacts(c1), layer = top),
                strap(net("vss"), contacts(c1), vss_col, layer = top),
                strap(net("outp"), op_col, contacts(c2), layer = top),
                strap(net("vss"), contacts(c2), vss_col, layer = top),
            ],
        ),
    ],
    statements = [least_gap(ground, lower, 5500), exact_gap(upper, ground, 500)],
)
"""

# Two PMOS on vdd in wells across a substrate tie in a frame of their own,
# beside a frame of two MIM capacitors across a tie: the review's case of a
# passive row's bound in one frame and a new well's space folded beyond a
# tie in another.
_WELLS_BESIDE_CAPS = """

ports([inp("inn"), out("outp"), out("outn"), ground("vss", no_connect = True), supply("vdd"), inout("a1"), inout("a2"), inout("b1"), inout("b2")])
pmos("M1", "core", d = net("outn"), g = net("outn"), s = net("vdd"), b = net("vdd"), w = 1000, l = 1000, fingers = 2)
pmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vdd"), b = net("vdd"), w = 1000, l = 1000, fingers = 2)
capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 6000, l = 5000)
capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 6000, l = 5000)
"""

wells_beside_caps = schematic_script(
    "wells_beside_caps",
    _WELLS_BESIDE_CAPS,
    parameters=CaseParameters,
    module=__name__,
)

# The wells' frame, the gap below its tie stated 5.5 um and the one above it
# at least 0.5 um, beside the capacitors' frame, its two ties joined by a
# strap: as placed the stated gap below holds the wells' space across the
# tie, and the gap above stands at 0.5 um, under the least that the wells'
# space folded into it gives with no gap stated, which the lowering widens.
_WELLS_BESIDE_CAPS_DIAGRAM = """top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]
layout(
    interface = interface(
        exports = [
            expose(port("vdd"), rail_u),
            expose(port("outn"), w_on),
            expose(port("vss"), ground),
            expose(port("inn"), w_gn),
            expose(port("outp"), w_op),
            expose(port("a1"), a1_pin),
            expose(port("a2"), a2_pin),
            expose(port("b1"), b1_pin),
            expose(port("b2"), b2_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                vss_col := column(net("vss")),
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vdd_col := column(net("vdd")),
            ],
            rows = [
                rail_u := rail(net("vdd"), contacts(upper), vdd_col),
                t_on := track(
                    w_on := wire(net("outn"), contacts(upper), to = "left"),
                ),
                upper := row("M1", sd = "up"),
                ground := rail(net("vss"), vss_col),
                t_gn := track(w_gn := wire(net("inn"), gate(lower), to = "left")),
                lower := row("M2", sd = "down"),
                t_op := track(
                    w_op := wire(net("outp"), contacts(lower), to = "left"),
                ),
                rail_l := rail(net("vdd"), contacts(lower), vdd_col),
            ],
            straps = [
                strap(net("outn"), contacts(upper), gate(upper)),
            ],
        ),
        frame(
            columns = [
                a1_pin := column(net("a1"), to = "top"),
                a2_pin := column(net("a2"), to = "bottom"),
                left_end(c1, tie, c2),
                right_end(c1, tie, c2),
                b1_pin := column(net("b1"), to = "top"),
                b2_pin := column(net("b2"), to = "bottom"),
            ],
            rows = [
                c1 := capacitors("C1", contacts = "right"),
                tie := rail(net("vss")),
                c2 := capacitors("C2", contacts = "right"),
            ],
            straps = [
                strap(net("a1"), a1_pin, contacts(c1), layer = top),
                strap(net("a2"), a2_pin, contacts(c2), layer = top),
                strap(net("b1"), contacts(c1), b1_pin, layer = top),
                strap(net("b2"), contacts(c2), b2_pin, layer = top),
            ],
        ),
    ],
    straps = [strap(net("vss"), ground, tie, layer = "m2")],
    statements = [least_gap(ground, lower, 5500), least_gap(upper, ground, 500), exclude_fill(c1, c2, why = "shared exclusion")],
)
"""

# The symmetric pair of capacitors on a symmetric pair of transistors of
# ledare/tests/capacitor_pairs_test's `one_frame`.
_PAIRS = """
ports([inp("inp"), inp("inn"), out("outp"), out("outn"), ground("vss")])

nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
capacitor("C1", "mim", a = net("outn"), b = net("vss"), w = 5000, l = 5000)
capacitor("C2", "mim", a = net("outp"), b = net("vss"), w = 5000, l = 5000)

intents([symmetric(part("M1"), part("M2")), symmetric(part("C1"), part("C2")), parasitic_symmetry()])
"""

pairs = schematic_script(
    "pairs",
    _PAIRS,
    parameters=CaseParameters,
    module=__name__,
)

# `one_frame` (C1 over M1 over a substrate tie over M2 over C2, under one
# mirror_y), its rows' gap below the lower transistors' rail pinned at
# 4.5 um, which is narrower than the gap below C1 as placed, where the
# stacking folds the capacitors' bound.
_ONE_FRAME_PINNED = """top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]

layout(
    interface = interface(
        exports = [
            expose(port("outn"), w_on),
            expose(port("inp"), w_gp),
            expose(port("vss"), ground),
            expose(port("inn"), w_gn),
            expose(port("outp"), w_op),
        ],
    ),
    frames = [
        frame(
            columns = [
                on_col := column(net("outn")),
                op_col := column(net("outp")),
                left_end(c1, rail_u, upper, ground, lower, rail_l, c2),
                right_end(c1, rail_u, upper, ground, lower, rail_l, c2),
                vss_col := column(net("vss")),
            ],
            rows = [
                c1 := capacitors("C1", contacts = "right"),
                rail_u := rail(net("vss"), contacts(upper), vss_col),
                t_on := track(
                    w_on := wire(net("outn"), on_col, contacts(upper), to = "left"),
                ),
                upper := row("M1", sd = "up"),
                t_gp := track(w_gp := wire(net("inp"), gate(upper), to = "left")),
                ground := rail(net("vss"), vss_col),
                t_gn := track(w_gn := wire(net("inn"), gate(lower), to = "left")),
                lower := row("M2", sd = "down"),
                t_op := track(
                    w_op := wire(net("outp"), op_col, contacts(lower), to = "left"),
                ),
                rail_l := rail(net("vss"), contacts(lower), vss_col),
                c2 := capacitors("C2", contacts = "right"),
            ],
            straps = [
                strap(net("outn"), on_col, contacts(c1), layer = top),
                strap(net("vss"), contacts(c1), vss_col, layer = top),
                strap(net("outp"), op_col, contacts(c2), layer = top),
                strap(net("vss"), contacts(c2), vss_col, layer = top),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    statements = [exact_gap(rail_l, c2, 4500)],
)
"""

cap_over_resistor = schematic_script(
    "cap_over_resistor",
    _CAP_OVER_RESISTOR,
    parameters=CaseParameters,
    module=__name__,
)


def _diagram(with_rail: bool, exclude: bool, rail_gap_nm: int | None = None) -> str:
    bands = "c1, tie, c2" if with_rail else "c1, c2"
    rows = (
        '                c1 := capacitors("C1", contacts = "right"),\n'
        '                tie := rail(net("vss")),\n'
        '                c2 := capacitors("C2", contacts = "right"),\n'
        if with_rail
        else '                c1 := capacitors("C1", contacts = "right"),\n'
        '                c2 := capacitors("C2", contacts = "right"),\n'
    )
    ports = [
        '            expose(port("a1"), a1_pin),\n',
        '            expose(port("a2"), a2_pin),\n',
        '            expose(port("b1"), b1_pin),\n',
        '            expose(port("b2"), b2_pin),\n',
    ]
    if with_rail:
        ports.append('            expose(port("vss"), tie),\n')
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
        "    interface = interface(\n"
        "        exports = [\n" + "".join(ports) + "        ],\n"
        "    ),\n"
        "    frames = [\n"
        "        frame(\n"
        "            columns = [\n"
        '                a1_pin := column(net("a1"), to = "top"),\n'
        '                a2_pin := column(net("a2"), to = "bottom"),\n'
        f"                left_end({bands}),\n"
        f"                right_end({bands}),\n"
        '                b1_pin := column(net("b1"), to = "top"),\n'
        '                b2_pin := column(net("b2"), to = "bottom"),\n'
        "            ],\n"
        "            rows = [\n"
        f"{rows}"
        "            ],\n"
        "            straps = [\n"
        '                strap(net("a1"), a1_pin, contacts(c1), layer = top),\n'
        '                strap(net("a2"), a2_pin, contacts(c2), layer = top),\n'
        '                strap(net("b1"), contacts(c1), b1_pin, layer = top),\n'
        '                strap(net("b2"), contacts(c2), b2_pin, layer = top),\n'
        "            ],\n"
        "        ),\n"
        "    ],\n"
        f"{statements}"
        ")\n"
    )


def _over_diagram(excluded_rows: str) -> str:
    return (
        'top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]\n'
        "\n"
        "layout(\n"
        "    interface = interface(\n"
        "        exports = [\n"
        '            expose(port("out"), out_pin),\n'
        '            expose(port("x"), x_pin),\n'
        '            expose(port("vss"), body),\n'
        "        ],\n"
        "    ),\n"
        "    frames = [\n"
        "        frame(\n"
        "            columns = [\n"
        '                out_pin := column(net("out"), to = "top"),\n'
        "                left_end(cc, rz, body),\n"
        "                right_end(cc, rz, body),\n"
        '                x_pin := column(net("x"), to = "top"),\n'
        "            ],\n"
        "            rows = [\n"
        '                cc := capacitors("CC", contacts = "left"),\n'
        '                rz := resistors("RZ", body := rail(net("vss")), tap = "down", turned = [part("RZ")]),\n'
        "            ],\n"
        "            straps = [\n"
        '                strap(net("out"), out_pin, contacts(cc), layer = top),\n'
        '                strap(net("z"), contacts(cc), contacts(rz), layer = top),\n'
        '                strap(net("x"), contacts(rz), x_pin),\n'
        "            ],\n"
        "        ),\n"
        "    ],\n"
        "    statements = [\n"
        f'        exclude_fill({excluded_rows}, why = "passive rows kept from the fill"),\n'
        "    ],\n"
        ")\n"
    )


def _runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _draw_text(
    name: str,
    schematic: Generator[CaseParameters],
    text: str,
) -> tuple[
    pdks.Pdk,
    Block,
    diagram_drawer.DrawnLayout,
]:
    pdk = pdk_testing.load(PDK)
    parameters = CaseParameters()
    block = schematic(parameters, pdk)
    programs = fixture_goldens.programs()
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / f"{name}.stk"
        path.write_text(text)
        stick = fixture_goldens.stick(
            path.name, f"{fixture_goldens.PACKAGE}:{name}", path
        )
        layout = diagram_drawer.DiagramLayout(schematic, stick, programs)
        drawn = layout.drawn(parameters, pdk)
    return pdk, block, drawn


def _draw(
    name: str, with_rail: bool, exclude: bool, rail_gap_nm: int | None = None
) -> tuple[
    pdks.Pdk,
    Block,
    diagram_drawer.DrawnLayout,
]:
    schematic = two_caps_with_rail if with_rail else two_caps
    return _draw_text(
        name,
        schematic,
        _diagram(with_rail=with_rail, exclude=exclude, rail_gap_nm=rail_gap_nm),
    )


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


def _gaps(rows: placed_pb2.Rows) -> dict[str, int]:
    """Each gap between two neighbouring rows, by the upper's and the
    lower's names, from the lower's envelope's top to the upper's bottom."""
    return {
        f"{a.name}-{b.name}": a.envelope.y0 - b.envelope.y1
        for a, b in zip(rows.rows, rows.rows[1:])
    }


def _rects(cell: Cell, layer: str) -> list[Rect]:
    return sorted(
        (s.rect for s in cell.shapes if s.layer == layer),
        key=lambda r: (r.x0, r.y0, r.x1, r.y1),
    )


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
        reference_netlist.netlist(block.package, dummies.by_module(cell), pdk)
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
        # Without `exclude_fill` and with a substrate tie between the two
        # capacitor rows, which shares no layer and no rule with them: the
        # stacking keeps a passive row's rules from the rows beyond its
        # neighbour (rows/stacking.rs's `beyond_passives`), so on gf180mcuD
        # the two rows' NDMY stand DE.4's 20 um apart, as two neighbouring
        # rows' do, where the tie alone left them 0.38 um apart, which
        # `finish` refused; on sky130A, which draws no NDMY, the bottom
        # plates stand the plates' 1.2 um apart, where 0.32 um broke capm.2a,
        # capm.2b and m3.3cd. DRC and LVS pass on both.
        pdk, block, drawn = _draw("rail_plain", with_rail=True, exclude=False)
        _check_drc_and_lvs("rail_plain", pdk, block, drawn.cell)
        tops, bottoms = _plates(drawn)
        self.assertEqual((len(tops), len(bottoms)), (2, 2))
        boxes = _row_boxes(drawn)
        self.assertTrue(
            bottoms[0].y1 <= boxes["tie"].y0 and boxes["tie"].y1 <= bottoms[1].y0
        )
        rules = pdk.descriptor.layout
        (capacitor,) = rules.capacitors
        for layer in rules.stated_fill_exclusions:
            self.assertEqual(_rects(drawn.cell, layer), [])
        if rules.fill_exclusion:
            space = drawn.tech.layer(rules.fill_exclusion).min_space_nm
            self.assertEqual(_vertical_gap(bottoms[0], bottoms[1]), space)
            self.assertEqual(
                _rects(drawn.cell, rules.fill_exclusion),
                sorted(bottoms, key=lambda r: (r.x0, r.y0, r.x1, r.y1)),
            )
        else:
            self.assertEqual(_vertical_gap(bottoms[0], bottoms[1]), capacitor.space_nm)

    def test_with_rail_between_with_exclude_fill(self) -> None:
        # With `exclude_fill(c1, c2)` over the bare `[c1, tie, c2]` frame,
        # no gap stated: the stacking keeps the plates' 1.2 um between the
        # bottom plates across the tie (MIMTM.1; capm.2a, capm.2b, m3.3cd),
        # and no fill exclusion's space, which the statement merges over the
        # rows and the tie between them; DRC and LVS pass on both PDKs.
        pdk, block, drawn = _draw("rail_excluded", with_rail=True, exclude=True)
        _check_drc_and_lvs("rail_excluded", pdk, block, drawn.cell)
        tops, bottoms = _plates(drawn)
        self.assertEqual((len(tops), len(bottoms)), (2, 2))
        rules = pdk.descriptor.layout
        (capacitor,) = rules.capacitors
        self.assertEqual(_vertical_gap(bottoms[0], bottoms[1]), capacitor.space_nm)
        boxes = _row_boxes(drawn)
        expected_box = Rect.bounding([boxes["c1"], boxes["c2"]])
        self.assertTrue(
            expected_box.y0 <= boxes["tie"].y0 and boxes["tie"].y1 <= expected_box.y1
        )
        if rules.fill_exclusion:
            self.assertIn(expected_box, _rects(drawn.cell, rules.fill_exclusion))
        self.assertTrue(rules.stated_fill_exclusions)
        for layer in rules.stated_fill_exclusions:
            with self.subTest(layer=layer):
                self.assertEqual(_rects(drawn.cell, layer), [expected_box])

    def test_with_rail_between_spaced_with_exclude_fill(self) -> None:
        # With explicit `least_gap` around the rail keeping the two MIM bottom
        # plates at least 1.2 um apart (still well within 20 um), `[c1, tie, c2]`
        # under `exclude_fill(c1, c2)` draws with the stated exclusion spanning
        # both rows and the rail between them top to bottom, and passes DRC (0
        # violations) and LVS on both PDKs. The box is the two capacitors'
        # bounding box, so across it ends where they do: the rail reaches left
        # of it, by 0.46 um on gf180mcuD and 0.55 um on sky130A.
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

    def test_with_rail_between_spaced_without_exclude_fill(self) -> None:
        # Spaced control without `exclude_fill` on a PDK with no intrinsic
        # bottom-plate fill exclusion (sky130A): passes DRC and LVS with no
        # waffle drops drawn.
        pdk = pdk_testing.load(PDK)
        if pdk.descriptor.layout.fill_exclusion:
            self.skipTest(
                f"{PDK} carries {pdk.descriptor.layout.fill_exclusion} on MIM bottom plates"
            )
        pdk, block, drawn = _draw(
            "rail_spaced_plain", with_rail=True, exclude=False, rail_gap_nm=500
        )
        _check_drc_and_lvs("rail_spaced_plain", pdk, block, drawn.cell)
        for layer in pdk.descriptor.layout.stated_fill_exclusions:
            self.assertEqual(_rects(drawn.cell, layer), [])

    def test_wells_beyond_a_tie_between_capacitors_draw_with_a_gap_pinned(
        self,
    ) -> None:
        # The capacitors' bound beyond their neighbours raises C1 on
        # gf180mcuD, where their NDMY keep 20 um. With no gap stated, the
        # stacking would keep M1's well its space from M2's beyond the tie and
        # fold it into the gap above the tie, which the layout pins at 0.5 um
        # where the stated gap below holds the wells' space: a least of that
        # gap with the fold would ask the pin for more than the rows as placed
        # give it. The rows as placed hold every floor and bound that the
        # lowering takes, so the layout draws, through DRC and LVS, its
        # pinned gap where the rules placed it.
        if PDK != "gf180mcuD":
            self.skipTest("sky130A's plates' 1.2 um raise no row here")
        pdk, block, drawn = _draw_text(
            "wells_between_caps", wells_between_caps, _WELLS_BETWEEN_CAPS_DIAGRAM
        )
        _check_drc_and_lvs("wells_between_caps", pdk, block, drawn.cell)
        assert drawn.lowered_rows is not None and drawn.placed is not None
        placed = _gaps(drawn.placed.rows)
        lowered = _gaps(drawn.lowered_rows)
        self.assertEqual(lowered["upper-ground"], placed["upper-ground"])
        self.assertGreaterEqual(lowered["ground-lower"], 5500)

    def test_a_pinned_gaps_image_holds_the_capacitors_bound_with_the_rows_between(
        self,
    ) -> None:
        # On gf180mcuD the capacitors' NDMY keep 20 um beyond their
        # neighbours, which the placement folds into the gap below C1. The
        # layout pins the gap below the lower rail at 4.5 um; Stick's check
        # of pinned images compares the gap below C1's least, not its place,
        # and the lowering keeps the bound itself: both stand 4.5 um, the
        # transistors' gaps widening to hold the 20 um, through DRC and LVS.
        if PDK != "gf180mcuD":
            self.skipTest("sky130A draws no NDMY, whose space folds here")
        pdk, block, drawn = _draw_text("one_frame_pinned", pairs, _ONE_FRAME_PINNED)
        _check_drc_and_lvs("one_frame_pinned", pdk, block, drawn.cell)
        assert drawn.lowered_rows is not None
        lowered = _gaps(drawn.lowered_rows)
        self.assertEqual((lowered["c1-rail_u"], lowered["rail_l-c2"]), (4500, 4500))
        boxes = _row_boxes(drawn)
        self.assertGreaterEqual(boxes["c1"].y0 - boxes["c2"].y1, 20_000)

    def test_a_well_beside_a_frame_of_capacitors_draws_as_on_main(self) -> None:
        # The capacitors' bound beyond their tie, given in their frame, keeps
        # nothing of the wells' frame beside it: its gap above the tie,
        # placed under its least, is held as it is where no bound is given,
        # and the lowering widens it, through DRC and LVS.
        if PDK != "gf180mcuD":
            self.skipTest("sky130A's plates' 1.2 um raise no row here")
        pdk, block, drawn = _draw_text(
            "wells_beside_caps", wells_beside_caps, _WELLS_BESIDE_CAPS_DIAGRAM
        )
        _check_drc_and_lvs("wells_beside_caps", pdk, block, drawn.cell)
        assert drawn.lowered_rows is not None and drawn.placed is not None
        placed = _gaps(drawn.placed.rows)
        lowered = _gaps(drawn.lowered_rows)
        self.assertEqual(placed["upper-ground"], 500)
        self.assertGreater(lowered["upper-ground"], 500)
        self.assertEqual(
            [b.upper for b in drawn.placed.rows.beyond], ["c1"], "the capacitors' bound"
        )

    def test_crowded_fill_exclusion_is_refused_and_merged_passes(self) -> None:
        # A resistor row directly under a MIM capacitor row: during row
        # placement the resistor carries no NDMY, so the stacking keeps no fill
        # space between the two rows and places them 0.420 um apart on
        # gf180mcuD, `rz` to `cc`'s bottom plate, which the lowering widens to
        # 0.835 um: far under 20 um either way, by construction. On gf180mcuD,
        # excluding `rz` alone places its stated NDMY within 20 um of `cc`'s
        # bottom plate's NDMY and `finish` refuses it; naming both `cc` and `rz`
        # together merges their exclusion into one box and passes DRC and LVS
        # on both PDKs.
        pdk = pdk_testing.load(PDK)
        rules = pdk.descriptor.layout
        if rules.fill_exclusion:
            with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                _draw_text("over_rz_only", cap_over_resistor, _over_diagram("rz"))
            self.assertEqual(
                raised.exception.stage, DrawFailure.FINISH, str(raised.exception)
            )
            message = str(raised.exception)
            self.assertIn(rules.fill_exclusion, message)
            self.assertIn("face each other", message)
            self.assertIn("20 um", message)

        pdk, block, drawn = _draw_text(
            "over_both", cap_over_resistor, _over_diagram("cc, rz")
        )
        _check_drc_and_lvs("over_both", pdk, block, drawn.cell)
        boxes = _row_boxes(drawn)
        expected_box = Rect.bounding([boxes["cc"], boxes["rz"]])
        if rules.fill_exclusion:
            self.assertIn(expected_box, _rects(drawn.cell, rules.fill_exclusion))
        self.assertTrue(rules.stated_fill_exclusions)
        for layer in rules.stated_fill_exclusions:
            with self.subTest(layer=layer):
                self.assertEqual(_rects(drawn.cell, layer), [expected_box])


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
