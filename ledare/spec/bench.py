"""Typed declarations and readers for framework-prepared bench measurements.

A measurement declares the type of its result, `@measurement(prepare=...,
result=...)`: a message class of its block's proto, whose quantities state
their dimensions as every proto's do, or `dimension("V")`, a `Quantity` of
that dimension. Every reading of a result checks it against that
declaration (`MeasurementCall.read`), so that a figure of another dimension
fails as its result is read, naming the bench and the measurement, rather
than at `expect` (decisions/specs.md, "A measurement gives its figures
as quantities, ..."). A measurement whose result isn't yet a message or a
quantity, a dataclass, a list or a helper's waveforms, says so with
`result=UNDECLARED`, which step 2 of proposals/measurements.md removes."""

from __future__ import annotations

import enum
import inspect
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import (
    Any,
    Concatenate,
    Generic,
    Literal,
    ParamSpec,
    TypeAlias,
    TypeVar,
    cast,
    overload,
)

from google.protobuf.message import Message

from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block
from ledare.sim import session_pb2
from ledare.sim.simulator import Analysis, Lowered, Result
from ledare.spec.conditions import Condition

B = TypeVar("B", bound="Bench")
P = ParamSpec("P")
T = TypeVar("T")
M = TypeVar("M", bound=Message)


class ResultError(ValueError):
    """A measurement's result that isn't what the measurement declares."""


@dataclass(frozen=True)
class Dimension:
    """The declared result of a measurement that gives one figure: a
    `Quantity` whose unit is of the dimension of `unit`, as a proto's
    Quantity field states one, `[(ledare.dimension) = "V"]`. Made by
    `dimension`."""

    unit: str

    def __post_init__(self) -> None:
        # A level, "dB", is no dimension: a gain in dB is of "V/V"'s.
        quantity.check_dimension(self.unit)


def dimension(unit: str) -> Dimension:
    """A measurement's result that is a `Quantity` of `unit`'s dimension, in
    any unit of it: `dimension("V")` takes 1.2 V and 300 mV, and
    `dimension("V/V")` a gain in V/V or in dB. Raises QuantityError for a
    unit that a proto's field couldn't state as its dimension, as a level;
    "any" takes a quantity of any unit."""
    return Dimension(unit)


class Undeclared(enum.Enum):
    """`UNDECLARED`'s type."""

    UNDECLARED = "undeclared"


# The declared result of a measurement whose result is neither a message nor
# a quantity yet, a dataclass, a list or a dict of them, or a helper's
# waveforms, which nothing checks: step 2 of proposals/measurements.md makes
# each a message, or a helper a function, and then removes it.
UNDECLARED = Undeclared.UNDECLARED

# What a measurement declares its result to be: a message class, a quantity
# of a dimension, or nothing yet.
ResultType: TypeAlias = type[Message] | Dimension | Literal[Undeclared.UNDECLARED]


def _declared(result: object) -> ResultType:
    """`result`, which `measurement` was given, if it is a declaration of a
    result; raises TypeError otherwise."""
    if result is UNDECLARED or isinstance(result, Dimension):
        return result
    if isinstance(result, type) and issubclass(result, Message):
        if result is Quantity:
            raise TypeError(
                'a Quantity result declares its dimension: result=dimension("V")'
            )
        return result
    raise TypeError(
        "a measurement's result is a message class, "
        f'dimension("V") or UNDECLARED, not {result!r}'
    )


def _check(declared: ResultType, result: object, source: str) -> None:
    """Raises ResultError, naming `source`, unless `result` is what
    `declared` states: a message of its class, whose every quantity has
    its value and its unit, of its field's dimension (`quantity.check`), or
    a `Quantity` so of a declared dimension."""
    if declared is UNDECLARED:
        return
    try:
        if isinstance(declared, Dimension):
            if not isinstance(result, Quantity):
                raise ResultError(
                    f"{source} declares a Quantity of dimension "
                    f"{declared.unit!r}, but gave {_kind(result)}"
                )
            quantity.check_quantity(result, declared.unit, source)
            return
        if not isinstance(result, Message) or not isinstance(result, declared):
            descriptor = declared.DESCRIPTOR
            assert descriptor is not None
            raise ResultError(
                f"{source} declares a {descriptor.full_name}, but gave {_kind(result)}"
            )
        quantity.check(result, source)
    except quantity.QuantityError as error:
        raise ResultError(str(error)) from None


