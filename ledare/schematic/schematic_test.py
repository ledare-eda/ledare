# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for schematic generators, netlists and testbenches."""

from __future__ import annotations

import dataclasses
import re
import unittest
from collections.abc import Mapping, Sequence
from typing import Any, cast

from ledare import parameters_pb2, parameters_test_pb2, units, units_pb2
from ledare.circuit import canonical, circuit_pb2, devices, symmetry
from ledare.circuit import intents as circuit_intents
from ledare.circuit.validate import CircuitError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.intents import (
    Aggressor,
    AgingCritical,
    CommonCentroid,
    DifferentialPair,
    EndDummies,
    EqualCouplingPerUnit,
    ForwardBiased,
    GateDirection,
    Intent,
    Mirrored,
    ParasiticSymmetry,
    Proximity,
    ResistanceCritical,
    SameContactPositions,
    SameWell,
    Sensitive,
    SpeedCritical,
    Symmetric,
    UnitDevices,
    WiringDropMatch,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.parts import Part
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    PortGroup,
    PortSpec,
    SchematicError,
    bias,
    clock,
    ground,
    inp,
    no_connect,
    out,
    port_group,
    supply,
)

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


def _inverter_netlist(mosfets: Mapping[str, Part]) -> Netlist:
    """An inverter of `mosfets`, MN's and MP's, placed in their names'
    order."""
    netlist = Netlist()
    netlist.add("MN", mosfets["MN"], d="y", g="a", s="vss", b="vss")
    netlist.add("MP", mosfets["MP"], d="y", g="a", s="vdd", b="vdd")
    return netlist


def _inverter(p: units_pb2.Length, pdk: Pdk) -> Block:
    # A Length stands in for a block's parameter message here.
    core = pdk.device_class("core")
    length = units.length_nm(p)
    mosfets: dict[str, Part] = {
        "MP": core.pmos(w=3 * core.min_width_nm, l=length),
        "MN": core.nmos(w=core.min_width_nm, l=length),
    }
    return _inverter_netlist(mosfets).build("inverter", _PORTS)


# A generator of a netlist's module.
inverter = Generator("inverter", units_pb2.Length, _inverter, __name__)


def _device(block_module: circuit_pb2.Module, name: str) -> circuit_pb2.Device:
    return next(d for d in block_module.netlist.devices if d.name == name)


class SchematicTest(unittest.TestCase):
    def test_inverter_on_both_pdks(self) -> None:
        for name, nmos_cell, length in (
            ("sky130A", "sky130_fd_pr__nfet_01v8", 150),
            ("gf180mcuD", "nfet_03v3", 280),
        ):
            with self.subTest(pdk=name):
                block = inverter(units.nm(length), pdk_testing.load(name))
                module = block.module
                self.assertEqual(block.pins, ("a", "y", "vdd", "vss"))
                self.assertTrue(block.name.startswith("inverter_"))
                mn = _device(module, "MN")
                self.assertEqual(mn.mosfet.cell, nmos_cell)
                self.assertEqual(
                    devices.terminals(mn),
                    [("d", "y"), ("g", "a"), ("s", "vss"), ("b", "vss")],
                )
                self.assertEqual(sorted(module.netlist.nets), ["a", "vdd", "vss", "y"])

    def test_a_diode_s_pins(self) -> None:
        """A diode's pins are a, its anode, and c, its cathode; on each
        PDK, the class's cell at its width and length."""
        for name in ("sky130A", "gf180mcuD"):
            pdk = pdk_testing.load(name)
            diode = pdk.diode_class("ndiode").diode(w=units.um(2), l=units.um(1))
            netlist = Netlist()
            netlist.add("D1", diode, a="vss", c="g")
            block = netlist.build("antenna_diode", [inp("g"), ground("vss")])
            with self.subTest(pdk=name):
                device = _device(block.module, "D1")
                self.assertEqual(devices.terminals(device), [("a", "vss"), ("c", "g")])
                self.assertEqual(
                    device.pdk_diode.cell,
                    pdk.diode_class("ndiode").descriptor.cell,
                )
                self.assertEqual(
                    (device.pdk_diode.width_nm, device.pdk_diode.length_nm),
                    (2000, 1000),
                )
        with self.assertRaisesRegex(pdk_lib.PdkError, "at least 450 by 450 nm"):
            pdk_testing.load("sky130A").diode_class("ndiode").diode(w=400, l=450)

    def test_a_netlist_lists_its_nets(self) -> None:
        """The nets that its parts are on and that `net` declares, sorted,
        each once."""
        core = pdk_testing.load("sky130A").device_class("core")
        netlist = Netlist()
        self.assertEqual(netlist.nets, [])
        netlist.add("MN", core.nmos(w=420, l=150), d="y", g="a", s="vss", b="vss")
        netlist.net("spare")
        netlist.net("a")
        self.assertEqual(netlist.nets, ["a", "spare", "vss", "y"])

    def test_different_parameters_give_different_modules(self) -> None:
        sky130 = pdk_testing.load("sky130A")
        short = inverter(units.nm(150), sky130)
        long = inverter(units.nm(300), sky130)
        self.assertNotEqual(short.name, long.name)
        self.assertIs(inverter(units.nm(150), sky130), short)

    def test_hierarchy(self) -> None:
        sky130 = pdk_testing.load("sky130A")
        stage = inverter(units.nm(150), sky130)

        def _buffer(p: units_pb2.Length, pdk: Pdk) -> Block:
            netlist = Netlist()
            netlist.add("X1", stage, a="a", y="mid", vdd="vdd", vss="vss")
            netlist.add("X2", stage, a="mid", y="y", vdd="vdd", vss="vss")
            return netlist.build(
                "buffer", [inp("a"), out("y"), supply("vdd"), ground("vss")]
            )

        buffer = Generator("buffer", units_pb2.Length, _buffer)
        block = buffer(units.nm(0), sky130)
        self.assertEqual(
            sorted(m.name for m in block.package.modules),
            sorted([block.name, stage.name]),
        )
        instances = block.module.netlist.instances
        self.assertEqual([i.module for i in instances], [stage.name, stage.name])
        # The blocks placed are kept, with how they were made.
        self.assertIs(block.instance("X1"), stage)
        x2 = block.instance("X2").origin
        assert x2 is not None
        self.assertIs(x2.generator, inverter)
        self.assertEqual(x2.parameters, units.nm(150))
        with self.assertRaisesRegex(SchematicError, "no instance 'X3'"):
            block.instance("X3")

    def test_a_block_of_a_package_places_its_instances_blocks(self) -> None:
        """Of a circuit read, two levels deep, a buffer of two inverters
        placed twice: each instance's block is its module's closure, equal
        to the block that the generator placed, one for each module, with no
        origin; the top's package is the one given, unchanged."""
        sky130 = pdk_testing.load("sky130A")
        stage = inverter(units.nm(150), sky130)
        ports = [inp("a"), out("y"), supply("vdd"), ground("vss")]
        inner = Netlist()
        inner.add("X1", stage, a="a", y="mid", vdd="vdd", vss="vss")
        inner.add("X2", stage, a="mid", y="y", vdd="vdd", vss="vss")
        buffer = inner.build("buffer", ports)
        outer = Netlist()
        outer.add("XA", buffer, a="a", y="mid", vdd="vdd", vss="vss")
        outer.add("XB", buffer, a="mid", y="y", vdd="vdd", vss="vss")
        pair = outer.build("pair", ports)
        package = circuit_pb2.Package.FromString(
            pair.package.SerializeToString(deterministic=True)
        )

        read = Block.of_package(package)
        self.assertIs(read.package, package)
        self.assertEqual(sorted(read.blocks), ["XA", "XB"])
        self.assertEqual(read.instance("XA"), buffer)
        self.assertIs(read.instance("XA"), read.instance("XB"))
        self.assertEqual(read.instance("XA").instance("X2"), stage)
        self.assertEqual(
            [m.name for m in read.instance("XA").package.modules],
            sorted([buffer.name, stage.name]),
        )
        self.assertIsNone(read.instance("XA").instance("X1").origin)
        self.assertEqual(read.instance("XA").instance("X1").blocks, {})

    def test_blocks_know_how_they_were_made(self) -> None:
        params = units.nm(150)
        block = inverter(params, pdk_testing.load("sky130A"))
        assert block.origin is not None
        self.assertIs(block.origin.generator, inverter)
        self.assertEqual(block.origin.parameters, params)
        # The generator knows the module that defines it.
        self.assertEqual(inverter.module, __name__)
        # A copy, so that changing the parameters later changes nothing.
        self.assertIsNot(block.origin.parameters, params)
        # How a block was made is not part of its circuit.
        self.assertEqual(block, dataclasses.replace(block, origin=None))

    def test_required_parameters(self) -> None:
        # Parameters that a generator computes for another are checked as
        # parameter files are.
        def _mosfet(p: parameters_pb2.MosfetSize, pdk: Pdk) -> Block:
            netlist = Netlist()
            netlist.net("g")
            netlist.net("s")
            return netlist.build("mosfet", [inp("g"), ground("s")])

        mosfet = Generator("mosfet", parameters_pb2.MosfetSize, _mosfet)
        size = parameters_pb2.MosfetSize(w=units.um(1))
        with self.assertRaisesRegex(SchematicError, "required parameters.*: l"):
            mosfet(size, pdk_testing.load("sky130A"))

    def test_parameters_outside_their_ranges(self) -> None:
        # Parameters that code passes a generator directly are held to the
        # ranges that their fields state, as parameter files are, each
        # refusal naming the field, before the generator runs: a count of
        # 0 or 9, where its field means 1 to 8, isn't drawn as another.
        drawn: list[int] = []

        def _counted(p: parameters_test_pb2.Count, pdk: Pdk) -> Block:
            drawn.append(p.n)
            return Netlist().build("counted", [ground("s", no_connect=True)])

        counted = Generator("counted", parameters_test_pb2.Count, _counted)
        sky130 = pdk_testing.load("sky130A")
        for n, refusal in (
            (0, "counted: n is 0, but must be at least 1"),
            (9, "counted: n is 9, but must be at most 8"),
        ):
            with self.subTest(n=n):
                with self.assertRaisesRegex(SchematicError, re.escape(refusal)):
                    counted(parameters_test_pb2.Count(n=n), sky130)
                with self.assertRaisesRegex(SchematicError, re.escape(refusal)):
                    counted.build_uncached(parameters_test_pb2.Count(n=n), sky130)
        self.assertEqual(drawn, [])
        counted(parameters_test_pb2.Count(n=8), sky130)
        self.assertEqual(drawn, [8])

    def test_ports_declare_where_a_parent_joins_them(self) -> None:
        """An edge is part of the port, and so of the circuit and its name;
        a port without one, which promises a parent none, leaves the
        circuit as it was."""
        pdk = pdk_testing.load("sky130A")
        mosfets = {
            "MP": pdk.device_class("core").pmos(w=2000, l=150),
            "MN": pdk.device_class("core").nmos(w=1000, l=150),
        }
        plain = _inverter_netlist(mosfets).build("inverter", _PORTS)
        edged = _inverter_netlist(mosfets).build(
            "inverter",
            [
                inp("a", edge="bottom"),
                out("y", edge="top"),
                supply("vdd"),
                ground("vss"),
            ],
        )
        self.assertEqual(plain.edges, {})
        self.assertEqual(edged.edges, {"a": "bottom", "y": "top"})
        self.assertEqual(
            [port.edge for port in edged.module.ports],
            [
                circuit_pb2.Port.BOTTOM,
                circuit_pb2.Port.TOP,
                circuit_pb2.Port.EDGE_UNSPECIFIED,
                circuit_pb2.Port.EDGE_UNSPECIFIED,
            ],
        )
        self.assertNotEqual(plain.name, edged.name)
        sideways = _inverter_netlist(mosfets).build(
            "inverter",
            [
                inp("a", edge="left"),
                out("y", edge="right"),
                supply("vdd"),
                ground("vss"),
            ],
        )
        self.assertEqual(sideways.edges, {"a": "left", "y": "right"})
        self.assertEqual(
            [port.edge for port in sideways.module.ports][:2],
            [circuit_pb2.Port.LEFT, circuit_pb2.Port.RIGHT],
        )
        self.assertNotEqual(sideways.name, edged.name)
        with self.assertRaisesRegex(SchematicError, "port a's edge is 'middle'"):
            PortSpec("a", edge=cast(Any, "middle")).proto()


