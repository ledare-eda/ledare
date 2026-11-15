"""The lowering's trace (proposals/lowering_in_rust.md, "Comparing"), for
comparing it with the Rust that replaces it: a test-only hook that patches
the library when it is imported, so that its sources stay as they are, as
the solve hashing of lowering.md's steps 9 to 11 did. Within `recording`,
each request of the lowering (`passes.first`, `drawing`, `room_of`,
`needed_room`) writes a trace (trace.proto) of its events, in order:

- ``assembled``: each pass's footprints and constraints, as
  `graph_footprints.assembled` returns them, before the discovery;
- ``discovered``: what the pass's discovery found, as
  `assembly._orders_opened` gives it to the one solve;
- ``model``: each `IntegerMetric` built, with the work that it carries in
  from the metric before it, which `Constraints.settle` gives the metric
  that it builds, 0 for any other;
- ``solve``, ``minimum``, ``anchored``, ``conflict``: each call on a
  metric, but one within another of its calls, its arguments and its
  result or its failure;
- ``native``: each call of the native solver (`_cpsat`) within a request,
  of the metric whose rows it was given, else whose call is under way, else
  the one built last;
- ``drawn``: what each pass drew (`assembly._realized`).

Outside `recording`, the patches call through and record nothing. A
request asked within another, as a room within a failing lowering, traces
on its own. Each patched function is wrapped where it is defined, and the
modules that import it by name, which its callers reach it through, hold
the wrapper (`IMPORTED`): the package's exports. The hook reads what the
library computes and changes nothing of it."""

from __future__ import annotations

import contextlib
import functools
import hashlib
import inspect
import struct
import sys
from collections.abc import Callable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from types import ModuleType
from typing import Any

import numpy as np

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing import graph_messages
from ic.ledare.layout.routing.lowering import (
    _cpsat,
    assembly,
    graph_footprints,
    metric,
    passes,
    trace_pb2,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Conflict,
    ConstraintError,
    Fault,
    IntegerMetric,
    OutOfBudget,
    Row,
    Unanchored,
    WorkLimit,
)

# The lowering's requests, each a trace's entry.
ENTRIES = ("first", "drawing", "room_of", "needed_room")

# The native solver's entries.
NATIVE = ("solve", "minimize", "narrow")


def bits(value: float) -> int:
    """The bits of ``value``, a double, as the trace keeps a float."""
    (found,) = struct.unpack("<Q", struct.pack("<d", value))
    return found


@dataclass(eq=False)
class _Request:
    """A request's trace as it is written: its message; each metric built,
    held for the request so that no other takes its place, by its place
    among the trace's models, numbered as built; each metric's model event's
    own message, whose carried work `Constraints.settle` fills in where it
    builds the metric; and each metric's rows' first array, which its
    native calls are given, held, by its id."""

    trace: trace_pb2.Trace
    models: dict[IntegerMetric, int] = field(default_factory=dict)
    built: dict[IntegerMetric, trace_pb2.Model] = field(default_factory=dict)
    arrays: dict[int, tuple[np.ndarray, int]] = field(default_factory=dict)
    # The metrics whose calls are under way, by their places, innermost
    # last.
    calling: list[int] = field(default_factory=list)


@dataclass(eq=False)
class _Recording:
    """The traces of a `recording`, in the order in which their requests
    began, and those under way, innermost last."""

    traces: list[trace_pb2.Trace] = field(default_factory=list)
    open: list[_Request] = field(default_factory=list)


_recording: list[_Recording] = []


@contextlib.contextmanager
def recording() -> Iterator[list[trace_pb2.Trace]]:
    """Traces of every request that the lowering is asked within, in the
    order in which they began."""
    found = _Recording()
    _recording.append(found)
    try:
        yield found.traces
    finally:
        ended = _recording.pop()
        assert ended is found, "recordings end innermost first"


@contextlib.contextmanager
def requesting(entry: str) -> Iterator[None]:
    """A request of ``entry`` of its own within a `recording`, for a test
    that calls a metric directly, as the lowering's requests are traced."""
    found = _recording[-1]
    request = _Request(trace_pb2.Trace(entry=entry))
    found.traces.append(request.trace)
    found.open.append(request)
    try:
        yield
    finally:
        ended = found.open.pop()
        assert ended is request, "requests end innermost first"


def _current() -> _Request | None:
    if not _recording or not _recording[-1].open:
        return None
    return _recording[-1].open[-1]


