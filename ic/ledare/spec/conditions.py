"""Conditions: the corners, temperatures, supplies and other dimensions that a
spec's tests are evaluated at.

Condition sets are built from simple sets and combined with `*`, which takes
every combination:

    corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)

`nominal` is the single nominal condition. Dimensions that are not given take
their nominal values: the "tt" corner, 27 °C and the nominal supply.
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass, field, replace

from ic.ledare.pdk.pdk import Pdk
from ic.ledare.sim.gradient import Gradient
from ic.ledare.sim.simulator import _Simulator
from ic.ledare.spec import spec_report_pb2

ALL_CORNERS = ("tt", "ff", "ss", "fs", "sf")


NOMINAL_TEMPERATURE_C = 27.0

# A partial assignment of dimensions. Keys are "corner", "temperature_c",
# "supply_scale", "sample" or block-specific names.
Assignment = tuple[tuple[str, float | str], ...]


@dataclass(frozen=True)
class Condition:
    """One point in the space of conditions, as seen by a test."""

    pdk: Pdk
    corner: str = "tt"
    temperature_c: float = NOMINAL_TEMPERATURE_C
    # The supply voltage as a fraction of the nominal supply.
    supply_scale: float = 1.0
    # The device class whose nominal supply `vdd` is relative to.
    supply_class: str = "core"
    # For Monte Carlo conditions, the sample number (from 1); otherwise 0.
    sample: int = 0
    # What varies randomly between Monte Carlo samples.
    mismatch: bool = False
    process: bool = False
    values: tuple[tuple[str, float], ...] = field(default=())
    # A gradient across the block under test, which shifts its fingers in
    # proportion to where they are (see `spec.Gradients`).
    gradient: Gradient | None = None

    @property
    def vdd(self) -> float:
        """The supply voltage, in volts."""
        return (
            self.pdk.device_class(self.supply_class).nominal_supply * self.supply_scale
        )

    @property
    def _simulator(self) -> _Simulator:
        """A simulator at this condition's corner and temperature, and for
        Monte Carlo samples, with the sample's random variation."""
        simulation = self.pdk.descriptor.simulation
        params: list[tuple[str, str]] = []
        if self.mismatch:
            params += [(p.name, p.value) for p in simulation.mismatch_params]
        if self.process:
            params += [(p.name, p.value) for p in simulation.process_params]
        if not self.sample:
            return _Simulator(
                self.pdk,
                self.corner,
                self.temperature_c,
                tuple(params),
                gradient=self.gradient,
            )
        session, _ = self.monte_carlo_session
        size = self._session_size
        return _Simulator(
            self.pdk,
            self.corner,
            self.temperature_c,
            tuple(params),
            seed=self.sample,
            session_seeds=tuple(range(session * size + 1, (session + 1) * size + 1)),
            gradient=self.gradient,
            mismatch=self.mismatch,
        )

    @property
    def _session_size(self) -> int:
        return self.pdk.descriptor.simulation.monte_carlo_session or 1

    @property
    def monte_carlo_session(self) -> tuple[int, int]:
        """For a Monte Carlo sample: the simulator session it is simulated in,
        and its position in that session. Sample k always has seed k, so its
        random values do not depend on the session."""
        if not self.sample:
            return (0, 0)
        return divmod(self.sample - 1, self._session_size)

    def __getitem__(self, name: str) -> float:
        """The value of a block-specific dimension."""
        for key, value in self.values:
            if key == name:
                return value
        raise KeyError(f"condition has no dimension {name!r}")

    def describe(self) -> str:
        parts = [
            self.corner,
            f"{self.temperature_c:g} °C",
            f"vdd {self.vdd:.4g} V",
        ]
        parts += [f"{name}={value:g}" for name, value in self.values]
        if self.sample:
            kinds = [
                k
                for k, on in (("mismatch", self.mismatch), ("process", self.process))
                if on
            ]
            parts.append(f"{' and '.join(kinds)} sample {self.sample}")
        if self.gradient is not None:
            parts.append(self.gradient.describe())
        return ", ".join(parts)

    def proto(self) -> spec_report_pb2.Condition:
        return spec_report_pb2.Condition(
            corner=self.corner,
            temperature_c=self.temperature_c,
            supply=self.vdd,
            values=[
                spec_report_pb2.NamedValue(name=name, value=value)
                for name, value in self.values
            ],
            sample=self.sample,
        )


