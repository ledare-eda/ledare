"""Sample coverage, session partitioning, reductions and failure propagation."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist, generator, inp, out
from ic.ledare.spec import measurement_pb2, measurements, runner, spec_report_pb2
from ic.ledare.spec.conditions import Condition, temperatures
from ic.ledare.spec.spec import (
    Gradients,
    MeasuredValues,
    MonteCarlo,
    Spec,
    expect,
    per_gradient,
    spec,
)


class SampleSpec(Spec[NoParameters]):
    def measure(self, condition: Condition) -> float:
        return condition.temperature_c + condition.sample

    @spec(temperatures(0, 10), measurements=MonteCarlo("measure", 19))
    def test_samples(self, condition: Condition, values: MeasuredValues) -> None:
        samples = values.scalars()
        # Combining batch statistics would give a different result. Every
        # check must receive the complete original population, in order.
        expect(sum(samples), "sum").within(190 + 19 * condition.temperature_c, 0)
        expect(sum(value * value for value in samples), "squares").within(
            sum((sample + condition.temperature_c) ** 2 for sample in range(1, 20)),
            0,
        )

    def measure_gradient(self, condition: Condition) -> float:
        assert condition.gradient is not None
        g = condition.gradient
        return 1 + g.size * (g.dx + 2 * g.dy) + 0.1 * g.size**2

    @spec(temperatures(0, 10), measurements=Gradients("measure_gradient"))
    def test_gradient(self, condition: Condition, values: MeasuredValues) -> None:
        expect(values.gradient().threshold.nmos_x, "slope").within(1, 0)


@generator(params=NoParameters, ports=[inp("a"), out("y")])
def sample_block(params: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    netlist.net("a")
    netlist.net("y")


def _spec(pdk_name: str = "gf180mcuD") -> SampleSpec:
    netlist = Netlist()
    netlist.net("a")
    return SampleSpec(
        netlist.build("empty", []), pdk_lib.load(pdk_name), NoParameters()
    )


def _report(instance: Spec) -> spec_report_pb2.SpecReport:
    return spec_report_pb2.SpecReport(
        block="//test:block",
        pdk=instance.pdk.name,
        module=instance.dut.name,
        netlist=spec_report_pb2.SpecReport.SCHEMATIC,
    )


class SchedulingTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        (self.directory / "params.textproto").write_text("")
        environment = mock.patch.dict(
            os.environ,
            {
                "LEDARE_WORKERS": "1",
                "TEST_TOTAL_SHARDS": "1",
                "TEST_SHARD_INDEX": "0",
                "TEST_SHARD_STATUS_FILE": str(self.directory / "shard_status"),
                "TEST_UNDECLARED_OUTPUTS_DIR": str(self.directory),
            },
        )
        environment.start()
        self.addCleanup(environment.stop)

    def _main(self, *options: str) -> int:
        return runner.main(
            [
                f"--generator={__name__}:sample_block",
                f"--spec={__name__}:SampleSpec",
                f"--params={self.directory / 'params.textproto'}",
                "--pdk=gf180mcuD",
                "--block=//test:block",
                *options,
            ]
        )

    def test_missing_schedules_fail_before_loading_inputs_even_in_empty_shards(
        self,
    ) -> None:
        for options, entries in (
            (
                (),
                (
                    '"test_gradient": gradient_test()',
                    '"test_samples": spec_test(batches=1)',
                ),
            ),
            (("--test=test_gradient",), ('"test_gradient": gradient_test()',)),
            (("--test=test_samples",), ('"test_samples": spec_test(batches=1)',)),
            (("--skip-test=test_samples",), ('"test_gradient": gradient_test()',)),
        ):
            printed = io.StringIO()
            with (
                self.subTest(options=options),
                mock.patch.dict(
                    os.environ, {"TEST_TOTAL_SHARDS": "100", "TEST_SHARD_INDEX": "99"}
                ),
                mock.patch.object(runner, "_load_params") as load,
                contextlib.redirect_stderr(printed),
                self.assertRaises(SystemExit) as error,
            ):
                self._main(*options)
            self.assertEqual(error.exception.code, 2)
            load.assert_not_called()
            self.assertIn("SampleSpec has declared measurements", printed.getvalue())
            self.assertIn("test/BUILD.bazel", printed.getvalue())
            for entry in entries:
                self.assertIn(entry, printed.getvalue())
            self.assertIn("spec_test(workers=1)", printed.getvalue())

    def test_skipped_measurements_do_not_require_schedules(self) -> None:
        with (
            contextlib.redirect_stdout(io.StringIO()),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            self.assertEqual(
                self._main("--skip-test=test_samples", "--skip-test=test_gradient"), 0
            )

    def test_explicit_inline_measurements_accept_one_worker(self) -> None:
        for name in ("test_samples", "test_gradient"):
            printed = io.StringIO()
            with (
                self.subTest(name=name),
                contextlib.redirect_stdout(printed),
                contextlib.redirect_stderr(printed),
            ):
                self.assertEqual(
                    self._main(f"--test={name}", "--inline-measurements"),
                    0,
                    printed.getvalue(),
                )
            self.assertIn(f"PASS {name}/", printed.getvalue())

    def test_one_batch_is_accepted_and_the_check_does_not_repeat_measurements(
        self,
    ) -> None:
        for name in ("test_samples", "test_gradient"):
            output = self.directory / f"{name}.binpb"
            printed = io.StringIO()
            with (
                self.subTest(name=name),
                contextlib.redirect_stdout(printed),
                contextlib.redirect_stderr(printed),
            ):
                self.assertEqual(
                    self._main(
                        f"--test={name}",
                        "--measurement-batch-index=0",
                        "--measurement-batch-count=1",
                        f"--measurement-output={output}",
                    ),
                    0,
                )
                with mock.patch.object(
                    measurements, "measure", side_effect=AssertionError("repeated")
                ):
                    self.assertEqual(
                        self._main(f"--test={name}", f"--measurement-input={output}"),
                        0,
                        printed.getvalue(),
                    )
            self.assertIn(f"PASS {name}/", printed.getvalue())

    def test_inline_execution_requires_one_selected_method_and_no_batches(self) -> None:
        for options in (
            (),
            ("--skip-test=test_samples",),
            ("--test=test_samples", "--test=test_gradient"),
            ("--test=test_samples", "--measurement-input=unused"),
            (
                "--test=test_samples",
                "--measurement-batch-index=0",
                "--measurement-batch-count=1",
                "--measurement-output=unused",
            ),
        ):
            with (
                self.subTest(options=options),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit),
            ):
                self._main("--inline-measurements", *options)


class MeasurementTest(unittest.TestCase):
    def setUp(self) -> None:
        self.instance = _spec()
        self.report = _report(self.instance)
        self.measurement_run = measurements.MeasurementRun(
            self.instance, self.report, "test_samples"
        )

    def _batches(self, count: int = 16) -> list[measurement_pb2.MeasurementBatch]:
        return [self.measurement_run.batch(index, count) for index in range(count)]

    def test_batch_count_preserves_values_and_original_check(self) -> None:
        serial = runner.SpecRun(self.instance, self.report)
        self.assertEqual(serial.run_test("test_samples"), [])
        for count in (1, 3, 16, 64):
            with self.subTest(count=count):
                batches = list(reversed(self._batches(count)))
                values = self.measurement_run.collect(batches)
                report = _report(self.instance)
                run = runner.SpecRun(self.instance, report, {"test_samples": values})
                self.assertEqual(run.run_test("test_samples"), [])
                self.assertEqual(self.report, report)

    def test_more_than_eight_actions_do_work(self) -> None:
        batches = self._batches()
        self.assertEqual(sum(bool(batch.samples) for batch in batches), 16)
        self.assertEqual(sum(len(batch.samples) for batch in batches), 38)

    def test_gradient_batches_preserve_seeds_and_finite_differences(self) -> None:
        run = measurements.MeasurementRun(self.instance, self.report, "test_gradient")
        for count in (1, 3, 16, 32):
            with self.subTest(count=count):
                batches = [run.batch(index, count) for index in range(count)]
                self.assertEqual(sum(len(batch.samples) for batch in batches), 32)
                for index, values in run.collect(list(reversed(batches))).items():
                    condition = run.conditions[index]
                    self.assertEqual(
                        values.gradient(),
                        per_gradient(self.instance.measure_gradient, condition),
                    )
                self.assertEqual(
                    runner.SpecRun(
                        self.instance,
                        _report(self.instance),
                        {"test_gradient": run.collect(batches)},
                    ).run_test("test_gradient"),
                    [],
                )
        with mock.patch.object(
            self.instance, "measure_gradient", wraps=self.instance.measure_gradient
        ) as measured:
            run.batch(0, 16)
            self.assertTrue(
                all(call.args[0].sample == 0 for call in measured.call_args_list)
            )
        batches = [run.batch(index, 16) for index in range(16)]
        del batches[0].samples[0]
        with self.assertRaisesRegex(ValueError, "missing measurements"):
            run.collect(batches)

    def test_sky130_sessions_are_never_split_between_actions(self) -> None:
        instance = _spec("sky130A")
        run = measurements.MeasurementRun(instance, _report(instance), "test_samples")
        batches = [run.batch(index, 16) for index in range(16)]
        owners: dict[tuple[int, int], set[int]] = {}
        for batch in batches:
            for sample in batch.samples:
                owners.setdefault(
                    (sample.condition_index, (sample.sample - 1) // 8), set()
                ).add(batch.batch_index)
        self.assertEqual(len(owners), 6)
        self.assertTrue(all(len(indices) == 1 for indices in owners.values()))
        values = run.collect(batches)[0]
        self.assertIsInstance(values, MeasuredValues)
        assert isinstance(values, MeasuredValues)
        self.assertEqual(values.scalars(), list(range(1, 20)))

    def test_only_this_actions_samples_are_measured(self) -> None:
        with mock.patch.object(
            self.instance, "measure", wraps=self.instance.measure
        ) as measured:
            self.measurement_run.batch(0, 16)
            self.assertEqual(
                [call.args[0].sample for call in measured.call_args_list], [1, 17, 14]
            )

    def test_keyed_and_empty_keyed_values_round_trip(self) -> None:
        for value in ({"a": 1.0, "b": -3.5}, {}):
            with (
                self.subTest(value=value),
                mock.patch.object(self.instance, "measure", return_value=value),
            ):
                collected = self.measurement_run.collect(self._batches())[0]
                assert isinstance(collected, MeasuredValues)
                self.assertEqual(collected.mappings(), [value] * 19)

    def test_a_failed_simulation_fails_the_action_so_it_can_be_retried(self) -> None:
        original = self.instance.measure

        def failing(condition: Condition) -> float:
            if condition.sample == 3:
                raise ValueError("simulator failed")
            return original(condition)

        with mock.patch.object(self.instance, "measure", side_effect=failing):
            with self.assertRaisesRegex(RuntimeError, "sample 3: simulator failed"):
                self._batches()
            run = runner.SpecRun(self.instance, self.report)
            self.assertTrue(run.run_test("test_samples"))
        self.assertEqual(len(self.report.errors), 2)
        self.assertIn("simulator failed", self.report.errors[0].message)

    def test_measurement_expectations_cannot_be_lost(self) -> None:
        def incorrect(condition: Condition) -> float:
            expect(0, "lost").at_least(1)
            return 0.0

        with mock.patch.object(self.instance, "measure", side_effect=incorrect):
            with self.assertRaisesRegex(
                RuntimeError, "record expectations in the check"
            ):
                self._batches()

    def test_corrupt_or_incomplete_outputs_are_rejected(self) -> None:
        for kind in (
            "missing_batch",
            "duplicate_batch",
            "missing_sample",
            "duplicate_sample",
            "wrong_plan",
            "wrong_batch",
            "no_outcome",
            "extra_sample",
        ):
            with self.subTest(kind=kind):
                batches = self._batches(3)
                if kind == "missing_batch":
                    batches.pop()
                elif kind == "duplicate_batch":
                    batches.append(batches[0])
                elif kind == "missing_sample":
                    del batches[0].samples[0]
                elif kind == "duplicate_sample":
                    batches[0].samples.add().CopyFrom(batches[0].samples[0])
                elif kind == "wrong_plan":
                    batches[0].plan_digest = b"stale"
                elif kind == "wrong_batch":
                    batches[0].samples.add().CopyFrom(batches[1].samples[0])
                elif kind == "no_outcome":
                    batches[0].samples[0].ClearField("scalar")
                else:
                    batches[0].samples[0].sample = 20
                with self.assertRaises(ValueError):
                    self.measurement_run.collect(batches)

    def test_changed_sampling_or_identity_rejects_old_results(self) -> None:
        batches = self._batches()
        for field, value in (("block", "other"), ("module", "other"), ("netlist", 2)):
            report = _report(self.instance)
            setattr(report, field, value)
            run = measurements.MeasurementRun(self.instance, report, "test_samples")
            with self.assertRaisesRegex(ValueError, "another circuit or plan"):
                run.collect(batches)
        method = type(self.instance).test_samples
        with mock.patch.object(
            method,
            "_ledare_measurements",
            replace(self.measurement_run.plan, samples=20),
        ):
            run = measurements.MeasurementRun(
                self.instance, self.report, "test_samples"
            )
            with self.assertRaises(ValueError):
                run.collect(batches)


if __name__ == "__main__":
    unittest.main()
