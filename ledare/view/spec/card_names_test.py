# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The spec view's card names (fill.rs, `card`) held to the netlister's: a
circuit of one device of each kind, a diode of each diode class, on each
PDK and on one whose MOSFETs are models, netlisted by the netlister itself,
each card that it writes the one by which the view names the device
(card_names.rs, the view's own rule)."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, simulation_pb2
from ledare.pdk import simulation as simulation_lib
from ledare.pdk import testing as pdk_testing
from ledare.toolbox.ngspice.compile import netlister_testing


def _binary() -> Path:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(os.environ["CARD_NAMES"])
    assert located is not None
    return Path(located)


def _pdks() -> list[tuple[str, pdk_lib.Pdk]]:
    """Each PDK, and SKY130's with its MOSFETs as models, not subcircuits."""
    found = [(name, pdk_testing.load(name)) for name in ("sky130A", "gf180mcuD")]
    models = simulation_pb2.Simulation()
    models.CopyFrom(simulation_lib.simulation_of(found[0][1]))
    models.mosfet_form = simulation_pb2.Simulation.MODEL
    return [
        *found,
        (
            "sky130A of models",
            simulation_lib.with_simulation(found[0][1].descriptor, models),
        ),
    ]


def _block(pdk: pdk_pb2.Pdk) -> circuit_pb2.Module:
    """A block of a MOSFET, a resistor, a capacitor and a diode of each of
    `pdk`'s diode classes."""
    core = pdk.device_classes[0]
    devices = [
        circuit_pb2.Device(
            name="M1",
            mosfet=circuit_pb2.Mosfet(
                d="a",
                g="b",
                s="vss",
                b="vss",
                cell=core.nmos.cell,
                device_class=core.name,
                polarity=circuit_pb2.NMOS,
                finger_width_nm=max(core.nmos.min_finger_width_nm, 1000),
                length_nm=core.nmos.min_length_nm,
                fingers=1,
                multiplier=1,
            ),
        ),
        circuit_pb2.Device(
            name="RP1",
            pdk_resistor=circuit_pb2.PdkResistor(
                a="a",
                b="b",
                body="vss",
                cell=pdk.resistor_classes[0].cell,
                width_nm=pdk.resistor_classes[0].fixed_width_nm or 1000,
                length_nm=5000,
                multiplier=1,
            ),
        ),
        circuit_pb2.Device(
            name="CP1",
            pdk_capacitor=circuit_pb2.PdkCapacitor(
                a="b",
                b="vss",
                cell=pdk.capacitor_classes[0].cell,
                width_nm=5000,
                length_nm=5000,
                multiplier=1,
            ),
        ),
    ]
    for i, diode in enumerate(pdk.diode_classes):
        devices.append(
            circuit_pb2.Device(
                name=f"D{i}",
                pdk_diode=circuit_pb2.PdkDiode(
                    a="vss", c="a", cell=diode.cell, width_nm=2000, length_nm=1000
                ),
            )
        )
    return circuit_pb2.Module(
        name="block",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name=net) for net in ("a", "b", "vss")],
        netlist=circuit_pb2.Netlist(nets=["a", "b", "vss"], devices=devices),
    )


def _package(pdk: pdk_pb2.Pdk) -> circuit_pb2.Package:
    """The block in a testbench of each ideal element that the netlister
    writes."""
    value = circuit_pb2.SourceValue(dc=1.0)
    bench = circuit_pb2.Module(
        name="bench",
        kind=circuit_pb2.Module.TESTBENCH,
        ports=[circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)],
        netlist=circuit_pb2.Netlist(
            nets=["a", "b", "gnd"],
            instances=[
                circuit_pb2.Instance(
                    name="dut",
                    module="block",
                    connections=[
                        circuit_pb2.Connection(port="a", net="a"),
                        circuit_pb2.Connection(port="b", net="b"),
                        circuit_pb2.Connection(port="vss", net="gnd"),
                    ],
                )
            ],
            devices=[
                circuit_pb2.Device(
                    name="R1",
                    ideal_resistor=circuit_pb2.IdealResistor(a="a", b="gnd", ohms=1e3),
                ),
                circuit_pb2.Device(
                    name="C1",
                    ideal_capacitor=circuit_pb2.IdealCapacitor(
                        a="a", b="gnd", farads=1e-12
                    ),
                ),
                circuit_pb2.Device(
                    name="L1",
                    ideal_inductor=circuit_pb2.IdealInductor(
                        a="a", b="b", henries=1e-9
                    ),
                ),
                circuit_pb2.Device(
                    name="V1",
                    voltage_source=circuit_pb2.VoltageSource(
                        p="a", n="gnd", value=value
                    ),
                ),
                circuit_pb2.Device(
                    name="I1",
                    current_source=circuit_pb2.CurrentSource(
                        p="b", n="gnd", value=value
                    ),
                ),
                circuit_pb2.Device(
                    name="E1",
                    vcvs=circuit_pb2.Vcvs(p="b", n="gnd", cp="a", cn="gnd", gain=2.0),
                ),
                circuit_pb2.Device(
                    name="G1",
                    vccs=circuit_pb2.Vccs(
                        p="b", n="gnd", cp="a", cn="gnd", siemens=1e-3
                    ),
                ),
                circuit_pb2.Device(
                    name="S1",
                    switch=circuit_pb2.Switch(
                        a="a",
                        b="b",
                        cp="a",
                        cn="gnd",
                        on=1e3,
                        off=1e12,
                        threshold=0.5,
                        width=0.1,
                    ),
                ),
            ],
        ),
    )
    return circuit_pb2.Package(top="bench", modules=[_block(pdk), bench])


