# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that DRC and LVS find what they should, on each PDK.

Usage: check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import contextlib
import functools
import io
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

from ledare import block_spec, exceptions_pb2, units, units_pb2
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import (
    cell_pb2,
    connectivity,
    extracted,
    extracted_marks,
    extraction_check,
    gds,
    magic_testing,
    names,
    placed_rows_testing,
    places,
    verified,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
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
)
from ledare.signoff import (
    hazard_fixtures,
    programs,
    verification_pb2,
)
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check, lvs_report_pb2
from ledare.signoff.reading_tests import processes
from ledare.signoff.symmetry import (
    calibration,
    mirror,
    operating_point,
    read,
    symmetry_program,
    symmetry_readings,
    symmetry_report_pb2,
)
from ledare.sim import spice_writer
from ledare.spec import preparation
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition, nominal
from ledare.spec.spec import Spec
from ledare.tests.chain_fixture import testing
from ledare.tests.chain_fixture.chain import chain
from ledare.tests.chain_fixture.stage import stage as chain_stage
from third_party.drc import check as drc_program
from third_party.drc import report_pb2, rules_pb2
from third_party.drc.resources import configuration

PDK = ""
MAGIC = ""
NETGEN = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _nfet(pdk: pdk_lib.Pdk, width_um: float) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(width_um), l=2 * core.min_length_nm, fingers=2)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    return netlist.build("nfet", [inout("d"), inp("g"), ground("s")])


# The tests' cells' procedural scripts (`testdata/check_*.stk.star`), drawn
# through `script_layout` + `draw` (proposals/done/layout_in_rust.md, step 17).
_TESTDATA = Path(__file__).parent / "testdata"
_CASES_DESCRIPTORS = "_main/ledare/layout/stick/cases/cases_descriptors.binpb"
_SCRIPT_LAYOUT = "_main/ledare/layout/procedural/script_layout"
_DRAW = "_main/ledare/layout/draw/draw"
_FINISH_PLACED = "_main/ledare/layout/draw/finish_placed"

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

# A 1 : 2 mirror as M2 M1 M2 over a tap: M2's drains on one track, the
# diode M1 joined to the gates.
GROUPED = _TESTDATA / "check_grouped.stk.star"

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
    cell, _ = placed_rows_testing.draw_script(
        block,
        pdk,
        script.read_text(),
        label=f"//ledare/layout:{script.name.removesuffix('.stk.star')}",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        name=script.name,
    )
    return cell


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


# A 1 : 2 current mirror of 2 x 1 um fingers, the diode M1 on iin, its
# members a moderate group, as the current mirror block's.
grouped_mirror = schematic_script(
    "grouped_mirror",
    """
    ports([inout("iin"), inout("iout"), ground("vss")])
    nmos("M1", "core", d = "iin", g = "iin", s = "vss", b = "vss", w = 4000, l = 1000, fingers = 2, multiplier = 1)
    nmos("M2", "core", d = "iout", g = "iin", s = "vss", b = "vss", w = 4000, l = 1000, fingers = 2, multiplier = 2)
    intents([moderate_match(["M1", "M2"])])
    """,
    module=__name__,
)


