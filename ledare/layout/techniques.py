"""Checks of the techniques that a cell's rows state, made from the drawn
cell: the dummy fingers at the native rows' ends, as their declarations
state them (`undummied`), and the techniques that authored routing on
native rows (`Layout.place_rows`), such as a routing picture's, states
with `Layout.state` (`Shielded`, `Cleared`, `Spaced`, `Widened`,
`SameMetal`), which `uncleared_rows`, `unspaced_nets`, `narrow_wires` and
`covered_gates` check, and `unshielded_columns`, statements.py's; the marks
between neighbours in the rows' strings, where they share diffusion,
stepped between two widths, or don't (`unmarked_sharing`); and that the
dummy switches that its schematic states stand beside their switches
(`stray_dummy_switches`).

The statements themselves, and the pure functions on them, which read no
rows and no cell, are statements.py's, which the routing lowering reads
apart from this module; it re-exports those that its callers import from
here.

A technique is chosen by a block's author, an agent or a solver, and the
library or the lowering draws it by its rules. These checks don't trust
either: they read the cell's shapes, as LVS reads them for the
connections and `pinning` for the pins, and compare them with what was
stated. `Layout.finish` runs them on every cell that has rows, in
milliseconds, as it checks the pins.

The rows' axis is at x = 0, and their rows are the bands of diffusion and
taps that stack from the top of the rows down, one per row of
transistors or taps. A transistor's finger is a "diff" shape without a
net, its channel (cell.proto), whose gate is the net of the "poly" over
it, and whose source and drain are the nets of the "diff" shapes beside
it: a device's fingers are the channels with its gate, and its source and
drain beside them, as fingers.py recognises them.

The rows' checks, `bands`, `undummied`, `unbutted` and `unmarked_sharing`,
are the crate `techniques` (finish/techniques.rs), which this module calls
through ledare.layout._core (proposals/layout_in_rust.md, step 3). They take
exactly what they state: `shapes` a list or a tuple of `Shape`s, or a cell's
`Shapes` (`Cell.shapes`), its shapes as they stand, `rows` a `Rect`, `cells`
a list or a tuple of the rows' `Transistors` and `Taps`, `devices` a dict of
str to circuit_pb2 `Mosfet`s, each as protobuf's serializer writes it (one
whose bytes don't decode and encode back to themselves is a ValueError),
`indices` None or a list or a tuple of ints, `frame` None or an int, and
`tech` a `Tech`, each that type itself; anything else is a TypeError that
names its type. The indices, the frame and a row's dummies are ints of 64
bits, and past them an OverflowError.

A row's words are its own `repr`, `Transistors.__repr__` (the rows'
crate's `code`), so that the port of the declarations must keep its words.
A check calls it only where it writes a problem of the row's, as the
Python's f-string did, and only on a value already held to be exactly a
`Transistors` whose fields it reads are exactly their types: `name` a str,
`sd` and `source` a str or None, `left` and `marks` tuples of strs,
`right` one or None, `dummies` an int and `butted` a bool. The binding
also reads `Tech.least_rows`, a set of strs, and `Tech._core`, only once
the rows' bands are found, as the Python did.

A shape's net is read only where a check reads it: by `undummied` of
diffusion and poly, by `unbutted` of diffusion and taps, and by
`unmarked_sharing` of diffusion only as none or some; `bands` reads no
net. A name that a check doesn't read may hold what UTF-8 doesn't, as
Python's str may; one that it reads is valid Unicode text, or a
UnicodeEncodeError. Lengths are exact, as Python's ints; a rectangle that
`Rect` refuses as empty is its ValueError, and an index past a list's end
its IndexError, in Python's words.

The stated metal's checks, `uncleared_rows`, `unspaced_nets` and
`narrow_wires`, and `row_kind`, are the crate's too
(finish/stated_metal.rs). They take exactly what they state as well:
`statements` a list or a tuple of exactly `Cleared`s, `Spaced`s or
`Widened`s, each read by its fields alone, its nets, rows and layers exactly
tuples of strs and its `times` and `nm` ints of 64 bits; `layers` a list or
a tuple of strs; `metal` None or a list or a tuple of `Shape`s or a cell's
`Shapes`; and `row_kind`'s `row` exactly one of the native rows'
declarations' classes; `tech` is read by its rules in Rust, `Tech._core`,
alone. A statement's words are its own `str` (statements.py's `__str__`),
which a check calls only where it writes a problem of the statement's, on a
value already held to be exactly its class with fields of their types; and
`narrow_wires` asks each width's own check, as the statements' typed record
reads it, in its turn, where the Python's `sized_layers` did, its refusal a
ValueError in its words. A shape's net is read only where a check reads it:
by `uncleared_rows` of `layers`' shapes of the metal, by `unspaced_nets` of
the metals' from "m2" up, and by `narrow_wires` of the layers that its
statements size and of the cuts that join them. Where the Python compared
every shape with every other, the crate reads those near each, and groups a
pad's cuts by the near ones alone, with the Python's answers and errors: a
rule's error as `Tech` raises it, a layer that isn't a metal Python's
ValueError of `tuple.index`, and a pad grown past the 64 bits of a `Rect`
its OverflowError.
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from types import MappingProxyType

from ledare.circuit import circuit_pb2
from ledare.layout import _core, fingers
from ledare.layout.cell import Shape, Shapes
from ledare.layout.geometry import Rect, covered, encloses, union_area
from ledare.layout.rows.declarations import CellRow, Transistors
from ledare.layout.rows.native import Native, NativeRows
from ledare.layout.statements import (
    COVERAGES,
    COVERING,
    EQUAL_METAL,
    RELAXATIONS,
    UNDER_COVERING,
    Alike,
    AllowUnrelatedConductors,
    Cleared,
    CutChoices,
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoMatchedEnclosures,
    NoNotchFill,
    Ordered,
    SameMetal,
    Shielded,
    Sided,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
    allowed_unrelated,
    by_path,
    counts_over_gate,
    gates,
    given_layers,
    least_spacing,
    no_end_pad_vias,
    no_matched_enclosure_devices,
    relaxation_scope,
    same_metal_problem,
    shares,
    single_cut_nets,
    spaced,
    spacing_problem,
    stated_problem,
    two_cut_vias,
    unequal_shares,
    unshielded_columns,
    widened,
    width_problem,
)
from ledare.layout.statements import clipped as _clipped
from ledare.layout.tech import Tech

# This module's checks, and the statements and the pure functions on them
# that callers import from here, which statements.py holds.
__all__ = [
    "cleared_rows",
    "row_kind",
    "bands",
    "undummied",
    "unbutted",
    "unmarked_sharing",
    "uncleared_rows",
    "unspaced_nets",
    "narrow_wires",
    "stray_dummy_switches",
    "covered_gates",
    "drawn_gates",
    "unequal_metal",
    "without_columns",
    "unringed",
    "COVERAGES",
    "COVERING",
    "EQUAL_METAL",
    "RELAXATIONS",
    "UNDER_COVERING",
    "Alike",
    "AllowUnrelatedConductors",
    "Cleared",
    "CutChoices",
    "LeastEnclosures",
    "LeastEndCaps",
    "LeastSpaces",
    "LeastWidths",
    "NoEndPads",
    "NoMatchedEnclosures",
    "NoNotchFill",
    "Ordered",
    "SameMetal",
    "Shielded",
    "Sided",
    "SingleCuts",
    "Spaced",
    "Stated",
    "TwoCuts",
    "Widened",
    "allowed_unrelated",
    "counts_over_gate",
    "gates",
    "given_layers",
    "least_spacing",
    "no_matched_enclosure_devices",
    "no_end_pad_vias",
    "relaxation_scope",
    "same_metal_problem",
    "shares",
    "single_cut_nets",
    "spaced",
    "spacing_problem",
    "stated_problem",
    "two_cut_vias",
    "unshielded_columns",
    "widened",
    "width_problem",
]


def cleared_rows(statement: Cleared, rows: Sequence[Native]) -> tuple[int, int] | str:
    """The first and last of `rows` (from the top down) that `statement`
    names, or why it can't name them: each is one of `rows`, a row of
    transistors or taps, they stand next to each other, as a group's rows
    do, and one is a row of transistors, whose diffusion the span is of.
    The crate `statements`' (state.rs's `cleared_rows`), which
    `Layout.state`'s check calls too."""
    return _core.cleared_rows(statement, [(r.name, row_kind(r)) for r in rows])


