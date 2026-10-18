"""Specifications: what a block must achieve, written like unit tests.

A spec is a class deriving from `Spec`. Its tests are methods decorated with
`@spec(conditions)`, which the framework runs once per condition. Tests follow
Arrange-Act-Assert: set up a bench, measure, and state expectations with
`expect`. An expectation records its value, limit and margin instead of
aborting, so every expectation is evaluated at every condition; a test fails
if any of its expectations fails.

    class InverterSpec(Spec):
        @spec(corners() * supplies(0.9, 1.1))
        def test_output_levels(self, condition: Condition) -> None:
            vtc = InverterBench(self.dut, condition).transfer_curve()
            expect(vtc.high, "vout_high", "V").at_least(0.95 * condition.vdd)

A spec also bounds what the block costs, which is all that keeps a search
from buying performance with it: its power, from a bench's measurement of
the supply current, and its layout's area (`Spec.layout_size`).
"""

from __future__ import annotations

import contextvars
import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Generic, TypeVar, get_args, get_origin

from google.protobuf.message import Message

from ic.ledare.parallel import map_conditions
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim.gradient import Gradient, Parameter, Polarity
from ic.ledare.spec import spec_report_pb2
from ic.ledare.spec._gradient_cases import GRADIENT_CASES as _GRADIENT_CASES
from ic.ledare.spec.conditions import Condition, Conditions, nominal

P = TypeVar("P", bound=Message)


@dataclass(frozen=True)
class LayoutSize:
    """The size of a block's layout: the bounding box of its cell, over
    every shape, pin and placed block, which is what a parent places. In
    meters, as every measurement is in SI units."""

    width: float
    height: float

    @property
    def area(self) -> float:
        """In square meters: 4.3e-10 is 430 um^2."""
        return self.width * self.height


class Spec(Generic[P]):
    """Base class of block specifications, generic in the type of the block's
    parameters:

        class InverterSpec(Spec[InverterParams]): ...

    `dut` is the block under test, built from `params` for `pdk`.
    `layout_size` measures the layout that the block's layout generator
    draws from `params`, if it has one; the framework passes it in, and
    tests call `self.layout_size()`.
    """

    def __init__(
        self,
        dut: Block,
        pdk: Pdk,
        params: P,
        layout_size: Callable[[], LayoutSize] | None = None,
    ) -> None:
        self.dut = dut
        self.pdk = pdk
        self.params = params
        self._layout_size = layout_size

    def layout_size(self) -> LayoutSize:
        """The size of the block's layout, which its layout generator draws
        from `params` for `pdk`; the same before and after layout:

            expect(self.layout_size().area, "area", "m^2").at_most(400e-12)

        Raises if the block has no layout generator, or its layout can't be
        drawn (a `LayoutError`)."""
        if self._layout_size is None:
            raise RuntimeError(
                f"{self.dut.name} has no layout generator, so its spec can't "
                "measure its layout"
            )
        return self._layout_size()

    def operating_point(self, condition: Condition) -> Block | None:
        """A testbench of the block at a typical DC operating point, which
        places `dut` once, as a bench of the spec's tests does at the
        inputs that they use; or None, if the block has none to name (a
        clocked comparator). The symmetry test simulates it at the nominal
        `condition`, with the block's schematic as `dut`, for each device's
        current, at which it compares the drops in the wiring of the
        block's matched groups (see ic/ledare/layout/mirror.py). A spec
        whose block has matched groups of MOSFETs at moderate or above
        names one, e.g. with a method of the bench that builds the
        testbench that one of its measurements simulates:

            def operating_point(self, condition: Condition) -> Block:
                # 10 uA in and the output at half the supply, as
                # test_mismatch simulates the mirror.
                bench = CurrentMirrorBench(self.dut, condition)
                return bench.testbench(10e-6, condition.vdd / 2)

        Without one, the symmetry test fails unless the block's
        `known_mismatches` lists the drops of each such group, with why.
        """
        return None


