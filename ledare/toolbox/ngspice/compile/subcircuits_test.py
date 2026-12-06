# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`subcircuits`, a layout's reference netlist by the deck compiler's writer
of SPICE through its extension: a cell of every kind of device that a
layout's netlist writes, and a child cell placed twice, on each PDK, as
spice_writer.py wrote it when the writer moved to Rust
(testdata/subcircuits_<pdk>.spice); and the writer's refusals, with its
words."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulation as simulation_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import Netlist, inout
from ledare.toolbox.ngspice.compile import _subcircuits
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits

_PDKS = ("gf180mcuD", "sky130A")

# The writer's words of a MOSFET of -1 fingers.
_REFUSED_FINGERS = "MOSFET XMN has non-positive share -1"


def cell(pdk: pdk_lib.Pdk) -> circuit_pb2.Package:
    """A cell of the core class's NMOS and PMOS, of two fingers each, a
    resistor, a capacitor and a diode of each of the PDK's first classes,
    each of its least size, and a child cell of a resistor placed twice."""
    core = pdk.device_class("core")
    (resistor_class, *_) = pdk.descriptor.resistor_classes
    (capacitor_class, *_) = pdk.descriptor.capacitor_classes
    (diode_class, *_) = pdk.descriptor.diode_classes
    resistor = pdk.resistor_class(resistor_class.name).resistor(
        l=resistor_class.min_length_nm
    )
    child = Netlist()
    child.add("R", resistor, a="a", b="b", body="b")
    placed = child.build("child", [inout("a"), inout("b")])
    netlist = Netlist()
    width, length = 2 * core.min_width_nm, core.min_length_nm
    netlist.add(
        "MN",
        core.nmos(w=width, l=length, fingers=2),
        d="out",
        g="in",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP",
        core.pmos(w=width, l=length, fingers=2),
        d="out",
        g="in",
        s="vdd",
        b="vdd",
    )
    netlist.add("R", resistor, a="out", b="vss", body="vss")
    netlist.add(
        "C",
        pdk.capacitor_class(capacitor_class.name).capacitor(
            w=capacitor_class.min_width_nm, l=capacitor_class.min_length_nm
        ),
        a="out",
        b="vss",
    )
    netlist.add(
        "D",
        pdk.diode_class(diode_class.name).diode(
            w=diode_class.min_width_nm, l=diode_class.min_length_nm
        ),
        a="vss",
        c="out",
    )
    netlist.add("X1", placed, a="in", b="vss")
    netlist.add("X2", placed, a="out", b="vdd")
    ports = [inout(net) for net in ("in", "out", "vdd", "vss")]
    return netlist.build("cell", ports).package


def empty_module() -> circuit_pb2.Package:
    """A module of two ports and nothing in it."""
    module = circuit_pb2.Module(
        name="empty",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="b")],
        netlist=circuit_pb2.Netlist(nets=["a", "b"]),
    )
    return circuit_pb2.Package(top=module.name, modules=[module])


def external() -> circuit_pb2.Package:
    """A module of cards, as an extraction writes one."""
    spice = ".subckt ext a b\nR1 a mid 1000\nC1 mid b 1e-12\n.ends\n"
    module = circuit_pb2.Module(
        name="ext",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="b")],
        cards=cards_testing.cards(spice),
    )
    return circuit_pb2.Package(top=module.name, modules=[module])


def reversed_child(pdk: pdk_lib.Pdk) -> circuit_pb2.Package:
    """A child whose ports are declared in the other order than its parent
    connects them, with a dotted net and a bracketed one, placed in a
    parent."""
    (resistor_class, *_) = pdk.descriptor.resistor_classes
    resistor = pdk.resistor_class(resistor_class.name).resistor(
        l=resistor_class.min_length_nm
    )
    child = Netlist()
    child.add("R1", resistor, a="a", b="x.mid", body="y")
    child.add("R2", resistor, a="x.mid", b="bus[0]", body="y")
    child.add("R3", resistor, a="bus[0]", b="y", body="y")
    placed = child.build("child", [inout("y"), inout("a")])
    netlist = Netlist()
    netlist.add("X1", placed, a="in", y="out")
    return netlist.build("parent", [inout("in"), inout("out")]).package


def _golden(name: str) -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(
        own_path(f"ledare/toolbox/ngspice/compile/testdata/{name}.spice")
    )
    assert path is not None
    # The SPDX notice belongs to the checked-in fixture.
    return (
        Path(path)
        .read_text()
        .removeprefix(
            "* SPDX-FileCopyrightText: Lumiary AB\n"
            "* SPDX-License-Identifier: GPL-3.0-only\n\n"
        )
    )


class SubcircuitsTest(unittest.TestCase):
    def test_every_kind_of_device_and_a_child_placed_twice(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                self.assertEqual(
                    subcircuits(cell(pdk), pdk),
                    _golden(f"subcircuits_{name}"),
                )

    def test_empty_external_and_reversed_ports(self) -> None:
        """An empty package, a module with nothing in it, a module of SPICE
        text, and a child whose ports are in the other order than its
        parent's connections, with dotted and bracketed nets, as
        spice_writer.py wrote them (testdata/<case>_<pdk>.spice)."""
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            for case, package in (
                ("empty_package", circuit_pb2.Package()),
                ("empty_module", empty_module()),
                ("external", external()),
                ("reversed_child", reversed_child(pdk)),
            ):
                with self.subTest(pdk=name, case=case):
                    self.assertEqual(
                        subcircuits(package, pdk),
                        _golden(f"{case}_{name}"),
                    )

    def test_a_device_that_validation_rules_out_is_refused(self) -> None:
        """A MOSFET of -1 fingers, which circuit validation
        (ledare/circuit/validate.py) rules out of every circuit that Ledare
        builds, and which spice_writer.py wrote as `m=-1`, is refused."""
        pdk = pdk_testing.load("sky130A")
        package = cell(pdk)
        (top,) = [m for m in package.modules if m.name == package.top]
        (mosfet,) = [d for d in top.netlist.devices if d.name == "MN"]
        mosfet.mosfet.fingers = -1
        with self.assertRaises(ValueError) as raised:
            subcircuits(package, pdk)
        self.assertEqual(str(raised.exception), _REFUSED_FINGERS)

    def test_a_module_that_cant_be_manufactured_is_refused(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        package = cell(pdk)
        package.modules[0].kind = circuit_pb2.Module.TESTBENCH
        with self.assertRaises(ValueError) as raised:
            subcircuits(package, pdk)
        self.assertEqual(
            str(raised.exception), f"{package.modules[0].name} cannot be manufactured"
        )

    def test_messages_that_dont_decode_are_refused(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        descriptor = pdk.descriptor.SerializeToString()
        simulation = simulation_lib.simulation_of(pdk).SerializeToString()
        with self.assertRaisesRegex(ValueError, "^the circuit doesn't decode: "):
            _subcircuits.subcircuits(b"\x0a", descriptor, simulation)
        package = cell(pdk).SerializeToString()
        with self.assertRaisesRegex(
            ValueError, "^the PDK's descriptor doesn't decode: "
        ):
            _subcircuits.subcircuits(package, b"\x0a", simulation)
        with self.assertRaisesRegex(
            ValueError, "^the PDK's simulator's configuration doesn't decode: "
        ):
            _subcircuits.subcircuits(package, descriptor, b"\x0a")


if __name__ == "__main__":
    unittest.main()
