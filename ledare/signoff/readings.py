# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a check that reads the electromigration check's pool reads of it and
of the block's spec, its readings (readings.proto's `PoolReadings`), which
it reads in place of the pool and the spec (proposals/layout_in_rust.md,
step 16c): from the file that the pool's readings action writes for it
(`Readings.read`), or as a sweep or a test builds them in process
(signoff/pool_readings.py), the pool's part read only where the check reads
it. What the spec declares and refuses (`declared`, `states`,
`activities`, `no_operating_point`, `no_activity` and, of the
electromigration check, the steered states); the conditions of its use,
held to the check's own limits (`conditions`); the spec's block under test
(`dut`); each DC state's and activity's currents (`currents`) or voltages
(`voltages`), as the readings' program reads them of the pool
(ledare/signoff/measure/pool_readings.rs); and the children of the electromigration check's
parent (`children`). A file's reading that shares an earlier one's values
(readings.proto's `Reading.same_as`), as a later logical entry of a pool's
group does, is read as that one's (signoff/shared_readings.py's
`holding`). How each message part is written from the Python values is here
too (`held`, `cycled`, `currents_part`, `voltages_part`), so that a file and
an in-process reading are one encoding. It holds no spec and no bench,
which the check's program then needn't load to read them."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import numpy.typing as npt
from google.protobuf.message import DecodeError

from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.requirements import RequirementError
from ledare.schematic.schematic import Block
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.shared_readings import holding
from ledare.spec.conditions import Condition

# What binding the pool's benches to its results, or reading them, may
# raise that fails a check's action where it reads the pool, and no other's,
# by the name that the readings record it by (`failure_type`): a result that
# the pool lacks, or whose identity isn't its request's (ValueError), one
# that doesn't parse (DecodeError), and a measurement's missing key or index.
FAILURES: Mapping[str, type[Exception]] = {
    "ValueError": ValueError,
    "KeyError": KeyError,
    "IndexError": IndexError,
    "DecodeError": DecodeError,
}


# A DC state's voltages: of each terminal of each device of the block, by
# the device's name in its flat netlist and the terminal, in volts.
Voltages = Mapping[str, Mapping[str, float]]


@dataclass(frozen=True)
class VoltageWaveforms:
    """The voltages of a period of an activity: of each terminal of each
    device of the block, by the device's name in its flat netlist and the
    terminal, in volts, at each of `times`, in seconds, which run from the
    period's start to its end, as `Waveforms` gives their currents."""

    times: npt.NDArray[np.float64]
    volts: Mapping[str, Mapping[str, npt.NDArray[np.float64]]]


@dataclass(frozen=True)
class VoltageReadings:
    """What the voltage check reads of the pool, by state or activity and
    condition: each DC state's terminals' voltages (`states`), and each
    activity's over its period (`periods`)."""

    states: Mapping[At, Voltages]
    periods: Mapping[At, VoltageWaveforms]


def declared_names(states: Sequence[str], activities: Sequence[str]) -> list[str]:
    """What a block's spec class declares that the check reads, for people:
    its DC states and its activities, by their methods' names, `states` and
    `activities` (electromigration/use.py's `declared`)."""
    return [
        *(f"the DC state {state}" for state in states),
        *(f"the activity {found}" for found in activities),
    ]


def no_limits(target: str, pdk: str) -> str:
    """Why the check can't hold `target` on `pdk`, whose descriptor gives no
    electromigration limits."""
    return (
        f"{target} on {pdk}: {pdk}'s descriptor gives no "
        "electromigration limits, which the check holds the layout's wires "
        "and cuts to: give it its sources' limits (`electromigration` in "
        "the descriptor, ElectromigrationRules in ledare/pdk/pdk.proto)"
    )


