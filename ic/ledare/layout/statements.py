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
  reads (`gates`, `shares`, `covered_area`, `unequal_shares`).

The routing lowering reads them here, apart from layout.py, techniques.py
and the rows' placement (proposals/lowering.md, step 9). techniques.py,
whose checks of the drawn cell compare it with them, re-exports those that
its callers import from it, and layout.py's `Layout` and `Snapshot` call
the checks.
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers
from ic.ledare.layout.cell import Shape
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
    within room for another wire of it (`techniques.unshielded_columns`). A
    spacing contradicts that once it asks for the room, from 3 times the
    least spacing on a layer whose wires are as wide as its spacing, and
    short of it only narrows it, so stating both is contradictory or close
    to redundant; "" if it can be stated."""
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
