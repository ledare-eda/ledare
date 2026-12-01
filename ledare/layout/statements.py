# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The statements that a layout states (`Layout.state`) and that authored
routing and pictures carry, together `Stated`: the techniques (`Shielded`,
`Cleared`, `Spaced`, `Widened`, `SameMetal`); the choices of the vias' cuts,
of orders and of the pads' sides (`SingleCuts`, `TwoCuts`, `CutChoices`,
`Ordered`, `Sided`); the
figures that a block keeps at the PDK's least rather than Ledare's
(`RELAXATIONS`: `LeastSpaces`, `LeastWidths`, ...); and what a block allows
its matched devices (`NoMatchedEnclosures`, `AllowUnrelatedConductors`).
With them, what is wrong with a statement as written (`stated_problem`),
which statements_messages.py reads a message's statement by; a schematic's
MOSFETs (`mosfets`); the constructors of the vias' cuts and the pads'
sides (`single_cuts`, `two_cuts`, `side`), which routing/pins.py states
what a lowering took by; and the normalizers of a spacing's and a width's
sides (`spaced`, `widened`), which mirrored_test holds the crate's to.

The checks are the crate `statements`'s (statements.rs): `stated_problem`
calls its check through ledare.layout._core, a statement crossing as it is,
of the kind that its class is an instance of, its fields' values as a block
gave them, read through Python's own operations where the Python did, its
refusal after its own text. The checks of a statement against others, of
what a block's statements state, of the gates of a matched group and their
shares under metal, and of the shields are the crate's alone, which the
drawing program and `finish` call. The dataclasses and their text stay
here, the text and `LeastSpaces.covers` with their Rust copies, which
mirrored_test holds to them. The routing lowering reads them
here, apart from layout.py and the rows' placement
(proposals/done/lowering.md, step 9); techniques.py re-exports those that
its callers import from it.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import TypeVar

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.errors import LayoutError
from ledare.literals import spelled


@dataclass(frozen=True)
class Shielded:
    """`net`'s columns flanked by `by`'s, a supply's or ground's, as a
    routing picture's `shield(net, by=...)` states it: each vertical strip
    of `net`'s metal on "m3" or above has `by`'s metal of its layer
    nearest on each side, at every height along it, which joins `by`'s tap
    rail or pin through metal (`statements::unshielded_columns`)."""

    net: str
    by: str

    def __str__(self) -> str:
        return f'shield("{self.net}", by="{self.by}")'


@dataclass(frozen=True)
class Cleared:
    """Native rows, next to each other, over which no metal of a net but
    theirs crosses, on every metal, as a routing picture's `clear(*rows)`
    states it (`techniques::stated_metal::uncleared_rows`)."""

    rows: tuple[str, ...]

    def __str__(self) -> str:
        return "clear(" + ", ".join(f'"{name}"' for name in self.rows) + ")"


@dataclass(frozen=True)
class Alike:
    """Gaps between native rows held equal: each gap named by the row above
    it and the row below it, two adjacent rows of one frame, as the drawing
    step states it of the gaps that a stick diagram's symmetry statements
    keep each other's images, for `why`: the lowering holds them equal in
    its solve and in its errors' rooms, a gap that the layout pins holding
    the others as wide (decisions/routing.md, "A gap between
    native rows is pinned, or at least a value, ...")."""

    gaps: tuple[tuple[str, str], ...]
    why: str

    def __str__(self) -> str:
        # Each gap by its repr, unpacking none: a malformed gap is said as
        # given, in the refusal that `stated_problem` makes of it.
        gaps = ", ".join(spelled(gap) for gap in self.gaps)
        return f"alike({gaps}, why={spelled(self.why)})"


@dataclass(frozen=True)
class Spaced:
    """Two disjoint sets of nets whose metal, on each metal from "m2" up,
    stays `times` that layer's least spacing apart, edge to edge, as a
    routing picture's `spacing(a, b, times=k)` states it
    (`techniques::stated_metal::unspaced_nets`).
    `spaced` writes each set sorted, and the two sets in order, so that a
    statement reads one way whichever set it names first."""

    a: tuple[str, ...]
    b: tuple[str, ...]
    times: int

    def __str__(self) -> str:
        return (
            f"spacing({_side_text(self.a)}, {_side_text(self.b)}, times={self.times})"
        )


