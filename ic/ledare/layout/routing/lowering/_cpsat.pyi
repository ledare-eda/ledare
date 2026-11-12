"""The metric solve's solver, CP-SAT behind a native boundary (cpsat.h).

Each function takes rows in compressed sparse rows, their bounds and the
columns' bounds (NO_LOWER and NO_UPPER where there is none), and returns a
message, empty unless the solver failed, with its result.
"""

import enum

import numpy as np
from numpy.typing import NDArray

BOX: int
NO_LOWER: int
NO_UPPER: int
WORK_LIMIT: float

class Outcome(enum.Enum):
    OPTIMAL = ...
    INFEASIBLE = ...
    UNANCHORED = ...
    WORK_LIMIT = ...
    BUDGET = ...

class Solution:
    @property
    def outcome(self) -> Outcome: ...
    @property
    def objective(self) -> int: ...
    @property
    def point(self) -> NDArray[np.int64]: ...
    @property
    def work(self) -> float: ...
    @property
    def conflicts(self) -> int: ...

class Solved:
    @property
    def outcome(self) -> Outcome: ...
    @property
    def level(self) -> int: ...
    @property
    def optima(self) -> NDArray[np.int64]: ...
    @property
    def point(self) -> NDArray[np.int64]: ...
    @property
    def work(self) -> float: ...
    @property
    def conflicts(self) -> int: ...
    @property
    def solves(self) -> int: ...

class Conflict:
    @property
    def outcome(self) -> Outcome: ...
    @property
    def rows(self) -> NDArray[np.int32]: ...
    @property
    def work(self) -> float: ...
    @property
    def conflicts(self) -> int: ...
    @property
    def solves(self) -> int: ...

def minimize(
    starts: NDArray[np.int64],
    columns: NDArray[np.int32],
    coefficients: NDArray[np.int64],
    lower: NDArray[np.int64],
    upper: NDArray[np.int64],
    column_lower: NDArray[np.int64],
    column_upper: NDArray[np.int64],
    objective: NDArray[np.int32],
    costs: NDArray[np.int64],
    hint: NDArray[np.int64],
    budget: float,
) -> tuple[str, Solution]: ...
def solve(
    starts: NDArray[np.int64],
    columns: NDArray[np.int32],
    coefficients: NDArray[np.int64],
    lower: NDArray[np.int64],
    upper: NDArray[np.int64],
    column_lower: NDArray[np.int64],
    column_upper: NDArray[np.int64],
    lead_starts: NDArray[np.int64],
    lead_columns: NDArray[np.int32],
    lead_costs: NDArray[np.int64],
    ties: NDArray[np.int32],
    before_starts: NDArray[np.int64],
    before: NDArray[np.int32],
    after_starts: NDArray[np.int64],
    after: NDArray[np.int32],
    budget: float,
) -> tuple[str, Solved]: ...
def narrow(
    starts: NDArray[np.int64],
    columns: NDArray[np.int32],
    coefficients: NDArray[np.int64],
    lower: NDArray[np.int64],
    upper: NDArray[np.int64],
    column_lower: NDArray[np.int64],
    column_upper: NDArray[np.int64],
    budget: float,
) -> tuple[str, Conflict]: ...
