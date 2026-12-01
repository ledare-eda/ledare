# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""flat_devices.py's walk, of blocks made up by hand: each device at every
level, in its order, by its flat name, with the instances that place it;
and where it refuses a block or walks one of several modules of a name, as
operating_point.py's walk did and ledare/signoff/voltages/devices.rs's
`flat_devices` does (devices_tests.rs)."""

from __future__ import annotations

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
        self.assertEqual(
            [
                (flat, instances, device.name)
                for flat, instances, device in flat_devices(dut)
            ],
            [
                ("R0", (), "R0"),
                ("XX1.R3", ("X1",), "R3"),
                ("XX1.XX3.R1", ("X1", "X3"), "R1"),
                ("XX1.XX3.R2", ("X1", "X3"), "R2"),
                ("XX2.R1", ("X2",), "R1"),
                ("XX2.R2", ("X2",), "R2"),
            ],
        )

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