def row_kind(row: Native) -> str:
    """The kind of `row` as the statements' checks read it
    (`_core.cleared_rows`, `_core.state_problem`): "transistors",
    "resistors", "capacitors" of a row of a capacitor or of its units,
    "diodes" of a row of a diode, or "taps" of any other, a row of taps or
    of cells (the crate `techniques`' `row_kind`)."""
    return _core.techniques_row_kind(row)


def bands(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes, rows: Rect
) -> list[tuple[int, int]]:
    """The y extents of the rows within `rows`, from the top down: the
    `shapes` of diffusion and taps inside it, joined where their extents
    in y overlap or touch."""
    return _core.techniques_bands(shapes, rows)


def undummied(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    rows: Rect,
    cells: list[CellRow] | tuple[CellRow, ...],
    devices: dict[str, circuit_pb2.Mosfet],
    *,
    indices: list[int] | tuple[int, ...] | None = None,
    frame: int | None = None,
) -> list[str]:
    """How the dummy fingers that native rows `cells` (from the top down)
    drew, within `rows`, their extent, differ from what their declarations
    state (`Transistors.dummies`), from the cell's `shapes`: each row of
    transistors has as many at each of its outer ends as it states, and no
    more, none where it states none. They are the outermost fingers of its
    band (`bands`), each with its gate on the row's bulk (the bulk of its
    `devices`) and diffusion of one net on both sides. The next finger in is
    the row's end finger, of the device that the row puts at that end (at a
    mirrored row's right end, its right half's last): it has that device's
    gate, and its source and drain beside it, and shares its diffusion with
    the innermost dummy.
    (Whether a channel of the right nets is a dummy or a schematic device,
    which LVS tells, the fingers' recognition (`fingers.py`) decides: a
    schematic device on a dummy's nets at a row's end, as the mirror bank's
    MD is, is the row's end device here.) `indices` keeps the original row
    numbers where passive rows have been filtered out, and `frame` names
    the frame's place in `place_frames`. Neither changes band matching."""
    return _core.techniques_undummied(shapes, rows, cells, devices, indices, frame)