def _event(**kind: Any) -> None:
    request = _current()
    if request is not None:
        request.trace.events.append(trace_pb2.Event(**kind))


# ---------------------------------------------------------------------------
# Values as messages.


# The most that a sint64 field holds; a value past it is written in decimal
# (trace.proto's `Term.wide`, `Expression.wide`).
_MOST = 2**63 - 1


def _term(variable: str, value: int) -> trace_pb2.Term:
    """``variable`` and its coefficient or value, in decimal where it passes
    64 bits."""
    if -_MOST - 1 <= value <= _MOST:
        return trace_pb2.Term(variable=variable, coefficient=value)
    return trace_pb2.Term(variable=variable, wide=str(value))


def _terms(
    terms: Mapping[str, int] | Sequence[tuple[str, int]],
) -> list[trace_pb2.Term]:
    pairs = terms.items() if isinstance(terms, Mapping) else terms
    return [_term(n, int(k)) for n, k in pairs]


def _maybe_terms(terms: Mapping[str, int] | None) -> trace_pb2.Terms | None:
    return None if terms is None else trace_pb2.Terms(terms=_terms(terms))


def row_message(row: Row) -> trace_pb2.Row:
    message = trace_pb2.Row(
        terms=_terms(row.terms),
        lower=row.lower,
        reason=row.reason,
        names=list(row.names),
        unit=row.unit,
        source=row.source,
        axes=list(row.axes),
        edges=list(row.edges),
    )
    if row.upper is not None:
        message.upper = row.upper
    return message


def _conflict(conflict: Conflict) -> trace_pb2.Conflict:
    message = trace_pb2.Conflict(
        rows=[row_message(r) for r in conflict.rows],
        grid=conflict.grid,
        of=conflict.of,
        stopped=conflict.stopped,
        off_grid=conflict.off_grid,
        chooses=conflict.chooses,
    )
    if conflict.factors is not None:
        message.factors.factors.extend(str(f) for f in conflict.factors)
    return message


# Each kind of failure by its class, the first that an error is an instance
# of: the one place where the trace reads the lowering's exceptions' classes.
FAILURES: tuple[tuple[type[BaseException], Any], ...] = (
    (ConstraintError, trace_pb2.Failure.CONSTRAINT),
    (Unanchored, trace_pb2.Failure.UNANCHORED),
    (BoxDependent, trace_pb2.Failure.BOX_DEPENDENT),
    (OutOfBudget, trace_pb2.Failure.OUT_OF_BUDGET),
    (WorkLimit, trace_pb2.Failure.WORK_LIMIT),
    (Fault, trace_pb2.Failure.FAULT),
    (LayoutError, trace_pb2.Failure.LAYOUT),
)


def failure_message(error: BaseException) -> trace_pb2.Failure:
    """What a call raised (`trace_pb2.Failure`), read from its fields, not
    its text: a ConstraintError's text would find its room."""
    kind = next(
        (k for cls, k in FAILURES if isinstance(error, cls)), trace_pb2.Failure.OTHER
    )
    message = trace_pb2.Failure(
        kind=kind,
        message=str(error.args[0]) if error.args else "",
    )
    if isinstance(error, ConstraintError):
        message.held = error.kind or ""
        message.reason = error.reason
        message.lead = error.lead
        message.notes.extend(error.notes)
        if error.conflict is not None:
            message.conflict.CopyFrom(_conflict(error.conflict))
    if isinstance(error, (Unanchored, BoxDependent)):
        message.names.extend(error.names)
    return message


def _expression(expression: Any) -> trace_pb2.Expression:
    offset = int(expression.offset)
    if -_MOST - 1 <= offset <= _MOST:
        return trace_pb2.Expression(variable=expression.variable, offset=offset)
    return trace_pb2.Expression(variable=expression.variable, wide=str(offset))


