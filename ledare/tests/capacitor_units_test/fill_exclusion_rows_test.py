# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Acceptance tests for row-named fill exclusions on gf180mcuD
(docs/proposals/done/parallel_passives.md, step 2b):

- A single capacitor split across two `exclude_fill` statements keeps 20 um
  (DE.4) between the two groups' rows without a pinned gap — both when
  neighbours and when separated by a row of cells — and passes DRC and LVS.
- Refused, each naming both:
  * a statement over the first and third passive rows where another names the
    second, at the statement (before drawing), in both a procedural script and
    a stick diagram;
  * a statement of passive rows above and below a row of placed blocks that
    state exclusions of their own which it doesn't name, at `finish`;
  * two statements each naming a row of each of two frames side by side,
    whose boxes would cross the gap, at the script's `place_rows` (the rows'
    placement keeps a statement's members in one frame), before `finish`,
    which refused their overlap before.
- Accepted (each through DRC and LVS):
  * a statement over two rows of one capacitor either side of a substrate tie;
  * a statement of a placed block and a passive row, drawing one merged box;
  * a statement of two rows of placed blocks far enough apart that it draws no
    bridge between them, with another statement's passive row between them;
  * a mixed statement of a placed block and a passive row whose box clears an
    intervening statement's passive row horizontally (not refused early by the
    host, and accepted by `finish`).
- A stick diagram and a procedural script that state the same passive rows draw
  the same fill exclusions (merged and split), both through DRC and LVS.

    fill_exclusion_rows_test --host=<rlocation> --draw=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --descriptors=<rlocation>
        --two-bit-cells=<rlocation> --magic=<rlocation> --netgen=<rlocation>
"""

from __future__ import annotations

import argparse
import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare import units
from ledare.layout import cell_pb2, dummies, gds, reference_netlist
from ledare.layout.cell import Cell
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.geometry import Rect
from ledare.layout.procedural.script_layout import ScriptError
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Generator
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from third_party.python import sharded_unittest

_PDK = "gf180mcuD"
_TWO_BIT_LABEL = "//ledare/tests/capacitor_units_test:two_bit"
_TWO_BIT_GENERATOR = block_lib.load(_TWO_BIT_LABEL).generator


class _Files:
    """Runfile paths supplied by the BUILD target's arguments."""

    host: Path
    draw: Path
    stick_declarations: Path
    stick_expand: Path
    pdk_descriptors: Path
    descriptors: Path
    two_bit_cells: Path
    magic: Path
    netgen: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _two_bit_child(_params: UnitsParameters, pdk: pdks.Pdk) -> Block:
    """The `:two_bit` child block at its gf180mcuD fixture parameters."""
    return _TWO_BIT_GENERATOR(
        UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 CD",
            lower="C0 C1",
            channel=units.nm(4800),
        ),
        pdk,
    )


def _two_bit_children() -> ChildCells:
    library = cell_pb2.Library.FromString(_Files.two_bit_cells.read_bytes())
    return ChildCells([ChildCell.of_library(library, _TWO_BIT_LABEL, field="two_bit")])


_TINY_CELL = schematic_script(
    "tiny_cell",
    """
    ports([inout("d"), inp("g"), ground("vss")])
    nmos("M1", "core", d = net("d"), g = net("g"), s = net("vss"), b = net("vss"), w = 1000, l = 280)
    """,
    parameters=UnitsParameters,
    module=__name__,
)

_TINY_CELL_SCRIPT = """
def layout():
    m = row("m", "M1", sd = "down")
    place_rows([m, rail("tie", net("vss"))])
    [g] = gate(m, net("g"))
    [d] = contacts(m, net("d"))
    [s] = contacts(m, net("vss"))
    segment("s_tie", s, route_point("tie.s", source = "tie.rail"), layer = "m1", direction = "down")
    g_reach = access("g_reach", g, layer = "m3", side = "up")
    d_reach = access("d_reach", d, layer = "m3", side = "down")
    vss_via = via("vss_via", bottom = "m1", top = "m3")
    segment("vss_on", route_point("tie.end", source = "tie.rail"), vss_via, layer = "m1", direction = "right", continues = True)
    g_col = segment("g_col", g_reach.landing, boundary("g_top", layer = "m3", side = "top"), layer = "m3", direction = "up")
    d_col = segment("d_col", d_reach.landing, boundary("d_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down")
    vss_col = segment("vss_col", vss_via, boundary("vss_top", layer = "m3", side = "top"), layer = "m3", direction = "up")
    return interface(exports = [expose(port("g"), g_col), expose(port("d"), d_col), expose(port("vss"), vss_col)])
"""


def _tiny_cell_child(params: UnitsParameters, pdk: pdks.Pdk) -> Block:
    return _TINY_CELL(params, pdk)