@dataclass(frozen=True)
class Widened:
    """Nets whose routed wires, on each metal from "m2" up, or on the
    metals `layers` names, are `nm` wide, as a routing picture's
    `width(nets, nm)` or `width(nets, nm, layers=...)` states it
    (`techniques::stated_metal::narrow_wires`). `widened` writes the nets
    and the layers sorted, so
    that a statement reads one way whatever order it names them in."""

    nets: tuple[str, ...]
    nm: int
    layers: tuple[str, ...] = ()

    def __str__(self) -> str:
        layers = f", layers={_side_text(self.layers)}" if self.layers else ""
        return f"width({_side_text(self.nets)}, {spelled(self.nm)}{layers})"


# The matching test's tolerance of the same metal: the members' shares of
# their gate area under each conductor within this of each other
# (matching_measures.METAL, which a test holds this to), in parts of 10,000,
# which the routing lowering's rows compute in whole numbers
# (keep_off.rs), and as a fraction, the same float as 0.01.
EQUAL_METAL_PARTS, EQUAL_METAL = _core.equal_metal()


@dataclass(frozen=True)
class SameMetal:
    """The same metal over each of matched devices' gates, as a routing
    picture's `same_metal(*members, coverage=...)` states it
    (`techniques::matched_gates::covered_gates`): with coverage "none", no
    metal of any net, on any conductor of the crate's `COVERING`, over any
    member's gate, so that each member has none; with "equal", on each
    conductor of `COVERING`, the members'
    shares of their gate area under metal of any net within
    `EQUAL_METAL` of each other; as the matching test's same metal
    measures it. The members are a matched group of the schematic's that
    asks for the same metal; the routing lowering keeps its metal off
    their gates, or places the metal that crosses them so that their
    shares match."""

    members: tuple[str, ...]
    coverage: str

    def __str__(self) -> str:
        names = ", ".join(
            f'"{m}"' if isinstance(m, str) else repr(m) for m in self.members
        )
        coverage = (
            f'"{self.coverage}"'
            if isinstance(self.coverage, str)
            else repr(self.coverage)
        )
        return f"same_metal({names}, coverage={coverage})"


@dataclass(frozen=True)
class SingleCuts:
    """Nets whose connections the layout makes by one cut where it would
    otherwise make two, as a block states it with `single_cuts(nets,
    why=...)`, the trade-off made in the open where space or a spec forbids
    the second cut: the lowering and the rows don't make room for a second
    cut on them, and the redundant cuts' check takes their single cuts as
    shortfalls that the block accepts, which the sign-off table names with
    `why` (decisions/verification.md, "The redundant cuts hold every
    connection to two cuts ..."). With `at`, the routing's vias of the nets
    that keep one cut, by name: the lowering makes room for a second cut at
    every other via of the nets, the rows' heads on them hold two, and the
    check accepts the single cuts of those vias alone. `single_cut_nets`
    writes the nets and the vias sorted, so that a statement reads one way
    whatever order it names them in."""

    nets: tuple[str, ...]
    why: str
    at: tuple[str, ...] = ()

    def __str__(self) -> str:
        at = f", at={_side_text(self.at)}" if self.at else ""
        return f"single_cuts({_side_text(self.nets)}{at}, why={spelled(self.why)})"


@dataclass(frozen=True)
class TwoCuts:
    """Vias of the routing, by name, whose cuts stand two side by side
    along `along`, "x" or "y", at each of their cuts that a connection
    would have alone, as a block states it with `two_cuts(at=...,
    along=...)`: the exact value of the cuts' open choice, which the
    lowering's solve would otherwise choose (proposals/done/lowering.md, "Open
    choices"); `single_cuts` states the other value, one cut, with the
    reason that the check accepts it for. Mirror images, and a crossing's
    coupled vias, are named together. `two_cut_vias` writes the vias
    sorted."""

    at: tuple[str, ...]
    along: str

    def __str__(self) -> str:
        return f"two_cuts(at={_side_text(self.at)}, along={spelled(self.along)})"