def _assembled(found: Any) -> trace_pb2.Assembled:
    constraints = found.constraints
    return trace_pb2.Assembled(
        footprints=[
            trace_pb2.Footprint(
                owner=f.owner,
                layer=f.layer,
                net=f.net,
                x0=_expression(f.x0),
                y0=_expression(f.y0),
                x1=_expression(f.x1),
                y1=_expression(f.y1),
                joins=sorted(f.joins),
                of=list(f.of),
            )
            for f in found.footprints
        ],
        constraints=trace_pb2.Constraints(
            grid=constraints.grid,
            pinned=_terms(constraints.pinned),
            differences=[
                trace_pb2.Difference(
                    before=e.before,
                    after=e.after,
                    distance=e.distance,
                    reason=e.reason,
                    names=list(e.names),
                    source=e.source,
                )
                for e in constraints.edges
            ],
            sums=[row_message(r) for r in constraints.sums],
            objective=_terms(constraints.objective),
            extent=_terms(constraints.extent),
            ties=list(constraints.ties),
            variables=sorted(constraints.variables),
        ),
    )


def _crossing_message(crossing: Any) -> Any:
    """``crossing`` as a message: its band's bottom and top in decimal
    where they pass 64 bits (trace.proto's `Crossing`)."""
    band = crossing.band
    message = trace_pb2.Crossing(
        owner=crossing.owner,
        layer=crossing.layer,
        statement=band.statement,
        row=band.row,
        frame=band.frame,
    )
    if -_MOST - 1 <= band.y0 <= _MOST:
        message.y0 = band.y0
    else:
        message.wide_y0 = str(band.y0)
    if -_MOST - 1 <= band.y1 <= _MOST:
        message.y1 = band.y1
    else:
        message.wide_y1 = str(band.y1)
    return message


def _crossing(crossing: Any) -> tuple[str, str, str, str, int, int, str]:
    band = crossing.band
    return (
        crossing.owner,
        crossing.layer,
        band.statement,
        band.row,
        band.y0,
        band.y1,
        band.frame,
    )


def _clusters(clusters: Any) -> trace_pb2.Clusters:
    return trace_pb2.Clusters(
        pairs=[
            trace_pb2.ClusterPair(layer=layer, vias=vias)
            for layer, vias in sorted(
                (layer, sorted(vias)) for layer, vias in clusters.pairs
            )
        ],
        gaps=[
            trace_pb2.ClusterGap(layer=layer, space=space, past=past)
            for layer, (space, past) in clusters.gaps.items()
        ],
        tight=[
            trace_pb2.ViaLayer(via=via, layer=layer)
            for via, layer in sorted(clusters.tight)
        ],
        before=[
            trace_pb2.ClusterBefore(
                via=via,
                layer=layer,
                holders=sorted(before.holders),
                crowded=before.crowded,
            )
            for (via, layer), before in clusters.before.items()
        ],
    )


def _order(order: Any) -> Any:
    return graph_messages.order_message(order)


def _discovered(choices: Sequence[Any], discovery: Any, orders: Any) -> Any:
    found, opened = orders.found, orders.opened
    message = trace_pb2.Discovered(
        groups=[trace_pb2.Group(vias=sorted(v for v, _ in c.members)) for c in choices],
        crossings=[
            _crossing_message(c) for c in sorted(discovery.crossed, key=_crossing)
        ],
        stated=[_order(o) for o in opened.stated],
        choices=[
            trace_pb2.OrderChoice(
                options=[
                    trace_pb2.OrderOption(binary=binary, order=_order(o))
                    for binary, o in options
                ]
            )
            for options in opened.choices
        ],
    )
    if found.clusters is not None:
        message.clusters.CopyFrom(_clusters(found.clusters))
    if found.candidates is not None:
        forced, pairs = found.candidates
        message.candidates.CopyFrom(
            trace_pb2.Candidates(
                forced=[_order(o) for o in forced],
                pairs=[trace_pb2.Orders(orders=[_order(o) for o in p]) for p in pairs],
            )
        )
    return message


def _drawn(drawn: Any) -> trace_pb2.Drawn:
    return trace_pb2.Drawn(
        shapes=[
            trace_pb2.OwnedShape(
                owner=owner,
                layer=shape.layer,
                net=shape.net,
                x0=shape.rect.x0,
                y0=shape.rect.y0,
                x1=shape.rect.x1,
                y1=shape.rect.y1,
            )
            for owner, shape in drawn.shapes
        ]
    )


def _model(built: IntegerMetric) -> trace_pb2.Model:
    return trace_pb2.Model(
        variables=list(built.names),
        rows=[row_message(r) for r in built.rows],
        grid=built.grid,
        choices=sorted(built.choices),
        determined=[
            trace_pb2.Determined(before=list(before), after=list(after))
            for before, after in built.determined
        ],
    )


