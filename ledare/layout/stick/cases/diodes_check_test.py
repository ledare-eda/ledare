# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The diodes' cases on Stick (fixture_goldens.py, diodes.py), rows of a
diode among native rows, on a PDK: each read and drawn from its diagram,
passing DRC and LVS; its extraction with parasitics naming its nets as the
schematic does, each diode's anode and cathode in order, which the names
check refuses swapped, and giving each diode the schematic's area and
perimeter, as the LVS netlist does, as passives_check_test holds the
passives fixture's diodes in children; each of its symmetry statements' points with
its image, where `stick_check` lists those without; and each drawn the
same with every name's order reversed (ledare/layout/routing/renaming.py),
as the resistors' check holds theirs.

Usage: diodes_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import external_spice
from ledare.layout import dummies, extracted_marks, extraction_check, gds, names
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block
from ledare.signoff.drc import drc_check
from ledare.sim.compile.subcircuits import subcircuits
from ledare.toolbox.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _sizes(line: str) -> dict[str, float]:
    """The numbers of a netlist's line's parameters, by name, each with its
    SI prefix ("4p", "9u") or none, as passives_check_test reads them."""
    prefixes = {"f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3}
    found: dict[str, float] = {}
    for name, value in re.findall(r"(\w+)=(\S+)", line):
        scale = prefixes.get(value[-1], 1.0)
        found[name] = float(value[:-1] if value[-1] in prefixes else value) * scale
    return found


class DiodesCheckTest(unittest.TestCase):
    def _diodes(self, pdk: Pdk, block: Block, spice: str) -> None:
        """That `spice`, a netlist that Magic extracted of `block` on `pdk`,
        has each class's diodes as many as the schematic does, each at the
        area and perimeter that the schematic's netlist writes, a class's
        diodes of one size in each case."""
        written = subcircuits(block.package, pdk.descriptor).lower()
        for c in pdk.descriptor.diode_classes:
            cell = c.cell.lower()
            schematic = {
                tuple(sorted(_sizes(line).items()))
                for line in written.splitlines()
                if cell in line
            }
            extracted = [
                _sizes(line) for line in spice.lower().splitlines() if cell in line
            ]
            self.assertLessEqual(len(schematic), 1, cell)
            count = sum(cell in line for line in written.splitlines())
            self.assertEqual(len(extracted), count, cell)
            for sizes in extracted:
                for own in schematic:
                    self.assertEqual(sizes.keys(), dict(own).keys(), cell)
                    for key, value in own:
                        self.assertAlmostEqual(sizes[key] / value, 1, delta=1e-6)

    def _swapped(self, pdk: Pdk, spice: str) -> str:
        """`spice`, an extracted netlist, with each diode's two nodes, its
        anode's and its cathode's, swapped."""
        cells = {c.cell.lower() for c in pdk.descriptor.diode_classes}
        lines = []
        for line in spice.splitlines():
            words = line.split()
            if words and words[0][0] in "XD" and cells & {w.lower() for w in words}:
                words[1], words[2] = words[2], words[1]
                line = " ".join(words)
            lines.append(line)
        return "\n".join(lines) + "\n"

    def _polarity(self, pdk: Pdk, block: Block, spice: str) -> None:
        """That `spice`, the extraction with parasitics of `block`, names its
        nets as the schematic does, each diode on its anode's net and its
        cathode's in order, as the names check compares them; and that with
        each diode's two swapped exactly the diodes are no schematic device,
        which the check refuses (the reviewer's swapped-terminal case). Both
        by `names.matched`, apart from the extraction's own verdict."""
        vocabulary = external_spice.vocabulary(pdk.descriptor)
        cells = {
            c.extracted_cell: c.cell
            for c in pdk.descriptor.capacitor_classes
            if c.extracted_cell
        }
        parsed = external_spice.parse(block.name, spice, vocabulary)
        flat = names.flat_nets(block.package)
        # As the names check holds an extraction (the crate `net_names`):
        # each of its devices is a schematic device, and each schematic
        # device is among them.
        found = names.matched(parsed, block.package, cells)
        self.assertEqual(
            [device.name for device, _ in found],
            [device.name for device in names.extracted_devices(parsed, flat)],
        )
        self.assertEqual(
            {device.name for _, group in found for device in group},
            {device.name for device in names.schematic_devices(block.package)},
        )
        diodes = names.diode_cells(block.package)
        schematic = {
            d.name: d.nets
            for d in names.schematic_devices(block.package)
            if d.cell in diodes
        }
        matched = [
            (extracted.nets, [d.name for d in group])
            for extracted, group in names.matched(parsed, block.package, cells)
            if extracted.cell in diodes
        ]
        self.assertEqual(len(matched), len(schematic))
        for nets, group in matched:
            for name in group:
                self.assertEqual(nets, schematic[name], name)
        swapped = external_spice.parse(
            block.name, self._swapped(pdk, spice), vocabulary
        )
        # Exactly the swapped diodes match no schematic device, each on the
        # schematic's nets, which the check names "no schematic device";
        # every other device still matches one.
        extracted = names.extracted_devices(swapped, flat)
        swapped_diodes = [device.name for device in extracted if device.cell in diodes]
        self.assertTrue(swapped_diodes)
        kept = {
            device.name for device, _ in names.matched(swapped, block.package, cells)
        }
        self.assertEqual(
            [device.name for device in extracted if device.name not in kept],
            swapped_diodes,
        )
        for device in extracted:
            self.assertLessEqual(set(device.nets), flat, device.name)

    def test_diode_rows_pass_drc_and_lvs_and_extract_as_drawn(self) -> None:
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for case in fixture_goldens.fixtures("diodes"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                pdk = case.pdk(PDK)
                block = case.block(PDK)
                cell = case.drawn(PDK).cell
                directory = root / case.name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, Tech(pdk), drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                spice = directory / "schematic.spice"
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                    config=pdk_testing.lvs_config_path(pdk.name),
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)
                self._diodes(
                    pdk, block, (directory / "lvs" / "extracted.spice").read_text()
                )
                rc = extraction_check.extract_parasitics(
                    runfile(MAGIC), pdk, drawing, directory / "rc", block.package
                ).read_text()
                self.assertIsNone(extracted_marks.naming_error(rc))
                self._diodes(pdk, block, rc)
                self._polarity(pdk, block, rc)

    def test_every_point_has_its_image(self) -> None:
        for case in fixture_goldens.fixtures("diodes"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                self.assertEqual(case.unpaired(PDK), "")

    def test_a_correspondence_pairs_a_diodes_contact(self) -> None:
        """The case `alone` states `mirror_x(columns = {g_pin: g_pin})`, whose
        correspondence pairs the via that `g_pin` rises from, at the diode's
        contact on g, with itself, which the lowering holds on the axis: the
        symmetry statements' points take a row of a diode's contacts."""
        (case,) = (f for f in fixture_goldens.fixtures("diodes") if f.name == "alone")
        graph = case.steps(PDK).expanded.graph
        pins = {n.pin.name: n.pin.source for n in graph.nodes if n.HasField("pin")}
        at = {n.via.name: n.via.at for n in graph.nodes if n.HasField("via")}
        paired = [
            (pins.get(at.get(p.first, "")), pins.get(at.get(p.second, "")))
            for c in graph.correspondences
            for p in c.pairs
        ]
        self.assertIn(("guard.D1.c", "guard.D1.c"), paired)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py).
        for case in fixture_goldens.fixtures("diodes"):
            if PDK not in case.pdks:
                continue
            with self.subTest(case=case.name):
                first, renamed = case.fingerprints(PDK)
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