def _written(spice: str) -> dict[str, list[str]]:
    """The cards that `spice` writes, by module: each element line's first
    word, a subcircuit's between its `.subckt` and `.ends`, the testbench's
    after its comment."""
    found: dict[str, list[str]] = {}
    current: list[str] | None = None
    for line in spice.splitlines():
        words = line.split()
        if not words:
            continue
        if words[0] == ".subckt":
            current = found.setdefault(words[1], [])
        elif words[0] == ".ends":
            current = None
        elif words[:2] == ["*", "testbench"]:
            current = found.setdefault(words[2], [])
        elif current is not None and not words[0].startswith(("*", "+", ".")):
            current.append(words[0])
    return found


def _named(package: circuit_pb2.Package, pdk: pdk_lib.Pdk) -> dict[str, list[str]]:
    """The cards by which the view names each device, by module, as the
    view's rule gives them (card_names.rs)."""
    with tempfile.TemporaryDirectory() as directory:
        circuit = Path(directory) / "circuit.binpb"
        circuit.write_bytes(package.SerializeToString())
        descriptor = Path(directory) / "pdk.binpb"
        descriptor.write_bytes(pdk.descriptor.SerializeToString())
        simulation = Path(directory) / "simulation.binpb"
        simulation.write_bytes(simulation_lib.simulation_of(pdk).SerializeToString())
        done = subprocess.run(
            [
                str(_binary()),
                f"--circuit={circuit}",
                f"--pdk={descriptor}",
                f"--simulation={simulation}",
            ],
            capture_output=True,
            text=True,
            check=True,
        )
    found: dict[str, list[str]] = {}
    for line in done.stdout.splitlines():
        module, _, card = line.split()
        found.setdefault(module, []).append(card)
    return found


class CardNamesTest(unittest.TestCase):
    def test_every_kind_is_named_as_the_netlister_writes_it(self) -> None:
        for name, pdk in _pdks():
            package = _package(pdk.descriptor)
            written = _written(netlister_testing.circuit(package, pdk))
            named = _named(package, pdk)
            with self.subTest(pdk=name):
                for module in package.modules:
                    # The instances' cards are the netlister's alone, and so
                    # are the resistor and the source of each switch's
                    # control, which are no device's cards.
                    own = {"X" + i.name for i in module.netlist.instances} | {
                        f"{letter}{d.name}#control"
                        for d in module.netlist.devices
                        if d.WhichOneof("kind") == "switch"
                        for letter in "RG"
                    }
                    self.assertEqual(
                        sorted(named[module.name]),
                        sorted(c for c in written[module.name] if c not in own),
                    )
                    if module.name == "bench":
                        self.assertIn("RS1#control", written[module.name])
                        self.assertIn("GS1#control", written[module.name])

    def test_the_circuit_holds_every_kind_and_both_forms_of_each_letter(self) -> None:
        """A kind that the circuit format adds fails here until it is held
        to the netlister; and each PDK form's letter is seen: SKY130's
        MOSFETs and diodes as subcircuits, GF180MCU's diodes as models, and
        MOSFETs as models."""
        device = circuit_pb2.Device.DESCRIPTOR
        assert device is not None
        kinds = {field.name for field in device.oneofs_by_name["kind"].fields}
        cards: set[str] = set()
        for _, pdk in _pdks():
            package = _package(pdk.descriptor)
            held = {
                d.WhichOneof("kind") for m in package.modules for d in m.netlist.devices
            }
            self.assertEqual(held, kinds)
            for found in _named(package, pdk).values():
                cards.update(found)
        for card in ("XM1", "MM1", "XD0", "DD0", "XRP1", "XCP1"):
            self.assertIn(card, cards)
        for card in ("RR1", "CC1", "LL1", "VV1", "II1", "EE1", "GG1", "BS1"):
            self.assertIn(card, cards)


if __name__ == "__main__":
    unittest.main()
