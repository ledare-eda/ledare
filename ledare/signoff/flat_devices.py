# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each device of a block, at every level of its hierarchy, by its name in
its flat netlist (`flat_devices`), as the pool's readings name it: what the
sign-off checks' fixtures and tests make up readings of. The walk is the
readings' programs' own, in Rust (ledare/signoff/voltages/devices.rs's
`flat_devices`), which this calls through its extension,
`ledare.signoff._flat_devices`."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.schematic.schematic import Block
from ledare.signoff import _flat_devices


def flat_devices(dut: Block) -> list[tuple[str, tuple[str, ...], circuit_pb2.Device]]:
    """Each device of `dut`, at every level of its hierarchy, by its name in
    its flat netlist (see `names.inside`), with the path of the instances
    that place it, () for a device of `dut`'s own module, ("X1", "X3") for
    one of X3 in X1: a module's own devices, then each instance's, in their
    order, as a testbench's held and metered copies number them
    (ledare/signoff/measure/transform.rs).

    As operating_point.py's walk did: raises a bare StopIteration, as
    `Block.module` does, where `dut`'s top names no module of it; walks the
    last module of each name, as the map of them by name keeps it, where
    several share it, the top's too; raises `devices.kind`'s ValueError for
    a device without a kind, a KeyError of a module that a circuit lacks,
    and a RecursionError of a cycle of modules.

    Where it parts from that walk, which returned the package's own messages
    and recursed, as the callers, which only read the devices, don't mind:
    each device is a copy, decoded from the walk's bytes, so that a leaf
    placed twice gives two equal messages, not one, and an unknown field
    comes back in its shortest encoding; a package that the readings'
    programs don't decode, as one with a field of the wrong wire type, which
    Python's protobuf keeps as an unknown field, raises a ValueError, as
    they refuse it; and a hierarchy without a cycle is walked at any depth,
    where the Python's recursion stopped at Python's limit."""
    found = _flat_devices.flat_devices(dut.package.SerializeToString())
    return [
        (flat, tuple(instances), circuit_pb2.Device.FromString(device))
        for flat, instances, device in found
    ]
