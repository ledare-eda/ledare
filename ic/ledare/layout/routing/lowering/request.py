"""The lowering's requests as values (decisions/authored_routing.md, "The
lowering is a pure function from data to data, ..."): what its first
request reads (`Request`), its drawing request (`Drawing`) and the room's
(`RoomRequest`). Their mappings are read-only copies and their sequences
tuples, so that nothing that the caller holds changes them; the schematic's
module and the PDK's descriptor, protobuf messages, are copies too. The
native rows are the exception: they stay the rows' placement's
`NativeRows`, held as the caller placed them, whose rows' plans and
dummies the caller could still change, until step 9's MR 8 gives the
lowering rows of its own."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Edge, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering.metric import Conflict
from ic.ledare.layout.routing.lowering.results import Crossed, Decision
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows.native import NativeRows
from ic.ledare.layout.statements import Stated
from ic.ledare.pdk import pdk_pb2


@dataclass(frozen=True)
class Circuit:
    """The schematic that a request draws: its name; its module, whose
    netlist gives the nets in their order and the devices and intents that
    the statements read, and whose ports the lowering checks its exports
    against; and the edges that its ports declare, by port."""

    name: str
    module: circuit_pb2.Module
    edges: Mapping[str, Edge]


@dataclass(frozen=True)
class Placed:
    """What is drawn before the routing that a request draws: every shape
    drawn so far and their extent, None where nothing is; the edges at which
    the cell abuts its neighbours; the parameters' pins' places on the
    edges, by port; the terminals of the matched passives; whether the cell
    is finished; and the native rows, None where there are none."""

    shapes: tuple[Shape, ...]
    extent: Rect | None
    abutting: frozenset[Edge]
    pin_positions: Mapping[str, int]
    matched_terminals: frozenset[Shape]
    frozen: bool
    native_rows: NativeRows | None


@dataclass(frozen=True)
class Request:
    """What the lowering's first request reads (`passes.first`): the rules,
    the PDK's descriptor, from which it builds its `Tech`; the circuit; the
    techniques stated of the layout; what is drawn before the routing; the
    graph, with the pins and objects that it lands on, the layers and the
    spaces of the objects, and the gaps between the rows that a picture's
    declarations hold equal (``alike``, by their place in
    ``NativeRows.adjacent``); and whether the gaps that the layout pins may
    widen in the room of a conflict (``widen``), which its caller reads."""

    rules: pdk_pb2.Pdk
    circuit: Circuit
    stated: tuple[Stated, ...]
    placed: Placed
    graph: Graph
    pins: Mapping[str, Shape]
    objects: Mapping[str, Rect] | None
    object_layers: Mapping[str, Sequence[str]] | None
    object_spaces: Mapping[str, Mapping[str, int]] | None
    alike: tuple[tuple[int, ...], ...]
    widen: bool


@dataclass(frozen=True)
class Drawing:
    """The lowering's drawing request (`passes.drawing`): the first request
    whole, its decision, and the native rows that the caller placed at the
    decision's gaps (``Snapshot.widened``), with the shapes drawn so far as
    the rows stand there and their extent, which placing the rows again
    changes."""

    first: Request
    decision: Decision
    native_rows: NativeRows
    shapes: tuple[Shape, ...]
    extent: Rect | None


@dataclass(frozen=True)
class RoomRequest:
    """The room's request (`passes.room_of`): the failed first request, its
    conflict, the orders that it stated of those that a picture leaves
    open, and the shapes that its discovery found to cross a matched band."""

    request: Request
    conflict: Conflict
    orders: tuple[SpatialOrder, ...]
    crossings: frozenset[Crossed]