def params_type(spec_class: type) -> type[Message] | None:
    """The parameter type a Spec subclass declares, e.g. InverterParams for
    `class InverterSpec(Spec[InverterParams])`; None if it declares none."""
    for klass in spec_class.__mro__:
        for base in getattr(klass, "__orig_bases__", ()):
            if get_origin(base) is Spec:
                (argument,) = get_args(base)
                return argument if isinstance(argument, type) else None
    return None


MeasurementValue = float | dict[str, float]


def measurement_value(value: object) -> MeasurementValue:
    """The numeric values that a measurement can transfer between actions."""
    if isinstance(value, Mapping):
        if not all(isinstance(key, str) for key in value):
            raise TypeError("measurement keys must be strings")
        return {key: float(item) for key, item in value.items()}
    if not isinstance(value, (int, float)):
        raise TypeError("a measurement must return a number or a mapping of numbers")
    return float(value)


@dataclass(frozen=True)
class MeasuredValues:
    """All samples of one condition, in sample order, ready for its check."""

    values: tuple[MeasurementValue, ...]

    def scalars(self) -> list[float]:
        if not all(isinstance(value, float) for value in self.values):
            raise TypeError("expected scalar measurements")
        return [value for value in self.values if isinstance(value, float)]

    def mappings(self) -> list[dict[str, float]]:
        if not all(isinstance(value, dict) for value in self.values):
            raise TypeError("expected keyed measurements")
        return [value for value in self.values if isinstance(value, dict)]

    def gradient(self) -> GradientSensitivity:
        """Reduce the sixteen scalar gradient cases, including both signs."""
        return gradient_sensitivity(self.scalars())

    def gradients(self) -> dict[str, GradientSensitivity]:
        """Reduce several keyed measurements from the same sixteen cases."""
        return gradient_sensitivities(self.mappings())


@dataclass(frozen=True)
class MonteCarlo:
    """A named measurement, separated from the check that combines its samples.

    Use as ``@spec(measurements=MonteCarlo("measure_offset", 100))``. The
    measurement method takes a sampled Condition and returns a number or a
    string-keyed mapping of numbers. The test takes ``(condition, values)``,
    where values is MeasuredValues. BUILD's ``spec_test(batches=N)`` runs the
    measurements in N single-CPU actions; sweeps evaluate the same plan in
    their process, using their explicit worker budget.
    """

    measure: str
    samples: int
    mismatch: bool = True
    process: bool = False

    def __post_init__(self) -> None:
        if not self.measure or self.measure.startswith("test_"):
            raise ValueError("name a measurement method, separate from the test")
        if type(self.samples) is not int or self.samples < 1:
            raise ValueError("MonteCarlo.samples must be a positive integer")

    def conditions(self, condition: Condition) -> list[Condition]:
        return condition.monte_carlo(
            self.samples, mismatch=self.mismatch, process=self.process
        )

    def condition(self, condition: Condition, sample: int) -> Condition:
        """One sample without materializing the other actions' work."""
        return replace(
            condition, sample=sample, mismatch=self.mismatch, process=self.process
        )


@dataclass(frozen=True)
class Gradients:
    """A named measurement at each framework-defined signed gradient case.

    ``@spec(measurements=Gradients("measure_offset"))`` passes MeasuredValues
    to the test, which calls ``values.gradient()`` or ``values.gradients()``.
    The reference gradients, cases, units and reduction are the same as
    ``per_gradient`` and ``per_gradients``. BUILD uses ``gradient_test()`` to
    default to one case per action for a nominal-only method; an optional
    ``batches=`` override changes scheduling, never the required cases.
    """

    measure: str

    @property
    def samples(self) -> int:
        """Number of measurements; their IDs do not change Monte Carlo seeds."""
        return len(_GRADIENT_CASES)

    def __post_init__(self) -> None:
        if not self.measure or self.measure.startswith("test_"):
            raise ValueError("name a measurement method, separate from the test")

    def conditions(self, condition: Condition) -> list[Condition]:
        return gradient_conditions(condition)

    def condition(self, condition: Condition, sample: int) -> Condition:
        return _gradient_condition(condition, _GRADIENT_CASES[sample - 1])


