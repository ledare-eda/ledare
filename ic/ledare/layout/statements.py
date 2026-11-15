"""The statements that a layout states (`Layout.state`) and that authored
routing and pictures carry, together `Stated`: the techniques (`Shielded`,
`Cleared`, `Spaced`, `Widened`, `SameMetal`); the choices of the vias' cuts
and of orders (`SingleCuts`, `TwoCuts`, `CutChoices`, `Ordered`); the
figures that a block keeps at the PDK's least rather than Ledare's
(`RELAXATIONS`: `LeastSpaces`, `LeastWidths`, ...); and what a block allows
its matched devices (`NoMatchedEnclosures`, `AllowUnrelatedConductors`).
With them, the pure functions on them, which read no rows, no cell and no
`Layout`:

* what is wrong with a statement as written (`stated_problem`); with one
  stated in a block, from its schematic's module and its name, the PDK's
  rules (`Tech`) and what the block states already (`block_width_problem`,
  `block_same_metal_problem`, `spaced_from_shield`,
  `routed_width_problem`, `routed_spacing_problem`); and with a shape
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

The routing lowering reads them here, apart from layout.py, techniques.py
and the rows' placement (proposals/lowering.md, step 9). techniques.py,
whose checks of the drawn cell compare it with them, re-exports those that
its callers import from it, and layout.py's `Layout` and `Snapshot` call
the checks.
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from collections.abc import Set as AbstractSet
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.tech import Tech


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
    it and the row below it, two adjacent rows of one frame, as a routing
    picture's `draw` states it of the gaps that the picture's declarations
    keep each other's images, for `why`: the lowering holds them equal in
    its solve and in its errors' rooms, a gap that the layout pins holding
    the others as wide (decisions/authored_routing.md, "A gap between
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
COVERING = ("li", "m1", "m2", "m3", "m4", "m5", "capm")

# How a statement of the same metal over matched devices holds it: "none",
# no metal over any member's gate; "equal", the same share of each member's
# gate area under each conductor, within the matching test's tolerance.
COVERAGES = ("none", "equal")

# The matching test's tolerance of the same metal: the members' shares of
# their gate area under each conductor within this of each other
# (matching_measures.METAL, which a test holds this to), in parts of 10,000,
# which the routing lowering's rows compute in whole numbers
# (keep_off.py), and as a fraction, the same float as 0.01.
EQUAL_METAL_PARTS = 100
EQUAL_METAL = EQUAL_METAL_PARTS / 10_000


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
    if any(not isinstance(m, str) or not m or m.isspace() for m in members):
        return "name each member, a device of the schematic's"
    if len(set(members)) < 2:
        return "name the members of a matched group, at least two devices"
    repeated = sorted({str(m) for m in members if list(members).count(m) > 1})
    if repeated:
        return f"names {' and '.join(repeated)} twice"
    if coverage not in COVERAGES:
        return (
            f'coverage={coverage!r}: say "none", no metal over any member\'s '
            'gates, or "equal", the same share of each member\'s gates under '
            "each metal"
        )
    return ""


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
    lowering's solve would otherwise choose (proposals/lowering.md, "Open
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
    """Nets and metal layers whose route ends omit extra pads for `why`."""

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
    """Two objects of the routing, by name (a picture's as
    ic/ledare/docs/pictures.md, "How elements are named", gives them, or a
    native row's object), and the relation between them, `first` "left of",
    "right of", "below" or "above" `second`, on `layers` (every layer where
    empty), as a block states it with `order(first, second, relation)`: the
    exact value of an order that a picture leaves open between them, or of
    the side of a larger pad of a via's that comes near a shape, which the
    lowering's solve otherwise takes (decisions/authored_routing.md, "A
    picture's layout completes its orders in the lowering's solve"), and
    which it reports as it took it (`Routed.orders_chosen`), for a layout to
    pin."""

    first: str
    second: str
    relation: str
    layers: tuple[str, ...] = ()

    def __str__(self) -> str:
        layers = f", layers={self.layers!r}" if self.layers else ""
        return f"order({self.first!r}, {self.second!r}, {self.relation!r}{layers})"


@dataclass(frozen=True)
class AllowUnrelatedConductors:
    """A matched group of the schematic's that asks for no unrelated
    conductors (GF180MCU's MP.10), over whose gates the layout allows other
    nets' conductors, for `why`, as a block states it with
    `allow_unrelated_conductors(*members, why=...)`, naming the group by all
    its members: the routing lowering doesn't keep other nets' routing off
    the members' gates (decisions/authored_routing.md, "The lowering keeps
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
    if not nets or any(not isinstance(n, str) or not n or n.isspace() for n in nets):
        return "name a net, or nets"
    if type(nm) is not int or nm <= 0:
        return f"{nm!r}: a width is a whole number of nm, more than 0"
    if any(not isinstance(k, str) or not k or k.isspace() for k in layers):
        return (
            f"layers={_side_text(tuple(layers))}: name a metal, or metals, from m2 up"
        )
    return ""


def layers_problem(tech: Tech, statement: Widened) -> str:
    """Why `statement`'s layers aren't metals that a width sizes on `tech`:
    each from the second metal up, as the first is a contact's stubs and
    straps in its lane, whose width the rows' contacts set, and a tap row's
    rail, whose height is native placement's (`rail_widths`); "" if they
    are, or if it names none, every metal from "m2" up. The message names
    the statement, its nets and the layer."""
    for layer in statement.layers:
        if layer == tech.metals[0]:
            return (
                f"{statement}: {layer} is no layer that a width sizes: its "
                "wires are the contacts' stubs and straps, which keep their "
                "least, and a rail's height is place_rows's rail_widths"
            )
        if layer not in tech.metals:
            kind = (
                "a cut, not a metal"
                if tech.is_cut(layer)
                else f"no metal of {tech.name}"
            )
            return (
                f"{statement}: {layer} is {kind}; a width sizes "
                f"{', '.join(tech.metals[1:])}"
            )
    return ""


def sized_layers(tech: Tech, statement: Widened) -> tuple[str, ...]:
    """The metals whose wires `statement` sizes on `tech`: those that it
    names, or every metal from "m2" up."""
    return statement.layers or tuple(tech.metals[1:])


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
    return tech.snap_up(times * tech.space(layer))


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
)


def spacing_problem(a: Sequence[str], b: Sequence[str], times: object) -> str:
    """What is wrong with keeping nets `a` from nets `b` `times` the least
    spacing apart, as a routing statement (`Spaced`, the routing IR's
    `Spacing`) writes it; "" if nothing is."""
    for nets in (a, b):
        if not nets or any(
            not isinstance(n, str) or not n or n.isspace() for n in nets
        ):
            return "name a net, or nets, on each side"
    both = sorted(set(a) & set(b))
    if both:
        return f"{' and '.join(both)} {'is' if len(both) == 1 else 'are'} on both sides"
    if type(times) is not int or times < 2:
        return (
            f"times={times!r}: a whole number of times each layer's least "
            "spacing, at least 2 (once is the rule's own)"
        )
    return ""


def stated_problem(statement: Stated) -> str:
    """What is wrong with `statement` as written, whatever it is stated
    on; "" if nothing is."""
    if isinstance(statement, Spaced):
        wrong = spacing_problem(statement.a, statement.b, statement.times)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, Widened):
        wrong = width_problem(statement.nets, statement.nm, statement.layers)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, SameMetal):
        wrong = same_metal_problem(statement.members, statement.coverage)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, SingleCuts):
        if not statement.nets or any(
            not isinstance(n, str) or not n or n.isspace() for n in statement.nets
        ):
            return f"{statement}: name a net, or nets, that keep single cuts"
        if not isinstance(statement.why, str) or not statement.why.strip():
            return (
                f"{statement}: say why the nets keep single cuts (why=...), which "
                "the sign-off table names"
            )
        if any(not isinstance(v, str) or not v or v.isspace() for v in statement.at):
            return (
                f"{statement}: name each via that keeps one cut (at=...) by its "
                "routing object's name"
            )
        twice = sorted({v for v in statement.at if statement.at.count(v) > 1})
        if twice:
            return f"{statement}: names {' and '.join(twice)} twice"
        return ""
    if isinstance(statement, TwoCuts):
        if not statement.at or any(
            not isinstance(v, str) or not v or v.isspace() for v in statement.at
        ):
            return (
                f"{statement}: name each via whose cuts stand two (at=...) by its "
                "routing object's name"
            )
        if statement.along not in ("x", "y"):
            return f'{statement}: along="x" or along="y", the axis of the two cuts'
        twice = sorted({v for v in statement.at if statement.at.count(v) > 1})
        if twice:
            return f"{statement}: names {' and '.join(twice)} twice"
        return ""
    if isinstance(statement, CutChoices):
        if statement.mode not in CUT_MODES:
            return (
                f'{statement}: "auto", one cut or two along either axis, or '
                '"heuristic", one cut or two along the wires\' axis'
            )
        return ""
    if isinstance(statement, Ordered):
        if statement.relation not in RELATIONS:
            return f"{statement}: relate the two by {', '.join(map(repr, RELATIONS))}"
        if any(
            not isinstance(n, str) or not n.strip()
            for n in (statement.first, statement.second)
        ):
            return f"{statement}: name two objects of the routing"
        if statement.first == statement.second:
            return f"{statement}: names {statement.first} twice"
        return ""
    if isinstance(statement, AllowUnrelatedConductors):
        if not isinstance(statement.why, str) or not statement.why.strip():
            return (
                f"{statement}: say why the layout allows other nets' conductors "
                "over the group's gates (why=...), which the sign-off table names"
            )
        if any(not isinstance(m, str) or not m.strip() for m in statement.members):
            return f"{statement}: name valid devices"
        if len(statement.members) < 2:
            return f"{statement}: name the matched group by all its members"
        twice = sorted({m for m in statement.members if statement.members.count(m) > 1})
        if twice:
            return f"{statement}: names {' and '.join(twice)} twice"
        return ""
    if isinstance(statement, NoMatchedEnclosures):
        if not isinstance(statement.why, str) or not statement.why.strip():
            return (
                f"{statement}: say why the devices keep their cuts' least "
                "enclosures (why=...), which the sign-off table names"
            )
        if any(not isinstance(d, str) or not d.strip() for d in statement.devices):
            return f"{statement}: name valid devices"
        return ""
    if isinstance(statement, RELAXATIONS):
        if not isinstance(statement.why, str) or not statement.why.strip():
            return f"{statement}: say why the block keeps this minimum rule"
        if any(not isinstance(n, str) or not n.strip() for n in statement.nets):
            return f"{statement}: name valid nets"
        if any(
            not isinstance(layer, str) or not layer.strip()
            for layer in statement.layers
        ):
            return f"{statement}: name valid metal layers"
        return ""
    if isinstance(statement, Alike):
        if len(statement.gaps) < 2:
            return f"{statement}: name two gaps or more, each by its two rows"
        for gap in statement.gaps:
            if (
                not isinstance(gap, tuple)
                or len(gap) != 2
                or any(not isinstance(n, str) or not n.strip() for n in gap)
            ):
                return (
                    f"{statement}: {gap!r}: name a gap by the row above it and "
                    "the row below it"
                )
        twice = sorted({g for g in statement.gaps if statement.gaps.count(g) > 1})
        if twice:
            named = " and ".join(f"{upper} to {lower}" for upper, lower in twice)
            return f"{statement}: names {named} twice"
        if not isinstance(statement.why, str) or not statement.why.strip():
            return f"{statement}: say why the gaps are held equal (why=...)"
        return ""
    if isinstance(statement, Shielded):
        for what, net in (
            ("the net to shield", statement.net),
            ("the net that shields it", statement.by),
        ):
            if not isinstance(net, str) or not net or net.isspace():
                return f"{statement}: name {what}"
        if statement.net == statement.by:
            return f"{statement}: a net can't shield itself; choose a supply or ground"
        return ""
    if not statement.rows:
        return "clear(): name the rows to keep clear"
    for name in statement.rows:
        if not isinstance(name, str) or not name or name.isspace():
            return f"{statement}: {name!r} names no row"
    repeated = sorted({n for n in statement.rows if statement.rows.count(n) > 1})
    if repeated:
        return f"{statement}: names {' and '.join(repeated)} twice"
    return ""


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
    wrong = layers_problem(tech, statement)
    if wrong:
        return wrong
    unknown = sorted(set(statement.nets) - set(nets))
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is not a net' if len(unknown) == 1 else 'are not nets'} of {name}"
        )
    for other in stated:
        if not isinstance(other, Widened) or (
            other.nm == statement.nm and other.layers == statement.layers
        ):
            continue
        both = sorted(set(other.nets) & set(statement.nets))
        if not both:
            continue
        are = "is" if len(both) == 1 else "are"
        if other.nm != statement.nm:
            return (
                f"{statement}: {' and '.join(both)} {are} already "
                f"{other.nm / 1000:g} um wide ({other}): a net's wires are one width"
            )
        return (
            f"{statement}: {' and '.join(both)} {are} already sized on "
            f"{', '.join(other.layers) or 'every metal from m2 up'} ({other}): "
            "one statement sizes a net's wires"
        )
    return ""


