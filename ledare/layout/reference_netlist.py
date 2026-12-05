# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The reference netlist that LVS compares a layout with, in a test's or a
tool's process: the circuit as drawn (`dummies.drawn`), every module as a
subcircuit, by the ngspice simulator's writer of SPICE
(ledare/toolbox/ngspice/compile, `subcircuits`), as a layout's action writes
it (`//ledare/toolbox/lvs:reference_netlist`).

A module of its own, apart from `dummies`, whose drawing the block under test
loads, so that no framework program links the deck compiler for it; testonly,
as only tests and `verified` write it here."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.dummies import ByModule, TurnedByModule, drawn
from ledare.pdk import pdk as pdk_lib
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits


def netlist(
    package: circuit_pb2.Package,
    dummies: ByModule,
    pdk: pdk_lib.Pdk,
    turned: TurnedByModule | None = None,
) -> str:
    """The reference netlist that LVS compares a layout with, on `pdk`, its
    descriptor and its simulator's configuration: every module
    of `package` as a subcircuit, with its cell's `dummies` and its turned
    capacitors (see `dummies.drawn`), by the deck compiler's writer of SPICE,
    as a layout's action writes it (`//ledare/toolbox/lvs:reference_netlist`)."""
    return subcircuits(drawn(package, dummies, turned), pdk)
