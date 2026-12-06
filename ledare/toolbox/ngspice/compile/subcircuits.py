# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every module of a circuit as a subcircuit: the reference netlist that LVS
compares a layout with, by the deck compiler's writer of SPICE (the
extension `_subcircuits`, subcircuits_extension.rs), the one writer of it,
which `//ledare/toolbox/lvs:reference_netlist` runs for every layout's
action and a test's or a tool's process runs here
(ledare/layout/reference_netlist.py's `netlist`)."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import _subcircuits


def subcircuits(package: circuit_pb2.Package, pdk: pdk_lib.Pdk) -> str:
    """The SPICE text of every module of `package` as a subcircuit, on
    `pdk`, its descriptor and its simulator's configuration
    (`simulation.simulation_of`): a ValueError with the writer's words where a
    module can't be manufactured, or the writer refuses a device or a
    name."""
    return _subcircuits.subcircuits(
        package.SerializeToString(deterministic=True),
        pdk.descriptor.SerializeToString(deterministic=True),
        simulation_lib.simulation_of(pdk).SerializeToString(deterministic=True),
    )
