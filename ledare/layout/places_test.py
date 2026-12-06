# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests places.py: the places of a drawn pair's fingers, plain and as a
quad, an extracted netlist's devices found in the drawn channels, one
to one, or the errors that say why not, the dummies that a cell reports,
which have no places, and a block under test's places
from its cell, drawn or read from what its layout action wrote, asked for
when first needed. Every block's post-layout spec test finds its
extracted devices in its drawn cell too (see ledare/spec/dut/block.py),
and check_test does on extractions of its own.

The pair's rows are placed natively and not routed: places reads the
fingers' channels, which routing doesn't change. They are stick diagrams of
rows alone (testdata/places_*.stk), placed through Stick's and the drawing
program's Rust binaries (`placed_rows_testing.stick_placed`)."""

from __future__ import annotations

import math
import re
import tempfile
import unittest
from collections import Counter, defaultdict
from collections.abc import Callable, Sequence
from pathlib import Path

from ledare import units as ledare_units
from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import placed_rows_testing, places
from ledare.layout.cell import Cell, from_library
from ledare.layout.fingers import fingers
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
)
from ledare.sim import kernel
from ledare.sim.gradient import Place
from ledare.sim.mismatch import Unit, Units
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto
from ledare.toolbox.ngspice.compile import netlister_testing

PDKS = ("gf180mcuD", "sky130A")

# The pair as a quad: its upper row is 6.03 um from the tap on sky130A,
# beyond the descriptor's 6 um, so the tests draw it at `fixture_pdk`'s
# tap distance, as the fingers' places are their subject
# (decisions/rows.md, "A fixture of Ledare's whose subject isn't the tap
# distance ...").
QUAD = "places_quad.stk"
# The pair beside each other above its tail, with `CaseParameters.dummies`
# dummies at each row's ends.
PLAIN = "places_plain.stk"


# A differential pair, M1 and M2, of 4 fingers each, and its tail M0.
pair = schematic_script(
    "pair",
    """
    ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
    nmos("M1", "core", d = "outn", g = "inp", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
    nmos("M2", "core", d = "outp", g = "inn", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
    nmos("M0", "core", d = "tail", g = "bias", s = "vss", b = "vss", w = 4000, l = 500, fingers = 4)
    intents([symmetric("M1", "M2"), parasitic_symmetry()])
    """,
    module=__name__,
)


@schematic_script
def loaded_pair(p: NoParameters, pdk: Pdk) -> str:
    """`pair`, with a resistor of two units from each output to the
    bias, and a capacitor between the outputs."""
    del p
    side = pdk.capacitor_class("mim").descriptor.min_width_nm
    return f"""
        ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
        nmos("M1", "core", d = "outn", g = "inp", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
        nmos("M2", "core", d = "outp", g = "inn", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
        nmos("M0", "core", d = "tail", g = "bias", s = "vss", b = "vss", w = 4000, l = 500, fingers = 4)
        resistor("R1", "poly_high", a = "outn", b = "bias", body = "vss", l = 5000, multiplier = 2)
        resistor("R2", "poly_high", a = "outp", b = "bias", body = "vss", l = 5000, multiplier = 2)
        capacitor("C1", "mim", a = "outn", b = "outp", w = {side}, l = {side})
        intents([symmetric("M1", "M2"), symmetric("R1", "R2")])
    """


def _pair(pdk: Pdk) -> Block:
    return pair(NoParameters(), pdk)


_TESTDATA = Path(__file__).parent / "testdata"
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")


def _drawn(
    block: Block, pdk: Pdk, rows: str, parameters: CaseParameters | None = None
) -> Cell:
    """The cell of `block` with the rows of the diagram `rows` placed
    natively, at `parameters`, unrouted, and the dummies that they drew
    reported in it, named as `finish` names them; frozen, as a finished cell
    is."""
    placed = placed_rows_testing.stick_placed(
        block,
        pdk,
        label=f"//ledare/layout:{rows.removesuffix('.stk')}",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        path=_TESTDATA / rows,
        name=rows,
        parameters=parameters if parameters is not None else CaseParameters(),
    )
    return placed_rows_testing.cell_of_placed(block, placed)


def _centroids(found: Sequence[Place]) -> dict[str, tuple[float, float]]:
    by_device: dict[str, list[Place]] = defaultdict(list)
    for place in found:
        by_device[place.device].append(place)
    return {
        device: (
            sum(p.x for p in group) / len(group),
            sum(p.y for p in group) / len(group),
        )
        for device, group in by_device.items()
    }


def _extracted(
    block: Block, cell: Cell, moved: dict[int, tuple[int, int]] | None = None
) -> str:
    """An extracted netlist of `cell`, as `extraction_check.extract_parasitics`
    writes one: a device per finger, on nodes of its nets' networks, with a
    point of its channel, its lower left corner (or `moved`'s, by finger)."""
    mosfets = {d.name: d.mosfet for d in block.module.netlist.devices}
    mosfets |= {d.name: d.mosfet for d in cell.dummies}
    lines = [f"* ledare: extracted from the GDS with sha256 {'0' * 64}"]
    devices = []
    for index, finger in enumerate(fingers(cell, block.package)):
        x, y = (moved or {}).get(index, (finger.channel.x0, finger.channel.y0))
        lines.append(f"* ledare: device X{index} at {x} {y}")
        m = mosfets[finger.device]
        nodes = " ".join(f"{net}.t{index}" for net in (m.d, m.g, m.s, m.b))
        devices.append(f"X{index} {nodes} {m.cell} w=1 l=0.5")
    ports = " ".join(port.name for port in block.module.ports)
    return "\n".join(
        [*lines, f".subckt {block.name} {ports}", *devices, f".ends {block.name}"]
    )


def _parsed(pdk: Pdk, spice: str) -> Spice:
    """`spice`, an extracted netlist, as the grammar parses it with the
    cells of `pdk`'s classes."""
    return external_spice.parse("pair", spice, external_spice.vocabulary(pdk))


def _sizes(pdk: Pdk, spice: Spice) -> dict[str, tuple[int, int]]:
    """The sizes that the extraction's typed result gives the passives of
    `spice`, by their cards' names, which the tests' netlists of text
    state: each PDK resistor's and capacitor's width and length parameters,
    as its class names them (a fixed width its class's), in `pdk`'s
    netlists' unit of length, in whole nm, rounded half to even, where both
    are at least 1 nm, as the extraction measures them
    (ledare/toolbox/extraction/sizes.rs, which these tests stand in for)."""
    unit_m = pdk_lib.simulation_of(pdk).length_unit_m
    geometry: dict[str, tuple[str, str, int]] = {}
    for resistor in pdk.descriptor.resistor_classes:
        geometry[resistor.cell] = (
            resistor.spice.width.lower(),
            resistor.spice.length.lower(),
            resistor.fixed_width_nm,
        )
    for capacitor in pdk.descriptor.capacitor_classes:
        for cell in (capacitor.cell, capacitor.extracted_cell):
            if cell:
                geometry[cell] = (
                    capacitor.spice.width.lower(),
                    capacitor.spice.length.lower(),
                    0,
                )

    def nm(value: str | None) -> int | None:
        if value is None:
            return None
        found = round(external_spice.number(value, 0) * unit_m * 1e9)
        return found if found >= 1 else None

    found: dict[str, tuple[int, int]] = {}
    for card in spice.cards:
        if card.kind != "X" or card.cell not in geometry:
            continue
        width, length, fixed = geometry[card.cell]
        parameters = {name.lower(): value for name, value in card.parameters.items()}
        width_nm = (fixed or None) if not width else nm(parameters.get(width))
        length_nm = nm(parameters.get(length)) if length else None
        if width_nm is not None and length_nm is not None:
            found[card.name] = (width_nm, length_nm)
    return found