def unbutted(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    rows: Rect,
    cells: list[CellRow] | tuple[CellRow, ...],
    devices: dict[str, circuit_pb2.Mosfet],
    *,
    indices: list[int] | tuple[int, ...] | None = None,
    frame: int | None = None,
) -> list[str]:
    """How the taps butted against the diffusion of native rows `cells`
    (from the top down), within `rows`, their extent, differ from what
    their declarations state (`Transistors.butted`), from the cell's
    `shapes`: a butted row has a tap touching each of the outermost regions
    of its band (`bands`) that is on its bulk, a source tied to its body,
    outside the region's outer edge, on that net, and none elsewhere; a tap
    touches no region on another net; and a row that doesn't state it has
    no tap touching its diffusion. `indices` and `frame` are as `undummied`'s."""
    return _core.techniques_unbutted(shapes, rows, cells, devices, indices, frame)


def unmarked_sharing(
    tech: Tech,
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    rows: Rect,
    cells: list[CellRow] | tuple[CellRow, ...],
    devices: dict[str, circuit_pb2.Mosfet],
    *,
    indices: list[int] | tuple[int, ...] | None = None,
    frame: int | None = None,
) -> list[str]:
    """How the diffusion between neighbouring places of native rows `cells`
    (from the top down), within `rows`, their extent, differs from what
    their marks state (`Transistors.marks`), from the cell's `shapes`:
    neighbours marked "~" share it, and those marked "/" don't; a step,
    where neighbours of two widths share it, stands only where a "~" marks
    them, the wider finger's diffusion reaching a diffusion end's length
    past its gate (`Dimensions.end`, as the rows draw a diffusion's end,
    which keeps SKY130's poly.7 and GF180MCU's DF.6) and the narrower gate
    at least poly's space to diffusion from it (SKY130's poly.4, which its
    own deck doesn't hold at a gate's end cap, and GF180MCU's PL.5b). The
    places are each row's devices, left to right, each with its fingers
    (fingers x multiplier, split evenly between its places in `cells`),
    after the dummies at the band's ends (`bands`); the neighbours are a
    place's last channel and the next place's first, and they share where
    diffusion of a net covers the region between them, where both are.
    A row whose band, within its dummies, has other than its places'
    fingers is a problem too, as its marks can't be checked there.
    `indices` and `frame` name the rows as `undummied` names them."""
    return _core.techniques_unmarked_sharing(
        tech, shapes, rows, cells, devices, indices, frame
    )