class ErrorTest(unittest.TestCase):
    def test_ideal_part_in_manufacturable_block(self) -> None:
        with self.assertRaisesRegex(SchematicError, "R1 is ideal"):
            Netlist().add("R1", parts.resistor(1), a="a", b="b")

    def test_port_not_in_the_netlist(self) -> None:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("R1", parts.resistor(1), a="a", b="b")
        with self.assertRaisesRegex(SchematicError, "port c of x is not connected"):
            netlist.build("x", [inp("a"), inp("c")])

    def test_unknown_pin(self) -> None:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        with self.assertRaisesRegex(SchematicError, "has no pin q"):
            netlist.add("R1", parts.resistor(1), a="x", b="y", q="z")


_FOLLOWER_PORTS = [inp("in"), out("out"), supply("vdd"), ground("vss")]


def _follower(source: str = "out", bulk: str = "vss") -> Netlist:
    """A source follower, its source on `source` and its bulk on `bulk`."""
    core = pdk_testing.load("sky130A").device_class("core")
    netlist = Netlist()
    netlist.add("M1", core.nmos(w=420, l=150), d="vdd", g="in", s=source, b=bulk)
    netlist.add("M2", core.nmos(w=420, l=150), d="out", g="vdd", s="vss", b="vss")
    return netlist


def _leaf() -> Block:
    """A child to place: a transistor, its drain the child's output."""
    core = pdk_testing.load("sky130A").device_class("core")
    netlist = Netlist()
    netlist.add("M1", core.nmos(w=420, l=150), d="d", g="g", s="vss", b="vss")
    return netlist.build("leaf", [out("d"), inp("g"), ground("vss")])


