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
from dataclasses import dataclass, field

from ic.ledare.pdk.pdk import Pdk
from ic.ledare.proto import spec_report_pb2
from ic.ledare.sim.simulator import Simulator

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
    values: tuple[tuple[str, float], ...] = field(default=())

    @property
    def vdd(self) -> float:
        """The supply voltage, in volts."""
        return (
            self.pdk.device_class(self.supply_class).nominal_supply * self.supply_scale
        )

    @property
    def simulator(self) -> Simulator:
        """A simulator at this condition's corner and temperature."""
        return Simulator(self.pdk, self.corner, self.temperature_c)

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
            parts.append(f"sample {self.sample}")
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
                else:
                    values[key] = float(value)
            yield Condition(
                pdk=pdk,
                corner=corner,
                temperature_c=temperature_c,
                supply_scale=supply_scale,
                sample=sample,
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
    reserved = ("corner", "temperature_c", "supply_scale", "sample")
    if name in reserved:
        raise ValueError(f"{name!r} is reserved; use the dedicated function")
    return Conditions(tuple(((name, float(v)),) for v in values))


# The usual set of corners, extreme temperatures and supply variation.
pvt = (
    corners() * temperatures(-40, NOMINAL_TEMPERATURE_C, 125) * supplies(0.9, 1.0, 1.1)
)