_SPLIT_ACROSS_CELLS = schematic_script(
    "split_across_cells",
    """
    ports([inout("top"), inout("b1"), inout("cell_d"), inp("cell_g"), ground("vss")])
    capacitor("C1", "mim", a = net("top"), b = net("b1"), w = 5000, l = 5000, multiplier = 2)
    instance("XCELL", child("tiny_cell"), d = net("cell_d"), g = net("cell_g"), vss = net("vss"))
    """,
    parameters=UnitsParameters,
    children={"tiny_cell": _tiny_cell_child},
    module=__name__,
)

_MIXED_CLEARING_MIDDLE = schematic_script(
    "mixed_clearing_middle",
    """
    ports([
        inout("a1"), inout("b1"),
        inout("a2"), inout("b2"),
        inout("x_top"), inout("x_b0"), inout("x_b1"), inout("x_bd"),
        ground("vss"),
    ])
    capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 5000, l = 5000)
    capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 5000, l = 5000)
    instance(
        "X1",
        child("two_bit"),
        top = net("x_top"),
        b0 = net("x_b0"),
        b1 = net("x_b1"),
        bd = net("x_bd"),
        vss = net("vss"),
    )
    """,
    parameters=UnitsParameters,
    children={"two_bit": _two_bit_child},
    module=__name__,
)


_ONE_CAP_TWO_UNITS = schematic_script(
    "one_cap_two_units",
    """
    ports([inout("top"), inout("b1"), ground("vss", no_connect = True)])
    capacitor("C1", "mim", a = net("top"), b = net("b1"), w = 5000, l = 5000, multiplier = 2)
    """,
    parameters=UnitsParameters,
    module=__name__,
)

_ONE_CAP_THREE_UNITS = schematic_script(
    "one_cap_three_units",
    """
    ports([inout("top"), inout("b1"), ground("vss", no_connect = True)])
    capacitor("C1", "mim", a = net("top"), b = net("b1"), w = 5000, l = 5000, multiplier = 3)
    """,
    parameters=UnitsParameters,
    module=__name__,
)

_THREE_CAPS = schematic_script(
    "three_caps",
    """
    ports([
        inout("a1"), inout("b1"),
        inout("a2"), inout("b2"),
        inout("a3"), inout("b3"),
    ])
    capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 5000, l = 5000)
    capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 5000, l = 5000)
    capacitor("C3", "mim", a = net("a3"), b = net("b3"), w = 5000, l = 5000)
    """,
    parameters=UnitsParameters,
    module=__name__,
)

_FOUR_CAPS = schematic_script(
    "four_caps",
    """
    ports([
        inout("a1"), inout("b1"),
        inout("a2"), inout("b2"),
        inout("a3"), inout("b3"),
        inout("a4"), inout("b4"),
    ])
    capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 5000, l = 5000)
    capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 5000, l = 5000)
    capacitor("C3", "mim", a = net("a3"), b = net("b3"), w = 5000, l = 5000)
    capacitor("C4", "mim", a = net("a4"), b = net("b4"), w = 5000, l = 5000)
    """,
    parameters=UnitsParameters,
    module=__name__,
)

_TWO_CAPS = schematic_script(
    "two_caps",
    """
    ports([inout("a1"), inout("b1"), inout("a2"), inout("b2")])
    capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 6000, l = 5000)
    capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 6000, l = 5000)
    """,
    parameters=UnitsParameters,
    module=__name__,
)

_CAPS_AROUND_BLOCK = schematic_script(
    "caps_around_block",
    """
    ports([
        inout("a1"), inout("b1"),
        inout("a2"), inout("b2"),
        inout("x_top"), inout("x_b0"), inout("x_b1"), inout("x_bd"),
        ground("vss"),
    ])
    capacitor("C1", "mim", a = net("a1"), b = net("b1"), w = 5000, l = 5000)
    capacitor("C2", "mim", a = net("a2"), b = net("b2"), w = 5000, l = 5000)
    instance(
        "X1",
        child("two_bit"),
        top = net("x_top"),
        b0 = net("x_b0"),
        b1 = net("x_b1"),
        bd = net("x_bd"),
        vss = net("vss"),
    )
    """,
    parameters=UnitsParameters,
    children={"two_bit": _two_bit_child},
    module=__name__,
)

_CAP_OVER_BLOCK = schematic_script(
    "cap_over_block",
    """
    ports([
        inout("cap_a"), inout("cap_b"),
        inout("x_top"), inout("x_b0"), inout("x_b1"), inout("x_bd"),
        ground("vss"),
    ])
    capacitor("C1", "mim", a = net("cap_a"), b = net("cap_b"), w = 5000, l = 5000)
    instance(
        "X1",
        child("two_bit"),
        top = net("x_top"),
        b0 = net("x_b0"),
        b1 = net("x_b1"),
        bd = net("x_bd"),
        vss = net("vss"),
    )
    """,
    parameters=UnitsParameters,
    children={"two_bit": _two_bit_child},
    module=__name__,
)

