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
  swapped, as Magic reads them in the cell's frame (`turned.py`). LVS then
  checks the dummies as it checks every device, by their connections and
  sizes, in the netlist that Magic extracts, which stays as extracted.
* The extraction's names check (`names.check`) takes an extracted device
  on a reported dummy's nets as that dummy, with the dummies of the flat
  netlist (`names.dummy_devices`) from those of each module (`by_module`).
* The fingers' recognition (`fingers.py`) reads each cell's dummies from
  the cell itself.

Post-layout simulation has the dummies from extraction, as devices that
stay off and load the nets of the regions they share. The schematic's own
simulation, and the symmetry test's terminals (`names.matched`), don't.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ledare.circuit import circuit_pb2
from ledare.layout import turned as turned_lib
from ledare.layout.cell import Cell
from ledare.pdk import pdk_pb2
from ledare.sim import spice_writer

# Each module's dummies, by the module's name: its cell's.
ByModule = Mapping[str, Sequence[circuit_pb2.Device]]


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
    turned: turned_lib.ByModule | None = None,
) -> circuit_pb2.Package:
    """`package` as drawn: each module's netlist with the `dummies` of its
    cell added to its devices, and the MIM capacitors that its cell turns a
    quarter (`turned`, by module, as `turned.by_module` gives them) with
    their width and length swapped (`turned.swap`). Its modules keep their
    names, which name the cells, so that LVS pairs each cell with its
    subcircuit."""
    copy = circuit_pb2.Package()
    copy.CopyFrom(package)
    names = {module.name for module in copy.modules}
    unknown = sorted(set(dummies) - names)
    if unknown:
        raise ValueError(
            f"dummies of {', '.join(unknown)}, which the circuit has no module of"
        )
    for module in copy.modules:
        turned_lib.swap(module, (turned or {}).get(module.name, ()))
        added = dummies.get(module.name, ())
        if not added:
            continue
        taken = {d.name for d in module.netlist.devices}
        taken |= {i.name for i in module.netlist.instances}
        for device in added:
            if device.name in taken:
                raise ValueError(
                    f"{module.name} has a device or instance {device.name}, the name "
                    "of one of its cell's dummies"
                )
            module.netlist.devices.add().CopyFrom(device)
    return copy


def netlist(
    package: circuit_pb2.Package,
    dummies: ByModule,
    pdk: pdk_pb2.Pdk,
    turned: turned_lib.ByModule | None = None,
) -> str:
    """The reference netlist that LVS compares a layout with: every module
    of `package` as a subcircuit, with its cell's `dummies` and its turned
    capacitors (see `drawn`)."""
    return spice_writer.subcircuits(drawn(package, dummies, turned), pdk)
