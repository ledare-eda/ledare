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
import os
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from typing import Generic, TypeVar, get_args, get_origin

from google.protobuf.message import Message

from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec import spec_report_pb2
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


F = TypeVar("F", bound=Callable[..., None])

_CONDITIONS_ATTRIBUTE = "_ledare_conditions"


def spec(conditions: Conditions = nominal) -> Callable[[F], F]:
    """Marks a method of a Spec as a test, run at each of `conditions`."""

    def decorator(method: F) -> F:
        setattr(method, _CONDITIONS_ATTRIBUTE, conditions)
        return method

    return decorator


def conditions_of(method: object) -> Conditions | None:
    """The conditions a test method was declared with, or None if it is not a
    test."""
    value = getattr(method, _CONDITIONS_ATTRIBUTE, None)
    return value if isinstance(value, Conditions) else None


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
    """Measures at each of `conditions` in parallel, e.g. Monte Carlo samples:

    offsets = evaluate(bench_offset, condition.monte_carlo(100))
    """
    workers = int(os.environ.get("LEDARE_WORKERS", "0")) or min(8, os.cpu_count() or 1)
    # Start one sample of each simulator session before the second of any, so
    # that workers simulate different sessions instead of waiting for the
    # same one (see Condition.monte_carlo_session).
    order = sorted(
        range(len(conditions)),
        key=lambda i: tuple(reversed(conditions[i].monte_carlo_session)),
    )
    results: dict[int, T] = {}
    with ThreadPoolExecutor(max_workers=workers) as pool:
        for index, result in zip(
            order, pool.map(measure, [conditions[i] for i in order])
        ):
            results[index] = result
    return [results[i] for i in range(len(conditions))]


def expect_true(condition: bool, label: str) -> bool:
    """A functional check, recorded as 1 (true) or 0 (false), at least 1."""
    return Expectation(1.0 if condition else 0.0, label, "").at_least(1.0)
