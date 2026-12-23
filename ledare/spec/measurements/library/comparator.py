# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the comparators' measurement types share: their fixture's clock,
the stimulus that they drive its inputs with, the transient that simulates
it, and their readings of its cycles (decisions/specs.md, "The
comparators' types read one kind of fixture, ...").

A clocked comparator's fixture clocks it without pause: its clock, a pulse,
is low for the first half of each period, the comparator's reset, rises at
half a period, over an edge, and is high, its evaluation, until the
period's end, where it falls over another. Each cycle's inputs change a
quarter of a period into the period, while the clock is low, over an edge
as long as the clock's, each input's source stepped from its DC value, the
common mode, by half the cycle's difference, up for the positive input and
down for the negative; the outputs are read an edge before the clock falls.
The transient runs a period a cycle, at steps of a 400th of a period, its
most step the same, by the trapezoidal rule, as a spec measures; a type's
parameters may refine its step, or integrate by Gear's method, as a script
or a test that measures beyond a spec does.

Each reading takes what it reads from the fixture's own values, the
clock's pulse and the supply's DC value, through the types' roles, and its
arithmetic is the double tail's Python bench's, operation for operation,
but for a cycle's energy, which counts the charge that each clock drives by
the time step (decisions/specs.md, "The charge that a source drives into a
circuit is counted by the time step, ..."); the StrongARM's bench read the
sources' differences where these read the inputs' at the clock's edge,
which moves its figures by rounding alone.
"""

from __future__ import annotations

import math
from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np

from ledare.spec.measurements import analysis
from ledare.spec.measurements.measurement_type import (
    Drive,
    Fixture,
    Result,
    Tran,
    drive,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

# The transient's steps a period, and its most step's.
STEPS_PER_PERIOD = 400


@dataclass(frozen=True)
class Clock:
    """The fixture's clock, as its source's pulse states it, in s: its
    period, its edges, how long it stays high between them, and when it
    first starts to rise, half a period in."""

    period: float
    edge: float
    width: float
    delay: float

    def rising(self, cycles: int) -> list[float]:
        """When the clock starts to rise in each of `cycles` periods, each
        cycle's evaluation's start."""
        return [self.delay + k * self.period for k in range(cycles)]


def clock(fixture: Fixture, role: Source) -> Clock:
    """The clock that `role` binds, of `fixture`; raises ValueError for a
    source that isn't such a clock, which would put a reading where the
    cycles aren't: a pulse from a lower level to a higher one, its times
    finite and more than 0, rising half a period into each period, its
    edges alike and no longer than a quarter of it, so that the inputs,
    which change a quarter of a period in over an edge, settle while it is
    low, and falling at the period's end, within the rounding of its times'
    sum, so that each cycle's readings stand inside its period."""
    source = fixture.source(role)
    value = source.value
    name = f"the fixture's clock {source.name}"
    if value.WhichOneof("transient") != "pulse":
        raise ValueError(f"{name} is no pulse, which states the cycles' timing")
    pulse = value.pulse
    times = {
        "period": pulse.period_s,
        "delay": pulse.delay_s,
        "rise": pulse.rise_s,
        "fall": pulse.fall_s,
        "width": pulse.width_s,
    }
    for what, time in times.items():
        if not (math.isfinite(time) and time > 0):
            raise ValueError(
                f"{name}'s {what} is {time:g} s, where each of its times is finite "
                "and more than 0"
            )
    if not pulse.initial < pulse.pulsed:
        raise ValueError(
            f"{name} pulses from {pulse.initial:g} V to {pulse.pulsed:g} V, where it "
            "rises to evaluate"
        )
    period = pulse.period_s
    if pulse.delay_s != period / 2 or pulse.rise_s != pulse.fall_s:
        raise ValueError(
            f"{name} rises {pulse.delay_s:g} s into its period of {period:g} s, its "
            f"edges {pulse.rise_s:g} and {pulse.fall_s:g} s, where it rises half a "
            "period in, its edges alike"
        )
    if pulse.rise_s > period / 4:
        raise ValueError(
            f"{name}'s edges of {pulse.rise_s:g} s are longer than a quarter of its "
            f"period of {period:g} s, where the inputs, which change a quarter of a "
            "period in over an edge, settle while it is low"
        )
    falls = pulse.delay_s + pulse.rise_s + pulse.width_s
    if abs(falls - period) > 4 * math.ulp(period):
        raise ValueError(
            f"{name} falls {falls:g} s into its period of {period:g} s, where it "
            "falls at the period's end, so that each cycle's readings stand inside "
            "its period"
        )
    return Clock(
        period=pulse.period_s,
        edge=pulse.rise_s,
        width=pulse.width_s,
        delay=pulse.delay_s,
    )


def supply_voltage(fixture: Fixture, role: Source) -> float:
    """The supply's voltage, the DC value of the source that `role`
    binds."""
    return fixture.source(role).value.dc


def _level(fixture: Fixture, role: Source) -> float:
    """The DC value of the input's source that `role` binds, about which
    the type steps it."""
    return fixture.source(role).value.dc


def stepped(
    fixture: Fixture,
    positive: Source,
    negative: Source,
    differences: Sequence[float],
    timing: Clock,
) -> tuple[Drive, Drive]:
    """The inputs' sources, `positive` and `negative`, driven through
    `differences`, a cycle each: each at its DC value plus half the cycle's
    difference, or less it, from the start, and changed a quarter of a
    period into each later period, over an edge."""
    period = timing.period
    edge = timing.edge
    up, down = _level(fixture, positive), _level(fixture, negative)
    times = [0.0]
    high = [up + differences[0] / 2]
    low = [down - differences[0] / 2]
    for k in range(1, len(differences)):
        change = k * period + period / 4
        times += [change, change + edge]
        high += [high[-1], up + differences[k] / 2]
        low += [low[-1], down - differences[k] / 2]
    return (
        drive(positive, high[0], transient=list(zip(times, high))),
        drive(negative, low[0], transient=list(zip(times, low))),
    )


def transient(
    timing: Clock, cycles: int, max_step: float | None = None, gear: bool = False
) -> Tran:
    """The transient of `cycles` periods, at steps of `max_step` seconds, its
    most step the same, or of a 400th of a period where it is None, by
    Gear's integration where `gear`, else by the trapezoidal rule. Raises
    ValueError for a step that isn't finite and more than 0."""
    step = timing.period / STEPS_PER_PERIOD if max_step is None else max_step
    if not (math.isfinite(step) and step > 0):
        raise ValueError(
            f"a transient's step of {step:g} s, where it is finite and more than 0"
        )
    return Tran(
        step,
        timing.period * cycles,
        max_step_s=step,
        method="gear" if gear else "trapezoidal",
    )


def differences_given(
    differences: Sequence[float], what: str = "cycles"
) -> list[float]:
    """`differences`, checked: some, each finite."""
    found = [float(d) for d in differences]
    if not found:
        raise ValueError(f"no {what}: a cycle's input difference each")
    if not all(np.isfinite(found)):
        raise ValueError(f"the {what}' differences {found} aren't all finite")
    return found


def _covering(result: Result, until: float) -> None:
    """Raises ValueError where the transient of `result` ends before
    `until`, the latest time that a reading reads, beyond its rounding: a
    reading there would take the last sample's value, of another time."""
    end = float(result.x[-1])
    if until > end * (1 + 1e-12):
        raise ValueError(
            f"the transient ends at {end:g} s, before {until:g} s, where its cycles "
            "are read"
        )


def _voltage(result: Result, fixture: Fixture, net: Net) -> np.ndarray:
    return np.real(result.v(fixture.net(net)))


def _difference(
    result: Result, fixture: Fixture, positive: Net, negative: Net
) -> np.ndarray:
    """`positive`'s voltage less `negative`'s over the transient."""
    return _voltage(result, fixture, positive) - _voltage(result, fixture, negative)


@dataclass(frozen=True)
class Cycle:
    """A cycle's figures, in V, s and J, as ComparatorCycle gives them
    (comparator_cycles.proto): `residual` and `precharge` None where it has
    none."""

    input_difference: float
    input_at_edge: float
    decision: int
    decision_time: float
    reset_high: float
    reset_low: float
    precharge: float | None
    kickback: float
    residual: float | None
    energy: float
    # Whether it decided its input difference's sign, as the comparators'
    # Python specs' `_decided` reads it.
    decided: bool


@dataclass(frozen=True)
class Reading:
    """What a reading of cycles reads of its fixture: its roles' nets, its
    clock and its supply; its inputs none where it reads only decisions."""

    positive_output: Net
    negative_output: Net
    timing: Clock
    supply: float
    positive_input: Net | None = None
    negative_input: Net | None = None

    def inputs(self) -> tuple[Net, Net]:
        """The inputs, which a reading of them needs."""
        if self.positive_input is None or self.negative_input is None:
            raise ValueError("a reading of the inputs without their nets")
        return self.positive_input, self.negative_input


@dataclass(frozen=True)
class _Decided:
    """A cycle's decision and its time, and the window of its evaluation,
    from its start to its end, which the kickback reads too."""

    decision: int
    decision_time: float
    window: np.ndarray
    end: float


def decision_of(final: float, supply: float) -> int:
    """1 or -1 where `final`, the signed outputs' difference at an
    evaluation's end, is at least half `supply` in magnitude, and 0
    otherwise."""
    return 0 if abs(final) < supply / 2 else (1 if final > 0 else -1)


def _decided(
    t: np.ndarray,
    outputs: np.ndarray,
    separation: np.ndarray,
    start: float,
    timing: Clock,
    supply: float,
) -> _Decided:
    """The decision of the cycle whose evaluation starts at `start`: 1 or
    -1 where the outputs' difference, `outputs`, ends the evaluation, an
    edge before the clock falls, at least half the supply apart, and 0
    where it doesn't; and the time from the middle of the clock's rising
    edge to where `separation`, its magnitude, first reaches half the
    supply within it, infinite where it never does."""
    end = start + timing.width
    window = (t >= start) & (t <= end)
    final = analysis.value_at(t, outputs, end)
    decision = decision_of(final, supply)
    edge_middle = start + timing.edge / 2
    try:
        crossed = analysis.crossing(t[window], separation[window], supply / 2, "rising")
        decision_time = crossed - edge_middle
    except ValueError:
        decision_time = float("inf")
    return _Decided(decision, decision_time, window, end)


@dataclass(frozen=True)
class Scan:
    """The per-cycle readings of a scan: each cycle's inputs' difference at
    the clock's rising edge, its signed outputs' difference at the
    evaluation's end, and its decision (`decision_of`)."""

    at_edges: list[float]
    finals: list[float]
    decided: list[int]


def scan(result: Result, fixture: Fixture, reading: Reading, count: int) -> Scan:
    """Reads `count` cycles of a scan: each cycle's inputs' difference at
    the clock's rising edge, its signed outputs' difference at the
    evaluation's end, and its decision."""
    rising = reading.timing.rising(count)
    _covering(result, rising[-1] + reading.timing.width)
    outputs = _difference(
        result, fixture, reading.positive_output, reading.negative_output
    )
    finals = [
        analysis.value_at(result.x, outputs, start + reading.timing.width)
        for start in rising
    ]
    decided = [decision_of(final, reading.supply) for final in finals]
    at_edges = inputs_at_edges(result, fixture, reading, rising)
    return Scan(at_edges=at_edges, finals=finals, decided=decided)


def decisions(
    result: Result, fixture: Fixture, reading: Reading, count: int
) -> list[int]:
    """Each of `count` cycles' decision (`_decided`)."""
    rising = reading.timing.rising(count)
    _covering(result, rising[-1] + reading.timing.width)
    outputs = _difference(
        result, fixture, reading.positive_output, reading.negative_output
    )
    separation = np.abs(outputs)
    return [
        _decided(
            result.x, outputs, separation, start, reading.timing, reading.supply
        ).decision
        for start in rising
    ]


def inputs_at_edges(
    result: Result, fixture: Fixture, reading: Reading, starts: Sequence[float]
) -> list[float]:
    """The inputs' difference at each of `starts`."""
    _covering(result, max(starts))
    inputs = _difference(result, fixture, *reading.inputs())
    return [analysis.value_at(result.x, inputs, start) for start in starts]


@dataclass(frozen=True)
class CyclesData:
    """The waveforms and per-cycle readings that `read_cycles` reads from a
    transient, shared by `ComparatorCycles.extract` and `.show`."""

    time: np.ndarray
    outp: np.ndarray
    outn: np.ndarray
    separation: np.ndarray
    inputs: np.ndarray
    precharged: tuple[tuple[str, np.ndarray], ...]
    rising: list[float]
    committed: list[float]
    # Each cycle's energy over each of its time steps (`_step_energies`).
    step_energies: list[np.ndarray]
    cycles: list[Cycle]


def _step_energies(
    result: Result,
    fixture: Fixture,
    supply: Source,
    clocks: Sequence[Source],
    voltage: float,
    start: float,
    stop: float,
) -> np.ndarray:
    """The energy drawn at `voltage` over each time step from `start` to
    `stop` (`analysis.step_integrals`' steps): the charge that `supply`
    gives, less what it takes back, and the charge that each of `clocks`
    drives into the circuit (`analysis.driven_charges`)."""

    # ngspice's current of a source flows from p through it to n: the
    # supply's and the clocks' into the circuit are their negatives.
    def into(source: Source) -> np.ndarray:
        return -np.real(result.i(fixture.source(source).name))

    charges = analysis.step_integrals(result.x, into(supply), start, stop)
    for clock in clocks:
        charges = charges + analysis.driven_charges(result.x, into(clock), start, stop)
    return voltage * charges


def read_cycles(
    result: Result,
    fixture: Fixture,
    reading: Reading,
    differences: Sequence[float],
    *,
    supply: Source,
    clocks: Sequence[Source],
    precharged: Sequence[Probe],
    commit_fraction: float,
) -> CyclesData:
    """Reads the waveforms and per-cycle figures of `differences` from one
    transient (`cycles`)."""
    t = result.x
    timing = reading.timing
    period = timing.period
    supplied = reading.supply
    rising = timing.rising(len(differences))
    _covering(result, rising[-1] + period / 2)
    outp = _voltage(result, fixture, reading.positive_output)
    outn = _voltage(result, fixture, reading.negative_output)
    nodes = [fixture.probe(probe) for probe in precharged]
    levels = [np.real(result.v(node.net, inside=node.inside)) for node in nodes]
    inputs = _difference(result, fixture, *reading.inputs())
    separation = np.abs(outp - outn)
    at_edges = [analysis.value_at(t, inputs, start) for start in rising]
    found: list[Cycle] = []
    step_energies: list[np.ndarray] = []
    commits: list[float] = []
    for k, (difference, start) in enumerate(zip(differences, rising)):
        outcome = _decided(t, outp - outn, separation, start, timing, supplied)
        window, end = outcome.window, outcome.end
        try:
            committed = analysis.crossing(
                t[window], separation[window], commit_fraction * supplied, "rising"
            )
        except ValueError:
            committed = end
        commits.append(committed)
        before = (t >= start) & (t <= committed)
        kickback = max(
            float(np.max(np.abs(inputs[before] - at_edges[k]), initial=0.0)),
            abs(analysis.value_at(t, inputs, committed) - at_edges[k]),
        )
        held = k + 1 < len(differences) and differences[k + 1] == difference
        reset_end = start - timing.edge
        cycle_start = start - period / 2
        cycle_end = cycle_start + period
        energies = _step_energies(
            result, fixture, supply, clocks, supplied, cycle_start, cycle_end
        )
        step_energies.append(energies)
        found.append(
            Cycle(
                input_difference=difference,
                input_at_edge=at_edges[k],
                decision=outcome.decision,
                decision_time=outcome.decision_time,
                reset_high=max(
                    analysis.value_at(t, outp, reset_end),
                    analysis.value_at(t, outn, reset_end),
                ),
                reset_low=min(
                    analysis.value_at(t, outp, reset_end),
                    analysis.value_at(t, outn, reset_end),
                ),
                precharge=min(
                    analysis.value_at(t, level, reset_end) for level in levels
                )
                if levels
                else None,
                kickback=kickback,
                residual=at_edges[k + 1] - at_edges[k] if held else None,
                energy=float(np.sum(energies)),
                decided=outcome.decision == (1 if difference > 0 else -1),
            )
        )
    return CyclesData(
        time=t,
        outp=outp,
        outn=outn,
        separation=separation,
        inputs=inputs,
        precharged=tuple(
            (node.name, level) for node, level in zip(nodes, levels, strict=True)
        ),
        rising=rising,
        committed=commits,
        step_energies=step_energies,
        cycles=found,
    )


def cycles(
    result: Result,
    fixture: Fixture,
    reading: Reading,
    differences: Sequence[float],
    *,
    supply: Source,
    clocks: Sequence[Source],
    precharged: Sequence[Probe],
    commit_fraction: float,
) -> list[Cycle]:
    """The cycles at `differences` of one transient, `result`: each one's
    decision and its time; the inputs' difference at the clock's rising
    edge, and how far it moves until the latch commits, its outputs
    `commit_fraction` of the supply apart, or the evaluation ends; the
    outputs' and the precharged nets' levels at the reset's end; where the
    next cycle's difference is the same, how far its input at the edge is
    from this one's; and the energy that the cycle draws from `supply` and
    `clocks`, each clock's over the time steps in which it drives charge
    into the circuit, at the supply's voltage."""
    return read_cycles(
        result,
        fixture,
        reading,
        differences,
        supply=supply,
        clocks=clocks,
        precharged=precharged,
        commit_fraction=commit_fraction,
    ).cycles


def regeneration(
    result: Result, fixture: Fixture, reading: Reading, fraction: float
) -> tuple[float, float]:
    """The offset from the regeneration's start, from a stage's transient:
    its first cycle, which starts from the initial operating point, then
    three whose inputs' differences at the clock's rising edge are about
    the middle and a step either side of it. The outputs' difference in
    each at one time after the clock's rising edge, when the first one's to
    do so has reached `fraction` of the supply, against the inputs'
    difference at the edge, is a line that crosses zero at the offset (see
    `analysis.regeneration_offset`). Returns the offset, and the middle
    cycle's inputs' difference at the edge. Raises ValueError where the
    offset is outside the cycles' inputs' differences."""
    timing = reading.timing
    rising = timing.rising(4)
    _covering(result, rising[-1] + timing.period / 2)
    outputs = _difference(
        result, fixture, reading.positive_output, reading.negative_output
    )
    at_edges = inputs_at_edges(result, fixture, reading, rising[1:])
    offset = analysis.regeneration_offset(
        result.x,
        outputs,
        rising[1:],
        at_edges,
        fraction * reading.supply,
        timing.period / 2,
    )
    return offset, at_edges[1]


def offset_bracket(decided: Sequence[int], span: float) -> tuple[int, int]:
    """The indices `(negative, positive)` of the first transition from a
    negative decision to a positive one in `decided`, passing over any
    undecided cycles between them. Raises ValueError where none occurs."""
    last_negative: int | None = None
    for k, decision in enumerate(decided):
        if decision < 0:
            last_negative = k
        elif decision > 0 and last_negative is not None:
            return last_negative, k
    raise ValueError(
        f"the decisions never change from -1 to +1 within +-{span} V: {list(decided)}"
    )


def offset(decided: Sequence[int], at_edges: Sequence[float], span: float) -> float:
    """The midpoint between the edge input differences of the scan's first
    negative-to-positive transition (`offset_bracket`)."""
    negative, positive = offset_bracket(decided, span)
    return (at_edges[negative] + at_edges[positive]) / 2


def check_reading(fixture: Fixture, roles: Sequence[Net | Source]) -> None:
    """That `fixture` has each of the nets and sources that `roles` bind,
    which a plan checks before it plans."""
    for role in roles:
        if isinstance(role, Net):
            fixture.net(role)
        else:
            fixture.source(role)
