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
- its dummies, each joined to the placer's of the same nets and size, its
  fingers added, as one drawing's rows gather theirs, so that the cell
  reports one dummy a set of nets and a size, by which the fingers'
  recognition tells them apart; a dummy that the placer has none like
  renamed after the placer's own, against the whole module;
- its records of geometry, G13's findings and outcomes and the end pads'
  outcomes, where it stood, an outcome marked with its scope, one outcome
  an end, a cut's on a metal along a direction: the placer's, where its
  finishing judged the end again where its metal lands on the subcell's
  cut, which no statement of the placer's covers there
  (`relaxed_rules.covers`, by the cut's `Shape.scope`);
- its statements of matched enclosures, the block's parameters', which name
  devices of the block's whole circuit, once in the placer's cell;
- its statements of the same metal over part of a matched group, and those
  of the subcells that it flattened, each with its drawing's path composed
  with its own, in the placer's cell, which the block's own `finish` holds
  to its statement of the whole group (`Cell.partial_same_metal`);
- its records of its MIM capacitors' and resistors' turns, which its own
  drawing records whatever their turn (`Cell.turned`), each composed with
  its placement, its plates where it stood: kept in a placer that is a
  subcell itself, whose own placer composes them again, and else where the
  composed turn is a quarter, as a cell records the devices that it turns
  a quarter, which LVS's reference and the extraction read (layout/turned.py);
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
from collections.abc import Iterable

from ledare.circuit import circuit_pb2
from ledare.layout.cell import (
    Cell,
    EndPadOutcome,
    G13Outcome,
    Instance,
    Shape,
    SubcellScope,
    TurnedDeviceRecord,
)
from ledare.layout.geometry import Transform


def flatten(cell: Cell, module: circuit_pb2.Module) -> list[str]:
    """Flattens each subcell that `cell`, a placer's unfinished cell, whose
    module is `module`, places (`Cell.subcell`), in the order of their
    paths, as this module says; the subcells' paths, none where it places
    none, which leaves the cell as it was. A subcell mirrored or turned,
    a quarter among it, stands so: its shapes, its records' places, its
    passives' turns and its scope's frame composed with its placement, as a
    child block's cell does."""
    placed = sorted((i for i in cell.instances if i.cell.subcell), key=_name)
    if not placed:
        return []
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


def _dummy_key(mosfet: circuit_pb2.Mosfet) -> bytes:
    """What makes two dummies one: their MOSFETs but their fingers, their
    nets, cell, class, polarity and size, as the rows gather them
    (rows/native.rs, `gathered`)."""
    key = circuit_pb2.Mosfet()
    key.CopyFrom(mosfet)
    key.ClearField("fingers")
    return key.SerializeToString(deterministic=True)


def _moved(cell: Cell, instance: Instance, numbers: Iterable[int]) -> None:
    """The subcell placed as `instance` in `cell` moved into it, as
    `flatten` says: each of its dummies joined to `cell`'s of the same key
    (`_dummy_key`), its fingers added, or, of a key that `cell` has none
    of, numbered by `numbers`."""
    sub = instance.cell
    t = instance.transform
    path = instance.name
    cell.instances.remove(instance)
    # A shape's scope is the path of the drawing that drew it, in the cell:
    # the subcell's own and those of the subcells that it flattened compose
    # with its path, but a block that it places stands at its own path in
    # the cell, as it is placed again there, and so does a shape of its
    # that the subcell's `pass_through` copied (`Layout.pass_pin`).
    blocks = {child.name for child in sub.instances}

    def moved(shape: Shape) -> Shape:
        return dataclasses.replace(
            shape.transformed(t),
            scope=shape.scope
            if shape.scope.split("/")[0] in blocks
            else within(path, shape.scope),
        )

    cell.shapes.extend(moved(s) for s in sub.shapes)
    for child in sub.instances:
        cell.place(child.name, child.cell).transform = child.transform.then(t)
    counter = iter(numbers)
    for device in sub.dummies:
        same = next(
            (
                d
                for d in cell.dummies
                if _dummy_key(d.mosfet) == _dummy_key(device.mosfet)
            ),
            None,
        )
        if same is not None:
            same.mosfet.fingers += device.mosfet.fingers
            continue
        renamed = circuit_pb2.Device()
        renamed.CopyFrom(device)
        renamed.name = f"dummy{next(counter)}"
        cell.dummy(renamed)
    cell.turned = [
        *cell.turned,
        *(
            turned
            for turned in (_turned(r, t) for r in sub.turned)
            if cell.subcell or turned.rotation % 180
        ),
    ]
    # A G13 finding's line keeps the drawing that drew it, as a shape
    # does, so that two drawings' findings at one line stay two.
    cell.g13_lines = [
        *cell.g13_lines,
        *(dataclasses.replace(f, line=moved(f.line)) for f in sub.g13_lines),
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
    # A statement of the same metal over part of a group, by the drawing
    # that stated it.
    cell.partial_same_metal = [
        *cell.partial_same_metal,
        *(
            dataclasses.replace(s, scope=within(path, s.scope))
            for s in sub.partial_same_metal
        ),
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
            # The blocks that the subcell placed, its own subcells' among
            # them, which the cell now places under their names.
            tuple(sorted(child.name for child in sub.instances)),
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


def _turned(record: TurnedDeviceRecord, t: Transform) -> TurnedDeviceRecord:
    """`record`, a subcell's of a passive's turn, where the subcell placed
    by `t` stands it: its drawing's turn followed by `t`'s, a device turned
    90 in a subcell turned 90 standing turned 180, and its plates where `t`
    puts them, sorted."""
    turn = Transform(0, 0, record.rotation, record.mirror).then(
        Transform(0, 0, t.rotation, t.mirror)
    )
    return TurnedDeviceRecord(
        record.device,
        turn.rotation,
        turn.mirror,
        tuple(
            sorted(
                (t.rect(p) for p in record.plates),
                key=lambda p: (p.x0, p.y0, p.x1, p.y1),
            )
        ),
    )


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
