"""The flatten of a stick diagram's subcells into the cell that places them,
`Layout.finish`'s last step (stick_format.md, "Subcells";
decisions/layout_library.md, "A layout flattens each subcell of its stick
diagram as `finish`'s last step, ...").

A subcell's cell stands placed in its placer's through the placer's checks,
transparent: its shapes on the block's nets, the blocks that it places at
their own paths. Once they pass, `flatten` moves its contents into the
placer's cell, so that no GDS holds the subcell's cell and the block has one
cell, as the checks after the layout read it, each record carrying the
drawing that made it, its scope, by which every reader of a statement or a
record of a drawing takes it, never by where it stands or how it is named:

- its shapes, each marked with its scope (`Shape.scope`), its path, or its
  path and that of the subcell that it flattened in turn that drew it, and
  the blocks that it places, where it stood;
- not its pins, its open layers, whether it is drawn top to bottom, nor the
  edges at which it abuts: claims to its placer, which the placer answered;
- its dummies, renamed after the placer's own, against the whole module;
- its records of geometry, G13's findings and outcomes and the end pads'
  outcomes, where it stood, an outcome marked with its scope, one outcome
  an end, a cut's on a metal along a direction: the placer's, where its
  finishing judged the end again where its metal lands on the subcell's
  cut, which no statement of the placer's covers there
  (`relaxed_rules.covers`, by the cut's `Shape.scope`);
- its statements of matched enclosures, the block's parameters', which name
  devices of the block's whole circuit, once in the placer's cell;
- in its scope (`SubcellScope`), in its frame: its records of rows, taps and
  rings, its statements of the rows' least figures and gaps alike, and its
  statements of single cuts, end pads, least widths and unrelated
  conductors and the cuts that its statements' vias drew, under their own
  names, each covering what its own drawing drew alone, the cell's shapes
  of its scope; and those of the subcells that it flattened in turn, their
  paths and transforms composed with its own, so that each level flattens
  the one below it.

The placer's own statements cover its own shapes alone, of the scope "".
"""

from __future__ import annotations

import dataclasses
import itertools
from collections.abc import Collection, Iterable, Mapping

from ledare.circuit import circuit_pb2
from ledare.layout.cell import (
    Cell,
    EndPadOutcome,
    G13Line,
    G13Outcome,
    Instance,
    SubcellScope,
)
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Transform


def flatten(
    cell: Cell,
    module: circuit_pb2.Module,
    owned: Mapping[str, Collection[str]] | None = None,
) -> list[str]:
    """Flattens each subcell that `cell`, a placer's unfinished cell, whose
    module is `module`, places (`Cell.subcell`), in the order of their
    paths, as this module says; the subcells' paths, none where it places
    none, which leaves the cell as it was. A subcell turned a quarter stands
    so, its shapes, its records' places and its scope's frame turned with
    it, as a child block's cell does. A LayoutError for a subcell whose
    passives' turns the cell records per device (`Cell.turned`), a record
    that the flatten doesn't compose with the subcell's placement: one that
    turns a MIM capacitor or a resistor a quarter and stands turned or
    mirrored, and one turned a quarter that draws one, of the devices that
    its part owns, by its path (`owned`), and one turned a quarter whose
    part's devices `owned` doesn't give, as its cell records no device that
    it draws upright."""
    placed = sorted((i for i in cell.instances if i.cell.subcell), key=_name)
    if not placed:
        return []
    kinds = {d.name: d.WhichOneof("kind") for d in module.netlist.devices}
    for instance in placed:
        if instance.transform.rotation % 180 == 0:
            continue
        if owned is None or instance.name not in owned:
            raise LayoutError(
                f"{cell.name}: the subcell {instance.name} is turned "
                f"{instance.transform.rotation}, but the flatten isn't given "
                "the devices that its part owns, which say whether it draws a "
                "MIM capacitor or a resistor that the turn would turn a "
                "quarter, which its cell records nowhere"
            )
        passives = sorted(
            d
            for d in owned[instance.name]
            if kinds.get(d) in ("pdk_capacitor", "pdk_resistor")
        )
        if passives:
            raise LayoutError(
                f"{cell.name}: the subcell {instance.name} is turned "
                f"{instance.transform.rotation}, but draws {', '.join(passives)}, "
                "whose quarter turn the cell records per device for LVS and the "
                "extraction (`Cell.turned`), a record that its placer doesn't "
                "compose with a subcell's turn: turn it 180, or not at all"
            )
    taken = {d.name for d in module.netlist.devices}
    taken |= {i.name for i in module.netlist.instances}
    taken |= {d.name for d in cell.dummies}
    numbers = (k for k in itertools.count(1) if f"dummy{k}" not in taken)
    for instance in placed:
        _moved(cell, instance, numbers)
    return [i.name for i in placed]