F = TypeVar("F", bound=Callable[..., None])

_CONDITIONS_ATTRIBUTE = "_ledare_conditions"
_MEASUREMENTS_ATTRIBUTE = "_ledare_measurements"


def spec(
    conditions: Conditions = nominal,
    *,
    measurements: MonteCarlo | Gradients | None = None,
) -> Callable[[F], F]:
    """Marks a method of a Spec as a test, run at each of `conditions`."""

    def decorator(method: F) -> F:
        setattr(method, _CONDITIONS_ATTRIBUTE, conditions)
        setattr(method, _MEASUREMENTS_ATTRIBUTE, measurements)
        return method

    return decorator


def conditions_of(method: object) -> Conditions | None:
    """The conditions a test method was declared with, or None if it is not a
    test."""
    value = getattr(method, _CONDITIONS_ATTRIBUTE, None)
    return value if isinstance(value, Conditions) else None


def measurements_of(method: object) -> MonteCarlo | Gradients | None:
    """The test's explicit sampling plan, if it has one."""
    value = getattr(method, _MEASUREMENTS_ATTRIBUTE, None)
    return value if isinstance(value, (MonteCarlo, Gradients)) else None


@dataclass
class _Recording:
    test: str
    condition: Condition
    measurements: list[spec_report_pb2.Measurement]


_current: contextvars.ContextVar[_Recording] = contextvars.ContextVar("ledare_spec")


def record(test: str, condition: Condition) -> _Recording:
    """Starts recording the expectations of one test at one condition, in the
    current context. For the runner."""
    recording = _Recording(test, condition, [])
    _current.set(recording)
    return recording


def _margins(value: float, limit: spec_report_pb2.Limit) -> tuple[float, float]:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        margin = value - limit.at_least
        return margin, margin / (abs(limit.at_least) or 1.0)
    if kind == "at_most":
        margin = limit.at_most - value
        return margin, margin / (abs(limit.at_most) or 1.0)
    low, high = limit.between.low, limit.between.high
    margin = min(value - low, high - value)
    return margin, margin / ((high - low) / 2 or 1.0)


class Expectation:
    """A measured value, waiting for its limit."""

    def __init__(self, value: float, label: str, unit: str) -> None:
        self._value = float(value)
        self._label = label
        self._unit = unit

    def _record(self, limit: spec_report_pb2.Limit) -> bool:
        recording = _current.get(None)
        if recording is None:
            raise RuntimeError("expect() was called outside of a spec test")
        margin, relative = _margins(self._value, limit)
        passed = margin >= 0
        recording.measurements.append(
            spec_report_pb2.Measurement(
                test=recording.test,
                label=self._label,
                condition=recording.condition.proto(),
                value=self._value,
                unit=self._unit,
                limit=limit,
                passed=passed,
                margin=margin,
                relative_margin=relative,
            )
        )
        return passed

    def at_least(self, limit: float) -> bool:
        return self._record(spec_report_pb2.Limit(at_least=limit))

    def at_most(self, limit: float) -> bool:
        return self._record(spec_report_pb2.Limit(at_most=limit))

    def between(self, low: float, high: float) -> bool:
        if not low <= high:
            raise ValueError(f"empty range [{low}, {high}]")
        return self._record(
            spec_report_pb2.Limit(between=spec_report_pb2.Range(low=low, high=high))
        )

    def within(self, target: float, tolerance: float) -> bool:
        """Within `tolerance` of `target`, in absolute terms."""
        return self.between(target - tolerance, target + tolerance)

    def within_relative(self, target: float, fraction: float) -> bool:
        """Within `fraction` of `target`, e.g. 0.05 for ±5 %."""
        tolerance = abs(target) * fraction
        return self.between(target - tolerance, target + tolerance)


def expect(value: float, label: str, unit: str = "") -> Expectation:
    """Starts an expectation on a measured value. Complete it with a limit:

        expect(gain_db, "dc_gain", "dB").at_least(60)

    `label` identifies the expectation in reports; keep it stable over time.
    """
    return Expectation(value, label, unit)


