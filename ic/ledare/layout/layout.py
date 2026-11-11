"""Layout generators: functions from a block's parameters to its layout.

A layout generator is declared with `@layout(schematic=...)` and lays out the
block that schematic generator builds. It gets the block's parameters and a
`Layout`, which holds the schematic the layout must match, and draws with it
at the level that suits the block:

* `place_rows`: named, explicitly oriented row/tap declarations drawn as native
  devices and body geometry, and passive rows stacked among them, resistor
  rows (`resistors("R1 | R2", name="loads")`) drawn as matched resistors
  with their tap and capacitor rows (`capacitors("CC", name="cc",
  contacts="left")`) as a MIM capacitor, with minimum row gaps and
  terminal bindings for authored routing
  (see ic/ledare/docs/routing.md); `place_frames`, several such frames of
  rows side by side, aligned at their top or bottom rows or at named rows'
  rails, the gaps between them as between rows; and `state`, the
  techniques of that routing (a net's columns shielded, rows kept clear),
  which `finish` checks from the drawn cell.
* `instance`, `side_by_side` and `connect`: the layouts of the blocks the
  schematic instantiates, made from their own parameters, placed side by
  side, and wires joining their pins by net on "m4".
* `resistors` and `capacitor`: the schematic's PDK resistors and MIM
  capacitors (see ic/ledare/layout/passives.py), placed with the result's
  `move`, `orient` or `place`, or a capacitor a unit at a time with
  `capacitor_unit`; `column` for a port's pin over the height of the cell,
  and `route` and `wire` to join terminals to it.
* `add`, `via` and `pin`: shapes on the PDK's layers, by Ledare's layer
  names, for anything else; `substrate_tap` for blocks without
  transistors.
* `exclude_fill`: that the area of some of the schematic's resistors,
  capacitors or blocks is fill-sensitive, with why, over which `finish`
  keeps the foundry's fill out (see ic/ledare/layout/fill/fill_exclusion.py),
  as it does over every MIM capacitor's bottom plate.
* `abut` and `pins_at`: that the cell is drawn to abut its neighbours,
  keeping its shapes their margins (half their spacing, or more for those
  that need more space) from those edges but for the pins and rails that
  meet a neighbour's (see ic/ledare/layout/abutment.py), and where its pins
  stand along their edges, as its parameters state.

Sizes come from the schematic, and every shape has the net it belongs to,
so `finish` checks the connections (shorts, opens and floating
conductors, by net name; see ic/ledare/layout/connectivity.py) before DRC
and LVS run, and the pins (see ic/ledare/layout/pinning.py): that each
reaches the edge where the schematic says that a parent joins its port,
and stands along it where `pins_at` states; and that each row has the
dummies at its ends that it states, and the routing the techniques that
`state` states (see ic/ledare/layout/techniques.py). A finished layout is
a `Cell` named after the schematic's module, with the cells of the blocks
it instantiates placed in it, and the dummy transistors that its rows draw
at their ends, which the schematic doesn't have, reported in it
(`Cell.dummies`), for LVS and the checks that compare its devices with the
schematic's.

Block code may import this module and the public `ic.ledare.layout.routing`
package. This module re-exports what a block needs to declare its rows:
`row` and `tap`, rows of transistors and of taps (`Transistors`, `Taps`,
either a `CellRow`, turned as `Sd` says), `DeclarationError`, which `row`
raises for a row that isn't one; `ring`, a guard ring of taps around rows,
which joins two tap rows' ends (`NativeRing`, as placed); `resistors`, a row of resistors for
`place_rows` (`Resistors`), and `capacitors`, a row of a capacitor
(`Capacitors`), any of them a `Native` row; `frame`, rows that
`place_frames` places side by side with others (`Frame`), aligned as
`Align` says; the gaps between rows and frames (`Gap`, `at_least`,
`auto`, `AtLeast`); what they place (`NativeRows`, `NativeRow`,
`NativeContact`, `NativeFrame`); and the statements of techniques on
native rows that `Layout.state` takes, `shield`, `clear`, `spacing` and
`width` (`Shielded`, `Cleared`, `Spaced`, `Widened`, `Stated`). An error
of placement is a `LayoutError` that names the block.

See ic/ledare/docs/layout.md.
"""

from __future__ import annotations

import itertools
import operator
from collections import Counter
from collections.abc import Callable, Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Any, Generic, TypeVar, assert_never

from google.protobuf.message import Message

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.circuit import devices as circuit_devices
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.layout import (
    abutment,
    cell_pb2,
    connectivity,
    geometry,
    intervening_rows,
    latchup,
    mos,
    passives,
    pinning,
    primitives,
    relaxed_rules,
    techniques,
)
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import (
    AllowUnrelatedStatement,
    Cell,
    CellError,
    EndPadOutcome,
    G13Outcome,
    GuardRingStatement,
    Instance,
    NamedCut,
    NoMatchedEnclosuresStatement,
    OpenLayersStatement,
    Pin,
    RelaxationStatement,
    RowGroupRecord,
    Shape,
    SingleCutsStatement,
    TapRowRecord,
    TransistorRowRecord,
)
from ic.ledare.layout.connectivity import PlacedPin
from ic.ledare.layout.fill import fill_exclusion
from ic.ledare.layout.geometry import Rect, Transform
from ic.ledare.layout.rows import mirroring as rows_mirroring
from ic.ledare.layout.rows import native as native_rows
from ic.ledare.layout.rows.declarations import (
    CellRow,
    DeclarationError,
    Edge,
    RowsError,
    Sd,
    Taps,
    Transistors,
    located,
    ring,
    row,
    tap,
)
from ic.ledare.layout.rows.native import (
    Align,
    AtLeast,
    Capacitors,
    Frame,
    Gap,
    Native,
    NativeContact,
    NativeFrame,
    NativeRing,
    NativeRow,
    NativeRows,
    PassiveRow,
    Resistors,
    at_least,
    auto,
    capacitors,
    frame,
    resistors,
)
from ic.ledare.layout.spacing import Obstacle as _Obstacle
from ic.ledare.layout.spacing import clearance as _clearance
from ic.ledare.layout.spacing import obstacles_of as _obstacles
from ic.ledare.layout.spacing import plate_obstacles as _plate_obstacles
from ic.ledare.layout.spacing import plate_problems as _plate_problems
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.layout.techniques import (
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
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
)
from ic.ledare.parameters_pb2 import EdgePin
from ic.ledare.parameters_pb2 import (
    NoMatchedEnclosures as ParametersNoMatchedEnclosures,
)
from ic.ledare.parameters_pb2 import SingleCuts as ParametersSingleCuts
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Generator, SchematicError

__all__ = [
    "AtLeast",
    "Gap",
    "at_least",
    "auto",
    "Align",
    "Frame",
    "frame",
    "Native",
    "NativeContact",
    "NativeFrame",
    "NativeRing",
    "NativeRow",
    "NativeRows",
    "Resistors",
    "resistors",
    "Capacitors",
    "capacitors",
    "Cell",
    "CellRow",
    "DeclarationError",
    "Devices",
    "Instance",
    "Layout",
    "LayoutError",
    "LayoutGenerator",
    "Pin",
    "Rect",
    "Routed",
    "Sd",
    "Shielded",
    "Cleared",
    "LeastWidths",
    "NoEndPads",
    "NoNotchFill",
    "LeastEndCaps",
    "LeastEnclosures",
    "LeastSpaces",
    "NoMatchedEnclosures",
    "AllowUnrelatedConductors",
    "Ordered",
    "SameMetal",
    "Spaced",
    "Stated",
    "Widened",
    "clear",
    "least_widths",
    "no_end_pads",
    "no_notch_fill",
    "least_end_caps",
    "least_enclosures",
    "least_spaces",
    "no_matched_enclosures",
    "allow_unrelated_conductors",
    "order",
    "same_metal",
    "shield",
    "spacing",
    "width",
    "Shape",
    "Snapshot",
    "Taps",
    "Transform",
    "Transistors",
    "Trunk",
    "layout",
    "ring",
    "row",
    "tap",
]

P = TypeVar("P", bound=Message)


def _guard_rings(native: NativeRows) -> list[GuardRingStatement]:
    """`native`'s guard rings as a cell records them: each ring's devices,
    those of the rows of transistors that it surrounds, and its sides'
    taps, its tap rows' and its columns' between them."""
    by_name = {r.declaration.name: r for r in native.rows}
    out: list[GuardRingStatement] = []
    for placed in native.rings:
        top_row = by_name[placed.taps[0]]
        top, bottom = top_row.active, by_name[placed.taps[1]].active
        assert isinstance(top_row.declaration, Taps)
        devices: list[str] = []
        for name in placed.rows:
            declaration = by_name[name].declaration
            if isinstance(declaration, Transistors):
                devices += [*declaration.left, *(declaration.right or ())]
        left, right = placed.columns
        out.append(
            GuardRingStatement(
                placed.name,
                placed.net,
                placed.kind == "ntap",
                tuple(sorted(set(devices))),
                top,
                bottom,
                Rect(left.x0, bottom.y1, left.x1, top.y0),
                Rect(right.x0, bottom.y1, right.x1, top.y0),
                top_row.declaration.contact_rows,
                placed.around,
            )
        )
    return out


def _tap_rows(tech: Tech, native: NativeRows) -> list[TapRowRecord]:
    """`native`'s tap rows as a cell records them: each one's tap, the rows
    of contacts across it, as many as it states or as fit in its width
    (`native_rows.tap_width`), and its rail's height, as placed."""
    out: list[TapRowRecord] = []
    for placed in native.rows:
        declaration = placed.declaration
        if not isinstance(declaration, Taps) or placed.rail is None:
            continue
        rows = declaration.contact_rows
        width = native_rows.tap_width(tech, declaration)
        if width:
            rows = max(rows, mos.contact_rows_within(tech, width))
        out.append(TapRowRecord(placed.active, rows, placed.rail.shape.rect.height))
    return out


def _transistor_rows(native: NativeRows) -> list[TransistorRowRecord]:
    """`native`'s transistor rows as a cell records them: each one's
    diffusion as placed and its plan."""

    def groups(planned: Sequence[mos.Group]) -> tuple[RowGroupRecord, ...]:
        return tuple(
            RowGroupRecord(g.device, g.fingers, g.flipped, g.matched) for g in planned
        )

    return [
        TransistorRowRecord(
            placed.active,
            groups(placed.plan.groups),
            placed.plan.symmetric,
            groups(placed.plan.images),
            placed.plan.up,
            placed.plan.dummies,
            placed.plan.butted,
            placed.plan.marks,
        )
        for placed in native.rows
        if placed.plan is not None
    ]


class LayoutError(ValueError):
    """A layout generator did something its schematic or PDK doesn't allow,
    or its layout doesn't connect as the schematic says."""


def shield(net: str, *, by: str) -> Shielded:
    """A statement for `Layout.state`: `net`'s columns flanked by `by`'s, a
    supply's or ground's, which land on its tap rails or are its pin (see
    `techniques.unshielded_columns`). A LayoutError if it names no net, or
    `net` shields itself."""
    return _written(Shielded(net, by))


def clear(*rows: str) -> Cleared:
    """A statement for `Layout.state`: native `rows`, next to each other,
    over which no metal of a net but theirs crosses (see
    `techniques.uncleared_rows`). A LayoutError if it names no rows, or a
    row twice."""
    return _written(Cleared(tuple(rows)))


def spacing(a: str | Sequence[str], b: str | Sequence[str], *, times: int) -> Spaced:
    """A statement for `Layout.state`: the metal of nets `a` (a net, or
    nets) kept from that of nets `b`, on each metal from "m2" up, at least
    `times` that layer's least spacing apart, edge to edge (see
    `techniques.unspaced_nets`). A LayoutError if a side names no net, a net
    is on both sides, or `times` isn't a whole number of at least 2."""
    return _written(techniques.spaced(a, b, times))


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
    on, wrong = techniques.given_layers(layers)
    if wrong:
        raise LayoutError(f"{techniques.widened(nets, nm)}: {wrong}")
    return _written(techniques.widened(nets, nm, on))


