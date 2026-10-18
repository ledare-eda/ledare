"""Plan, execute and validate declared measurement batches.

There is no cross-action coordination: each action knows its portion of the
plan, writes a protobuf, and the final spec test validates all portions before
checking the original statistic. Simulator sessions stay within one action.
"""

from __future__ import annotations

import contextvars
import hashlib
from collections.abc import Sequence

from ic.ledare.spec import measurement_pb2, spec_report_pb2
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition


def measure(
    spec: spec_lib.Spec,
    plan: spec_lib.MonteCarlo | spec_lib.Gradients,
    condition: Condition,
) -> spec_lib.MeasurementValue:
    """Measure without allowing expectations to disappear into build outputs."""

    def run() -> spec_lib.MeasurementValue:
        recording = spec_lib.record(plan.measure, condition)
        value = spec_lib.measurement_value(getattr(spec, plan.measure)(condition))
        if recording.measurements:
            raise ValueError("record expectations in the check, not the measurement")
        return value

    return contextvars.copy_context().run(run)


class MeasurementRun:
    """One method's measurements at every declared outer condition."""

    def __init__(
        self, spec: spec_lib.Spec, report: spec_report_pb2.SpecReport, test: str
    ) -> None:
        method = getattr(type(spec), test, None)
        plan = spec_lib.measurements_of(method)
        declared = spec_lib.conditions_of(method)
        if plan is None or declared is None:
            raise ValueError(f"{test} must declare @spec(measurements=...)")
        if not callable(getattr(spec, plan.measure, None)):
            raise ValueError(f"{type(spec).__name__} has no measurement {plan.measure}")
        self.spec = spec
        self.plan = plan
        self.conditions = list(declared.resolve(spec.pdk))
        if not self.conditions:
            raise ValueError(f"{test} has no conditions")
        identity = spec_report_pb2.SpecReport(
            block=report.block,
            pdk=report.pdk,
            module=report.module,
            netlist=report.netlist,
            lvs=report.lvs if report.HasField("lvs") else None,
        )
        if isinstance(plan, spec_lib.MonteCarlo):
            description = measurement_pb2.MonteCarloPlan(
                identity=identity,
                test=test,
                measure=plan.measure,
                samples=plan.samples,
                mismatch=plan.mismatch,
                process=plan.process,
                conditions=[condition.proto() for condition in self.conditions],
            ).SerializeToString(deterministic=True)
            self._session_size = spec.pdk.descriptor.simulation.monte_carlo_session or 1
        else:
            description = b"gradients\0" + measurement_pb2.GradientPlan(
                identity=identity,
                test=test,
                measure=plan.measure,
                conditions=[condition.proto() for condition in self.conditions],
                threshold_gradient=spec_lib.THRESHOLD_GRADIENT,
                current_factor_gradient=spec_lib.CURRENT_FACTOR_GRADIENT,
            ).SerializeToString(deterministic=True)
            self._session_size = 1
        self.digest = hashlib.sha256(description).digest()
        self._sessions_per_condition = (
            plan.samples + self._session_size - 1
        ) // self._session_size

    def _batch(self, condition_index: int, sample: int, count: int) -> int:
        session = (sample - 1) // self._session_size
        return (condition_index * self._sessions_per_condition + session) % count

    def batch(self, index: int, count: int) -> measurement_pb2.MeasurementBatch:
        """Compute this batch serially, with the original sample seeds."""
        if count < 1 or not 0 <= index < count:
            raise ValueError("invalid measurement batch coordinates")
        batch = measurement_pb2.MeasurementBatch(
            plan_digest=self.digest, batch_index=index, batch_count=count
        )
        groups = len(self.conditions) * self._sessions_per_condition
        for group in range(index, groups, count):
            condition_index, session = divmod(group, self._sessions_per_condition)
            start = session * self._session_size + 1
            end = min(start + self._session_size, self.plan.samples + 1)
            for number in range(start, end):
                sample = self.plan.condition(self.conditions[condition_index], number)
                result = batch.samples.add(
                    condition_index=condition_index, sample=number
                )
                try:
                    value = measure(self.spec, self.plan, sample)
                    if isinstance(value, dict):
                        result.keyed.SetInParent()
                        result.keyed.values.update(value)
                    else:
                        result.scalar = value
                except Exception as error:
                    # Failed simulations must fail the action: caching an
                    # error as a successful output would prevent retries.
                    raise RuntimeError(
                        f"condition {condition_index}, sample {number}: {error}"
                    ) from error
        return batch

    def collect(
        self, batches: Sequence[measurement_pb2.MeasurementBatch]
    ) -> dict[int, spec_lib.MeasuredValues]:
        """Reject stale, missing, repeated or misassigned samples and batches."""
        if not batches or batches[0].batch_count < 1:
            raise ValueError("no measurement batches")
        count = batches[0].batch_count
        seen_batches: set[int] = set()
        results: dict[tuple[int, int], spec_lib.MeasurementValue] = {}
        for batch in batches:
            if batch.plan_digest != self.digest:
                raise ValueError("measurement batch belongs to another circuit or plan")
            if batch.batch_count != count or not 0 <= batch.batch_index < count:
                raise ValueError("inconsistent measurement batch coordinates")
            if batch.batch_index in seen_batches:
                raise ValueError(f"duplicate measurement batch {batch.batch_index}")
            seen_batches.add(batch.batch_index)
            for sample in batch.samples:
                key = sample.condition_index, sample.sample
                if not (
                    0 <= sample.condition_index < len(self.conditions)
                    and 1 <= sample.sample <= self.plan.samples
                ):
                    raise ValueError(f"unexpected measurement {key}")
                if (
                    self._batch(sample.condition_index, sample.sample, count)
                    != batch.batch_index
                ):
                    raise ValueError(f"measurement {key} is in the wrong batch")
                if key in results:
                    raise ValueError(f"duplicate measurement {key}")
                outcome = sample.WhichOneof("outcome")
                if outcome == "scalar":
                    results[key] = sample.scalar
                elif outcome == "keyed":
                    results[key] = dict(sample.keyed.values)
                else:
                    raise ValueError(f"measurement {key} has no outcome")
        if seen_batches != set(range(count)):
            raise ValueError("missing measurement batches")
        expected = {
            (index, sample)
            for index in range(len(self.conditions))
            for sample in range(1, self.plan.samples + 1)
        }
        if set(results) != expected:
            raise ValueError(f"missing measurements: {sorted(expected - set(results))}")
        collected: dict[int, spec_lib.MeasuredValues] = {}
        for index in range(len(self.conditions)):
            values = [
                results[index, sample] for sample in range(1, self.plan.samples + 1)
            ]
            collected[index] = spec_lib.MeasuredValues(tuple(values))
        return collected