def held_conditions(
    use: PoolReadings.Use | None, tech: Tech, target: str, pdk: Pdk
) -> list[Condition]:
    """The conditions of `use`, of `target`'s spec, at which the check
    simulates its DC states and its activities, as `pdk`'s conditions:
    none (`[]`) where the spec declares neither (`use` None). Raises
    ElectromigrationError for a PDK whose descriptor, `tech`'s, gives no
    limits, RequirementError for a use that states no lifetime, and
    TechError for one that no limits cover, in that order, as
    electromigration/use.py's `conditions_of` does, which is this of its
    `use_of` (`stated_conditions`)."""
    if use is None:
        return []
    if not tech.current_limits:
        raise ElectromigrationError(no_limits(target, tech.name))
    if use.HasField("lifetime_error"):
        raise RequirementError(use.lifetime_error)
    tech.limit_column(use.temperature_c)
    return stated_conditions(use, pdk)


def stated_conditions(use: PoolReadings.Use, pdk: Pdk) -> list[Condition]:
    """The conditions that `use` records, as `pdk`'s conditions, which
    `held_conditions` gives once it holds them to the PDK's limits. Raises
    ValueError where `pdk` doesn't give a condition the supply or the words
    that `use` records."""
    found = []
    for stated in use.conditions:
        condition = Condition(
            pdk=pdk,
            corner=stated.corner,
            temperature_c=stated.temperature_c,
            supply_scale=stated.supply_scale,
            supply_class=stated.supply_class,
            passive_corner=stated.passive_corner,
        )
        if condition.vdd != stated.vdd or condition.describe() != stated.described:
            raise ValueError(
                f"the readings' condition {stated.described} is "
                f"{condition.describe()} on {pdk.name}, whose readings they "
                "aren't"
            )
        found.append(condition)
    return found


def described(conditions: Sequence[Condition]) -> str:
    """`conditions`, every combination of their corners, passive corners,
    temperatures and supplies, for people: "tt, ff, ss, fs and sf, passives
    tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"."""

    def listed(items: Sequence[str]) -> str:
        unique = list(dict.fromkeys(items))
        return (
            f"{', '.join(unique[:-1])} and {unique[-1]}"
            if len(unique) > 1
            else "".join(unique)
        )

    return (
        f"{listed([c.corner for c in conditions])}, "
        f"passives {listed([c.passive_corner for c in conditions])}, "
        f"{listed([f'{c.temperature_c:g} °C' for c in conditions])}, "
        f"vdd {listed([f'{c.vdd:.4g}' for c in conditions])} V"
    )


def condition_part(condition: Condition) -> PoolReadings.Condition:
    """`condition` as the readings record it."""
    return PoolReadings.Condition(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature_c=condition.temperature_c,
        supply_scale=condition.supply_scale,
        supply_class=condition.supply_class,
        vdd=condition.vdd,
        described=condition.describe(),
    )


def held(values: Mapping[str, Mapping[str, float]]) -> PoolReadings.Held:
    """A DC state's values, `Currents` or `Voltages`, as the readings record
    them, in their order."""
    found = PoolReadings.Held()
    for device, terminals in values.items():
        found.devices.add(
            name=device, terminals=list(terminals), values=list(terminals.values())
        )
    return found


def cycled(
    times: npt.NDArray[np.float64],
    values: Mapping[str, Mapping[str, npt.NDArray[np.float64]]],
) -> PoolReadings.Cycled:
    """A period's values, of `Waveforms` or `VoltageWaveforms`, as the
    readings record them, in their order."""
    found = PoolReadings.Cycled(times=times.tolist())
    for device, terminals in values.items():
        added = found.devices.add(name=device)
        for terminal, series in terminals.items():
            added.terminals.add(name=terminal, values=series.tolist())
    return found


def currents_part(measured: Mapping[At, Measured]) -> list[PoolReadings.Reading]:
    """`prepared`'s currents as the readings record them, in its order."""
    found = []
    for at, values in measured.items():
        reading = PoolReadings.Reading(state=at.state, condition=at.condition)
        if isinstance(values, Waveforms):
            reading.cycled.CopyFrom(cycled(values.times, values.currents))
        else:
            reading.held.CopyFrom(held(values))
        found.append(reading)
    return found