class NetsTest(unittest.TestCase):
    """A manufacturable module's net that is no port is on two pins at
    least, and a port on one, unless the module states it otherwise."""

    def test_a_net_on_one_pin_is_refused(self) -> None:
        # M1's source should be on out, which then has M2's drain alone.
        with self.assertRaisesRegex(
            SchematicError,
            r"^pin s of M1 is connected to nothing else: its net, ou, is no "
            r"port of follower and on no other pin \(the nearest net is out\); "
            r"a pin left open on purpose is on no_connect\(\)$",
        ):
            _follower(source="ou").build("follower", _FOLLOWER_PORTS)

    def test_every_net_on_one_pin_is_named(self) -> None:
        with self.assertRaises(SchematicError) as raised:
            _follower(source="ou", bulk="vs").build("follower", _FOLLOWER_PORTS)
        lines = str(raised.exception).splitlines()
        self.assertEqual(len(lines), 2)
        self.assertRegex(lines[0], r"^pin s of M1 .* net, ou, .*nearest net is out")
        self.assertRegex(lines[1], r"^pin b of M1 .* net, vs, .*nearest net is vss")

    def test_a_net_on_no_pin_is_refused(self) -> None:
        netlist = _follower()
        netlist.net("outt")
        with self.assertRaisesRegex(
            SchematicError,
            r"^net outt of follower is no port and connects no pin "
            r"\(the nearest net is out\)$",
        ):
            netlist.build("follower", _FOLLOWER_PORTS)

    def test_a_port_on_no_pin_is_refused_unless_stated(self) -> None:
        netlist = _follower()
        netlist.net("sub")
        with self.assertRaisesRegex(
            SchematicError,
            r"^port sub of follower connects no pin; a port that nothing in "
            r"the module connects is stated so, with no_connect=True$",
        ):
            netlist.build("follower", [*_FOLLOWER_PORTS, ground("sub")])
        stated = ground("sub", no_connect=True)
        block = _follower().build("follower", [*_FOLLOWER_PORTS, stated])
        self.assertEqual(block.pins, ("in", "out", "vdd", "vss", "sub"))
        self.assertIn("sub", block.module.netlist.nets)
        self.assertEqual(block.module.ports[-1], ground("sub").proto())

    def test_a_port_stated_open_has_no_pin(self) -> None:
        with self.assertRaisesRegex(
            SchematicError,
            r"^port vss of follower is stated no_connect, but pins b of M1, s "
            r"of M2 and b of M2 are on it$",
        ):
            _follower().build(
                "follower", [*_FOLLOWER_PORTS[:3], ground("vss", no_connect=True)]
            )

    def test_a_pin_left_open(self) -> None:
        """`no_connect()` puts the pin on a net of its own, named by the
        pin, and `no_connect(name)` on one of that name."""
        core = pdk_testing.load("sky130A").device_class("core")
        netlist = _follower()
        netlist.add(
            "M3", core.nmos(w=420, l=150), d=no_connect(), g="in", s="vss", b="vss"
        )
        netlist.add(
            "M4",
            core.nmos(w=420, l=150),
            d=no_connect("spare"),
            g="in",
            s="vss",
            b="vss",
        )
        block = netlist.build("follower", _FOLLOWER_PORTS)
        self.assertEqual(
            devices.terminals(_device(block.module, "M3"))[0], ("d", "M3.d")
        )
        self.assertEqual(
            devices.terminals(_device(block.module, "M4"))[0], ("d", "spare")
        )
        self.assertEqual(
            sorted(block.module.netlist.nets),
            ["M3.d", "in", "out", "spare", "vdd", "vss"],
        )

    def test_a_pin_left_open_is_on_a_net_of_its_own(self) -> None:
        core = pdk_testing.load("sky130A").device_class("core")
        nmos = core.nmos(w=420, l=150)
        netlist = _follower()
        netlist.add("M3", nmos, d=no_connect("spare"), g="in", s="vss", b="vss")
        netlist.add("M4", nmos, d="spare", g="in", s="vss", b="vss")
        with self.assertRaisesRegex(
            SchematicError,
            r"^pins d of M3 and d of M4 are on spare, which "
            r'no_connect\("spare"\) states open: each pin left open is on a net '
            r"of its own$",
        ):
            netlist.build("follower", _FOLLOWER_PORTS)
        netlist = _follower()
        netlist.add("M3", nmos, d=no_connect("vdd"), g="in", s="vss", b="vss")
        with self.assertRaisesRegex(
            SchematicError,
            r'^pin d of M3 is left open, no_connect\("vdd"\), on vdd, which is '
            r"a port of follower$",
        ):
            netlist.build("follower", _FOLLOWER_PORTS)

    def test_the_circuit_holds_no_mark_of_what_is_open(self) -> None:
        """A pin left open and a port stated open make the module that the
        same nets, stated as nets, make; in a testbench, which the rule
        leaves out, so that both build."""
        stated = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        stated.add("R1", parts.resistor(1), a="gnd", b=no_connect())
        plain = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        plain.add("R1", parts.resistor(1), a="gnd", b="R1.b")
        plain.net("sub")
        self.assertEqual(
            stated.build(
                "testbench", [ground("gnd"), ground("sub", no_connect=True)]
            ).package,
            plain.build("testbench", [ground("gnd"), ground("sub")]).package,
        )

    def test_a_childs_pin_on_one_net_is_refused(self) -> None:
        """A child's pin counts as a device's does."""
        netlist = Netlist()
        netlist.place("X1", _leaf(), {"d": "spare", "g": "in", "vss": "vss"})
        with self.assertRaisesRegex(
            SchematicError,
            r"^pin d of X1 is connected to nothing else: its net, spare, is no "
            r"port of parent and on no other pin \(the nearest net is vss\)",
        ):
            netlist.build("parent", [inp("in"), ground("vss")])

    def test_a_childs_pin_left_open(self) -> None:
        """`no_connect()` leaves a child's pin open as a device's, and the
        circuit holds no mark of it: in a testbench, which the rule leaves
        out, it builds the module that the net stated plainly builds."""
        ports = [inp("in"), ground("vss")]
        for left, net in [(no_connect(), "XC.d"), (no_connect("spare"), "spare")]:
            netlist = Netlist()
            netlist.place("XC", _leaf(), {"d": left, "g": "in", "vss": "vss"})
            (instance,) = netlist.build("parent", ports).module.netlist.instances
            self.assertEqual(
                {
                    connection.port: connection.net
                    for connection in instance.connections
                },
                {"d": net, "g": "in", "vss": "vss"},
            )
            stated = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            stated.place("XC", _leaf(), {"d": left, "g": "in", "vss": "vss"})
            plain = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            plain.place("XC", _leaf(), {"d": net, "g": "in", "vss": "vss"})
            self.assertEqual(
                stated.build("bench", ports).package,
                plain.build("bench", ports).package,
            )

    def test_a_gate_left_open_floats(self) -> None:
        """A gate left open passes the nets' rule, and fails validation's
        check of floating gates."""
        core = pdk_testing.load("sky130A").device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1", core.nmos(w=420, l=150), d="out", g=no_connect(), s="vss", b="vss"
        )
        with self.assertRaisesRegex(CircuitError, r"the gate of M1 on it floats"):
            netlist.build("floating", [out("out"), ground("vss")])

    def test_a_testbench_may_leave_a_node_open(self) -> None:
        """A bench may leave a node on one pin, to read it, or declare a
        net that no pin is on."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("R1", parts.resistor(1), a="gnd", b="probe")
        netlist.net("unused")
        bench = netlist.build("testbench", [ground("gnd")])
        self.assertEqual(sorted(bench.module.netlist.nets), ["gnd", "probe", "unused"])


def _diff_pair(pdk: Pdk, *pairs: tuple[str, str], gate2: str = "i2") -> Netlist:
    """A differential pair with its tail: M1 and M2 on the sides, M0 on the
    axis."""
    netlist = Netlist()
    netlist.net("i2")
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", nmos, d="o2", g=gate2, s="t", b="vss")
    for a, b in pairs:
        netlist.add_intents(Symmetric((a, b)), ParasiticSymmetry())
    return netlist


_PAIR_PORTS = [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("bias"), ground("vss")]


def _open(ports: Sequence[PortSpec], *names: str) -> list[PortSpec]:
    """`ports`, those named stated `no_connect`: a fixture's ports that no
    pin is on."""
    return [
        dataclasses.replace(port, no_connect=True) if port.name in names else port
        for port in ports
    ]


class SymmetryTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _mirror(
        self, netlist: Netlist, name: str = "pair", ports: list[PortSpec] = _PAIR_PORTS
    ) -> dict[str, str]:
        block = netlist.build(name, ports)
        modules = {module.name: module for module in block.package.modules}
        return symmetry.mirror(modules, block.name)

    def test_pairs_map_nets_to_their_mirror_images(self) -> None:
        images = self._mirror(_diff_pair(self.pdk, ("M1", "M2")))
        self.assertEqual(
            {net: image for net, image in images.items() if net != image},
            {"i1": "i2", "i2": "i1", "o1": "o2", "o2": "o1"},
        )
        self.assertEqual(images["t"], "t")

    def test_pairs_must_be_a_symmetry(self) -> None:
        # M1's gate is i1, but M2's is o2, which is o1's mirror image.
        with self.assertRaisesRegex(CircuitError, "not a symmetry"):
            _diff_pair(self.pdk, ("M1", "M2"), gate2="o2").build(
                "pair", _open(_PAIR_PORTS, "i2")
            )
        # The tail and M1 differ in what they connect.
        with self.assertRaisesRegex(CircuitError, "not a symmetry"):
            _diff_pair(self.pdk, ("M0", "M1")).build("pair", _PAIR_PORTS)

    def test_ends_either_way_round(self) -> None:
        # M2's source and drain are the other way round from M1's.
        netlist = Netlist()
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M1", nmos, d="o1", g="i1", s="vss", b="vss")
        netlist.add("M2", nmos, d="vss", g="i2", s="o2", b="vss")
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        images = self._mirror(netlist, ports=_open(_PAIR_PORTS, "bias"))
        self.assertEqual((images["o1"], images["vss"]), ("o2", "vss"))

    def test_parts_across_the_axis(self) -> None:
        """A switch or a capacitor between the sides is its own mirror image,
        with its ends swapped."""
        netlist = _diff_pair(self.pdk, ("M1", "M2"))
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M3", nmos, d="o1", g="bias", s="o2", b="vss")
        mim = self.pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
        netlist.add("C1", mim, a="o2", b="o1")
        images = self._mirror(netlist)
        self.assertEqual((images["o1"], images["t"]), ("o2", "t"))
        # A switch from one side to the axis isn't.
        netlist = _diff_pair(self.pdk, ("M1", "M2"))
        netlist.add("M3", nmos, d="o1", g="bias", s="t", b="vss")
        with self.assertRaisesRegex(CircuitError, "not a symmetry"):
            netlist.build("pair", _PAIR_PORTS)

    def _loaded(self, loads: int = 1, mirror: bool = False) -> Block:
        """`_diff_pair` without pairs, with `loads` resistors from each
        output to vdd, or a current mirror load (M3 its diode) if
        `mirror`."""
        netlist = _diff_pair(self.pdk)
        if mirror:
            pmos = self.pdk.device_class("core").pmos(w=units.um(1), l=units.um(0.5))
            netlist.add("M3", pmos, d="o1", g="o1", s="vdd", b="vdd")
            netlist.add("M4", pmos, d="o2", g="o1", s="vdd", b="vdd")
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        for k in range(loads):
            netlist.add(f"R{k}a", resistor, a="vdd", b="o1", body="vss")
            netlist.add(f"R{k}b", resistor, a="o2", b="vdd", body="vss")
        return netlist.build("loaded", [*_PAIR_PORTS, inp("vdd")])

    def _complete(
        self, block: Block, seed: dict[str, str], fixed: tuple[str, ...] = ()
    ) -> dict[str, str] | None:
        modules = {module.name: module for module in block.package.modules}
        choices = {a: [b] for a, b in seed.items()} | {f: [f] for f in fixed}
        return symmetry.complete(modules, block.name, choices)

    def _sampled(self, equaliser: str | None = None) -> Netlist:
        """Sampling switches M1 and M2 from i1 to o1 and from o2 to i2, the
        second written the other way round, with loads on o1 and o2, and
        an equalising switch between o1 and o2 named `equaliser`."""
        netlist = Netlist()
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("M1", nmos, d="o1", g="bias", s="i1", b="vss")
        netlist.add("M2", nmos, d="i2", g="bias", s="o2", b="vss")
        netlist.add("R1", resistor, a="o1", b="vss", body="vss")
        netlist.add("R2", resistor, a="o2", b="vss", body="vss")
        if equaliser:
            netlist.add(equaliser, nmos, d="o1", g="bias", s="o2", b="vss")
        return netlist

    def test_completing_with_ends_either_way_round(self) -> None:
        """Which way round M1's ends are is found, not guessed."""
        block = self._sampled().build("sampled", _PAIR_PORTS)
        self.assertEqual(
            self._complete(block, {"M1": "M2", "M2": "M1"}),
            {"M1": "M2", "M2": "M1", "R1": "R2", "R2": "R1"},
        )

    def test_a_switch_across_the_axis_whatever_its_name(self) -> None:
        """Nothing says which way round either switch's ends are until one
        is chosen; choosing the equaliser's as written first must not make
        the pairs no symmetry."""
        for name in ("M0", "M9"):
            netlist = self._sampled(equaliser=name)
            netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
            netlist.add_intents(Symmetric(("R1", "R2")), ParasiticSymmetry())
            images = self._mirror(netlist)
            self.assertEqual((images["o1"], images["i1"]), ("o2", "i2"))

    def test_completing_through_a_block_on_the_axis(self) -> None:
        """A symmetric block on the axis maps its ports by its own pairs,
        so the loads on its outputs are pairs too."""
        pair = _diff_pair(self.pdk, ("M1", "M2")).build("pair", _PAIR_PORTS)
        netlist = Netlist()
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
        netlist.add("M1", nmos, d="x", g="a", s="t", b="vss")
        netlist.add("M2", nmos, d="y", g="b", s="t", b="vss")
        netlist.add("X1", pair, i1="x", i2="y", o1="p", o2="q", bias="bias", vss="vss")
        for load, net in (("R1", "x"), ("R2", "y"), ("R3", "p"), ("R4", "q")):
            netlist.add(load, resistor, a="vdd", b=net, body="vss")
        block = netlist.build(
            "outer",
            [inp("a"), inp("b"), out("p"), out("q"), inp("bias")]
            + [supply("vdd"), ground("vss")],
        )
        found = self._complete(block, {"M1": "M2", "M2": "M1"})
        assert found is not None
        self.assertEqual((found["R1"], found["R3"]), ("R2", "R4"))
        self.assertNotIn("X1", found)

    def test_completing_a_symmetry(self) -> None:
        """The pair's mirror image needs its loads paired too, the other way
        round."""
        found = self._complete(self._loaded(), {"M1": "M2", "M2": "M1"})
        self.assertEqual(found, {"M1": "M2", "M2": "M1", "R0a": "R0b", "R0b": "R0a"})

    def test_completing_with_several_candidates(self) -> None:
        """Two loads on each side: either pairing of them is a symmetry."""
        found = self._complete(self._loaded(loads=2), {"M1": "M2", "M2": "M1"})
        assert found is not None
        self.assertEqual({found["R0a"], found["R1a"]}, {"R0b", "R1b"})

    def test_no_symmetry_to_complete(self) -> None:
        # A current mirror's diode is on one side.
        block = self._loaded(loads=0, mirror=True)
        self.assertIsNone(self._complete(block, {"M1": "M2", "M2": "M1"}))
        self.assertIsNone(self._complete(block, {"M3": "M4", "M4": "M3"}))
        # A load that must stay where it is can't be paired.
        self.assertIsNone(
            self._complete(self._loaded(), {"M1": "M2", "M2": "M1"}, ("R0a",))
        )

    def test_paired_parts_have_one_size(self) -> None:
        netlist = Netlist()
        core = self.pdk.device_class("core")
        for k, width in ((1, 1), (2, 2)):
            nmos = core.nmos(w=units.um(width), l=units.um(0.5))
            netlist.add(f"M{k}", nmos, d=f"o{k}", g=f"i{k}", s="vss", b="vss")
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        with self.assertRaisesRegex(CircuitError, "M1 and M2 differ"):
            netlist.build("pair", _open(_PAIR_PORTS, "bias"))

    def test_a_block_on_the_axis_has_its_own_symmetry(self) -> None:
        pair = _diff_pair(self.pdk, ("M1", "M2")).build("pair", _PAIR_PORTS)
        netlist = Netlist()
        netlist.add(
            "X1", pair, i1="a", i2="b", o1="ya", o2="yb", bias="bias", vss="vss"
        )
        # Loads, which make the parent symmetric too: a module without pairs
        # claims no symmetry.
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M3", nmos, d="ya", g="bias", s="vss", b="vss")
        netlist.add("M4", nmos, d="yb", g="bias", s="vss", b="vss")
        netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
        block = netlist.build(
            "outer",
            [inp("a"), inp("b"), out("ya"), out("yb"), inp("bias"), ground("vss")],
        )
        modules = {module.name: module for module in block.package.modules}
        images = symmetry.mirror(modules, block.name)
        self.assertEqual(
            (images["a"], images["ya"], images["bias"]), ("b", "yb", "bias")
        )

    def test_a_netlist_declares_symmetric_pairs(self) -> None:
        pmos = self.pdk.device_class("core").pmos(w=units.um(1), l=units.um(0.5))
        netlist = Netlist()
        netlist.add("MA", pmos, d="ya", g="a", s="vdd", b="vdd")
        netlist.add("MB", pmos, d="yb", g="b", s="vdd", b="vdd")
        netlist.add_intents(Symmetric(("MA", "MB")), ParasiticSymmetry())
        block = netlist.build(
            "mirrored", [inp("a"), inp("b"), out("ya"), out("yb"), supply("vdd")]
        )
        modules = {module.name: module for module in block.package.modules}
        self.assertEqual(symmetry.mirror(modules, block.name)["ya"], "yb")


