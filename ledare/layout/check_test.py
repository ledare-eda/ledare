# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that DRC and LVS find what they should, on each PDK.

Usage: check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import contextlib
import io
import math
import os
import re
import subprocess
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

import gdstk
import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import block as block_lib
from ledare import exceptions_pb2, units, units_pb2
from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2, extraction_testing
from ledare.layout import (
    cell_pb2,
    check_mirror,
    connectivity,
    extracted,
    extraction_check,
    gds,
    magic_testing,
    names,
    placed_rows_testing,
    verified,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.check_mirror import grouped_mirror
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    no_connect,
    out,
    supply,
)
from ledare.signoff import (
    fixture_pools,
    hazard_fixtures,
    programs,
    reports_pb2,
)
from ledare.signoff.lvs import lvs_report_pb2
from ledare.signoff.reading_tests import processes
from ledare.signoff.symmetry import (
    symmetry_program,
    symmetry_readings,
    symmetry_report_pb2,
)
from ledare.spec.conditions import nominal
from ledare.spec.dut import program as dut_program
from ledare.spec.measurements.framework.measured import analysed
from ledare.spec.measurements.measurement_type import Op
from ledare.tests.chain_fixture import testing
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits
from ledare.toolbox.spice import card_format_pb2
from third_party.drc import check as drc_program
from third_party.drc import report_pb2, rules_pb2
from third_party.drc.resources import load_configuration, locate_package

chain = block_lib.load("//ledare/tests/chain_fixture:chain").generator
chain_stage = block_lib.load("//ledare/tests/chain_fixture:stage").generator

PDK = ""
MAGIC = ""
NETGEN = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _calibrated(spec: str, pdk: pdk_lib.Pdk) -> bytes:
    """The symmetry readings of the grouped mirror under the spec `spec` on
    `pdk`, of its calibration's target, `<spec>_<pdk>_calibration`, by the
    pool rules that a block's are (check_mirror.py)."""
    return fixture_pools.symmetry("ledare/layout", f"{spec}_{pdk.name}_calibration")


def _single_device_block(
    pdk: pdk_lib.Pdk,
    *,
    nmos: bool,
    width_nm: int,
    fingers: int,
    name: str,
) -> Block:
    """Single core MOSFET M1 of `fingers` fingers `width_nm` wide at
    `min_length_nm`, source and bulk tied to port `s`."""
    core = pdk.device_class("core")
    make = core.nmos if nmos else core.pmos
    device = make(w=width_nm * fingers, l=core.min_length_nm, fingers=fingers)
    netlist = Netlist()
    netlist.add("M1", device, d="d", g="g", s="s", b="s")
    rail = ground("s") if nmos else supply("s")
    return netlist.build(name, [inout("d"), inp("g"), rail])


def _single_device_script(*, butted: bool, multi_drain: bool) -> str:
    """Procedural layout routing M1 over its bulk rail `s` (`sd = 'down'`).
    Handles 1- or 2-finger single-drain access (`multi_drain=False`) and
    3-finger collected drains (`multi_drain=True`), ordinary or `butted=True`."""
    butt = ", butted = True" if butted else ""
    if not multi_drain:
        return f"""
def layout():
    nmos = row("nmos", "M1", sd = "down"{butt})
    ground = rail("ground", net("s"))
    place_rows([nmos, ground])
    g_acc = access("nmos.g.gate.access", gate(nmos, net("g"))[0], layer = "m2", side = "up")
    d_acc = access("nmos.d.sd.access", contacts(nmos, net("d"))[0], layer = "m2", side = "down")
    for k, contact in enumerate(contacts(nmos, net("s"))):
        r = route_point("ground.rail.%d" % k, source = "ground.rail")
        name = "nmos.s.sd.strap" if k == 0 else "nmos.s.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")
    g_end = route_point("ground.rail.right.end", source = "ground.rail")
    g_land = via("ground.landing", bottom = "m1", top = "m3")
    via_g = via("via.G.top+2", bottom = "m2", top = "m3")
    via_d = via("via.D.nmos+1", bottom = "m2", top = "m3")
    eg_t = boundary("edge.G.top", layer = "m3", side = "top")
    ed_t = boundary("edge.D.top", layer = "m3", side = "top")
    es_t = boundary("edge.S.top", layer = "m3", side = "top")
    eg_b = boundary("edge.G.bottom", layer = "m3", side = "bottom")
    ed_b = boundary("edge.D.bottom", layer = "m3", side = "bottom")
    es_b = boundary("edge.S.bottom", layer = "m3", side = "bottom")
    segment("rail.ground.right", g_end, g_land, layer = "m1", direction = "right", continues = True)
    segment("wire.top+2.G", via_g, g_acc.landing, layer = "m2", direction = "right")
    segment("wire.nmos+1.D", d_acc.landing, via_d, layer = "m2", direction = "right")
    wg_t = segment("wire.G.top", via_g, eg_t, layer = "m3", direction = "up")
    wd_t = segment("wire.D.top", via_d, ed_t, layer = "m3", direction = "up")
    ws_t = segment("wire.S.top", g_land, es_t, layer = "m3", direction = "up")
    wg_b = segment("wire.G.bot", eg_b, via_g, layer = "m3", direction = "up")
    wd_b = segment("wire.D.bot", ed_b, via_d, layer = "m3", direction = "up")
    ws_b = segment("wire.S.bot", es_b, g_land, layer = "m3", direction = "up")
    top_to_bottom(via_d, bound(ground), name = "order.ground.via_d")
    top_to_bottom(via_g, bound(nmos), name = "order.nmos.via_g")
    top_to_bottom(bound(nmos), via_d, name = "order.via_d.nmos")
    left_to_right(bound(ground), wd_b, name = "order.ground.wd_b")
    left_to_right(bound(nmos), wd_t, name = "order.nmos.wd_t")
    left_to_right(wd_b, g_land, layers = ["m3"], name = "order.wd_b.g_land")
    left_to_right(wd_b, ws_b, layers = ["m3"], name = "order.wd_b.ws_b")
    left_to_right(wd_b, ws_t, layers = ["m3"], name = "order.wd_b.ws_t")
    left_to_right(wd_t, ws_t, layers = ["m3"], name = "order.wd_t.ws_t")
    left_to_right(wg_b, via_d, layers = ["m3"], name = "order.wg_b.via_d")
    left_to_right(wg_b, wd_b, layers = ["m3"], name = "order.wg_b.wd_b")
    left_to_right(wg_b, wd_t, layers = ["m3"], name = "order.wg_b.wd_t")
    left_to_right(wg_t, wd_t, layers = ["m3"], name = "order.wg_t.wd_t")
    return interface(
        exports = [
            expose(port("g"), run(wg_t)),
            expose(port("d"), run(wd_t)),
            expose(port("s"), run(ws_t)),
        ],
    )
"""
    return f"""
def layout():
    nmos = row("nmos", "M1", sd = "down"{butt})
    ground = rail("ground", net("s"))
    place_rows([nmos, ground])
    g_acc = access("nmos.g.gate.access", gate(nmos, net("g"))[0], layer = "m2", side = "up")
    d_col = collect("nmos.d.sd.collect", contacts(nmos, net("d")), layer = "m2", side = "down")
    for k, contact in enumerate(contacts(nmos, net("s"))):
        r = route_point("ground.rail.%d" % k, source = "ground.rail")
        name = "nmos.s.sd.strap" if k == 0 else "nmos.s.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")
    g_end = route_point("ground.rail.right.end", source = "ground.rail")
    g_land = via("ground.landing", bottom = "m1", top = "m3")
    via_g = via("via.G.top+2", bottom = "m2", top = "m3")
    via_d = via("via.D.nmos+1", bottom = "m2", top = "m3")
    eg_t = boundary("edge.G.top", layer = "m3", side = "top")
    ed_t = boundary("edge.D.top", layer = "m3", side = "top")
    es_t = boundary("edge.S.top", layer = "m3", side = "top")
    eg_b = boundary("edge.G.bottom", layer = "m3", side = "bottom")
    ed_b = boundary("edge.D.bottom", layer = "m3", side = "bottom")
    es_b = boundary("edge.S.bottom", layer = "m3", side = "bottom")
    segment("rail.ground.right", g_end, g_land, layer = "m1", direction = "right", continues = True)
    segment("wire.top+2.G", via_g, g_acc.landing, layer = "m2", direction = "right")
    segment("wire.nmos+1.D", d_col.taps[-1], via_d, layer = "m2", direction = "right")
    wg_t = segment("wire.G.top", via_g, eg_t, layer = "m3", direction = "up")
    wd_t = segment("wire.D.top", via_d, ed_t, layer = "m3", direction = "up")
    ws_t = segment("wire.S.top", g_land, es_t, layer = "m3", direction = "up")
    wg_b = segment("wire.G.bot", eg_b, via_g, layer = "m3", direction = "up")
    wd_b = segment("wire.D.bot", ed_b, via_d, layer = "m3", direction = "up")
    ws_b = segment("wire.S.bot", es_b, g_land, layer = "m3", direction = "up")
    top_to_bottom(bound(nmos), d_col.taps[0], name = "order.nmos.d_col")
    top_to_bottom(d_col.taps[0], rail_bound(ground), name = "order.d_col.ground")
    top_to_bottom(via_d, bound(ground), name = "order.ground.via_d")
    top_to_bottom(via_g, bound(nmos), name = "order.nmos.via_g")
    top_to_bottom(bound(nmos), via_d, name = "order.via_d.nmos")
    left_to_right(bound(ground), wd_b, name = "order.ground.wd_b")
    left_to_right(bound(nmos), wd_t, name = "order.nmos.wd_t")
    left_to_right(wd_b, g_land, layers = ["m3"], name = "order.wd_b.g_land")
    left_to_right(wd_b, ws_b, layers = ["m3"], name = "order.wd_b.ws_b")
    left_to_right(wd_b, ws_t, layers = ["m3"], name = "order.wd_b.ws_t")
    left_to_right(wd_t, ws_t, layers = ["m3"], name = "order.wd_t.ws_t")
    left_to_right(wg_b, via_d, layers = ["m3"], name = "order.wg_b.via_d")
    left_to_right(wg_b, wd_b, layers = ["m3"], name = "order.wg_b.wd_b")
    left_to_right(wg_b, wd_t, layers = ["m3"], name = "order.wg_b.wd_t")
    left_to_right(wg_t, wd_t, layers = ["m3"], name = "order.wg_t.wd_t")
    return interface(
        exports = [
            expose(port("g"), run(wg_t)),
            expose(port("d"), run(wd_t)),
            expose(port("s"), run(ws_t)),
        ],
    )
"""


def _mosfet_diffusion_params(
    spice: str, length_unit_m: float
) -> list[tuple[float, float, float, float]]:
    """Returns `(nrd, nrs, sa_nm, sb_nm)` for every extracted MOSFET card."""

    def scaled(text: str) -> float:
        if text[-1:].isalpha():
            return cards_lib.number(text, 0)
        return float(text) * length_unit_m

    rows: list[tuple[float, float, float, float]] = []
    for line in spice.splitlines():
        words = line.split()
        if not words or not words[0].startswith("X"):
            continue
        values = dict(word.split("=", 1) for word in words if "=" in word)
        rows.append(
            (
                float(values["nrd"]),
                float(values["nrs"]),
                scaled(values["sa"]) * 1e9,
                scaled(values["sb"]) * 1e9,
            )
        )
    return rows


def _nfet(pdk: pdk_lib.Pdk, width_um: float) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(width_um), l=2 * core.min_length_nm, fingers=2)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    return netlist.build("nfet", [inout("d"), inp("g"), ground("s")])


# The tests' cells' procedural scripts (`testdata/check_*.stk.star`), drawn
# through `script_layout` + `draw` (proposals/done/layout_in_rust.md, step 17;
# check_mirror.py's `drawn`).
_TESTDATA = check_mirror.TESTDATA
_SCRIPT_LAYOUT = own_path("ledare/layout/procedural/script_layout")
_DRAW = own_path("ledare/layout/draw/draw")
_FINISH_PLACED = own_path("ledare/layout/draw/finish_placed")

# M1 (1 or 2 fingers) over a tap of its source: each port's pin a strap from
# the cell's bottom edge to its top, so that a parent's `connect` joins it at
# any height; the gate's and the drain's fed on m2 from their contacts to
# columns beside them.
ONE = _TESTDATA / "check_one.stk.star"

