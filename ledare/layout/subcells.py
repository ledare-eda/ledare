# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
- not its pins, whether it is drawn top to bottom, nor the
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
  (the crate `relaxed_pads`'s `covers`, by the cut's `Shape.scope`);
- its statements of matched enclosures, the block's parameters', which name
  devices of the block's whole circuit, once in the placer's cell;
- its statements of the same metal over part of a matched group, and those
  of the subcells that it flattened, each with its drawing's path composed
  with its own, in the placer's cell, which the block's own `finish` holds
  to its statement of the whole group (`Cell.partial_same_metal`);
- its records of its MIM capacitors' and resistors' turns, which its own
  drawing records whatever their turn (`Cell.turned`), a device once for
  each turn and mirror, each composed with its placement, its plates where
  it stood: kept in a placer that is a subcell itself, whose own placer
  composes them again, and else where the composed turn is a quarter, as a
  cell records the devices that it turns a quarter, which LVS's reference
  and the extraction read (layout/devices/turned.rs); each united with the
  placer's record of its device, turn and mirror, as a capacitor drawn in
  part stands in several drawings;
- each strip and top plate that its drawing records with its device
  (`Cell.passives`), and each channel (`Cell.fingers`), where it stood,
  among the placer's, as the placer's own drawing records its own;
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
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import (
    Cell,
    DeviceRectRecord,
    EndPadOutcome,
    G13Line,
    G13Outcome,
    Instance,
    NoMatchedEnclosuresStatement,
    PartialSameMetalStatement,
    Shape,
    SubcellScope,
    TurnedDeviceRecord,
)
from ledare.layout.geometry import Rect, Transform


def flatten(cell: Cell, module: circuit_pb2.Module) -> list[str]:
    """Flattens each subcell that `cell`, a placer's unfinished cell, whose
    module is `module`, places (`Cell.subcell`), in the order of their
    paths, as this module says; the subcells' paths, none where it places
    none, which leaves the cell as it was. A subcell mirrored or turned,
    a quarter among it, stands so: its shapes, its records' places, its
    passives' turns and its scope's frame composed with its placement, as a
    child block's cell does.

    The extension moves what is its own (`_core.SubcellsFlattening`, the
    crate `flatten`): the subcells' order, their shapes, the instances that
    they place, placed again, and the plan of their dummies. The records,
    which are cell.py's, this module moves, each subcell's added to the
    cell's records as they stood, each read once."""
    flattening = _core.SubcellsFlattening(cell)
    placed = flattening.placed
    if not placed:
        return []
    taken = {d.name for d in module.netlist.devices}
    taken |= {i.name for i in module.netlist.instances}
    taken |= {d.name for d in cell.dummies}
    flattening.plan_dummies(taken, [_key(d) for d in cell.dummies])
    records = _Records.of(cell)
    records.store(cell)
    try:
        for instance in placed:
            flattening.move(instance)
            _join_dummies(cell, instance.cell, flattening)
            records.add(cell, instance)
    finally:
        # The subcells' instances that the flatten took, removed however it
        # ends, as the Python removed each as it took it.
        flattening.done()
    return [i.name for i in placed]


def within(path: str, scope: str) -> str:
    """The scope, as its placer names it, of what the subcell at `path`
    drew of `scope`, its own ("") or a subcell's that it flattened."""
    return f"{path}/{scope}" if scope else path


def drawings(cell: Cell) -> list[list[Shape]]:
    """The shapes of each drawing of the layout's own in `cell`, unfinished,
    where they stand in it: its own, then each subcell's that it places,
    in the order of their paths, and each subcell's that one flattened in
    turn, by its scope (`Shape.scope`), so that a finger is recognised in
    the drawing that drew it whole, as the drawing that drew each shape is
    recorded, never inferred from where it stands. No placed block's: a
    block's cell is drawn by its own layout, its fingers its module's, and
    its nets map to the cell's only through its ports, where a finger of
    its own could pass for one of the cell's transistors."""
    found: dict[str, list[Shape]] = {}
    for shape in cell.shapes:
        found.setdefault(shape.scope, []).append(shape)
    found.setdefault("", [])
    placed = sorted((i for i in cell.instances if i.cell.subcell), key=lambda i: i.name)
    for instance in placed:
        for shape in instance.cell.shapes:
            found.setdefault(within(instance.name, shape.scope), []).append(
                shape.transformed(instance.transform)
            )
    return [found[""], *(shapes for scope, shapes in found.items() if scope)]


