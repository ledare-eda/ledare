# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""flat_devices.py's walk, of blocks made up by hand, through its extension
as its callers import it: each device at every level, in its order, by its
flat name, with the instances that place it; and where it refuses a block,
each refusal of its Python class, or walks one of several modules of a
name, as operating_point.py's walk did and ledare/signoff/voltages/
devices.rs's `flat_devices` does (devices_tests.rs); and where it parts
from that walk: copies of the devices, the readings' programs' decoding,
and a hierarchy of any depth."""

from __future__ import annotations

import sys
import unittest

from ledare.circuit import circuit_pb2
from ledare.schematic.schematic import Block
from ledare.signoff.flat_devices import flat_devices


def _resistor(name: str, a: str, b: str) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name=name, ideal_resistor=circuit_pb2.IdealResistor(a=a, b=b, ohms=1e3)
    )


def _module(
    name: str,
    devices: list[circuit_pb2.Device],
    instances: tuple[tuple[str, str], ...] = (),
) -> circuit_pb2.Module:
    """The module `name` of `devices` and of each instance, its name and its
    module's."""
    return circuit_pb2.Module(
        name=name,
        ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="b")],
        netlist=circuit_pb2.Netlist(
            nets=["a", "b", "mid"],
            devices=devices,
            instances=[
                circuit_pb2.Instance(
                    name=instance,
                    module=module,
                    connections=[
                        circuit_pb2.Connection(port="a", net="a"),
                        circuit_pb2.Connection(port="b", net="mid"),
                    ],
                )
                for instance, module in instances
            ],
        ),
    )


class FlatDevicesTest(unittest.TestCase):
    def test_each_device_at_every_level(self) -> None:
        """A module's own devices, then each instance's, in their order, each
        by its name in the flat netlist, with the instances that place it."""
        leaf = _module("leaf", [_resistor("R1", "a", "b"), _resistor("R2", "b", "a")])
        middle = _module("middle", [_resistor("R3", "a", "b")], (("X3", "leaf"),))
        top = _module(
            "top", [_resistor("R0", "a", "mid")], (("X1", "middle"), ("X2", "leaf"))
        )
        dut = Block(circuit_pb2.Package(top="top", modules=[leaf, middle, top]))
        found = flat_devices(dut)
        self.assertEqual(
            [(flat, instances, device.name) for flat, instances, device in found],
            [
                ("R0", (), "R0"),
                ("XX1.R3", ("X1",), "R3"),
                ("XX1.XX3.R1", ("X1", "X3"), "R1"),
                ("XX1.XX3.R2", ("X1", "X3"), "R2"),
                ("XX2.R1", ("X2",), "R1"),
                ("XX2.R2", ("X2",), "R2"),
            ],
        )
        # The leaf placed twice gives two equal copies of its R1, where the
        # Python walk gave the package's own message twice.
        self.assertEqual(found[2][2], found[4][2])
        self.assertIsNot(found[2][2], found[4][2])

    def test_a_device_without_a_kind(self) -> None:
        """A device of no kind, at any level, raises `devices.kind`'s
        ValueError, as the old walk's terminals did."""
        bare = circuit_pb2.Device(name="R9")
        leaf = _module("leaf", [_resistor("R1", "a", "b"), bare])
        top = _module("top", [], (("X1", "leaf"),))
        dut = Block(circuit_pb2.Package(top="top", modules=[leaf, top]))
        with self.assertRaisesRegex(ValueError, "^device 'R9' has no kind$"):
            flat_devices(dut)

    def test_several_modules_of_a_name(self) -> None:
        """Of several modules of the top's name, or an instance's module's,
        the last is walked, as the map of the modules by name keeps it."""
        first = _module("top", [_resistor("R1", "a", "b")])
        last = _module("top", [_resistor("R2", "a", "b")], (("X1", "leaf"),))
        leaves = [
            _module("leaf", [_resistor("RA", "a", "b")]),
            _module("leaf", [_resistor("RB", "a", "b")]),
        ]
        dut = Block(circuit_pb2.Package(top="top", modules=[first, last, *leaves]))
        self.assertEqual([flat for flat, _, _ in flat_devices(dut)], ["R2", "XX1.RB"])

    def test_a_module_that_the_circuit_lacks_and_a_cycle(self) -> None:
        """An instance of a module that the circuit lacks is the KeyError of
        the module's name, as the map of the modules by name raised it; a
        cycle of modules, which the Python recursed through without end,
        its RecursionError."""
        lacking = Block(
            circuit_pb2.Package(
                top="top", modules=[_module("top", [], (("X1", "gone"),))]
            )
        )
        with self.assertRaises(KeyError) as raised:
            flat_devices(lacking)
        self.assertEqual(raised.exception.args, ("gone",))
        cycle = Block(
            circuit_pb2.Package(
                top="top",
                modules=[
                    _module("top", [], (("X1", "loop"),)),
                    _module("loop", [_resistor("R1", "a", "b")], (("X2", "loop"),)),
                ],
            )
        )
        with self.assertRaisesRegex(
            RecursionError, "^maximum recursion depth exceeded$"
        ):
            flat_devices(cycle)

    def test_a_hierarchy_deeper_than_pythons_recursion(self) -> None:
        """A chain of modules deeper than Python's recursion limit, with a
        resistor at its end, is walked, where the Python walk's recursion
        raised RecursionError."""
        depth = sys.getrecursionlimit() + 100
        chain = [
            _module(f"m{level}", [], (("X1", f"m{level + 1}"),))
            for level in range(depth)
        ]
        leaf = _module(f"m{depth}", [_resistor("R1", "a", "b")])
        dut = Block(circuit_pb2.Package(top="m0", modules=[*chain, leaf]))
        self.assertEqual(
            [
                (flat, instances, device.name)
                for flat, instances, device in flat_devices(dut)
            ],
            [("XX1." * depth + "R1", ("X1",) * depth, "R1")],
        )

    def test_a_field_of_the_wrong_wire_type(self) -> None:
        """A device whose name, a string, comes again as a varint, which
        Python's protobuf keeps as an unknown field, is a package that the
        readings' programs don't decode: a ValueError, where the Python walk
        returned the device."""
        device = circuit_pb2.Device.FromString(
            _resistor("R1", "a", "b").SerializeToString() + b"\x08\x01"
        )
        self.assertEqual(device.name, "R1")
        dut = Block(circuit_pb2.Package(top="top", modules=[_module("top", [device])]))
        with self.assertRaisesRegex(ValueError, "^the package doesn't decode: "):
            flat_devices(dut)

    def test_a_top_of_no_module(self) -> None:
        """A block whose top names no module of it raises `Block.module`'s
        bare StopIteration."""
        dut = Block(
            circuit_pb2.Package(
                top="top", modules=[_module("other", [_resistor("R1", "a", "b")])]
            )
        )
        with self.assertRaises(StopIteration) as raised:
            flat_devices(dut)
        self.assertEqual(str(raised.exception), "")


if __name__ == "__main__":
    unittest.main()