_BLOCKS_AROUND_CAP = schematic_script(
    "blocks_around_cap",
    """
    ports([
        inout("cap_a"), inout("cap_b"),
        inout("x1_top"), inout("x1_b0"), inout("x1_b1"), inout("x1_bd"),
        inout("x2_top"), inout("x2_b0"), inout("x2_b1"), inout("x2_bd"),
        ground("vss"),
    ])
    capacitor("C1", "mim", a = net("cap_a"), b = net("cap_b"), w = 5000, l = 5000)
    instance(
        "X1",
        child("two_bit"),
        top = net("x1_top"),
        b0 = net("x1_b0"),
        b1 = net("x1_b1"),
        bd = net("x1_bd"),
        vss = net("vss"),
    )
    instance(
        "X2",
        child("two_bit"),
        top = net("x2_top"),
        b0 = net("x2_b0"),
        b1 = net("x2_b1"),
        bd = net("x2_bd"),
        vss = net("vss"),
    )
    """,
    parameters=UnitsParameters,
    children={"two_bit": _two_bit_child},
    module=__name__,
)


def _default_params() -> UnitsParameters:
    return UnitsParameters(unit_width=units.um(5), unit_length=units.um(5))


def _draw_script(
    name: str,
    schematic: Generator[UnitsParameters],
    text: str,
    children: ChildCells | None = None,
) -> tuple[pdks.Pdk, Block, diagram_drawer.DrawnLayout]:
    pdk = pdk_testing.load(_PDK)
    params = _default_params()
    blk = schematic(params, pdk)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / f"{name}.stk.star"
        path.write_text(text)
        layout = script_drawer.ScriptLayout(
            schematic,
            diagram.Diagram(
                path,
                _Files.descriptors,
                (_PDK,),
                f"//ledare/tests/capacitor_units_test:{name}",
                script=True,
            ),
            _Files.host,
            draw_program=_Files.draw,
        )
        drawn = layout.drawn(params, pdk, children)
    return pdk, blk, drawn


def _draw_diagram(
    name: str,
    schematic: Generator[UnitsParameters],
    text: str,
    children: ChildCells | None = None,
) -> tuple[pdks.Pdk, Block, diagram_drawer.DrawnLayout]:
    pdk = pdk_testing.load(_PDK)
    params = _default_params()
    blk = schematic(params, pdk)
    programs = diagram.Programs(
        declarations=_Files.stick_declarations,
        expand=_Files.stick_expand,
        pdk_descriptors=_Files.pdk_descriptors,
        draw=_Files.draw,
    )
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / f"{name}.stk"
        path.write_text(text)
        stick = diagram.Diagram(
            path,
            _Files.descriptors,
            (_PDK,),
            f"//ledare/tests/capacitor_units_test:{name}",
        )
        layout = diagram_drawer.DiagramLayout(schematic, stick, programs)
        drawn = layout.drawn(params, pdk, children)
    return pdk, blk, drawn


def _rects(cell: Cell, layer: str) -> list[Rect]:
    return sorted(
        (s.rect for s in cell.shapes if s.layer == layer),
        key=lambda r: (r.x0, r.y0, r.x1, r.y1),
    )


def _check_drc_and_lvs(name: str, pdk: pdks.Pdk, blk: Block, cell: Cell) -> None:
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    directory = root / f"{_PDK}_{name}"
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(cell, Tech(pdk), drawing)
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    assert drc.violations == 0, f"{name} on {_PDK} failed DRC:\n{drc}"
    spice = directory / "schematic.spice"
    spice.write_text(
        reference_netlist.netlist(blk.package, dummies.by_module(cell), pdk)
    )
    lvs = lvs_check.lvs_report(
        _Files.magic,
        _Files.netgen,
        pdk,
        drawing,
        spice,
        directory / "lvs",
    )
    assert lvs.netlists_match and lvs.properties_match, (
        f"{name} on {_PDK} failed LVS:\n{lvs}"
    )