def uncleared_rows(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    rows: Rect,
    cells: list[CellRow] | tuple[CellRow, ...],
    statements: list[Cleared] | tuple[Cleared, ...],
    devices: dict[str, circuit_pb2.Mosfet],
    layers: list[str] | tuple[str, ...],
    metal: list[Shape] | tuple[Shape, ...] | Shapes | None = None,
) -> list[str]:
    """How the shapes within `rows`, the extent of native rows `cells`
    (from the top down), break `statements`: for each, the nets that
    aren't its rows' own (`own_nets`) whose shapes on any of `layers` cross
    its span: in y its rows, the bands of the first to the last (`bands`),
    and in x the extent of their diffusion. A picture may draw metal of any
    layer over its rows, so `Layout.finish` keeps the span clear of every
    conductor that cuts join ("li" on SKY130, and the metals). The rows are found in `shapes`, the cell's own, and the
    metal that crosses them in `metal`, if given: the blocks placed in the
    cell too, whose diffusion isn't the rows'. If the bands aren't as many
    as the rows, the rows can't be found, and that is the problem."""
    return _core.techniques_uncleared_rows(
        shapes, rows, cells, statements, devices, layers, metal
    )


def unspaced_nets(
    tech: Tech,
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    statements: list[Spaced] | tuple[Spaced, ...],
) -> list[str]:
    """How the cell's `shapes` break `statements`: on each metal from "m2"
    up, every shape of a net of one set is at least `times` the layer's
    least spacing (`least_spacing`) from every shape of a net of the other,
    edge to edge, along x or along y, as the lowering's separation proof
    measures it, so that what the proof keeps apart holds here. The rows'
    own metal is "m1" and below, which the statement doesn't reach; a
    placed block's metal is the cell's, by the nets that the cell names. A
    set without metal from "m2" up is a problem too, and so are two sets
    with metal on no layer alike, as the statement would keep nothing apart.
    Each layer's nearest pair is named, with how many other pairs are too
    near there."""
    return _core.techniques_unspaced_nets(tech, shapes, statements)


def narrow_wires(
    tech: Tech,
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    statements: list[Widened] | tuple[Widened, ...],
) -> list[str]:
    """How the cell's `shapes` break `statements`: on each metal from "m2"
    up, or each that a statement's `layers` names, each wire of a stated net
    is `nm` wide or wider. A wire is a rectangle of the net's metal longer
    than a via's pads on its layer are alone (`_pad_length`), unless metal of
    its net at least `nm` wide covers it, as a wide track covers the pads of
    its contacts' vias; a pad is none, a lone via's or an array's, no bigger
    than the cuts that it holds and their enclosure, or than the pads that
    a via draws about them at the layer's least width and area, as a
    stack's under a column on a metal that `layers` leaves out, nor are the
    rows' own metal, "m1" and below, nor the net's wires on metals that
    `layers` leaves out. A net without metal from "m2" up is a problem too, as the
    statement would size nothing, and so is one without metal on a layer
    that `layers` names, a wire or a via's pad, which a lowering of the net
    there sizes (a pad as the array that the sized wires meeting it hold),
    and one without a wire on any of them, whose pads no sized wire meets,
    so that the statement sizes nothing of it: this checks the whole cell,
    whichever lowerings drew it. Each layer's narrowest wire is named, with
    how many others are narrow there."""
    return _core.techniques_narrow_wires(tech, shapes, statements)


