"""Checks of the techniques that a cell's rows state, made from the drawn
cell: the dummy fingers at the native rows' ends, as their declarations
state them (`undummied`), and the techniques that authored routing on
native rows (`Layout.place_rows`), such as a routing picture's, states
with `Layout.state` (`Shielded`, `Cleared`, `Spaced`, `Widened`,
`SameMetal`), which `unshielded_columns`, `uncleared_rows`,
`unspaced_nets`, `narrow_wires` and `covered_gates` check; the marks
between neighbours in the rows' strings, where they share diffusion,
stepped between two widths, or don't (`unmarked_sharing`); and that the
dummy switches that its schematic states stand beside their switches
(`stray_dummy_switches`).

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
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers, mos, primitives
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect, encloses, union_area
from ic.ledare.layout.rows.declarations import CellRow, Transistors
from ic.ledare.layout.rows.native import (
    Capacitors,
    Native,
    NativeRows,
    Resistors,
    own_nets,
)
from ic.ledare.layout.tech import Tech, TechError

# The rows' active layers, whose bands are the rows.
_ACTIVE = ("diff", "tap")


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
# (matching_measures.METAL, which a test holds this to).
EQUAL_METAL = 0.01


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


def cleared_rows(statement: Cleared, rows: Sequence[Native]) -> tuple[int, int] | str:
    """The first and last of `rows` (from the top down) that `statement`
    names, or why it can't name them: each is one of `rows`, a row of
    transistors or taps, they stand next to each other, as a group's rows
    do, and one is a row of transistors, whose diffusion the span is of."""
    names = [r.name for r in rows]
    unknown = [n for n in statement.rows if n not in names]
    if unknown:
        return (
            f"{statement}: no row named {' or '.join(unknown)}; the rows are "
            + ", ".join(names)
        )
    for kind, one, several in (
        (Resistors, "a row of resistors", "rows of resistors"),
        (Capacitors, "a row of a capacitor", "rows of a capacitor each"),
    ):
        passive = [n for n in statement.rows if isinstance(rows[names.index(n)], kind)]
        if passive:
            return (
                f"{statement}: {' and '.join(passive)} "
                f"{'is ' + one if len(passive) == 1 else 'are ' + several}; it "
                "keeps rows of transistors and taps clear"
            )
    held = sorted(names.index(n) for n in statement.rows)
    first, last = held[0], held[-1]
    between = [
        names[k] for k in range(first, last + 1) if names[k] not in statement.rows
    ]
    if between:
        return (
            f"{statement}: its rows aren't next to each other, as "
            f"{' and '.join(between)} {'is' if len(between) == 1 else 'are'} "
            "between them; name every row from the first to the last"
        )
    if not any(isinstance(rows[k], Transistors) for k in range(first, last + 1)):
        return (
            f"{statement}: its rows hold no transistors, whose diffusion it keeps clear"
        )
    return first, last


def bands(shapes: Collection[Shape], rows: Rect) -> list[tuple[int, int]]:
    """The y extents of the rows within `rows`, from the top down: the
    `shapes` of diffusion and taps inside it, joined where their extents
    in y overlap or touch."""
    spans = sorted(
        (s.rect.y0, s.rect.y1)
        for s in shapes
        if s.layer in _ACTIVE and _inside(s.rect, rows)
    )
    joined: list[tuple[int, int]] = []
    for y0, y1 in spans:
        if joined and y0 <= joined[-1][1]:
            joined[-1] = (joined[-1][0], max(joined[-1][1], y1))
        else:
            joined.append((y0, y1))
    return joined[::-1]


def undummied(
    shapes: Collection[Shape],
    rows: Rect,
    cells: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    indices: Sequence[int] | None = None,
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
    stated = [(k, row) for k, row in enumerate(cells) if isinstance(row, Transistors)]
    if not stated:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but {len(cells)} rows are "
            "placed, so the rows' dummies can't be found"
        ]
    problems: list[str] = []
    polys = [s for s in shapes if s.layer == "poly" and s.net]
    for k, row in stated:
        y0, y1 = found[k]
        band = Rect(rows.x0, y0, rows.x1, y1)
        channels = sorted(
            (
                s.rect
                for s in shapes
                if s.layer == "diff" and not s.net and _inside(s.rect, band)
            ),
            key=lambda r: r.x0,
        )
        regions = [
            s for s in shapes if s.layer == "diff" and s.net and _inside(s.rect, band)
        ]
        bulk = devices[row.left[0]].b if row.left[0] in devices else ""
        right = row.left[-1] if row.right is None else row.right[-1]
        for side, order, name in (
            ("left", channels, row.left[0]),
            ("right", channels[::-1], right),
        ):
            wrong = _end(order, row.dummies, bulk, regions, polys)
            if not wrong and name in devices:
                wrong = _end_finger(
                    order[row.dummies], row.dummies, name, devices[name], regions, polys
                )
            if wrong:
                index = k if indices is None else indices[k]
                where = f"rows[{index}]"
                if frame is not None:
                    where = f"frames[{frame}].{where}"
                problems.append(f"{where}, {row!r}: at its {side} end, {wrong}")
    return problems


def unbutted(
    shapes: Collection[Shape],
    rows: Rect,
    cells: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    indices: Sequence[int] | None = None,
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
    stated = [(k, row) for k, row in enumerate(cells) if isinstance(row, Transistors)]
    if not stated:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but {len(cells)} rows are "
            "placed, so the rows' butted taps can't be found"
        ]
    problems: list[str] = []
    for k, row in stated:
        y0, y1 = found[k]
        band = Rect(rows.x0, y0, rows.x1, y1)
        regions = sorted(
            (
                s
                for s in shapes
                if s.layer == "diff" and s.net and _inside(s.rect, band)
            ),
            key=lambda s: s.rect.x0,
        )
        taps = [s for s in shapes if s.layer == "tap" and _inside(s.rect, band)]
        bulk = devices[row.left[0]].b if row.left[0] in devices else ""
        index = k if indices is None else indices[k]
        where = f"rows[{index}]"
        if frame is not None:
            where = f"frames[{frame}].{where}"

        def butting(region: Shape, side: str | None = None) -> list[Shape]:
            """The taps abutting `region` outside its left or right edge, or
            either where `side` is None."""
            r = region.rect
            return [
                t
                for t in taps
                if (
                    (side != "right" and t.rect.x1 == r.x0)
                    or (side != "left" and t.rect.x0 == r.x1)
                )
                and t.rect.y0 < r.y1
                and r.y0 < t.rect.y1
            ]

        for region in regions:
            for tap in butting(region):
                if tap.net != region.net or region.net != bulk:
                    problems.append(
                        f"{where}, {row!r}: a tap on {tap.net} butts its diffusion "
                        f"on {region.net} at x = {_um(region.rect.x0)} to "
                        f"{_um(region.rect.x1)} um, where a butted tap butts a "
                        f"source on its body's net, {bulk}"
                    )
        if not regions:
            continue
        ends = {"left": regions[0], "right": regions[-1]}
        for side, region in ends.items():
            if row.butted and region.net == bulk and not butting(region, side):
                problems.append(
                    f"{where}, {row!r}: at its {side} end, no tap butts its "
                    f"source on {region.net}, its bulk, outside it, which the "
                    "row states butted"
                )
        if not row.butted:
            inner = [t for r in regions for t in butting(r)]
            if inner:
                problems.append(
                    f"{where}, {row!r}: a tap on {inner[0].net} butts its "
                    "diffusion, which the row doesn't state butted"
                )
            continue
        # A butted row's taps stand outside its outer ends alone.
        for region in regions:
            for side in ("left", "right"):
                outer = region is ends[side]
                if not outer and butting(region, side):
                    problems.append(
                        f"{where}, {row!r}: a tap butts its diffusion on "
                        f"{region.net} at its {side} edge, x = "
                        f"{_um(region.rect.x0 if side == 'left' else region.rect.x1)} "
                        "um, where the rows butt none, only outside its outer ends"
                    )
    return problems


def unmarked_sharing(
    tech: Tech,
    shapes: Collection[Shape],
    rows: Rect,
    cells: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    indices: Sequence[int] | None = None,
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
    stated = [(k, row) for k, row in enumerate(cells) if isinstance(row, Transistors)]
    if not stated:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return []
    places: dict[str, int] = {}
    for _, row in stated:
        for name in row.left + (row.right or ()):
            places[name] = places.get(name, 0) + 1
    end = mos.dimensions(tech, tech.width("poly")).end
    space = tech.space("poly", "diff")
    problems: list[str] = []
    for k, row in stated:
        y0, y1 = found[k]
        band = Rect(rows.x0, y0, rows.x1, y1)
        channels = sorted(
            (
                s.rect
                for s in shapes
                if s.layer == "diff" and not s.net and _inside(s.rect, band)
            ),
            key=lambda r: r.x0,
        )
        regions = [
            s.rect
            for s in shapes
            if s.layer == "diff" and s.net and _inside(s.rect, band)
        ]
        names = list(row.left + (row.right or ()))
        if any(n not in devices for n in names):
            continue
        counts = [
            devices[n].fingers * devices[n].multiplier // places[n] for n in names
        ]
        index = k if indices is None else indices[k]
        where = f"rows[{index}]"
        if frame is not None:
            where = f"frames[{frame}].{where}"
        if row.dummies:
            channels = channels[row.dummies : len(channels) - row.dummies]
        if len(channels) != sum(counts):
            problems.append(
                f"{where}, {row!r}: its band has {len(channels)} fingers within "
                f"its dummies, where its devices' places have {sum(counts)}, so "
                "the diffusion between them can't be checked against its marks"
            )
            continue
        marks = list(row.marks) or [""] * (len(row.left) - 1)
        # Each boundary between neighbouring places of a half: the places'
        # index and its mark, a mirrored row's right half's the left's at
        # the mirrored places.
        boundaries = list(enumerate(marks))
        if row.right is not None:
            first = len(row.left)
            boundaries += [(first + j, mark) for j, mark in enumerate(marks[::-1])]
        starts = [sum(counts[:p]) for p in range(len(names) + 1)]
        for p, mark in boundaries:
            a, b = channels[starts[p + 1] - 1], channels[starts[p + 1]]
            wrong = _sharing(a, b, mark, regions, end, space)
            if wrong:
                problems.append(
                    f"{where}, {row!r}: between {names[p]} and {names[p + 1]}, {wrong}"
                )
    return problems


def _sharing(
    a: Rect, b: Rect, mark: str, regions: Collection[Rect], end: int, space: int
) -> str:
    """What is wrong with the diffusion between neighbouring channels `a`
    and `b`, left to right, as the mark between them (`mos.MARKS`) states
    it; "" if nothing is: see `unmarked_sharing`."""
    y0, y1 = max(a.y0, b.y0), min(a.y1, b.y1)
    shared = y0 < y1 and _covered(Rect(a.x1, y0, b.x0, y1), regions)
    stepped = (a.y0, a.y1) != (b.y0, b.y1)
    if mark == mos.BREAK:
        return 'marked "/" not to, they share their diffusion' if shared else ""
    if not shared:
        return 'marked "~" to share their diffusion, they don\'t' if mark else ""
    if not stepped:
        return ""
    if mark != mos.SHARE:
        return (
            'where no "~" marks it, their diffusion steps between their widths, '
            f"{_um(a.height)} and {_um(b.height)} um"
        )
    wide, narrow = (a, b) if a.height > b.height else (b, a)
    # The wider channel's height beyond the narrower one's: the step's.
    beyond = (
        Rect(a.x1, wide.y0, b.x0, narrow.y0)
        if wide.y0 < narrow.y0
        else Rect(a.x1, narrow.y1, b.x0, wide.y1)
    )
    reach = _reach(beyond, regions, from_left=wide is a)
    if reach < end:
        return (
            f"the wider finger's diffusion reaches {_um(reach)} um past its gate "
            f"where the narrower's doesn't, less than a diffusion end's "
            f"{_um(end)} um"
        )
    if beyond.width - reach < space:
        return (
            f"the step stands {_um(beyond.width - reach)} um from the narrower "
            f"finger's gate, less than poly's space to diffusion, {_um(space)} um"
        )
    return ""


def _reach(strip: Rect, regions: Collection[Rect], *, from_left: bool) -> int:
    """How far from its left end (or its right, if not `from_left`)
    `regions` cover `strip` across its whole height without a gap."""
    edges = sorted(
        {strip.x0, strip.x1}
        | {
            min(strip.x1, max(strip.x0, x))
            for r in regions
            if r.overlaps(strip)
            for x in (r.x0, r.x1)
        }
    )
    if not from_left:
        edges = edges[::-1]
    reached = edges[0]
    for x in edges[1:]:
        piece = Rect(min(reached, x), strip.y0, max(reached, x), strip.y1)
        if not _covered(piece, regions):
            break
        reached = x
    return abs(reached - edges[0])


def uncleared_rows(
    shapes: Collection[Shape],
    rows: Rect,
    cells: Sequence[CellRow],
    statements: Sequence[Cleared],
    devices: Mapping[str, circuit_pb2.Mosfet],
    layers: Sequence[str],
    metal: Collection[Shape] | None = None,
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
    if not statements:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but {len(cells)} rows are "
            "placed, so the rows kept clear can't be found"
        ]
    problems: list[str] = []
    for statement in statements:
        held = cleared_rows(statement, cells)
        if isinstance(held, str):
            problems.append(held)
            continue
        first, last = held
        nets = own_nets(cells[first : last + 1], devices)
        problems += _crossed(
            shapes,
            rows,
            found,
            first,
            last,
            nets,
            layers,
            str(statement),
            "metal",
            shapes if metal is None else metal,
        )
    return problems


def _crossed(
    shapes: Collection[Shape],
    rows: Rect,
    found: Sequence[tuple[int, int]],
    first: int,
    last: int,
    nets: Collection[str],
    layers: Sequence[str],
    statement: str,
    what: str,
    metal: Collection[Shape],
) -> list[str]:
    """What breaks `statement`, which keeps the rows `first` to `last` of
    the bands `found` (within `rows`, with their diffusion in `shapes`)
    clear of the shapes of `metal` on `layers` of nets other than `nets`:
    the nets whose metal crosses their span, in y from the first's top to
    the last's bottom, and in x the extent of their diffusion; or that they
    have no diffusion. `what` is what the rows' own nets may have there."""
    # Its rows' bands, from the top: the first's top to the last's bottom.
    band = Rect(rows.x0, found[last][0], rows.x1, found[first][1])
    diffusion = [s.rect for s in shapes if s.layer == "diff" and _inside(s.rect, band)]
    if not diffusion:
        return [
            f"{statement}: its rows, from y = {_um(band.y0)} to "
            f"{_um(band.y1)} um, have no diffusion"
        ]
    extent = Rect.bounding(diffusion)
    span = Rect(extent.x0, band.y0, extent.x1, band.y1)
    crossing: dict[str, set[str]] = {}
    for s in metal:
        if s.layer in layers and s.net not in nets and s.rect.overlaps(span):
            crossing.setdefault(s.layer, set()).add(s.net or "no net")
    if not crossing:
        return []
    listed = " and ".join(
        f"{layer} of {' and '.join(sorted(crossing[layer]))}"
        for layer in layers
        if layer in crossing
    )
    return [
        f"{statement}: {listed} crosses its span, its rows' diffusion from "
        f"x = {_um(span.x0)} to {_um(span.x1)} um and its rows from y = "
        f"{_um(span.y0)} to {_um(span.y1)} um, where only its own nets' {what} may"
    ]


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
    carries its pin. A shielded net without a column is a problem too."""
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


def unspaced_nets(
    tech: Tech, shapes: Collection[Shape], statements: Sequence[Spaced]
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
    problems: list[str] = []
    upper = tech.metals[1:]
    for statement in statements:
        on = {
            layer: tuple(
                [s for s in shapes if s.layer == layer and s.net in nets]
                for nets in (statement.a, statement.b)
            )
            for layer in upper
        }
        bare = [
            nets
            for k, nets in enumerate((statement.a, statement.b))
            if not any(on[layer][k] for layer in upper)
        ]
        for nets in bare:
            problems.append(
                f"{statement}: {' and '.join(nets)} {'has' if len(nets) == 1 else 'have'} "
                f"no metal on {', '.join(upper)} to keep apart"
            )
        if bare:
            continue
        if not any(on[layer][0] and on[layer][1] for layer in upper):
            held = [", ".join(layer for layer in upper if on[layer][k]) for k in (0, 1)]
            problems.append(
                f"{statement}: {' and '.join(statement.a)} and "
                f"{' and '.join(statement.b)} have metal on no layer alike "
                f"({held[0]}, against {held[1]}), so it keeps nothing apart"
            )
            continue
        for layer in upper:
            first, second = on[layer]
            least = least_spacing(tech, layer, statement.times)
            near = [
                (_apart(f.rect, s.rect), f.rect, s.rect, f.net, s.net)
                for f in first
                for s in second
                if _apart(f.rect, s.rect) < least
            ]
            if not near:
                continue
            gap, f_rect, s_rect, f_net, s_net = min(near)
            more = len(near) - 1
            problems.append(
                f"{statement}: {f_net}'s {layer} at {_box(f_rect)} um and {s_net}'s at "
                f"{_box(s_rect)} um are {_um(gap)} um apart, less than {_um(least)} um, "
                f"{statement.times} times {layer}'s least spacing"
                + (
                    f" ({more} more {'pair' if more == 1 else 'pairs'} on {layer})"
                    if more
                    else ""
                )
            )
    return problems


def narrow_wires(
    tech: Tech, shapes: Collection[Shape], statements: Sequence[Widened]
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
    problems: list[str] = []
    for statement in statements:
        upper = sized_layers(tech, statement)
        for net in statement.nets:
            on = {
                layer: [
                    s.rect
                    for s in shapes
                    if s.layer == layer and s.net == net and not s.relaxed_strip
                ]
                for layer in upper
            }
            cuts = {
                layer: [
                    s
                    for s in shapes
                    if s.net == net
                    and tech.is_cut(s.layer)
                    and layer in tech.connects(s.layer)
                ]
                for layer in upper
            }
            if not any(on.values()):
                problems.append(
                    f"{statement}: {net} has no metal on {', '.join(upper)} to size"
                )
                continue
            # A layer that it names, on which the net has no metal, neither
            # a wire nor a via's pad, which a lowering that draws the net
            # there would size.
            bare = [layer for layer in statement.layers if not on[layer]]
            if bare:
                problems.append(
                    f"{statement}: {net} has no metal on {', '.join(bare)} to size"
                )
            # Pads alone on the layers that it names, which no sized wire of
            # the net meets: the statement sizes nothing of the net.
            if statement.layers and not any(
                max(r.width, r.height) > _pad_length(tech, layer)
                and not _array_pad(tech, layer, r, cuts[layer])
                for layer in statement.layers
                for r in on[layer]
            ):
                problems.append(
                    f"{statement}: {net} has no wire on "
                    f"{', '.join(statement.layers)} to size"
                )
            for layer, rects in on.items():
                wide = [r for r in rects if min(r.width, r.height) >= statement.nm]
                longest = _pad_length(tech, layer)
                narrow = sorted(
                    (
                        r
                        for r in rects
                        if min(r.width, r.height) < statement.nm
                        and max(r.width, r.height) > longest
                        and not _covered(r, wide)
                        and not _array_pad(tech, layer, r, cuts[layer])
                    ),
                    key=lambda r: (min(r.width, r.height), r.x0, r.y0),
                )
                if not narrow:
                    continue
                first, more = narrow[0], len(narrow) - 1
                problems.append(
                    f"{statement}: {net}'s {layer} at {_box(first)} um is "
                    f"{_um(min(first.width, first.height))} um wide, less than "
                    f"{_um(statement.nm)} um"
                    + (
                        f" ({more} more {'wire' if more == 1 else 'wires'} on {layer})"
                        if more
                        else ""
                    )
                )
    return problems


def stray_dummy_switches(
    shapes: Collection[Shape],
    statements: Sequence[circuit_pb2.DummySwitch],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the dummy switches that a cell's schematic states
    (`DummySwitch` in ic/ledare/schematic/intents.py) stand apart from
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
        return _covered(Rect(left.x1, y0, right.x0, y1), diffusion)
    if a.y1 <= b.y0 or b.y1 <= a.y0:
        low, high = (a, b) if a.y1 <= b.y0 else (b, a)
        x0, x1 = max(a.x0, b.x0), min(a.x1, b.x1)
        if x0 >= x1 or low.y1 == high.y0:
            return False
        return _covered(Rect(x0, low.y1, x1, high.y0), diffusion)
    return False


def gates(
    shapes: Iterable[Shape],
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


def covered_gates(
    shapes: Collection[Shape],
    metal: Collection[Shape],
    statements: Sequence[SameMetal],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the metal over matched devices' gates breaks `statements`: for
    coverage "none", the shapes of `metal` (the cell's, with its placed
    blocks', by the nets that the cell names) on each conductor of
    `COVERING` that cover any of each member's gates (`gates`, among the
    cell's own `shapes`), layer by layer, with their nets and the share of
    the member's gate area under them, as the matching test's same metal
    measures it on each layer; and a member with other than its fingers
    times its multiplier in the cell, which the gates would leave out."""
    problems: list[str] = []
    for statement in statements:
        found = gates(shapes, statement, mosfets)
        short = [
            f"{m} has {len(found[m])} of its {_count(mosfets[m])} fingers"
            for m in statement.members
            if len(found[m]) != _count(mosfets[m])
        ]
        if short:
            problems.append(f"{statement}: {'; '.join(short)} in the cell")
            continue
        covering = [s for s in metal if s.layer in COVERING]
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
        union_area(c for r in on if (c := _clipped(r, g)) is not None) for g in channels
    )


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