def _mirror_bench(dut: Block, condition: Condition) -> Block:
    """`grouped_mirror` at 10 uA into the diode, its output at half the
    supply."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(condition.vdd), p="vdd", n="gnd")
    bench.add("IIN", parts.isource(10e-6), p="vdd", n="iin")
    bench.add("VOUT", parts.vsource(condition.vdd / 2), p="iout", n="gnd")
    bench.add("DUT", dut, iin="iin", iout="iout", vss="gnd")
    return bench.build("bench", [ground("gnd")])


class _MirrorSpec(
    Spec[NoParameters, NoRequirements],
    no_activity="a fixture of a mirror biased at DC",
):
    """A spec of `grouped_mirror` without tests, which declares the DC
    state of `_mirror_bench`."""

    @spec_lib.operating_point(typical=True)
    def fed(self, condition: Condition) -> Block:
        return _mirror_bench(self.dut, condition)


class _MirrorSpecWithoutPoint(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of a spec that declares no DC state",
    no_activity="a fixture of a spec that declares no activity",
):
    """A spec of `grouped_mirror` that declares no DC state."""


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
    descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)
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
        nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {w}, l = {length})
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

    def number(text: str) -> float:
        # Areas are in pm^2 ("p") or um^2, lengths in um ("u" or none).
        match = re.fullmatch(r"([0-9.eE+-]+)[pu]?", text)
        assert match, text
        return float(match[1])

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
                area + count * number(values[f"a{terminal}"]),
                perimeter + count * number(values[f"p{terminal}"]),
            )
    return junctions


def _compared(
    pdk: pdk_lib.Pdk, spice: str, package: circuit_pb2.Package
) -> symmetry_report_pb2.SymmetryReport:
    """The pairs' comparison of `spice`, an extracted netlist on `pdk` of
    `package`'s top module, as `_parsed` parses it, by the check's program,
    run on readings built in process (symmetry_readings.py's `in_process`),
    of a block without a spec."""
    readings = symmetry_readings.in_process(_parsed(pdk, spice), None, None, None)
    return symmetry_program.report_of(
        pdk, package, readings.message.SerializeToString()
    )


def _parsed(pdk: pdk_lib.Pdk, spice: str) -> external_spice.Spice:
    """`spice`, an extracted netlist on `pdk`, as the grammar parses it,
    with the names that Magic made up, where the extraction couldn't name a
    net."""
    return external_spice.parse(
        "extracted", spice, external_spice.vocabulary(pdk.descriptor), generated=True
    )


def _capacitances(spice: str) -> dict[frozenset[str], float]:
    """The capacitances between nets in an extracted netlist, in fF."""
    scale = {"": 1e15, "a": 1e-3, "f": 1.0, "p": 1e3}
    capacitances: dict[frozenset[str], float] = {}
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("C"):
            match = re.fullmatch(r"([0-9.eE+-]+)([afp]?)", words[3])
            assert match, line
            femtofarads = float(match[1]) * scale[match[2]]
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
        self.pdk = pdk_lib.load(PDK)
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
        text = spice_writer.subcircuits(block.package, self.pdk.descriptor)
        return text.replace(block.name, self.block.name)

    def _drc(self, gds: Path) -> verification_pb2.DrcReport:
        """Runs every configured deck, as block layout tests do."""
        return drc_check.drc_report(self.pdk, gds, self.directory / "drc")

    def test_drc_passes_a_clean_layout(self) -> None:
        result = self._drc(self.gds)
        self.assertEqual((result.cell, result.violations), (self.block.name, 0))

    def test_guideline_findings_do_not_enter_drc_gate(self) -> None:
        configured = {deck.id: deck for deck in configuration(self.pdk.name).decks}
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
        self.assertEqual([deck.kind for deck in adapted.decks], [pdk_pb2.DeckRules.OWN])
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
                    f"--pdk={self.pdk.name}",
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
                ["drc", f"--report={report}", f"--files={files}", *listed],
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
        written = verification_pb2.DrcReport.FromString(report.read_bytes())
        configured = configuration(self.pdk.name)
        ids = {deck.id for deck in configured.decks}
        kinds = (
            (pdk_pb2.DeckRules.MAGIC_DRC, "magic_drc"),
            (pdk_pb2.DeckRules.KLAYOUT_DRC, "klayout_drc"),
            (pdk_pb2.DeckRules.MAGIC_ANTENNA, "magic_antenna"),
            (pdk_pb2.DeckRules.OWN, "own"),
        )
        self.assertEqual(
            [deck.kind for deck in written.decks],
            [kind for kind, field in kinds if field in ids],
        )
        for deck in written.decks:
            if deck.kind == pdk_pb2.DeckRules.OWN:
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
                if deck.kind == pdk_pb2.DeckRules.KLAYOUT_DRC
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
        written = verification_pb2.DrcReport.FromString(report.read_bytes())
        self.assertGreater(written.violations, 0)
        self.assertEqual(
            sum(deck.violations for deck in written.decks), written.violations
        )
        code, printed = self._drc_test(report, files)
        self.assertEqual(code, 1, printed)
        self.assertIn(f"DRC of dirty on {self.pdk.name}: {written.violations}", printed)
        for deck in written.decks:
            named = deck.kind in (pdk_pb2.DeckRules.KLAYOUT_DRC, pdk_pb2.DeckRules.OWN)
            self.assertTrue(all(bool(rule.name) == named for rule in deck.rules))

    def test_drc_checks_the_antennas(self) -> None:
        """SKY130's own Table Ig output belongs to the antenna hazard."""
        if self.pdk.name != "sky130A":
            self.skipTest("this fixture checks SKY130's Table Ig answer")
        cell = hazard_fixtures.antenna(self.pdk)
        report, files = self._drc_action(self._write(cell, "antenna.gds"), "antenna")
        written = verification_pb2.DrcReport.FromString(report.read_bytes())
        (deck,) = [deck for deck in written.decks if deck.kind == pdk_pb2.DeckRules.OWN]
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
        if self.pdk.descriptor.simulation.HasField("stress_subcircuits"):
            dut = replace(dut, stress_scale=1.0)
        (condition,) = nominal.resolve(self.pdk)
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VG", parts.vsource(condition.vdd / 2), p="g", n="gnd")
        for name, device in (("SCHEMATIC", self.block), ("LAYOUT", dut)):
            bench.add(
                f"V{name}", parts.vsource(condition.vdd / 2), p=f"d_{name}", n="gnd"
            )
            bench.add(name, device, d=f"d_{name}", g="g", s="gnd")
        result = condition._simulator.op(bench.build("bench", [ground("gnd")]))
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
        spice = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / f"pex_{length}"
        )
        text = spice.read_text()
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
        with_resistance = _capacitances(spice.read_text())
        without = _capacitances(self._lumped(gds, self.directory / "c"))
        self.assertEqual(
            sorted(map(sorted, with_resistance)), sorted(map(sorted, without))
        )
        for nets, value in without.items():
            # Magic's capacitances with resistance differ in the fifth digit.
            self.assertAlmostEqual(
                with_resistance[nets], value, delta=1e-3 * value, msg=sorted(nets)
            )

    def test_extraction_keeps_a_pins_nodes_within_their_tiles(self) -> None:
        """A pin over more than one of Magic's tiles of its layer, as a
        strap from the cell's bottom edge to its top is where a via's pad or
        a branch splits it (STAGE's g's, s's and y's), gets a
        node of its net's resistor network in each, within the tile (Magic
        is patched for this: extresist_port_in_tile.patch in third_party/magic).
        Unpatched, all of them were at the pin's lower left corner, outside
        every tile that doesn't hold it, where a node could take a negative
        share of its tile's area, and so of the net's capacitance to the
        substrate; ext2spice then left the pin's nodes out where they added
        up to less than none (decisions/verification.md, "A pin's nodes in
        its net's resistor network are within their tiles"). So each pin's
        nodes are within its rectangle, at more than one point for a pin
        over several tiles. Simplification is disabled here because Magic
        now merges same-name port nodes. A retained node's negative rnode
        compensates its original substrate capacitance; after adding that
        back no node may be negative. The conservation test above checks
        the physical capacitances with simplification enabled."""
        block = self._strap()
        gds = self._write(_cell(block, self.pdk, STAGE), "strap.gds")
        workdir = self.directory / "strap_pex"
        # Inspect the raw network before simplification. It can contain
        # sub-milliohm resistors, outside the simulation netlist's grammar,
        # so this geometry check does not run ext2spice or parse its output.
        magic_testing.run_magic(
            self.magic,
            self.pdk,
            magic_testing.load_top_cell(gds)
            + """
extract do capacitance
extract do coupling
extract do resistance
extresist threshold 0
extresist mindelay 0
extresist prune 0
extresist simplify off
extract all
""",
            workdir,
            parasitics=True,
        )
        ext = (workdir / f"{block.name}.ext").read_text()
        rnodes = _records((workdir / f"{block.name}.res.ext").read_text(), "rnode")
        nodecaps = {w[1]: float(w[3]) for w in _records(ext, "node")}
        for words in rnodes:
            self.assertGreaterEqual(
                float(words[3]) + nodecaps.get(words[1], 0), -1e-6, words
            )
        split = set()
        for _, pin, _, *corners, _ in _records(ext, "port"):
            x0, y0, x1, y1 = map(int, corners)
            points = {(int(w[4]), int(w[5])) for w in rnodes if w[1] == pin}
            for x, y in points:
                self.assertTrue(x0 <= x <= x1 and y0 <= y <= y1, (pin, x, y))
            if len(points) > 1:
                split.add(pin)
        expected = {"g", "s", "y"}
        self.assertEqual(split, expected, "pins with nodes at more than one point")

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
        # The program loads the rc file that the descriptor names, joined to
        # the PDK's root, which an absolute path replaces: a copy of the
        # PDK's that loads the scaled technology.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        rc = Path(descriptor.verification.extraction_magicrc).name
        script, loads = re.subn(
            r"(?m)^tech load .*$",
            lambda _: f"tech load {magic_testing.tcl_string(str(scaled_tech))}",
            (Path(filename).parent / rc).read_text(),
        )
        self.assertEqual(loads, 1)
        (scaled_directory / rc).write_text(script)
        descriptor.verification.extraction_magicrc = str(scaled_directory / rc)
        netlist = extraction_check.extract_parasitics(
            self.magic, pdk_lib.Pdk(descriptor), gds, self.directory / "scaled"
        )
        for suffix in (".ext", ".res.ext"):
            raw = (self.directory / "scaled" / f"{block.name}{suffix}").read_text()
            (scale,) = _records(raw, "scale")
            self.assertEqual(float(scale[2]), 7, "the copied cscale must be loaded")
        expected = _capacitances(normal.read_text())
        actual = _capacitances(netlist.read_text())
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
        spice = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "mirror"
        ).read_text()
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
        reference.write_text(
            spice_writer.subcircuits(block.package, self.pdk.descriptor)
        )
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
            spice_writer.subcircuits(wrong.package, self.pdk.descriptor).replace(
                wrong.name, block.name
            )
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
        blocks meet (decisions/verification.md, "Post-layout netlists of
        hierarchical layouts are extracted flat")."""
        block, gds = self._chain()
        post_layout = verified.extract_verified(
            self.magic, self.netgen, self.pdk, gds, block, self.directory
        )
        spice, dut = post_layout.netlist, post_layout.block
        self.assertEqual(sorted(dut.pins), ["a", "vss", "y"])
        flat = _capacitances(spice.read_text())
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
                spice = post_layout.netlist.read_text()
                found = places.extracted(
                    extracted.parsed(post_layout.block, self.pdk), cell, block.package
                )
                drawn = places.drawn(cell, block.package)
                self.assertEqual(
                    sorted((p.device, p.x, p.y) for p in found),
                    sorted((p.device, p.x, p.y) for p in drawn),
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
        reference.write_text(
            spice_writer.subcircuits(block.package, self.pdk.descriptor)
        )
        result = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, gds, reference, self.directory / "lvs"
        )
        self.assertEqual(result.cell, block.name)
        self.assertTrue(result.netlists_match, result.result)
        # The names check: each transistor is on the nets the schematic names.
        spice = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex", block.package
        ).read_text()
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
        reference.write_text(
            spice_writer.subcircuits(block.package, self.pdk.descriptor)
        )
        result = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, gds, reference, self.directory / "lvs"
        )
        self.assertEqual(result.cell, block.name)
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)

        spice = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex", block.package
        ).read_text()
        comparison = _compared(self.pdk, spice, block.package)
        self.assertEqual(list(comparison.mismatches), [])
        self.assertGreater(comparison.compared, 10)
        # The drains are loaded, so the comparison means something.
        self.assertGreater(_capacitances(spice).get(frozenset({"d1", "b"}), 0.0), 0.1)

    def test_a_mirrors_group_at_its_operating_point(self) -> None:
        """A mirror drawn as `M2 M1 M2`, compared in its extracted netlist
        at its operating point, 10 uA into the diode and the output at half
        the supply: the members' gates and sources are microvolts apart,
        far within a tenth of the millivolts of two units' mismatch."""
        block = grouped_mirror(NoParameters(), self.pdk)
        spice = self._mirror_extracted(block).read_text()
        (condition,) = nominal.resolve(self.pdk)
        currents = operating_point.device_currents(
            _mirror_bench(block, condition), block, condition
        )
        operating = mirror.OperatingPoint(currents, lambda unit, amperes: 5e-3)
        report = symmetry_program.symmetry_report(
            self.pdk, spice, block.package, operating, spec_class=None
        )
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

    def _mirror_extracted(self, block: Block) -> Path:
        """`block`, a `grouped_mirror`, drawn as `M2 M1 M2` and extracted
        with its parasitics."""
        gds = self._write(_cell(block, self.pdk, GROUPED), "mirror.gds")
        return extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex", block.package
        )

    def test_the_symmetry_test_at_the_specs_operating_point(self) -> None:
        """The symmetry report's program and `check symmetry` as `ledare_block`
        runs them, with the block's generator, spec and parameters: the
        action builds the spec, measures the typical DC state that the spec
        declares, with a Monte Carlo of two units, without what the block
        lists, but with what the spec declares of its DC state; and the test
        passes if the groups' drops fall short exactly as `--known` lists
        them, and its opt-out is `--unchecked`'s, as the spec declares a DC
        state or none."""
        block = grouped_mirror(NoParameters(), self.pdk)
        extracted = self._mirror_extracted(block)
        circuit = self.directory / "circuit.binpb"
        params = self.directory / "parameters.txtpb"
        params.write_text("")
        outputs = self.directory / "outputs"
        outputs.mkdir()
        # Fewer samples than the symmetry test's 100: on SKY130, a hundred
        # take most of a minute.
        fewer_samples = functools.partial(calibration.plan, samples=10)

        measured = self.directory / "symmetry_report.binpb"
        readings = self.directory / "symmetry_readings.binpb"

        def symmetry(
            spec: str, *listed: str, package: circuit_pb2.Package = block.package
        ) -> tuple[int, str, verification_pb2.SymmetryReport]:
            circuit.write_bytes(package.SerializeToString())
            spice = extracted.read_text()
            with mock.patch.object(calibration, "plan", fewer_samples):
                # The calibration's pool, planned and simulated in process as
                # the pool's actions do, which the readings' program reads.
                instance = block_spec.built(
                    self.pdk,
                    package,
                    generator=f"{__name__}:grouped_mirror",
                    spec=f"{__name__}:{spec}",
                    parameters_file=str(params),
                    requirements_file=None,
                    spec_first=True,
                )
                found = calibration.catalog(
                    self.pdk,
                    package,
                    spice,
                    instance if mirror.needs_operating_point(package) else None,
                )
                pooled = Path(tempfile.mkdtemp(dir=self.directory))
                planned, results = preparation.local(found, pooled)
                manifest = pooled / "manifest.binpb"
                manifest.write_bytes(planned.SerializeToString())
                self.assertEqual(
                    read.main(
                        [
                            f"--pdk={self.pdk.name}",
                            f"--extracted={extracted}",
                            f"--circuit={circuit}",
                            f"--generator={__name__}:grouped_mirror",
                            f"--spec={__name__}:{spec}",
                            f"--parameters-file={params}",
                            f"--simulation-manifest={manifest}",
                            *(
                                f"--simulation-results={path}"
                                for path in results.directories
                            ),
                            *(
                                f"--simulation-mismatch-results={path}"
                                for path in results.mismatch_directories
                            ),
                            f"--readings={readings}",
                        ]
                    ),
                    0,
                )
            # The action's program, on the action's files.
            measured.write_bytes(
                symmetry_program.report_of(
                    self.pdk, circuit, readings
                ).SerializeToString()
            )
            # The action measures without what the block lists.
            written = verification_pb2.SymmetryReport.FromString(measured.read_bytes())
            self.assertFalse(
                [r.known for g in written.groups for r in g.rules if r.known]
            )
            self.assertFalse(written.drops_unchecked)
            declares = {
                "_MirrorSpec": ("the DC state fed", ""),
                "_MirrorSpecWithoutPoint": (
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
                verification_pb2.SymmetryReport(),
            )
            return code, printed, report

        code, printed, report = symmetry("_MirrorSpec")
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
            "_MirrorSpec", listed_drops("drops_item", items=[("M2/M1", "why")])
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M2 for drops, whose drops are within their "
            "limit",
            printed,
        )
        code, printed, _ = symmetry(
            "_MirrorSpec", listed_drops("drops_clocked", unchecked="clocked")
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "unchecked names drops ('clocked'), but the block's spec declares the "
            "DC state fed",
            printed,
        )
        # Without a DC state, the drops have nothing to read, which fails
        # unless the target's unchecked says so.
        code, printed, _ = symmetry("_MirrorSpecWithoutPoint")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the block's spec declares no DC state (no_operating_point='a fixture "
            "of a spec that declares no DC state'), so the drops of M1/M2 have "
            "nothing to read",
            printed,
        )
        code, printed, report = symmetry(
            "_MirrorSpecWithoutPoint",
            listed_drops("drops_escaped", unchecked="it's clocked, $0"),
        )
        self.assertEqual(code, 0, printed)
        self.assertEqual(report.drops_unchecked, "it's clocked, $0")
        self.assertIn("same drops: unchecked: it's clocked, $0", printed)
        # The generator must build the circuit that was laid out.
        precise = circuit_pb2.Package()
        precise.CopyFrom(block.package)
        for module in precise.modules:
            for intent in module.netlist.intents:
                intent.match.electrical.append(
                    circuit_pb2.MatchGroup.EQUAL_COUPLING_PER_UNIT
                )
        with self.assertRaisesRegex(ValueError, "doesn't build the circuit"):
            symmetry("_MirrorSpec", package=precise)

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
            spice = extraction_check.extract_parasitics(
                self.magic, self.pdk, path, self.directory / workdir
            ).read_text()
            return sorted(
                (words[0][0], float(words[3].rstrip("f")))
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
        spice = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex", block.package
        ).read_text()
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
        layout = _junctions(spice.read_text())
        schematic = _junctions(
            spice_writer.subcircuits(block.package, self.pdk.descriptor)
        )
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
        name = spice_writer.spice_name(
            self.block.module.netlist.devices[0], self.pdk.descriptor
        )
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
            extracted_marks.extracted_from(post_layout.netlist.read_text()),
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


class ArgumentsTest(unittest.TestCase):
    def test_a_bare_at_names_no_file(self) -> None:
        """`@` without a path is an error that says what is missing, not a
        file of arguments that isn't in the runfiles."""
        printed = io.StringIO()
        with contextlib.redirect_stderr(printed), self.assertRaises(SystemExit):
            read.main(["@"])
        self.assertIn("@ names no file of arguments", printed.getvalue())


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