def voltages_part(readings: VoltageReadings) -> list[PoolReadings.Reading]:
    """`voltages`' readings as the readings record them: its states, in
    their order, and then its periods, in theirs."""
    found = [
        PoolReadings.Reading(state=at.state, condition=at.condition, held=held(values))
        for at, values in readings.states.items()
    ]
    found += [
        PoolReadings.Reading(
            state=at.state,
            condition=at.condition,
            cycled=cycled(period.times, period.volts),
        )
        for at, period in readings.periods.items()
    ]
    return found


def _array(values: Sequence[float]) -> npt.NDArray[np.float64]:
    """A message's repeated doubles as an array."""
    return np.fromiter(values, dtype=np.float64, count=len(values))


def _failed(at: At, reading: PoolReadings.Reading) -> None:
    """Raises RuntimeError where `reading`, at `at`, is of a simulation that
    failed, in its failure's words, which no class of `FAILURES` holds, so
    that the check's action fails where it reads it, as signoff/readings.rs's
    `failed` raises it."""
    if reading.HasField("failed"):
        raise RuntimeError(
            f"{at.state} at {at.condition}: its simulation failed: {reading.failed}"
        )


def _held_values(found: PoolReadings.Held) -> dict[str, dict[str, float]]:
    return {
        device.name: dict(zip(device.terminals, device.values, strict=True))
        for device in found.devices
    }


def _cycled_values(
    found: PoolReadings.Cycled,
) -> dict[str, dict[str, npt.NDArray[np.float64]]]:
    return {
        device.name: {
            terminal.name: _array(terminal.values) for terminal in device.terminals
        }
        for device in found.devices
    }


# The pool's part of a check's readings, where a sweep or a test reads it
# in process only where the check reads it: the message's `currents` or
# `voltages` and `error`. Raises what reading the pool raises.
PoolPart = Callable[[], PoolReadings]


