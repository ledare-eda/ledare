# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The Miller OTA's layout, drawn from its stick diagram (miller_ota.stk),
on both PDKs: the pins of the cells that its layout actions drew reach the
edges that they are drawn to, and its supplies' and out's wires are as
wide as the parameters state; and its diagram drawn in the test's process,
as a tool draws it at parameters that no target declares: the frames
stand as far apart as the parameters state, the bottom rails stand level,
the tap rows' rails are as tall as stated, the diagram refuses a
`stage_gap` on sky130A before anything is placed, and draws other sizes.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the diagram are in framework_tests
(miller_ota_stick_test.py).

    miller_ota_layout_test --cells=<pdk>=<rlocation> ... --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --draw=<rlocation> --stick-files <rlocation> ...
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from functools import cache
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ledare import block as block_lib
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.units import length_nm

MILLER_OTA = block_lib.load("//blocks/miller_ota:miller_ota")
miller_ota = MILLER_OTA.generator

PDKS = MILLER_OTA.processes
_BLOCK = "//blocks/miller_ota:miller_ota"

# The tap row whose rail carries no current, which the diagram writes
# without `rail_width`: the second stage's well tap between M7's rows on
# gf180mcuD, there for GF180MCU's LU.7.
_UNLOADED = frozenset({"well_mid"})


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each PDK's cells and stick steps
    as the layout actions wrote them, and what draws the diagram in the test's
    process."""

    cells: dict[str, Path] = {}
    declarations: dict[str, Path] = {}
    rows: dict[str, Path] = {}
    layout: diagram_drawer.DiagramLayout


def params(pdk: str, extra: str = "") -> MillerOtaParameters:
    p = MILLER_OTA.parameters(pdk, MillerOtaParameters)
    # Over the file's, as a sweep's variant is.
    text_format.Merge(extra, p)
    return p


@cache
def _cell(name: str) -> Cell:
    """The cell that the layout action drew on `name`."""
    library = cell_pb2.Library.FromString(_Files.cells[name].read_bytes())
    return from_library(library)


@cache
def _declarations(name: str) -> Declarations:
    """The rows' declarations that the front-end action wrote on `name`."""
    return Declarations.FromString(_Files.declarations[name].read_bytes())


@cache
def _built_rows(name: str) -> Rows:
    """The placed rows that the rows action wrote on `name`."""
    return Rows.FromString(_Files.rows[name].read_bytes())