def _key(device: circuit_pb2.Device) -> bytes:
    """What makes two dummies one: their MOSFETs but their fingers, their
    nets, cell, class, polarity and size, as the rows gather them
    (rows/native/transistor_rows.rs, `gathered`), as protobuf writes a copy of
    the MOSFET with its fingers cleared, which keeps what protobuf keeps of the
    rest, an unknown field among it, as it reads it: made once a dummy, which
    the extension's plan compares by its hash (`flatten::Dummies`)."""
    key = circuit_pb2.Mosfet()
    key.CopyFrom(device.mosfet)
    key.ClearField("fingers")
    return key.SerializeToString(deterministic=True)


def _join_dummies(cell: Cell, sub: Cell, flattening: _core.SubcellsFlattening) -> None:
    """Each of `sub`'s dummies joined to `cell`'s first of its key, its
    fingers added, or, of a key that `cell` has none of, a copy added under
    the next free name, as the extension's plan says (`place_dummies`),
    each dummy keyed once."""
    planned = flattening.place_dummies([_key(d) for d in sub.dummies])
    for device, (joined, number) in zip(sub.dummies, planned, strict=True):
        if joined is not None:
            cell.dummies[joined].mosfet.fingers += device.mosfet.fingers
            continue
        renamed = circuit_pb2.Device()
        renamed.CopyFrom(device)
        renamed.name = f"dummy{number}"
        cell.dummy(renamed)


