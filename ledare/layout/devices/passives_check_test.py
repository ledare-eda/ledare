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

from ledare import units, units_pb2
from ledare.layout import child_cells, eda, extracted_marks, extraction, gds, names
from ledare.layout.cell import Pin
from ledare.layout.layout import Cell, Devices, Layout, Rect, layout
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block, Netlist, generator, ground, inout
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check
from ledare.sim import netlister

PDK = ""
MAGIC = ""
NETGEN = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


@generator(parameters=units_pb2.Length, ports=[inout("a"), inout("b"), ground("vss")])
def rc(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A resistor 40 um long from a to b, and a MIM capacitor `p` wide and
    long from b to vss."""
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(40))
    netlist.add("R", resistor, a="a", b="b", body="vss")
    netlist.add("C", pdk.capacitor_class("mim").capacitor(w=p, l=p), a="b", b="vss")


@layout(schematic=rc)
def rc_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The resistor, the columns of a and b, the capacitor and the column of
    vss, left to right, leaving m3 and m4 open to its parent's connect."""
    layout.leave_open("m3", "m4", why="its parent joins its pins from m4, over it")
    r = layout.resistors("R")
    pitch = layout.column_pitch()
    x_a = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    x_b = x_a + pitch
    c = layout.capacitor("C")
    c.place(left=x_b + pitch // 2 + c.clearance, bottom=r.bbox.y0)
    x_vss = layout.tech.snap_up(c.bbox.x1 + c.clearance + pitch // 2)
    layout.route("a", r.terminal("R", "a"), x_a)
    layout.route("b", r.terminal("R", "b"), x_b)
    layout.route("b", c.terminal("C", "a"), x_b)
    bottom = c.terminal("C", "b")
    if layout.pdk.name == "gf180mcuD":
        # Reach GF's MIM bottom plate through Via4. Via3 on its Metal4
        # conductor outside FuseTop is forbidden by MIMTM.10.
        x_bottom = layout.tech.snap_down(bottom.rect.cx)
        y_bottom = layout.tech.snap_down(bottom.rect.cy)
        layout.via("vss", x_bottom, y_bottom, "m4", "m5")
        layout.wire("vss", "m5", (x_bottom, y_bottom), (x_vss, y_bottom))
        layout.via("vss", x_vss, y_bottom, "m3", "m5")
    else:
        layout.route("vss", bottom, x_vss)
    layout.route("vss", r.terminal("R", "body"), x_vss)
    for net, x in (("a", x_a), ("b", x_b), ("vss", x_vss)):
        layout.column(net, x)


@generator(parameters=units_pb2.Length, ports=[inout("a"), inout("y"), ground("vss")])
def two_rc(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two `rc` in a chain."""
    netlist.add("X1", rc(p, pdk), a="a", b="n", vss="vss")
    netlist.add("X2", rc(p, pdk), a="n", b="y", vss="vss")


@layout(schematic=two_rc)
def two_rc_layout(p: units_pb2.Length, layout: Layout) -> None:
    first = layout.instance("X1")
    second = layout.instance("X2")
    layout.side_by_side(first, second)
    for net in ("vss", "n", "a", "y"):
        if net == "vss" and layout.pdk.name == "gf180mcuD":
            _bridge_vss_above(layout, [first.pin(net), second.pin(net)])
        else:
            layout.connect(net)


def _bridge_vss_above(
    layout: Layout, pins: Sequence[Pin], column_x: int | None = None
) -> None:
    """Join GF MIM ground on Metal5 without merging Via3 into its plate."""
    tech = layout.tech
    y = tech.snap_up(max(pin.rect.y1 for pin in pins) + 5000)
    xs: list[int] = []
    for pin in pins:
        x = tech.snap_down(pin.rect.cx)
        xs.append(x)
        layout.wire("vss", "m3", (x, tech.snap_down(pin.rect.cy)), (x, y))
        layout.via("vss", x, y, "m3", "m5")
    if column_x is not None:
        xs.append(column_x)
        layout.via("vss", column_x, y, "m3", "m5")
    layout.wire("vss", "m5", (min(xs), y), (max(xs), y))
    half = tech.width("m5") // 2
    layout.pin("vss", "m5", Rect(min(xs) - half, y - half, max(xs) + half, y + half))


@generator(
    parameters=units_pb2.Length,
    ports=[inout("a"), inout("b"), inout("c"), inout("d"), ground("vss")],
)
def rc_and_r(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An `rc` from a to b, and a resistor of its own from c to d."""
    netlist.add("X1", rc(p, pdk), a="a", b="b", vss="vss")
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist.add("R", resistor, a="c", b="d", body="vss")


@layout(schematic=rc_and_r)
def rc_and_r_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The `rc`, and the resistor in this cell beside it at its clearance,
    with the columns of vss, c and d to its right."""
    x1 = layout.instance("X1")
    r = layout.resistors("R")
    r.place(left=layout.tech.snap_up(x1.bbox.x1 + r.clearance), bottom=x1.bbox.y0)
    pitch = layout.column_pitch()
    x_vss = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    for net, terminal, x in (
        ("vss", "body", x_vss),
        ("c", "a", x_vss + pitch),
        ("d", "b", x_vss + 2 * pitch),
    ):
        layout.route(net, r.terminal("R", terminal), x)
        layout.column(net, x)
    # vss is a port, so its wire spans the cell, over this cell's column.
    if layout.pdk.name == "gf180mcuD":
        _bridge_vss_above(layout, [x1.pin("vss")], x_vss)
    else:
        y = layout.connect("vss").y
        layout.via("vss", x_vss, y, "m3", "m4", landed=("m3", "m4"))
    for net in ("a", "b"):
        layout.connect(net)


@generator(parameters=units_pb2.Length, ports=[inout("g"), ground("vss")])
def diode(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An N+ diode `p` square from vss, the substrate, to g."""
    netlist.add("D", pdk.diode_class("ndiode").diode(w=p, l=p), a="vss", c="g")


@layout(schematic=diode)
def diode_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The diode, its terminals' columns to its right, leaving m3 and m4
    open to its parent's connect."""
    layout.leave_open("m3", "m4", why="its parent joins its pins from m4, over it")
    d = layout.diode("D")
    pitch = layout.column_pitch()
    x = layout.tech.snap_up(d.bbox.x1 + d.clearance + pitch // 2)
    for net, terminal in (("vss", "a"), ("g", "c")):
        layout.route(net, d.terminal("D", terminal), x)
        layout.column(net, x)
        x += pitch


@generator(parameters=units_pb2.Length, ports=[inout("g"), ground("vss")])
def two_diodes(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two `diode`s on g, each a block of its own."""
    for name in ("X1", "X2"):
        netlist.add(name, diode(p, pdk), g="g", vss="vss")


@layout(schematic=two_diodes)
def two_diodes_layout(p: units_pb2.Length, layout: Layout) -> None:
    first = layout.instance("X1")
    second = layout.instance("X2")
    layout.side_by_side(first, second)
    for net in ("vss", "g"):
        layout.connect(net)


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


class PassivesCheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(PDK)
        self.magic = _runfile(MAGIC)
        self.netgen = _runfile(NETGEN)
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())

    def _check(
        self, name: str, block: Block, draw: Callable[[Layout], list[Devices]]
    ) -> Path:
        """Lays out `block` with `draw`, pins a terminal of each port, and
        checks that the layout passes DRC and LVS. Returns the GDS."""
        layout = Layout(block, self.pdk)
        ports = {port.name for port in block.module.ports}
        for devices in draw(layout):
            for terminal in devices.drawing.terminals:
                shape = devices.terminal(terminal.device, terminal.name)
                pinned = {pin.net for pin in layout.cell.pins}
                if shape.net in ports - pinned:
                    layout.pin(shape.net, shape.layer, shape.rect)
        return self._verify(name, block, layout.finish())

    def _verify(self, name: str, block: Block, cell: Cell) -> Path:
        """Checks that `cell`, the layout of `block`, passes DRC and LVS.
        Returns the GDS."""
        directory = self.outputs / name
        directory.mkdir(parents=True)
        path = directory / f"{name}.gds"
        gds.write(cell, Tech(self.pdk), path)
        spice = directory / f"{name}.spice"
        spice.write_text(netlister.subcircuits(block.package, self.pdk.descriptor))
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
            netlist.net("vss")
            ports.append(ground("vss"))
        return netlist.build("capacitor", ports)

    def test_resistors(self) -> None:
        """Resistors of each class: two of the least size in parallel, a
        row of three with the middle one flipped, a long one turned by a
        quarter, and one twice the least width, unless its class's width
        is fixed."""
        for c in self.pdk.descriptor.resistor_classes:
            shortest = c.min_length_nm / 1000
            variants: list[tuple[str, Block, Callable[[Layout], list[Devices]]]] = [
                (
                    "shortest_two_parallel",
                    self._resistors(shortest, multiplier=2, resistor_class=c.name),
                    lambda layout: [layout.resistors("R0")],
                ),
                (
                    "row_of_three",
                    self._resistors(5, count=3, resistor_class=c.name),
                    lambda layout: [layout.resistors("R0", "R1", "R2", flipped=["R1"])],
                ),
                (
                    "long_turned",
                    self._resistors(20, resistor_class=c.name),
                    lambda layout: [layout.resistors("R0").orient(90)],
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
                        lambda layout: [layout.resistors("R0")],
                    )
                )
            for name, block, draw in variants:
                with self.subTest(resistor_class=c.name, variant=name):
                    self._check(f"{c.name}_{name}", block, draw)

    def test_capacitors(self) -> None:
        d = self.pdk.capacitor_class("mim").descriptor
        smallest = max(d.min_width_nm, d.min_length_nm) / 1000
        variants: list[tuple[str, Block, Callable[[Layout], list[Devices]]]] = [
            (
                "smallest_two_parallel",
                self._capacitor(smallest, smallest, multiplier=2),
                lambda layout: [layout.capacitor("C")],
            ),
            (
                "oblong_contacts_left",
                self._capacitor(2 * smallest, 1.5 * smallest),
                lambda layout: [layout.capacitor("C", "left").orient(180)],
            ),
            (
                "large",
                self._capacitor(30, 25),
                lambda layout: [layout.capacitor("C")],
            ),
            # GF's 40 um specimen exercises DCF.1a dummy diffusion.
            # SKY130's 30 um plate meets the Magic generator's W/L
            # maximum and the package's derived capm.12 area bound.
            (
                "larger",
                self._capacitor(40, 40)
                if self.pdk.name == "gf180mcuD"
                else self._capacitor(30, 30),
                lambda layout: [layout.capacitor("C")],
            ),
        ]
        for name, block, draw in variants:
            with self.subTest(name):
                self._check(f"capacitor_{name}", block, draw)

    def test_capacitor_units(self) -> None:
        """Two units of a capacitor on bottom plates of their own, at their
        clearance, joined as an array joins them: the top plates by a wire
        over them, the bottom plates by wires on their metal down to vias up
        to a wire. A substrate tap ties the substrate to vss. The array is
        stated one fill-sensitive area, whose exclusion merges the units'
        over the gap between them, as GF180MCU's DE.4 asks of NDMY shapes
        nearer each other than 20 um."""
        d = self.pdk.capacitor_class("mim").descriptor
        smallest = max(d.min_width_nm, d.min_length_nm) / 1000
        block = self._capacitor(smallest, smallest, multiplier=2, substrate=True)

        def draw(layout: Layout) -> list[Devices]:
            units = [layout.capacitor_unit("C") for _ in range(2)]
            plate = units[0].terminal("C", "b")
            units[1].place(left=plate.rect.x1 + units[0].clearance)
            layout.exclude_fill("C", why="an array, whose units' exclusions merge")
            a = [unit.terminal("C", "a") for unit in units]
            layout.add(a[0].layer, a[0].rect.union(a[1].rect), "top")
            # The wires are as wide as the vias' pads: a pad wider than its
            # wire would be a notch in the bottom plate, which MIMTM.1 and
            # capm.11 measure as metal near the plate.
            tech = layout.tech
            cut = tech.cut_between(plate.layer, a[0].layer)
            width = max(
                cut.size_nm + 2 * tech.enclosure(plate.layer, cut.name).sides,
                tech.width(plate.layer),
            )
            y = plate.rect.y0 - 2 * units[0].clearance
            xs = []
            for unit in units:
                b = unit.terminal("C", "b")
                x = tech.snap_down(b.rect.cx)
                layout.wire("bottom", b.layer, (x, b.rect.y0), (x, y), width=width)
                layout.via(
                    "bottom",
                    x,
                    y,
                    b.layer,
                    a[0].layer,
                    horizontal={b.layer: False, a[0].layer: True},
                    landed=(b.layer, a[0].layer),
                )
                xs.append(x)
            layout.wire("bottom", a[0].layer, (xs[0], y), (xs[1], y))
            # The pin on the wire: a label at the bottom plate's centre would
            # be under the top plate, where Magic doesn't see the plate.
            half = tech.width(a[0].layer) // 2
            layout.pin("bottom", a[0].layer, Rect(xs[0], y - half, xs[1], y + half))
            tap = layout.substrate_tap("vss", 0, 2000, y - 5000)
            layout.pin("vss", tap.layer, tap.rect)
            return units

        self._check("capacitor_units", block, draw)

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
            for line in netlister.subcircuits(block.package, self.pdk.descriptor)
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
        script = eda.load_top_cell(gds) + "extract all\next2spice format ngspice\n"
        script += "ext2spice scale on\n"
        for hierarchy, netlist in zip(("off", "on"), netlists):
            script += f"ext2spice hierarchy {hierarchy}\n"
            script += f"ext2spice -o {eda.tcl_string(str(netlist))}\n"
        eda.loaded_cell(eda.run_magic(self.magic, self.pdk, script, workdir), gds)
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

                    def draw(layout: Layout, turned: bool = turned) -> list[Devices]:
                        d = layout.diode("D")
                        return [d.orient(90) if turned else d]

                    path = self._check(f"{c.name}_{name}", block, draw)
                    lvs = path.parent / "lvs" / "extracted.spice"
                    rc = extraction.extract_parasitics(
                        self.magic, self.pdk, path, path.parent / "rc", block.package
                    )
                    for netlist in (lvs, rc):
                        self._assert_diode_sizes(
                            block, c.cell.lower(), netlist.read_text(), 1
                        )
                    for spice in self._extract_scaled(path, path.parent / "scaled"):
                        self._assert_scaled_diode_sizes(block, c, spice)

    def test_diodes_in_children(self) -> None:
        """Two blocks of a diode each, which a parent places and connects,
        pass DRC and LVS, which finds the children's diodes, and the
        extraction with parasitics names their nets as the schematic
        does."""
        size = units.um(1)
        block = two_diodes(size, self.pdk)
        drawn = child_cells.draw(two_diodes_layout, size, self.pdk, [diode_layout])
        path = self._verify("two_diodes", block, drawn.cell)
        netlist = extraction.extract_parasitics(
            self.magic, self.pdk, path, self.outputs / "two_diodes_rc", block.package
        )
        spice = netlist.read_text()
        self.assertIsNone(extracted_marks.naming_error(spice))
        cell = self.pdk.diode_class("ndiode").descriptor.cell.lower()
        self._assert_diode_sizes(block, cell, spice, 2)

    def test_wires_across_a_capacitor(self) -> None:
        """A parent's wires across blocks with capacitors keep the space
        that the capacitors' bottom plates and wide metal need, from shapes
        of every net (GF180MCU's MIMTM.1 and M4.2b, SKY130's met4.5b)."""
        size = units.um(20)
        drawn = child_cells.draw(two_rc_layout, size, self.pdk, [rc_layout])
        self._verify("wires_across", two_rc(size, self.pdk), drawn.cell)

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

        def draw(layout: Layout) -> list[Devices]:
            r = layout.resistors("R0", "R1", "R2", flipped=["R1"])
            for left, right in (("R0", "R1"), ("R1", "R2")):
                joint = r.terminal(left, "b").rect.union(r.terminal(right, "a").rect)
                layout.add("m1", joint, r.terminal(left, "b").net)
            return [r]

        gds_path = self._check("chain", block, draw)
        netlist_path = extraction.extract_parasitics(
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

        def draw(layout: Layout) -> list[Devices]:
            r = layout.resistors("R0")
            return [r.orient(90) if turned else r]

        block = self._resistors(5, resistor_class=resistor_class)
        gds_path = self._check(name, block, draw)
        return extraction.extract_parasitics(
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

    def test_mask_hints_beside_a_block(self) -> None:
        """A parent resistor beside a child keeps its drawn mask purposes
        through Magic's GDS import for extraction and LVS. The same
        composed layout must pass the package's DRC decks."""
        size = units.um(20)
        self._verify(
            "mask_hints_beside_a_block",
            rc_and_r(size, self.pdk),
            child_cells.draw(rc_and_r_layout, size, self.pdk, [rc_layout]).cell,
        )


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
