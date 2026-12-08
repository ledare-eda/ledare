# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The readings of the checks that read the electromigration check's pool,
each check's what it reads of the pool and of the block's spec
(readings.proto's `PoolReadings`, readings.py), as the checks' fixtures and
the tests build them in process (`of_spec`), of values that they give, the
pool's part read only where the check reads it; and what each check reads
(`READERS`). The readings' program of a block's readings action,
`:<block>_<pdk>_electromigration_readings` (ledare/ledare.bzl), writes them
of the pool in Rust (`//ledare/signoff:pool_readings_rust`,
ledare/signoff/measure/pool_readings.rs), one file for each check, each
holding what the check reads, so that an edit that leaves a check's file
the same reruns nothing of the check."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, TypeVar

from ledare.child import Child
from ledare.schematic.schematic import Block
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.use import use_of
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import (
    Readings,
    VoltageReadings,
    VoltageWaveforms,
    currents_part,
    stated_conditions,
    voltages_part,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
)

T = TypeVar("T")
V = TypeVar("V")


@dataclass(frozen=True)
class Reads:
    """What a check reads of the pool and of the spec, beside what the spec
    declares and the conditions of its use: the currents (`currents`), the
    terminals' voltages (`voltages`), either of the DC states alone or of
    the activities' periods too (`periods`); the channels of its own pool
    (`channels`); the spec's block under test (`dut`); which states and
    activities hold an input above its mirror image, and why none does
    (`steering`); and the children of a parent (`children`)."""

    currents: bool
    voltages: bool
    periods: bool = True
    channels: bool = False
    dut: bool = False
    steering: bool = False
    children: bool = False


# Each check that reads the pool, by its key in ledare.bzl's `_POOL_CHECKS`,
# with what it reads.
READERS: Mapping[str, Reads] = {
    "diode_bias": Reads(currents=False, voltages=True, dut=True),
    "electromigration": Reads(
        currents=True, voltages=False, steering=True, children=True
    ),
    "high_voltage_wells": Reads(currents=False, voltages=True, dut=True, children=True),
    # Each DC state's currents and voltages, and each activity's channels
    # of the check's own pool (ledare/signoff/measure/channels_plan.rs).
    "hot_carriers": Reads(
        currents=True,
        voltages=True,
        periods=False,
        channels=True,
        dut=True,
        children=True,
    ),
    # The DC states' currents alone, as the poly checks hold no activity's
    # (poly_currents.rs's `measure_target`).
    "narrow_poly": Reads(currents=True, voltages=False, periods=False, children=True),
    "poly_currents": Reads(currents=True, voltages=False, periods=False, children=True),
    "preferred_resistor_currents": Reads(
        currents=True, voltages=False, dut=True, children=True
    ),
    "resistor_currents": Reads(currents=True, voltages=False, dut=True, children=True),
    "voltages": Reads(currents=False, voltages=True, dut=True, children=True),
}


def _reads(check: str) -> Reads:
    found = READERS.get(check)
    if found is None:
        raise ValueError(
            f"{check} is no check that reads the pool (its checks: "
            f"{', '.join(READERS)})"
        )
    return found


def declared_part(
    spec_class: type[Spec[Any, Any]], steering: bool
) -> PoolReadings.Declared:
    """What `spec_class` declares and refuses of what a check reads, with
    its steered states where the check reads them (`steering`)."""
    found = PoolReadings.Declared()
    for state in dc_states(spec_class):
        added = found.states.add(name=state.name)
        if steering and state.steered is not None:
            added.steered = state.steered
    for activity in activities(spec_class):
        found.activities.add(
            name=activity.name, steered=activity.steered if steering else ()
        )
    for field, reason in (
        ("no_operating_point", no_operating_point_reason(spec_class)),
        ("no_activity", no_activity_reason(spec_class)),
        ("no_steering", no_steering_reason(spec_class) if steering else None),
    ):
        if reason is not None:
            setattr(found, field, reason)
    return found


def children_of(
    dut: Block, children: Sequence[Child]
) -> tuple[dict[str, str], dict[str, str]]:
    """The target and declared field name of the child of `children` that
    each level-1 instance of `dut`'s own module places, by instance: matched
    by `dut.child_fields[instance]` when declared (and verified against the
    placed block's generator and parameters), so two fields sharing one
    generator and parameters map to their own distinct targets and fields."""
    targets: dict[str, str] = {}
    fields: dict[str, str] = {}
    child_fields = dut.child_fields
    for instance, placed in dut.blocks.items():
        origin = placed.origin
        if origin is None:
            continue
        declared = child_fields.get(instance)
        if declared is not None:
            child = next(
                (
                    c
                    for c in children
                    if c.field == declared
                    and c.generator is origin.generator
                    and c.parameters == origin.parameters
                ),
                None,
            )
        else:
            child = next(
                (
                    c
                    for c in children
                    if c.generator is origin.generator
                    and c.parameters == origin.parameters
                ),
                None,
            )
        if child is not None:
            targets[instance] = child.target
            fields[instance] = child.field
    return targets, fields


def base(
    spec: Spec[Any, Any] | None,
    target: str,
    pdk: str,
    check: str,
    children: Sequence[Child] = (),
) -> PoolReadings:
    """`check`'s readings of `spec`, `target`'s on `pdk` (None for a block
    without one), but the pool's part: what the spec declares and refuses,
    the conditions of its use apart from the PDK's limits (`use_of`), and,
    where the check reads them, the block under test and its children's
    targets, of `children`; and the readings' kind, `check`, but of the hot
    carrier check, whose own readings (`HotCarriersReadings`) state it
    (`of_spec`), as the readings action writes them."""
    reads = _reads(check)
    found = PoolReadings(spec=spec is not None, kind="" if reads.channels else check)
    if spec is None:
        return found
    found.declared.CopyFrom(declared_part(type(spec), reads.steering))
    use = use_of(spec, target, pdk)
    if use is not None:
        found.use.CopyFrom(use)
    if reads.dut:
        found.dut.CopyFrom(spec.dut.package)
    if reads.children:
        targets, fields = children_of(spec.dut, children)
        found.children.update(targets)
        found.child_fields.update(fields)
    return found


def _kept(
    found: PoolReadings,
    reads: Reads,
    currents: Callable[[], Mapping[At, Measured]],
    held: Callable[[], VoltageReadings],
) -> None:
    """Records in `found` the currents that `currents` gives and the
    voltages that `held` gives, those that `reads` reads, of the DC states
    alone where it reads no periods."""
    if reads.currents:
        measured = currents()
        if not reads.periods:
            measured = {
                at: values
                for at, values in measured.items()
                if not isinstance(values, Waveforms)
            }
        found.currents.extend(
            currents_part(
                {
                    at: (
                        Waveforms(values.times, by_name(values.currents))
                        if isinstance(values, Waveforms)
                        else by_name(values)
                    )
                    for at, values in measured.items()
                }
            )
        )
    if reads.voltages:
        terminals = held()
        found.voltages.extend(
            voltages_part(
                VoltageReadings(
                    {at: by_name(state) for at, state in terminals.states.items()},
                    {
                        at: VoltageWaveforms(period.times, by_name(period.volts))
                        for at, period in terminals.periods.items()
                    }
                    if reads.periods
                    else {},
                )
            )
        )


def by_name(values: Mapping[str, Mapping[str, V]]) -> dict[str, dict[str, V]]:
    """`values`, of each device of the block, by its name and then its
    terminal's, each sorted by name, as the readings record them: the pool's
    results give them of protobuf's maps (electromigration/simulation.proto's
    `currents` and `voltages`, channels.proto's `channels`), whose order is
    protobuf's in each process, and a block's readings must be the same
    bytes of the same pool in every process, as an action's key holds them.
    A check looks each value up by its names, so that the order is the
    readings' alone."""
    return {
        device: {
            terminal: values[device][terminal] for terminal in sorted(values[device])
        }
        for device in sorted(values)
    }


# What a check reads of the pool at the conditions that it gives, as a
# fixture or a test makes them up: the currents, the voltages, or the
# channels of the hot carrier check's own pool.
CurrentsRead = Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]]
VoltagesRead = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]
ChannelsRead = Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Channels]]


