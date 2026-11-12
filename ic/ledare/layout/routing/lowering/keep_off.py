"""A technique, the same metal over a matched group's gates: the keep-off,
which holds the routing's metal off the gates (coverage "none", and the
groups that ask for no unrelated conductors), and equal coverage, which
places what crosses them so that each member's share under it is the
same; each a generator of the solve's choices and a check of the drawing
(`check_kept_off`)."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from itertools import combinations, pairwise
from math import gcd

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.layout import LayoutError, Snapshot
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering.least_gaps import across_rows
from ic.ledare.layout.routing.lowering.metric import (
    BINARY,
    CHOICE,
    Conflict,
    ConstraintError,
    Determined,
    Row,
)
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, um
from ic.ledare.layout.routing.lowering.results import Crossed
from ic.ledare.layout.techniques import (
    COVERING,
    EQUAL_METAL,
    AllowUnrelatedConductors,
    SameMetal,
    covered_area,
    stated_problem,
    unequal_shares,
)
from ic.ledare.layout.techniques import gates as techniques_gates


@dataclass(frozen=True)
class Gate:
    """A matched device's gate that a statement of the same metal holds
    the routing's metal over: the statement, its coverage, the member,
    its channel, and the channel as a footprint that moves with its row
    and frame."""

    statement: str
    coverage: str
    member: str
    channel: Rect
    at: Footprint


def kept_off(
    snapshot: Snapshot,
    graph: Graph,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    shape_rows: Mapping[Shape, str],
    shape_frames: Mapping[Shape, str],
    rows_at: Mapping[str, int],
    crossings: Collection[Crossed] | None,
) -> tuple[list[Gate], Conflict | None, frozenset[Crossed]]:
    """The gates that ``graph``'s statements of the same metal hold its
    metal over: each of the members' channels among the shapes drawn
    before the routing (``techniques.gates``), moving with its row and
    frame; and ``constraints`` that keep each of ``footprints`` on
    a conductor that the matching test reads (``techniques.COVERING``) off
    them, where the differences don't already. The gates of one extent in
    y, of one row, are a band, from left to right. A footprint that the
    differences hold across a band in y, as a column over its row, stands
    in one of the places beside its gates or between two of them where it
    fits; one that they hold across it in x, as a track along it, below
    or above it; any other on one side of each gate, left, right, below or
    above. The metric solve chooses (``Constraints.one_of``), as it
    chooses coordinates. A statement of equal coverage keeps them off its
    gates likewise, but for the shapes of a fixed extent that cross a
    band, columns and tracks (``_crossing``), which the solve places so
    that each member's share under them is the same
    (``_covered_equally``), as the discovery problem reads them, or as it
    found them (``crossings``, `classifying`), on rows that the gaps pin.
    With them, the conflict of a choice whose every option the other
    constraints' differences rule out, if one is, and the crossings."""
    statements = graph.same_metals
    # The matched groups that ask for no unrelated conductors, but those
    # that the layout allows them over (`allow_unrelated_conductors`): the
    # routing of a net other than a member's terminals' is kept off its
    # gates, within MP.10's 1 % of its gate area (decisions/
    # authored_routing.md, "The lowering keeps other nets' routing off the
    # gates of a matched group that asks for no unrelated conductors ...").
    allowed = {
        frozenset(s.members)
        for s in snapshot.stated
        if isinstance(s, AllowUnrelatedConductors)
    }
    known = snapshot.mosfets()
    intent_groups: list[tuple[str, tuple[str, ...]]] = []
    own: dict[str, frozenset[str]] = {}
    for intent in snapshot.schematic.module.netlist.intents:
        if (
            intent.WhichOneof("kind") != "match"
            or circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS
            not in intent.match.geometry
        ):
            continue
        members = tuple(m for m in intent.match.members if m in known)
        if len(members) < 2 or frozenset(intent.match.members) in allowed:
            continue
        intent_groups.append(
            (f"no unrelated conductors over {'/'.join(members)}", members)
        )
        for m in members:
            own[m] = frozenset((known[m].d, known[m].g, known[m].s, known[m].b))
    intents = {name for name, _ in intent_groups}
    if not statements and not intent_groups:
        return [], None, frozenset()
    names = [m.name for m in statements]
    equal = {m.name for m in statements if m.coverage == "equal"}
    mosfets = snapshot.mosfets()
    gates: list[Gate] = []

    def gate_at(member: str, rect: Rect) -> Footprint:
        # A member's gate, moving with its row and its frame.
        shape = Shape("diff", rect, "")
        row, frame = shape_rows.get(shape), shape_frames.get(shape)
        up = rows_at.get(row, 0) if row else 0
        across = rows_at.get(frame, 0) if frame else 0
        x, y = frame or "$zero", row or "$zero"
        return Footprint(
            f"{member}'s gate",
            "diff",
            "",
            Expr(x, rect.x0 - across),
            Expr(y, rect.y0 - up),
            Expr(x, rect.x1 - across),
            Expr(y, rect.y1 - up),
        )

    for m in statements:
        if not m.name or m.name.startswith("$") or names.count(m.name) > 1:
            raise LayoutError(
                f"same_metal {m.name!r}: statements of the same metal need "
                "unique, nonempty names without a $ prefix"
            )
        statement = SameMetal(m.members, m.coverage)
        wrong = stated_problem(statement) or snapshot.same_metal_problem(statement)
        if wrong:
            raise LayoutError(f"same_metal {m.name}: {wrong}")
        held = techniques_gates(base_shapes, statement, mosfets)
        short = [
            f"{member} has {len(channels)} of its "
            f"{mosfets[member].fingers * mosfets[member].multiplier} fingers"
            for member, channels in held.items()
            if len(channels) != mosfets[member].fingers * mosfets[member].multiplier
        ]
        if short:
            raise LayoutError(
                f"same_metal {m.name}: {'; '.join(short)} drawn before the "
                "routing, whose gates it would keep its metal off"
            )
        for member, channels in held.items():
            for rect in channels:
                at = gate_at(member, rect)
                gates.append(Gate(m.name, m.coverage, member, rect, at))
    # Each member's gate area and the area of it under the conductors of
    # other nets that are drawn before the routing, which the routing's
    # share of MP.10's 1 % leaves out.
    area: dict[str, int] = {}
    fixed: dict[str, int] = {}
    for name, members in intent_groups:
        held = techniques_gates(base_shapes, SameMetal(members, "none"), mosfets)
        for member, channels in held.items():
            area[member] = sum(c.width * c.height for c in channels)
            fixed[member] = sum(
                union_area(
                    Rect(
                        max(r.x0, c.x0),
                        max(r.y0, c.y0),
                        min(r.x1, c.x1),
                        min(r.y1, c.y1),
                    )
                    for s in base_shapes
                    if s.layer in COVERING
                    and s.net not in own[member]
                    and (r := s.rect).overlaps(c)
                )
                for c in channels
            )
            for rect in channels:
                gates.append(Gate(name, "none", member, rect, gate_at(member, rect)))
    if not gates:
        return [], None, frozenset()
    stated_gates = [g for g in gates if g.statement not in intents]
    try:
        constraints.check_differences()
    except ConstraintError:
        # The solve reports the contradiction; nothing can be proven.
        return stated_gates, None, frozenset()
    bands: dict[tuple[object, ...], list[Gate]] = {}
    for gate in gates:
        a = gate.at
        key = (gate.statement, a.y0, a.y1, a.x0.variable)
        bands.setdefault(key, []).append(gate)
    for band in bands.values():
        band.sort(key=lambda g: (g.at.x0.offset, g.member))
    # More than any distance between two coordinates of the solve: the
    # drawing's extent, twice round, and 0.1 mm.
    box = Rect.bounding(s.rect for s in base_shapes)
    big = 2 * (box.width + box.height) + 100_000
    pending: list[tuple[list[tuple[Difference, ...]], str, str]] = []
    # The shapes that cross the gates of each statement of equal coverage.
    crossing: dict[str, list[_Crossing]] = {}
    crossed_bands: set[Crossed] = set()
    grid = snapshot.tech.grid
    # Where the routing crosses an edge of a gate of a group that asks for
    # no unrelated conductors: by member, each crossing's variable, the
    # gate's edge, the sign of its depth (the variable less the edge), and
    # the length of the member's gates that it covers a unit deep.
    crossed_by: dict[str, list[tuple[str, Expr, int, int]]] = {}
    crossed: list[str] = []

    def kept_beyond(
        low: Expr, high: Expr, reason: str, covers: Mapping[str, int], *, into: bool
    ) -> Difference:
        """``high >= low``, where ``high`` is a gate's edge, or a band's,
        that ``low`` stays short of, or ``low`` one that ``high`` stays
        beyond (``into``, where crossing it raises the other): where
        ``covers`` gives the length of each member's gates that crossing it
        a unit deep covers, of a group that asks for no unrelated
        conductors, the other may cross it as deep as the member's share of
        MP.10's 1 % lets it, at a point of the solve's between the edge and
        that depth, which the member's row holds within its share
        (``crossed_by``); else it stays beyond the edge."""
        if not covers:
            return _difference(low, high, reason)
        edge = high if into else low
        deepest = depth(covers)
        name = f"$crossing.{len(crossed)}"
        crossed.append(name)
        deep, shallow = (deepest, 0) if into else (0, deepest)
        constraints.add(edge.variable, name, edge.offset - shallow, reason, ())
        constraints.add(name, edge.variable, -edge.offset - deep, reason, ())
        for member, length in covers.items():
            crossed_by.setdefault(member, []).append(
                (name, edge, 1 if into else -1, length)
            )
        at = Expr(name, 0)
        return _difference(low, at, reason) if into else _difference(at, high, reason)

    def depth(covers: Mapping[str, int]) -> int:
        """How deep a crossing may go into gates that it covers so: the
        least share of MP.10's 1 % of its members' areas, on the grid."""
        if not covers:
            return 0
        deepest = min(
            max(0, area[m] // 100 - fixed[m]) // max(length, 1)
            for m, length in covers.items()
        )
        return deepest // grid * grid

    def cover(band: Sequence[Gate], along: str, intent: bool) -> dict[str, int]:
        """The length of each member's gates of ``band`` that crossing them
        a unit deep covers, along x or along y: none of a statement's."""
        out: dict[str, int] = {}
        for g in band if intent else ():
            c = g.channel
            out[g.member] = out.get(g.member, 0) + (
                c.width if along == "x" else c.height
            )
        return out

    for f in footprints:
        if f.layer not in COVERING:
            continue
        what = f"{f.owner} ({f.layer}, {f.net})"
        for key, whole in bands.items():
            statement = whole[0].statement
            intent = statement in intents
            # Of a group's gates, those of the members that f's net isn't
            # a terminal of, as MP.10 counts a member's own nets.
            band = [g for g in whole if not intent or f.net not in own[g.member]]
            if not band:
                continue
            first, last = band[0].at, band[-1].at

            if any(
                constraints.holds(*_before(low, high))
                for low, high in (
                    (f.x1, first.x0),
                    (last.x1, f.x0),
                    (f.y1, first.y0),
                    (first.y1, f.y0),
                )
            ):
                continue
            across_y = constraints.holds(*_before(f.y0, first.y0)) and (
                constraints.holds(*_before(first.y1, f.y1))
            )
            across_x = constraints.holds(*_before(f.x0, first.x0)) and (
                constraints.holds(*_before(last.x1, f.x1))
            )
            wide = f.x1.offset - f.x0.offset if f.x0.variable == f.x1.variable else None
            choices: list[tuple[list[tuple[Difference, ...]], str]] = []
            if statement in equal and (
                crossings is None or (f.owner, f.layer, key) in crossings
            ):
                # Equal coverage: the solve sets where it crosses them, and
                # with it each member's share (_covered_equally).
                crosses = _crossing(constraints, f, band)
                if crosses is not None:
                    crossed_bands.add((f.owner, f.layer, key))
                    if crosses[3]:
                        crossing.setdefault(statement, []).append(crosses)
                    continue
            if across_y:
                options: list[tuple[Difference, ...]] = [
                    (
                        kept_beyond(
                            f.x1,
                            first.x0,
                            f"{what} left of {_gate_named(band[0])}",
                            cover(band[:1], "y", intent),
                            into=True,
                        ),
                    )
                ]
                narrow = 0
                for g, h in pairwise(band):
                    # As wide as the gap, and as deep as it may cross each
                    # gate beside it.
                    room = (
                        h.at.x0.offset
                        - g.at.x1.offset
                        + depth(cover((g,), "y", intent))
                        + depth(cover((h,), "y", intent))
                    )
                    if wide is not None and room < wide:
                        narrow += 1
                        continue
                    options.append(
                        (
                            kept_beyond(
                                g.at.x1,
                                f.x0,
                                f"{what} right of {_gate_named(g)}",
                                cover((g,), "y", intent),
                                into=False,
                            ),
                            kept_beyond(
                                f.x1,
                                h.at.x0,
                                f"{what} left of {_gate_named(h)}",
                                cover((h,), "y", intent),
                                into=True,
                            ),
                        )
                    )
                options.append(
                    (
                        kept_beyond(
                            last.x1,
                            f.x0,
                            f"{what} right of {_gate_named(band[-1])}",
                            cover(band[-1:], "y", intent),
                            into=False,
                        ),
                    )
                )
                fits = (
                    f", {narrow} of the gaps between them narrower than it"
                    if narrow
                    else ""
                )
                choices.append(
                    (
                        options,
                        f"{statement}: {what}, across the gates of "
                        f"{_listed_members(band)} from y = {um(band[0].channel.y0)} "
                        f"to {um(band[0].channel.y1)} um, beside them or between "
                        f"two where it fits{fits}",
                    )
                )
            elif across_x:
                choices.append(
                    (
                        [
                            (
                                kept_beyond(
                                    f.y1,
                                    first.y0,
                                    f"{what} below {_listed_members(band)}'s gates",
                                    cover(band, "x", intent),
                                    into=True,
                                ),
                            ),
                            (
                                kept_beyond(
                                    first.y1,
                                    f.y0,
                                    f"{what} above {_listed_members(band)}'s gates",
                                    cover(band, "x", intent),
                                    into=False,
                                ),
                            ),
                        ],
                        f"{statement}: {what}, along the gates of "
                        f"{_listed_members(band)} from x = {um(band[0].channel.x0)} "
                        f"to {um(band[-1].channel.x1)} um, below or above them",
                    )
                )
            else:
                for g in band:
                    c = g.at
                    sides = (
                        (f.x1, c.x0, "left of", "y", True),
                        (c.x1, f.x0, "right of", "y", False),
                        (f.y1, c.y0, "below", "x", True),
                        (c.y1, f.y0, "above", "x", False),
                    )
                    if any(
                        constraints.holds(*_before(low, high))
                        for low, high, *_ in sides
                    ):
                        continue
                    choices.append(
                        (
                            [
                                (
                                    kept_beyond(
                                        low,
                                        high,
                                        f"{what} {word} {_gate_named(g)}",
                                        cover((g,), along, intent),
                                        into=into,
                                    ),
                                )
                                for low, high, word, along, into in sides
                            ],
                            f"{statement}: {what} off {_gate_named(g)}, on one "
                            "of its sides",
                        )
                    )
            pending += [(options, reason, f.owner) for options, reason in choices]
    placed = snapshot.native_rows
    framed = placed is not None and bool(placed.frames)
    pruned, conflict = _propagated(constraints, pending, framed)
    # Each choice with the options that the others leave it, as the rows
    # are placed; replayed whole (Constraints.freed), for the room between
    # the rows, where the rows move. Where one can't hold, each is stated
    # whole, as the error asks for that room.
    for k, (options, reason, owner) in enumerate(pending):
        left = None if conflict is not None else pruned[k]
        if left is not None and len(left) < len(options):
            out = len(options) - len(left)
            reason += (
                f" ({out} of its {len(options)} places ruled out by the others "
                "as the rows stand)"
            )
        constraints.one_of(str(k), options, reason, (owner,), big, left)
    for number, m in enumerate(statements):
        if m.coverage == "equal":
            _covered_equally(
                constraints,
                number,
                m.name,
                m.members,
                [g for g in gates if g.statement == m.name],
                crossing.get(m.name, ()),
                base_shapes,
                big,
            )
    # Each member's gates under the routing's crossings, with what is drawn
    # over them before it, within MP.10's 1 % of their area.
    budgets: list[Row] = []
    for member, crossed_here in crossed_by.items():
        terms: list[tuple[str, int]] = []
        constant = max(0, area[member] // 100 - fixed[member]) // grid * grid
        for name, edge, sign, length in crossed_here:
            terms += [(name, sign * length), (edge.variable, -sign * length)]
            constant += sign * length * edge.offset
        linear, bound = _relative(constraints, terms, constant)
        divisor = gcd(*(abs(k) for _, k in linear)) if linear else 1
        budgets.append(
            Row(
                tuple((n, -k // divisor) for n, k in linear),
                -(bound // divisor),
                None,
                f"no unrelated conductors over {member}'s gates: the routing's "
                f"crossings of their edges cover at most 1 % of their "
                f"{area[member] / 1e6:g} um2 with what is drawn there before it "
                f"({fixed[member] / 1e6:g} um2)",
                (),
                unit=f"in {divisor * grid / 1e6:g} um2",
            )
        )
    if budgets:
        constraints.transient(budgets, ())
    return stated_gates, conflict, frozenset(crossed_bands)


# A choice of the same metal's, before it is stated: its options, its
# reason and the routing object that it keeps off a gate.
_Pending = tuple[list[tuple[Difference, ...]], str, str]


# A shape of a fixed extent that crosses a band of a statement of equal
# coverage, the band, the axis along which the solve places it, and each
# gate that it can cover (_Span).
_Crossing = tuple[Footprint, list[Gate], str, list["_Span"]]


# A gate's member, its extent along the axis on which a shape that crosses
# it stands, from its frame or row, and how far across that axis the shape
# covers it, wherever it stands along the axis.
_Span = tuple[str, int, int, int]


def classifying(
    graph: Graph,
    crossings: Collection[Crossed] | None,
    names: Sequence[str],
    free: Sequence[str],
) -> Collection[Crossed] | None:
    """``crossings`` for `kept_off`: the shapes that cross a matched band
    under ``graph``'s statements of equal coverage as the discovery problem
    found them, or None for the keep-off to find them in this lowering's
    problem, which is the discovery problem where the rows' offsets are
    free (``free``, of ``names``) or there are none; refused on pinned rows
    where the graph states equal coverage, which would prove a crossing
    that only pinned gaps prove (decisions/authored_routing.md, "The
    lowering's input, the IR and the statements, ...")."""
    equal = any(m.coverage == "equal" for m in graph.same_metals)
    if crossings is None and equal and names and not free:
        raise AssertionError(
            "a lowering on pinned rows takes the crossings that the discovery "
            "problem found, and finds none"
        )
    return crossings


def _crossing(
    constraints: Constraints, f: Footprint, band: Sequence[Gate]
) -> _Crossing | None:
    """How ``f`` crosses ``band``, where the solve can place it for a
    statement of equal coverage: a shape of a fixed width whose overlap
    with the gates in y the differences fix, as a column across the band
    or one that ends at a point in it, placed along x, from the gates'
    frame; or one of a fixed height whose overlap with each gate in x they
    fix, as a track along the band, placed along y, from their row. Its
    area over a gate is then linear in where it stands along that axis,
    between the points where its edges meet the gate's. None where neither
    holds, which the statement keeps off the gates."""
    first = band[0].at
    if f.x0.variable == f.x1.variable:
        low = _clamped(
            constraints, f.y0, first.y0.variable, first.y0.offset, first.y1.offset
        )
        high = _clamped(
            constraints, f.y1, first.y0.variable, first.y0.offset, first.y1.offset
        )
        if low is not None and high is not None:
            return (
                f,
                list(band),
                "x",
                [
                    (g.member, g.at.x0.offset, g.at.x1.offset, high - low)
                    for g in band
                    if high > low
                ],
            )
    if f.y0.variable == f.y1.variable:
        spans: list[_Span] = []
        for g in band:
            low = _clamped(
                constraints, f.x0, g.at.x0.variable, g.at.x0.offset, g.at.x1.offset
            )
            high = _clamped(
                constraints, f.x1, g.at.x0.variable, g.at.x0.offset, g.at.x1.offset
            )
            if low is None or high is None:
                return None
            if high > low:
                spans.append((g.member, g.at.y0.offset, g.at.y1.offset, high - low))
        return f, list(band), "y", spans
    return None


def _clamped(
    constraints: Constraints, edge: Expr, ref: str, low: int, high: int
) -> int | None:
    """Where ``edge`` stands from ``ref``, clamped to ``low`` and ``high``,
    if the differences fix it so: None where it can stand on either side
    of a point between them."""
    least, most = constraints.between(ref, edge.variable)
    if most is not None and most + edge.offset <= low:
        return low
    if least is not None and least + edge.offset >= high:
        return high
    if least is not None and least == most:
        return min(max(least + edge.offset, low), high)
    return None


def _covered_equally(
    constraints: Constraints,
    number: int,
    name: str,
    members: Sequence[str],
    gates: Sequence[Gate],
    crossing: Sequence[_Crossing],
    base_shapes: Sequence[Shape],
    big: int,
) -> None:
    """``constraints`` that hold the equal coverage of statement ``name``,
    the graph's ``number``, which names its variables, over ``members``'
    ``gates``: on each conductor that the matching test
    reads, the members' shares of their gate area under metal within its
    tolerance of each other (``techniques.EQUAL_METAL``). A member's share
    is the area of its gates under the shapes drawn before the routing,
    which move with the gates, and under the shapes that cross a band of
    them, ``crossing``, which the solve places along an axis
    (``_crossing``). Between the points at which an edge of such a shape
    meets an edge of a gate, the area that it covers of each member's gates
    is linear in where it stands: which of the places between two such
    points it stands in is a binary for each, one of which holds, and how
    far past the place's start a variable of its own, from 0 to the place's
    width where it stands there and 0 elsewhere, so that where it stands,
    and the area, are linear in those (the multiple-choice form of a
    piecewise linear function, whose linear relaxation is the hull of its
    graph). A row for each pair of members and conductor holds their
    shares together. The rows and their variables are the solve's alone
    (``Constraints.transient``), and where the shape stands determines
    them. Each shape's area is counted alone: where two shapes on one
    conductor overlap over a gate, the lowering's check after the solve
    (``check_kept_off``) measures the union, as the matching test
    does."""
    grid = constraints.grid
    # Further than any coordinate of the solve's from another.
    reach = -(-big // grid) * grid
    channels: dict[str, list[Rect]] = {m: [] for m in members}
    for gate in gates:
        channels[gate.member].append(gate.channel)
    # Each member's gate area, in grid units squared.
    area = {
        m: sum(c.area for c in found) // (grid * grid) for m, found in channels.items()
    }
    rows: list[Row] = []
    auxiliary: list[str] = []
    determined: list[Determined] = []
    # By conductor and member: the area of its gates covered wherever the
    # shapes stand, and each place's variable's coefficient in it.
    fixed: dict[tuple[str, str], int] = {}
    moving: dict[tuple[str, str], dict[str, int]] = {}
    for layer in COVERING:
        on = [s for s in base_shapes if s.layer == layer]
        for m, found in channels.items():
            fixed[(layer, m)] = covered_area(found, on) // (grid * grid)
    for k, (f, band, axis, spans) in enumerate(crossing):
        if axis == "x":
            at, ref, off0, off1 = (
                f.x0.variable,
                band[0].at.x0.variable,
                f.x0.offset,
                f.x1.offset,
            )
            across = (
                f"over the gates of {_listed_members(band)} from y = "
                f"{um(band[0].channel.y0)} to {um(band[0].channel.y1)} um"
            )
        else:
            at, ref, off0, off1 = (
                f.y0.variable,
                band[0].at.y0.variable,
                f.y0.offset,
                f.y1.offset,
            )
            across = (
                f"along the gates of {_listed_members(band)} from x = "
                f"{um(band[0].channel.x0)} to {um(band[-1].channel.x1)} um"
            )
        low, high = constraints.between(ref, at)
        first = -reach if low is None else low
        last = reach if high is None else high
        points = [
            first,
            *sorted(
                {
                    point
                    for _, g0, g1, _ in spans
                    for point in (g0 - off1, g0 - off0, g1 - off1, g1 - off0)
                    if first < point < last
                }
            ),
        ]
        if last > first:
            points.append(last)

        def covered(point: int, member: str, spans: Sequence[_Span] = spans) -> int:
            """The area of ``member``'s gates under the shape, where it
            stands at ``point`` from the frame or row, in grid units
            squared."""
            return sum(
                max(0, min(point + off1, g1) - max(point + off0, g0)) * w
                for m, g0, g1, w in spans
                if m == member
            ) // (grid * grid)

        what = f"{name}: {f.owner} ({f.layer}, {f.net})"

        def where(point: int, axis: str = axis, ref: str = ref) -> str:
            """``point`` from the frame or row, as a report says it."""
            if ref == "$zero":
                return f"{axis} = {um(point)} um"
            return f"{ref} {'-' if point < 0 else '+'} {um(abs(point))} um"

        for member in members:
            fixed[(f.layer, member)] += covered(first, member)
        places: list[str] = []
        inside: list[str] = []
        for j, (p, q) in enumerate(pairwise(points)):
            place = f"$past.{number}.{k}.{j}"
            chosen = f"{BINARY}{number}.{k}.{j}"
            width = (q - p) // grid
            places.append(place)
            inside.append(chosen)
            rows.append(
                Row(
                    ((place, 1),),
                    0,
                    None,
                    f"{what}, {across}: how far it stands past {where(p)}",
                    (f.owner,),
                )
            )
            rows.append(
                Row(
                    ((chosen, width), (place, -1)),
                    0,
                    None,
                    f"{what}, {across}: no further than {where(q)}, where it "
                    "stands between the two",
                    (f.owner,),
                )
            )
            for member in members:
                start_area = covered(p, member) - covered(first, member)
                slope = (covered(q, member) - covered(p, member)) // width
                terms = moving.setdefault((f.layer, member), {})
                if slope:
                    terms[place] = terms.get(place, 0) + slope
                if start_area:
                    terms[chosen] = terms.get(chosen, 0) + start_area
        if not places:
            continue
        if len(places) > 1:
            rows.append(
                Row(
                    tuple((c, 1) for c in inside),
                    1,
                    1,
                    f"{what}, {across}: in one of the places between where its "
                    "edges meet theirs",
                    (f.owner,),
                )
            )
        else:
            rows.append(Row(((inside[0], 1),), 1, 1, f"{what}, {across}", (f.owner,)))
        linear, constant = _relative(
            constraints,
            (
                (at, 1),
                (ref, -1),
                *((place, -1) for place in places),
                *((c, -(points[j] - first) // grid) for j, c in enumerate(inside)),
            ),
            first,
        )
        rows.append(
            Row(
                linear,
                constant,
                constant,
                f"{what}, {across}: where it stands, from {where(first)}",
                (f.owner,),
            )
        )
        auxiliary += places
        auxiliary += inside
        # Where the shape stands decides them, but at a point between two
        # places, where either covers as much.
        determined.append(
            (
                tuple(
                    n for n in (at, ref) if n != "$zero" and n not in constraints.pinned
                ),
                (*places, *inside),
            )
        )
    for layer in COVERING:
        for i, j in combinations(members, 2):
            # Their shares within the tolerance: area[j] times i's covered
            # area less area[i] times j's, within it times both areas,
            # each factor over the areas' greatest common divisor.
            common = gcd(area[i], area[j])
            fi, fj = area[j] // common, area[i] // common
            allowed = area[i] * fi * round(EQUAL_METAL * 10_000) // 10_000
            constant = fi * fixed[(layer, i)] - fj * fixed[(layer, j)]
            terms: dict[str, int] = {}
            for member, factor in ((i, fi), (j, -fj)):
                for place, slope in moving.get((layer, member), {}).items():
                    terms[place] = terms.get(place, 0) + factor * slope
            summed = tuple((place, c) for place, c in terms.items() if c)
            why = (
                f"{name}: {layer} over {i}'s and {j}'s gates, their shares of "
                f"their gate area within {EQUAL_METAL * 100:g} % of each other"
            )
            if not summed:
                if abs(constant) > allowed:
                    shares = ", ".join(
                        f"{m}'s {fixed[(layer, m)] / area[m] * 100:.3g} %"
                        for m in (i, j)
                    )
                    rows.append(
                        Row(
                            (), 1, None, f"{why}, wherever the routing stands: {shares}"
                        )
                    )
                continue
            # Over the coefficients' greatest common divisor, which the
            # integer sum holds within the bounds rounded inwards.
            divisor = gcd(*(c for _, c in summed))
            rows.append(
                Row(
                    tuple((place, c // divisor) for place, c in summed),
                    -((allowed + constant) // divisor),
                    (allowed - constant) // divisor,
                    f"{why}, as {fi} times {i}'s area under it less {fj} times {j}'s",
                    (),
                    unit=(
                        f"in {divisor * grid * grid / 1e6:g} um2, each $past a "
                        f"{grid} nm step"
                    ),
                )
            )
    constraints.transient(rows, auxiliary, determined)


def _relative(
    constraints: Constraints, terms: Sequence[tuple[str, int]], constant: int
) -> tuple[tuple[tuple[str, int], ...], int]:
    """``sum(terms) = constant``, ``constant`` in database units, as a row
    of the solve states it: each variable once, the pinned ones and the
    origin moved to the constant, which is in grid units."""
    kept: dict[str, int] = {}
    for n, k in terms:
        if n in constraints.pinned:
            constant -= k * constraints.pinned[n]
        elif n != "$zero":
            kept[n] = kept.get(n, 0) + k
    assert constant % constraints.grid == 0, constant
    return tuple((n, k) for n, k in kept.items() if k), constant // constraints.grid


def _propagated(
    constraints: Constraints, pending: Sequence[_Pending], framed: bool
) -> tuple[list[list[int]], Conflict | None]:
    """The options of each of ``pending``'s choices that the differences
    leave, by index, and the conflict of a choice that they leave none, if
    one is: an option is ruled out where the differences rule one of its
    differences out (the greatest that they let its ``b - a`` be is less
    than its distance), and a choice left one option takes it, whose
    differences then rule out others', in rounds, as a unit propagates in
    a satisfiability solver, until none changes. The conflict shows each
    choice that it takes from, with each option's rows and what rules each
    out, through the options that the choices before it were left; one that
    relates nothing across the rows first, as frames stand (``framed``)."""
    if not pending:
        return [], None
    rounds = _Rounds(constraints, pending)
    alive = [list(range(len(options))) for options, _, _ in pending]
    while True:
        scratch = rounds.closure(rounds.count)
        new: list[int] = []
        stuck: list[int] = []
        for k, (options, _, _) in enumerate(pending):
            if k in rounds.taken:
                continue
            for i in alive[k]:
                if _ruled_out(scratch, options[i]):
                    rounds.ruled[(k, i)] = rounds.count
            alive[k] = [i for i in alive[k] if (k, i) not in rounds.ruled]
            if not alive[k]:
                stuck.append(k)
            elif len(alive[k]) == 1:
                new.append(k)
        if stuck:
            # Of the choices that can't hold, the first whose conflict
            # relates nothing across the rows (across_rows), which no gap
            # between them changes, else the first.
            found = [rounds.explained(k) for k in stuck]
            return alive, next(
                (c for c in found if not across_rows(c, framed)), found[0]
            )
        if not new:
            return alive, None
        rounds.take({k: alive[k][0] for k in new})
        try:
            rounds.closure(rounds.count).check_differences()
        except ConstraintError as error:
            assert error.conflict is not None
            return alive, rounds.explained(None, error.conflict)


class _Rounds:
    """The rounds in which ``_propagated`` rules choices' options out and
    takes the one option that a choice is left: what rules an option out
    in a round is the differences and the options taken before it, which
    explain each other in the order taken, never in a circle."""

    def __init__(self, constraints: Constraints, pending: Sequence[_Pending]) -> None:
        self.constraints = constraints
        self.pending = pending
        # How many rounds have taken options.
        self.count = 0
        # The option that each choice took, and the round that it took
        # it in.
        self.taken: dict[int, tuple[int, int]] = {}
        # The round in which each option was ruled out, by choice and
        # option.
        self.ruled: dict[tuple[int, int], int] = {}
        # The choice whose option adds each difference, as the edges
        # state it.
        self.by_edge: dict[tuple[str, str, int, str], int] = {}
        self._closures: dict[int, Constraints] = {}

    def take(self, chosen: Mapping[int, int]) -> None:
        """Each of ``chosen``'s choices takes its option, in this round,
        and the next round begins."""
        grid = self.constraints.grid
        for k, option in chosen.items():
            self.taken[k] = (option, self.count)
            for a, b, distance, why, _ in self.pending[k][0][option]:
                a, b, units = self.constraints.unpinned(a, b, distance)
                self.by_edge[(a, b, units * grid, why)] = k
        self.count += 1

    def closure(self, upto: int) -> Constraints:
        """The differences with the options taken in the rounds before
        ``upto``."""
        found = self._closures.get(upto)
        if found is None:
            found = self.constraints.freed([])
            for k, (option, r) in self.taken.items():
                if r < upto:
                    for a, b, distance, why, of in self.pending[k][0][option]:
                        found.add(a, b, distance, why, of)
            self._closures[upto] = found
        return found

    def explained(self, last: int | None, cycle: Conflict | None = None) -> Conflict:
        """The conflict that propagating the choices found: the choice
        ``last``, which none of its options can hold, or a ``cycle`` of
        differences through options that choices took; with each choice
        that it takes from, its rows as ``Constraints.one_of`` states them,
        its binaries shown as the relations that they state, and for each
        option ruled out the longest path of differences that rules it out
        in the round that ruled it out."""
        grid = self.constraints.grid
        rows: list[Row] = []
        shown: set[int] = set()
        todo: list[int] = [] if last is None else [last]
        if cycle is not None:
            for row in cycle.rows:
                after = next((n for n, k in row.terms if k > 0), "$zero")
                before = next((n for n, k in row.terms if k < 0), "$zero")
                k = self.by_edge.get((before, after, row.lower * grid, row.reason))
                if k is not None:
                    todo.append(k)
                else:
                    rows.append(row)
        while todo:
            k = todo.pop(0)
            if k in shown:
                continue
            shown.add(k)
            options, reason, owner = self.pending[k]
            binaries = [f"{CHOICE}{k}.{i}" for i in range(len(options))]
            for i, option in enumerate(options):
                for a, b, distance, why, of in option:
                    a, b, units = self.constraints.unpinned(a, b, distance)
                    terms = _at_zero(((b, 1), (a, -1), (binaries[i], -1)))
                    rows.append(Row(terms, units - 1, None, why, of))
                r = self.ruled.get((k, i))
                if r is None:
                    continue
                closure = self.closure(r)
                a, b, _ = next(
                    self.constraints.unpinned(a, b, distance)
                    for a, b, distance, _, _ in option
                    if (high := closure.between(a, b)[1]) is not None
                    and high < distance
                )
                for edge in closure.path(b, a):
                    key = (edge.before, edge.after, edge.distance, edge.reason)
                    j = self.by_edge.get(key)
                    if j is not None:
                        todo.append(j)
                        continue
                    terms = _at_zero(((edge.after, 1), (edge.before, -1)))
                    rows.append(
                        Row(terms, edge.distance // grid, None, edge.reason, edge.names)
                    )
            rows.append(Row(tuple((b, 1) for b in binaries), 1, None, reason, (owner,)))
        unique = list(dict.fromkeys(rows))
        return Conflict(
            tuple(unique), grid, None, len(self.constraints.edges), chooses=True
        )


def _ruled_out(constraints: Constraints, option: Sequence[Difference]) -> bool:
    """Whether the differences rule ``option`` out: the greatest that they
    let one of its differences' ``b - a`` be is less than its distance."""
    for a, b, distance, _, _ in option:
        _, high = constraints.between(a, b)
        if high is not None and high < distance:
            return True
    return False


def _at_zero(terms: Sequence[tuple[str, int]]) -> tuple[tuple[str, int], ...]:
    """``terms`` without the origin, which is 0."""
    return tuple((n, k) for n, k in terms if n != "$zero")


def _before(low: Expr, high: Expr) -> tuple[str, str, int]:
    """``high >= low`` as a difference ``b >= a + distance``: a, b and the
    distance."""
    return low.variable, high.variable, low.offset - high.offset


def _difference(low: Expr, high: Expr, reason: str) -> Difference:
    """``high >= low``, with ``reason``, a difference of a choice's option,
    which names the routing object that its reason begins with."""
    a, b, distance = _before(low, high)
    return a, b, distance, reason, (reason.split(" ", 1)[0],)


def _gate_named(gate: Gate) -> str:
    """A gate as a constraint's reason names it."""
    c = gate.channel
    return f"{gate.member}'s gate at x = {um(c.x0)} to {um(c.x1)} um"


def _listed_members(band: Sequence[Gate]) -> str:
    """The members whose gates ``band`` holds, in its order, as a reason
    lists them: ``M1``, ``M1 and M2``, ``M1, M0 and M2``."""
    members = list(dict.fromkeys(g.member for g in band))
    if len(members) == 1:
        return members[0]
    return f"{', '.join(members[:-1])} and {members[-1]}"


def check_kept_off(
    gates: Sequence[Gate],
    drawn: Sequence[tuple[str, Shape]],
    base_shapes: Sequence[Shape],
) -> None:
    """Refuse what the lowering draws over a gate that a statement of the
    same metal keeps its metal off, a fill that it draws after its solve,
    at the chosen coordinates, which the solve doesn't place; and shares
    of a statement of equal coverage that the shapes drawn, with those
    drawn before the routing, leave further apart than the matching test
    allows, where shapes on one conductor overlap over a gate, which the
    solve counts once for each (``_covered_equally``), or a fill stands
    over one."""
    for owner, shape in drawn:
        if shape.layer not in COVERING:
            continue
        for gate in gates:
            if gate.coverage == "none" and shape.rect.overlaps(gate.channel):
                raise LayoutError(
                    f"{gate.statement}: {owner} ({shape.layer}, {shape.net}) at "
                    f"{shape.rect} stands over {gate.member}'s gate at "
                    f"{gate.channel}, though the solve kept the routing off it: "
                    "the lowering draws it after the solve, at the chosen "
                    "coordinates"
                )
    found: dict[str, dict[str, list[Rect]]] = {}
    for gate in gates:
        if gate.coverage == "equal":
            found.setdefault(gate.statement, {}).setdefault(gate.member, []).append(
                gate.channel
            )
    if not found:
        return
    covering = [s for s in base_shapes if s.layer in COVERING]
    covering += [s for _, s in drawn if s.layer in COVERING]
    for statement, channels in found.items():
        wrong = unequal_shares(channels, covering)
        if wrong:
            raise LayoutError(
                f"{statement}: {'; '.join(wrong)}, as drawn, though the solve "
                "placed the routing that crosses the gates for shares within "
                "it: shapes on one conductor overlap over a gate, whose area "
                "the solve counts once for each, or the lowering draws a fill "
                "over one after the solve"
            )
