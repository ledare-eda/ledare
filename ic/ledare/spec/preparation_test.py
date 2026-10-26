"""Contracts at the declaration, workflow and persisted-data boundaries."""

from __future__ import annotations

import struct
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from ic.ledare.circuit import circuit_pb2
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.sim import kernel, session_pb2
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import preparation as prep
from ic.ledare.spec import preparation_pb2, spec_report_pb2
from ic.ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ic.ledare.spec.conditions import Condition, nominal, temperatures
from ic.ledare.spec.runner import SpecRun
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, spec


def _raw(value: float) -> bytes:
    return (
        b"Title: test\nDate: volatile\nPlotname: Operating Point\nFlags: real\n"
        b"No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(value)\tvoltage\nBinary:\n"
        + struct.pack("<d", value)
    )


def _block() -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VALUE", parts.vsource(1), p="value", n=GROUND)
    return netlist.build("test", [ground(GROUND)])


class ExampleBench(Bench):
    def __init__(self, condition: Condition, level: float = 1.0) -> None:
        self.condition = condition
        self.level = level

    def _request(self, scale: float = 1.0) -> Simulation:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VALUE", parts.vsource(scale * self.level), p="value", n=GROUND)
        return Simulation(
            netlist.build("test", [ground(GROUND)]), self.condition, (Op(),)
        )

    @measurement(prepare=_request)
    def value(self, data: MeasurementData, scale: float = 1.0) -> float:
        return data.sessions[0][0].scalar_v("value")


class AdaptiveBench(ExampleBench):
    def __init__(self, condition: Condition, finish: int = 1) -> None:
        super().__init__(condition)
        self.finish = finish

    def _start(self) -> Step:
        return Step((self._request(),), spec_report_pb2.NamedValue(value=0))

    def _advance(self, data: MeasurementData) -> Step | Done:
        state = data.state_as(spec_report_pb2.NamedValue)
        if state.value >= self.finish:
            return Done(
                state=spec_report_pb2.NamedValue(
                    value=data.sessions[0][0].scalar_v("value")
                )
            )
        # An identical next request must reuse an earlier stage's session.
        return Step(
            (self._request(),), spec_report_pb2.NamedValue(value=state.value + 1)
        )

    @measurement(prepare=_start, advance=_advance, max_stages=3)
    def adaptive(self, data: MeasurementData) -> float:
        return data.state_as(spec_report_pb2.NamedValue).value