_OTA_PORTS = [inp("inp"), inp("inn"), out("out"), inp("ibias")] + [
    supply("vdd"),
    ground("vss"),
]


def _ota(pdk: Pdk, swapped: bool = False, width: int = 1) -> Netlist:
    """A five-transistor OTA: input pair M1, M2, current-mirror load M3, M4
    (M3 its diode), tail M5 and bias M6, with M2's and M4's sources and
    drains the other way round if `swapped`, and M2 `width` um wide. No
    pairs are declared."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(1), l=units.um(0.5))
    pmos = core.pmos(w=units.um(1), l=units.um(0.5))
    netlist = Netlist()
    netlist.add("M1", nmos, d="x", g="inp", s="tail", b="vss")
    m2 = core.nmos(w=units.um(width), l=units.um(0.5))
    if swapped:
        netlist.add("M2", m2, d="tail", g="inn", s="out", b="vss")
    else:
        netlist.add("M2", m2, d="out", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="x", g="x", s="vdd", b="vdd")
    if swapped:
        netlist.add("M4", pmos, d="vdd", g="x", s="out", b="vdd")
    else:
        netlist.add("M4", pmos, d="out", g="x", s="vdd", b="vdd")
    netlist.add("M5", nmos, d="tail", g="ibias", s="vss", b="vss")
    netlist.add("M6", nmos, d="ibias", g="ibias", s="vss", b="vss")
    return netlist


class MirroredTest(unittest.TestCase):
    """Mirrored pairs, which a layout mirrors in a circuit that isn't
    symmetric, and the mirror images they give the nets that have one."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _partial(self, block: Block) -> dict[str, str]:
        modules = {module.name: module for module in block.package.modules}
        return symmetry.partial(modules, block.name)

    def _mirrored(self, netlist: Netlist, ports: list[PortSpec] = _OTA_PORTS) -> Block:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Mirrored(("M3", "M4")), ParasiticSymmetry())
        return netlist.build("ota", ports)

    def test_nets_with_mirror_images(self) -> None:
        """The pair maps x to out, but the load's gates map it to itself,
        so x has no mirror image, and neither has out, which would be x's."""
        images = self._partial(self._mirrored(_ota(self.pdk)))
        self.assertEqual(
            images,
            {
                "inp": "inn",
                "inn": "inp",
                "tail": "tail",
                "ibias": "ibias",
                "vdd": "vdd",
                "vss": "vss",
            },
        )

    def test_ends_either_way_round(self) -> None:
        """M2's and M4's sources and drains are the other way round from
        M1's and M3's; the bulks and the tail say which way."""
        images = self._partial(self._mirrored(_ota(self.pdk, swapped=True)))
        self.assertEqual((images["inp"], images["tail"]), ("inn", "tail"))
        self.assertNotIn("out", images)

    def test_nets_mapped_to_nets_without_an_image(self) -> None:
        """A net that a pair would map to out, which has no mirror image,
        has none either (z); but a pair whose gates are on x and out still
        maps its drains to each other (y1 and y2)."""
        netlist = _ota(self.pdk)
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M7", nmos, d="y1", g="x", s="vss", b="vss")
        netlist.add("M8", nmos, d="y2", g="out", s="vss", b="vss")
        netlist.add("M9", nmos, d="z", g="c", s="vss", b="vss")
        netlist.add("M10", nmos, d="out", g="c", s="vss", b="vss")
        netlist.add_intents(Mirrored(("M7", "M8")), ParasiticSymmetry())
        netlist.add_intents(Mirrored(("M9", "M10")), ParasiticSymmetry())
        ports = [*_OTA_PORTS, inp("c"), out("y1"), out("y2"), out("z")]
        images = self._partial(self._mirrored(netlist, ports))
        for net in ("x", "out", "z"):
            self.assertNotIn(net, images)
        self.assertEqual((images["y1"], images["c"]), ("y2", "c"))

    def test_symmetric_pairs_only(self) -> None:
        """Without mirrored pairs, the map is the symmetric pairs'."""
        block = _diff_pair(self.pdk, ("M1", "M2")).build("pair", _PAIR_PORTS)
        modules = {module.name: module for module in block.package.modules}
        self.assertEqual(self._partial(block), symmetry.mirror(modules, block.name))

    def test_symmetric_and_mirrored_pairs(self) -> None:
        """A symmetric pair beside a current mirror whose diode is on one
        side: the mirror's nets have no image."""
        netlist = _diff_pair(self.pdk, ("M1", "M2"))
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M3", nmos, d="ref", g="ref", s="vss", b="vss")
        netlist.add("M4", nmos, d="sink", g="ref", s="vss", b="vss")
        netlist.add_intents(Mirrored(("M3", "M4")), ParasiticSymmetry())
        block = netlist.build("pair", [*_PAIR_PORTS, inp("ref"), out("sink")])
        images = self._partial(block)
        self.assertEqual((images["i1"], images["o1"], images["t"]), ("i2", "o2", "t"))
        self.assertNotIn("ref", images)
        self.assertNotIn("sink", images)

    def test_ends_whatever_the_names(self) -> None:
        """Resistors from the inputs to p and n, and from those to the
        outputs, are symmetric pairs, with an equaliser between p and n,
        beside a current mirror whose diode is on one side: nothing says
        which way round the resistors' ends are until one is chosen, and
        neither the equaliser's name nor which way round RB's ends are
        written may cost p and n their mirror images."""
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        for equaliser in ("R0", "RZ"):
            for written in (("inn", "n"), ("n", "inn")):
                with self.subTest(equaliser=equaliser, written=written):
                    netlist = Netlist()
                    netlist.add("RA", resistor, a="inp", b="p", body="vss")
                    netlist.add("RB", resistor, a=written[0], b=written[1], body="vss")
                    netlist.add("RC", resistor, a="p", b="outp", body="vss")
                    netlist.add("RD", resistor, a="n", b="outn", body="vss")
                    netlist.add(equaliser, resistor, a="p", b="n", body="vss")
                    netlist.add_intents(Symmetric(("RA", "RB")), ParasiticSymmetry())
                    netlist.add_intents(Symmetric(("RC", "RD")), ParasiticSymmetry())
                    netlist.add("M5", nmos, d="ref", g="ref", s="vss", b="vss")
                    netlist.add("M6", nmos, d="sink", g="ref", s="vss", b="vss")
                    netlist.add_intents(Mirrored(("M5", "M6")), ParasiticSymmetry())
                    ports = [inp("inp"), inp("inn"), out("outp"), out("outn")]
                    ports += [inp("ref"), out("sink"), ground("vss")]
                    images = self._partial(netlist.build("resistive", ports))
                    self.assertEqual(
                        (images["inp"], images["p"], images["outp"]),
                        ("inn", "n", "outn"),
                    )
                    self.assertNotIn("ref", images)

    def test_a_netlist_declares_mirrored_pairs(self) -> None:
        pmos = self.pdk.device_class("core").pmos(w=units.um(1), l=units.um(0.5))
        netlist = Netlist()
        netlist.add("MA", pmos, d="a", g="a", s="vdd", b="vdd")
        netlist.add("MB", pmos, d="y", g="a", s="vdd", b="vdd")
        netlist.add_intents(Mirrored(("MA", "MB")), ParasiticSymmetry())
        images = self._partial(
            netlist.build("load", [inp("a"), out("y"), supply("vdd")])
        )
        self.assertEqual(images, {"vdd": "vdd"})

    def test_mirrored_parts_are_alike(self) -> None:
        with self.assertRaisesRegex(CircuitError, "M1 and M2 are mirrored, but differ"):
            self._mirrored(_ota(self.pdk, width=2))

    def test_a_part_is_in_one_pair(self) -> None:
        netlist = _diff_pair(self.pdk, ("M1", "M2"))
        netlist.add_intents(Mirrored(("M0", "M1")), ParasiticSymmetry())
        with self.assertRaisesRegex(
            CircuitError, "M1 is in a symmetric pair and a mirrored pair"
        ):
            netlist.build("pair", _PAIR_PORTS)
        netlist = _ota(self.pdk)
        netlist.add_intents(Mirrored(("M2", "M5")), ParasiticSymmetry())
        with self.assertRaisesRegex(CircuitError, "M2 is in two mirrored pairs"):
            self._mirrored(netlist)
        netlist = _ota(self.pdk)
        netlist.add_intents(Mirrored(("M1", "M1")), ParasiticSymmetry())
        with self.assertRaisesRegex(CircuitError, "M1 is mirrored with itself"):
            netlist.build("ota", _OTA_PORTS)

    def test_a_symmetry_is_declared_symmetric(self) -> None:
        """Mirrored pairs that are a symmetry of the circuit are symmetric
        pairs, which validation checks."""
        netlist = _diff_pair(self.pdk)
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        with self.assertRaisesRegex(
            CircuitError,
            r"the mirrored pairs M1\+M2 are a symmetry of the circuit: "
            "declare them as symmetric pairs",
        ):
            netlist.build("pair", _PAIR_PORTS)

    def test_a_symmetry_with_other_parts_is_declared_symmetric(self) -> None:
        """A differential pair declared mirrored is a symmetric pair with
        its resistor loads, which need no declaration to be found, also
        where the loads and a current mirror beside it, whose diode is on
        one side, are declared mirrored too."""
        netlist = _diff_pair(self.pdk)
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("RA", resistor, a="vdd", b="o1", body="vss")
        netlist.add("RB", resistor, a="vdd", b="o2", body="vss")
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        ports = [*_PAIR_PORTS, supply("vdd")]
        with self.assertRaisesRegex(
            CircuitError,
            r"the mirrored pairs M1\+M2, with RA\+RB, are a symmetry of "
            "the circuit",
        ):
            netlist.build("loaded", ports)
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M5", nmos, d="ref", g="ref", s="vss", b="vss")
        netlist.add("M6", nmos, d="sink", g="ref", s="vss", b="vss")
        netlist.add_intents(Mirrored(("RA", "RB")), ParasiticSymmetry())
        netlist.add_intents(Mirrored(("M5", "M6")), ParasiticSymmetry())
        with self.assertRaisesRegex(
            CircuitError,
            r"the mirrored pairs M1\+M2, RA\+RB are a symmetry of the "
            "circuit",
        ):
            netlist.build("loaded", [*ports, inp("ref"), out("sink")])

    def test_other_transistors_are_their_own_mirror_images(self) -> None:
        """A differential pair's cascodes, which a layout may draw as a
        common centroid row, leave it a mirrored pair, though they would be
        symmetric pairs with it."""
        netlist = Netlist()
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
        netlist.add("M1", nmos, d="a", g="i1", s="t", b="vss")
        netlist.add("M2", nmos, d="b", g="i2", s="t", b="vss")
        netlist.add("M3", nmos, d="o1", g="bias", s="a", b="vss")
        netlist.add("M4", nmos, d="o2", g="bias", s="b", b="vss")
        netlist.add("RA", resistor, a="vdd", b="o1", body="vss")
        netlist.add("RB", resistor, a="vdd", b="o2", body="vss")
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        images = self._partial(netlist.build("cascoded", [*_PAIR_PORTS, supply("vdd")]))
        self.assertEqual((images["i1"], images["t"]), ("i2", "t"))
        self.assertNotIn("a", images)

    def test_a_ports_mirror_image_is_a_port(self) -> None:
        # M7 and M8 put inn on a second pin, as a net that is no port must be.
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist = _ota(self.pdk)
        netlist.add("M7", nmos, d="vdd", g="inp", s="vss", b="vss")
        netlist.add("M8", nmos, d="vdd", g="inn", s="vss", b="vss")
        netlist.add_intents(Mirrored(("M7", "M8")))
        ports = [port for port in _OTA_PORTS if port.name != "inn"]
        with self.assertRaisesRegex(
            CircuitError, "inp is inn's mirror image, but only one is a port"
        ):
            self._mirrored(netlist, ports)

    def test_match_groups_are_no_pairs(self) -> None:
        """A match group maps no nets, of two parts as of three: M1 and M2,
        which as a mirrored pair would have to be declared symmetric, are
        their own mirror images."""
        for members in (("M1", "M2"), ("M0", "M1", "M2")):
            with self.subTest(members=members):
                netlist = _diff_pair(self.pdk)
                netlist.add_intents(*precise_match(members))
                images = self._partial(netlist.build("pair", _PAIR_PORTS))
                self.assertEqual(images["i1"], "i1")


