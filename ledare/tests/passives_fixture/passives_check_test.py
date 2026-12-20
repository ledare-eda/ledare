# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that resistors of each class, capacitors, capacitor units, and diodes
drawn from a PDK's layout rules through `script_layout` + `draw_for_tests`
pass its DRC deck and LVS, over a few sizes, and that extraction leaves each
resistor class's heads to its model and extracts each diode class's area and
perimeter.

Usage: passives_check_test.py --pdk=<pdk> --magic=<rlocation>
    --netgen=<rlocation> --host=<rlocation> --draw=<rlocation>
    --descriptors=<rlocation> --scripts <rlocation> ...
"""

from __future__ import annotations

import argparse
import dataclasses
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare import units
from ledare.circuit import cards as cards_lib
from ledare.circuit import extraction_pb2, extraction_testing
from ledare.layout import (
    child_cells,
    extracted_marks,
    extraction_check,
    gds,
    magic_testing,
    names,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.geometry import Rect, Transform
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Generator
from ledare.signoff import passive_units
from ledare.tests.passives_fixture import testing as passives
from ledare.tests.passives_fixture.passives_fixture_pb2 import PlatedParameters
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits

two_diodes = block_lib.load("//ledare/tests/passives_fixture:two_diodes").generator

_BLOCK = "//ledare/tests/passives_fixture:passives_check"


class _Files:
    """The test's files and tools, from its arguments."""

    pdk: str
    magic: Path
    netgen: Path
    host: Path
    draw: Path
    descriptors: Path
    scripts: dict[str, Path] = {}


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


def _recorded(cell: Cell) -> list[tuple[str, Rect]]:
    """Each strip and plate that `cell` and the cells placed in it record
    (`Cell.passives`), with its device by its path, where it stands in
    `cell`, sorted."""
    found: list[tuple[str, Rect]] = []

    def walk(inside: Cell, path: str, transform: Transform) -> None:
        for unit in inside.passives:
            device = f"{path}/{unit.device}" if path else unit.device
            found.append((device, transform.rect(unit.rect)))
        for instance in inside.instances:
            at = f"{path}/{instance.name}" if path else instance.name
            walk(instance.cell, at, instance.transform.then(transform))

    walk(cell, "", Transform())
    return sorted(found, key=lambda u: (u[0], u[1].x0, u[1].y0, u[1].x1, u[1].y1))


def _sizes(line: str) -> dict[str, float]:
    """The numbers of a netlist's line's parameters, by name, as the grammar
    reads them (`cards.number`), each with its SI prefix ("4p",
    "9u", "5m") or none."""
    return {
        name: cards_lib.number(value)
        for name, value in re.findall(r"(\w+)=(\S+)", line)
    }


class PassivesCheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load(_Files.pdk)
        self.magic = _Files.magic
        self.netgen = _Files.netgen
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())

    def _draw_and_verify(
        self,
        name: str,
        gen: Generator[NoParameters],
        script_name: str,
        *,
        subcell_depth: int = 1,
    ) -> tuple[Block, Cell, Path]:
        """Draws `gen` with `script_name` through `script_layout` +
        `draw_for_tests`, checks DRC and LVS on the drawn cell, and returns
        `(block, cell, gds_path)`."""
        layout = script_drawer.ScriptLayout(
            gen,
            diagram.Diagram(
                _Files.scripts[script_name],
                _Files.descriptors,
                (self.pdk.name,),
                _BLOCK,
                script=True,
            ),
            _Files.host,
            subcell_depth=subcell_depth,
            draw_program=_Files.draw,
        )
        drawn = layout.draw(NoParameters(), self.pdk)
        return (
            drawn.schematic,
            drawn.cell,
            self._verify(name, drawn.schematic, drawn.cell),
        )

    def _verify(self, name: str, block: Block, cell: Cell) -> Path:
        """Checks that `cell`, the layout of `block`, records each strip
        and plate that it draws with the device that the sign-off's
        recognition finds of it (`passive_units`), each once, both by the
        record and by its nets alone, of a copy of its library that records
        no unit, so that the record is held to the drawing, not to itself;
        and passes DRC and LVS. Returns the GDS."""
        layout = self.pdk.descriptor.layout
        bare = cell.library(self.pdk.name)
        for each in bare.cells:
            if each.WhichOneof("body") == "geometry":
                del each.geometry.passives[:]
        for read in (cell, from_library(bare)):
            found = passive_units.units(read, block.package, layout)
            self.assertEqual(
                _recorded(cell),
                sorted(
                    ((u.name, u.body) for u in found if not u.dummy),
                    key=lambda u: (u[0], u[1].x0, u[1].y0, u[1].x1, u[1].y1),
                ),
                name,
            )
        directory = self.outputs / name
        directory.mkdir(parents=True)
        path = directory / f"{name}.gds"
        gds.write(cell, Tech(self.pdk), path)
        spice = directory / f"{name}.spice"
        spice.write_text(subcircuits(block.package, self.pdk))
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
    ) -> Generator[NoParameters]:
        port_decls = ['ground("vss")'] + [
            f'inout("a{k}"), inout("b{k}")' for k in range(count)
        ]
        l_nm = units.length_nm(units.um(length_um))
        w_arg = f", w = {units.length_nm(units.um(width_um))}" if width_um else ""
        resistor_lines = "\n".join(
            f'resistor("R{k}", {resistor_class!r}, a = "a{k}", b = "b{k}", '
            f'body = "vss", l = {l_nm}{w_arg}, multiplier = {multiplier})'
            for k in range(count)
        )
        return schematic_script(
            "resistors",
            f"ports([{', '.join(port_decls)}])\n{resistor_lines}\n",
            module=__name__,
        )

    def _capacitor(
        self,
        width_um: float,
        length_um: float,
        multiplier: int = 1,
        substrate: bool = False,
    ) -> Generator[NoParameters]:
        """A capacitor, and with `substrate` a port vss for the substrate,
        which no device in the schematic has."""
        port_decls = ['inout("top")', 'inout("bottom")']
        if substrate:
            port_decls.append('ground("vss", no_connect = True)')
        w_nm = units.length_nm(units.um(width_um))
        l_nm = units.length_nm(units.um(length_um))
        return schematic_script(
            "capacitor",
            f"ports([{', '.join(port_decls)}])\n"
            f'capacitor("C", "mim", a = "top", b = "bottom", '
            f"w = {w_nm}, l = {l_nm}, multiplier = {multiplier})\n",
            module=__name__,
        )

    def test_resistors(self) -> None:
        """Resistors of each class: two of the least size in parallel, a
        row of three with the middle one flipped, a long one turned by a
        quarter, and one twice the least width, unless its class's width
        is fixed."""
        for c in self.pdk.descriptor.resistor_classes:
            shortest = c.min_length_nm / 1000
            variants: list[tuple[str, Generator[NoParameters], str]] = [
                (
                    "shortest_two_parallel",
                    self._resistors(shortest, multiplier=2, resistor_class=c.name),
                    "check_resistor.stk.star",
                ),
                (
                    "row_of_three",
                    self._resistors(5, count=3, resistor_class=c.name),
                    "check_resistor_row.stk.star",
                ),
                (
                    "long_turned",
                    self._resistors(20, resistor_class=c.name),
                    "check_resistor_turned.stk.star",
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
                        "check_resistor.stk.star",
                    )
                )
            for name, gen, script in variants:
                with self.subTest(resistor_class=c.name, variant=name):
                    self._draw_and_verify(f"{c.name}_{name}", gen, script)

    def test_capacitors(self) -> None:
        d = self.pdk.capacitor_class("mim").descriptor
        smallest = max(d.min_width_nm, d.min_length_nm) / 1000
        variants: list[tuple[str, Generator[NoParameters], str]] = [
            (
                "smallest_two_parallel",
                self._capacitor(smallest, smallest, multiplier=2),
                "check_capacitor_right.stk.star",
            ),
            (
                "oblong_contacts_left",
                self._capacitor(2 * smallest, 1.5 * smallest),
                "check_capacitor_left_turned.stk.star",
            ),
            (
                "large",
                self._capacitor(30, 25),
                "check_capacitor_right.stk.star",
            ),
            # GF's 40 um specimen exercises DCF.1a dummy diffusion.
            # SKY130's 30 um plate meets the Magic generator's W/L
            # maximum and the package's derived capm.12 area bound.
            (
                "larger",
                self._capacitor(40, 40)
                if self.pdk.name == "gf180mcuD"
                else self._capacitor(30, 30),
                "check_capacitor_right.stk.star",
            ),
        ]
        for name, gen, script in variants:
            with self.subTest(name):
                self._draw_and_verify(f"capacitor_{name}", gen, script)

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
        gen = self._capacitor(smallest, smallest, multiplier=2, substrate=True)
        self._draw_and_verify("capacitor_units", gen, "check_capacitor_units.stk.star")

    def _diode(
        self, diode_class: str, width_um: float, length_um: float
    ) -> Generator[NoParameters]:
        """A diode of `diode_class` from a to c, each a port."""
        w_nm = units.length_nm(units.um(width_um))
        l_nm = units.length_nm(units.um(length_um))
        return schematic_script(
            "diode",
            'ports([inout("a"), inout("c")])\n'
            f'diode("D", {diode_class!r}, a = "a", c = "c", w = {w_nm}, l = {l_nm})\n',
            module=__name__,
        )

    def _written_diode_sizes(self, block: Block, cell: str) -> dict[str, float]:
        """The parameters of the diode of `cell` that the schematic's
        netlist of `block` writes, in its units."""
        (written,) = [
            _sizes(line)
            for line in subcircuits(block.package, self.pdk).lower().splitlines()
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

    def _assert_diode_orientation(
        self, cell: Cell, w_um: float, l_um: float, *, turned: bool
    ) -> None:
        """Checks the diode cell's orientation: upright has its diffusion at
        `w_um` wide by `l_um` tall with the tap rail pin vertically separated
        from the diffusion, while turned 90 degrees swaps the diffusion's width
        and height and places the tap rail pin horizontally beside the
        diffusion."""
        diff = Rect.bounding([s.rect for s in cell.shapes if s.layer == "diff"])
        w_nm, l_nm = round(w_um * 1000), round(l_um * 1000)
        expected = (l_nm, w_nm) if turned else (w_nm, l_nm)
        self.assertEqual((diff.width, diff.height), expected, diff)
        (rail_pin,) = [p.rect for p in cell.pins if not p.rect.overlaps(diff)]
        if turned:
            self.assertTrue(
                rail_pin.x1 <= diff.x0 or rail_pin.x0 >= diff.x1,
                f"expected tap rail beside diffusion horizontally: rail={rail_pin}, diff={diff}",
            )
            self.assertLess(rail_pin.y0, diff.y1)
            self.assertLess(diff.y0, rail_pin.y1)
        else:
            self.assertTrue(
                rail_pin.y1 <= diff.y0 or rail_pin.y0 >= diff.y1,
                f"expected tap rail separated vertically from diffusion: rail={rail_pin}, diff={diff}",
            )
            self.assertLess(rail_pin.x0, diff.x1)
            self.assertLess(diff.x0, rail_pin.x1)

    def test_diodes(self) -> None:
        """Diodes of each class pass DRC and LVS, which extracts each as its
        class's cell at its width and length: the least, an oblong one and
        one turned by a quarter (as a turned one-diode subcell). Magic
        extracts each at the area and perimeter that the schematic's netlist
        writes: without ext2spice's scale, as LVS's hierarchical netlist and
        the flat one with parasitics, and with it, flat and hierarchical, in
        the units of its `.option scale`. The flat netlist without the scale
        had a perimeter without a factor at 1e-12 of its length in microns
        until third_party/magic/ext2spice_diode_perimeter.patch."""
        for c in self.pdk.descriptor.diode_classes:
            least_w, least_l = c.min_width_nm / 1000, c.min_length_nm / 1000
            variants = [
                ("least", least_w, least_l, "check_diode.stk.star", False),
                ("oblong", 3, 1.5, "check_diode.stk.star", False),
                ("turned", 2, 1, "check_diode_turned.stk.star", True),
            ]
            for name, w, l, script, turned in variants:
                with self.subTest(diode_class=c.name, variant=name):
                    gen = self._diode(c.name, w, l)
                    block, cell, path = self._draw_and_verify(
                        f"{c.name}_{name}", gen, script
                    )
                    self._assert_diode_orientation(cell, w, l, turned=turned)
                    lvs = path.parent / "lvs" / "extracted.spice"
                    rc = extraction_check.extract_parasitics(
                        self.magic, self.pdk, path, path.parent / "rc", block.package
                    )
                    for netlist in (lvs.read_text(), extraction_testing.text_of(rc)):
                        self._assert_diode_sizes(block, c.cell.lower(), netlist, 1)
                    for spice in self._extract_scaled(path, path.parent / "scaled"):
                        self._assert_scaled_diode_sizes(block, c, spice)

    def test_diodes_in_children(self) -> None:
        """Two blocks of a diode each, which a parent places and joins
        (ledare/tests/passives_fixture's two_diodes, a stick diagram, whose
        own DRC and LVS find the children's diodes): the extraction with
        parasitics that its build wrote names their nets as the schematic
        does, and gives each diode the schematic's area and perimeter."""
        block = two_diodes(passives.parameters(self.pdk.name), self.pdk)
        spice = extraction_testing.text_of(passives.extracted(self.pdk.name))
        self.assertIsNone(extracted_marks.naming_error(spice))
        cell = self.pdk.diode_class("ndiode").descriptor.cell.lower()
        self._assert_diode_sizes(block, cell, spice, 2)

    def test_a_wire_keeps_a_placed_bottom_plates_space_of_its_own_net(self) -> None:
        """A parent's wire of a placed MIM capacitor's bottom plate's net, on
        the plate's metal, apart from the plate and joined to it through the
        metal above (check_plate_wire.stk.star, the review's specimen of
        proposals/done/fill_under_parents.md's step 2), which sky130A's capm.2b_a
        holds 1.2 um from the plate whatever its net. Where vss's pin puts the
        wire 0.77 um from the plate, which the lowering drew and capm.2b_a
        broke while only the plate's other nets kept its space, the lowering
        refuses it, naming the plate's space of its own net, as it did while
        the row's bound held every net off the cell; 0.5 um further, it draws
        it at the pin's height, and the layout passes DRC and LVS."""
        if self.pdk.name != "sky130A":
            self.skipTest("capm.2b_a is sky130A's; gf180mcuD's bottom plate is on m4")
        cap = schematic_script(
            "plate_cap",
            'ports([inout("b"), ground("vss")])\n'
            'capacitor("C", "mim", a = "b", b = "vss", w = 20000, l = 20000)\n',
            module=__name__,
        )
        wired = schematic_script(
            "plate_wire",
            'ports([inout("b"), ground("vss", edge = "left")])\n'
            'instance("X1", child("cap"), b = "b", vss = "vss")\n',
            parameters=PlatedParameters,
            children={"cap": cap},
            module=__name__,
        )
        child = self._script_layout(cap, "check_plate_cap.stk.star")
        parent = self._script_layout(wired, "check_plate_wire.stk.star")
        for at, refused in ((21_200, True), (21_700, False)):
            with self.subTest(at=at):
                parameters = PlatedParameters()
                parameters.pins.add(port="vss", at=units.nm(at))
                children = child_cells.drawn(
                    wired(parameters, self.pdk), self.pdk, [child]
                )
                if refused:
                    with self.assertRaisesRegex(
                        diagram_drawer.DrawingRefused,
                        r"incoming \S+ \(m3, vss\) and metal\.child\.X1\.\d+ \S+ \(m3, vss\) "
                        r"lack a proven separation of 1\.2 um from a MIM capacitor's "
                        r"bottom plate whatever the net",
                    ):
                        parent.draw(parameters, self.pdk, children)
                    continue
                drawn = parent.draw(parameters, self.pdk, children)
                wires = [
                    s.rect
                    for s in drawn.cell.shapes
                    if s.layer == "m3" and s.net == "vss" and s.rect.x0 < 0
                ]
                self.assertEqual(
                    [(r.y0 + r.y1) // 2 for r in wires], [at], drawn.cell.shapes
                )
                self._verify(f"plate_wire_{at}", drawn.schematic, drawn.cell)

    def test_a_wire_doesnt_straddle_a_placed_top_plate(self) -> None:
        """A parent's wire on m2 across a placed MIM capacitor's top plate
        (check_plate_straddle.stk.star), which sky130A's capm.10 refuses to
        straddle any m2, whatever its net, now that a parent routes over a
        block on m1 to m5 and the row's bound no longer keeps its m2 off the
        cell: the lowering refuses it, the proof holding the wire to the
        plate's projection onto m2, a shape of the cell's drawn before the
        routing that the wire may only enclose (`spacing::plate_obstacles`);
        beside the capacitor, below it, it draws it, and the layout passes
        DRC and LVS."""
        if self.pdk.name != "sky130A":
            self.skipTest("capm.10's no-straddle is sky130A's")
        cap = schematic_script(
            "plate_cap",
            'ports([inout("b"), ground("vss")])\n'
            'capacitor("C", "mim", a = "b", b = "vss", w = 20000, l = 20000)\n',
            module=__name__,
        )
        across = schematic_script(
            "plate_straddle",
            'ports([inout("b"), inout("n", edge = "left", no_connect = True), ground("vss")])\n'
            'instance("X1", child("cap"), b = "b", vss = "vss")\n',
            parameters=PlatedParameters,
            children={"cap": cap},
            module=__name__,
        )
        child = self._script_layout(cap, "check_plate_cap.stk.star")
        parent = self._script_layout(across, "check_plate_straddle.stk.star")
        for at, refused in ((10_000, True), (-3_000, False)):
            with self.subTest(at=at):
                parameters = PlatedParameters()
                parameters.pins.add(port="n", at=units.nm(at))
                children = child_cells.drawn(
                    across(parameters, self.pdk), self.pdk, [child]
                )
                if refused:
                    with self.assertRaisesRegex(
                        diagram_drawer.DrawingRefused,
                        r"across \S+ \(m2, n\) and existing geometry \(m2, b\) lack a "
                        r"proven separation from a MIM top plate",
                    ):
                        parent.draw(parameters, self.pdk, children)
                    continue
                drawn = parent.draw(parameters, self.pdk, children)
                self._verify(f"plate_straddle_{at}", drawn.schematic, drawn.cell)

    def test_a_parents_metal_joins_placed_bottom_plates_within_their_cap(
        self,
    ) -> None:
        """Two placed MIM capacitors' blocks whose pins of their bottom
        plates' net, vss, a parent joins on the plates' metal, m4 on
        gf180mcuD, where MIMTM.11 holds the top plate on one merged Metal4
        to 10,000 um^2, which the descriptor states
        (`CapacitorLayout.shared_plate`): through both blocks, from pins
        inside them (check_plate_bridge_inner.stk.star, the review's
        specimen of proposals/done/fill_under_parents.md's step 2); from pins
        at the blocks' edges, below them (check_plate_bridge.stk.star); and
        from those pins across a wide resistor's block between them, which
        the resistor's body joins (check_plate_across.stk.star), at the
        height that the parameters state for vss's pin, through the block's
        interior beyond its fill's ring, which `_assert_bridge_crosses` holds
        of what is drawn. Of two 75 um capacitors, 11,250 um^2 of top plate
        on one bottom plate, `finish` refuses each join, naming the rule, the
        area against the limit and both blocks' coverage; main drew the last
        two, which DRC failed on MIMTM.11. Of two 70 um capacitors, 9800
        um^2, it draws each, and the layout passes DRC and LVS. On sky130A, whose rules cap no merged bottom
        plate (its capm.12 caps each top plate alone), the descriptor states
        no limit, and nothing measures the plates' metal, m3: the join
        through both blocks, of two 25 um capacitors, 1,250 um^2 of top
        plate on one bottom plate, past the 900 um^2 that capm.12 allows one
        top plate, draws and passes DRC and LVS."""
        gf180 = self.pdk.name == "gf180mcuD"
        (capacitor,) = self.pdk.descriptor.layout.capacitors
        if gf180:
            self.assertTrue(capacitor.HasField("shared_plate"))
            self.assertEqual(
                (
                    capacitor.shared_plate.rule,
                    capacitor.shared_plate.top_plate_area_nm2,
                ),
                ("MIMTM.11", 10_000_000_000),
            )
        else:
            self.assertFalse(capacitor.HasField("shared_plate"))
        joins = ("inner", "edge", "across") if gf180 else ("inner",)
        sizes = ((75_000, True), (70_000, False)) if gf180 else ((25_000, False),)
        for join in joins:
            for size, refused in sizes:
                with self.subTest(join=join, size=size):
                    layout, parameters, drawn = self._plate_join(join, size)
                    if refused:
                        with self.assertRaisesRegex(
                            diagram_drawer.DrawingRefused,
                            r"m4 at \([^)]*\)-\([^)]*\) um, one piece of MIM capacitors' "
                            r"bottom plates' metal, holds 11250 um\^2 of top plate \(capm\), "
                            r"past the 10000 um\^2 that MIMTM\.11 allows on one merged bottom "
                            r"plate; each instance's coverage of it, which may overlap "
                            r"another's: 5625 um\^2 of X1 \(\S+\) and 5625 um\^2 of X2 "
                            r"\(\S+\); keep their bottom plates apart on m4",
                        ):
                            layout.draw(parameters, self.pdk, drawn)
                        continue
                    cell = layout.draw(parameters, self.pdk, drawn)
                    if join == "across":
                        self._assert_bridge_crosses(cell.cell)
                    self._verify(f"plate_{join}_{size}", cell.schematic, cell.cell)

    def _assert_bridge_crosses(self, cell: Cell) -> None:
        """That the parent's bridge of vss on the plates' metal, m4, crosses
        the resistor's block R1 where `cell` places it: along a line across
        x within R1's box beyond the ring at its edge that its fill keeps
        clear on m4, over R1's fill there, the parent's m4 of vss covers R1
        from its left side to its right, so that the join that `finish`
        measures runs across a third block and not around it."""
        (placed,) = [i.bbox for i in cell.instances if i.name == "R1"]
        (ring,) = [
            f.edge_nm
            for f in self.pdk.descriptor.verification.fill.layers
            if f.layer == "m4"
        ]
        inner = placed.grown(-ring)
        bridge = [s.rect for s in cell.shapes if s.layer == "m4" and s.net == "vss"]

        def covers(y: float) -> bool:
            """Whether the bridge's shapes across the line at `y` cover R1's
            span in x without a gap."""
            spans = sorted((r.x0, r.x1) for r in bridge if r.y0 < y < r.y1)
            reached = placed.x0
            for x0, x1 in spans:
                if x0 > reached:
                    break
                reached = max(reached, x1)
            return reached >= placed.x1

        lines = [(r.y0 + r.y1) / 2 for r in bridge]
        crossing = [y for y in lines if inner.y0 < y < inner.y1 and covers(y)]
        self.assertTrue(
            crossing,
            f"no line of m4 of vss crosses R1 at {placed} within its fill, {inner}: "
            f"{bridge}",
        )

    def _plate_join(
        self, join: str, size: int
    ) -> tuple[
        script_drawer.ScriptLayout,
        NoParameters | PlatedParameters,
        child_cells.ChildCells,
    ]:
        """The parent of `test_a_parents_metal_joins_placed_bottom_plates_within_their_cap`
        that joins two `size` nm capacitors' bottom plates as `join` says,
        "inner", "edge" or "across", its parameters and its children's
        cells."""
        ports = '[inout("b"), ground("vss")'
        devices = f'capacitor("C", "mim", a = "b", b = "vss", w = {size}, l = {size})\n'
        joined = 'b = "b{k}", vss = "vss"'
        if join == "inner":
            ports += ', inout("p"), inout("n")'
            devices += 'capacitor("D", "mim", a = "p", b = "n", w = 6000, l = 6000)\n'
            joined += ', p = "p{k}", n = "n{k}"'
        cap = schematic_script(
            "plate_cap", f"ports({ports}])\n" + devices, module=__name__
        )
        parent_ports = '[inout("b1"), inout("b2")'
        parent_ports += (
            ', ground("vss", edge = "left")' if join == "across" else ', ground("vss")'
        )
        parameters: NoParameters | PlatedParameters = NoParameters()
        if join == "inner":
            parent_ports += ', inout("p1"), inout("p2"), inout("n1"), inout("n2")'
        instances = "".join(
            f'instance("X{k}", child("cap"), {joined.format(k=k)})\n' for k in (1, 2)
        )
        children: dict[str, Generator[NoParameters]] = {"cap": cap}
        scripts = {
            "inner": (
                "check_plate_inner.stk.star",
                "check_plate_bridge_inner.stk.star",
            ),
            "edge": ("check_plate_legs.stk.star", "check_plate_bridge.stk.star"),
            "across": ("check_plate_legs.stk.star", "check_plate_across.stk.star"),
        }
        child_script, parent_script = scripts[join]
        layouts = [self._script_layout(cap, child_script)]
        if join == "across":
            # A resistor 14 um wide and 20 um long, upright, a block of 15.12
            # by 22.84 um from the parent's y = 0, wider and taller than twice
            # m4's fill ring, 6 um. The bridge stands at vss's pin, at the
            # block's middle, 11.42 um, so it crosses the block's interior,
            # beyond the ring, where the block's fill is
            # (`_assert_bridge_crosses`).
            parameters = PlatedParameters()
            parameters.pins.add(port="vss", at=units.nm(11_420))
            res = schematic_script(
                "plate_res",
                'ports([inout("a0"), inout("b0"), ground("vss")])\n'
                'resistor("R0", "poly_high", a = "a0", b = "b0", body = "vss", '
                "l = 20000, w = 14000)\n",
                module=__name__,
            )
            parent_ports += ', inout("ra"), inout("rb")'
            instances += (
                'instance("R1", child("res"), a0 = "ra", b0 = "rb", vss = "vss")\n'
            )
            children["res"] = res
            layouts.append(self._script_layout(res, "check_resistor.stk.star"))
        bridged: Generator[Any] = schematic_script(
            "plate_bridge",
            f"ports({parent_ports}])\n" + instances,
            parameters=PlatedParameters if join == "across" else NoParameters,
            children=children,
            module=__name__,
        )
        drawn = child_cells.drawn(bridged(parameters, self.pdk), self.pdk, layouts)
        return self._script_layout(bridged, parent_script), parameters, drawn

    def _script_layout(
        self, schematic: Generator[Any], script: str
    ) -> script_drawer.ScriptLayout:
        """`schematic`'s layout drawn from the check's `script` on its PDK."""
        return script_drawer.ScriptLayout(
            schematic,
            diagram.Diagram(
                _Files.scripts[script],
                _Files.descriptors,
                (self.pdk.name,),
                _BLOCK,
                script=True,
            ),
            _Files.host,
            draw_program=_Files.draw,
        )

    def test_nets_between_resistors_get_networks(self) -> None:
        """Extraction gives the nets between resistors resistor networks,
        as it does nets on ports: otherwise only the ends of resistors on
        ports would have the resistance of their contacts."""
        chain = ["a", "n1", "n2", "b"]
        resistor_lines = "\n".join(
            f'resistor("R{k}", "poly_high", a = "{a}", b = "{b}", body = "vss", l = 5000)'
            for k, (a, b) in enumerate(zip(chain, chain[1:]))
        )
        gen = schematic_script(
            "chain",
            'ports([inout("a"), inout("b"), ground("vss")])\n' + resistor_lines + "\n",
            module=__name__,
        )
        _, _, gds_path = self._draw_and_verify(
            "chain", gen, "check_resistor_chain.stk.star"
        )
        netlist_path = extraction_check.extract_parasitics(
            self.magic, self.pdk, gds_path, self.outputs / "chain" / "pex"
        )
        ends = [
            node
            for line in extraction_testing.text_of(netlist_path).splitlines()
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

    def test_each_resistor_has_a_point_in_its_strip(self) -> None:
        """The extraction gives each resistor's card a point, the corner of
        its device that Magic writes, joined to its card by its size as
        ext2spice prints it, of the card's terms
        (`ResistorClass.extracted_length_added_nm`), which lies
        in exactly one strip of the drawn cell, of the card's device, for
        each class: alone, turned a quarter, in a row of three whose middle
        one is flipped, and of two strips in parallel, whose cards are on the
        same nets and of one size and take a strip each."""
        for c in self.pdk.descriptor.resistor_classes:
            shortest = c.min_length_nm / 1000
            for name, gen, script in (
                ("alone", self._resistors(5, resistor_class=c.name), "check_resistor"),
                (
                    "turned",
                    self._resistors(5, resistor_class=c.name),
                    "check_resistor_turned",
                ),
                (
                    "row",
                    self._resistors(5, count=3, resistor_class=c.name),
                    "check_resistor_row",
                ),
                (
                    "parallel",
                    self._resistors(shortest, multiplier=2, resistor_class=c.name),
                    "check_resistor",
                ),
            ):
                with self.subTest(resistor_class=c.name, variant=name):
                    label = f"points_{c.name}_{name}"
                    block, cell, gds_path = self._draw_and_verify(
                        label, gen, f"{script}.stk.star"
                    )
                    written = extraction_check.extract_parasitics(
                        self.magic,
                        self.pdk,
                        gds_path,
                        self.outputs / label / "pex",
                        schematic=block.package,
                    )
                    self._points_in_strips(
                        block,
                        cell,
                        extraction_pb2.Extraction.FromString(written.read_bytes()),
                        c.cell,
                    )

    def _points_in_strips(
        self,
        block: Block,
        cell: Cell,
        extracted: extraction_pb2.Extraction,
        resistor_cell: str,
    ) -> None:
        """Each card of `resistor_cell` of `extracted`, `block`'s layout
        `cell` extracted, has a point, in exactly one strip of the cell, a
        strip of a device on the nets of the card's ends, each a node of its
        net's network, each strip one card's."""
        points = {p.device: (p.x_nm, p.y_nm) for p in extracted.passives}
        units = passive_units.units(cell, block.package, self.pdk.descriptor.layout)
        (module,) = [m for m in block.package.modules if m.name == block.package.top]
        devices = {d.name: d for d in module.netlist.devices}
        taken: list[Rect] = []
        for card in extracted.cards:
            if card.WhichOneof("element") != "device":
                continue
            if card.device.cell != resistor_cell:
                continue
            self.assertIn(card.name, points, extracted.passives)
            x, y = points[card.name]
            holding = [
                u
                for u in units
                if u.body.x0 <= x < u.body.x1 and u.body.y0 <= y < u.body.y1
            ]
            self.assertEqual(len(holding), 1, (card.name, x, y, units))
            resistor = devices[holding[0].device].pdk_resistor
            nets = {resistor.a, resistor.b, resistor.body}
            self.assertEqual(
                sorted(names.net(node, nets) for node in card.device.nets[:2]),
                sorted([resistor.a, resistor.b]),
            )
            taken.append(holding[0].body)
        self.assertEqual(len(set(taken)), len(taken))
        self.assertEqual(len(taken), len(units))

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
        script = (
            "check_resistor_turned.stk.star" if turned else "check_resistor.stk.star"
        )
        gen = self._resistors(5, resistor_class=resistor_class)
        _, _, gds_path = self._draw_and_verify(name, gen, script)
        return extraction_testing.text_of(
            extraction_check.extract_parasitics(
                self.magic, pdk, gds_path, self.outputs / name / "pex"
            )
        )

    def _end_networks(
        self, spice: str, *, allow_zero: bool = False
    ) -> dict[str, float]:
        """The total of each end's resistor network in `spice`, from
        `_extract_resistor`: at least its resistance between the pin and the
        resistor. When `allow_zero` is true, an end with no wiring resistor
        is allowed only if the resistor card connects directly to the port."""
        nets = {"a0", "b0", "vss"}
        networks: dict[str, float] = {}
        device_ends: set[str] = set()
        for words in map(str.split, spice.splitlines()):
            if words and words[0].startswith("R"):
                net = names.net(words[1], nets)
                networks[net] = networks.get(net, 0.0) + float(words[3])
            elif words and words[0].startswith("X"):
                device_ends.update(words[1:3])
        for end in ("a0", "b0"):
            if end not in networks:
                self.assertTrue(allow_zero, (end, spice))
                self.assertIn(end, device_ends, (end, spice))
        return {end: networks.get(end, 0.0) for end in ("a0", "b0")}

    def _end_capacitances(self, spice: str) -> list[float]:
        """The capacitances to vss of the resistor's two terminal nodes in
        `spice`, from `_extract_resistor`, in fF."""
        words = [line.split() for line in spice.splitlines()]
        (device,) = [w for w in words if w and w[0].startswith("X")]
        to_vss = {
            w[1]: cards_lib.number(w[3], -15)
            for w in words
            if w[:1] and w[0][0] == "C" and w[2] == "vss"
        }
        return [to_vss[node] for node in device[1:3]]

    def _without_heads_in_models(self) -> pdk_lib.Pdk:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        for c in descriptor.resistor_classes:
            c.heads_in_model = False
        return dataclasses.replace(self.pdk, descriptor=descriptor)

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
        contacts, 9.7 ohms on SKY130, and on GF180MCU 0 ohms once port
        attachment is centred on the head pad (previously 0.16 for poly_high
        and 0.12 for poly_p from the pad's lower-left corner). Magic counts
        SKY130's contact slot as three contacts, 50.7 ohms (and gives a turned
        head's poly 39.5 more), and GF180MCU's contacts and head poly have
        4.0 and 3.1 for poly_high, and 11.1 together for poly_p's single
        contact at its least width."""
        for c in self.pdk.descriptor.resistor_classes:
            for turned in (False, True):
                spice = self._extract_resistor(self.pdk, "heads", turned, c.name)
                allow_zero = self.pdk.name == "gf180mcuD"
                for end, ohms in self._end_networks(
                    spice, allow_zero=allow_zero
                ).items():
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
        (ledare/circuit/magic_netlist.rs), has none."""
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
        spice = self._extract_resistor(
            dataclasses.replace(self.pdk, descriptor=descriptor), "other_device", False
        )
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


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--pdk", "--magic", "--netgen", "--host", "--draw", "--descriptors"):
        parser.add_argument(flag, required=True)
    parser.add_argument("--scripts", nargs="+", required=True)
    args, rest = parser.parse_known_args()
    _Files.pdk = args.pdk
    _Files.magic = _runfile(args.magic)
    _Files.netgen = _runfile(args.netgen)
    _Files.host = _runfile(args.host)
    _Files.draw = _runfile(args.draw)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.scripts = {Path(p).name: _runfile(p) for p in args.scripts}
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
