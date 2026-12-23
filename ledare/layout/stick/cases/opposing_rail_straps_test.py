# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Opposing straps landing on a default-height tap rail from both sides,
drawn from Stick diagrams through `stick_declarations`, `place_rows`,
`stick_expand`, `draw`, DRC and LVS on gf180mcuD and sky130A.

- Two 4-finger NMOS rows mirroring each other across one default-height `vss`
  tap rail (`mirror_y`, no explicit `width = 700` on the rail): opposing `vss`
  contact straps land at the exact same x (0 nm offset) from opposite sides.
- Two 4-finger NMOS rows with different gate lengths (`l = 1000` vs `l = 1100`)
  above and below one default-height `vss` tap rail: the middle straps align
  at 0 nm while the outer opposing straps land offset by 200 nm in x, nearer
  than `m1` width + space so neither x nor y separation inside the rail is
  possible.
- Two NMOS rows strapping gates of `vss` from above and source contacts of
  `vss` from below to one default-height `vss` tap rail.

Usage: opposing_rail_straps_test.py <pdk> <magic rlocation>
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
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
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

_ALIGNED_SCHEMATIC = """
ports([inp("inp"), inp("inn"), out("outp"), out("outn"), ground("vss")])
nmos("M1", "core", d = net("outp"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = 1000, fingers = 4)
nmos("M2", "core", d = net("outn"), g = net("inn"), s = net("vss"), b = net("vss"), w = 2000, l = 1000, fingers = 4)
"""

_OFFSET_SCHEMATIC = """
ports([inp("inp"), inp("inn"), out("outp"), out("outn"), ground("vss")])
nmos("M1", "core", d = net("outp"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = 1000, fingers = 4)
nmos("M2", "core", d = net("outn"), g = net("inn"), s = net("vss"), b = net("vss"), w = 2000, l = 1100, fingers = 4)
"""

_GATE_AND_CONTACTS_SCHEMATIC = """
ports([inp("inp"), inp("inn"), out("outp"), out("outn"), ground("vss")])
nmos("M1", "core", d = net("outp"), g = net("vss"), s = net("inp"), b = net("vss"), w = 2000, l = 1000, fingers = 4)
nmos("M2", "core", d = net("outn"), g = net("inn"), s = net("vss"), b = net("vss"), w = 2000, l = 1000, fingers = 4)
"""

aligned_pair = schematic_script(
    "aligned_pair",
    _ALIGNED_SCHEMATIC,
    parameters=CaseParameters,
    module=__name__,
)

offset_pair = schematic_script(
    "offset_pair",
    _OFFSET_SCHEMATIC,
    parameters=CaseParameters,
    module=__name__,
)

gate_and_contacts_pair = schematic_script(
    "gate_and_contacts_pair",
    _GATE_AND_CONTACTS_SCHEMATIC,
    parameters=CaseParameters,
    module=__name__,
)

_ALIGNED_DIAGRAM = """layout(
    interface = interface(
        exports = [
            expose(port("inp"), w_inp),
            expose(port("outp"), w_outp),
            expose(port("vss"), ax),
            expose(port("outn"), w_outn),
            expose(port("inn"), w_inn),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(out_p, ax, out_n),
                right_end(out_p, ax, out_n),
            ],
            rows = [
                t_inp := track(w_inp := wire(net("inp"), gate(out_p), to = "left")),
                out_p := row("M1", sd = "down"),
                t_outp := track(w_outp := wire(net("outp"), contacts(out_p), to = "right")),
                ax := rail(
                    net("vss"),
                    contacts(out_p),
                    contacts(out_n),
                    to = ["left", "right"],
                ),
                t_outn := track(w_outn := wire(net("outn"), contacts(out_n), to = "right")),
                out_n := row("M2", sd = "up"),
                t_inn := track(w_inn := wire(net("inn"), gate(out_n), to = "left")),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn"), net("inp"): net("inn")}),
            ],
        ),
    ],
)
"""

_OFFSET_DIAGRAM = """layout(
    interface = interface(
        exports = [
            expose(port("inp"), w_inp),
            expose(port("outp"), w_outp),
            expose(port("vss"), ax),
            expose(port("outn"), w_outn),
            expose(port("inn"), w_inn),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(fol_p, ax, snk_p),
                right_end(fol_p, ax, snk_p),
            ],
            rows = [
                t_inp := track(w_inp := wire(net("inp"), gate(fol_p), to = "left")),
                fol_p := row("M1", sd = "down"),
                t_outp := track(w_outp := wire(net("outp"), contacts(fol_p), to = "right")),
                ax := rail(
                    net("vss"),
                    contacts(fol_p),
                    contacts(snk_p),
                    to = ["left", "right"],
                ),
                t_outn := track(w_outn := wire(net("outn"), contacts(snk_p), to = "right")),
                snk_p := row("M2", sd = "up"),
                t_inn := track(w_inn := wire(net("inn"), gate(snk_p), to = "left")),
            ],
        ),
    ],
)
"""