# A current mirror with two outputs: MA its diode, MB and MC its outputs.
_MIRRORS_PORTS = [inp("a"), out("y"), out("z"), supply("vdd")]


def _groups(block: Block) -> dict[tuple[str, ...], str]:
    """The block's matched groups, by members, with their levels' names."""
    return {
        tuple(c.match.members): circuit_intents.geometric_grade(
            c.match.geometry
        ).upper()
        for c in block.module.netlist.intents
        if c.WhichOneof("kind") == "match"
    }


class MatchingTest(unittest.TestCase):
    """Matched groups: parts that must match, at a level."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _mirrors(self, *intents: Intent, two: bool = False) -> Block:
        """Three PMOS mirrors on a, MA its diode, MB onto y and MC onto z,
        with `intents`, MB two of MA's units if `two`."""
        core = self.pdk.device_class("core")
        unit = core.pmos(w=units.um(1), l=units.um(0.5))
        mb = core.pmos(w=units.um(1), l=units.um(0.5), multiplier=2) if two else unit
        netlist = Netlist()
        netlist.add("MA", unit, d="a", g="a", s="vdd", b="vdd")
        netlist.add("MB", mb, d="y", g="a", s="vdd", b="vdd")
        netlist.add("MC", unit, d="z", g="a", s="vdd", b="vdd")
        netlist.add_intents(*intents)
        return netlist.build("mirrors", _MIRRORS_PORTS)

    def test_a_netlist_declares_groups(self) -> None:
        """MB is two of MA's units, so the mirror is a ratio; MA is also in
        a group with both outputs, at another level."""
        block = self._mirrors(
            *moderate_match(("MA", "MB")), *minimal_match(("MC", "MB", "MA")), two=True
        )
        self.assertEqual(
            _groups(block),
            {("MA", "MB"): "MODERATE", ("MA", "MB", "MC"): "MINIMAL"},
        )

    def test_a_level_names_the_module(self) -> None:
        """A level is part of the module's content, and so of its name."""
        low = self._mirrors(*minimal_match(("MA", "MB")))
        high = self._mirrors(*precise_match(("MA", "MB")))
        self.assertEqual(_groups(low), {("MA", "MB"): "MINIMAL"})
        self.assertEqual(_groups(high), {("MA", "MB"): "PRECISE"})
        self.assertNotEqual(low.name, high.name)

    def test_members_of_one_unit(self) -> None:
        """Members of a group are a whole number of one unit: fingers of
        two widths are no unit."""
        netlist = _diff_pair(self.pdk)
        wide = self.pdk.device_class("core").nmos(w=units.um(2), l=units.um(0.5))
        netlist.add("M3", wide, d="o1", g="bias", s="vss", b="vss")
        netlist.add_intents(
            *minimal_match(
                (
                    "M0",
                    "M3",
                )
            )
        )
        with self.assertRaisesRegex(
            CircuitError,
            "matched group M0\\+M3 isn't made of one unit: finger width 1000 nm "
            "\\(M0\\) and 2000 nm \\(M3\\)",
        ):
            netlist.build("pair", _PAIR_PORTS)

    def test_one_group_of_the_same_members(self) -> None:
        netlist = _diff_pair(self.pdk)
        netlist.add_intents(
            *minimal_match(
                (
                    "M1",
                    "M2",
                )
            )
        )
        netlist.add_intents(
            *precise_match(
                (
                    "M2",
                    "M1",
                )
            )
        )
        self.assertEqual(
            _groups(netlist.build("pair", _PAIR_PORTS)), {("M1", "M2"): "PRECISE"}
        )


class IntentsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def build(self, *intents: Intent) -> Block:
        netlist = _diff_pair(self.pdk)
        netlist.add_intents(*intents)
        return netlist.build("pair", _PAIR_PORTS)

    def test_coupling_classifications_are_additive_and_inspectable(self) -> None:
        a = self.build(Sensitive("i1"), Aggressor("o1"), Aggressor("i1"))
        b = self.build(
            Aggressor("i1"), Aggressor("o1"), Sensitive("i1"), Sensitive("i1")
        )
        self.assertEqual(a.package, b.package)
        self.assertNotEqual(a.name, self.build().name)
        self.assertEqual(a.sensitive, {"i1"})
        self.assertEqual(a.aggressors, {"i1", "o1"})
        self.assertIn("coupling: i1: sensitive (from Sensitive)", a.describe_intents())
        # Proto round trips retain the effective classifications without authoring metadata.
        restored = Block(circuit_pb2.Package.FromString(a.package.SerializeToString()))
        self.assertEqual(restored.sensitive, a.sensitive)
        self.assertEqual(restored.aggressors, a.aggressors)

    def test_coupling_role_defaults_are_not_serialized(self) -> None:
        netlist = Netlist()
        for net in ("bias", "clk", "signal", "vss"):
            netlist.net(net)
        ports = _open(
            [bias("bias"), clock("clk"), inp("signal"), ground("vss")],
            "bias",
            "clk",
            "signal",
            "vss",
        )
        block = netlist.build("roles", ports)
        self.assertEqual(block.sensitive, {"bias"})
        self.assertEqual(block.aggressors, {"clk"})
        self.assertEqual(list(block.module.netlist.intents), [])
        self.assertIn("from bias port", block.describe_intents())
        netlist.add_intents(Sensitive("bias"))
        explicit = netlist.build("roles", ports)
        self.assertEqual(explicit.sensitive, block.sensitive)
        self.assertNotEqual(explicit.name, block.name)
        item = next(r for r in explicit.intents if r.property == "sensitive")
        self.assertEqual(item.sources, ("Sensitive", "bias port"))

    def test_coupling_validation(self) -> None:
        for intent, message in (
            (Sensitive("typo"), "sensitive refers to unknown net 'typo'"),
            (Aggressor("typo"), "aggressor refers to unknown net 'typo'"),
            (Sensitive("vss"), "is a supply or ground"),
            (Aggressor("vss"), "is a supply or ground"),
        ):
            with (
                self.subTest(intent=intent),
                self.assertRaisesRegex(CircuitError, message),
            ):
                self.build(intent)
        with self.assertRaisesRegex(
            CircuitError, "mirror image 'i2' must be sensitive"
        ):
            self.build(Symmetric(("M1", "M2")), Sensitive("i1"))
        block = self.build(
            Symmetric(("M1", "M2")), Sensitive("i1"), Sensitive("i2"), Aggressor("o1")
        )
        self.assertEqual(block.aggressors, {"o1"})

    def test_coupling_defaults_participate_in_mirror_validation(self) -> None:
        netlist = _diff_pair(self.pdk, ("M1", "M2"))
        ports = [bias("i1"), *_PAIR_PORTS[1:]]
        with self.assertRaisesRegex(CircuitError, "must be sensitive too"):
            netlist.build("roles", ports)
        netlist.add_intents(Sensitive("i2"))
        self.assertEqual(netlist.build("roles", ports).sensitive, {"i1", "i2"})

    def test_coupling_classifications_remain_local_in_hierarchy(self) -> None:
        child = self.build(Sensitive("i1"), Aggressor("o1"))
        netlist = Netlist()
        netlist.add("X1", child, **{pin: pin for pin in child.pins})
        parent = netlist.build("parent", _PAIR_PORTS)
        self.assertEqual(parent.sensitive, set())
        self.assertEqual(parent.aggressors, set())
        self.assertEqual(parent.instance("X1").sensitive, {"i1"})
        for kind in (Sensitive, Aggressor):
            with (
                self.subTest(kind=kind),
                self.assertRaisesRegex(CircuitError, "supply or ground"),
            ):
                netlist = _diff_pair(self.pdk)
                netlist.add_intents(kind("vdd"))
                netlist.build("parent", [*_PAIR_PORTS, supply("vdd", no_connect=True)])

    def test_speed_critical_nets_are_circuit_content(self) -> None:
        """A statement of a speed-critical net names the module, as other
        intents do, whatever its order or repeats, survives a proto round
        trip, and is inspectable; no port's role implies one."""
        a = self.build(SpeedCritical("i1"), SpeedCritical("o1"))
        b = self.build(SpeedCritical("o1"), SpeedCritical("i1"), SpeedCritical("i1"))
        self.assertEqual(a.package, b.package)
        self.assertNotEqual(a.name, self.build().name)
        self.assertEqual(a.speed_critical, {"i1", "o1"})
        self.assertIn(
            "speed: i1: speed-critical (from SpeedCritical)", a.describe_intents()
        )
        restored = Block(circuit_pb2.Package.FromString(a.package.SerializeToString()))
        self.assertEqual(restored.speed_critical, a.speed_critical)
        netlist = Netlist()
        roles = netlist.build("roles", [clock("clk", no_connect=True)])
        self.assertEqual(roles.speed_critical, set())

    def test_resistance_critical_nets_are_circuit_content(self) -> None:
        """A statement of a resistance-critical net names the module, as
        other intents do, survives a proto round trip and is inspectable;
        the devices whose cuts are drawn as a matched device's are those
        whose source or drain is on it, not a gate's."""
        a = self.build(ResistanceCritical("t"))
        self.assertNotEqual(a.name, self.build().name)
        self.assertEqual(a.resistance_critical, {"t"})
        self.assertIn(
            "resistance: t: resistance-critical (from ResistanceCritical)",
            a.describe_intents(),
        )
        restored = Block(circuit_pb2.Package.FromString(a.package.SerializeToString()))
        self.assertEqual(restored.resistance_critical, a.resistance_critical)
        self.assertEqual(
            circuit_intents.enclosed_as_matched(a.module), {"M0", "M1", "M2"}
        )
        drain = self.build(ResistanceCritical("o1"))
        self.assertEqual(circuit_intents.enclosed_as_matched(drain.module), {"M1"})
        self.assertEqual(
            circuit_intents.enclosed_as_matched(self.build().module), set()
        )

    def test_a_resistance_critical_net_carries_a_device_s_current(self) -> None:
        """A stated net that the module doesn't have is an error, as is a
        supply or a ground, whose every device would be drawn so, and one
        that only gates are on, whose cuts carry no current."""
        for intent, message in (
            (
                ResistanceCritical("typo"),
                "resistance_critical refers to unknown net 'typo'",
            ),
            (
                ResistanceCritical("vss"),
                "resistance_critical net 'vss' is a supply or ground",
            ),
            (
                ResistanceCritical("i1"),
                "resistance_critical net 'i1' has no transistor's source or drain",
            ),
        ):
            with (
                self.subTest(intent=intent),
                self.assertRaisesRegex(CircuitError, message),
            ):
                self.build(intent)

    def test_forward_biased_junctions_are_circuit_content(self) -> None:
        """A statement of a forward-biased junction names the module, as
        other intents do, and is inspectable; a junction is a MOSFET's of
        the module, at its drain or its source, with a reason."""
        a = self.build(ForwardBiased("M1", "d", "a pad's"))
        self.assertNotEqual(a.name, self.build().name)
        self.assertIn(
            "latch-up: M1: forward-biased at d (from ForwardBiased)",
            a.describe_intents(),
        )
        for intent, message in (
            (ForwardBiased("MX", "d", "a pad's"), "'MX', which isn't a MOSFET"),
            (ForwardBiased("M1", "g", "a pad's"), "a junction with the body is at"),
            (ForwardBiased("M1", "s", " "), "gives no reason"),
        ):
            with (
                self.subTest(intent=intent),
                self.assertRaisesRegex(CircuitError, message),
            ):
                self.build(intent)

    def test_a_forward_biased_junction_isn_t_a_placed_block_s(self) -> None:
        """A statement naming a placed block, not a MOSFET of the module, is
        refused: the placed block states its own."""
        child = self.build()
        netlist = Netlist()
        netlist.add("X1", child, **{pin: pin for pin in child.pins})
        netlist.add_intents(ForwardBiased("X1", "d", "a pad's"))
        with self.assertRaisesRegex(CircuitError, "'X1', which isn't a MOSFET"):
            netlist.build("parent", _PAIR_PORTS)

    def test_aging_critical_devices_are_circuit_content(self) -> None:
        """A statement of a aging-critical device names the module, whatever
        its order or repeats, survives a proto round trip, and is
        inspectable."""
        a = self.build(AgingCritical("M1"), AgingCritical("M2"))
        b = self.build(AgingCritical("M2"), AgingCritical("M1"), AgingCritical("M1"))
        self.assertEqual(a.package, b.package)
        self.assertNotEqual(a.name, self.build().name)
        self.assertEqual(a.aging_critical, {"M1", "M2"})
        self.assertIn(
            "aging: M1: aging-critical (from AgingCritical)", a.describe_intents()
        )
        restored = Block(circuit_pb2.Package.FromString(a.package.SerializeToString()))
        self.assertEqual(restored.aging_critical, a.aging_critical)
        self.assertEqual(self.build().aging_critical, set())

    def test_a_aging_critical_device_is_a_mosfet_of_the_module(self) -> None:
        """A stated device that the module doesn't have is an error, as is a
        part that is no MOSFET."""
        with self.assertRaisesRegex(CircuitError, "intent refers to unknown 'M9'"):
            self.build(AgingCritical("M9"))
        netlist = _diff_pair(self.pdk)
        netlist.add(
            "R1",
            self.pdk.resistor_class("poly_high").resistor(l=units.um(5)),
            a="o1",
            b="vss",
            body="vss",
        )
        netlist.add_intents(AgingCritical("R1"))
        with self.assertRaisesRegex(
            CircuitError, "aging_critical names 'R1', which is no MOSFET of the module"
        ):
            netlist.build("pair", _PAIR_PORTS)

    def test_a_speed_critical_net_is_a_signal_net_of_the_module(self) -> None:
        """A stated net that the module doesn't have is an error, as is a
        supply or a ground, whose edges no use needs fast."""
        for intent, message in (
            (SpeedCritical("typo"), "speed_critical refers to unknown net 'typo'"),
            (SpeedCritical("vss"), "speed_critical net 'vss' is a supply or ground"),
        ):
            with (
                self.subTest(intent=intent),
                self.assertRaisesRegex(CircuitError, message),
            ):
                self.build(intent)
        netlist = _diff_pair(self.pdk)
        netlist.add_intents(SpeedCritical("vdd"))
        with self.assertRaisesRegex(
            CircuitError, "speed_critical net 'vdd' is a supply or ground"
        ):
            netlist.build("pair", [*_PAIR_PORTS, supply("vdd", no_connect=True)])

    def test_override_preserves_geometry_and_replaces_electrical(self) -> None:
        full = self.build(*precise_match(("M1", "M2")))
        drops = self.build(
            *precise_match(("M1", "M2"), electrical=(WiringDropMatch(),))
        )
        none = self.build(*precise_match(("M1", "M2"), electrical=()))

        def properties(block: Block, category: str) -> set[str]:
            return {r.property for r in block.intents if r.category == category}

        self.assertEqual(properties(full, "geometric"), properties(drops, "geometric"))
        self.assertEqual(properties(full, "geometric"), properties(none, "geometric"))
        self.assertEqual(
            properties(full, "electrical"),
            {"wiring_drop_match", "equal_coupling_per_unit"},
        )
        self.assertEqual(properties(drops, "electrical"), {"wiring_drop_match"})
        self.assertEqual(properties(none, "electrical"), set())
        self.assertEqual(len({full.name, drops.name, none.name}), 3)

    def test_composition_is_additive_and_canonical(self) -> None:
        partial = precise_match(("M1", "M2"), electrical=(WiringDropMatch(),))
        standalone = EqualCouplingPerUnit(("M2", "M1"))
        a = self.build(*partial, standalone)
        b = self.build(standalone, *reversed(partial), standalone)
        full = self.build(*precise_match(("M1", "M2")))
        self.assertEqual(a.package, b.package)
        self.assertEqual(a.name, full.name)
        self.assertEqual(a.package, full.package)
        item = next(r for r in a.intents if r.property == "equal_coupling_per_unit")
        self.assertEqual(item.sources, ("EqualCouplingPerUnit",))
        self.assertIn("precise_match", a.describe_intents())

    def test_every_preset_asks_for_the_same_well_and_contact_positions(
        self,
    ) -> None:
        """GF180MCU's MP.13 and DFM.10, conditions of any matched pair:
        minimal's fourth and fifth properties, so every preset's, its five
        the same contract as their handwritten declarations, whose module
        has the same name."""
        for helper in (minimal_match, moderate_match, precise_match):
            for property in ("same_well", "same_contact_positions"):
                with self.subTest(helper=helper.__name__, property=property):
                    block = self.build(*helper(("M1", "M2")))
                    same = [r for r in block.intents if r.property == property]
                    self.assertEqual(len(same), 1)
                    self.assertEqual(same[0].category, "geometric")
                    self.assertEqual(same[0].sources, (helper.__name__,))
        members = ("M1", "M2")
        handwritten = self.build(
            UnitDevices(members),
            GateDirection(members),
            Proximity(members),
            SameWell(members),
            SameContactPositions(members),
        )
        self.assertEqual(handwritten.name, self.build(*minimal_match(members)).name)
        self.assertEqual(_groups(handwritten), {members: "MINIMAL"})
        without = self.build(
            UnitDevices(members),
            GateDirection(members),
            Proximity(members),
            SameContactPositions(members),
        )
        self.assertEqual(_groups(without), {members: "MINIMAL WITHOUT SAME WELL"})
        without = self.build(
            UnitDevices(members),
            GateDirection(members),
            Proximity(members),
            SameWell(members),
        )
        self.assertEqual(
            _groups(without), {members: "MINIMAL WITHOUT SAME CONTACT POSITIONS"}
        )

    def test_a_helper_without_some_of_its_intents(self) -> None:
        """`without=` leaves the named geometric intents out of the preset,
        its electrical ones kept; the set, as the hand-listed one, labels
        the group and names its module, whoever wrote it."""
        members = ("M1", "M2")
        block = self.build(*moderate_match(members, without=(SameWell, EndDummies)))
        geometric = {r.property for r in block.intents if r.category == "geometric"}
        self.assertNotIn("same_well", geometric)
        self.assertNotIn("end_dummies", geometric)
        self.assertEqual(len(geometric), 11)
        self.assertEqual(
            {r.property for r in block.intents if r.category == "electrical"},
            {"wiring_drop_match"},
        )
        self.assertEqual(
            _groups(block), {members: "MODERATE WITHOUT END DUMMIES AND SAME WELL"}
        )
        helper = self.build(*minimal_match(members, without=(SameWell,)))
        by_hand = self.build(
            UnitDevices(members),
            GateDirection(members),
            Proximity(members),
            SameContactPositions(members),
        )
        self.assertEqual(helper.name, by_hand.name)
        self.assertEqual(helper.package, by_hand.package)

    def test_without_refuses_what_the_preset_hasnt_and_leaving_out_all(
        self,
    ) -> None:
        members = ("M1", "M2")
        with self.assertRaisesRegex(ValueError, "CommonCentroid, which isn't one"):
            minimal_match(members, without=(CommonCentroid,))
        with self.assertRaisesRegex(ValueError, "leaves out every geometric intent"):
            minimal_match(
                members,
                without=(
                    UnitDevices,
                    GateDirection,
                    Proximity,
                    SameWell,
                    SameContactPositions,
                ),
            )
        # A tuple alone, before anything is read of it: an iterator read
        # by the check would be spent before the intents are left out.
        for given in (SameWell, [SameWell], iter((SameWell,)), None):
            with self.subTest(given=given):
                with self.assertRaisesRegex(ValueError, "takes a tuple"):
                    minimal_match(members, without=given)  # ty: ignore[invalid-argument-type]

    def test_labels_from_the_set(self) -> None:
        """A preset less some intents is named so, by the preset nearest the
        set; one that adds to its nearest preset is custom, as a minimal
        group with a common centroid; an empty set, electrical intents alone,
        is custom."""
        G = circuit_pb2.MatchGroup
        grade = circuit_intents.geometric_grade
        self.assertEqual(grade(circuit_intents.MINIMAL), "minimal")
        self.assertEqual(
            grade(
                set(circuit_intents.PRECISE) - {G.COMMON_CENTROID, G.COMPACT_PLACEMENT}
            ),
            "precise without common centroid and compact placement",
        )
        self.assertEqual(grade({*circuit_intents.MINIMAL, G.COMMON_CENTROID}), "custom")
        self.assertEqual(grade({G.COMMON_CENTROID}), "custom")
        self.assertEqual(grade(()), "custom")
        minimal, moderate = set(circuit_intents.MINIMAL), set(circuit_intents.MODERATE)
        precise = set(circuit_intents.PRECISE)
        # Precise less its own five and one of moderate's: moderate less it.
        self.assertEqual(
            grade(moderate - {G.NO_MIM_ABOVE}), "moderate without no MIM above"
        )
        self.assertEqual(grade(precise - (precise - moderate)), "moderate")
        self.assertEqual(
            grade(precise - {G.EQUAL_SECOND_MOMENTS}),
            "precise without equal second moments",
        )
        # Moderate, or precise, less every rule above minimal and one of
        # minimal's: minimal less it.
        self.assertEqual(
            grade(moderate - (moderate - minimal) - {G.GATE_DIRECTION}),
            "minimal without gate direction",
        )
        self.assertEqual(
            grade(precise - (precise - minimal) - {G.PROXIMITY}),
            "minimal without proximity",
        )
        # Minimal with four of moderate's own and two of precise's own:
        # 6 from minimal, 6 from moderate, 7 from precise; the tie goes to
        # minimal, which the set adds to, so it is custom.
        tie = {
            *minimal,
            G.CURRENT_DIRECTION,
            G.INTERDIGITATION,
            G.END_DUMMIES,
            G.EQUAL_WIRING,
            G.COMMON_CENTROID,
            G.EQUAL_SECOND_MOMENTS,
        }
        self.assertEqual(
            [len(tie ^ set(p)) for _, p in circuit_intents.PRESETS], [6, 6, 7]
        )
        self.assertEqual(grade(tie), "custom")

    def test_identical_intents_keep_all_origins(self) -> None:
        block = self.build(*precise_match(("M1", "M2")), CommonCentroid(("M2", "M1")))
        centroids = [r for r in block.intents if r.property == "common_centroid"]
        self.assertEqual(len(centroids), 1)
        self.assertEqual(centroids[0].sources, ("CommonCentroid", "precise_match"))

    def test_symmetry_and_matching_do_not_imply_electrical_equality(self) -> None:
        block = self.build(Symmetric(("M1", "M2")))
        self.assertFalse(any(r.category == "electrical" for r in block.intents))
        group = self.build(*minimal_match(("M1", "M2")))
        self.assertFalse(any(r.category == "structural" for r in group.intents))

    def test_electrical_override_cannot_cancel_another_declaration(self) -> None:
        block = self.build(
            Symmetric(("M1", "M2")),
            ParasiticSymmetry(),
            *precise_match(("M1", "M2"), electrical=()),
        )
        self.assertEqual(
            {r.property for r in block.intents if r.category == "electrical"},
            {"mirror-equivalent capacitance", "mirror-equivalent resistance"},
        )

    def test_validation_of_scopes_and_members(self) -> None:
        for value, message in (
            (ParasiticSymmetry(nets=("typo",)), "unknown net"),
            (
                ParasiticSymmetry(capacitance=False, resistance=False),
                "needs capacitance or resistance",
            ),
            (WiringDropMatch(), "at least two members"),
            (CommonCentroid(("M1", "typo")), "unknown 'typo'"),
        ):
            with (
                self.subTest(value=value),
                self.assertRaisesRegex(CircuitError, message),
            ):
                self.build(Symmetric(("M1", "M2")), value)
        with self.assertRaisesRegex(ValueError, "different group"):
            precise_match(("M1", "M2"), electrical=(WiringDropMatch(("M1", "M0")),))

    def test_mirror_scopes_combine_by_property(self) -> None:
        pair = Symmetric(("M1", "M2"))
        split = self.build(
            pair, ParasiticSymmetry(nets=("i1",)), ParasiticSymmetry(nets=("i2",))
        )
        combined = self.build(pair, ParasiticSymmetry(nets=("i2", "i1")))
        self.assertEqual(split.package, combined.package)
        full = self.build(pair, ParasiticSymmetry())
        redundant = self.build(
            pair, ParasiticSymmetry(), ParasiticSymmetry(nets=("i1",))
        )
        self.assertEqual(full.package, redundant.package)
        separate = self.build(
            pair,
            ParasiticSymmetry(capacitance=False),
            ParasiticSymmetry(resistance=False),
        )
        self.assertEqual(full.package, separate.package)
        self.assertTrue(all(r.sources for r in split.intents))
        with self.assertRaisesRegex(CircuitError, "needs capacitance or resistance"):
            self.build(
                pair,
                ParasiticSymmetry(),
                ParasiticSymmetry(capacitance=False, resistance=False),
            )

    def test_invalid_scope_cannot_be_hidden_by_a_global_intent(self) -> None:
        with self.assertRaisesRegex(CircuitError, "unknown net 'typo'"):
            self.build(
                Symmetric(("M1", "M2")),
                ParasiticSymmetry(),
                ParasiticSymmetry(nets=("typo",)),
            )

    def test_capacitance_exclusions_are_canonical_and_inspectable(self) -> None:
        structural = Symmetric(("M1", "M2"))
        expected = self.build(
            structural,
            ParasiticSymmetry(exclude_capacitances=(("o1", "vss"), ("i1", "t"))),
        )
        for pairs in (
            (("t", "i2"), ("vss", "o2")),
            (("o2", "vss"), ("i1", "t"), ("vss", "o1")),
        ):
            with self.subTest(pairs=pairs):
                actual = self.build(
                    ParasiticSymmetry(exclude_capacitances=pairs, source="author"),
                    structural,
                )
                self.assertEqual(actual.package, expected.package)
                self.assertEqual(canonical.canonicalize(actual.package), actual.package)
                capacitance = next(
                    r
                    for r in actual.intents
                    if r.property == "mirror-equivalent capacitance"
                )
                self.assertEqual(
                    capacitance.exclude_capacitances, (("i1", "t"), ("o1", "vss"))
                )
                self.assertEqual(capacitance.sources, ("author",))
                self.assertIn("except i1–t, o1–vss", actual.describe_intents())
        full = self.build(structural, ParasiticSymmetry())
        self.assertNotEqual(expected.name, full.name)

    def test_other_declarations_restore_excluded_comparisons(self) -> None:
        structural = Symmetric(("M1", "M2"))
        excluded = ParasiticSymmetry(exclude_capacitances=(("o1", "vss"),))
        full = self.build(structural, ParasiticSymmetry())
        for restoration in (
            ParasiticSymmetry(),
            ParasiticSymmetry(nets=("o2",), resistance=False),
        ):
            for declarations in ((excluded, restoration), (restoration, excluded)):
                with self.subTest(declarations=declarations):
                    actual = self.build(structural, *declarations)
                    self.assertEqual(actual.package, full.package)
        # An unrelated inclusion contributes no equality on the excluded pair.
        unchanged = self.build(
            structural, excluded, ParasiticSymmetry(nets=("i1",), resistance=False)
        )
        self.assertEqual(unchanged.package, self.build(structural, excluded).package)
        # Two global declarations retain only their common exceptions.
        overlap = self.build(
            structural,
            excluded,
            ParasiticSymmetry(exclude_capacitances=(("o2", "vss"), ("i2", "vss"))),
        )
        self.assertEqual(overlap.package, self.build(structural, excluded).package)

    def test_scoped_exclusions_combine_by_actual_comparison(self) -> None:
        structural = Symmetric(("M1", "M2"))
        a = ParasiticSymmetry(
            nets=("o1",),
            resistance=False,
            exclude_capacitances=(("o1", "vss"),),
        )
        b = ParasiticSymmetry(
            nets=("vss",),
            resistance=False,
            exclude_capacitances=(("i1", "vss"),),
        )
        expected = self.build(
            structural,
            ParasiticSymmetry(
                nets=("vss", "o1"),
                resistance=False,
                exclude_capacitances=(("i2", "vss"),),
            ),
        )
        for declarations in ((a, b), (b, a), (a, b, a)):
            self.assertEqual(
                self.build(structural, *declarations).package, expected.package
            )

    def test_invalid_exclusions_survive_union_for_validation(self) -> None:
        for value, message in (
            (ParasiticSymmetry(exclude_capacitances=(("o1", "typo"),)), "unknown net"),
            (ParasiticSymmetry(exclude_capacitances=(("o1", "o1"),)), "distinct nets"),
            (
                ParasiticSymmetry(exclude_capacitances=(("o1", "o2"),)),
                "own mirror image",
            ),
            (
                ParasiticSymmetry(nets=("i1",), exclude_capacitances=(("o1", "vss"),)),
                "outside the selected nets",
            ),
            (
                ParasiticSymmetry(
                    capacitance=False, exclude_capacitances=(("o1", "vss"),)
                ),
                "capacitance enabled",
            ),
        ):
            for extra in ((), (ParasiticSymmetry(),)):
                with (
                    self.subTest(value=value, extra=extra),
                    self.assertRaisesRegex(CircuitError, message),
                ):
                    self.build(Symmetric(("M1", "M2")), value, *extra)

    def test_intents_survive_hierarchy(self) -> None:
        child = self.build(*precise_match(("M1", "M2"), electrical=()))
        parent = Netlist()
        parent.place("X1", child, {pin: pin for pin in child.pins})
        block = parent.build("parent", _PAIR_PORTS)
        self.assertEqual(block.instance("X1").intents, child.intents)
        module = next(m for m in block.package.modules if m.name == child.name)
        self.assertEqual(module, child.module)


class PortGroupsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_port_groups_helper_and_hash_sensitivity(self) -> None:
        ungrouped = _diff_pair(self.pdk).build("pair", _PAIR_PORTS)
        grouped = _diff_pair(self.pdk).build(
            "pair",
            [
                port_group("inputs", [inp("i1"), inp("i2")]),
                port_group("outputs", [out("o1"), out("o2")]),
                port_group("tail_bias", [inp("bias")]),
                ground("vss"),
            ],
        )
        self.assertNotEqual(grouped.name, ungrouped.name)
        self.assertEqual(grouped.pins, ungrouped.pins)
        self.assertEqual(
            [g.name for g in grouped.port_groups],
            ["inputs", "outputs", "tail_bias"],
        )
        self.assertEqual(
            [p.name for p in grouped.port_group("inputs")],
            ["i1", "i2"],
        )
        self.assertEqual([p.name for p in grouped.port_group("tail_bias")], ["bias"])
        with self.assertRaisesRegex(KeyError, "available port groups"):
            grouped.port_group("missing")

        with self.assertRaisesRegex(SchematicError, "invalid port group name"):
            port_group("1bad", [inp("i1")])
        with self.assertRaisesRegex(SchematicError, "has no ports"):
            port_group("empty", [])
        with self.assertRaisesRegex(SchematicError, "nested port group"):
            port_group(
                "outer",
                [port_group("inner", [inp("i1")])],  # ty: ignore[invalid-argument-type]
            )
        with self.assertRaisesRegex(SchematicError, "already belongs to port group"):
            port_group("outer", [PortSpec("i1", group="inner")])
        with self.assertRaisesRegex(SchematicError, r"use port_group\(\.\.\.\)"):
            _diff_pair(self.pdk).build(
                "pair",
                [
                    PortSpec("i1", group="inputs"),
                    inp("i2"),
                    out("o1"),
                    out("o2"),
                    inp("bias"),
                    ground("vss"),
                ],
            )
        with self.assertRaisesRegex(SchematicError, "declared more than once"):
            _diff_pair(self.pdk).build(
                "pair",
                [
                    port_group("inputs", [inp("i1")]),
                    port_group("inputs", [inp("i2")]),
                    out("o1"),
                    out("o2"),
                    inp("bias"),
                    ground("vss"),
                ],
            )
        self.assertIsInstance(port_group("one", [inp("a")]), PortGroup)


