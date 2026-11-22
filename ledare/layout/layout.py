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
  terminal bindings for the routing on placed terminals
  (see docs/layout.md, "Rows"); `place_frames`, several such frames of
  rows side by side, aligned at their top or bottom rows or at named rows'
  rails, the gaps between them as between rows; and `state`, the
  techniques of that routing (a net's columns shielded, rows kept clear),
  which `finish` checks from the drawn cell.
* `instance`, `side_by_side` and `connect`: the cells of the blocks the
  schematic instantiates, as their own layouts drew them from their own
  parameters, which the layout is given as data (`Layout.children`; see
  child_cells.py), placed side by side, and wires joining their pins by net
  on "m4".
* `resistors` and `capacitor`: the schematic's PDK resistors and MIM
  capacitors (see ledare/layout/devices/passives.py), placed with the
  result's `move`, `orient` or `place`, or a capacitor a unit at a time with
  `capacitor_unit`; `column` for a port's pin over the height of the cell,
  and `route` and `wire` to join terminals to it.
* `add`, `via` and `pin`: shapes on the PDK's layers, by Ledare's layer
  names, for anything else; `substrate_tap` for blocks without
  transistors.
* `exclude_fill`: that the area of some of the schematic's resistors,
  capacitors or blocks is fill-sensitive, with why, over which `finish`
  keeps the foundry's fill out (see ledare/layout/fill/fill_exclusion.py),
  as it does over every MIM capacitor's bottom plate.
* `abut` and `pins_at`: that the cell is drawn to abut its neighbours,
  keeping its shapes their margins (half their spacing, or more for those
  that need more space) from those edges but for the pins and rails that
  meet a neighbour's (see ledare/layout/abutment.py), and where its pins
  stand along their edges, as its parameters state.

Sizes come from the schematic, and every shape has the net it belongs to,
so `finish` checks the connections (shorts, opens and floating
conductors, by net name; see ledare/layout/connectivity.py) before DRC
and LVS run, and the pins (see ledare/layout/pinning.py): that each
reaches the edge where the schematic says that a parent joins its port,
and stands along it where `pins_at` states; and that each row has the
dummies at its ends that it states, and the routing the techniques that
`state` states (see ledare/layout/techniques.py). A finished layout is
a `Cell` named after the schematic's module, with the cells of the blocks
it instantiates placed in it, and the dummy transistors that its rows draw
at their ends, which the schematic doesn't have, reported in it
(`Cell.dummies`), for LVS and the checks that compare its devices with the
schematic's.

Block code may import this module and the public `ledare.layout.routing`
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

See docs/layout.md.
"""

from __future__ import annotations

import itertools
import operator
from collections import Counter
from collections.abc import Callable, Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import Generic, TypeVar, assert_never

from google.protobuf.message import Message

from ledare import units
from ledare.circuit import circuit_pb2, symmetry
from ledare.circuit import devices as circuit_devices
from ledare.circuit import intents as circuit_intents
from ledare.layout import (
    _core,
    abutment,
    cell_pb2,
    connectivity,
    geometry,
    intervening_rows,
    latchup,
    pinning,
    relaxed_rules,
    techniques,
)
from ledare.layout import fingers as fingers_lib
from ledare.layout import subcells as subcells_lib
from ledare.layout.cell import (
    AllowUnrelatedStatement,
    Cell,
    CellError,
    EndPadOutcome,
    G13Outcome,
    GapsAlikeStatement,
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
    TurnedDeviceRecord,
    from_library,
)
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.choices import Choices
from ledare.layout.connectivity import PlacedPin
from ledare.layout.devices import mos, passives, primitives
from ledare.layout.errors import LayoutError
from ledare.layout.fill import fill_exclusion
from ledare.layout.geometry import Rect, Transform
from ledare.layout.geometry import covered as rects_cover
from ledare.layout.rows import declarations_pb2 as rows_declarations_pb2
from ledare.layout.rows import from_message as rows_from_message
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.rows import native as native_rows
from ledare.layout.rows import placement_pb2 as rows_placement_pb2
from ledare.layout.rows.declarations import (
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
from ledare.layout.rows.native import (
    Align,
    AtLeast,
    Capacitors,
    Frame,
    Gap,
    Instances,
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
from ledare.layout.spacing import Obstacle as _Obstacle
from ledare.layout.spacing import clearance as _clearance
from ledare.layout.spacing import obstacles_of as _obstacles
from ledare.layout.spacing import plate_obstacles as _plate_obstacles
from ledare.layout.spacing import plate_problems as _plate_problems
from ledare.layout.spacing import wide_stub_problems as _wide_stub_problems
from ledare.layout.statements import generated_problem as _generated_problem
from ledare.layout.statements import mosfets as _mosfets
from ledare.layout.statements import single_nets as _single_nets
from ledare.layout.statements import single_vias as _single_vias
from ledare.layout.stick.frontend import part_pb2
from ledare.layout.tech import Tech, TechError
from ledare.layout.techniques import (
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
)
from ledare.parameters_pb2 import EdgePin
from ledare.parameters_pb2 import (
    NoMatchedEnclosures as ParametersNoMatchedEnclosures,
)
from ledare.parameters_pb2 import SingleCuts as ParametersSingleCuts
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator, SchematicError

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
    "Alike",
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
    "Sided",
    "Spaced",
    "Stated",
    "Widened",
    "clear",
    "alike",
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
    "side",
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


def alike(*gaps: tuple[str, str], why: str) -> Alike:
    """A statement for `Layout.state`: the gaps between native rows
    `gaps` held equal, each named by the row above it and the row below
    it, two adjacent rows of one frame, for `why`, as the drawing step
    states it of the gaps that a stick diagram's symmetry statements keep
    each other's images. A LayoutError if it names fewer than two gaps, or one twice, or
    gives no reason."""
    return _written(Alike(tuple(gaps), why))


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
    objects, a diagram's as docs/stick_format.md, "Names", gives them: the
    lowering makes room for a second cut at every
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
    too large or that pins what it chose: each room that a lowering took,
    which it reports with its vias and its way (`Layout.lowered_choices`,
    `RoomTaken`), as routing/pins.py's `pinning` states it. Mirror images,
    and a crossing's coupled vias, are named together along one axis;
    `single_cuts` states one cut, with its reason. A LayoutError if it
    names no via, a via twice, or another axis."""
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
    objects of the routing, by name (a diagram's as docs/stick_format.md,
    "Names", gives them, or a native row's object), `first`
    "left of", "right of", "below" or "above" `second`, on `layers` (a layer,
    or layers; every layer by default): the exact value of an order that a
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
    decisions/routing.md, "A pad's side is stated by `side`,
    ..."). The lowering of the graph that holds `via` holds it in its decide
    and draw passes and its builds of a room, in place of that choice,
    whether or not the room brings the pad near; it refuses an item that
    neither the graph nor the native rows hold, a via with no pad, or an
    item with no shape, on `layer`, a `shape` of a node or a segment, and,
    of an object's or "existing geometry"'s shapes, none named where it
    holds several or a place past them. A LayoutError for another relation,
    a via named as its own item, a `shape` that isn't a whole number from 0,
    or a side of the same via, layer, item and shape stated already
    otherwise."""
    return _written(Sided(via, other, relation, layer, shape))


def allow_unrelated_conductors(*members: str, why: str) -> AllowUnrelatedConductors:
    """A statement for `Layout.state`, before the routing is lowered: the
    matched group of devices `members`, all its members, that asks for no
    unrelated conductors (GF180MCU's MP.10), over whose gates the layout
    allows other nets' conductors, for `why`, a reason, which the sign-off
    table names on the matching line: the routing lowering doesn't keep
    other nets' routing off their gates, as it keeps it off the gates of
    every other such group, within MP.10's 1 % of each member's gate area
    (decisions/routing.md, "The lowering keeps other nets' routing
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
    at: str | Sequence[str] = (),
) -> NoEndPads:
    """State why these nets or layers omit G13 route end pads, and the
    room that the routing lowering keeps for them; with `at`, only the
    cuts of the routing's vias that it names, by name, as `single_cuts`
    names them (decisions/routing.md, "The lowering keeps the
    room of the end pad ...")."""
    on, metals = techniques.relaxation_scope(nets, layers)
    return _written(NoEndPads(on, metals, why, techniques.no_end_pad_vias(at)))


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


def _gaps_alike(
    native: NativeRows | None, stated: Sequence[Stated]
) -> list[GapsAlikeStatement]:
    """Each statement of `stated` that gaps between the rows are held equal
    (`Alike`), each gap with its width as drawn: measured between its two
    rows' envelopes as `native`'s rows stand, the rows that the cell holds
    (`finish` gives `layout.native_rows`, placed again where the lowering
    put them), not the statement's or the solve's value, so that the
    sign-off table's line checks what the placement drew."""
    if native is None:
        return []
    rows = {r.declaration.name: r for r in native.rows}
    return [
        GapsAlikeStatement(
            tuple(
                (u, v, rows[u].envelope.y0 - rows[v].envelope.y1)
                for u, v in statement.gaps
            ),
            statement.why,
        )
        for statement in stated
        if isinstance(statement, Alike)
    ]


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
    many routing lowerings drew in it; "" if they can. The crate
    `statements`' (state.rs's `state_problem`), through `_core`."""
    rows = (
        None
        if native is None
        else [
            (r.declaration.name, r.frame, techniques.row_kind(r.declaration))
            for r in native.rows
        ]
    )
    return _core.state_problem(
        schematic.package,
        schematic.module,
        tech._core,
        frozen,
        rows,
        bare,
        before,
        lowerings,
        statements,
    )


@dataclass(frozen=True)
class _RowCell:
    """A cell that a row of cells, ``row``, placed (`Layout.place_rows`'s
    `instances`), as its instance ``name`` holds it unmoved: its shapes at
    every depth, with the layout's nets as `_flat` names them, and its
    box, each in the cell's own coordinates, which a snapshot places
    where the rows placed again put the instance (`Snapshot._moved`)."""

    name: str
    row: str
    shapes: tuple[Shape, ...]
    bbox: Rect


# Why a subcell stands alone in its row, in the rows' crate's words
# (`instances::ALONE`).
_SUBCELL_ALONE = (
    "stands among other cells of the row: a subcell stands alone in its row, as "
    "its call is its row's whole pattern, so that its axis stands on the row's"
)


@dataclass(frozen=True)
class _Again:
    """What placing a layout's native rows again needs beside the rows, as
    `place_rows` or `place_frames` took it: the schematic's module, whose
    devices the rows draw, and the layout's statements, which the
    placement's inputs read (`rows.inputs`); whether the cell is finished,
    and whether nothing but the rows is drawn in it, as placing them again
    needs; and how many shapes they drew in it. Where rows of cells place
    the schematic's instances, the Libraries of their cells (``cells``) and
    the modules below the schematic's (``children``), which the request
    carries, and the cells as placed (``row_cells``), whose shapes a
    snapshot moves with the rows; and the meets between rows of cells
    (``meets``) and the groups of their instances whose fill exclusions
    merge (``fill_groups``), which a stick diagram's declarations state and
    the request carries, so that the rows placed again meet as they did and
    stand as near; and the subcells of a stick diagram that its rows of
    cells place (``subcells``), which the request carries too, so that the
    rows placed again place them again."""

    name: str
    tech: Tech
    module: circuit_pb2.Module
    stated: tuple[Stated, ...]
    frozen: bool
    alone: bool
    count: int
    cells: tuple[cell_pb2.Library, ...] = ()
    children: tuple[circuit_pb2.Module, ...] = ()
    row_cells: tuple[_RowCell, ...] = ()
    meets: tuple[rows_declarations_pb2.Meet, ...] = ()
    fill_groups: tuple[rows_declarations_pb2.FillGroup, ...] = ()
    subcells: tuple[rows_placement_pb2.Subcell, ...] = ()

    def placed_at(
        self,
        *,
        rows: Sequence[Native] | None = None,
        frames: Sequence[Frame] | None = None,
        gaps: Sequence[Gap] = (),
        align: Align | None = None,
        rail_widths: Mapping[str, int] | None = None,
        at: Sequence[Sequence[int]] | None = None,
        apart: Sequence[int] | None = None,
    ) -> NativeRows:
        """The rows that `place_rows` or `place_frames` places, with the
        layout's statements as they stood, through the placement's request
        (`rows_inputs.place`); placed again at the gaps that a lowering
        found where ``at`` and ``apart`` give them."""
        return rows_inputs.place(
            self.tech,
            self.module,
            self.stated,
            rows=rows,
            frames=frames,
            gaps=gaps,
            align=align,
            rail_widths=rail_widths,
            at=at,
            apart=apart,
            cells=self.cells,
            children=self.children,
            meets=self.meets,
            fill_groups=self.fill_groups,
            subcells=self.subcells,
        )

    def place(
        self, native: NativeRows, gaps: Sequence[int], apart: Sequence[int]
    ) -> NativeRows:
        """``native`` placed again at ``gaps`` (nm, between their envelopes,
        top to bottom), as `Layout._widened` places it, but for its
        refusals: where frames stand side by side, ``gaps`` are each frame's
        in turn, and ``apart`` the gaps between the frames (``_frames``):
        the same declarations, with their stated gaps, and the gaps found."""
        if native.frames:
            return self._frames(native, gaps, apart)
        return self.placed_at(
            rows=[r.declaration for r in native.rows],
            gaps=native.stated,
            rail_widths=native.rail_widths,
            at=[list(gaps)],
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
        were; and the gaps between them ``apart`` (nm, left to right, one for
        each), where the lowering's solve put them, the pinned too, refused
        where one breaks its statement or the rules between the frames'
        shapes at their new heights (`place_frames`)."""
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
        return self.placed_at(
            frames=frames,
            gaps=native.frame_gaps,
            align=native.align,
            rail_widths=native.rail_widths,
            at=at,
            apart=list(apart),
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
    (`Layout.snapshot`): the routing lowering's caller's transaction, from
    which it builds the lowering's requests (`routing.lowered.request_of`),
    places the native rows again between them (`widened`) and applies what
    they drew (`Layout.apply`); the lowering reads the requests alone, and
    draws nothing into the layout (decisions/routing.md, "The
    lowering is a pure function from data to data, ..."). Its PDK, rules and
    schematic; its native rows; every shape drawn so far, as `Layout` reads
    them, and their extent, None where nothing is drawn; the edges at which
    the cell abuts its neighbours and where the parameters state its pins;
    the techniques stated of it; the terminals of its matched passives;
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
    # The ports of the subcell whose own drawing it is, if it is one
    # (`Layout.part`), the nets that cross its cut, as the layout took them:
    # the lowering exports them, at no edge of the block's; None for the
    # block's ports.
    ports: tuple[str, ...] | None = None

    def single_nets(self) -> frozenset[str]:
        """As `Layout._single_nets`."""
        return _single_nets(self.stated)

    def cell_shapes(self) -> tuple[tuple[Shape, str], ...]:
        """Each shape, among `shapes`, of the cells that the rows of cells
        placed, where the snapshot's rows put them, with the name of the
        row that placed its cell: what the lowering moves with that row,
        as it moves a row's own shapes (`routing.lowered.rows_of`)."""
        if self.native_rows is None:
            return ()
        at = _placements(self.native_rows)
        return tuple(
            (s.transformed(at[c.name]), c.row)
            for c in self.again.row_cells
            for s in c.shapes
        )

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
        tech = rows_inputs.with_least_rows(self.tech, statements)
        single = _single_nets(stated)
        snapshot = replace(
            self,
            tech=tech,
            stated=tuple(stated),
            staged=tuple(staged),
            again=replace(self.again, tech=tech, stated=tuple(stated)),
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
        snapshot's shapes are the rows' as placed again, then the shapes of
        the cells that its rows of cells placed, where the rows placed again
        put them, as `Layout._drawn_shapes` reads them, and its extent
        theirs and those cells' boxes."""
        placed = self.again.row_cells
        assert len(self.shapes) == self.again.count + sum(len(c.shapes) for c in placed)
        own = tuple(
            Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in moved.shapes
        )
        at = _placements(moved)
        cells = tuple(s.transformed(at[c.name]) for c in placed for s in c.shapes)
        return replace(
            self,
            native_rows=moved,
            shapes=own + cells,
            extent=Rect.bounding(
                [*(s.rect for s in own), *(at[c.name].rect(c.bbox) for c in placed)]
            ),
            again=replace(self.again, count=len(own)),
        )

    def widened(self, gaps: Sequence[int], apart: Sequence[int] = ()) -> Snapshot:
        """This snapshot with the native rows placed again at ``gaps``, and
        where frames stand side by side ``apart``, as `Layout._widened`
        places them, refusing as it refuses, without placing them in the
        layout: where a lowering's solve moves the rows, its caller
        (`routing.lower`) places them so, at its first request's decision,
        between that request and the drawing request, as the rows'
        placement is the caller's (decisions/routing.md, "The
        lowering is a pure function from data to data, ...")."""
        return self._moved(self.again.placed(self.native_rows, gaps, apart))


@dataclass(frozen=True)
class Routed:
    """What a routing lowering drew on a snapshot (`routing.lower`), which
    its caller applies to the layout that it took the snapshot of
    (`Layout.apply`): the snapshot, whose native rows are those that it drew
    on, which its caller placed again wider where the solve widened them;
    its shapes; its exports' pins, by net; the wires that it ended at the
    cell's edge, by name and side, and those of them that may meet a
    neighbour's; the spacings, widths and statements of the same metal that
    it kept, for `finish` to check; why it kept vias at one cut, by group;
    the vias that statements of single cuts name that its graph held, with
    the cuts that they drew; the statements of orders whose two objects it
    held; and each open choice's value as it drew it, its rooms' ways and
    the orders that it took among them (`choices.Choices`), none where no
    lowering made it; and the rooms that it kept for G13's end pads at its
    vias' cuts (decisions/routing.md, "The lowering keeps the room
    of the end pad ..."), whose pads the cell's box holds."""

    snapshot: Snapshot
    shapes: tuple[Shape, ...]
    pins: tuple[tuple[str, Shape], ...] = ()
    to_edges: tuple[tuple[str, str, Shape], ...] = ()
    meeting: tuple[tuple[Edge, Shape], ...] = ()
    kept: tuple[Spaced | Widened | SameMetal, ...] = ()
    cuts_kept: tuple[tuple[str, str], ...] = ()
    vias_found: frozenset[str] = frozenset()
    named_cuts: tuple[NamedCut, ...] = ()
    orders_found: tuple[Ordered, ...] = ()
    choices: Choices = field(default_factory=Choices)
    end_rooms: tuple[Shape, ...] = ()


class Layout:
    """A block's layout while its generator draws it: of `schematic` on
    `pdk`, given `children`, the cells that the blocks that the schematic
    instantiates drew, which `instance` places (see child_cells.py).

    Given `part`, it is a subcell's own drawing (stick_format.md,
    "Subcells"): of the block's whole circuit, masked by the part, a cut of
    it, its cell named `<block>/<def>`. Its ports are the part's, the nets
    that cross its cut; `finish` counts the devices and instances that the
    part owns alone, reads no edges, places no pins (`pins_at`), and takes a
    port's net in pieces where each piece reaches a pin of it, as its
    placer joins them (`connectivity.check`'s `exports`)."""

    def __init__(
        self,
        schematic: Block,
        pdk: Pdk,
        children: ChildCells | None = None,
        subcells: Sequence[rows_placement_pb2.Subcell] = (),
        part: part_pb2.Part | None = None,
    ) -> None:
        self.schematic = schematic
        self.pdk = pdk
        # The cells of the blocks that the schematic instantiates, as their
        # own layouts drew them, which `instance` places; a layout drawn on
        # trial, as the buffer draws its joins, is given the same.
        self.children = ChildCells() if children is None else children
        # The subcells of a stick diagram of the block, `def <name>():`,
        # each its part and the cells that its own drawing drew, sorted by
        # name, which its rows of cells place, alone in their rows, as the
        # rows' placement's request carries them (`PlaceRequest.subcells`;
        # stick_format.md, "Subcells"); and the `Cell` of each, by name,
        # made once.
        self.subcells = tuple(sorted(subcells, key=lambda s: s.part.name))
        self._subcell_cells: dict[str, Cell] = {}
        # The part of the subcell whose own drawing this is, if it is one, as
        # given, which a later change of the caller's doesn't change.
        self.part: part_pb2.Part | None = None
        if part is not None:
            self.part = part_pb2.Part()
            self.part.CopyFrom(part)
        try:
            self.tech = Tech(pdk)
        except TechError as error:
            raise LayoutError(str(error)) from error
        self.cell = Cell(
            schematic.name if part is None else f"{schematic.name}/{part.name}"
        )
        # A subcell's own drawing's cell, a cut of its block, which its placer
        # places and flattens, and no GDS holds (`gds.library`).
        self.cell.subcell = part is not None
        # This layout's identity, which a snapshot of it keeps, so that `apply`
        # takes what a lowering drew on a snapshot of this layout alone.
        self._identity = object()
        self._ports = (
            tuple(port.name for port in schematic.module.ports)
            if part is None
            else tuple(part.ports)
        )
        # Fingers drawn of each device; 1 for a drawn passive device.
        self._drawn: dict[str, int] = {}
        self._descriptions: list[str] = []
        self._native_rows: NativeRows | None = None
        # Where place_rows drew the native rows among the cell's shapes, and
        # their description among the descriptions, for placing them again
        # wider (_widened); and how much was drawn once they were.
        self._native_at: tuple[int, int, int] = (0, 0, 0)
        self._before_rows: tuple[int, ...] = ()
        self._after_rows: tuple[int, ...] = ()
        # What rows of cells place: the Libraries of their cells and the
        # modules below the schematic's, which the placement's request
        # carries; and the cells that they placed, as instances of the
        # cell, and as a snapshot moves them (_RowCell).
        self._row_libraries: tuple[cell_pb2.Library, ...] = ()
        self._row_subcells: tuple[rows_placement_pb2.Subcell, ...] = ()
        self._row_modules: tuple[circuit_pb2.Module, ...] = ()
        # The meets between rows of cells that the rows are placed with,
        # which only a stick diagram's declarations state
        # (`place_declarations`).
        self._row_meets: tuple[rows_declarations_pb2.Meet, ...] = ()
        # Those of the call of `place_declarations` that is placing its
        # rows, which its `place_rows` or `place_frames` places with.
        self._candidate_meets: tuple[rows_declarations_pb2.Meet, ...] = ()
        # The groups of rows of cells' instances whose fill exclusions
        # merge, which the rows are placed with, and the candidates, as the
        # meets are kept.
        self._row_fill_groups: tuple[rows_declarations_pb2.FillGroup, ...] = ()
        self._candidate_fill_groups: tuple[rows_declarations_pb2.FillGroup, ...] = ()
        self._row_instances: dict[str, Instance] = {}
        self._row_cells: tuple[_RowCell, ...] = ()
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
        # of mirror images (routing/lowering/passes.rs's `choices_of`). Nothing
        # in Ledare reads it: it is for tests and probes that look for which
        # vias to state, as the check names only the cuts.
        self._cuts_kept: dict[str, str] = {}
        # Each routing lowering's open choices' values as it drew them, in the
        # order lowered (`lowered_choices`).
        self._choices: tuple[Choices, ...] = ()
        # How many routing lowerings drew; the vias that statements of
        # single cuts name (`_single_vias`), and the orders stated, that their
        # graphs held; and the cuts that those vias drew, which `finish`
        # records in the cell for the redundant cuts' check.
        self._lowerings = 0
        self._vias_found: set[str] = set()
        self._orders_found: set[Ordered] = set()
        self._named_cuts: list[NamedCut] = []
        # The pads of the rooms that the lowerings kept for G13's end pads,
        # each room less what it keeps for a line that G13 widens toward
        # the pad (`Tech.end_room_growth`): the box that G13 reads holds
        # them, and so does what a later lowering reads as drawn, on every
        # side, a boundary's or not (decisions/routing.md, "The
        # lowering keeps the room of the end pad ...").
        self._reserved_pads: list[Rect] = []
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
        shape that needs more space (see ledare/layout/abutment.py), but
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
        is centred there. A subcell's drawing (`part`) has none."""
        # A subcell's pins are its placer's to join, at no edge of the
        # block's (stick_format.md, "Subcells").
        if self.part is not None:
            raise LayoutError(
                f"{self.cell.name}: pins_at in a subcell's drawing: a subcell's pins "
                "are its placer's to join, at no edge of the block's"
            )
        # The checks are the statements crate's (`statements::pin_problem`,
        # `pin_grid_problem`), which a procedural layout's host asks at its
        # `pins_at`'s call too; the place is read in nm between them, as
        # `units.length_nm` reads it.
        positions: dict[str, int] = {}
        for pin in stated:
            wrong = _core.pin_problem(
                self.schematic.module,
                self.schematic.name,
                pin.port,
                list(positions),
                pin.HasField("at"),
            )
            if wrong:
                raise LayoutError(wrong)
            value = units.length_nm(pin.at)
            wrong = _core.pin_grid_problem(pin.port, value, self.tech.grid)
            if wrong:
                raise LayoutError(wrong)
            positions[pin.port] = value
        self._positions = positions
        self._pins_stated = [_copied(pin) for pin in stated]

    @property
    def edges(self) -> Mapping[str, Edge]:
        """The edges that the block's ports declare, by port, where a parent
        joins them (`Block.edges`); none in a subcell's own drawing
        (`part`), whose pins its placer joins, at no edge of the block's."""
        return self.schematic.edges if self.part is None else {}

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
        objects, and rows of cells, rows/native.py's instances(...), which a
        stick diagram declares (`place_declarations`), from top to bottom.
        Every transistor row states sd, and every capacitor row its
        contacts. A resistor row draws
        the schematic's resistors that it names as matched resistors are
        drawn, side by side above a substrate tap whose rail is their body
        terminal, centred on the axis, x = 0, a mirrored one's halves
        mirror images, each pair turned so that its terminals at mirrored
        places are on nets that are mirror images, its terminals' "m1" at
        least a via's pad either way. A capacitor row draws the schematic's
        MIM capacitor that it names as `capacitor` does, its top plates
        centred on the axis. A row of cells places the schematic's
        instances that it names, each as the cell that its block's own
        layout drew, found among `children` by its module's name
        (`ChildCells.of_module`), mirrored and turned as the row says, side
        by side as near as the rules between their shapes allow, centred on
        the axis: each an instance of the cell, as `instance` places one,
        which no other call places again (see docs/layout.md, "Rows of
        cells"). A passive row stacks among the other rows by the
        rules between their shapes and its drawing's clearance, and ends a
        well, being outside wells (see docs/layout.md, "Rows of resistors
        and of a capacitor"). Gaps are between adjacent native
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
        as the rows move; the cells that a row of cells placed move with
        it.
        """
        return self._placed_rows(
            rows, gaps, rail_widths, self._candidate_meets, self._candidate_fill_groups
        )

    def _placed_rows(
        self,
        rows: Sequence[Native],
        gaps: Sequence[Gap],
        rail_widths: Mapping[str, int] | None,
        meets: tuple[rows_declarations_pb2.Meet, ...],
        fill_groups: tuple[rows_declarations_pb2.FillGroup, ...],
    ) -> NativeRows:
        """`place_rows` of ``rows``, with ``meets`` between its rows of
        cells and ``fill_groups`` of their instances in the placement's
        request, which only a stick diagram's declarations state
        (`place_declarations`, none for a layout's own call): the layout
        keeps them for placing the rows again only once they are drawn, so
        that a refused call leaves the rows drawn before, and their meets,
        as they were."""
        self._check_unplaced(rows)
        found = self._row_children(rows)
        try:
            drawn = replace(
                self._again(), meets=meets, fill_groups=fill_groups
            ).placed_at(rows=rows, gaps=gaps, rail_widths=rail_widths or {})
            rows_inputs.check_pairs(
                self.schematic.package,
                self.schematic.module,
                rows,
                self._row_subcells,
            )
        except RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        native = self._draw_native(drawn, found)
        self._row_meets = meets
        self._row_fill_groups = fill_groups
        return native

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
        return self._placed_frames(
            frames,
            gaps,
            align,
            rail_widths,
            self._candidate_meets,
            self._candidate_fill_groups,
        )

    def _placed_frames(
        self,
        frames: Sequence[Frame],
        gaps: Sequence[Gap],
        align: Align,
        rail_widths: Mapping[str, int] | None,
        meets: tuple[rows_declarations_pb2.Meet, ...],
        fill_groups: tuple[rows_declarations_pb2.FillGroup, ...],
    ) -> NativeRows:
        """`place_frames` of ``frames``, with ``meets`` and ``fill_groups``
        as `_placed_rows` takes them."""
        rows = [r for f in frames if isinstance(f, Frame) for r in f.rows]
        self._check_unplaced(rows)
        found = self._row_children(rows)
        try:
            drawn = replace(
                self._again(), meets=meets, fill_groups=fill_groups
            ).placed_at(
                frames=frames, gaps=gaps, align=align, rail_widths=rail_widths or {}
            )
            rows_inputs.check_pairs(
                self.schematic.package,
                self.schematic.module,
                rows,
                self._row_subcells,
            )
        except RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        native = self._draw_native(drawn, found)
        self._row_meets = meets
        self._row_fill_groups = fill_groups
        return native

    def place_declarations(
        self, declarations: rows_declarations_pb2.Declarations
    ) -> NativeRows:
        """Draw the native rows that a `ledare.rows.Declarations` message
        declares (rows/declarations.proto), as `place_rows` draws one frame
        of no name and `place_frames` draws named frames, with the
        message's gaps and alignment, each declaration with its source, the
        place that the message names, which the rows' errors then name. A
        stick diagram's declarations are such a message, which Stick's
        expansion writes (`stick_declarations`), so that the rows of a
        layout drawn from a diagram are what the diagram declares, written
        nowhere else (proposals/stick_blocks.md, "The harness"). The rows
        are then as `place_rows` or `place_frames` placed them: a lowering
        widens their gaps and places them again alike. The message's meets
        between rows of cells, which only a diagram states and Python's
        declarations don't hold, go to the placement's request beside the
        rows, as `place_rows`, the build's step, sends them, so that the two
        place them alike, and again with the rows that a lowering moves. What Python's
        declarations can't hold, as an item that is no declaration, is a
        LayoutError, and the rest is refused as those calls refuse it."""
        try:
            found = rows_from_message.declared(declarations)
        except RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        # The call places with them, through `place_rows` or `place_frames`
        # as a layout calls them, and the layout keeps them once it has.
        self._candidate_meets = found.meets
        self._candidate_fill_groups = found.fill_groups
        try:
            if found.rows is not None:
                return self.place_rows(*found.rows, gaps=found.gaps)
            assert found.frames is not None and found.align is not None
            return self.place_frames(*found.frames, gaps=found.gaps, align=found.align)
        finally:
            self._candidate_meets = ()
            self._candidate_fill_groups = ()

    def _check_unplaced(self, rows: Sequence[Native]) -> None:
        """That no rows are drawn yet in this cell, none of the passive
        devices that ``rows`` draw, and none of the instances that their
        rows of cells place, as place_rows and place_frames draw one set of
        rows, and each device and instance once."""
        if self._descriptions:
            raise LayoutError(
                f"{self.schematic.name}: place_rows and place_frames draw one set "
                "of rows per cell"
            )
        placed = {i.name for i in self.cell.instances}
        for cells in rows:
            if isinstance(cells, Instances):
                twice = [n for n in cells.names if n in placed]
                if twice:
                    raise LayoutError(
                        f"{self.schematic.name}: "
                        + located(
                            cells.source,
                            f"{cells!r}: {', '.join(twice)} "
                            f"{'is' if len(twice) == 1 else 'are'} placed more "
                            "than once",
                        )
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

    def _row_children(self, rows: Sequence[Native]) -> dict[str, ChildCell]:
        """The cells given of each instance that the rows of cells among
        ``rows`` place, by the instance's name, found by its module's name
        (`ChildCells.of_module`), a LayoutError after the row's source where
        none or two different ones are given, or they are another PDK's;
        and, where any are, the Libraries and the modules that the
        placement's request carries of them, kept for placing the rows
        again (`_again`): only those of the modules that the rows place,
        which alone are looked up and checked, as the rows' placement looks
        up a module's cells only where a row places it. An instance that the
        schematic lacks is left to the rows' placement, which refuses it
        after the row's source, but a subcell of the layout's (`subcells`),
        which the request carries, every one, wherever a row of cells is, as
        `place_rows` carries every subcell that it is given."""
        modules = {i.name: i.module for i in self.schematic.module.netlist.instances}
        subcells = {s.part.name for s in self.subcells}
        found: dict[str, ChildCell] = {}
        for cells in rows:
            if isinstance(cells, Instances):
                # A subcell stands alone in its row (stick_format.md,
                # "Subcells"), so that its own axis stands on the row's, as
                # the rows' placement refuses it otherwise.
                among = [n for n in cells.names if n in subcells]
                if among and len(cells.names) > 1:
                    raise LayoutError(
                        f"{self.schematic.name}: "
                        + located(
                            cells.source,
                            f"{cells!r}: the subcell {among[0]} {_SUBCELL_ALONE}",
                        )
                    )
                for name in cells.names:
                    if name not in modules:
                        continue
                    try:
                        found[name] = self.children.of_module(
                            name, modules[name], self.pdk
                        )
                    except LayoutError as error:
                        raise LayoutError(
                            f"{self.schematic.name}: "
                            + located(cells.source, f"{cells!r}: {error}")
                        ) from error
        libraries: dict[str, cell_pb2.Library] = {}
        for child in found.values():
            libraries.setdefault(child.library.top, child.library)
        self._row_libraries = tuple(libraries.values())
        cells_placed = any(isinstance(r, Instances) for r in rows)
        self._row_modules = (
            rows_inputs.modules(self.schematic.package, self.schematic.module)
            if cells_placed
            else ()
        )
        self._row_subcells = self.subcells if cells_placed else ()
        return found

    def _draw_native(
        self, drawn: NativeRows, children: Mapping[str, ChildCell]
    ) -> NativeRows:
        """Draw native placement ``drawn``, which place_rows or place_frames
        made, in the cell: its shapes, and each cell that a row of cells
        placed, of ``children`` (`_row_children`), as an instance where the
        placement puts it."""
        # Anything drawn before the rows would stay where it is if a
        # lowering widened them (_widened).
        self._before_rows = self._drawn_counts()
        start = len(self.cell.shapes)
        for shape in drawn.shapes:
            self.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)
        connections = {
            i.name: {c.port: c.net for c in i.connections}
            for i in self.schematic.module.netlist.instances
        }
        cells: list[_RowCell] = []
        rows = {p.name: r.declaration.name for r in drawn.rows for p in r.placements}
        subcells = {s.part.name: s for s in self._row_subcells}
        for name, transform in _placements(drawn).items():
            subcell = subcells.get(name)
            if subcell is not None:
                # A subcell is transparent: its nets are the block's own,
                # and the blocks that it places stand at their own paths,
                # as the rows' placement reads it (`instances::own`).
                cell = self._subcell_cell(subcell)
                shapes = tuple(_flat(cell, self.schematic, "", {}))
            else:
                cell = self.children.cell_of(children[name])
                shapes = tuple(
                    _flat(
                        cell,
                        self.schematic.instance(name),
                        f"{name}/",
                        connections[name],
                    )
                )
            instance = self.cell.place(name, cell)
            instance.orient(transform.rotation, transform.mirror)
            instance.move(transform.x, transform.y)
            self._row_instances[name] = instance
            cells.append(_RowCell(name, rows[name], shapes, cell.bbox))
        self._row_cells = tuple(cells)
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

    def _subcell_cell(self, subcell: rows_placement_pb2.Subcell) -> Cell:
        """The `Cell` of `subcell`, of the cells that its drawing drew, made
        once."""
        name = subcell.part.name
        made = self._subcell_cells.get(name)
        if made is None:
            made = from_library(subcell.cells)
            made.subcell = True
            self._subcell_cells[name] = made
        return made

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
        side, ``gaps`` are each frame's in turn, and ``apart`` the gaps
        between the frames, left to right, one for each, where the
        lowering's solve put them (``_Again._frames``).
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
            self.schematic.module,
            tuple(self._stated),
            self.cell.frozen,
            self._drawn_counts() == self._after_rows and not any(self._before_rows),
            end - start,
            self._row_libraries,
            self._row_modules,
            self._row_cells,
            self._row_meets,
            self._row_fill_groups,
            self._row_subcells,
        )

    def _place_again(self, moved: NativeRows) -> None:
        """``moved``, the native rows placed again, in the cell in place of
        those that place_rows drew, the cells that its rows of cells placed
        moved to where it puts them, and described in their place."""
        start, end, description = self._native_at
        self.cell.shapes[start:end] = [
            Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
            for s in moved.shapes
        ]
        at = _placements(moved)
        assert at.keys() == self._row_instances.keys()
        for name, instance in self._row_instances.items():
            instance.transform = at[name]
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
            extent: Rect | None = self._held(self._extent())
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
            ports=None if self.part is None else self._ports,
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
        that it kept single, and the vias and orders that statements name; each
        open choice's value as it drew it, which the layout keeps for its
        author (`lowered_choices`); and the techniques stated of the snapshot
        (`Snapshot.state`), first, as `state` would state them. Refused where
        it was drawn on a snapshot of another layout, or where anything has
        been drawn, moved or stated here since the snapshot, as the lowering
        read it as it stood then."""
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
        self._choices += (routed.choices,)
        self._lowerings += 1
        self._vias_found |= routed.vias_found
        self._orders_found.update(routed.orders_found)
        self._named_cuts += routed.named_cuts
        for room in routed.end_rooms:
            by = self.tech.end_room_growth(room.layer)
            r = room.rect
            self._reserved_pads.append(Rect(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by))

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
        (`parameters_single_cuts`), and the drawing step a diagram's or a
        script's (docs/stick_format.md, "Other statements").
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
        self.tech.least_rows |= rows_inputs.least_rows(statements)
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

    def _keep_routed_spacings(
        self, statements: Sequence[Spaced | Widened | SameMetal]
    ) -> None:
        """The spacings, widths and the same metal over matched devices'
        gates that the routing lowering kept (the graph's `Spacing`,
        `Width` and `SameMetal`), for `finish` to check in the drawn cell as
        it checks those that `state` takes."""
        for statement in statements:
            if statement not in self._stated:
                self._stated.append(statement)

    def _mosfets(self) -> dict[str, circuit_pb2.Mosfet]:
        """The schematic's MOSFETs, by name."""
        return _mosfets(self.schematic.module)

    def _matched(self) -> frozenset[str]:
        """The schematic's devices, by name, whose cuts the rows and the
        resistors enclose as the PDK asks for a matched device's: those in
        any of its matched groups and those that carry a net that it states
        resistance-critical (`intents.enclosed_as_matched`), but those that
        the block states keep their layers' own least enclosures
        (`no_matched_enclosures`)."""
        return rows_inputs.matched(self.schematic.module, self._stated)

    def no_matched_enclosures(self) -> tuple[NoMatchedEnclosures, ...]:
        """The statements of matched devices whose cuts keep their layers'
        own least enclosures (`no_matched_enclosures`), in the order stated."""
        return tuple(s for s in self._stated if isinstance(s, NoMatchedEnclosures))

    def allowed_unrelated(self) -> tuple[AllowUnrelatedConductors, ...]:
        """The statements of matched groups over whose gates the layout
        allows other nets' conductors (`allow_unrelated_conductors`), in the
        order stated."""
        return tuple(s for s in self._stated if isinstance(s, AllowUnrelatedConductors))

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

    def describe(self) -> str:
        """What has been drawn, for people: the native rows, from the top
        down, with their gaps."""
        return "\n\n".join(self._descriptions)

    @property
    def lowered_choices(self) -> tuple[Choices, ...]:
        """Each routing lowering's open choices' values as it drew them
        (``Routed.choices``), in the order lowered: its rooms of the vias'
        cuts, the orders that it took and the gaps where it stood the rows,
        by the graph's and the rows' names, for a block's author to pin
        what a lowering took by the statements that docs/lowering.md
        gives for each kind ("The lowering's choices and their
        statements"), which routing/pins.py's `pinning` makes."""
        return self._choices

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
        bottom plate. Its width is along x, as Magic extracts it; turned a
        quarter (`orient`), the cell records it so (`Cell.turned`), and LVS
        compares it with its width and length swapped. Returns it at the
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

    def _turned_devices(self) -> list[TurnedDeviceRecord]:
        """The MIM capacitors and resistors whose drawing the layout turns a
        quarter (`Devices.orient`, a passive row's `turned`), each once, in
        the order drawn, the rows' after, with the top plates of a
        capacitor's units that are turned: the cell's record of them
        (`Cell.turned`). A capacitor that isn't square whose units are
        turned unalike, some a quarter and some not, is a LayoutError, as
        LVS compares one width and length for all of them; a square one's
        units extract alike, whatever their turn, and a resistor's along
        its strip."""
        devices_by_name = {d.name: d for d in self.schematic.module.netlist.devices}
        plate_layers = {c.plate for c in self.tech.rules.capacitors}
        turns: dict[str, tuple[int, bool]] = {}
        plates: dict[str, list[Rect]] = {}
        upright: set[str] = set()

        def turn(name: str, rotation: int, mirror: bool, own: Iterable[Rect]) -> None:
            turns.setdefault(name, (rotation, mirror))
            plates.setdefault(name, []).extend(own)

        for devices in self._devices:
            t = devices.transform
            names = dict.fromkeys(
                term.device
                for term in devices.drawing.terminals
                if term.device in devices_by_name
                and devices_by_name[term.device].WhichOneof("kind")
                in ("pdk_capacitor", "pdk_resistor")
            )
            own = [
                t.rect(s.rect)
                for s in devices.drawing.shapes
                if s.layer in plate_layers
            ]
            for name in names:
                if t.rotation % 180:
                    turn(name, t.rotation, t.mirror, own)
                else:
                    upright.add(name)
        rows = self._native_rows
        for placed in rows.rows if rows else ():
            declaration = placed.declaration
            if isinstance(declaration, native_rows.Resistors | native_rows.Capacitors):
                for name, angle in declaration.turned:
                    if angle % 180:
                        assert rows is not None
                        turn(
                            name,
                            angle,
                            False,
                            (
                                shape.rect
                                for shape, owner in rows.owners.items()
                                if owner == declaration.name
                                and shape.layer in plate_layers
                            )
                            if isinstance(declaration, native_rows.Capacitors)
                            else (),
                        )
        unalike = sorted(
            name
            for name in set(turns) & upright
            if devices_by_name[name].WhichOneof("kind") == "pdk_capacitor"
            and devices_by_name[name].pdk_capacitor.width_nm
            != devices_by_name[name].pdk_capacitor.length_nm
        )
        if unalike:
            raise LayoutError(
                f"{self.schematic.name}: {', '.join(unalike)} has units turned a "
                "quarter and units that aren't, but LVS compares one width and "
                "length for all of a device's units, which Magic reads swapped "
                "in a unit turned a quarter where the capacitor isn't square"
            )
        return [
            TurnedDeviceRecord(name, rotation, mirror, tuple(sorted(set(plates[name]))))
            for name, (rotation, mirror) in turns.items()
        ]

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

    def instance(self, name: str) -> Instance:
        """Places schematic instance `name`, a block, at the origin, as the
        cell that the block's own layout drew from the parameters that the
        schematic gave it: one of `children`, the cells that the layout is
        given as data, never drawn here (decisions/layout_library.md, "A
        placed block's cell is the one that its own layout drew, given to
        the parent as data, ..."). Move it with the instance's `move` or
        `place`.

        Every instance of the schematic is placed exactly once, by this
        or by a row of cells (`place_rows`'s `instances`, which finds the
        cell by its module's name instead). A LayoutError names the
        instance and the fix where no cells of it are given.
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
        if origin.generator(origin.parameters, self.pdk).name != block.name:
            raise LayoutError(
                f"{name}: {origin.generator.name} doesn't make {block.name} from "
                "the parameters it was made from"
            )
        return self.cell.place(name, self.children.cell(name, block, self.pdk))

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
        """The ports of `instance` connected to `net`: of a subcell, whose
        nets are the block's own (`_flattened`), its pins of `net`, named
        `net`."""
        if instance.cell.subcell:
            return [net] if any(p.net == net for p in instance.cell.pins) else []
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
            for group in geometry.regions([o.shape.rect for o in joinable]):
                for i in group:
                    polygon[id(joinable[i])] = id(joinable[group[0]])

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

    def _held(self, box: Rect) -> Rect:
        """`box` with the pads of the rooms that the lowerings kept for G13's
        end pads (`_reserved_pads`), which it holds on every side."""
        return Rect.bounding([box, *self._reserved_pads])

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
            self.tech,
            self.schematic.module,
            self.schematic.name,
            Shape(layer, rect, net),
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
        stated together, but of a statement of blocks alone over the box of
        each cluster of their areas, an area or a cluster joining another
        whose box stands nearer than the space (`fill_exclusion.bridges`);
        and checks that they cover the stated areas and every MIM
        capacitor's bottom plate, and nothing else, that an area reaches no
        placed block's own fill, and that the fill exclusion that the cell
        and its blocks draw, merged, the placed blocks', the boxes and its
        own devices', keeps the space, notches included, but a block drawn
        elsewhere's, which DRC holds (`fill_exclusion.crowded`; see
        ledare/layout/fill/fill_exclusion.py). A LayoutError if it names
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
        # A subcell of the block's stick diagram is a member as a block is:
        # the areas that its drawing states, where it stands.
        blocks = {i.name for i in netlist.instances}
        blocks |= {s.part.name for s in self.subcells}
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
        each block the areas that its own layout states; of a statement of
        blocks alone, the box of each cluster of their areas nearer each
        other than the fill exclusion's space (`fill_exclusion.bridges`),
        none where none is; and what is wrong with a statement whose members
        aren't drawn so."""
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
            # Blocks alone: over each cluster of their areas nearer each
            # other than the space, not one box over them all.
            if all(m in blocks and blocks[m] for m in statement.members):
                stated = [a for m in statement.members for a in blocks[m]]
                for bridge in fill_exclusion.bridges(stated, space):
                    areas.append((statement, bridge))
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

    def flat_shapes(self) -> list[Shape]:
        """Every shape of the cell and of the cells placed in it, where it
        is in the cell, on the cell's nets: a placed block's ports by the
        nets that they join, its other nets by their path ("X1/n3"), as
        `finish` reads them."""
        return list(_flat(self.cell, self.schematic, "", {}))

    def pin(self, net: str, layer: str, rect: Rect) -> None:
        """Marks port `net` on `rect`, which the net's shapes on conductor
        `layer`, one that has pin layers (a metal), must cover."""
        if net not in self._ports:
            raise LayoutError(f"{self.schematic.name} has no port {net!r}")
        if not self.tech.has(layer) or not self.tech.layer(layer).HasField("pin"):
            raise LayoutError(f"{self.pdk.name} has no pin layer for {layer!r}")
        self.cell.pin(net, layer, rect)

    # --- Finishing ---------------------------------------------------------

    def _row_of(self, box: Rect) -> str:
        """The name of the native row whose diffusion holds `box`, or "": of
        the cell's own rows, not the row of cells that places a subcell,
        whose own drawing names its rows (stick_format.md, "Subcells")."""
        if self._native_rows is None:
            return ""
        subcells = {s.part.name for s in self._row_subcells}
        for placed in self._native_rows.rows:
            if any(p.name in subcells for p in placed.placements):
                continue
            if placed.active.contains(box):
                return placed.declaration.name
        return ""

    def _owns(self, name: str) -> bool:
        """Whether the layout draws or places the device or instance `name`
        of the schematic: every one, but in a subcell's own drawing those
        that its part owns."""
        part = self.part
        return part is None or name in part.devices or name in part.instances

    def _owned_by_subcells(self) -> dict[str, str]:
        """Each device and instance that a subcell that the cell places owns,
        by its name, and the subcell's: drawn by the subcell's own drawing,
        which its part says."""
        parts = {s.part.name: s.part for s in self.subcells}
        return {
            owned: instance.name
            for instance in self.cell.instances
            if instance.cell.subcell and instance.name in parts
            for owned in (
                *parts[instance.name].devices,
                *parts[instance.name].instances,
            )
        }

    def _assembled(self) -> Cell:
        """The cell assembled with the subcells that it places, as their
        flatten will stand them: an unfinished copy of the cell, its own
        shapes and each subcell's where it stands, its own blocks and the
        blocks that each subcell places, their transforms composed, and its
        pins and layers left open; the cell itself where it places none."""
        subcells = [i for i in self.cell.instances if i.cell.subcell]
        if not subcells:
            return self.cell
        view = Cell(self.cell.name)
        view.shapes = list(self.cell.shapes)
        view.pins = list(self.cell.pins)
        view.open_layers = list(self.cell.open_layers)
        for instance in self.cell.instances:
            if not instance.cell.subcell:
                view.instances.append(instance)
                continue
            view.shapes += [
                shape.transformed(instance.transform) for shape in instance.cell.shapes
            ]
            for child in instance.cell.instances:
                placed = Instance(child.name, child.cell, view)
                placed.transform = child.transform.then(instance.transform)
                view.instances.append(placed)
        return view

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
        (`intervening_rows.unprotected`), that a stub of a wide plate stands
        the wide metal's space from other metal where the decks hold it so,
        within a halo or whole (`spacing.wide_stub_problems`),
        and that its shapes connect as their nets say, each piece of a net
        reaching a device's terminal or a pin; with the dummies that its
        rows drew reported in it (`Cell.dummies`), each named `dummy1`,
        `dummy2`, ..., by a number that no device or instance of the module
        has as its name.

        A subcell that the cell places (`subcells`) stays placed through the
        checks, and is flattened into the cell once they pass, its last step
        (subcells.py), transparent (`_flattened`): its nets the block's own, the
        blocks that it places at their own paths, its devices and instances
        counted as drawn and placed as its part says, as its own drawing
        drew and checked them; the fill's checks of the blocks placed read
        the cell assembled with it (`_assembled`); the techniques of the
        cell's native rows leave it out, as they leave out passive rows,
        and `_row_of` names none of its rows, but the intervening rows' and
        the dummy switches' checks read it, across its cut; and the block's
        connectivity is strict (stick_format.md, "Subcells")."""
        name = self.schematic.name
        # What the subcells that the cell places own, each drawn and checked
        # by its own drawing (`part`), which this layout holds placed through
        # its checks, transparent (`_flattened`).
        elsewhere = self._owned_by_subcells()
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
        # The fill exclusion that the cell and its blocks draw, merged,
        # keeps its space, notches included; a block drawn elsewhere's is
        # left to DRC.
        problems += fill_exclusion.crowded(
            list(self.cell.flat()), areas, self.tech.rules
        )
        # The junctions that the block states forward-biased: the PDK's
        # marker over their diffusion, and a guard ring around their rows,
        # in a second ring where the PDK gives its figures.
        stated = {
            d
            for d, _ in circuit_intents.forward_biased(self.schematic.module)
            if d not in elsewhere and self._owns(d)
        }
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
        # A subcell that the cell places places what its part owns, and
        # draws what it owns, as its own drawing checked. An instance is
        # placed once, by the cell or by a subcell, and a subcell's own
        # drawing places only what its part owns.
        direct = {i.name for i in self.cell.instances if not i.cell.subcell}
        twice = sorted(direct & set(elsewhere))
        if twice:
            owners = ", ".join(sorted({elsewhere[n] for n in twice}))
            problems.append(
                f"instance {', '.join(twice)} is placed both by the cell and by "
                f"the subcell {owners}, whose part owns it"
            )
        unowned = sorted(n for n in direct if not self._owns(n))
        if unowned:
            problems.append(
                f"instance {', '.join(unowned)} is placed, but the part of the "
                f"subcell {self.cell.name} doesn't own it"
            )
        unplaced = sorted(
            {i.name for i in netlist.instances if self._owns(i.name)}
            - direct
            - set(elsewhere)
        )
        if unplaced:
            problems.append(
                f"instance {', '.join(unplaced)} is not placed (with "
                "Cell.place or Layout.instance, or in a row of cells)"
            )
        for device in netlist.devices:
            drawn = self._drawn.get(device.name, 0)
            if not self._owns(device.name):
                if drawn:
                    problems.append(
                        f"{device.name} is drawn, but the part of the subcell "
                        f"{self.cell.name} doesn't own it"
                    )
                continue
            expected = _fingers(device)
            if device.name in elsewhere:
                drawn += expected
            if drawn != expected:
                what = "fingers" if device.WhichOneof("kind") == "mosfet" else "devices"
                problems.append(
                    f"{device.name} has {expected} {what} in the schematic but "
                    f"{drawn} in the layout"
                )
        # A pin is on its net's metal, which may be several shapes: a tap
        # row's rail exported to both edges is one pin over the pieces to
        # the edges and the rail between.
        for pin in self.cell.pins:
            if not rects_cover(
                pin.rect,
                [
                    s.rect
                    for s in self.cell.shapes
                    if s.layer == pin.layer
                    and s.net == pin.net
                    and s.rect.overlaps(pin.rect)
                ],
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
        # The fill's checks of the blocks placed, over the cell assembled with
        # the subcells that it places: a subcell has no fill of its own, as
        # its shapes are the block's, and the blocks that it places are the
        # block's, which its shapes and the cell's must leave alone.
        assembled = self._assembled()
        problems += fill_exclusion.over_reserved(assembled, rings)
        problems += fill_exclusion.open_over_blocks(assembled, rings)
        problems += fill_exclusion.reaching_fill(
            areas, assembled.instances, self.tech.rules, rings
        )
        if self.tech.rules.intervening_rows.markers:
            # Every channel, a subcell's among them (`_flattened`), as a
            # marker of the cell's own may stand near one across its cut;
            # `_row_of` names the cell's own rows.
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
        # A stub of a wide plate, on a layer whose decks hold it to the wide
        # metal's space, within a halo or whole, nearer another shape than
        # that, which the routing's lowering, reading each rectangle by its
        # own width, doesn't keep: the cell's and its blocks' metal.
        if any(layer.wide_stubs for layer in self.tech.rules.layers):
            problems += _wide_stub_problems(
                self.tech, list(_flat(self.cell, self.schematic, "", {}))
            )
        problems += self._unfound_names()
        # A subcell's pins stand at no edge of the block's.
        if self.part is None:
            problems += pinning.unreached(self.cell.pins, self.cell.bbox, self.edges)
        problems += self._short_of_edges()
        if self.part is None:
            problems += pinning.misplaced(
                self.cell.pins, self.cell.bbox, self.edges, self._positions
            )
        if self._abutting:
            allowed = abutment.edge_shapes(self._meeting, self.cell.pins, self.edges)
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
                    if isinstance(r.declaration, Transistors | Taps)
                ]
                if placed is None and not native.shapes:
                    # Rows of cells alone draw no shapes of their own, and
                    # hold no transistors or taps for these checks.
                    continue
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
        # Spacings, stated or kept by the routing lowering (graph.Spacing),
        # on native rows or not, with the placed blocks' metal.
        spaced = [s for s in self._stated if isinstance(s, Spaced)]
        if spaced:
            drawn = (
                list(_flat(self.cell, self.schematic, "", {}))
                if self.cell.instances
                else self.cell.shapes
            )
            problems += techniques.unspaced_nets(self.tech, drawn, spaced)
        # Widths, stated or drawn by the routing lowering (graph.Width).
        widened = [s for s in self._stated if isinstance(s, Widened)]
        if widened:
            problems += techniques.narrow_wires(self.tech, self.cell.shapes, widened)
        # The same metal over matched devices' gates, stated or kept by
        # the routing lowering (graph.SameMetal), with the placed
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
        # switch, whatever drew them, across a subcell's cut too, on the cell
        # assembled with its subcells; of a subcell's own drawing, those
        # whose dummy and switch it both owns.
        switches = [
            intent.dummy_switch
            for intent in self.schematic.module.netlist.intents
            if intent.HasField("dummy_switch")
            and self._owns(intent.dummy_switch.dummy)
            and self._owns(intent.dummy_switch.switch)
        ]
        if switches:
            problems += techniques.stray_dummy_switches(
                assembled.shapes, switches, self._mosfets()
            )
        if not problems:
            flat = list(_flattened(self.cell, self.schematic, "", {}))
            shapes = [s for s in flat if isinstance(s, Shape)]
            placed = [p for p in flat if isinstance(p, PlacedPin)]
            # A subcell's port in pieces is joined by its placer, where each
            # piece reaches a pin of it; the block's own connectivity is
            # strict.
            exports = self.cell.pins if self.part is not None else ()
            problems += [
                p.message for p in connectivity.check(shapes, self.tech, exports)
            ]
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
        self.cell.turned = self._turned_devices()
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
        # The gaps between the rows held equal, each measured as the rows
        # finally stand, which the sign-off table names.
        self.cell.gaps_alike = _gaps_alike(self.native_rows, self._stated)
        self.cell.no_end_pads = [
            RelaxationStatement(s.nets, s.layers, s.why, s.at)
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
        # The edges at which the cell abuts its neighbours, which a parent
        # that places it reads in its library.
        self.cell.abutting = self._abutting
        # The subcells that the cell places, their checks passed, flattened
        # into it, its last step (subcells.py), and what their drawings drew
        # of each device that their parts own counted as drawn in it.
        parts = {s.part.name: s.part for s in self.subcells}
        devices = {d.name: d for d in self.schematic.module.netlist.devices}
        for path in subcells_lib.flatten(self.cell, self.schematic.module):
            for device in parts[path].devices:
                drawn = _fingers(devices[device])
                self._drawn[device] = self._drawn.get(device, 0) + drawn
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
        allowed = abutment.edge_shapes(self._meeting, self.cell.pins, self.edges)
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
        # The routing's vias' cuts that statements name, by their layer and
        # rectangle, which a `no_end_pads` that names vias covers alone.
        cut_vias = {
            (named.cut.layer, named.cut.rect): named.via for named in self._named_cuts
        }
        unfilled = tuple(s for s in self._stated if isinstance(s, NoNotchFill))
        lines = relaxed_rules.least_width_lines(self.tech, self.cell.shapes)
        box = self._held(self.cell.bbox)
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
        # The cuts of the subcells that the cell places, each its own
        # drawing's, which its own statements answer for: no statement of
        # the cell's covers them, where the cell's metal lands on one as on
        # a child's (relaxed_rules.covers), as the flatten scopes the
        # cell's statements to its own cuts (subcells.py).
        foreign = {
            (shape.layer, shape.rect)
            for instance in self.cell.instances
            if instance.cell.subcell
            for shape in (
                s.transformed(instance.transform) for s in instance.cell.shapes
            )
            if self.tech.is_cut(shape.layer)
        }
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
            foreign=foreign,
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
            cut_vias=cut_vias,
            foreign=foreign,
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
            cut: Shape, line: Shape, statements: Sequence[NoEndPads | NoNotchFill]
        ) -> str:
            return next(
                (
                    s.why
                    for s in statements
                    if relaxed_rules.covers(s, line, cut, cut_vias, foreign)
                ),
                "",
            )

        # Where a flatten can meet two outcomes of one cut, a subcell's own
        # drawing's and its placer's at a subcell's cut, each says the
        # direction of its line, as the pass tells two ends of one cut on
        # one metal apart (subcells.py).
        directed = self.part is not None or bool(foreign)
        self.cell.end_pad_outcomes = [
            EndPadOutcome(
                outcome.cut,
                outcome.line.layer,
                outcome.pad is not None,
                "" if outcome.why == relaxed_rules.STATED_PADS else outcome.why,
                stated_why(outcome.cut, outcome.line, pads)
                if outcome.why == relaxed_rules.STATED_PADS
                else stated_why(outcome.cut, outcome.line, unfilled)
                if outcome.why == relaxed_rules.STATED_FILL
                else "",
                along=(
                    ("y" if outcome.line.rect.height > outcome.line.rect.width else "x")
                    if directed
                    else ""
                ),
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
            foreign,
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
        """The statements of single cuts at vias (`at`), of two cuts, of
        sides and of orders that name a routing object that no lowering's
        graph held, as a picture edit that renames it leaves it, or an order
        stated after the lowerings that held its objects, each a problem; or
        each that names vias or orders, where no lowering drew: a layout
        drawn directly has no routing objects to name."""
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
        for pads in (s for s in self._stated if isinstance(s, NoEndPads)):
            missing = [v for v in pads.at if v not in self._vias_found]
            if missing:
                problems.append(
                    f"{pads}: {' and '.join(missing)} "
                    f"{'is' if len(missing) == 1 else 'are'} no via of the layout's "
                    "routing: name the vias as its routing names them, and again "
                    "after an edit renames them"
                )
        for side in (s for s in self._stated if isinstance(s, Sided)):
            if side.via not in self._vias_found:
                problems.append(
                    f"{side}: {side.via} is no via of the layout's routing: name "
                    "the via as its routing names it, and again after an edit "
                    "renames it"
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
        position. A MIM capacitor or a resistor turned a quarter is recorded
        so in the finished cell (`Cell.turned`), as Magic reads a MIM
        capacitor's width along x, which LVS's reference then swaps."""
        self._check_open()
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
    depth, where they are in it and named as `_flat` names their nets.

    A subcell placed in `cell` (`Cell.subcell`) is transparent, the one rule
    that the rows' placement reads too (rows/instances.rs's `own`): its
    shapes are `cell`'s module's, on its nets, named as `cell`'s own are,
    the blocks that it places at their own paths in it, and its pins are
    claims to its placer, no block's pins."""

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
        if instance.cell.subcell:
            for item in _flattened(instance.cell, block, prefix, outer):
                yield item.transformed(instance.transform)
            continue
        child = block.instance(instance.name)
        for item in _flattened(
            instance.cell,
            child,
            f"{prefix}{instance.name}/",
            connections[instance.name],
        ):
            yield item.transformed(instance.transform)


def _placements(native: NativeRows) -> dict[str, Transform]:
    """Where the rows of cells of ``native`` place their cells, each
    instance's placement, by its name, row by row, left to right."""
    return {p.name: p.transform for r in native.rows for p in r.placements}


def _flat_by_instance(cell: Cell, block: Block) -> list[tuple[str, Shape]]:
    """`_flat`'s shapes of `cell`, each with the instance of `cell` that it
    is in ("" for the cell's own), so that a check of pairs across them
    can leave a child's own pairs to that child's. A subcell placed in it is
    transparent (`_flattened`): its own shapes are the cell's, and the
    blocks that it places are each its own instance."""
    found: list[tuple[str, Shape]] = [("", shape) for shape in cell.shapes]
    connections = {
        i.name: {c.port: c.net for c in i.connections}
        for i in block.module.netlist.instances
    }
    for instance in cell.instances:
        if instance.cell.subcell:
            found += [
                (path, shape.transformed(instance.transform))
                for path, shape in _flat_by_instance(instance.cell, block)
            ]
            continue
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

    def __call__(
        self, parameters: P, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, as `draw` draws it,
        once: given `children` the first time, which a block that places
        others needs, but not again, as the cells of the blocks that it
        places follow from its parameters."""
        key = (parameters.SerializeToString(deterministic=True), id(pdk))
        entry = self._cache.get(key)
        if entry is None:
            entry = (pdk, self.draw(parameters, pdk, children).cell)
            self._cache[key] = entry
        return entry[1]

    def draw(
        self, parameters: P, pdk: Pdk, children: ChildCells | None = None
    ) -> Layout:
        """The layout drawn afresh, without the cache, and finished: its
        cell, what it drew of each device (`drawn`) and its rows'
        description (`describe`), for tests of what was drawn (see
        golden.py). The blocks that it places are `children`, the cells
        that their own layouts drew, given as data (see child_cells.py):
        the build gives a layout action its children's, and a tool or a
        test that draws a parent in its process draws them first
        (`child_cells.drawn`). A block that places none needs none.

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
        pins = parameters_pins_field(parameters, self.name)
        layout = Layout(self.schematic(parameters, pdk), pdk, children)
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


def parameters_pins_field(params: Message, drawer: str) -> str | None:
    """The name of the one top-level repeated `ledare.EdgePin` field of
    `params`, a block's parameters, in which they state where the block's
    pins stand, which a layout generator and a stick diagram's steps find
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
