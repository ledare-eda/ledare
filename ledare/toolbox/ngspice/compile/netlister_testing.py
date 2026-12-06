# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The deck compiler's netlister for Ledare's tests (the extension
`_netlister`, netlister_testing_extension.rs): what it writes of a circuit,
which a test holds to what LVS, ngspice or a layout's units make of it; of
a Monte Carlo sample, the units of each draw that it deals; and the devices
that ngspice builds of it, by the names that it gives them. A ValueError
with the netlister's words where it refuses the circuit."""

from __future__ import annotations

from collections.abc import Mapping

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import _netlister


def circuit(
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk | None,
    stress_scales: Mapping[str, float] | None = None,
) -> str:
    """The SPICE text of `package` on `pdk`, its descriptor and its
    simulator's configuration, or on none: its subcircuits, then its top
    module, without a title, analyses or models; each module of
    `stress_scales`, by its name, at its scale of Ledare's estimate of each
    finger's stress."""
    text, _, _ = _netlister.circuit(
        _bytes(package),
        *_process(pdk),
        stress_scales=dict(stress_scales) if stress_scales is not None else None,
    )
    return text


def dealt(package: circuit_pb2.Package, pdk: pdk_lib.Pdk) -> list[tuple[str, ...]]:
    """The units of each draw that a Monte Carlo sample of `package` on
    `pdk` deals, in their order, each draw one device's or one finger's."""
    _, draws, _ = _netlister.circuit(_bytes(package), *_process(pdk), deal=True)
    return [tuple(units) for units in draws]


def devices(
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    cell_devices: cell_devices_pb2.CellDevices,
) -> list[str]:
    """The devices that ngspice builds of `package` on `pdk`, by the names
    that it gives them, in the netlist's order, of the PDK's file of the
    devices of its subcircuit cells."""
    _, _, found = _netlister.circuit(
        _bytes(package), *_process(pdk), cell_devices=_bytes(cell_devices)
    )
    return found


def _process(
    pdk: pdk_lib.Pdk | None,
) -> tuple[bytes | None, bytes | None, bytes | None]:
    """`pdk`'s descriptor, its simulator's configuration and its cards'
    facts, serialized, or none of them."""
    if pdk is None:
        return (None, None, None)
    return (
        _bytes(pdk.descriptor),
        _bytes(simulation_lib.simulation_of(pdk)),
        _bytes(simulation_lib.cards_of(pdk)),
    )


def _bytes(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)
