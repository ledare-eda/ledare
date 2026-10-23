"""Small integer metric solve after topology and obstacle sides are selected.

All coordinates are integer grid units. Optimization fixes dimensions only;
separation proofs query the original constraints, never the chosen optimum.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from time import monotonic, process_time

import numpy as np
from scipy import sparse
from scipy.optimize import Bounds, LinearConstraint, milp

from ic.ledare.layout.layout import LayoutError


class ConstraintError(LayoutError):
    """Selected metric constraints contradict each other."""


class UnspecifiedGeometry(LayoutError):
    """A coordinate or separation choice is not determined structurally."""


@dataclass(frozen=True)
class Row:
    terms: tuple[tuple[str, int], ...]
    lower: int
    upper: int | None
    reason: str

    def value(self, values: Mapping[str, int]) -> int:
        return sum(values[n] * c for n, c in self.terms)


class IntegerMetric:
    def __init__(self, names: Sequence[str], rows: Sequence[Row]) -> None:
        self.names = tuple(sorted(names))
        self.rows = tuple(rows)
        # Large block checks share CPUs with Bazel simulations. Bound actual
        # solver work separately so descheduling does not exhaust that budget.
        self.cpu_deadline = process_time() + 60
        self.deadline = monotonic() + 300
        self._bounds: dict[tuple[tuple[str, int], ...], int | None] = {}
        # The rows as a sparse integer matrix, built once: every solve shares
        # them, and the solver's result is checked against them exactly.
        self._index = {n: i for i, n in enumerate(self.names)}
        self._matrix, self._lower, self._upper, self._bounded = self._arrays(self.rows)

    def _arrays(
        self, rows: Sequence[Row]
    ) -> tuple[sparse.csr_array, np.ndarray, np.ndarray, np.ndarray]:
        entries = [
            (i, self._index[n], c) for i, row in enumerate(rows) for n, c in row.terms
        ]
        r = np.array([e[0] for e in entries], dtype=np.int64)
        c = np.array([e[1] for e in entries], dtype=np.int64)
        v = np.array([e[2] for e in entries], dtype=np.int64)
        matrix = sparse.csr_array((v, (r, c)), shape=(len(rows), len(self._index)))
        lower = np.array([row.lower for row in rows], dtype=np.int64)
        upper = np.array([row.upper or 0 for row in rows], dtype=np.int64)
        bounded = np.array([row.upper is not None for row in rows], dtype=bool)
        return matrix, lower, upper, bounded

    def _remaining(self) -> float:
        cpu = self.cpu_deadline - process_time()
        wall = self.deadline - monotonic()
        if cpu <= 0:
            raise LayoutError("metric solve exceeded its 60 CPU-second budget")
        if wall <= 0:
            raise LayoutError("metric solve exceeded its 300 wall-second budget")
        return min(cpu, wall)

    def _optimize(
        self, objective: Mapping[str, int], fixed: Sequence[Row] = ()
    ) -> dict[str, int] | None:
        remaining = self._remaining()
        rows = (*self.rows, *fixed)
        matrix, lower, upper, bounded = (
            self._matrix,
            self._lower,
            self._upper,
            self._bounded,
        )
        if fixed:
            extra = self._arrays(fixed)
            matrix = sparse.vstack([matrix, extra[0]], format="csr")
            lower = np.concatenate([lower, extra[1]])
            upper = np.concatenate([upper, extra[2]])
            bounded = np.concatenate([bounded, extra[3]])
        constraints = LinearConstraint(
            matrix.astype(float),
            lower.astype(float),
            np.where(bounded, upper.astype(float), np.inf),
        )
        result = milp(
            np.array([objective.get(n, 0) for n in self.names], dtype=float),
            integrality=np.ones(len(self._index)),
            bounds=Bounds(-np.inf, np.inf),
            constraints=constraints,
            options={"time_limit": remaining, "mip_rel_gap": 0.0},
        )
        if result.status in (2, 3) or (
            result.status == 4 and "unbounded or infeasible" in result.message
        ):
            # Presolve can conflate these cases. A clearance query over the
            # original feasible set may legitimately be unbounded; distinguish
            # it without adding artificial bounds or accepting a chosen optimum.
            # Presolve can also call feasible rows infeasible, depending on
            # the objective: one of the SKY130 bank's tie-breaks with layered
            # orders, though the tie-break before it had found a point that
            # met every row. So only the solver without presolve may call the
            # constraints contradictory, or a query unbounded, which would
            # leave a clearance unproven and have draw() add an order.
            remaining = self._remaining()
            result = milp(
                np.array([objective.get(n, 0) for n in self.names], dtype=float),
                integrality=np.ones(len(self._index)),
                bounds=Bounds(-np.inf, np.inf),
                constraints=constraints,
                options={
                    "time_limit": remaining,
                    "mip_rel_gap": 0.0,
                    "presolve": False,
                },
            )
            if result.status == 4 and "unbounded or infeasible" in result.message:
                # Still ambiguous: a feasible set means the query is unbounded.
                remaining = self._remaining()
                feasible = milp(
                    np.zeros(len(self._index)),
                    integrality=np.ones(len(self._index)),
                    bounds=Bounds(-np.inf, np.inf),
                    constraints=constraints,
                    options={"time_limit": remaining, "presolve": False},
                )
                if feasible.status == 0:
                    return None
                result = feasible
        if result.status == 2:
            raise ConstraintError(
                "contradictory geometry constraints (including correspondence):\n  "
                + "\n  ".join(sorted({r.reason for r in self.rows}))
            )
        if result.status == 3:
            return None
        if result.status != 0 or result.x is None:
            raise LayoutError(f"metric solve did not finish: {result.message}")
        x = np.rint(result.x).astype(np.int64)
        values = {n: int(v) for n, v in zip(self.names, x, strict=True)}
        # Floating solver output is only accepted after exact integer checking.
        got = matrix @ x
        invalid = np.flatnonzero((got < lower) | (bounded & (got > upper)))
        if invalid.size:
            raise LayoutError(
                f"metric solver returned invalid geometry: {rows[invalid[0]].reason}"
            )
        optimum = sum(c * values[n] for n, c in objective.items())
        if abs(float(result.fun) - optimum) > 1e-6:
            raise LayoutError("metric solver returned a nonintegral objective")
        return values

    def minimum(self, terms: Mapping[str, int]) -> int | None:
        key = tuple(sorted((n, c) for n, c in terms.items() if c))
        if key not in self._bounds:
            values = self._optimize(dict(key))
            self._bounds[key] = (
                None if values is None else sum(c * values[n] for n, c in key)
            )
        return self._bounds[key]

    def _again(
        self, what: str, objective: Mapping[str, int], fixed: Sequence[Row]
    ) -> dict[str, int] | None:
        """A solve after the first, whose rows, the fixed ones included, the
        point before it met: the solver can't rightly call them infeasible."""
        try:
            return self._optimize(objective, fixed)
        except ConstraintError as error:
            raise LayoutError(
                f"the metric solver called {what} infeasible, though the point "
                "before it met every row: a fault of the solver, not "
                "contradictory geometry"
            ) from error

    def solve(
        self,
        objective: Mapping[str, int],
        extent: Mapping[str, int] | None = None,
        ties: Sequence[str] = (),
    ) -> dict[str, int]:
        """The values that minimize ``objective``; among those, ``extent``
        (the cell's, by its edges' variables); then each variable in turn at
        its least, those in ``ties`` first, in their order, and then the rest
        by name."""
        values = self._optimize(objective)
        if values is None:
            raise UnspecifiedGeometry("metric compaction objective is unbounded")
        optimum = sum(c * values[n] for n, c in objective.items())
        fixed = [Row(tuple(sorted(objective.items())), optimum, optimum, "wire length")]
        if extent:
            # A tie in the objective, such as a via's escape against the pin
            # below it while the pin's minimum area sets the cell's edge, goes
            # to the smaller cell, on every side alike.
            values = self._again("the cell's extent", extent, fixed)
            if values is None:
                raise UnspecifiedGeometry("the cell's extent is unbounded")
            least = sum(c * values[n] for n, c in extent.items())
            fixed.append(Row(tuple(sorted(extent.items())), least, least, "extent"))
        # A mathematical tie-break, independent of solver enumeration order:
        # in the order given, which the lowering takes from its graph, so
        # that renaming an object moves nothing. The rest follow by name:
        # the free centres of reflections ($centre.*), which the coordinates
        # of their pairs, broken before them, already fix.
        known = set(self.names)
        given = [n for n in dict.fromkeys(ties) if n in known]
        rest = sorted(known - set(given))
        for name in (*given, *rest):
            if name == "$zero":
                continue
            selected = self._again(f"the tie-break for {name}", {name: 1}, fixed)
            if selected is None:
                raise UnspecifiedGeometry(f"no lower anchor for {name}")
            values = selected
            fixed.append(Row(((name, 1),), values[name], values[name], "tie-break"))
        return values
