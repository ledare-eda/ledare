"""Metric relations and separation proofs for a chosen routing topology."""

from collections import deque
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.lowering import _cpsat
from ic.ledare.layout.routing.lowering.metric import (
    CHOICE,
    BoxDependent,
    Conflict,
    ConstraintError,
    Determined,
    Fault,
    IntegerMetric,
    Row,
    Unanchored,
)


@dataclass(frozen=True)
class Edge:
    before: str
    after: str
    distance: int
    reason: str
    # The routing objects that ``reason`` names (see Row.names).
    names: tuple[str, ...] = ()
    # The graph's object that the edge comes from (see Row.source).
    source: str = ""


# What a Constraints was given, as given: a method's name and its
# arguments, which `freed` gives a Constraints again.
_Added = tuple[str, tuple[object, ...]]

# A difference of a choice's option (Constraints.one_of): b >= a +
# distance, in nm as given, in grid units once kept, with its reason and
# the routing objects that it names.
Difference = tuple[str, str, int, str, tuple[str, ...]]

# The prefix of a choice's binaries, one an option: 1 where the point
# stands in that option (metric.CHOICE).
_CHOICE = CHOICE


@dataclass(frozen=True)
class _Choice:
    """A choice that the metric solve makes: its options, each with its
    binary, and its rows, which ``settle`` replaces by the option that the
    solve's point stands in."""

    options: tuple[tuple[tuple[Difference, ...], str], ...]
    rows: tuple[Row, ...]


def _sum(a: str, b: str) -> tuple[tuple[str, int], ...]:
    """The terms of a + b: 2 a where they are one."""
    return ((a, 2),) if a == b else ((a, 1), (b, 1))


# The most that the solve holds a difference, a bound or a coefficient in, as
# its arrays and the Rust's Constraints and rows hold them: 64 bits.
_MOST = 2**63 - 1


def in_64_bits(value: int) -> bool:
    """Whether ``value`` fits the 64 bits in which the solve holds a
    difference, a bound or a coefficient, and the rules' `_core` takes an
    int."""
    return -_MOST - 1 <= value <= _MOST


def _difference(a: str, b: str, value: int, unit: str, reason: str) -> None:
    """Refuse the difference ``b - a >= value`` of ``reason`` that the solve
    would hold past its 64 bits, in ``unit``: a value derived from the request
    that the lowering doesn't take (decisions/authored_routing.md, "The
    lowering's requests and its results ... are messages ...")."""
    if not in_64_bits(value):
        raise LayoutError(
            f"{reason}: {b} - {a} >= {value} {unit}, past the 64 bits in which "
            "the solve holds a difference"
        )


def kept_row(row: Row) -> Row:
    """``row``, refused where a coefficient or a bound of it passes the 64
    bits in which the solve holds a row, the first in its order: a value
    derived from the request that the lowering doesn't take
    (decisions/authored_routing.md, "The lowering's requests and its results
    ... are messages ..."). Each row of the solve that the lowering makes is
    kept so, where it makes it, before anything uses or drops it."""
    for name, k in row.terms:
        if not in_64_bits(k):
            raise LayoutError(
                f"{row.reason}: {name}'s coefficient {k}, past the 64 bits in "
                "which the solve holds a row"
            )
    for bound in (row.lower, row.upper):
        if bound is not None and not in_64_bits(bound):
            raise LayoutError(
                f"{row.reason}: a bound of {bound} grid steps, past the 64 bits "
                "in which the solve holds a row"
            )
    return row


