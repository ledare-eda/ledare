"""How a check holds a simulated value to a figure, within the tolerance of
the analysis that gave it (`tolerance`), in the unit of the check's figures
(`Unit`), at the analysis's reltol, and what it finds (`held`): the rule of
every check that reads the electromigration check's pool and holds a value
to a figure, the voltage check's, the resistor currents', the high-voltage
wells' and the poly current check's. A library of its own, which judges
nothing and depends on the simulator's tolerances alone
(ledare/sim/tolerances.py), so that the tests' verdicts that hold a
value within its tolerance, as the voltage test's, read the same rule
without the checks' measuring
(decisions/verification.md, "No action's program contains a test's judging
code")."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Protocol, Self, TypeVar, overload

from ledare.signoff import _holding
from ledare.sim.tolerances import VNTOL


class _Quantity(Protocol):
    """What this module asks of a quantity at each time of a period, or of
    a DC state's one, as the checks' measuring holds it, a numpy array, so
    that it needn't import numpy, nor the tests' verdicts that load it and
    hold single values."""

    def __abs__(self) -> Self: ...


_Series = TypeVar("_Series", bound=_Quantity)


@dataclass(frozen=True)
class Unit:
    """A unit that a check holds values in, by the tolerance to which the
    simulator converges a value in it beside the analysis's reltol of
    itself (`absolute`)."""

    absolute: float


# A node's voltage, which ngspice converges to its vntol (tolerances.py's
# `VNTOL`).
VOLTS = Unit(VNTOL)

# A resistor's current per um of its width, held within the operating
# point's reltol of itself alone.
MA_PER_UM = Unit(0.0)


@overload
def tolerance(reltol: float, unit: Unit, *values: float) -> float: ...


@overload
def tolerance(reltol: float, unit: Unit, *values: _Series) -> _Series: ...


def tolerance(reltol: float, unit: Unit, *values: Any) -> Any:
    """How far beyond its figure a quantity of `values` may be and still
    meet it, in `unit`, at a time or at each: each value's tolerance in the
    analysis that gave it, which converges a value to its `reltol` of itself
    and the unit's absolute tolerance, added. A node's voltage is one value;
    a difference of two nodes' voltages two, each with its own tolerance;
    a resistor's current per um one. At a DC state the reltol is the held
    devices' `Op`'s (tolerances.py's `STATIC_RELTOL`), at a time of an
    activity's period the transient's (`TRANSIENT_RELTOL`), each read from
    the option that its command says, so that a change of the analysis's
    tolerance moves it. Computed as `reltol * total + len(values) *
    unit.absolute`, where `total` is 0.0 plus each value's `abs` in turn,
    with the values' own operators, in that order."""
    return _holding.tolerance(reltol, unit, values)


@dataclass(frozen=True)
class Held:
    """A value held to a figure: its limit, their ratio, and whether the
    value is over the limit beyond its tolerance."""

    limit: float
    ratio: float
    over: bool


def held(value: float, limit: float, beyond: float) -> Held:
    """`value` held to `limit`: over it where `beyond`, the most that the
    value is beyond its tolerance (`tolerance`) at any time, is beyond the
    limit, and their ratio. A limit of 0 (sky130A's 5 V devices' forward
    bias) gives a value over it an infinite ratio, which no entry's
    `at_most` accepts."""
    limit, ratio, over = _holding.held(value, limit, beyond)
    return Held(limit, ratio, over)