# M1 and M2 over a tap, M1's drain x on M2's gate, by X over the row: as
# ONE, but for x, which is no port.
STAGE = _TESTDATA / "check_stage.stk.star"

# A mirror's M1 and M2 over a tap: M1's drain x on the gates, which no
# port's pin joins.
MIRROR = _TESTDATA / "check_mirror.stk.star"

# A pair, M1 | M2, mirror images over a tap of their bulk b: the sources
# on one track, each gate's and each drain's pin a column from its feed to
# the cell's top edge, the correspondence holding each net's routing the
# mirror image of its partner's.
PAIR = _TESTDATA / "check_pair.stk.star"

# `_transistors`, each in a row of its own, three taps between them, which
# S joins: M1's, M2's and M4's sources strapped to the tap beside them, and
# M3's, turned down, collected and fed to S.
TRANSISTORS = _TESTDATA / "check_transistors.stk.star"


def _cell(block: Block, pdk: pdk_lib.Pdk, script: Path) -> Cell:
    """`block`'s layout, drawn from procedural script `script` through Rust."""
    return check_mirror.drawn(block, pdk, script)


def _pair(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(0.5), l=2 * core.min_length_nm, multiplier=2)
    for k in (1, 2):
        netlist.add(f"M{k}", nmos, d=f"d{k}", g=f"g{k}", s="s", b="b")
    netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    return netlist.build(
        "pair",
        [inout("d1"), inout("d2"), inp("g1"), inp("g2"), inout("s"), ground("b")],
    )