@dataclass(frozen=True)
class CutChoices:
    """The mode in which the lowering's solve chooses the vias' cuts, as a
    block states it with `cut_choices(mode)`: "auto", one cut or two along
    either axis, the default; or "heuristic", one cut or two along the
    wires' axis, a smaller solve that keeps more cuts single."""

    mode: str

    def __str__(self) -> str:
        return f"cut_choices({spelled(self.mode)})"


@dataclass(frozen=True)
class LeastWidths:
    """Nets and metal layers that retain minimum line widths for `why`."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        parts = []
        if self.nets:
            parts.append(f"nets={_side_text(self.nets)}")
        if self.layers:
            parts.append(f"layers={_side_text(self.layers)}")
        parts.append(f"why={spelled(self.why)}")
        return "least_widths(" + ", ".join(parts) + ")"


@dataclass(frozen=True)
class NoEndPads:
    """Nets and metal layers whose route ends omit extra pads for `why`,
    and the room that the routing lowering keeps for them
    (decisions/routing.md, "The lowering keeps the room of the end
    pad ..."). With `at`, the routing's vias of the nets, by name, whose
    cuts alone omit them: the lowering keeps the room at every other via,
    and G13 pads every other cut."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str
    at: tuple[str, ...] = ()

    def __str__(self) -> str:
        parts = []
        if self.nets:
            parts.append(f"nets={_side_text(self.nets)}")
        if self.layers:
            parts.append(f"layers={_side_text(self.layers)}")
        if self.at:
            parts.append(f"at={_side_text(self.at)}")
        parts.append(f"why={spelled(self.why)}")
        return "no_end_pads(" + ", ".join(parts) + ")"


@dataclass(frozen=True)
class NoNotchFill:
    """Nets and metal layers whose end pads take no same-net fill for
    `why`, so that a pad that would leave a notch beside more of its net
    goes without."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        parts = []
        if self.nets:
            parts.append(f"nets={_side_text(self.nets)}")
        if self.layers:
            parts.append(f"layers={_side_text(self.layers)}")
        parts.append(f"why={spelled(self.why)}")
        return "no_notch_fill(" + ", ".join(parts) + ")"


@dataclass(frozen=True)
class LeastEndCaps:
    """Gate nets whose fingers' end caps stay at the least, past the
    diffusion, for `why`: G13 lengthens none of them. A cap is poly, so
    `layers` is empty or "poly"."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        parts = []
        if self.nets:
            parts.append(f"nets={_side_text(self.nets)}")
        parts.append(f"why={spelled(self.why)}")
        return "least_end_caps(" + ", ".join(parts) + ")"


@dataclass(frozen=True)
class LeastEnclosures:
    """Nets and metal layers whose cuts' enclosures stay at the least for
    `why`: G13 relaxes none of them."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        parts = []
        if self.nets:
            parts.append(f"nets={_side_text(self.nets)}")
        if self.layers:
            parts.append(f"layers={_side_text(self.layers)}")
        parts.append(f"why={spelled(self.why)}")
        return "least_enclosures(" + ", ".join(parts) + ")"


@dataclass(frozen=True)
class LeastSpaces:
    """Nets and metal layers whose pairs of different nets the layout may
    draw at the PDK's least space for `why`, where it draws them at its
    relaxed space otherwise (`Tech.relaxed_space`): a pair that one of
    its nets is in, on one of its layers."""

    nets: tuple[str, ...]
    layers: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        parts = []
        if self.nets:
            parts.append(f"nets={_side_text(self.nets)}")
        if self.layers:
            parts.append(f"layers={_side_text(self.layers)}")
        parts.append(f"why={spelled(self.why)}")
        return "least_spaces(" + ", ".join(parts) + ")"

    def covers(self, a: str, b: str, layer: str) -> bool:
        """Whether the pair of nets `a` and `b` on `layer` may stand at the
        least space by this statement."""
        return (not self.nets or a in self.nets or b in self.nets) and (
            not self.layers or layer in self.layers
        )


# The statements that keep one of G13's minima, each scoped by nets and
# layers, with a reason.
RELAXATIONS = (
    LeastWidths,
    NoEndPads,
    NoNotchFill,
    LeastEndCaps,
    LeastEnclosures,
    LeastSpaces,
)


@dataclass(frozen=True)
class NoMatchedEnclosures:
    """Matched devices whose cuts the layout encloses by their layers' own
    least enclosures, where the PDK asks for more around a matched device's
    (`Tech.matched_enclosure`), for `why`, as a block states it with
    `no_matched_enclosures(devices, why=...)`, declining the guideline where
    its spec or its picture forbids what the figure costs: the rows and the
    resistors draw those devices' cuts as any other device's, and the
    matched cuts' check takes their shortfalls as the block's stated answer,
    which the sign-off table names with `why` (decisions/verification.md,
    "The matched cuts hold each matched device's contacts ..."). Empty
    `devices`, every matched device of the block. Not one of G13's
    minima (`LeastEnclosures` keeps G13's relaxed enclosures off a net)."""

    devices: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        devices = f"{_side_text(self.devices)}, " if self.devices else ""
        return f"no_matched_enclosures({devices}why={spelled(self.why)})"


@dataclass(frozen=True)
class Ordered:
    """Two objects of the routing, by name (a diagram's as
    docs/stick_format.md, "Names", gives them, or a native row's object), and the relation between them, `first` "left of",
    "right of", "below" or "above" `second`, on `layers` (every layer where
    empty), as a block states it with `order(first, second, relation)`: the
    exact value of an order that a layout leaves open between them, which
    the lowering's solve otherwise takes (decisions/routing.md, "Every
    layout completes its orders in the lowering's solve, ..."), and
    which it reports as it took it (`Routed.choices`' orders, `OrderTaken`),
    for a layout to pin. A larger pad's side of a shape is `Sided`'s."""

    first: str
    second: str
    relation: str
    layers: tuple[str, ...] = ()

    def __str__(self) -> str:
        layers = f", layers={spelled(self.layers)}" if self.layers else ""
        return f"order({spelled(self.first)}, {spelled(self.second)}, {spelled(self.relation)}{layers})"


@dataclass(frozen=True)
class Sided:
    """The side of a shape of `other` that the pads of via `via` on `layer`
    stand on, `via` "left of", "right of", "below" or "above" `other`, as a
    block states it with `side(via, other, relation, layer=...)`: the exact
    value of the lowering's choice of a larger pad's side of a shape that
    the via's room brings it near, which its solve otherwise takes and
    reports (`Routed.choices`, `SideTaken`), each of the via's pads on
    `layer` apart from each of `other`'s shapes on `layer`, and on each
    layer that the rules keep a space from it, by the space that that
    choice keeps (decisions/routing.md, "A pad's side is stated by
    `side`, ..."). `other` is a node or a segment of the routing, a
    straight run of several segments by its first, a native object, which
    stands for the shapes drawn before the routing that it holds, or
    "existing geometry", for those that no object holds. Where an object,
    or "existing geometry", holds several shapes there, `shape` names one by
    its place among them, from 0, as the report names it: row by row, by the
    native rows that draw them in the layout's order (`place_rows`' from the
    top, `place_frames`' frame by frame) and then those that no row draws,
    and within each by their rectangles' left, bottom and right edges, then
    their layers, then the request's order. No offsets of the rows and the
    frames change it: a row's own shapes move with it, and the pieces of a
    guard ring that the placement draws again for a row as it moves the rows
    apart keep their left, bottom and right edges, only their tops
    stretching, while the ring's contacts, whose count changes, are on no
    layer that a via's pads keep a space from. None where it holds one."""

    via: str
    other: str
    relation: str
    layer: str
    shape: int | None = None

    def __str__(self) -> str:
        shape = "" if self.shape is None else f", shape={spelled(self.shape)}"
        return (
            f"side({spelled(self.via)}, {spelled(self.other)}, {spelled(self.relation)}, "
            f"layer={spelled(self.layer)}{shape})"
        )


@dataclass(frozen=True)
class AllowUnrelatedConductors:
    """A matched group of the schematic's that asks for no unrelated
    conductors (GF180MCU's MP.10), over whose gates the layout allows other
    nets' conductors, for `why`, as a block states it with
    `allow_unrelated_conductors(*members, why=...)`, naming the group by all
    its members: the routing lowering doesn't keep other nets' routing off
    the members' gates (decisions/routing.md, "The lowering keeps
    other nets' routing off the gates of a matched group that asks for no
    unrelated conductors ..."), and nothing else changes: the matching test
    measures the group as before, the target's known violations record its
    shortfall, and the sign-off table names `why` on the matching line."""

    members: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        members = "".join(f"{spelled(m)}, " for m in self.members)
        return f"allow_unrelated_conductors({members}why={spelled(self.why)})"


def single_cut_nets(
    nets: str | Sequence[str], why: str, at: str | Sequence[str] = ()
) -> SingleCuts:
    """`SingleCuts` with the nets written as a net or a sequence of nets,
    and the vias `at` as a via or a sequence of vias, each sorted, a via
    named twice kept twice; `stated_problem` says what is wrong with it."""
    vias = (at,) if isinstance(at, str) else tuple(at)
    if all(isinstance(v, str) for v in vias):
        vias = tuple(sorted(vias))
    return SingleCuts(_side(nets), why, vias)


def two_cut_vias(at: str | Sequence[str], along: str) -> TwoCuts:
    """`TwoCuts` with the vias `at` written as a via or a sequence of vias,
    sorted, a via named twice kept twice; `stated_problem` says what is
    wrong with it."""
    vias = (at,) if isinstance(at, str) else tuple(at)
    if all(isinstance(v, str) for v in vias):
        vias = tuple(sorted(vias))
    return TwoCuts(vias, along)


def widened(nets: str | Sequence[str], nm: int, layers: Sequence[str] = ()) -> Widened:
    """`Widened` with the nets written as a net or a sequence of nets, and
    `layers` (empty for every metal from "m2" up), each sorted;
    `stated_problem` says what is wrong with it. mirrored_test holds the
    crate's `Widened::sorted` to it."""
    return Widened(_side(nets), nm, _side(tuple(layers)) if layers else ())


def spaced(a: str | Sequence[str], b: str | Sequence[str], times: int) -> Spaced:
    """`Spaced` with each set written as a net or a sequence of nets, sorted,
    and the two sets in order; `stated_problem` says what is wrong with it.
    mirrored_test holds the crate's `Spaced::sorted` to it."""
    sides = (_side(a), _side(b))
    try:
        first, second = sorted(sides)
    except TypeError:  # a net that isn't a string, which stated_problem names
        first, second = sides
    return Spaced(first, second, times)


def _side(nets: str | Sequence[str]) -> tuple[str, ...]:
    if isinstance(nets, str):
        return (nets,)
    if isinstance(nets, (tuple, list)):
        if all(isinstance(n, str) for n in nets):
            return tuple(sorted(set(nets)))
        return tuple(nets)
    return ()


def _side_text(nets: tuple[object, ...]) -> str:
    """Nets, or a width's layers, as a block writes them: one bare, more as a
    tuple."""
    quoted = [f'"{n}"' if isinstance(n, str) else repr(n) for n in nets]
    return quoted[0] if len(quoted) == 1 else f"({', '.join(quoted)})"


# What authored routing on native rows states with `Layout.state`, and a
# block's nets that keep single cuts, which it may state without rows.
Stated = (
    Shielded
    | Cleared
    | Alike
    | Spaced
    | Widened
    | SameMetal
    | SingleCuts
    | LeastWidths
    | NoEndPads
    | NoNotchFill
    | LeastEndCaps
    | LeastEnclosures
    | LeastSpaces
    | NoMatchedEnclosures
    | AllowUnrelatedConductors
    | Ordered
    | TwoCuts
    | CutChoices
    | Sided
)

# The classes by which `_core` tells a statement's kind, in the order in
# which the Python's `stated_problem` asked `isinstance`, `Cleared` last, of
# which it asked none: a subclass's instance is of its class's kind, and any
# other value, of no kind, is read as a `Cleared` too, by its `rows`, as the
# Python's check read it, but `Layout.state`'s check tells it apart, as the
# Python's `isinstance` did.
_core.statement_classes(
    (
        Spaced,
        Widened,
        SameMetal,
        SingleCuts,
        TwoCuts,
        CutChoices,
        Ordered,
        Sided,
        AllowUnrelatedConductors,
        NoMatchedEnclosures,
        *RELAXATIONS,
        Alike,
        Shielded,
        Cleared,
    )
)


def stated_problem(statement: Stated) -> str:
    """What is wrong with `statement` as written, whatever it is stated
    on; "" if nothing is."""
    return _core.stated_problem(statement)


def mosfets(module: circuit_pb2.Module) -> dict[str, circuit_pb2.Mosfet]:
    """The MOSFETs of a schematic's `module`, by name."""
    devices = module.netlist.devices
    return {name: devices[i].mosfet for name, i in _core.mosfets(module)}


_S = TypeVar("_S", TwoCuts, Sided, SingleCuts)


def _written(statement: _S) -> _S:
    wrong = stated_problem(statement)
    if wrong:
        raise LayoutError(wrong)
    return statement


def single_cuts(
    nets: str | Sequence[str], *, at: str | Sequence[str] = (), why: str
) -> SingleCuts:
    """A statement for `Layout.state`: nets `nets` (a net, or nets) whose
    connections keep one cut where the layout would draw two, for `why`, a
    reason, which the sign-off table names: the routing lowering and the
    rows' gate heads don't make room for a second cut on them, and the
    redundant cuts' check takes their single cuts as the block's stated
    answer (decisions/verification.md, "The redundant cuts hold every
    connection to two cuts ..."). With `at` (a via, or vias), only the
    routing's vias that it names keep one cut, by the names of the routing
    objects, a diagram's as docs/stick_format.md, "Names", gives them: the
    lowering makes room for a second cut at every other via of the nets, the
    rows' heads on them hold two, and the check accepts the single cuts of
    the named vias alone. A LayoutError if it names no net, gives no reason,
    or names a via twice."""
    return _written(single_cut_nets(nets, why, at))


def two_cuts(at: str | Sequence[str], *, along: str) -> TwoCuts:
    """A statement for `Layout.state`, before the routing is lowered: vias
    of the routing `at` (a via, or vias), by the names of the routing
    objects, whose cuts stand two side by side along `along`, "x" or "y",
    at each of their cuts that a connection would have alone: the exact
    value of the open choice that the lowering's solve otherwise makes
    (proposals/done/lowering.md, "Open choices"), for a block whose solve is
    too large or that pins what it chose: each room that a lowering took,
    which it reports with its vias and its way (`Layout.lowered_choices`,
    `RoomTaken`), as routing/pins.py's `pinning` states it. Mirror images,
    and a crossing's coupled vias, are named together along one axis;
    `single_cuts` states one cut, with its reason. A LayoutError if it
    names no via, a via twice, or another axis."""
    return _written(two_cut_vias(at, along))


def side(
    via: str, other: str, relation: str, *, layer: str, shape: int | None = None
) -> Sided:
    """A statement for `Layout.state`, before the routing that draws `via`
    is lowered: the pads of via `via` on `layer` "left of", "right of",
    "below" or "above" the shapes of `other`, a node or a segment of the
    routing (a straight run of several segments by its first), a native
    row's object, for the shapes drawn before the routing that it holds, or
    "existing geometry", for those that no object holds, each pad apart from
    each of them on `layer`, and on each layer that the rules keep a space
    from it, by the space that the lowering's choice of that side keeps, but
    where an object, or "existing geometry", holds several shapes there,
    from the one at place `shape` among them alone, from 0, row by row, by
    the native rows that draw them in the layout's order and then those
    that no row draws, and within each by their rectangles' left, bottom
    and right edges, then their layers, then the request's order, which no
    offsets of the rows change (decisions/routing.md says why): the
    exact value of a choice of the lowering's solve, the side of a via's
    larger pad of a shape that its room brings it near, which the drawing
    reports where the solve chose it (`Layout.lowered_choices`, `SideTaken`),
    so that a layout can pin what it took (routing/pins.py's `pinning`;
    decisions/routing.md, "A pad's side is stated by `side`, ..."). The
    lowering of the graph that holds `via` holds it in its decide and draw
    passes and its builds of a room, in place of that choice, whether or not
    the room brings the pad near; it refuses an item that neither the graph
    nor the native rows hold, a via with no pad, or an item with no shape,
    on `layer`, a `shape` of a node or a segment, and, of an object's or
    "existing geometry"'s shapes, none named where it holds several or a
    place past them. A LayoutError for another relation, a via named as its
    own item, a `shape` that isn't a whole number from 0, or a side of the
    same via, layer, item and shape stated already otherwise."""
    return _written(Sided(via, other, relation, layer, shape))
