"""Tests that DRC and LVS find what they should, on each PDK.

Usage: check_test.py <pdk> <magic rlocation> <netgen rlocation> <strmrun rlocation>
"""

from __future__ import annotations

import os
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import gdstk
import numpy as np
from gdsfactory.components import rectangle
from python.runfiles import runfiles

from ic.ledare import units, units_pb2
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import check, eda, extracted
from ic.ledare.layout.layout import (
    GDS_PRECISION,
    Component,
    Layout,
    Port,
    c_route,
    layout,
    straight_route,
)
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
)
from ic.ledare.sim import netlister
from ic.ledare.spec.conditions import nominal

PDK = ""
MAGIC = ""
NETGEN = ""
STRMRUN = ""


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


def _nfet_layout(block: Block, pdk: pdk_lib.Pdk) -> Component:
    layout = Layout(block, pdk)
    mosfet = layout.top << layout.mosfet("M1")
    layout.top << straight_route(
        layout.glayout, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
    )
    for port, net in (("gate_W", "g"), ("drain_E", "d"), ("tie_S_top_met_S", "s")):
        layout.pin(mosfet.ports[port], net)
    return layout.finish()


def _pair(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(0.5), l=2 * core.min_length_nm, multiplier=2)
    for k in (1, 2):
        netlist.add(f"M{k}", nmos, d=f"d{k}", g=f"g{k}", s="s", b="b")
    return netlist.build(
        "pair",
        [inout("d1"), inout("d2"), inp("g1"), inp("g2"), inout("s"), ground("b")],
    )


def _pair_layout(block: Block, pdk: pdk_lib.Pdk) -> Component:
    """The pair, with its sources joined by wires on both sides."""
    layout = Layout(block, pdk)
    pair = layout.top << layout.pair("M1", "M2")
    layout.wires(
        [[pair.ports["A_source_W"], pair.ports["B_source_W"]]],
        mirror=[[pair.ports["B_source_E"], pair.ports["A_source_E"]]],
    )
    for port, net in (
        ("A_drain_W", "d1"),
        ("B_drain_E", "d2"),
        ("A_gate_W", "g1"),
        ("B_gate_E", "g2"),
        ("A_source_E", "s"),
        ("welltie_S_top_met_S", "b"),
    ):
        layout.pin(pair.ports[port], net)
    return layout.finish()


