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
from ledare.toolbox.ngspice.compile import _subcircuits
from ledare.toolbox.spice import card_format_pb2


def subcircuits(
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    cards: card_format_pb2.CardFormat | None = None,
) -> str:
    """The SPICE text of every module of `package` as a subcircuit, on
    `pdk`, its descriptor and its cards' facts, `cards`, or its manifest's
    (`spice_card_format_path`), as LVS writes its reference netlist: a
    ValueError with the writer's words where a module can't be manufactured,
    or the writer refuses a device or a name."""
    return _subcircuits.subcircuits(
        package.SerializeToString(deterministic=True),
        pdk.descriptor.SerializeToString(deterministic=True),
        cards.SerializeToString(deterministic=True)
        if cards is not None
        else pdk_lib.spice_card_format_path(pdk).read_bytes(),
    )