_GATE_AND_CONTACTS_DIAGRAM = """layout(
    interface = interface(
        exports = [
            expose(port("outp"), w_outp),
            expose(port("inp"), w_inp),
            expose(port("vss"), ax),
            expose(port("outn"), w_outn),
            expose(port("inn"), w_inn),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(upper, ax, lower),
                right_end(upper, ax, lower),
            ],
            rows = [
                t_outp := track(w_outp := wire(net("outp"), contacts(upper), to = "right")),
                t_inp := track(w_inp := wire(net("inp"), contacts(upper), to = "left")),
                upper := row("M1", sd = "up"),
                ax := rail(
                    net("vss"),
                    gate(upper),
                    contacts(lower),
                    to = ["left", "right"],
                ),
                t_outn := track(w_outn := wire(net("outn"), contacts(lower), to = "right")),
                lower := row("M2", sd = "up"),
                t_inn := track(w_inn := wire(net("inn"), gate(lower), to = "left")),
            ],
        ),
    ],
)
"""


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
) -> tuple[pdks.Pdk, Block, diagram_drawer.DrawnLayout]:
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


def _rail_rect(drawing: diagram_drawer.DrawnLayout, row_name: str) -> Rect:
    assert drawing.lowered_rows is not None
    for row in drawing.lowered_rows.rows:
        if row.name == row_name and row.HasField("rail"):
            r = row.rail.shape.rect
            return Rect(r.x0, r.y0, r.x1, r.y1)
    raise AssertionError(f"row {row_name!r} has no rail")


def _strap_x_spans(
    drawing: diagram_drawer.DrawnLayout, rail: Rect, net: str, side: str
) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for shape in drawing.cell.shapes:
        if shape.layer != "m1" or shape.net != net:
            continue
        r = shape.rect
        if side == "above" and r.y0 < rail.y1 < r.y1 and r.y0 >= rail.y0:
            spans.append((r.x0, r.x1))
        elif side == "below" and r.y0 < rail.y0 < r.y1 and r.y1 <= rail.y1:
            spans.append((r.x0, r.x1))
    return sorted(spans)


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


class OpposingRailStrapsTest(unittest.TestCase):
    def test_aligned_opposing_straps_on_default_height_axis_rail(self) -> None:
        # Two identical 4-finger NMOS rows strapped from both sides to one
        # mirror_y axis tap rail at its default height (no `width = 700`):
        # opposing vss contacts share the exact same x (0 nm offset), the rail
        # is too short to separate two straps in y, and DRC + LVS pass.
        pdk, block, drawn = _draw_text(
            "aligned_axis_rail", aligned_pair, _ALIGNED_DIAGRAM
        )
        m1 = drawn.tech.layer("m1")
        rail = _rail_rect(drawn, "ax")
        self.assertLess(
            rail.y1 - rail.y0,
            2 * m1.min_width_nm + m1.min_space_nm,
            f"expected default rail height < 2*w+s on {PDK}, got {rail.y1 - rail.y0}",
        )
        above = _strap_x_spans(drawn, rail, "vss", "above")
        below = _strap_x_spans(drawn, rail, "vss", "below")
        self.assertTrue(above and above == below, f"above={above} below={below}")
        _check_drc_and_lvs("aligned_axis_rail", pdk, block, drawn.cell)

    def test_offset_opposing_straps_on_default_height_rail(self) -> None:
        # Two 4-finger NMOS rows with gate lengths differing by 100 nm above
        # and below one default-height vss tap rail: opposing outer routed
        # straps land offset in x by less than m1 min_space (neither x nor y
        # separation inside the rail is possible), and DRC + LVS pass.
        pdk, block, drawn = _draw_text("offset_rail", offset_pair, _OFFSET_DIAGRAM)
        m1 = drawn.tech.layer("m1")
        rail = _rail_rect(drawn, "ax")
        self.assertLess(
            rail.y1 - rail.y0,
            2 * m1.min_width_nm + m1.min_space_nm,
            f"expected default rail height < 2*w+s on {PDK}, got {rail.y1 - rail.y0}",
        )
        above = _strap_x_spans(drawn, rail, "vss", "above")
        below = _strap_x_spans(drawn, rail, "vss", "below")
        self.assertTrue(above and below, f"above={above} below={below}")
        self.assertTrue(
            any(
                (ax0, ax1) != (bx0, bx1) and max(bx0 - ax1, ax0 - bx1) < m1.min_space_nm
                for ax0, ax1 in above
                for bx0, bx1 in below
            ),
            f"expected offset opposing routed straps within m1 space on {PDK}: "
            f"above={above}, below={below}",
        )
        _check_drc_and_lvs("offset_rail", pdk, block, drawn.cell)

    def test_opposing_gate_and_contact_straps_on_default_height_rail(self) -> None:
        # Gate straps entering a default-height vss rail from above opposite
        # source-contact straps entering from below: DRC + LVS pass.
        pdk, block, drawn = _draw_text(
            "gate_and_contacts_rail",
            gate_and_contacts_pair,
            _GATE_AND_CONTACTS_DIAGRAM,
        )
        m1 = drawn.tech.layer("m1")
        rail = _rail_rect(drawn, "ax")
        self.assertLess(
            rail.y1 - rail.y0,
            2 * m1.min_width_nm + m1.min_space_nm,
            f"expected default rail height < 2*w+s on {PDK}, got {rail.y1 - rail.y0}",
        )
        _check_drc_and_lvs("gate_and_contacts_rail", pdk, block, drawn.cell)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
