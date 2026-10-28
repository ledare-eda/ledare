"""Layout generators: functions from a block's parameters to its layout.

A layout generator is declared with `@layout(schematic=...)` and lays out the
block that schematic generator builds. It gets the block's parameters and a
`Layout`, which holds the schematic the layout must match, and draws with it
at the level that suits the block:

* `rows`: the schematic's transistors in rows, routed by net (see
  ic/ledare/layout/rows): from the rows written as items, from the top
  down (`"M3 | M4"`, `tap("vdd")`, `row("M1 | M2", sd="up")`,
  `group(name="pair", rows=(...))` around rows that a group holds, and
  `crossing("inp")` between two rows where a pair is to cross the axis),
  whose open decisions the rows engine completes; or from a plan of the rows'
  decisions (`Plan` with a placement `Stack`). `layout.stack(*items)` completes
  local choices for a block to edit; `plan` completes an explicit stack or
  plan. Ports get pins on vertical "m3"
  columns, over the whole height of the cell or, as a plan's `Port` may
  say, from what they join to its top or bottom edge, where the schematic
  says that a parent joins them. It returns what it drew, and where
  (`DrawnRows`), so that a block can draw beside the rows.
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
  names, for anything else; `substrate_tap` and `exclude_fill` for blocks
  without transistors.
* `abut` and `pins_at`: that the cell is drawn to abut its neighbours,
  keeping its shapes their margins (half their spacing, or more for those
  that need more space) from those edges but for the pins and rails that
  meet a neighbour's (see ic/ledare/layout/abutment.py), and where its pins
  stand along their edges, as its parameters state.

Sizes come from the schematic, and every shape has the net it belongs to,
so `finish` checks the connections (shorts and opens, by net name) before
DRC and LVS run, and the pins (see ic/ledare/layout/pinning.py): that each
reaches the edge where the schematic says that a parent joins its port,
and that the rows' pins are what their plan states; and that the rows'
pairs cross the axis in the channels that their plan states, and each
row has the dummies at its ends that its plan states (see
ic/ledare/layout/techniques.py). A finished layout is
a `Cell` named after the schematic's module, with the cells of the blocks
it instantiates placed in it, and the dummy transistors that its rows draw
at their ends, which the schematic doesn't have, reported in it
(`Cell.dummies`), for LVS and the checks that compare its devices with the
schematic's.

Block code may import this module and the public `ic.ledare.layout.routing`
package. This module re-exports what a block needs to write its rows and to write or read a
plan: the items `tap`, `row`, `group` and `crossing`, `Item`, and
`CrossingPlace`, which `crossing` makes; `Plan`, `stack`, `Stack` and its
statements (`Taps`, `Transistors`, `Group`, `Twins`, `Crossing`, `Port`,
`Channel`), `Seg`, `segs` and `tracks`, the choices' types (`Sd`, `Style`,
`Pins`, `Reach`, `Extent`, `Columns`), a segment's side (`Part`), `Row`
and `CellRow`, a row of the cell, `grouped`, which gives a plan's groups
where they stand (`Grouped`), `PlanError`, which
edits, `row(...)` and the plan's other functions raise, and
`style_from_proto`, `pins_from_proto`, `reach_from_proto` and
`columns_from_proto`, which turn a block parameter's enum into the plan's
choice; `resistors`, a row of resistors for `place_rows` (`Resistors`),
and `capacitors`, a row of a capacitor (`Capacitors`); `frame`, rows that
`place_frames` places side by side with others (`Frame`); and the
statements of techniques on native rows that `Layout.state` takes,
`shield`, `clear`, `spacing` and `width`
(`Shielded`, `Cleared`, `Spaced`, `Widened`, `Stated`). Within `rows` and
`stack` and `plan`, an error of completion or drawing is a
`LayoutError` that names the block.

See ic/ledare/docs/layout.md.
"""

from __future__ import annotations

import inspect
import itertools
import os
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from contextlib import contextmanager
from types import FrameType
from typing import Any, Generic, TypeVar, cast, overload

