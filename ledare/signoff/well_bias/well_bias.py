"""The well bias's check of a block's circuit: each body on a net of a port
whose role the PDK's rule asks for, in the sign-off report's findings
(docs/proposals/done/signoff.md, "Well bias").

GF180MCU's LU.9 and LU.10 put n-well taps on the highest potential and the
substrate on the lowest. The check holds them in their static form, by the
roles of the block's ports (decision 6): a body that is an n-well on a net
of a `SUPPLY` port, and one that is the substrate on a net of a `GROUND`
port. Ledare draws no isolated p-well, and a resistor's body is the
substrate under it (`ResistorLayout` in ledare/pdk/pdk.proto), so a
PMOS's body is an n-well, and an NMOS's or a resistor's is the substrate;
so is a diode's, by its class's junction (`DiodeClass.junction`): the
n-well of P+ diffusion in one, its cathode, and the substrate of N+
diffusion in it, its anode.

It holds each second ring so too (`ring_findings`), a ring of the other
region's taps around a stated forward-biased junction's ring (cell.proto's
`GuardRing.around`), whose taps tie an n-well or the substrate that no
device's body names: a well's taps' second ring on a net of a `SUPPLY`
port, GF180MCU's IO.1 (a2) "connected to the most positive supply", and a
substrate's on a net of a `GROUND` port, IO.3 (a2)'s "lowest potential",
read as LU.9 and LU.10 are, from the cells that the layout draws, each
ring's net as the block's module connects it.

It reads the circuit alone, flat: the block's own module and the modules
that it places, at every level, each body's net as the block's module
connects it, so that a child's body on its own port is held where its
parent joins that port. A module of SPICE text, whose bodies it can't
see, is its error. Its item is the device, by its path as every item that
names a device names it (`items.device`: "M3", "X1:M3"). The rule states
no figure, so a finding has value, limit and ratio 0, and every one falls
short; its `context` says where the body is and what the rule asks for.
The descriptor's answer says whether it runs: by its rules (`limits`),
which name the source's rule for each body; a hazard that a deck answers
is DRC's, and one that is unchecked the report lists without a finding.

The check is the crate `well_bias`' (well_bias.rs), which this module calls
through the sign-off report's extension, `ledare.signoff._report`, the
circuit and the answer crossing as their bytes, and the cells as what each
records of its guard rings and the cells that it places, each cell once
(`_cells`) (proposals/layout_in_rust.md, step 15a)."""

from __future__ import annotations

from collections.abc import Iterator, Mapping
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, GuardRingStatement
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.messages import serialized

HAZARD = "well_bias"


class WellBiasError(ValueError):
    """The check can't see a body of the circuit."""


# A diode class's junction, by its cell (`junctions`).
Junctions = Mapping[str, pdk_pb2.DiodeClass.Junction]


def junctions(descriptor: pdk_pb2.Pdk) -> dict[str, pdk_pb2.DiodeClass.Junction]:
    """Each diode class's junction, by its cell, which says which of a
    diode's terminals is its body."""
    return {c.cell: c.junction for c in descriptor.diode_classes}


def findings(
    package: circuit_pb2.Package, hazard: signoff_pb2.WellBias, diodes: Junctions
) -> list[report_pb2.SignoffFinding]:
    """The well bias's findings of the circuit `package`, its top module
    the block's: each device whose body isn't on a net of a port of the
    role that its kind asks for, by its item, a diode's by its class's
    junction in `diodes` (`junctions`); none where the PDK doesn't answer
    the hazard by its rules. Raises a WellBiasError where a module is SPICE
    text, whose bodies it can't see."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = _report.well_bias_findings(
        serialized(package, circuit_pb2.Package, "modules"),
        serialized(hazard, signoff_pb2.WellBias, "limits"),
        list(diodes.items()),
        WellBiasError,
    )
    return [report_pb2.SignoffFinding.FromString(f) for f in found]


@dataclass(frozen=True)
class Ring:
    """A second ring, as the block's own module connects its net."""

    # The ring, as an item names it: its name, by the path of the instances
    # that place its cell ("second", "X1:second").
    item: str
    # Whether its taps are a well's, in an n-well, rather than the
    # substrate's.
    n_well: bool
    # The ring that it surrounds.
    around: str
    net: str
    path: tuple[str, ...]


def ring_findings(
    cell: Cell, package: circuit_pb2.Package, hazard: signoff_pb2.WellBias
) -> list[report_pb2.SignoffFinding]:
    """The well bias's findings of the second rings of `cell` and the cells
    that it places (`second_rings`), whose circuit is `package`: each whose
    net isn't a net of a port of the role that its taps' region asks for,
    as a body's (`findings`); none where the PDK doesn't answer the hazard
    by its rules."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    circuit = serialized(package, circuit_pb2.Package, "modules")
    answer = serialized(hazard, signoff_pb2.WellBias, "limits")
    found = _report.well_bias_ring_findings(
        _cells(cell), circuit, answer, WellBiasError
    )
    return [report_pb2.SignoffFinding.FromString(f) for f in found]


def second_rings(
    cell: Cell, modules: Mapping[str, circuit_pb2.Module]
) -> Iterator[Ring]:
    """The second rings of `cell` and of the cells that it places, at every
    level, of the modules `modules` by their names, each on its net as the
    top cell's module connects it; and of the subcells that each cell's
    drawing flattened (`Cell.subcells`), on the cell's nets, each named by
    its path, `<path>/<ring>` (stick_format.md, "Subcells"); each cell's
    module by its name, `modules.get(name)`, of no other name."""
    cells = _cells(cell)
    # The modules that the cells name, each asked of `modules` as the Python
    # asked it, by `get`, and none else.
    keyed = []
    for name in dict.fromkeys(name for name, *_ in cells):
        module = modules.get(name)
        if module is not None:
            keyed.append((name, serialized(module, circuit_pb2.Module, "WhichOneof")))
    found = _report.well_bias_second_rings(cells, keyed, WellBiasError)
    return iter(
        [
            Ring(item, n_well, around, net, tuple(path))
            for item, n_well, around, net, path in found
        ]
    )


def held(package: circuit_pb2.Package, diodes: Junctions) -> int:
    """How many bodies of the circuit `package` the check holds: of every
    MOSFET, resistor and diode, at every level."""
    return _report.well_bias_held(
        serialized(package, circuit_pb2.Package, "modules"),
        list(diodes.items()),
        WellBiasError,
    )


_Ring = tuple[str, str, bool, str]


def _ring(ring: GuardRingStatement) -> _Ring:
    return ring.name, ring.net, ring.well, ring.around


def _cells(
    cell: Cell,
) -> list[
    tuple[str, list[_Ring], list[tuple[str, list[_Ring]]], list[tuple[str, int]]]
]:
    """What `cell` and the cells that it places, at every level, record of
    their guard rings, each cell once, `cell` first: its name, its own
    rings, its subcells' by their paths, and its instances, by their names,
    with their cells' indices here."""
    index = {id(cell): 0}
    order = [cell]
    found = []
    for part in order:
        instances = []
        for instance in part.instances:
            child = instance.cell
            if id(child) not in index:
                index[id(child)] = len(order)
                order.append(child)
            instances.append((instance.name, index[id(child)]))
        found.append(
            (
                part.name,
                [_ring(r) for r in part.guard_rings],
                [(s.path, [_ring(r) for r in s.guard_rings]) for s in part.subcells],
                instances,
            )
        )
    return found