def _run_tool(command: list[str], step: str) -> None:
    ran = subprocess.run(command, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        output = (ran.stderr or ran.stdout).strip()
        raise LayoutError(f"{step} exited {ran.returncode}: {output}")


def _pair_layout(block: Block, pdk: pdk_lib.Pdk, stub_nm: int = 0) -> Cell:
    """The pair as mirror images, and a wire `stub_nm` long on the left end
    of M1's drain's metal on m2, which spoils the symmetry: drawn through
    `script_layout` + `draw --lowered`, mutated with the deliberate m2 stub,
    and finished through `finish_placed`."""
    if not stub_nm:
        return _cell(block, pdk, PAIR)
    script_bin = placed_rows_testing.runfile(_SCRIPT_LAYOUT)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    finish_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    descriptors = placed_rows_testing.runfile(check_mirror.CASES_DESCRIPTORS)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        script_path = work / PAIR.name
        script_path.write_text(PAIR.read_text())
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
        lowered_path = work / "lowered.binpb"
        _run_tool(
            [
                str(script_bin),
                f"--script={script_path}",
                f"--name={PAIR.name}",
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
            f"script_layout on {PAIR.name}",
        )
        _run_tool(
            [
                str(draw_bin),
                "draw",
                "--block=//ledare/layout:check_pair",
                "--variant=check_pair",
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
                f"--gds={work / 'drawn.gds'}",
                f"--cells={work / 'cells.binpb'}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit_drawn.binpb'}",
                f"--lowered={lowered_path}",
            ],
            f"draw --lowered on {PAIR.name}",
        )
        lowered = draw_placed_pb2.Placed.FromString(lowered_path.read_bytes())
        track = min(
            (s.rect for s in lowered.cell.shapes if s.net == "d1" and s.layer == "m2"),
            key=lambda r: r.x0,
        )
        # Drawn after the lowering, into the cell, before Rust `finish_placed`.
        added = lowered.cell.shapes.add(
            layer="m2", net="d1", source=cell_pb2.Shape.BLOCK
        )
        added.rect.CopyFrom(
            cell_pb2.Rect(x0=track.x0 - stub_nm, y0=track.y0, x1=track.x0, y1=track.y1)
        )
        mutated_path = work / "mutated.binpb"
        mutated_path.write_bytes(lowered.SerializeToString())
        fin_cells = work / "fin_cells.binpb"
        _run_tool(
            [
                str(finish_bin),
                f"--placed={mutated_path}",
                f"--declarations={declarations_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--gds={work / 'fin.gds'}",
                f"--cells={fin_cells}",
                f"--drawing={work / 'fin_drawing.binpb'}",
                f"--drawn-circuit={work / 'fin_drawn_circuit.binpb'}",
                f"--circuit={work / 'fin_circuit.binpb'}",
            ],
            f"finish_placed on {PAIR.name}",
        )
        return from_library(cell_pb2.Library.FromString(fin_cells.read_bytes()))


@schematic_script(parameters=units_pb2.Length)
def transistor(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A transistor `p` wide, whose cell a test places twice, dirtied."""
    w = units.length_nm(p)
    length = 2 * pdk.device_class("core").min_length_nm
    return f"""
        ports([inout("d"), inp("g"), ground("s")])
        nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = {w}, l = {length})
    """


def transistor_layout(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """The transistor, of one finger: its finished cell."""
    return _cell(transistor(p, pdk), pdk, ONE)


# Fingers, multipliers and whether the gates are as short as they can be, of
# the transistors that `_transistors` lays out.
_SIZES = ((1, 1, True), (2, 1, True), (3, 1, False), (2, 2, False))


def _transistors(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    # The bulk is the substrate, which joins the sources.
    ports = [ground("s")]
    for k, (fingers, multiplier, short) in enumerate(_SIZES, 1):
        nmos = core.nmos(
            w=units.um(fingers),
            l=core.min_length_nm * (1 if short else 2),
            fingers=fingers,
            multiplier=multiplier,
        )
        netlist.add(f"M{k}", nmos, d=f"d{k}", g=f"g{k}", s="s", b="s")
        ports += [inout(f"d{k}"), inp(f"g{k}")]
    return netlist.build("transistors", ports)


def _net(node: str) -> str:
    """The net of a node of an extracted netlist: Magic names the nodes of a
    net's resistor network after it, e.g. `d1.n3`, and the net itself, if it
    has no label, e.g. `a_15_n84#`."""
    return names.net(node, ()).rstrip("#")


def _junctions(spice: str) -> dict[str, tuple[float, float]]:
    """The MOSFET source and drain area and perimeter (um^2, um) on each net
    of a netlist."""

    def number(text: str, power: int) -> float:
        # A value with a scale's suffix is in m^2 or m, as Magic writes it
        # in whichever suffix its magnitude takes (`93.59999f` for an area
        # under 0.1 um^2), read in 10^power; one without is in um^2 or um.
        if text[-1:].isalpha():
            return cards_lib.number(text, power)
        return float(text)

    junctions: dict[str, tuple[float, float]] = {}
    for line in spice.splitlines():
        words = line.split()
        if not words or not words[0].startswith("X"):
            continue
        drain, source = _net(words[1]), _net(words[3])
        values = dict(word.split("=") for word in words if "=" in word)
        count = int(values.get("m", "1"))
        for net, terminal in ((drain, "d"), (source, "s")):
            area, perimeter = junctions.get(net, (0.0, 0.0))
            junctions[net] = (
                area + count * number(values[f"a{terminal}"], -12),
                perimeter + count * number(values[f"p{terminal}"], -6),
            )
    return junctions


def _compared(
    pdk: pdk_lib.Pdk, spice: str, package: circuit_pb2.Package
) -> symmetry_report_pb2.SymmetryReport:
    """The pairs' comparison of `spice`, an extracted netlist on `pdk` of
    `package`'s top module, of its typed result (`_typed`), by the check's
    program, run on readings built in process (symmetry_readings.py's
    `in_process`), of a block without a spec."""
    readings = symmetry_readings.in_process(_typed(pdk, spice), None, None, None)
    return symmetry_program.report_of(
        pdk, package, readings.message.SerializeToString()
    )


def _typed(pdk: pdk_lib.Pdk, spice: str) -> extraction_pb2.Extraction:
    """`spice`, an extracted netlist on `pdk`, as the extraction's typed
    result gives it, with the names that Magic made up, where the
    extraction couldn't name a net (extraction_testing.py)."""
    return extraction_testing.extraction(spice, pdk)


def _capacitances(spice: str) -> dict[frozenset[str], float]:
    """The capacitances between nets in an extracted netlist, in fF."""
    capacitances: dict[frozenset[str], float] = {}
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("C"):
            femtofarads = cards_lib.number(words[3], -15)
            nets = frozenset(_net(node) for node in words[1:3])
            capacitances[nets] = capacitances.get(nets, 0.0) + femtofarads
    return capacitances


def _records(ext: str, kind: str) -> list[list[str]]:
    """The records of kind `kind` (`node`, `port`, `rnode`, ...) of one of
    Magic's .ext or .res.ext files, each as its words, names unquoted."""
    return [
        [word.strip('"') for word in line.split()]
        for line in ext.splitlines()
        if line.split()[:1] == [kind]
    ]


def _resistors(spice: str) -> list[tuple[str, str, float]]:
    """The resistors of an extracted netlist: their nodes and ohms."""
    resistors = []
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("R"):
            assert _net(words[1]) == _net(words[2]), line
            resistors.append((words[1], words[2], float(words[3])))
    return resistors


def _resistance_between(spice: str, a: str, b: str) -> float:
    """The resistance between nodes `a` and `b` of a resistor network."""
    if a == b:
        # E.g. a net without a network.
        return 0.0
    resistors = [r for r in _resistors(spice) if _net(r[0]) == _net(a)]
    nodes = sorted({node for r in resistors for node in r[:2]})
    index = {node: k for k, node in enumerate(nodes)}
    conductance = np.zeros((len(nodes), len(nodes)))
    for p, q, ohms in resistors:
        i, j = index[p], index[q]
        conductance[[i, j], [i, j]] += 1 / ohms
        conductance[[i, j], [j, i]] -= 1 / ohms
    # Inject 1 A at `a`, take it out at `b`, and ground `b`.
    current = np.zeros(len(nodes))
    current[index[a]] = 1.0
    keep = [k for k in range(len(nodes)) if k != index[b]]
    voltages = np.linalg.solve(conductance[np.ix_(keep, keep)], current[keep])
    return float(voltages[keep.index(index[a])])


# The sheet resistance of "m2" (Metal2 on GF180MCU, met2 on SKY130) in Magic's
# tech files, in ohms.
_M2_SHEET_OHMS = {"gf180mcuD": 0.090, "sky130A": 0.125}
# The bias of m2's drawn width that the parasitic extraction's copy of the
# tech file gives it, as the models do (SKY130's m2_dw; rcx SR.X): a wire's
# resistance a square is of its width as made.
_M2_BIAS_NM = {"gf180mcuD": 0, "sky130A": -39}


class CheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load(PDK)
        self.tech = Tech(self.pdk)
        self.magic = _runfile(MAGIC)
        self.netgen = _runfile(NETGEN)
        self.directory = Path(tempfile.mkdtemp())
        self.block = _nfet(self.pdk, 1)
        self.gds = self._write(_cell(self.block, self.pdk, ONE), "nfet.gds")

    def _write(self, cell: Cell, name: str) -> Path:
        """Writes `cell` and the cells it places to GDS file `name`."""
        path = self.directory / name
        gds.write(cell, self.tech, path)
        return path

    def _lvs(self, reference: str) -> lvs_report_pb2.LvsReport:
        spice = self.directory / "reference.spice"
        spice.write_text(reference)
        report = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, self.gds, spice, self.directory / "lvs"
        )
        self.assertEqual(report.cell, self.block.name)
        return report

    def _reference(self, block: Block) -> str:
        text = subcircuits(block.package, self.pdk)
        return text.replace(block.name, self.block.name)

    def _drc(self, gds: Path) -> reports_pb2.DrcReport:
        """Runs every configured deck, as block layout tests do."""
        return drc_check.drc_report(self.pdk, gds, self.directory / "drc")

    def test_drc_passes_a_clean_layout(self) -> None:
        result = self._drc(self.gds)
        self.assertEqual((result.cell, result.violations), (self.block.name, 0))

    def test_guideline_findings_do_not_enter_drc_gate(self) -> None:
        configured = {
            deck.id: deck
            for deck in load_configuration(
                locate_package(f"{self.pdk.name}/decks.binpb")
            ).decks
        }
        report = report_pb2.Report(
            cell=self.block.name,
            pdk=self.pdk.name,
            violations=1,
            guideline_findings=3,
        )
        rules = report.decks.add(configuration=configured["own"], violations=1)
        rules.rules.add(name="mandatory", kind=rules_pb2.rule).violations.add()
        rules.rules.add(name="soft", kind=rules_pb2.guideline).violations.add()
        guidelines = report.decks.add(
            configuration=configured["guidelines"], guideline_findings=2
        )
        guidelines.rules.add(name="advice", kind=rules_pb2.guideline).violations.add()
        adapted = drc_check.adapt(report)
        self.assertEqual(adapted.violations, 1)
        self.assertEqual([rule.name for rule in adapted.rules], ["mandatory"])
        self.assertEqual(
            [deck.kind for deck in adapted.decks], [reports_pb2.DrcDeck.OWN]
        )
        self.assertEqual([rule.name for rule in adapted.decks[0].rules], ["mandatory"])

    def test_drc_finds_a_narrow_wire(self) -> None:
        dirty = Cell("dirty")
        dirty.add("m2", Rect(0, 0, 100, 2000))
        dirty.freeze()
        result = self._drc(self._write(dirty, "dirty.gds"))
        self.assertGreater(result.violations, 0)
        self.assertEqual(
            sum(rule.violations for rule in result.rules), result.violations
        )
        self.assertTrue(
            any("width" in rule.description for rule in result.rules if rule.violations)
        )

    def test_drc_needs_one_top_cell(self) -> None:
        library = gdstk.Library()
        for name in ("a", "b"):
            library.new_cell(name).add(gdstk.rectangle((0, 0), (1, 1), layer=1))
        gds = self.directory / "two.gds"
        library.write_gds(str(gds))
        with self.assertRaisesRegex(ValueError, "one top cell"):
            self._drc(gds)

    def test_drc_checks_the_drawn_implants(self) -> None:
        """The implants, and SKY130's nitride poly cut, go to the masks as
        drawn, so DRC checks them too, though Magic's deck ignores them."""
        for layer in ("nplus", "pplus", "npc"):
            if not self.tech.has(layer):
                continue
            with self.subTest(layer):
                dirty = Cell("dirty")
                narrow = self.tech.snap_down(self.tech.width(layer) // 2)
                dirty.add(layer, Rect(0, 0, narrow, 4000))
                dirty.freeze()
                result = self._drc(self._write(dirty, f"narrow_{layer}.gds"))
                self.assertGreater(result.violations, 0)

    def _drc_run(self, gds: Path, name: str) -> tuple[int, Path, Path]:
        """The package's run of its decks on `gds`, as DRC's build action
        runs it (`//third_party/drc:check`): its status, its report and its native
        databases."""
        run = self.directory / f"{name}_run.binpb"
        run_files = self.directory / f"{name}_run_files"
        with (
            contextlib.redirect_stdout(io.StringIO()),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            code = drc_program.main(
                [
                    f"--config={locate_package(f'{self.pdk.name}/decks.binpb')}",
                    f"--output-kinds={locate_package(f'{self.pdk.name}/output_kinds.binpb')}",
                    f"--pdk-root={pdk_lib.root(self.pdk)}",
                    f"--package-root={locate_package(f'{self.pdk.name}/own.drc').parent.parent}",
                    f"--gds={gds}",
                    f"--report={run}",
                    f"--files={run_files}",
                ]
            )
        return code, run, run_files

    def _drc_action(self, gds: Path, name: str) -> tuple[Path, Path]:
        """DRC of `gds` as its build action runs it, the package's run of its
        decks and the adapter (layout.bzl's `layout_drc`): the report and the
        directory of KLayout's report that it writes."""
        code, run, run_files = self._drc_run(gds, name)
        self.assertEqual(code, 0)
        report = self.directory / f"{name}.binpb"
        files = self.directory / f"{name}_files"
        programs.run(
            drc_check.ADAPTER,
            [
                f"--report={run}",
                f"--drc={report}",
                f"--run-files={run_files}",
                f"--files={files}",
            ],
            {},
            [],
        )
        return report, files

    def _drc_test(self, report: Path, files: Path, *known: str) -> tuple[int, str]:
        """The DRC test of the report that the action wrote, by what a
        target lists, `known`, each "<check>|<item>||<why>"."""
        outputs = self.directory / "outputs"
        outputs.mkdir(exist_ok=True)
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for entry in known:
            check, item, at_most, why = entry.split("|", 3)
            message = by_check.setdefault(
                check, exceptions_pb2.CheckExceptions(check=check)
            )
            added = message.items.add(name=item, why=why)
            if at_most:
                added.at_most = float(at_most)
        listed: list[str] = []
        with tempfile.TemporaryDirectory(dir=self.directory) as listed_dir:
            for check, message in by_check.items():
                path = Path(listed_dir) / f"{check}.binpb"
                path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{path}")
            code, printed = processes.run(
                processes.ANSWERS,
                [
                    "drc",
                    f"--report={report}",
                    f"--config={signoff_lib.judge_path(pdk_testing.load(self.pdk.name))}",
                    f"--files={files}",
                    *listed,
                ],
                outputs,
            )
        return code, printed

    def test_the_drc_action_and_its_test(self) -> None:
        """The action writes its report whether or not the layout passes,
        each deck with its kind, as a hazard's answer names a deck, its
        options and what it found, the old string of the decks for people,
        and KLayout's report of where each violation is, which names no path
        of the run's, and no log; the test passes the clean layout and
        fails the dirty one, naming the decks' rules, each with its name in
        its deck's report where the deck names its rules (KLayout's)."""
        report, files = self._drc_action(self.gds, "clean")
        written = reports_pb2.DrcReport.FromString(report.read_bytes())
        configured = load_configuration(locate_package(f"{self.pdk.name}/decks.binpb"))
        ids = {deck.id for deck in configured.decks}
        kinds = (
            (reports_pb2.DrcDeck.MAGIC_DRC, "magic_drc"),
            (reports_pb2.DrcDeck.KLAYOUT_DRC, "klayout_drc"),
            (reports_pb2.DrcDeck.MAGIC_ANTENNA, "magic_antenna"),
            (reports_pb2.DrcDeck.OWN, "own"),
        )
        self.assertEqual(
            [deck.kind for deck in written.decks],
            [kind for kind, field in kinds if field in ids],
        )
        for deck in written.decks:
            if deck.kind == reports_pb2.DrcDeck.OWN:
                self.assertTrue(deck.rules)
                self.assertTrue(all(rule.violations == 0 for rule in deck.rules))
            else:
                self.assertFalse(deck.rules)
        if "magic_drc" in ids:
            magic = next(d for d in configured.decks if d.id == "magic_drc")
            self.assertIn(f"magic {magic.magic_drc.style}", written.deck)
        self.assertEqual(
            sorted(path.name for path in files.iterdir()),
            sorted(
                [
                    "drc.lyrdb",
                    *(["own.lyrdb"] if "own" in ids else []),
                    *(["guidelines.lyrdb"] if "guidelines" in ids else []),
                ]
            ),
        )
        if "klayout_drc" in ids:
            config = next(d for d in configured.decks if d.id == "klayout_drc")
            (klayout,) = [
                deck
                for deck in written.decks
                if deck.kind == reports_pb2.DrcDeck.KLAYOUT_DRC
            ]
            self.assertEqual(
                list(klayout.options),
                [f"{v.name}={v.value}" for v in config.klayout_drc.variables],
            )
            lyrdb = (files / "drc.lyrdb").read_text()
            self.assertIn("<original-file>nfet.gds</original-file>", lyrdb)
            self.assertIn(f"script='{config.klayout_drc.deck}'", lyrdb)
            self.assertNotIn(str(self.directory), lyrdb)
            self.assertNotIn(str(pdk_lib.root(self.pdk)), lyrdb)
        code, printed = self._drc_test(report, files)
        if self.pdk.name == "gf180mcuD":
            # This direct-GDS fixture has no cells/provenance input. The
            # guideline reader must expose that uncertainty.
            self.assertEqual(code, 1, printed)
            self.assertIn("DMF.5: 4 landing(s) have no recorded source", printed)
        else:
            self.assertEqual(code, 0, printed)
        dirty = Cell("dirty")
        dirty.add("m2", Rect(0, 0, 100, 2000))
        dirty.freeze()
        report, files = self._drc_action(self._write(dirty, "dirty.gds"), "dirty")
        written = reports_pb2.DrcReport.FromString(report.read_bytes())
        self.assertGreater(written.violations, 0)
        self.assertEqual(
            sum(deck.violations for deck in written.decks), written.violations
        )
        code, printed = self._drc_test(report, files)
        self.assertEqual(code, 1, printed)
        self.assertIn(f"DRC of dirty on {self.pdk.name}: {written.violations}", printed)
        for deck in written.decks:
            named = deck.kind in (
                reports_pb2.DrcDeck.KLAYOUT_DRC,
                reports_pb2.DrcDeck.OWN,
            )
            self.assertTrue(all(bool(rule.name) == named for rule in deck.rules))

    def test_drc_checks_the_antennas(self) -> None:
        """SKY130's own Table Ig output belongs to the antenna hazard."""
        if self.pdk.name != "sky130A":
            self.skipTest("this fixture checks SKY130's Table Ig answer")
        cell = hazard_fixtures.antenna(self.pdk)
        report, files = self._drc_action(self._write(cell, "antenna.gds"), "antenna")
        written = reports_pb2.DrcReport.FromString(report.read_bytes())
        (deck,) = [
            deck for deck in written.decks if deck.kind == reports_pb2.DrcDeck.OWN
        ]
        rule = ".met1.1"
        self.assertTrue(any(r.name == rule and r.violations for r in deck.rules))
        code, printed = self._drc_test(report, files)
        self.assertEqual(code, 1, printed)
        self.assertIn(".met1.1: Table Ig Metal1 EGAR > 400 (antenna)", printed)
        code, printed = self._drc_test(report, files, f"antenna|{rule}||a test")
        self.assertEqual(code, 0, printed)
        self.assertIn(
            ".met1.1: Table Ig Metal1 EGAR > 400 (antenna); known: a test",
            printed,
        )
        code, printed = self._drc_test(report, files, f"drc|{rule}||a test")
        self.assertEqual(code, 1, printed)
        self.assertIn("list it under antenna", printed)

    def test_a_drc_action_that_cant_check_writes_no_report(self) -> None:
        """A layout that the decks can't check, a GDS of two top cells,
        fails the action, so that no report says it passed; and the test
        refuses an empty report."""
        library = gdstk.Library()
        for name in ("a", "b"):
            library.new_cell(name).add(gdstk.rectangle((0, 0), (1, 1), layer=1))
        two = self.directory / "two.gds"
        library.write_gds(str(two))
        code, report, _ = self._drc_run(two, "two")
        self.assertEqual(code, 2)
        self.assertFalse(report.exists())
        report.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "is no DrcReport: it names no cell"):
            self._drc_test(report, self.directory)

    def test_extracted_device_simulates_like_the_schematic(self) -> None:
        """Catches sizes in the extracted netlist that the simulator reads
        differently, e.g. in other units; parasitics change DC little, and
        the stress of the diffusion's length, where the models have it,
        more (the PDKs' conformance tests hold its units).

        Both are in one testbench, as a post-layout block is next to other
        devices, so that settings in the extracted netlist that would change
        how other devices are read (such as `.option scale`) show too.
        """
        dut = verified.extract_verified(
            self.magic, self.netgen, self.pdk, self.gds, self.block, self.directory
        ).block
        # Where the PDK's subcircuits take Ledare's estimate of the stress,
        # at the estimate's own scale, as a spec check gives an extracted
        # block that takes it: the netlister refuses an extracted finger
        # without a scale.
        if simulation_lib.simulation_of(self.pdk).HasField("stress_subcircuits"):
            dut = replace(dut, stress_scale=1.0)
        (condition,) = nominal.resolve(self.pdk)
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VG", parts.vsource(condition.vdd / 2), p="g", n="gnd")
        for name, device in (("SCHEMATIC", self.block), ("LAYOUT", dut)):
            bench.add(
                f"V{name}", parts.vsource(condition.vdd / 2), p=f"d_{name}", n="gnd"
            )
            bench.add(name, device, d=f"d_{name}", g="g", s="gnd")
        (result,) = analysed(bench.build("bench", [ground("gnd")]), [Op()], condition)
        schematic = abs(result.scalar_i("VSCHEMATIC"))
        layout = abs(result.scalar_i("VLAYOUT"))
        self.assertGreater(schematic, 1e-6)
        # The layout's wire resistance takes a little off, and on sky130A
        # the stress of M1's diffusion, shorter than its models' reference
        # lengths, 12 % more, as on gf180mcuD Ledare's estimate of it moves
        # it; wrong units would be off by orders of magnitude.
        self.assertAlmostEqual(layout / schematic, 1, delta=0.2)

    def _drain_wire(self, length: int) -> Path:
        """`self.block`'s layout, from `ONE`, its drain's pin moved from D
        to the end of `length` nm of minimum-width "m2" wire that goes on
        from the right end of the drain's m2. Returns the GDS file."""
        drawn = _cell(self.block, self.pdk, ONE)
        cell = Cell(self.block.name)
        for shape in drawn.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        for pin in drawn.pins:
            if pin.net != "d":
                cell.pin(pin.net, pin.layer, pin.rect)
        track = max(
            (s.rect for s in drawn.shapes if s.layer == "m2" and s.net == "d"),
            key=lambda rect: rect.x1,
        )
        width = self.tech.width("m2")
        y0 = track.cy - width // 2
        wire = Rect(track.x1 - width, y0, track.x1 + length, y0 + width)
        cell.add("m2", wire, "d")
        cell.pin("d", "m2", Rect(wire.x1 - width, wire.y0, wire.x1, wire.y1))
        cell.freeze()
        self.assertEqual(connectivity.check(cell.shapes, self.tech), [])
        return self._write(cell, f"drain_wire_{length}.gds")

    def _drain_wire_resistance(self, length: int) -> float:
        """The resistance from the drain pin to the nearest of the
        transistor's drain terminals, with `length` nm of minimum-width wire
        between them."""
        gds = self._drain_wire(length)
        text = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, gds, self.directory / f"pex_{length}"
            )
        )
        terminals = {
            node
            for line in text.splitlines()
            if line.startswith("X")
            for node in (line.split()[1], line.split()[3])
            if _net(node) == "d"
        }
        return min(_resistance_between(text, "d", t) for t in terminals)

    def test_extraction_has_wire_resistance(self) -> None:
        """A long, narrow wire between the drain pin and the transistor adds
        its resistance, of its width as made."""
        length = 60_000
        width = self.tech.width("m2") + _M2_BIAS_NM[PDK]
        wire_ohms = _M2_SHEET_OHMS[PDK] * length / width
        # Over Magic's default threshold for extracting a net's resistance.
        self.assertGreater(wire_ohms, 10)
        added = self._drain_wire_resistance(length) - self._drain_wire_resistance(0)
        self.assertAlmostEqual(added, wire_ohms, delta=0.05 * wire_ohms)

    def _lumped(self, gds: Path, workdir: Path) -> str:
        """The netlist of `gds` extracted as for simulation, but with each
        net's capacitances on one node instead of its resistor network.

        Magic's extraction for resistance fills the substrate with p-well,
        which on SKY130 gives "li" over a diffusion contact 1.3 aF to the
        substrate that extraction without resistance leaves out; this
        extraction does the same, so that only the networks differ. It
        reads the parasitic extraction's copy of the tech file too.
        """
        netlist = workdir / "extracted.spice"
        script = (
            magic_testing.load_top_cell(gds)
            + f"""
extract do capacitance
extract do coupling
extract do resistance
extract all
ext2spice extresist off
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o {netlist}
"""
        )
        magic_testing.run_magic(self.magic, self.pdk, script, workdir, parasitics=True)
        return netlist.read_text()

    def _strap(self) -> Block:
        """M1's drain x on M2's gate, as STAGE draws them."""
        netlist = Netlist()
        core = self.pdk.device_class("core")
        nmos = core.nmos(w=units.um(4), l=2 * core.min_length_nm)
        netlist.add("M1", nmos, d="x", g="g", s="s", b="s")
        netlist.add("M2", nmos, d="y", g="x", s="s", b="s")
        return netlist.build("strap", [inp("g"), out("y"), ground("s")])

    def test_extraction_keeps_every_nets_capacitance(self) -> None:
        """Every net has the capacitances with its resistor network that it
        has without: one without a label (x, from M1's drain to M2's gate),
        whose network replaces it, and those with one, among them g's and
        y's pins, straps that Magic's tiles split (see
        test_extraction_keeps_a_pins_nodes_within_their_tiles)."""
        block = self._strap()
        gds = self._write(_cell(block, self.pdk, STAGE), "strap.gds")
        workdir = self.directory / "pex"
        spice = extraction_check.extract_parasitics(self.magic, self.pdk, gds, workdir)
        # x's resistor network replaced it.
        networks = (workdir / f"{block.name}.res.ext").read_text()
        self.assertIn("killnode", networks)
        with_resistance = _capacitances(extraction_testing.text_of(spice))
        without = _capacitances(self._lumped(gds, self.directory / "c"))
        self.assertEqual(
            sorted(map(sorted, with_resistance)), sorted(map(sorted, without))
        )
        for nets, value in without.items():
            # Magic's capacitances with resistance differ in the fifth digit.
            self.assertAlmostEqual(
                with_resistance[nets], value, delta=1e-3 * value, msg=sorted(nets)
            )

    def _raw_extresist(
        self,
        gds_path: Path,
        cell_name: str,
        workdir: Path,
        *,
        reference: bool = False,
    ) -> tuple[str, str]:
        """Runs Magic resistance extraction with simplification disabled (and
        optionally `extresist reference on` to keep every tile-cut node before
        degree-2 folding) and returns `(ext_text, res_ext_text)`."""
        mode = "extresist reference on\n" if reference else "extresist simplify off\n"
        magic_testing.run_magic(
            self.magic,
            self.pdk,
            magic_testing.load_top_cell(gds_path)
            + f"""
extract do capacitance
extract do coupling
extract do resistance
extresist threshold 0
extresist mindelay 0
extresist prune 0
{mode}extract all
""",
            workdir,
            parasitics=True,
        )
        return (
            (workdir / f"{cell_name}.ext").read_text(),
            (workdir / f"{cell_name}.res.ext").read_text(),
        )

    @staticmethod
    def _rect_center(x0: int, y0: int, x1: int, y1: int) -> tuple[int, int]:
        """Integer centre matching Magic's `ResRectCenter()` (C `/` toward 0)."""
        sx, sy = x0 + x1, y0 + y1
        cx = -(abs(sx) // 2) if sx < 0 else sx // 2
        cy = -(abs(sy) // 2) if sy < 0 else sy // 2
        return (cx, cy)

    def _assert_ports_centred_in_raw_ext(
        self, ext: str, res_ext: str, expected_ports: dict[str, int]
    ) -> None:
        """Asserts that `ext` has the expected ports and pin-rectangle counts,
        and that every port rectangle gets one centred `rnode` in `res_ext`,
        non-negative compensated substrate capacitance, and no leftover unnamed
        `r_ll` origin node."""
        rnodes = _records(res_ext, "rnode")
        nodecaps = {w[1]: float(w[3]) for w in _records(ext, "node")}
        for words in rnodes:
            self.assertGreaterEqual(
                float(words[3]) + nodecaps.get(words[1], 0), -1e-6, words
            )
        ports: dict[str, list[tuple[int, int, int, int]]] = {}
        for _, pin, _, *corners, _ in _records(ext, "port"):
            x0, y0, x1, y1 = map(int, corners)
            ports.setdefault(pin, []).append((x0, y0, x1, y1))
        self.assertEqual(
            {pin: len(rects) for pin, rects in ports.items()},
            expected_ports,
        )
        for pin, rects in ports.items():
            expected_centers = {
                self._rect_center(x0, y0, x1, y1) for x0, y0, x1, y1 in rects
            }
            actual = [(int(w[4]), int(w[5])) for w in rnodes if w[1] == pin]
            self.assertEqual(len(actual), len(rects), (pin, actual, rects))
            self.assertEqual(set(actual), expected_centers, (pin, actual, rects))
            rlls = {(x0, y0) for x0, y0, _, _ in rects} - expected_centers
            phantom = [
                (w[1], int(w[4]), int(w[5]))
                for w in rnodes
                if _net(w[1]) == pin and w[1] != pin and (int(w[4]), int(w[5])) in rlls
            ]
            self.assertEqual(phantom, [], (pin, "leftover r_ll origin node"))

    def test_extraction_keeps_a_pins_nodes_within_their_tiles(self) -> None:
        """Each pin rectangle gets one centred node in its net's resistor
        network, within the tile holding its centre, even when the pin spans
        several of Magic's tiles (as STAGE's g, s and y straps do where via
        pads split them; Magic is patched for this by
        extresist_port_center.patch in third_party/magic). Unpatched, Magic
        attached a port node in every tile at the pin's lower-left corner
        r_ll (outside other tiles, taking negative substrate capacitance, and
        shorting across splits), and ResProcessNode() seeded DRIVEONLY
        extraction at r_ll. Simplification is disabled here to inspect raw
        node placement and verify no phantom unnamed r_ll origin node remains.
        A retained node's negative rnode compensates its original substrate
        capacitance; after adding that back no node may be negative. The
        conservation test above checks the physical capacitances with
        simplification enabled."""
        block = self._strap()
        gds = self._write(_cell(block, self.pdk, STAGE), "strap.gds")
        ext, res_ext = self._raw_extresist(
            gds, block.name, self.directory / "strap_pex"
        )
        self._assert_ports_centred_in_raw_ext(ext, res_ext, {"g": 1, "s": 1, "y": 1})

    def _mirrored_pair_on_m2(
        self,
        name: str,
        *,
        axis: str,
        length: int,
        split_stubs: bool = False,
        pin_mode: str = "full",
    ) -> Path:
        """Builds two mirror-image copies of `ONE` (`g1`/`g2`, shared `s`)
        joined by an `m2` strap of `length` nm along `axis` (`"x"` or `"y"`),
        or (`pin_mode="edge_pair"`) with separate mirror-image `d1`/`d2`
        vertical pins of `length` nm. `pin_mode="two_ends"` places two
        separate pin rectangles on `d` at the ends of the strap; `split_stubs`
        adds symmetric `m2` stubs along the strap away from its centre so
        Magic fractures the metal under the pin into multiple tiles."""
        drawn = _cell(self.block, self.pdk, ONE)
        cell = Cell(name)
        width = self.tech.width("m2")
        drain_m2 = max(
            (s.rect for s in drawn.shapes if s.layer == "m2" and s.net == "d"),
            key=lambda r: r.x1,
        )
        max_x = max(s.rect.x1 for s in drawn.shapes)
        min_x = min(s.rect.x0 for s in drawn.shapes)
        max_y = max(s.rect.y1 for s in drawn.shapes)
        min_y = min(s.rect.y0 for s in drawn.shapes)
        s_m1 = min(
            (s.rect for s in drawn.shapes if s.layer == "m1" and s.net == "s"),
            key=lambda r: r.y0,
        )

        def copy_instance(
            mirror: bool,
            *,
            x_mirror2: int | None = None,
            y_mirror2: int | None = None,
            drain_net: str,
            gate_net: str,
        ) -> None:
            net_map = {"d": drain_net, "g": gate_net, "s": "s"}

            def xform(r: Rect) -> Rect:
                if not mirror:
                    return r
                if x_mirror2 is not None:
                    return Rect(x_mirror2 - r.x1, r.y0, x_mirror2 - r.x0, r.y1)
                assert y_mirror2 is not None
                return Rect(r.x0, y_mirror2 - r.y1, r.x1, y_mirror2 - r.y0)

            for shape in drawn.shapes:
                cell.add(
                    shape.layer,
                    xform(shape.rect),
                    net_map.get(shape.net, shape.net),
                )
            for pin in drawn.pins:
                if pin.net != "d":
                    cell.pin(net_map[pin.net], pin.layer, xform(pin.rect))

        if axis == "x":
            gap = 2_000
            x_start = max_x + gap
            x_end = x_start + length
            x_mirror2 = x_start + x_end
            copy_instance(False, drain_net="d", gate_net="g1")
            copy_instance(True, x_mirror2=x_mirror2, drain_net="d", gate_net="g2")
            y0 = drain_m2.cy - width // 2
            y1 = y0 + width
            # Bridge each drain to its end of the strap, and draw the strap.
            cell.add("m2", Rect(drain_m2.x1 - width, y0, x_start, y1), "d")
            cell.add(
                "m2",
                Rect(x_end, y0, x_mirror2 - drain_m2.x1 + width, y1),
                "d",
            )
            strap = Rect(x_start, y0, x_end, y1)
            cell.add("m2", strap, "d")
            if pin_mode == "full":
                cell.pin("d", "m2", strap)
            elif pin_mode == "two_ends":
                end_len = 4_000
                cell.pin("d", "m2", Rect(x_start, y0, x_start + end_len, y1))
                cell.pin("d", "m2", Rect(x_end - end_len, y0, x_end, y1))
            else:
                raise ValueError(pin_mode)
            # Join both copies' source rails below the cells on m1.
            rail_y1 = min_y - 2_000
            rail_y0 = rail_y1 - self.tech.width("m1")
            cell.add("m1", Rect(s_m1.x0, rail_y0, s_m1.x1, s_m1.y0), "s")
            cell.add(
                "m1",
                Rect(x_mirror2 - s_m1.x1, rail_y0, x_mirror2 - s_m1.x0, s_m1.y0),
                "s",
            )
            cell.add("m1", Rect(s_m1.x0, rail_y0, x_mirror2 - s_m1.x0, rail_y1), "s")
        elif axis == "y":
            x_col = max_x + 2_000
            x_col1 = x_col + width
            y_start = max_y + 2_000
            y_end = y_start + length
            y_mirror2 = y_start + y_end
            d1_net, d2_net = ("d1", "d2") if pin_mode == "edge_pair" else ("d", "d")
            copy_instance(False, drain_net=d1_net, gate_net="g1")
            copy_instance(True, y_mirror2=y_mirror2, drain_net=d2_net, gate_net="g2")
            y0_bot = drain_m2.cy - width // 2
            y1_bot = y0_bot + width
            y0_top = y_mirror2 - y1_bot
            y1_top = y_mirror2 - y0_bot
            # Horizontal bridge from each drain to the vertical column at x_col.
            cell.add("m2", Rect(drain_m2.x1 - width, y0_bot, x_col1, y1_bot), d1_net)
            cell.add("m2", Rect(drain_m2.x1 - width, y0_top, x_col1, y1_top), d2_net)
            if pin_mode == "full":
                cell.add("m2", Rect(x_col, y0_bot, x_col1, y_start), "d")
                cell.add("m2", Rect(x_col, y_end, x_col1, y1_top), "d")
                strap = Rect(x_col, y_start, x_col1, y_end)
                cell.add("m2", strap, "d")
                if split_stubs:
                    # Two symmetric horizontal stubs at 1/4 and 3/4 fracture
                    # Magic's maximal-horizontal-strip tiling of the vertical
                    # strap into five tiles without touching its centre.
                    stub_w = 1_000
                    for q in (y_start + length // 4, y_end - length // 4):
                        cell.add(
                            "m2",
                            Rect(
                                x_col1, q - width // 2, x_col1 + stub_w, q + width // 2
                            ),
                            "d",
                        )
                cell.pin("d", "m2", strap)
            elif pin_mode == "edge_pair":
                # Two mirror-image vertical edge pins: d1 extends downward from
                # the bottom drain, d2 extends upward from the top drain.
                pin1 = Rect(x_col, y0_bot - length, x_col1, y0_bot)
                pin2 = Rect(x_col, y1_top, x_col1, y1_top + length)
                cell.add("m2", pin1, "d1")
                cell.add("m2", pin2, "d2")
                cell.pin("d1", "m2", pin1)
                cell.pin("d2", "m2", pin2)
            else:
                raise ValueError(pin_mode)
            # Join both copies' source rails outside the cells on m1 (down from
            # s_m1 below the cell, left past min_x, then vertically up to the
            # mirrored copy).
            m1_w = self.tech.width("m1")
            bot_y1 = min_y - 2_000
            bot_y0 = bot_y1 - m1_w
            top_y0 = y_mirror2 - bot_y1
            top_y1 = y_mirror2 - bot_y0
            rail_x1 = min_x - 2_000
            rail_x0 = rail_x1 - m1_w
            cell.add("m1", Rect(s_m1.x0, bot_y0, s_m1.x1, s_m1.y0), "s")
            cell.add("m1", Rect(rail_x0, bot_y0, s_m1.x1, bot_y1), "s")
            cell.add(
                "m1",
                Rect(s_m1.x0, y_mirror2 - s_m1.y0, s_m1.x1, top_y1),
                "s",
            )
            cell.add("m1", Rect(rail_x0, top_y0, s_m1.x1, top_y1), "s")
            cell.add("m1", Rect(rail_x0, bot_y0, rail_x1, top_y1), "s")
        else:
            raise ValueError(axis)

        cell.freeze()
        self.assertEqual(connectivity.check(cell.shapes, self.tech), [])
        return self._write(cell, f"{name}.gds")

    @staticmethod
    def _drain_resistance_by_gate(spice: str, drain_net: str, gate_net: str) -> float:
        """Minimum resistance from port `drain_net` to the drain terminals of
        devices whose gate belongs to `gate_net`."""
        terminals = {
            node
            for line in spice.splitlines()
            if line.startswith("X") and _net(line.split()[2]) == gate_net
            for node in (line.split()[1], line.split()[3])
            if _net(node) == drain_net
        }
        assert terminals, (drain_net, gate_net)
        return min(_resistance_between(spice, drain_net, t) for t in terminals)

    def test_extraction_centres_horizontal_strap_pin_and_conserves_capacitance(
        self,
    ) -> None:
        """A full-length horizontal strap pin feeds at its centre: mirror-x
        ends see equal resistance (each half the strap's wire resistance, not
        shorted along the pin), and capacitance is conserved."""
        length = 60_000
        width = self.tech.width("m2") + _M2_BIAS_NM[PDK]
        half_strap_ohms = _M2_SHEET_OHMS[PDK] * (length / 2) / width

        plain_gds = self._mirrored_pair_on_m2("hstrap_plain", axis="x", length=length)
        plain_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, plain_gds, self.directory / "hstrap_plain"
            )
        )
        r_left = self._drain_resistance_by_gate(plain_spice, "d", "g1")
        r_right = self._drain_resistance_by_gate(plain_spice, "d", "g2")
        self.assertAlmostEqual(r_left, r_right, delta=0.01 * max(r_left, r_right))
        # Each side sees half the strap's resistance (not shorted along the pin,
        # and not biased to one end).
        short_gds = self._mirrored_pair_on_m2("hstrap_short", axis="x", length=4_000)
        short_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, short_gds, self.directory / "hstrap_short"
            )
        )
        r_short = self._drain_resistance_by_gate(short_spice, "d", "g1")
        expected_added = _M2_SHEET_OHMS[PDK] * ((length - 4_000) / 2) / width
        self.assertAlmostEqual(
            r_left - r_short, expected_added, delta=0.05 * expected_added
        )
        self.assertGreater(half_strap_ohms, 5.0)

        # Capacitance is conserved with the centred port.
        with_r = _capacitances(plain_spice)
        without_r = _capacitances(
            self._lumped(plain_gds, self.directory / "hstrap_lumped")
        )
        self.assertEqual(sorted(map(sorted, with_r)), sorted(map(sorted, without_r)))
        for nets, value in without_r.items():
            self.assertAlmostEqual(
                with_r[nets], value, delta=1e-3 * value, msg=sorted(nets)
            )

    def test_extraction_centres_vertical_strap_ignores_tile_splits_and_mirror_edge_pins(
        self,
    ) -> None:
        """A full-height vertical column pin feeds at its vertical centre
        (mirror-y ends see equal resistance), splitting the vertical strap into
        multiple tiles with horizontal stubs leaves one centred port node and
        does not short across the splits, and mirror-image vertical edge pins
        (one extending downward, one upward) both feed at their centres rather
        than one at its outer corner and the other at its inner corner."""
        length = 60_000
        width = self.tech.width("m2") + _M2_BIAS_NM[PDK]
        vstrap_gds = self._mirrored_pair_on_m2("vstrap_full", axis="y", length=length)
        ext, plain_res_ext = self._raw_extresist(
            vstrap_gds,
            "vstrap_full",
            self.directory / "vstrap_full_raw",
            reference=True,
        )
        self._assert_ports_centred_in_raw_ext(
            ext, plain_res_ext, {"d": 1, "g1": 1, "g2": 1, "s": 2}
        )
        plain_d_nodes = [
            w for w in _records(plain_res_ext, "rnode") if _net(w[1]) == "d"
        ]
        vstrap_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, vstrap_gds, self.directory / "vstrap_full"
            )
        )
        r_bot = self._drain_resistance_by_gate(vstrap_spice, "d", "g1")
        r_top = self._drain_resistance_by_gate(vstrap_spice, "d", "g2")
        self.assertAlmostEqual(r_bot, r_top, delta=0.01 * max(r_bot, r_top))

        # Splitting the vertical strap into five tiles with horizontal stubs
        # leaves one centred port node and does not short the strap resistance.
        split_gds = self._mirrored_pair_on_m2(
            "vstrap_split", axis="y", length=length, split_stubs=True
        )
        split_ext, split_res_ext = self._raw_extresist(
            split_gds,
            "vstrap_split",
            self.directory / "vstrap_split_raw",
            reference=True,
        )
        self._assert_ports_centred_in_raw_ext(
            split_ext, split_res_ext, {"d": 1, "g1": 1, "g2": 1, "s": 2}
        )
        split_d_nodes = [
            w for w in _records(split_res_ext, "rnode") if _net(w[1]) == "d"
        ]
        self.assertGreater(
            len(split_d_nodes),
            len(plain_d_nodes),
            "horizontal stubs must split the vertical strap into additional tiles",
        )
        split_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, split_gds, self.directory / "vstrap_split"
            )
        )
        r_split_bot = self._drain_resistance_by_gate(split_spice, "d", "g1")
        r_split_top = self._drain_resistance_by_gate(split_spice, "d", "g2")
        self.assertAlmostEqual(
            r_split_bot, r_split_top, delta=0.01 * max(r_split_bot, r_split_top)
        )
        self.assertAlmostEqual(r_split_bot, r_bot, delta=0.03 * r_bot)

        edge_len = 24_000
        edge_gds = self._mirrored_pair_on_m2(
            "vedge_pair", axis="y", length=edge_len, pin_mode="edge_pair"
        )
        edge_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, edge_gds, self.directory / "vedge_pair"
            )
        )
        r_d1 = self._drain_resistance_by_gate(edge_spice, "d1", "g1")
        r_d2 = self._drain_resistance_by_gate(edge_spice, "d2", "g2")
        self.assertAlmostEqual(r_d1, r_d2, delta=0.01 * max(r_d1, r_d2))
        # Each edge pin feeds at its midpoint, adding half its length; before
        # centring, d1 and d2 differed by the full pin length.
        half_edge_ohms = _M2_SHEET_OHMS[PDK] * (edge_len / 2) / width
        self.assertGreater(r_d1, half_edge_ohms)
        self.assertGreater(r_d2, half_edge_ohms)

    def test_extraction_keeps_multiple_separate_pin_rectangles_per_port(self) -> None:
        """Multiple intentional pin rectangles on the same port each get their
        own centred attachment and are merged into the single port node."""
        length = 60_000
        width = self.tech.width("m2") + _M2_BIAS_NM[PDK]
        two_gds = self._mirrored_pair_on_m2(
            "hstrap_two_pins", axis="x", length=length, pin_mode="two_ends"
        )
        ext, res_ext = self._raw_extresist(
            two_gds, "hstrap_two_pins", self.directory / "hstrap_two_pins_raw"
        )
        self._assert_ports_centred_in_raw_ext(
            ext, res_ext, {"d": 2, "g1": 1, "g2": 1, "s": 2}
        )
        two_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, two_gds, self.directory / "hstrap_two_pins"
            )
        )
        r_left = self._drain_resistance_by_gate(two_spice, "d", "g1")
        r_right = self._drain_resistance_by_gate(two_spice, "d", "g2")
        self.assertAlmostEqual(r_left, r_right, delta=0.01 * max(r_left, r_right))

        single_gds = self._mirrored_pair_on_m2(
            "hstrap_one_pin", axis="x", length=length, pin_mode="full"
        )
        single_spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, single_gds, self.directory / "hstrap_one_pin"
            )
        )
        r_single = self._drain_resistance_by_gate(single_spice, "d", "g1")
        # Each end pin is 4 um long (centre 2 um from its end), saving 28 um
        # relative to a single centred attachment 30 um from each end.
        saved_ohms = _M2_SHEET_OHMS[PDK] * ((length / 2) - 2_000) / width
        self.assertAlmostEqual(r_single - r_left, saved_ohms, delta=0.05 * saved_ohms)

    def test_extraction_keeps_capacitance_with_a_nonunit_scale(self) -> None:
        """Changing the tech file's capacitance unit leaves physical
        capacitances unchanged, for retained pins and a killed inner net.
        Both pinned PDKs use cscale 1, hiding a second division by cscale
        in upstream ResPrintExtNode (extresist_capacitance.patch)."""
        block = self._strap()
        gds = self._write(_cell(block, self.pdk, STAGE), "strap.gds")
        normal = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "normal"
        )
        (filename,) = magic_testing.run_magic(
            self.magic,
            self.pdk,
            f'puts "{magic_testing.MARK} [tech filename]"',
            self.directory / "technology",
            parasitics=True,
        )
        # The root technology includes sibling sections. Keep that tree so
        # loading the copy also uses the modified extraction section.
        scaled_directory = self.directory / "scaled_technology"
        scaled_directory.mkdir()
        count = 0
        for source in Path(filename).parent.glob("*.tech"):
            tech, changed = re.subn(
                r"(?m)^([ \t]*cscale[ \t]+)1[ \t]*$",
                r"\g<1>7",
                source.read_text(),
            )
            count += changed
            (scaled_directory / source.name).write_text(tech)
        self.assertGreater(count, 0)
        scaled_tech = scaled_directory / Path(filename).name
        # The program loads the rc file that it is given by its own path,
        # `--magicrc`, in place of the extraction tool's configuration, which
        # names its rc file under the PDK's root alone: a copy of the PDK's
        # that loads the scaled technology.
        rc = Path(magic_testing.extraction_config(self.pdk).magicrc).name
        script, loads = re.subn(
            r"(?m)^tech load .*$",
            lambda _: f"tech load {magic_testing.tcl_string(str(scaled_tech))}",
            (Path(filename).parent / rc).read_text(),
        )
        self.assertEqual(loads, 1)
        (scaled_directory / rc).write_text(script)
        netlist = extraction_check.extract_parasitics(
            self.magic,
            self.pdk,
            gds,
            self.directory / "scaled",
            magicrc=scaled_directory / rc,
        )
        for suffix in (".ext", ".res.ext"):
            raw = (self.directory / "scaled" / f"{block.name}{suffix}").read_text()
            (scale,) = _records(raw, "scale")
            self.assertEqual(float(scale[2]), 7, "the copied cscale must be loaded")
        expected = _capacitances(extraction_testing.text_of(normal))
        actual = _capacitances(extraction_testing.text_of(netlist))
        self.assertEqual(expected.keys(), actual.keys())
        self.assertGreater(sum(expected.values()), 0)
        for nets, value in expected.items():
            self.assertAlmostEqual(actual[nets], value, delta=1e-3 * value, msg=nets)

    def test_extraction_writes_capacitances_to_six_digits(self) -> None:
        """ext2spice writes a capacitance to six significant digits at
        least, where it wrote five decimals of femtofarads: unpatched, it
        wrote this test's 0.3 aF and 0.45 aF as 0 and its 5.05516 aF as
        0.00506f. A resistor network shares out its net's capacitance to the
        substrate over its nodes, many of them alike, and their rounding
        added up (Magic is patched for this: ext2spice_small_values.patch in
        third_party/magic). A .ext file of Ledare's own, of two nodes with 0.45 aF
        and 5.05516 aF to the substrate and 0.3 aF between them, which
        ext2spice reads alone."""
        workdir = self.directory / "small_values"
        workdir.mkdir()
        (workdir / "small.ext").write_text(
            f"tech {self.pdk.name}\n"
            'port "a" 0 0 0 10 10 m1\n'
            'port "b" 1 100 0 110 10 m1\n'
            'node "a" 0 0.45 0 0 m1\n'
            'node "b" 0 5.05516 100 0 m1\n'
            'cap "a" "b" 0.3\n'
        )
        script = """
ext2spice format ngspice
ext2spice cthresh 0
ext2spice -o small.spice small
"""
        magic_testing.run_magic(self.magic, self.pdk, script, workdir)
        self.assertEqual(
            _capacitances((workdir / "small.spice").read_text()),
            {
                frozenset(("a", "b")): 0.0003,
                frozenset(("a", "0")): 0.00045,
                frozenset(("b", "0")): 0.00505516,
            },
        )

    def test_extraction_writes_a_resistor_at_its_value(self) -> None:
        """ext2spice writes a resistor at the value of its record, where
        Magic's reader added half a milliohm to each, which rounded the value
        while it was an integer: 0.4 mOhm, under the least of Ledare's
        netlists, as 0.9 mOhm, and 26.2306 ohms as 26.2311 (Magic is
        patched for this: efread_resistance_offset.patch in
        third_party/magic). A .ext file of Ledare's own, of a network's two
        resistors in ohms under `scale 1000`, as extresist writes them in
        its .res.ext file, which ext2spice reads alone."""
        workdir = self.directory / "resistors"
        workdir.mkdir()
        (workdir / "resistors.ext").write_text(
            f"tech {self.pdk.name}\n"
            "scale 1000 1 1\n"
            'port "x" 0 0 0 10 10 m1\n'
            'node "x" 0 0 0 0 m1\n'
            'node "x.n0" 0 0 50 0 m1\n'
            'node "x.n1" 0 0 100 0 m1\n'
            'resist "x" "x.n0" 0.0004\n'
            'resist "x.n0" "x.n1" 26.2306\n'
        )
        script = """
ext2spice format ngspice
ext2spice -o resistors.spice resistors
"""
        magic_testing.run_magic(self.magic, self.pdk, script, workdir)
        self.assertEqual(
            sorted(_resistors((workdir / "resistors.spice").read_text())),
            [("x", "x.n0", 0.0004), ("x.n0", "x.n1", 26.2306)],
        )

    def test_nets_of_narrow_transistors_get_networks(self) -> None:
        """A net without a label between transistors less than twice as wide
        as long, whose W/L Magic's extresist truncated to 0, gets a resistor
        network as other nets do: here a mirror's diode, as in an OTA's
        load."""
        netlist = Netlist()
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(1))
        netlist.add("M1", nmos, d="x", g="x", s="s", b="s")
        netlist.add("M2", nmos, d="y", g="x", s="s", b="s")
        block = netlist.build("mirror", [out("y"), ground("s")])
        gds = self._write(_cell(block, self.pdk, MIRROR), "mirror.gds")
        spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, gds, self.directory / "mirror"
            )
        )
        # M2's gate, at its drain y.
        (gate,) = {
            words[2]
            for words in map(str.split, spice.splitlines())
            if words[:1] and words[0][0] == "X" and "y" in map(_net, words[1:4:2])
        }
        networks = {_net(a) for a, _, _ in _resistors(spice)}
        self.assertIn(_net(gate), networks, spice)

    def _chain_cell(self) -> Cell:
        """The cell of Ledare's shared chain of two stages, a parent of two
        blocks, each with a net of its own, x, as its build drew it."""
        return from_library(
            cell_pb2.Library.FromString(
                testing.built("chain", self.pdk.name).cells.read_bytes()
            )
        )

    def _chain(self) -> tuple[Block, Path]:
        """The shared chain's block and its GDS before fill, written from
        the cells that its build drew."""
        block = chain(testing.parameters(self.pdk.name), self.pdk)
        return block, self._write(self._chain_cell(), "chain_hierarchy.gds")

    def test_lvs_compares_the_hierarchy(self) -> None:
        """The layout's cells are the schematic's modules, so LVS compares
        each stage's cell with its subcircuit, and then the chain with
        those cells as black boxes."""
        block, gds = self._chain()
        modules = [block.instance(name).name for name in ("X1", "X2")]
        self.assertEqual(
            sorted(cell.name for cell in gdstk.read_gds(str(gds)).cells),
            sorted([block.name, *modules]),
        )
        reference = self.directory / "chain_reference.spice"
        reference.write_text(subcircuits(block.package, self.pdk))
        result = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, gds, reference, self.directory / "lvs"
        )
        self.assertEqual(result.cell, block.name)
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)
        report = (self.directory / "lvs" / "lvs.report").read_text()
        for module in modules:
            self.assertIn(f"Circuit 2: {module}", report)

        # X2's input on the chain's input instead of X1's output.
        netlist = Netlist()
        p = testing.parameters(self.pdk.name)
        x1, x2 = chain_stage(p.first, self.pdk), chain_stage(p.second, self.pdk)
        netlist.add("X1", x1, a="a", y=no_connect("mid"), vss="vss")
        netlist.add("X2", x2, a="a", y="y", vss="vss")
        wrong = netlist.build("chain", [inp("a"), out("y"), ground("vss")])
        reference.write_text(
            subcircuits(wrong.package, self.pdk).replace(wrong.name, block.name)
        )
        result = lvs_check.lvs_report(
            self.magic,
            self.netgen,
            self.pdk,
            gds,
            reference,
            self.directory / "lvs_wrong",
        )
        self.assertFalse(result.netlists_match, result.result)

    def test_drc_finds_errors_in_subcells(self) -> None:
        """A narrow wire in a cell used twice."""
        clean = transistor_layout(units.um(4), self.pdk)
        dirty = Cell("dirty")
        for shape in clean.shapes:
            dirty.add(shape.layer, shape.rect, shape.net)
        box = clean.bbox
        dirty.add("m2", Rect(box.x1 + 2000, box.y0, box.x1 + 2100, box.y0 + 2000))
        dirty.freeze()
        top = Cell("top")
        top.place("X1", dirty)
        top.place("X2", dirty).move(0, box.height + 2000)
        top.freeze()
        gds = self._write(top, "dirty_hierarchy.gds")
        result = drc_check.drc_report(self.pdk, gds, self.directory / "drc")
        self.assertEqual(result.cell, "top")
        self.assertGreater(result.violations, 0)
        self.assertTrue(
            any("width" in rule.description for rule in result.rules if rule.violations)
        )

    def test_hierarchical_layout_is_extracted_flat(self) -> None:
        """One subcircuit, with the chain's ports and the capacitance between
        each two of its nets, those inside its blocks named by their
        instances, each within 0.1 % of Magic's lumped extraction, without
        resistance, of the same layout flattened as the extraction flattens
        it, the flat copy that it names the nets of. Not of the hierarchy, which counts a net
        inside a block's capacitance to the substrate twice where the
        blocks meet (decisions/signoff.md, "Post-layout netlists of
        hierarchical layouts are extracted flat")."""
        block, gds = self._chain()
        post_layout = verified.extract_verified(
            self.magic, self.netgen, self.pdk, gds, block, self.directory
        )
        spice = extraction_testing.text(post_layout.extraction)
        dut = post_layout.block
        self.assertEqual(sorted(dut.connections), ["a", "vss", "y"])
        flat = _capacitances(spice)
        self.assertGreater(sum(flat.values()), 1.0)
        # The flat copy that the extraction named its nets of, with every
        # net's label, as the program left it in its working directory.
        flattened = self.directory / "pex" / "names" / "flat.gds"
        self.assertTrue(flattened.is_file(), flattened)
        # A net inside a block by its instance's path, X1/x, where the
        # netlist with networks names it XX1.x.
        lumped = {
            frozenset(
                "X" + net.replace("/", ".") if "/" in net else net for net in nets
            ): value
            for nets, value in _capacitances(
                self._lumped(flattened, self.directory / "c")
            ).items()
        }
        self.assertEqual(sorted(map(sorted, flat)), sorted(map(sorted, lumped)))
        # The nets inside the blocks are among them, to ground too.
        self.assertLessEqual(
            {frozenset((x, "vss")) for x in ("XX1.x", "XX2.x")}, set(lumped)
        )
        for nets, value in lumped.items():
            with self.subTest(nets=sorted(nets)):
                self.assertAlmostEqual(flat[nets], value, delta=1e-3 * value)

    def test_extraction_gives_the_same_files_every_time(self) -> None:
        """Magic writes the same files from the same layout in every run,
        though where its data is in memory differs from one run to the next,
        and in every time zone: here the shared chain's, a parent of two
        blocks. (Unpatched, three runs of the test's earlier specimen, two
        blocks of a transistor joined by a parent, differed most of the time
        on SKY130, and sometimes on GF180MCU.)"""
        _, gds = self._chain()
        runs = []
        # POSIX time zones, which need no time zone database.
        for k, zone in enumerate(["UTC0", "JST-9", "EST5"]):
            workdir = self.directory / f"pex{k}"
            with mock.patch.dict(os.environ, {"TZ": zone}):
                extraction_check.extract_parasitics(self.magic, self.pdk, gds, workdir)
            runs.append(
                {
                    str(path.relative_to(workdir)): path.read_bytes()
                    for path in workdir.rglob("*")
                    # The script names the directory; the log is no result.
                    if path.is_file() and path.name not in ("magic.log", "script.tcl")
                }
            )
        self.assertIn("extracted.spice", runs[0])
        self.assertIn("extraction.binpb", runs[0])
        for run in runs[1:]:
            self.assertEqual(sorted(run), sorted(runs[0]))
            for name, contents in run.items():
                self.assertEqual(contents, runs[0][name], msg=name)

    def test_extracted_devices_are_the_drawn_fingers(self) -> None:
        """Each transistor of the extracted netlist is a drawn finger, with
        its nets, and has its place: of transistors of several fingers and
        multipliers, and of the blocks that a parent places side by side,
        named by their paths: the shared chain's stages."""
        transistors = _transistors(self.pdk)
        layouts = [
            (transistors, _cell(transistors, self.pdk, TRANSISTORS)),
            (chain(testing.parameters(self.pdk.name), self.pdk), self._chain_cell()),
        ]
        for block, cell in layouts:
            with self.subTest(block=block.name):
                gds = self._write(cell, f"{block.name}.gds")
                post_layout = verified.extract_verified(
                    self.magic,
                    self.netgen,
                    self.pdk,
                    gds,
                    block,
                    self.directory / block.name,
                )
                spice = extraction_testing.text(post_layout.extraction)
                library = cell.library(self.pdk.name)
                found = (
                    dut_program.block_under_test(
                        label=f"//test:{block.name}",
                        parameters=NoParameters(),
                        requirements=NoRequirements(),
                        pdk=self.pdk,
                        schematic=block,
                        extraction=post_layout.extraction,
                        lvs=post_layout.lvs,
                        cells=library,
                        area=False,
                        coupling=False,
                        cases=False,
                    )
                    .dut.annotated[0]
                    .places.places
                )
                drawn = (
                    dut_program.block_under_test(
                        label=f"//test:{block.name}",
                        parameters=NoParameters(),
                        requirements=NoRequirements(),
                        pdk=self.pdk,
                        schematic=block,
                        cells=library,
                        area=False,
                        coupling=False,
                        cases=False,
                    )
                    .dut.annotated[0]
                    .places.places
                )
                self.assertEqual(
                    sorted(
                        (p.device, value_in(p.x, "nm"), value_in(p.y, "nm"))
                        for p in found
                    ),
                    sorted(
                        (p.device, value_in(p.x, "nm"), value_in(p.y, "nm"))
                        for p in drawn
                    ),
                )
                devices = {
                    line.split()[0]
                    for line in spice.splitlines()
                    if line.startswith("X")
                }
                self.assertEqual({p.instance for p in found}, devices)
                if block.name.startswith("chain"):
                    self.assertEqual(
                        {p.device for p in found}, {"X1/M1", "X1/M2", "X2/M1", "X2/M2"}
                    )

    def test_nets_inside_blocks_keep_their_names(self) -> None:
        """Flat, the nets inside blocks are named with their instances, and
        the nets at blocks' pins with the parent's names: the shared chain's
        stages' own x, and mid."""
        block = chain(testing.parameters(self.pdk.name), self.pdk)
        gds = self._write(self._chain_cell(), "chains.gds")
        reference = self.directory / "chains_reference.spice"
        reference.write_text(subcircuits(block.package, self.pdk))
        result = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, gds, reference, self.directory / "lvs"
        )
        self.assertEqual(result.cell, block.name)
        self.assertTrue(result.netlists_match, result.result)
        # The names check: each transistor is on the nets the schematic names.
        spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, gds, self.directory / "pex", block.package
            )
        )
        nets = {_net(word) for line in spice.splitlines() for word in line.split()[1:3]}
        self.assertLessEqual({"a", "y", "vss", "mid", "XX1.x", "XX2.x"}, nets)
        # Each net has a node with its name, where simulations probe it.
        words = {word for line in spice.splitlines() for word in line.split()}
        self.assertLessEqual({"mid", "XX1.x", "XX2.x"}, words)

    def test_pair_matches_and_is_symmetric(self) -> None:
        """A row mirrored about `|`, routed as mirror images, gives a pair's
        two sides the same parasitics, which differential circuits such as
        the StrongARM rely on: a fraction of a femtofarad more on one side
        is millivolts of offset."""
        block = _pair(self.pdk)
        gds = self._write(_pair_layout(block, self.pdk), "pair.gds")
        reference = self.directory / "pair_reference.spice"
        reference.write_text(subcircuits(block.package, self.pdk))
        result = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, gds, reference, self.directory / "lvs"
        )
        self.assertEqual(result.cell, block.name)
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)

        spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, gds, self.directory / "pex", block.package
            )
        )
        comparison = _compared(self.pdk, spice, block.package)
        self.assertEqual(list(comparison.mismatches), [])
        self.assertGreater(comparison.compared, 10)
        # The drains are loaded, so the comparison means something.
        self.assertGreater(_capacitances(spice).get(frozenset({"d1", "b"}), 0.0), 0.1)

    def test_a_mirrors_group_at_its_operating_point(self) -> None:
        """A mirror drawn as `M2 M1 M2`, compared in its extracted netlist
        at its operating point, the typical DC state of the spec mirror, 10
        uA into the diode and the output at half the supply, which the
        calibration's pool measures, by the pool rules that a block's are
        (`mirror_<pdk>_calibration`, check_mirror.py): the members' gates
        and sources are microvolts apart, far within a tenth of the
        millivolts of two units' mismatch."""
        block = grouped_mirror(NoParameters(), self.pdk)
        readings = self.directory / "mirror_readings.binpb"
        readings.write_bytes(_calibrated("mirror", self.pdk))
        circuit = self.directory / "mirror_circuit.binpb"
        circuit.write_bytes(block.package.SerializeToString())
        report = symmetry_program.report_of(self.pdk, circuit, readings)
        # The report itself, of each assertion that fails.
        summary = text_format.MessageToString(report)
        (group,) = report.groups
        (drops,) = group.rules
        # On the gates' net and the sources'.
        self.assertEqual(drops.compared, 2, summary)
        self.assertEqual(list(drops.shortfalls), [], summary)
        self.assertAlmostEqual(drops.finger_current, 5e-6, delta=0.3e-6, msg=summary)
        worst = drops.worst
        self.assertEqual(worst.net, "vss", summary)
        self.assertGreater(worst.value, 0, summary)
        self.assertLess(abs(worst.value - worst.other_value), 100e-6, summary)

    def test_the_symmetry_test_at_the_specs_operating_point(self) -> None:
        """The symmetry report's program and `check symmetry` as `ledare_block`
        runs them, with the block's spec and parameters: the calibration's
        pool, planned, simulated and read by the pool rules that a block's
        are (`<spec>_<pdk>_calibration`, check_mirror.py), measures the
        typical DC state that the spec declares, with a Monte Carlo of two
        units, without what the block lists, but with what the spec declares
        of its DC state; and the test passes if the groups' drops fall short
        exactly as `--known` lists them, and its opt-out is `--unchecked`'s,
        as the spec declares a DC state or none."""
        block = grouped_mirror(NoParameters(), self.pdk)
        circuit = self.directory / "circuit.binpb"
        outputs = self.directory / "outputs"
        outputs.mkdir()
        measured = self.directory / "symmetry_report.binpb"
        readings = self.directory / "symmetry_readings.binpb"

        def symmetry(
            spec: str, *listed: str
        ) -> tuple[int, str, reports_pb2.SymmetryReport]:
            circuit.write_bytes(block.package.SerializeToString())
            readings.write_bytes(_calibrated(spec, self.pdk))
            # The action's program, on the action's files.
            measured.write_bytes(
                symmetry_program.report_of(
                    self.pdk, circuit, readings
                ).SerializeToString()
            )
            # The action measures without what the block lists.
            written = reports_pb2.SymmetryReport.FromString(measured.read_bytes())
            self.assertFalse(
                [r.known for g in written.groups for r in g.rules if r.known]
            )
            self.assertFalse(written.drops_unchecked)
            declares = {
                "mirror": ("the DC state fed", ""),
                "mirror_unbiased": (
                    "",
                    "a fixture of a spec that declares no DC state",
                ),
            }
            self.assertEqual(
                (written.typical_state, written.no_operating_point), declares[spec]
            )
            code, printed = processes.run(
                processes.READING,
                ["symmetry", f"--report={measured}", *listed],
                outputs,
            )
            report = text_format.Parse(
                (outputs / "symmetry_report.txtpb").read_text(),
                reports_pb2.SymmetryReport(),
            )
            return code, printed, report

        code, printed, report = symmetry("mirror")
        self.assertEqual(code, 0, printed)
        ((drops,),) = [group.rules for group in report.groups]
        self.assertEqual((drops.compared, len(drops.shortfalls)), (2, 0), printed)
        self.assertAlmostEqual(drops.finger_current, 5e-6, delta=0.3e-6, msg=printed)
        # Two units of 2 x 1 um at 5 uA are millivolts apart at one sigma.
        self.assertGreater(drops.unit_sigma, 1e-3, printed)
        self.assertLess(drops.unit_sigma, 20e-3, printed)

        def listed_drops(
            name: str,
            items: list[tuple[str, str]] = [],
            unchecked: str | None = None,
        ) -> str:
            message = exceptions_pb2.CheckExceptions(check="drops")
            for item_name, why in items:
                message.items.add(name=item_name, why=why)
            if unchecked is not None:
                message.unchecked_why = unchecked
            path = self.directory / f"{name}.binpb"
            path.write_bytes(message.SerializeToString())
            return f"--listed=drops|{path}"

        code, printed, _ = symmetry(
            "mirror", listed_drops("drops_item", items=[("M2+M1", "why")])
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1+M2 for drops, whose drops are within their "
            "limit",
            printed,
        )
        code, printed, _ = symmetry(
            "mirror", listed_drops("drops_clocked", unchecked="clocked")
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "unchecked names drops ('clocked'), but the block's spec declares the "
            "DC state fed",
            printed,
        )
        # Without a DC state, the drops have nothing to read, which fails
        # unless the target's unchecked says so.
        code, printed, _ = symmetry("mirror_unbiased")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the block's spec declares no DC state (no_operating_point='a fixture "
            "of a spec that declares no DC state'), so the drops of M1+M2 have "
            "nothing to read",
            printed,
        )
        code, printed, report = symmetry(
            "mirror_unbiased",
            listed_drops("drops_escaped", unchecked="it's clocked, $0"),
        )
        self.assertEqual(code, 0, printed)
        self.assertEqual(report.drops_unchecked, "it's clocked, $0")
        self.assertIn("wiring_drop_match: unchecked: it's clocked, $0", printed)

    def test_net_labels_change_no_parasitics(self) -> None:
        """Magic builds a net's resistor network around its labels, so the
        labels that name nets are left out of the extraction with resistance:
        without them, the netlist has the same resistors and capacitors."""
        path = self._write(_pair_layout(_pair(self.pdk), self.pdk), "pair.gds")
        library = gdstk.read_gds(str(path))
        for cell in library.cells:
            if isinstance(cell, gdstk.Cell):
                cell.remove(
                    *(
                        label
                        for label in cell.labels
                        if label.get_gds_property(names.NET_LABEL_PROPERTY) is not None
                    )
                )
        stripped = self.directory / "pair_pins.gds"
        library.write_gds(str(stripped))

        def values(path: Path, workdir: str) -> list[tuple[str, float]]:
            spice = extraction_testing.text_of(
                extraction_check.extract_parasitics(
                    self.magic, self.pdk, path, self.directory / workdir
                )
            )
            return sorted(
                (words[0][0], cards_lib.number(words[3]))
                for line in spice.splitlines()
                for words in [line.split()]
                if len(words) >= 4 and words[0][0] in "RC"
            )

        labelled = values(path, "labelled")
        self.assertGreater(len(labelled), 10)
        self.assertEqual(labelled, values(stripped, "stripped"))

    def test_asymmetric_pair(self) -> None:
        """A wire on one drain only gives it more capacitance than its
        mirror image's."""
        block = _pair(self.pdk)
        gds = self._write(
            _pair_layout(block, self.pdk, stub_nm=5000), "asymmetric_pair.gds"
        )
        spice = extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, self.pdk, gds, self.directory / "pex", block.package
            )
        )
        quantities = {
            m.quantity for m in _compared(self.pdk, spice, block.package).mismatches
        }
        self.assertIn("capacitance between b and d1", quantities)

    def test_netlists_have_the_layouts_junctions(self) -> None:
        """Schematic netlists give transistors the source and drain geometry
        that their layouts have."""
        block = _transistors(self.pdk)
        gds = self._write(_cell(block, self.pdk, TRANSISTORS), "transistors.gds")
        spice = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex"
        )
        layout = _junctions(extraction_testing.text_of(spice))
        schematic = _junctions(subcircuits(block.package, self.pdk))
        self.assertEqual(sorted(layout), sorted(schematic))
        for net, (area, perimeter) in schematic.items():
            self.assertGreater(area, 0)
            # The netlister rounds each device's area to a square nanometer
            # and its perimeter to a nanometer.
            self.assertAlmostEqual(layout[net][0], area, delta=1e-4, msg=net)
            self.assertAlmostEqual(layout[net][1], perimeter, delta=5e-3, msg=net)

    def test_lvs_matches_the_schematic(self) -> None:
        result = self._lvs(self._reference(self.block))
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)

    def test_lvs_finds_a_different_size(self) -> None:
        result = self._lvs(self._reference(_nfet(self.pdk, 2)))
        self.assertTrue(result.netlists_match, result.result)
        self.assertFalse(result.properties_match)

    def test_lvs_finds_a_different_connection(self) -> None:
        # The MOSFET's card, an X card where the PDK's models make each a
        # subcircuit, else an M card.
        form = simulation_lib.cards_of(self.pdk).mosfet_form
        letter = "X" if form == card_format_pb2.CardFormat.SUBCIRCUIT else "M"
        name = letter + self.block.module.netlist.devices[0].name
        reference = self._reference(self.block).replace(
            f"{name} d g s s", f"{name} g d s s"
        )
        self.assertNotEqual(reference, self._reference(self.block))
        result = self._lvs(reference)
        self.assertFalse(result.netlists_match, result.result)

    def test_extract_verified_ties_lvs_to_the_gds(self) -> None:
        post_layout = verified.extract_verified(
            self.magic, self.netgen, self.pdk, self.gds, self.block, self.directory
        )
        self.assertEqual(post_layout.lvs.gds_sha256, magic_testing.gds_sha256(self.gds))
        self.assertEqual(
            post_layout.extraction.gds_sha256,
            post_layout.lvs.gds_sha256,
        )

    def test_extract_verified_refuses_a_layout_that_fails_lvs(self) -> None:
        """A schematic of the same name whose transistor has its drain and
        gate swapped, as if the layout were wired wrongly."""
        package = circuit_pb2.Package()
        package.CopyFrom(self.block.package)
        (module,) = package.modules
        terminals = module.netlist.devices[0].mosfet
        terminals.d, terminals.g = terminals.g, terminals.d
        wrong = Block(package)
        self.assertEqual(wrong.name, self.block.name)
        with self.assertRaisesRegex(
            extracted.UnverifiedError, "doesn't pass LVS"
        ) as raised:
            verified.extract_verified(
                self.magic, self.netgen, self.pdk, self.gds, wrong, self.directory
            )
        self.assertFalse(raised.exception.lvs.netlists_match)

    def test_lvs_finds_a_different_pin(self) -> None:
        reference = self._reference(self.block).replace(" d g s\n", " d g x\n")
        reference = reference.replace(" s s ", " x x ")
        result = self._lvs(reference)
        self.assertFalse(result.netlists_match, result.result)

    def _draw_single_routed(
        self,
        *,
        nmos: bool,
        width_nm: int,
        fingers: int,
        butted: bool,
        tag: str,
    ) -> tuple[Block, Cell, Path]:
        block = _single_device_block(
            self.pdk,
            nmos=nmos,
            width_nm=width_nm,
            fingers=fingers,
            name=tag,
        )
        script = _single_device_script(butted=butted, multi_drain=fingers >= 3)
        cell, _ = placed_rows_testing.draw_script(
            block,
            self.pdk,
            script,
            label=f"//ledare/layout:{tag}",
            descriptors=placed_rows_testing.runfile(check_mirror.CASES_DESCRIPTORS),
            name=f"{tag}.stk.star",
        )
        gds_path = self._write(cell, f"{tag}.gds")
        return block, cell, gds_path

    def _check_routed_drc_guidelines_and_lvs(
        self, block: Block, gds_path: Path, tag: str
    ) -> str:
        """Runs full DRC decks (checking mandatory clean and guideline deck
        visibility), Netgen LVS, and Magic parasitic extraction."""
        code, run_path, run_files = self._drc_run(gds_path, f"drc_{tag}")
        self.assertEqual(code, 0, tag)
        raw = report_pb2.Report.FromString(run_path.read_bytes())
        self.assertEqual(raw.violations, 0, f"{tag}: {raw}")
        adapted = drc_check.adapt(raw)
        self.assertEqual(adapted.violations, 0, f"{tag}: {adapted}")
        if self.pdk.name == "gf180mcuD":
            guideline_decks = [
                d for d in raw.decks if d.configuration.id == "guidelines"
            ]
            self.assertEqual(len(guideline_decks), 1, tag)
            for rule in guideline_decks[0].rules:
                self.assertEqual(rule.kind, rules_pb2.guideline, (tag, rule.name))
            drc_report_path = self.directory / f"act_{tag}.binpb"
            drc_files = self.directory / f"act_{tag}_files"
            programs.run(
                drc_check.ADAPTER,
                [
                    f"--report={run_path}",
                    f"--drc={drc_report_path}",
                    f"--run-files={run_files}",
                    f"--files={drc_files}",
                ],
                {},
                [],
            )
            self.assertTrue((drc_files / "guidelines.lyrdb").is_file(), tag)

        reference = self.directory / f"{tag}_reference.spice"
        reference.write_text(subcircuits(block.package, self.pdk))
        lvs = lvs_check.lvs_report(
            self.magic,
            self.netgen,
            self.pdk,
            gds_path,
            reference,
            self.directory / f"lvs_{tag}",
        )
        self.assertTrue(lvs.netlists_match, f"{tag}: {lvs.result}")
        self.assertTrue(lvs.properties_match, f"{tag}: {lvs.result}")

        spice = extraction_check.extract_parasitics(
            self.magic,
            self.pdk,
            gds_path,
            self.directory / f"pex_{tag}",
            block.package,
        )
        return extraction_testing.text_of(spice)

    def test_flared_narrow_routed_cells_drc_lvs_and_extraction(self) -> None:
        """Canonical unbutted default-spacing single-device core layouts:
        on gf180mcuD flared 220/300/355 nm NMOS & PMOS (1-finger and
        multi-finger), and on sky130A straight 420 nm NMOS & PMOS guards,
        passing finish, mandatory DRC, guideline visibility, Netgen LVS,
        `_junctions` schematic-vs-extracted parity, and `nrd`/`nrs`/`sa`/`sb`
        sanity checks."""
        if self.pdk.name == "gf180mcuD":
            cases = [
                (True, 220, 1),
                (True, 220, 2),
                (True, 220, 3),
                (True, 300, 2),
                (True, 355, 2),
                (False, 220, 1),
                (False, 220, 2),
                (False, 355, 2),
            ]
        else:
            cases = [
                (True, 420, 2),
                (False, 420, 2),
            ]
        length_unit_m = simulation_lib.cards_of(self.pdk).length_unit_m
        for nmos, width_nm, fingers in cases:
            kind = "n" if nmos else "p"
            tag = f"flared_ord_{kind}_{width_nm}_f{fingers}"
            with self.subTest(tag=tag):
                block, _, gds_path = self._draw_single_routed(
                    nmos=nmos,
                    width_nm=width_nm,
                    fingers=fingers,
                    butted=False,
                    tag=tag,
                )
                extracted_text = self._check_routed_drc_guidelines_and_lvs(
                    block, gds_path, tag
                )
                # `_junctions` parity between schematic and extracted netlists.
                layout_j = _junctions(extracted_text)
                schematic_j = _junctions(subcircuits(block.package, self.pdk))
                self.assertEqual(sorted(layout_j), sorted(schematic_j), tag)
                for net, (area, perimeter) in schematic_j.items():
                    self.assertGreater(area, 0, (tag, net))
                    self.assertAlmostEqual(
                        layout_j[net][0], area, delta=1e-4, msg=(tag, net)
                    )
                    self.assertAlmostEqual(
                        layout_j[net][1], perimeter, delta=5e-3, msg=(tag, net)
                    )
                # Extracted `nrd`/`nrs` and `sa`/`sb` sanity checks.
                params = _mosfet_diffusion_params(extracted_text, length_unit_m)
                self.assertEqual(len(params), fingers, (tag, params))
                for nrd, nrs, sa_nm, sb_nm in params:
                    for val in (nrd, nrs, sa_nm, sb_nm):
                        self.assertTrue(math.isfinite(val), (tag, params))
                        self.assertGreater(val, 0.0, (tag, params))
                    self.assertLess(nrd, 10.0, (tag, params))
                    self.assertLess(nrs, 10.0, (tag, params))
                if self.pdk.name == "gf180mcuD":
                    # Default unbutted flared gf180mcuD geometry:
                    # end = 470 nm, shared = 580 nm, L = 280 nm (pitch = 860 nm).
                    expected_pairs = sorted(
                        tuple(
                            sorted(
                                (
                                    470 + k * 860,
                                    470 + (fingers - 1 - k) * 860,
                                )
                            )
                        )
                        for k in range(fingers)
                    )
                    actual_pairs = sorted(
                        (round(min(sa, sb)), round(max(sa, sb)))
                        for _, _, sa, sb in params
                    )
                    self.assertEqual(actual_pairs, expected_pairs, tag)

    def test_flared_narrow_butted_routed_cells_drc_lvs_and_extraction(self) -> None:
        """Routed `butted=True` narrow layouts through finish, mandatory DRC,
        guideline visibility, Netgen LVS, and `nrd`/`nrs`/`sa`/`sb` sanity."""
        if self.pdk.name == "gf180mcuD":
            cases = [
                (True, 220, 1),
                (True, 220, 2),
                (True, 355, 2),
                (True, 415, 2),
                (False, 220, 2),
                (False, 415, 2),
            ]
        else:
            cases = [
                (True, 420, 2),
                (False, 420, 2),
            ]
        length_unit_m = simulation_lib.cards_of(self.pdk).length_unit_m
        for nmos, width_nm, fingers in cases:
            kind = "n" if nmos else "p"
            tag = f"flared_butt_{kind}_{width_nm}_f{fingers}"
            with self.subTest(tag=tag):
                block, _, gds_path = self._draw_single_routed(
                    nmos=nmos,
                    width_nm=width_nm,
                    fingers=fingers,
                    butted=True,
                    tag=tag,
                )
                extracted_text = self._check_routed_drc_guidelines_and_lvs(
                    block, gds_path, tag
                )
                params = _mosfet_diffusion_params(extracted_text, length_unit_m)
                self.assertEqual(len(params), fingers, (tag, params))
                for nrd, nrs, sa_nm, sb_nm in params:
                    for val in (nrd, nrs, sa_nm, sb_nm):
                        self.assertTrue(math.isfinite(val), (tag, params))
                        self.assertGreater(val, 0.0, (tag, params))
                    self.assertLess(nrd, 10.0, (tag, params))
                    self.assertLess(nrs, 10.0, (tag, params))
                    if self.pdk.name == "gf180mcuD":
                        # Outer end is either 555 nm + tap width (> 850 nm) or
                        # unbutted 470 nm (1-finger right drain end).
                        self.assertGreaterEqual(max(sa_nm, sb_nm), 800.0, (tag, params))


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