def _native_result(entry: str, result: Any) -> dict[str, Any]:
    """What the native call gave back, each field where its entry's result
    has it."""
    found: dict[str, Any] = {
        "outcome": result.outcome.name,
        "work": bits(result.work),
        "conflicts": result.conflicts,
    }
    if entry in ("solve", "narrow"):
        found["solves"] = result.solves
    if entry == "solve":
        found["level"] = result.level
        found["optima"] = [int(v) for v in result.optima.tolist()]
    if entry == "minimize":
        found["objective"] = result.objective
    if entry in ("solve", "minimize"):
        found["point"] = _sha256(result.point)
    if entry == "narrow":
        found["rows"] = [int(v) for v in result.rows.tolist()]
    return found


def _sha256(array: np.ndarray) -> bytes:
    return hashlib.sha256(np.ascontiguousarray(array).tobytes()).digest()


# ---------------------------------------------------------------------------
# The patches.


def _entry(name: str, function: Callable[..., Any]) -> Callable[..., Any]:
    @functools.wraps(function)
    def call(*args: Any, **kwargs: Any) -> Any:
        if not _recording:
            return function(*args, **kwargs)
        with requesting(name):
            return function(*args, **kwargs)

    return call


def _assembled_hook(function: Callable[..., Any]) -> Callable[..., Any]:
    @functools.wraps(function)
    def call(*args: Any, **kwargs: Any) -> Any:
        found = function(*args, **kwargs)
        if _current() is not None:
            _event(assembled=_assembled(found))
        return found

    return call


def _orders_hook(function: Callable[..., Any]) -> Callable[..., Any]:
    signature = inspect.signature(function)

    @functools.wraps(function)
    def call(*args: Any, **kwargs: Any) -> Any:
        found = function(*args, **kwargs)
        if _current() is not None:
            given = signature.bind(*args, **kwargs).arguments
            _event(discovered=_discovered(given["choices"], given["discovery"], found))
        return found

    return call


def _realized_hook(function: Callable[..., Any]) -> Callable[..., Any]:
    @functools.wraps(function)
    def call(*args: Any, **kwargs: Any) -> Any:
        found = function(*args, **kwargs)
        if _current() is not None:
            _event(drawn=_drawn(found))
        return found

    return call


_built = IntegerMetric.__init__


def _metric_built(self: IntegerMetric, *args: Any, **kwargs: Any) -> None:
    _built(self, *args, **kwargs)
    request = _current()
    if request is None:
        return
    place = len(request.models)
    request.models[self] = place
    starts = self._arrays.starts
    request.arrays[id(starts)] = (starts, place)
    request.trace.events.append(trace_pb2.Event(model=_model(self)))
    # The event's own message, whose carried work `Constraints.settle` fills
    # in where it builds the metric.
    request.built[self] = request.trace.events[-1].model


_settle = Constraints.settle


def _settled(self: Constraints, *args: Any, **kwargs: Any) -> Any:
    """`Constraints.settle`, and the work that the metric that it builds
    carries in from the one before, on that metric's model event; nothing
    where it builds none."""
    before = self.metric
    found = _settle(self, *args, **kwargs)
    request = _current()
    built = self.metric
    if request is not None and built is not None and built is not before:
        model = request.built.get(built)
        if model is not None:
            model.work = bits(built.work)
    return found


def _call(
    kind: str, method: Callable[..., Any], made: Callable[..., Any]
) -> Callable[..., Any]:
    signature = inspect.signature(method)

    @functools.wraps(method)
    def call(self: IntegerMetric, *args: Any, **kwargs: Any) -> Any:
        request = _current()
        if request is None or self not in request.models:
            return method(self, *args, **kwargs)
        if request.calling:
            # Within another of its calls, as solve's conflict: that call's.
            request.calling.append(request.models[self])
            try:
                return method(self, *args, **kwargs)
            finally:
                request.calling.pop()
        place = request.models.get(self)
        assert place is not None
        bound = signature.bind(self, *args, **kwargs)
        bound.apply_defaults()
        given = dict(bound.arguments)
        request.calling.append(place)
        try:
            result = method(self, *args, **kwargs)
        except Exception as error:
            request.calling.pop()
            _event(**{kind: made(place, given, failure=failure_message(error))})
            raise
        request.calling.pop()
        _event(**{kind: made(place, given, result=result)})
        return result

    return call


