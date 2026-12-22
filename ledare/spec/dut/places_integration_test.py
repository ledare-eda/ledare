# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end integration tests of `//ledare/spec/dut:block_under_test`'s
places and units with the deck compiler and ngspice:

- A captured ngspice operating-point listing names each MOSFET finger of an
  extracted differential pair by its card's path (`m.xdut.x7.m0`), which joins
  through the Rust program's `Annotated.places` back to the schematic devices
  (four fingers each for M0, M1, and M2).
- Two parallel MIM capacitors of multipliers 3 and 1 interleaved across four
  extracted cards receive their `Annotated.units` from `block_under_test` on
  both PDKs, and the compiled post-layout Monte Carlo deck deals the same draws
  as before layout (the m=3 schematic draw equals the sum of its three extracted
  unit draws divided by sqrt(3), and the m=1 draw matches directly).
"""

from __future__ import annotations

import math
import re
import unittest
from collections import Counter
from pathlib import Path

from ledare import units as ledare_units
from ledare.circuit import circuit_pb2, extraction_testing
from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.fingers import fingers
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.parameters_pb2 import NoParameters, NoRequirements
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
)
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim import session_testing
from ledare.sim.mismatch import Unit, Units
from ledare.spec.conditions import Condition, nominal
from ledare.spec.dut import program
from ledare.spec.measurements.framework.measured import alone, compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import netlister_testing

_TESTDATA = Path(__file__).resolve().parent / "testdata"
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_GDS_SHA256 = "0" * 64

# A differential pair, M1 and M2, of 4 fingers each, and its tail M0.
pair = schematic_script(
    "pair",
    """
    ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("tail"), b = net("vss"), w = 4000, l = 500, fingers = 4)
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("tail"), b = net("vss"), w = 4000, l = 500, fingers = 4)
    nmos("M0", "core", d = net("tail"), g = net("bias"), s = net("vss"), b = net("vss"), w = 4000, l = 500, fingers = 4)
    intents([symmetric(part("M1"), part("M2")), parasitic_symmetry()])
    """,
    module=__name__,
)


def _cap_card(
    pdk: Pdk, instance: str, top: str, bottom: str, w_um: float, l_um: float
) -> str:
    """An extracted MIM capacitor card in `pdk`'s syntax."""
    cap = pdk.capacitor_class("mim").descriptor
    cell = cap.extracted_cell or cap.cell
    suffix = "u" if simulation_lib.cards_of(pdk).length_unit_m == 1 else ""
    return (
        f"{instance} {top} {bottom} {cell} "
        f"{cap.spice.width}={w_um:g}{suffix} {cap.spice.length}={l_um:g}{suffix}"
    )


def _alterparams(deck: str) -> dict[str, float]:
    """The first seed's `alterparam ledare_mm_<n>=<value>` lines in `deck`."""
    found: dict[str, float] = {}
    for line in deck.splitlines():
        match = re.fullmatch(r"alterparam (ledare_mm_\d+)=([-+0-9.eE]+)", line.strip())
        if match is not None and match.group(1) not in found:
            found[match.group(1)] = float(match.group(2))
    return found


def _passing_lvs(cell: str) -> lvs_report_pb2.LvsReport:
    return lvs_report_pb2.LvsReport(
        cell=cell,
        netlists_match=True,
        properties_match=True,
        result="Circuits match uniquely.",
        gds_sha256=_GDS_SHA256,
    )


class PlacesIntegrationTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gf = pdk_testing.load("gf180mcuD")
        self.sky = pdk_testing.load("sky130A")

    def test_a_captured_listing_finds_each_schematic_devices_fingers(self) -> None:
        """The capture of the operating point lists each MOSFET of an extracted
        block by the path of its card, `m.xdut.x7.m0` for card X7, which
        `block_under_test`'s `Annotated.places` maps back to its schematic
        device: of the pair's three devices of four fingers each, each listed
        MOSFET is a finger of one, and each device has its four."""
        block = pair(NoParameters(), self.gf)
        placed = placed_rows_testing.stick_placed(
            block,
            self.gf,
            label="//ledare/spec/dut:places_plain",
            descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
            path=_TESTDATA / "places_plain.stk",
            name="places_plain.stk",
            parameters=CaseParameters(),
        )
        cell = placed_rows_testing.cell_of_placed(block, placed)
        library = cell.library(self.gf.name)

        mosfets = {d.name: d.mosfet for d in block.module.netlist.devices}
        mosfets |= {d.name: d.mosfet for d in cell.dummies}
        header_lines = [f"* ledare: extracted from the GDS with sha256 {_GDS_SHA256}"]
        device_lines: list[str] = []
        found = fingers(cell, block.package, self.gf.descriptor.layout)
        for index, finger in enumerate(found):
            card_name = f"X{index}"
            header_lines.append(
                f"* ledare: device {card_name} at {finger.channel.x0} {finger.channel.y0}"
            )
            m = mosfets[finger.device]
            nodes = " ".join(f"{net}.t{index}" for net in (m.d, m.g, m.s, m.b))
            device_lines.append(f"{card_name} {nodes} {m.cell} w=1e-06 l=5e-07")

        nodes_set = sorted(
            {node for card in device_lines for node in card.split()[1:5]}
        )
        wires = [
            f"R{k} {node} {node.rsplit('.', 1)[0]} 10"
            for k, node in enumerate(nodes_set)
        ]
        ports = [port.name for port in block.module.ports]
        spice_text = "\n".join(
            [
                *header_lines,
                f".subckt {block.name} {' '.join(ports)}",
                *device_lines,
                *wires,
                f".ends {block.name}",
            ]
        )
        extraction = extraction_testing.extraction(spice_text, self.gf, ports=ports)

        built = program.block_under_test(
            label="//ledare/spec/dut:pair",
            parameters=NoParameters(),
            requirements=NoRequirements(),
            pdk=self.gf,
            schematic=block,
            extraction=extraction,
            lvs=_passing_lvs(block.name),
            cells=library,
            area=False,
            coupling=False,
            cases=False,
            stress_scale=0.0,
        )
        found = built.dut.annotated[0].places.places
        extracted_block = Block(
            built.dut.testbench,
            schematic=block,
            stress_scale=0.0,
        )
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        for net, volts in (("vdd", 3.3), ("inp", 1.2), ("inn", 1.2), ("bias", 0.9)):
            bench.add(f"V{net}", parts.vsource(volts), p=net, n="gnd")
        for net in ("outn", "outp"):
            bench.add(f"R{net}", parts.resistor(1e4), a="vdd", b=net)
        bench.add(
            "DUT",
            extracted_block,
            **({p.name: p.name for p in block.module.ports} | {"vss": "gnd"}),
        )
        (condition,) = nominal.resolve(self.gf)
        (planned,) = compiled(
            fixture_proto(bench.build("bench", [ground("gnd")])),
            [simulation_proto(Simulation(analyses=(Op(),)))],
            condition,
        )
        ran = session_testing.ran(
            alone(planned, self.gf).request, pdk_lib.models_root(self.gf)
        )
        self.assertEqual(ran.status, 0, ran.stdout + ran.stderr)
        listing = ran.outputs["0_devices.show"]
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

    def test_multipliers_three_and_one_interleaved_keep_deck_draws(self) -> None:
        """Two capacitors of multipliers 3 and 1 in one pool, their four cards
        in an interleaved order: `block_under_test` deals each device's indices
        to one card, and the post-layout Monte Carlo deck deals the same draws
        as before layout on both PDKs."""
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
                            f"* ledare: extracted from the GDS with sha256 {_GDS_SHA256}",
                            f".subckt {schematic.name} top vss",
                            *cards,
                            *wires,
                            f".ends {schematic.name}",
                        ]
                    )
                    + "\n"
                )
                extraction = extraction_testing.extraction(
                    ext_text, pdk, ports=["top", "vss"]
                )
                side_nm = side * 1000
                for card in extraction.cards:
                    if card.WhichOneof("element") == "device":
                        card.device.size.width_nm = side_nm
                        card.device.size.length_nm = side_nm

                # Minimal non-empty cell library so `block_under_test` runs the
                # post-layout places/units pass on the passive-only cell.
                dummy_cell = cell_pb2.Cell(name=schematic.name)
                shape = dummy_cell.geometry.shapes.add(layer="metal1")
                shape.rect.x0 = 0
                shape.rect.y0 = 0
                shape.rect.x1 = 1000
                shape.rect.y1 = 1000
                library = cell_pb2.Library(top=schematic.name, cells=[dummy_cell])

                built = program.block_under_test(
                    label="//ledare/spec/dut:pool",
                    parameters=NoParameters(),
                    requirements=NoRequirements(),
                    pdk=pdk,
                    schematic=schematic,
                    extraction=extraction,
                    lvs=_passing_lvs(schematic.name),
                    cells=library,
                    area=False,
                    coupling=False,
                    cases=False,
                )
                dealt_units = [
                    Unit(
                        instance=u.instance,
                        device=u.device,
                        cell=u.cell,
                        index=u.index,
                    )
                    for u in built.dut.annotated[0].units.units
                ]
                self.assertEqual(
                    [(u.instance, u.device, u.index) for u in dealt_units],
                    [
                        ("X_c1_a", "C1", 0),
                        ("X_c2", "C1", 1),
                        ("X_c1_b", "C1", 2),
                        ("X_c1_c", "C2", 0),
                    ],
                )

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
                    for c in simulation_lib.simulation_of(pdk).mismatch_cells
                }
                after_ids = {
                    f"DUT/{u.device}#{u.index}:{param}"
                    for u in dealt_units
                    for param in mm_params[u.cell]
                }
                self.assertEqual(before_ids, after_ids)

                extracted = Block(
                    built.dut.testbench,
                    schematic=schematic,
                    units=Units(lambda: dealt_units),
                    stress_scale=(
                        0.0
                        if simulation_lib.simulation_of(pdk).HasField(
                            "stress_subcircuits"
                        )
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
                pre_draws = _alterparams(alone(pre_planned, pdk).request.deck)
                post_draws = _alterparams(alone(post_planned, pdk).request.deck)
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


if __name__ == "__main__":
    unittest.main()