@dataclass
class _Records:
    """The records of a cell that its subcells' are added to, each list
    read once and stored in the cell before any subcell's are added, which
    then extend it: each subcell's additions to a list made whole before
    they are added, so that a flatten that raises leaves the lists as the
    Python's, which assigned each list anew, left them; and what an addition
    is checked against kept as a set, which grows with the additions, so
    that the flatten reads each record once, however many subcells add to
    them."""

    turned: list[TurnedDeviceRecord]
    passives: list[DeviceRectRecord]
    fingers: list[DeviceRectRecord]
    g13_lines: list[G13Line]
    g13_outcomes: list[G13Outcome]
    end_pad_outcomes: list[EndPadOutcome]
    ends: set[tuple[str, Rect, str, str]]
    no_matched_enclosures: list[NoMatchedEnclosuresStatement]
    enclosures: set[NoMatchedEnclosuresStatement]
    partial_same_metal: list[PartialSameMetalStatement]
    subcells: list[SubcellScope]

    @staticmethod
    def of(cell: Cell) -> _Records:
        end_pad_outcomes = list(cell.end_pad_outcomes)
        no_matched_enclosures = list(cell.no_matched_enclosures)
        return _Records(
            turned=list(cell.turned),
            passives=list(cell.passives),
            fingers=list(cell.fingers),
            g13_lines=list(cell.g13_lines),
            g13_outcomes=list(cell.g13_outcomes),
            end_pad_outcomes=end_pad_outcomes,
            ends={_end(o) for o in end_pad_outcomes},
            no_matched_enclosures=no_matched_enclosures,
            enclosures=set(no_matched_enclosures),
            partial_same_metal=list(cell.partial_same_metal),
            subcells=list(cell.subcells),
        )

    def add(self, cell: Cell, instance: Instance) -> None:
        """The records of the subcell placed as `instance` in `cell` added,
        where it stood, as `flatten` says."""
        sub = instance.cell
        t = instance.transform
        path = instance.name
        # A shape's scope is the path of the drawing that drew it, in the
        # cell: the subcell's own and those of the subcells that it
        # flattened compose with its path, but a block that it places stands
        # at its own path in the cell, as it is placed again there, and so
        # does a shape of its that the subcell's `pass_through` copied
        # (`Layout.pass_pin`), as the extension moved its shapes.
        blocks = {child.name for child in sub.instances}

        def moved(shape: Shape) -> Shape:
            return shape.transformed(t).replace(
                scope=shape.scope
                if shape.scope.split("/")[0] in blocks
                else within(path, shape.scope),
            )

        _unite(
            self.turned,
            [
                turned
                for turned in (_turned(r, t) for r in sub.turned)
                if cell.subcell or turned.rotation % 180
            ],
        )
        self.passives.extend(
            [DeviceRectRecord(u.device, t.rect(u.rect)) for u in sub.passives]
        )
        self.fingers.extend(
            [DeviceRectRecord(u.device, t.rect(u.rect)) for u in sub.fingers]
        )
        # A G13 finding's line keeps the drawing that drew it, as a shape
        # does, so that two drawings' findings at one line stay two.
        self.g13_lines.extend(
            [dataclasses.replace(f, line=moved(f.line)) for f in sub.g13_lines]
        )
        self.g13_outcomes.extend(
            [G13Outcome(o.line.transformed(t), o.reason) for o in sub.g13_outcomes]
        )
        # One outcome an end, a cut's on a metal along a direction: the
        # cell's, where its metal lands on the subcell's cut, as its
        # finishing judged the end among the assembled geometry, after the
        # subcell's own drawing judged it. The ends are those that stood
        # before this subcell's were added.
        added = [
            moved
            for moved in (_end_pad_outcome(o, t, path) for o in sub.end_pad_outcomes)
            if _end(moved) not in self.ends
        ]
        self.end_pad_outcomes.extend(added)
        self.ends.update(_end(o) for o in added)
        # A statement of matched enclosures names the block's devices, the
        # parameters' that each drawing states: once in the cell, checked
        # against the statements that stood before this subcell's.
        stated = [s for s in sub.no_matched_enclosures if s not in self.enclosures]
        self.no_matched_enclosures.extend(stated)
        self.enclosures.update(stated)
        # A statement of the same metal over part of a group, by the drawing
        # that stated it.
        self.partial_same_metal.extend(
            [
                dataclasses.replace(s, scope=within(path, s.scope))
                for s in sub.partial_same_metal
            ]
        )
        scopes = [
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
                tuple(sub.no_widening),
                tuple(sub.named_cuts),
                tuple(sub.allow_unrelated_conductors),
                # The blocks that the subcell placed, its own subcells'
                # among them, which the cell now places under their names.
                tuple(sorted(child.name for child in sub.instances)),
                # The cuts that its rows drew alone by their size, in its
                # frame, as its routing's named cuts are.
                tuple(sub.sized_cuts),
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
        self.subcells.extend(scopes)

    def store(self, cell: Cell) -> None:
        """The records stored in `cell`, each its list, which the
        additions then extend."""
        cell.turned = self.turned
        cell.passives = self.passives
        cell.fingers = self.fingers
        cell.g13_lines = self.g13_lines
        cell.g13_outcomes = self.g13_outcomes
        cell.end_pad_outcomes = self.end_pad_outcomes
        cell.no_matched_enclosures = self.no_matched_enclosures
        cell.partial_same_metal = self.partial_same_metal
        cell.subcells = self.subcells


def _unite(records: list[TurnedDeviceRecord], added: list[TurnedDeviceRecord]) -> None:
    """`records`, in place, with each of `added` united with the record of
    its device, turn and mirror, its plates added, sorted, each once; or
    added after them where none is."""
    for record in added:
        for k, held in enumerate(records):
            if (held.device, held.rotation, held.mirror) == (
                record.device,
                record.rotation,
                record.mirror,
            ):
                plates = sorted(
                    set(held.plates) | set(record.plates),
                    key=lambda p: (p.x0, p.y0, p.x1, p.y1),
                )
                records[k] = dataclasses.replace(held, plates=tuple(plates))
                break
        else:
            records.append(record)


def _end(outcome: EndPadOutcome) -> tuple[str, Rect, str, str]:
    """What tells one end's outcome from another's: its cut's layer and
    rectangle, its metal and its direction."""
    return (outcome.cut.layer, outcome.cut.rect, outcome.metal, outcome.along)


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
        cut=cut.replace(scope=within(path, cut.scope)),
        along=along,
        scope=within(path, outcome.scope),
    )
