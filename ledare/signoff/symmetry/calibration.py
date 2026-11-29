# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Plan symmetry calibration once, measure serial batches, then check coverage.

The final symmetry test consumes all samples before computing each original
standard deviation. SKY130's model-loading sessions never span actions.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import sys
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path

from ledare.circuit import circuit_pb2, devices
from ledare.pdk import estimate_part_pb2
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block
from ledare.signoff.symmetry import (
    calibration_pb2,
    mirror,
    operating_point,
    symmetry_program,
)
from ledare.signoff.symmetry.symmetry_readings import (
    Calibration,
    operating_of,
    units_of,
)
from ledare.sim.mismatch import Estimated
from ledare.sim.simulator import Op
from ledare.spec import preparation
from ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ledare.spec.conditions import nominal
from ledare.spec.spec import Spec, sigma, typical_state


def identity(pdk: pdk_lib.Pdk, package: circuit_pb2.Package, spice: str) -> bytes:
    """Bind a plan to the PDK, laid-out circuit and extracted netlist."""
    digest = hashlib.sha256()
    for data in (
        pdk.descriptor.SerializeToString(deterministic=True),
        package.SerializeToString(deterministic=True),
        spice.encode(),
    ):
        digest.update(len(data).to_bytes(8, "big"))
        digest.update(data)
    return digest.digest()