def _units(
    spice: Spice,
    package: circuit_pb2.Package,
    pdk: Pdk,
    found: Sequence[Place],
    estimated: Sequence[str] = (),
) -> list[Unit]:
    """`places.units` of `spice`, a netlist of text, with the sizes that the
    extraction's typed result would give its passives (`_sizes`)."""
    return places.units(spice, package, pdk, found, estimated, _sizes(pdk, spice))


class DrawnTest(unittest.TestCase):
    def test_places_are_the_channels_centres_from_the_cells(self) -> None:
        for name in PDKS:
            for picture, items in (("plain", PLAIN), ("quad", QUAD)):
                pdk = fixture_pdk(name) if picture == "quad" else pdk_testing.load(name)
                block = _pair(pdk)
                cell = _drawn(block, pdk, items)
                found = places.drawn(cell, block.package)
                with self.subTest(pdk=name, picture=picture):
                    box = cell.bbox
                    self.assertEqual(
                        sorted((p.device, p.x, p.y) for p in found),
                        sorted(
                            (
                                f.name,
                                (f.channel.x0 + f.channel.x1 - box.x0 - box.x1) / 2,
                                (f.channel.y0 + f.channel.y1 - box.y0 - box.y1) / 2,
                            )
                            for f in fingers(cell, block.package)
                        ),
                    )
                    self.assertEqual(len(found), 12)
                    self.assertEqual({p.polarity for p in found}, {"nmos"})
                    self.assertEqual({p.instance for p in found}, {""})
                    centroids = _centroids(found)
                    # Mirror images about the axis, the cell's centre.
                    self.assertAlmostEqual(
                        centroids["M1"][0], -centroids["M2"][0], delta=1e-9
                    )
                    self.assertAlmostEqual(centroids["M0"][0], 0, delta=1e-9)
                    if picture == "quad":
                        self.assertEqual(centroids["M1"], centroids["M2"])
                    else:
                        self.assertLess(centroids["M1"][0], -1000)


class ExtractedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.block = _pair(self.pdk)
        self.cell = _drawn(self.block, self.pdk, QUAD)
        self.fingers = fingers(self.cell, self.block.package)

    def test_each_device_is_the_finger_whose_channel_holds_it(self) -> None:
        found = places.extracted(
            _parsed(self.pdk, _extracted(self.block, self.cell)),
            self.cell,
            self.block.package,
        )
        drawn = {
            (p.device, p.x, p.y) for p in places.drawn(self.cell, self.block.package)
        }
        self.assertEqual({(p.device, p.x, p.y) for p in found}, drawn)
        self.assertEqual(
            {p.instance for p in found}, {f"X{i}" for i in range(len(self.fingers))}
        )
        for place in found:
            index = int(place.instance[1:])
            self.assertEqual(place.device, self.fingers[index].name)

    def test_a_captured_listing_finds_each_schematic_devices_fingers(self) -> None:
        """The capture of the operating point (docs/simulations.md, "What
        every simulation keeps of its operating point") lists each MOSFET of
        an extracted block by the path of its card, `m.xdut.x7.m0` for card
        X7, which `places.extracted` names the schematic device of: of the
        pair's three devices of four fingers each, each listed MOSFET is a
        finger of one, and each device has its four."""
        spice = _extracted(self.block, self.cell)
        found = places.extracted(
            _parsed(self.pdk, spice), self.cell, self.block.package
        )
        name = f"{self.block.name}_extracted"
        lines = spice.splitlines()
        cards = [line for line in lines if line.startswith("X")]
        # Each node of a net's network on its net, through a wire, as an
        # extraction's parasitics; each finger 1 um by 0.5 um.
        nodes = sorted({node for card in cards for node in card.split()[1:5]})
        wires = [
            f"R{k} {node} {node.rsplit('.', 1)[0]} 10" for k, node in enumerate(nodes)
        ]
        text = "\n".join(
            [
                *(line for line in lines if line.startswith("*")),
                lines[len(lines) - len(cards) - 2].replace(self.block.name, name),
                *(card.replace(" w=1 l=0.5", " w=1e-06 l=5e-07") for card in cards),
                *wires,
                f".ends {name}",
            ]
        )
        module = circuit_pb2.Module(
            name=name,
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=self.block.module.ports,
            external_spice=circuit_pb2.ExternalSpice(subckt=name, spice=text + "\n"),
        )
        extracted = Block(
            circuit_pb2.Package(top=name, modules=[module]),
            schematic=self.block,
            stress_scale=0.0,
        )
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        for net, volts in (("vdd", 3.3), ("inp", 1.2), ("inn", 1.2), ("bias", 0.9)):
            bench.add(f"V{net}", parts.vsource(volts), p=net, n="gnd")
        for net in ("outn", "outp"):
            bench.add(f"R{net}", parts.resistor(1e4), a="vdd", b=net)
        bench.add(
            "DUT",
            extracted,
            **({p.name: p.name for p in module.ports} | {"vss": "gnd"}),
        )
        (condition,) = nominal.resolve(self.pdk)
        (planned,) = compiled(
            fixture_proto(bench.build("bench", [ground("gnd")])),
            [simulation_proto(Simulation(analyses=(Op(),)))],
            condition,
        )
        ngspice, environment = kernel.ngspice()
        with tempfile.TemporaryDirectory() as directory:
            result = kernel.execute(
                planned.request,
                pdk_lib.models_root(self.pdk),
                ngspice,
                environment,
                timeout=300,
                directory=Path(directory),
            )
        listing = next(w.raw for w in result.waveforms if w.name == "0_devices.show")
        listed = [
            device
            for line in listing.decode().split("\n")
            if line.split()[:1] == ["device"]
            for device in line.split()[1:]
            if device.startswith("m.")
        ]
        by_card = {place.instance.lower(): place.device for place in found}
        joined = Counter(by_card[device.split(".")[-2]] for device in listed)
        self.assertEqual(joined, Counter({"M0": 4, "M1": 4, "M2": 4}))

    def test_units_are_ranked_by_where_the_fingers_are(self) -> None:
        """A Monte Carlo sample deals a finger's random values by its rank
        among its device's fingers, y then x, which a netlist's order
        doesn't change."""
        spice = _extracted(self.block, self.cell)
        parsed = _parsed(self.pdk, spice)
        extracted = places.extracted(parsed, self.cell, self.block.package)
        found = _units(parsed, self.block.package, self.pdk, extracted)
        where = {p.instance: (p.y, p.x) for p in extracted}
        self.assertEqual(len(found), 12)
        for device in ("M0", "M1", "M2"):
            ranked = sorted(
                (u for u in found if u.device == device), key=lambda u: u.index
            )
            self.assertEqual([u.index for u in ranked], [0, 1, 2, 3])
            self.assertEqual(
                [where[u.instance] for u in ranked],
                sorted(where[u.instance] for u in ranked),
            )
        # With the netlist's devices in another order, they are the same units.
        lines = spice.splitlines()
        devices = [line for line in lines if line.startswith("X")]
        others = [line for line in lines if not line.startswith("X")]
        shuffled = _parsed(
            self.pdk, "\n".join([*others[:-1], *devices[::-1], others[-1]])
        )
        again = _units(
            shuffled,
            self.block.package,
            self.pdk,
            places.extracted(shuffled, self.cell, self.block.package),
        )
        self.assertEqual(sorted(again, key=str), sorted(found, key=str))

    def test_a_resistors_and_a_capacitors_units_are_found_by_their_nets(self) -> None:
        """On SKY130, whose resistors and capacitors vary: each extracted
        unit by the schematic device on its nets, ranked in the netlist's
        order. The quad draws at `fixture_pdk`'s tap distance."""
        pdk = fixture_pdk("sky130A")
        block = loaded_pair(NoParameters(), pdk)
        pair_block = _pair(pdk)
        cell = _drawn(pair_block, pdk, QUAD)
        spice = _extracted(pair_block, cell).splitlines()
        fingers = places.extracted(
            _parsed(pdk, "\n".join(spice)), cell, pair_block.package
        )
        resistor = "sky130_fd_pr__res_high_po_0p35 l=5"
        passives = [
            f"X20 outn.t1 bias.t1 vss.t9 {resistor}",
            f"X21 bias.t2 outp.t2 vss.t9 {resistor}",
            f"X22 outn.t3 bias.t3 vss.t9 {resistor}",
            f"X23 outp.t4 bias.t4 vss.t9 {resistor}",
            "X24 outn.t5 outp.t5 sky130_fd_pr__cap_mim_m3_1 l=2 w=2",
        ]
        text = "\n".join([*spice[:-1], *passives, spice[-1]])
        found = _units(_parsed(pdk, text), block.package, pdk, fingers)
        by_instance = {u.instance: (u.device, u.index) for u in found}
        self.assertEqual(
            {u.cell for u in found if u.device == "R1"},
            {"sky130_fd_pr__res_high_po_0p35"},
        )
        self.assertEqual(by_instance["X20"], ("R1", 0))
        self.assertEqual(by_instance["X22"], ("R1", 1))
        self.assertEqual(by_instance["X21"], ("R2", 0))
        self.assertEqual(by_instance["X23"], ("R2", 1))
        self.assertEqual(by_instance["X24"], ("C1", 0))
        with self.assertRaisesRegex(places.PlacesError, "R2 has 2 units"):
            _units(
                _parsed(
                    pdk, "\n".join([*spice[:-1], *passives[:3], passives[4], spice[-1]])
                ),
                block.package,
                pdk,
                fingers,
            )

    def test_a_resistor_whose_mismatch_ledare_estimates_is_a_unit(self) -> None:
        """On GF180MCU, whose models vary no resistor: a resistor's units
        are found where Ledare estimates its mismatch, as a Monte Carlo
        sample then deals them (the PDK's estimates file),
        and without the estimate it is no unit, as nothing varies it; the
        MIM capacitor, whose mismatch the copy of the models adds, is a
        unit either way, by the schematic's cell."""
        pdk = pdk_testing.load("gf180mcuD")
        block = loaded_pair(NoParameters(), pdk)
        pair_block = _pair(pdk)
        cell = _drawn(pair_block, pdk, QUAD)
        spice = _extracted(pair_block, cell).splitlines()
        fingers = places.extracted(
            _parsed(pdk, "\n".join(spice)), cell, pair_block.package
        )
        resistor = "ppolyf_u_1k r_width=1u r_length=5u"
        passives = [
            f"X20 outn.t1 bias.t1 vss.t9 {resistor}",
            f"X21 bias.t2 outp.t2 vss.t9 {resistor}",
            f"X22 outn.t3 bias.t3 vss.t9 {resistor}",
            f"X23 outp.t4 bias.t4 vss.t9 {resistor}",
            "X24 outn.t5 outp.t5 cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
        ]
        text = "\n".join([*spice[:-1], *passives, spice[-1]])
        parsed = _parsed(pdk, text)
        estimated = _units(parsed, block.package, pdk, fingers, ["ppolyf_u_1k"])
        by_instance = {u.instance: (u.device, u.index, u.cell) for u in estimated}
        self.assertEqual(by_instance["X20"], ("R1", 0, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X22"], ("R1", 1, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X21"], ("R2", 0, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X23"], ("R2", 1, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X24"], ("C1", 0, "cap_mim_2f0fF"))
        plain = _units(parsed, block.package, pdk, fingers)
        self.assertEqual(
            {u.instance for u in estimated} - {u.instance for u in plain},
            {"X20", "X21", "X22", "X23"},
        )
        self.assertIn("X24", {u.instance for u in plain})

    def test_a_device_in_no_channel(self) -> None:
        spice = _extracted(self.block, self.cell, {3: (10**6, 10**6)})
        with self.assertRaisesRegex(
            places.PlacesError, r"X3 \(.*\) at \(1000, 1000\) um is in no channel"
        ):
            places.extracted(_parsed(self.pdk, spice), self.cell, self.block.package)

    def test_two_devices_in_one_channel(self) -> None:
        first = self.fingers[0].channel
        spice = _extracted(self.block, self.cell, {1: (first.x0 + 5, first.y0 + 5)})
        with self.assertRaises(places.PlacesError) as caught:
            places.extracted(_parsed(self.pdk, spice), self.cell, self.block.package)
        self.assertTrue(
            any("X1 and X0 are both in" in p for p in caught.exception.problems)
            or any("X0 and X1 are both in" in p for p in caught.exception.problems),
            caught.exception.problems,
        )
        # The finger that X1 left holds none.
        self.assertTrue(
            any("holds no device" in p for p in caught.exception.problems),
            caught.exception.problems,
        )

    def test_a_device_of_other_nets_than_its_channel(self) -> None:
        m1 = next(i for i, f in enumerate(self.fingers) if f.device == "M1")
        m2 = next(i for i, f in enumerate(self.fingers) if f.device == "M2")
        spice = _extracted(
            self.block,
            self.cell,
            {
                m1: (self.fingers[m2].channel.x0, self.fingers[m2].channel.y0),
                m2: (self.fingers[m1].channel.x0, self.fingers[m1].channel.y0),
            },
        )
        with self.assertRaisesRegex(
            places.PlacesError, rf"X{m1} \(.* on outn inp.*\) is in the channel of M2"
        ):
            places.extracted(_parsed(self.pdk, spice), self.cell, self.block.package)

    def test_a_device_without_a_point(self) -> None:
        spice = "\n".join(
            line
            for line in _extracted(self.block, self.cell).splitlines()
            if not line.startswith("* ledare: device X2 ")
        )
        with self.assertRaises(places.PlacesError) as caught:
            places.extracted(_parsed(self.pdk, spice), self.cell, self.block.package)
        self.assertIn("X2", caught.exception.problems[0])
        self.assertIn("has no point", caught.exception.problems[0])


