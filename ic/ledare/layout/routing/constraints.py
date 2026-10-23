"""Metric relations and separation proofs for a chosen routing topology."""

from dataclasses import dataclass

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.metric import (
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

    def add(self, a: str, b: str, distance: int, reason: str) -> None:
        self.variables.update((a, b))
        edge = Edge(a, b, -(-distance // self.grid) * self.grid, reason)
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

    def equal(self, a: str, b: str, reason: str) -> None:
        self.add(a, b, 0, reason)
        self.add(b, a, 0, reason)

    def reflected(self, a: str, b: str, total: int, reason: str) -> None:
        if total % self.grid:
            raise ConstraintError(f"{reason}: reflection is incompatible with the grid")
        self.variables.update((a, b))
        self.sums.append(
            Row(((a, 1), (b, 1)), total // self.grid, total // self.grid, reason)
        )

    def reflected_about(self, a: str, b: str, centre: str, reason: str) -> None:
        """a and b reflected about a centre that is a variable itself."""
        self.variables.update((a, b, centre))
        self.sums.append(Row(((a, 1), (b, 1), (centre, -2)), 0, 0, reason))

    def at_least_apart(self, gap: str, a: str, b: str, reason: str) -> None:
        """gap >= |a - b|, for an objective that draws a and b together."""
        self.variables.update((gap, a, b))
        self.sums.append(Row(((gap, 1), (a, -1), (b, 1)), 0, None, reason))
        self.sums.append(Row(((gap, 1), (a, 1), (b, -1)), 0, None, reason))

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
                )
                for e in self.edges
            ]
            rows.extend(self.sums)
            rows.append(Row((("$zero", 1),), 0, 0, "coordinate origin"))
            self.metric = IntegerMetric(sorted(self.variables), rows)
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
        """Reject contradictory orders before using paths as clearance proofs."""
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
            for _ in self.variables:
                last = parents[last].before
            reasons: list[str] = []
            start = last
            while True:
                e = parents[last]
                reasons.append(e.reason)
                last = e.before
                if last == start:
                    break
            raise ConstraintError(
                "contradictory geometry constraints:\n  "
                + "\n  ".join(dict.fromkeys(reversed(reasons)))
            )
        self._differences_checked = True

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