def _count(device: circuit_pb2.Mosfet) -> int:
    """How many fingers `device` has: its fingers times its multiplier."""
    return device.fingers * device.multiplier


def _clipped(rect: Rect, to: Rect) -> Rect | None:
    """The part of `rect` within `to`, if they overlap; touching edges
    cover nothing."""
    x0, y0 = max(rect.x0, to.x0), max(rect.y0, to.y0)
    x1, y1 = min(rect.x1, to.x1), min(rect.y1, to.y1)
    if x0 >= x1 or y0 >= y1:
        return None
    return Rect(x0, y0, x1, y1)


def _array_pad(tech: Tech, layer: str, rect: Rect, cuts: Collection[Shape]) -> bool:
    """Whether `rect`, on `layer`, is the pad of one array of cuts: no
    bigger than one group of the cuts that it holds, each at most its
    layer's spacing in an array from another of the group
    (`max(space_nm, array_space_nm)`), with their enclosure by `layer`,
    or than the pads that a via draws about them (`_least_pads`). A
    wire with a via at each end holds two groups, which no pad spans."""
    held = [c for c in cuts if rect.contains(c.rect)]
    if not held:
        return False
    groups: list[list[Shape]] = []
    for cut in held:
        rule = tech.cut(cut.layer)
        reach = max(rule.space_nm, rule.array_space_nm)
        near = [g for g in groups if any(_apart(cut.rect, c.rect) <= reach for c in g)]
        merged = [cut, *(c for g in near for c in g)]
        groups = [g for g in groups if all(g is not n for n in near)] + [merged]
    # A matched device's first via's pads enclose its cuts by the PDK's
    # figure (`Tech.matched_enclosure`), and are pads too.
    ends = max(
        max(tech.enclosure(layer, c.layer).ends, _figure(tech, layer, c.layer))
        for c in held
    )
    return any(
        Rect.bounding(
            [
                Rect.bounding(c.rect for c in group).grown(ends),
                *_least_pads(tech, layer, group),
            ]
        ).contains(rect)
        for group in groups
    )


