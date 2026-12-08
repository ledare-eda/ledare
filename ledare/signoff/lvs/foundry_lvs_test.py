# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that the PDK's own LVS deck, KLayout's, and Ledare's LVS, Magic's
and netgen's (lvs.rs, through lvs_check.py), recognise the devices that Ledare draws, as
the PDK's rules of device recognition say: each fixture of the PDK's
(<pdk>_foundry_lvs.txtpb, its messages foundry_lvs.proto's), a circuit of
Ledare's own and its layout, matches in both, the deck extracting each of
the circuit's devices with its cell, its terminals' nets and its sizes;
and each of its variants, its layout with a layer dropped or added, or the
deck run with another option, matches in each as the fixture says, the
deck extracting the cells that it names. So a fixture fails where a
drawing loses what makes its device what the circuit says, such as a
marker layer.

The deck reads the circuit as CDL, which `_cdl` writes from its devices,
and Ledare's LVS the netlist that its blocks' LVS compares. The deck runs
with no host tool on its PATH but the bash that strmrun's launcher starts.

Usage: foundry_lvs_test.py <pdk> <fixtures rlocation> <strmrun rlocation>
  <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections import Counter
from collections.abc import Mapping
from pathlib import Path
from typing import assert_never

import gdstk
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import devices as circuit_devices
from ledare.layout import cell_pb2, gds, names
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import passives, primitives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.signoff import placed_rows
from ledare.signoff.lvs import foundry_lvs_pb2
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits

PDK = ""
FIXTURES = ""
STRMRUN = ""
MAGIC = ""
NETGEN = ""

# How many terminals a device of the deck's netlist has, by its element.
_TERMINALS = {"M": 4, "R": 3, "C": 2, "D": 2}

# The letters that a device's name begins with in Magic's netlist, of every
# kind of device (`devices.KINDS`).
_MAGIC_DEVICES = "".join(
    sorted(
        {
            p
            for facts in circuit_devices.KINDS.values()
            for p in facts.extracted_prefixes
        }
    )
)
# SPICE's suffixes, in Magic's netlist.
_SCALE = {"": 1.0, "f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3, "k": 1e3}

# A size of a netlist's devices, as the test compares them: the devices'
# element, their cell, their terminals' nets, a source and a drain, or a
# resistor's or a capacitor's ends, in any order, then the others, a
# diode's anode and cathode in order; and the size that their total
# measures, their width in nm at a length in nm, or a capacitor's or a
# diode's area or perimeter, in thousandths of um^2 or um.
_Key = tuple[str, str, frozenset[str], tuple[str, ...], str]


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _um(nm: int) -> str:
    return f"{nm / 1000:g}u"


def _devices(
    name: str,
    drawing: passives.Drawing,
    transform: Transform = Transform(),
    pins: Mapping[tuple[str, str], str] | None = None,
    freeze: bool = True,
) -> Cell:
    """A cell `name` holding a device drawing's transformed `GENERATED` shapes
    and pins on the named terminals."""
    cell = Cell(name)
    for shape in drawing.shapes:
        moved = shape.transformed(transform)
        cell.add(moved.layer, moved.rect, moved.net, cell_pb2.Shape.GENERATED)
    for (device, terminal), net in (pins or {}).items():
        (found,) = {
            t.shape.transformed(transform)
            for t in drawing.terminals
            if (t.device, t.name) == (device, terminal)
        }
        cell.pin(net, found.layer, found.rect)
    if freeze:
        cell.freeze()
    return cell


class FoundryLvsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load(PDK)
        self.tech = Tech(self.pdk)
        self.fixtures = text_format.Parse(
            _runfile(FIXTURES).read_text(), foundry_lvs_pb2.FoundryLvs()
        )
        self.strmrun = _runfile(STRMRUN)
        self.magic = _runfile(MAGIC)
        self.netgen = _runfile(NETGEN)
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())
        # The deck runs with bash alone on its PATH, for strmrun's launcher:
        # GF180MCU's pinned deck's logger ran `pmap | tail`, which
        # third_party/pdk/gf180mcu_klayout_lvs.patch replaces by KLayout's own
        # figure, so that no host tool decides whether it runs.
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        bash = shutil.which("bash")
        assert bash is not None
        (Path(temporary.name) / "bash").symlink_to(bash)
        self.path = temporary.name
        for tool in ("pmap", "tail"):
            self.assertIsNone(shutil.which(tool, path=self.path), tool)

    def _drawn(self, fixture: foundry_lvs_pb2.Fixture) -> tuple[Block, Cell]:
        """The fixture's circuit and its layout, finished."""
        kind = fixture.WhichOneof("drawing")
        if kind == "inverter":
            return self._inverter(fixture.inverter)
        if kind == "resistors":
            return self._resistors(fixture.resistors)
        if kind == "diode":
            return self._diode(fixture.diode)
        assert kind == "capacitor", fixture.name
        return self._capacitor(fixture.capacitor)

    def _inverter(self, p: foundry_lvs_pb2.Inverter) -> tuple[Block, Cell]:
        """An inverter of the fixture's device class, drawn by the rows from
        the sign-off tests' diagram of one (ledare/signoff/testdata/
        inverter.stk), with its class's bands."""
        device_class = self.pdk.device_class(p.device_class or "core")
        length = device_class.min_length_nm
        fingers = p.fingers or 1
        netlist = Netlist()
        pmos = device_class.pmos(
            w=p.pmos_width_nm or 2 * p.nmos_width_nm, l=length, fingers=fingers
        )
        nmos = device_class.nmos(w=p.nmos_width_nm, l=length, fingers=fingers)
        netlist.add("MP", pmos, d="y", g="a", s="vdd", b="vdd")
        netlist.add("MN", nmos, d="y", g="a", s="vss", b="vss")
        block = netlist.build(
            "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
        )
        diagram = "inverter_butted.stk" if p.butted else "inverter.stk"
        return block, placed_rows.of_block(block, diagram, self.pdk)

    def _resistors(self, p: foundry_lvs_pb2.Resistors) -> tuple[Block, Cell]:
        """Resistors side by side over their substrate tap, as the PDK's
        device library draws them (`passives.resistors`), pinned at their
        terminals; or one whose terminals are routed to columns on m3, left
        to right: its body's, a's and b's, each a wire on its terminal's
        metal from the terminal's middle across to its column and a stack of
        vias up to it there."""
        resistor = self.pdk.resistor_class(p.resistor_class).resistor(
            l=p.length_nm, multiplier=p.multiplier
        )
        netlist = Netlist()
        ports = [ground("vss")]
        names = [f"R{k}" for k in range(p.count)]
        for k, name in enumerate(names):
            netlist.add(name, resistor, a=f"a{k}", b=f"b{k}", body="vss")
            ports += [inout(f"a{k}"), inout(f"b{k}")]
        block = netlist.build("resistors", ports)
        tech = self.tech
        devices = {d.name: d.pdk_resistor for d in block.module.netlist.devices}
        drawing = passives.matched_heads(
            tech,
            passives.resistors(tech, [(n, devices[n]) for n in names], tap="down"),
        )
        if not p.routed:
            pins: dict[tuple[str, str], str] = {}
            for terminal in drawing.terminals:
                if terminal.shape.net not in pins.values():
                    pins[(terminal.device, terminal.name)] = terminal.shape.net
            return block, _devices(block.module.name, drawing, pins=pins)
        self.assertEqual(p.count, 1, "a routed fixture has one resistor")
        cell = _devices(block.module.name, drawing, freeze=False)
        # A column on m3 as wide as the pads of vias to it, and the least
        # distance between two such columns' centres, each on an even
        # number of grid steps.
        wide = tech.width("m3")
        for cut in tech.rules.cuts:
            if cut.above == "m3" or "m3" in cut.below:
                pad = primitives.via_pad(tech, "m3", cut.name, horizontal=False)
                wide = max(wide, pad.width)
        wide = -(-wide // (2 * tech.grid)) * 2 * tech.grid
        pitch = wide + tech.drawn_space("m3")
        pitch = -(-pitch // (2 * tech.grid)) * 2 * tech.grid
        drawn = Rect.bounding(s.rect for s in drawing.shapes)
        x = tech.snap_up(drawn.x1 + drawing.clearance + pitch // 2)
        shapes: list[Shape] = []
        columns: list[tuple[str, int]] = []
        for net, name in (("vss", "body"), ("a0", "a"), ("b0", "b")):
            (start,) = {
                t.shape for t in drawing.terminals if (t.device, t.name) == ("R0", name)
            }
            y = tech.snap_down(start.rect.cy)
            line = -(-tech.width(start.layer) // (2 * tech.grid)) * tech.grid
            left = tech.snap_down(start.rect.cx)
            shapes.append(
                Shape(start.layer, Rect(left - line, y - line, x + line, y + line), net)
            )
            shapes += primitives.via(tech, start.layer, "m3", x, y, net)
            columns.append((net, x))
            x += pitch
        box = Rect.bounding([drawn, *(s.rect for s in shapes)])
        rects = [
            (net, Rect(at - wide // 2, box.y0, at - wide // 2 + wide, box.y1))
            for net, at in columns
        ]
        shapes += [Shape("m3", rect, net) for net, rect in rects]
        for shape in shapes:
            cell.add(shape.layer, shape.rect, shape.net, shape.source)
        for net, rect in rects:
            cell.pin(net, "m3", rect)
        cell.freeze()
        return block, cell

    def _capacitor(self, p: foundry_lvs_pb2.Capacitor) -> tuple[Block, Cell]:
        """A capacitor from top to bottom, as the PDK's device library draws
        it (`passives.capacitor`), turned a half about its origin and
        mirrored, its terminals the ports' pins."""
        capacitor = self.pdk.capacitor_class(p.capacitor_class).capacitor(
            w=p.width_nm, l=p.length_nm
        )
        netlist = Netlist()
        netlist.add("C", capacitor, a="top", b="bottom")
        block = netlist.build("capacitor", [inout("top"), inout("bottom")])
        (device,) = block.module.netlist.devices
        cell = _devices(
            block.module.name,
            passives.capacitor(self.tech, "C", device.pdk_capacitor),
            Transform(rotation=180, mirror=True),
            pins={("C", "a"): "top", ("C", "b"): "bottom"},
        )
        return block, cell

    def _diode(self, p: foundry_lvs_pb2.Diode) -> tuple[Block, Cell]:
        """A diode from a to c, as the PDK's device library draws it
        (`passives.diode`), its terminals the ports' pins."""
        diode = self.pdk.diode_class(p.diode_class).diode(w=p.width_nm, l=p.length_nm)
        netlist = Netlist()
        netlist.add("D", diode, a="a", c="c")
        block = netlist.build("diode", [inout("a"), inout("c")])
        (device,) = block.module.netlist.devices
        cell = _devices(
            block.module.name,
            passives.diode(self.tech, "D", device.pdk_diode),
            pins={("D", "a"): "a", ("D", "c"): "c"},
        )
        return block, cell

    def _cdl(self, block: Block) -> str:
        """`block`'s circuit as CDL, as the PDK's own netlists give it to
        the deck: each device an element of its cell, with its width and
        length."""
        module = block.module
        lines = [f".SUBCKT {module.name} {' '.join(p.name for p in module.ports)}"]
        for device in module.netlist.devices:
            kind = circuit_devices.kind(device)
            match kind:
                case "mosfet":
                    m = device.mosfet
                    lines.append(
                        f"M{device.name} {m.d} {m.g} {m.s} {m.b} {m.cell} "
                        f"W={_um(m.finger_width_nm * m.fingers)} "
                        f"L={_um(m.length_nm)} M={m.multiplier}"
                    )
                case "pdk_resistor":
                    r = device.pdk_resistor
                    lines.append(
                        f"R{device.name} {r.a} {r.b} {r.body} {r.cell} "
                        f"W={_um(r.width_nm)} L={_um(r.length_nm)} M={r.multiplier}"
                    )
                case "pdk_diode":
                    d = device.pdk_diode
                    area = d.width_nm * d.length_nm / 1e6
                    perimeter = 2 * (d.width_nm + d.length_nm)
                    lines.append(
                        f"D{device.name} {d.a} {d.c} {d.cell} A={area:g}p "
                        f"P={_um(perimeter)}"
                    )
                case "pdk_capacitor":
                    c = device.pdk_capacitor
                    lines.append(
                        f"C{device.name} {c.a} {c.b} {c.cell} W={_um(c.width_nm)} "
                        f"L={_um(c.length_nm)} M={c.multiplier}"
                    )
                case (
                    "ideal_resistor"
                    | "ideal_capacitor"
                    | "ideal_inductor"
                    | "voltage_source"
                    | "current_source"
                    | "vcvs"
                    | "vccs"
                    | "switch"
                ):
                    self.fail(f"{device.name}, a {kind}, is no block's device")
                case _:
                    assert_never(kind)
        return "\n".join([*lines, ".ENDS", ""])

    def _expected(self, block: Block) -> Counter[_Key]:
        """The circuit's devices' sizes, as `_extracted` gives a netlist's:
        parallel devices total alike, so that a deck that merges them
        compares as one that keeps them."""
        totals: Counter[_Key] = Counter()
        for device in block.module.netlist.devices:
            kind = circuit_devices.kind(device)
            match kind:
                case "mosfet":
                    m = device.mosfet
                    ends, others = frozenset((m.d, m.s)), (m.g, m.b)
                    key = ("M", m.cell, ends, others, f"W at L {m.length_nm}")
                    totals[key] += m.finger_width_nm * m.fingers * m.multiplier
                case "pdk_resistor":
                    r = device.pdk_resistor
                    ends, others = frozenset((r.a, r.b)), (r.body,)
                    key = ("R", r.cell, ends, others, f"W at L {r.length_nm}")
                    totals[key] += r.width_nm * r.multiplier
                case "pdk_diode":
                    d = device.pdk_diode
                    area = d.width_nm * d.length_nm // 1000
                    perimeter = 2 * (d.width_nm + d.length_nm)
                    totals[("D", d.cell, frozenset(), (d.a, d.c), "A")] += area
                    totals[("D", d.cell, frozenset(), (d.a, d.c), "P")] += perimeter
                case "pdk_capacitor":
                    c = device.pdk_capacitor
                    ends = frozenset((c.a, c.b))
                    area = c.width_nm * c.length_nm // 1000
                    perimeter = 2 * (c.width_nm + c.length_nm)
                    totals[("C", c.cell, ends, (), "A")] += area * c.multiplier
                    totals[("C", c.cell, ends, (), "P")] += perimeter * c.multiplier
                case (
                    "ideal_resistor"
                    | "ideal_capacitor"
                    | "ideal_inductor"
                    | "voltage_source"
                    | "current_source"
                    | "vcvs"
                    | "vccs"
                    | "switch"
                ):
                    self.fail(f"{device.name}, a {kind}, is no block's device")
                case _:
                    assert_never(kind)
        return totals

    def _extracted(self, netlist: str) -> tuple[Counter[_Key], list[str]]:
        """The sizes of the devices of the deck's netlist, as `_expected`
        gives the circuit's, and their cells. KLayout writes each device
        on a line of its own, continued on lines that start with "+": its
        name, its terminals' nets, a resistor's or a capacitor's value, its
        cell, then its parameters ("M$1 y a vdd vdd pfet_03v3 L=0.28U W=2U
        ...", "R$1 b0 a0 vss 5000 ppolyf_u_1k L=5U W=1U", "C$1 bottom top
        1.6e-13 cap_mim_2f0fF A=80P P=36U"), in metres with SI suffixes, or
        in microns."""
        joined = re.sub(r"\n\+", " ", netlist)
        si = self.fixtures.deck.si_units
        scale = {"P": 1e-12, "N": 1e-9, "U": 1e-6, "M": 1e-3, "": 1.0}
        totals: Counter[_Key] = Counter()
        cells: list[str] = []
        for line in joined.splitlines():
            fields = line.split()
            if not fields or fields[0][0] not in _TERMINALS:
                continue
            element = fields[0][0]
            count = _TERMINALS[element]
            nets = [net.replace("\\", "") for net in fields[1 : 1 + count]]
            rest = fields[1 + count :]
            if re.fullmatch(r"[-\d.e+]+", rest[0], re.I):
                rest = rest[1:]
            cell = rest[0]
            cells.append(cell)
            values: dict[str, float] = {}
            for field in rest[1:]:
                match = re.fullmatch(r"(\w+)=([-\d.e+]+)([PNUM]?)", field, re.I)
                if match:
                    key, number, suffix = match.groups()
                    values[key.upper()] = float(number) * scale[suffix.upper()]
            # In nm, or for an area in thousandths of um^2: SI's metres are
            # 1e9 nm, and its square metres 1e15 of them.
            length = 1e9 if si else 1000.0
            if element == "M":
                d, g, s, b = nets
                at = round(values["L"] * length)
                key = ("M", cell, frozenset((d, s)), (g, b), f"W at L {at}")
                totals[key] += round(values["W"] * length)
            elif element == "R":
                a, b, body = nets
                at = round(values["L"] * length)
                key = ("R", cell, frozenset((a, b)), (body,), f"W at L {at}")
                totals[key] += round(values["W"] * length)
            elif element == "D":
                area = 1e15 if si else 1000.0
                key = ("D", cell, frozenset(), tuple(nets))
                totals[(*key, "A")] += round(values["A"] * area)
                totals[(*key, "P")] += round(values["P"] * length)
            else:
                ends = frozenset(nets)
                area = 1e15 if si else 1000.0
                totals[("C", cell, ends, (), "A")] += round(values["A"] * area)
                totals[("C", cell, ends, (), "P")] += round(values["P"] * length)
        return totals, cells

    def _write(
        self, directory: Path, cell: Cell, variant: foundry_lvs_pb2.Variant | None
    ) -> Path:
        """Writes `cell` to a GDS in `directory`, changed as `variant` says."""
        library = gds.library(cell, self.tech)
        change = variant.WhichOneof("change") if variant else None
        if variant is not None and change == "drop":
            pair = self.tech.layer(variant.drop).gds
            for each in library.cells:
                if isinstance(each, gdstk.Cell):
                    each.filter([(pair.layer, pair.datatype)])
        elif variant is not None and change == "drop_overlapping":
            layer = self.tech.layer(variant.drop_overlapping.layer).gds
            over = self.tech.layer(variant.drop_overlapping.over).gds
            for each in library.cells:
                if not isinstance(each, gdstk.Cell):
                    continue
                boxes = [
                    p.bounding_box()
                    for p in each.polygons
                    if (p.layer, p.datatype) == (over.layer, over.datatype)
                ]
                dropped = [
                    p
                    for p in each.polygons
                    if (p.layer, p.datatype) == (layer.layer, layer.datatype)
                    and any(_overlap(p.bounding_box(), box) for box in boxes)
                ]
                self.assertTrue(dropped, variant.name)
                each.remove(*dropped)
        elif variant is not None and change == "add":
            top = library.top_level()[0]
            assert isinstance(top, gdstk.Cell)
            box = top.bounding_box()
            assert box is not None
            (x0, y0), (x1, y1) = box
            top.add(
                gdstk.rectangle(
                    (x0, y0),
                    (x1, y1),
                    layer=variant.add.layer,
                    datatype=variant.add.datatype,
                )
            )
        if variant is not None and variant.band:
            top = library.top_level()[0]
            assert isinstance(top, gdstk.Cell)
            band = self._band(cell, variant.band)
            pair = self.tech.layer(variant.band).gds
            top.add(
                gdstk.rectangle(
                    (band.x0 / 1000, band.y0 / 1000),
                    (band.x1 / 1000, band.y1 / 1000),
                    layer=pair.layer,
                    datatype=pair.datatype,
                )
            )
        path = directory / f"{cell.name}.gds"
        library.write_gds(str(path), timestamp=gds.TIMESTAMP)
        return path

    def _band(self, cell: Cell, marker: str) -> Rect:
        """The band of `marker` as the rows draw one over a frame of `cell`'s
        shapes: around its diffusion and taps by the marker's diffusion
        enclosure, around its poly by its poly enclosure and around its
        n-wells as drawn, rounded outwards to the grid."""
        (rules,) = [
            m for m in self.pdk.descriptor.layout.mos_markers if m.layer == marker
        ]
        reach = {
            "diff": rules.diffusion_enclosure_nm,
            "tap": rules.diffusion_enclosure_nm,
            "poly": rules.poly_enclosure_nm,
            "nwell": 0,
        }
        grown = [
            Rect(
                s.rect.x0 - reach[s.layer],
                s.rect.y0 - reach[s.layer],
                s.rect.x1 + reach[s.layer],
                s.rect.y1 + reach[s.layer],
            )
            for s in cell.shapes
            if s.layer in reach
        ]
        self.assertTrue(grown, f"{cell.name} has nothing for {marker} to cover")
        box = Rect.bounding(grown)
        return Rect(
            self.tech.snap_down(box.x0),
            self.tech.snap_down(box.y0),
            self.tech.snap_up(box.x1),
            self.tech.snap_up(box.y1),
        )

    def _magic(self, directory: Path, layout: Path) -> tuple[Counter[_Key], list[str]]:
        """What Magic extracts of `layout` for Ledare's LVS, cell by cell, as
        `_expected` gives the circuit's devices for a transistor (its cell,
        its terminals' nets and its width at its length), and every device's
        cell."""
        spice = lvs_check.extract(self.magic, self.pdk, layout, directory / "magic")
        unit = simulation_lib.cards_of(self.pdk).length_unit_m
        scale = unit
        lines: list[str] = []
        for line in spice.read_text().splitlines():
            if line.startswith("+") and lines:
                lines[-1] += " " + line[1:]
            else:
                lines.append(line)
            option = re.match(
                r"\.option\s+scale\s*=\s*([0-9.eE+-]+)([a-z]?)", line, re.I
            )
            if option:
                scale = float(option[1]) * _SCALE[option[2].lower()]
        mosfets = {
            cell
            for c in self.pdk.descriptor.device_classes
            for cell in (c.nmos.cell, c.pmos.cell)
        }
        totals: Counter[_Key] = Counter()
        cells: list[str] = []
        for line in lines:
            words = line.split()
            if not words or words[0][:1].upper() not in _MAGIC_DEVICES:
                continue
            plain = [w for w in words[1:] if "=" not in w]
            cell = plain[-1]
            cells.append(cell)
            if cell not in mosfets:
                continue
            nets = [names.net(n, ()).rstrip("#") for n in plain[:-1]]
            values: dict[str, float] = {}
            for word in words:
                if "=" not in word:
                    continue
                key, value = word.split("=", 1)
                match = re.fullmatch(r"([0-9.eE+-]+)([a-z]?)", value.lower())
                if match:
                    values[key.lower()] = float(match[1]) * _SCALE[match[2]]
            d, g, s, b = nets
            count = values.get("m", 1.0) * values.get("mult", 1.0)
            at = round(values["l"] * scale * 1e9)
            key = ("M", cell, frozenset((d, s)), (g, b), f"W at L {at}")
            totals[key] += round(values["w"] * scale * 1e9 * count)
        return totals, cells

    def _deck(
        self,
        directory: Path,
        layout: Path,
        top: str,
        schematic: Path,
        options: dict[str, str],
    ) -> tuple[bool, str]:
        """Runs the PDK's deck on `layout`'s cell `top` against
        `schematic`. Returns whether the netlists match, and the extracted
        netlist."""
        deck = self.fixtures.deck
        extracted = directory / "deck.cir"
        arguments = {
            "input": layout,
            deck.top_cell: top,
            "schematic": schematic,
            "report": directory / "deck.lvsdb",
            "target_netlist": extracted,
            **options,
        }
        command = [str(self.strmrun), str(pdk_lib.root(self.pdk) / deck.path)]
        for key, value in arguments.items():
            command += ["-v", f"{key}={value}"]
        run = subprocess.run(
            command,
            cwd=directory,
            env={
                **os.environ,
                "PATH": self.path,
                "HOME": str(directory),
                "TZ": "UTC",
            },
            capture_output=True,
            text=True,
            timeout=600,
        )
        printed = run.stdout + run.stderr
        (directory / "deck.log").write_text(printed)
        matched = "Congratulations! Netlists match." in printed
        if matched:
            self.assertEqual(run.returncode, 0, printed[-2000:])
        else:
            self.assertIn("Netlists don't match", printed, printed[-2000:])
            self.assertEqual(run.returncode, deck.mismatch_exit_code, printed[-2000:])
        return matched, extracted.read_text()

    def _run(
        self,
        name: str,
        block: Block,
        cell: Cell,
        variant: foundry_lvs_pb2.Variant | None = None,
    ) -> tuple[bool, str, bool, Path]:
        """Writes `cell`, changed as `variant` says, and the circuit, and
        runs the deck and Ledare's LVS on them. Returns whether the deck's
        netlists match, its extracted netlist, whether Ledare's match, with
        their properties, and the layout as written."""
        directory = self.outputs / name
        directory.mkdir(parents=True)
        layout = self._write(directory, cell, variant)
        schematic = directory / "circuit.cdl"
        schematic.write_text(self._cdl(block))
        options = dict(self.fixtures.deck.options)
        if variant is not None and variant.WhichOneof("change") == "option":
            options[variant.option.key] = variant.option.value
        matched, netlist = self._deck(directory, layout, cell.name, schematic, options)
        spice = directory / "circuit.spice"
        spice.write_text(subcircuits(block.package, self.pdk))
        lvs = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, layout, spice, directory / "lvs"
        )
        return matched, netlist, lvs.netlists_match and lvs.properties_match, layout

    def test_fixtures(self) -> None:
        """Each fixture matches in the deck and in Ledare's LVS, the deck
        extracting the circuit's devices, and each variant as it says,
        the deck extracting the cells that it names."""
        self.assertTrue(self.fixtures.fixtures)
        drawn = {rules.cell for rules in self.tech.rules.resistors}
        drawn |= {rules.cell for rules in self.tech.rules.capacitors}
        drawn |= {rules.cell for rules in self.tech.rules.diodes}
        for fixture in self.fixtures.fixtures:
            block, cell = self._drawn(fixture)
            expected = self._expected(block)
            # Of an inverter, what Magic extracts for Ledare's LVS is held
            # cell by cell too: the class's cells with the circuit's nets and
            # sizes, as the deck's.
            inverter = fixture.WhichOneof("drawing") == "inverter"
            with self.subTest(fixture=fixture.name):
                matched, netlist, ledare, layout = self._run(fixture.name, block, cell)
                self.assertTrue(matched, "the deck's netlists don't match")
                self.assertTrue(ledare, "Ledare's netlists don't match")
                self.assertEqual(self._extracted(netlist)[0], expected)
                if inverter:
                    magic = self._magic(self.outputs / fixture.name, layout)
                    self.assertEqual(magic[0], expected)
            for variant in fixture.variants:
                name = f"{fixture.name}_{variant.name}"
                with self.subTest(fixture=fixture.name, variant=variant.name):
                    matched, netlist, ledare, layout = self._run(
                        name, block, cell, variant
                    )
                    cells = self._extracted(netlist)[1]
                    self.assertEqual(Counter(cells), Counter(variant.extracted))
                    self.assertEqual(matched, variant.deck_matches)
                    self.assertEqual(ledare, variant.ledare_matches)
                    # Where a band or its absence is the change, Magic must
                    # read it as the deck does, or Ledare's LVS would pass a
                    # device of the wrong class: the same cells, or those
                    # that the fixture names where Magic has no cell of the
                    # deck's.
                    if inverter or variant.band:
                        magic = self._magic(self.outputs / name, layout)[1]
                        self.assertEqual(
                            Counter(magic),
                            Counter(variant.magic_extracted or variant.extracted),
                        )
                    else:
                        self.assertFalse(variant.magic_extracted, variant.name)
                    if variant.WhichOneof("change") == "option":
                        # A class that the deck extracts by another option,
                        # and the circuit doesn't name, is one that no
                        # layout of Ledare's draws, so that no circuit of
                        # Ledare's can name it.
                        circuit = {key[1] for key in expected}
                        self.assertFalse((set(cells) - circuit) & drawn, cells)


def _overlap(
    a: tuple[tuple[float, float], tuple[float, float]] | None,
    b: tuple[tuple[float, float], tuple[float, float]] | None,
) -> bool:
    """Whether two bounding boxes overlap with some area."""
    if a is None or b is None:
        return False
    (ax0, ay0), (ax1, ay1) = a
    (bx0, by0), (bx1, by1) = b
    return ax0 < bx1 and bx0 < ax1 and ay0 < by1 and by0 < ay1


if __name__ == "__main__":
    PDK, FIXTURES, STRMRUN, MAGIC, NETGEN = sys.argv[1:6]
    del sys.argv[1:6]
    unittest.main()