def stray_dummy_switches(
    shapes: Collection[Shape],
    statements: Sequence[circuit_pb2.DummySwitch],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the dummy switches that a cell's schematic states
    (`DummySwitch` in ledare/schematic/intents.py) stand apart from
    their switches, from the cell's own `shapes`: each group of a dummy's
    fingers, those joined one to the next by diffusion of its node, has a
    finger beside a finger of its switch, with diffusion of the node
    between them (`_joined`), as a row draws a dummy that shares that
    diffusion with its switch; and a dummy or a switch with none of its
    fingers in the cell. A finger is named by its channel's lower left
    corner. The fingers are the channels of each device as
    the fingers' recognition reads them (`fingers.channels`)."""
    by_device: dict[str, list[Rect]] = {}
    for device, channel in fingers.channels(shapes, mosfets):
        by_device.setdefault(device, []).append(channel)
    regions = [s for s in shapes if s.layer == "diff" and s.net]
    problems: list[str] = []
    for statement in statements:
        where = (
            f"{statement.dummy}, the dummy switch of {statement.switch} on "
            f"{statement.node}"
        )
        dummies = by_device.get(statement.dummy, [])
        switches = by_device.get(statement.switch, [])
        missing = [
            name
            for name, found in (
                (statement.dummy, dummies),
                (statement.switch, switches),
            )
            if not found
        ]
        if missing:
            problems.append(
                f"{where}: {' and '.join(missing)} {'has' if len(missing) == 1 else 'have'}"
                " no fingers in the cell, so the dummy stands beside no finger of "
                "its switch"
            )
            continue
        node = [r.rect for r in regions if r.net == statement.node]
        for group in _groups(dummies, node):
            if any(_joined(d, s, node) for d in group for s in switches):
                continue
            at = ", ".join(f"({_um(c.x0)}, {_um(c.y0)})" for c in group)
            fingers_ = "finger" if len(group) == 1 else "fingers"
            problems.append(
                f"{where}: its {fingers_} at {at} um "
                f"{'is' if len(group) == 1 else 'are'} beside no finger of "
                f"{statement.switch} with diffusion of {statement.node} between them"
            )
    return problems


def _groups(channels: Sequence[Rect], diffusion: Collection[Rect]) -> list[list[Rect]]:
    """`channels`, grouped where diffusion of `diffusion` joins one to the
    next (`_joined`), each group from the left, the groups from the bottom
    left."""
    ordered = sorted(channels, key=lambda r: (r.y0, r.x0))
    parent = list(range(len(ordered)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, a in enumerate(ordered):
        for j in range(i):
            if _joined(a, ordered[j], diffusion):
                parent[find(i)] = find(j)
    groups: dict[int, list[Rect]] = {}
    for i, channel in enumerate(ordered):
        groups.setdefault(find(i), []).append(channel)
    return list(groups.values())


def _joined(a: Rect, b: Rect, diffusion: Collection[Rect]) -> bool:
    """Whether channels `a` and `b` are neighbours, `diffusion` covering
    the region between them across the extent that they share: in x for
    channels side by side, in y for one above the other. A region of one
    width covers it, and so does one stepped between fingers of two widths,
    whose narrower part spans the region at the narrower finger's width.
    A channel between them, which is no diffusion of a net, leaves it
    uncovered."""
    if a.x1 <= b.x0 or b.x1 <= a.x0:
        left, right = (a, b) if a.x1 <= b.x0 else (b, a)
        y0, y1 = max(a.y0, b.y0), min(a.y1, b.y1)
        if y0 >= y1 or left.x1 == right.x0:
            return False
        return covered(Rect(left.x1, y0, right.x0, y1), diffusion)
    if a.y1 <= b.y0 or b.y1 <= a.y0:
        low, high = (a, b) if a.y1 <= b.y0 else (b, a)
        x0, x1 = max(a.x0, b.x0), min(a.x1, b.x1)
        if x0 >= x1 or low.y1 == high.y0:
            return False
        return covered(Rect(x0, low.y1, x1, high.y0), diffusion)
    return False


def drawn_gates(
    drawings: Iterable[Collection[Shape]],
    statement: SameMetal,
    mosfets: Mapping[str, circuit_pb2.Mosfet],
) -> dict[str, list[Rect]]:
    """The gates of `statement`'s members, by member, in the statement's
    order: each drawing's of `drawings` (`gates`, among that drawing's own
    shapes alone, as its fingers are drawn whole by the drawing that draws
    them), in their order, so that a finger is recognised by the drawing
    that drew it, never from another's shapes."""
    found: dict[str, list[Rect]] = {member: [] for member in statement.members}
    for shapes in drawings:
        for member, channels in gates(shapes, statement, mosfets).items():
            found[member] += channels
    return found


def covered_gates(
    drawings: Sequence[Collection[Shape]],
    metal: Collection[Shape],
    statements: Sequence[SameMetal],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    placed: Mapping[str, tuple[Sequence[Rect], int]] = MappingProxyType({}),
) -> list[str]:
    """How the metal over matched devices' gates breaks `statements`: for
    coverage "none", the shapes of `metal` (the cell's, with its subcells'
    and its placed blocks', by the nets that the cell names: every
    drawing's, as the finished group holds them) on each conductor of
    `COVERING` that cover any of each member's gates, layer by layer, with
    their nets and the share of the member's gate area under them, as the
    matching test's same metal measures it on each layer; and a member with
    other than its fingers times its multiplier in the cell, which the
    gates would leave out. A member of the block's own has its gates among
    `drawings` (`drawn_gates`), the shapes of each drawing of the layout's
    own, the cell's and its subcells'; one of a placed block's, named by its
    path ("XC/M1"), has them in `placed`, with its fingers, where the
    layout puts them (`placed_gates.placed_groups`)."""
    problems: list[str] = []
    for statement in statements:
        if by_path(statement.members):
            # A member that no record gives and whose block's cell gives no
            # gates, as a cell drawn elsewhere: the statement can't be
            # checked, which an empty set of gates would pass, or divide by.
            unread = [m for m in statement.members if placed.get(m, ((), 0))[1] <= 0]
            if unread:
                has, it = ("has", "it") if len(unread) == 1 else ("have", "them")
                problems.append(
                    f"{statement}: {' and '.join(unread)} {has} no gates that the "
                    f"layout reads: no row of cells records {it}, and the block's "
                    "cell gives none, as a cell drawn elsewhere, so nothing "
                    "measures the metal over them"
                )
                continue
            found = {m: list(placed[m][0]) for m in statement.members}
            counts = {m: placed[m][1] for m in statement.members}
        else:
            found = drawn_gates(drawings, statement, mosfets)
            counts = {m: _count(mosfets[m]) for m in statement.members}
        short = [
            f"{m} has {len(found[m])} of its {counts[m]} fingers"
            for m in statement.members
            if len(found[m]) != counts[m]
        ]
        if short:
            problems.append(f"{statement}: {'; '.join(short)} in the cell")
            continue
        covering = [s for s in metal if counts_over_gate(s.layer, s.net)]
        if statement.coverage == "equal":
            problems += unequal_metal(statement, found, covering)
            continue
        parts: list[str] = []
        for member, channels in found.items():
            area = sum(c.area for c in channels)
            for layer in COVERING:
                nets: set[str] = set()
                covered: list[Rect] = []
                for s in covering:
                    if s.layer != layer:
                        continue
                    clipped = [
                        c for g in channels if (c := _clipped(s.rect, g)) is not None
                    ]
                    if clipped:
                        nets.add(s.net or "no net")
                        covered += clipped
                if covered:
                    share = union_area(covered) / area * 100
                    parts.append(
                        f"{layer} of {' and '.join(sorted(nets))} over "
                        f"{share:.3g} % of {member}'s gate area"
                    )
        if parts:
            problems.append(f"{statement}: " + "; ".join(parts))
    return problems


def unequal_metal(
    statement: SameMetal,
    found: Mapping[str, Sequence[Rect]],
    covering: Collection[Shape],
) -> list[str]:
    """How equal coverage breaks `statement`: each conductor on which the
    members' shares of their gate area are further apart than
    `EQUAL_METAL`, with each member's share, the most first
    (`unequal_shares`)."""
    return [f"{statement}: {line}" for line in unequal_shares(found, covering)]


def _count(device: circuit_pb2.Mosfet) -> int:
    """How many fingers `device` has: its fingers times its multiplier."""
    return device.fingers * device.multiplier


def without_columns(shapes: Iterable[Shape], native: NativeRows) -> list[Shape]:
    """`shapes` but for `native`'s guard rings' columns, which span the rows
    that they surround, so that the checks that find the rows by their
    bands of diffusion and taps (`bands`) find them; `unringed` reads
    the columns."""
    columns = {(s.layer, s.rect) for r in native.rings for s in r.shapes}
    return [s for s in shapes if (s.layer, s.rect) not in columns]


def unringed(shapes: Collection[Shape], native: NativeRows) -> list[str]:
    """How the guard rings of `native` (`NativeRows.rings`) differ, in the
    cell's `shapes`, from what their statements state (`declarations.ring`):
    each ring's tap on its net is closed around the diffusion of every row
    of transistors that it surrounds, no gap in it even at a corner; is of
    their region's type, a substrate's p+ tap outside n-wells around NMOS
    rows, a well's n+ tap in their n-well around PMOS rows, or, for a ring
    around a ring, the other region's (`NativeRing.kind`); and its metal,
    `m1` on its net, is closed around them too, on its own, as a ring whose
    metal is broken where its tap isn't may still be connected around the
    rest of it. Read from the drawn tap and metal, so that a ring that
    something broke, or drew over with the other implant or a well, falls
    short."""
    if not native.rings:
        return []
    by_name = {r.declaration.name: r for r in native.rows}
    problems: list[str] = []
    for ring in native.rings:
        bound = Rect.bounding([*ring.columns, *(by_name[n].active for n in ring.taps)])
        taps = [
            s.rect
            for s in shapes
            if s.layer == "tap" and s.net == ring.net and s.rect.overlaps(bound)
        ]
        implant, other = (
            ("pplus", "nplus") if ring.kind == "ptap" else ("nplus", "pplus")
        )
        wells = [s.rect for s in shapes if s.layer == "nwell"]
        metal = [
            s.rect
            for s in shapes
            if s.layer == "m1" and s.net == ring.net and s.rect.overlaps(bound)
        ]
        right = [
            t
            for t in taps
            if covered(t, [s.rect for s in shapes if s.layer == implant])
            and not any(t.overlaps(s.rect) for s in shapes if s.layer == other)
            and (
                covered(t, wells)
                if ring.kind == "ntap"
                else not any(t.overlaps(w) for w in wells)
            )
        ]
        wrong = len(taps) - len(right)
        if wrong:
            region = (
                "a well's n+ tap in their n-well"
                if ring.kind == "ntap"
                else "a substrate's p+ tap outside n-wells"
            )
            problems.append(
                f"guard ring {ring.name!r} on {ring.net}: {wrong} of its "
                f"{len(taps)} taps aren't {region}, the type of its rows' region"
            )
        for name in ring.rows:
            row = by_name[name]
            if not isinstance(row.declaration, Transistors):
                continue
            for what, found in (("tap", right), ("m1", metal)):
                if not encloses(found, row.active):
                    problems.append(
                        f"guard ring {ring.name!r} on {ring.net}: its {what} "
                        f"isn't closed around row {name!r}, whose diffusion "
                        f"from ({_um(row.active.x0)}, {_um(row.active.y0)}) to "
                        f"({_um(row.active.x1)}, {_um(row.active.y1)}) um "
                        "reaches outside it"
                    )
    return problems


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
