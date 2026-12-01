# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each device of a block, at every level of its hierarchy, by its name in
its flat netlist (`flat_devices`), as the pool's readings name it: what the
sign-off checks' fixtures and tests make up readings of, in Python. The
readings' programs walk a block alike in Rust
(ledare/signoff/voltages/devices.rs's `flat_devices`)."""

from __future__ import annotations

from collections.abc import Callable

from ledare.circuit import circuit_pb2, devices
from ledare.layout import names
from ledare.schematic.schematic import Block


def flat_devices(dut: Block) -> list[tuple[str, tuple[str, ...], circuit_pb2.Device]]:
    """Each device of `dut`, at every level of its hierarchy, by its name in
    its flat netlist (see `names.inside`), with the path of the instances
    that place it, () for a device of `dut`'s own module, ("X1", "X3") for
    one of X3 in X1: a module's own devices, then each instance's, in their
    order, as a testbench's held and metered copies number them
    (ledare/signoff/measure/transform.rs).

    As operating_point.py's walk did, and the Rust one does: raises the bare
    StopIteration of `Block.module` where `dut`'s top names no module of it;
    walks the last module of each name, as the map of them by name keeps it,
    where several share it, the top's too; and raises `devices.kind`'s
    ValueError for a device without a kind."""
    # `Block.module`, the first module of the top's name, for its bare
    # StopIteration where there is none.
    _ = dut.module
    modules = {module.name: module for module in dut.package.modules}
    found: list[tuple[str, tuple[str, ...], circuit_pb2.Device]] = []

    def walk(
        module: circuit_pb2.Module,
        flat: Callable[[str], str],
        instances: tuple[str, ...],
    ) -> None:
        for device in module.netlist.devices:
            devices.kind(device)
            found.append((flat(device.name), instances, device))
        for inner in module.netlist.instances:
            walk(
                modules[inner.module],
                lambda name, i=inner.name: flat(names.inside(i, name)),
                (*instances, inner.name),
            )

    walk(modules[dut.name], lambda name: name, ())
    return found
