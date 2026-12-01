# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The deck compiler's netlister for Ledare's tests (the extension
`_netlister`, netlister_testing_extension.rs): what it writes of a circuit,
which a test holds to what LVS, ngspice or a layout's units make of it; and
of a Monte Carlo sample, the units of each draw that it deals. A ValueError
with the netlister's words where it refuses the circuit."""

from __future__ import annotations

from collections.abc import Mapping

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.sim.compile import _netlister


def circuit(
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk | None,
    stress_scales: Mapping[str, float] | None = None,
) -> str:
    """The SPICE text of `package` on the PDK whose descriptor is `pdk`, or
    none: its subcircuits, then its top module, without a title, analyses
    or models; each module of `stress_scales`, by its name, at its scale of
    Ledare's estimate of each finger's stress."""
    text, _ = _netlister.circuit(
        _bytes(package),
        _bytes(pdk) if pdk else None,
        stress_scales=dict(stress_scales) if stress_scales is not None else None,
    )
    return text


def dealt(package: circuit_pb2.Package, pdk: pdk_pb2.Pdk) -> list[tuple[str, ...]]:
    """The units of each draw that a Monte Carlo sample of `package` on
    `pdk` deals, in their order, each draw one device's or one finger's."""
    _, draws = _netlister.circuit(_bytes(package), _bytes(pdk), deal=True)
    return [tuple(units) for units in draws]


def _bytes(message: circuit_pb2.Package | pdk_pb2.Pdk) -> bytes:
    return message.SerializeToString(deterministic=True)