def _two_unit_rows_script(rail_between: bool, split: bool) -> str:
    """Two single-unit rows of `C1` with a substrate tie below or between them."""
    if split:
        exclusions = (
            '    exclude_fill(upper, why = "upper row group")\n'
            '    exclude_fill(lower, why = "lower row group")\n'
        )
    else:
        exclusions = (
            '    exclude_fill(upper, lower, why = "both rows of C1 over the tie")\n'
        )
    if rail_between:
        rows = "[upper, tie, lower]"
        upper_below = "[bound(tie)]"
        lower_below = "[]"
    else:
        rows = "[upper, lower, tie]"
        upper_below = "[bound(lower)]"
        lower_below = "[bound(tie)]"
    return f"""
plate = "m4"
above_plate = "m5"
column = "m3"

def _column(net, stops):
    points = [boundary(net + "_column.bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(net + "_column.top", layer = column, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_column.%d" % (net, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
        )
    return piece

def _channel(row, below):
    foot = contacts(row, net("b1"))[0]
    landing = via(row.name + ".b1.via", bottom = plate, top = above_plate)
    segment(row.name + ".b1.stub", foot, landing, layer = plate, direction = "down")
    drop = via(row.name + ".b1.drop", bottom = column, top = above_plate)
    track = segment(row.name + ".b1.track", landing, drop, layer = above_plate, direction = "right")
    top_to_bottom(bound(row), track, name = row.name + ".b1.held")
    top_to_bottom(name = row.name + ".channel", *([bound(row), track] + below))
    return drop

def _top(row):
    pad = contacts(row, net("top"))[0]
    drop = via(row.name + ".top.drop", bottom = column, top = above_plate)
    segment(row.name + ".top.run", drop, pad, layer = above_plate, direction = "right")
    return drop

def layout():
    upper = capacitor_units("upper", "C1", legs = "down")
    lower = capacitor_units("lower", "C1", legs = "down")
    tie = rail("tie", net("vss"))
{exclusions}    place_rows({rows})

    upper_drop = _channel(upper, {upper_below})
    lower_drop = _channel(lower, {lower_below})

    top_col = _column("top", [_top(lower), _top(upper)])
    left_to_right(top_col, bound(upper), name = "top.upper")
    left_to_right(top_col, bound(lower), name = "top.lower")

    b1_col = _column("b1", [lower_drop, upper_drop])
    rail_end = route_point("tie.end", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column)
    segment("vss.rail", rail_end, vss_drop, layer = "m1", direction = "right", continues = True)
    vss_col = _column("vss", [vss_drop])
    left_to_right(bound(upper), b1_col, vss_col, name = "cols.upper")
    left_to_right(bound(lower), b1_col, name = "cols.lower")
    return interface(exports = [expose(port("top"), run(top_col)), expose(port("b1"), run(b1_col)), expose(port("vss"), run(vss_col))])
"""


def _two_caps_diagram(split: bool) -> str:
    if split:
        statements = (
            '        exclude_fill(c1, why = "first capacitor row"),\n'
            '        exclude_fill(c2, why = "second capacitor row"),\n'
        )
    else:
        statements = (
            '        exclude_fill(c1, c2, why = "both capacitor rows together"),\n'
        )
    return (
        "layout(\n"
        "    interface = interface(\n"
        "        exports = [\n"
        '            expose(port("a1"), a1_pin),\n'
        '            expose(port("a2"), a2_pin),\n'
        '            expose(port("b1"), b1_pin),\n'
        '            expose(port("b2"), b2_pin),\n'
        "        ],\n"
        "    ),\n"
        "    frames = [\n"
        "        frame(\n"
        "            columns = [\n"
        '                a1_pin := column(net("a1"), to = "top"),\n'
        '                a2_pin := column(net("a2"), to = "bottom"),\n'
        "                left_end(c1, c2),\n"
        "                right_end(c1, c2),\n"
        '                b1_pin := column(net("b1"), to = "top"),\n'
        '                b2_pin := column(net("b2"), to = "bottom"),\n'
        "            ],\n"
        "            rows = [\n"
        '                c1 := capacitors("C1", contacts = "right"),\n'
        '                c2 := capacitors("C2", contacts = "right"),\n'
        "            ],\n"
        "            straps = [\n"
        '                strap(net("a1"), a1_pin, contacts(c1), layer = "m5"),\n'
        '                strap(net("a2"), a2_pin, contacts(c2), layer = "m5"),\n'
        '                strap(net("b1"), contacts(c1), b1_pin, layer = "m5"),\n'
        '                strap(net("b2"), contacts(c2), b2_pin, layer = "m5"),\n'
        "            ],\n"
        "        ),\n"
        "    ],\n"
        "    statements = [\n"
        f"{statements}"
        "    ],\n"
        ")\n"
    )