class ExampleSpec(Spec[NoParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> ExampleBench:
        return ExampleBench(condition)

    @spec(benches=((_bench, ExampleBench.value.call()),))
    def test_first(self, condition: Condition, bench: ExampleBench) -> None:
        expect(bench.value(), "value").within(1, 0)

    @spec(benches=((_bench, ExampleBench.value.call()),))
    def test_second(self, condition: Condition, bench: ExampleBench) -> None:
        expect(bench.value(), "value").within(1, 0)

    @spec(benches=(MonteCarlo((_bench, ExampleBench.value.call()), 12),))
    def test_population(
        self, condition: Condition, benches: BenchSamples[ExampleBench]
    ) -> None:
        expect(sum(bench.value() for bench in benches), "sum").within(78, 0)


class PreparationTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.condition = next(iter(nominal.resolve(self.pdk)))
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.addCleanup(patch.stopall)
        patch(
            "ic.ledare.sim.simulator.pdk_lib.root", return_value=Path("/models")
        ).start()
        patch(
            "ic.ledare.sim.simulator.pdk_lib.mismatch_root",
            return_value=Path("/mismatch_models"),
        ).start()

    def _complete(self, requests: Path, name: str) -> Path:
        directory = self.root / name
        directory.mkdir()
        for path in requests.iterdir():
            request = session_pb2.SessionRequest.FromString(path.read_bytes())
            result = session_pb2.SessionResult(request_digest=kernel.digest(request))
            for output in request.outputs:
                seed = int(output.name.split("_")[0])
                result.waveforms.add(
                    name=output.name,
                    raw=kernel.normalize_raw(
                        _raw(float(seed or 1)), output.plot_prefix
                    ),
                )
            (directory / path.name).write_bytes(
                result.SerializeToString(deterministic=True)
            )
        return directory

    def test_shared_methods_are_planned_without_running_checks_or_readers(self) -> None:
        instance = ExampleSpec(_block(), self.pdk, NoParameters())
        catalog = prep.Catalog(instance)
        with patch.object(
            ExampleBench.value, "read", side_effect=AssertionError("reader ran")
        ):
            plan = prep.plan_batch(
                catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
            )
        # Two nominal checks share one session; twelve samples add twelve.
        self.assertEqual(len(list((self.root / "requests").iterdir())), 13)
        directory = self._complete(self.root / "requests", "results")
        run = SpecRun(
            instance, spec_report_pb2.SpecReport(), plan, prep.Results([directory])
        )
        self.assertEqual(run.run_test("test_first"), [])
        self.assertEqual(run.run_test("test_second"), [])
        self.assertEqual(run.run_test("test_population"), [])

    def test_sky130_population_preserves_complete_seed_sessions(self) -> None:
        pdk = pdk_lib.load("sky130A")
        catalog = prep.Catalog(ExampleSpec(_block(), pdk, NoParameters()))
        plan = prep.plan_batch(
            catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        self.assertEqual(len(list((self.root / "requests").iterdir())), 3)
        population = [
            item for item in plan.invocations if item.id.startswith("test_population/")
        ]
        self.assertEqual(
            [item.sessions[0].seed for item in population], list(range(1, 13))
        )
        self.assertEqual(len({item.sessions[0].digest for item in population}), 2)

    def test_selected_local_checks_do_not_prepare_unselected_populations(self) -> None:
        run = SpecRun(
            ExampleSpec(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
            tests=["test_first"],
        )
        self.addCleanup(run.close)
        self.assertEqual(len(run.catalog.entries), 1)
        plan = prep.plan_batch(
            run.catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        results = prep.Results([self._complete(self.root / "requests", "results")])
        with patch(
            "ic.ledare.spec.runner.preparation_lib.local", return_value=(plan, results)
        ):
            self.assertEqual(run.run_test("test_first"), [])
        self.assertEqual(len(list((self.root / "requests").iterdir())), 1)
        with self.assertRaisesRegex(ValueError, "has no test"):
            prep.Catalog(run.spec, ["missing"])

    def test_injection_arity_is_checked_before_any_preparation(self) -> None:
        class BadSpec(ExampleSpec):
            @spec(benches=((ExampleSpec._bench, ExampleBench.value.call()),))
            def test_bad(self, condition: Condition) -> None:
                raise AssertionError("check must not run")

        with patch.object(
            ExampleBench.value, "prepare", side_effect=AssertionError("prepare ran")
        ):
            with self.assertRaisesRegex(TypeError, "bench declarations do not match"):
                prep.Catalog(BadSpec(_block(), self.pdk, NoParameters()))

    def test_local_preparation_keeps_the_sweeps_parallel_worker_budget(self) -> None:
        class AtTemperatures(ExampleSpec):
            @spec(
                temperatures(0, 27),
                benches=((ExampleSpec._bench, ExampleBench.value.call()),),
            )
            def test_first(self, condition: Condition, bench: ExampleBench) -> None:
                expect(bench.value(), "value").within(1, 0)

        run = SpecRun(
            AtTemperatures(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
            tests=["test_first"],
        )
        self.addCleanup(run.close)
        plan = prep.plan_batch(
            run.catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        results = prep.Results([self._complete(self.root / "requests", "results")])

        def local(
            catalog: prep.Catalog, directory: Path
        ) -> tuple[preparation_pb2.Preparation, prep.Results]:
            self.assertIs(threading.current_thread(), threading.main_thread())
            return plan, results

        with (
            patch.dict("os.environ", {"LEDARE_WORKERS": "2"}),
            patch(
                "ic.ledare.spec.runner.preparation_lib.local", side_effect=local
            ) as prepare,
        ):
            self.assertEqual(run.run_test("test_first"), [])
            self.assertEqual(prepare.call_count, 1)

    def test_undeclared_method_and_argument_variants_never_execute(self) -> None:
        bench = ExampleBench(self.condition)
        with self.assertRaisesRegex(RuntimeError, "not declared"):
            bench.value()
        catalog = prep.Catalog.for_bench(use(bench, ExampleBench.value.call(scale=1.0)))
        plan = prep.plan_batch(
            catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        catalog.bind(
            ("bench", 0),
            plan,
            prep.Results([self._complete(self.root / "requests", "results")]),
        )
        self.assertEqual(bench.value(1.0), 1.0)
        with self.assertRaisesRegex(RuntimeError, "not declared"):
            bench.value(2.0)
        with self.assertRaises(TypeError):
            use(bench, getattr(AdaptiveBench, "adaptive").call())

    def test_argument_keys_preserve_types_signed_zero_and_defaults(self) -> None:
        bench = ExampleBench(self.condition)
        call = ExampleBench.value.call
        self.assertEqual(call().key(bench), call(scale=1.0).key(bench))
        self.assertEqual(call(1.0).key(bench), call(scale=1.0).key(bench))
        variants = [call(value).key(bench) for value in (True, 1, 1.0, -0.0, 0.0)]
        self.assertEqual(len(set(variants)), 5)

    def test_identity_rejects_changed_bench_configuration(self) -> None:
        first = prep.Catalog.for_bench(
            use(ExampleBench(self.condition, 1.0), ExampleBench.value.call())
        )
        second = prep.Catalog.for_bench(
            use(ExampleBench(self.condition, 2.0), ExampleBench.value.call())
        )
        plan = prep.plan_batch(
            first, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        with self.assertRaisesRegex(ValueError, "another circuit or population"):
            second.validate(plan)

    def test_identity_rejects_changed_arguments_and_sample_flags(self) -> None:
        def catalog(condition: Condition, scale: float) -> prep.Catalog:
            return prep.Catalog.for_bench(
                use(ExampleBench(condition), ExampleBench.value.call(scale))
            )

        first = catalog(self.condition, 1.0)
        plan = prep.plan_batch(
            first, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        for other in (
            catalog(self.condition, 2.0),
            catalog(replace(self.condition, mismatch=True), 1.0),
        ):
            with self.assertRaises(ValueError):
                other.validate(plan)

    def test_incomplete_duplicate_and_corrupt_results_are_rejected(self) -> None:
        catalog = prep.Catalog(ExampleSpec(_block(), self.pdk, NoParameters()))
        plan = prep.plan_batch(
            catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        missing = preparation_pb2.Preparation()
        missing.CopyFrom(plan)
        del missing.invocations[-1]
        with self.assertRaisesRegex(ValueError, "coverage"):
            catalog.validate(missing)
        plan.invocations.append(plan.invocations[0])
        with self.assertRaisesRegex(ValueError, "coverage"):
            catalog.validate(plan)
        with self.assertRaisesRegex(ValueError, "missing simulation result"):
            prep.Results().read("missing")
        directory = self.root / "corrupt"
        directory.mkdir()
        (directory / "wrong.binpb").write_bytes(
            session_pb2.SessionResult(request_digest="another").SerializeToString()
        )
        with self.assertRaisesRegex(ValueError, "identity mismatch"):
            prep.Results([directory]).read("wrong")

    def test_adaptive_transitions_run_once_and_reuse_prior_requests(self) -> None:
        bench = AdaptiveBench(self.condition)
        catalog = prep.Catalog.for_bench(
            use(bench, getattr(AdaptiveBench, "adaptive").call())
        )
        first = prep.plan_batch(
            catalog, None, prep.Results(), self.root / "first", 0, 1, 3
        )
        directory = self._complete(self.root / "first", "results")
        first.seen_requests.extend(
            path.stem for path in (self.root / "first").iterdir()
        )
        results = prep.Results([directory])
        with patch.object(
            AdaptiveBench.adaptive, "advance", wraps=AdaptiveBench.adaptive.advance
        ) as advance:
            second = prep.plan_batch(
                catalog, first, results, self.root / "second", 0, 1, 3
            )
            self.assertEqual(list((self.root / "second").iterdir()), [])
            done = prep.plan_batch(
                catalog, second, results, self.root / "third", 0, 1, 3
            )
            again = prep.plan_batch(
                catalog, done, results, self.root / "fourth", 0, 1, 3
            )
            self.assertEqual(advance.call_count, 2)
        catalog.bind(("bench", 0), again, results)
        self.assertEqual(bench.adaptive(), 1.0)

    def test_stage_capacity_and_workflow_budget_are_enforced(self) -> None:
        bench = AdaptiveBench(self.condition, finish=4)
        catalog = prep.Catalog.for_bench(
            use(bench, getattr(AdaptiveBench, "adaptive").call())
        )
        with self.assertRaisesRegex(ValueError, "BUILD allocates"):
            prep.plan_batch(catalog, None, prep.Results(), self.root / "bad", 0, 1, 1)
        plan = prep.plan_batch(
            catalog, None, prep.Results(), self.root / "first", 0, 1, 3
        )
        results = prep.Results([self._complete(self.root / "first", "results")])
        plan.seen_requests.extend(path.stem for path in (self.root / "first").iterdir())
        for stage in range(2):
            plan = prep.plan_batch(
                catalog, plan, results, self.root / f"next{stage}", 0, 1, 3
            )
        with self.assertRaisesRegex(ValueError, "stage budget"):
            prep.plan_batch(catalog, plan, results, self.root / "last", 0, 1, 3)

    def test_concurrent_local_preparation_runs_once(self) -> None:
        catalog = prep.Catalog(ExampleSpec(_block(), self.pdk, NoParameters()))
        plan = prep.plan_batch(
            catalog, None, prep.Results(), self.root / "requests", 0, 1, 1
        )
        results = prep.Results([self._complete(self.root / "requests", "results")])
        run = SpecRun(
            ExampleSpec(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
        )
        self.addCleanup(run.close)
        with patch(
            "ic.ledare.spec.runner.preparation_lib.local", return_value=(plan, results)
        ) as local:
            with ThreadPoolExecutor(max_workers=8) as workers:
                list(workers.map(lambda _: run._prepare(), range(40)))
            self.assertEqual(local.call_count, 1)
            self.assertIs(run.prepared, plan)

    def test_failed_local_preparation_is_reported_and_not_retried(self) -> None:
        run = SpecRun(
            ExampleSpec(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
        )
        self.addCleanup(run.close)
        with patch(
            "ic.ledare.spec.runner.preparation_lib.local",
            side_effect=RuntimeError("solver failed"),
        ) as local:
            self.assertTrue(run.run_test("test_first"))
            self.assertTrue(run.run_test("test_second"))
            self.assertEqual(local.call_count, 1)
            self.assertIsNone(run._temporary)

    def test_concurrent_result_eviction_is_safe(self) -> None:
        directory = self.root / "results"
        directory.mkdir()
        for number in range(20):
            result = session_pb2.SessionResult(request_digest=str(number))
            (directory / f"{number}.binpb").write_bytes(result.SerializeToString())
        results = prep.Results([directory])
        with ThreadPoolExecutor(max_workers=8) as workers:
            read = list(
                workers.map(
                    lambda number: results.read(str(number % 20)).request_digest,
                    range(1000),
                )
            )
        self.assertEqual(read, [str(number % 20) for number in range(1000)])

    def test_empty_result_trees_can_be_absent_from_the_runfiles_manifest(self) -> None:
        with patch("ic.ledare.spec.preparation.runfiles.Create") as create:
            create.return_value.Rlocation.side_effect = [None, str(self.root), None]
            results = prep.Results.from_runfiles(["stage0", "stage1", "stage2"])
        self.assertEqual(results.directories, (self.root,))
        with self.assertRaisesRegex(ValueError, "missing simulation result"):
            results.read("required")

    def test_local_solver_deadline_allows_existing_slow_sweeps_and_can_be_overridden(
        self,
    ) -> None:
        def execute(
            request: session_pb2.SessionRequest, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            return session_pb2.SessionResult(
                request_digest=kernel.digest(request),
                waveforms=[
                    session_pb2.Waveform(
                        name=output.name,
                        raw=kernel.normalize_raw(_raw(1), output.plot_prefix),
                    )
                    for output in request.outputs
                ],
            )

        for name, options, expected in (
            ("default", {}, 3600),
            ("custom", {"timeout": 17}, 17),
        ):
            with self.subTest(name=name):
                bench = ExampleBench(self.condition)
                catalog = prep.Catalog.for_bench(use(bench, ExampleBench.value.call()))
                with (
                    patch(
                        "ic.ledare.spec.preparation._ngspice",
                        return_value=("ngspice", {}),
                    ),
                    patch(
                        "ic.ledare.spec.preparation.kernel.execute", side_effect=execute
                    ) as solve,
                ):
                    plan, results = prep.local(catalog, self.root / name, **options)
                self.assertEqual(solve.call_args.kwargs["timeout"], expected)
                catalog.bind(("bench", 0), plan, results)
                self.assertEqual(bench.value(), 1)
        with self.assertRaisesRegex(ValueError, "positive integer"):
            prep.local(catalog, self.root / "invalid", timeout=0)


if __name__ == "__main__":
    unittest.main()