T = TypeVar("T")


def evaluate(
    measure: Callable[[Condition], T], conditions: Sequence[Condition]
) -> list[T]:
    """Measures at each of `conditions`, e.g. Monte Carlo samples:

    offsets = evaluate(bench_offset, condition.monte_carlo(100))

    Uses the test's declared worker budget (one by default). For a spec
    method with expensive samples, set spec_test(workers=...) in the block's
    test_schedule; for other tests use parallel_py_test(workers=...). Nested
    evaluations share that budget rather than creating additional pools.
    """
    # Start one sample of each simulator session before the second of any, so
    # that workers simulate different sessions instead of waiting for the
    # same one (see Condition.monte_carlo_session).
    order = sorted(
        range(len(conditions)),
        key=lambda i: tuple(reversed(conditions[i].monte_carlo_session)),
    )
    results: dict[int, T] = {}
    for index, result in zip(
        order, map_conditions(measure, [conditions[i] for i in order])
    ):
        results[index] = result
    return [results[i] for i in range(len(conditions))]


# The gradients at which `per_gradient` measures: 10 uV/um (10 mV/mm) of
# threshold and 1 %/mm of current factor, per metre. Small enough that what
# they change is linear in them (a common centroid's third order along a
# 170 um row shows at 100 uV/um), and large enough that ngspice's
# convergence doesn't show (see ic/ledare/docs/gradient_proposal.md).
THRESHOLD_GRADIENT = 10.0
CURRENT_FACTOR_GRADIENT = 10.0
# A current factor's gradient of 1 %/mm, as a fraction per metre: the unit
# of `GradientSensitivity.current_factor`.
PERCENT_PER_MM = 10.0


@dataclass(frozen=True)
class Sensitivity:
    """How much a measurement changes per unit of a linear gradient of one
    parameter, for each polarity's fingers along x and along y, with the
    other polarity's as they are. It is linear in the direction: along a
    unit vector (ux, uy) it is x ux + y uy, so the worst direction gives
    the length of (x, y)."""

    nmos_x: float
    nmos_y: float
    pmos_x: float
    pmos_y: float

    @property
    def nmos(self) -> float:
        """The NMOS fingers' worst, over the direction."""
        return math.hypot(self.nmos_x, self.nmos_y)

    @property
    def pmos(self) -> float:
        """The PMOS fingers' worst, over the direction."""
        return math.hypot(self.pmos_x, self.pmos_y)

    @property
    def worst(self) -> float:
        """The most that a gradient of each polarity, each of size one in a
        direction of its own, changes the measurement by: the sum of the
        two polarities' worsts. The polarities' dopings, wells and
        responses to stress differ, so their gradients needn't be alike,
        and one gradient for both would let their parts cancel by the sign
        convention's accident."""
        return self.nmos + self.pmos


@dataclass(frozen=True)
class GradientSensitivity:
    """A measurement's change per unit of a linear gradient across the
    block (`per_gradient`): of threshold, per V/m (a measurement in volts
    gives a length, 1e-6 m being 1 uV of it per mV/mm), and of current
    factor, per %/mm."""

    threshold: Sensitivity
    current_factor: Sensitivity


def per_gradient(
    measure: Callable[[Condition], float], condition: Condition
) -> GradientSensitivity:
    """How much `measure` at `condition` changes per unit of a linear
    gradient across the block under test, of the threshold and of the
    current factor of its fingers, each polarity's on its own:

        def offset(c: Condition) -> float:
            return self._bench(c).follower().offset

        gradient = per_gradient(offset, condition)
        expect(gradient.threshold.worst, "offset_per_threshold_gradient",
               "m").at_most(32e-6)

    It measures at sixteen conditions, as `evaluate` does: each
    parameter and polarity along x and along y, at plus and minus
    THRESHOLD_GRADIENT or CURRENT_FACTOR_GRADIENT about the centre of the
    block's cell, and takes the part odd in the gradient, which leaves out
    what is second order in it. The block under test needs the places of
    its fingers, which a block with a layout generator has, before and
    after layout (see ic/ledare/sim/gradient.py). Neither PDK publishes a
    gradient, but a small one moves a measurement in proportion to it, so
    a spec can bound the change per unit of gradient whatever its real
    size, or the change at a size that it assumes.
    """
    return per_gradients(lambda c: {"": measure(c)}, condition)[""]


