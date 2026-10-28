"""Plan symmetry calibration once, measure serial batches, then check coverage.

The final symmetry test consumes all samples before computing each original
standard deviation. SKY130's model-loading sessions never span actions.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import sys
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import calibration_pb2, eda, mirror, operating_point
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import preparation
from ic.ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ic.ledare.spec.conditions import nominal
from ic.ledare.spec.spec import Spec, sigma, typical_state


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
) -> calibration_pb2.CalibrationPlan:
    """Find exactly the units and bias currents the original comparison uses."""
    if samples < 2:
        raise ValueError("calibration needs at least two samples")
    result = calibration_pb2.CalibrationPlan(
        identity_digest=identity(pdk, package, spice), samples=samples
    )
    if spec is None or not mirror.needs_operating_point(package):
        return result
    state = typical_state(type(spec))
    if state is None:
        return result
    (condition,) = nominal.resolve(pdk)
    bench = state.testbench(spec, condition)
    result.has_operating_point = True
    if currents is None:
        currents = operating_point.device_currents(bench, spec.dut, condition)
    for device, terminals in currents.items():
        result.currents[device].amperes.update(terminals)
    seen: set[tuple[bytes, float]] = set()

    def request(unit: circuit_pb2.Mosfet, amperes: float) -> float:
        key = unit.SerializeToString(deterministic=True), amperes
        if key not in seen:
            result.calibrations.add(unit=unit, amperes=amperes)
            seen.add(key)
        # Request selection depends on currents and connectivity, never on
        # sigma. These provisional comparisons are discarded, not checked.
        return 1.0

    mirror.compare_groups(
        spice,
        package,
        eda.extracted_cells(pdk),
        mirror.OperatingPoint(currents, request),
        without=operating_point.unchecked_drops(type(spec)),
    )
    return result


def _digest(plan: calibration_pb2.CalibrationPlan) -> bytes:
    return hashlib.sha256(plan.SerializeToString(deterministic=True)).digest()


def batch(
    plan: calibration_pb2.CalibrationPlan, pdk: pdk_lib.Pdk, index: int, count: int
) -> calibration_pb2.CalibrationBatch:
    """Measure only this action's complete simulator sessions, serially."""
    if count < 1 or not 0 <= index < count or plan.samples < 2:
        raise ValueError("invalid calibration batch coordinates or sample count")
    result = calibration_pb2.CalibrationBatch(
        plan_digest=_digest(plan), batch_index=index, batch_count=count
    )
    session_size = pdk.descriptor.simulation.monte_carlo_session or 1
    sessions = (plan.samples + session_size - 1) // session_size
    (condition,) = nominal.resolve(pdk)
    benches = {}
    for group in range(index, len(plan.calibrations) * sessions, count):
        calibration_index, session = divmod(group, sessions)
        calibration = plan.calibrations[calibration_index]
        if calibration_index not in benches:
            benches[calibration_index] = operating_point.unit_bench(
                calibration.unit, calibration.amperes
            )
        # Construct just this session; retain the original one-based seeds.
        for number in range(
            session * session_size + 1,
            min((session + 1) * session_size, plan.samples) + 1,
        ):
            sample = replace(condition, sample=number, mismatch=True, process=False)
            volts = operating_point.unit_difference(sample, benches[calibration_index])
            result.differences.add(
                calibration_index=calibration_index, sample=number, volts=volts
            )
    return result


def collect(
    plan: calibration_pb2.CalibrationPlan,
    batches: Sequence[calibration_pb2.CalibrationBatch],
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spice: str,
) -> mirror.OperatingPoint | None:
    """Validate complete ownership and reduce the original ordered populations."""
    if plan.identity_digest != identity(pdk, package, spice):
        raise ValueError("calibration plan belongs to another circuit or PDK")
    if plan.samples < 2 or not batches or batches[0].batch_count < 1:
        raise ValueError("invalid calibration plan or missing batches")
    count = batches[0].batch_count
    digest = _digest(plan)
    session_size = pdk.descriptor.simulation.monte_carlo_session or 1
    sessions = (plan.samples + session_size - 1) // session_size
    seen: set[int] = set()
    values: dict[tuple[int, int], float] = {}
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
            values[key] = difference.volts
    if seen != set(range(count)):
        raise ValueError("missing calibration batches")
    if len(values) != len(plan.calibrations) * plan.samples:
        raise ValueError("missing calibration samples")
    if not plan.has_operating_point:
        if plan.currents or plan.calibrations:
            raise ValueError("calibration data without an operating point")
        return None
    # The lower bound of each spread, so that a high draw doesn't loosen
    # the drops' limit (`mirror.OperatingPoint.unit_sigma`).
    sigmas = {
        (item.unit.SerializeToString(deterministic=True), item.amperes): sigma(
            [values[index, sample] for sample in range(1, plan.samples + 1)]
        ).lower
        for index, item in enumerate(plan.calibrations)
    }

    def lower(unit: circuit_pb2.Mosfet, amperes: float) -> float:
        return sigmas[unit.SerializeToString(deterministic=True), amperes]

    return mirror.OperatingPoint(
        {
            device: dict(terminals.amperes)
            for device, terminals in plan.currents.items()
        },
        lower,
    )


class _CalibrationBench(Bench):
    def __init__(
        self, spec: Spec, package: circuit_pb2.Package, spice: str, bench: Block
    ) -> None:
        self.spec = spec
        self.package = package
        self.spice = spice
        self.bench = bench
        self.condition = next(iter(nominal.resolve(spec.pdk)))

    def _start(self) -> Step:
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
            held = operating_point.held_devices(
                self.bench, self.spec.dut, data.sessions[0][0]
            )
            return Step(
                simulations=(Simulation(held, self.condition, (Op(),)),),
                state=calibration_pb2.CalibrationState(phase=1),
            )
        if state.phase == 1:
            currents = operating_point.read_currents(
                self.bench, self.spec.dut, data.sessions[0][0]
            )
            planned = plan(
                self.spec.pdk, self.package, self.spice, self.spec, currents=currents
            )
            units = [
                operating_point.unit_bench(item.unit, item.amperes)
                for item in planned.calibrations
            ]
            simulations = tuple(
                Simulation(
                    unit,
                    replace(self.condition, sample=sample, mismatch=True),
                    (Op(),),
                )
                for unit in units
                for sample in range(1, planned.samples + 1)
            )
            next_state = calibration_pb2.CalibrationState(phase=2, plan=planned)
            if not simulations:
                next_state.batch.CopyFrom(
                    calibration_pb2.CalibrationBatch(
                        plan_digest=_digest(planned), batch_count=1
                    )
                )
                return Done(state=next_state)
            return Step(simulations=simulations, state=next_state)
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

    @measurement(prepare=_start, advance=_advance, max_stages=3)
    def operating_point(self, data: MeasurementData) -> mirror.OperatingPoint:
        state = data.state_as(calibration_pb2.CalibrationState)
        result = collect(
            state.plan, [state.batch], self.spec.pdk, self.package, self.spice
        )
        assert result is not None
        return result


def catalog(
    pdk: pdk_lib.Pdk, package: circuit_pb2.Package, spice: str, spec: Spec | None
) -> preparation.Catalog:
    state = (
        typical_state(type(spec))
        if spec is not None and mirror.needs_operating_point(package)
        else None
    )
    if spec is None or state is None:
        result = preparation.Catalog.empty()
    else:
        bench = state.testbench(spec, next(iter(nominal.resolve(pdk))))
        result = preparation.Catalog.for_bench(
            use(
                _CalibrationBench(spec, package, spice, bench),
                _CalibrationBench.operating_point.call(),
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