class DummiesTest(unittest.TestCase):
    """The rows' dummies, which the cell reports and the schematic doesn't
    have: no places before layout, and after it, a device in a dummy's
    channel is that dummy, with no place."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.block = _pair(self.pdk)
        self.cell = _drawn(self.block, self.pdk, PLAIN, CaseParameters(dummies=1))
        self.fingers = fingers(self.cell, self.block.package)

    def test_dummies_have_no_places(self) -> None:
        self.assertEqual(sum(f.dummy for f in self.fingers), 4)
        drawn = places.drawn(self.cell, self.block.package)
        self.assertEqual(len(drawn), 12)
        found = places.extracted(
            _parsed(self.pdk, _extracted(self.block, self.cell)),
            self.cell,
            self.block.package,
        )
        self.assertEqual(
            {(p.device, p.x, p.y) for p in found},
            {(p.device, p.x, p.y) for p in drawn},
        )

    def test_a_device_in_a_dummys_channel_is_that_dummy(self) -> None:
        dummy = next(i for i, f in enumerate(self.fingers) if f.dummy)
        m1 = next(i for i, f in enumerate(self.fingers) if f.device == "M1")
        moved = {
            dummy: (self.fingers[m1].channel.x0, self.fingers[m1].channel.y0),
            m1: (self.fingers[dummy].channel.x0, self.fingers[dummy].channel.y0),
        }
        with self.assertRaisesRegex(
            places.PlacesError,
            rf"X{m1} \(.* on outn inp.*\) is in the channel of dummy\d",
        ):
            places.extracted(
                _parsed(self.pdk, _extracted(self.block, self.cell, moved)),
                self.cell,
                self.block.package,
            )


class AttachTest(unittest.TestCase):
    """A block under test gets its places from its cell, which it asks for
    when a simulation first asks for them: the cells that its layout
    action drew, read, or the cell that its layout generator draws, here
    the pair's rows, placed."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _cell(self, calls: list[str], made: Cell) -> Callable[[], Cell]:
        def cell() -> Cell:
            calls.append(made.name)
            return made

        return cell

    def test_the_places_of_the_drawn_cell(self) -> None:
        block = _pair(self.pdk)
        calls: list[str] = []
        drawn = _drawn(block, self.pdk, PLAIN)
        attached = places.attach(
            block, self._cell(calls, drawn), block.package, self.pdk
        )
        assert attached.places is not None
        # Asked for when a simulation first asks for the places, once.
        self.assertEqual(calls, [])
        self.assertEqual(list(attached.places()), places.drawn(drawn, block.package))
        attached.places()
        self.assertEqual(calls, [drawn.name])

    def test_the_places_of_the_cells_read(self) -> None:
        """A cell made from what a layout action wrote, its Library, has the
        drawn cell's places."""
        block = _pair(self.pdk)
        drawn = _drawn(block, self.pdk, PLAIN)
        read = from_library(drawn.library(self.pdk.name))
        attached = places.attach(block, lambda: read, block.package, self.pdk)
        assert attached.places is not None
        self.assertEqual(list(attached.places()), places.drawn(drawn, block.package))

    def test_a_cell_of_another_module(self) -> None:
        block = _pair(self.pdk)
        other = Cell("other")
        other.freeze()
        attached = places.attach(block, lambda: other, block.package, self.pdk)
        assert attached.places is not None
        with self.assertRaisesRegex(
            ValueError, r"the cell is other, not the block's module, pair_\w+"
        ):
            attached.places()

    def test_a_block_whose_cell_it_isnt(self) -> None:
        netlist = Netlist()
        netlist.add(
            "M1",
            self.pdk.device_class("core").nmos(w=4000, l=500),
            d="d",
            g="g",
            s="vss",
            b="vss",
        )
        other = netlist.build("other", [inp("g"), out("d"), ground("vss")])
        pair = _pair(self.pdk)
        block = places.attach(
            other,
            lambda: _drawn(pair, self.pdk, PLAIN),
            pair.package,
            self.pdk,
        )
        assert block.places is not None
        with self.assertRaisesRegex(
            ValueError, r"other_\w+ isn't the block whose cell this is, pair_"
        ):
            block.places()


def _passive_spice(
    pdk: Pdk, name: str, pins: Sequence[str], cards: Sequence[str]
) -> Spice:
    """An extracted subcircuit of `cards` on `pins`, parsed with `pdk`'s
    vocabulary."""
    text = "\n".join([f".subckt {name} {' '.join(pins)}", *cards, f".ends {name}"])
    return external_spice.parse(name, text + "\n", external_spice.vocabulary(pdk))


def _cap_card(
    pdk: Pdk, instance: str, top: str, bottom: str, w_um: float, l_um: float
) -> str:
    """An extracted MIM capacitor card in `pdk`'s syntax."""
    cap = pdk.capacitor_class("mim").descriptor
    cell = cap.extracted_cell or cap.cell
    suffix = "u" if pdk_lib.simulation_of(pdk).length_unit_m == 1 else ""
    return (
        f"{instance} {top} {bottom} {cell} "
        f"{cap.spice.width}={w_um:g}{suffix} {cap.spice.length}={l_um:g}{suffix}"
    )


def _res_card(
    pdk: Pdk,
    instance: str,
    class_name: str,
    a: str,
    b: str,
    body: str,
    l_um: float,
    w_um: float | None = None,
) -> str:
    """An extracted resistor card of `class_name` in `pdk`'s syntax."""
    res = pdk.resistor_class(class_name).descriptor
    suffix = "u" if pdk_lib.simulation_of(pdk).length_unit_m == 1 else ""
    params: list[str] = []
    if res.spice.width:
        width = (res.min_width_nm / 1000) if w_um is None else w_um
        params.append(f"{res.spice.width}={width:g}{suffix}")
    params.append(f"{res.spice.length}={l_um:g}{suffix}")
    return f"{instance} {a} {b} {body} {res.cell} {' '.join(params)}"


def _alterparams(deck: str) -> dict[str, float]:
    """The first seed's `alterparam ledare_mm_<n>=<value>` lines in `deck`."""
    found: dict[str, float] = {}
    for line in deck.splitlines():
        match = re.fullmatch(r"alterparam (ledare_mm_\d+)=([-+0-9.eE]+)", line.strip())
        if match is not None and match.group(1) not in found:
            found[match.group(1)] = float(match.group(2))
    return found