from google.protobuf.message import Message

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.layout import (
    abutment,
    connections,
    connectivity,
    frames,
    mos,
    passives,
    pinning,
    primitives,
    techniques,
)
from ic.ledare.layout import rows as rows_lib
from ic.ledare.layout.cell import Cell, CellError, Instance, Pin, Shape
from ic.ledare.layout.geometry import Rect, Transform
from ic.ledare.layout.rows import DrawnRows, composition
from ic.ledare.layout.rows import mirroring as rows_mirroring
from ic.ledare.layout.rows import native as native_rows
from ic.ledare.layout.rows.composition import DrawnComposition, PlacedStack
from ic.ledare.layout.rows.mirroring import shield_map
from ic.ledare.layout.rows.native import (
    Align,
    AtLeast,
    Capacitors,
    Frame,
    Gap,
    Native,
    NativeContact,
    NativeFrame,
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
from ic.ledare.layout.rows.plan import (
    Access,
    Beside,
    BodyRegion,
    CellRow,
    Channel,
    Columns,
    Corridor,
    Crossing,
    CrossingPlace,
    Edge,
    Extent,
    Group,
    Grouped,
    Item,
    Lane,
    Part,
    PartialRow,
    Passive,
    PassiveStack,
    PassiveTerminal,
    Pins,
    Plan,
    PlanError,
    Port,
    Reach,
    Route,
    Row,
    RowsError,
    Sd,
    Seg,
    Shield,
    Stack,
    Style,
    TapCoverage,
    Taps,
    Terminal,
    Transistors,
    Twins,
    access,
    alignment_from_proto,
    beside,
    capacitor,
    cell_of,
    columns_from_proto,
    corridor,
    crossing,
    group,
    grouped,
    located,
    passive_stack,
    pins_from_proto,
    reach_from_proto,
    resistor,
    route,
    row,
    segs,
    stack,
    stacks,
    style_from_proto,
    tap,
    tracks,
)
from ic.ledare.layout.rows.plan import (
    Spacing as Spacing,
)
from ic.ledare.layout.spacing import Obstacle as _Obstacle
from ic.ledare.layout.spacing import clearance as _clearance
from ic.ledare.layout.spacing import obstacles_of as _obstacles
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.layout.techniques import Cleared, Shielded, Spaced, Stated, Widened
from ic.ledare.parameters_pb2 import EdgePin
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
    "NativeRow",
    "NativeRows",
    "Resistors",
    "resistors",
    "Capacitors",
    "capacitors",
    "Passive",
    "PassiveStack",
    "PassiveTerminal",
    "capacitor",
    "resistor",
    "passive_stack",
    "Access",
    "Corridor",
    "Lane",
    "Route",
    "access",
    "corridor",
    "route",
    "Cell",
    "CellRow",
    "Channel",
    "Columns",
    "Crossing",
    "CrossingPlace",
    "Devices",
    "DrawnRows",
    "DrawnComposition",
    "PlacedStack",
    "Beside",
    "BodyRegion",
    "TapCoverage",
    "beside",
    "Extent",
    "Group",
    "Grouped",
    "Instance",
    "Item",
    "Layout",
    "LayoutError",
    "LayoutGenerator",
    "Part",
    "Pin",
    "Pins",
    "PlanError",
    "Port",
    "Reach",
    "Rect",
    "Row",
    "Stack",
    "Terminal",
    "Plan",
    "stack",
    "Sd",
    "Seg",
    "Shield",
    "Shielded",
    "Cleared",
    "Spaced",
    "Stated",
    "Widened",
    "clear",
    "shield",
    "spacing",
    "width",
    "Shape",
    "Style",
    "Taps",
    "Transform",
    "Transistors",
    "Twins",
    "columns_from_proto",
    "alignment_from_proto",
    "crossing",
    "group",
    "grouped",
    "layout",
    "pins_from_proto",
    "reach_from_proto",
    "row",
    "segs",
    "style_from_proto",
    "tap",
    "tracks",
]

P = TypeVar("P", bound=Message)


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


def width(nets: str | Sequence[str], nm: int) -> Widened:
    """A statement for `Layout.state`: the routed wires of nets `nets` (a
    net, or nets), on each metal from "m2" up, `nm` wide (see
    `techniques.narrow_wires`), which the routing lowering draws them. A
    LayoutError if it names no net, or `nm` isn't a whole number of nm."""
    return _written(techniques.widened(nets, nm))


_S = TypeVar("_S", Shielded, Cleared, Spaced, Widened)