@cache
def _drawn(name: str, extra: str = "") -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram in the test's process on `name`, at
    its parameters with `extra` over them."""
    return _Files.layout.draw(params(name, extra), pdk_testing.load(name))


def _lowered_rows(layout: diagram_drawer.DrawnLayout) -> Rows:
    rows = layout.lowered_rows
    assert rows is not None
    return rows


class MillerOtaLayoutTest(unittest.TestCase):
    def test_pins_reach_their_edges(self) -> None:
        # The inputs and ibias from the rows to the top edge, where the
        # schematic joins them, inn's left of the core's axis and inp's its
        # mirror image, ibias's on the axis (and on gf180mcuD the second
        # stage's too); out, vdd and vss straps over the cell's height,
        # vdd's and vss's a pair each side of the core's axis (and on
        # gf180mcuD one each beside the second stage), out's the second
        # stage's on gf180mcuD and a pair either side of the axis on
        # sky130A, where the second stage is the core's rows. All m3.
        for pdk, straps in (
            ("gf180mcuD", {"out": 1, "vdd": 3, "vss": 3}),
            ("sky130A", {"out": 2, "vdd": 2, "vss": 2}),
        ):
            with self.subTest(pdk=pdk):
                cell = _cell(pdk)
                box = cell.bbox
                self.assertEqual({pin.layer for pin in cell.pins}, {"m3"})
                for pin in cell.pins:
                    reaches = (pin.rect.y0 == box.y0, pin.rect.y1 == box.y1)
                    if pin.net in straps:
                        self.assertEqual(reaches, (True, True), pin)
                    else:
                        self.assertEqual(reaches, (False, True), pin)
                counted = {
                    net: sum(pin.net == net for pin in cell.pins) for net in straps
                }
                self.assertEqual(counted, straps)
                x = {pin.net: pin.rect.cx for pin in cell.pins if pin.net[:2] == "in"}
                self.assertLess(x["inn"], 0)
                self.assertEqual(x["inp"], -x["inn"])
                ibias = sorted(p.rect.cx for p in cell.pins if p.net == "ibias")
                self.assertEqual(ibias[0], 0)
                self.assertEqual(len(ibias), 2 if pdk == "gf180mcuD" else 1)

    def test_the_supplies_and_out_are_as_wide_as_stated(self) -> None:
        # On gf180mcuD the supplies' and out's straps as wide as wire_width
        # states, and out's run onto CC's bottom plate at m5's least, which
        # the plate's window holds, as the diagram's width leaves m5 out
        # (`layers = ["m2", "m3"]`). sky130A states no width.
        for name in PDKS:
            with self.subTest(pdk=name):
                p = params(name)
                wide = length_nm(p.wire_width) if p.HasField("wire_width") else None
                self.assertEqual(wide is not None, name == "gf180mcuD")
                cell = _cell(name)
                tech = Tech(pdk_testing.load(name))
                straps = {
                    pin.rect.width
                    for pin in cell.pins
                    if pin.net in ("out", "vdd", "vss")
                }
                self.assertEqual(straps, {wide or tech.width("m3")})
                if wide is not None:
                    # G13's own metal aside: a fill between two pads is a
                    # rectangle narrower than the metal that it joins.
                    m5 = [
                        s.rect
                        for s in cell.shapes
                        if s.layer == "m5" and s.net == "out" and not s.relaxed_strip
                    ]
                    self.assertTrue(m5)
                    self.assertEqual(
                        min(min(r.width, r.height) for r in m5), tech.width("m5")
                    )

    def test_the_tap_rows_rails_are_as_tall_as_stated(self) -> None:
        # On gf180mcuD every tap row's rail as tall as rail_width states,
        # or on a matched group's net taller, as a first via's cuts at the
        # PDK's figure need (commit 5e67809eb), but the one that carries no current,
        # at its least. sky130A states none.
        for name in PDKS:
            with self.subTest(pdk=name):
                p = params(name)
                tall = length_nm(p.rail_width) if p.HasField("rail_width") else None
                self.assertEqual(tall is not None, name == "gf180mcuD")
                rows = _built_rows(name)
                decl = _declarations(name)
                rails = {
                    r.name: Rect.of(r.rail.shape.rect).height
                    for r in rows.rows
                    if r.HasField("rail") and r.name != "rz"
                }
                declared = {
                    r.taps.name: r.taps.rail_width.int
                    for f in decl.frames
                    for r in f.rows
                    if r.HasField("taps")
                    and r.taps.rail_width.WhichOneof("value") == "int"
                }
                if tall is None:
                    self.assertEqual(declared, {})
                    continue
                loaded = {
                    rail: height
                    for rail, height in rails.items()
                    if rail not in _UNLOADED
                }
                # As tall as stated, but on a matched group's net of their
                # frame as much taller as a first via's two rows of cuts at
                # the PDK's figure need, twice the figure's excess over
                # m1's enclosure (rows/native.py, _rail_width): 1.02 um for
                # the stated 0.9 um.
                matched = {
                    (r.frame, c.shape.net)
                    for r in rows.rows
                    for c in r.contacts
                    if c.matched
                }
                grown = {
                    r.name
                    for r in rows.rows
                    if r.HasField("rail") and (r.frame, r.rail.shape.net) in matched
                }
                self.assertTrue(grown & set(loaded))
                for rail, height in loaded.items():
                    with self.subTest(rail=rail):
                        self.assertEqual(height, 1020 if rail in grown else tall)
                self.assertEqual(set(declared), set(loaded))
                self.assertEqual(set(declared.values()), {tall})
                for rail in _UNLOADED & set(rails):
                    self.assertLess(rails[rail], tall)

    def test_the_frames_stand_as_far_apart_as_stated(self) -> None:
        # On gf180mcuD the second stage at least stage_gap from the core,
        # between their rows' envelopes, and its well 0.86 um nearer the
        # core's, 5.0 um from it at the file's stage_gap: the wells reach
        # 0.43 um past the envelopes on each side, the rows ending on their
        # dummies; stated wider, further apart. compensation_gap sets the
        # least between the compensation and the rows beside it on either
        # PDK.
        for extra, least in (("", 5860), ("stage_gap { um: 7 }", 7000)):
            with self.subTest(extra=extra):
                rows = _lowered_rows(_drawn("gf180mcuD", extra))
                core, second, _ = rows.frames
                self.assertEqual(second.envelope.x0 - core.envelope.x1, least)
                wells = sorted(
                    (Rect.of(s.rect) for s in rows.shapes if s.layer == "nwell"),
                    key=lambda r: r.x0,
                )
                self.assertEqual(wells[1].x0 - wells[0].x1, least - 860)
        for name, before in (("gf180mcuD", "second"), ("sky130A", "core")):
            with self.subTest(pdk=name):
                rows = _lowered_rows(_drawn(name, "compensation_gap { um: 9 }"))
                frames = {f.name: f for f in rows.frames}
                self.assertEqual(
                    frames["compensation"].envelope.x0 - frames[before].envelope.x1,
                    9000,
                )

    def test_the_bottom_rails_stand_level(self) -> None:
        # vss runs along one line from the core's ground rail to the
        # resistor's tap's, on gf180mcuD by the second stage's: the
        # diagram's straps that join a rail of each frame level them at the
        # rails' middles, as the rows place them. On gf180mcuD the second
        # stage's top rail stands above the core's, as vdd's link steps up
        # from the one to the other (the diagram's `top_to_bottom` from `vdd_link_well2`).
        for name, level in (
            ("gf180mcuD", ("ground", "ground2", "rz")),
            ("sky130A", ("ground", "rz")),
        ):
            with self.subTest(pdk=name):
                rows = _lowered_rows(_drawn(name))
                pins = {p.name: Rect.of(p.shape.rect) for p in rows.pins}
                rails = {
                    r.name: pins[r.rail.name] for r in rows.rows if r.HasField("rail")
                }
                self.assertEqual(
                    {rails[rail].cy for rail in level}, {rails["ground"].cy}
                )
                if name == "gf180mcuD":
                    self.assertGreater(rails["well2"].cy, rails["top"].cy)

    def test_refuses_a_stage_gap_on_sky130A(self) -> None:
        # sky130A's construction draws the second stage in the core's rows,
        # so a gap between a core and a second stage is refused by the
        # diagram's `require`, which its front end checks in the variant
        # before it declares any row.
        with self.assertRaises(diagram.DiagramError) as raised:
            _Files.layout.draw(
                params("sky130A", "stage_gap { um: 5 }"), pdk_testing.load("sky130A")
            )
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertRegex(
            str(raised.exception), re.escape("stage_gap is the gap between the core")
        )

    def test_draws_other_sizes(self) -> None:
        # The driver's fingers doubled, or the driver twice as long, on
        # gf180mcuD, which widen the second stage's frame and move its
        # contacts, rows and frames, which the lowering places the routing
        # on; the draw finishes the cell, checking opens, shorts and every
        # device's terminals. The pictures drew the input pair's and the
        # bias devices' sizes changed too, on both PDKs, which the diagram
        # can't: it writes the inputs' columns within the tail row's ends
        # and vdd's outside them, which holds where the tail row is as wide
        # as at the parameters' sizes, and no lowering can draw where a
        # wider input pair or tail row orders the rows' ends the other way
        # (proposals/done/stick.md, "Open questions", "A column between two
        # bands' ends, whose order the rows' placement decides"); the size
        # variants' golden records them (framework_tests).
        for extra in ("driver { fingers: 24 }", "driver { l { um: 1 } }"):
            with self.subTest(extra=extra):
                self.assertGreater(_drawn("gf180mcuD", extra).cell.bbox.width, 0)


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--stick-files", nargs="*", default=[])
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for item in args.cells:
        pdk, _, rlocation = item.partition("=")
        _Files.cells[pdk] = _runfile(rlocation)
    for rlocation in args.stick_files:
        for pdk in PDKS:
            if rlocation.endswith(f"/miller_ota_{pdk}_stick_declarations.binpb"):
                _Files.declarations[pdk] = _runfile(rlocation)
            elif rlocation.endswith(f"/miller_ota_{pdk}_stick_rows.binpb"):
                _Files.rows[pdk] = _runfile(rlocation)
    _Files.layout = diagram_drawer.DiagramLayout(
        miller_ota,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            tuple(PDKS),
            _BLOCK,
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
            _runfile(args.draw),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
