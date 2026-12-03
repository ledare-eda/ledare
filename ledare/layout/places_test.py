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

import tempfile
import unittest
from collections import Counter, defaultdict
from collections.abc import Callable, Sequence
from pathlib import Path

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
    inp,
    out,
)
from ledare.sim import kernel
from ledare.sim.gradient import Place
from ledare.spec.conditions import nominal
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto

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
    return external_spice.parse(
        "pair", spice, external_spice.vocabulary(pdk.descriptor)
    )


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
        found = places.units(parsed, self.block.package, self.pdk, extracted)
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
        again = places.units(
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
            "X24 outp.t5 outn.t5 sky130_fd_pr__cap_mim_m3_1 l=2 w=2",
        ]
        text = "\n".join([*spice[:-1], *passives, spice[-1]])
        found = places.units(_parsed(pdk, text), block.package, pdk, fingers)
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
            places.units(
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
        sample then deals them (ledare/pdk/gf180mcuD_estimates.txtpb),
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
            "X24 outp.t5 outn.t5 cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
        ]
        text = "\n".join([*spice[:-1], *passives, spice[-1]])
        parsed = _parsed(pdk, text)
        estimated = places.units(parsed, block.package, pdk, fingers, ["ppolyf_u_1k"])
        by_instance = {u.instance: (u.device, u.index, u.cell) for u in estimated}
        self.assertEqual(by_instance["X20"], ("R1", 0, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X22"], ("R1", 1, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X21"], ("R2", 0, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X23"], ("R2", 1, "ppolyf_u_1k"))
        self.assertEqual(by_instance["X24"], ("C1", 0, "cap_mim_2f0fF"))
        plain = places.units(parsed, block.package, pdk, fingers)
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


if __name__ == "__main__":
    unittest.main()
