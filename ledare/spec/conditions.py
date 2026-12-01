# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Conditions: the corners, temperatures, supplies and other dimensions that a
spec's tests are evaluated at.

Condition sets are built from simple sets and combined with `*`, which takes
every combination:

    corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)

`nominal` is the single nominal condition. Dimensions that are not given take
their nominal values: the "tt" corner of the MOSFETs, the "tt" corner of the
resistors and capacitors, 27 °C and the nominal supply.

The corners of the MOSFETs (`corners`) and those of the resistors and
capacitors (`passive_corners`) are two dimensions, named alike on every PDK,
so that a condition takes one of each, whose sections the PDK's descriptor
gives each MOSFET corner and, with it, each passive corner
(`Corner.passive_corners`). A test that names no passive corner simulates
with typical resistors and capacitors, at every MOSFET corner that it names.

A supply that a test states above the highest that the PDK's voltage figures
allow the devices of its class is capped there (`supply_cap`), on any PDK:
`pvt`'s 1.1 of the nominal supply, and any scale of `supplies`, simulate at
1.95 V on sky130A, 1.083 of its 1.8 V, beyond which SKY130's models of its
core devices aren't valid, and at 1.1 of 3.3 V on gf180mcuD, its figure for
their life (docs/decisions/specs.md, "A supply that a test states
is capped at the highest that the PDK's voltage figures allow, ..."). A spec
check's report states the cap, and which tests' supplies it lowered
(`SpecReport.supply_cap`). A use's supplies (`use_supplies`), which the
electromigration and voltage checks simulate, are never capped: the voltage
check holds them to the figures.
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass, field, replace

from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
from ledare.sim.gradient import Gradient
from ledare.sim.mismatch import Estimated
from ledare.sim.simulator import TYPICAL_PASSIVE_CORNER, _Simulator
from ledare.spec import measurement_pb2, prefixes

# The MOSFETs' corners, NMOS first: "fs" is a fast NMOS with a slow PMOS.
ALL_CORNERS = ("tt", "ff", "ss", "fs", "sf")
# The resistors' and capacitors' corners, the resistance's and then the
# capacitance's: h for high, l for low, t for typical, as SKY130's library
# pairs them, in its order ("hl": high resistance, low capacitance).
ALL_PASSIVE_CORNERS = ("tt", "ll", "hh", "hl", "lh")


NOMINAL_TEMPERATURE_C = 27.0

# The device class whose nominal supply a condition's supply is a scale of,
# and whose figures cap it (`supply_cap`).
SUPPLY_CLASS = "core"

# A partial assignment of dimensions. Keys are "corner", "passive_corner",
# "temperature_c", "supply_scale" (a test's, which the cap lowers),
# "use_supply_scale" (a use's, which it never does), "sample" or
# block-specific names, whose values are a quantity's value and unit
# (`sweep`).
Assignment = tuple[tuple[str, float | str | tuple[float, str]], ...]


@dataclass(frozen=True)
class Condition:
    """One point in the space of conditions, as seen by a test."""

    pdk: Pdk
    # The MOSFETs' corner.
    corner: str = "tt"
    temperature_c: float = NOMINAL_TEMPERATURE_C
    # The supply voltage as a fraction of the nominal supply.
    supply_scale: float = 1.0
    # The device class whose nominal supply `vdd` is relative to.
    supply_class: str = SUPPLY_CLASS
    # For Monte Carlo conditions, the sample number (from 1); otherwise 0.
    sample: int = 0
    # What varies randomly between Monte Carlo samples.
    mismatch: bool = False
    process: bool = False
    # The block-specific dimensions (`sweep`), each its name, its value and
    # its unit, sorted by name. Two conditions are one where their values
    # are, in the same unit.
    values: tuple[tuple[str, float, str], ...] = field(default=())
    # A gradient across the block under test, which shifts its fingers in
    # proportion to where they are (see `spec.Gradients`).
    gradient: Gradient | None = None
    # The resistors' and capacitors' corner.
    passive_corner: str = TYPICAL_PASSIVE_CORNER
    # Ledare's estimates of a mismatch that the PDK's models don't draw
    # (ledare/pdk/mismatch_estimates.py), which a Monte Carlo sample with
    # mismatch deals too, as the deck compiler's condition carries them
    # (`condition_proto`, ledare/spec/measurements/framework/protocol.py).
    # The spec runner's plans and the symmetry test's samples of its units
    # of resistors and capacitors deal theirs in Rust, with no Condition
    # (ledare/spec/runner/conditions.rs,
    # ledare/signoff/measure/symmetry_plan.rs). Empty elsewhere: no other
    # sample deals one, as those of its MOSFET units.
    estimated: tuple[Estimated, ...] = ()

    @property
    def vdd(self) -> float:
        """The supply voltage, in volts."""
        return (
            self.pdk.device_class(self.supply_class).nominal_supply * self.supply_scale
        )

    @property
    def _simulator(self) -> _Simulator:
        """A simulator at this condition's corners and temperature, and for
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
                passive_corner=self.passive_corner,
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
            passive_corner=self.passive_corner,
            estimated=self.estimated,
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

    def __getitem__(self, name: str) -> Quantity:
        """A block-specific dimension's quantity, in the unit that its
        `sweep` states, which a test reads through `quantity.value_in`."""
        for key, value, unit in self.values:
            if key == name:
                return Quantity(value=value, unit=unit)
        raise KeyError(f"condition has no dimension {name!r}")

    def describe(self) -> str:
        """The condition for people: "ss, 125 °C, vdd 1.62 V", its
        block-specific dimensions in the units that its sweeps state, "iin=2e-05
        A", and its passive corner where it isn't the typical one, as its sample
        or its gradient where it has one: "ss, passives hl, 125 °C, vdd 1.62 V".
        As a report's condition prints (`reading.describe_condition`)."""
        parts = [self.corner]
        if self.passive_corner != TYPICAL_PASSIVE_CORNER:
            parts.append(f"passives {self.passive_corner}")
        parts += [f"{self.temperature_c:g} °C", f"vdd {self.vdd:.4g} V"]
        parts += [
            f"{name}={prefixes.joined(f'{value:g}', unit)}"
            for name, value, unit in self.values
        ]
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

    def proto(self) -> measurement_pb2.Condition:
        """The condition as a report records it, its passive corner left
        empty where it is the typical one, as the field says, and its
        temperature, supply and block-specific dimensions as quantities: in
        degC, in V and in the units that its sweeps state."""
        return measurement_pb2.Condition(
            corner=self.corner,
            passive_corner=(
                ""
                if self.passive_corner == TYPICAL_PASSIVE_CORNER
                else self.passive_corner
            ),
            temperature=Quantity(value=self.temperature_c, unit="degC"),
            vdd=Quantity(value=self.vdd, unit="V"),
            swept=[
                measurement_pb2.NamedQuantity(
                    name=name, quantity=Quantity(value=value, unit=unit)
                )
                for name, value, unit in self.values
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
        """The number of assignments, which can exceed the number of
        conditions that `resolve` yields, where the cap makes two of them
        one."""
        return len(self.assignments)

    def resolve(self, pdk: Pdk) -> Iterator[Condition]:
        """The conditions of this set for `pdk`: each supply that a test
        states (`supplies`) above the PDK's cap at the cap (`supply_cap`),
        and each condition at the cap once, so that two that the cap makes
        one are one; a use's supplies (`use_supplies`) as stated."""
        cap = supply_cap(pdk, SUPPLY_CLASS)
        at_cap: list[Condition] = []
        for assignment in self.assignments:
            corner = "tt"
            passive_corner = TYPICAL_PASSIVE_CORNER
            temperature_c = NOMINAL_TEMPERATURE_C
            supply_scale = 1.0
            sample = 0
            mismatch = process = False
            values: dict[str, tuple[float, str]] = {}
            for key, value in assignment:
                if isinstance(value, tuple):
                    values[key] = value
                elif key == "corner":
                    corner = str(value)
                elif key == "passive_corner":
                    passive_corner = str(value)
                elif key == "temperature_c":
                    temperature_c = float(value)
                elif key == "supply_scale":
                    supply_scale = float(value)
                    if cap is not None and cap.lowers(supply_scale):
                        supply_scale = cap.scale
                elif key == "use_supply_scale":
                    supply_scale = float(value)
                elif key == "sample":
                    sample = int(value)
                elif key == "mismatch":
                    mismatch = bool(value)
                elif key == "process":
                    process = bool(value)
                else:
                    raise ValueError(f"{key!r} is no dimension of a condition")
            condition = Condition(
                pdk=pdk,
                corner=corner,
                temperature_c=temperature_c,
                supply_scale=supply_scale,
                sample=sample,
                mismatch=mismatch,
                process=process,
                values=tuple(
                    (name, value, unit)
                    for name, (value, unit) in sorted(values.items())
                ),
                passive_corner=passive_corner,
            )
            if cap is not None and supply_scale == cap.scale:
                if condition in at_cap:
                    continue
                at_cap.append(condition)
            yield condition

    def above_cap(self, pdk: Pdk) -> list[float]:
        """The supplies that this set's tests state (`supplies`) and that
        `resolve` caps on `pdk`, as scales of the nominal supply, in
        increasing order; none where it caps none."""
        cap = supply_cap(pdk, SUPPLY_CLASS)
        if cap is None:
            return []
        stated = {
            float(value)
            for assignment in self.assignments
            for key, value in assignment
            if key == "supply_scale" and not isinstance(value, tuple)
        }
        return sorted(scale for scale in stated if cap.lowers(scale))


# The voltage figures of a MOSFET (`TerminalVoltages` in pdk.proto) that the
# supply bounds at DC, as no DC node of a circuit of MOSFETs, resistors and
# capacitors leaves the span of its sources: all but the body's forward bias,
# a fraction of a volt, which a lower supply doesn't keep a node within. The
# least of a class's is the highest supply that its devices allow, at which a
# test's stated supplies are capped (`supply_cap`), and to which the voltage
# check holds a use's highest supply (its part 1,
# ledare/signoff/voltages/voltages.py's `supply_findings`).
SUPPLY_BOUNDED = (
    "gate_source",
    "gate_drain",
    "gate_body",
    "drain_source",
    "reverse_bias",
)


@dataclass(frozen=True)
class SupplyCap:
    """The highest supply at which a test simulates on a PDK: the highest
    that the PDK's voltage figures allow the devices whose nominal supply a
    condition's scale is of (`Condition.supply_class`)."""

    supply_class: str
    # The class's nominal supply and the highest, in volts.
    nominal: float
    highest: float
    # What the figures are, limits for a device's life or where the PDK's
    # models are valid, and where they come from, as the descriptor says.
    kind: pdk_pb2.VoltageFigures.Kind
    source: str

    @property
    def scale(self) -> float:
        """The cap as a scale of the nominal supply, at which a condition's
        supply is the highest exactly."""
        return self.highest / self.nominal

    def lowers(self, scale: float) -> bool:
        """Whether a stated `scale` is above the cap, by its supply: so a
        figure that a stated supply meets exactly, as 1.1 of 3.3 V meets
        gf180mcuD's 3.63 V, leaves it as stated."""
        return self.nominal * scale > self.highest


def supply_cap(pdk: Pdk, supply_class: str) -> SupplyCap | None:
    """The cap on the supplies that a test states on `pdk`, of the devices of
    `supply_class` (a condition's, `SUPPLY_CLASS`): the highest supply that the
    PDK's voltage figures allow them (`signoff.voltages`), the least of
    those that a supply bounds (`SUPPLY_BOUNDED`), of either polarity, so a
    figure of the PDK's, never a constant of Ledare's; None where its
    descriptor gives none of them, answering the hazard by a deck or
    unchecked, or each of those figures unchecked."""
    devices = pdk.device_class(supply_class)
    answer = pdk.descriptor.signoff.voltages
    if answer.WhichOneof("answer") != "limits":
        return None
    given = [
        figure
        for mosfets in answer.limits.mosfets
        if mosfets.device_class == supply_class
        for polarity in ("nmos", "pmos")
        if mosfets.HasField(polarity)
        for figure in (
            getattr(getattr(mosfets, polarity), field) for field in SUPPLY_BOUNDED
        )
        if figure.HasField("at_most")
    ]
    if not given:
        return None
    highest = min(quantity.value_in(figure.at_most, "V") for figure in given)
    sources = dict.fromkeys(
        figure.source or answer.source
        for figure in given
        if quantity.value_in(figure.at_most, "V") == highest
    )
    return SupplyCap(
        supply_class,
        devices.nominal_supply,
        highest,
        answer.limits.kind,
        "; ".join(sources),
    )


nominal = Conditions(((),))


def corners(*names: str) -> Conditions:
    """The MOSFETs' process corners; all five ("tt", "ff", "ss", "fs", "sf")
    if none given. These are Ledare's standard names, not a list read from
    the condition's PDK. pdk_test.py's
    test_every_pdk_has_the_standard_corners_and_core_devices checks that
    every descriptor provides them."""
    for name in names:
        if name not in ALL_CORNERS:
            raise ValueError(f"unknown corner {name!r}; corners are {ALL_CORNERS}")
    return Conditions(tuple((("corner", name),) for name in names or ALL_CORNERS))


def passive_corners(*names: str) -> Conditions:
    """The resistors' and capacitors' process corners; all five ("tt", "ll",
    "hh", "hl", "lh", the resistance's letter first) if none given. Each
    moves the resistors and the capacitors together, as SKY130's library
    pairs them: "hl" raises the resistances and lowers the capacitances. A
    test that names none simulates at "tt", typical resistors and
    capacitors. These are Ledare's standard names, not a list read from
    the condition's PDK. pdk_test.py's
    test_every_pdk_has_the_standard_corners_and_core_devices checks that
    every descriptor provides them with every MOSFET corner."""
    for name in names:
        if name not in ALL_PASSIVE_CORNERS:
            raise ValueError(
                f"unknown passive corner {name!r}; passive corners are "
                f"{ALL_PASSIVE_CORNERS}"
            )
    return Conditions(
        tuple((("passive_corner", name),) for name in names or ALL_PASSIVE_CORNERS)
    )


def temperatures(*celsius: float) -> Conditions:
    return Conditions(tuple((("temperature_c", float(t)),) for t in celsius))


def supplies(*scales: float) -> Conditions:
    """Supply voltages, as fractions of the nominal supply, e.g. 0.9, 1.0, 1.1;
    one above the highest that the PDK's voltage figures allow is capped
    there (`supply_cap`)."""
    return Conditions(tuple((("supply_scale", float(s)),) for s in scales))


def use_supplies(*scales: float) -> Conditions:
    """The supplies that a use states for its chip's life (`ledare.Lifetime`),
    as fractions of the nominal supply, which `resolve` never caps: the
    electromigration and voltage checks simulate them as stated, as the
    voltage check holds them to the PDK's figures, where a use states at most
    the cap or lists its shortfall. Not for a spec's tests, whose supplies
    are `supplies`."""
    return Conditions(tuple((("use_supply_scale", float(s)),) for s in scales))


def sweep(name: str, *values: Quantity) -> Conditions:
    """A block-specific dimension at each of `values`, quantities of one
    dimension: a current in A, a fraction of the supply or an index in
    `1`, as `Quantity(value=0.5, unit="1")`. A test reads it as
    `condition[name]`, the quantity in the unit stated here, through
    `quantity.value_in`; a report records it, and prints it, in that unit."""
    reserved = (
        "corner",
        "passive_corner",
        "temperature_c",
        "supply_scale",
        "use_supply_scale",
        "sample",
        "mismatch",
        "process",
    )
    if name in reserved:
        raise ValueError(f"{name!r} is reserved; use the dedicated function")
    for value in values:
        if not isinstance(value, Quantity):
            raise TypeError(
                f"sweep {name!r} takes quantities, as Quantity(value=0.5, "
                f'unit="1"), not {value!r}'
            )
        for half in ("value", "unit"):
            if not value.HasField(half):
                raise quantity.QuantityError(
                    f"sweep {name!r} has a quantity without its {half}"
                )
        quantity.check_unit(value.unit)
    # Each two units, not each against the first: a level, as dB, is of the
    # dimension of both V/V and W/W, which aren't of one.
    units = sorted({value.unit for value in values})
    for index, first in enumerate(units):
        for second in units[index + 1 :]:
            if not quantity.same_dimension(first, second):
                raise ValueError(
                    f"sweep {name!r} has values in {first} and in {second}, "
                    "of two dimensions"
                )
    return Conditions(tuple(((name, (v.value, v.unit)),) for v in values))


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


# The usual set of corners, extreme temperatures and supply variation: the
# supply at 0.9 to 1.1 of nominal, capped as every stated supply is (on
# sky130A at 1.083 of it).
pvt = (
    corners() * temperatures(-40, NOMINAL_TEMPERATURE_C, 125) * supplies(0.9, 1.0, 1.1)
)