def same_metal(*members: str, coverage: str) -> SameMetal:
    """A statement for `Layout.state`: the same metal over the gates of
    devices `members`, a matched group of the schematic's that asks for the
    same metal, held by `coverage`: "none", no metal of any net over any
    member's gate, on any conductor that the matching test reads (see
    `techniques.covered_gates`), which the routing lowering keeps its
    metal off; "equal", the same share of each member's gate area under
    each of them, which it places the columns and tracks that cross the
    gates for.
    A LayoutError if it names fewer than two devices, one twice, or a
    coverage that is neither."""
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
    objects, a picture's as ic/ledare/docs/pictures.md, "How elements are
    named", gives them: the lowering makes room for a second cut at every
    other via of the nets, the rows' heads on them hold two, and the check
    accepts the single cuts of the named vias alone. A LayoutError if it
    names no net, gives no reason, or names a via twice."""
    return _written(techniques.single_cut_nets(nets, why, at))


def two_cuts(at: str | Sequence[str], *, along: str) -> TwoCuts:
    """A statement for `Layout.state`, before the routing is lowered: vias
    of the routing `at` (a via, or vias), by the names of the routing
    objects, whose cuts stand two side by side along `along`, "x" or "y",
    at each of their cuts that a connection would have alone: the exact
    value of the open choice that the lowering's solve otherwise makes
    (proposals/lowering.md, "Open choices"), for a block whose solve is
    too large or that pins what it chose (`DrawnGraph.routed.cuts_chosen`
    reports it). Mirror images, and a crossing's coupled vias, are named
    together along one axis; `single_cuts` states one cut, with its
    reason. A LayoutError if it names no via, a via twice, or another
    axis."""
    return _written(techniques.two_cut_vias(at, along))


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
    return _written(techniques.no_matched_enclosure_devices(devices, why))


def order(
    first: str, second: str, relation: str, *, layers: str | Sequence[str] = ()
) -> Ordered:
    """A statement for `Layout.state`, before the routing is lowered: two
    objects of the routing, by name (a picture's as ic/ledare/docs/pictures.md,
    "How elements are named", gives them, or a native row's object), `first`
    "left of", "right of", "below" or "above" `second`, on `layers` (a layer,
    or layers; every layer by default): the exact value of an order that a
    picture leaves open between them, or of the side of a via's larger pad
    that comes near a shape, which the lowering's solve otherwise takes, and
    reports as it took it (`Routed.orders_chosen`), so that a layout can pin
    what it took; a lowering of a graph that has both objects states it
    among the graph's orders. A LayoutError for another relation, or one
    object named twice."""
    on = (layers,) if isinstance(layers, str) else tuple(layers)
    return _written(Ordered(first, second, relation, on))


def allow_unrelated_conductors(*members: str, why: str) -> AllowUnrelatedConductors:
    """A statement for `Layout.state`, before the routing is lowered: the
    matched group of devices `members`, all its members, that asks for no
    unrelated conductors (GF180MCU's MP.10), over whose gates the layout
    allows other nets' conductors, for `why`, a reason, which the sign-off
    table names on the matching line: the routing lowering doesn't keep
    other nets' routing off their gates, as it keeps it off the gates of
    every other such group, within MP.10's 1 % of each member's gate area
    (decisions/authored_routing.md, "The lowering keeps other nets' routing
    off the gates of a matched group that asks for no unrelated conductors
    ..."). Nothing else changes: the matching test measures the group, and
    the target's known violations record a shortfall. A LayoutError if it
    gives no reason, names fewer than two devices or one twice, or names
    devices that aren't one matched group of the schematic's that asks for
    no unrelated conductors."""
    return _written(techniques.allowed_unrelated(members, why))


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
    on, metals = techniques.relaxation_scope(nets, layers)
    return _written(LeastWidths(on, metals, why))


def no_end_pads(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> NoEndPads:
    """State why these nets or layers omit G13 route end pads."""
    on, metals = techniques.relaxation_scope(nets, layers)
    return _written(NoEndPads(on, metals, why))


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
    on, metals = techniques.relaxation_scope(nets, layers)
    return _written(NoNotchFill(on, metals, why))


def least_end_caps(nets: str | Sequence[str] = (), *, why: str) -> LeastEndCaps:
    """State why these gate nets' fingers keep their end caps at the least
    past the diffusion, which G13 otherwise lengthens where room allows
    (decisions/layout_library.md, "G13 lengthens a gate's end cap ...")."""
    on, _ = techniques.relaxation_scope(nets, ())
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
    on, metals = techniques.relaxation_scope(nets, layers)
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
    on, metals = techniques.relaxation_scope(nets, layers)
    return _written(LeastSpaces(on, metals, why))


_S = TypeVar(
    "_S",
    TwoCuts,
    CutChoices,
    NoMatchedEnclosures,
    AllowUnrelatedConductors,
    Ordered,
    Shielded,
    Cleared,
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


def _single_cuts_problem(
    statement: SingleCuts,
    stated: Sequence[Stated],
    nets: Collection[str],
    name: str,
) -> str:
    """Why `statement` isn't stated with `stated`, which includes it, in
    `name`, whose nets are `nets`: a net that isn't one of them; one that
    another statement names, where either states it whole, without `at`,
    as statements that name vias may share nets, each with its reason; or
    a via that another statement names too; "" if it can be stated."""
    unknown = sorted(set(statement.nets) - set(nets))
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is not a net' if len(unknown) == 1 else 'are not nets'} of {name}"
        )
    for other in stated:
        if (
            other is statement
            or not isinstance(other, SingleCuts)
            or other == statement
        ):
            continue
        both = sorted(set(other.nets) & set(statement.nets))
        if both and not (other.at or statement.at):
            return f"{statement}: {' and '.join(both)} already keep single cuts, by {other}"
        if both and not (other.at and statement.at):
            whole, named = (other, statement) if statement.at else (statement, other)
            return (
                f"{statement}: {' and '.join(both)} would keep single cuts at "
                f"every connection, by {whole}, and at the vias that {named} "
                "names: state a net whole or by its vias, not both"
            )
        twice = sorted(set(other.at) & set(statement.at))
        if twice:
            return f"{statement}: {other} names {' and '.join(twice)} too"
    return ""


def _relaxation_problem(
    statement: LeastWidths
    | NoEndPads
    | NoNotchFill
    | LeastEndCaps
    | LeastEnclosures
    | LeastSpaces,
    stated: Sequence[Stated],
) -> str:
    """Why `statement` isn't stated with `stated`, which includes it: a
    statement of its kind that covers some of the same lines too, by a
    net and a layer of both (an empty scope covers every one), each line
    being kept at the least by one statement, with its reason; "" if it
    can be stated."""
    for other in stated:
        if other is statement or type(other) is not type(statement):
            continue
        assert isinstance(other, techniques.RELAXATIONS)
        if other == statement:
            continue
        nets = (
            sorted(set(statement.nets) & set(other.nets))
            if statement.nets and other.nets
            else sorted(statement.nets or other.nets)
        )
        layers = (
            sorted(set(statement.layers) & set(other.layers))
            if statement.layers and other.layers
            else sorted(statement.layers or other.layers)
        )
        if (statement.nets and other.nets and not nets) or (
            statement.layers and other.layers and not layers
        ):
            continue
        whose = f"{' and '.join(nets)}'s" if nets else "every net's"
        where = " and ".join(layers) if layers else "every layer"
        return f"{statement}: {other} covers {whose} lines on {where} too"
    return ""


def _width_problem(
    tech: Tech,
    statement: Widened,
    stated: Sequence[Stated],
    nets: Collection[str],
    name: str,
) -> str:
    """Why `statement` isn't stated with `stated`, which includes it, in
    `name`, whose nets are `nets`, on `tech`: a layer that isn't a metal
    from "m2" up (`techniques.layers_problem`), a net that isn't one of
    them, or one that another width statement sizes otherwise, as wide on
    other layers included; "" if it can be stated."""
    wrong = techniques.layers_problem(tech, statement)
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


def _spaced_from_shield(statement: Stated, stated: Sequence[Stated]) -> str:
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


def _written(statement: _S) -> _S:
    wrong = techniques.stated_problem(statement)
    if wrong:
        raise LayoutError(wrong)
    return statement


# The most lowest heights that one search of connect's computes, choosing
# the heights of a run's wires together (`Layout._heights`), before it
# refuses the call that started it: every search of six wires or fewer
# ends within it, which computes 1,956 at most, and the longest search
# that a run here needs computes 28 (the buffer's trial of two cuts on
# mid at a sky130A second stage half as wide as its first, a refusal).
# At the resistor preamplifier's parent's 3.3 ms each, the largest cell
# that a parent joins here (3,134 shapes), it is about 7 s.
_SEARCH_BOUND = 2000


class _Bounded(Exception):
    """A search of connect's reached its bound (`_SEARCH_BOUND`)."""


def _single_nets(stated: Sequence[Stated]) -> frozenset[str]:
    """The nets whose connections keep single cuts, as `stated` states them
    whole (`single_cuts` without `at`)."""
    return frozenset(
        net
        for statement in stated
        if isinstance(statement, SingleCuts) and not statement.at
        for net in statement.nets
    )


def _single_vias(stated: Sequence[Stated]) -> dict[str, SingleCuts]:
    """The routing's vias that `stated` names to keep one cut (`single_cuts`'s
    `at`), by name, each with the statement that names it."""
    return {
        via: statement
        for statement in stated
        if isinstance(statement, SingleCuts)
        for via in statement.at
    }


def _two_cut_vias(stated: Sequence[Stated]) -> dict[str, tuple[str, TwoCuts]]:
    """The routing's vias that `stated` names to stand two cuts
    (`two_cuts`), by name, each with its axis and the statement that names
    it."""
    return {
        via: (statement.along, statement)
        for statement in stated
        if isinstance(statement, TwoCuts)
        for via in statement.at
    }


def _cut_mode(stated: Sequence[Stated]) -> str:
    """The mode in which the lowering chooses the vias' cuts, as `stated`
    states it (`cut_choices`), "auto" where it doesn't."""
    return next((s.mode for s in stated if isinstance(s, CutChoices)), "auto")


def _mosfets(schematic: Block) -> dict[str, circuit_pb2.Mosfet]:
    """The schematic's MOSFETs, by name."""
    return {
        device.name: device.mosfet
        for device in schematic.module.netlist.devices
        if device.WhichOneof("kind") == "mosfet"
    }


def _same_metal_problem(schematic: Block, frozen: bool, statement: SameMetal) -> str:
    """Why `statement` isn't stated of `schematic`: a member that isn't its
    MOSFET, or members that aren't one of its matched groups that asks for
    the same metal (`EqualMetalCoverage`, which the moderate and precise
    presets include), the intent that it serves; "" if it can be stated."""
    if frozen:
        return f"{statement}: {schematic.name} is finished"
    mosfets = _mosfets(schematic)
    unknown = [m for m in statement.members if m not in mosfets]
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is not a MOSFET' if len(unknown) == 1 else 'are not MOSFETs'} "
            f"of {schematic.name}"
        )
    members = set(statement.members)
    groups = [
        intent.match
        for intent in schematic.module.netlist.intents
        if intent.WhichOneof("kind") == "match" and set(intent.match.members) == members
    ]
    if not groups:
        return (
            f"{statement}: {' and '.join(statement.members)} aren't a matched "
            f"group of {schematic.name}'s, whose intent it serves"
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


def _routed_spacing_problem(
    schematic: Block, frozen: bool, stated: Sequence[Stated], statement: Spaced
) -> str:
    """Why the routing lowering can't keep `statement` in `schematic`'s
    layout, with `stated` (a spacing of a net from its own shield,
    `_spaced_from_shield`); "" if it can."""
    if frozen:
        return f"{statement}: {schematic.name} is finished"
    return _spaced_from_shield(statement, [*stated, statement])


def _routed_width_problem(
    tech: Tech,
    schematic: Block,
    frozen: bool,
    stated: Sequence[Stated],
    statement: Widened,
) -> str:
    """Why the routing lowering can't draw `statement` in `schematic`'s
    layout, with `stated` (a net of another width, stated already); "" if
    it can."""
    if frozen:
        return f"{statement}: {schematic.name} is finished"
    return _width_problem(
        tech,
        statement,
        [*stated, statement],
        set(schematic.module.netlist.nets),
        schematic.name,
    )


def _generated_problem(pdk: Pdk, tech: Tech, schematic: Block, shape: Shape) -> str:
    """Why `shape` can't be drawn as routing in `schematic`'s layout on
    `tech`: a layer that the PDK hasn't, or a net that the schematic hasn't;
    "" if it can."""
    if not tech.has(shape.layer):
        return f"{pdk.name} has no layer {shape.layer!r}"
    if shape.net and shape.net not in schematic.module.netlist.nets:
        return f"{schematic.name} has no net {shape.net!r}"
    return ""


def _single_images_problem(schematic: Block, stated: Sequence[Stated]) -> str:
    """Why the single cuts of `stated` can't hold: a net stated whole
    whose image under the schematic's symmetry (`symmetry.partial`)
    isn't, or is stated by its vias, as mirror images take their cuts
    alike; "" if none is. The lowering holds the vias that statements
    name so (`routing.lowering`)."""
    single = {
        net: statement
        for statement in stated
        if isinstance(statement, SingleCuts) and not statement.at
        for net in statement.nets
    }
    if not single:
        return ""
    modules = {m.name: m for m in schematic.package.modules}
    try:
        images = symmetry.partial(modules, schematic.module.name)
    except symmetry.SymmetryError:
        return ""
    by_vias = {
        net
        for statement in stated
        if isinstance(statement, SingleCuts) and statement.at
        for net in statement.nets
    }
    for net, statement in sorted(single.items()):
        image = images.get(net, net)
        if image != net and image in by_vias:
            return (
                f"{statement}: {net}'s image under the schematic's symmetry, "
                f"{image}, is stated by its vias: state both whole or both "
                "by their vias, as mirror images take their cuts alike"
            )
        if image != net and image not in single:
            return (
                f"{statement}: {net}'s image under the schematic's symmetry, "
                f"{image}, keeps two cuts: state it too, as mirror images "
                "take their cuts alike"
            )
    return ""


def _relaxation_images_problem(schematic: Block, stated: Sequence[Stated]) -> str:
    """An opt-out of a paired net also covers its mirror image."""
    scoped = [s for s in stated if isinstance(s, techniques.RELAXATIONS)]
    if not scoped:
        return ""
    modules = {m.name: m for m in schematic.package.modules}
    try:
        images = symmetry.partial(modules, schematic.module.name)
    except symmetry.SymmetryError:
        return ""
    for statement in scoped:
        for net in statement.nets:
            image = images.get(net, net)
            if image == net:
                continue
            if not any(
                isinstance(other, type(statement))
                and other.layers == statement.layers
                and (not other.nets or image in other.nets)
                for other in scoped
            ):
                return (
                    f"{statement}: {net}'s mirror image {image} needs the "
                    "same opt-out on the same layers"
                )
    return ""


def _allowed_unrelated_problem(
    schematic: Block, statement: AllowUnrelatedConductors
) -> str:
    """Why `statement` can't hold: its members aren't all the members of
    one matched group of the schematic's that asks for no unrelated
    conductors; "" if they are."""
    groups = [
        frozenset(intent.match.members)
        for intent in schematic.module.netlist.intents
        if intent.WhichOneof("kind") == "match"
        and circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS in intent.match.geometry
    ]
    if frozenset(statement.members) in groups:
        return ""
    asking = ", ".join("/".join(sorted(g)) for g in groups) or "none"
    return (
        f"{statement}: its devices aren't all the members of one matched group "
        f"of {schematic.name}'s that asks for no unrelated conductors (those "
        f"that do: {asking})"
    )


def _no_matched_enclosures_problem(
    schematic: Block,
    tech: Tech,
    statement: NoMatchedEnclosures,
    stated: Sequence[Stated],
) -> str:
    """Why `statement`, of `stated`, which includes it, can't hold: the
    PDK holds no figure for a matched device's cuts, or the schematic
    has no matched transistor or resistor, so that it declines nothing;
    a device that is no matched transistor or resistor of the
    schematic; one that another statement names, or a statement of every
    matched device beside another; or a matched group that it names in
    part, as a group's members' cuts are drawn alike; "" if it can be
    stated."""
    name = schematic.name
    if not tech.holds_matched_cuts():
        return (
            f"{statement}: {tech.name} holds no figure for a matched "
            "device's cuts, so there is nothing to decline"
        )
    devices = {
        d.name
        for d in schematic.module.netlist.devices
        if _transistor_or_resistor(circuit_devices.which(d))
    }
    members = circuit_intents.matched_members(schematic.module) & devices
    if not members:
        return (
            f"{statement}: {name} has no matched transistor or resistor, so "
            "there is nothing to decline"
        )
    unknown = sorted(set(statement.devices) - members)
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is' if len(unknown) == 1 else 'are'} no matched transistor "
            f"or resistor of {name}"
        )
    others = [
        s for s in stated if isinstance(s, NoMatchedEnclosures) and s is not statement
    ]
    if others and (not statement.devices or any(not s.devices for s in others)):
        return (
            f"{statement}: another statement of matched devices' least enclosures stands "
            "beside one of every matched device"
        )
    twice = sorted(set(statement.devices) & {d for s in others for d in s.devices})
    if twice:
        return f"{statement}: another statement names {' and '.join(twice)} too"
    named = set(statement.devices) if statement.devices else members
    for intent in schematic.module.netlist.intents:
        if intent.WhichOneof("kind") != "match":
            continue
        group = set(intent.match.members) & members
        if group & named and not group <= named:
            return (
                f"{statement}: names {', '.join(sorted(group & named))} of the "
                f"matched group {', '.join(sorted(group))} but not "
                f"{', '.join(sorted(group - named))}, whose cuts are drawn "
                "alike: name the group whole"
            )
    return ""


def _declined_cuts(schematic: Block, stated: Sequence[Stated]) -> frozenset[str]:
    """The matched devices whose cuts `stated` keeps at their layers' own
    least enclosures (`no_matched_enclosures`): each that a statement
    names, or every matched device where one names none."""
    statements = [s for s in stated if isinstance(s, NoMatchedEnclosures)]
    if any(not s.devices for s in statements):
        return circuit_intents.matched_members(schematic.module)
    return frozenset(d for s in statements for d in s.devices)


def _matched(schematic: Block, stated: Sequence[Stated]) -> frozenset[str]:
    """`schematic`'s devices, by name, whose cuts the rows and the resistors
    enclose as the PDK asks for a matched device's, with `stated`
    (`Layout._matched`)."""
    return circuit_intents.enclosed_as_matched(schematic.module) - _declined_cuts(
        schematic, stated
    )


def _state_problem(
    schematic: Block,
    tech: Tech,
    frozen: bool,
    native: NativeRows | None,
    bare: bool,
    before: Sequence[Stated],
    lowerings: int,
    statements: Sequence[Stated],
) -> str:
    """Why `statements` can't be stated of a layout of `schematic` on
    `tech` (`Layout.state`, `Snapshot.state`), in the words that `state`
    raises: whether the cell is finished, its native rows, whether nothing
    is drawn in it (`bare`), what it states already (`before`) and how
    many routing lowerings drew in it; "" if they can."""
    name = schematic.name
    if frozen:
        return f"{name} is finished and can't change"
    if native is None and not all(
        isinstance(
            s,
            (
                SingleCuts,
                TwoCuts,
                CutChoices,
                NoMatchedEnclosures,
                AllowUnrelatedConductors,
                Ordered,
                *techniques.RELAXATIONS,
            ),
        )
        for s in statements
    ):
        return f"{name}: state techniques after place_rows"
    declined = next((s for s in statements if isinstance(s, NoMatchedEnclosures)), None)
    if declined is not None and (native is not None or not bare):
        return (
            f"{name}: {declined}: state the matched devices' least enclosures "
            "before anything is drawn, as the rows and the resistors draw by "
            "them"
        )
    # The rows' poly and diffusion figures at the PDK's least, the
    # block's own: poly to COMP (`layers="poly"`, GF180MCU's DFM.7 and
    # DFM.8) and a step's wider gate (`layers="diff"`, DFM.11).
    rows_least = [
        s
        for s in statements
        if isinstance(s, LeastSpaces) and {"poly", "diff"} & set(s.layers)
    ]
    for statement in rows_least:
        if statement.nets or set(statement.layers) - {"poly", "diff"}:
            return (
                f"{name}: {statement}: the rows' poly and diffusion "
                "figures are the block's, of no net, and of no metal"
            )
        if native is not None or not bare:
            return (
                f"{name}: {statement}: state the rows' least figures before "
                "anything is drawn, as the rows draw by them"
            )
    power = {
        p.name
        for p in schematic.module.ports
        if p.role in (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
    }
    shields = {s.net: s.by for s in before if isinstance(s, Shielded)}
    nets = set(schematic.module.netlist.nets)
    stated = [*before, *statements]
    for statement in statements:
        wrong = techniques.stated_problem(statement)
        if not wrong and isinstance(statement, Shielded):
            held_by = shields.setdefault(statement.net, statement.by)
            if statement.by not in power:
                wrong = (
                    f"{statement}: {statement.by} is not a supply or ground port, "
                    "which a shield is"
                )
            elif held_by != statement.by:
                wrong = f"{statement}: {statement.net} is already shielded by {held_by}"
        elif not wrong and isinstance(statement, Cleared):
            assert native is not None
            # Where frames stand side by side, the rows of the frame of
            # the first that it names that is placed, which are next to
            # each other; where it names none that is, every row.
            owner = next(
                (
                    r.frame
                    for name in statement.rows
                    for r in native.rows
                    if r.declaration.name == name
                ),
                None,
            )
            held = techniques.cleared_rows(
                statement,
                [
                    r.declaration
                    for r in native.rows
                    if owner is None or r.frame == owner
                ],
            )
            wrong = held if isinstance(held, str) else ""
        if not wrong and isinstance(statement, Widened):
            wrong = _width_problem(tech, statement, stated, nets, name)
        if not wrong and isinstance(statement, Spaced):
            unknown = sorted({*statement.a, *statement.b} - nets)
            if unknown:
                wrong = (
                    f"{statement}: {' and '.join(unknown)} "
                    f"{'is not a net' if len(unknown) == 1 else 'are not nets'} "
                    f"of {name}"
                )
        if not wrong and isinstance(statement, (Shielded, Spaced)):
            wrong = _spaced_from_shield(statement, stated)
        if not wrong and isinstance(statement, SameMetal):
            wrong = _same_metal_problem(schematic, frozen, statement)
        if not wrong and isinstance(statement, SingleCuts):
            wrong = _single_cuts_problem(statement, stated, nets, name)
        if not wrong and isinstance(statement, (TwoCuts, CutChoices)):
            wrong = _cuts_problem(statement, stated)
        if not wrong and isinstance(statement, NoMatchedEnclosures):
            wrong = _no_matched_enclosures_problem(schematic, tech, statement, stated)
        if not wrong and isinstance(statement, AllowUnrelatedConductors):
            wrong = _allowed_unrelated_problem(schematic, statement)
        if not wrong and isinstance(statement, techniques.RELAXATIONS):
            unknown = sorted(set(statement.nets) - nets)
            layers = (
                {"poly"} if isinstance(statement, LeastEndCaps) else set(tech.metals)
            )
            if isinstance(statement, (NoEndPads, NoNotchFill)) and tech.has("poly"):
                layers.add("poly")
            if isinstance(statement, LeastSpaces):
                # The rows' poly-to-diffusion and step figures.
                layers |= {"poly", "diff"}
            invalid = sorted(set(statement.layers) - layers)
            if unknown:
                wrong = f"{statement}: unknown nets {', '.join(unknown)}"
            elif invalid:
                wrong = f"{statement}: unknown layers {', '.join(invalid)}"
            else:
                wrong = _relaxation_problem(statement, stated)
        if wrong:
            return f"{name}: {wrong}"
    wrong = _single_images_problem(schematic, stated)
    if not wrong:
        wrong = _relaxation_images_problem(schematic, stated)
    if wrong:
        return f"{name}: {wrong}"
    # A lowering that drew has made room at the vias that it found; a
    # cell that lowers several graphs states its vias before the first.
    late = next(
        (
            s
            for s in statements
            if (isinstance(s, SingleCuts) and s.at)
            or isinstance(s, (TwoCuts, CutChoices))
        ),
        None,
    )
    if late is not None and lowerings:
        what = (
            "single cuts at vias" if isinstance(late, SingleCuts) else "the vias' cuts"
        )
        return (
            f"{name}: {late}: state {what} before lowering the routing that draws them"
        )
    return ""


def _cuts_problem(statement: TwoCuts | CutChoices, stated: Sequence[Stated]) -> str:
    """Why `statement` isn't stated with `stated`, which includes it: a
    via that another statement of two cuts names, or of single cuts, which
    states it one cut; a second mode; "" if it can be stated."""
    for other in stated:
        if other is statement or other == statement:
            continue
        if isinstance(statement, CutChoices) and isinstance(other, CutChoices):
            return f"{statement}: the cuts' mode is stated already, by {other}"
        if isinstance(statement, TwoCuts) and isinstance(other, (TwoCuts, SingleCuts)):
            both = sorted(set(other.at) & set(statement.at))
            if both:
                return f"{statement}: {' and '.join(both)} already named, by {other}"
    return ""


def _rows_least(statements: Sequence[Stated]) -> set[str]:
    """The rows' figures that `statements` keep at the PDK's least
    (`least_spaces` of "poly" or "diff"), the block's own."""
    return {
        layer
        for s in statements
        if isinstance(s, LeastSpaces) and {"poly", "diff"} & set(s.layers)
        for layer in s.layers
    }


@dataclass(frozen=True)
class _Again:
    """What placing a layout's native rows again needs beside the rows, as
    `place_rows` or `place_frames` took it: the schematic's devices, its
    devices that the rows enclose as matched, its matched groups that ask
    for one current direction and the nets that keep single cuts; whether
    the cell is finished, and whether nothing but the rows is drawn in it,
    as placing them again needs; and how many shapes they drew in it."""

    name: str
    tech: Tech
    mosfets: Mapping[str, circuit_pb2.Mosfet]
    resistors: Mapping[str, circuit_pb2.PdkResistor]
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor]
    matched: frozenset[str]
    current: tuple[frozenset[str], ...]
    single: frozenset[str]
    frozen: bool
    alone: bool
    count: int

    def place(
        self, native: NativeRows, gaps: Sequence[int], apart: Sequence[int]
    ) -> NativeRows:
        """``native`` placed again at ``gaps`` (nm, between their envelopes,
        top to bottom), as `Layout._widened` places it, but for its
        refusals: where frames stand side by side, ``gaps`` are each frame's
        in turn, and ``apart`` the least gaps between the frames
        (``_frames``)."""
        if native.frames:
            return self._frames(native, gaps, apart)
        return native_rows.place(
            self.tech,
            [r.declaration for r in native.rows],
            self.mosfets,
            resistors=self.resistors,
            capacitors=self.capacitors,
            gaps=gaps,
            stated=native.stated,
            rail_widths=native.rail_widths,
            matched=self.matched,
            current=self.current,
            single=self.single,
        )

    def placed(
        self, native: NativeRows | None, gaps: Sequence[int], apart: Sequence[int]
    ) -> NativeRows:
        """``native`` placed again (``place``), refused as `Layout._widened`
        refuses it: where there are no native rows, where the cell is
        finished or something else is drawn in it, before place_rows or
        after it, which would no longer stand where the rows are, where
        ``apart`` gives gaps between frames that aren't there, where the
        rows can't be placed so, and where they would draw other shapes."""
        name = self.name
        if native is None:
            raise LayoutError(f"{name}: no native rows to place again")
        if self.frozen:
            raise LayoutError(f"{name} is finished and can't change")
        if not self.alone:
            raise LayoutError(
                f"{name}: the routing needs the rows further apart, but shapes, "
                "pins, blocks or passives drawn before the routing would no "
                "longer stand where the rows are: draw them after it, or pin "
                "the gaps (place_rows's gaps as numbers, or place_frames's and "
                "its frames')"
            )
        if apart and not native.frames:
            raise LayoutError(f"{name}: no frames to place again apart")
        try:
            moved = self.place(native, gaps, apart)
        except RowsError as error:
            raise LayoutError(f"{name}: {error}") from error
        # A guard ring's columns hold as many contacts as fit between its
        # tap rows, which the rows placed further apart make more.
        if len(moved.shapes) != self.count and not moved.rings:
            raise LayoutError(f"{name}: the rows placed again draw other shapes")
        return moved

    def _frames(
        self, native: NativeRows, gaps: Sequence[int], apart: Sequence[int]
    ) -> NativeRows:
        """``native``'s frames placed again, their rows at ``gaps`` (nm,
        between each frame's rows, frame by frame, as ``native.adjacent``
        gives them), each frame's gaps stated as they were, aligned as they
        were; the gaps between them that the lowering may widen at least
        ``apart`` (nm, left to right, one for each, so that none is placed
        nearer than the room found), the others as stated, each frame as far
        from the one before as that or the rules between their shapes at
        their new heights ask."""
        if len(gaps) != len(native.adjacent):
            raise LayoutError(
                f"{self.name}: the rows are placed again with "
                f"{len(gaps)} gaps, where they have {len(native.adjacent)}"
            )
        if len(apart) != len(native.frame_gaps):
            raise LayoutError(
                f"{self.name}: the frames are placed again with "
                f"{len(apart)} gaps between them, where they have "
                f"{len(native.frame_gaps)}"
            )
        declared = {r.declaration.name: r.declaration for r in native.rows}
        frames: list[Frame] = []
        at: list[list[int]] = []
        k = 0
        for placed in native.frames:
            n = len(placed.rows) - 1
            frames.append(
                Frame(
                    placed.name,
                    tuple(declared[name] for name in placed.rows),
                    tuple(native.stated[k : k + n]),
                )
            )
            at.append(list(gaps[k : k + n]))
            k += n
        assert native.align is not None
        return native_rows.place_frames(
            self.tech,
            frames,
            self.mosfets,
            resistors=self.resistors,
            capacitors=self.capacitors,
            gaps=native.frame_gaps,
            align=native.align,
            rail_widths=native.rail_widths,
            at=at,
            apart=list(apart),
            matched=self.matched,
            current=self.current,
            single=self.single,
        )


@dataclass(frozen=True, eq=False)
class _Origin:
    """What a snapshot read of its layout's state, which `Layout.apply`
    finds unchanged before it applies what a lowering drew on the snapshot:
    the layout, by an identity of its own; what was drawn, where it stands
    (`Layout._drawing`: the shapes, the pins, the blocks placed and the
    passives, with their transforms, and the columns); the native rows (by
    identity), the statements, the edges that abut and the stated pins'
    places, whether the cell is finished, and how many routing lowerings
    drew in it, which statements of single cuts at vias read and each
    application of a lowering's result adds one to."""

    layout: object
    drawing: tuple[object, ...]
    rows: NativeRows | None
    stated: tuple[Stated, ...]
    abutting: frozenset[Edge]
    positions: tuple[tuple[str, int], ...]
    frozen: bool
    lowerings: int

    def matches(self, other: _Origin) -> bool:
        return (
            self.layout is other.layout
            and self.rows is other.rows
            and (
                self.drawing,
                self.stated,
                self.abutting,
                self.positions,
                self.frozen,
                self.lowerings,
            )
            == (
                other.drawing,
                other.stated,
                other.abutting,
                other.positions,
                other.frozen,
                other.lowerings,
            )
        )


@dataclass(frozen=True)
class Snapshot:
    """A layout as drawn so far, as a value that nothing drawn later changes
    (`Layout.snapshot`): what the routing lowering reads, which draws
    nothing into the layout (decisions/authored_routing.md, "The lowering is
    a pure function from data to data, ..."). Its PDK, rules and schematic;
    its native rows; every shape drawn so far, as `Layout` reads them, and
    their extent, None where nothing is drawn; the edges at which the cell
    abuts its neighbours and where the parameters state its pins; the
    techniques stated of it; the terminals of its matched passives;
    whether it is finished, whether nothing is drawn in its cell (``bare``)
    and how many routing lowerings drew in it; and the techniques stated of
    it since the layout's (``staged``), which applying what a lowering drew
    on it states of the layout. Its rules are the layout's, with the
    layout's own options as they stood (`Tech.with_least_rows`). `widened`
    is the snapshot with the native rows placed again, wider, as
    `Layout._widened` would place them in the layout, which it doesn't;
    `state`, the snapshot with techniques stated, as `Layout.state` would
    state them of the layout, which it doesn't."""

    pdk: Pdk
    tech: Tech
    schematic: Block
    native_rows: NativeRows | None
    shapes: tuple[Shape, ...]
    extent: Rect | None
    abutting: frozenset[Edge]
    pin_positions: Mapping[str, int]
    stated: tuple[Stated, ...]
    matched_terminals: frozenset[Shape]
    frozen: bool
    bare: bool
    lowerings: int
    again: _Again
    origin: _Origin
    staged: tuple[Stated, ...] = ()

    def single_nets(self) -> frozenset[str]:
        """As `Layout._single_nets`."""
        return _single_nets(self.stated)

    def single_vias(self) -> dict[str, SingleCuts]:
        """As `Layout._single_vias`."""
        return _single_vias(self.stated)

    def two_cut_vias(self) -> dict[str, tuple[str, TwoCuts]]:
        """The routing's vias that the layout states stand two cuts, each
        with its axis and the statement (`two_cuts`)."""
        return _two_cut_vias(self.stated)

    def cut_mode(self) -> str:
        """The mode in which the lowering chooses the vias' cuts
        (`cut_choices`), "auto" by default."""
        return _cut_mode(self.stated)

    def mosfets(self) -> Mapping[str, circuit_pb2.Mosfet]:
        """The schematic's MOSFETs, by name."""
        return self.again.mosfets

    def same_metal_problem(self, statement: SameMetal) -> str:
        """As `Layout._same_metal_problem`."""
        return _same_metal_problem(self.schematic, self.frozen, statement)

    def routed_spacing_problem(self, statement: Spaced) -> str:
        """Why the routing lowering can't keep `statement` here (a spacing of
        a net from its own shield, `_spaced_from_shield`); "" if it can."""
        return _routed_spacing_problem(
            self.schematic, self.frozen, self.stated, statement
        )

    def routed_width_problem(self, statement: Widened) -> str:
        """Why the routing lowering can't draw `statement` here (a net of
        another width, stated already); "" if it can."""
        return _routed_width_problem(
            self.tech, self.schematic, self.frozen, self.stated, statement
        )

    def check_open(self) -> None:
        """Raises CellError where the cell is finished, as `Layout.apply`
        couldn't draw in it."""
        if self.frozen:
            raise CellError(f"{self.schematic.name} is finished and can't change")

    def check_drawable(self, shape: Shape) -> None:
        """Raises where `Layout.apply` couldn't draw `shape` as routing, as
        `Layout._add_generated` would: in a finished cell (CellError), on a
        layer that the PDK hasn't, or on a net that the schematic hasn't."""
        self.check_open()
        wrong = _generated_problem(self.pdk, self.tech, self.schematic, shape)
        if wrong:
            raise LayoutError(wrong)

    def state(self, *statements: Stated) -> Snapshot:
        """This snapshot with `statements` stated, refused as `Layout.state`
        refuses them, as it would state them of the layout, which it
        doesn't: the rows' least figures in its rules, and, where single
        cuts change the nets that keep them, the native rows placed again
        where they stand, their heads drawn again for those nets. Applying
        what a lowering drew on it states them of the layout
        (`Layout.apply`)."""
        if not statements:
            return self
        wrong = _state_problem(
            self.schematic,
            self.tech,
            self.frozen,
            self.native_rows,
            self.bare,
            self.stated,
            self.lowerings,
            statements,
        )
        if wrong:
            raise LayoutError(wrong)
        stated = list(self.stated)
        staged = list(self.staged)
        for statement in statements:
            if statement not in stated:
                stated.append(statement)
                staged.append(statement)
        rows = _rows_least(statements)
        tech = (
            self.tech
            if rows <= self.tech.least_rows
            else self.tech.with_least_rows(self.tech.least_rows | rows)
        )
        single = _single_nets(stated)
        snapshot = replace(
            self,
            tech=tech,
            stated=tuple(stated),
            staged=tuple(staged),
            again=replace(
                self.again,
                tech=tech,
                matched=_matched(self.schematic, stated),
                single=single,
            ),
        )
        if self.native_rows is None or single == self.single_nets():
            return snapshot
        # The rows' heads on the stated nets keep one cut.
        return snapshot._replaced()

    def _replaced(self) -> Snapshot:
        """This snapshot with the native rows placed again where they stand,
        at the gaps between them as placed, their heads drawn again for the
        nets that keep single cuts, refused as `Layout._replaced` refuses."""
        native = self.native_rows
        name = self.schematic.name
        assert native is not None
        if not self.again.alone:
            raise LayoutError(
                f"{name}: state single_cuts before drawing anything but the "
                "rows, whose heads it draws again"
            )
        gaps = tuple(
            native.rows[i].envelope.y0 - native.rows[j].envelope.y1
            for i, j in native.adjacent
        )
        apart = tuple(
            native.frames[k].envelope.x0 - native.frames[k - 1].envelope.x1
            for k in range(1, len(native.frames))
        )
        try:
            moved = self.again.place(native, gaps, apart)
        except RowsError as error:
            raise LayoutError(f"{name}: {error}") from error
        return self._moved(moved)

    def _moved(self, moved: NativeRows) -> Snapshot:
        """This snapshot with the native rows placed again as ``moved``. A
        layout whose rows can be placed again holds nothing but them, so the
        snapshot's shapes are the rows' as placed again, and its extent
        theirs."""
        assert len(self.shapes) == self.again.count
        shapes = tuple(
            Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in moved.shapes
        )
        return replace(
            self,
            native_rows=moved,
            shapes=shapes,
            extent=Rect.bounding(s.rect for s in shapes),
            again=replace(self.again, count=len(shapes)),
        )

    def widened(self, gaps: Sequence[int], apart: Sequence[int] = ()) -> Snapshot:
        """This snapshot with the native rows placed again at ``gaps``, and
        where frames stand side by side ``apart``, as `Layout._widened`
        places them, refusing as it refuses, without placing them in the
        layout."""
        return self._moved(self.again.placed(self.native_rows, gaps, apart))


@dataclass(frozen=True)
class Routed:
    """What a routing lowering drew on a snapshot (`routing.lower`), which
    its caller applies to the layout that it took the snapshot of
    (`Layout.apply`): the snapshot, whose native rows are those that it drew
    on, placed again wider where it widened them; its shapes; its exports'
    pins, by net; the wires that it ended at the cell's edge, by name and
    side, and those of them that may meet a neighbour's; the spacings, widths
    and statements of the same metal that it kept, for `finish` to check;
    why it kept vias at one cut, by group; the way that it chose for each via
    whose cuts it chose, "x", "y" or "one"; the vias that statements of
    single cuts name that its graph held, with the cuts that they drew; and
    the statements of orders whose two objects it held."""

    snapshot: Snapshot
    shapes: tuple[Shape, ...]
    pins: tuple[tuple[str, Shape], ...] = ()
    to_edges: tuple[tuple[str, str, Shape], ...] = ()
    meeting: tuple[tuple[Edge, Shape], ...] = ()
    kept: tuple[Spaced | Widened | SameMetal, ...] = ()
    cuts_kept: tuple[tuple[str, str], ...] = ()
    cuts_chosen: tuple[tuple[str, str], ...] = ()
    orders_chosen: tuple[Ordered, ...] = ()
    vias_found: frozenset[str] = frozenset()
    named_cuts: tuple[NamedCut, ...] = ()
    orders_found: tuple[Ordered, ...] = ()


class Layout:
    """A block's layout while its generator draws it."""

    def __init__(self, schematic: Block, pdk: Pdk) -> None:
        self.schematic = schematic
        self.pdk = pdk
        try:
            self.tech = Tech(pdk)
        except TechError as error:
            raise LayoutError(str(error)) from error
        self.cell = Cell(schematic.name)
        # This layout's identity, which a snapshot of it keeps, so that `apply`
        # takes what a lowering drew on a snapshot of this layout alone.
        self._identity = object()
        self._ports = [port.name for port in schematic.module.ports]
        # Fingers drawn of each device; 1 for a drawn passive device.
        self._drawn: dict[str, int] = {}
        self._descriptions: list[str] = []
        # The orders that the pictures' draw completed, as explain prints an
        # order (completed).
        self._completed: list[str] = []
        self._native_rows: NativeRows | None = None
        # Where place_rows drew the native rows among the cell's shapes, and
        # their description among the descriptions, for placing them again
        # wider (_widened); and how much was drawn once they were.
        self._native_at: tuple[int, int, int] = (0, 0, 0)
        self._before_rows: tuple[int, ...] = ()
        self._after_rows: tuple[int, ...] = ()
        # The dummy transistors that the rows drew (`Transistors.dummies`),
        # which `finish` names and reports in the cell.
        self._dummies: list[circuit_pb2.Mosfet] = []
        # Resistors and capacitors, added to the cell where they are when
        # it is finished, and columns: (net, layer, x, width).
        self._devices: list[Devices] = []
        self._columns: list[tuple[str, str, int, int]] = []
        # The areas that the block states fill-sensitive (`exclude_fill`),
        # over which `finish` draws the PDK's fill exclusions.
        self._fill_exclusions: list[fill_exclusion.FillExclusion] = []
        # Capacitors drawn a unit at a time (capacitor_unit).
        self._unit_capacitors: set[str] = set()
        # Wires that authored routing ended at the cell's edge (a routing
        # Boundary, a picture's arrow), as drawn: (name, side, shape), which
        # `finish` checks still reach it.
        self._to_edges: list[tuple[str, str, Shape]] = []
        # Those of them that may meet a neighbour's where the cell abuts it
        # (exported, or a rail taken to the edge): (side, shape).
        self._meeting: list[tuple[Edge, Shape]] = []
        # The techniques that authored routing on the native rows states
        # (`state`), which `finish` checks from the drawn cell.
        self._stated: list[Stated] = []
        # Why the routing lowerings that drew kept vias at one cut, by group
        # of mirror images (`routing.lowering._lower_cut_choices`), and the
        # way that their solves chose each via's cuts, as `two_cuts` states
        # it, "x", "y" or "one". Nothing in Ledare reads them: they are for
        # tests and probes that look for which vias to state, as the check
        # names only the cuts.
        self._cuts_kept: dict[str, str] = {}
        # The orders that the lowerings' solves took, as `order` states them.
        self._orders_chosen: tuple[Ordered, ...] = ()
        self._cuts_chosen: dict[str, str] = {}
        # How many routing lowerings drew; the vias that statements of
        # single cuts name (`_single_vias`), and the orders stated, that their
        # graphs held; and the cuts that those vias drew, which `finish`
        # records in the cell for the redundant cuts' check.
        self._lowerings = 0
        self._vias_found: set[str] = set()
        self._orders_found: set[Ordered] = set()
        self._named_cuts: list[NamedCut] = []
        # Additions made by G13 after all ordinary drawing is present.
        self._relaxed_lines: list[relaxed_rules.Widening] = []
        self._end_pads: list[relaxed_rules.EndPad] = []
        # The sides on which the cell abuts its neighbours (`abut`), where
        # `finish` checks the boundary rule.
        self._abutting: frozenset[Edge] = frozenset()
        # Where the pins of ports stand along their edges, as the block's
        # parameters state (`pins_at`): x or y in nm, by port; and what
        # stated them, which `LayoutGenerator.draw` compares with the
        # parameters.
        self._positions: dict[str, int] = {}
        self._pins_stated: list[EdgePin] | None = None
        # The wires that connect drew; the run of them whose heights a
        # later call may still choose with its own, those drawn since
        # anything else was or a height was read (`connect`), the last
        # shapes and pins of the cell; and what was drawn when the run's
        # last wire was, by which a call finds that the run has ended.
        self._trunks: list[Trunk] = []
        self._run: list[Trunk] = []
        self._run_drawing: tuple[object, ...] = ()

    # --- Edges ----------------------------------------------------------

    def abut(self, *sides: Edge) -> None:
        """States that this cell is drawn to abut its neighbours on `sides`,
        one or more of its edges, each named: a parent may place a neighbour
        edge to edge with it there, nothing between them, so that rails continue
        from one cell into the other and pins meet. Every shape then keeps
        its margin from those edges, half its layer's spacing or more for a
        shape that needs more space (see ic/ledare/layout/abutment.py), but
        for those that are to meet a neighbour's: a wire that the routing
        ends at that edge and exports (a picture's arrow to a port, a strap)
        or that takes a rail on to it, and a pin of a port that the
        schematic joins there. The lowering of authored
        routing keeps that margin where it places the edges that its wires
        reach, so call this before drawing the routing; `finish` checks it
        from the drawn cell."""
        if not sides:
            raise LayoutError(
                "abut(): name the sides where the cell abuts its neighbours, as "
                'abut("top", "bottom"): a side keeps its margins only where the '
                "routing places that edge"
            )
        for side in sides:
            if side not in abutment.SIDES:
                raise LayoutError(
                    f"{side!r} is no edge: a cell abuts at its top, bottom, left "
                    "or right"
                )
        self._abutting = frozenset(sides)

    @property
    def abutting(self) -> frozenset[Edge]:
        """The sides on which the cell abuts its neighbours (`abut`)."""
        return self._abutting

    def pins_at(self, stated: Sequence[EdgePin]) -> None:
        """Fixes where the pins of the ports that `stated` names stand along
        their edges: the edge where the schematic says that a parent joins
        each (its port's `edge`), at the x (top and bottom) or y (left and
        right) that it states, in the cell's own frame, whose axis is at
        x = 0 for rows, and y = 0 at the bottom of the lowest row's
        diffusion. The pins are then part of the block's layout before any
        parent exists, for a parent to place the block so that they meet a
        neighbour's. The lowering of authored routing puts the end of each
        such port's exported wire at its edge there, in its own solve (it
        reads `pin_positions`), and `finish` checks that a pin of each port
        is centred there."""
        edges = self.schematic.edges
        positions: dict[str, int] = {}
        for pin in stated:
            if pin.port not in self._ports:
                raise LayoutError(
                    f"{self.schematic.name} has no port {pin.port!r} to state the "
                    "place of"
                )
            if pin.port not in edges:
                raise LayoutError(
                    f"the schematic declares no edge for {pin.port}, so it promises a "
                    "parent none: where its pin stands along an edge means "
                    f"nothing; declare edge= on the port, or don't state {pin.port}"
                )
            if pin.port in positions:
                raise LayoutError(f"the place of {pin.port}'s pin is stated twice")
            if not pin.HasField("at"):
                raise LayoutError(f"{pin.port}'s pin states no place: give at")
            value = units.length_nm(pin.at)
            if value % self.tech.grid:
                raise LayoutError(
                    f"{pin.port}'s pin is stated at {value} nm, off the "
                    f"{self.tech.grid} nm grid"
                )
            positions[pin.port] = value
        self._positions = positions
        self._pins_stated = [_copied(pin) for pin in stated]

    @property
    def pin_positions(self) -> Mapping[str, int]:
        """Where the ports' pins stand along their edges, by port, in nm, as
        `pins_at` states them."""
        return dict(self._positions)

    @property
    def native_rows(self) -> NativeRows | None:
        """This layout's native placement, or None before place_rows is called.

        This is the same immutable result returned by place_rows, not a
        reconstruction from routed shapes or automatic rows, until a
        lowering that succeeds widens gaps that place_rows was given as at
        least a value (``at_least``, ``auto``): then the rows placed again,
        wider. One that fails leaves them as they were.
        """
        return self._native_rows

    # --- Transistors -------------------------------------------------------

    def place_rows(
        self,
        *rows: Native,
        gaps: Sequence[Gap] = (),
        rail_widths: Mapping[str, int] | None = None,
    ) -> NativeRows:
        """Draw native devices, taps and wells for explicitly authored routing.

        Rows are named row(...), tap(...), resistors(...) and capacitors(...)
        objects, from top to bottom. Every transistor row states sd, and
        every capacitor row its contacts. A resistor row draws
        the schematic's resistors that it names as matched resistors are
        drawn, side by side above a substrate tap whose rail is their body
        terminal, centred on the axis, x = 0, a mirrored one's halves
        mirror images, each pair turned so that its terminals at mirrored
        places are on nets that are mirror images, its terminals' "m1" at
        least a via's pad either way. A capacitor row draws the schematic's
        MIM capacitor that it names as `capacitor` does, its top plates
        centred on the axis. A passive row stacks among the other rows by the
        rules between their shapes and its drawing's clearance, and ends a
        well, being outside wells (see ic/ledare/docs/routing.md, "Native
        transistor rows"). Gaps are between adjacent native
        envelopes in that same order: ``auto``, as near as the rules let the
        rows be, which the lowering widens to the room that its constraints
        need, every row's order and x kept, placing the rows again
        (``native_rows``); ``at_least(n)``, nonnegative integer nm, which
        it widens likewise; or a number of nm, pinned, which the routing
        can't move, PDK clearances enlarging it. Omitted, every gap is
        ``auto``. `tap(..., rail_width=nm)` states how tall to draw its
        "m1" rail, for a rail that carries current: at least
        the least that holds its contacts and a via's pad either way, which
        every other rail is, and an even number of grid steps; the rows
        placed again keep it. `tap(..., contact_rows=n)` draws n rows of
        contacts along the tap, which is as tall as holds them.
        The legacy ``rail_widths`` mapping, by tap row name, is accepted
        for taps without a declared width; supplying both is an error.
        No routing is generated and no pins exported. Nothing may be drawn
        before the routing that widens a gap, which would stay where it is
        as the rows move.
        """
        self._check_unplaced(rows)
        try:
            drawn = native_rows.place(
                self.tech,
                rows,
                self._mosfets(),
                resistors=self._resistors(),
                capacitors=self._capacitors(),
                gaps=gaps,
                rail_widths=rail_widths or {},
                matched=self._matched(),
                current=self._current(),
                single=self._single_nets(),
            )
            self._check_pairs(
                [r for r in rows if not isinstance(r, PassiveRow)],
                passive=[r for r in rows if isinstance(r, PassiveRow)],
            )
        except RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        return self._draw_native(drawn)

    def place_frames(
        self,
        *frames: Frame,
        gaps: Sequence[Gap] = (),
        align: Align,
        rail_widths: Mapping[str, int] | None = None,
    ) -> NativeRows:
        """Draw frames of native rows side by side, left to right, for
        explicitly authored routing.

        Each frame, `frame("core", *rows, gaps=[...])`, holds rows from top
        to bottom as `place_rows` takes them, with its gaps between them as
        `place_rows` takes them, and places them as `place_rows` does,
        about an axis of its own. The frames stand aligned at their top
        rows' tops (``align="top"``), at their bottom rows' bottoms
        (``"bottom"``), or at the middles of named rows' rails, one row of
        each frame, left to right, a tap row or a resistor row with its tap
        (``align=("ground", "rz")``), so that a run along one line joins
        the rails; the first frame where `place_rows` would place its rows:
        its axis at x = 0 and its bottom row's diffusion from y = 0.
        Each stands as near the frames before it as the rules between their
        shapes allow, implants and wells among them, a passive row's
        drawing's clearance kept from its envelope, but at least the gap
        stated from the one before, between their envelopes: ``gaps`` gives
        one between each two neighbouring frames, as `place_rows` takes a
        gap between rows: ``auto``, as near as the rules allow, which the
        lowering widens to the room that its constraints need;
        ``at_least(n)``, nonnegative integer nm, which it widens likewise; or
        a number of nm, pinned, which the routing can't widen. Omitted,
        every gap is ``auto``. Rows' names are unique across the frames, as
        a picture names its rows by them; ``rail_widths`` is as
        `place_rows` takes it. A lowering that widens a frame's gaps
        between its rows, or a gap between frames, places every frame
        again, aligned as stated, each at its new height and as far from
        the one before as the gap that it found or stated, or as the rules
        between their shapes there ask (``native_rows``). The schematic's
        pairs are checked as `place_rows` checks them, each frame's rows
        mirrored about its own axis. No routing is generated and no pins
        exported."""
        rows = [r for f in frames if isinstance(f, Frame) for r in f.rows]
        self._check_unplaced(rows)
        try:
            drawn = native_rows.place_frames(
                self.tech,
                frames,
                self._mosfets(),
                resistors=self._resistors(),
                capacitors=self._capacitors(),
                gaps=gaps,
                align=align,
                rail_widths=rail_widths or {},
                matched=self._matched(),
                current=self._current(),
                single=self._single_nets(),
            )
            self._check_pairs(
                [r for r in rows if not isinstance(r, PassiveRow)],
                passive=[r for r in rows if isinstance(r, PassiveRow)],
            )
        except RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        return self._draw_native(drawn)

    def _check_unplaced(self, rows: Sequence[Native]) -> None:
        """That no rows are drawn yet in this cell, and none of the passive
        devices that ``rows`` draw, as place_rows and place_frames draw one
        set of rows, and each device once."""
        if self._descriptions:
            raise LayoutError(
                f"{self.schematic.name}: place_rows and place_frames draw one set "
                "of rows per cell"
            )
        drawn_before = sorted(
            n
            for r in rows
            if isinstance(r, PassiveRow)
            for n in r.names
            if n in self._drawn
        )
        if drawn_before:
            raise LayoutError(
                f"{', '.join(drawn_before)} "
                f"{'is' if len(drawn_before) == 1 else 'are'} drawn more than once"
            )

    def _draw_native(self, drawn: NativeRows) -> NativeRows:
        """Draw native placement ``drawn``, which place_rows or place_frames
        made, in the cell."""
        # Anything drawn before the rows would stay where it is if a
        # lowering widened them (_widened).
        self._before_rows = self._drawn_counts()
        start = len(self.cell.shapes)
        for shape in drawn.shapes:
            self.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)
        for device, fingers in (
            *drawn.fingers.items(),
            *drawn.strips.items(),
            *drawn.plates.items(),
        ):
            self._drawn[device] = self._drawn.get(device, 0) + fingers
        self._dummies += drawn.dummies
        self._native_at = (start, len(self.cell.shapes), len(self._descriptions))
        self._descriptions.append(drawn.description)
        self._native_rows = drawn
        self._after_rows = self._drawn_counts()
        return drawn

    def _drawn_counts(self) -> tuple[int, ...]:
        cell = self.cell
        return (
            len(cell.shapes),
            len(cell.pins),
            len(cell.instances),
            len(self._devices),
            len(self._columns),
        )

    def _widened(self, gaps: Sequence[int], apart: Sequence[int] = ()) -> NativeRows:
        """The native rows placed again, at ``gaps`` (nm, between their
        envelopes, top to bottom), where a lowering widens the gaps that
        place_rows was given as at least a value: their shapes, implants
        and wells in place of those that place_rows drew, the same in all
        but where across the rows they stand. Where frames stand side by
        side, ``gaps`` are each frame's in turn, and ``apart`` the least
        gaps between the frames, left to right, one for each, of which
        those that the lowering may widen are kept (``_Again._frames``).
        Refused once anything else is drawn, before place_rows or after it,
        which would no longer stand where the rows are."""
        moved = self._again().placed(self._native_rows, gaps, apart)
        self._place_again(moved)
        return moved

    def _again(self, tech: Tech | None = None) -> _Again:
        """What placing the native rows again needs beside them, on `tech`
        (this layout's own where None), and whether they can be: the cell
        is not finished, and nothing else is drawn, before place_rows or
        after it."""
        start, end, _ = self._native_at
        return _Again(
            self.schematic.name,
            self.tech if tech is None else tech,
            self._mosfets(),
            self._resistors(),
            self._capacitors(),
            self._matched(),
            self._current(),
            self._single_nets(),
            self.cell.frozen,
            self._drawn_counts() == self._after_rows and not any(self._before_rows),
            end - start,
        )

    def _place_again(self, moved: NativeRows) -> None:
        """``moved``, the native rows placed again, in the cell in place of
        those that place_rows drew, and described in their place."""
        start, end, description = self._native_at
        self.cell.shapes[start:end] = [
            Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in moved.shapes
        ]
        self._native_at = (start, start + len(moved.shapes), description)
        self._after_rows = self._drawn_counts()
        self._descriptions[description] = moved.description
        self._native_rows = moved

    def snapshot(self) -> Snapshot:
        """This layout as drawn so far, as a value that nothing drawn later
        changes: what the routing lowering reads (`routing.lower`), which
        draws nothing into the layout; its caller applies what it drew
        (`apply`)."""
        try:
            extent: Rect | None = self._extent()
        except LayoutError:
            extent = None  # nothing drawn yet
        # The layout's rules with its own options as they stand, which a
        # later statement of its (`state`) doesn't change in the snapshot.
        tech = self.tech.with_least_rows(self.tech.least_rows)
        return Snapshot(
            pdk=self.pdk,
            tech=tech,
            schematic=self.schematic,
            native_rows=self._native_rows,
            shapes=tuple(self._drawn_shapes()),
            extent=extent,
            abutting=self._abutting,
            pin_positions=dict(self._positions),
            stated=tuple(self._stated),
            matched_terminals=self._matched_terminals(),
            frozen=self.cell.frozen,
            bare=not (self.cell.shapes or self.cell.instances),
            lowerings=self._lowerings,
            again=self._again(tech),
            origin=self._origin(),
        )

    def _origin(self) -> _Origin:
        """What a snapshot taken now reads of this layout's state, which
        `apply` finds unchanged before it applies what a lowering drew on
        the snapshot."""
        return _Origin(
            self._identity,
            self._drawing(),
            self._native_rows,
            tuple(self._stated),
            self._abutting,
            tuple(sorted(self._positions.items())),
            self.cell.frozen,
            self._lowerings,
        )

    def apply(self, routed: Routed) -> None:
        """Draws what a routing lowering drew on a snapshot of this layout
        (`routing.lower`, which draws nothing itself): the native rows where it
        placed them again, wider; its shapes and its exports' pins; and what
        `finish` checks of it: the wires that it ended at the cell's edge, the
        spacings, widths and statements of the same metal that it kept, the cuts
        that it kept single, and the vias and orders that statements name; and
        the techniques stated of the snapshot (`Snapshot.state`), first, as
        `state` would state them. Refused where it was drawn on a snapshot of
        another layout, or where anything has been drawn, moved or stated here
        since the snapshot, as the lowering read it as it stood then."""
        snapshot = routed.snapshot
        if not snapshot.origin.matches(self._origin()):
            raise LayoutError(
                f"{self.schematic.name}: the layout has changed since the snapshot "
                "that the lowering drew on: lower again on a snapshot of the layout "
                "as it stands (Layout.snapshot)"
            )
        for statement in snapshot.staged:
            if statement not in self._stated:
                self._stated.append(statement)
        self.tech.least_rows |= snapshot.tech.least_rows
        rows = snapshot.native_rows
        if rows is not self._native_rows:
            assert rows is not None
            self._place_again(rows)
        for shape in routed.shapes:
            self._add_generated(shape.layer, shape.rect, shape.net)
        for net, shape in routed.pins:
            self.cell.pin(net, shape.layer, shape.rect)
        self._to_edges += routed.to_edges
        self._meeting += routed.meeting
        self._keep_routed_spacings(routed.kept)
        self._cuts_kept.update(routed.cuts_kept)
        self._cuts_chosen.update(routed.cuts_chosen)
        self._orders_chosen += routed.orders_chosen
        self._lowerings += 1
        self._vias_found |= routed.vias_found
        self._orders_found.update(routed.orders_found)
        self._named_cuts += routed.named_cuts

    def state(self, *statements: Stated) -> None:
        """States techniques of the routing on the native rows
        (`place_rows`), which `finish` checks from the drawn cell, whoever
        drew it: a net's columns shielded by a supply's or ground's
        (`shield`), rows kept clear of other nets' metal (`clear`), nets'
        metal kept a distance from other nets' (`spacing`), nets' wires
        drawn wider than their layers' least (`width`), and no metal over a
        matched group's gates (`same_metal`); and nets whose connections
        keep single cuts (`single_cuts`), which may be stated before
        `place_rows` too, so that the rows' heads on them hold one cut, or
        after it, before anything else is drawn, which places the rows
        again where they stood with such heads (`_replaced`). A layout
        generator states the parameters' own first
        (`parameters_single_cuts`). A routing picture's `draw` states its
        own so (see ic/ledare/docs/pictures.md, "Techniques").
        Raises a LayoutError, and states none of them, if one can't hold
        here: but single cuts, before `place_rows`; after `finish`; rows
        that aren't placed; a shield that isn't a supply or ground port, or
        a net shielded by two; a spacing of a net that isn't the
        schematic's, or of a net from its own shield, which must stand
        beside it; a width of a net that isn't the schematic's, or of a net
        stated another width; the same metal over devices that aren't one
        of the schematic's matched groups that asks for it
        (`EqualMetalCoverage`); single cuts of a net that isn't the
        schematic's, that another statement names, whose image under the
        schematic's symmetry keeps two cuts, or stated after something
        other than the rows is drawn; and single cuts at vias (`at`) of a
        net that another statement states whole, at a via that another
        names, or stated after a routing lowering has drawn, whose vias the
        lowering checks that they name (`routing.lowering`), and `finish`
        that each is a via of the layout's routing."""
        if not statements:
            return
        wrong = _state_problem(
            self.schematic,
            self.tech,
            self.cell.frozen,
            self._native_rows,
            not (self.cell.shapes or self.cell.instances),
            self._stated,
            self._lowerings,
            statements,
        )
        if wrong:
            raise LayoutError(wrong)
        native = self._native_rows
        single = self._single_nets()
        before = list(self._stated)
        for statement in statements:
            if statement not in self._stated:
                self._stated.append(statement)
        self.tech.least_rows |= _rows_least(statements)
        if native is not None and self._single_nets() != single:
            # The rows' heads on the stated nets keep one cut.
            try:
                self._replaced()
            except LayoutError:
                self._stated = before
                raise

    def _single_nets(self) -> frozenset[str]:
        """The nets whose connections keep single cuts, as the block states
        them whole (`single_cuts` without `at`): the rows' heads and the
        lowering make no room for a second cut on them."""
        return _single_nets(self._stated)

    def _single_vias(self) -> dict[str, SingleCuts]:
        """The routing's vias that keep one cut, by name, each with the
        statement that names it (`single_cuts`'s `at`): the lowering makes
        no room for a second cut at them, as it makes room at every other
        via of their nets."""
        return _single_vias(self._stated)

    def single_cuts(self) -> tuple[SingleCuts, ...]:
        """The block's statements of nets that keep single cuts, as stated."""
        return tuple(s for s in self._stated if isinstance(s, SingleCuts))

    def _replaced(self) -> NativeRows:
        """The native rows placed again where they stand, at the gaps
        between them as placed, their heads drawn again for the nets that
        keep single cuts (`_single_nets`). Refused once anything else is
        drawn, before place_rows or after it, as `_widened` refuses."""
        native = self._native_rows
        name = self.schematic.name
        assert native is not None
        if self._drawn_counts() != self._after_rows or any(self._before_rows):
            raise LayoutError(
                f"{name}: state single_cuts before drawing anything but the "
                "rows, whose heads it draws again"
            )
        gaps = tuple(
            native.rows[i].envelope.y0 - native.rows[j].envelope.y1
            for i, j in native.adjacent
        )
        apart = tuple(
            native.frames[k].envelope.x0 - native.frames[k - 1].envelope.x1
            for k in range(1, len(native.frames))
        )
        try:
            moved = self._again().place(native, gaps, apart)
        except RowsError as error:
            raise LayoutError(f"{name}: {error}") from error
        self._place_again(moved)
        return moved

    def _same_metal_problem(self, statement: SameMetal) -> str:
        """Why `statement` isn't stated of the schematic: a member that
        isn't its MOSFET, or members that aren't one of its matched groups
        that asks for the same metal (`EqualMetalCoverage`, which the
        moderate and precise presets include), the intent that it serves;
        "" if it can be stated."""
        return _same_metal_problem(self.schematic, self.cell.frozen, statement)

    def _keep_routed_spacings(
        self, statements: Sequence[Spaced | Widened | SameMetal]
    ) -> None:
        """The spacings, widths and the same metal over matched devices'
        gates that the routing lowering kept (`Design.spacing`,
        `Design.width`, `Design.same_metal`), for `finish` to check in the
        drawn cell as it checks those that `state` takes."""
        for statement in statements:
            if statement not in self._stated:
                self._stated.append(statement)

    def _mosfets(self) -> dict[str, circuit_pb2.Mosfet]:
        """The schematic's MOSFETs, by name."""
        return _mosfets(self.schematic)

    def _matched(self) -> frozenset[str]:
        """The schematic's devices, by name, whose cuts the rows and the
        resistors enclose as the PDK asks for a matched device's: those in
        any of its matched groups and those that carry a net that it states
        resistance-critical (`intents.enclosed_as_matched`), but those that
        the block states keep their layers' own least enclosures
        (`no_matched_enclosures`)."""
        return _matched(self.schematic, self._stated)

    def _declined_cuts(self) -> frozenset[str]:
        """The matched devices whose cuts the block states keep their
        layers' own least enclosures (`no_matched_enclosures`): each that a
        statement names, or every matched device where one names none."""
        return _declined_cuts(self.schematic, self._stated)

    def no_matched_enclosures(self) -> tuple[NoMatchedEnclosures, ...]:
        """The statements of matched devices whose cuts keep their layers'
        own least enclosures (`no_matched_enclosures`), in the order stated."""
        return tuple(s for s in self._stated if isinstance(s, NoMatchedEnclosures))

    def allowed_unrelated(self) -> tuple[AllowUnrelatedConductors, ...]:
        """The statements of matched groups over whose gates the layout
        allows other nets' conductors (`allow_unrelated_conductors`), in the
        order stated."""
        return tuple(s for s in self._stated if isinstance(s, AllowUnrelatedConductors))

    def _current(self) -> tuple[frozenset[str], ...]:
        """The schematic's matched groups that ask for the same current
        direction, by their members, whose rows the planning turns for it
        where turning them can (`rows.planning.plan`)."""
        return circuit_intents.asking(
            self.schematic.module, circuit_pb2.MatchGroup.CURRENT_DIRECTION
        )

    def _matched_terminals(self) -> frozenset[Shape]:
        """The terminals of the matched resistors that `resistors` drew,
        where they are: their heads, whose first via above the lowering
        encloses by the PDK's figure (`passives.Terminal.matched`)."""
        return frozenset(
            t.shape.transformed(placed.transform)
            for placed in self._devices
            for t in placed.drawing.terminals
            if t.matched
        )

    def _resistors(self) -> dict[str, circuit_pb2.PdkResistor]:
        """The schematic's PDK resistors, by name."""
        return {
            device.name: device.pdk_resistor
            for device in self.schematic.module.netlist.devices
            if device.WhichOneof("kind") == "pdk_resistor"
        }

    def _capacitors(self) -> dict[str, circuit_pb2.PdkCapacitor]:
        """The schematic's PDK capacitors, by name."""
        return {
            device.name: device.pdk_capacitor
            for device in self.schematic.module.netlist.devices
            if device.WhichOneof("kind") == "pdk_capacitor"
        }

    def _check_pairs(
        self,
        rows: Sequence[CellRow],
        passive: Sequence[PassiveRow] = (),
    ) -> None:
        """Checks that rows with an axis mirror each of the schematic's
        symmetric and mirrored pairs that they draw, and put on the axis no
        device that is in one; and that the schematic declares each pair of
        transistors and of resistors that they mirror, so that their
        parasitics are checked as far as the circuit allows. Pairs that are
        a symmetry of the circuit, with the pairs of other parts that it
        needs, must be symmetric pairs; others, such as a current mirror's,
        whose diode is on one side, and which the layout mirrors only to
        match them, mirrored pairs. `rows` are native placement's rows of
        transistors and taps, each with the line that declared it as its
        source, which a problem of a row starts with, then its declaration;
        `passive`, its passive rows, whose problems start with the row: a
        capacitor row's capacitor is in a row without an axis. Where no row
        has an axis, rows of transistors aren't checked, as a common centroid
        row is symmetric another way; but a device that the schematic pairs,
        in a passive row without an axis, is refused whatever the other rows,
        as a passive row names each device once and so one without an axis
        mirrors no pair."""
        cells: tuple[CellRow, ...] = tuple(rows)
        listed: tuple[CellRow | PassiveRow, ...] = (*cells, *passive)
        pictured = rows_mirroring.images(cells)
        for k, passive_row in enumerate(passive, start=len(cells)):
            for device, image in passive_row.images().items():
                pictured.setdefault(device, (image, k))
        if not pictured and not passive:
            return
        mirrors = "the rows mirror"

        def at(k: int, text: str) -> str:
            """`text` about row `k`, after where it was declared."""
            stated = listed[k]
            if isinstance(stated, PassiveRow):
                return f"{stated!r}: {text}"
            return located(stated.source, f"{stated!r}: {text}")

        module = self.schematic.module
        declared = symmetry.pairs(module)
        mirrored_pairs = symmetry.mirrored(module)
        kinds = ((declared, "pairs"), (mirrored_pairs, "mirrors"))
        problems: list[str] = []
        for device, (image, k) in sorted(pictured.items()):
            for pairs, verb in kinds:
                paired = pairs.get(device)
                if paired is None or paired == image:
                    continue
                where = "on the axis" if image == device else f"mirrored to {image}"
                problems.append(
                    at(
                        k,
                        f"{device} is {where}, but the schematic {verb} it with "
                        f"{paired}",
                    )
                )
        # Each device drawn, and the first row it is in: where no row has an
        # axis, the passive rows' only.
        drawn: dict[str, int] = {}
        for k, r in enumerate(listed):
            if isinstance(r, Transistors) and pictured:
                for name in r.left + (r.right or ()):
                    drawn.setdefault(name, k)
            elif isinstance(r, PassiveRow):
                for name in r.names:
                    drawn.setdefault(name, k)
        for device, k in sorted(drawn.items()):
            for pairs, verb in kinds:
                if device in pairs and device not in pictured:
                    why = (
                        "a row of a capacitor has no axis: draw paired capacitors "
                        "with Layout.capacitor"
                        if isinstance(listed[k], Capacitors)
                        else f"{device} is in no row with an axis"
                    )
                    problems.append(
                        at(
                            k,
                            f"the schematic {verb} {device} with {pairs[device]}, "
                            f"but {why}",
                        )
                    )
        if problems:
            raise RowsError("; ".join(problems))
        if not pictured:
            return
        problems += self._turned(
            [r for r in passive if isinstance(r, Resistors)], declared, mirrored_pairs
        )
        if problems:
            raise RowsError("; ".join(problems))
        # Each pair that the rows mirror but the schematic doesn't
        # declare symmetric, mirrored or not, is tried in turn: the first
        # symmetry found is to be declared, and the pairs in none mirrored.
        symmetric: tuple[list[tuple[str, str]], list[tuple[str, str]]] | None = None
        unmatched: list[tuple[str, str]] = []
        for pair in sorted(
            (device, image)
            for device, (image, _) in pictured.items()
            if device < image and device not in declared
        ):
            if symmetric is not None and pair in symmetric[0]:
                continue
            found = self._undeclared_symmetry(
                pair, declared, mirrored_pairs, pictured, drawn
            )
            if found is None:
                if pair[0] not in mirrored_pairs:
                    unmatched.append(pair)
            elif symmetric is None:
                symmetric = found
        if symmetric is not None:
            mirrored, others = symmetric
            names = ", ".join(f"({a}, {b})" for a, b in mirrored)
            rest = ", ".join(f"({a}, {b})" for a, b in others)
            instead = any(a in mirrored_pairs for a, _ in mirrored + others)
            problems.append(
                f"{mirrors} {names}, which "
                + (f"with {rest} " if others else "")
                + "is a symmetry of the circuit: declare them as symmetric "
                + "pairs in the schematic"
                + (", not as mirrored ones" if instead else "")
                + "; add ParasiticSymmetry() to require equal parasitics"
            )
        if unmatched:
            names = ", ".join(f"({a}, {b})" for a, b in unmatched)
            problems.append(
                f"{mirrors} {names}, which the schematic neither pairs "
                "nor mirrors, and which are no symmetry of the circuit: declare "
                "them as mirrored pairs (`Mirrored(...)` in `intents=`); add "
                "ParasiticSymmetry() to require equal parasitics"
            )
        if problems:
            raise RowsError("; ".join(problems))

    def _turned(
        self,
        passive: Sequence[Resistors],
        declared: Mapping[str, str],
        mirrored_pairs: Mapping[str, str],
    ) -> list[str]:
        """How mirrored rows of resistors turn a pair that the schematic
        declares symmetric or mirrored other than as mirror images: its two
        resistors' terminals at mirrored places, each at the top or the
        bottom as `flipped` turns it, must be on nets that are each other's
        mirror images where they have one (`symmetry.partial`: every net,
        for a symmetric circuit; with mirrored pairs, those that its pairs
        map), as a resistor's ends are either way round in the circuit's
        symmetry. None, if its pairs aren't a symmetry, which validation
        reports."""
        modules = {m.name: m for m in self.schematic.package.modules}
        try:
            images = symmetry.partial(modules, self.schematic.module.name)
        except symmetry.SymmetryError:
            return []
        resistors = self._resistors()
        problems: list[str] = []
        for turned_row in passive:

            def ends(name: str, row: Resistors = turned_row) -> tuple[str, str]:
                """The nets at the top and the bottom of resistor `name`."""
                r = resistors[name]
                return (r.b, r.a) if name in row.flipped else (r.a, r.b)

            for a, b in sorted(turned_row.images().items()):
                if a > b or b not in (declared.get(a), mirrored_pairs.get(a)):
                    continue
                here, there = ends(a), ends(b)
                wrong = [
                    (place, net, other)
                    for place, net, other in zip(
                        ("top", "bottom"), here, there, strict=True
                    )
                    if images.get(net, other) != other
                ]
                if not wrong:
                    continue
                place, net, other = wrong[0]
                turned = all(
                    images.get(net, other) == other
                    for net, other in zip(here, there[::-1], strict=True)
                )
                fix = ""
                if turned:
                    named = (
                        "leave it out of" if b in turned_row.flipped else "name it in"
                    )
                    fix = f": turn {b} over ({named} flipped), or {a}"
                problems.append(
                    f"{turned_row!r}: {a} and {b} are mirror images, but {a}'s {place} is "
                    f"on {net} and {b}'s on {other}, which isn't {net}'s mirror "
                    f"image, {images[net]}{fix}"
                )
        return problems

    def _undeclared_symmetry(
        self,
        pair: tuple[str, str],
        declared: Mapping[str, str],
        mirrored_pairs: Mapping[str, str],
        pictured: Mapping[str, tuple[str, int]],
        drawn: Collection[str],
    ) -> tuple[list[tuple[str, str]], list[tuple[str, str]]] | None:
        """The pairs that the rows mirror, `pair` among them, which with
        the declared symmetric pairs and those of the parts drawn elsewhere
        that they need (resistors or blocks, say) are a symmetry of the
        circuit, but which the schematic doesn't declare symmetric, and
        those other pairs; None if there is no such symmetry.

        The rows' other pairs may be pairs or their own mirror images, as
        a current mirror's, which the rows mirror only to match it, and so
        may mirrored pairs drawn elsewhere. Every other device that the rows
        draw is its own mirror image: those on the axis, and those in rows
        without one."""
        modules = {m.name: m for m in self.schematic.package.modules}
        name = self.schematic.module.name
        choices: dict[str, list[str]] = {d: [d] for d in drawn}
        choices |= {d: [other, d] for d, other in mirrored_pairs.items()}
        for device, (image, _) in pictured.items():
            choices[device] = [image, device] if image != device else [device]
        choices |= {d: [image] for d, image in declared.items()}
        a, b = pair
        choices |= {a: [b], b: [a]}
        found = symmetry.complete(modules, name, choices)
        if found is None:
            return None
        mirrored = sorted(
            (d, image)
            for d, image in found.items()
            if d < image and d in pictured and d not in declared
        )
        others = sorted(
            (d, image)
            for d, image in found.items()
            if d < image and d not in drawn and d not in declared
        )
        return mirrored, others

    def describe(self) -> str:
        """What has been drawn, for people: the native rows, from the top
        down, with their gaps."""
        return "\n\n".join(self._descriptions)

    @property
    def completed(self) -> tuple[str, ...]:
        """The orders that each routing picture's ``draw`` completed from
        the lowering's proof (``Drawn.completed``), as explain prints an
        order, in the order that it added them; the golden tests pin them
        (``Drawing.completed`` in golden.proto)."""
        return tuple(self._completed)

    @property
    def drawn(self) -> dict[str, int]:
        """What has been drawn of each device, by name: fingers of a
        transistor, strips or plates of a resistor or capacitor."""
        return dict(self._drawn)

    @property
    def dummies(self) -> list[circuit_pb2.Mosfet]:
        """The dummy transistors that have been drawn, which the schematic
        doesn't have: the rows' (`Transistors.dummies`), those on one set
        of nets and of one size as one MOSFET, `fingers` of them. `finish`
        names them and reports them in the cell (`Cell.dummies`), for LVS
        and the checks that compare the cell's devices with the
        schematic's."""
        copies: list[circuit_pb2.Mosfet] = []
        for mosfet in self._dummies:
            copy = circuit_pb2.Mosfet()
            copy.CopyFrom(mosfet)
            copies.append(copy)
        return copies

    # --- Resistors and capacitors -----------------------------------------

    def resistors(self, *names: str, flipped: Collection[str] = ()) -> Devices:
        """Draws schematic resistors `names` side by side, left to right,
        upright, each multiplier a strip of its own, with their terminals a
        at the top and b at the bottom (the other way round for those in
        `flipped`), on "m1", and a substrate tap below them, whose "m1" rail
        is their body terminal. They must be of one size, as matched
        resistors are, and share their body net, which the tap makes the
        substrate's. Returns them at the origin; move them with the
        result's `move`, `orient` or `place`.
        """
        repeated = sorted({name for name in names if names.count(name) > 1})
        if repeated:
            raise LayoutError(
                f"{', '.join(repeated)} named more than once; resistors draws each "
                "multiplier as a strip of its own already"
            )
        found = [(name, self._device(name, "pdk_resistor")) for name in names]
        try:
            drawing = passives.matched_heads(
                self.tech,
                passives.resistors(
                    self.tech,
                    [(name, device.pdk_resistor) for name, device in found],
                    flipped,
                    self._matched(),
                ),
            )
        except passives.PassivesError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        return self._add_devices(drawing, [device for _, device in found])

    def capacitor(self, name: str, contacts: str = "right") -> Devices:
        """Draws schematic MIM capacitor `name`: each multiplier a top plate,
        side by side, on one bottom plate, which reaches past them on the
        `contacts` side ("left" or "right"). Terminal a is over the top
        plates and b over the bottom plate's cuts, on the metal above the
        bottom plate. Its width is along x, as Magic extracts it, so unless
        it is square it can't be turned by a quarter. Returns it at the
        origin; move it with the result's `move`, `orient` or `place`.
        """
        device = self._device(name, "pdk_capacitor")
        try:
            drawing = passives.capacitor(
                self.tech, name, device.pdk_capacitor, contacts
            )
        except passives.PassivesError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        return self._add_devices(drawing, [device])

    def capacitor_unit(self, name: str) -> Devices:
        """Draws one of MIM capacitor `name`'s multipliers on a bottom plate
        of its own (see `passives.capacitor_unit`), for arrays that place
        their units one by one, such as common-centroid ones. Each call
        draws one more unit, and counts as one of the device's multipliers.
        Terminal a is over the top plate, on the metal above the bottom
        plate, and terminal b is the bottom plate, on its metal. Returns it
        at the origin (the top plate's lower left corner); move it with the
        result's `move` or `place`.
        """
        if name in self._drawn and name not in self._unit_capacitors:
            raise LayoutError(f"{name} is drawn more than once")
        device = next(
            (d for d in self.schematic.module.netlist.devices if d.name == name),
            None,
        )
        if device is None:
            raise LayoutError(f"{self.schematic.name} has no device {name}")
        if device.WhichOneof("kind") != "pdk_capacitor":
            raise LayoutError(f"{name} is not a pdk capacitor")
        drawn = self._drawn.get(name, 0)
        if drawn == device.pdk_capacitor.multiplier:
            raise LayoutError(f"{name} has only {drawn} units")
        try:
            drawing = passives.capacitor_unit(self.tech, name, device.pdk_capacitor)
        except passives.PassivesError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        self._unit_capacitors.add(name)
        self._drawn[name] = drawn + 1
        placed = Devices(drawing, self.cell)
        self._devices.append(placed)
        return placed

    def diode(self, name: str) -> Devices:
        """Draws schematic diode `name` (see `passives.diode`): its
        diffusion, its width along x and its length along y, the terminal
        on "m1" over its contacts; and below it a tap of the other implant,
        whose rail on "m1" is the terminal of the substrate or the n-well
        under it, a for a diode of N+ diffusion in the substrate, c for one
        of P+ diffusion in an n-well. Returns it at the origin (the
        diffusion's lower left corner); move it with the result's `move`,
        `orient` or `place`.
        """
        device = self._device(name, "pdk_diode")
        try:
            drawing = passives.diode(self.tech, name, device.pdk_diode)
        except passives.PassivesError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        return self._add_devices(drawing, [device])

    def _device(self, name: str, kind: str) -> circuit_pb2.Device:
        for device in self.schematic.module.netlist.devices:
            if device.name == name:
                if device.WhichOneof("kind") != kind:
                    raise LayoutError(f"{name} is not a {kind.replace('_', ' ')}")
                if name in self._drawn:
                    raise LayoutError(f"{name} is drawn more than once")
                return device
        raise LayoutError(f"{self.schematic.name} has no device {name}")

    def _add_devices(
        self, drawing: passives.Drawing, devices: list[circuit_pb2.Device]
    ) -> Devices:
        for device in devices:
            self._drawn[device.name] = self._drawn.get(device.name, 0) + _fingers(
                device
            )
        placed = Devices(drawing, self.cell)
        self._devices.append(placed)
        return placed

    # --- Blocks ------------------------------------------------------------

    def instance(self, name: str, generator: LayoutGenerator[Any]) -> Instance:
        """Places schematic instance `name`, a block, with the layout that
        `generator` makes from the block's parameters, at the origin. Move
        it with the instance's `move` or `place`.

        `generator` must lay out the schematic generator that made the
        block. Every instance of the schematic is placed exactly once.
        """
        if any(i.name == name for i in self.cell.instances):
            raise LayoutError(f"{name} is placed more than once")
        try:
            block = self.schematic.instance(name)
        except SchematicError as error:
            raise LayoutError(str(error)) from error
        origin = block.origin
        if origin is None:
            raise LayoutError(
                f"{name} ({block.name}) was not made by a schematic generator, so "
                "it has no layout"
            )
        if generator.schematic is not origin.generator:
            raise LayoutError(
                f"{name} is made by {origin.generator.name}, but {generator.name} "
                f"lays out {generator.schematic.name}"
            )
        if origin.generator(origin.parameters, self.pdk).name != block.name:
            raise LayoutError(
                f"{name}: {origin.generator.name} doesn't make {block.name} from "
                "the parameters it was made from"
            )
        cell = generator(origin.parameters, self.pdk)
        return self.cell.place(name, cell)

    def side_by_side(self, *instances: Instance) -> Rect:
        """Places `instances` from left to right, their bottoms level with
        the first's, each as close to the ones before it as the design rules
        between their shapes allow. Returns their bounding box."""
        if not instances:
            raise LayoutError("side_by_side needs instances")
        first = instances[0]
        placed = _placed_shapes(first)
        box = first.bbox
        for instance in instances[1:]:
            instance.place(left=box.x1, bottom=first.bbox.y0)
            shapes = _placed_shapes(instance)
            dx = self.tech.snap_up(_clearance(self.tech, placed, shapes))
            instance.move(dx, 0)
            placed += [Shape(s.layer, s.rect.moved(dx, 0), s.net) for s in shapes]
            box = box.union(instance.bbox)
        return box

    def connect(
        self,
        net: str,
        y: int | None = None,
        width: int | None = None,
        *,
        cuts: int = 1,
        along: str | None = None,
    ) -> Trunk:
        """Joins the pins of `net` on the placed blocks with a horizontal
        wire on "m4" at `y`, with vias down to each pin. If `net` is a port
        of this block, the wire spans the whole cell and is its pin.
        Returns the wire (`Trunk`), whose `y` is its height.

        By default the wire stands as low as it and its vias keep clear of
        what is drawn so far (`_free_y`), beside the wires of the run: the
        calls made one after another, with nothing else drawn between
        them, take their wires' heights together, each as low as it can,
        the earlier calls' first, among the heights at which every one
        fits (`_heights`). So a call that finds no room where the run's
        wires stand moves them where that leaves room for all, and a run
        joins its nets in any order where any heights fit them; where the
        calls fit one by one, each at the lowest height left to it, their
        heights are those. Reading a wire's `y`, or drawing anything else,
        a wire at a given `y` included, ends the run: later calls keep
        clear of its wires where they stand. So does a second call for a
        net of the run, as two wires of one net may join. Reading the cell
        doesn't: a wire found there may still move, and a shape drawn on
        it where it stood is then an open, which `finish` names. Where no
        heights fit, connect names the heights at which each pin holds the
        wire and the wires that stand there, as it does where its search
        stops, at `_SEARCH_BOUND` lowest heights.

        The pins that it joins best are vertical, below "m4": over their
        cell's height, as a picture's straps are, so that blocks side by
        side can be joined anywhere along them, or reaching their cell's
        top or bottom edge from what they join, where their schematic says
        that a parent joins them; the wire is then at a height that all
        the pins it joins reach. Pins of
        other shapes are joined in the same way where the pad of the via on
        each, on its layer, fits within its height: not on an "m1" run of
        the least width (the voltage divider's authored construction's
        `out`, on its resistors' heads), which a picture's pins on "m3"
        avoid, and which connect refuses, naming the pin and both heights.
        `width` defaults to the minimum. Connect a port's pins after placing
        every block, so that its wire spans them all. Each via's cuts are
        `cuts` cuts in a row along `along`, "x" or "y", along x unless given
        (`via`); along y, the row stands along an upright pin.
        """
        axis = _cut_axis(cuts, along)
        owned = [
            (instance.name, port, pin)
            for instance in self.cell.instances
            for port in self._ports_on(instance, net)
            for pin in instance.pins(port)
        ]
        pins = [pin for _, _, pin in owned]
        if not pins:
            raise LayoutError(f"no placed block has a pin on {net}")
        tech = self.tech
        below = tech.conductors[: tech.conductors.index("m4")]
        for pin in pins:
            if pin.layer not in below:
                raise LayoutError(
                    f"a pin of {net} is on {pin.layer}; connect joins pins below m4"
                )
        cut = tech.cut_between(below[-1], "m4")
        pad = primitives.via_pad(tech, "m4", cut.name, horizontal=True)
        wide = max(width or 0, tech.width("m4"), pad.height)
        wide = -(-wide // (2 * tech.grid)) * 2 * tech.grid
        box = self._extent()

        def shapes(y: int) -> list[Shape]:
            """The wire at `y` and its vias."""
            vias = [
                shape
                for pin in pins
                for shape in primitives.via(
                    tech,
                    pin.layer,
                    "m4",
                    tech.snap_down(pin.rect.cx),
                    y,
                    net,
                    landed=(pin.layer, "m4"),
                    regions=primitives.row_regions(tech, pin.layer, "m4", cuts, axis),
                )
            ]
            pads = [shape.rect for shape in vias if shape.layer == "m4"]
            x0, x1 = min(r.x0 for r in pads), max(r.x1 for r in pads)
            if net in self._ports:
                x0, x1 = min(x0, box.x0), max(x1, box.x1)
            trunk = Rect(x0, y - wide // 2, x1, y - wide // 2 + wide)
            return [Shape("m4", trunk, net), *vias]

        # The vias' pads on the pins must stay on them, which none can on a
        # pin shorter than its pad: each pin's own via's pad on its layer, at
        # y = 0 (another pin's via may pass that layer with a larger pad).
        at_zero = shapes(0)
        holds: list[tuple[str, int, int]] = []
        for name, port, pin in owned:
            stack = primitives.via(
                tech,
                pin.layer,
                "m4",
                tech.snap_down(pin.rect.cx),
                0,
                net,
                landed=(pin.layer, "m4"),
                regions=primitives.row_regions(tech, pin.layer, "m4", cuts, axis),
            )
            rects = [shape.rect for shape in stack if shape.layer == pin.layer]
            bottom, top = min(r.y0 for r in rects), max(r.y1 for r in rects)
            which = port if port == net else f"{port} (on {net})"
            if pin.rect.height < top - bottom:
                raise LayoutError(
                    f"{name}'s pin of {which} on {pin.layer}, y = "
                    f"{pin.rect.y0 / 1000:g} to {pin.rect.y1 / 1000:g} um, is "
                    f"{pin.rect.height / 1000:g} um tall, shorter than the "
                    f"{(top - bottom) / 1000:g} um pad of the via that connect "
                    "lands on it: give the block a pin at least as tall, such as "
                    "a column on m3"
                )
            holds.append(
                (f"{name}'s pin of {which}", pin.rect.y0 - bottom, pin.rect.y1 - top)
            )
        low = max(lowest for _, lowest, _ in holds)
        high = min(highest for _, _, highest in holds)
        if low > high:
            spans = ", ".join(
                f"y = {pin.rect.y0 / 1000:g} to {pin.rect.y1 / 1000:g} um"
                for pin in pins
            )
            raise LayoutError(
                f"the pins of {net} don't overlap vertically, so one wire across "
                f"can't join them ({spans}); place the blocks side by side, with "
                "pins that reach the same edge"
            )
        trunk = Trunk(self, net, shapes, at_zero, low, high, holds)
        if y is not None:
            if not low <= y <= high:
                raise LayoutError(
                    f"a wire of {net} at y = {y / 1000:g} um would leave its pins, "
                    f"which it can join from {low / 1000:g} to {high / 1000:g} um"
                )
            # Not of the run: the next call finds the drawing changed.
            self._draw_trunk(trunk, y)
            return trunk
        # A run holds one wire of a net: a second, which may join the
        # first, starts a run of its own, as `_heights` keeps wires that
        # keep clear further apart, which two that join needn't.
        if self._run_drawing != self._drawing() or any(t.net == net for t in self._run):
            self._run = []
        found = self._free_y(net, at_zero, low, high, self._drawn_shapes())
        if found is None:
            self._rearrange([*self._run, trunk])
        else:
            self._draw_trunk(trunk, found)
            self._run.append(trunk)
        self._run_drawing = self._drawing()
        return trunk

    def _ports_on(self, instance: Instance, net: str) -> list[str]:
        """The ports of `instance` connected to `net`."""
        for proto in self.schematic.module.netlist.instances:
            if proto.name == instance.name:
                return [c.port for c in proto.connections if c.net == net]
        raise LayoutError(f"{instance.name} is not an instance of the schematic")

    def _drawing(self) -> tuple[object, ...]:
        """What connect's wires keep clear of, and the cell's pins, as they
        stand: a run of connect's wires ends when it changes. It holds what
        `_drawn_shapes` and `_extent` read."""
        cell = self.cell
        return (
            tuple(cell.shapes),
            tuple(cell.pins),
            tuple((i.name, i.transform) for i in cell.instances),
            tuple((d, d.transform) for d in self._devices),
            tuple(self._columns),
        )

    def _end_run(self) -> None:
        """Ends the run of connect's wires: later calls keep clear of them
        where they stand."""
        self._run = []

    def _draw_trunk(self, trunk: Trunk, y: int) -> None:
        """Draws `trunk` at `y`, and its pin if it is a port's."""
        wire, *vias = trunk._shapes_at(y)
        trunk._drawn = [
            self.cell.add(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in (wire, *vias)
        ]
        trunk._pin = (
            self.cell.pin(trunk.net, "m4", wire.rect)
            if trunk.net in self._ports
            else None
        )
        trunk._y = y
        if trunk not in self._trunks:
            self._trunks.append(trunk)

    def _rearrange(self, trunks: Sequence[Trunk]) -> None:
        """Draws `trunks`, the run's wires and the last call's, at the
        heights that `_heights` chooses, moving the run's, which are the
        cell's last shapes and pins; or leaves the run's as they were, and
        refuses the last call's, naming why none fit."""
        run = trunks[:-1]
        shapes = [s for t in run for s in t._drawn]
        pins = [t._pin for t in run if t._pin is not None]
        cell = self.cell
        start, first_pin = len(cell.shapes) - len(shapes), len(cell.pins) - len(pins)
        assert all(map(operator.is_, cell.shapes[start:], shapes))
        assert all(map(operator.is_, cell.pins[first_pin:], pins))
        del cell.shapes[start:]
        del cell.pins[first_pin:]
        drawn = self._drawn_shapes()
        heights, ended = self._heights(trunks, drawn, _SEARCH_BOUND)
        if heights is None:
            cell.shapes += shapes
            cell.pins += pins
            raise LayoutError(self._no_room(trunks, ended))
        for trunk, y in zip(trunks, heights):
            self._draw_trunk(trunk, y)
        self._run = list(trunks)

    def _heights(
        self, trunks: Sequence[Trunk], drawn: list[Shape], limit: int
    ) -> tuple[list[int] | None, bool]:
        """Heights of `trunks`, in the order of the calls that asked for
        them, at which each keeps clear of `drawn` and of the others: the
        first in that order (each as low as it can, the earlier first) of
        those that drawing them one by one in some order gives, each at the
        lowest height left to it then, or None if no order fits them all;
        and whether the search ended, or stopped, with None, once it had
        computed `limit` lowest heights.

        The first of all the heights that fit is among those: lower each
        wire of any heights that fit, from the lowest up, to the lowest
        height that the shapes and the wires below it leave it, and every
        wire keeps clear, as two wires that keep clear do further apart
        (each wire's shapes stand about its height). So the search tries
        the orders, the calls' own first, and drops one once a wire has no
        room left or the heights left can't come before the best found. It
        tries each set of placed wires, at their heights, once: at most
        the sum over k of n!/(n - k)!, the orders of k of the n wires, 16
        for three wires and 13,700 for seven, computing at each the lowest
        height left to each wire not placed."""
        lowest: dict[tuple[int, frozenset[tuple[int, int]]], int | None] = {}

        def left(k: int, placed: frozenset[tuple[int, int]]) -> int | None:
            # The lowest height left to wire k beside the wires `placed`,
            # (index, height) pairs.
            if (k, placed) not in lowest:
                if len(lowest) == limit:
                    raise _Bounded
                around = drawn + [s for j, y in placed for s in trunks[j]._shapes_at(y)]
                t = trunks[k]
                lowest[k, placed] = self._free_y(
                    t.net, t.at_zero, t.low, t.high, around
                )
            return lowest[k, placed]

        best: list[int] | None = None
        tried: set[frozenset[tuple[int, int]]] = set()

        def search(placed: frozenset[tuple[int, int]]) -> None:
            nonlocal best
            if placed in tried:
                return
            tried.add(placed)
            heights = dict(placed)
            bound: list[int] = []
            for k in range(len(trunks)):
                y = heights[k] if k in heights else left(k, placed)
                if y is None:
                    return
                bound.append(y)
            # The heights that it could still reach are no lower than these.
            if best is not None and bound >= best:
                return
            if len(heights) == len(trunks):
                best = bound
                return
            for k in range(len(trunks)):
                if k not in heights:
                    search(placed | {(k, bound[k])})

        try:
            search(frozenset())
        except _Bounded:
            return None, False
        return best, True

    def _no_room(self, trunks: Sequence[Trunk], ended: bool) -> str:
        """Why no heights fit `trunks`, the run's wires and the last call's:
        the heights at which each pin of the last holds its wire, and the
        wires that connect drew that stand there, with the heights at which
        the run's may stand; or that the cell's other shapes leave it no
        room there. Unless the search `ended`, it says that it stopped."""
        new = trunks[-1]
        holds = " and ".join(
            f"{which} {'holds it at y = ' if k == 0 else 'at '}"
            f"{lo / 1000:g} to {hi / 1000:g} um"
            for k, (which, lo, hi) in enumerate(new.holds)
        )
        others = [t for t in self._trunks if t is not new]
        theirs = {id(s) for t in others for s in t._drawn}
        kept = self.cell.shapes
        self.cell.shapes = [s for s in kept if id(s) not in theirs]
        try:
            bare = self._drawn_shapes()
        finally:
            self.cell.shapes = kept
        if self._free_y(new.net, new.at_zero, new.low, new.high, bare) is None:
            return (
                f"no room for a wire of {new.net} across the blocks: {holds}, "
                "where the cell's shapes other than connect's wires leave it none"
            )
        tech = self.tech

        def extent(shapes: list[Shape]) -> tuple[int, int]:
            # The tallest of a wire's conductors, its vias' pads among
            # them, and the most space that any of them keeps.
            conductors = [
                o for o in _obstacles(tech, shapes) if tech.is_conductor(o.shape.layer)
            ]
            return (
                max(o.shape.rect.height for o in conductors),
                max(o.space for o in conductors),
            )

        tall, space = extent(new.at_zero)

        def near(t: Trunk) -> bool:
            # Whether a shape of `t` comes within its space of where the
            # last call's wire may stand, each wire's shapes about its y.
            its_tall, its_space = extent(t._drawn)
            reach = (its_tall + tall) // 2 + max(space, its_space)
            return new.low - reach < t._y < new.high + reach

        run = trunks[:-1]
        standing = [t for t in others if near(t)] or others

        def stands(k: int, t: Trunk) -> str:
            at = f"{t.net}'s {'wire stands at y = ' if k == 0 else 'at '}"
            at += f"{t._y / 1000:g} um"
            if t not in run:
                return f"{at}, fixed there"
            return (
                f"{at}, which its pins hold at {t.low / 1000:g} to {t.high / 1000:g} um"
            )

        where = ", and ".join(stands(k, t) for k, t in enumerate(standing))
        refusal = (
            f"no room for a wire of {new.net} across the blocks: {holds}, where {where}"
        )
        names = ", ".join(t.net for t in run)
        if not ended:
            refusal += (
                "; connect stopped looking for heights at which the wires of "
                f"{names} and {new.net} fit together at its bound, "
                f"{_SEARCH_BOUND} lowest heights"
            )
        elif run:
            refusal += (
                f"; connect found no heights at which the wires of {names} and "
                f"{new.net} fit together"
            )
        return refusal

    def _free_y(
        self, net: str, at_zero: list[Shape], low: int, high: int, drawn: list[Shape]
    ) -> int | None:
        """The lowest y from `low` to `high` at which `at_zero`, shapes of
        `net` drawn at y = 0, keep the rules' space (see `_obstacles`) from
        `drawn` on their layers, or None if none does: the shapes drawn so
        far (`_drawn_shapes`), or those and wires at the heights that
        `_heights` tries. They may join shapes of `net` instead, and then
        come as close as they like to the shapes those touch, which are
        one polygon with them, where metal of that polygon fills the gap
        between them: else the gap is a notch in it, which the space rule
        covers too (a via's pad on a pin, a little wider than the pin, just
        above the pad of the via that the pin starts at)."""
        tech = self.tech
        layers = {s.layer for s in at_zero if tech.is_conductor(s.layer)}
        mine = [o for o in _obstacles(tech, at_zero) if o.shape.layer in layers]
        others: dict[str, list[_Obstacle]] = {layer: [] for layer in layers}
        for o in _obstacles(tech, drawn):
            if o.shape.layer in others:
                others[o.shape.layer].append(o)
        # The polygons that the shapes of `net` make, by shape: those a
        # shape at y joins, and their other shapes, aren't in its way.
        polygon: dict[int, int] = {}
        for obstacles in others.values():
            joinable = [o for o in obstacles if o.joins and o.shape.net == net]
            for o, root in zip(joinable, _polygons([o.shape.rect for o in joinable])):
                polygon[id(o)] = id(joinable[root])

        def clear(a: _Obstacle, y: int) -> bool:
            rect = a.shape.rect.moved(0, y)
            obstacles = others[a.shape.layer]
            joined = {
                polygon[id(b)]
                for b in obstacles
                if id(b) in polygon and rect.touches(b.shape.rect)
            }

            def filled(b: _Obstacle) -> bool:
                # Whether `rect` touches `b`, or their polygon's metal fills
                # the gap between them.
                metal = [
                    c.shape.rect
                    for c in obstacles
                    if polygon.get(id(c)) == polygon[id(b)]
                ]
                return geometry.joined(rect, b.shape.rect, [rect, *metal])

            return all(
                b.clears(rect, a.space) or (polygon.get(id(b)) in joined and filled(b))
                for b in obstacles
            )

        # The lowest y is `low`, just above an obstacle, or where a pad
        # meets or aligns with metal of its own net. The same clearance
        # and notch checks judge all of these candidates.
        candidates = {low}
        for a in mine:
            for b in others[a.shape.layer]:
                candidates.add(
                    b.shape.rect.y1
                    + (0 if b.plate else max(a.space, b.space))
                    - a.shape.rect.y0
                )
                if b.plate:
                    candidates.update(
                        (
                            b.shape.rect.y0 - a.shape.rect.y0,
                            b.shape.rect.y1 - a.shape.rect.y1,
                        )
                    )
                if (
                    id(b) in polygon
                    and a.shape.rect.x0 <= b.shape.rect.x1
                    and b.shape.rect.x0 <= a.shape.rect.x1
                ):
                    candidates.update(
                        fixed - moving
                        for fixed in (b.shape.rect.y0, b.shape.rect.y1)
                        for moving in (a.shape.rect.y0, a.shape.rect.y1)
                    )
        for y in sorted(tech.snap_up(c) for c in candidates):
            if y > high:
                break
            if y >= low and all(clear(a, y) for a in mine):
                return y
        return None

    def _drawn_shapes(self) -> list[Shape]:
        """Every shape drawn so far, where it is, with nets named as in this
        cell: the cell's, the placed blocks', the resistors' and capacitors'
        (which join the cell when it is finished), and the columns', over
        the height drawn so far. `_drawing` holds what this and `_extent`
        read, so that a run of connect's wires ends when it changes: read
        anything more here, and add it there."""
        shapes = list(_flat(self.cell, self.schematic, "", {}))
        for devices in self._devices:
            shapes += devices.shapes
        if self._columns:
            box = self._extent()
            for net, layer, x, wide in self._columns:
                rect = Rect(x - wide // 2, box.y0, x - wide // 2 + wide, box.y1)
                shapes.append(Shape(layer, rect, net))
        return shapes

    def _extent(self) -> Rect:
        """The bounding box of everything drawn so far, columns included."""
        cell = self.cell
        rects = [cell.bbox] if cell.shapes or cell.instances or cell.pins else []
        rects += [devices.bbox for devices in self._devices]
        if not rects:
            raise LayoutError(f"{self.schematic.name} has nothing drawn yet")
        box = Rect.bounding(rects)
        for _, _, x, wide in self._columns:
            box = box.union(Rect(x - wide // 2, box.y0, x - wide // 2 + wide, box.y1))
        return box

    # --- Shapes ------------------------------------------------------------

    def add(self, layer: str, rect: Rect, net: str = "") -> None:
        """Adds a rectangle on `layer`, part of `net` (empty for wells,
        implants and markers, and for diffusion under a gate, a transistor's
        channel, which joins nothing)."""
        if not self.tech.has(layer):
            raise LayoutError(f"{self.pdk.name} has no layer {layer!r}")
        if net and net not in self.schematic.module.netlist.nets:
            raise LayoutError(f"{self.schematic.name} has no net {net!r}")
        self.cell.add(layer, rect, net, cell_pb2.Shape.BLOCK)

    def _add_generated(
        self,
        layer: str,
        rect: Rect,
        net: str = "",
        *,
        relaxed_strip: bool = False,
    ) -> None:
        """Record a route lowered from Ledare's routing vocabulary."""
        wrong = _generated_problem(
            self.pdk, self.tech, self.schematic, Shape(layer, rect, net)
        )
        if wrong:
            raise LayoutError(wrong)
        self.cell.add(
            layer,
            rect,
            net,
            cell_pb2.Shape.GENERATED,
            relaxed_strip=relaxed_strip,
        )

    def wire(
        self, net: str, layer: str, *points: tuple[int, int], width: int | None = None
    ) -> None:
        """A wire of `net` on `layer` through `points`, each step from one to
        the next horizontal or vertical, `width` wide (by default the
        layer's minimum). It reaches half its width past its ends, so that
        its corners are square and its ends cover the points."""
        if len(points) < 2:
            raise LayoutError("a wire needs at least two points")
        wide = self.tech.width(layer) if width is None else width
        # An even number of grid steps, so that it is centred on the points.
        wide = -(-wide // (2 * self.tech.grid)) * 2 * self.tech.grid
        for (x0, y0), (x1, y1) in zip(points, points[1:]):
            if x0 != x1 and y0 != y1:
                raise LayoutError(
                    f"wire of {net} from ({x0}, {y0}) to ({x1}, {y1}) is not "
                    "horizontal or vertical"
                )
            half = wide // 2
            self._add_generated(
                layer,
                Rect(
                    min(x0, x1) - half,
                    min(y0, y1) - half,
                    max(x0, x1) + half,
                    max(y0, y1) + half,
                ),
                net,
            )

    def column(
        self, net: str, x: int, layer: str = "m3", width: int | None = None
    ) -> None:
        """A vertical wire of `net` on `layer` centred on x, over the whole
        height of the finished cell, and the pin of `net` if it is a port:
        what rows draw for their ports, so that a block placing this one can
        reach it anywhere along it. `width` defaults to the layer's minimum,
        or the width of vias' pads on it if they are wider.
        """
        if net not in self.schematic.module.netlist.nets:
            raise LayoutError(f"{self.schematic.name} has no net {net!r}")
        wide = self._column_width(layer) if width is None else width
        wide = -(-wide // (2 * self.tech.grid)) * 2 * self.tech.grid
        self._columns.append((net, layer, x, wide))

    def column_pitch(self, layer: str = "m3") -> int:
        """The least distance between the centres of columns on `layer` of
        the default width."""
        pitch = self._column_width(layer) + self.tech.drawn_space(layer)
        return -(-pitch // (2 * self.tech.grid)) * 2 * self.tech.grid

    def _column_width(self, layer: str) -> int:
        """The minimum width of `layer`, or of the pads of vias to it along a
        column, if wider."""
        width = self.tech.width(layer)
        for cut in self.tech.rules.cuts:
            if cut.above == layer or layer in cut.below:
                pad = primitives.via_pad(self.tech, layer, cut.name, horizontal=False)
                width = max(width, pad.width)
        return -(-width // (2 * self.tech.grid)) * 2 * self.tech.grid

    def route(
        self,
        net: str,
        start: Shape,
        x: int,
        layer: str = "m3",
        *,
        cuts: int = 1,
        along: str | None = None,
    ) -> None:
        """Joins `start`, a shape of `net` (e.g. a device's terminal), to a
        column of `net` at x on `layer`: a wire on the shape's layer from its
        centre straight across to x, and vias there to `layer`, each cut
        `cuts` cuts in a row along `along` (`via`). Where the descriptor's
        restricted layers keep a capacitor's top plate from straddling
        them, it tries a dogleg below or above instead. The wires and vias
        keep other nets' layer spacing too, or LayoutError says none fits."""
        axis = _cut_axis(cuts, along)
        if start.net != net:
            raise LayoutError(f"{start.layer} {start.rect} is {start.net}, not {net}")
        if layer == start.layer and start.rect.x0 <= x <= start.rect.x1:
            return
        y = self.tech.snap_down(start.rect.cy)
        original_y = y
        start_x = self.tech.snap_down(start.rect.cx)
        if any(c.no_straddle for c in self.tech.rules.capacitors):
            drawn = self._drawn_shapes()
            if _plate_obstacles(self.tech, drawn):
                keepouts = [
                    o
                    for o in _obstacles(self.tech, drawn)
                    if o.plate or o.shape.net != net
                ]
                y = self._route_y(net, start, x, layer, cuts, axis, keepouts)
        if y != original_y:
            self.wire(net, start.layer, (start_x, original_y), (start_x, y))
        if y != original_y or not start.rect.x0 <= x <= start.rect.x1:
            self.wire(net, start.layer, (start_x, y), (x, y))
        conductors = self.tech.conductors
        low, high = sorted((start.layer, layer), key=conductors.index)
        if low != high:
            self.via(net, x, y, low, high, cuts=cuts, along=axis if cuts > 1 else None)

    def _route_y(
        self,
        net: str,
        start: Shape,
        x: int,
        layer: str,
        cuts: int,
        axis: str,
        keepouts: Sequence[_Obstacle],
    ) -> int:
        """The nearest height where the wire and vias respect the plate
        projections and other nets' spacing. Try straight across first,
        then the obstacles' edges above and below; fail if none fits."""
        tech = self.tech
        sx, sy = tech.snap_down(start.rect.cx), tech.snap_down(start.rect.cy)
        half = -(-tech.width(start.layer) // (2 * tech.grid)) * tech.grid
        low, high = sorted((start.layer, layer), key=tech.conductors.index)
        pads = (
            primitives.via(
                tech,
                low,
                high,
                x,
                0,
                net,
                regions=primitives.row_regions(tech, low, high, cuts, axis),
            )
            if low != high
            else []
        )
        moving = list(pads)
        moving.append(
            Shape(
                start.layer,
                Rect(min(sx, x) - half, -half, max(sx, x) + half, half),
                net,
            )
        )
        space = tech.drawn_space(start.layer)
        candidates = {
            sy,
            tech.snap_down(start.rect.y0 - space - half),
            tech.snap_up(start.rect.y1 + space + half),
        }
        for obstacle in keepouts:
            for shape in moving:
                if shape.layer == obstacle.shape.layer:
                    candidates.update(
                        (
                            tech.snap_down(
                                obstacle.shape.rect.y0 - obstacle.space - shape.rect.y1
                            ),
                            tech.snap_up(
                                obstacle.shape.rect.y1 + obstacle.space - shape.rect.y0
                            ),
                        )
                    )
        blocked: tuple[Shape, _Obstacle] | None = None
        for y in sorted(candidates, key=lambda y: (abs(y - sy), y)):
            # A narrow dogleg must not leave a sub-spacing notch along
            # the rest of a wider terminal's facing edge.
            if (
                0 < start.rect.y0 - y - half < space
                or 0 < y - half - start.rect.y1 < space
            ):
                continue
            shapes = [Shape(s.layer, s.rect.moved(0, y), net) for s in moving]
            if y != sy:
                shapes.append(
                    Shape(
                        start.layer,
                        Rect(
                            sx - half, min(sy, y) - half, sx + half, max(sy, y) + half
                        ),
                        net,
                    )
                )
            trial = _obstacles(tech, shapes)
            blocked = next(
                (
                    (a.shape, o)
                    for o in keepouts
                    for a in trial
                    if o.shape.layer == a.shape.layer
                    and not o.clears(a.shape.rect, a.space)
                ),
                None,
            )
            if blocked is None:
                return y
        assert blocked is not None
        shape, obstacle = blocked
        why = (
            "an edge under a MIM top plate"
            if obstacle.plate
            else f"{obstacle.shape.net}'s {obstacle.shape.layer} {obstacle.shape.rect} "
            f"within {obstacle.space / 1000:g} um"
        )
        raise LayoutError(
            f"no route of {net} from {start.layer} {start.rect} to {layer} "
            f"at x = {x / 1000:g} um: {shape.layer} {shape.rect} has {why}; "
            "change the path or layer"
        )

    def via(
        self,
        net: str,
        x: int,
        y: int,
        bottom: str,
        top: str,
        horizontal: Mapping[str, bool] | None = None,
        landed: Collection[str] = (),
        *,
        cuts: int = 1,
        along: str | Mapping[str, str] | None = None,
    ) -> None:
        """A stack of vias at (x, y) from conductor `bottom` up to `top`, with
        their pads. `horizontal` says, by conductor, whether a pad's long
        side runs along x (by default along y on "m1", "m3", ...); pads on
        the conductors in `landed` are on wires of the net, so they needn't
        have the metal's minimum area themselves. Each cut is `cuts` cuts in
        a row about (x, y), along `along`, "x" or "y", along x unless given:
        one unless the call asks for more, as direct drawing draws what its
        author asks, which the redundant cuts' check holds
        (decisions/layout_library.md, "Direct drawing draws one cut unless
        it asks for more, ..."). A LayoutError for fewer than one cut, an
        axis with one cut, or another axis.

        `along` may instead map the names of the stack's cuts to their
        axes, `{"via1": "x", "via2": "y"}`, a cut that it leaves out along
        x, for a stack whose rows run different ways, as a via from a rail
        to a column does. Then each row of two or more cuts stands within
        the cell's box as drawn so far: where its region (the pads that
        hold it, `primitives.row_regions`) would cross an edge of the box,
        it moves in, along x or along y, until it meets that edge, which
        keeps a via at a rail's end within the cell; one cut, a region
        larger than the box, or a cell with nothing drawn yet, stays at
        (x, y). A LayoutError for a mapping that names a cut that isn't
        in the stack."""
        try:
            stack = self.tech.stack(bottom, top)
        except TechError as error:
            raise LayoutError(str(error)) from error
        if isinstance(along, Mapping):
            unknown = set(along) - {cut.name for cut in stack}
            if unknown:
                raise LayoutError(f"no cut in this via stack is {sorted(unknown)}")
            axes = {cut.name: _cut_axis(cuts, along.get(cut.name)) for cut in stack}
            regions = (
                {
                    cut.name: primitives.row_regions(
                        self.tech, bottom, top, cuts, axes[cut.name]
                    )[cut.name]
                    for cut in stack
                }
                if cuts > 1
                else {}
            )
            try:
                box = self.cell.bbox
            except CellError:
                box = None
            centers = (
                {
                    cut.name: (
                        min(max(x, box.x0 - region.x0), box.x1 - region.x1)
                        if box is not None and box.width >= region.width
                        else x,
                        min(max(y, box.y0 - region.y0), box.y1 - region.y1)
                        if box is not None and box.height >= region.height
                        else y,
                    )
                    for cut in stack
                    for region in (regions[cut.name],)
                }
                if cuts > 1
                else {cut.name: (x, y) for cut in stack}
            )
        else:
            axis = _cut_axis(cuts, along)
            regions = primitives.row_regions(self.tech, bottom, top, cuts, axis)
            centers = None
        try:
            shapes = primitives.via(
                self.tech,
                bottom,
                top,
                x,
                y,
                net,
                None if horizontal is None else dict(horizontal),
                landed,
                regions=regions,
                centers=centers,
            )
        except TechError as error:
            raise LayoutError(str(error)) from error
        for shape in shapes:
            self._add_generated(shape.layer, shape.rect, shape.net)

    def substrate_tap(self, net: str, x0: int, x1: int, y: int) -> Shape:
        """Draws a substrate tap from x0 to x1, its bottom at y, which ties
        the substrate to `net`. A block without transistors, such as a
        capacitor array, needs one: otherwise its substrate is a net of its
        own, and extraction leaves its capacitance to the substrate
        floating. Returns its rail on "m1", to route to."""
        if net not in self.schematic.module.netlist.nets:
            raise LayoutError(f"{self.schematic.name} has no net {net!r}")
        try:
            row = mos.tap_row(self.tech, "ptap", net, x0, x1)
            implant = row.active.grown(self.tech.enclosure("pplus", "tap").sides)
            implant = primitives.at_least(self.tech, "pplus", implant)
        except TechError as error:
            raise LayoutError(str(error)) from error
        dy = y - min(row.bottom, implant.y0)
        for shape in [*row.shapes, Shape("pplus", implant)]:
            self._add_generated(shape.layer, shape.rect.moved(0, dy), shape.net)
        assert row.rail is not None
        return Shape("m1", row.rail.moved(0, dy), net)

    def exclude_fill(self, *members: str, why: str) -> None:
        """States that the area of `members` is fill-sensitive, for `why`,
        the necessity that a PDK asks for before its fill is kept out: an
        array whose parasitics or matching fill would change, or a large
        area without diffusion that would otherwise break a rule that fill
        meets. A member is a resistor or capacitor of the schematic, drawn
        by `resistors`, `capacitor`, `capacitor_unit` or a passive row, with
        every device that the same call or row draws, or a block placed with
        `instance`, whose own layout states its areas: a block is filled on
        its own (decisions/layout_library.md, "A block carries its own fill,
        ..."), so a block's member is the areas that it states, which the
        statement merges with the others' over the gaps between them where
        the PDK asks it, its diffusion fill's exclusion's space wider than
        a gap between two of them (GF180MCU's DE.4): a statement of blocks
        alone draws nothing where none is. `finish` draws the PDK's fill
        exclusions, if it has them, over the bounding box of the members as
        drawn, one area a statement, so that members near each other are
        stated together; and checks that they cover the stated areas and
        every MIM capacitor's bottom plate, and nothing else, and that an
        area reaches no placed block's own fill (see
        ic/ledare/layout/fill/fill_exclusion.py). A LayoutError if it names
        nothing, a name twice, something that isn't a resistor or capacitor
        of the schematic or a block, or a member of another statement, gives
        no reason, or the cell is finished."""
        name = self.schematic.name
        if self.cell.frozen:
            raise LayoutError(f"{name} is finished and can't change")
        statement = fill_exclusion.FillExclusion(tuple(members), why)
        wrong = fill_exclusion.written_problem(statement)
        if wrong:
            raise LayoutError(f"{name}: {wrong}")
        netlist = self.schematic.module.netlist
        kinds = {d.name: circuit_devices.which(d) for d in netlist.devices}
        blocks = {i.name for i in netlist.instances}
        for member in members:
            if member not in blocks and not _fill_sensitive(kinds.get(member)):
                raise LayoutError(
                    f"{name}: {statement}: {member} is not a resistor, capacitor or "
                    f"block of {name}"
                )
            other = next(
                (s for s in self._fill_exclusions if member in s.members), None
            )
            if other is not None:
                raise LayoutError(
                    f"{name}: {statement}: {member} is in {other}'s area already"
                )
        self._fill_exclusions.append(statement)

    def leave_open(self, *layers: str, why: str) -> None:
        """States that the block leaves `layers` open for what places it, for
        `why`: its own fill draws no squares and no mark over its box on
        them, so that a parent may route and fill over it there, which the
        block's own results leave out, as its sign-off says
        (decisions/layout_library.md, "A block carries its own fill, ...").
        A layer whose fill a PDK's mark keeps out with another's is left
        open with it (SKY130's li1 with m1). A block leaves a layer open
        only where every block that it places leaves it open too, which
        `finish` checks, so that no block's own fill stands under what a
        parent routes there.
        A parent's shape over a layer that a block it places doesn't leave
        open is an error of the parent's `finish`. A LayoutError if it names
        nothing, a layer twice or a layer that the PDK doesn't draw, gives no
        reason, or the cell is finished."""
        name = self.schematic.name
        if self.cell.frozen:
            raise LayoutError(f"{name} is finished and can't change")
        drawn = {layer.name for layer in self.pdk.descriptor.layout.layers}
        if not layers or len(set(layers)) != len(layers):
            raise LayoutError(f"{name}: leave_open: name each layer once")
        unknown = sorted(set(layers) - drawn)
        if unknown:
            raise LayoutError(
                f"{name}: leave_open: {self.pdk.name} draws no {', '.join(unknown)}"
            )
        if not isinstance(why, str) or not why.strip():
            raise LayoutError(
                f"{name}: leave_open({', '.join(layers)}): say why the layers stay "
                "open (why=...)"
            )
        # A mark that keeps two layers' fill out together leaves both open
        # or neither (SKY130's waffle drop of m1 keeps li1's too).
        opened = set(layers)
        marks = self.pdk.descriptor.verification.fill.marks
        while True:
            more = {k for m in marks if opened & set(m.keeps) for k in m.keeps}
            if more <= opened:
                break
            opened |= more
        ordered = [layer.name for layer in self.pdk.descriptor.layout.layers]
        self.cell.open_layers.append(
            OpenLayersStatement(tuple(sorted(opened, key=ordered.index)), why)
        )

    def _excluded_areas(
        self,
    ) -> tuple[list[tuple[fill_exclusion.FillExclusion, Rect]], list[str]]:
        """Each area that the block states fill-sensitive, with its
        statement: the bounding box of its members as drawn, each device
        with every other that the call or passive row that drew it drew,
        each block the areas that its own layout states; and what is wrong
        with a statement whose members aren't drawn so."""
        drawn: list[tuple[frozenset[str], Rect]] = [
            (frozenset(t.device for t in d.drawing.terminals), d.bbox)
            for d in self._devices
        ]
        native = self._native_rows
        if native is not None:
            for r in native.rows:
                if not isinstance(r.declaration, PassiveRow):
                    continue
                owned = [
                    s.rect
                    for s, owner in native.owners.items()
                    if owner == r.declaration.name
                ]
                drawn.append((frozenset(r.declaration.names), Rect.bounding(owned)))
        blocks = {
            i.name: fill_exclusion.stated_areas(i, self.tech.rules)
            for i in self.cell.instances
        }
        exclusion = self.tech.rules.fill_exclusion
        space = self.tech.layer(exclusion).min_space_nm if exclusion else 0
        areas: list[tuple[fill_exclusion.FillExclusion, Rect]] = []
        problems: list[str] = []
        for statement in self._fill_exclusions:
            if all(
                m in blocks and blocks[m] for m in statement.members
            ) and not _nearer([a for m in statement.members for a in blocks[m]], space):
                continue
            rects: list[Rect] = []
            for member in statement.members:
                if member in blocks:
                    if not blocks[member]:
                        problems.append(
                            f"{statement}: {member} states no area of its own, "
                            "which the statement would merge with the others'"
                        )
                    rects += blocks[member]
                    continue
                parts = [(names, rect) for names, rect in drawn if member in names]
                if not parts:
                    problems.append(
                        f"{statement}: {member} isn't drawn by resistors, capacitor, "
                        "capacitor_unit or a passive row"
                    )
                for names, rect in parts:
                    others = sorted(names - set(statement.members))
                    if others:
                        problems.append(
                            f"{statement}: {member} is drawn with "
                            f"{' and '.join(others)}, in one area: name "
                            f"{'it' if len(others) == 1 else 'them'} too"
                        )
                    rects.append(rect)
            if rects:
                areas.append((statement, Rect.bounding(rects)))
        return areas, problems

    def pin(self, net: str, layer: str, rect: Rect) -> None:
        """Marks port `net` on `rect`, which must be on a shape of the net on
        conductor `layer`, one that has pin layers (a metal)."""
        if net not in self._ports:
            raise LayoutError(f"{self.schematic.name} has no port {net!r}")
        if not self.tech.has(layer) or not self.tech.layer(layer).HasField("pin"):
            raise LayoutError(f"{self.pdk.name} has no pin layer for {layer!r}")
        self.cell.pin(net, layer, rect)

    # --- Finishing ---------------------------------------------------------

    def _row_of(self, box: Rect) -> str:
        """The name of the native row whose diffusion holds `box`, or ""."""
        if self._native_rows is None:
            return ""
        for placed in self._native_rows.rows:
            if placed.active.contains(box):
                return placed.declaration.name
        return ""

    def finish(self) -> Cell:
        """The finished layout, after checking that it has every device,
        block and port of the schematic, that each module has one layout
        in its hierarchy, that the techniques that its rows (their dummies
        and the marks between their neighbours) and its routing state are
        drawn, and the dummy switches that its schematic states beside
        their switches (`techniques.stray_dummy_switches`), with the PDK's
        fill exclusions over the areas that the block states
        (`exclude_fill`), that they and the one over every MIM capacitor's
        bottom plate cover those alone (`fill_exclusion.unexcluded`), that
        a substrate tie stands between each large fill-excluding marker and
        each channel near it, where the PDK asks for one
        (`intervening_rows.unprotected`), and
        that its shapes connect as their nets say, each piece of a net
        reaching a device's terminal or a pin; with the dummies that its
        rows drew reported in it (`Cell.dummies`), each named `dummy1`,
        `dummy2`, ..., by a number that no device or instance of the module
        has as its name."""
        name = self.schematic.name
        try:
            cells = self.cell.cells()
        except CellError as error:
            raise LayoutError(f"{name}: {error}") from error
        # Share equal children within this hierarchy without changing the
        # frozen cells in layout generators' caches.
        for instance in self.cell.instances:
            instance.cell = cells[instance.cell.name]
        for devices in self._devices:
            for shape in devices.shapes:
                self.cell.add(
                    shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED
                )
        if self._columns:
            box = self.cell.bbox
            for net, layer, x, wide in self._columns:
                rect = Rect(x - wide // 2, box.y0, x - wide // 2 + wide, box.y1)
                self.cell.add(layer, rect, net, cell_pb2.Shape.GENERATED)
                if net in self._ports:
                    self.cell.pin(net, layer, rect)
        # The fill exclusions over the stated areas, where every member is
        # placed, before G13, which reads none of them.
        areas, problems = self._excluded_areas()
        for _, area in areas:
            for layer in (
                self.tech.rules.fill_exclusion,
                *self.tech.rules.stated_fill_exclusions,
            ):
                if layer:
                    self.cell.add(layer, area, "", cell_pb2.Shape.GENERATED)
        # The junctions that the block states forward-biased: the PDK's
        # marker over their diffusion, and a guard ring around their rows,
        # in a second ring where the PDK gives its figures.
        stated = {d for d, _ in circuit_intents.forward_biased(self.schematic.module)}
        if stated:
            problems += latchup.unringed(self._native_rows, stated)
            if self.tech.rules.latchup_mark:
                for mark in latchup.marks(
                    self.cell.shapes,
                    self._mosfets(),
                    stated,
                    self.tech.rules.latchup_mark,
                ):
                    self.cell.add(mark.layer, mark.rect, "", cell_pb2.Shape.GENERATED)
            if self.tech.rules.HasField("second_ring"):
                problems += latchup.second_rings(
                    self.cell.shapes,
                    self._native_rows,
                    self._mosfets(),
                    stated,
                    self.tech.rules.second_ring,
                )
        # The tap distance near a marked diffusion, on the assembled cell,
        # whose children's markers and rows it reads too, whoever states
        # the junction; flattened only where the cell or a child draws the
        # marker, so that an unmarked hierarchy pays nothing.
        mark = self.tech.rules.latchup_mark
        if self.tech.rules.HasField("second_ring") and mark and _draws(self.cell, mark):
            problems += latchup.near_taps(
                list(_flat(self.cell, self.schematic, "", {})),
                self.tech.rules.latchup_mark,
                self.tech.rules.second_ring,
            )
        if self.tech.rules.HasField("relaxed_line_width_percent"):
            self._relax()
        pinned = {pin.net for pin in self.cell.pins}
        missing = [port for port in self._ports if port not in pinned]
        if missing:
            problems.append(f"port {', '.join(missing)} has no pin")
        netlist = self.schematic.module.netlist
        placed = {i.name for i in self.cell.instances}
        unplaced = sorted({i.name for i in netlist.instances} - placed)
        if unplaced:
            problems.append(
                f"instance {', '.join(unplaced)} is not placed (with Layout.instance)"
            )
        for device in netlist.devices:
            expected = _fingers(device)
            drawn = self._drawn.get(device.name, 0)
            if drawn != expected:
                what = "fingers" if device.WhichOneof("kind") == "mosfet" else "devices"
                problems.append(
                    f"{device.name} has {expected} {what} in the schematic but "
                    f"{drawn} in the layout"
                )
        for pin in self.cell.pins:
            if not any(
                s.layer == pin.layer and s.net == pin.net and s.rect.contains(pin.rect)
                for s in self.cell.shapes
            ):
                problems.append(
                    f"pin {pin.net} at {pin.layer} {pin.rect} is not on a shape of "
                    "its net"
                )
        problems += self._off_grid()
        problems += fill_exclusion.unexcluded(self.cell.shapes, self.tech.rules, areas)
        rings = {
            f.layer: f.edge_nm for f in self.pdk.descriptor.verification.fill.layers
        }
        problems += fill_exclusion.over_reserved(self.cell, rings)
        problems += fill_exclusion.open_over_blocks(self.cell, rings)
        problems += fill_exclusion.reaching_fill(
            areas, self.cell.instances, self.tech.rules, rings
        )
        if self.tech.rules.intervening_rows.markers:
            problems += intervening_rows.unprotected(
                name,
                list(_flat(self.cell, self.schematic, "", {})),
                self.tech.rules,
                self._row_of,
            )
        if any(c.no_straddle for c in self.tech.rules.capacitors):
            problems += _plate_problems(
                self.tech, list(_flat(self.cell, self.schematic, "", {}))
            )
        problems += self._unfound_names()
        problems += pinning.unreached(
            self.cell.pins, self.cell.bbox, self.schematic.edges
        )
        problems += self._short_of_edges()
        problems += pinning.misplaced(
            self.cell.pins, self.cell.bbox, self.schematic.edges, self._positions
        )
        if self._abutting:
            allowed = abutment.edge_shapes(
                self._meeting,
                self.cell.pins,
                self.schematic.edges,
            )
            problems += abutment.crowded(
                self.tech,
                list(_flat(self.cell, self.schematic, "", {})),
                self.cell.bbox,
                self._abutting,
                allowed,
            )
        if self._native_rows is not None:
            native = self._native_rows
            # The rows of transistors and taps, which the checks find by
            # their diffusion and taps, without the passive rows' shapes, a
            # resistor row's tap among them; each frame's on its own, where
            # frames stand side by side, its rows found among its own shapes.
            passive_rows = {
                r.declaration.name
                for r in native.rows
                if isinstance(r.declaration, PassiveRow)
            }
            passive = {s for s, owner in native.owners.items() if owner in passive_rows}
            problems += techniques.unringed(
                [s for s in self.cell.shapes if s not in passive], native
            )
            shapes = techniques.without_columns(
                (s for s in self.cell.shapes if s not in passive), native
            )
            stacks: list[
                tuple[list[CellRow], list[Shape], Rect, list[int], int | None]
            ] = []
            for frame_index, placed in enumerate(native.frames or (None,)):
                own = (
                    {(s.layer, s.rect) for s in placed.shapes}
                    if placed is not None
                    else None
                )
                # Number each frame's rows before filtering passives, as
                # place_rows/place_frames took them. Band matching still
                # uses only the rows of transistors and taps.
                indexed = [
                    (k, r.declaration)
                    for k, r in enumerate(
                        r
                        for r in native.rows
                        if placed is None or r.frame == placed.name
                    )
                    if not isinstance(r.declaration, PassiveRow)
                ]
                stacks.append(
                    (
                        [r for _, r in indexed],
                        shapes
                        if own is None
                        else [s for s in shapes if (s.layer, s.rect) in own],
                        native.bbox if placed is None else placed.envelope,
                        [k for k, _ in indexed],
                        None if placed is None else frame_index,
                    )
                )
            for cells, own_shapes, box, indices, frame_index in stacks:
                problems += techniques.undummied(
                    own_shapes,
                    box,
                    cells,
                    self._mosfets(),
                    indices=indices,
                    frame=frame_index,
                )
                problems += techniques.unmarked_sharing(
                    self.tech,
                    own_shapes,
                    box,
                    cells,
                    self._mosfets(),
                    indices=indices,
                    frame=frame_index,
                )
                problems += techniques.unbutted(
                    own_shapes,
                    box,
                    cells,
                    self._mosfets(),
                    indices=indices,
                    frame=frame_index,
                )
            if self._stated:
                # The blocks placed in the cell too: their metal over the
                # rows, or beside a column, is the cell's.
                drawn = (
                    list(_flat(self.cell, self.schematic, "", {}))
                    if self.cell.instances
                    else self.cell.shapes
                )
                cleared = [s for s in self._stated if isinstance(s, Cleared)]
                for cells, own_shapes, box, _, _ in stacks:
                    names = {r.name for r in cells}
                    problems += techniques.uncleared_rows(
                        own_shapes,
                        box,
                        cells,
                        [s for s in cleared if s.rows[0] in names],
                        self._mosfets(),
                        self.tech.conductors,
                        drawn,
                    )
                problems += techniques.unshielded_columns(
                    self.tech,
                    [s for s in drawn if not s.relaxed_strip],
                    self.cell.pins,
                    [s for s in self._stated if isinstance(s, Shielded)],
                )
        # Spacings, stated or kept by the routing lowering (Design.spacing),
        # on native rows or not, with the placed blocks' metal.
        spaced = [s for s in self._stated if isinstance(s, Spaced)]
        if spaced:
            drawn = (
                list(_flat(self.cell, self.schematic, "", {}))
                if self.cell.instances
                else self.cell.shapes
            )
            problems += techniques.unspaced_nets(self.tech, drawn, spaced)
        # Widths, stated or drawn by the routing lowering (Design.width).
        widened = [s for s in self._stated if isinstance(s, Widened)]
        if widened:
            problems += techniques.narrow_wires(self.tech, self.cell.shapes, widened)
        # The same metal over matched devices' gates, stated or kept by
        # the routing lowering (Design.same_metal), with the placed
        # blocks' metal.
        covered = [s for s in self._stated if isinstance(s, SameMetal)]
        if covered:
            drawn = (
                list(_flat(self.cell, self.schematic, "", {}))
                if self.cell.instances
                else self.cell.shapes
            )
            problems += techniques.covered_gates(
                self.cell.shapes, drawn, covered, self._mosfets()
            )
        # The dummy switches that the schematic states, each beside its
        # switch, whatever drew them.
        switches = [
            intent.dummy_switch
            for intent in self.schematic.module.netlist.intents
            if intent.HasField("dummy_switch")
        ]
        if switches:
            problems += techniques.stray_dummy_switches(
                self.cell.shapes, switches, self._mosfets()
            )
        if not problems:
            flat = list(_flattened(self.cell, self.schematic, "", {}))
            shapes = [s for s in flat if isinstance(s, Shape)]
            placed = [p for p in flat if isinstance(p, PlacedPin)]
            problems += [p.message for p in connectivity.check(shapes, self.tech)]
            problems += [
                p.message
                for p in connectivity.floating(
                    shapes, self.tech, self.cell.pins, placed
                )
            ]
            problems += [p.message for p in connectivity.notches(shapes, self.tech)]
        if problems:
            description = self.describe()
            raise LayoutError(
                f"{name}:\n  "
                + "\n  ".join(problems)
                + (f"\n\nRows:\n{description}" if description else "")
            )
        for device in self._named_dummies():
            self.cell.dummy(device)
        # What the block states keeps single cuts, and the cuts of the vias
        # that it names, which the redundant cuts' check reads in the cell.
        self.cell.single_cuts = [
            SingleCutsStatement(s.nets, s.why, s.at) for s in self.single_cuts()
        ]
        # The guard rings, as the rows finally stand, which the guard rings'
        # check reads in the cell.
        self.cell.guard_rings = (
            _guard_rings(self._native_rows) if self._native_rows is not None else []
        )
        # The tap rows and the transistor rows, as the rows finally stand,
        # which the source's distance to its taps' check draws again.
        self.cell.tap_rows = (
            _tap_rows(self.tech, self._native_rows)
            if self._native_rows is not None
            else []
        )
        self.cell.transistor_rows = (
            _transistor_rows(self._native_rows) if self._native_rows is not None else []
        )
        self.cell.least_widths = [
            RelaxationStatement(s.nets, s.layers, s.why)
            for s in self._stated
            if isinstance(s, LeastWidths)
        ]
        # The matched devices whose cuts keep their layers' own least
        # enclosures, which the matched cuts' check reads in the cell.
        self.cell.no_matched_enclosures = [
            NoMatchedEnclosuresStatement(s.devices, s.why)
            for s in self.no_matched_enclosures()
        ]
        # The matched groups over whose gates the layout allows other nets'
        # conductors, which the matching test reports with the group.
        self.cell.allow_unrelated_conductors = [
            AllowUnrelatedStatement(s.members, s.why) for s in self.allowed_unrelated()
        ]
        self.cell.no_end_pads = [
            RelaxationStatement(s.nets, s.layers, s.why)
            for s in self._stated
            if isinstance(s, NoEndPads)
        ]
        # The rows' figures that the block keeps at the PDK's least, which
        # the sign-off table names.
        self.cell.least_rows = [
            RelaxationStatement(s.nets, s.layers, s.why)
            for s in self._stated
            if isinstance(s, LeastSpaces) and {"poly", "diff"} & set(s.layers)
        ]
        self.cell.named_cuts = list(self._named_cuts)
        self.cell.freeze()
        return self.cell

    def _relax(self) -> None:
        """G13's finishing of the cell, on a PDK whose descriptor gives its
        figure (decisions/layout_library.md, "A finished cell draws G13's
        wider metal lines and cut end pads by default ..."): its own
        least-width metal lines widened where the cell, with its
        children, has room (`relaxed_rules.widen_lines`), then the relaxed
        enclosures of its cuts and end pads at the ends of narrow lines at
        them, each with the same-net fill that closes the notches that they
        would leave (`relaxed_rules.end_pads`), then its own gates' longer
        end caps (`relaxed_rules.end_caps`), and what G13's check finds of
        the finished cell (`relaxed_rules.room_findings`,
        `enclosure_findings` and `end_cap_findings`), each recorded in the
        cell.

        Its cuts are every cut that Ledare generated in it, the routing's
        vias and `via`'s stacks, and the rows' and the passives' contacts
        and taps, with each of its children's that its own metal lands
        on; a cut drawn with `add` is its author's."""
        images, pad_images = _finishing_images(self.schematic)
        matched = circuit_intents.matched_members(self.schematic.module)
        matched_uses: Counter[str] = Counter(
            net
            for device in self.schematic.module.netlist.devices
            if device.name in matched
            for net in _matched_nets(device)
        )
        # A rail shared by matched members is common geometry, not one
        # member's private route. Only private nets need an identical
        # image in another member before widening.
        matched_nets = {net for net, uses in matched_uses.items() if uses == 1}
        # Each matched group's private nets, by member, whose end pads
        # take fills alike or none.
        devices = {d.name: d for d in self.schematic.module.netlist.devices}
        matched_groups = [
            [
                {net for net in _matched_nets(device) if net in matched_nets}
                for member in intent.match.members
                if (device := devices.get(member)) is not None
            ]
            for intent in self.schematic.module.netlist.intents
            if intent.WhichOneof("kind") == "match"
        ]
        allowed = abutment.edge_shapes(
            self._meeting, self.cell.pins, self.schematic.edges
        )
        separations: dict[tuple[str, str, str], int] = {}
        for statement in self._stated:
            if not isinstance(statement, Spaced):
                continue
            for a in statement.a:
                for b in statement.b:
                    pair = sorted((a, b))
                    for layer in self.tech.metals[1:]:
                        key = (pair[0], pair[1], layer)
                        separations[key] = max(
                            separations.get(key, 0),
                            statement.times * self.tech.space(layer),
                        )
        keep_off = [
            relaxed_rules.KeepOff(gate)
            for statement in self._stated
            if isinstance(statement, SameMetal)
            for gates in techniques.gates(
                self.cell.shapes, statement, self._mosfets()
            ).values()
            for gate in gates
        ] + self._unrelated_metal_gates()
        widths = tuple(s for s in self._stated if isinstance(s, LeastWidths))
        pads = tuple(s for s in self._stated if isinstance(s, NoEndPads))
        unfilled = tuple(s for s in self._stated if isinstance(s, NoNotchFill))
        lines = relaxed_rules.least_width_lines(self.tech, self.cell.shapes)
        box = self.cell.bbox
        outcomes: list[relaxed_rules.WidthOutcome] = []
        spaces = tuple(s for s in self._stated if isinstance(s, LeastSpaces))
        self._relaxed_lines = relaxed_rules.widen_lines(
            self.cell,
            self.tech,
            list(_flat(self.cell, self.schematic, "", {})),
            abutting=self._abutting,
            allowed=allowed,
            net_images=images,
            matched_nets=matched_nets,
            separations=separations,
            keep_off=keep_off,
            least_widths=widths,
            outcomes=outcomes,
            least_spaces=spaces,
        )
        self.cell.g13_outcomes = [
            G13Outcome(outcome.line, outcome.reason) for outcome in outcomes
        ]
        # The end-pad guideline reads the completed line at a cut. Its pad
        # must account for the edge metal just added by the width pass.
        current = list(_flat(self.cell, self.schematic, "", {}))
        recorded = {
            (cut.layer, cut.net, cut.rect): cut
            for cut in self.cell.shapes
            if cut.source == cell_pb2.Shape.GENERATED and self.tech.is_cut(cut.layer)
        }
        # A parent's rail may meet a cut in a finished child. The parent
        # may add its own pad there; the child never measures or changes
        # in response to that parent connection.
        own_metal = [s for s in self.cell.shapes if s.layer in self.tech.metals]
        for cut in current:
            if (
                cut.source != cell_pb2.Shape.GENERATED
                or not self.tech.is_cut(cut.layer)
                or (cut.layer, cut.net, cut.rect) in recorded
            ):
                continue
            if any(
                metal.net == cut.net
                and metal.layer in self.tech.connects(cut.layer)
                and metal.rect.overlaps(cut.rect)
                for metal in own_metal
            ):
                recorded[(cut.layer, cut.net, cut.rect)] = cut
        # The relaxed enclosures of the cuts, by the same rounds, fills and
        # matching as the end pads, and before them, so that a pad widens
        # the landing as relaxed, which the end-pad guideline reads.
        enclosed = tuple(s for s in self._stated if isinstance(s, LeastEnclosures))
        current = list(_flat(self.cell, self.schematic, "", {}))

        def room_of(shapes: Sequence[Shape]) -> relaxed_rules.Room:
            return relaxed_rules.Room(
                self.tech,
                box,
                self.cell.pins,
                self._abutting,
                allowed,
                separations,
                keep_off,
                relaxed_rules.capacitor_spacing(self.tech, shapes),
                spaces,
            )

        enclosures = relaxed_rules.end_pads(
            self.tech,
            list(recorded.values()),
            current,
            room_of(current),
            net_images=pad_images,
            matched_groups=matched_groups,
            no_end_pads=enclosed,
            no_notch_fill=unfilled,
            candidates=relaxed_rules.enclosure_candidates_at_cut,
            stated_why=relaxed_rules.STATED_ENCLOSURES,
            keep_pins=True,
            match_pads=True,
        )
        # A fill that joins several pads is on each of their outcomes, and
        # drawn once.
        filled: set[Shape] = set()
        for outcome in enclosures:
            if outcome.pad is not None:
                pad = outcome.pad
                self._add_generated(pad.layer, pad.rect, pad.net, relaxed_strip=True)
            for fill in outcome.fills:
                if fill not in filled:
                    filled.add(fill)
                    self._add_generated(
                        fill.layer, fill.rect, fill.net, relaxed_strip=True
                    )
        current = list(_flat(self.cell, self.schematic, "", {}))
        self._end_pads = relaxed_rules.end_pads(
            self.tech,
            list(recorded.values()),
            current,
            room_of(current),
            net_images=pad_images,
            matched_groups=matched_groups,
            no_end_pads=pads,
            no_notch_fill=unfilled,
        )
        for outcome in self._end_pads:
            if outcome.pad is not None:
                pad = outcome.pad
                self._add_generated(pad.layer, pad.rect, pad.net, relaxed_strip=True)
            for fill in outcome.fills:
                if fill not in filled:
                    filled.add(fill)
                    self._add_generated(
                        fill.layer, fill.rect, fill.net, relaxed_strip=True
                    )

        def stated_why(
            line: Shape, statements: Sequence[NoEndPads | NoNotchFill]
        ) -> str:
            return next(
                (
                    s.why
                    for s in statements
                    if (not s.nets or line.net in s.nets)
                    and (not s.layers or line.layer in s.layers)
                ),
                "",
            )

        self.cell.end_pad_outcomes = [
            EndPadOutcome(
                outcome.cut,
                outcome.line.layer,
                outcome.pad is not None,
                "" if outcome.why == relaxed_rules.STATED_PADS else outcome.why,
                stated_why(outcome.line, pads)
                if outcome.why == relaxed_rules.STATED_PADS
                else stated_why(outcome.line, unfilled)
                if outcome.why == relaxed_rules.STATED_FILL
                else "",
            )
            for outcome in self._end_pads
        ]
        # The gates' end caps, the cell's own fingers', a matched group's
        # alike.
        capped = tuple(s for s in self._stated if isinstance(s, LeastEndCaps))
        gates = [
            shape
            for shape in self.cell.shapes
            if shape.layer == "poly"
            and shape.source == cell_pb2.Shape.GENERATED
            and not shape.relaxed_strip
        ]
        mosfets = self._mosfets()
        channels = fingers_lib.channels(self.cell.shapes, mosfets)
        matched_channels = [
            {
                channel
                for device, channel in channels
                if device in set(intent.match.members)
            }
            for intent in self.schematic.module.netlist.intents
            if intent.WhichOneof("kind") == "match"
        ]
        current = list(_flat(self.cell, self.schematic, "", {}))
        caps = relaxed_rules.end_caps(
            self.tech,
            gates,
            current,
            room_of(current),
            net_images=pad_images,
            matched=[c for c in matched_channels if c],
            least_end_caps=capped,
        )
        for cap in caps:
            if cap.strip is not None:
                strip = cap.strip
                self._add_generated(
                    strip.layer, strip.rect, strip.net, relaxed_strip=True
                )
        finished = list(_flat(self.cell, self.schematic, "", {}))
        self.cell.g13_lines = relaxed_rules.room_findings(
            self.tech,
            lines,
            self._relaxed_lines,
            outcomes,
            finished,
            relaxed_rules.Room(
                self.tech,
                box,
                self.cell.pins,
                self._abutting,
                allowed,
                separations,
                keep_off,
                relaxed_rules.capacitor_spacing(self.tech, finished),
                spaces,
            ),
            widths,
        )
        self.cell.g13_lines += relaxed_rules.enclosure_findings(
            self.tech,
            list(recorded.values()),
            finished,
            room_of(finished),
            enclosures,
            enclosed,
        )
        self.cell.g13_lines += relaxed_rules.end_cap_findings(
            self.tech, gates, finished, room_of(finished), caps, capped
        )
        # The spaces between nets of the finished cell, at the drawn space
        # but where a statement keeps the least.
        self.cell.g13_lines += relaxed_rules.space_findings(
            self.tech,
            _flat_by_instance(self.cell, self.schematic),
            room_of(finished),
        )

    def _unrelated_metal_gates(self) -> list[relaxed_rules.KeepOff]:
        """The gates of the cell's own transistors in a matched group that
        asks for no unrelated conductors (`NO_UNRELATED_CONDUCTORS`), each
        with its terminals' nets, which G13 adds no other net's metal over,
        so that it never spends the group's budget for it."""
        mosfets = self._mosfets()
        members = {
            member: mosfets[member]
            for intent in self.schematic.module.netlist.intents
            if intent.WhichOneof("kind") == "match"
            and circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS in intent.match.geometry
            for member in intent.match.members
            if member in mosfets
        }
        if not members:
            return []
        return [
            relaxed_rules.KeepOff(
                channel,
                frozenset(
                    (
                        members[device].d,
                        members[device].g,
                        members[device].s,
                        members[device].b,
                    )
                ),
            )
            for device, channel in fingers_lib.channels(self.cell.shapes, mosfets)
            if device in members
        ]

    def _unfound_names(self) -> list[str]:
        """The statements of single cuts at vias (`at`), of two cuts and of
        orders that name a routing object that no lowering's graph held, as
        a picture edit that renames it leaves it, or an order stated after
        the lowerings that held its objects, each a problem; or each that
        names vias or orders, where no lowering drew: a layout drawn
        directly has no routing objects to name."""
        problems = []
        for ordered in (s for s in self._stated if isinstance(s, Ordered)):
            if ordered not in self._orders_found:
                problems.append(
                    f"{ordered}: no routing lowering of the layout held both "
                    "objects that it names when it was stated: name them as the "
                    "routing names them, and state it before the lowering that "
                    "draws them"
                )
        for statement in self.single_cuts():
            if not statement.at:
                continue
            if not self._lowerings:
                problems.append(
                    f"{statement} names vias, but the layout lowers no routing, "
                    "whose vias at names: a layout drawn directly states its "
                    "nets' single cuts whole"
                )
                continue
            missing = [v for v in statement.at if v not in self._vias_found]
            if missing:
                problems.append(
                    f"{statement}: {' and '.join(missing)} "
                    f"{'is' if len(missing) == 1 else 'are'} no routing object "
                    "of the layout: name the vias as its routing names them, "
                    "and again after an edit renames them"
                )
        for two in (s for s in self._stated if isinstance(s, TwoCuts)):
            missing = [v for v in two.at if v not in self._vias_found]
            if missing:
                problems.append(
                    f"{two}: {' and '.join(missing)} "
                    f"{'is' if len(missing) == 1 else 'are'} no via of the layout's "
                    "routing: name the vias as its routing names them, and again "
                    "after an edit renames them"
                )
        return problems

    def _named_dummies(self) -> list[circuit_pb2.Device]:
        """The dummies that the rows drew, each named `dummy1`, `dummy2`,
        ..., in turn, with the numbers that the module's devices and
        instances don't have as names."""
        netlist = self.schematic.module.netlist
        taken = {d.name for d in netlist.devices} | {i.name for i in netlist.instances}
        numbers = (k for k in itertools.count(1) if f"dummy{k}" not in taken)
        return [
            circuit_pb2.Device(name=f"dummy{next(numbers)}", mosfet=mosfet)
            for mosfet in self._dummies
        ]

    def _short_of_edges(self) -> list[str]:
        """The wires that routing ended at the cell's edge but that no
        longer reach it: something drawn after the routing extends the
        cell, which the lowering couldn't see."""
        box = self.cell.bbox
        problems: list[str] = []
        for name, side, shape in self._to_edges:
            r = shape.rect
            axis, reached, edge = {
                "top": ("y", r.y1, box.y1),
                "bottom": ("y", r.y0, box.y0),
                "left": ("x", r.x0, box.x0),
                "right": ("x", r.x1, box.x1),
            }[side]
            if reached != edge:
                problems.append(
                    f"{name} ({shape.layer}, {shape.net}) was routed to the cell's "
                    f"{side} edge, at {axis} = {reached / 1000:g} um, but the cell "
                    f"now ends at {axis} = {edge / 1000:g} um: draw what extends it "
                    "before the routing"
                )
        return problems

    def _off_grid(self) -> list[str]:
        """The cell's shapes, pins and placements that are off the PDK's
        manufacturing grid, which not every PDK's DRC deck checks. The cells
        placed in it are checked when they are finished; turning them by
        quarters and mirroring them keeps them on the grid."""
        grid = self.tech.grid

        def off(*values: int) -> bool:
            return any(value % grid for value in values)

        found = [
            f"{shape.layer} {shape.rect} ({shape.net})"
            for shape in self.cell.shapes
            if off(shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1)
        ]
        found += [
            f"pin {pin.net} at {pin.layer} {pin.rect}"
            for pin in self.cell.pins
            if off(pin.rect.x0, pin.rect.y0, pin.rect.x1, pin.rect.y1)
        ]
        found += [
            f"{i.name} at ({i.transform.x / 1000:g}, {i.transform.y / 1000:g}) um"
            for i in self.cell.instances
            if off(i.transform.x, i.transform.y)
        ]
        if not found:
            return []
        more = f"; and {len(found) - 4} more" if len(found) > 4 else ""
        return [f"off the {grid} nm grid: {'; '.join(found[:4])}{more}"]


def _fingers(device: circuit_pb2.Device) -> int:
    """How many fingers of `device` a layout draws; for a resistor or
    capacitor, its multiplier (a strip or plate each)."""
    kind = circuit_devices.which(device)
    match kind:
        case "mosfet":
            return device.mosfet.fingers * device.mosfet.multiplier
        case "pdk_resistor":
            return device.pdk_resistor.multiplier
        case "pdk_capacitor":
            return device.pdk_capacitor.multiplier
        case (
            "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return 1
        case _:
            assert_never(kind)


def _transistor_or_resistor(kind: circuit_devices.Kind | None) -> bool:
    """Whether a device of `kind` is a transistor or a resistor, whose cuts
    the rows and the resistors enclose as the PDK asks for a matched
    device's."""
    match kind:
        case "mosfet" | "pdk_resistor":
            return True
        case (
            "pdk_capacitor"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return False
        case _:
            assert_never(kind)


def _nearer(areas: Sequence[Rect], space: int) -> bool:
    """Whether two of `areas` stand nearer each other than `space` nm."""
    for k, a in enumerate(areas):
        for b in areas[k + 1 :]:
            dx = max(0, b.x0 - a.x1, a.x0 - b.x1)
            dy = max(0, b.y0 - a.y1, a.y0 - b.y1)
            if dx * dx + dy * dy < space * space:
                return True
    return False


def _fill_sensitive(kind: circuit_devices.Kind | None) -> bool:
    """Whether a device of `kind` may be a member of a fill exclusion's
    area: a resistor or a capacitor."""
    match kind:
        case "pdk_resistor" | "pdk_capacitor":
            return True
        case (
            "mosfet"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return False
        case _:
            assert_never(kind)


def _finishing_images(schematic: Block) -> tuple[dict[str, str], dict[str, str]]:
    """The mirror image of each net of ``schematic`` that has one
    (`symmetry.partial`), none where its symmetry is no symmetry; and those
    by which the finishing pairs pads and caps as mirror images: none where
    the module states no symmetric or mirrored pairs, as it claims no
    symmetry, and two of its pads may stand mirrored about the cell's
    centre line by coincidence."""
    modules = {m.name: m for m in schematic.package.modules}
    module = schematic.module
    try:
        images = symmetry.partial(modules, module.name)
        stated = symmetry.pairs(module) or symmetry.mirrored(module)
    except symmetry.SymmetryError:
        return {}, {}
    return images, images if stated else {}


def _matched_nets(device: circuit_pb2.Device) -> tuple[str, ...]:
    """The nets of `device` that a matched member's routing may take
    alone: a transistor's drain, gate and source, a resistor's ends; none
    of another device."""
    kind = circuit_devices.which(device)
    match kind:
        case "mosfet":
            return (device.mosfet.d, device.mosfet.g, device.mosfet.s)
        case "pdk_resistor":
            return (device.pdk_resistor.a, device.pdk_resistor.b)
        case (
            "pdk_capacitor"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return ()
        case _:
            assert_never(kind)


class Devices:
    """Resistors, capacitors or diodes of the schematic as drawn, where they
    are.

    Move them with `move`, `orient` or `place` until the layout is finished,
    which adds their shapes to the cell; `terminal` gives the shape of a
    terminal where it is, to route to.
    """

    def __init__(self, drawing: passives.Drawing, cell: Cell) -> None:
        self.drawing = drawing
        self.transform = Transform()
        self._cell = cell

    def _check_open(self) -> None:
        if self._cell.frozen:
            raise LayoutError(f"{self._cell.name} is finished and can't change")

    def move(self, dx: int, dy: int) -> Devices:
        """Moves the devices by (dx, dy)."""
        self._check_open()
        t = self.transform
        self.transform = Transform(t.x + dx, t.y + dy, t.rotation, t.mirror)
        return self

    def orient(self, rotation: int = 0, mirror: bool = False) -> Devices:
        """Turns the devices about their drawing's origin: mirrored about the
        x axis if `mirror`, then rotated by `rotation` degrees, keeping their
        position."""
        self._check_open()
        if rotation % 180 and not self.drawing.turnable:
            raise LayoutError(
                "turning a capacitor that isn't square by a quarter would swap "
                "its width and length, as Magic extracts them"
            )
        t = self.transform
        self.transform = Transform(t.x, t.y, rotation, mirror)
        return self

    def place(
        self,
        *,
        left: int | None = None,
        right: int | None = None,
        bottom: int | None = None,
        top: int | None = None,
    ) -> Devices:
        """Moves the devices so that their bounding box's edges are where
        given."""
        box = self.bbox
        dx = dy = 0
        if left is not None:
            dx = left - box.x0
        elif right is not None:
            dx = right - box.x1
        if bottom is not None:
            dy = bottom - box.y0
        elif top is not None:
            dy = top - box.y1
        return self.move(dx, dy)

    @property
    def bbox(self) -> Rect:
        return self.transform.rect(self.drawing.bbox)

    @property
    def clearance(self) -> int:
        """How far other devices' shapes must stay from the bounding box."""
        return self.drawing.clearance

    @property
    def shapes(self) -> list[Shape]:
        return [s.transformed(self.transform) for s in self.drawing.shapes]

    def terminal(self, device: str, terminal: str) -> Shape:
        """The shape of `terminal` ("a", "b" or "body") of `device`, where it
        is. A device's strips or plates share it."""
        found = {
            t.shape.transformed(self.transform)
            for t in self.drawing.terminals
            if t.device == device and t.name == terminal
        }
        if len(found) != 1:
            raise LayoutError(
                f"{device} has {len(found)} shapes of terminal {terminal!r} here"
            )
        return found.pop()


class Trunk:
    """A wire of `net` that `Layout.connect` drew across the placed
    blocks, with its vias to their pins. Its height, `y`, is final once
    read: reading it ends the run of connect calls whose later calls may
    still move the wire (`Layout.connect`)."""

    def __init__(
        self,
        layout: Layout,
        net: str,
        shapes_at: Callable[[int], list[Shape]],
        at_zero: list[Shape],
        low: int,
        high: int,
        holds: list[tuple[str, int, int]],
    ) -> None:
        self.net = net
        self._layout = layout
        # The wire and its vias at a height, the wire first; at y = 0.
        self._shapes_at = shapes_at
        self.at_zero = at_zero
        # The heights at which all its pins hold its vias, and each pin's
        # (which pin, lowest, highest), which connect's refusals name.
        self.low = low
        self.high = high
        self.holds = holds
        # Where it stands: its height, the shapes that it drew in the cell
        # and its pin, if it is a port's.
        self._y = 0
        self._drawn: list[Shape] = []
        self._pin: Pin | None = None

    @property
    def y(self) -> int:
        """The wire's height, its centre line's y. Reading it ends the
        run that the wire is of, if it hasn't ended."""
        if self in self._layout._run:
            self._layout._end_run()
        return self._y


def _draws(cell: Cell, layer: str, seen: dict[int, bool] | None = None) -> bool:
    """Whether `cell` or a cell placed in it, at any depth, draws a shape
    on `layer`, each cell looked at once."""
    seen = {} if seen is None else seen
    key = id(cell)
    if key not in seen:
        seen[key] = any(s.layer == layer for s in cell.shapes) or any(
            _draws(i.cell, layer, seen) for i in cell.instances
        )
    return seen[key]


def _flat(
    cell: Cell, block: Block, prefix: str, outer: Mapping[str, str]
) -> Iterator[Shape]:
    """The shapes of `cell` and of the cells placed in it, where they are in
    `cell`, with nets named as in the top cell: a block's ports by the nets
    they are connected to, its other nets by their path ("X1/n3")."""
    for item in _flattened(cell, block, prefix, outer):
        if isinstance(item, Shape):
            yield item


def _flattened(
    cell: Cell, block: Block, prefix: str, outer: Mapping[str, str]
) -> Iterator[Shape | PlacedPin]:
    """`_flat`'s shapes, and the pins of the cells placed in `cell`, at any
    depth, where they are in it and named as `_flat` names their nets."""

    def name(net: str) -> str:
        return outer.get(net, prefix + net) if net else ""

    for shape in cell.shapes:
        yield Shape(
            shape.layer,
            shape.rect,
            name(shape.net),
            shape.source,
            shape.relaxed_strip,
        )
    if prefix:
        for pin in cell.pins:
            yield PlacedPin(
                prefix[:-1],
                pin.net,
                Pin(name(pin.net), pin.layer, pin.rect),
                cell.external is not None,
            )
    if cell.external is not None:
        for pin in cell.pins:
            yield Shape(pin.layer, pin.rect, name(pin.net))
    connections = {
        i.name: {c.port: name(c.net) for c in i.connections}
        for i in block.module.netlist.instances
    }
    for instance in cell.instances:
        child = block.instance(instance.name)
        for item in _flattened(
            instance.cell,
            child,
            f"{prefix}{instance.name}/",
            connections[instance.name],
        ):
            yield item.transformed(instance.transform)


def _flat_by_instance(cell: Cell, block: Block) -> list[tuple[str, Shape]]:
    """`_flat`'s shapes of `cell`, each with the instance of `cell` that it
    is in ("" for the cell's own), so that a check of pairs across them
    can leave a child's own pairs to that child's."""
    found: list[tuple[str, Shape]] = [("", shape) for shape in cell.shapes]
    connections = {
        i.name: {c.port: c.net for c in i.connections}
        for i in block.module.netlist.instances
    }
    for instance in cell.instances:
        child = block.instance(instance.name)
        for shape in _flat(
            instance.cell, child, f"{instance.name}/", connections[instance.name]
        ):
            found.append((instance.name, shape.transformed(instance.transform)))
    return found


def _placed_shapes(instance: Instance) -> list[Shape]:
    """The shapes of `instance`'s cell and of the cells in it, where they
    are in the cell `instance` is in."""
    return [s.transformed(instance.transform) for _, s in instance.cell.flat()]


def _polygons(rects: list[Rect]) -> list[int]:
    """For each of `rects`, the index of the first of those that it is
    joined to by touching ones: which polygon of their union it is in."""
    parent = list(range(len(rects)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, a in enumerate(rects):
        for j in range(i):
            if a.touches(rects[j]):
                parent[max(find(i), find(j))] = min(find(i), find(j))
    return [find(i) for i in range(len(rects))]


class LayoutGenerator(Generic[P]):
    """A layout generator: a function from parameters and a PDK to a layout.

    Generators are pure, so layouts are cached by parameters and PDK: by the
    `Pdk` object itself, not its name, so that a copy of a descriptor with
    another figure, as a test draws with, is a PDK of its own, whose cells
    its own rules draw, and never shares a cell with the descriptor that it
    copies. `pdk.load` gives one object a name.
    """

    def __init__(
        self,
        name: str,
        schematic: Generator[P],
        build: Callable[[P, Layout], None],
    ) -> None:
        self.name = name
        self.schematic = schematic
        self._build = build
        # By the parameters and the Pdk's identity (a Pdk compares and
        # hashes by its descriptor, a message, which hashes not at all), the
        # entry holding the Pdk so that its id stays its own.
        self._cache: dict[tuple[bytes, int], tuple[Pdk, Cell]] = {}

    def __call__(self, parameters: P, pdk: Pdk) -> Cell:
        key = (parameters.SerializeToString(deterministic=True), id(pdk))
        entry = self._cache.get(key)
        if entry is None:
            entry = (pdk, self.draw(parameters, pdk).cell)
            self._cache[key] = entry
        return entry[1]

    def draw(self, parameters: P, pdk: Pdk) -> Layout:
        """The layout drawn afresh, without the cache, and finished: its
        cell, what it drew of each device (`drawn`) and its rows'
        description (`describe`), for tests of what was drawn (see
        golden.py). The blocks it places come from their generators'
        caches.

        The parameters state where the block's pins stand in their one
        top-level repeated `ledare.EdgePin` field, if any, which the
        framework finds by its type: it refuses a message with two. Set,
        the field must be given to `Layout.pins_at`, so that a layout that
        doesn't place pins where parameters state them refuses them rather
        than ignoring them. Such a field in a nested message, such as a
        child block's parameters, is the child's, which drawing the child
        checks.

        The parameters state the nets whose connections keep single cuts
        in their one top-level repeated `ledare.SingleCuts` field, if any,
        which the framework finds by its type and states before the layout
        draws (`parameters_single_cuts`), so that each variant states what
        it needs (decisions/layout_library.md, "A block's parameters state
        its single cuts, ..."), and the matched devices whose cuts keep
        their layers' own least enclosures in their one top-level repeated
        `ledare.NoMatchedEnclosures` field, if any, alike
        (`parameters_no_matched_enclosures`)."""
        pins = _stated_field(
            parameters,
            EdgePin,
            lambda count, fields: (
                f"{self.name}: the parameters have {count} fields of stated "
                f"pins ({fields}): a block states where its pins stand "
                "in one top-level repeated ledare.EdgePin field"
            ),
        )
        layout = Layout(self.schematic(parameters, pdk), pdk)
        layout.state(
            *parameters_single_cuts(parameters),
            *parameters_no_matched_enclosures(parameters),
        )
        try:
            self._build(parameters, layout)
        except (CellError, TechError) as error:
            raise LayoutError(f"{self.name}: {error}") from error
        stated = list(getattr(parameters, pins)) if pins is not None else []
        if stated and layout._pins_stated != stated:
            ports = ", ".join(pin.port for pin in stated)
            raise LayoutError(
                f"{self.name}: the parameters state where the pins of {ports} "
                f"stand ({pins}), but the layout doesn't give them to "
                "Layout.pins_at, so nothing puts the pins there: draw the block "
                "with a layout that places its pins where they are stated"
            )
        layout.finish()
        return layout


def _cut_axis(cuts: int, along: str | None) -> str:
    """The axis along which `cuts` cuts of a direct drawing's via stand,
    `along` or x: a LayoutError for fewer than one cut, an axis given with
    one cut, which has none, or an axis that is neither x nor y."""
    if isinstance(cuts, bool) or not isinstance(cuts, int) or cuts < 1:
        raise LayoutError(f"cuts={cuts!r}: draw one cut or more")
    if along is not None and cuts < 2:
        raise LayoutError(f"along={along!r} stands cuts in a row: give cuts=2 or more")
    if along is None:
        return "x"
    if along not in ("x", "y"):
        raise LayoutError(f"along={along!r}: cuts stand along x or y")
    return along


def parameters_single_cuts(params: Message) -> tuple[SingleCuts, ...]:
    """The statements of nets that keep single cuts that `params`, a
    block's parameters, hold in their one top-level repeated
    `ledare.SingleCuts` field, for `Layout.state`, as a layout generator
    states them before it draws: none where the message has no such field
    or leaves it empty. A LayoutError for a message with two such fields,
    or a statement that names no net, gives no reason or names a via
    twice."""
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


def parameters_no_matched_enclosures(
    params: Message,
) -> tuple[NoMatchedEnclosures, ...]:
    """The statements of matched devices whose cuts keep their layers' own
    least enclosures that `params`, a block's parameters, hold in their one
    top-level repeated `ledare.NoMatchedEnclosures` field, for `Layout.state`,
    as a layout generator states them before it draws, as it states
    `parameters_single_cuts`: none where the message has no such field or
    leaves it empty. A LayoutError for a message with two such fields, or a
    statement that gives no reason."""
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


def layout(
    *, schematic: Generator[P]
) -> Callable[[Callable[[P, Layout], None]], LayoutGenerator[P]]:
    """Declares the layout generator of the block `schematic` builds."""

    def decorator(function: Callable[[P, Layout], None]) -> LayoutGenerator[P]:
        name = getattr(function, "__name__", "layout")
        return LayoutGenerator(name, schematic, function)

    return decorator


def _copied(pin: EdgePin) -> EdgePin:
    """A copy of `pin`, which a caller's later change leaves alone."""
    copy = EdgePin()
    copy.CopyFrom(pin)
    return copy