def spaced_from_shield(statement: Stated, stated: Sequence[Stated]) -> str:
    """Why `statement`, a shield or a spacing, isn't stated with `stated`,
    which includes it: a spacing of a net from its own shield, which stands
    within room for another wire of it (`unshielded_columns`). A spacing
    contradicts that once it asks for the room, from 3 times the least
    spacing on a layer whose wires are as wide as its spacing, and short of
    it only narrows it, so stating both is contradictory or close to
    redundant; "" if it can be stated."""
    for held in stated:
        if not isinstance(held, Shielded):
            continue
        for apart in stated:
            if (
                isinstance(apart, Spaced)
                and statement in (held, apart)
                and (
                    (held.net in apart.a and held.by in apart.b)
                    or (held.net in apart.b and held.by in apart.a)
                )
            ):
                return (
                    f"{apart}: {held.by} shields {held.net} ({held}) within room "
                    "for another wire of it, which a spacing of the two "
                    "contradicts once it asks for that room (from 3 times the "
                    "least spacing, where a layer's wires are as wide as its "
                    "spacing) and short of it narrows: state one or the other"
                )
    return ""


def single_nets(stated: Sequence[Stated]) -> frozenset[str]:
    """The nets whose connections keep single cuts, as `stated` states them
    whole (`single_cuts` without `at`)."""
    return frozenset(
        net
        for statement in stated
        if isinstance(statement, SingleCuts) and not statement.at
        for net in statement.nets
    )


