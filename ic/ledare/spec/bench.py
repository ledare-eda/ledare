"""Typed declarations and readers for framework-prepared bench measurements."""

from __future__ import annotations

import inspect
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import Any, Concatenate, Generic, ParamSpec, TypeVar, cast, overload

from google.protobuf.message import Message

from ic.ledare.schematic.schematic import Block
from ic.ledare.sim import session_pb2
from ic.ledare.sim.simulator import Analysis, Lowered, Result
from ic.ledare.spec.conditions import Condition

B = TypeVar("B", bound="Bench")
P = ParamSpec("P")
T = TypeVar("T")
M = TypeVar("M", bound=Message)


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

    def read(self, bench: B) -> T:
        """This call's result on `bench`, from the data that its
        preparation left there; raises if `bench` holds none for it."""
        data = getattr(bench, "_prepared", {}).get(self.key(bench))
        if data is None:
            raise RuntimeError(
                f"{type(bench).__name__}.{self.method().__name__} was not declared "
                "with these arguments; add its .call(...) to the bench's use(...)"
            )
        return self.method().read(bench, data, *self.args, **self.kwargs)


class Measurement(Generic[B, P, T]):
    def __init__(
        self,
        read: Callable[Concatenate[B, MeasurementData, P], T],
        prepare: Callable[Concatenate[B, P], Preparation],
        advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None,
        max_stages: int,
    ) -> None:
        self.read = read
        self.prepare = prepare
        self.advance = advance
        self.max_stages = max_stages
        self.__name__ = getattr(read, "__name__", "measurement")
        self.__doc__ = read.__doc__
        self.owner: type[Bench] | None = None

    def __set_name__(self, owner: type[Bench], name: str) -> None:
        self.owner = owner
        self.__name__ = name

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


def measurement(
    *,
    prepare: Callable[Concatenate[B, P], Preparation],
    advance: Callable[Concatenate[B, MeasurementData, P], Step | Done] | None = None,
    max_stages: int = 1,
) -> Callable[[Callable[Concatenate[B, MeasurementData, P], T]], Measurement[B, P, T]]:
    if type(max_stages) is not int or max_stages < 1:
        raise ValueError("max_stages must be a positive integer")
    if advance is None and max_stages != 1:
        raise ValueError("multiple stages require an advance function")

    def decorate(
        read: Callable[Concatenate[B, MeasurementData, P], T],
    ) -> Measurement[B, P, T]:
        return Measurement(read, prepare, advance, max_stages)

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