@generator(params=units_pb2.Length, ports=[inout("d"), inp("g"), ground("s")])
def transistor(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A transistor `p` wide, as a block for others to instantiate."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=p, l=2 * core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@layout(schematic=transistor)
def transistor_layout(p: units_pb2.Length, layout: Layout) -> None:
    mosfet = layout.top << layout.mosfet("M1")
    layout.top << straight_route(
        layout.glayout, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
    )
    layout.pin(mosfet.ports["drain_E"], "d")
    layout.pin(mosfet.ports["gate_W"], "g")
    layout.pin(mosfet.ports["tie_S_top_met_S"], "s")


_CHAIN_PORTS = [inp("g"), out("y"), ground("s")]


def _add_chain(pdk: pdk_lib.Pdk, netlist: Netlist, x2_gate: str = "x") -> None:
    """Two `transistor`s: X1's drain drives X2's gate, or X2's gate is
    `x2_gate`."""
    block = transistor(units.um(4), pdk)
    netlist.add("X1", block, d="x", g="g", s="s")
    netlist.add("X2", block, d="y", g=x2_gate, s="s")


@generator(params=NoParameters, ports=_CHAIN_PORTS)
def chain(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    _add_chain(pdk, netlist)


def _y(port: Port) -> float:
    return float(np.asarray(port.center, dtype=float)[1])


@layout(schematic=chain)
def chain_layout(p: NoParameters, layout: Layout) -> None:
    """X2 to the right of X1, its gate level with X1's drain."""
    g = layout.glayout
    x1 = layout.instance("X1", transistor_layout)
    x2 = layout.instance("X2", transistor_layout)
    x2.move(
        (
            g.snap_to_2xgrid(x1.xmax - x2.xmin + 2.0),
            g.snap_to_2xgrid(_y(x1.ports["d"]) - _y(x2.ports["g"])),
        )
    )
    layout.top << straight_route(g, x1.ports["d"], x2.ports["g"])
    layout.top << c_route(
        g, x1.ports["s"], x2.ports["s"], width1=1.0, width2=1.0, cwidth=1.0
    )
    layout.pin(x1.ports["g"], "g")
    layout.pin(x2.ports["d"], "y")
    layout.pin(x1.ports["s"], "s")


# Fingers and whether the gates are short (see SourceDrain in pdk.proto) of
# the transistors that `_transistors` lays out. `_pair` has multipliers.
_SIZES = ((1, True), (2, True), (3, False), (4, False))


def _transistors(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    # The bulk is the substrate, which joins the sources.
    ports = [ground("s")]
    for k, (fingers, short) in enumerate(_SIZES, 1):
        nmos = core.nmos(
            w=units.um(fingers),
            l=core.min_length_nm * (1 if short else 2),
            fingers=fingers,
        )
        netlist.add(f"M{k}", nmos, d=f"d{k}", g=f"g{k}", s="s", b="s")
        ports += [inout(f"d{k}"), inp(f"g{k}")]
    return netlist.build("transistors", ports)


def _transistors_layout(block: Block, pdk: pdk_lib.Pdk) -> Component:
    """`_transistors`, one above the other."""
    layout = Layout(block, pdk)
    y = 0.0
    for k in range(1, len(_SIZES) + 1):
        mosfet = layout.top << layout.mosfet(f"M{k}")
        mosfet.movey(y - mosfet.ymin)
        y = mosfet.ymax + 2.0
        layout.top << straight_route(
            layout.glayout, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
        )
        layout.pin(mosfet.ports["gate_W"], f"g{k}")
        layout.pin(mosfet.ports["drain_E"], f"d{k}")
        layout.pin(mosfet.ports["tie_S_top_met_S"], "s")
    return layout.finish()


def _net(node: str) -> str:
    """The net of a node of an extracted netlist: Magic names the nodes of a
    net's resistor network after it, e.g. `d1.n3`, and the net itself, if it
    has no label, e.g. `a_15_n84#`."""
    return node.split(".")[0].rstrip("#")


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


def _resistors(spice: str) -> list[tuple[str, str, float]]:
    """The resistors of an extracted netlist: their nodes and ohms."""
    resistors = []
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("R"):
            assert _net(words[1]) == _net(words[2]), line
            resistors.append((words[1], words[2], float(words[3])))
    return resistors


def _resistances(spice: str) -> dict[str, float]:
    """The total resistance of each net's resistor network, in ohms."""
    resistances: dict[str, float] = {}
    for a, _, ohms in _resistors(spice):
        resistances[_net(a)] = resistances.get(_net(a), 0.0) + ohms
    return resistances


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


# The sheet resistance of glayout's met2 (Metal2 on GF180MCU, met1 on SKY130)
# in Magic's tech files, in ohms.
_MET2_SHEET_OHMS = {"gf180mcuD": 0.090, "sky130A": 0.125}


class CheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(PDK)
        self.magic = _runfile(MAGIC)
        self.netgen = _runfile(NETGEN)
        self.strmrun = _runfile(STRMRUN)
        self.directory = Path(tempfile.mkdtemp())
        self.block = _nfet(self.pdk, 1)
        self.gds = self.directory / "nfet.gds"
        _nfet_layout(self.block, self.pdk).write_gds(self.gds, precision=GDS_PRECISION)

    def _lvs(self, reference: str) -> eda.Lvs:
        cell, extracted = eda.extract(
            self.magic, self.pdk, self.gds, self.directory / "ext"
        )
        self.assertEqual(cell, self.block.name)
        spice = self.directory / "reference.spice"
        spice.write_text(reference)
        return eda.lvs(
            self.netgen,
            self.pdk,
            (extracted, cell),
            (spice, cell),
            self.directory / "lvs",
        )

    def _reference(self, block: Block) -> str:
        text = netlister.subcircuits(block.package, self.pdk.descriptor)
        return text.replace(block.name, self.block.name)

    def _drc(self, gds: Path) -> eda.Drc:
        """Runs the PDK's DRC deck, as the layout tests of blocks do."""
        _, result = eda.pdk_drc(
            self.pdk, gds, self.directory / "drc", self.magic, self.strmrun
        )
        return result

    def test_drc_passes_a_clean_layout(self) -> None:
        result = self._drc(self.gds)
        self.assertEqual(
            (result.cell, result.violations, result.rules), (self.block.name, 0, {})
        )

    def test_drc_finds_a_narrow_wire(self) -> None:
        layout = Layout(self.block, self.pdk)
        dirty = Component("dirty")
        dirty << rectangle(size=(0.1, 2), layer=layout.glayout.get_glayer("met2"))
        gds = self.directory / "dirty.gds"
        dirty.write_gds(gds, precision=GDS_PRECISION)
        result = self._drc(gds)
        self.assertGreater(result.violations, 0)
        self.assertEqual(sum(result.rules.values()), result.violations)
        self.assertTrue(any("width" in rule for rule in result.rules), result.rules)

    def test_drc_needs_one_top_cell(self) -> None:
        library = gdstk.Library()
        for name in ("a", "b"):
            library.new_cell(name).add(gdstk.rectangle((0, 0), (1, 1), layer=1))
        gds = self.directory / "two.gds"
        library.write_gds(str(gds))
        with self.assertRaisesRegex(eda.ToolError, "one top cell"):
            self._drc(gds)

    def test_klayout_drc_fails_when_the_deck_fails(self) -> None:
        """The deck exits successfully whether or not it finds violations;
        a deck that stops with an error must not pass."""
        if not self.pdk.descriptor.verification.HasField("klayout_drc"):
            self.skipTest(f"{PDK} has no KLayout DRC deck")
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        descriptor.verification.klayout_drc.variables.add(name="variant", value="Z")
        broken = pdk_lib.Pdk(descriptor)
        with self.assertRaisesRegex(eda.ToolError, "klayout failed"):
            eda.klayout_drc(self.strmrun, broken, self.gds, self.directory / "drc")

    def test_drc_style_must_exist(self) -> None:
        with self.assertRaisesRegex(eda.ToolError, "no DRC style"):
            eda.drc(self.magic, self.pdk, self.gds, self.directory / "drc", "drc(nope)")

    def test_extracted_device_simulates_like_the_schematic(self) -> None:
        """Catches sizes in the extracted netlist that the simulator reads
        differently, e.g. in other units; parasitics change DC little.

        Both are in one testbench, as a post-layout block is next to other
        devices, so that settings in the extracted netlist that would change
        how other devices are read (such as `.option scale`) show too.
        """
        dut = check.extract_verified(
            self.magic, self.netgen, self.pdk, self.gds, self.block, self.directory
        ).block
        (condition,) = nominal.resolve(self.pdk)
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VG", parts.vsource(condition.vdd / 2), p="g", n="gnd")
        for name, device in (("SCHEMATIC", self.block), ("LAYOUT", dut)):
            bench.add(
                f"V{name}", parts.vsource(condition.vdd / 2), p=f"d_{name}", n="gnd"
            )
            bench.add(name, device, d=f"d_{name}", g="g", s="gnd")
        result = condition.simulator.op(bench.build("bench", [ground("gnd")]))
        schematic = abs(result.scalar_i("VSCHEMATIC"))
        layout = abs(result.scalar_i("VLAYOUT"))
        self.assertGreater(schematic, 1e-6)
        # The layout's wire resistance takes a few percent off (4 % on
        # SKY130, whose source and drain wires are local interconnect); wrong
        # units would be off by orders of magnitude.
        self.assertAlmostEqual(layout / schematic, 1, delta=0.1)

    def _drain_wire(self, block: Block, length: float) -> Path:
        """A layout of `block`'s transistor M1, with `length` um of
        minimum-width wire from its drain to pin `d`. Returns the GDS file."""
        layout = Layout(block, self.pdk)
        g = layout.glayout
        mosfet = layout.top << layout.mosfet("M1")
        layout.top << straight_route(
            g, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
        )
        drain = mosfet.ports["drain_E"]
        if length:
            wire = layout.top << rectangle(
                size=(length, g.get_grule("met2")["min_width"]),
                layer=g.get_glayer("met2"),
                centered=True,
            )
            x, y = np.asarray(drain.center, dtype=float)
            wire.move((float(x) + length / 2, float(y)))
            drain = wire.ports["e3"]
        for port, net in (
            (mosfet.ports["gate_W"], "g"),
            (drain, "d"),
            (mosfet.ports["tie_S_top_met_S"], "s"),
        ):
            layout.pin(port, net)
        gds = self.directory / f"{block.name}_{length}.gds"
        layout.finish().write_gds(gds, precision=GDS_PRECISION)
        return gds

    def _drain_wire_resistance(self, length: float) -> float:
        """The resistance from the drain pin to the nearest of the
        transistor's drain terminals, with `length` um of minimum-width wire
        between them."""
        gds = self._drain_wire(self.block, length)
        spice = eda.extract_parasitics(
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
        its resistance."""
        length = 60.0
        width = Layout(self.block, self.pdk).glayout.get_grule("met2")["min_width"]
        wire_ohms = _MET2_SHEET_OHMS[PDK] * length / width
        # Over Magic's threshold for extracting a net's resistance.
        self.assertGreater(wire_ohms, 10)
        added = self._drain_wire_resistance(length) - self._drain_wire_resistance(0)
        self.assertAlmostEqual(added, wire_ohms, delta=0.05 * wire_ohms)

    def _capacitance_only(self, gds: Path, workdir: Path) -> str:
        """The netlist of `gds` extracted with capacitances but without
        resistance."""
        netlist = workdir / "extracted.spice"
        script = (
            eda._load_top_cell(gds)
            + f"""
extract do capacitance
extract do coupling
extract all
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o {netlist}
"""
        )
        eda.run_magic(self.magic, self.pdk, script, workdir)
        return netlist.read_text()

    def test_extraction_keeps_every_nets_capacitance(self) -> None:
        """With resistance, every net has the capacitances it has without:
        one without a label (x, from M1's drain to M2's gate), whose resistor
        network replaces it, and those with one."""
        netlist = Netlist()
        core = self.pdk.device_class("core")
        # On GF180MCU, Magic leaves x without a network with 1 um wide
        # transistors.
        nmos = core.nmos(w=units.um(4), l=2 * core.min_length_nm)
        netlist.add("M1", nmos, d="x", g="g", s="s", b="s")
        netlist.add("M2", nmos, d="y", g="x", s="s", b="s")
        block = netlist.build("chain", [inp("g"), out("y"), ground("s")])
        layout = Layout(block, self.pdk)
        g = layout.glayout
        m1 = layout.top << layout.mosfet("M1")
        m2 = layout.top << layout.mosfet("M2")
        drain_y = float(np.asarray(m1.ports["drain_E"].center, dtype=float)[1])
        gate_y = float(np.asarray(m2.ports["gate_W"].center, dtype=float)[1])
        m2.move(
            (
                g.snap_to_2xgrid(m1.xmax - m2.xmin + 2.0),
                g.snap_to_2xgrid(drain_y - gate_y),
            )
        )
        layout.top << straight_route(g, m1.ports["drain_E"], m2.ports["gate_W"])
        for mosfet in (m1, m2):
            layout.top << straight_route(
                g, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
            )
        layout.top << c_route(
            g, m1.ports["tie_S_top_met_S"], m2.ports["tie_S_top_met_S"]
        )
        layout.pin(m1.ports["gate_W"], "g")
        layout.pin(m2.ports["drain_E"], "y")
        layout.pin(m1.ports["tie_S_top_met_S"], "s")
        gds = self.directory / "chain.gds"
        layout.finish().write_gds(gds, precision=GDS_PRECISION)
        workdir = self.directory / "pex"
        spice = eda.extract_parasitics(self.magic, self.pdk, gds, workdir)
        # x's resistor network replaced it.
        networks = (workdir / f"{block.name}.res.ext").read_text()
        self.assertIn("killnode", networks)
        with_resistance = _capacitances(spice.read_text())
        without = _capacitances(self._capacitance_only(gds, self.directory / "c"))
        self.assertEqual(
            sorted(map(sorted, with_resistance)), sorted(map(sorted, without))
        )
        for nets, value in without.items():
            # Magic's capacitances with resistance differ in the fifth digit.
            self.assertAlmostEqual(
                with_resistance[nets], value, delta=1e-3 * value, msg=sorted(nets)
            )

    def _chain_gds(self) -> Path:
        gds = self.directory / "chain_hierarchy.gds"
        chain_layout(NoParameters(), self.pdk).write_gds(gds, precision=GDS_PRECISION)
        return gds

    def test_lvs_compares_the_hierarchy(self) -> None:
        """The layout's cells are the schematic's modules, so LVS compares
        X1 and X2's cell with its subcircuit, and then the chain with that
        cell as a black box."""
        block = chain(NoParameters(), self.pdk)
        gds = self._chain_gds()
        self.assertEqual(
            sorted(cell.name for cell in gdstk.read_gds(str(gds)).cells),
            sorted([block.name, block.instance("X1").name]),
        )
        cell, layout_netlist = eda.extract(
            self.magic, self.pdk, gds, self.directory / "ext"
        )
        self.assertEqual(cell, block.name)
        reference = self.directory / "chain_reference.spice"
        reference.write_text(netlister.subcircuits(block.package, self.pdk.descriptor))
        result = eda.lvs(
            self.netgen,
            self.pdk,
            (layout_netlist, cell),
            (reference, cell),
            self.directory / "lvs",
        )
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)
        report = (self.directory / "lvs" / "lvs.report").read_text()
        self.assertIn(f"Circuit 2: {block.instance('X1').name}", report)

        # X2's gate on the chain's input instead of X1's drain.
        netlist = Netlist()
        _add_chain(self.pdk, netlist, x2_gate="g")
        wrong = netlist.build("chain", _CHAIN_PORTS)
        reference.write_text(
            netlister.subcircuits(wrong.package, self.pdk.descriptor).replace(
                wrong.name, block.name
            )
        )
        result = eda.lvs(
            self.netgen,
            self.pdk,
            (layout_netlist, cell),
            (reference, cell),
            self.directory / "lvs_wrong",
        )
        self.assertFalse(result.netlists_match, result.result)

    def test_drc_finds_errors_in_subcells(self) -> None:
        g = Layout(self.block, self.pdk).glayout
        dirty = transistor_layout(units.um(4), self.pdk)._cell.copy("dirty")
        box = dirty.bounding_box()
        assert box is not None
        (_, bottom), (right, _) = box
        layer, datatype = g.get_glayer("met2")
        dirty.add(
            gdstk.rectangle(
                (right + 2, bottom), (right + 2.1, bottom + 2), layer, datatype
            )
        )
        top = gdstk.Cell("top")
        top.add(gdstk.Reference(dirty, (0, 0)), gdstk.Reference(dirty, (0, 30)))
        library = gdstk.Library()
        library.add(top, dirty)
        gds = self.directory / "dirty_hierarchy.gds"
        library.write_gds(str(gds))
        result = eda.drc(self.magic, self.pdk, gds, self.directory / "drc", "drc(full)")
        self.assertEqual(result.cell, "top")
        self.assertGreater(result.violations, 0)
        self.assertTrue(any("width" in rule for rule in result.rules), result.rules)

    def test_hierarchical_layout_is_extracted_flat(self) -> None:
        """One subcircuit, with the chain's ports and all of its
        capacitance."""
        block = chain(NoParameters(), self.pdk)
        gds = self._chain_gds()
        post_layout = check.extract_verified(
            self.magic, self.netgen, self.pdk, gds, block, self.directory
        )
        spice, dut = post_layout.netlist, post_layout.block
        self.assertEqual(sorted(dut.pins), ["g", "s", "y"])
        total = sum(_capacitances(spice.read_text()).values())
        # Without resistance, Magic extracts the hierarchy as it is.
        without = _capacitances(self._capacitance_only(gds, self.directory / "c"))
        self.assertGreater(total, 1.0)
        self.assertAlmostEqual(total, sum(without.values()), delta=1e-3 * total)

    def test_extraction_gives_the_same_files_every_time(self) -> None:
        """Magic writes the same files from the same layout in every run,
        though where its data is in memory differs from one run to the next
        (unpatched, three runs of this layout differed most of the time on
        SKY130, and sometimes on GF180MCU), and in every time zone."""
        gds = self._chain_gds()
        runs = []
        # POSIX time zones, which need no time zone database.
        for k, zone in enumerate(["UTC0", "JST-9", "EST5"]):
            workdir = self.directory / f"pex{k}"
            with mock.patch.dict(os.environ, {"TZ": zone}):
                eda.extract_parasitics(self.magic, self.pdk, gds, workdir)
            runs.append(
                {
                    path.name: path.read_bytes()
                    for path in workdir.iterdir()
                    # The script names the directory; the log is no result.
                    if path.name not in ("magic.log", "script.tcl")
                }
            )
        self.assertIn("extracted.spice", runs[0])
        for run in runs[1:]:
            self.assertEqual(sorted(run), sorted(runs[0]))
            for name, contents in run.items():
                self.assertEqual(contents, runs[0][name], msg=name)

    def test_pair_matches_and_is_symmetric(self) -> None:
        """A pair's two transistors get the same parasitics."""
        block = _pair(self.pdk)
        gds = self.directory / "pair.gds"
        _pair_layout(block, self.pdk).write_gds(gds, precision=GDS_PRECISION)
        cell, layout_netlist = eda.extract(
            self.magic, self.pdk, gds, self.directory / "ext"
        )
        reference = self.directory / "pair_reference.spice"
        reference.write_text(netlister.subcircuits(block.package, self.pdk.descriptor))
        result = eda.lvs(
            self.netgen,
            self.pdk,
            (layout_netlist, cell),
            (reference, block.name),
            self.directory / "lvs",
        )
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)

        spice = eda.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex"
        )
        self._assert_junctions_match(block, spice.read_text())
        capacitances = _capacitances(spice.read_text())
        mirror = {"d1": "d2", "d2": "d1", "g1": "g2", "g2": "g1"}
        for nets, value in capacitances.items():
            mirrored = frozenset(mirror.get(net, net) for net in nets)
            other = capacitances.get(mirrored, 0.0)
            self.assertAlmostEqual(
                value, other, delta=0.01 + 0.01 * value, msg=f"{sorted(nets)}"
            )
        # The drains are loaded, so the comparison means something.
        self.assertGreater(capacitances.get(frozenset({"d1", "b"}), 0.0), 0.1)
        resistances = _resistances(spice.read_text())
        for net, value in resistances.items():
            other = resistances.get(mirror.get(net, net), 0.0)
            self.assertAlmostEqual(value, other, delta=0.01 + 0.01 * value, msg=net)

    def test_netlists_have_the_layouts_junctions(self) -> None:
        """Schematic netlists give transistors the source and drain geometry
        that their layouts have."""
        block = _transistors(self.pdk)
        gds = self.directory / "transistors.gds"
        _transistors_layout(block, self.pdk).write_gds(gds, precision=GDS_PRECISION)
        spice = eda.extract_parasitics(
            self.magic, self.pdk, gds, self.directory / "pex"
        )
        self._assert_junctions_match(block, spice.read_text())

    def _assert_junctions_match(self, block: Block, extracted_spice: str) -> None:
        layout = _junctions(extracted_spice)
        schematic = _junctions(
            netlister.subcircuits(block.package, self.pdk.descriptor)
        )
        self.assertEqual(sorted(layout), sorted(schematic))
        for net, (area, perimeter) in schematic.items():
            self.assertGreater(area, 0)
            self.assertAlmostEqual(layout[net][0], area, delta=1e-4, msg=net)
            self.assertAlmostEqual(layout[net][1], perimeter, delta=1e-3, msg=net)

    def test_lvs_matches_the_schematic(self) -> None:
        result = self._lvs(self._reference(self.block))
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)

    def test_lvs_finds_a_different_size(self) -> None:
        result = self._lvs(self._reference(_nfet(self.pdk, 2)))
        self.assertTrue(result.netlists_match, result.result)
        self.assertFalse(result.properties_match)

    def test_lvs_finds_a_different_connection(self) -> None:
        name = netlister.spice_name(
            self.block.module.netlist.devices[0], self.pdk.descriptor
        )
        reference = self._reference(self.block).replace(
            f"{name} d g s s", f"{name} g d s s"
        )
        self.assertNotEqual(reference, self._reference(self.block))
        result = self._lvs(reference)
        self.assertFalse(result.netlists_match, result.result)

    def test_extract_verified_ties_lvs_to_the_gds(self) -> None:
        post_layout = check.extract_verified(
            self.magic, self.netgen, self.pdk, self.gds, self.block, self.directory
        )
        self.assertEqual(post_layout.lvs.gds_sha256, eda.gds_sha256(self.gds))
        self.assertEqual(
            eda.extracted_from(post_layout.netlist.read_text()),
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
            check.extract_verified(
                self.magic, self.netgen, self.pdk, self.gds, wrong, self.directory
            )
        self.assertFalse(raised.exception.lvs.netlists_match)

    def test_lvs_finds_a_different_pin(self) -> None:
        reference = self._reference(self.block).replace(" d g s\n", " d g x\n")
        reference = reference.replace(" s s ", " x x ")
        result = self._lvs(reference)
        self.assertFalse(result.netlists_match, result.result)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, STRMRUN = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