class Constraints:
    """b >= a + distance. Grid rounding occurs before adding each edge.

    ``pinned`` variables stand where they are, each at its value from the
    origin, on the grid: a native row's offset (``$row.<name>``), from which
    what moves with the row is measured. A relation of one is solved as the
    same relation of the origin, by its value, so that the rows add no
    variable to the solve; ``added`` keeps each relation as it was given, so
    that ``freed`` can solve them again with some of the pinned free."""

    def __init__(self, grid: int, pinned: Mapping[str, int] | None = None) -> None:
        self.grid = grid
        self.pinned = dict(pinned or {})
        self.added: list[_Added] = []
        self.edges: list[Edge] = []
        # Edges between the same two variables differ only in distance, and
        # only the largest constrains: an order between two wires states one
        # for every pair of their shapes, mostly the same pair of variables.
        self._edge: dict[tuple[str, str], int] = {}
        self.variables: set[str] = {"$zero"}
        self._paths: dict[str, dict[str, int]] = {}
        # The variables that equalities tie, for the distances between them.
        self._tied: _Tied | None = None
        self._differences_checked = False
        self.sums: list[Row] = []
        self.objective: dict[str, int] = {}
        # The cell's extent, by the edges that boundaries reach: among the
        # objective's optima, the metric solve takes the smallest.
        self.extent: dict[str, int] = {}
        # The variables in the order that breaks the metric solve's ties:
        # the graph's, not their names'.
        self.ties: list[str] = []
        self.metric: IntegerMetric | None = None
        # The choices that the metric solve makes (one_of), until settled.
        self.choices: list[_Choice] = []
        # Rows of the solve's alone, their variables, and which coordinates
        # determine those (transient).
        self.auxiliary: set[str] = set()
        self._transient: list[Row] = []
        self._determined: list[Determined] = []

    def add(
        self,
        a: str,
        b: str,
        distance: int,
        reason: str,
        names: Sequence[str] = (),
        source: str = "",
    ) -> None:
        self.added.append(("add", (a, b, distance, reason, tuple(names), source)))
        given = a, b
        if a in self.pinned:
            a, distance = "$zero", distance + self.pinned[a]
        if b in self.pinned:
            b, distance = "$zero", distance - self.pinned[b]
        # The distance as the edge holds it, refused past its 64 bits before
        # anything holds or drops it.
        kept = -(-distance // self.grid) * self.grid
        _difference(*given, kept, "nm", reason)
        if a == b and distance <= 0:
            return  # what it states holds
        self.variables.update((a, b))
        edge = Edge(a, b, kept, reason, tuple(names), source)
        i = self._edge.get((a, b))
        if i is None:
            self._edge[(a, b)] = len(self.edges)
            self.edges.append(edge)
        elif edge.distance > self.edges[i].distance:
            self.edges[i] = edge
        else:
            return
        self._paths.clear()
        self._tied = None
        self._differences_checked = False

    def equal(
        self,
        a: str,
        b: str,
        reason: str,
        names: Sequence[str] = (),
        source: str = "",
    ) -> None:
        self.add(a, b, 0, reason, names, source)
        self.add(b, a, 0, reason, names, source)

    def reflected(
        self,
        a: str,
        b: str,
        total: int,
        reason: str,
        names: Sequence[str] = (),
        rows: Sequence[str] = (),
        source: str = "",
    ) -> None:
        """a + b = total, plus each of ``rows`` (once for each time that it
        is named): two points reflected about a centre that moves with the
        rows of the two pins that it is between; a point that is its own
        image, a and b one, on the centre."""
        self.added.append(
            ("reflected", (a, b, total, reason, tuple(names), tuple(rows), source))
        )
        free: dict[str, int] = {}
        for row in rows:
            if row in self.pinned:
                total += self.pinned[row]
            else:
                free[row] = free.get(row, 0) - 1
        units = total // self.grid
        row = kept_row(
            Row(
                (*_sum(a, b), *free.items()),
                units,
                units,
                reason,
                tuple(names),
                source=source,
            )
        )
        if total % self.grid:
            raise ConstraintError("reflection_grid", reason=reason)
        self.variables.update(n for n, _ in row.terms)
        if a == b and not free and units % 2:
            raise ConstraintError("own_image", reason=reason)
        self.sums.append(row)

    def summed(
        self,
        terms: Sequence[tuple[str, int]],
        total: int,
        reason: str,
        names: Sequence[str] = (),
    ) -> None:
        """The sum of ``terms``, each a variable and its coefficient, is
        ``total`` (nm): a relation of several variables, as two gaps between
        native rows held equal, each the difference of two rows' offsets. A
        pinned variable stands at its value."""
        self.added.append(("summed", (tuple(terms), total, reason, tuple(names))))
        free: dict[str, int] = {}
        for name, coefficient in terms:
            if name in self.pinned:
                total -= coefficient * self.pinned[name]
            else:
                free[name] = free.get(name, 0) + coefficient
        kept = tuple((n, c) for n, c in free.items() if c)
        units = total // self.grid
        row = kept_row(Row(kept, units, units, reason, tuple(names)))
        if total % self.grid:
            raise ConstraintError("off_grid", reason=reason)
        if not kept:
            if total:
                raise ConstraintError("not_where", reason=reason)
            return
        self.variables.update(n for n, _ in kept)
        self.sums.append(row)

    def reflected_about(
        self,
        a: str,
        b: str,
        centre: str,
        reason: str,
        names: Sequence[str] = (),
        source: str = "",
    ) -> None:
        """a and b reflected about a centre that is a variable itself; a
        point that is its own image, a and b one, on it."""
        self.added.append(
            ("reflected_about", (a, b, centre, reason, tuple(names), source))
        )
        self.variables.update((a, b, centre))
        terms = (*_sum(a, b), (centre, -2))
        self.sums.append(Row(terms, 0, 0, reason, tuple(names), source=source))

    def one_of(
        self,
        name: str,
        options: Sequence[Sequence[Difference]],
        reason: str,
        names: Sequence[str] = (),
        big: int = 0,
        left: Sequence[int] | None = None,
    ) -> list[str]:
        """At least one of ``options``, each differences ``b >= a +
        distance`` that hold together, as ``add`` states them, each with a
        reason of its own: a disjunction, which the metric solve holds by a
        binary for each option, 1 where the point stands in it, the
        option's rows relaxed by ``big`` nm where it is 0, and their sum at
        least 1 (``reason``), each binary from 0 to 1 (``metric.CHOICE``).
        ``big`` exceeds any distance between two
        coordinates that the solve could give. A difference that the pinned
        variables decide is left out of its option where it holds, and the
        option where it fails; an option left with no difference holds the
        whole choice; a choice of one option is that option's differences,
        and one of none can't hold. ``settle`` replaces a choice by the
        option that the solve's point stands in, once solved. The solve
        breaks its ties in coordinates alone (``ties``): which options hold
        follows from them. With ``left``, only those of the options, by
        index, are stated here, where the others are known not to hold, as
        the pinned variables stand; ``freed`` states them all again, as
        they may hold with some of those variables free (the room between
        native rows). The binaries of the options stated, in their order;
        none where one option or none is left."""
        self.added.append(
            (
                "one_of",
                (name, tuple(tuple(o) for o in options), reason, tuple(names), big),
            )
        )
        if left is not None:
            options = [options[i] for i in left]
        kept: list[tuple[Difference, ...]] = []
        for option in options:
            held: list[Difference] = []
            for a, b, distance, why, of in option:
                given = a, b
                if a in self.pinned:
                    a, distance = "$zero", distance + self.pinned[a]
                if b in self.pinned:
                    b, distance = "$zero", distance - self.pinned[b]
                units = -(-distance // self.grid)
                # In grid units, as the choice holds it, refused past its 64
                # bits before anything holds or drops it.
                _difference(*given, units, "grid steps", why)
                if a == b:
                    if units > 0:
                        break  # this option fails wherever the point is
                    continue
                held.append((a, b, units, why, tuple(of)))
            else:
                if not held:
                    return []  # this option holds wherever the point is
                kept.append(tuple(held))
        if len(kept) == 1:
            for a, b, units, why, of in kept[0]:
                self.add(a, b, units * self.grid, why, of)
            return []
        if not kept:
            # No option can hold: a row that nothing meets, which says why.
            self.sums.append(
                Row(
                    (), 1, None, f"{reason}: none of its options can hold", tuple(names)
                )
            )
            return []
        units = -(-big // self.grid)
        rows: list[Row] = []
        binaries: list[str] = []
        for k, option in enumerate(kept):
            binary = f"{_CHOICE}{name}.{k}"
            binaries.append(binary)
            for a, b, need, why, of in option:
                terms = ((b, 1), (a, -1), (binary, -units))
                rows.append(kept_row(Row(terms, need - units, None, why, of)))
        rows.append(
            Row(
                tuple((binary, 1) for binary in binaries), 1, None, reason, tuple(names)
            )
        )
        self.variables.update(n for row in rows for n, _ in row.terms)
        self.sums.extend(rows)
        self.choices.append(
            _Choice(tuple(zip(kept, binaries, strict=True)), tuple(rows))
        )
        return binaries

    def transient(
        self,
        rows: Sequence[Row],
        auxiliary: Sequence[str],
        determined: Sequence[Determined] = (),
    ) -> None:
        """Rows of the solve's alone, over ``auxiliary`` variables of their
        own, as a statement of the same metal's equal coverage relates
        where the shapes that cross the gates stand to each member's share:
        the solve meets them, and ``settle`` drops them and their variables
        with the choices, as the point that it found meets them. ``freed``
        doesn't state them again: the room between native rows leaves them
        out. The auxiliary variables break no tie; those named as a
        choice's binaries (``metric.CHOICE``) are binaries. Each of
        ``determined`` names coordinates and auxiliary variables that they
        determine, which the tie-breaks fix once they have fixed those
        (``IntegerMetric``'s ``determined``). Each row is refused where it
        passes the 64 bits in which the solve holds a row (`kept_row`)."""
        for row in rows:
            kept_row(row)
        self.sums.extend(rows)
        self.variables.update(n for row in rows for n, _ in row.terms)
        self.auxiliary.update(auxiliary)
        self._transient.extend(rows)
        self._determined.extend(determined)

    def holds(self, a: str, b: str, distance: int) -> bool:
        """Whether the differences prove ``b >= a + distance`` wherever they
        hold, the pinned variables where they stand."""
        low, _ = self.between(a, b)
        return low is not None and low >= distance

    def unpinned(self, a: str, b: str, distance: int) -> tuple[str, str, int]:
        """``b >= a + distance`` as the edges state it: the pinned
        variables as the origin, by their values, and the distance in
        grid units, rounded up."""
        if a in self.pinned:
            a, distance = "$zero", distance + self.pinned[a]
        if b in self.pinned:
            b, distance = "$zero", distance - self.pinned[b]
        return a, b, -(-distance // self.grid)

    def path(self, start: str, end: str) -> list[Edge]:
        """The edges of a longest path of differences from ``start`` to
        ``end``, which ``check_differences`` has found free of positive
        cycles, in order; empty where none leads there."""
        self.check_differences()
        out: dict[str, list[Edge]] = {}
        for e in self.edges:
            out.setdefault(e.before, []).append(e)
        found = {start: 0}
        parent: dict[str, Edge] = {}
        queue = deque((start,))
        queued = {start}
        while queue:
            before = queue.popleft()
            queued.discard(before)
            for e in out.get(before, ()):
                length = found[before] + e.distance
                if found.get(e.after, length - 1) < length:
                    found[e.after] = length
                    parent[e.after] = e
                    if e.after not in queued:
                        queued.add(e.after)
                        queue.append(e.after)
        if end not in found:
            return []
        edges: list[Edge] = []
        at = end
        while at != start:
            edges.append(parent[at])
            at = parent[at].before
        return edges[::-1]

    def between(self, a: str, b: str) -> tuple[int | None, int | None]:
        """The least and the greatest that the differences let ``b - a``
        be, the pinned variables where they stand; None where they don't
        bound it."""
        offset = 0
        if a in self.pinned:
            a, offset = "$zero", offset + self.pinned[a]
        if b in self.pinned:
            b, offset = "$zero", offset - self.pinned[b]
        if a == b:
            return -offset, -offset
        low, high = self.distance(a, b), self.distance(b, a)
        return (
            None if low is None else low - offset,
            None if high is None else -high - offset,
        )

    def settle(self, coordinates: Mapping[str, int]) -> dict[str, int]:
        """The choices that the solve made, each replaced by the first of
        its options that ``coordinates``, its point, stand in, as the
        differences that it states, so that the clearance proofs that
        follow ask about that point's sides; and the coordinates without
        the choices' binaries."""
        if not self.choices and not self._transient:
            return dict(coordinates)
        rows = {id(row) for choice in self.choices for row in choice.rows}
        rows |= {id(row) for row in self._transient}
        binaries = {binary for choice in self.choices for _, binary in choice.options}
        binaries |= self.auxiliary
        held: list[Difference] = []
        for choice in self.choices:
            for option, _ in choice.options:
                if all(
                    coordinates[b] - coordinates[a] >= units * self.grid
                    for a, b, units, _, _ in option
                ):
                    held.extend(option)
                    break
            else:
                raise Fault(
                    f"the metric solve's point stands in none of the options of "
                    f"{choice.rows[-1].reason}, though it meets every row: a fault "
                    "of the solver, not contradictory geometry"
                )
        self.choices = []
        self._transient = []
        self._determined = []
        self.auxiliary = set()
        self.sums = [row for row in self.sums if id(row) not in rows]
        self.variables -= binaries
        for a, b, units, why, of in held:
            self.add(a, b, units * self.grid, why, of)
        old = self.metric
        self.metric = self._metric() if self.sums or self.extent else None
        if old is not None and self.metric is not None:
            # The budget is the solve's, across the metrics that settling
            # its choices makes.
            self.metric.work = old.work
        return {n: v for n, v in coordinates.items() if n not in binaries}

    def decide(
        self,
        levels: Sequence[tuple[str, Mapping[str, int]]],
        preference: Mapping[str, int],
        ties: Sequence[str],
    ) -> dict[str, int]:
        """The point at which the metric solve decides the variables of
        ``ties``, binaries of open choices and the rows' offsets: ``levels``
        the least they can be in turn, then the objective, the extent and
        ``preference``, then ``ties`` each in turn as low as it can be;
        the other coordinates stand anywhere that meets every relation, for
        the caller to place the rows there and draw with the choices as
        decided. Raises ConstraintError where nothing meets the relations,
        with a conflict among them."""
        self.check_differences()
        solved = self._metric().solve(
            self.objective,
            self.extent,
            ties,
            rest=False,
            levels=levels,
            preference=preference,
        )
        return {n: v * self.grid for n, v in solved.items()}

    def release(
        self,
        rows: Collection[Row],
        auxiliary: Collection[str],
        held: Sequence[Difference],
    ) -> None:
        """``rows``, rows of the solve's alone (``transient``) over
        ``auxiliary`` variables, dropped with them and what they determine,
        and ``held`` stated in their place, as the point that decided them
        stands in it: the open choices that they made, as decided."""
        dropped = {id(row) for row in rows}
        self.sums = [row for row in self.sums if id(row) not in dropped]
        self._transient = [row for row in self._transient if id(row) not in dropped]
        gone = set(auxiliary)
        self.auxiliary -= gone
        self.variables -= gone
        self._determined = [d for d in self._determined if not gone & set(d[0])]
        for a, b, distance, why, of in held:
            self.add(a, b, distance, why, of)

    def at_least_apart(
        self,
        gap: str,
        a: str,
        b: str,
        reason: str,
        names: Sequence[str] = (),
        source: str = "",
    ) -> None:
        """gap >= |a - b|, for an objective that draws a and b together."""
        self.added.append(("at_least_apart", (gap, a, b, reason, tuple(names), source)))
        self.variables.update((gap, a, b))
        for sign in (-1, 1):
            terms = ((gap, 1), (a, sign), (b, -sign))
            self.sums.append(Row(terms, 0, None, reason, tuple(names), source=source))

    def bound(self, before: str, after: str) -> int | None:
        # Without reflections the relations are all differences, whose
        # longest paths are the exact bounds, though the metric solve chose
        # the coordinates (for the cell's edges).
        if self.metric is None or not self.sums:
            return self.distance(before, after)
        if before == after:
            return 0
        try:
            value = self.metric.minimum({after: 1, before: -1})
        except ConstraintError as error:
            # The metric exists once solve() has found a point that meets
            # every row, so a clearance query's rows are feasible.
            raise Fault(
                f"the metric solver called the clearance query {after} - {before} "
                "infeasible, though the chosen coordinates meet every row: a "
                "fault of the solver, not contradictory geometry"
            ) from error
        return value * self.grid

    def freed(self, free: Sequence[str], given: int | None = None) -> "Constraints":
        """These relations again, or the first ``given`` of them, with the
        pinned variables ``free`` free: variables of the solve, as they were
        given. The objective, the extent and the ties are left out, for the
        caller to state."""
        freed = Constraints(
            self.grid, {n: v for n, v in self.pinned.items() if n not in free}
        )
        for method, arguments in self.added[:given]:
            getattr(freed, method)(*arguments)
        return freed

    def lowest(self, names: Sequence[str], *, narrow: bool = False) -> dict[str, int]:
        """Values of ``names`` that meet every relation: the last of them as
        low as it can be, then the others in turn, each as low as it can be
        with those before it where they are. Raises ConstraintError where
        nothing meets the relations, with a conflict among them where the
        differences contradict, or where ``narrow`` asks for one; and
        BoxDependent where the values hold only with other variables beyond
        half the metric solve's box (IntegerMetric.anchored), whether a
        metric solve finds them or not."""
        self.check_differences()
        if not self.sums:
            # The least values of a system of differences are each the least
            # that it allows, all at once, and together a point that meets
            # every relation: with every variable within half the box, the
            # witness that the values don't depend on it, which the metric
            # is asked for otherwise.
            values = self.from_variable("$zero")
            missing = [n for n in names if n not in values]
            if missing:
                raise Unanchored(missing)
            half = _cpsat.BOX // 2 * self.grid
            witnessed = self.variables <= values.keys() and all(
                abs(v) <= half for v in values.values()
            )
            if not witnessed and not self._metric().anchored(
                {n: values[n] // self.grid for n in names}
            ):
                raise BoxDependent(names)
            return {n: values[n] for n in names}
        metric = self._metric()
        solved = metric.solve(
            {names[-1]: 1}, ties=names[:-1], rest=False, narrow=narrow
        )
        values = {n: solved[n] for n in names}
        if not metric.anchored(values):
            raise BoxDependent(names)
        return {n: v * self.grid for n, v in values.items()}

    def least(
        self,
        objective: Mapping[str, int],
        extent: Mapping[str, int],
        ties: Sequence[str],
    ) -> dict[str, int]:
        """Values that meet every relation: ``objective`` the least it can
        be, then among those ``extent``, then each of ``ties`` in turn as
        low as it can be with those before it where they are. Raises
        ConstraintError where nothing meets the relations, with a conflict
        among them, and BoxDependent where those values hold only with other
        variables beyond half the metric solve's box
        (IntegerMetric.anchored)."""
        self.check_differences()
        metric = self._metric()
        solved = metric.solve(
            dict(objective), dict(extent), ties, rest=False, narrow=True
        )
        results = [
            n for n in dict.fromkeys([*objective, *extent, *ties]) if n in solved
        ]
        if not metric.anchored({n: solved[n] for n in results}):
            raise BoxDependent(results)
        return {n: v * self.grid for n, v in solved.items()}

    def _metric(self) -> IntegerMetric:
        """The metric solve of the relations, its rows in the order that
        they were added."""
        rows = [
            Row(
                ((e.after, 1), (e.before, -1)),
                e.distance // self.grid,
                None,
                e.reason,
                e.names,
                source=e.source,
            )
            for e in self.edges
        ]
        rows.extend(self.sums)
        rows.append(Row((("$zero", 1),), 0, 0, "coordinate origin"))
        choices = {binary for choice in self.choices for _, binary in choice.options}
        choices |= self.auxiliary
        return IntegerMetric(
            sorted(self.variables),
            rows,
            grid=self.grid,
            choices=choices,
            determined=self._determined,
        )

    def solve(self) -> dict[str, int]:
        """Coordinates that meet every relation: the metric solve's, which
        shortens the wires, where a reflection relates two of them or the
        cell's edges are variables (``extent``), else each at the least
        that the relations allow."""
        self.check_differences()
        if self.sums or self.extent:
            self.metric = self._metric()
            solved = self.metric.solve(self.objective, self.extent, self.ties)
            return {n: v * self.grid for n, v in solved.items()}
        values = self.from_variable("$zero")
        missing = self.variables - values.keys()
        if missing:
            raise Unanchored(sorted(missing))
        return values

    def check_differences(self) -> None:
        """Reject contradictory orders before using paths as clearance proofs:
        a cycle of differences whose distances add up to more than nothing,
        which Bellman-Ford's predecessors lead to, raises ConstraintError
        with the cycle as its conflict."""
        if self._differences_checked:
            return
        # First find positive cycles even in an unanchored coordinate component.
        names = list(self.variables)
        index = {n: i for i, n in enumerate(names)}
        found = _positive_cycle(
            names,
            [index[e.before] for e in self.edges],
            [index[e.after] for e in self.edges],
            [e.distance for e in self.edges],
        )
        if found is not None:
            parents, last = found
            raise ConstraintError.of(
                self._cycle(
                    {names[i]: self.edges[k] for i, k in enumerate(parents) if k >= 0},
                    names[last],
                )
            )
        self._differences_checked = True

    def _cycle(self, parents: dict[str, Edge], last: str) -> Conflict:
        """The cycle that the predecessors lead to from ``last``, which a
        pass changed after as many passes as there are variables: each edge
        a step forward, from the origin where the cycle passes it. A cycle of
        predecessors adds up to more than nothing, and each of its edges is
        needed: without one, the rest are a path, which can hold."""
        for _ in self.variables:
            last = parents[last].before
        cycle: list[Edge] = []
        while not cycle or last != cycle[0].after:
            cycle.append(parents[last])
            last = cycle[-1].before
        cycle.reverse()
        first = next((i for i, e in enumerate(cycle) if e.before == "$zero"), 0)
        cycle = cycle[first:] + cycle[:first]
        rows = []
        for e in cycle:
            # An equality shows as one: its other edge has the opposite
            # distance, for the same reason.
            back = self._edge.get((e.after, e.before))
            units = e.distance // self.grid
            equal = (
                back is not None
                and self.edges[back].distance == -e.distance
                and self.edges[back].reason == e.reason
            )
            terms = tuple(
                (n, k) for n, k in ((e.after, 1), (e.before, -1)) if n != "$zero"
            )
            upper = units if equal else None
            rows.append(Row(terms, units, upper, e.reason, e.names, source=e.source))
        return Conflict(tuple(rows), self.grid, (1,) * len(rows), len(self.edges))

    def from_variable(self, start: str) -> dict[str, int]:
        """The longest paths from ``start`` to each variable that it
        reaches, by the differences, which ``check_differences`` has found
        free of positive cycles."""
        self.check_differences()
        found = self._paths.get(start)
        if found is None:
            out: dict[str, dict[str, int]] = {}
            for e in self.edges:
                out.setdefault(e.before, {})[e.after] = e.distance
            found = self._paths[start] = _longest(start, out)
        return found

    def distance(self, before: str, after: str) -> int | None:
        """The longest path from ``before`` to ``after`` by the differences,
        ``from_variable(before).get(after)``, which bounds ``after -
        before`` from below: by the paths between the classes of variables
        that equalities tie, each a variable and its offset from it, a few
        hundred for a thousand variables of a large picture, from the class
        of ``before``; or, where ``after`` is the origin or a row's offset,
        which most proofs against placed shapes ask, to its class from all
        of them at once."""
        self.check_differences()
        if self._tied is None:
            self._tied = _Tied(self.edges)
        return self._tied.distance(before, after)


class _Tied:
    """The longest paths between the classes of variables that equalities
    tie, two differences b - a >= d and a - b >= -d: each class a variable
    of it, its root, and each variable's offset from its root, which it is
    wherever the differences hold, so that a path between two variables is
    the path between their roots, less the first's offset and plus the
    second's. For differences without a positive cycle, which tie each
    variable to its root by one offset."""

    def __init__(self, edges: Sequence[Edge]) -> None:
        distances = {(e.before, e.after): e.distance for e in edges}
        self._parent: dict[str, str] = {}
        # By how much a variable is above its parent.
        self._above: dict[str, int] = {}
        for (a, b), d in distances.items():
            if a < b and distances.get((b, a)) == -d:
                # b = a + d: the root of b's class is above a's by as much
                # as ties them.
                (p, x), (q, y) = self._root(a), self._root(b)
                if p != q:
                    self._parent[q] = p
                    self._above[q] = x + d - y
        self._at = {n: self._root(n) for pair in distances for n in pair}
        self._out: dict[str, dict[str, int]] = {}
        self._into: dict[str, dict[str, int]] = {}
        for (a, b), d in distances.items():
            (p, x), (q, y) = self._at[a], self._at[b]
            if p == q:
                continue
            # b >= a + d, as q + y >= p + x + d.
            length = x + d - y
            if self._out.setdefault(p, {}).get(q, length - 1) < length:
                self._out[p][q] = length
                self._into.setdefault(q, {})[p] = length
        self._from: dict[str, dict[str, int]] = {}
        self._to: dict[str, dict[str, int]] = {}

    def _root(self, name: str) -> tuple[str, int]:
        """The root of ``name``'s class and its offset from it, each
        variable on the way there tied to it directly."""
        path = []
        while name in self._parent:
            path.append(name)
            name = self._parent[name]
        offset = 0
        for n in reversed(path):
            offset += self._above[n]
            self._parent[n], self._above[n] = name, offset
        return name, offset

    def distance(self, before: str, after: str) -> int | None:
        (p, x), (q, y) = (
            self._at.get(before, (before, 0)),
            self._at.get(after, (after, 0)),
        )
        if after == "$zero" or after.startswith("$row."):
            to = self._to.get(q)
            if to is None:
                to = self._to[q] = _longest(q, self._into)
            found = to.get(p)
        else:
            reached = self._from.get(p)
            if reached is None:
                reached = self._from[p] = _longest(p, self._out)
            found = reached.get(q)
        return None if found is None else found - x + y


def _longest(start: str, edges: Mapping[str, Mapping[str, int]]) -> dict[str, int]:
    """The longest paths from ``start`` along ``edges``, by the variable
    that each edge leads from, to the variable and its distance, which
    have no cycle that adds up to more than nothing: each edge relaxed from
    a queue of the variables whose paths grew, rather than every edge in
    each of as many passes as the paths have edges."""
    found = {start: 0}
    queue = deque((start,))
    queued = {start}
    while queue:
        before = queue.popleft()
        queued.discard(before)
        base = found[before]
        for after, distance in edges.get(before, {}).items():
            length = base + distance
            if found.get(after, length - 1) < length:
                found[after] = length
                if after not in queued:
                    queued.add(after)
                    queue.append(after)
    return found


# The longest period of the passes that the cycle check recognises. The
# blocks' contradictions repeat with a period of up to 15 passes; with a
# bound of 4, the check ran all the passes of the folded cascode's whose
# period is 5 or more, over a third of its draw (!344). The bound costs the
# history of 3 x 32 passes, and in every pass a comparison of the values
# for each period whose relaxed edges match: on a chain of 1,200 variables
# listed against its direction, fed by a cycle that gains 2 a pass, whose
# growth spreads a hop a pass, the check took 1.75 s against 0.30 s with
# a bound of 4.
_PERIOD = 32


def _positive_cycle(
    names: Sequence[str],
    befores: Sequence[int],
    afters: Sequence[int],
    distances: Sequence[int],
) -> tuple[list[int], int] | None:
    """Bellman-Ford's passes over the edges, each from ``befores`` to
    ``afters`` by its distance, from every variable at 0, by the variables'
    indices: as many passes as there are ``names``, as a positive cycle
    takes them all, but where one changes nothing, which returns None; else
    each variable's parent edge, -1 for none, and the variable that the
    last pass changed last, as the passes leave them, for the cycle that
    they lead to (``Constraints._cycle``).

    Where the passes repeat, with a period of up to _PERIOD passes, their
    values grown by as much each period, the passes after them repeat too
    until a comparison changes its outcome, and each comparison's margin
    grows by as much each period: so where none of them would change its
    outcome by the last pass, the passes stop at the one of the last one's
    phase, which leaves what the last would. A large picture's lowering
    whose orders contradict took over a thousand passes over some five
    thousand edges, half a second, where its passes repeat after about
    twenty: a pass whose relaxations are those of the pass a period
    before maps the values as that pass did, by adding to each the value
    of a variable at its start and a constant, so values grown by as much
    a period keep growing by as much, and so do the margins."""
    passes = len(names)
    edges = list(zip(range(len(befores)), befores, afters, distances))
    values = [0] * passes
    parents = [-1] * passes
    last = names.index("$zero")
    # Each pass's values as it started, the edges that it relaxed, and each
    # edge's margin there: by how much it raised its end, or failed to.
    history: list[tuple[list[int], list[int], list[int]]] = []
    settled = -1
    # The periods whose passes repeat but some margin of which changes its
    # sign before the last pass, each with the pass at which the first
    # does (`_period`).
    waiting: dict[int, int] = {}
    for p in range(passes):
        start = list(values)
        relaxed: list[int] = []
        margins: list[int] = []
        for k, before, after, distance in edges:
            margin = values[before] + distance - values[after]
            margins.append(margin)
            if margin > 0:
                values[after] += margin
                parents[after] = k
                last = after
                relaxed.append(k)
        if not relaxed:
            return None
        if p == settled:
            break
        history.append((start, relaxed, margins))
        del history[: -3 * _PERIOD]
        if settled < 0:
            period = _period(history, passes, p, waiting)
            if period:
                settled = p + (passes - 1 - p) % period
                if settled == p:
                    break
    return parents, last


def _period(
    history: Sequence[tuple[list[int], list[int], list[int]]],
    passes: int,
    p: int,
    waiting: dict[int, int] | None = None,
) -> int:
    """The period with which the last passes of ``history`` repeat, the
    last of them pass ``p`` of ``passes``, as _positive_cycle takes it: the
    same edges relaxed in each of three periods, the values at each pass's
    start grown by as much in the second as in the first, and no margin of
    the third's that would change its sign by the last pass of its phase;
    or 0.

    A period whose passes repeat but some margin of which would change its
    sign goes in ``waiting``, with the pass at which the first does, before
    which neither it nor its multiples are tried again: their passes
    repeat until then, so the check would compare their values and
    margins in every pass, and a slow cycle that a fast one overtakes, as
    on the mirror bank, may hold out for most of the passes. Skipping a
    period can only stop the passes later, at the same predecessors; and a
    period is taken only where no margin changes its sign, whatever pass
    the waiting gives, so that a fault there could only mistime the
    skipping."""
    if waiting is None:
        waiting = {}
    for period in range(1, _PERIOD + 1):
        if len(history) < 3 * period:
            return 0
        if any(period % k == 0 and p < until for k, until in waiting.items()):
            continue
        h = history[-3 * period :]
        if any(
            h[i][1] != h[i + period][1] or h[i][1] != h[i + 2 * period][1]
            for i in range(period)
        ):
            continue
        if any(
            any(
                c - b != b - a
                for a, b, c in zip(h[i][0], h[i + period][0], h[i + 2 * period][0])
            )
            for i in range(period)
        ):
            continue
        # Whether a margin changes its sign by the last pass of its phase,
        # and the first pass at which one does.
        changes = False
        first = passes
        for i in range(period):
            # This pass, the last of its phase in the history, and the
            # passes left of its phase after it.
            q = p - period + 1 + i
            left = (passes - 1 - q) // period
            now, then = h[i + 2 * period][2], h[i + period][2]
            for m, n in zip(now, then):
                if (m > 0) != (m + left * (m - n) > 0):
                    changes = True
                    # The periods after which it does: m - n is negative
                    # where m is positive, and positive where it isn't.
                    grows = m - n
                    after = -(m // grows) if m > 0 else -m // grows + 1
                    first = min(first, q + after * period)
        if not changes:
            return period
        waiting[period] = first
    return 0
