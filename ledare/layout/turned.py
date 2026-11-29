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
  (signoff/lvs/lvs.rs), so its reference states each capacitor that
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

The functions are the crate `turned` (devices/turned.rs), which this module
calls through ledare.layout._core (proposals/done/layout_in_rust.md, step 3).
They take exactly what they state: `library` a cell_pb2 `Library`, `pdk` a
pdk_pb2 `Pdk`, `module` a circuit_pb2 `Module`, `turned` a set or frozenset
of str, `spice` an external_spice `Spice` of `Card`s and strs, `points` a
dict of str to a tuple of two ints and `plates` a list or tuple of tuples of
four ints, each a dict, set, frozenset, list or tuple itself, not a
subclass or another collection; anything else is a TypeError that names its
type. `standing`, `swap` and `intended` take each message as protobuf's
serializer writes it, as every message of Ledare's is: one whose bytes
don't decode and encode back to themselves, as a field of another wire
type or a non-canonical encoding doesn't, is a ValueError, so that no field
is dropped or read otherwise than Python held it. `by_module`, which every
drawing calls, reads each cell's name and turned records through the
message instead, as its Python did, so that it never serializes the
library's shapes: it reads a library that the others would refuse as the
Python read it. Names are valid Unicode text: a lone surrogate is a
UnicodeEncodeError. A length is an int of 64 bits: past them, an
OverflowError, and a plate that `standing` would place past them too. A
cell that places itself, at any depth, is a RecursionError of `standing`,
as Python's recursion was, and a hierarchy of any depth else is walked,
where Python's recursion ended past its limit. `intended` reads each card's `name`, `cell` and
`words`, raises the KeyError of a swapped card's missing width or length,
or of a card that shares a swapped card's name and is of no capacitor
class's cell, and makes the cards it swaps and the netlist anew with
`dataclasses.replace`.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.circuit.external_spice import Spice
from ledare.layout import _core, cell_pb2
from ledare.pdk import pdk_pb2

# Each module's devices that its cell turns a quarter, in its own frame, by
# the module's name.
ByModule = dict[str, frozenset[str]]

# A rectangle in nm, (x0, y0, x1, y1).
Box = tuple[int, int, int, int]


def by_module(library: cell_pb2.Library) -> ByModule:
    """The devices that each cell of `library` turns a quarter in its own
    frame, by the module that the cell lays out (its name); the cells that
    turn none are left out."""
    return _core.turned_by_module(library)


def standing(library: cell_pb2.Library, pdk: pdk_pb2.Pdk) -> list[Box]:
    """The top plates of the MIM capacitors' units of `library`'s top cell
    and of the cells placed in it, at any depth, that stand turned a quarter
    in the top cell's frame, there, sorted: each plate, a shape of a
    capacitor class's plate layer, that its own cell turns a quarter (its
    record's `plates`) or not, and that the placements from the top down to
    that cell turn a quarter more, an odd number of quarter turns in all; a
    mirror swaps no width for a length."""
    return _core.turned_standing(library, pdk)


def swap(module: circuit_pb2.Module, turned: set[str] | frozenset[str]) -> None:
    """`module`, in place, with the width and the length of each of its MIM
    capacitors that `turned` names swapped, as Magic reads one that its
    cell turns a quarter."""
    _core.turned_swap(module, turned)


def intended(
    spice: Spice,
    pdk: pdk_pb2.Pdk,
    points: dict[str, tuple[int, int]],
    plates: list[Box] | tuple[Box, ...],
) -> Spice:
    """`spice`, a flat extracted netlist, with the width and the length of
    each MIM capacitor whose unit stands turned a quarter swapped back to
    its schematic's: each card of a capacitor class's cell, or the cell
    that Magic extracts it as, whose point (`points`, by the card's name, in
    nm, a corner of its top plate, as Magic's .res.ext file gives it) is on
    one of `plates`, those that stand turned (`standing`)."""
    return _core.turned_intended(spice, pdk, points, plates)