def plan(
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
    spec: Spec | None,
    samples: int = operating_point.SAMPLES,
    currents: dict[str, dict[str, float]] | None = None,
    voltages: dict[str, dict[str, float]] | None = None,
    *,
    estimated: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> calibration_pb2.CalibrationPlan:
    """Find exactly the units and bias currents the original comparison
    uses: of MOSFETs at the typical DC state, and of resistors and
    capacitors, whose samples deal `estimated`, Ledare's estimates of a
    mismatch, but those that the block declines, by its own figures where
    it gives them (`operating_point.passive_units`)."""
    if samples < 2:
        raise ValueError("calibration needs at least two samples")
    result = calibration_pb2.CalibrationPlan(
        identity_digest=identity(pdk, package, spice), samples=samples
    )
    state = (
        typical_state(type(spec))
        if spec is not None and mirror.needs_operating_point(package)
        else None
    )
    if spec is not None and state is not None:
        (condition,) = nominal.resolve(pdk)
        bench = state.testbench(spec, condition)
        result.has_operating_point = True
        if currents is None:
            currents, voltages = operating_point.device_state(
                bench, spec.dut, condition
            )
        for device, terminals in currents.items():
            result.currents[device].amperes.update(terminals)
        for device, terminals in (voltages or {}).items():
            result.voltages[device].volts.update(terminals)
    elif not mirror.needs_units(package):
        return result
    seen: set[tuple[bytes, float]] = set()
    passives: set[bytes] = set()

    def request(unit: circuit_pb2.Mosfet, amperes: float) -> float:
        key = unit.SerializeToString(deterministic=True), amperes
        if key not in seen:
            result.calibrations.add(unit=unit, amperes=amperes)
            seen.add(key)
        # Request selection depends on currents and connectivity, never on
        # sigma. These provisional comparisons are discarded, not checked.
        return 1.0

    def request_units(unit: circuit_pb2.Device) -> mirror.PassiveUnit:
        key = unit.SerializeToString(deterministic=True)
        if key not in passives:
            cell = getattr(unit, devices.kind(unit)).cell
            result.calibrations.add(
                passive=unit,
                resting=operating_point.resting(
                    pdk, cell, estimated, declined, overrides
                ),
            )
            passives.add(key)
        return mirror.PassiveUnit(1.0, 1.0)

    # The check's program, its matched groups' comparison alone (`--plan`),
    # its calibration asked of `request` and `request_units`, one call for
    # each request, in the order that the crate's comparison asks them: the
    # requests that the report's comparison will ask for, and no other
    # (Decided 16). What the pairs' comparison refuses is the report's, as
    # it was when the planner compared the groups in Python.
    symmetry_program.planned(
        pdk,
        spice,
        package,
        mirror.OperatingPoint(currents or {}, request, voltages or {})
        if result.has_operating_point
        else None,
        spec_class=type(spec) if spec is not None else None,
        units=request_units,
    )
    return result


def _digest(plan: calibration_pb2.CalibrationPlan) -> bytes:
    return hashlib.sha256(plan.SerializeToString(deterministic=True)).digest()


def batch(
    plan: calibration_pb2.CalibrationPlan,
    pdk: pdk_lib.Pdk,
    index: int,
    count: int,
    estimated: Sequence[Estimated] = (),
) -> calibration_pb2.CalibrationBatch:
    """Measure only this action's complete simulator sessions, serially,
    the units of resistors and capacitors dealing `estimated`."""
    if count < 1 or not 0 <= index < count or plan.samples < 2:
        raise ValueError("invalid calibration batch coordinates or sample count")
    result = calibration_pb2.CalibrationBatch(
        plan_digest=_digest(plan), batch_index=index, batch_count=count
    )
    (condition,) = nominal.resolve(pdk)
    condition = operating_point.calibration_condition(condition)
    session_size = condition._session_size
    sessions = (plan.samples + session_size - 1) // session_size
    benches = {}
    for group in range(index, len(plan.calibrations) * sessions, count):
        calibration_index, session = divmod(group, sessions)
        calibration = plan.calibrations[calibration_index]
        passive = calibration.HasField("passive")
        if calibration_index not in benches and not passive:
            benches[calibration_index] = operating_point.unit_bench(
                calibration.unit, calibration.amperes
            )
        # Construct just this session; retain the original one-based seeds.
        for number in range(
            session * session_size + 1,
            min((session + 1) * session_size, plan.samples) + 1,
        ):
            sample = replace(condition, sample=number, mismatch=True, process=False)
            if passive:
                relative, value = operating_point.passive_difference(
                    replace(sample, estimated=tuple(estimated)), calibration.passive
                )
                result.differences.add(
                    calibration_index=calibration_index,
                    sample=number,
                    relative=relative,
                    value=value,
                )
                continue
            volts = operating_point.unit_difference(sample, benches[calibration_index])
            result.differences.add(
                calibration_index=calibration_index, sample=number, volts=volts
            )
    return result


@dataclass(frozen=True)
class Calibrated:
    """What the symmetry test compares the groups with: the typical DC
    state, with its MOSFET units' spreads, None where it isn't measured,
    and the spreads of resistors' and capacitors' units."""

    operating: mirror.OperatingPoint | None
    units: Callable[[circuit_pb2.Device], mirror.PassiveUnit]


def collect(
    plan: calibration_pb2.CalibrationPlan,
    batches: Sequence[calibration_pb2.CalibrationBatch],
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
) -> Calibrated:
    """Validate complete ownership and reduce the original ordered
    populations (`reduce`), as the symmetry test compares the groups with
    them (symmetry_readings.py's `operating_of` and `units_of`)."""
    found = reduce(plan, batches, pdk, package, spice)
    return Calibrated(operating_of(found), units_of(found))


def reduce(
    plan: calibration_pb2.CalibrationPlan,
    batches: Sequence[calibration_pb2.CalibrationBatch],
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
) -> Calibration:
    """Validate complete ownership and reduce the original ordered
    populations to each MOSFET unit's and passive unit's spread, beside the
    plan's operating point, as the symmetry check's readings record them."""
    if plan.identity_digest != identity(pdk, package, spice):
        raise ValueError("calibration plan belongs to another circuit or PDK")
    if plan.samples < 2 or not batches or batches[0].batch_count < 1:
        raise ValueError("invalid calibration plan or missing batches")
    count = batches[0].batch_count
    digest = _digest(plan)
    session_size = operating_point.calibration_condition(
        next(iter(nominal.resolve(pdk)))
    )._session_size
    sessions = (plan.samples + session_size - 1) // session_size
    seen: set[int] = set()
    values: dict[tuple[int, int], calibration_pb2.CalibrationBatch.Difference] = {}
    for measured in batches:
        if measured.plan_digest != digest:
            raise ValueError("calibration batch belongs to another plan")
        if measured.batch_count != count or not 0 <= measured.batch_index < count:
            raise ValueError("inconsistent calibration batch coordinates")
        if measured.batch_index in seen:
            raise ValueError("duplicate calibration batch")
        seen.add(measured.batch_index)
        for difference in measured.differences:
            key = difference.calibration_index, difference.sample
            if not (
                0 <= key[0] < len(plan.calibrations) and 1 <= key[1] <= plan.samples
            ):
                raise ValueError("unexpected calibration sample")
            owner = (key[0] * sessions + (key[1] - 1) // session_size) % count
            if owner != measured.batch_index or key in values:
                raise ValueError("duplicate or misassigned calibration sample")
            values[key] = difference
    if seen != set(range(count)):
        raise ValueError("missing calibration batches")
    if len(values) != len(plan.calibrations) * plan.samples:
        raise ValueError("missing calibration samples")
    mosfets = [item for item in plan.calibrations if not item.HasField("passive")]
    if not plan.has_operating_point and (plan.currents or mosfets):
        raise ValueError("calibration data without an operating point")
    # The lower bound of each spread, so that a high draw doesn't loosen
    # the limits (`mirror.OperatingPoint.unit_sigma`, `mirror.PassiveUnit`).
    sigmas: dict[tuple[bytes, float], float] = {}
    units: dict[bytes, mirror.PassiveUnit] = {}
    for index, item in enumerate(plan.calibrations):
        population = [values[index, sample] for sample in range(1, plan.samples + 1)]
        if item.HasField("passive"):
            units[item.passive.SerializeToString(deterministic=True)] = (
                mirror.PassiveUnit(
                    sigma(
                        [Quantity(value=d.relative, unit="1") for d in population]
                    ).lower,
                    sum(d.value for d in population) / len(population),
                    item.resting,
                )
            )
        else:
            key = item.unit.SerializeToString(deterministic=True), item.amperes
            sigmas[key] = sigma(
                [Quantity(value=d.volts, unit="V") for d in population]
            ).lower

    return Calibration(
        plan.has_operating_point,
        {
            device: dict(terminals.amperes)
            for device, terminals in plan.currents.items()
        },
        {device: dict(terminals.volts) for device, terminals in plan.voltages.items()},
        sigmas,
        units,
    )


class _CalibrationBench(Bench):
    """The symmetry test's calibration: the typical DC state, where `bench`
    is the spec's testbench of it, then the units that the comparison asks
    for; or, where `bench` is None, the units of resistors and capacitors
    alone."""

    def __init__(
        self,
        pdk: pdk_lib.Pdk,
        spec: Spec | None,
        package: circuit_pb2.Package,
        spice: str,
        bench: Block | None,
        estimated: Sequence[estimate_part_pb2.EstimatePart] = (),
        declined: Collection[str] = (),
        overrides: Mapping[str, float] = {},
    ) -> None:
        self.pdk = pdk
        self.spec = spec
        self.package = package
        self.spice = spice
        self.bench = bench
        self.estimated = tuple(estimated)
        self.declined = tuple(sorted(declined))
        self.overrides = dict(overrides)
        self.condition = next(iter(nominal.resolve(pdk)))

    def _plan(
        self,
        currents: dict[str, dict[str, float]] | None = None,
        voltages: dict[str, dict[str, float]] | None = None,
    ) -> Step | Done:
        planned = plan(
            self.pdk,
            self.package,
            self.spice,
            self.spec,
            currents=currents,
            voltages=voltages,
            estimated=self.estimated,
            declined=self.declined,
            overrides=self.overrides,
        )
        dealing = estimates_lib.dealt(
            self.pdk, self.estimated, self.declined, self.overrides
        )
        simulations = []
        condition = operating_point.calibration_condition(self.condition)
        for item in planned.calibrations:
            for sample in range(1, planned.samples + 1):
                at = replace(condition, sample=sample, mismatch=True)
                if item.HasField("passive"):
                    simulations.append(
                        Simulation(
                            operating_point.passive_bench(item.passive),
                            replace(at, estimated=dealing),
                            operating_point.passive_analyses(item.passive),
                        )
                    )
                else:
                    simulations.append(
                        Simulation(
                            operating_point.unit_bench(item.unit, item.amperes),
                            at,
                            (Op(),),
                        )
                    )
        next_state = calibration_pb2.CalibrationState(phase=2, plan=planned)
        if not simulations:
            next_state.batch.CopyFrom(
                calibration_pb2.CalibrationBatch(
                    plan_digest=_digest(planned), batch_count=1
                )
            )
            return Done(state=next_state)
        return Step(simulations=tuple(simulations), state=next_state)

    def _start(self) -> Step:
        if self.bench is None:
            # The units alone, which `catalog` found that there are.
            planned = self._plan()
            assert isinstance(planned, Step), "the comparison asks for units"
            return planned
        assert self.spec is not None, "a DC state is the spec's"
        return Step(
            simulations=(
                Simulation(
                    self.bench,
                    self.condition,
                    (Op(),),
                    operating_point.current_probes(self.bench, self.spec.dut),
                ),
            ),
            state=calibration_pb2.CalibrationState(),
        )

    def _advance(self, data: MeasurementData) -> Step | Done:
        state = data.state_as(calibration_pb2.CalibrationState)
        if state.phase == 0:
            assert self.bench is not None and self.spec is not None
            held = operating_point.held_devices(
                self.bench, self.spec.dut, data.sessions[0][0]
            )
            return Step(
                simulations=(Simulation(held, self.condition, (Op(),)),),
                state=calibration_pb2.CalibrationState(phase=1),
            )
        if state.phase == 1:
            assert self.bench is not None and self.spec is not None
            result = data.sessions[0][0]
            return self._plan(
                operating_point.read_currents(self.bench, self.spec.dut, result),
                operating_point.read_voltages(self.bench, self.spec.dut, result),
            )
        if state.phase != 2:
            raise ValueError("unknown calibration workflow phase")
        planned = state.plan
        if len(data.sessions) != len(planned.calibrations) * planned.samples:
            raise ValueError("incomplete calibration waveform population")
        measured = calibration_pb2.CalibrationBatch(
            plan_digest=_digest(planned), batch_count=1
        )
        for index, session in enumerate(data.sessions):
            (point,) = session
            group, sample = divmod(index, planned.samples)
            item = planned.calibrations[group]
            if item.HasField("passive"):
                first, second = operating_point.passive_values(item.passive, point)
                measured.differences.add(
                    calibration_index=group,
                    sample=sample + 1,
                    relative=first / second - 1,
                    value=(first + second) / 2,
                )
                continue
            measured.differences.add(
                calibration_index=group,
                sample=sample + 1,
                volts=point.scalar_v("g1") - point.scalar_v("g2"),
            )
        return Done(
            state=calibration_pb2.CalibrationState(
                phase=3, plan=planned, batch=measured
            )
        )

    @measurement(
        prepare=_start,
        advance=_advance,
        max_stages=3,
        result=calibration_pb2.CalibrationState,
    )
    def calibrated(self, data: MeasurementData) -> calibration_pb2.CalibrationState:
        """The calibration's plan and its every sample, as its last stage
        left them, which `collected` reduces."""
        return data.state_as(calibration_pb2.CalibrationState)


def collected(
    found: calibration_pb2.CalibrationState,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
) -> Calibrated:
    """What the calibration's measurement gives, `found`, of the circuit
    `package` laid out on `pdk` and extracted as `spice`, reduced to what
    the symmetry test compares the groups with (`collect`)."""
    return collect(found.plan, [found.batch], pdk, package, spice)


def reduced(
    found: calibration_pb2.CalibrationState,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
) -> Calibration:
    """What the calibration's measurement gives, `found`, reduced as the
    symmetry check's readings record it (`reduce`)."""
    return reduce(found.plan, [found.batch], pdk, package, spice)


def catalog(
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
    spec: Spec | None,
    *,
    estimated: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> preparation.Catalog:
    """The symmetry test's calibration as a pool's catalog: of the typical
    DC state that `spec` declares, where a group asks for the drops, and of
    the units of resistors and capacitors, whose samples deal `estimated`
    as the block takes them; empty where it needs neither."""
    state = (
        typical_state(type(spec))
        if spec is not None and mirror.needs_operating_point(package)
        else None
    )
    alone = spec is None or state is None
    if alone and not (
        mirror.needs_units(package)
        and plan(
            pdk,
            package,
            spice,
            spec,
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        ).calibrations
    ):
        # Neither a DC state nor units of resistors or capacitors to
        # measure: without a DC state, only a capacitor's coupling asks for
        # them.
        result = preparation.Catalog.empty()
    else:
        bench = (
            state.testbench(spec, next(iter(nominal.resolve(pdk))))
            if spec is not None and state is not None
            else None
        )
        result = preparation.Catalog.for_bench(
            use(
                _CalibrationBench(
                    pdk, spec, package, spice, bench, estimated, declined, overrides
                ),
                _CalibrationBench.calibrated.call(),
            )
        )
    result.identity = hashlib.sha256(
        bytes.fromhex(result.identity) + identity(pdk, package, spice)
    ).hexdigest()
    return result


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--plan", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--index", required=True, type=int)
    parser.add_argument("--count", required=True, type=int)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("calibration actions must use one worker")
    planned = calibration_pb2.CalibrationPlan.FromString(Path(args.plan).read_bytes())
    measured = batch(planned, pdk_lib.load(args.pdk), args.index, args.count)
    Path(args.out).write_bytes(measured.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