def _two_caps_script(split: bool) -> str:
    if split:
        statements = (
            '    exclude_fill(c1, why = "first capacitor row")\n'
            '    exclude_fill(c2, why = "second capacitor row")\n'
        )
    else:
        statements = '    exclude_fill(c1, c2, why = "both capacitor rows together")\n'
    return (
        "def layout():\n"
        '    c1 = capacitors("c1", "C1", contacts = "right")\n'
        '    c2 = capacitors("c2", "C2", contacts = "right")\n'
        f"{statements}"
        "    place_rows([c1, c2])\n"
        "    return interface(exports = [\n"
        '        expose(port("a1"), contacts(c1, net("a1"))[0]),\n'
        '        expose(port("b1"), contacts(c1, net("b1"))[0]),\n'
        '        expose(port("a2"), contacts(c2, net("a2"))[0]),\n'
        '        expose(port("b2"), contacts(c2, net("b2"))[0]),\n'
        "    ])\n"
    )


class FillExclusionRowsTest(unittest.TestCase):
    def test_split_capacitor_keeps_20um_between_statements(self) -> None:
        pdk, blk, drawn = _draw_script(
            "split_cap",
            _ONE_CAP_TWO_UNITS,
            _two_unit_rows_script(rail_between=False, split=True),
        )
        (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
        boxes = sorted(_rects(drawn.cell, pmndmy), key=lambda r: r.y0)
        self.assertEqual(len(boxes), 2, boxes)
        gap_nm = boxes[1].y0 - boxes[0].y1
        self.assertEqual(gap_nm, 20_000, boxes)
        _check_drc_and_lvs("split_cap", pdk, blk, drawn.cell)

    def test_interleaved_passive_rows_refused_at_statement(self) -> None:
        # Procedural script: both statement orders stop at the host before draw.
        for order, calls in (
            (
                "outer_first",
                '    exclude_fill(r0, r2, why = "outer rows")\n'
                '    exclude_fill(r1, why = "middle row")\n',
            ),
            (
                "middle_first",
                '    exclude_fill(r1, why = "middle row")\n'
                '    exclude_fill(r0, r2, why = "outer rows")\n',
            ),
        ):
            script = (
                "def layout():\n"
                '    r0 = capacitor_units("r0", "C1", legs = "down")\n'
                '    r1 = capacitor_units("r1", "C1", legs = "down")\n'
                '    r2 = capacitor_units("r2", "C1", legs = "down")\n'
                f"{calls}"
                "    place_rows([r0, r1, r2])\n"
            )
            with self.subTest(format="script", order=order):
                with self.assertRaises(ScriptError) as raised:
                    _draw_script(
                        f"interleaved_script_{order}", _ONE_CAP_THREE_UNITS, script
                    )
                words = str(raised.exception)
                self.assertIn("r0", words)
                self.assertIn("r2", words)
                self.assertIn("r1", words)

        # Stick diagram: both statement orders stop at the front end before draw.
        for order, calls in (
            (
                "outer_first",
                '        exclude_fill(c1, c3, why = "outer rows"),\n'
                '        exclude_fill(c2, why = "middle row"),\n',
            ),
            (
                "middle_first",
                '        exclude_fill(c2, why = "middle row"),\n'
                '        exclude_fill(c1, c3, why = "outer rows"),\n',
            ),
        ):
            stk = (
                "layout(\n"
                "    frames = [\n"
                "        frame(\n"
                "            columns = [\n"
                "                left_end(c1, c2, c3),\n"
                "                right_end(c1, c2, c3),\n"
                "            ],\n"
                "            rows = [\n"
                '                c1 := capacitors("C1", contacts = "right"),\n'
                '                c2 := capacitors("C2", contacts = "right"),\n'
                '                c3 := capacitors("C3", contacts = "right"),\n'
                "            ],\n"
                "        ),\n"
                "    ],\n"
                "    statements = [\n"
                f"{calls}"
                "    ],\n"
                ")\n"
            )
            with self.subTest(format="diagram", order=order):
                with self.assertRaises(diagram.DiagramError) as raised:
                    _draw_diagram(f"interleaved_diagram_{order}", _THREE_CAPS, stk)
                self.assertEqual(raised.exception.stage, "declarations")
                words = str(raised.exception)
                self.assertIn("c1", words)
                self.assertIn("c3", words)
                self.assertIn("c2", words)

    def test_passive_rows_over_and_under_unnamed_block_refused_at_finish(self) -> None:
        script = """
def layout():
    upper = capacitors("upper", "C1", contacts = "right")
    mid = cell("mid", part("X1"))
    lower = capacitors("lower", "C2", contacts = "right")
    exclude_fill(upper, lower, why = "outer capacitor rows")
    place_rows([upper, mid, lower])
    return interface(exports = [
        expose(port("a1"), contacts(upper, net("a1"))[0]),
        expose(port("b1"), contacts(upper, net("b1"))[0]),
        expose(port("a2"), contacts(lower, net("a2"))[0]),
        expose(port("b2"), contacts(lower, net("b2"))[0]),
    ] + [expose(port(signal), contacts(mid, net(signal))[0]) for signal in ["x_top", "x_b0", "x_b1", "x_bd", "vss"]])
"""
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _draw_script(
                "over_unnamed_block",
                _CAPS_AROUND_BLOCK,
                script,
                children=_two_bit_children(),
            )
        self.assertEqual(raised.exception.stage, DrawFailure.FINISH)
        words = str(raised.exception)
        self.assertIn("upper", words)
        self.assertIn("lower", words)
        self.assertIn("X1", words)

    def test_side_by_side_frames_exclusions_across_frames_refused_at_placement(
        self,
    ) -> None:
        # Two statements that each name a row of each frame, whose boxes
        # would cross each other across the frames' gap: `finish` refused
        # their overlap before, and the rows' placement now refuses the first
        # before it places a row, as a statement's members stand in one frame
        # of frames side by side (decisions/layout_library.md, "Frames side
        # by side keep each `exclude_fill`'s members in one frame, ...").
        # `finish` still refuses a statement's box over an unnamed block's
        # stated exclusion (above), and the declarations two statements'
        # passive rows interleaved in one frame (above).
        script = """
def layout():
    l0 = capacitors("l0", "C1", contacts = "left")
    l1 = capacitors("l1", "C2", contacts = "left")
    left = frame(
        "left",
        [
            l0,
            l1,
        ],
    )
    r0 = capacitors("r0", "C3", contacts = "right")
    r1 = capacitors("r1", "C4", contacts = "right")
    right = frame(
        "right",
        [
            r0,
            r1,
        ],
    )
    exclude_fill(l0, r1, why = "first diagonal")
    exclude_fill(r0, l1, why = "second diagonal")
    place_rows([left, right], align = "bottom")
    return interface(exports = [
        expose(port("a1"), contacts(l0, net("a1"))[0]),
        expose(port("b1"), contacts(l0, net("b1"))[0]),
        expose(port("a2"), contacts(l1, net("a2"))[0]),
        expose(port("b2"), contacts(l1, net("b2"))[0]),
        expose(port("a3"), contacts(r0, net("a3"))[0]),
        expose(port("b3"), contacts(r0, net("b3"))[0]),
        expose(port("a4"), contacts(r1, net("a4"))[0]),
        expose(port("b4"), contacts(r1, net("b4"))[0]),
    ])
"""
        with self.assertRaises(ScriptError) as raised:
            _draw_script("overlapping_frames", _FOUR_CAPS, script)
        self.assertIn(
            "overlapping_frames.stk.star:23:5: place_frames: an `exclude_fill` of 'l0', "
            "'r1' has members in frames 'left' "
            "and 'right', but a statement's members stand in one frame of frames side by "
            "side: the fill exclusion that it draws over them would join the frames "
            "across their gaps, which the routing moves; state one `exclude_fill` for "
            "each frame",
            str(raised.exception),
        )

    def test_capacitor_rows_either_side_of_rail_accepted(self) -> None:
        pdk, blk, drawn = _draw_script(
            "cap_across_rail",
            _ONE_CAP_TWO_UNITS,
            _two_unit_rows_script(rail_between=True, split=False),
        )
        (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
        boxes = _rects(drawn.cell, pmndmy)
        self.assertEqual(len(boxes), 1, boxes)
        _check_drc_and_lvs("cap_across_rail", pdk, blk, drawn.cell)

    def test_block_and_passive_row_one_box_accepted(self) -> None:
        script = """
def layout():
    cap_row = capacitors("cap_row", "C1", contacts = "right")
    blk_row = cell("blk_row", part("X1"))
    exclude_fill(cap_row, blk_row, why = "capacitor row and placed block together")
    place_rows([cap_row, blk_row])
    return interface(exports = [
        expose(port("cap_a"), contacts(cap_row, net("cap_a"))[0]),
        expose(port("cap_b"), contacts(cap_row, net("cap_b"))[0]),
    ] + [expose(port(signal), contacts(blk_row, net(signal))[0]) for signal in ["x_top", "x_b0", "x_b1", "x_bd", "vss"]])
"""
        pdk, blk, drawn = _draw_script(
            "block_and_passive",
            _CAP_OVER_BLOCK,
            script,
            children=_two_bit_children(),
        )
        (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
        boxes = _rects(drawn.cell, pmndmy)
        self.assertEqual(len(boxes), 1, boxes)
        _check_drc_and_lvs("block_and_passive", pdk, blk, drawn.cell)

    def test_spaced_block_rows_spanning_passive_statement_accepted(self) -> None:
        script = """
def layout():
    top_blk = cell("top_blk", part("X1"))
    mid_cap = capacitors("mid_cap", "C1", contacts = "right")
    bot_blk = cell("bot_blk", part("X2"))
    exclude_fill(top_blk, bot_blk, why = "blocks only, bridged where near")
    exclude_fill(mid_cap, why = "middle capacitor alone")
    place_rows(
        [top_blk, mid_cap, bot_blk],
        gaps = [
            least_gap(top_blk, mid_cap, 21000),
            least_gap(mid_cap, bot_blk, 21000),
        ],
    )
    vss_join = segment(
        "vss_join",
        contacts(bot_blk, net("vss"))[0],
        contacts(top_blk, net("vss"))[0],
        layer = "m3",
        direction = "up",
    )
    return interface(exports = [
        expose(port("cap_a"), contacts(mid_cap, net("cap_a"))[0]),
        expose(port("cap_b"), contacts(mid_cap, net("cap_b"))[0]),
        expose(port("vss"), vss_join),
    ] + [expose(port(signal), contacts(top_blk, net(signal))[0]) for signal in ["x1_top", "x1_b0", "x1_b1", "x1_bd"]]
      + [expose(port(signal), contacts(bot_blk, net(signal))[0]) for signal in ["x2_top", "x2_b0", "x2_b1", "x2_bd"]])
"""
        pdk, blk, drawn = _draw_script(
            "spaced_blocks_over_cap",
            _BLOCKS_AROUND_CAP,
            script,
            children=_two_bit_children(),
        )
        (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
        # Only mid_cap draws a top-level stated box; top_blk and bot_blk are
        # far enough apart that their statement draws no bridge between them.
        boxes = _rects(drawn.cell, pmndmy)
        self.assertEqual(len(boxes), 1, boxes)
        _check_drc_and_lvs("spaced_blocks_over_cap", pdk, blk, drawn.cell)

    def test_split_capacitor_across_cells_row_keeps_20um(self) -> None:
        # Two `legs = "down"` rows of one capacitor in separate `exclude_fill`
        # statements separated by a row of cells (`faced` -> `cells_gap`) must
        # still keep DE.4's full 20 um between their drawn stated boxes
        # (including the upper row's 460 nm leg), without pinning the gaps.
        _, _, child_drawn = _draw_script("tiny_cell", _TINY_CELL, _TINY_CELL_SCRIPT)
        children = ChildCells(
            [
                ChildCell.of_library(
                    child_drawn.library,
                    "//ledare/tests/capacitor_units_test:tiny_cell",
                    field="tiny_cell",
                )
            ]
        )
        script = """
plate = "m4"
above_plate = "m5"
column = "m3"

def _column(signal, stops):
    points = [boundary(signal + "_column.bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(signal + "_column.top", layer = column, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_column.%d" % (signal, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
        )
    return piece

def _channel(row, below):
    foot = contacts(row, net("b1"))[0]
    landing = via(row.name + ".b1.via", bottom = plate, top = above_plate)
    segment(row.name + ".b1.stub", foot, landing, layer = plate, direction = "down")
    drop = via(row.name + ".b1.drop", bottom = column, top = above_plate)
    track = segment(row.name + ".b1.track", landing, drop, layer = above_plate, direction = "right")
    top_to_bottom(bound(row), track, name = row.name + ".b1.held")
    top_to_bottom(name = row.name + ".channel", *([bound(row), track] + below))
    return drop

def _top(row):
    pad = contacts(row, net("top"))[0]
    drop = via(row.name + ".top.drop", bottom = column, top = above_plate)
    segment(row.name + ".top.run", drop, pad, layer = above_plate, direction = "right")
    return drop

def layout():
    upper = capacitor_units("upper", "C1", legs = "down")
    mid = cell("mid", part("XCELL"))
    lower = capacitor_units("lower", "C1", legs = "down")
    exclude_fill(upper, why = "upper group")
    exclude_fill(lower, why = "lower group")
    place_rows([upper, mid, lower])

    upper_drop = _channel(upper, [bound(mid)])
    lower_drop = _channel(lower, [])

    top_col = _column("top", [_top(lower), _top(upper)])
    left_to_right(top_col, bound(upper), name = "top.upper")
    left_to_right(top_col, bound(mid), name = "top.mid")
    left_to_right(top_col, bound(lower), name = "top.lower")

    b1_col = _column("b1", [lower_drop, upper_drop])
    left_to_right(bound(upper), b1_col, name = "cols.upper")
    left_to_right(bound(mid), b1_col, name = "cols.mid")
    left_to_right(bound(lower), b1_col, name = "cols.lower")

    return interface(exports = [
        expose(port("top"), run(top_col)),
        expose(port("b1"), run(b1_col)),
    ] + [expose(port(signal), contacts(mid, net(signal))[0]) for signal in ["cell_d", "cell_g", "vss"]])
"""
        pdk, blk, drawn = _draw_script(
            "split_across_cells",
            _SPLIT_ACROSS_CELLS,
            script,
            children=children,
        )
        (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
        boxes = sorted(_rects(drawn.cell, pmndmy), key=lambda r: r.y0)
        self.assertEqual(len(boxes), 2, boxes)
        gap_nm = boxes[1].y0 - boxes[0].y1
        self.assertGreaterEqual(gap_nm, 20_000, boxes)
        _check_drc_and_lvs("split_across_cells", pdk, blk, drawn.cell)

    def test_mixed_statement_clearing_middle_passive_row_accepted(self) -> None:
        # A mixed statement (`side_cap`, `bot_blk`) whose box clears an
        # intervening statement's passive row (`mid_cap`) horizontally must not
        # be refused early by the host, and must pass `finish`, DRC and LVS.
        # (`bot_blk` stands at the bottom so the box extends upward from
        # `two_bit`'s top edge, where its stated `pmndmy` reaches the edge.)
        script = """
def layout():
    side_cap = capacitor_units("side_cap", "C2", legs = "down")
    mid_cap = capacitor_units("mid_cap", "- - - - - - - - - - - - C1", legs = "down")
    bot_blk = cell("bot_blk", part("X1"))
    exclude_fill(side_cap, bot_blk, why = "one mixed box")
    exclude_fill(mid_cap, why = "middle row")
    place_rows(
        [side_cap, mid_cap, bot_blk],
        gaps = [
            least_gap(side_cap, mid_cap, 25000),
            least_gap(mid_cap, bot_blk, 25000),
        ],
    )
    return interface(exports = [
        expose(port("a1"), contacts(mid_cap, net("a1"))[0]),
        expose(port("b1"), contacts(mid_cap, net("b1"))[0]),
        expose(port("a2"), contacts(side_cap, net("a2"))[0]),
        expose(port("b2"), contacts(side_cap, net("b2"))[0]),
    ] + [expose(port(signal), contacts(bot_blk, net(signal))[0]) for signal in ["x_top", "x_b0", "x_b1", "x_bd", "vss"]])
"""
        pdk, blk, drawn = _draw_script(
            "mixed_clearing_middle",
            _MIXED_CLEARING_MIDDLE,
            script,
            children=_two_bit_children(),
        )
        (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
        boxes = sorted(_rects(drawn.cell, pmndmy), key=lambda r: r.x0)
        self.assertEqual(len(boxes), 2, boxes)
        self.assertGreaterEqual(boxes[1].x0 - boxes[0].x1, 20_000, boxes)
        _check_drc_and_lvs("mixed_clearing_middle", pdk, blk, drawn.cell)

    def test_diagram_and_script_draw_same_exclusions(self) -> None:
        for split in (False, True):
            label = "split" if split else "merged"
            with self.subTest(mode=label):
                pdk, blk_d, drawn_d = _draw_diagram(
                    f"parity_diagram_{label}", _TWO_CAPS, _two_caps_diagram(split)
                )
                _, blk_s, drawn_s = _draw_script(
                    f"parity_script_{label}", _TWO_CAPS, _two_caps_script(split)
                )
                ndmy = pdk.descriptor.layout.fill_exclusion
                (pmndmy,) = pdk.descriptor.layout.stated_fill_exclusions
                self.assertEqual(
                    _rects(drawn_d.cell, ndmy),
                    _rects(drawn_s.cell, ndmy),
                    f"{label}: NDMY differs between diagram and script",
                )
                self.assertEqual(
                    _rects(drawn_d.cell, pmndmy),
                    _rects(drawn_s.cell, pmndmy),
                    f"{label}: PMNDMY differs between diagram and script",
                )
                expected_boxes = 2 if split else 1
                self.assertEqual(len(_rects(drawn_d.cell, pmndmy)), expected_boxes)
                _check_drc_and_lvs(f"parity_diagram_{label}", pdk, blk_d, drawn_d.cell)
                _check_drc_and_lvs(f"parity_script_{label}", pdk, blk_s, drawn_s.cell)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", required=True)
    parser.add_argument("--draw", required=True)
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--two-bit-cells", required=True)
    parser.add_argument("--magic", required=True)
    parser.add_argument("--netgen", required=True)
    parsed, rest = parser.parse_known_args()
    _Files.host = _runfile(parsed.host)
    _Files.draw = _runfile(parsed.draw)
    _Files.stick_declarations = _runfile(parsed.stick_declarations)
    _Files.stick_expand = _runfile(parsed.stick_expand)
    _Files.pdk_descriptors = _runfile(parsed.pdk_descriptors)
    _Files.descriptors = _runfile(parsed.descriptors)
    _Files.two_bit_cells = _runfile(parsed.two_bit_cells)
    _Files.magic = _runfile(parsed.magic)
    _Files.netgen = _runfile(parsed.netgen)
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
