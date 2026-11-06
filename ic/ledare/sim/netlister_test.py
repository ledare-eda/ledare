"""Tests for the SPICE netlister."""

from __future__ import annotations

import unittest
from dataclasses import replace
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sim import netlister
from ic.ledare.sim.gradient import Gradient, Place
from ic.ledare.sim.mismatch import Dealer, Estimated, Unit


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(path)
    assert located is not None
    return Path(located)


def _inverter() -> circuit_pb2.Package:
    text = _runfile("_main/ic/ledare/circuit/testdata/inverter.txtpb").read_text()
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

    def test_a_diode_anode_first_at_its_area_and_perimeter(self) -> None:
        """A diode is written anode first, a D device of a model or an X
        device of a subcircuit as its class says, at its area and
        perimeter in the netlists' units, which its models take as they
        are: 2 by 1 um, 2 um^2 and 6 um."""
        diode = circuit_pb2.PdkDiode(a="vss", c="g", width_nm=2000, length_nm=1000)
        for name, line in (
            ("gf180mcuD", "DD1 vss g diode_nd2ps_03v3 area=2p pj=6u"),
            ("sky130A", "XD1 vss g sky130_fd_pr__diode_pw2nd_05v5 area=2 perim=6"),
        ):
            pdk = pdk_lib.load(name).descriptor
            diode.cell = pdk.diode_classes[0].cell
            module = circuit_pb2.Module(
                name="diode",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[circuit_pb2.Port(name=net) for net in ("g", "vss")],
                netlist=circuit_pb2.Netlist(
                    nets=["g", "vss"],
                    devices=[circuit_pb2.Device(name="D1", pdk_diode=diode)],
                ),
            )
            package = circuit_pb2.Package(top="diode", modules=[module])
            with self.subTest(pdk=name):
                self.assertIn(line, netlister.subcircuits(package, pdk))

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

    def test_without_a_gradient_places_change_nothing(self) -> None:
        pdk = pdk_lib.load("sky130A").descriptor
        places = {"inverter": [Place("MN", "nmos", 1000, 0), Place("MP", "pmos", 0, 0)]}
        self.assertEqual(
            netlister.circuit(_inverter(), pdk, None, places),
            netlister.circuit(_inverter(), pdk),
        )

    def test_threshold_gradient_shifts_each_finger_at_its_gate(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        mn = next(d for d in module.netlist.devices if d.name == "MN")
        mn.mosfet.fingers = 2
        places = {
            "inverter": [
                Place("MN", "nmos", -2000, 0),
                Place("MN", "nmos", 3000, 0),
                Place("MP", "pmos", 3000, 0),
            ]
        }
        # 10 V/m: 1 mV per 100 um along x.
        gradient = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        spice = netlister.circuit(
            package, pdk_lib.load("sky130A").descriptor, gradient, places
        )
        # Each finger is a device of its own, with half the junctions (the
        # drain between them, the sources at the ends): the left one
        # lowered by -20 uV (raised), the right one by 30 uV.
        self.assertIn(
            "XMN_f0 y XMN_f0_gradient_gate vss vss sky130_fd_pr__nfet_01v8 w=0.42 "
            "l=0.15 nf=1 m=1 ad=0.0588 pd=0.7 as=0.1113 ps=1.37 mult=1\n"
            "VXMN_f0_gradient a XMN_f0_gradient_gate DC -2e-05\n"
            "XMN_f1 y XMN_f1_gradient_gate vss vss",
            spice,
        )
        self.assertIn("VXMN_f1_gradient a XMN_f1_gradient_gate DC 3e-05\n", spice)
        # The PMOS is written a finger at a time too, without a source.
        self.assertIn("\nXMP_f0 y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26", spice)
        self.assertNotIn("VXMP_f0", spice)

    def test_pmos_gates_are_raised(self) -> None:
        places = {"inverter": [Place("MN", "nmos", 0, 0), Place("MP", "pmos", 0, 5000)]}
        gradient = Gradient("threshold", "pmos", 0.0, 1.0, 10.0)
        spice = netlister.circuit(
            _inverter(), pdk_lib.load("gf180mcuD").descriptor, gradient, places
        )
        self.assertIn("XMP_f0 y XMP_f0_gradient_gate vdd vdd", spice)
        self.assertIn("VXMP_f0_gradient a XMP_f0_gradient_gate DC -5e-05\n", spice)

    def test_gradient_gate_names_do_not_alias_existing_nets(self) -> None:
        for output in ("XMN_f0_gradient_gate", "xmn_f0_gradient_gate"):
            with self.subTest(output=output):
                package = _inverter()
                module = next(m for m in package.modules if m.name == "inverter")
                module.netlist.nets[:] = [
                    output if net == "y" else net for net in module.netlist.nets
                ]
                module.netlist.nets.append("xmn_f0_gradient_gate_1")
                for port in module.ports:
                    if port.name == "y":
                        port.name = output
                for device in module.netlist.devices:
                    device.mosfet.d = output
                bench = next(m for m in package.modules if m.name == package.top)
                for connection in bench.netlist.instances[0].connections:
                    if connection.port == "y":
                        connection.port = output
                spice = netlister.circuit(
                    package,
                    pdk_lib.load("sky130A").descriptor,
                    Gradient("threshold", "nmos", 1.0, 0.0, 10.0),
                    {
                        "inverter": [
                            Place("MN", "nmos", 1000, 0),
                            Place("MP", "pmos", 0, 0),
                        ]
                    },
                )
                self.assertIn(f"XMN_f0 {output} XMN_f0_gradient_gate_2 vss vss ", spice)
                self.assertIn("VXMN_f0_gradient a XMN_f0_gradient_gate_2 DC ", spice)

    def test_gradient_finger_names_do_not_duplicate_subcircuit_instances(self) -> None:
        package = _inverter()
        package.modules.add(
            name="empty",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(),
        )
        module = next(m for m in package.modules if m.name == "inverter")
        module.netlist.instances.add(name="mn_f0", module="empty")
        spice = netlister.circuit(
            package,
            pdk_lib.load("sky130A").descriptor,
            Gradient("threshold", "nmos", 1.0, 0.0, 10.0),
            {"inverter": [Place("MN", "nmos", 1000, 0), Place("MP", "pmos", 0, 0)]},
        )
        self.assertIn("Xmn_f0  empty\n", spice)
        self.assertIn("XMN_f0_1 y XMN_f0_1_gradient_gate vss vss ", spice)

    def test_extracted_gradient_names_do_not_alias_nets_or_sources(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        module.ClearField("netlist")
        module.external_spice.subckt = "inverter"
        module.external_spice.spice = (
            ".subckt inverter a y vdd vss\n"
            "X0 x0_gradient_gate a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"
            "R0 x0_gradient_gate y 1.0\n"
            "C0 X0_gradient_gate_1 vss 1f\n"
            "vX0_gradient vdd vss DC 1.8\n"
            ".ends inverter\n"
        )
        spice = netlister.circuit(
            package,
            pdk_lib.load("sky130A").descriptor,
            Gradient("threshold", "nmos", 1.0, 0.0, 10.0),
            {"inverter": [Place("MN", "nmos", 1000, 0, instance="X0")]},
        )
        self.assertIn("X0 x0_gradient_gate X0_gradient_gate_2 vss vss ", spice)
        self.assertIn("VX0_gradient_1 a X0_gradient_gate_2 DC ", spice)
        self.assertIn("vX0_gradient vdd vss DC 1.8\n", spice)

    def test_current_factor_gradient_scales_each_finger(self) -> None:
        places = {"inverter": [Place("MN", "nmos", 0, 0), Place("MP", "pmos", 2e5, 0)]}
        # 1 %/mm: 0.2 % lower 200 um along x.
        gradient = Gradient("current_factor", "pmos", 1.0, 0.0, 10.0)
        spice = netlister.circuit(
            _inverter(), pdk_lib.load("sky130A").descriptor, gradient, places
        )
        self.assertIn(
            "XMP_f0 y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 nf=1 m=0.998 ",
            spice,
        )
        self.assertIn(" mult=1\n", spice)
        self.assertIn(
            "XMN_f0 y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=1 ", spice
        )

    def test_places_must_be_the_fingers(self) -> None:
        pdk = pdk_lib.load("sky130A").descriptor
        gradient = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        with self.assertRaisesRegex(netlister.NetlistError, "MN has 1 fingers.*2"):
            netlister.circuit(
                _inverter(),
                pdk,
                gradient,
                {
                    "inverter": [Place("MN", "nmos", 0, 0)] * 2
                    + [Place("MP", "pmos", 0, 0)]
                },
            )
        with self.assertRaisesRegex(netlister.NetlistError, "MP has 1 fingers.*0"):
            netlister.circuit(
                _inverter(), pdk, gradient, {"inverter": [Place("MN", "nmos", 0, 0)]}
            )
        with self.assertRaisesRegex(netlister.NetlistError, "no MOSFET M9"):
            netlister.circuit(
                _inverter(),
                pdk,
                gradient,
                {
                    "inverter": [
                        Place("MN", "nmos", 0, 0),
                        Place("MP", "pmos", 0, 0),
                        Place("M9", "nmos", 0, 0),
                    ]
                },
            )

    def test_extracted_modules_are_shifted_on_their_lines(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        module.ClearField("netlist")
        module.external_spice.subckt = "inverter"
        module.external_spice.spice = (
            "* ledare: device X0 at 0 0\n"
            ".subckt inverter a y vdd vss\n"
            "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"
            "X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 m=2\n"
            "R0 a a.t0 2.0\n"
            ".ends inverter\n"
        )
        places = {
            "inverter": [
                Place("MN", "nmos", 1e5, 0, instance="X0"),
                Place("MP", "pmos", -1e5, 0, instance="X1"),
            ]
        }
        pdk = pdk_lib.load("sky130A").descriptor
        gradient = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        spice = netlister.circuit(package, pdk, gradient, places)
        self.assertIn(
            "X0 y X0_gradient_gate vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 "
            "l=0.15\nVX0_gradient a.t1 X0_gradient_gate DC 0.001\n"
            "X1 vdd.t2 a.t0 y.t1 vdd.t1",
            spice,
        )
        self.assertNotIn("VX1_gradient", spice)
        # A multiplier that the line has is scaled.
        gradient = Gradient("current_factor", "pmos", 1.0, 0.0, 10.0)
        spice = netlister.circuit(package, pdk, gradient, places)
        self.assertIn(
            "X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 "
            "m=2.002\n",
            spice,
        )
        self.assertIn(
            "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n", spice
        )
        places["inverter"].append(Place("MN", "nmos", 0, 0, instance="X7"))
        with self.assertRaisesRegex(netlister.NetlistError, "no device X7"):
            netlister.circuit(package, pdk, gradient, places)

    def test_placed_blocks_are_written_per_instance(self) -> None:
        package = _inverter()
        inverter = next(m for m in package.modules if m.name == "inverter")
        buffer = circuit_pb2.Module(
            name="buffer",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=inverter.ports,
            netlist=circuit_pb2.Netlist(nets=["a", "m", "y", "vdd", "vss"]),
        )
        for name, a, y in (("X1", "a", "m"), ("X2", "m", "y")):
            instance = buffer.netlist.instances.add(name=name, module="inverter")
            for port, net in (("a", a), ("y", y), ("vdd", "vdd"), ("vss", "vss")):
                instance.connections.add(port=port, net=net)
        package.modules.append(buffer)
        bench = next(m for m in package.modules if m.name == "inverter_tb")
        bench.netlist.instances[0].module = "buffer"
        places = {
            "buffer": [
                Place("X1/MN", "nmos", -1e5, 0),
                Place("X1/MP", "pmos", -1e5, 0),
                Place("X2/MN", "nmos", 1e5, 0),
                Place("X2/MP", "pmos", 1e5, 0),
            ]
        }
        gradient = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        spice = netlister.circuit(
            package, pdk_lib.load("sky130A").descriptor, gradient, places
        )
        self.assertIn("XX1 a m vdd vss inverter__X1\n", spice)
        self.assertIn("XX2 m y vdd vss inverter__X2\n", spice)
        self.assertIn(".subckt inverter__X1 a y vdd vss\n", spice)
        self.assertIn("VXMN_f0_gradient a XMN_f0_gradient_gate DC -0.001\n", spice)
        self.assertIn("VXMN_f0_gradient a XMN_f0_gradient_gate DC 0.001\n", spice)
        del places["buffer"][3]
        with self.assertRaisesRegex(netlister.NetlistError, "MP has 1 fingers.*0"):
            netlister.circuit(
                package, pdk_lib.load("sky130A").descriptor, gradient, places
            )

    def test_two_placed_modules_cant_share_a_copy(self) -> None:
        """Two placed modules that place a module at the same path would
        write one copy of it, shifted by one of their places only."""
        package = _inverter()
        inverter = next(m for m in package.modules if m.name == "inverter")
        bench = next(m for m in package.modules if m.name == "inverter_tb")
        dut = bench.netlist.instances[0]
        places: dict[str, list[Place]] = {}
        for name, x in (("left", -1e5), ("right", 1e5)):
            module = circuit_pb2.Module(
                name=name,
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=inverter.ports,
                netlist=circuit_pb2.Netlist(nets=["a", "y", "vdd", "vss"]),
            )
            instance = module.netlist.instances.add(name="X1", module="inverter")
            for port in ("a", "y", "vdd", "vss"):
                instance.connections.add(port=port, net=port)
            package.modules.append(module)
            placed = bench.netlist.instances.add(name=f"{name}_dut", module=name)
            placed.connections.extend(dut.connections)
            places[name] = [
                Place("X1/MN", "nmos", x, 0),
                Place("X1/MP", "pmos", x, 0),
            ]
        gradient = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        with self.assertRaisesRegex(
            netlister.NetlistError,
            "right places inverter as X1, and left as X1: under a gradient both "
            "would be inverter__X1",
        ):
            netlister.circuit(
                package, pdk_lib.load("sky130A").descriptor, gradient, places
            )

    def test_monte_carlo_samples_deal_each_device_by_its_path(self) -> None:
        """Of a Monte Carlo sample, each device of a cell that varies gets
        its random values as instance parameters, by its path of instances
        and its units, and a module placed twice is written once for each,
        as each instance's devices vary on their own."""
        package = _inverter()
        inverter = next(m for m in package.modules if m.name == "inverter")
        inverter.netlist.devices[0].mosfet.fingers = 2
        inverter.netlist.devices[0].mosfet.finger_width_nm = 420
        buffer = circuit_pb2.Module(
            name="buffer",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=inverter.ports,
            netlist=circuit_pb2.Netlist(nets=["a", "m", "y", "vdd", "vss"]),
        )
        for name, a, y in (("X1", "a", "m"), ("X2", "m", "y")):
            instance = buffer.netlist.instances.add(name=name, module="inverter")
            for port, net in (("a", a), ("y", y), ("vdd", "vdd"), ("vss", "vss")):
                instance.connections.add(port=port, net=net)
        package.modules.append(buffer)
        bench = next(m for m in package.modules if m.name == "inverter_tb")
        bench.netlist.instances[0].module = "buffer"
        dealer = Dealer()
        spice = netlister.circuit(
            package, pdk_lib.load("sky130A").descriptor, dealer=dealer
        )
        self.assertIn("XX1 a m vdd vss inverter__dut_X1\n", spice)
        self.assertIn("XX2 m y vdd vss inverter__dut_X2\n", spice)
        self.assertIn("Xdut in out vdd 0 buffer\n", spice)
        self.assertNotIn(".subckt inverter ", spice)
        self.assertIn(
            "XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=2 "
            "ad=0.0588 pd=0.7 as=0.1113 ps=1.37 mult=2 mm_nfactor={ledare_mm_0} "
            "mm_toxe={ledare_mm_1} mm_voff={ledare_mm_2} mm_vth0={ledare_mm_3}\n",
            spice,
        )
        units = {draw.parameter: draw.units for draw in dealer.draws}
        self.assertEqual(units["ledare_mm_3"], ("dut/X1/MN#0:vth0", "dut/X1/MN#1:vth0"))
        self.assertEqual(units["ledare_mm_7"], ("dut/X1/MP#0:vth0",))
        self.assertEqual(
            units["ledare_mm_11"], ("dut/X2/MN#0:vth0", "dut/X2/MN#1:vth0")
        )
        self.assertEqual(len(dealer.draws), 16)

    def test_a_placed_module_placed_twice_keeps_its_places_per_copy(self) -> None:
        """Under a gradient and mismatch together, each copy of a module
        placed twice, written once per path, is shifted by its places."""
        package = _inverter()
        bench = next(m for m in package.modules if m.name == "inverter_tb")
        dut = bench.netlist.instances[0]
        twin = bench.netlist.instances.add(name="twin", module=dut.module)
        twin.connections.extend(dut.connections)
        places = {
            "inverter": [Place("MN", "nmos", 1e5, 0), Place("MP", "pmos", 1e5, 0)]
        }
        gradient = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        spice = netlister.circuit(
            package,
            pdk_lib.load("sky130A").descriptor,
            gradient,
            places,
            dealer=Dealer(),
        )
        self.assertIn(".subckt inverter__dut a y vdd vss\n", spice)
        self.assertIn(".subckt inverter__twin a y vdd vss\n", spice)
        self.assertEqual(
            spice.count("VXMN_f0_gradient a XMN_f0_gradient_gate DC 0.001"), 2
        )

    def test_monte_carlo_samples_deal_extracted_devices_by_their_units(self) -> None:
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        module.ClearField("netlist")
        module.external_spice.subckt = "inverter"
        module.external_spice.spice = (
            ".subckt inverter a y vdd vss\n"
            "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"
            "X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n"
            "X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"
            "R0 a a.t0 2.0\n"
            ".ends inverter\n"
        )
        pdk = pdk_lib.load("sky130A").descriptor
        dealer = Dealer()
        units = {
            "inverter": [
                Unit("X0", "MN", 0, "sky130_fd_pr__nfet_01v8"),
                Unit("X1", "MP", 0, "sky130_fd_pr__pfet_01v8"),
            ]
        }
        spice = netlister.circuit(package, pdk, dealer=dealer, units=units)
        self.assertIn(
            "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 "
            "mm_nfactor={ledare_mm_0} mm_toxe={ledare_mm_1} mm_voff={ledare_mm_2} "
            "mm_vth0={ledare_mm_3}\n",
            spice,
        )
        # A dummy, which is no unit, keeps the models' nominal values.
        self.assertIn(
            "X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n", spice
        )
        self.assertEqual(dealer.draws[7].units, ("dut/MP#0:vth0",))
        with self.assertRaisesRegex(netlister.NetlistError, "without the units"):
            netlister.circuit(package, pdk, dealer=Dealer())
        units["inverter"].append(Unit("X9", "MN", 1, "sky130_fd_pr__nfet_01v8"))
        with self.assertRaisesRegex(netlister.NetlistError, "no device X9"):
            netlister.circuit(package, pdk, dealer=Dealer(), units=units)
        # A unit's line must be of its cell.
        units["inverter"][1:] = [Unit("X1", "MP", 0, "sky130_fd_pr__nfet_01v8")]
        with self.assertRaisesRegex(netlister.NetlistError, "but its unit is of MP"):
            netlister.circuit(package, pdk, dealer=Dealer(), units=units)

    def test_extracted_cells_take_their_schematic_cells_values(self) -> None:
        """Magic extracts GF180MCU's MIM capacitor as another cell, whose
        unit takes the random values of the schematic's cell."""
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        module.ClearField("netlist")
        module.external_spice.subckt = "inverter"
        module.external_spice.spice = (
            ".subckt inverter a y vdd vss\n"
            "X0 y vss cap_mim_2f0_m4m5_noshield c_width=5e-06 c_length=5e-06\n"
            ".ends inverter\n"
        )
        pdk = pdk_lib.load("gf180mcuD").descriptor
        dealer = Dealer()
        units = {"inverter": [Unit("X0", "C1", 0, "cap_mim_2f0fF")]}
        spice = netlister.circuit(package, pdk, dealer=dealer, units=units)
        # The mismatch that the copy of the models adds, of one unit.
        self.assertIn("c_length=5e-06 mm_c_c0={ledare_mm_0} par=1\n", spice)
        self.assertEqual(dealer.draws[0].units, ("dut/C1#0:c_c0",))
        # A unit of a cell that the PDK doesn't list as varying is an error.
        quiet = pdk_pb2.Pdk()
        quiet.CopyFrom(pdk)
        varying = [
            c for c in quiet.simulation.mismatch_cells if not c.HasField("added")
        ]
        del quiet.simulation.mismatch_cells[:]
        quiet.simulation.mismatch_cells.extend(varying)
        with self.assertRaisesRegex(netlister.NetlistError, "doesn't list as varying"):
            netlister.circuit(package, quiet, dealer=Dealer(), units=units)

    def test_an_added_mismatch_counts_the_units(self) -> None:
        """A schematic's GF180MCU MIM capacitor, whose mismatch the copy of
        the models adds, is told how many units it is beside its random
        value, in a Monte Carlo sample's netlist alone, as LVS doesn't know
        `par`."""
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        del module.netlist.devices[:]
        pdk = pdk_lib.load("gf180mcuD").descriptor
        capacitor = circuit_pb2.PdkCapacitor(
            a="y",
            b="vss",
            cell=pdk.capacitor_classes[0].cell,
            width_nm=5000,
            length_nm=5000,
            multiplier=4,
        )
        module.netlist.devices.add(name="C", pdk_capacitor=capacitor)
        dealer = Dealer()
        spice = netlister.circuit(package, pdk, dealer=dealer)
        self.assertIn(" m=4 mm_c_c0={ledare_mm_0} par=4\n", spice)
        self.assertEqual(
            dealer.draws[0].units, tuple(f"dut/C#{i}:c_c0" for i in range(4))
        )
        self.assertNotIn("par=", netlister.circuit(package, pdk))
        self.assertEqual(dealer.added, {"cap_mim_2f0fF"})
        self.assertEqual(dealer.estimates, set())

    def test_an_estimated_mismatch_writes_its_coefficient(self) -> None:
        """A cell whose mismatch Ledare estimates varies in a Monte Carlo
        sample's netlist by the estimate's coefficient times each unit's
        value, with how many units the instance is, and the dealer keeps
        that it dealt the estimate; without the estimate, the cell doesn't
        vary, and a cell that the descriptor lists can't be estimated."""
        package = _inverter()
        module = next(m for m in package.modules if m.name == "inverter")
        del module.netlist.devices[:]
        pdk = pdk_lib.load("gf180mcuD").descriptor
        resistor = circuit_pb2.PdkResistor(
            a="y",
            b="vss",
            body="vss",
            cell="ppolyf_u_1k",
            width_nm=1000,
            length_nm=10000,
            multiplier=3,
        )
        module.netlist.devices.add(name="R", pdk_resistor=resistor)
        estimated = Estimated(
            "estimated_resistor_mismatch", "ppolyf_u_1k", "r_rsh0", "par", 3.47e-8
        )
        dealer = Dealer()
        spice = netlister.circuit(package, pdk, dealer=dealer, estimated=[estimated])
        self.assertIn(" m=3 mm_r_rsh0={3.47e-08*ledare_mm_0} par=3\n", spice)
        self.assertEqual(
            dealer.draws[0].units, tuple(f"dut/R#{i}:r_rsh0" for i in range(3))
        )
        self.assertEqual(dealer.estimates, {"estimated_resistor_mismatch"})
        self.assertEqual(dealer.added, set())
        dealer = Dealer()
        self.assertNotIn("mm_r_rsh0", netlister.circuit(package, pdk, dealer=dealer))
        self.assertEqual(dealer.estimates, set())
        listed = Estimated("estimated_x", "nfet_03v3", "mis_vth", "par", 1e-8)
        with self.assertRaisesRegex(netlister.NetlistError, "varies already"):
            netlister.circuit(package, pdk, dealer=Dealer(), estimated=[listed])

        # The block's own figure in its place writes that figure.
        own = replace(estimated, scale=2.5e-8)
        self.assertIn(
            " m=3 mm_r_rsh0={2.5e-08*ledare_mm_0} par=3\n",
            netlister.circuit(package, pdk, dealer=Dealer(), estimated=[own]),
        )

        # Declined, the netlist is the one without the estimate, the cell's
        # units at their nominal values, and the dealer keeps that the
        # circuit has them: of a schematic's module that the top places,
        # not of one that nothing places.
        declined = replace(estimated, scale=None)
        dealer = Dealer()
        self.assertEqual(
            netlister.circuit(package, pdk, dealer=dealer, estimated=[declined]),
            netlister.circuit(package, pdk, dealer=Dealer()),
        )
        self.assertEqual(dealer.estimates, {"estimated_resistor_mismatch"})
        self.assertEqual(dealer.draws, [])
        unplaced = circuit_pb2.Package()
        unplaced.CopyFrom(package)
        orphan = unplaced.modules.add()
        orphan.CopyFrom(module)
        orphan.name = "unplaced"
        placed = next(m for m in unplaced.modules if m.name == "inverter")
        del placed.netlist.devices[:]
        dealer = Dealer()
        netlister.circuit(unplaced, pdk, dealer=dealer, estimated=[declined])
        self.assertEqual(dealer.estimates, set())

        # Of an extracted module, its units of the cell, not a dummy, which
        # is no unit.
        module.ClearField("netlist")
        module.external_spice.spice = (
            ".subckt inverter a y vdd vss\n"
            "XR0 y vss vss ppolyf_u_1k r_w=1e-06 r_l=1e-05\n"
            "XR1 vss vss vss ppolyf_u_1k r_w=1e-06 r_l=1e-05\n"
            ".ends\n"
        )
        module.external_spice.subckt = "inverter"
        unit = Unit("XR0", "R", 0, "ppolyf_u_1k")
        for units, found in [([unit], {"estimated_resistor_mismatch"}), ([], set())]:
            dealer = Dealer()
            spice = netlister.circuit(
                package,
                pdk,
                dealer=dealer,
                units={"inverter": units},
                estimated=[declined],
            )
            self.assertEqual(dealer.estimates, found)
            self.assertIn("XR0 y vss vss ppolyf_u_1k r_w=1e-06 r_l=1e-05\n", spice)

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