def _kind(result: object) -> str:
    """What `result` is, as an error names it: a message by its full name."""
    if isinstance(result, Message):
        descriptor = result.DESCRIPTOR
        assert descriptor is not None
        return f"a {descriptor.full_name}"
    return f"a {type(result).__name__}"


class Bench:
    """A configured bench; measurement calls require explicitly prepared data."""

    condition: Condition
    _prepared: dict[tuple[object, ...], MeasurementData]


@dataclass(frozen=True)
class Simulation:
    bench: Block
    condition: Condition
    analyses: Sequence[Analysis]
    probes: Sequence[str] = ()

    def shared_request(self) -> tuple[session_pb2.SessionRequest, int]:
        """The request, and the length of its deck's lines that it may
        share a solver session by (`_Simulator.shared_request`), 0 if
        none."""
        return self.condition._simulator.shared_request(
            self.bench, self.analyses, self.probes
        )

    def lowered(self) -> Lowered:
        """The request, as `shared_request` gives it, and the mismatches of
        Ledare's choosing that its netlist deals (`_Simulator.lowered`)."""
        return self.condition._simulator.lowered(self.bench, self.analyses, self.probes)

    @property
    def mismatch_models(self) -> bool:
        """Whether this simulation simulates its request with the copy of the
        PDK's models that deals mismatch by device
        (`_Simulator.mismatch_models`)."""
        return self.condition._simulator.mismatch_models


@dataclass(frozen=True)
class MeasurementData:
    sessions: tuple[tuple[Result, ...], ...] = ()
    state: Message | None = None

    def state_as(self, kind: type[M]) -> M:
        if not isinstance(self.state, kind):
            raise TypeError(f"expected workflow state {kind.__name__}")
        return self.state


@dataclass(frozen=True)
class Step:
    simulations: tuple[Simulation, ...]
    state: Message


@dataclass(frozen=True)
class Done:
    state: Message


Preparation = Simulation | tuple[Simulation, ...] | Step


def _freeze(value: object) -> object:
    """Exact argument identity; no approximation, pickling or object reprs."""
    if value is None:
        return ("none",)
    if isinstance(value, bool):
        return ("bool", value)
    if isinstance(value, int):
        return ("int", value)
    if isinstance(value, float):
        return ("float", value.hex())
    if isinstance(value, str):
        return ("str", value)
    if isinstance(value, Message):
        assert value.DESCRIPTOR is not None
        return (value.DESCRIPTOR.full_name, value.SerializeToString(deterministic=True))
    if isinstance(value, (tuple, list)):
        return (
            "tuple" if isinstance(value, tuple) else "list",
            tuple(_freeze(item) for item in value),
        )
    raise TypeError(f"measurement arguments must be values, got {type(value).__name__}")


@dataclass(frozen=True)
class MeasurementCall(Generic[B, T]):
    definition: object
    args: tuple[Any, ...]
    kwargs: dict[str, Any]

    def method(self) -> Measurement[B, ..., T]:
        return cast(Measurement[B, ..., T], self.definition)

    def key(self, bench: B) -> tuple[object, ...]:
        method = self.method()
        if method.owner is not None and not isinstance(bench, method.owner):
            raise TypeError(
                f"{method.__name__} belongs to {method.owner.__name__}, not {type(bench).__name__}"
            )
        bound = inspect.signature(method.prepare).bind(bench, *self.args, **self.kwargs)
        bound.apply_defaults()
        return (
            self.method(),
            *(
                (name, _freeze(value))
                for name, value in list(bound.arguments.items())[1:]
            ),
        )

    def data(self, bench: B) -> MeasurementData:
        """The data that this call's preparation left on `bench`, its
        simulations' results as the reader gets them, for a script or test
        that looks at the raw waveforms; raises if `bench` holds none for
        it."""
        data = getattr(bench, "_prepared", {}).get(self.key(bench))
        if data is None:
            raise RuntimeError(
                f"{type(bench).__name__}.{self.method().__name__} was not declared "
                "with these arguments; add its .call(...) to the bench's use(...)"
            )
        return data

    def read(self, bench: B) -> T:
        """This call's result on `bench`, from the data that its
        preparation left there, checked against the result that its
        measurement declares; raises if `bench` holds none for it, and
        ResultError if the result isn't what it declares."""
        return self.method().read(bench, self.data(bench), *self.args, **self.kwargs)


