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

import numpy as np

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import calibration_pb2, eda, mirror, operating_point
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec.conditions import nominal
from ic.ledare.spec.spec import Spec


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
) -> calibration_pb2.CalibrationPlan:
    """Find exactly the units and bias currents the original comparison uses."""
    if samples < 2:
        raise ValueError("calibration needs at least two samples")
    result = calibration_pb2.CalibrationPlan(
        identity_digest=identity(pdk, package, spice), samples=samples
    )
    if spec is None or not mirror.needs_operating_point(package):
        return result
    (condition,) = nominal.resolve(pdk)
    bench = spec.operating_point(condition)
    if bench is None:
        return result
    result.has_operating_point = True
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
    sigmas = {
        (item.unit.SerializeToString(deterministic=True), item.amperes): float(
            np.std(
                [values[index, sample] for sample in range(1, plan.samples + 1)], ddof=1
            )
        )
        for index, item in enumerate(plan.calibrations)
    }

    def sigma(unit: circuit_pb2.Mosfet, amperes: float) -> float:
        return sigmas[unit.SerializeToString(deterministic=True), amperes]

    return mirror.OperatingPoint(
        {
            device: dict(terminals.amperes)
            for device, terminals in plan.currents.items()
        },
        sigma,
    )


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