class Readings:
    """A check's readings (`PoolReadings`): `message`, with the pool's part
    in it, as the readings action wrote it, or, given `pool`, as a sweep or
    a test reads it in process, the pool's part from `pool` the first time
    that the check reads it."""

    def __init__(self, message: PoolReadings, pool: PoolPart | None = None) -> None:
        self.message = message
        self._pool = pool
        self._read: PoolReadings | None = message if pool is None else None

    @staticmethod
    def read(path: Path) -> Readings:
        """The readings in the file at `path`, as the action wrote them."""
        return Readings(PoolReadings.FromString(path.read_bytes()))

    @property
    def given(self) -> bool:
        """Whether the block has a spec."""
        return self.message.spec

    @property
    def states(self) -> list[str]:
        """The DC states that the spec declares, by their methods' names
        (`dc_states`)."""
        return [state.name for state in self.message.declared.states]

    @property
    def activities(self) -> list[str]:
        """The activities that the spec declares, by their methods' names
        (`activities`)."""
        return [found.name for found in self.message.declared.activities]

    @property
    def declared(self) -> list[str]:
        """What the spec declares that the check reads, for people
        (electromigration/use.py's `declared`); none without a spec."""
        return declared_names(self.states, self.activities)

    def _reason(self, field: str) -> str | None:
        declared = self.message.declared
        return getattr(declared, field) if declared.HasField(field) else None

    @property
    def no_operating_point(self) -> str | None:
        """Why the spec declares no DC state (`no_operating_point_reason`)."""
        return self._reason("no_operating_point")

    @property
    def no_activity(self) -> str | None:
        """Why the spec declares no activity (`no_activity_reason`)."""
        return self._reason("no_activity")

    @property
    def no_steering(self) -> str | None:
        """Why the spec's use holds no input above its mirror image
        (`no_steering_reason`)."""
        return self._reason("no_steering")

    @property
    def steered_states(self) -> dict[str, str | None]:
        """Each DC state, by its name, with the input that it holds above
        its mirror image (`DcState.steered`), None where it holds none."""
        return {
            state.name: state.steered if state.HasField("steered") else None
            for state in self.message.declared.states
        }

    @property
    def steered_hooks(self) -> dict[str, tuple[str, ...]]:
        """The DC states and the activities that hold inputs above their
        mirror images, by their methods' names, with those inputs
        (check.py's `_steered_hooks`)."""
        declared = self.message.declared
        return {
            **{
                state.name: (state.steered,)
                for state in declared.states
                if state.HasField("steered")
            },
            **{
                found.name: tuple(found.steered)
                for found in declared.activities
                if found.steered
            },
        }

    def conditions(self, tech: Tech, target: str) -> list[Condition]:
        """The conditions of the block's use at which the pool simulates
        its DC states and its activities, held to `tech`'s limits, the
        check's own, as `conditions_of` finds them (`held_conditions`)."""
        use = self.message.use if self.message.HasField("use") else None
        return held_conditions(use, tech, target, tech.pdk)

    @property
    def dut(self) -> Block:
        """The spec's block under test, of its circuit, as the checks read
        its devices (its package, its top module and its ports)."""
        if not self.message.HasField("dut"):
            raise ValueError("the readings have no block under test")
        return Block(self.message.dut)

    @property
    def children(self) -> Mapping[str, str]:
        """The target of the child that each level-1 instance of the block's
        own module places, by instance."""
        return dict(self.message.children)

    @property
    def child_fields(self) -> Mapping[str, str]:
        """The parent's declared child field name that each level-1 instance
        of the block's own module fills, by instance."""
        return dict(self.message.child_fields)

    def complete(self) -> PoolReadings:
        """The readings whole, the pool's part read where a sweep or a test
        reads it in process, as the action writes them where it reads the
        pool."""
        found = PoolReadings()
        found.CopyFrom(self.message)
        if self._pool is not None:
            if self._read is None:
                self._read = self._pool()
            found.MergeFrom(self._read)
        return found

    def _pool_part(self) -> PoolReadings:
        """The pool's part, read once. Raises ValueError where the action
        read no pool, as its planning planned none, and the check reads it,
        and what failed to bind or read the pool, of its class and with its
        words, as the check's reading of it raised it (`failure`); raises
        ElectromigrationError with the words of what the check reports
        (`error`)."""
        if self._read is None:
            assert self._pool is not None
            self._read = self._pool()
        if self._pool is None and not self._read.read:
            raise ValueError(
                "the check reads the pool, which its planning found nothing "
                "to simulate in"
            )
        if self._read.failure:
            failure = FAILURES.get(self._read.failure_type)
            if failure is None:
                raise ValueError(
                    f"the readings record a failure of an unknown class, "
                    f"{self._read.failure_type!r}: {self._read.failure}"
                )
            raise failure(self._read.failure)
        if self._read.error:
            raise ElectromigrationError(self._read.error)
        return self._read

    def currents(self) -> dict[At, Measured]:
        """Each DC state's currents and each activity's at each condition,
        as `prepared` gives them. Raises ElectromigrationError where it
        raised, and RuntimeError of a reading whose simulation failed
        (`_failed`)."""
        found: dict[At, Measured] = {}
        readings = self._pool_part().currents
        for index, reading in enumerate(readings):
            at = At(reading.state, reading.condition)
            values = holding(readings, index)
            _failed(at, values)
            if values.HasField("cycled"):
                found[at] = Waveforms(
                    _array(values.cycled.times), _cycled_values(values.cycled)
                )
            else:
                found[at] = _held_values(values.held)
        return found

    def voltages(self) -> VoltageReadings:
        """Each DC state's terminals' voltages and each activity's over its
        period at each condition, as `voltages` gives them. Raises
        ElectromigrationError where it raised, and RuntimeError of a reading
        whose simulation failed (`_failed`)."""
        states: dict[At, Voltages] = {}
        periods: dict[At, VoltageWaveforms] = {}
        readings = self._pool_part().voltages
        for index, reading in enumerate(readings):
            at = At(reading.state, reading.condition)
            values = holding(readings, index)
            _failed(at, values)
            if values.HasField("cycled"):
                periods[at] = VoltageWaveforms(
                    _array(values.cycled.times), _cycled_values(values.cycled)
                )
            else:
                states[at] = _held_values(values.held)
        return VoltageReadings(states, periods)
