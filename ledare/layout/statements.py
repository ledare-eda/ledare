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
  `spaced_from_shield`, `routed_width_problem`,
  `routed_spacing_problem`); and with a shape
  drawn as the block's routing (`generated_problem`);
* what a block's statements state: the nets and the vias that keep single
  cuts, the vias that stand two and the mode of the cuts' choices
  (`single_nets`, `single_vias`, `stated_two_cut_vias`, `cut_mode`); and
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

from collections.abc import Collection, Iterable, Mapping, Sequence
from collections.abc import Set as AbstractSet
from dataclasses import dataclass
from typing import cast

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Pin, Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech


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


def cut_mode(stated: Sequence[Stated]) -> str:
    """The mode in which the lowering chooses the vias' cuts, as `stated`
    states it (`cut_choices`), "auto" where it doesn't."""
    return _core.cut_mode(stated)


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


def routed_spacing_problem(
    name: str, frozen: bool, stated: Sequence[Stated], statement: Spaced
) -> str:
    """Why the routing lowering can't keep `statement` in block `name`'s
    layout, finished where `frozen`, with `stated` (a spacing of a net from
    its own shield, `spaced_from_shield`); "" if it can."""
    return _core.routed_spacing_problem(name, frozen, stated, statement)


def routed_width_problem(
    tech: Tech,
    module: circuit_pb2.Module,
    name: str,
    frozen: bool,
    stated: Sequence[Stated],
    statement: Widened,
) -> str:
    """Why the routing lowering can't draw `statement` in block `name`'s
    layout, whose schematic's module is `module`, finished where `frozen`,
    with `stated` (a net of another width, stated already); "" if it
    can."""
    return _core.routed_width_problem(
        tech._core, module, name, frozen, stated, statement
    )


def generated_problem(
    tech: Tech, module: circuit_pb2.Module, name: str, shape: Shape
) -> str:
    """Why `shape` can't be drawn as routing in block `name`'s layout, whose
    schematic's module is `module`, on `tech`: a layer that the PDK hasn't,
    or a net that the schematic hasn't; "" if it can."""
    return _core.generated_problem(tech._core, module.netlist.nets, name, shape)


def gates(
    shapes: Sequence[Shape],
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
    shapes: Sequence[Shape],
    pins: Sequence[Pin],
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