def _least_pads(tech: Tech, layer: str, group: Sequence[Shape]) -> list[Rect]:
    """The pads on `layer` that a via draws about each cut layer's cuts of
    `group`, either way, grown to the layer's least width and area
    (`primitives.enclose`), as one cut's pad is beside another layer's
    cuts in a stack, whose pad on `layer` is the two pads together."""
    by: dict[str, list[Shape]] = {}
    for cut in group:
        by.setdefault(cut.layer, []).append(cut)
    return [
        primitives.enclose(tech, layer, cuts, horizontal)
        for cuts in by.values()
        for horizontal in (True, False)
    ]


def _figure(tech: Tech, layer: str, cut: str) -> int:
    """How far `layer` encloses `cut` around a matched device's first via,
    on the grid (`Tech.matched_enclosure`), or 0 where the PDK holds no
    matched device's cuts by figures."""
    try:
        return tech.snap_up(tech.matched_enclosure(layer, cut))
    except TechError:
        return 0


def _pad_length(tech: Tech, layer: str) -> int:
    """The longest that a via's pads on `layer` are alone, either way,
    sized to the layer's minimum area: metal no longer than that is a pad,
    not a wire."""
    longest = tech.width(layer)
    k = tech.metals.index(layer)
    for low, high in ((k - 1, k), (k, k + 1), (k - 1, k + 1)):
        if 0 <= low and high < len(tech.metals):
            pads = primitives.via(tech, tech.metals[low], tech.metals[high], 0, 0, "")
            longest = max(
                [
                    longest,
                    *(
                        max(p.rect.width, p.rect.height)
                        for p in pads
                        if p.layer == layer
                    ),
                ]
            )
    return longest


