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


class NetlisterTest(unittest.TestCase):
    def test_golden_sky130(self) -> None:
        expected = _runfile("_main/ic/ledare/sim/testdata/inverter_sky130.spice")
        spice = netlister.circuit(_inverter(), pdk_lib.load("sky130A").descriptor)
        self.assertEqual(spice, expected.read_text())

    def test_gf180_uses_meters(self) -> None:
        spice = netlister.circuit(_inverter(), pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn(
            "XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42u l=0.15u nf=1 m=1 "
            "ad=0.315p pd=2.34u as=0.315p ps=2.34u par=1",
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
        # The source has both ends of the row of five regions, and the drain
        # two shared regions. These gates are short, which lengthens shared
        # regions by 300 nm and ends by 150 nm.
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("nf=4 m=2 ad=0.7224p pd=5.12u as=0.9912p ps=7.24u par=2", spice)
        # SKY130: per finger.
        spice = netlister.circuit(package, pdk_lib.load("sky130A").descriptor)
        self.assertIn("nf=1 m=8 ad=0.105 pd=0.92 as=0.15225 ps=1.355 mult=8", spice)
        # Longer gates aren't spaced further apart.
        mn.mosfet.length_nm = 300
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("ad=0.4704p pd=3.92u as=0.7392p ps=6.04u", spice)

    def test_odd_fingers_end_in_a_drain(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        mn = next(d for d in module.netlist.devices if d.name == "MN")
        mn.mosfet.fingers = 3
        mn.mosfet.length_nm = 300
        spice = netlister.circuit(package, pdk_lib.load("gf180mcuD").descriptor)
        self.assertIn("ad=0.4872p pd=4u as=0.4872p ps=4u", spice)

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
