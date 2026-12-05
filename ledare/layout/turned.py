# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The MIM capacitors and resistors that a layout draws turned a quarter, and
what LVS and the extraction make of them (decisions/layout_library.md, "A cell
records each MIM capacitor and resistor that it turns a quarter, ...").

A cell records the devices of its module whose drawing it turns a quarter,
in its own frame, and of a MIM capacitor the top plates of its units that
it turns (cell.proto's `Geometry.turned`). Magic reads a MIM capacitor's
width along x, so it reads such a capacitor's width and length swapped:

* LVS compares each cell in its own frame, a placed cell by itself
  (ledare/toolbox/lvs/lvs.rs), so its reference states each capacitor that
  the cell itself turns a quarter swapped (`swap`, which dummies.py's
  `drawn` applies to each module by `by_module`), whatever turns the
  placements above it give it.
* The extraction that post-layout simulation reads is flat, in the top
  cell's frame, so a capacitor's unit stands turned there where its own
  cell's turn and the placements above it, composed, turn it a quarter
  (`standing`, each such unit's top plate in the top cell's frame). The
  extraction finds each extracted capacitor by its plate, at the point of
  it that Magic gives, and gives each that stands turned the schematic's
  width and length back, which a model may read apart, as sky130A's MIM
  model's series resistance reads its length over its width (`intended`).

A resistor turned a quarter is recorded too, for the subcells that compose
the record (proposals/done/stick_hierarchy.md, Phase 2), but Magic reads its
width and length along its strip, whatever its turn, so neither LVS nor the
extraction changes it.

The functions are the crate `turned` (devices/turned.rs), which the Rust
that makes the reference netlist and the extraction calls: `swap` for the
reference (devices/dummies.rs), `standing` and `intended` for the
extraction (ledare/toolbox/extraction). Of them this module calls one through
ledare.layout._core (proposals/done/layout_in_rust.md, step 3): `by_module`,
which every drawing calls. It takes exactly what it states, `library` a
cell_pb2 `Library`, not a subclass or another message; anything else is a
TypeError that names its type. It reads each cell's name and turned records
through the message, as its Python did, so that it never serializes the
library's shapes: a library that holds a field of another wire type or an
unknown one is read as the Python read it.
"""

from __future__ import annotations

from ledare.layout import _core, cell_pb2

# Each module's devices that its cell turns a quarter, in its own frame, by
# the module's name.
ByModule = dict[str, frozenset[str]]


def by_module(library: cell_pb2.Library) -> ByModule:
    """The devices that each cell of `library` turns a quarter in its own
    frame, by the module that the cell lays out (its name); the cells that
    turn none are left out."""
    return _core.turned_by_module(library)