class ParallelPassivesUnitsTest(unittest.TestCase):
    """Step 1 of parallel passives: `places.units` pools extracted passives
    by cell, nets (ordered for capacitors, unordered ends plus body for
    resistors) and size in whole nm, and deals each pool's cards in netlist
    order to its schematic devices by path."""

    def setUp(self) -> None:
        self.gf = pdk_testing.load("gf180mcuD")
        self.sky = pdk_testing.load("sky130A")

    def test_two_capacitors_same_size_same_nets_pooled(self) -> None:
        for pdk, side in ((self.gf, 5), (self.sky, 2)):
            with self.subTest(pdk=pdk.name):
                cap = pdk.capacitor_class("mim").capacitor(
                    w=ledare_units.um(side), l=ledare_units.um(side)
                )
                netlist = Netlist()
                netlist.add("C2", cap, a="top", b="bot")
                netlist.add("C1", cap, a="top", b="bot")
                block = netlist.build("caps", [inout("top"), inout("bot")])
                spice = _passive_spice(
                    pdk,
                    block.name,
                    ("top", "bot"),
                    [
                        _cap_card(pdk, "X10", "top.t1", "bot.t1", side, side),
                        _cap_card(pdk, "X11", "top.t2", "bot.t2", side, side),
                    ],
                )
                found = _units(spice, block.package, pdk, ())
                cell = pdk.capacitor_class("mim").descriptor.cell
                self.assertEqual(
                    found,
                    [
                        Unit("X10", "C1", 0, cell),
                        Unit("X11", "C2", 0, cell),
                    ],
                )

    def test_two_capacitors_two_sizes_same_nets_separate(self) -> None:
        for pdk, small, big in ((self.gf, 5, 8), (self.sky, 2, 4)):
            with self.subTest(pdk=pdk.name):
                mim = pdk.capacitor_class("mim")
                netlist = Netlist()
                netlist.add(
                    "C1",
                    mim.capacitor(w=ledare_units.um(small), l=ledare_units.um(small)),
                    a="top",
                    b="bot",
                )
                netlist.add(
                    "C2",
                    mim.capacitor(w=ledare_units.um(small), l=ledare_units.um(big)),
                    a="top",
                    b="bot",
                )
                netlist.add(
                    "C3",
                    mim.capacitor(w=ledare_units.um(big), l=ledare_units.um(small)),
                    a="top",
                    b="bot",
                )
                block = netlist.build("caps", [inout("top"), inout("bot")])
                spice = _passive_spice(
                    pdk,
                    block.name,
                    ("top", "bot"),
                    [
                        _cap_card(pdk, "X0", "top.t0", "bot.t0", big, small),
                        _cap_card(pdk, "X1", "top.t1", "bot.t1", small, big),
                        _cap_card(pdk, "X2", "top.t2", "bot.t2", small, small),
                    ],
                )
                found = _units(spice, block.package, pdk, ())
                by_instance = {u.instance: (u.device, u.index) for u in found}
                self.assertEqual(
                    by_instance,
                    {"X0": ("C3", 0), "X1": ("C2", 0), "X2": ("C1", 0)},
                )

    def test_two_capacitors_back_to_back_by_plate_order(self) -> None:
        for pdk, side in ((self.gf, 5), (self.sky, 2)):
            with self.subTest(pdk=pdk.name):
                cap = pdk.capacitor_class("mim").capacitor(
                    w=ledare_units.um(side), l=ledare_units.um(side)
                )
                netlist = Netlist()
                netlist.add("C1", cap, a="x", b="y")
                netlist.add("C2", cap, a="y", b="x")
                block = netlist.build("back_to_back", [inout("x"), inout("y")])
                spice = _passive_spice(
                    pdk,
                    block.name,
                    ("x", "y"),
                    [
                        _cap_card(pdk, "X0", "y.t0", "x.t0", side, side),
                        _cap_card(pdk, "X1", "x.t1", "y.t1", side, side),
                    ],
                )
                found = _units(spice, block.package, pdk, ())
                by_instance = {u.instance: (u.device, u.index) for u in found}
                self.assertEqual(by_instance, {"X0": ("C2", 0), "X1": ("C1", 0)})

    def test_two_resistors_same_size_and_body_either_way_round_pooled(self) -> None:
        cases = (
            (self.gf, "poly_p", 1.0),
            (self.sky, "poly_high", None),
        )
        for pdk, cls_name, width_um in cases:
            with self.subTest(pdk=pdk.name):
                cls = pdk.resistor_class(cls_name)
                r5 = cls.resistor(
                    l=ledare_units.um(5),
                    w=None if width_um is None else ledare_units.um(width_um),
                )
                r8 = cls.resistor(
                    l=ledare_units.um(8),
                    w=None if width_um is None else ledare_units.um(width_um),
                )
                netlist = Netlist()
                netlist.add("R2", r5, a="b", b="a", body="vss")
                netlist.add("R1", r5, a="a", b="b", body="vss")
                netlist.add("R3", r8, a="a", b="b", body="vss")
                block = netlist.build("res", [inout("a"), inout("b"), ground("vss")])
                spice = _passive_spice(
                    pdk,
                    block.name,
                    ("a", "b", "vss"),
                    [
                        _res_card(
                            pdk, "X0", cls_name, "b.t0", "a.t0", "vss.t0", 8, width_um
                        ),
                        _res_card(
                            pdk, "X1", cls_name, "b.t1", "a.t1", "vss.t1", 5, width_um
                        ),
                        _res_card(
                            pdk, "X2", cls_name, "a.t2", "b.t2", "vss.t2", 5, width_um
                        ),
                    ],
                )
                found = _units(spice, block.package, pdk, ())
                by_instance = {u.instance: (u.device, u.index) for u in found}
                self.assertEqual(
                    by_instance,
                    {"X0": ("R3", 0), "X1": ("R1", 0), "X2": ("R2", 0)},
                )

    def test_two_resistors_different_body_nets_or_cells_separate(self) -> None:
        # Different body nets.
        r = self.gf.resistor_class("poly_p").resistor(
            w=ledare_units.um(1), l=ledare_units.um(5)
        )
        netlist = Netlist()
        netlist.add("R1", r, a="a", b="b", body="vss")
        netlist.add("R2", r, a="a", b="b", body="vdd")
        block = netlist.build(
            "bodies", [inout("a"), inout("b"), ground("vss"), inout("vdd")]
        )
        spice = _passive_spice(
            self.gf,
            block.name,
            ("a", "b", "vss", "vdd"),
            [
                _res_card(self.gf, "X0", "poly_p", "b.t0", "a.t0", "vdd.t0", 5, 1.0),
                _res_card(self.gf, "X1", "poly_p", "a.t1", "b.t1", "vss.t1", 5, 1.0),
            ],
        )
        by_instance = {
            u.instance: (u.device, u.index)
            for u in _units(spice, block.package, self.gf, ())
        }
        self.assertEqual(by_instance, {"X0": ("R2", 0), "X1": ("R1", 0)})

        # Different cells on the same nets and body, both varying (one estimated).
        netlist2 = Netlist()
        netlist2.add(
            "R1",
            self.gf.resistor_class("poly_p").resistor(
                w=ledare_units.um(1), l=ledare_units.um(5)
            ),
            a="a",
            b="b",
            body="vss",
        )
        netlist2.add(
            "R2",
            self.gf.resistor_class("poly_high").resistor(
                w=ledare_units.um(1), l=ledare_units.um(5)
            ),
            a="a",
            b="b",
            body="vss",
        )
        block2 = netlist2.build("cells", [inout("a"), inout("b"), ground("vss")])
        spice2 = _passive_spice(
            self.gf,
            block2.name,
            ("a", "b", "vss"),
            [
                _res_card(self.gf, "X0", "poly_high", "b.t0", "a.t0", "vss.t0", 5, 1.0),
                _res_card(self.gf, "X1", "poly_p", "a.t1", "b.t1", "vss.t1", 5, 1.0),
            ],
        )
        by_instance2 = {
            u.instance: (u.device, u.index, u.cell)
            for u in _units(
                spice2, block2.package, self.gf, (), estimated=["ppolyf_u_1k"]
            )
        }
        self.assertEqual(
            by_instance2,
            {"X0": ("R2", 0, "ppolyf_u_1k"), "X1": ("R1", 0, "ppolyf_u")},
        )

    def test_tied_end_dummies_of_either_kind_pooled_by_size(self) -> None:
        # Tied-end dummy capacitors: two of one size pooled, third of another separate.
        mim = self.gf.capacitor_class("mim")
        netlist = Netlist()
        netlist.add(
            "CD2",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="vss",
            b="vss",
        )
        netlist.add(
            "CD1",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="vss",
            b="vss",
        )
        netlist.add(
            "CD3",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(8)),
            a="vss",
            b="vss",
        )
        block = netlist.build("cap_dummies", [ground("vss")])
        spice = _passive_spice(
            self.gf,
            block.name,
            ("vss",),
            [
                _cap_card(self.gf, "X0", "vss.t0", "vss.t1", 5, 8),
                _cap_card(self.gf, "X1", "vss.t2", "vss.t3", 5, 5),
                _cap_card(self.gf, "X2", "vss.t4", "vss.t5", 5, 5),
            ],
        )
        by_instance = {
            u.instance: (u.device, u.index)
            for u in _units(spice, block.package, self.gf, ())
        }
        self.assertEqual(
            by_instance, {"X0": ("CD3", 0), "X1": ("CD1", 0), "X2": ("CD2", 0)}
        )

        # Tied-end dummy resistors, both variable-width (gf180mcuD) and fixed-width (sky130A).
        for pdk, cls_name, width_um in (
            (self.gf, "poly_p", 1.0),
            (self.sky, "poly_high", None),
        ):
            with self.subTest(pdk=pdk.name):
                r = pdk.resistor_class(cls_name).resistor(
                    l=ledare_units.um(5),
                    w=None if width_um is None else ledare_units.um(width_um),
                )
                rnet = Netlist()
                rnet.add("RD2", r, a="vss", b="vss", body="vss")
                rnet.add("RD1", r, a="vss", b="vss", body="vss")
                rblock = rnet.build("res_dummies", [ground("vss")])
                rspice = _passive_spice(
                    pdk,
                    rblock.name,
                    ("vss",),
                    [
                        _res_card(
                            pdk,
                            "X0",
                            cls_name,
                            "vss.t0",
                            "vss.t1",
                            "vss.t2",
                            5,
                            width_um,
                        ),
                        _res_card(
                            pdk,
                            "X1",
                            cls_name,
                            "vss.t3",
                            "vss.t4",
                            "vss.t5",
                            5,
                            width_um,
                        ),
                    ],
                )
                found = {
                    u.instance: (u.device, u.index)
                    for u in _units(rspice, rblock.package, pdk, ())
                }
                self.assertEqual(found, {"X0": ("RD1", 0), "X1": ("RD2", 0)})

    def test_child_capacitor_with_joined_ports_pooled_as_tied_end(self) -> None:
        cap = self.gf.capacitor_class("mim").capacitor(
            w=ledare_units.um(5), l=ledare_units.um(5)
        )
        child_net = Netlist()
        child_net.add("C", cap, a="p", b="q")
        child = child_net.build("leaf", [inout("p"), inout("q")])

        # `_devices` visits top-module devices ("CD") before child instances
        # ("A1/C"), whereas dealing sorts pool members by path ("A1/C" < "CD").
        parent_net = Netlist()
        parent_net.add("A1", child, p="vss", q="vss")
        parent_net.add("CD", cap, a="vss", b="vss")
        parent = parent_net.build("joined", [ground("vss")])

        spice = _passive_spice(
            self.gf,
            parent.name,
            ("vss",),
            [
                _cap_card(self.gf, "X0", "vss.t0", "vss.t1", 5, 5),
                _cap_card(self.gf, "X1", "vss.t2", "vss.t3", 5, 5),
            ],
        )
        found = _units(spice, parent.package, self.gf, ())
        cell = self.gf.capacitor_class("mim").descriptor.cell
        self.assertEqual(
            found,
            [
                Unit("X1", "CD", 0, cell),
                Unit("X0", "A1/C", 0, cell),
            ],
        )

    def test_passive_sizes_are_the_extractions_whole_nm(self) -> None:
        """A passive's size is the extraction's typed result's, in whole nm
        (`Device.size`, rounded half to even where the extraction measures
        it: ledare/toolbox/extraction/sizes_tests.rs), which must be the
        schematic's exact whole-nm size; a netlist of text gives none."""
        for pdk in (self.gf, self.sky):
            with self.subTest(pdk=pdk.name):
                cap_cls = pdk.capacitor_class("mim")
                spec = cap_cls.descriptor
                cell = spec.extracted_cell or spec.cell
                card = f"X0 top.t0 bot.t0 {cell}"
                netlist = Netlist()
                netlist.add(
                    "C1",
                    cap_cls.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
                    a="top",
                    b="bot",
                )
                block = netlist.build("exact", [inout("top"), inout("bot")])
                spice = _passive_spice(pdk, block.name, ("top", "bot"), [card])
                self.assertEqual(
                    places.units(
                        spice, block.package, pdk, (), (), {"X0": (5000, 5000)}
                    ),
                    [Unit("X0", "C1", 0, spec.cell)],
                )
                # A nanometre off in either dimension matches no candidate.
                with self.assertRaises(places.PlacesError) as raised:
                    places.units(
                        spice, block.package, pdk, (), (), {"X0": (5000, 5001)}
                    )
                joined = "\n".join(raised.exception.problems)
                self.assertIn("X0", joined)
                self.assertIn("5 by 5.001 um", joined)
                self.assertIn("5 by 5 um", joined)
                # A size not above 0, as another extraction tool's typed
                # result could give, is refused, as a missing one is.
                for refused in ((0, 0), (5000, 0), (-5000, 5000)):
                    with self.assertRaises(places.PlacesError) as raised:
                        places.units(spice, block.package, pdk, (), (), {"X0": refused})
                    self.assertEqual(
                        raised.exception.problems[0],
                        f"X0 ({spec.cell} on top bot) has a size of {refused[0]} by "
                        f"{refused[1]} nm in the extraction's typed result, where a "
                        "size is above 0",
                    )
                # Without the typed result's sizes, as of a netlist of text:
                # the card is refused, and its capacitor has no unit.
                with self.assertRaises(places.PlacesError) as raised:
                    places.units(spice, block.package, pdk, ())
                self.assertEqual(
                    raised.exception.problems,
                    [
                        f"X0 ({spec.cell} on top bot) has no size in the "
                        "extraction's typed result",
                        "C1 has 1 unit in the schematic, but 0 in the extracted "
                        f"netlist ({spec.cell} on top bot, 5 by 5 um)",
                    ],
                )

        # Exact whole-nm equality also holds for resistors, refusing a 5 nm
        # length drift even where LVS allows a resistor tolerance.
        res = self.gf.resistor_class("poly_p").resistor(
            w=ledare_units.um(1), l=ledare_units.um(5)
        )
        rnet = Netlist()
        rnet.add("R1", res, a="a", b="b", body="vss")
        rblock = rnet.build("res_exact", [inout("a"), inout("b"), ground("vss")])
        rspice = _passive_spice(
            self.gf,
            rblock.name,
            ("a", "b", "vss"),
            ["X0 a.t0 b.t0 vss.t0 ppolyf_u r_width=1u r_length=5.005u"],
        )
        with self.assertRaises(places.PlacesError) as raised_res:
            _units(rspice, rblock.package, self.gf, ())
        joined_res = "\n".join(raised_res.exception.problems)
        self.assertIn("X0", joined_res)
        self.assertIn("1 by 5.005 um", joined_res)
        self.assertIn("1 by 5 um", joined_res)

    def test_two_children_capacitors_on_same_parent_nets_pooled(self) -> None:
        cap = self.gf.capacitor_class("mim").capacitor(
            w=ledare_units.um(5), l=ledare_units.um(5)
        )
        child_net = Netlist()
        child_net.add("C", cap, a="top", b="bot")
        child = child_net.build("leaf", [inout("top"), inout("bot")])

        parent_net = Netlist()
        parent_net.add("X2", child, top="top", bot="b0")
        parent_net.add("X1", child, top="top", bot="b0")
        parent = parent_net.build("children", [inout("top"), inout("b0")])

        spice = _passive_spice(
            self.gf,
            parent.name,
            ("top", "b0"),
            [
                _cap_card(self.gf, "X10", "top.t0", "b0.t0", 5, 5),
                _cap_card(self.gf, "X11", "top.t1", "b0.t1", 5, 5),
            ],
        )
        found = _units(spice, parent.package, self.gf, ())
        by_instance = {u.instance: (u.device, u.index) for u in found}
        self.assertEqual(by_instance, {"X10": ("X1/C", 0), "X11": ("X2/C", 0)})

    def test_multipliers_three_and_one_interleaved_keep_deck_draws(self) -> None:
        """Two capacitors of multipliers 3 and 1 in one pool, their four cards
        in an interleaved order: each device's indices are dealt to one card,
        and the post-layout Monte Carlo deck deals the same set of draws as
        before layout."""
        for pdk, side in ((self.gf, 5), (self.sky, 2)):
            with self.subTest(pdk=pdk.name):
                mim = pdk.capacitor_class("mim")
                netlist = Netlist()
                netlist.add(
                    "C1",
                    mim.capacitor(
                        w=ledare_units.um(side), l=ledare_units.um(side), multiplier=3
                    ),
                    a="top",
                    b="vss",
                )
                netlist.add(
                    "C2",
                    mim.capacitor(
                        w=ledare_units.um(side), l=ledare_units.um(side), multiplier=1
                    ),
                    a="top",
                    b="vss",
                )
                schematic = netlist.build("pool", [inout("top"), ground("vss")])

                # Four cards in an order that interleaves C1 and C2's layout units.
                ext_name = f"{schematic.name}_extracted"
                cards = [
                    _cap_card(pdk, "X_c1_a", "top.t0", "vss.t0", side, side),
                    _cap_card(pdk, "X_c2", "top.t1", "vss.t1", side, side),
                    _cap_card(pdk, "X_c1_b", "top.t2", "vss.t2", side, side),
                    _cap_card(pdk, "X_c1_c", "top.t3", "vss.t3", side, side),
                ]
                wires = [
                    f"R{net}_{k} {net}.t{k} {net} 1"
                    for k in range(4)
                    for net in ("top", "vss")
                ]
                ext_text = (
                    "\n".join(
                        [
                            f".subckt {ext_name} top vss",
                            *cards,
                            *wires,
                            f".ends {ext_name}",
                        ]
                    )
                    + "\n"
                )
                parsed = external_spice.parse(
                    ext_name, ext_text, external_spice.vocabulary(pdk)
                )
                dealt_units = _units(parsed, schematic.package, pdk, ())
                self.assertEqual(
                    [(u.instance, u.device, u.index) for u in dealt_units],
                    [
                        ("X_c1_a", "C1", 0),
                        ("X_c2", "C1", 1),
                        ("X_c1_b", "C1", 2),
                        ("X_c1_c", "C2", 0),
                    ],
                )

                # Build schematic and post-layout testbenches and check deck draws.
                def make_bench(dut: Block) -> Block:
                    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
                    bench.add("VIN", parts.vsource(1.0), p="in", n="gnd")
                    bench.add("RS", parts.resistor(1e4), a="in", b="top")
                    bench.add("DUT", dut, top="top", vss="gnd")
                    return bench.build("bench", [ground("gnd")])

                pre_bench = make_bench(schematic)
                before_ids = {
                    unit
                    for draw in netlister_testing.dealt(pre_bench.package, pdk)
                    for unit in draw
                }
                mm_params = {
                    c.cell: [
                        *c.parameters,
                        *([c.added.parameter] if c.HasField("added") else []),
                    ]
                    for c in pdk_lib.simulation_of(pdk).mismatch_cells
                }
                after_ids = {
                    f"DUT/{u.device}#{u.index}:{param}"
                    for u in dealt_units
                    for param in mm_params[u.cell]
                }
                self.assertEqual(before_ids, after_ids)

                ext_module = circuit_pb2.Module(
                    name=ext_name,
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    ports=schematic.module.ports,
                    external_spice=circuit_pb2.ExternalSpice(
                        subckt=ext_name, spice=ext_text
                    ),
                )
                extracted = Block(
                    circuit_pb2.Package(top=ext_name, modules=[ext_module]),
                    schematic=schematic,
                    units=Units(lambda: dealt_units),
                    stress_scale=(
                        0.0
                        if pdk_lib.simulation_of(pdk).HasField("stress_subcircuits")
                        else None
                    ),
                )
                post_bench = make_bench(extracted)
                cond = Condition(pdk=pdk, sample=1, mismatch=True)
                (pre_planned,) = compiled(
                    fixture_proto(pre_bench),
                    [simulation_proto(Simulation(analyses=(Op(),)))],
                    cond,
                    session_seeds=(1,),
                )
                (post_planned,) = compiled(
                    fixture_proto(post_bench),
                    [simulation_proto(Simulation(analyses=(Op(),)))],
                    cond,
                    session_seeds=(1,),
                )
                pre_draws = _alterparams(pre_planned.request.deck)
                post_draws = _alterparams(post_planned.request.deck)
                self.assertEqual(len(pre_draws), 2)
                self.assertEqual(len(post_draws), 4)
                # Pre-layout C1 (m=3) is the sum of its three unit draws over sqrt(3);
                # C2 (m=1) is its single unit draw.
                c1_from_post = (
                    post_draws["ledare_mm_0"]
                    + post_draws["ledare_mm_1"]
                    + post_draws["ledare_mm_2"]
                ) / math.sqrt(3)
                self.assertAlmostEqual(
                    c1_from_post, pre_draws["ledare_mm_0"], places=10
                )
                self.assertAlmostEqual(
                    post_draws["ledare_mm_3"], pre_draws["ledare_mm_1"], places=10
                )

    def test_pool_count_mismatch_is_one_error_naming_pool(self) -> None:
        mim = self.gf.capacitor_class("mim")
        netlist = Netlist()
        netlist.add(
            "C1",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5), multiplier=3),
            a="top",
            b="bot",
        )
        netlist.add(
            "C2",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5), multiplier=1),
            a="top",
            b="bot",
        )
        block = netlist.build("pool", [inout("top"), inout("bot")])

        # Too few cards (3 instead of 4): one error naming the pool.
        few = _passive_spice(
            self.gf,
            block.name,
            ("top", "bot"),
            [_cap_card(self.gf, f"X{k}", "top.t0", "bot.t0", 5, 5) for k in range(3)],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(few, block.package, self.gf, ())
        self.assertEqual(len(caught.exception.problems), 1)
        self.assertIn("C1, C2", caught.exception.problems[0])
        self.assertIn("4 units", caught.exception.problems[0])
        self.assertIn("3 in the extracted netlist", caught.exception.problems[0])

        # Too many cards (5 instead of 4): one error naming the pool.
        many = _passive_spice(
            self.gf,
            block.name,
            ("top", "bot"),
            [_cap_card(self.gf, f"X{k}", "top.t0", "bot.t0", 5, 5) for k in range(5)],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(many, block.package, self.gf, ())
        self.assertEqual(len(caught.exception.problems), 1)
        self.assertIn("C1, C2", caught.exception.problems[0])
        self.assertIn("4 units", caught.exception.problems[0])
        self.assertIn("5 in the extracted netlist", caught.exception.problems[0])

        # Empty pool where another pool on the same flat nets of another size has its cards.
        sized_net = Netlist()
        sized_net.add(
            "C1",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="top",
            b="bot",
        )
        sized_net.add(
            "C2",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(8)),
            a="top",
            b="bot",
        )
        sized_block = sized_net.build("sized", [inout("top"), inout("bot")])
        only_first = _passive_spice(
            self.gf,
            sized_block.name,
            ("top", "bot"),
            [_cap_card(self.gf, "X0", "top.t0", "bot.t0", 5, 5)],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(only_first, sized_block.package, self.gf, ())
        self.assertEqual(len(caught.exception.problems), 1)
        self.assertIn("C2", caught.exception.problems[0])
        self.assertIn("0 in the extracted netlist", caught.exception.problems[0])

        # Empty pool where another pool on the same flat nets the other way round has its cards.
        flip_net = Netlist()
        flip_net.add(
            "C1",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="top",
            b="bot",
        )
        flip_net.add(
            "C2",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="bot",
            b="top",
        )
        flip_block = flip_net.build("flip", [inout("top"), inout("bot")])
        only_forward = _passive_spice(
            self.gf,
            flip_block.name,
            ("top", "bot"),
            [_cap_card(self.gf, "X0", "top.t0", "bot.t0", 5, 5)],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(only_forward, flip_block.package, self.gf, ())
        self.assertEqual(len(caught.exception.problems), 1)
        self.assertIn("C2", caught.exception.problems[0])
        self.assertIn("0 in the extracted netlist", caught.exception.problems[0])

    def test_missing_or_unmatched_size_and_passthrough_cards(self) -> None:
        mim = self.gf.capacitor_class("mim")
        netlist = Netlist()
        netlist.add(
            "C1",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="top",
            b="bot",
        )
        netlist.add(
            "C2",
            mim.capacitor(w=ledare_units.um(5), l=ledare_units.um(8)),
            a="top",
            b="bot",
        )
        block = netlist.build("caps", [inout("top"), inout("bot")])
        cap_cell = mim.descriptor.extracted_cell

        # Missing width, missing length, missing both, of which the
        # extraction gives no size: each refused by card name.
        for card in (
            f"X0 top.t0 bot.t0 {cap_cell} c_length=5u",
            f"X1 top.t0 bot.t0 {cap_cell} c_width=5u",
            f"X2 top.t0 bot.t0 {cap_cell}",
        ):
            with self.subTest(card=card):
                spice = _passive_spice(self.gf, block.name, ("top", "bot"), [card])
                with self.assertRaises(places.PlacesError) as caught:
                    _units(spice, block.package, self.gf, ())
                name = card.split()[0]
                self.assertTrue(
                    any(
                        name in p and "has no size" in p
                        for p in caught.exception.problems
                    ),
                    caught.exception.problems,
                )

        # Fixed-width sky130A resistor missing its length parameter: refused by card name.
        sky_res = Netlist()
        sky_res.add(
            "R1",
            self.sky.resistor_class("poly_high").resistor(l=ledare_units.um(5)),
            a="a",
            b="b",
            body="vss",
        )
        sky_res_block = sky_res.build(
            "sky_res", [inout("a"), inout("b"), ground("vss")]
        )
        no_len = _passive_spice(
            self.sky,
            sky_res_block.name,
            ("a", "b", "vss"),
            ["X7 a.t0 b.t0 vss.t0 sky130_fd_pr__res_high_po_0p35"],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(no_len, sky_res_block.package, self.sky, ())
        self.assertTrue(
            any("X7" in p and "has no size" in p for p in caught.exception.problems),
            caught.exception.problems,
        )

        # Card of no candidate's size: refused naming the card and the sizes.
        wrong_size = _passive_spice(
            self.gf,
            block.name,
            ("top", "bot"),
            [
                _cap_card(self.gf, "X0", "top.t0", "bot.t0", 5, 5),
                _cap_card(self.gf, "X9", "top.t1", "bot.t1", 5, 6),
            ],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(wrong_size, block.package, self.gf, ())
        self.assertTrue(
            any(
                "X9" in p and "5 by 6 um" in p and "5 by 5 um" in p and "5 by 8 um" in p
                for p in caught.exception.problems
            ),
            caught.exception.problems,
        )

        # Extra capacitor card with plates reversed beside valid cards: refused by card name.
        reversed_extra = _passive_spice(
            self.gf,
            block.name,
            ("top", "bot"),
            [
                _cap_card(self.gf, "X0", "top.t0", "bot.t0", 5, 5),
                _cap_card(self.gf, "X1", "top.t1", "bot.t1", 5, 8),
                _cap_card(self.gf, "X8", "bot.t2", "top.t2", 5, 5),
            ],
        )
        with self.assertRaises(places.PlacesError) as caught:
            _units(reversed_extra, block.package, self.gf, ())
        self.assertTrue(
            any("X8" in p and "opposite order" in p for p in caught.exception.problems),
            caught.exception.problems,
        )

        # Card that no schematic device's key matches: left to the names check.
        unmatched = _passive_spice(
            self.gf,
            block.name,
            ("top", "bot"),
            [
                _cap_card(self.gf, "X0", "top.t0", "bot.t0", 5, 5),
                _cap_card(self.gf, "X1", "top.t1", "bot.t1", 5, 8),
                _cap_card(self.gf, "X99", "other1", "other2", 5, 5),
            ],
        )
        found = _units(unmatched, block.package, self.gf, ())
        self.assertEqual(
            {u.instance: u.device for u in found}, {"X0": "C1", "X1": "C2"}
        )

        # Cell that doesn't vary (ppolyf_u_1k on gf180mcuD without `estimated`):
        # left out even in parallel and without size parameters.
        non_varying_net = Netlist()
        r = self.gf.resistor_class("poly_high").resistor(
            w=ledare_units.um(1), l=ledare_units.um(5)
        )
        non_varying_net.add("R1", r, a="a", b="b", body="vss")
        non_varying_net.add("R2", r, a="a", b="b", body="vss")
        non_varying = non_varying_net.build(
            "non_varying", [inout("a"), inout("b"), ground("vss")]
        )
        non_varying_spice = _passive_spice(
            self.gf,
            non_varying.name,
            ("a", "b", "vss"),
            [
                "X0 a.t0 b.t0 vss.t0 ppolyf_u_1k",
                "X1 a.t1 b.t1 vss.t1 ppolyf_u_1k",
            ],
        )
        self.assertEqual(
            _units(non_varying_spice, non_varying.package, self.gf, ()), []
        )


if __name__ == "__main__":
    unittest.main()