class Measurement(Generic[B, P, T]):
    def __init__(
        self,
        read: Callable[Concatenate[B, MeasurementData, P], T],
        prepare: Callable[Concatenate[B, P], Preparation],
        advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None,
        max_stages: int,
        result: ResultType,
    ) -> None:
        self._reader = read
        self.prepare = prepare
        self.advance = advance
        self.max_stages = max_stages
        self.result = result
        self.__name__ = getattr(read, "__name__", "measurement")
        self.__doc__ = read.__doc__
        self.owner: type[Bench] | None = None

    def __set_name__(self, owner: type[Bench], name: str) -> None:
        self.owner = owner
        self.__name__ = name

    def read(
        self, bench: B, data: MeasurementData, *args: P.args, **kwargs: P.kwargs
    ) -> T:
        """The reader's result on `bench` from `data`, checked against the
        result that this measurement declares: every reading, through a call
        or the reader called directly, as one measurement's reader calls
        another's, is checked once, here; raises ResultError if the result
        isn't what it declares."""
        result = self._reader(bench, data, *args, **kwargs)
        _check(self.result, result, f"{type(bench).__name__}.{self.__name__}")
        return result

    @overload
    def __get__(self, instance: None, owner: type[B]) -> Measurement[B, P, T]: ...

    @overload
    def __get__(self, instance: B, owner: type[B] | None = None) -> Callable[P, T]: ...

    def __get__(
        self, instance: B | None, owner: type[B] | None = None
    ) -> Measurement[B, P, T] | Callable[P, T]:
        if instance is None:
            return self

        def read(*args: P.args, **kwargs: P.kwargs) -> T:
            return self.call(*args, **kwargs).read(instance)

        return read

    def call(self, *args: P.args, **kwargs: P.kwargs) -> MeasurementCall[B, T]:
        return MeasurementCall[B, T](self, args, kwargs)


@overload
def measurement(
    *,
    prepare: Callable[Concatenate[B, P], Preparation],
    result: type[M],
    advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None = None,
    max_stages: int = 1,
) -> Callable[
    [Callable[Concatenate[B, MeasurementData, P], M]], Measurement[B, P, M]
]: ...


@overload
def measurement(
    *,
    prepare: Callable[Concatenate[B, P], Preparation],
    result: Dimension,
    advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None = None,
    max_stages: int = 1,
) -> Callable[
    [Callable[Concatenate[B, MeasurementData, P], Quantity]],
    Measurement[B, P, Quantity],
]: ...


@overload
def measurement(
    *,
    prepare: Callable[Concatenate[B, P], Preparation],
    result: Literal[Undeclared.UNDECLARED],
    advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None = None,
    max_stages: int = 1,
) -> Callable[
    [Callable[Concatenate[B, MeasurementData, P], T]], Measurement[B, P, T]
]: ...


def measurement(
    *,
    prepare: Callable[Concatenate[B, P], Preparation],
    result: ResultType,
    advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None = None,
    max_stages: int = 1,
) -> Callable[
    [Callable[Concatenate[B, MeasurementData, P], Any]], Measurement[B, P, Any]
]:
    """A bench's method `read(self, data, *args)` as a measurement: `prepare`
    gives its simulations, or with `advance` the first `Step` of a search
    of at most `max_stages` stages, and `result` declares what `read`
    returns, a message class or `dimension(...)`, which every reading
    checks, or `UNDECLARED`."""
    declared = _declared(result)
    if type(max_stages) is not int or max_stages < 1:
        raise ValueError("max_stages must be a positive integer")
    if advance is None and max_stages != 1:
        raise ValueError("multiple stages require an advance function")

    def decorate(
        read: Callable[Concatenate[B, MeasurementData, P], Any],
    ) -> Measurement[B, P, Any]:
        return Measurement(read, prepare, advance, max_stages, declared)

    return decorate


@dataclass(frozen=True)
class BenchUse(Generic[B]):
    bench: B
    calls: tuple[MeasurementCall[B, Any], ...]


def use(bench: B, *calls: MeasurementCall[B, Any]) -> BenchUse[B]:
    if not isinstance(bench, Bench):
        raise TypeError("a configured bench must inherit Bench")
    if not calls:
        raise ValueError("a bench declaration must name at least one measurement")
    for call in calls:
        if not isinstance(call, MeasurementCall):
            raise TypeError("declare measurements with Bench.method.call(...)")
        call.key(bench)
    return BenchUse(bench, calls)