def single_vias(stated: Sequence[Stated]) -> dict[str, SingleCuts]:
    """The routing's vias that `stated` names to keep one cut (`single_cuts`'s
    `at`), by name, each with the statement that names it."""
    return {
        via: statement
        for statement in stated
        if isinstance(statement, SingleCuts)
        for via in statement.at
    }


def stated_two_cut_vias(stated: Sequence[Stated]) -> dict[str, tuple[str, TwoCuts]]:
    """The routing's vias that `stated` names to stand two cuts
    (`two_cuts`), by name, each with its axis and the statement that names
    it."""
    return {
        via: (statement.along, statement)
        for statement in stated
        if isinstance(statement, TwoCuts)
        for via in statement.at
    }


def cut_mode(stated: Sequence[Stated]) -> str:
    """The mode in which the lowering chooses the vias' cuts, as `stated`
    states it (`cut_choices`), "auto" where it doesn't."""
    return next((s.mode for s in stated if isinstance(s, CutChoices)), "auto")


def mosfets(module: circuit_pb2.Module) -> dict[str, circuit_pb2.Mosfet]:
    """The MOSFETs of a schematic's `module`, by name."""
    return {
        device.name: device.mosfet
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "mosfet"
    }


def block_same_metal_problem(
    module: circuit_pb2.Module, name: str, frozen: bool, statement: SameMetal
) -> str:
    """Why `statement` isn't stated of block `name`, whose schematic's module
    is `module`, finished where `frozen`: a member that isn't its MOSFET, or
    members that aren't one of its matched groups that asks for the same
    metal (`EqualMetalCoverage`, which the moderate and precise presets
    include), the intent that it serves; "" if it can be stated."""
    if frozen:
        return f"{statement}: {name} is finished"
    devices = mosfets(module)
    unknown = [m for m in statement.members if m not in devices]
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is not a MOSFET' if len(unknown) == 1 else 'are not MOSFETs'} "
            f"of {name}"
        )
    members = set(statement.members)
    groups = [
        intent.match
        for intent in module.netlist.intents
        if intent.WhichOneof("kind") == "match" and set(intent.match.members) == members
    ]
    if not groups:
        return (
            f"{statement}: {' and '.join(statement.members)} aren't a matched "
            f"group of {name}'s, whose intent it serves"
        )
    if not any(
        circuit_pb2.MatchGroup.EQUAL_METAL_COVERAGE in g.geometry for g in groups
    ):
        return (
            f"{statement}: the group {'/'.join(statement.members)} doesn't ask "
            "for the same metal (EqualMetalCoverage, which the moderate and "
            "precise presets include), the intent that it serves"
        )
    return ""


