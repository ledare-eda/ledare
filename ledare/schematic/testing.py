# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Helpers for tests that build schematics: a fragment of a circuit
(`fragment`). Blocks can't import this module."""

from __future__ import annotations

from collections.abc import Callable

from ledare.schematic.schematic import Block, Netlist, PortSpec, inout


def fragment(
    netlist: Netlist, name: str, port: Callable[[str], PortSpec] = inout
) -> Block:
    """`netlist` built as block `name` with every net a port, `port`'s kind
    of one: a fragment of a circuit, for a test that needs only its parts.

    Every net being a port, every gate has a path to one, so validation's
    floating gates' check (schematics.md, "A gate needs a path to a port
    through channels and resistors") passes whatever the parts are. A
    fixture that is meant to meet that rule states its own ports instead."""
    return netlist.build(name, [port(net) for net in netlist.nets])