def _apart(r: Rect, s: Rect) -> int:
    """How far apart two rectangles are, along x or along y, whichever is
    more: negative if they overlap."""
    return max(s.x0 - r.x1, r.x0 - s.x1, s.y0 - r.y1, r.y0 - s.y1)


def _box(r: Rect) -> str:
    return f"({_um(r.x0)}, {_um(r.y0)})-({_um(r.x1)}, {_um(r.y1)})"


def _unshielded(
    tech: Tech,
    statement: Shielded,
    layer: str,
    strip: Sequence[Rect],
    near: Sequence[tuple[str, str, Rect]],
    shapes: Collection[Shape],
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
        wrong: list[tuple[int, int, str, Shape | None, int]] = []
        for y0, y1, x0, x1, nearest in _nearest(shapes, layer, net, strip, side):
            gap, kind = 0, ""
            if nearest is None:
                kind = "none"
            elif nearest.net != by:
                kind = f"net {nearest.net}"
            elif id(nearest) not in landed:
                kind = "unlanded"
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
                    kind = f"between {n} {other}"
                elif gap >= room:
                    kind = "far"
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
            if kind.startswith("net "):
                problems.append(
                    f"{column} has {nearest.net or 'no net'}'s {layer} nearest on "
                    f"its {side}, {at}, {span}, not {by}'s"
                )
            elif kind == "unlanded":
                problems.append(
                    f"{column} has {by}'s {layer} on its {side}, {at}, {span}, "
                    f"which joins neither {by}'s tap rail nor its pin through metal"
                )
            elif kind == "far":
                problems.append(
                    f"{column} has {by}'s {layer} on its {side}, {at}, {span}, "
                    f"{_um(gap)} um from it, where another {layer} wire fits "
                    f"between (from {_um(room)} um)"
                )
            else:
                _, n, other = kind.split(" ")
                problems.append(
                    f"{column} has {n or 'no net'}'s {other} column between it and "
                    f"{by}'s {layer} on its {side}, {span}"
                )
    return problems


def _columns(
    tech: Tech, shapes: Collection[Shape], layer: str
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
    shapes: Collection[Shape],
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
    tech: Tech, shapes: Collection[Shape], pins: Collection[Pin], net: str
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


def _covered(target: Rect, rectangles: Collection[Rect]) -> bool:
    """Whether a union covers `target`, including tiled or split rectangles."""
    held = [r for r in rectangles if r.overlaps(target)]
    edges = sorted(
        {target.x0, target.x1}
        | {max(target.x0, min(target.x1, x)) for r in held for x in (r.x0, r.x1)}
    )
    for x0, x1 in zip(edges, edges[1:]):
        cursor = target.y0
        for low, high in sorted(
            (r.y0, r.y1) for r in held if r.x0 <= x0 and x1 <= r.x1
        ):
            if low > cursor:
                break
            cursor = max(cursor, high)
        if cursor < target.y1:
            return False
    return True


def _gates(channel: Rect, polys: Collection[Shape]) -> list[str]:
    """The nets of the poly over `channel`."""
    return sorted({p.net for p in polys if p.rect.overlaps(channel)})


def _beside(channel: Rect, regions: Collection[Shape]) -> list[str]:
    """The nets of the diffusion beside `channel`."""
    return sorted({r.net for r in regions if r.rect.touches(channel)})


def _end(
    order: list[Rect],
    count: int,
    bulk: str,
    regions: Collection[Shape],
    polys: Collection[Shape],
) -> str:
    """What is wrong with the `count` dummies at one end of a row whose
    channels are `order`, from that end inwards; "" if nothing is."""
    if len(order) <= count:
        return (
            f"it has {len(order)} {'finger' if len(order) == 1 else 'fingers'}, "
            f"too few for {count} {'dummy' if count == 1 else 'dummies'} and an end "
            "finger"
        )
    for j in range(count):
        channel = order[j]
        gates = _gates(channel, polys)
        beside = _beside(channel, regions)
        where = f"the finger at x = {_um(channel.x0)} um"
        if gates != [bulk]:
            on = " and ".join(gates) or "nothing"
            return f"{where} has its gate on {on}, not the bulk, {bulk}"
        if len(beside) != 1:
            nets = " and ".join(beside) or "none"
            return f"{where} has diffusion of {nets} beside it, not of one net"
    if not count:
        return ""
    inner, end = order[count - 1], order[count]
    if not any(r.rect.touches(inner) and r.rect.touches(end) for r in regions):
        return (
            f"the dummy at x = {_um(inner.x0)} um shares no diffusion with the end "
            f"finger at x = {_um(end.x0)} um"
        )
    return ""


def _end_finger(
    channel: Rect,
    count: int,
    name: str,
    device: circuit_pb2.Mosfet,
    regions: Collection[Shape],
    polys: Collection[Shape],
) -> str:
    """What is wrong with `channel`, the finger next in from a row's
    `count` dummies at one end, which is the row's end finger, of `device`,
    named `name`; "" if nothing is."""
    gates = _gates(channel, polys)
    beside = _beside(channel, regions)
    terminals = sorted({device.d, device.s})
    if gates == [device.g] and beside == terminals:
        return ""
    dummies = f"{count} {'dummy' if count == 1 else 'dummies'}"
    where = f"the finger next in from its {dummies}" if count else "its outer finger"
    on = " and ".join(gates) or "nothing"
    nets = " and ".join(beside) or "none"
    return (
        f"{where}, at x = {_um(channel.x0)} um, has its gate on {on} and diffusion "
        f"of {nets} beside it, so it isn't the end finger, {name}'s, with its gate "
        f"on {device.g} and diffusion of {' and '.join(terminals)} beside it: the "
        f"row has other than {dummies} at that end"
    )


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
            if _covered(t, [s.rect for s in shapes if s.layer == implant])
            and not any(t.overlaps(s.rect) for s in shapes if s.layer == other)
            and (
                _covered(t, wells)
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


def _inside(rect: Rect, extent: Rect) -> bool:
    return (
        extent.x0 <= rect.x0
        and rect.x1 <= extent.x1
        and extent.y0 <= rect.y0
        and rect.y1 <= extent.y1
    )


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
