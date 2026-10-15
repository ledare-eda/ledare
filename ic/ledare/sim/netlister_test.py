"""Tests for the SPICE netlister."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sim import netlister


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(path)
    assert located is not None
    return Path(located)


def _inverter() -> circuit_pb2.Package:
    text = _runfile("_main/ic/ledare/circuit/testdata/inverter.textproto").read_text()
    return text_format.Parse(text, circuit_pb2.Package())


def _passives(pdk: pdk_pb2.Pdk, multiplier: int) -> str:
    """The subcircuit lines of a resistor R and a capacitor C of `pdk`'s
    first classes, 1 um wide and 5 um long, each `multiplier` times."""
    resistor = circuit_pb2.PdkResistor(
        a="a",
        b="b",
        body="vss",
        cell=pdk.resistor_classes[0].cell,
        width_nm=pdk.resistor_classes[0].fixed_width_nm or 1000,
        length_nm=5000,
        multiplier=multiplier,
    )
    capacitor = circuit_pb2.PdkCapacitor(
        a="b",
        b="vss",
        cell=pdk.capacitor_classes[0].cell,
        width_nm=5000,
        length_nm=5000,
        multiplier=multiplier,
    )
    module = circuit_pb2.Module(
        name="passives",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name=net) for net in ("a", "b", "vss")],
        netlist=circuit_pb2.Netlist(
            nets=["a", "b", "vss"],
            devices=[
                circuit_pb2.Device(name="R", pdk_resistor=resistor),
                circuit_pb2.Device(name="C", pdk_capacitor=capacitor),
            ],
        ),
    )
    package = circuit_pb2.Package(top="passives", modules=[module])
    return netlister.subcircuits(package, pdk)


class NetlisterTest(unittest.TestCase):
    def test_golden_sky130(self) -> None:
        expected = _runfile("_main/ic/ledare/sim/testdata/inverter_sky130.spice")
        spice = netlister.circuit(_inverter(), pdk_lib.load("sky130A").descriptor)
        self.assertEqual(spice, expected.read_text())

    def test_gf180_uses_meters(self) -> None:
        spice = netlister.circuit(_inverter(), pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn(
            "XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42u l=0.15u nf=1 m=1 "
            "ad=0.1848p pd=1.72u as=0.1848p ps=1.72u par=1",
            spice,
        )

    def test_model_form(self) -> None:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_lib.load("gf180mcuD").descriptor)
        descriptor.simulation.mosfet_form = descriptor.simulation.MODEL
        spice = netlister.circuit(_inverter(), descriptor)
        self.assertIn("MMN y a vss vss", spice)

    def test_fingers(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        mn = next(d for d in module.netlist.devices if d.name == "MN")
        mn.mosfet.fingers = 4
        mn.mosfet.multiplier = 2
        # GF180MCU: total width with nf.
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("w=1.68u l=0.15u nf=4 m=2 ", spice)
        self.assertIn(" par=2", spice)
        # SKY130: fingers as parallel devices.
        spice = netlister.circuit(package, pdk_lib.load("sky130A").descriptor)
        self.assertIn("w=0.42 l=0.15 nf=1 m=8 ", spice)
        self.assertIn(" mult=8", spice)

    def test_source_and_drain(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        mn = next(d for d in module.netlist.devices if d.name == "MN")
        mn.mosfet.fingers = 4
        mn.mosfet.multiplier = 2
        # The eight gates share one row of nine regions, which the two
        # devices share: the source has both ends and three shared regions,
        # the drain four shared regions.
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("nf=4 m=2 ad=0.4368p pd=3.76u as=0.5124p ps=4.54u par=2", spice)
        # SKY130: per finger.
        spice = netlister.circuit(package, pdk_lib.load("sky130A").descriptor)
        self.assertIn("nf=1 m=8 ad=0.0588 pd=0.7 as=0.071925 ps=0.868 mult=8", spice)

    def test_multipliers_share_diffusion(self) -> None:
        """Layouts draw a device's multipliers in one row, like its fingers,
        so the junctions of four fingers twice are those of eight."""
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        mn = next(d for d in module.netlist.devices if d.name == "MN")
        mn.mosfet.fingers = 8
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("nf=8 m=1 ad=0.8736p pd=7.52u as=1.0248p ps=9.08u par=1", spice)

    def test_odd_fingers_end_in_a_drain(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        mn = next(d for d in module.netlist.devices if d.name == "MN")
        mn.mosfet.fingers = 3
        mn.mosfet.length_nm = 300
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("ad=0.4032p pd=3.6u as=0.4032p ps=3.6u", spice)

    def test_passives_are_written_as_the_pdk_symbols_write_them(self) -> None:
        # Parallel devices are m; SKY130's resistor has no w, and GF180MCU's
        # MIM capacitor is spelt as its LVS setup expects.
        spice = _passives(pdk_lib.load("gf180mcuD").descriptor, 2)
        self.assertIn("XR a b vss ppolyf_u_1k r_width=1u r_length=5u m=2\n", spice)
        self.assertIn("XC b vss cap_mim_2f0fF c_width=5u c_length=5u m=2\n", spice)
        spice = _passives(pdk_lib.load("sky130A").descriptor, 2)
        self.assertIn(
            "XR a b vss sky130_fd_pr__res_high_po_0p35 l=5 m=2 mult=2\n", spice
        )
        self.assertIn("XC b vss sky130_fd_pr__cap_mim_m3_1 w=5 l=5 m=2 mf=2\n", spice)

    def test_micrometers_are_exact(self) -> None:
        for nm, text in ((420, "0.42"), (1000, "1"), (5, "0.005"), (1260, "1.26")):
            self.assertEqual(netlister._micrometers(nm), text)

    def test_case_collisions_are_errors(self) -> None:
        package = _inverter()
        bench = next(m for m in package.modules if m.name == "inverter_tb")
        bench.netlist.nets.append("OUT")
        with self.assertRaisesRegex(netlister.NetlistError, "differ only in case"):
            netlister.circuit(package, pdk_lib.load("sky130A").descriptor)

    def test_gnd_inside_subcircuit_is_an_error(self) -> None:
        package = _inverter()
        inverter = next(m for m in package.modules if m.name == "inverter")
        inverter.netlist.nets.append("gnd")
        with self.assertRaisesRegex(netlister.NetlistError, "global ground"):
            netlister.circuit(package, pdk_lib.load("sky130A").descriptor)

    def test_top_must_be_a_testbench(self) -> None:
        package = _inverter()
        package.top = "inverter"
        with self.assertRaisesRegex(netlister.NetlistError, "is not a testbench"):
            netlister.circuit(package, pdk_lib.load("sky130A").descriptor)

    def test_sources(self) -> None:
        source = circuit_pb2.SourceValue(
            dc=0.5,
            pulse=circuit_pb2.Pulse(initial=0, pulsed=1, rise_s=1e-9, width_s=1e-6),
        )
        self.assertEqual(
            netlister._source_value(source),
            "DC 0.5 PULSE(0.0 1.0 0.0 1e-09 0.0 1e-06 0.0)",
        )


if __name__ == "__main__":
    unittest.main()
