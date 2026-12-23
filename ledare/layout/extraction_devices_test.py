# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that the parasitic extraction finds the devices that LVS's
extraction does, on each PDK, as the two read different tech files where
the PDK's has an extraction copy (its extraction tool's `ExtractionConfig`): of
every device class of the descriptor, each in a layout of its own, the
same devices, by their cells, the nets on their terminals and their sizes
(decisions/signoff.md, "The parasitic extraction reads a copy of a
PDK's Magic tech file, ...").

Usage: extraction_devices_test.py <pdk> <magic rlocation>
"""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from collections import Counter
from collections.abc import Callable, Iterator
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import devices, extraction_testing
from ledare.layout import extraction_check, gds, names, placed_rows_testing
from ledare.layout.cell import Cell
from ledare.layout.devices import mos
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.ngspice import simulation as simulation_lib

PDK = ""
MAGIC = ""

# The letters that a device's name begins with in an extracted netlist, of
# every kind of device (`devices.KINDS`), where the resistors and
# capacitors that it writes as elements are parasitics.
_EXTRACTED_PREFIXES = "".join(
    sorted({p for facts in devices.KINDS.values() for p in facts.extracted_prefixes})
)

# The sizes that a device line gives, which both netlists must agree on.
_SIZES = ("w", "l", "m", "mult", "nf")
# SPICE's suffixes.
_SCALE = {"": 1.0, "f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3, "k": 1e3}

# A device as both netlists give it: its cell, the nets on its terminals
# (a transistor's source and drain, and a two-terminal device's ends, either
# way round), and its sizes in metres. A transistor's bulk is left out: the
# substrate or a well, which no extraction patch changes, and which the
# parasitic extraction of an unrouted fixture leaves unlabelled.
_Key = tuple[object, ...]


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _devices(spice: str, unit_m: float, mosfets: frozenset[str]) -> Counter[_Key]:
    """The devices of an extracted netlist, `unit_m` metres to its unit of
    length unless an `.option scale` gives it."""
    scale = unit_m
    lines: list[str] = []
    for line in spice.splitlines():
        if line.startswith("+") and lines:
            lines[-1] += " " + line[1:]
        else:
            lines.append(line)
        option = re.match(r"\.option\s+scale\s*=\s*([0-9.eE+-]+)([a-z]?)", line, re.I)
        if option:
            scale = float(option[1]) * _SCALE[option[2].lower()]
    found: Counter[_Key] = Counter()
    for line in lines:
        words = line.split()
        if not words or words[0][:1].upper() not in _EXTRACTED_PREFIXES:
            continue
        plain = [w for w in words[1:] if "=" not in w]
        cell, nets = plain[-1], [names.net(n, ()).rstrip("#") for n in plain[:-1]]
        values = dict(w.split("=", 1) for w in words if "=" in w)
        sizes = []
        for name in _SIZES:
            if name not in values:
                continue
            match = re.fullmatch(r"([0-9.eE+-]+)([a-z]?)", values[name].lower())
            assert match, line
            value = float(match[1]) * _SCALE[match[2]]
            if name in ("w", "l"):
                value *= scale
            sizes.append((name, round(value, 15)))
        if cell in mosfets and len(nets) == 4:
            d, g, s, _ = nets
            terminals: tuple[object, ...] = (g, frozenset((d, s)))
        else:
            terminals = (frozenset(nets[:2]), *nets[2:])
        found[(cell, terminals, tuple(sizes))] += 1
    return found


_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")


def _passive(block: Block, pdk: pdk_lib.Pdk, script: str) -> Cell:
    """`block`'s passive row, exporting its terminals (and tap rail, where
    it has one) directly in `script`, drawn and finished through
    `script_layout` and `draw`."""
    cell, _ = placed_rows_testing.draw_script(
        block,
        pdk,
        script,
        label="//ledare/layout:passive",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        name="passive.stk.star",
    )
    return cell


class ExtractionDevicesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load(PDK)
        self.tech = Tech(self.pdk)
        self.magic = _runfile(MAGIC)
        self.directory = Path(tempfile.mkdtemp())

    def _fixtures(self) -> Iterator[tuple[str, Callable[[], Cell]]]:
        """A layout of each device of the descriptor's classes that Ledare
        draws, by a name: a transistor of each polarity of each class that
        rows draw (`core`, and gf180mcuD's `thick_oxide` under its Dualgate
        band), in a row, unrouted, over its tap, at its least length and the
        least width that takes a contact, its rows placed from a diagram; a
        resistor of each class, upright and turned a quarter, and a
        capacitor of each class, each a passive row placed from a procedural
        layout."""
        for c in self.pdk.descriptor.device_classes:
            if not self.tech.draws_mos_class(c.name):
                continue
            cls = self.pdk.device_class(c.name)
            dimensions = mos.dimensions(self.tech.of_class(c.name), cls.min_length_nm)
            width = max(cls.min_width_nm, dimensions.contact + 2 * dimensions.diff_ends)
            for nmos in (True, False):
                make = cls.nmos if nmos else cls.pmos
                bulk = "vss" if nmos else "vdd"
                netlist = Netlist()
                device = make(w=width, l=cls.min_length_nm)
                netlist.add("M1", device, d="d", g="g", s="s", b=bulk)
                body = ground(bulk) if nmos else supply(bulk)
                block = netlist.build(
                    "mosfet", [inout("d"), inout("g"), inout("s"), body]
                )

                def mosfet(block: Block = block, bulk: str = bulk) -> Cell:
                    rows = placed_rows_testing.frame_of(
                        'm1 := row("M1", sd = "down")',
                        f'tap_row := rail(net("{bulk}"))',
                    )
                    placed = placed_rows_testing.stick_placed(
                        block,
                        self.pdk,
                        label="//ledare/layout:mosfet",
                        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
                        text=rows,
                        name="mosfet.stk",
                    )
                    return placed_rows_testing.cell_of_placed(block, placed)

                yield f"{c.name}_{'n' if nmos else 'p'}", mosfet
        for c in self.pdk.descriptor.resistor_classes:
            resistor = self.pdk.resistor_class(c.name).resistor(l=5 * c.min_length_nm)
            netlist = Netlist()
            netlist.add("R1", resistor, a="a", b="b", body="vss")
            block = netlist.build("resistor", [inout("a"), inout("b"), ground("vss")])
            for turned in (False, True):

                def drawn(block: Block = block, turned: bool = turned) -> Cell:
                    turn = ', turned = {part("R1"): 90}' if turned else ""
                    script = (
                        "def layout():\n"
                        f'    r = resistors("r", "R1", tap = "down"{turn})\n'
                        "    place_rows([r])\n"
                        "    return interface(\n"
                        "        exports = [\n"
                        '            expose(port("a"), contacts(r, net("a"))[0]),\n'
                        '            expose(port("b"), contacts(r, net("b"))[0]),\n'
                        '            expose(port("vss"), route_point("r_rail", source = "r.rail")),\n'
                        "        ],\n"
                        "    )\n"
                    )
                    return _passive(block, self.pdk, script)

                yield f"{c.name}_{'turned' if turned else 'upright'}", drawn
        for c in self.pdk.descriptor.capacitor_classes:
            capacitor = self.pdk.capacitor_class(c.name).capacitor(
                w=c.min_width_nm, l=c.min_length_nm
            )
            netlist = Netlist()
            netlist.add("C1", capacitor, a="a", b="b")
            block = netlist.build("capacitor", [inout("a"), inout("b")])

            def plates(block: Block = block) -> Cell:
                script = (
                    "def layout():\n"
                    '    c = capacitors("c", "C1", contacts = "right")\n'
                    "    place_rows([c])\n"
                    "    return interface(\n"
                    "        exports = [\n"
                    '            expose(port("a"), contacts(c, net("a"))[0]),\n'
                    '            expose(port("b"), contacts(c, net("b"))[0]),\n'
                    "        ],\n"
                    "    )\n"
                )
                return _passive(block, self.pdk, script)

            yield c.name, plates

    def test_the_parasitic_extraction_has_lvs_devices(self) -> None:
        unit = simulation_lib.cards_of(self.pdk).length_unit_m
        mosfets = frozenset(
            cell
            for c in self.pdk.descriptor.device_classes
            for cell in (c.nmos.cell, c.pmos.cell)
        )
        for name, draw in self._fixtures():
            with self.subTest(fixture=name):
                path = self.directory / f"{name}.gds"
                gds.write(draw(), self.tech, path)
                lvs = lvs_check.extract(
                    self.magic, self.pdk, path, self.directory / name
                )
                pex = extraction_check.extract_parasitics(
                    self.magic, self.pdk, path, self.directory / f"{name}_pex"
                )
                expected = _devices(lvs.read_text(), unit, mosfets)
                self.assertTrue(expected, f"{name}: LVS extracted no device")
                self.assertEqual(
                    _devices(extraction_testing.text_of(pex), unit, mosfets),
                    expected,
                )


if __name__ == "__main__":
    PDK, MAGIC = sys.argv[1:3]
    del sys.argv[1:3]
    unittest.main()