def routed_spacing_problem(
    name: str, frozen: bool, stated: Sequence[Stated], statement: Spaced
) -> str:
    """Why the routing lowering can't keep `statement` in block `name`'s
    layout, finished where `frozen`, with `stated` (a spacing of a net from
    its own shield, `spaced_from_shield`); "" if it can."""
    if frozen:
        return f"{statement}: {name} is finished"
    return spaced_from_shield(statement, [*stated, statement])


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
    if frozen:
        return f"{statement}: {name} is finished"
    return block_width_problem(
        tech,
        statement,
        [*stated, statement],
        set(module.netlist.nets),
        name,
    )


def generated_problem(
    tech: Tech, module: circuit_pb2.Module, name: str, shape: Shape
) -> str:
    """Why `shape` can't be drawn as routing in block `name`'s layout, whose
    schematic's module is `module`, on `tech`: a layer that the PDK hasn't,
    or a net that the schematic hasn't; "" if it can."""
    if not tech.has(shape.layer):
        return f"{tech.name} has no layer {shape.layer!r}"
    if shape.net and shape.net not in module.netlist.nets:
        return f"{name} has no net {shape.net!r}"
    return ""


def gates(
    shapes: Sequence[Shape],
    statement: SameMetal,
    mosfets: Mapping[str, circuit_pb2.Mosfet],
) -> dict[str, list[Rect]]:
    """The gates of `statement`'s members, each its fingers' channels among
    a cell's own `shapes`, as the fingers' recognition reads them
    (`fingers.channels`), by member, in the statement's order."""
    found: dict[str, list[Rect]] = {m: [] for m in statement.members}
    for device, channel in fingers.channels(shapes, mosfets):
        if device in found:
            found[device].append(channel)
    return found


