"""Small integer metric solve after topology and obstacle sides are selected.

All coordinates are integer grid units. Optimization fixes dimensions only;
separation proofs query the original constraints, never the chosen optimum.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from time import monotonic, process_time

import numpy as np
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
        index = {n: i for i, n in enumerate(self.names)}
        rows = (*self.rows, *fixed)
        matrix = np.zeros((len(rows), len(index)))
        for i, row in enumerate(rows):
            for n, c in row.terms:
                matrix[i, index[n]] += c
        result = milp(
            np.array([objective.get(n, 0) for n in self.names], dtype=float),
            integrality=np.ones(len(index)),
            bounds=Bounds(-np.inf, np.inf),
            constraints=LinearConstraint(
                matrix,
                np.array([r.lower for r in rows]),
                np.array([np.inf if r.upper is None else r.upper for r in rows]),
            ),
            options={"time_limit": remaining, "mip_rel_gap": 0.0},
        )
        if result.status == 4 and "unbounded or infeasible" in result.message:
            # Presolve can conflate these cases. A clearance query over the
            # original feasible set may legitimately be unbounded; distinguish
            # it without adding artificial bounds or accepting a chosen optimum.
            remaining = self._remaining()
            result = milp(
                np.array([objective.get(n, 0) for n in self.names], dtype=float),
                integrality=np.ones(len(index)),
                bounds=Bounds(-np.inf, np.inf),
                constraints=LinearConstraint(
                    matrix,
                    np.array([r.lower for r in rows]),
                    np.array([np.inf if r.upper is None else r.upper for r in rows]),
                ),
                options={
                    "time_limit": remaining,
                    "mip_rel_gap": 0.0,
                    "presolve": False,
                },
            )
        if result.status == 2:
            raise ConstraintError(
                "contradictory geometry constraints (including correspondence):\n  "
                + "\n  ".join(sorted({r.reason for r in self.rows}))
            )
        if result.status == 3:
            return None
        if result.status != 0 or result.x is None:
            raise LayoutError(f"metric solve did not finish: {result.message}")
        values = {n: int(round(v)) for n, v in zip(self.names, result.x, strict=True)}
        # Floating solver output is only accepted after exact integer checking.
        for r in rows:
            value = r.value(values)
            if value < r.lower or (r.upper is not None and value > r.upper):
                raise LayoutError(
                    f"metric solver returned invalid geometry: {r.reason}"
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

    def solve(self, objective: Mapping[str, int]) -> dict[str, int]:
        values = self._optimize(objective)
        if values is None:
            raise UnspecifiedGeometry("metric compaction objective is unbounded")
        optimum = sum(c * values[n] for n, c in objective.items())
        fixed = [Row(tuple(sorted(objective.items())), optimum, optimum, "wire length")]
        # A mathematical tie-break, independent of solver enumeration order.
        for name in self.names:
            if name == "$zero":
                continue
            selected = self._optimize({name: 1}, fixed)
            if selected is None:
                raise UnspecifiedGeometry(f"no lower anchor for {name}")
            values = selected
            fixed.append(Row(((name, 1),), values[name], values[name], "tie-break"))
        return values
