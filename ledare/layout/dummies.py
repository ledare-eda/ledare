# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The dummy transistors that a layout reports, and the circuit that LVS
compares it with.

A layout's cell reports the dummies that its shapes draw beyond its
module's devices (`Cell.dummies`, cell.proto): the rows' dummy fingers at
their ends (`Transistors.dummies`), each a MOSFET of the module's nets,
its source and drain on one net and its gate on its bulk. The schematic
doesn't have them, so the checks that compare the layout's devices with
the schematic's are told of them:

* LVS compares the layout with the circuit as drawn (`drawn`): the
  schematic's, each module's netlist with the dummies of its cell added
  (`netlist`, the reference netlist that netgen reads), and each MIM
  capacitor that its cell turns a quarter with its width and length
  swapped, as Magic reads them in the cell's frame (the crate `turned`'s
  `swap`, devices/turned.rs). LVS then
  checks the dummies as it checks every device, by their connections and
  sizes, in the netlist that Magic extracts, which stays as extracted.
* The extraction's names check (the crate `net_names`' `check`) takes an extracted device
  on a reported dummy's nets as that dummy, with the dummies of the flat
  netlist (`names.dummy_devices`) from those of each module (`by_module`).
* The fingers' recognition (`fingers.py`) reads each cell's dummies from
  the cell itself.

Post-layout simulation has the dummies from extraction, as devices that
stay off and load the nets of the regions they share. The schematic's own
simulation, and the symmetry test's terminals (`names.matched`), don't.

The circuit as drawn is the crate `dummies` (devices/dummies.rs), which
`drawn` calls through ledare.layout._core (proposals/layout_in_rust.md,
step 3); `by_module` reads the cells, Python's until the cells are Rust.
`drawn` takes exactly what it states: `package` a circuit_pb2 `Package`,
`dummies` a dict of str to list of circuit_pb2 `Device`, and `turned`
None or a dict of str to frozenset of str, each a dict, list and frozenset
itself, not a subclass or another collection; anything else is a
TypeError that names its type. Each message is taken as protobuf's
serializer writes it, as every message of Ledare's is: one whose bytes
don't decode and encode back to themselves, as a field of another wire type
or a non-canonical encoding doesn't, is a ValueError, so that no field is
dropped or read otherwise than Python held it. Names are valid Unicode
text, as every netlist's are: a lone surrogate is a UnicodeEncodeError.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Cell
from ledare.pdk import pdk_pb2
from ledare.sim.compile.subcircuits import subcircuits

# Each module's dummies, by the module's name: its cell's.
ByModule = dict[str, list[circuit_pb2.Device]]

# Each module's devices that its cell turns a quarter, by the module's name,
# as `turned.by_module` gives them.
TurnedByModule = dict[str, frozenset[str]]


def by_module(cell: Cell) -> dict[str, list[circuit_pb2.Device]]:
    """The dummies that `cell` and the cells placed in it report, by the
    module that each cell lays out (its name); the modules whose cells
    report none are left out."""
    found: dict[str, list[circuit_pb2.Device]] = {}
    for name, placed in cell.cells().items():
        if placed.dummies:
            found[name] = list(placed.dummies)
    return found


def drawn(
    package: circuit_pb2.Package,
    dummies: ByModule,
    turned: TurnedByModule | None = None,
) -> circuit_pb2.Package:
    """`package` as drawn: each module's netlist with the `dummies` of its
    cell added to its devices, and the MIM capacitors that its cell turns a
    quarter (`turned`, by module, as `turned.by_module` gives them) with
    their width and length swapped (the crate `turned`'s `swap`). Its
    modules keep their names, which name the cells, so that LVS pairs each
    cell with its subcircuit. A ValueError of dummies of a module that the circuit
    hasn't, by the modules' names, or of a dummy named as a device or an
    instance of its module."""
    return _core.dummies_drawn(package, dummies, turned)


def netlist(
    package: circuit_pb2.Package,
    dummies: ByModule,
    pdk: pdk_pb2.Pdk,
    turned: TurnedByModule | None = None,
) -> str:
    """The reference netlist that LVS compares a layout with: every module
    of `package` as a subcircuit, with its cell's `dummies` and its turned
    capacitors (see `drawn`), by the deck compiler's writer of SPICE, as a
    layout's action writes it (`//ledare/sim:reference_netlist`)."""
    return subcircuits(drawn(package, dummies, turned), pdk)