def shares(
    found: Mapping[str, Sequence[Rect]], covering: Collection[Shape], layer: str
) -> dict[str, float]:
    """Each member's share of its gate area, its channels `found`, under
    the shapes of `covering` on `layer`, of any net: the union of their
    parts over its channels, as the matching test's same metal measures
    it."""
    on = [s for s in covering if s.layer == layer]
    return {
        member: covered_area(channels, on) / sum(c.area for c in channels)
        for member, channels in found.items()
    }


def covered_area(channels: Iterable[Rect], shapes: Iterable[Shape]) -> int:
    """The area of `channels` under `shapes`, the union of their parts
    over each channel, which don't overlap."""
    on = [s.rect for s in shapes]
    return sum(
        union_area(c for r in on if (c := clipped(r, g)) is not None) for g in channels
    )


def unequal_shares(
    found: Mapping[str, Sequence[Rect]], covering: Collection[Shape]
) -> list[str]:
    """Each conductor of `COVERING` on which the shares of the members'
    gate area, their channels `found`, under `covering` are further apart
    than `EQUAL_METAL`, with each member's share, the most first."""
    problems: list[str] = []
    for layer in COVERING:
        share = shares(found, covering, layer)
        spread = max(share.values()) - min(share.values())
        if spread <= EQUAL_METAL + 1e-12:
            continue
        ranked = sorted(share.items(), key=lambda item: (-item[1], item[0]))
        listed = ", ".join(f"{v * 100:.3g} % of {m}'s" for m, v in ranked)
        problems.append(
            f"{layer} over {listed} gate area, {spread * 100:.3g} % apart, past "
            f"{EQUAL_METAL * 100:g} %"
        )
    return problems