class DifferentialPairTest(unittest.TestCase):
    pdk: Pdk

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_testing.load("gf180mcuD")

    def test_mismatched_pair_builds_canonicalizes_and_describes(self) -> None:
        core = self.pdk.device_class("core")
        m1_device = core.nmos(w=units.um(1.17), l=units.um(0.5))
        m2_device = core.nmos(w=units.um(1.0), l=units.um(0.5))
        tail_device = core.nmos(w=units.um(2.0), l=units.um(0.5))

        def build_pair(*extra_intents: Intent) -> Block:
            netlist = Netlist()
            netlist.add("M0", tail_device, d="t", g="bias", s="vss", b="vss")
            netlist.add("M1", m1_device, d="o1", g="i1", s="t", b="vss")
            netlist.add("M2", m2_device, d="o2", g="i2", s="t", b="vss")
            netlist.add_intents(*extra_intents)
            return netlist.build("mismatched_pair", _PAIR_PORTS)

        plain = build_pair()
        forward = build_pair(DifferentialPair(("M1", "M2")))
        reversed_dup = build_pair(
            DifferentialPair(("M2", "M1")), DifferentialPair(("M1", "M2"))
        )
        self.assertEqual(forward.differential_pairs, frozenset({("M1", "M2")}))
        self.assertEqual(forward.name, reversed_dup.name)
        self.assertNotEqual(forward.name, plain.name)
        self.assertIn(
            "structural: M1+M2: differential pair (from DifferentialPair)",
            forward.describe_intents(),
        )

    def test_overlaps_with_symmetric_and_mirrored(self) -> None:
        symmetric_pair = _diff_pair(self.pdk, ("M1", "M2"))
        symmetric_pair.add_intents(DifferentialPair(("M1", "M2")))
        block = symmetric_pair.build("pair", _PAIR_PORTS)
        self.assertEqual(block.differential_pairs, frozenset({("M1", "M2")}))

        ota = _ota(self.pdk)
        ota.add_intents(
            Mirrored(("M1", "M2")),
            Mirrored(("M3", "M4")),
            DifferentialPair(("M1", "M2")),
            ParasiticSymmetry(),
        )
        ota_block = ota.build("ota", _OTA_PORTS)
        self.assertEqual(ota_block.differential_pairs, frozenset({("M1", "M2")}))

    def test_refuses_invalid_differential_pairs(self) -> None:
        ota = _ota(self.pdk)
        ota.add_intents(DifferentialPair(("M1", "M3")))
        with self.assertRaisesRegex(CircuitError, "have different polarities"):
            ota.build("ota", _OTA_PORTS)

        core = self.pdk.device_class("core")
        nmos = core.nmos(w=units.um(1.0), l=units.um(0.5))
        rail_source = Netlist()
        rail_source.add("M1", nmos, d="o1", g="i1", s="vss", b="vss")
        rail_source.add("M2", nmos, d="o2", g="i2", s="vss", b="vss")
        rail_source.add_intents(DifferentialPair(("M1", "M2")))
        with self.assertRaisesRegex(CircuitError, "is a supply or ground"):
            rail_source.build(
                "rail_source",
                [inp("i1"), inp("i2"), out("o1"), out("o2"), ground("vss")],
            )

        same_gate = Netlist()
        same_gate.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
        same_gate.add("M1", nmos, d="o1", g="i1", s="t", b="vss")
        same_gate.add("M2", nmos, d="o2", g="i1", s="t", b="vss")
        same_gate.add("M3", nmos, d="o2", g="i2", s="t", b="vss")
        same_gate.add_intents(DifferentialPair(("M1", "M2")))
        with self.assertRaisesRegex(CircuitError, "both gates are on 'i1'"):
            same_gate.build("same_gate", _PAIR_PORTS)


if __name__ == "__main__":
    unittest.main()
