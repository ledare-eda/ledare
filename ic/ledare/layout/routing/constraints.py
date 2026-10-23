"""Metric relations and separation proofs for a chosen routing topology."""

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.metric import (
    Conflict,
    ConstraintError,
    IntegerMetric,
    Row,
    UnspecifiedGeometry,
)


@dataclass(frozen=True)
class Edge:
    before: str
    after: str
    distance: int
    reason: str
    # The routing objects that ``reason`` names (see Row.names).
    names: tuple[str, ...] = ()


class Constraints:
    """b >= a + distance. Grid rounding occurs before adding each edge."""

    def __init__(self, grid: int) -> None:
        self.grid = grid
        self.edges: list[Edge] = []
        # Edges between the same two variables differ only in distance, and
        # only the largest constrains: an order between two wires states one
        # for every pair of their shapes, mostly the same pair of variables.
        self._edge: dict[tuple[str, str], int] = {}
        self.variables: set[str] = {"$zero"}
        self._paths: dict[str, dict[str, int]] = {}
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

    def add(
        self, a: str, b: str, distance: int, reason: str, names: Sequence[str] = ()
    ) -> None:
        self.variables.update((a, b))
        edge = Edge(a, b, -(-distance // self.grid) * self.grid, reason, tuple(names))
        i = self._edge.get((a, b))
        if i is None:
            self._edge[(a, b)] = len(self.edges)
            self.edges.append(edge)
        elif edge.distance > self.edges[i].distance:
            self.edges[i] = edge
        else:
            return
        self._paths.clear()
        self._differences_checked = False

    def equal(self, a: str, b: str, reason: str, names: Sequence[str] = ()) -> None:
        self.add(a, b, 0, reason, names)
        self.add(b, a, 0, reason, names)

    def reflected(
        self, a: str, b: str, total: int, reason: str, names: Sequence[str] = ()
    ) -> None:
        if total % self.grid:
            raise ConstraintError(f"{reason}: reflection is incompatible with the grid")
        self.variables.update((a, b))
        units = total // self.grid
        self.sums.append(Row(((a, 1), (b, 1)), units, units, reason, tuple(names)))

    def reflected_about(
        self, a: str, b: str, centre: str, reason: str, names: Sequence[str] = ()
    ) -> None:
        """a and b reflected about a centre that is a variable itself."""
        self.variables.update((a, b, centre))
        self.sums.append(
            Row(((a, 1), (b, 1), (centre, -2)), 0, 0, reason, tuple(names))
        )

    def at_least_apart(
        self, gap: str, a: str, b: str, reason: str, names: Sequence[str] = ()
    ) -> None:
        """gap >= |a - b|, for an objective that draws a and b together."""
        self.variables.update((gap, a, b))
        for sign in (-1, 1):
            self.sums.append(
                Row(((gap, 1), (a, sign), (b, -sign)), 0, None, reason, tuple(names))
            )

    def bound(self, before: str, after: str) -> int | None:
        # Without reflections the relations are all differences, whose
        # longest paths are the exact bounds, though the metric solve chose
        # the coordinates (for the cell's edges).
        if self.metric is None or not self.sums:
            return self.from_variable(before).get(after)
        if before == after:
            return 0
        try:
            value = self.metric.minimum({after: 1, before: -1})
        except ConstraintError as error:
            # The metric exists once solve() has found a point that meets
            # every row, so a clearance query's rows are feasible.
            raise LayoutError(
                f"the metric solver called the clearance query {after} - {before} "
                "infeasible, though the chosen coordinates meet every row: a "
                "fault of the solver, not contradictory geometry"
            ) from error
        return None if value is None else value * self.grid

    def solve(self) -> dict[str, int]:
        """Coordinates that meet every relation: the metric solve's, which
        shortens the wires, where a reflection relates two of them or the
        cell's edges are variables (``extent``), else each at the least
        that the relations allow."""
        self.check_differences()
        if self.sums or self.extent:
            rows = [
                Row(
                    ((e.after, 1), (e.before, -1)),
                    e.distance // self.grid,
                    None,
                    e.reason,
                    e.names,
                )
                for e in self.edges
            ]
            rows.extend(self.sums)
            rows.append(Row((("$zero", 1),), 0, 0, "coordinate origin"))
            self.metric = IntegerMetric(sorted(self.variables), rows, grid=self.grid)
            solved = self.metric.solve(self.objective, self.extent, self.ties)
            return {n: v * self.grid for n, v in solved.items()}
        values = self.from_variable("$zero")
        missing = self.variables - values.keys()
        if missing:
            raise UnspecifiedGeometry(
                f"no lower anchor for {sorted(missing)}; add a spatial relation to a terminal or placed object"
            )
        return values

    def check_differences(self) -> None:
        """Reject contradictory orders before using paths as clearance proofs:
        a cycle of differences whose distances add up to more than nothing,
        which Bellman-Ford's predecessors lead to, raises ConstraintError
        with the cycle as its conflict."""
        if self._differences_checked:
            return
        # First find positive cycles even in an unanchored coordinate component.
        values = dict.fromkeys(self.variables, 0)
        parents: dict[str, Edge] = {}
        last = "$zero"
        for _ in self.variables:
            changed = False
            for e in self.edges:
                if values[e.after] < values[e.before] + e.distance:
                    values[e.after] = values[e.before] + e.distance
                    parents[e.after] = e
                    last, changed = e.after, True
            if not changed:
                break
        else:
            raise ConstraintError.of(self._cycle(parents, last))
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
            rows.append(Row(terms, units, units if equal else None, e.reason, e.names))
        return Conflict(tuple(rows), self.grid, (1,) * len(rows), len(self.edges))

    def from_variable(self, start: str) -> dict[str, int]:
        self.check_differences()
        if start not in self._paths:
            result = {start: 0}
            for _ in range(len(self.variables) - 1):
                changed = False
                for e in self.edges:
                    if e.before in result and (
                        e.after not in result
                        or result[e.after] < result[e.before] + e.distance
                    ):
                        result[e.after] = result[e.before] + e.distance
                        changed = True
                if not changed:
                    break
            self._paths[start] = result
        return self._paths[start]
