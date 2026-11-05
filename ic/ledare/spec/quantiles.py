"""The quantiles of the chi-square and Student's t distributions that bound
a Monte Carlo statistic (spec.py's `sigma` and `mean`): scipy's, in a
library of its own, which the programs that run a spec's tests carry and
its planner doesn't, as planning runs a spec's code but none of its tests,
so that no planning action loads scipy or holds it in its sandbox
(decisions/netlists_and_simulation.md, "A spec check's simulations and
reports are rules ...")."""

from __future__ import annotations

from scipy import special


def chi_square_exceeded(degrees: int, probability: float) -> float:
    """The chi-square value that `degrees` degrees of freedom exceed with
    `probability` (scipy's `chdtri`)."""
    return float(special.chdtri(degrees, probability))


def student_t(degrees: int, probability: float) -> float:
    """The value of Student's t distribution of `degrees` degrees of
    freedom below which `probability` of it lies (scipy's `stdtrit`)."""
    return float(special.stdtrit(degrees, probability))
