"""The statements that a layout states (`Layout.state`) and that authored
routing and pictures carry, together `Stated`: the techniques (`Shielded`,
`Cleared`, `Spaced`, `Widened`, `SameMetal`); the choices of the vias' cuts,
of orders and of the pads' sides (`SingleCuts`, `TwoCuts`, `CutChoices`,
`Ordered`, `Sided`); the
figures that a block keeps at the PDK's least rather than Ledare's
(`RELAXATIONS`: `LeastSpaces`, `LeastWidths`, ...); and what a block allows
its matched devices (`NoMatchedEnclosures`, `AllowUnrelatedConductors`).
With them, the pure functions on them, which read no rows, no cell and no
`Layout`:

* what is wrong with a statement as written (`stated_problem`); with one
  stated in a block, from its schematic's module and its name, the PDK's
  rules (`Tech`) and what the block states already (`block_width_problem`,
  `spaced_from_shield`); and with a shape drawn as the block's routing
  (`generated_problem`);
* what a block's statements state: the nets and the vias that keep single
  cuts and the vias that stand two (`single_nets`, `single_vias`,
  `stated_two_cut_vias`); and
  its schematic's MOSFETs (`mosfets`);
* the gates of a matched group among a cell's shapes, and each member's
  share of its gate area under metal, which a statement of the same metal
  reads (`gates`, `shares`, `covered_area`, `unequal_shares`);
* how a cell's shapes and pins break the statements that shield a net
  (`unshielded_columns`), which the lowering reads of the shapes drawn
  before the routing.

The checks are the crate `statements`'s (statements.rs), which this module
calls through ledare.layout._core: a statement crosses as it is, of the
kind that its class is an instance of, its fields' values as a block gave
them, which its own check (`stated_problem`) reads through Python's own
operations where the Python did, its refusal after its own text; and the
other checks read the typed records of the statements that pass it,
comparing their values as Python does. The dataclasses, their text and the
constructors that a block's arguments go through stay here, the text and
`LeastSpaces.covers` with their Rust copies, which mirrored_test holds to
them. The routing lowering reads them here, apart from layout.py,
techniques.py and the rows' placement (proposals/done/lowering.md, step 9). techniques.py,
whose checks of the drawn cell compare it with them, re-exports those that
its callers import from it, and layout.py's `Layout` and `Snapshot` call
the checks.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from collections.abc import Set as AbstractSet
from dataclasses import dataclass
from typing import TypeVar, cast

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Pin, Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import EdgePin
from ledare.parameters_pb2 import (
    NoMatchedEnclosures as ParametersNoMatchedEnclosures,
)
from ledare.parameters_pb2 import SingleCuts as ParametersSingleCuts


@dataclass(frozen=True)
class Shielded:
    """`net`'s columns flanked by `by`'s, a supply's or ground's, as a
    routing picture's `shield(net, by=...)` states it: each vertical strip
    of `net`'s metal on "m3" or above has `by`'s metal of its layer
    nearest on each side, at every height along it, which joins `by`'s tap
    rail or pin through metal (`unshielded_columns`)."""

    net: str
    by: str

    def __str__(self) -> str:
        return f'shield("{self.net}", by="{self.by}")'


@dataclass(frozen=True)
class Cleared:
    """Native rows, next to each other, over which no metal of a net but
    theirs crosses, on every metal, as a routing picture's `clear(*rows)`
    states it (`uncleared_rows`)."""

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
        gaps = ", ".join(repr(gap) for gap in self.gaps)
        return f"alike({gaps}, why={self.why!r})"


@dataclass(frozen=True)
class Spaced:
    """Two disjoint sets of nets whose metal, on each metal from "m2" up,
    stays `times` that layer's least spacing apart, edge to edge, as a
    routing picture's `spacing(a, b, times=k)` states it (`unspaced_nets`).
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
    (`narrow_wires`). `widened` writes the nets and the layers sorted, so
    that a statement reads one way whatever order it names them in."""

    nets: tuple[str, ...]
    nm: int
    layers: tuple[str, ...] = ()

    def __str__(self) -> str:
        layers = f", layers={_side_text(self.layers)}" if self.layers else ""
        return f"width({_side_text(self.nets)}, {self.nm!r}{layers})"


# The conductors over a gate that the matching test's same metal reads,
# each a layer of its own (matching_measures.METALS, which a test holds this to):
# SKY130's local interconnect, the metals and a MIM capacitor's top plate.
COVERING: tuple[str, ...] = tuple(_core.covering())

# The conductors below the metals that GF180MCU's MP.10, no unrelated
# conductors, counts over or under a matched device's gates where they are a
# net's (matching_measures.UNDER_METALS, which a test holds this to):
# diffusion, taps and poly; a channel's own diffusion has no net.
UNDER_COVERING: tuple[str, ...] = tuple(_core.under_covering())


def counts_over_gate(layer: str, net: str, own: Collection[str] | None = None) -> bool:
    """Whether a shape on `layer` of `net` counts over a matched member's
    gates: with `own` None, under the same metal, every conductor of
    `COVERING` of any net, the members' own included; with the member's own
    nets `own`, under no unrelated conductors, a conductor of `COVERING`, or
    of `UNDER_COVERING` of a net, of a net other than `own`'s. The one
    predicate of the routing lowering's keep-off, before its solve and at
    its drawing, and of `finish`'s check of the same metal
    (`techniques.covered_gates`; statements.rs's `counts_over_gate`)."""
    return _core.counts_over_gate(layer, net, None if own is None else set(own))


# How a statement of the same metal over matched devices holds it: "none",
# no metal over any member's gate; "equal", the same share of each member's
# gate area under each conductor, within the matching test's tolerance.
COVERAGES = ("none", "equal")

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
    (`covered_gates`): with coverage "none", no metal of any net, on any
    conductor of `COVERING`, over any member's gate, so that each member
    has none; with "equal", on each conductor of `COVERING`, the members'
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


def same_metal_problem(members: Sequence[object], coverage: object) -> str:
    """What is wrong with keeping the metal over devices `members`' gates
    by `coverage`, as a routing statement (`SameMetal`, the routing IR's
    `SameMetal`) writes it; "" if nothing is. Whether the members are a
    matched group of the schematic's is the layout's to check."""
    return _core.same_metal_problem(members, coverage)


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
        return f"single_cuts({_side_text(self.nets)}{at}, why={self.why!r})"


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
        return f"two_cuts(at={_side_text(self.at)}, along={self.along!r})"


# The modes of the cuts' open choice that a block may state
# (`cut_choices`), full auto by default.
CUT_MODES = ("auto", "heuristic")


@dataclass(frozen=True)
class CutChoices:
    """The mode in which the lowering's solve chooses the vias' cuts, as a
    block states it with `cut_choices(mode)`: "auto", one cut or two along
    either axis, the default; or "heuristic", one cut or two along the
    wires' axis, a smaller solve that keeps more cuts single."""

    mode: str

    def __str__(self) -> str:
        return f"cut_choices({self.mode!r})"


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
        parts.append(f"why={self.why!r}")
        return "least_widths(" + ", ".join(parts) + ")"


@dataclass(frozen=True)
class NoEndPads:
    """Nets and metal layers whose route ends omit extra pads for `why`,
    and the room that the routing lowering keeps for them
    (decisions/routing.md, "The lowering keeps the room of the end
    pad ..."). With `at`, the routing's vias of the nets, by name, whose
    cuts alone omit them: the lowering keeps the room at every other via,
    and G13 pads every other cut. `no_end_pad_vias` writes the vias
    sorted."""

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
        parts.append(f"why={self.why!r}")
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
        parts.append(f"why={self.why!r}")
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
        parts.append(f"why={self.why!r}")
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
        parts.append(f"why={self.why!r}")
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
        parts.append(f"why={self.why!r}")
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
    `devices`, every matched device of the block;
    `no_matched_enclosure_devices` writes them sorted. Not one of G13's
    minima (`LeastEnclosures` keeps G13's relaxed enclosures off a net)."""

    devices: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        devices = f"{_side_text(self.devices)}, " if self.devices else ""
        return f"no_matched_enclosures({devices}why={self.why!r})"


# The relations that an order states between two routing objects
# (`Ordered`).
RELATIONS = ("left of", "right of", "below", "above")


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
        layers = f", layers={self.layers!r}" if self.layers else ""
        return f"order({self.first!r}, {self.second!r}, {self.relation!r}{layers})"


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
        shape = "" if self.shape is None else f", shape={self.shape!r}"
        return (
            f"side({self.via!r}, {self.other!r}, {self.relation!r}, "
            f"layer={self.layer!r}{shape})"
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
    shortfall, and the sign-off table names `why` on the matching line.
    `allowed_unrelated` writes the members sorted, so that a statement reads
    one way whatever order it names them in."""

    members: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        members = "".join(f"{m!r}, " for m in self.members)
        return f"allow_unrelated_conductors({members}why={self.why!r})"


def allowed_unrelated(members: Sequence[str], why: str) -> AllowUnrelatedConductors:
    """`AllowUnrelatedConductors` with the members sorted, a member named
    twice kept twice; `stated_problem` says what is wrong with it."""
    return AllowUnrelatedConductors(tuple(sorted(members)), why)


def no_matched_enclosure_devices(
    devices: str | Sequence[str], why: str
) -> NoMatchedEnclosures:
    """`NoMatchedEnclosures` with the devices written as a device or a
    sequence of devices, sorted; `stated_problem` says what is wrong with
    it."""
    return NoMatchedEnclosures(_side(devices), why)


def relaxation_scope(
    nets: str | Sequence[str], layers: str | Sequence[str]
) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """Normalize an opt-out's net and layer scope; empty means all."""
    return _side(nets), _side(layers)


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


def no_end_pad_vias(at: str | Sequence[str]) -> tuple[str, ...]:
    """The vias `at` of a `NoEndPads`, written as a via or a sequence of
    vias, sorted, a via named twice kept twice; `stated_problem` says what
    is wrong with them."""
    vias = (at,) if isinstance(at, str) else tuple(at)
    if all(isinstance(v, str) for v in vias):
        vias = tuple(sorted(vias))
    return vias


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
    `layers`, as `given_layers` gives a block's `layers=` (empty for every
    metal from "m2" up), each sorted; `stated_problem` says what is wrong
    with it."""
    return Widened(_side(nets), nm, _side(tuple(layers)) if layers else ())


def given_layers(layers: object) -> tuple[tuple[str, ...], str]:
    """A width's `layers=` as a block gives it, a metal or any collection of
    metals, as a tuple, and what is wrong with it: None, its default, is
    every metal from "m2" up, (); but an empty collection, which would read
    as that default, names nothing, and is refused, as is what isn't a
    string or a collection of strings ("" if nothing is wrong)."""
    if layers is None:
        return (), ""
    if isinstance(layers, str):
        given: tuple[object, ...] = (layers,)
    elif isinstance(layers, AbstractSet):
        # A set's in a stated order, as it has none of its own.
        given = tuple(sorted(layers, key=repr))
    elif isinstance(layers, Iterable):
        given = tuple(layers)
    else:
        return (), f"layers={layers!r}: name a metal, or metals, from m2 up"
    if not given or any(not isinstance(k, str) or not k or k.isspace() for k in given):
        written = _side_text(given) if given else "()"
        return (), f"layers={written}: name a metal, or metals, from m2 up"
    return tuple(str(k) for k in given), ""


def width_problem(
    nets: Sequence[str], nm: object, layers: Sequence[object] = ()
) -> str:
    """What is wrong with drawing nets `nets`' routed wires `nm` wide, on
    every metal from "m2" up or on `layers`, as a routing statement
    (`Widened`, the routing IR's `Width`) writes it; "" if nothing is.
    Which layers are metals that a width can size is the PDK's, which the
    lowering and the layout check (`layers_problem`)."""
    return _core.width_problem(nets, nm, layers)


def layers_problem(tech: Tech, statement: Widened) -> str:
    """Why `statement`'s layers aren't metals that a width sizes on `tech`:
    each from the second metal up, as the first is a contact's stubs and
    straps in its lane, whose width the rows' contacts set, and a tap row's
    rail, whose height is native placement's (`rail_widths`); "" if they
    are, or if it names none, every metal from "m2" up. The message names
    the statement, its nets and the layer."""
    return _core.layers_problem(tech._core, statement)


def sized_layers(tech: Tech, statement: Widened) -> tuple[str, ...]:
    """The metals whose wires `statement` sizes on `tech`: those that it
    names, or every metal from "m2" up."""
    return tuple(_core.sized_layers(tech._core, statement))


def spaced(a: str | Sequence[str], b: str | Sequence[str], times: int) -> Spaced:
    """`Spaced` with each set written as a net or a sequence of nets, sorted,
    and the two sets in order; `stated_problem` says what is wrong with it."""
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


def least_spacing(tech: Tech, layer: str, times: int) -> int:
    """The distance that `times` `layer`'s least spacing is, on the grid."""
    return _core.least_spacing(tech._core, layer, times)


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


def spacing_problem(a: Sequence[str], b: Sequence[str], times: object) -> str:
    """What is wrong with keeping nets `a` from nets `b` `times` the least
    spacing apart, as a routing statement (`Spaced`, the routing IR's
    `Spacing`) writes it; "" if nothing is."""
    return _core.spacing_problem(a, b, times)


def stated_problem(statement: Stated) -> str:
    """What is wrong with `statement` as written, whatever it is stated
    on; "" if nothing is."""
    return _core.stated_problem(statement)


def block_width_problem(
    tech: Tech,
    statement: Widened,
    stated: Sequence[Stated],
    nets: Collection[str],
    name: str,
) -> str:
    """Why `statement` isn't stated with `stated`, which includes it, in
    block `name`, whose nets are `nets`, on `tech`: a layer that isn't a
    metal from "m2" up (`layers_problem`), a net that isn't one of them, or
    one that another width statement sizes otherwise, as wide on other
    layers included; "" if it can be stated."""
    return _core.block_width_problem(tech._core, statement, stated, nets, name)


def spaced_from_shield(statement: Stated, stated: Sequence[Stated]) -> str:
    """Why `statement`, a shield or a spacing, isn't stated with `stated`,
    which includes it: a spacing of a net from its own shield, which stands
    within room for another wire of it (`unshielded_columns`). A spacing
    contradicts that once it asks for the room, from 3 times the least
    spacing on a layer whose wires are as wide as its spacing, and short of
    it only narrows it, so stating both is contradictory or close to
    redundant; "" if it can be stated."""
    return _core.spaced_from_shield(statement, stated)


def single_nets(stated: Sequence[Stated]) -> frozenset[str]:
    """The nets whose connections keep single cuts, as `stated` states them
    whole (`single_cuts` without `at`)."""
    return frozenset(_core.single_nets(stated))


def single_vias(stated: Sequence[Stated]) -> dict[str, SingleCuts]:
    """The routing's vias that `stated` names to keep one cut (`single_cuts`'s
    `at`), by name, each with the statement that names it."""
    return {via: cast(SingleCuts, stated[i]) for via, i in _core.single_vias(stated)}


def stated_two_cut_vias(stated: Sequence[Stated]) -> dict[str, tuple[str, TwoCuts]]:
    """The routing's vias that `stated` names to stand two cuts
    (`two_cuts`), by name, each with its axis and the statement that names
    it."""
    return {
        via: (along, cast(TwoCuts, stated[i]))
        for via, along, i in _core.stated_two_cut_vias(stated)
    }


def by_path(members: Iterable[str]) -> bool:
    """Whether `members`, a statement's of a matched group, name a placed
    block's devices by their paths in the layout ("XC/M1", "X1/X3/M1"), as a
    parent names a group of a block that it places, where the layout's own
    devices are named bare ("M1"), those that its subcells draw among them;
    the crate's `by_path`."""
    return any("/" in m for m in members)


def mosfets(module: circuit_pb2.Module) -> dict[str, circuit_pb2.Mosfet]:
    """The MOSFETs of a schematic's `module`, by name."""
    devices = module.netlist.devices
    return {name: devices[i].mosfet for name, i in _core.mosfets(module)}


def generated_problem(
    tech: Tech, module: circuit_pb2.Module, name: str, shape: Shape
) -> str:
    """Why `shape` can't be drawn as routing in block `name`'s layout, whose
    schematic's module is `module`, on `tech`: a layer that the PDK hasn't,
    or a net that the schematic hasn't; "" if it can."""
    return _core.generated_problem(tech._core, module.netlist.nets, name, shape)


def gates(
    shapes: Collection[Shape],
    statement: SameMetal,
    mosfets: Mapping[str, circuit_pb2.Mosfet],
) -> dict[str, list[Rect]]:
    """The gates of `statement`'s members, each its fingers' channels among
    a cell's own `shapes`, as the fingers' recognition reads them
    (`fingers.channels`), by member, in the statement's order."""
    return dict(_core.gates(shapes, statement, mosfets))


def shares(
    found: Mapping[str, Sequence[Rect]], covering: Collection[Shape], layer: str
) -> dict[str, float]:
    """Each member's share of its gate area, its channels `found`, under
    the shapes of `covering` on `layer`, of any net: the union of their
    parts over its channels, as the matching test's same metal measures
    it."""
    return dict(_core.shares(found, covering, layer))


def covered_area(channels: Iterable[Rect], shapes: Iterable[Shape]) -> int:
    """The area of `channels` under `shapes`, the union of their parts
    over each channel, which don't overlap."""
    return int(_core.covered_area(channels, shapes))


def unequal_shares(
    found: Mapping[str, Sequence[Rect]], covering: Collection[Shape]
) -> list[str]:
    """Each conductor of `COVERING` on which the shares of the members'
    gate area, their channels `found`, under `covering` are further apart
    than `EQUAL_METAL`, with each member's share, the most first."""
    return _core.unequal_shares(found, covering)


def clipped(rect: Rect, to: Rect) -> Rect | None:
    """The part of `rect` within `to`, if they overlap; touching edges
    cover nothing."""
    found = _core.clipped(rect, to)
    return None if found is None else Rect(*found)


def unshielded_columns(
    tech: Tech,
    shapes: Collection[Shape],
    pins: Collection[Pin],
    statements: Sequence[Shielded],
) -> list[str]:
    """How the cell's `shapes` and `pins` break `statements`, read from the
    cell, at no pitch of its own, which authored routing doesn't keep. A
    column is a vertical strip of a net's metal (its rectangles at one x,
    joined where they overlap or touch) taller than a via's pads on its
    layer are alone, or joining two vias one above the other.
    Each column of a shielded net on "m3" or above has, at every height
    along it:

    * as the nearest metal of its layer on each side that isn't its own
      net's, the shield net's, too near for another wire of the layer's
      least width to fit between them at its least spacing from both;
    * no other net's column on a neighbouring metal over it, or between it
      and that shield, but the shield net's (a track that crosses it isn't
      a column);

    and that shield metal is joined, through metal and the cuts between
    metals, to the shield net's tap rail (its "m1" over its "tap") or
    carries its pin. A shielded net without a column is a problem too. A
    LayoutError where another net's column between a shielded column and
    its shield is of a net or on a layer whose name holds a space."""
    return _core.unshielded_columns(tech._core, shapes, pins, statements, LayoutError)


_S = TypeVar(
    "_S",
    TwoCuts,
    CutChoices,
    NoMatchedEnclosures,
    AllowUnrelatedConductors,
    Ordered,
    Sided,
    Shielded,
    Cleared,
    Alike,
    Spaced,
    Widened,
    SameMetal,
    SingleCuts,
    LeastWidths,
    NoEndPads,
    NoNotchFill,
    LeastEndCaps,
    LeastEnclosures,
    LeastSpaces,
)


def _written(statement: _S) -> _S:
    wrong = stated_problem(statement)
    if wrong:
        raise LayoutError(wrong)
    return statement


def shield(net: str, *, by: str) -> Shielded:
    """A statement for `Layout.state`: `net`'s columns flanked by `by`'s, a
    supply's or ground's, which land on its tap rails or are its pin (see
    `unshielded_columns`). A LayoutError if it names no net, or `net` shields
    itself."""
    return _written(Shielded(net, by))


def clear(*rows: str) -> Cleared:
    """A statement for `Layout.state`: native `rows`, next to each other,
    over which no metal of a net but theirs crosses (see
    `techniques.uncleared_rows`). A LayoutError if it names no rows, or a
    row twice."""
    return _written(Cleared(tuple(rows)))


def alike(*gaps: tuple[str, str], why: str) -> Alike:
    """A statement for `Layout.state`: the gaps between native rows
    `gaps` held equal, each named by the row above it and the row below
    it, two adjacent rows of one frame, for `why`, as the drawing step
    states it of the gaps that a stick diagram's symmetry statements keep
    each other's images. A LayoutError if it names fewer than two gaps, or
    one twice, or gives no reason."""
    return _written(Alike(tuple(gaps), why))


def spacing(a: str | Sequence[str], b: str | Sequence[str], *, times: int) -> Spaced:
    """A statement for `Layout.state`: the metal of nets `a` (a net, or
    nets) kept from that of nets `b`, on each metal from "m2" up, at least
    `times` that layer's least spacing apart, edge to edge (see
    `techniques.unspaced_nets`). A LayoutError if a side names no net, a net
    is on both sides, or `times` isn't a whole number of at least 2."""
    return _written(spaced(a, b, times))


def width(
    nets: str | Sequence[str], nm: int, *, layers: str | Iterable[str] | None = None
) -> Widened:
    """A statement for `Layout.state`: the routed wires of nets `nets` (a
    net, or nets), on each metal from "m2" up, or on the metals `layers`
    names (a metal, or a collection of metals, each from "m2" up), `nm`
    wide (see `techniques.narrow_wires`), which the routing lowering draws
    them; their wires on other metals keep their least. A LayoutError if it
    names no net, `nm` isn't a whole number of nm, or `layers` names no
    layer (an empty collection, which reads as the default, is refused) or
    something that isn't a layer's name; the layout and the lowering refuse
    a layer that isn't a metal from "m2" up."""
    on, wrong = given_layers(layers)
    if wrong:
        raise LayoutError(f"{widened(nets, nm)}: {wrong}")
    return _written(widened(nets, nm, on))


def same_metal(*members: str, coverage: str) -> SameMetal:
    """A statement for `Layout.state`: the same metal over the gates of
    devices `members`, a matched group of the schematic's that asks for the
    same metal, or of a block that it places, named by its members' paths
    from the layout's cell ("X1/M1", "X1/X3/M1"), never both, held by
    `coverage`, over the whole finished group, a placed block's own metal
    among it: "none", no metal of any net over any member's gate, on any
    conductor that the matching test reads (see `techniques.covered_gates`),
    which the routing lowering keeps its metal off; "equal", the same share
    of each member's gate area under each of them, which it places the
    columns and tracks that cross the gates for. A subcell's own drawing
    (`Layout.part`) may name part of such a group, the members that it draws,
    at "none", where the block's own layout states the whole group at "none"
    too, which the block's `finish` checks (`Cell.partial_same_metal`).
    A LayoutError if it names no device, one twice, or a coverage that is
    neither."""
    return _written(SameMetal(tuple(members), coverage))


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


def cut_choices(mode: str) -> CutChoices:
    """A statement for `Layout.state`, before the routing is lowered: the
    mode in which the lowering's solve chooses the vias' cuts, "auto", one
    cut or two along either axis, its default, or "heuristic", one cut or
    two along the wires' axis, a smaller solve that may keep more single
    cuts. A LayoutError for another mode."""
    return _written(CutChoices(mode))


def no_matched_enclosures(
    devices: str | Sequence[str] = (), *, why: str
) -> NoMatchedEnclosures:
    """A statement for `Layout.state`, before anything is drawn: matched
    devices `devices` (a device, or devices; every matched device of the
    block where it names none) whose cuts keep their layers' own least
    enclosures, where the PDK asks for more around a matched device's, for
    `why`, a reason, which the sign-off table names: the block declines the
    matched cuts' guideline there, as its spec or its picture forbids what
    the figure costs. The rows and the resistors draw those devices' cuts
    as any other device's, and the matched cuts' check takes their
    shortfalls as the block's stated answer (decisions/verification.md,
    "The matched cuts hold each matched device's contacts ..."). A
    LayoutError if it gives no reason."""
    return _written(no_matched_enclosure_devices(devices, why))


def order(
    first: str, second: str, relation: str, *, layers: str | Sequence[str] = ()
) -> Ordered:
    """A statement for `Layout.state`, before the routing is lowered: two
    objects of the routing, by name (a diagram's as docs/stick_format.md,
    "Names", gives them, or a native row's object), `first` "left of",
    "right of", "below" or "above" `second`, on `layers` (a layer, or
    layers; every layer by default): the exact value of an order that a
    layout leaves open between them, which the lowering's solve otherwise
    takes, and reports as it took it, open or not and stated or not
    (`Layout.lowered_choices`, `OrderTaken`), so that a layout can pin what
    it took (routing/pins.py's `pinning`); a lowering of a graph that has
    both objects states it among the graph's orders. A via's larger pad's
    side of a shape is `side`'s. A LayoutError for another relation, or one
    object named twice."""
    on = (layers,) if isinstance(layers, str) else tuple(layers)
    return _written(Ordered(first, second, relation, on))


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


def allow_unrelated_conductors(*members: str, why: str) -> AllowUnrelatedConductors:
    """A statement for `Layout.state`, before the routing is lowered: the
    matched group of devices `members`, all its members, that asks for no
    unrelated conductors (GF180MCU's MP.10), the schematic's own or a placed
    block's, named by its members' paths from the layout's cell ("X1/M1"),
    over whose gates the layout allows its own routing's other nets'
    conductors, for `why`, a reason, which the sign-off table names on the
    matching line: the routing lowering doesn't keep other nets' routing off
    their gates, as it keeps it off the gates of every other such group,
    within MP.10's 1 % of each member's gate area (decisions/routing.md,
    "The lowering keeps other nets' routing off the gates of a matched group
    that asks for no unrelated conductors ..."). Nothing else changes: the
    matching test measures the group, and the target's known violations
    record a shortfall. A LayoutError if it gives no reason, names fewer
    than two devices or one twice, or names devices that aren't one matched
    group that asks for no unrelated conductors, of the schematic's or of a
    block that it places, which `Layout.state` refuses."""
    return _written(allowed_unrelated(members, why))


def least_widths(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> LeastWidths:
    """State why these nets or layers retain their least metal widths.

    An empty scope means every net or every metal layer. The statement
    governs G13 drawing and is reported in the Guidelines sign-off.
    """
    on, metals = relaxation_scope(nets, layers)
    return _written(LeastWidths(on, metals, why))


def no_end_pads(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
    at: str | Sequence[str] = (),
) -> NoEndPads:
    """State why these nets or layers omit G13 route end pads, and the
    room that the routing lowering keeps for them; with `at`, only the
    cuts of the routing's vias that it names, by name, as `single_cuts`
    names them (decisions/routing.md, "The lowering keeps the room of the
    end pad ...")."""
    on, metals = relaxation_scope(nets, layers)
    return _written(NoEndPads(on, metals, why, no_end_pad_vias(at)))


def no_notch_fill(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> NoNotchFill:
    """State why these nets or layers take no G13 same-net notch fill, so
    that an end pad that would leave a notch beside more of its net goes
    without (decisions/layout_library.md, "G13 fills with a net's metal
    the notch ...")."""
    on, metals = relaxation_scope(nets, layers)
    return _written(NoNotchFill(on, metals, why))


def least_end_caps(nets: str | Sequence[str] = (), *, why: str) -> LeastEndCaps:
    """State why these gate nets' fingers keep their end caps at the least
    past the diffusion, which G13 otherwise lengthens where room allows
    (decisions/layout_library.md, "G13 lengthens a gate's end cap ...")."""
    on, _ = relaxation_scope(nets, ())
    return _written(LeastEndCaps(on, (), why))


def least_enclosures(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> LeastEnclosures:
    """State why these nets' or layers' cuts keep their metal's least
    enclosure, which G13 otherwise relaxes where room allows
    (decisions/layout_library.md, "G13 lengthens a gate's end cap ...")."""
    on, metals = relaxation_scope(nets, layers)
    return _written(LeastEnclosures(on, metals, why))


def least_spaces(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> LeastSpaces:
    """State why the pairs of different nets that these nets are in, on
    these layers, may stand at the PDK's least space, where the layout
    otherwise draws two nets' metal at its relaxed space
    (decisions/layout_library.md, "The layout draws two nets' metal at
    Ledare's relaxed space ...")."""
    on, metals = relaxation_scope(nets, layers)
    return _written(LeastSpaces(on, metals, why))


def parameters_single_cuts(params: Message) -> tuple[SingleCuts, ...]:
    """The statements of nets that keep single cuts that `params`, a
    block's parameters, hold in their one top-level repeated
    `ledare.SingleCuts` field, for `Layout.state`, as a procedural layout's
    host states them before its script runs (procedural/host.rs), and which
    a stick diagram's drawing refuses, as the diagram states its own: none
    where the message has no such field or leaves it empty. A LayoutError
    for a message with two such fields, or a statement that names no net,
    gives no reason or names a via twice."""
    name = _stated_field(
        params,
        ParametersSingleCuts,
        lambda count, fields: (
            f"the parameters have {count} fields of single cuts "
            f"({fields}): a block states them in one top-level "
            "repeated ledare.SingleCuts field"
        ),
    )
    return tuple(
        single_cuts(tuple(stated.nets), at=tuple(stated.at), why=stated.why)
        for stated in (getattr(params, name) if name is not None else ())
    )


def parameters_pins_field(params: Message, drawer: str) -> str | None:
    """The name of the one top-level repeated `ledare.EdgePin` field of
    `params`, a block's parameters, in which they state where the block's
    pins stand, which a stick diagram's and a procedural layout's steps find
    by its type alike: None where the message has none. A LayoutError,
    naming `drawer`, what draws the block, for a message with two such
    fields or more, rather than one of them read and the others
    ignored."""
    return _stated_field(
        params,
        EdgePin,
        lambda count, fields: (
            f"{drawer}: the parameters have {count} fields of stated "
            f"pins ({fields}): a block states where its pins stand "
            "in one top-level repeated ledare.EdgePin field"
        ),
    )


def parameters_no_matched_enclosures(
    params: Message,
) -> tuple[NoMatchedEnclosures, ...]:
    """The statements of matched devices whose cuts keep their layers' own
    least enclosures that `params`, a block's parameters, hold in their one
    top-level repeated `ledare.NoMatchedEnclosures` field, for `Layout.state`,
    as a stick diagram's drawing states them before it places its rows, and
    a procedural layout's host before its script runs: none where the
    message has no such field or leaves it empty. A LayoutError for a
    message with two such fields, or a statement that gives no reason."""
    name = _stated_field(
        params,
        ParametersNoMatchedEnclosures,
        lambda count, fields: (
            f"the parameters have {count} fields of matched devices' least enclosures "
            f"({fields}): a block states them in one top-level "
            "repeated ledare.NoMatchedEnclosures field"
        ),
    )
    return tuple(
        no_matched_enclosures(tuple(stated.devices), why=stated.why)
        for stated in (getattr(params, name) if name is not None else ())
    )


def _stated_field(
    params: Message, message: type[Message], refusal: Callable[[int, str], str]
) -> str | None:
    """The name of the one top-level repeated field of `message`'s type in
    `params`'s message type, by which a block's parameters state what the
    framework finds by its type, never by a field's name: None where it
    has none. A LayoutError for two such fields or more, whose message is
    `refusal` of their number and their names, joined by commas, in the
    order of their declaration."""
    descriptor = params.DESCRIPTOR
    wanted = message.DESCRIPTOR
    assert descriptor is not None and wanted is not None
    names = [
        field.name
        for field in descriptor.fields
        if field.is_repeated
        and field.message_type is not None
        and field.message_type.full_name == wanted.full_name
    ]
    if len(names) > 1:
        raise LayoutError(refusal(len(names), ", ".join(names)))
    return names[0] if names else None
