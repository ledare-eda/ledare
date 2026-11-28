"""Tests that resistors of each class and capacitors drawn from a PDK's
layout rules pass its DRC deck and LVS, over a few sizes, and that
extraction leaves each class's heads to its model.

Usage: passives_check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import re
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout import (
    cell_pb2,
    extracted_marks,
    extraction_check,
    gds,
    magic_testing,
    names,
)
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import passives as drawings
from ledare.layout.devices import primitives
from ledare.layout.geometry import Transform
from ledare.layout.layout import Layout, Rect
from ledare.layout.rows.native import NativeContact, NativeRows
from ledare.layout.stick.cases import script_rows
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import diagrams
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check
from ledare.sim import spice_writer
from ledare.tests.passives_fixture import testing as passives
from ledare.tests.passives_fixture.two_diodes import two_diodes

PDK = ""
MAGIC = ""
NETGEN = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


# Another resistor device that Magic's tech file defines on the layer of
# "poly_high"'s body, by PDK.
_OTHER_DEVICES_OF_THE_BODY = {"sky130A": "sky130_fd_pr__res_high_po_0p69"}

# The share of a head's model resistance that separates a resistor's end
# whose head is left to its model, with the wiring above the contacts
# alone, from one whose head is kept, each under the contacts alone and
# under the head poly alone, so that each half of Magic's heads patch is
# tested where it can be.
_HEAD_BOUNDS = {
    # 2.55 ohms for poly_high and 2.4 for poly_p: over the wiring, 0.16 and
    # 0.12, and under poly_high's head poly alone, 3.1, and its contacts
    # alone, 4.0 (poly_p's single contact and poly have 11.1).
    "gf180mcuD": 0.03,
    # 15.25 ohms: over the wiring, 9.66, 2.86 of it li over the head
    # outside its cut (the extraction's copy draws xpc over the cut alone;
    # with li at no resistance, 1.98 are left, as with the whole head xpc),
    # and under the contacts alone, 50.7, and a turned head's poly, 39.5.
    "sky130A": 0.05,
}


def _sizes(line: str) -> dict[str, float]:
    """The numbers of a netlist's line's parameters, by name, each with its
    SI prefix ("4p", "9u", "5m") or none."""
    prefixes = {"f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3}
    found: dict[str, float] = {}
    for name, value in re.findall(r"(\w+)=(\S+)", line):
        scale = prefixes.get(value[-1], 1.0)
        found[name] = float(value[:-1] if value[-1] in prefixes else value) * scale
    return found


def _terminal(contact: NativeContact | None) -> Shape:
    """The shape of a passive row's terminal `contact`, which it has."""
    assert contact is not None
    return contact.shape


class PassivesCheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(PDK)
        self.magic = _runfile(MAGIC)
        self.netgen = _runfile(NETGEN)
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())

    def _check(
        self,
        name: str,
        block: Block,
        rows: Sequence[str],
        gaps: str = "",
        draw: Callable[[Layout, NativeRows], None] | None = None,
    ) -> Path:
        """Lays out `block` as `rows`, each a script's row
        (`resistors("r", "R0")`), from the top down, with `gaps`, the
        script's list of them, placed from a procedural layout of the rows
        alone, as the drawing step's script mode places them; writes what
        `draw` writes into the cell, given the rows; pins a terminal or
        rail of each port that it leaves unpinned; finishes it, and checks
        that the layout passes DRC and LVS. Returns the GDS."""
        layout = Layout(block, self.pdk)
        listed = "".join(f"        {row},\n" for row in rows)
        script = f"def layout():\n    place_rows([\n{listed}    ], gaps = [{gaps}])\n"
        native = script_rows.rows(layout, f"{name}.stk.star", text=script)
        if draw is not None:
            draw(layout, native)
        ports = {port.name for port in block.module.ports}
        for row in native.rows:
            for contact in [*row.contacts, *([row.rail] if row.rail else [])]:
                shape = contact.shape
                pinned = {pin.net for pin in layout.cell.pins}
                if shape.net in ports - pinned:
                    layout.cell.pin(shape.net, shape.layer, shape.rect)
        return self._verify(name, block, layout.finish())

    def _verify(self, name: str, block: Block, cell: Cell) -> Path:
        """Checks that `cell`, the layout of `block`, passes DRC and LVS.
        Returns the GDS."""
        directory = self.outputs / name
        directory.mkdir(parents=True)
        path = directory / f"{name}.gds"
        gds.write(cell, Tech(self.pdk), path)
        spice = directory / f"{name}.spice"
        spice.write_text(spice_writer.subcircuits(block.package, self.pdk.descriptor))
        drc = drc_check.drc_report(self.pdk, path, directory / "drc")
        self.assertEqual(drc.violations, 0, f"{name}: {drc}")
        lvs = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, path, spice, directory / "lvs"
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, f"{name}: {lvs}")
        return path

    def _resistors(
        self,
        length_um: float,
        count: int = 1,
        multiplier: int = 1,
        width_um: float = 0,
        resistor_class: str = "poly_high",
    ) -> Block:
        resistor = self.pdk.resistor_class(resistor_class).resistor(
            l=units.um(length_um),
            w=units.um(width_um) if width_um else None,
            multiplier=multiplier,
        )
        netlist = Netlist()
        ports = [ground("vss")]
        for k in range(count):
            netlist.add(f"R{k}", resistor, a=f"a{k}", b=f"b{k}", body="vss")
            ports += [inout(f"a{k}"), inout(f"b{k}")]
        return netlist.build("resistors", ports)

    def _capacitor(
        self,
        width_um: float,
        length_um: float,
        multiplier: int = 1,
        substrate: bool = False,
    ) -> Block:
        """A capacitor, and with `substrate` a port vss for the substrate,
        which no device in the schematic has."""
        capacitor = self.pdk.capacitor_class("mim").capacitor(
            w=units.um(width_um), l=units.um(length_um), multiplier=multiplier
        )
        netlist = Netlist()
        netlist.add("C", capacitor, a="top", b="bottom")
        ports = [inout("top"), inout("bottom")]
        if substrate:
            ports.append(ground("vss", no_connect=True))
        return netlist.build("capacitor", ports)

    def test_resistors(self) -> None:
        """Resistors of each class: two of the least size in parallel, a
        row of three with the middle one flipped, a long one turned by a
        quarter, and one twice the least width, unless its class's width
        is fixed."""
        for c in self.pdk.descriptor.resistor_classes:
            shortest = c.min_length_nm / 1000
            variants: list[tuple[str, Block, str]] = [
                (
                    "shortest_two_parallel",
                    self._resistors(shortest, multiplier=2, resistor_class=c.name),
                    'resistors("r", "R0")',
                ),
                (
                    "row_of_three",
                    self._resistors(5, count=3, resistor_class=c.name),
                    'resistors("r", "R0 R1 R2", turned = ["R1"])',
                ),
                (
                    "long_turned",
                    self._resistors(20, resistor_class=c.name),
                    'resistors("r", "R0", turned = {"R0": 90})',
                ),
            ]
            if not c.fixed_width_nm:
                variants.append(
                    (
                        "wide",
                        self._resistors(
                            3,
                            width_um=2 * c.min_width_nm / 1000,
                            resistor_class=c.name,
                        ),
                        'resistors("r", "R0")',
                    )
                )
            for name, block, row in variants:
                with self.subTest(resistor_class=c.name, variant=name):
                    self._check(f"{c.name}_{name}", block, [row])

    def test_capacitors(self) -> None:
        d = self.pdk.capacitor_class("mim").descriptor
        smallest = max(d.min_width_nm, d.min_length_nm) / 1000
        variants: list[tuple[str, Block, str]] = [
            (
                "smallest_two_parallel",
                self._capacitor(smallest, smallest, multiplier=2),
                'capacitors("c", "C", contacts = "right")',
            ),
            (
                "oblong_contacts_left",
                self._capacitor(2 * smallest, 1.5 * smallest),
                'capacitors("c", "C", contacts = "left", turned = {"C": 180})',
            ),
            (
                "large",
                self._capacitor(30, 25),
                'capacitors("c", "C", contacts = "right")',
            ),
            # GF's 40 um specimen exercises DCF.1a dummy diffusion.
            # SKY130's 30 um plate meets the Magic generator's W/L
            # maximum and the package's derived capm.12 area bound.
            (
                "larger",
                self._capacitor(40, 40)
                if self.pdk.name == "gf180mcuD"
                else self._capacitor(30, 30),
                'capacitors("c", "C", contacts = "right")',
            ),
        ]
        for name, block, row in variants:
            with self.subTest(name):
                self._check(f"capacitor_{name}", block, [row])

    def test_capacitor_units(self) -> None:
        """Two units of a capacitor on bottom plates of their own, side by
        side in a row of units, legs down, at the row's pitch, joined as an
        array joins them: the top plates by a wire over them, the bottom
        plates by wires on their metal from their feet down to vias up to a
        wire. A substrate tap's rail, a row below the wire, ties the
        substrate to vss. The array is stated one fill-sensitive area, whose
        exclusion merges the units' over the gap between them, as
        GF180MCU's DE.4 asks of NDMY shapes nearer each other than 20 um."""
        d = self.pdk.capacitor_class("mim").descriptor
        smallest = max(d.min_width_nm, d.min_length_nm) / 1000
        block = self._capacitor(smallest, smallest, multiplier=2, substrate=True)

        def draw(layout: Layout, native: NativeRows) -> None:
            row = native.row("units")
            layout.exclude_fill("C", why="an array, whose units' exclusions merge")
            a = [_terminal(row.terminal("C", f"a.{k}")) for k in range(2)]
            feet = [_terminal(row.terminal("C", f"b.{k}")) for k in range(2)]
            cell = layout.cell
            drawn = cell_pb2.Shape.GENERATED
            cell.add(a[0].layer, a[0].rect.union(a[1].rect), "top", drawn)
            # The wires are as wide as the vias' pads: a pad wider than its
            # wire would be a notch in the bottom plate, which MIMTM.1 and
            # capm.11 measure as metal near the plate.
            tech = layout.tech
            plate = feet[0].layer
            cut = tech.cut_between(plate, a[0].layer)
            width = max(
                cut.size_nm + 2 * tech.enclosure(plate, cut.name).sides,
                tech.width(plate),
            )
            half = -(-width // (2 * tech.grid)) * tech.grid
            y = tech.snap_down(min(f.rect.y0 for f in feet) - 2 * row.clearance)
            xs = []
            for foot in feet:
                x = tech.snap_down(foot.rect.cx)
                cell.add(
                    plate, Rect(x - half, y, x + half, foot.rect.y0), "bottom", drawn
                )
                for s in primitives.via(
                    tech,
                    plate,
                    a[0].layer,
                    x,
                    y,
                    "bottom",
                    horizontal={plate: False, a[0].layer: True},
                    landed=(plate, a[0].layer),
                ):
                    cell.add(s.layer, s.rect, s.net, drawn)
                xs.append(x)
            # The pin on the wire: a label at the bottom plate's centre would
            # be under the top plate, where Magic doesn't see the plate.
            line = tech.width(a[0].layer) // 2
            wire = Rect(xs[0] - line, y - line, xs[1] + line, y + line)
            cell.add(a[0].layer, wire, "bottom", drawn)
            cell.pin("bottom", a[0].layer, Rect(xs[0], y - line, xs[1], y + line))

        rows = ['capacitor_units("units", "C C", legs = "down")', 'rail("tie", "vss")']
        # The rail's least gap below the units' row: room for the wire,
        # twice the units' clearance below their feet, and for the tap well
        # below it, as the tap stood 5 um below the wire.
        gaps = 'least_gap("units", "tie", 8000)'
        self._check("capacitor_units", block, rows, gaps, draw)

    def _diode(self, diode_class: str, width_um: float, length_um: float) -> Block:
        """A diode of `diode_class` from a to c, each a port."""
        diode = self.pdk.diode_class(diode_class).diode(
            w=units.um(width_um), l=units.um(length_um)
        )
        netlist = Netlist()
        netlist.add("D", diode, a="a", c="c")
        return netlist.build("diode", [inout("a"), inout("c")])

    def _written_diode_sizes(self, block: Block, cell: str) -> dict[str, float]:
        """The parameters of the diode of `cell` that the schematic's
        netlist of `block` writes, in its units."""
        (written,) = [
            _sizes(line)
            for line in spice_writer.subcircuits(block.package, self.pdk.descriptor)
            .lower()
            .splitlines()
            if cell in line
        ]
        return written

    def _assert_diode_sizes(
        self, block: Block, cell: str, spice: str, count: int
    ) -> None:
        """Checks that `spice`, a netlist that Magic extracted of `block`,
        has `count` diodes of `cell`, each at the area and perimeter that
        the schematic's netlist writes, in its units."""
        written = self._written_diode_sizes(block, cell)
        extracted = [
            _sizes(line) for line in spice.lower().splitlines() if cell in line
        ]
        self.assertEqual(len(extracted), count)
        for sizes in extracted:
            self.assertEqual(sizes.keys(), written.keys())
            for key, value in written.items():
                self.assertAlmostEqual(sizes[key] / value, 1, delta=1e-6)

    def _extract_scaled(self, gds: Path, workdir: Path) -> list[str]:
        """The netlists that Magic extracts of `gds` with ext2spice's scale,
        flat and hierarchical, as no extraction of Ledare's writes them."""
        workdir.mkdir(parents=True)
        netlists = [workdir / "flat.spice", workdir / "hierarchical.spice"]
        script = (
            magic_testing.load_top_cell(gds) + "extract all\next2spice format ngspice\n"
        )
        script += "ext2spice scale on\n"
        for hierarchy, netlist in zip(("off", "on"), netlists):
            script += f"ext2spice hierarchy {hierarchy}\n"
            script += f"ext2spice -o {magic_testing.tcl_string(str(netlist))}\n"
        magic_testing.loaded_cell(
            magic_testing.run_magic(self.magic, self.pdk, script, workdir), gds
        )
        return [netlist.read_text() for netlist in netlists]

    def _assert_scaled_diode_sizes(
        self, block: Block, diode_class: pdk_pb2.DiodeClass, spice: str
    ) -> None:
        """Checks that `spice`, a netlist that Magic wrote of `block` with
        ext2spice's scale, has one diode of `diode_class`, whose area and
        perimeter, in Magic's units, times its `.option scale`, a unit of
        the netlists' (5 nm, in metres or in microns), are the schematic's.
        With the scale, Magic writes them without the class's factors."""
        (option,) = re.findall(r"^\.option scale=(\S+)$", spice, re.MULTILINE)
        unit = _sizes(f"scale={option}")["scale"]
        cell = diode_class.cell.lower()
        written = self._written_diode_sizes(block, cell)
        (sizes,) = [_sizes(line) for line in spice.lower().splitlines() if cell in line]
        for name, power in (
            (diode_class.spice.area, 2),
            (diode_class.spice.perimeter, 1),
        ):
            key = name.lower()
            self.assertAlmostEqual(
                sizes[key] * unit**power / written[key], 1, delta=1e-6
            )

    def _check_diode(self, name: str, block: Block, turned: bool) -> Path:
        """Checks that `block`'s diode D passes DRC and LVS, as `_check`
        checks: upright, a script's diode row (`diodes`), pinned and
        finished. Turned a quarter, which no diode row states, it is the
        PDK's device library's drawing (`passives.diode`) turned, its
        terminals the ports' pins, a cell of its shapes alone, as the decks
        and LVS read it. Returns the GDS."""
        if not turned:
            return self._check(name, block, ['diodes("d", "D")'])
        (device,) = block.module.netlist.devices
        cell = diagrams.devices(
            block.module.name,
            drawings.diode(Tech(self.pdk), "D", device.pdk_diode),
            Transform(rotation=90 if turned else 0),
            pins={("D", "a"): "a", ("D", "c"): "c"},
        )
        return self._verify(name, block, diagrams.connected(cell, block, self.pdk))

    def test_diodes(self) -> None:
        """Diodes of each class pass DRC and LVS, which extracts each as its
        class's cell at its width and length: the least, an oblong one and
        one turned by a quarter. Magic extracts each at the area and
        perimeter that the schematic's netlist writes: without ext2spice's
        scale, as LVS's hierarchical netlist and the flat one with
        parasitics, and with it, flat and hierarchical, in the units of
        its `.option scale`. The flat netlist without the scale had a
        perimeter without a factor at 1e-12 of its length in microns until
        tools/magic/ext2spice_diode_perimeter.patch."""
        for c in self.pdk.descriptor.diode_classes:
            least_w, least_l = c.min_width_nm / 1000, c.min_length_nm / 1000
            variants = [
                ("least", least_w, least_l, False),
                ("oblong", 3, 1.5, False),
                ("turned", 2, 1, True),
            ]
            for name, w, l, turned in variants:
                with self.subTest(diode_class=c.name, variant=name):
                    block = self._diode(c.name, w, l)
                    path = self._check_diode(f"{c.name}_{name}", block, turned)
                    lvs = path.parent / "lvs" / "extracted.spice"
                    rc = extraction_check.extract_parasitics(
                        self.magic, self.pdk, path, path.parent / "rc", block.package
                    )
                    for netlist in (lvs, rc):
                        self._assert_diode_sizes(
                            block, c.cell.lower(), netlist.read_text(), 1
                        )
                    for spice in self._extract_scaled(path, path.parent / "scaled"):
                        self._assert_scaled_diode_sizes(block, c, spice)

    def test_diodes_in_children(self) -> None:
        """Two blocks of a diode each, which a parent places and joins
        (ledare/tests/passives_fixture's two_diodes, a stick diagram, whose
        own DRC and LVS find the children's diodes): the extraction with
        parasitics that its build wrote names their nets as the schematic
        does, and gives each diode the schematic's area and perimeter."""
        block = two_diodes(passives.parameters(self.pdk.name), self.pdk)
        spice = passives.extracted(self.pdk.name).read_text()
        self.assertIsNone(extracted_marks.naming_error(spice))
        cell = self.pdk.diode_class("ndiode").descriptor.cell.lower()
        self._assert_diode_sizes(block, cell, spice, 2)

    def test_nets_between_resistors_get_networks(self) -> None:
        """Extraction gives the nets between resistors resistor networks,
        as it does nets on ports: otherwise only the ends of resistors on
        ports would have the resistance of their contacts."""
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist = Netlist()
        chain = ["a", "n1", "n2", "b"]
        for k, (a, b) in enumerate(zip(chain, chain[1:])):
            netlist.add(f"R{k}", resistor, a=a, b=b, body="vss")
        block = netlist.build("chain", [inout("a"), inout("b"), ground("vss")])

        def draw(layout: Layout, native: NativeRows) -> None:
            r = native.row("r")
            for left, right in (("R0", "R1"), ("R1", "R2")):
                b = _terminal(r.terminal(left, "b"))
                joint = b.rect.union(_terminal(r.terminal(right, "a")).rect)
                layout.cell.add("m1", joint, b.net, cell_pb2.Shape.GENERATED)

        row = 'resistors("r", "R0 R1 R2", turned = ["R1"])'
        gds_path = self._check("chain", block, [row], draw=draw)
        netlist_path = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds_path, self.outputs / "chain" / "pex"
        )
        ends = [
            node
            for line in netlist_path.read_text().splitlines()
            if line.startswith("X")
            for node in line.split()[1:3]
        ]
        # Each end is a node of its own: on a net without a network, the two
        # resistors on it would share the net's node.
        self.assertEqual(len(set(ends)), 6, ends)
        self.assertEqual(
            sorted(names.net(node, chain) for node in ends),
            ["a", "b", "n1", "n1", "n2", "n2"],
        )

    def _extract_resistor(
        self,
        pdk: pdk_lib.Pdk,
        name: str,
        turned: bool,
        resistor_class: str = "poly_high",
    ) -> str:
        """Extracts a 5 um resistor of `resistor_class` from a0 to b0,
        pinned on its pads, with `pdk`, upright or `turned` by a quarter
        (its heads then beside the body rather than above and below it).
        Returns the netlist."""
        name = f"{name}_{resistor_class}" + ("_turned" if turned else "")
        turn = ', turned = {"R0": 90}' if turned else ""
        block = self._resistors(5, resistor_class=resistor_class)
        gds_path = self._check(name, block, [f'resistors("r", "R0"{turn})'])
        return extraction_check.extract_parasitics(
            self.magic, pdk, gds_path, self.outputs / name / "pex"
        ).read_text()

    def _end_networks(self, spice: str) -> dict[str, float]:
        """The total of each end's resistor network in `spice`, from
        `_extract_resistor`: at least its resistance between the pin and the
        resistor."""
        nets = {"a0", "b0", "vss"}
        networks: dict[str, float] = {}
        for words in map(str.split, spice.splitlines()):
            if words and words[0].startswith("R"):
                net = names.net(words[1], nets)
                networks[net] = networks.get(net, 0.0) + float(words[3])
        for end in ("a0", "b0"):
            self.assertIn(end, networks, spice)
        return {end: networks[end] for end in ("a0", "b0")}

    def _end_capacitances(self, spice: str) -> list[float]:
        """The capacitances to vss of the resistor's two terminal nodes in
        `spice`, from `_extract_resistor`, in fF."""
        words = [line.split() for line in spice.splitlines()]
        (device,) = [w for w in words if w and w[0].startswith("X")]
        to_vss = {
            w[1]: float(w[3].rstrip("f"))
            for w in words
            if w[:1] and w[0][0] == "C" and w[2] == "vss"
        }
        return [to_vss[node] for node in device[1:3]]

    def _without_heads_in_models(self) -> pdk_lib.Pdk:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        for c in descriptor.resistor_classes:
            c.heads_in_model = False
        return pdk_lib.Pdk(descriptor)

    def _head_ohms(self, resistor_class: str = "poly_high") -> float:
        """A head's share of the model's end resistance, which is both
        ends'."""
        descriptor = self.pdk.resistor_class(resistor_class).descriptor
        return value_in(descriptor.end_resistance, "ohm") / 2

    def _head_bound(self, resistor_class: str = "poly_high") -> float:
        """What separates an end whose head is left to its model from one
        whose head is kept: `_HEAD_BOUNDS` of a head's model resistance."""
        return _HEAD_BOUNDS[self.pdk.name] * self._head_ohms(resistor_class)

    def test_extraction_leaves_heads_to_the_model(self) -> None:
        """Extraction gives a resistor's heads, their contacts and the poly
        between them and the body, no resistance, as the model has it in its
        end resistance: each end's network has only the wiring above the
        contacts, 9.7 ohms on SKY130, and on GF180MCU 0.16 for poly_high
        and 0.12 for poly_p. Magic counts SKY130's contact slot as three
        contacts, 50.7 ohms (and gives a turned head's poly 39.5 more), and
        GF180MCU's contacts and head poly have 4.0 and 3.1 for poly_high,
        and 11.1 together for poly_p's single contact at its least
        width."""
        for c in self.pdk.descriptor.resistor_classes:
            for turned in (False, True):
                spice = self._extract_resistor(self.pdk, "heads", turned, c.name)
                for end, ohms in self._end_networks(spice).items():
                    with self.subTest(resistor_class=c.name, turned=turned, end=end):
                        self.assertLess(ohms, self._head_bound(c.name))

    def test_extraction_keeps_heads_of_other_resistors(self) -> None:
        """Only resistors whose models have their heads (`heads_in_model`)
        have their heads left out: other resistors' terminals may be wiring
        (a metal resistor's are metal), which keeps its resistance."""
        for c in self.pdk.descriptor.resistor_classes:
            for turned in (False, True):
                spice = self._extract_resistor(
                    self._without_heads_in_models(), "other_heads", turned, c.name
                )
                for end, ohms in self._end_networks(spice).items():
                    with self.subTest(resistor_class=c.name, turned=turned, end=end):
                        self.assertGreater(ohms, self._head_bound(c.name))

    def test_extraction_leaves_heads_of_named_devices_only(self) -> None:
        """Heads are left out for the resistor devices named as having them
        in their models, as Magic extracted them, not for every device of
        the body's layer: here the name of another device on SKY130's
        xhrpoly, which a 0.35 um resistor is not, a class of its own, the
        one that has its heads in its model; the 0.35 um resistor's class,
        which the extraction's grammar takes its cell from
        (ledare/circuit/external_spice.py), has none."""
        other = _OTHER_DEVICES_OF_THE_BODY.get(self.pdk.name)
        if other is None:
            self.skipTest(f"{self.pdk.name}'s resistor body has one device")
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        for index in range(len(descriptor.resistor_classes)):
            c = descriptor.resistor_classes[index]
            added = descriptor.resistor_classes.add()
            added.CopyFrom(c)
            added.name, added.cell = f"{c.name}_other", other
            c.heads_in_model = False
        spice = self._extract_resistor(pdk_lib.Pdk(descriptor), "other_device", False)
        for end, ohms in self._end_networks(spice).items():
            self.assertGreater(ohms, self._head_bound(), end)

    def test_resistor_ends_get_their_heads_capacitance(self) -> None:
        """A head left to the model is one node with the resistor's end, so
        the end has the head's capacitance to the substrate: at least what
        it has when the head keeps its resistance and shares it with the
        nodes of its contacts (on SKY130, 0.31 fF against 0.24; on
        GF180MCU, 0.24 against 0.14)."""
        for c in self.pdk.descriptor.resistor_classes:
            heads = self._extract_resistor(self.pdk, "heads_c", False, c.name)
            without = self._extract_resistor(
                self._without_heads_in_models(), "other_heads_c", False, c.name
            )
            for end, (with_heads, other) in enumerate(
                zip(self._end_capacitances(heads), self._end_capacitances(without))
            ):
                with self.subTest(resistor_class=c.name, end=end):
                    self.assertGreaterEqual(with_heads, other)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