def of_spec(
    spec: Spec[Any, Any] | None,
    target: str,
    pdk: str,
    check: str,
    currents: CurrentsRead | None = None,
    voltages: VoltagesRead | None = None,
    channels: ChannelsRead | None = None,
    children: Sequence[Child] = (),
) -> Readings:
    """`check`'s readings of `spec`, `target`'s on `pdk`, in process, as a
    sweep and a test build them: what `base` gives, and the pool's part
    the first time that the check reads it, of what `currents`, `voltages`
    and `channels`, those that the check reads, give at the conditions of
    the use, what reading them raises raised where the check reads them,
    as the check raised it when it read them itself."""
    reads = _reads(check)
    found = base(spec, target, pdk, check, children)
    given = {"currents": currents, "voltages": voltages, "channels": channels}
    missing = [
        name for name, read in given.items() if getattr(reads, name) and not read
    ]
    if missing:
        raise ValueError(
            f"the {check} check reads the {' and the '.join(missing)}, which "
            "aren't given"
        )

    def conditions() -> list[Condition]:
        assert spec is not None and found.HasField("use")
        return stated_conditions(found.use, spec.pdk)

    def part() -> PoolReadings:
        assert spec is not None
        at = conditions()
        kept = PoolReadings(read=True)
        _kept(
            kept,
            reads,
            lambda: _given(currents)(spec, at),
            lambda: _given(voltages)(spec, at),
        )
        return kept

    if not reads.channels:
        return Readings(found, part)

    def of_channels() -> Mapping[At, Channels]:
        assert spec is not None
        return _given(channels)(spec, conditions())

    return ChannelReadings(
        HotCarriersReadings(pool=found, kind=check), part, of_channels
    )


def _given(read: T | None) -> T:
    """`read`, which the check reads, as `of_spec` found it given."""
    assert read is not None
    return read