K = TypeVar("K")


def per_gradients(
    measure: Callable[[Condition], Mapping[K, float]], condition: Condition
) -> dict[K, GradientSensitivity]:
    """`per_gradient` of several measurements that one simulation gives,
    by key, from the same sixteen simulations: each output's ratio of a
    mirror bank, say.

        def ratios(c: Condition) -> dict[str, float]:
            currents = self._bench(c).operating_point(v).currents
            return {net: currents[net] / reference for net in outputs}

        for net, gradient in per_gradients(ratios, condition).items(): ...

    Every condition's measurement has the same keys.
    """
    return gradient_sensitivities(evaluate(measure, gradient_conditions(condition)))


_GradientCase = tuple[Parameter, Polarity, str, float]


def _gradient_condition(condition: Condition, case: _GradientCase) -> Condition:
    parameter, polarity, axis, sign = case
    size = THRESHOLD_GRADIENT if parameter == "threshold" else CURRENT_FACTOR_GRADIENT
    return replace(
        condition,
        gradient=Gradient(
            parameter,
            polarity,
            1.0 if axis == "x" else 0.0,
            1.0 if axis == "y" else 0.0,
            sign * size,
        ),
    )


def gradient_conditions(condition: Condition) -> list[Condition]:
    """The shared, stable case order of in-process and Bazel gradient runs."""
    return [_gradient_condition(condition, case) for case in _GRADIENT_CASES]


def gradient_sensitivity(values: Sequence[float]) -> GradientSensitivity:
    """Combine all sixteen scalar measurements into the original sensitivity."""
    return gradient_sensitivities([{"": value} for value in values])[""]


def gradient_sensitivities(
    measured_values: Sequence[Mapping[K, float]],
) -> dict[K, GradientSensitivity]:
    """Finite differences of complete, ordered keyed gradient measurements."""
    cases = _GRADIENT_CASES
    if len(measured_values) != len(cases):
        raise ValueError(
            f"a gradient needs {len(cases)} measurements, got {len(measured_values)}"
        )
    values = dict(zip(cases, measured_values))
    keys = list(values[cases[0]])
    for case, measured in values.items():
        if set(measured) != set(keys):
            raise ValueError(
                f"the measurement's keys under a gradient differ: {sorted(map(str, keys))} "
                f"and {sorted(map(str, measured))} ({case})"
            )
    # Per V/m for the threshold, per %/mm for the current factor.
    units = {
        "threshold": THRESHOLD_GRADIENT,
        "current_factor": CURRENT_FACTOR_GRADIENT / PERCENT_PER_MM,
    }

    def odd(key: K, parameter: Parameter, polarity: Polarity, axis: str) -> float:
        rise = values[(parameter, polarity, axis, 1.0)][key]
        fall = values[(parameter, polarity, axis, -1.0)][key]
        return (rise - fall) / (2 * units[parameter])

    def sensitivity(key: K, parameter: Parameter) -> Sensitivity:
        return Sensitivity(
            nmos_x=odd(key, parameter, "nmos", "x"),
            nmos_y=odd(key, parameter, "nmos", "y"),
            pmos_x=odd(key, parameter, "pmos", "x"),
            pmos_y=odd(key, parameter, "pmos", "y"),
        )

    return {
        key: GradientSensitivity(
            threshold=sensitivity(key, "threshold"),
            current_factor=sensitivity(key, "current_factor"),
        )
        for key in keys
    }


def expect_true(condition: bool, label: str) -> bool:
    """A functional check, recorded as 1 (true) or 0 (false), at least 1."""
    return Expectation(1.0 if condition else 0.0, label, "").at_least(1.0)