def _monte_carlo_conditions(
    condition: Condition, samples: int, *, mismatch: bool = True, process: bool = False
) -> list[Condition]:
    """Framework-owned population expansion; block code declares MonteCarlo."""
    if type(samples) is not int or samples < 1:
        raise ValueError("samples must be a positive integer")
    return [
        replace(condition, sample=k, mismatch=mismatch, process=process)
        for k in range(1, samples + 1)
    ]


@dataclass(frozen=True)
class Conditions:
    """A set of conditions, as partial assignments of dimensions."""

    assignments: tuple[Assignment, ...]

    def __mul__(self, other: Conditions) -> Conditions:
        return Conditions(
            tuple(a + b for a in self.assignments for b in other.assignments)
        )

    def __add__(self, other: Conditions) -> Conditions:
        """The union of two sets."""
        return Conditions(self.assignments + other.assignments)

    def __len__(self) -> int:
        return len(self.assignments)

    def resolve(self, pdk: Pdk) -> Iterator[Condition]:
        """The conditions of this set for `pdk`."""
        for assignment in self.assignments:
            corner = "tt"
            temperature_c = NOMINAL_TEMPERATURE_C
            supply_scale = 1.0
            sample = 0
            mismatch = process = False
            values: dict[str, float] = {}
            for key, value in assignment:
                if key == "corner":
                    corner = str(value)
                elif key == "temperature_c":
                    temperature_c = float(value)
                elif key == "supply_scale":
                    supply_scale = float(value)
                elif key == "sample":
                    sample = int(value)
                elif key == "mismatch":
                    mismatch = bool(value)
                elif key == "process":
                    process = bool(value)
                else:
                    values[key] = float(value)
            yield Condition(
                pdk=pdk,
                corner=corner,
                temperature_c=temperature_c,
                supply_scale=supply_scale,
                sample=sample,
                mismatch=mismatch,
                process=process,
                values=tuple(sorted(values.items())),
            )


nominal = Conditions(((),))


def corners(*names: str) -> Conditions:
    """Process corners; all five ("tt", "ff", "ss", "fs", "sf") if none given."""
    for name in names:
        if name not in ALL_CORNERS:
            raise ValueError(f"unknown corner {name!r}; corners are {ALL_CORNERS}")
    return Conditions(tuple((("corner", name),) for name in names or ALL_CORNERS))


def temperatures(*celsius: float) -> Conditions:
    return Conditions(tuple((("temperature_c", float(t)),) for t in celsius))


def supplies(*scales: float) -> Conditions:
    """Supply voltages, as fractions of the nominal supply, e.g. 0.9, 1.0, 1.1."""
    return Conditions(tuple((("supply_scale", float(s)),) for s in scales))


def sweep(name: str, *values: float) -> Conditions:
    """A block-specific dimension, read in tests as `condition[name]`."""
    reserved = (
        "corner",
        "temperature_c",
        "supply_scale",
        "sample",
        "mismatch",
        "process",
    )
    if name in reserved:
        raise ValueError(f"{name!r} is reserved; use the dedicated function")
    return Conditions(tuple(((name, float(v)),) for v in values))


def monte_carlo(
    samples: int, *, mismatch: bool = True, process: bool = False
) -> Conditions:
    """Monte Carlo samples, each a condition of its own. Every sample must meet
    the test's expectations, which makes this a yield check. For statistics
    over samples (e.g. a 3-sigma offset), declare a `spec.MonteCarlo` bench
    population instead."""
    return Conditions(
        tuple(
            (
                ("sample", sample),
                ("mismatch", float(mismatch)),
                ("process", float(process)),
            )
            for sample in range(1, samples + 1)
        )
    )


# The usual set of corners, extreme temperatures and supply variation.
pvt = (
    corners() * temperatures(-40, NOMINAL_TEMPERATURE_C, 125) * supplies(0.9, 1.0, 1.1)
)