def clipped(rect: Rect, to: Rect) -> Rect | None:
    """The part of `rect` within `to`, if they overlap; touching edges
    cover nothing."""
    x0, y0 = max(rect.x0, to.x0), max(rect.y0, to.y0)
    x1, y1 = min(rect.x1, to.x1), min(rect.y1, to.y1)
    if x0 >= x1 or y0 >= y1:
        return None
    return Rect(x0, y0, x1, y1)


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
    layer are alone, or joining two vias one above the other (`_columns`).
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
    its shield is of a net or on a layer whose name holds a space
    (`_with_a_space`)."""
    if not statements:
        return []
    metals = tech.metals
    upper = metals[2:]
    problems: list[str] = []
    landed: dict[str, set[int]] = {}
    columns = {layer: _columns(tech, shapes, layer) for layer in metals}
    for statement in statements:
        net, by = statement.net, statement.by
        strips = [(layer, c) for layer in upper for n, c in columns[layer] if n == net]
        if not strips:
            problems.append(
                f"{statement}: {net} has no column, a vertical strip of its "
                f"metal on {' or '.join(upper)}, to shield"
            )
            continue
        if by not in landed:
            landed[by] = _landed(tech, shapes, pins, by)
        for layer, strip in strips:
            k = metals.index(layer)
            near = [
                (metals[j], n, rect)
                for j in (k - 1, k + 1)
                if 0 <= j < len(metals)
                for n, column in columns[metals[j]]
                if n not in (net, by)
                for rect in column
            ]
            problems += _unshielded(
                tech, statement, layer, strip, near, shapes, landed[by]
            )
    return problems


def _unshielded(
    tech: Tech,
    statement: Shielded,
    layer: str,
    strip: Sequence[Rect],
    near: Sequence[tuple[str, str, Rect]],
    shapes: Sequence[Shape],
    landed: Collection[int],
) -> list[str]:
    """How `strip`, a column of `statement`'s net on `layer`, breaks it:
    `near` are the rectangles of other nets' columns on the neighbouring
    metals, each with its layer and net, and `landed` the ids of the shield
    net's shapes that join its tap rail or pin."""
    net, by = statement.net, statement.by
    x = _um((strip[0].x0 + strip[0].x1) // 2)
    column = f"{statement}: {net}'s {layer} column at x = {x} um"
    box = Rect.bounding(strip)
    problems: list[str] = []
    over: dict[tuple[str, str], tuple[int, int]] = {}
    for other, n, rect in near:
        if rect.overlaps(box):
            low, high = max(rect.y0, box.y0), min(rect.y1, box.y1)
            was = over.get((other, n), (low, high))
            over[(other, n)] = (min(low, was[0]), max(high, was[1]))
    for (other, n), (low, high) in sorted(over.items()):
        where = (
            "over" if tech.metals.index(other) > tech.metals.index(layer) else "under"
        )
        problems.append(
            f"{column} has {n or 'no net'}'s {other} column {where} it from y = "
            f"{_um(low)} to {_um(high)} um"
        )
    room = tech.width(layer) + 2 * tech.space(layer)
    for side in ("left", "right"):
        # Each stretch of heights where what is beside the column is wrong
        # alike, with the first shape of its layer there and the gap to it.
        wrong: list[tuple[int, int, tuple[str, ...], Shape | None, int]] = []
        for y0, y1, x0, x1, nearest in _nearest(shapes, layer, net, strip, side):
            gap = 0
            kind: tuple[str, ...] = ()
            if nearest is None:
                kind = ("none",)
            elif nearest.net != by:
                kind = ("net", nearest.net)
            elif id(nearest) not in landed:
                kind = ("unlanded",)
            else:
                inner, outer = (
                    (nearest.rect.x1, x0) if side == "left" else (x1, nearest.rect.x0)
                )
                gap = outer - inner
                # Reaching into the gap, but not over the column, which is
                # reported as over it.
                between = sorted(
                    (n, other, max(y0, r.y0), min(y1, r.y1))
                    for other, n, r in near
                    if r.y0 < y1
                    and y0 < r.y1
                    and (
                        inner < r.x1 <= outer
                        if side == "left"
                        else inner <= r.x0 < outer
                    )
                )
                if between:
                    n, other, y0, y1 = between[0]
                    kind = ("between", n, other)
                elif gap >= room:
                    kind = ("far",)
            if not kind:
                continue
            if wrong and wrong[-1][2] == kind and wrong[-1][1] >= y0:
                wrong[-1] = (wrong[-1][0], y1, kind, wrong[-1][3], wrong[-1][4])
            else:
                wrong.append((y0, y1, kind, nearest, gap))
        for low, high, kind, nearest, gap in wrong:
            span = f"from y = {_um(low)} to {_um(high)} um"
            if nearest is None:
                problems.append(
                    f"{column} has no {layer} on its {side} {span}, where {by}'s "
                    "should be"
                )
                continue
            at = f"at x = {_um(nearest.rect.cx)} um"
            if kind[0] == "net":
                problems.append(
                    f"{column} has {nearest.net or 'no net'}'s {layer} nearest on "
                    f"its {side}, {at}, {span}, not {by}'s"
                )
            elif kind[0] == "unlanded":
                problems.append(
                    f"{column} has {by}'s {layer} on its {side}, {at}, {span}, "
                    f"which joins neither {by}'s tap rail nor its pin through metal"
                )
            elif kind[0] == "far":
                problems.append(
                    f"{column} has {by}'s {layer} on its {side}, {at}, {span}, "
                    f"{_um(gap)} um from it, where another {layer} wire fits "
                    f"between (from {_um(room)} um)"
                )
            else:
                _, n, other = kind
                if " " in n or " " in other:
                    raise LayoutError(
                        _with_a_space(column, n, other, by, layer, side, span)
                    )
                problems.append(
                    f"{column} has {n or 'no net'}'s {other} column between it and "
                    f"{by}'s {layer} on its {side}, {span}"
                )
    return problems


def _with_a_space(
    column: str, n: str, other: str, by: str, layer: str, side: str, span: str
) -> str:
    """The refusal of another net's column between a shielded `column` and
    its shield where that net's name or its layer's holds a space, which a
    circuit's validation refuses of a net: where the check told its
    stretches apart by their words, which such a name can't keep apart, it
    raised a bare ValueError (proposals/lowering_in_rust.md, "Exactness")."""
    return (
        f"{column} has {n!r}'s {other!r} column between it and {by}'s {layer} "
        f"on its {side}, {span}: a name with a space, which the shields' check "
        "doesn't take"
    )


def _columns(
    tech: Tech, shapes: Sequence[Shape], layer: str
) -> list[tuple[str, list[Rect]]]:
    """The columns on `layer`, each with its net: a net's rectangles of one
    centre in x, joined where they overlap or touch in y, taller than they
    are wide, and either than a via's pads on `layer` that are long in y are
    alone (`_pad_height`) or holding the cuts of two vias one above the
    other, each as its rectangles from the bottom up. A wire between two
    vias is a column however short: as short as its layer's minimum area
    lets it be with the vias' pads, it can be shorter than one pad sized to
    that area alone."""
    tallest = _pad_height(tech, layer)
    by_x: dict[tuple[str, int], list[Rect]] = {}
    cuts: dict[str, list[Rect]] = {}
    for s in shapes:
        if s.layer == layer:
            by_x.setdefault((s.net, s.rect.x0 + s.rect.x1), []).append(s.rect)
        elif tech.is_cut(s.layer) and layer in tech.connects(s.layer):
            cuts.setdefault(s.net, []).append(s.rect)
    found: list[tuple[str, list[Rect]]] = []
    for (net, _), rects in sorted(by_x.items()):
        joined: list[list[Rect]] = []
        for rect in sorted(rects, key=lambda r: (r.y0, r.y1)):
            if joined and rect.y0 <= max(r.y1 for r in joined[-1]):
                joined[-1].append(rect)
            else:
                joined.append([rect])
        for strip in joined:
            box = Rect.bounding(strip)
            if box.height <= box.width:
                continue
            held = sorted(
                (c.y0, c.y1)
                for c in cuts.get(net, ())
                if any(r.contains(c) for r in strip)
            )
            # Two cuts one above the other: the lowest's top below the
            # highest's bottom.
            two = bool(held) and held[0][1] <= max(y0 for y0, _ in held)
            if box.height > tallest or two:
                found.append((net, strip))
    return found


def _pad_height(tech: Tech, layer: str) -> int:
    """The tallest that a via's pads on `layer` that are long in y (as on
    "m3") are alone, sized to the layer's minimum area: a strip of a net's
    metal no taller than that is pads, not a column. A pad that isn't
    taller than it is wide, such as SKY130's square "m4" pad under a via to
    "m5", isn't a column whatever its size."""
    tallest = tech.width(layer)
    k = tech.metals.index(layer)
    for low, high in ((k - 1, k), (k, k + 1), (k - 1, k + 1)):
        if 0 <= low and high < len(tech.metals):
            pads = primitives.via(tech, tech.metals[low], tech.metals[high], 0, 0, "")
            tallest = max(
                [
                    tallest,
                    *(
                        p.rect.height
                        for p in pads
                        if p.layer == layer and p.rect.height > p.rect.width
                    ),
                ]
            )
    return tallest


def _nearest(
    shapes: Sequence[Shape],
    layer: str,
    net: str,
    strip: Sequence[Rect],
    side: str,
) -> list[tuple[int, int, int, int, Shape | None]]:
    """Along `strip`, `net`'s column on `layer`, from the bottom up: each
    stretch of heights where the column's own extent in x and the nearest
    shape of `layer` on `side` of it, "left" or "right", that isn't `net`'s
    (or None) stay the same, with that extent and that shape. Ties go to
    the shape listed first."""
    low, high = min(r.y0 for r in strip), max(r.y1 for r in strip)
    others = [
        s
        for s in shapes
        if s.layer == layer and s.net != net and s.rect.y0 < high and low < s.rect.y1
    ]
    heights = sorted(
        {low, high}
        | {y for r in strip for y in (r.y0, r.y1) if low < y < high}
        | {y for s in others for y in (s.rect.y0, s.rect.y1) if low < y < high}
    )
    found: list[tuple[int, int, int, int, Shape | None]] = []
    for y0, y1 in zip(heights, heights[1:]):
        own = [r for r in strip if r.y0 <= y0 and y1 <= r.y1]
        if not own:
            continue
        x0, x1 = min(r.x0 for r in own), max(r.x1 for r in own)
        facing = [
            s
            for s in others
            if s.rect.y0 <= y0
            and y1 <= s.rect.y1
            and (s.rect.x1 <= x0 if side == "left" else x1 <= s.rect.x0)
        ]
        nearest = (
            (
                max(facing, key=lambda s: s.rect.x1)
                if side == "left"
                else min(facing, key=lambda s: s.rect.x0)
            )
            if facing
            else None
        )
        last = found[-1] if found else None
        if last is not None and last[4] is nearest and last[1:4] == (y0, x0, x1):
            found[-1] = (last[0], y1, x0, x1, nearest)
        else:
            found.append((y0, y1, x0, x1, nearest))
    return found


def _landed(
    tech: Tech, shapes: Sequence[Shape], pins: Sequence[Pin], net: str
) -> set[int]:
    """The ids of `net`'s shapes of metal and of the cuts between metals
    that join, through them, its tap rail, its "m1" over its "tap", or its
    pin."""
    layers = {s.layer for s in shapes if s.net == net}
    joining = set(tech.metals) | {
        layer
        for layer in layers
        if tech.is_cut(layer) and all(m in tech.metals for m in tech.connects(layer))
    }
    wiring = [s for s in shapes if s.net == net and s.layer in joining]
    taps = [s.rect for s in shapes if s.layer == "tap" and s.net == net]
    parent = list(range(len(wiring)))

    def find(k: int) -> int:
        while parent[k] != k:
            parent[k] = parent[parent[k]]
            k = parent[k]
        return k

    for i, first in enumerate(wiring):
        for j in range(i + 1, len(wiring)):
            if _conducts(tech, first, wiring[j]):
                parent[find(i)] = find(j)
    held = {
        find(k)
        for k, s in enumerate(wiring)
        if (s.layer == "m1" and any(s.rect.overlaps(t) for t in taps))
        or any(
            p.net == net and p.layer == s.layer and p.rect.overlaps(s.rect)
            for p in pins
        )
    }
    return {id(s) for k, s in enumerate(wiring) if find(k) in held}


def _conducts(tech: Tech, first: Shape, second: Shape) -> bool:
    """Actual conductor contact; cross-layer overlap needs a connecting cut."""
    if tech.is_cut(first.layer):
        return second.layer in tech.connects(first.layer) and first.rect.overlaps(
            second.rect
        )
    if tech.is_cut(second.layer):
        return first.layer in tech.connects(second.layer) and first.rect.overlaps(
            second.rect
        )
    return first.layer == second.layer and first.rect.touches(second.rect)


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