def within(path: str, scope: str) -> str:
    """The scope, as its placer names it, of what the subcell at `path`
    drew of `scope`, its own ("") or a subcell's that it flattened."""
    return f"{path}/{scope}" if scope else path


def _name(instance: Instance) -> str:
    return instance.name


def _moved(cell: Cell, instance: Instance, numbers: Iterable[int]) -> None:
    """The subcell placed as `instance` in `cell` moved into it, as
    `flatten` says, its dummies numbered by `numbers`."""
    sub = instance.cell
    t = instance.transform
    path = instance.name
    if sub.turned and (t.rotation or t.mirror):
        raise LayoutError(
            f"{cell.name}: the subcell {path} turns "
            f"{', '.join(r.device for r in sub.turned)} a quarter and stands "
            "turned or mirrored, but the cell records each such turn per device "
            "for LVS and the extraction (`Cell.turned`), a record that its placer "
            "doesn't compose with a subcell's placement: place it upright"
        )
    cell.instances.remove(instance)
    cell.shapes.extend(
        dataclasses.replace(s.transformed(t), scope=within(path, s.scope))
        for s in sub.shapes
    )
    for child in sub.instances:
        cell.place(child.name, child.cell).transform = child.transform.then(t)
    counter = iter(numbers)
    for device in sub.dummies:
        renamed = circuit_pb2.Device()
        renamed.CopyFrom(device)
        renamed.name = f"dummy{next(counter)}"
        cell.dummy(renamed)
    cell.turned = [
        *cell.turned,
        *(
            dataclasses.replace(
                r,
                plates=tuple(
                    sorted(
                        (t.rect(p) for p in r.plates),
                        key=lambda p: (p.x0, p.y0, p.x1, p.y1),
                    )
                ),
            )
            for r in sub.turned
        ),
    ]
    cell.g13_lines = [
        *cell.g13_lines,
        *(_g13_line(f, t) for f in sub.g13_lines),
    ]
    cell.g13_outcomes = [
        *cell.g13_outcomes,
        *(G13Outcome(o.line.transformed(t), o.reason) for o in sub.g13_outcomes),
    ]
    # One outcome an end, a cut's on a metal along a direction: the cell's,
    # where its metal lands on the subcell's cut, as its finishing judged
    # the end among the assembled geometry, after the subcell's own drawing
    # judged it.
    ends = {(o.cut.layer, o.cut.rect, o.metal, o.along) for o in cell.end_pad_outcomes}
    cell.end_pad_outcomes = [
        *cell.end_pad_outcomes,
        *(
            moved
            for moved in (_end_pad_outcome(o, t, path) for o in sub.end_pad_outcomes)
            if (moved.cut.layer, moved.cut.rect, moved.metal, moved.along) not in ends
        ),
    ]
    # A statement of matched enclosures names the block's devices, the
    # parameters' that each drawing states: once in the cell.
    cell.no_matched_enclosures = [
        *cell.no_matched_enclosures,
        *(s for s in sub.no_matched_enclosures if s not in cell.no_matched_enclosures),
    ]
    cell.subcells = [
        *cell.subcells,
        SubcellScope(
            path,
            t,
            sub.bbox,
            tuple(sub.transistor_rows),
            tuple(sub.tap_rows),
            tuple(sub.guard_rings),
            tuple(sub.least_rows),
            tuple(sub.gaps_alike),
            tuple(sub.single_cuts),
            tuple(sub.no_end_pads),
            tuple(sub.least_widths),
            tuple(sub.named_cuts),
            tuple(sub.allow_unrelated_conductors),
        ),
        *(
            dataclasses.replace(
                scope,
                path=within(path, scope.path),
                transform=scope.transform.then(t),
            )
            for scope in sub.subcells
        ),
    ]


def _g13_line(finding: G13Line, t: Transform) -> G13Line:
    """`finding` of a subcell placed by `t`, where it stands in its placer."""
    return dataclasses.replace(finding, line=finding.line.transformed(t))


def _end_pad_outcome(outcome: EndPadOutcome, t: Transform, path: str) -> EndPadOutcome:
    """`outcome` of the subcell at `path`, placed by `t`, where it stands in
    its placer, its scope and its cut's its placer's names of them, as the
    placer's finishing marks a cut of the subcell's that it judged too, and
    its line's direction as its placer reads it."""
    along = outcome.along
    if along and t.rotation % 180:
        along = "x" if along == "y" else "y"
    cut = outcome.cut.transformed(t)
    return dataclasses.replace(
        outcome,
        cut=dataclasses.replace(cut, scope=within(path, cut.scope)),
        along=along,
        scope=within(path, outcome.scope),
    )