def _width_problem(
    statement: Widened, stated: Sequence[Stated], nets: Collection[str], name: str
) -> str:
    """Why `statement` isn't stated with `stated`, which includes it, in
    `name`, whose nets are `nets`: a net that isn't one of them, or one
    that another width statement sizes otherwise; "" if it can be stated."""
    unknown = sorted(set(statement.nets) - set(nets))
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is not a net' if len(unknown) == 1 else 'are not nets'} of {name}"
        )
    for other in stated:
        if not isinstance(other, Widened) or other.nm == statement.nm:
            continue
        both = sorted(set(other.nets) & set(statement.nets))
        if both:
            return (
                f"{statement}: {' and '.join(both)} {'is' if len(both) == 1 else 'are'} "
                f"already {other.nm / 1000:g} um wide ({other}): a net's wires are "
                "one width"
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
        self._ports = [port.name for port in schematic.module.ports]
        # Fingers drawn of each device; 1 for a drawn passive device.
        self._drawn: dict[str, int] = {}
        self._descriptions: list[str] = []
        # The rows, once drawn, whose pins `finish` checks against their plan.
        self._rows: DrawnRows | DrawnComposition | None = None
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
        # The sides on which the cell abuts its neighbours (`abut`), where
        # `finish` checks the boundary rule.
        self._abutting: frozenset[Edge] = frozenset()
        # Where the pins of ports stand along their edges, as the block's
        # parameters state (`pins_at`): x or y in nm, by port; and what
        # stated them, which `LayoutGenerator.draw` compares with the
        # parameters.
        self._positions: dict[str, int] = {}
        self._pins_stated: list[EdgePin] | None = None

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
                    f"the schematic declares no edge for {pin.port}, so a parent may "
                    "join it anywhere: where its pin stands along an edge means "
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

    def stack(self, *items: Item, name: str = "core") -> Stack:
        """Complete local rows for this schematic and PDK, without drawing.

        Give items from top to bottom, as to `rows`. Edit the returned stack
        with its local editors, then draw it with `rows(core)`. This builds a
        new stack; to edit an existing Plan and retain its ID history, use
        `plan.with_placement(edited_stack)`.
        """
        return self._plan_items(
            items, _caller(inspect.currentframe()), name=name
        ).placement

    def _plan_items(
        self, items: tuple[Item, ...], call: FrameType | None, *, name: str = "core"
    ) -> Plan[Stack]:
        """Read row items at their declaration and complete the ordinary plan."""
        try:
            placement = Stack(
                name=name,
                rows=rows_lib.rows_of(items, call),
                source=(
                    None
                    if call is None
                    else f"{os.path.basename(call.f_code.co_filename)}:{call.f_lineno}"
                ),
            )
        except rows_lib.RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        return self.plan(placement)

    @overload
    def plan(self, placement: Stack | Plan[Stack]) -> Plan[Stack]: ...

    @overload
    def plan(self, placement: Beside | Plan[Beside]) -> Plan[Beside]: ...

    def plan(self, placement: Stack | Beside | Plan) -> Plan:
        """Complete a placement graph for this schematic, without drawing it."""
        devices = self._mosfets()
        try:
            plan = (
                placement if isinstance(placement, Plan) else Plan(placement=placement)
            )
            for local in stacks(plan.placement):
                self._check_pairs(local.rows)
                self._check_shields(local)
            if isinstance(plan.placement, Beside):
                completed = composition.complete(
                    self.tech,
                    cast("Plan[Beside]", plan),
                    devices,
                    self._ports,
                    self._passives(),
                    self.schematic.edges,
                    sensitive=self.schematic.sensitive,
                    aggressors=self.schematic.aggressors,
                )
            else:
                completed = rows_lib.complete(
                    self.tech,
                    cast("Plan[Stack]", plan),
                    devices,
                    self._rows_ports(plan.placement.rows, devices),
                    edges=self.schematic.edges,
                    sensitive=self.schematic.sensitive,
                    aggressors=self.schematic.aggressors,
                )
            for local in stacks(completed.placement):
                self._check_shields(local)
            return completed
        except rows_lib.RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error

    @overload
    def rows(self, plan: Plan[Beside] | Beside, /) -> DrawnComposition: ...

    @overload
    def rows(self, plan: Plan[Stack] | Stack, /) -> DrawnRows: ...

    @overload
    def rows(self, *items: Item) -> DrawnRows: ...

    def rows(
        self, *items: Item | Plan | Stack | Beside
    ) -> DrawnRows | DrawnComposition:
        """Complete and draw row items, a stack, or draw a completed plan.

        Items are given from top to bottom: row strings, `tap`, `row`, `group`
        and `crossing`. They make one stack named "core". To edit its local
        routing first, use `stack`; to name an uncompleted stack explicitly,
        use the module's `stack(name, rows=...)` constructor.

        A Stack, Beside or Plan must be the only argument. Each stack owns its
        axis and local routing. Beside composes independent stacks in one module
        and returns DrawnComposition; a single stack returns DrawnRows.
        """
        if self._descriptions:
            raise LayoutError(
                f"{self.schematic.name}: rows draws one set of rows per cell, at "
                "the origin; put every row in one plan"
            )
        if len(items) == 1 and isinstance(items[0], (Plan, Stack, Beside)):
            supplied = items[0]
            if isinstance(supplied, Plan):
                plan = supplied
            elif isinstance(supplied, Stack) and supplied.channels:
                plan = Plan(placement=supplied)
            else:
                plan = self.plan(supplied)
        else:
            # rows_of rejects a Stack or Plan mixed among row items.
            plan = self._plan_items(
                cast("tuple[Item, ...]", items), _caller(inspect.currentframe())
            )
        devices = self._mosfets()
        try:
            for local in stacks(plan.placement):
                self._check_shields(local)
            drawn: DrawnRows | DrawnComposition
            if isinstance(plan.placement, Beside):
                drawn = composition.draw(
                    self.tech,
                    cast("Plan[Beside]", plan),
                    devices,
                    self._ports,
                    self.schematic.edges,
                    self._passives(),
                )
            else:
                ports = self._rows_ports(plan.placement.rows, devices)
                drawn = rows_lib.draw(
                    self.tech,
                    cast("Plan[Stack]", plan),
                    devices,
                    ports,
                    self.schematic.edges,
                )
            for local in stacks(plan.placement):
                self._check_pairs(local.rows, planned=True)
        except rows_lib.RowsError as error:
            raise LayoutError(f"{self.schematic.name}: {error}") from error
        for shape in drawn.shapes:
            self.cell.add(shape.layer, shape.rect, shape.net)
        for pin in drawn.pins:
            self.cell.pin(pin.net, pin.layer, pin.rect)
        for device, fingers in drawn.fingers.items():
            self._drawn[device] = self._drawn.get(device, 0) + fingers
        self._dummies += drawn.dummies
        self._descriptions.append(drawn.description)
        self._rows = drawn
        return drawn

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
        ``auto``. ``rail_widths`` states, by a tap row's name, how tall to
        draw its "m1" rail, in nm, for a rail that carries current: at least
        the least that holds a via's pad either way, which every other rail
        is, and an even number of grid steps; the rows placed again keep it.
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
            )
            self._check_pairs(
                [r for r in rows if not isinstance(r, PassiveRow)],
                planned=True,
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
            )
            self._check_pairs(
                [r for r in rows if not isinstance(r, PassiveRow)],
                planned=True,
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
                f"{self.schematic.name}: rows/place_rows draws one set of rows per cell"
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
            self.cell.add(shape.layer, shape.rect, shape.net)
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
        those that the lowering may widen are kept (``_frames_widened``).
        Refused once anything else is drawn, before place_rows or after it,
        which would no longer stand where the rows are."""
        native = self._native_rows
        name = self.schematic.name
        if native is None:
            raise LayoutError(f"{name}: no native rows to place again")
        if self.cell.frozen:
            raise LayoutError(f"{name} is finished and can't change")
        if self._drawn_counts() != self._after_rows or any(self._before_rows):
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
            if native.frames:
                moved = self._frames_widened(native, gaps, apart)
            else:
                moved = native_rows.place(
                    self.tech,
                    [r.declaration for r in native.rows],
                    self._mosfets(),
                    resistors=self._resistors(),
                    capacitors=self._capacitors(),
                    gaps=gaps,
                    stated=native.stated,
                    rail_widths=native.rail_widths,
                )
        except RowsError as error:
            raise LayoutError(f"{name}: {error}") from error
        start, end, description = self._native_at
        if len(moved.shapes) != end - start:
            raise LayoutError(f"{name}: the rows placed again draw other shapes")
        self.cell.shapes[start:end] = list(moved.shapes)
        self._descriptions[description] = moved.description
        self._native_rows = moved
        return moved

    def _frames_widened(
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
                f"{self.schematic.name}: the rows are placed again with "
                f"{len(gaps)} gaps, where they have {len(native.adjacent)}"
            )
        if len(apart) != len(native.frame_gaps):
            raise LayoutError(
                f"{self.schematic.name}: the frames are placed again with "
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
            self._mosfets(),
            resistors=self._resistors(),
            capacitors=self._capacitors(),
            gaps=native.frame_gaps,
            align=native.align,
            rail_widths=native.rail_widths,
            at=at,
            apart=list(apart),
        )

    @contextmanager
    def _restoring_rows(self) -> Iterator[None]:
        """Within, a lowering that fails leaves the native rows where they
        stood before it, though it placed them again wider (``_widened``),
        so that its caller's rows are the layout's again. What else it
        stated stays: a draw's techniques (``state``), which a draw again
        of the same picture states alike."""
        native = self._native_rows
        start, end, description = self._native_at
        shapes = self.cell.shapes[start:end]
        described = self._descriptions[description] if native is not None else ""
        try:
            yield
        except BaseException:
            if native is not None and self._native_rows is not native:
                self.cell.shapes[start:end] = shapes
                self._descriptions[description] = described
                self._native_rows = native
            raise

    def state(self, *statements: Stated) -> None:
        """States techniques of the routing on the native rows
        (`place_rows`), which `finish` checks from the drawn cell, whoever
        drew it: a net's columns shielded by a supply's or ground's
        (`shield`), rows kept clear of other nets' metal (`clear`), nets'
        metal kept a distance from other nets' (`spacing`), and nets' wires
        drawn wider than their layers' least (`width`). A routing
        picture's `draw` states its own so (see ic/ledare/docs/pictures.md,
        "Techniques"). Raises a LayoutError, and states none of them, if one
        can't hold here: before `place_rows` or after `finish`, in a layout
        of the rows engine, whose plans state their own; rows that aren't
        placed; a shield that isn't a supply or ground port, or a net
        shielded by two; a spacing of a net that isn't the schematic's, or
        of a net from its own shield, which must stand beside it; a width of
        a net that isn't the schematic's, or of a net stated another width."""
        if not statements:
            return
        name = self.schematic.name
        native = self._native_rows
        if self.cell.frozen:
            raise LayoutError(f"{name} is finished and can't change")
        if self._rows is not None:
            raise LayoutError(
                f"{name}: rows' plans state their own techniques "
                '(Stack.shield, group(columns="clear")); Layout.state is for '
                "routing on native rows (place_rows)"
            )
        if native is None:
            raise LayoutError(f"{name}: state techniques after place_rows")
        power = {
            p.name
            for p in self.schematic.module.ports
            if p.role in (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
        }
        shields = {s.net: s.by for s in self._stated if isinstance(s, Shielded)}
        nets = set(self.schematic.module.netlist.nets)
        stated = [*self._stated, *statements]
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
                    wrong = (
                        f"{statement}: {statement.net} is already shielded by {held_by}"
                    )
            elif not wrong and isinstance(statement, Cleared):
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
                wrong = _width_problem(statement, stated, nets, name)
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
            if wrong:
                raise LayoutError(f"{name}: {wrong}")
        for statement in statements:
            if statement not in self._stated:
                self._stated.append(statement)

    def _routed_spacing_problem(self, statement: Spaced) -> str:
        """Why the routing lowering can't keep `statement` here (a spacing of
        a net from its own shield, `_spaced_from_shield`); "" if it can."""
        if self.cell.frozen:
            return f"{statement}: {self.schematic.name} is finished"
        return _spaced_from_shield(statement, [*self._stated, statement])

    def _routed_width_problem(self, statement: Widened) -> str:
        """Why the routing lowering can't draw `statement` here (a net of
        another width, stated already); "" if it can."""
        if self.cell.frozen:
            return f"{statement}: {self.schematic.name} is finished"
        return _width_problem(
            statement,
            [*self._stated, statement],
            set(self.schematic.module.netlist.nets),
            self.schematic.name,
        )

    def _keep_routed_spacings(self, statements: Sequence[Spaced | Widened]) -> None:
        """The spacings and widths that the routing lowering kept
        (`Design.spacing`, `Design.width`), for `finish` to check in the
        drawn cell as it checks those that `state` takes, whether or not the
        rows are native."""
        for statement in statements:
            if statement not in self._stated:
                self._stated.append(statement)

    def _check_shields(self, plan: Stack) -> None:
        if not plan.shields:
            return
        power = {
            p.name
            for p in self.schematic.module.ports
            if p.role in (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
        }
        _, image = rows_mirroring.mirror_map(plan.cell_rows(), self._mosfets())
        for twin in plan.twins:
            image[twin.first], image[twin.second] = twin.second, twin.first
        mates = {Seg(net): Seg(other) for net, other in image.items()}
        for shield in plan.shields:
            for by in sorted(set(shield_map((shield,), mates).values())):
                if by not in power:
                    raise rows_lib.RowsError(
                        located(
                            shield.source,
                            f"{shield!r}: effective shield {by} is not a supply or ground port",
                        )
                    )

    def _mosfets(self) -> dict[str, circuit_pb2.Mosfet]:
        """The schematic's MOSFETs, by name."""
        return {
            device.name: device.mosfet
            for device in self.schematic.module.netlist.devices
            if device.WhichOneof("kind") == "mosfet"
        }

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

    def _passives(self) -> dict[str, circuit_pb2.Device]:
        return {
            device.name: device
            for device in self.schematic.module.netlist.devices
            if device.WhichOneof("kind") in ("pdk_resistor", "pdk_capacitor")
        }

    def _rows_ports(
        self, rows: Sequence[PartialRow], devices: Mapping[str, circuit_pb2.Mosfet]
    ) -> list[str]:
        """The ports on the transistors and taps of `rows`, in their groups
        or not: those that get pins on the rows' columns."""
        cells = cell_of(rows)
        names = {
            n
            for row in cells
            if isinstance(row, Transistors)
            for n in row.left + (row.right or ())
        }
        nets = {row.net for row in cells if isinstance(row, Taps)}
        for name in names & set(devices):
            m = devices[name]
            nets.update((m.d, m.g, m.s, m.b))
        return [port for port in self._ports if port in nets]

    def _check_pairs(
        self,
        rows: Sequence[PartialRow],
        planned: bool = False,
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
        match them, mirrored pairs. `rows` are those that items state
        (`rows_lib.rows_of`), each with the line that wrote it as its
        source, or, if `planned`, a plan's, which has been validated: a
        problem of a row then starts with its source and its statement, and
        a problem of the pairs says "the plan mirrors" where items' says
        "the rows mirror"; `passive`, native placement's passive rows,
        whose problems start with the row: a capacitor row's capacitor is
        in a row without an axis. The cell's rows are checked,
        those of groups in their places."""
        cells: tuple[CellRow, ...] = cell_of(rows)
        listed: tuple[CellRow | PassiveRow, ...] = (*cells, *passive)
        pictured = rows_mirroring.images(cells)
        for k, passive_row in enumerate(passive, start=len(cells)):
            for device, image in passive_row.images().items():
                pictured.setdefault(device, (image, k))
        if not pictured:
            return
        mirrors = "the plan mirrors" if planned else "the rows mirror"

        def at(k: int, text: str) -> str:
            """`text` about the cell's row `k`, after where it was written."""
            stated = listed[k]
            if isinstance(stated, PassiveRow):
                return f"{stated!r}: {text}"
            if planned:
                return located(stated.source, f"{stated!r}: {text}")
            return located(stated.source, text)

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
        # Each device drawn, and the first row it is in.
        drawn: dict[str, int] = {}
        for k, r in enumerate(listed):
            if isinstance(r, Transistors):
                for name in r.left + (r.right or ()):
                    drawn.setdefault(name, k)
            elif isinstance(r, PassiveRow):
                for name in r.names:
                    drawn.setdefault(name, k)
        for device, k in sorted(drawn.items()):
            for pairs, verb in kinds:
                if device in pairs and device not in pictured:
                    problems.append(
                        at(
                            k,
                            f"the schematic {verb} {device} with {pairs[device]}, "
                            f"but {device} is in no row with an axis",
                        )
                    )
        if problems:
            raise RowsError("; ".join(problems))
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
        """What has been drawn, for people: the rows, their tracks and
        columns."""
        return "\n\n".join(self._descriptions)

    @property
    def plans(self) -> tuple[Plan, ...]:
        """The plans of the rows that have been drawn, as drawn: one, as a
        cell has one set of rows, or none. The checks from the cell
        (ic/ledare/layout/techniques.py) hold the cell's shapes to the
        techniques that they state: `finish` runs them, and a block's tests
        can, on the layout that `LayoutGenerator.draw` returns. A block
        placed in another comes from its generator's cache as a cell, so
        its plans are its own layout's, which its own tests check."""
        return () if self._rows is None else (self._rows.plan,)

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
            drawing = passives.resistors(
                self.tech,
                [(name, device.pdk_resistor) for name, device in found],
                flipped,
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

    def connect(self, net: str, y: int | None = None, width: int | None = None) -> int:
        """Joins the pins of `net` on the placed blocks with a horizontal
        wire on "m4" at `y` (by default, the lowest place where it and its
        vias keep clear of other nets), with vias down to each pin. If `net`
        is a port of this block, the wire spans the whole cell and is its
        pin. Returns the wire's y.

        The blocks' pins are vertical: rows' columns on "m3", over their
        cell's height, so that blocks side by side can be joined anywhere
        along them, or reaching their cell's top or bottom edge from what
        they join, where their schematic says that a parent joins them; the
        wire is then at a height that all the pins it joins reach. Pins of
        other shapes are joined in the same way where the pad of the via on
        each, on its layer, fits within its height: not on an "m1" run of
        the least width (the voltage divider's authored construction's
        `out`, on its resistors' heads), which a picture's pins on "m3"
        avoid, and which connect refuses, naming the pin and both heights.
        `width` defaults to the minimum. Connect a port's pins after placing
        every block, so that its wire spans them all.
        """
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
        landings: list[tuple[Pin, int, int]] = []
        for name, port, pin in owned:
            stack = primitives.via(
                tech,
                pin.layer,
                "m4",
                tech.snap_down(pin.rect.cx),
                0,
                net,
                landed=(pin.layer, "m4"),
            )
            rects = [shape.rect for shape in stack if shape.layer == pin.layer]
            bottom, top = min(r.y0 for r in rects), max(r.y1 for r in rects)
            if pin.rect.height < top - bottom:
                which = port if port == net else f"{port} (on {net})"
                raise LayoutError(
                    f"{name}'s pin of {which} on {pin.layer}, y = "
                    f"{pin.rect.y0 / 1000:g} to {pin.rect.y1 / 1000:g} um, is "
                    f"{pin.rect.height / 1000:g} um tall, shorter than the "
                    f"{(top - bottom) / 1000:g} um pad of the via that connect "
                    "lands on it: give the block a pin at least as tall, such as "
                    "a column on m3"
                )
            landings.append((pin, bottom, top))
        low = max(pin.rect.y0 - bottom for pin, bottom, _ in landings)
        high = min(pin.rect.y1 - top for pin, _, top in landings)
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
        if y is None:
            y = self._free_y(net, at_zero, low, high)
        elif not low <= y <= high:
            raise LayoutError(
                f"a wire of {net} at y = {y / 1000:g} um would leave its pins, "
                f"which it can join from {low / 1000:g} to {high / 1000:g} um"
            )
        trunk, *vias = shapes(y)
        for shape in (trunk, *vias):
            self.cell.add(shape.layer, shape.rect, shape.net)
        if net in self._ports:
            self.cell.pin(net, "m4", trunk.rect)
        return y

    def _ports_on(self, instance: Instance, net: str) -> list[str]:
        """The ports of `instance` connected to `net`."""
        for proto in self.schematic.module.netlist.instances:
            if proto.name == instance.name:
                return [c.port for c in proto.connections if c.net == net]
        raise LayoutError(f"{instance.name} is not an instance of the schematic")

    def _free_y(self, net: str, at_zero: list[Shape], low: int, high: int) -> int:
        """The lowest y from `low` to `high` at which `at_zero`, shapes of
        `net` drawn at y = 0, keep the rules' space (see `_obstacles`) from
        the shapes drawn so far on their layers (see `_drawn_shapes`). They
        may join shapes of `net` instead, and then come as close as they
        like to the shapes those touch, which are one polygon with them,
        where metal of that polygon fills the gap between them: else the
        gap is a notch in it, which the space rule covers too (a via's pad
        on a pin, a little wider than the pin, just above the pad of the
        via that the pin starts at)."""
        tech = self.tech
        layers = {s.layer for s in at_zero if tech.is_conductor(s.layer)}
        mine = [o for o in _obstacles(tech, at_zero) if o.shape.layer in layers]
        others: dict[str, list[_Obstacle]] = {layer: [] for layer in layers}
        for o in _obstacles(tech, self._drawn_shapes()):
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
                return connections.joined(rect, b.shape.rect, [rect, *metal])

            return all(
                rect.distance(b.shape.rect) >= max(a.space, b.space)
                or (polygon.get(id(b)) in joined and filled(b))
                for b in obstacles
            )

        # The lowest y is `low`, or where one of the shapes is just above
        # another.
        candidates = {low}
        for a in mine:
            for b in others[a.shape.layer]:
                candidates.add(
                    b.shape.rect.y1 + max(a.space, b.space) - a.shape.rect.y0
                )
        for y in sorted(tech.snap_up(c) for c in candidates):
            if y > high:
                break
            if y >= low and all(clear(a, y) for a in mine):
                return y
        raise LayoutError(f"no room for a wire of {net} across the blocks")

    def _drawn_shapes(self) -> list[Shape]:
        """Every shape drawn so far, where it is, with nets named as in this
        cell: the cell's, the placed blocks', the resistors' and capacitors'
        (which join the cell when it is finished), and the columns', over
        the height drawn so far."""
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
        self.cell.add(layer, rect, net)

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
            self.add(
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
        pitch = self._column_width(layer) + self.tech.space(layer)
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

    def route(self, net: str, start: Shape, x: int, layer: str = "m3") -> None:
        """Joins `start`, a shape of `net` (e.g. a device's terminal), to a
        column of `net` at x on `layer`: a wire on the shape's layer from its
        centre straight across to x, and vias there to `layer`."""
        if start.net != net:
            raise LayoutError(f"{start.layer} {start.rect} is {start.net}, not {net}")
        y = self.tech.snap_down(start.rect.cy)
        if not start.rect.x0 <= x <= start.rect.x1:
            self.wire(net, start.layer, (self.tech.snap_down(start.rect.cx), y), (x, y))
        conductors = self.tech.conductors
        low, high = sorted((start.layer, layer), key=conductors.index)
        if low != high:
            self.via(net, x, y, low, high)

    def via(
        self,
        net: str,
        x: int,
        y: int,
        bottom: str,
        top: str,
        horizontal: Mapping[str, bool] | None = None,
        landed: Collection[str] = (),
    ) -> None:
        """A stack of vias at (x, y) from conductor `bottom` up to `top`, with
        their pads. `horizontal` says, by conductor, whether a pad's long
        side runs along x (by default along y on "m1", "m3", ...); pads on
        the conductors in `landed` are on wires of the net, so they needn't
        have the metal's minimum area themselves."""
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
            )
        except TechError as error:
            raise LayoutError(str(error)) from error
        for shape in shapes:
            self.add(shape.layer, shape.rect, shape.net)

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
            self.add(shape.layer, shape.rect.moved(0, dy), shape.net)
        assert row.rail is not None
        return Shape("m1", row.rail.moved(0, dy), net)

    def exclude_fill(self, rect: Rect) -> None:
        """Marks `rect` as an area that the foundry's fill leaves out, on the
        PDK's fill exclusion layer, if it has one (GF180MCU's NDMY): large
        areas without diffusion, such as capacitor arrays, otherwise break
        rules that fill would meet (DCF.1a)."""
        if self.tech.rules.fill_exclusion:
            self.add(self.tech.rules.fill_exclusion, rect)

    def pin(self, net: str, layer: str, rect: Rect) -> None:
        """Marks port `net` on `rect`, which must be on a shape of the net on
        conductor `layer`, one that has pin layers (a metal)."""
        if net not in self._ports:
            raise LayoutError(f"{self.schematic.name} has no port {net!r}")
        if not self.tech.has(layer) or not self.tech.layer(layer).HasField("pin"):
            raise LayoutError(f"{self.pdk.name} has no pin layer for {layer!r}")
        self.cell.pin(net, layer, rect)

    # --- Finishing ---------------------------------------------------------

    def finish(self) -> Cell:
        """The finished layout, after checking that it has every device,
        block and port of the schematic, that each module has one layout
        in its hierarchy, and that its shapes connect as their nets say;
        with the dummies that its rows drew reported in it
        (`Cell.dummies`), each named `dummy1`, `dummy2`, ..., by a
        number that no device or instance of the module has as its
        name."""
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
                self.cell.add(shape.layer, shape.rect, shape.net)
        if self._columns:
            box = self.cell.bbox
            for net, layer, x, wide in self._columns:
                rect = Rect(x - wide // 2, box.y0, x - wide // 2 + wide, box.y1)
                self.cell.add(layer, rect, net)
                if net in self._ports:
                    self.cell.pin(net, layer, rect)
        problems: list[str] = []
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
        if isinstance(self._rows, DrawnComposition):
            problems += frames.check(
                self.tech,
                self.cell,
                self.schematic.package,
                self._rows,
                self._named_dummies(),
            )
            problems += connections.check(
                self.tech,
                self.cell,
                self._rows,
                self.schematic.module,
                obstacle_shapes=(
                    list(_flat(self.cell, self.schematic, "", {}))
                    if self.cell.instances
                    else None
                ),
            )
        elif self._rows is not None:
            plan = self._rows.plan.placement
            problems += pinning.unplanned(
                self.tech, self._rows.pins, self.cell.shapes, self._rows.bbox, plan
            )
            problems += techniques.misplaced(self.cell.shapes, self._rows.bbox, plan)
            problems += techniques.undummied(
                self.cell.shapes, self._rows.bbox, plan, self._mosfets()
            )
            problems += techniques.uncleared(
                self.cell.shapes, self._rows.bbox, plan, self._mosfets()
            )
            problems += techniques.unshielded(
                self.tech, self.cell.shapes, self._rows.bbox, plan, self._mosfets()
            )
            problems += techniques.unspaced(
                self.tech, self.cell.shapes, self._rows.bbox, plan, self._mosfets()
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
            shapes = [s for s in self.cell.shapes if s not in passive]
            stacks: list[tuple[list[CellRow], list[Shape], Rect]] = []
            for placed in native.frames or (None,):
                own = (
                    {(s.layer, s.rect) for s in placed.shapes}
                    if placed is not None
                    else None
                )
                stacks.append(
                    (
                        [
                            r.declaration
                            for r in native.rows
                            if not isinstance(r.declaration, PassiveRow)
                            and (placed is None or r.frame == placed.name)
                        ],
                        shapes
                        if own is None
                        else [s for s in shapes if (s.layer, s.rect) in own],
                        native.bbox if placed is None else placed.envelope,
                    )
                )
            for cells, own_shapes, box in stacks:
                problems += techniques.undummied(
                    own_shapes,
                    box,
                    Stack(name="native", rows=tuple(cells)),
                    self._mosfets(),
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
                for cells, own_shapes, box in stacks:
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
                    drawn,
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
        if not problems:
            shapes = list(_flat(self.cell, self.schematic, "", {}))
            problems += [p.message for p in connectivity.check(shapes, self.tech)]
        if problems:
            description = self.describe()
            raise LayoutError(
                f"{name}:\n  "
                + "\n  ".join(problems)
                + (f"\n\nRows:\n{description}" if description else "")
            )
        for device in self._named_dummies():
            self.cell.dummy(device)
        self.cell.freeze()
        return self.cell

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


def _caller(frame: FrameType | None) -> FrameType | None:
    """Where a block called the function whose frame is `frame`."""
    return None if frame is None else frame.f_back


def _fingers(device: circuit_pb2.Device) -> int:
    """How many fingers of `device` a layout draws; for a resistor or
    capacitor, its multiplier (a strip or plate each)."""
    kind = device.WhichOneof("kind")
    if kind == "mosfet":
        return device.mosfet.fingers * device.mosfet.multiplier
    if kind == "pdk_resistor":
        return device.pdk_resistor.multiplier
    if kind == "pdk_capacitor":
        return device.pdk_capacitor.multiplier
    return 1


class Devices:
    """Resistors or capacitors of the schematic as drawn, where they are.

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


def _flat(
    cell: Cell, block: Block, prefix: str, outer: Mapping[str, str]
) -> Iterator[Shape]:
    """The shapes of `cell` and of the cells placed in it, where they are in
    `cell`, with nets named as in the top cell: a block's ports by the nets
    they are connected to, its other nets by their path ("X1/n3")."""

    def name(net: str) -> str:
        return outer.get(net, prefix + net) if net else ""

    for shape in cell.shapes:
        yield Shape(shape.layer, shape.rect, name(shape.net))
    if cell.external is not None:
        for pin in cell.pins:
            yield Shape(pin.layer, pin.rect, name(pin.net))
    connections = {
        i.name: {c.port: name(c.net) for c in i.connections}
        for i in block.module.netlist.instances
    }
    for instance in cell.instances:
        child = block.instance(instance.name)
        for shape in _flat(
            instance.cell,
            child,
            f"{prefix}{instance.name}/",
            connections[instance.name],
        ):
            yield shape.transformed(instance.transform)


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

    Generators are pure, so layouts are cached by parameters and PDK.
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
        self._cache: dict[tuple[bytes, str], Cell] = {}

    def __call__(self, parameters: P, pdk: Pdk) -> Cell:
        key = (parameters.SerializeToString(deterministic=True), pdk.name)
        cell = self._cache.get(key)
        if cell is None:
            cell = self.draw(parameters, pdk).cell
            self._cache[key] = cell
        return cell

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
        checks."""
        names = _stated_fields(parameters)
        if len(names) > 1:
            raise LayoutError(
                f"{self.name}: the parameters have {len(names)} fields of stated "
                f"pins ({', '.join(names)}): a block states where its pins stand "
                "in one top-level repeated ledare.EdgePin field"
            )
        layout = Layout(self.schematic(parameters, pdk), pdk)
        try:
            self._build(parameters, layout)
        except (CellError, TechError) as error:
            raise LayoutError(f"{self.name}: {error}") from error
        for name in names:
            stated = list(getattr(parameters, name))
            if not stated or layout._pins_stated == stated:
                continue
            ports = ", ".join(pin.port for pin in stated)
            raise LayoutError(
                f"{self.name}: the parameters state where the pins of {ports} "
                f"stand ({name}), but the layout doesn't give them to "
                "Layout.pins_at, so nothing puts the pins there: draw the block "
                "with a layout that places its pins where they are stated"
            )
        layout.finish()
        return layout


def _stated_fields(params: Message) -> list[str]:
    """The names of the top-level repeated `ledare.EdgePin` fields of
    `params`'s message type, which state where a block's pins stand."""
    descriptor = params.DESCRIPTOR
    pin = EdgePin.DESCRIPTOR
    assert descriptor is not None and pin is not None
    return [
        field.name
        for field in descriptor.fields
        if field.is_repeated
        and field.message_type is not None
        and field.message_type.full_name == pin.full_name
    ]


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