def _solve(
    place: int, given: dict[str, Any], result: Any = None, failure: Any = None
) -> trace_pb2.Solve:
    message = trace_pb2.Solve(
        metric=place,
        objective=_terms(given["objective"]),
        extent=_maybe_terms(given["extent"]),
        ties=list(given["ties"]),
        rest=given["rest"],
        narrow=given["narrow"],
        levels=[
            trace_pb2.Level(name=name, terms=_terms(terms))
            for name, terms in given["levels"]
        ],
        preference=_maybe_terms(given["preference"]),
    )
    if failure is not None:
        message.failure.CopyFrom(failure)
    else:
        message.values.CopyFrom(trace_pb2.Terms(terms=_terms(result)))
    return message


def _minimum(
    place: int, given: dict[str, Any], result: Any = None, failure: Any = None
) -> trace_pb2.Minimum:
    message = trace_pb2.Minimum(metric=place, terms=_terms(given["terms"]))
    if failure is not None:
        message.failure.CopyFrom(failure)
    else:
        message.least = result
    return message


def _conflict_call(
    place: int, given: dict[str, Any], result: Any = None, failure: Any = None
) -> trace_pb2.ConflictCall:
    message = trace_pb2.ConflictCall(metric=place)
    if failure is not None:
        message.failure.CopyFrom(failure)
    else:
        message.conflict.CopyFrom(_conflict(result))
    return message


def _anchored(
    place: int, given: dict[str, Any], result: Any = None, failure: Any = None
) -> trace_pb2.Anchored:
    message = trace_pb2.Anchored(metric=place, values=_terms(given["values"]))
    if failure is not None:
        message.failure.CopyFrom(failure)
    else:
        message.anchored = result
    return message


def _native(entry: str, function: Callable[..., Any]) -> Callable[..., Any]:
    @functools.wraps(function)
    def call(*args: Any) -> Any:
        error, result = function(*args)
        request = _current()
        if request is not None:
            *arrays, budget = args
            _event(
                native=trace_pb2.Native(
                    metric=_attributed(request, arrays[0]),
                    entry=entry,
                    arrays=[_sha256(a) for a in arrays],
                    budget=bits(budget),
                    error=error,
                    **_native_result(entry, result),
                )
            )
        return error, result

    return call


def _attributed(request: _Request, starts: Any) -> int | None:
    """The place of the metric that a native call given ``starts`` is of:
    the metric whose rows' first array it is, else the one whose call is
    under way, else the one built last; None where the request has built
    none."""
    held = request.arrays.get(id(starts))
    if held is not None and held[0] is starts:
        return held[1]
    if request.calling:
        return request.calling[-1]
    return len(request.models) - 1 if request.models else None


# The modules that import a patched function by name, which its callers
# reach it through, beside the module that defines it: the package's exports
# of the requests. lowered.py and the pictures call the requests through
# `passes`, assembly its own functions and `graph_footprints.assembled`
# through their modules, and the metric `_cpsat`'s through it.
IMPORTED: Mapping[str, tuple[str, ...]] = {
    name: ("ic.ledare.layout.routing.lowering",) for name in ENTRIES
}


def _rebind(
    defining: ModuleType, name: str, wrapper: object, sites: Sequence[str] = ()
) -> None:
    """``defining``'s ``name`` as ``wrapper``, and each of ``sites``' where it
    holds the same: no other module's, whatever it holds."""
    original = getattr(defining, name)
    setattr(defining, name, wrapper)
    for site in sites:
        module = sys.modules[site]
        if getattr(module, name, None) is original:
            setattr(module, name, wrapper)


def _install() -> None:
    for name in ENTRIES:
        _rebind(passes, name, _entry(name, getattr(passes, name)), IMPORTED[name])
    for module, name, hook in (
        (graph_footprints, "assembled", _assembled_hook),
        (assembly, "_orders_opened", _orders_hook),
        (assembly, "_realized", _realized_hook),
    ):
        _rebind(module, name, hook(getattr(module, name)))
    for name in NATIVE:
        _rebind(_cpsat, name, _native(name, getattr(_cpsat, name)))
    setattr(IntegerMetric, "__init__", _metric_built)
    setattr(Constraints, "settle", _settled)
    for name, made in (
        ("solve", _solve),
        ("minimum", _minimum),
        ("anchored", _anchored),
        ("conflict", _conflict_call),
    ):
        setattr(IntegerMetric, name, _call(name, getattr(IntegerMetric, name), made))
    assert metric._cpsat is _cpsat


_install()
