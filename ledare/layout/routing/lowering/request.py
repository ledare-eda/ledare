"""The lowering's requests as values (decisions/routing.md, "The
lowering is a pure function from data to data, ..."): what its first
request reads (`Request`), its drawing request (`Drawing`) and the room's
(`RoomRequest`). Their mappings are read-only copies and their sequences
tuples, so that nothing that the caller holds changes them; the schematic's
module and the PDK's descriptor, protobuf messages, are copies too, and the
native rows the lowering's own values (`rows.Rows`)."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from typing import Literal

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Edge, Shape
from ledare.layout.geometry import Rect
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowering.metric import Conflict
from ledare.layout.routing.lowering.results import Crossing, Decision
from ledare.layout.routing.lowering.rows import Object, Rows
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.statements import Stated
from ledare.pdk import pdk_pb2


@dataclass(frozen=True)
class Circuit:
    """The schematic that a request draws: its name; its module, whose
    netlist gives the nets in their order and the devices and intents that
    the statements read, and whose ports the lowering checks its exports
    against; the edges that its ports declare, by port; and whether it
    draws a subcell's own drawing, a cut of the block's circuit, whose
    statement of the same metal may name part of a matched group."""

    name: str
    module: circuit_pb2.Module
    edges: Mapping[str, Edge]
    cut: bool = False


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
    native_rows: Rows | None


# The rule by which a request completes the orders that the graph leaves
# open (decisions/routing.md, "Every layout completes its
# orders in the lowering's solve, ..."): the IR's, every relation that keeps
# two objects apart, none preferred, by line first; or the IR's with each
# pair's relations reversed, under which framework_tests's soundness test
# lowers the blocks' layouts ("The separation proof holds whatever the solve
# prefers, ...").
Rule = Literal["rule", "reversed"]


@dataclass(frozen=True)
class Request:
    """What the lowering's first request reads (passes.rs's `first`): the rules,
    the PDK's descriptor, from which it builds its `Tech`; the circuit; the
    techniques stated of the layout; what is drawn before the routing; the
    graph, with the pins that it lands on and the objects that it keeps its
    shapes from, as records (`Object`); whether the gaps that the layout
    pins may widen in the room of a conflict (``widen``), which its caller
    reads; and the rule by which it completes the orders that the graph
    leaves open (``completion``, `Rule`), the IR's unless a test perturbs
    it. The gaps between the rows that it holds equal are its statements'
    (`Alike`, least_gaps.rs's `stated_alike`)."""

    rules: pdk_pb2.Pdk
    circuit: Circuit
    stated: tuple[Stated, ...]
    placed: Placed
    graph: Graph
    pins: Mapping[str, Shape]
    objects: Mapping[str, Object] | None
    widen: bool
    completion: Rule = "rule"


@dataclass(frozen=True)
class Drawing:
    """The lowering's drawing request (passes.rs's `drawing`): the first request
    whole, its decision, and the native rows that the caller placed at the
    decision's gaps (``Snapshot.widened``), with the shapes drawn so far as
    the rows stand there and their extent, which placing the rows again
    changes."""

    first: Request
    decision: Decision
    native_rows: Rows
    shapes: tuple[Shape, ...]
    extent: Rect | None


@dataclass(frozen=True)
class RoomRequest:
    """The room's request (passes.rs's `room_of`): the failed first request, its
    conflict, the orders that it stated of those that a picture leaves
    open, and the shapes that its discovery found to cross a matched band."""

    request: Request
    conflict: Conflict
    orders: tuple[SpatialOrder, ...]
    crossings: frozenset[Crossing]
