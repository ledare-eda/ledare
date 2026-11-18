"""Contracts at the declaration, workflow and persisted-data boundaries."""

from __future__ import annotations

import struct
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, replace
from pathlib import Path
from unittest.mock import patch

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import kernel, session_pb2
from ledare.sim.simulator import Op
from ledare.spec import measurement_pb2, preparation_pb2, reading, spec_report_pb2
from ledare.spec import preparation as prep
from ledare.spec.bench import (
    Bench,
    BenchUse,
    Done,
    MeasurementData,
    Simulation,
    Step,
    dimension,
    measurement,
    use,
)
from ledare.spec.conditions import Condition, nominal, temperatures
from ledare.spec.runner import SpecRun
from ledare.spec.spec import MonteCarlo, Samples, Spec, expect, spec


def _raw(value: float) -> bytes:
    """An operating point's plot, as the kernel writes it."""
    return (
        b"Title: test\nPlotname: Operating Point\nFlags: real\n"
        b"No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(value)\tvoltage\nBinary:\n"
        + struct.pack("<d", value)
    )


def _result(request: Path) -> bytes:
    """A result of the request in `request`, whose value is its seed's, and
    whose read-backs of ngspice's instances list none, as `show` lists a
    circuit without MOSFETs (ledare/sim/readback.py)."""
    parsed = session_pb2.SessionRequest.FromString(request.read_bytes())
    result = session_pb2.SessionResult(request_digest=kernel.digest(parsed))
    for output in parsed.outputs:
        if output.text:
            result.waveforms.add(name=output.name, raw=b"")
            continue
        seed = int(output.name.split("_")[0])
        result.waveforms.add(
            name=output.name,
            raw=_raw(float(seed or 1)),
        )
    return result.SerializeToString(deterministic=True)


def _analyses(request: session_pb2.SessionRequest) -> int:
    """How many of `request`'s outputs are its analyses' plots, beside its
    read-backs of ngspice's instances."""
    return sum(not output.text for output in request.outputs)


def _numbered(request: session_pb2.SessionRequest) -> session_pb2.SessionResult:
    """A result of `request` whose every output's value is the position of
    its request in a session of several, from 1 ("m0_0_0.raw": 1), or 9,
    and whose read-backs list no instance, as `_result`'s."""
    return session_pb2.SessionResult(
        request_digest=kernel.digest(request),
        waveforms=[
            session_pb2.Waveform(
                name=output.name,
                raw=b""
                if output.text
                else _raw(
                    int(output.name[1:].split("_")[0]) + 1
                    if output.name.startswith("m")
                    else 9
                ),
            )
            for output in request.outputs
        ],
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

    @measurement(prepare=_request, result=dimension("V"))
    def value(self, data: MeasurementData, scale: float = 1.0) -> Quantity:
        return Quantity(value=data.sessions[0][0].scalar_v("value"), unit="V")


class _ScaledBench(ExampleBench):
    """An ExampleBench whose reading its call's scale multiplies, so that
    two calls of one measurement read apart."""

    def _scaled_request(self, scale: float = 1.0) -> Simulation:
        return self._request(scale)

    @measurement(prepare=_scaled_request, result=dimension("V"))
    def scaled(self, data: MeasurementData, scale: float = 1.0) -> Quantity:
        return Quantity(value=scale * data.sessions[0][0].scalar_v("value"), unit="V")


class _UnreadableBench(ExampleBench):
    """An ExampleBench whose reader raises."""

    def _unreadable_request(self) -> Simulation:
        return self._request()

    @measurement(prepare=_unreadable_request, result=dimension("V"))
    def unreadable(self, data: MeasurementData) -> Quantity:
        raise ValueError("unreadable")


class _MisdeclaredBench(ExampleBench):
    """An ExampleBench whose reader gives volts where it declares amperes."""

    def _misdeclared_request(self) -> Simulation:
        return self._request()

    @measurement(prepare=_misdeclared_request, result=dimension("A"))
    def misdeclared(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.sessions[0][0].scalar_v("value"), unit="V")


class _GivenBench(ExampleBench):
    """An ExampleBench given a block, as a block's bench is given the block
    under test, which its configuration identifies it by."""

    def __init__(self, condition: Condition, given: Block) -> None:
        super().__init__(condition)
        self.given = given


class AdaptiveBench(ExampleBench):
    def __init__(self, condition: Condition, finish: int = 1) -> None:
        super().__init__(condition)
        self.finish = finish

    def _start(self) -> Step:
        return Step((self._request(),), measurement_pb2.NamedValue(value=0))

    def _advance(self, data: MeasurementData) -> Step | Done:
        state = data.state_as(measurement_pb2.NamedValue)
        if state.value >= self.finish:
            return Done(
                state=measurement_pb2.NamedValue(
                    value=data.sessions[0][0].scalar_v("value")
                )
            )
        # An identical next request must reuse an earlier stage's session.
        return Step(
            (self._request(),), measurement_pb2.NamedValue(value=state.value + 1)
        )

    @measurement(prepare=_start, advance=_advance, max_stages=3, result=dimension("V"))
    def adaptive(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.state_as(measurement_pb2.NamedValue).value, unit="V")


@dataclass(frozen=True)
class _SameDeck(Simulation):
    """A simulation whose request is its bench's at its condition, whichever
    models it says that it simulates with."""

    dealt: bool = False

    @property
    def mismatch_models(self) -> bool:
        return self.dealt


class SameDeckBench(ExampleBench):
    """One request, simulated with the PDK's models and then, in the next
    stage, with the copy of them that deals mismatch."""

    def _simulation(self, dealt: bool) -> Simulation:
        return _SameDeck(_block(), self.condition, (Op(),), dealt=dealt)

    def _start(self) -> Step:
        return Step((self._simulation(False),), measurement_pb2.NamedValue(value=0))

    def _advance(self, data: MeasurementData) -> Step | Done:
        if data.state_as(measurement_pb2.NamedValue).value:
            return Done(state=measurement_pb2.NamedValue(value=1))
        return Step((self._simulation(True),), measurement_pb2.NamedValue(value=1))

    @measurement(prepare=_start, advance=_advance, max_stages=2, result=dimension("V"))
    def twice(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.state_as(measurement_pb2.NamedValue).value, unit="V")


def _volts(value: float) -> Quantity:
    return Quantity(value=value, unit="V")


class ExampleSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of preparation, whose bench is a source alone",
    no_activity="a fixture of preparation, whose bench is a source alone",
):
    def _bench(self, condition: Condition) -> ExampleBench:
        return ExampleBench(condition)

    @spec(value=(_bench, ExampleBench.value.call()))
    def test_first(self, condition: Condition, value: Quantity) -> None:
        expect(value, "value").within(_volts(1), _volts(0))

    @spec(value=(_bench, ExampleBench.value.call()))
    def test_second(self, condition: Condition, value: Quantity) -> None:
        expect(value, "value").within(_volts(1), _volts(0))

    @spec(values=MonteCarlo((_bench, ExampleBench.value.call()), 12))
    def test_population(self, condition: Condition, values: Samples[Quantity]) -> None:
        expect(_volts(sum(value_in(value, "V") for value in values)), "sum").within(
            _volts(78), _volts(0)
        )


def _a_sample_a_session(pdk: pdk_lib.Pdk) -> pdk_lib.Pdk:
    """`pdk` with each Monte Carlo sample in a session of its own, as a
    descriptor that sets no `monte_carlo_session` has them."""
    descriptor = type(pdk.descriptor)()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.simulation.ClearField("monte_carlo_session")
    return pdk_lib.Pdk(descriptor)


class PreparationTest(unittest.TestCase):
    # Each catalog and run states `estimated=()`: their benches are sources
    # alone, of no PDK's cell, which no estimate of a mismatch varies.

    def setUp(self) -> None:
        # A session a sample, so that a population's requests are its
        # samples'; test_sky130_population_preserves_complete_seed_sessions
        # takes sessions of eight.
        self.pdk = _a_sample_a_session(pdk_lib.load("gf180mcuD"))
        self.condition = next(iter(nominal.resolve(self.pdk)))
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.addCleanup(patch.stopall)
        patch(
            "ledare.sim.simulator.pdk_lib.models_root", return_value=Path("/models")
        ).start()
        patch(
            "ledare.sim.simulator.pdk_lib.mismatch_root",
            return_value=Path("/mismatch_models"),
        ).start()

    def _complete(self, requests: Path, name: str) -> Path:
        directory = self.root / name
        directory.mkdir()
        for path in requests.iterdir():
            (directory / path.name).write_bytes(_result(path))
        return directory

    def _results(
        self, plan: preparation_pb2.Preparation, requests: Path, name: str
    ) -> prep.Results:
        """The results of `plan`'s requests, in `requests`, where a pool's
        solver actions write them: those of the sessions that simulate with
        the PDK's models in `name`, and of those that simulate with the
        models that deal mismatch in `name`_mismatch."""
        directories = {False: self.root / name, True: self.root / f"{name}_mismatch"}
        for directory in directories.values():
            directory.mkdir()
        for invocation in plan.invocations:
            for session in invocation.sessions:
                path = requests / f"{session.digest}.binpb"
                (directories[session.mismatch_models] / path.name).write_bytes(
                    _result(path)
                )
        return prep.Results([directories[False]], [directories[True]])

    def test_shared_methods_are_planned_without_running_checks_or_readers(self) -> None:
        instance = ExampleSpec(_block(), self.pdk, NoParameters())
        catalog = prep.Catalog(instance, estimated=())
        with patch.object(
            ExampleBench.value, "read", side_effect=AssertionError("reader ran")
        ):
            plan = prep.plan_stage(
                catalog, None, prep.Results(), self.root / "requests", 1
            )
        # Two nominal checks share one session; twelve samples add twelve.
        self.assertEqual(len(list((self.root / "requests").iterdir())), 13)
        results = self._results(plan, self.root / "requests", "results")
        run = SpecRun(
            instance,
            spec_report_pb2.SpecReport(),
            plan,
            results,
            estimated=(),
            stressed=(),
        )
        self.assertEqual(reading.failures(run.run_test("test_first")), [])
        self.assertEqual(reading.failures(run.run_test("test_second")), [])
        self.assertEqual(reading.failures(run.run_test("test_population")), [])

    def test_sky130_population_preserves_complete_seed_sessions(self) -> None:
        pdk = pdk_lib.load("sky130A")
        catalog = prep.Catalog(ExampleSpec(_block(), pdk, NoParameters()), estimated=())
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        self.assertEqual(len(list((self.root / "requests").iterdir())), 3)
        # In the catalog's order, the samples'; the plan's is by their ids.
        planned = {item.id: item for item in plan.invocations}
        population = [
            planned[entry.id]
            for entry in catalog.entries
            if entry.id.startswith("test_population/")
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
            estimated=(),
            stressed=(),
        )
        self.addCleanup(run.close)
        self.assertEqual(len(run.catalog.entries), 1)
        plan = prep.plan_stage(
            run.catalog, None, prep.Results(), self.root / "requests", 1
        )
        results = prep.Results([self._complete(self.root / "requests", "results")])
        with patch(
            "ledare.spec.runner.preparation_lib.local", return_value=(plan, results)
        ):
            self.assertEqual(reading.failures(run.run_test("test_first")), [])
        self.assertEqual(len(list((self.root / "requests").iterdir())), 1)
        with self.assertRaisesRegex(ValueError, "has no test"):
            prep.Catalog(run.spec, ["missing"], estimated=())

    def test_a_factory_of_several_calls_is_refused(self) -> None:
        class BadSpec(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture of preparation, whose bench is a source",
            no_activity="a fixture of preparation, whose bench is a source",
        ):
            def _both(self, condition: Condition) -> BenchUse[ExampleBench]:
                return use(
                    ExampleBench(condition),
                    ExampleBench.value.call(),
                    ExampleBench.value.call(2.0),
                )

            @spec(values=_both)
            def test_bad(self, condition: Condition, values: object) -> None:
                raise AssertionError("check must not run")

        with self.assertRaisesRegex(TypeError, "by a name of its own"):
            prep.Catalog(BadSpec(_block(), self.pdk, NoParameters()), estimated=())

    def test_a_test_receives_its_results_by_name(self) -> None:
        received: list[tuple[Quantity, Quantity, Samples[Quantity]]] = []

        class Named(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture of preparation, whose bench is a source",
            no_activity="a fixture of preparation, whose bench is a source",
        ):
            def _bench(self, condition: Condition) -> _ScaledBench:
                return _ScaledBench(condition)

            def _tenfold(self, condition: Condition) -> BenchUse[_ScaledBench]:
                return use(_ScaledBench(condition), _ScaledBench.scaled.call(10.0))

            # Declared in another order than the parameters', and each
            # reads apart from the others and from every sample.
            @spec(
                samples=MonteCarlo((_bench, _ScaledBench.scaled.call()), 3),
                tenfold=_tenfold,
                single=(_bench, _ScaledBench.scaled.call(100.0)),
            )
            def test_named(
                self,
                condition: Condition,
                single: Quantity,
                tenfold: Quantity,
                samples: Samples[Quantity],
            ) -> None:
                received.append((single, tenfold, samples))
                expect(single, "single").within(_volts(100), _volts(0))

        instance = Named(_block(), self.pdk, NoParameters())
        catalog = prep.Catalog(instance, estimated=())
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        results = self._results(plan, self.root / "requests", "results")
        run = SpecRun(
            instance,
            spec_report_pb2.SpecReport(),
            plan,
            results,
            estimated=(),
            stressed=(),
        )
        self.assertEqual(reading.failures(run.run_test("test_named")), [])
        # The nominal seed's value is 1, and sample k's k (`_result`).
        ((single, tenfold, samples),) = received
        self.assertEqual((single, tenfold), (_volts(100.0), _volts(10.0)))
        self.assertIsInstance(samples, Samples)
        self.assertEqual(list(samples), [_volts(1.0), _volts(2.0), _volts(3.0)])
        # The benches hold no data after the test.
        self.assertEqual(
            [getattr(entry.bench, "_prepared", {}) for entry in run.catalog.entries],
            [{}] * 5,
        )
        # A spec's case has no benches to give back.
        with self.assertRaisesRegex(ValueError, "read with Catalog.read"):
            catalog.bind(("test_named", 0), plan, results)

    def test_a_reader_that_raises_fails_its_test_before_it_runs(self) -> None:
        """The results are read before the test runs: a reader that raises
        is the test's error at that condition, which records nothing, and
        the benches are released."""
        ran: list[Condition] = []

        class Unreadable(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture of preparation, whose bench is a source",
            no_activity="a fixture of preparation, whose bench is a source",
        ):
            def _bench(self, condition: Condition) -> _UnreadableBench:
                return _UnreadableBench(condition)

            @spec(value=(_bench, _UnreadableBench.unreadable.call()))
            def test_unreadable(self, condition: Condition, value: Quantity) -> None:
                ran.append(condition)
                expect(value, "value").within(_volts(1), _volts(0))

        instance = Unreadable(_block(), self.pdk, NoParameters())
        catalog = prep.Catalog(instance, estimated=())
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        run = SpecRun(
            instance,
            spec_report_pb2.SpecReport(),
            plan,
            self._results(plan, self.root / "requests", "results"),
            estimated=(),
            stressed=(),
        )
        report = run.run_test("test_unreadable")
        self.assertEqual(ran, [])
        self.assertEqual(list(report.measurements), [])
        (error,) = report.errors
        self.assertIn("ValueError: unreadable", error.message)
        self.assertEqual(
            [getattr(entry.bench, "_prepared", {}) for entry in run.catalog.entries],
            [{}],
        )

    def test_a_result_that_isnt_what_it_declares_fails_its_test_before_it_runs(
        self,
    ) -> None:
        """A result that isn't what its measurement declares is refused as
        it is read, as a reader that raises is: the test's error at that
        condition, naming the bench and the measurement, which records
        nothing."""
        ran: list[Condition] = []

        class Misdeclared(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture of preparation, whose bench is a source",
            no_activity="a fixture of preparation, whose bench is a source",
        ):
            def _bench(self, condition: Condition) -> _MisdeclaredBench:
                return _MisdeclaredBench(condition)

            @spec(value=(_bench, _MisdeclaredBench.misdeclared.call()))
            def test_misdeclared(self, condition: Condition, value: Quantity) -> None:
                ran.append(condition)
                expect(value, "value").within(_volts(1), _volts(0))

        instance = Misdeclared(_block(), self.pdk, NoParameters())
        catalog = prep.Catalog(instance, estimated=())
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        run = SpecRun(
            instance,
            spec_report_pb2.SpecReport(),
            plan,
            self._results(plan, self.root / "requests", "results"),
            estimated=(),
            stressed=(),
        )
        report = run.run_test("test_misdeclared")
        self.assertEqual(ran, [])
        self.assertEqual(list(report.measurements), [])
        (error,) = report.errors
        self.assertIn(
            'ResultError: _MisdeclaredBench.misdeclared: "V" is no unit of '
            'dimension "A"',
            error.message,
        )

    def test_local_preparation_keeps_the_sweeps_parallel_worker_budget(self) -> None:
        class AtTemperatures(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture of preparation, whose bench is a source",
            no_activity="a fixture of preparation, whose bench is a source",
        ):
            def _bench(self, condition: Condition) -> ExampleBench:
                return ExampleBench(condition)

            @spec(temperatures(0, 27), value=(_bench, ExampleBench.value.call()))
            def test_first(self, condition: Condition, value: Quantity) -> None:
                expect(value, "value").within(_volts(1), _volts(0))

        run = SpecRun(
            AtTemperatures(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
            tests=["test_first"],
            estimated=(),
            stressed=(),
        )
        self.addCleanup(run.close)
        plan = prep.plan_stage(
            run.catalog, None, prep.Results(), self.root / "requests", 1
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
                "ledare.spec.runner.preparation_lib.local", side_effect=local
            ) as prepare,
        ):
            self.assertEqual(reading.failures(run.run_test("test_first")), [])
            self.assertEqual(prepare.call_count, 1)

    def test_undeclared_method_and_argument_variants_never_execute(self) -> None:
        bench = ExampleBench(self.condition)
        with self.assertRaisesRegex(RuntimeError, "not declared"):
            bench.value()
        catalog = prep.Catalog.for_bench(use(bench, ExampleBench.value.call(scale=1.0)))
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        catalog.bind(
            ("bench", 0),
            plan,
            prep.Results([self._complete(self.root / "requests", "results")]),
        )
        self.assertEqual(value_in(bench.value(1.0), "V"), 1.0)
        with self.assertRaisesRegex(RuntimeError, "not declared"):
            bench.value(2.0)
        with self.assertRaises(TypeError):
            use(bench, getattr(AdaptiveBench, "adaptive").call())

    def test_a_declaration_of_several_benches_binds_each(self) -> None:
        """One case, whose arguments are the benches in their order, each
        bound to its own measurements, numbered across them."""
        first = ExampleBench(self.condition)
        second = ExampleBench(replace(self.condition, corner="ff"))
        catalog = prep.Catalog.for_bench(
            use(first, ExampleBench.value.call()),
            use(second, ExampleBench.value.call(), ExampleBench.value.call(2.0)),
        )
        self.assertEqual(
            [entry.id for entry in catalog.entries],
            ["bench/0", "bench/1", "bench/2"],
        )
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        self.assertEqual(len(list((self.root / "requests").iterdir())), 3)
        bound = catalog.bind(
            ("bench", 0),
            plan,
            prep.Results([self._complete(self.root / "requests", "results")]),
        )
        self.assertEqual(bound, (first, second))
        self.assertEqual(
            (
                value_in(first.value(), "V"),
                value_in(second.value(), "V"),
                value_in(second.value(2.0), "V"),
            ),
            (1, 1, 1),
        )
        with self.assertRaisesRegex(RuntimeError, "not declared"):
            first.value(2.0)
        with self.assertRaisesRegex(ValueError, "at least one bench"):
            prep.Catalog.for_bench()

    def test_argument_keys_preserve_types_signed_zero_and_defaults(self) -> None:
        bench = ExampleBench(self.condition)
        call = ExampleBench.value.call
        self.assertEqual(call().key(bench), call(scale=1.0).key(bench))
        self.assertEqual(call(1.0).key(bench), call(scale=1.0).key(bench))
        variants = [call(value).key(bench) for value in (True, 1, 1.0, -0.0, 0.0)]
        self.assertEqual(len(set(variants)), 5)

    def test_the_plan_names_the_models_that_merging_routes_each_request_to(
        self,
    ) -> None:
        """A request doesn't say which models it simulates with, its
        session in the plan does: merging puts a Monte Carlo sample's, whose
        mismatch is dealt by device, among the requests that simulate with
        the copy of the models that deals it, and the others among those
        that simulate with the PDK's."""
        instance = ExampleSpec(_block(), self.pdk, NoParameters())
        catalog = prep.Catalog(instance, estimated=())
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        manifest = self.root / "plan.binpb"
        manifest.write_bytes(plan.SerializeToString(deterministic=True))
        requests = self.root / "requests"
        merged = prep.merge(
            manifest, requests, self.root / "pdk", self.root / "mismatch"
        )
        sessions = [
            (invocation.id, session)
            for invocation in merged.invocations
            for session in invocation.sessions
        ]
        dealt = {s.digest for id, s in sessions if id.startswith("test_population/")}
        other = {
            s.digest for id, s in sessions if not id.startswith("test_population/")
        }
        self.assertEqual(len(dealt), 12)
        self.assertEqual(len(other), 1)
        self.assertEqual(
            {s.mismatch_models for id, s in sessions},
            {True, False},
        )
        for id, session in sessions:
            self.assertEqual(
                session.mismatch_models, id.startswith("test_population/"), id
            )
        stems = {path.stem for path in (self.root / "mismatch").iterdir()}
        self.assertEqual(stems, dealt)
        self.assertEqual({path.stem for path in (self.root / "pdk").iterdir()}, other)
        self.assertEqual(set(merged.seen_mismatch_requests), dealt)
        self.assertEqual(set(merged.seen_requests), other)
        with self.assertRaisesRegex(ValueError, "needs the models that deal mismatch"):
            prep.merge(manifest, requests, self.root / "only")

    def test_a_request_simulated_with_both_models_has_a_result_of_each(
        self,
    ) -> None:
        """A request's result is named by its digest and its models: one
        request that sessions simulate with the PDK's models and with the
        copy that deals mismatch is simulated with each, in its stage or in
        a later one, and each session reads its own models' result."""
        request = session_pb2.SessionRequest(
            deck="* the same deck\n",
            outputs=[session_pb2.Output(name="0_0.raw", plot_prefix="operating point")],
        )
        digest = kernel.digest(request)

        def stage(
            name: str,
            previous: preparation_pb2.Preparation | None,
            models: dict[str, bool],
        ) -> preparation_pb2.Preparation:
            plan = preparation_pb2.Preparation(identity="pool")
            if previous is not None:
                plan.seen_requests.extend(previous.seen_requests)
                plan.seen_mismatch_requests.extend(previous.seen_mismatch_requests)
            for id, dealt in models.items():
                plan.invocations.add(id=id).sessions.add(
                    digest=digest,
                    commands=["op"],
                    plot_prefixes=["operating point"],
                    mismatch_models=dealt,
                )
            requests = self.root / f"{name}_requests"
            requests.mkdir()
            (requests / f"{digest}.binpb").write_bytes(
                request.SerializeToString(deterministic=True)
            )
            manifest = self.root / f"{name}.binpb"
            manifest.write_bytes(plan.SerializeToString(deterministic=True))
            return prep.merge(
                manifest,
                requests,
                self.root / f"{name}_pdk",
                self.root / f"{name}_mismatch",
            )

        def routed(name: str) -> tuple[list[str], list[str]]:
            return (
                [path.stem for path in (self.root / f"{name}_pdk").iterdir()],
                [path.stem for path in (self.root / f"{name}_mismatch").iterdir()],
            )

        both = stage("both", None, {"pdk": False, "dealt": True})
        self.assertEqual(routed("both"), ([digest], [digest]))
        self.assertEqual(list(both.seen_requests), [digest])
        self.assertEqual(list(both.seen_mismatch_requests), [digest])

        first = stage("first", None, {"pdk": False})
        self.assertEqual(routed("first"), ([digest], []))
        later = stage("later", first, {"pdk": False, "dealt": True})
        self.assertEqual(routed("later"), ([], [digest]))
        self.assertEqual(list(later.seen_mismatch_requests), [digest])

        results = {}
        for dealt, value in ((False, 1.0), (True, 2.0)):
            directory = self.root / f"results_{dealt}"
            directory.mkdir()
            result = session_pb2.SessionResult(request_digest=digest)
            result.waveforms.add(name="0_0.raw", raw=_raw(value))
            (directory / f"{digest}.binpb").write_bytes(result.SerializeToString())
            results[dealt] = directory
        read = prep.Results([results[False]], [results[True]])
        for invocation, value in zip(both.invocations, (2.0, 1.0)):
            data = prep.data_of(invocation, read, lambda: {})
            self.assertEqual(data.sessions[0][0].scalar_v("value"), value)
        with self.assertRaisesRegex(ValueError, "with the models that deal mismatch"):
            prep.Results([results[False]]).read(digest, True)

        stray = preparation_pb2.Preparation(identity="pool")
        manifest = self.root / "stray.binpb"
        manifest.write_bytes(stray.SerializeToString())
        with self.assertRaisesRegex(ValueError, "no planned session"):
            prep.merge(manifest, self.root / "both_requests", self.root / "stray_pdk")

    def test_a_request_seen_with_one_models_is_planned_again_with_the_other(
        self,
    ) -> None:
        catalog = prep.Catalog.for_bench(
            use(SameDeckBench(self.condition), getattr(SameDeckBench, "twice").call())
        )
        first = prep.plan_stage(catalog, None, prep.Results(), self.root / "first", 2)
        (path,) = (self.root / "first").iterdir()
        # As merging records the first stage's request.
        first.seen_requests.append(path.stem)
        results = prep.Results([self._complete(self.root / "first", "results")])
        second = prep.plan_stage(catalog, first, results, self.root / "second", 2)
        self.assertEqual(
            [request.stem for request in (self.root / "second").iterdir()],
            [path.stem],
        )
        (session,) = second.invocations[0].sessions
        self.assertEqual(session.digest, path.stem)
        self.assertTrue(session.mismatch_models)

    def _sharing(self) -> tuple[list[ExampleBench], prep.Catalog]:
        """Benches whose requests differ only in their source's value, and
        one at another temperature, whose deck shares none of their lines."""
        benches = [ExampleBench(self.condition, level) for level in (1.0, 2.0, 3.0)]
        benches.append(ExampleBench(replace(self.condition, temperature_c=90.0)))
        return benches, prep.Catalog.for_bench(
            *(use(bench, ExampleBench.value.call()) for bench in benches)
        )

    def test_merging_simulates_requests_that_share_their_lines_in_one_session(
        self,
    ) -> None:
        """Requests that differ only in their testbenches' own sources'
        values simulate in one solver session, which the merged plan names
        with its members; each session reads its request's part of the
        session's result."""
        _, catalog = self._sharing()
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        manifest = self.root / "plan.binpb"
        manifest.write_bytes(plan.SerializeToString(deterministic=True))
        requests = self.root / "requests"
        merged = prep.merge(manifest, requests, self.root / "sessions")
        digests = [invocation.sessions[0].digest for invocation in merged.invocations]
        self.assertTrue(all(i.sessions[0].shared for i in merged.invocations))
        (session,) = merged.combined
        self.assertEqual(list(session.members), sorted(digests[:3]))
        self.assertEqual(
            {path.stem for path in (self.root / "sessions").iterdir()},
            {session.digest, digests[3]},
        )
        # What a later stage reads: each request, not the session.
        self.assertEqual(set(merged.seen_requests), set(digests))
        results = self.root / "results"
        results.mkdir()
        for path in (self.root / "sessions").iterdir():
            simulated = _numbered(
                session_pb2.SessionRequest.FromString(path.read_bytes())
            )
            (results / path.name).write_bytes(simulated.SerializeToString())
        read = prep.Results([results], combined=merged.combined)
        for invocation, digest in zip(merged.invocations, digests):
            data = prep.data_of(invocation, read, lambda: {})
            value = data.sessions[0][0].scalar_v("value")
            expected = (
                list(session.members).index(digest) + 1
                if digest in session.members
                else 9
            )
            self.assertEqual(value, expected)

    def test_local_preparation_simulates_requests_that_share_their_lines_in_one_session(
        self,
    ) -> None:
        simulated: list[session_pb2.SessionRequest] = []

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            simulated.append(request)
            return _numbered(request)

        benches, catalog = self._sharing()
        with (
            patch("ledare.spec.preparation._ngspice", return_value=("ngspice", {})),
            patch("ledare.spec.preparation.kernel.execute", side_effect=execute),
        ):
            plan, results = prep.local(catalog, self.root / "local")
        self.assertEqual(len(simulated), 2)
        self.assertEqual(sorted(_analyses(request) for request in simulated), [1, 3])
        catalog.bind(("bench", 0), plan, results)
        members = sorted(
            invocation.sessions[0].digest for invocation in plan.invocations[:3]
        )
        for bench, invocation in zip(benches, plan.invocations):
            digest = invocation.sessions[0].digest
            self.assertEqual(
                value_in(bench.value(), "V"),
                members.index(digest) + 1 if digest in members else 9,
            )

    def test_local_preparation_merges_monte_carlo_samples_seed_by_seed(
        self,
    ) -> None:
        """Monte Carlo samples of one chunk whose testbenches differ only in
        their source's value simulate in one session with the models that
        deal mismatch, which `local` simulates with that copy of the
        models; each sample reads its request's part of it at its seed, and
        the seed's read-back, which the requests share."""
        simulated: list[tuple[session_pb2.SessionRequest, Path]] = []

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            simulated.append((request, root))
            return _numbered(request)

        # gf180mcuD's own sessions of several seeds.
        pdk = pdk_lib.load("gf180mcuD")
        condition = next(iter(nominal.resolve(pdk)))
        benches = [
            ExampleBench(replace(condition, sample=sample, mismatch=True), level)
            for sample in (1, 2)
            for level in (1.0, 2.0)
        ]
        catalog = prep.Catalog.for_bench(
            *(use(bench, ExampleBench.value.call()) for bench in benches)
        )
        with (
            patch("ledare.spec.preparation._ngspice", return_value=("ngspice", {})),
            patch("ledare.spec.preparation.kernel.execute", side_effect=execute),
        ):
            plan, results = prep.local(catalog, self.root / "local")
        ((request, root),) = simulated
        self.assertEqual(root, Path("/mismatch_models"))
        (session,) = plan.combined
        self.assertTrue(session.mismatch_models)
        self.assertEqual(len(session.members), 2)
        seeds = range(1, pdk.descriptor.simulation.monte_carlo_session + 1)
        self.assertEqual(
            sorted(session.shared_outputs),
            sorted(f"stress_{seed}{tag}.show" for seed in seeds for tag in ("", "n")),
        )
        self.assertEqual(request.deck.count("mc_source\n"), 2 * len(seeds))
        catalog.bind(("bench", 0), plan, results)
        members = list(session.members)
        for bench, invocation in zip(benches, plan.invocations, strict=True):
            self.assertTrue(invocation.sessions[0].seams)
            self.assertEqual(
                value_in(bench.value(), "V"),
                members.index(invocation.sessions[0].digest) + 1,
            )

    def test_a_failed_session_of_several_names_their_invocations(self) -> None:
        """A session of several fails each of its requests, which `local`'s
        error names by their invocations, as the solver's says only its
        outputs."""

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            if _analyses(request) > 1:
                raise kernel.SimulationError("missing m1_0_0.raw")
            return _numbered(request)

        _, catalog = self._sharing()
        with (
            patch("ledare.spec.preparation._ngspice", return_value=("ngspice", {})),
            patch("ledare.spec.preparation.kernel.execute", side_effect=execute),
            self.assertRaisesRegex(
                kernel.SimulationError,
                r"a session of 3 requests failed, which fails each of them: "
                r"bench/0, bench/1, bench/2; missing m1_0_0.raw",
            ),
        ):
            prep.local(catalog, self.root / "local")

    def test_a_later_stage_reads_a_request_of_an_earlier_stages_session(
        self,
    ) -> None:
        """A request that a session of several simulated is read from it in
        the stages after, as each plan carries the earlier stages' sessions,
        whose results an advance reads and a later stage's identical request
        reuses."""
        simulated: list[session_pb2.SessionRequest] = []

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            simulated.append(request)
            return _numbered(request)

        benches = []
        for level in (1.0, 2.0, 3.0):
            bench = AdaptiveBench(self.condition, finish=2)
            bench.level = level
            benches.append(bench)
        catalog = prep.Catalog.for_bench(
            *(use(bench, AdaptiveBench.adaptive.call()) for bench in benches)
        )
        with (
            patch("ledare.spec.preparation._ngspice", return_value=("ngspice", {})),
            patch("ledare.spec.preparation.kernel.execute", side_effect=execute),
        ):
            plan, results = prep.local(catalog, self.root / "local")
        self.assertEqual([_analyses(request) for request in simulated], [3])
        (session,) = plan.combined
        catalog.bind(("bench", 0), plan, results)
        for bench, invocation in zip(benches, plan.invocations):
            self.assertEqual(
                value_in(bench.adaptive(), "V"),
                list(session.members).index(invocation.sessions[0].digest) + 1,
            )

    def test_identity_rejects_changed_bench_configuration(self) -> None:
        first = prep.Catalog.for_bench(
            use(ExampleBench(self.condition, 1.0), ExampleBench.value.call())
        )
        second = prep.Catalog.for_bench(
            use(ExampleBench(self.condition, 2.0), ExampleBench.value.call())
        )
        plan = prep.plan_stage(first, None, prep.Results(), self.root / "requests", 1)
        with self.assertRaisesRegex(ValueError, "another circuit or population"):
            second.validate(plan)

    def test_identity_rejects_another_scale_of_the_stress(self) -> None:
        """A plan prepared for an extracted block at one scale of Ledare's
        estimate of the stress belongs to another circuit than the same
        package at another scale or none (`Block.stress_scale`), which the
        package's bytes don't say: of the spec's block, and of a block that
        a bench is given, which places the extracted one."""

        def extracted(scale: float | None) -> Block:
            module = circuit_pb2.Module(
                name="cell",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[circuit_pb2.Port(name="a")],
                external_spice=circuit_pb2.ExternalSpice(
                    subckt="cell", spice=".subckt cell a\nR0 a 0 1\n.ends\n"
                ),
            )
            return Block(
                circuit_pb2.Package(top="cell", modules=[module]), stress_scale=scale
            )

        def spec(scale: float | None) -> prep.Catalog:
            return prep.Catalog(
                ExampleSpec(extracted(scale), self.pdk, NoParameters()), estimated=()
            )

        def placed(scale: float | None) -> prep.Catalog:
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("X1", extracted(scale), a=GROUND)
            bench = _GivenBench(
                self.condition, netlist.build("wrapper", [ground(GROUND)])
            )
            return prep.Catalog.for_bench(use(bench, ExampleBench.value.call()))

        for catalog in (spec, placed):
            plan = prep.plan_stage(
                catalog(1.0), None, prep.Results(), self.root / catalog.__name__, 1
            )
            catalog(1.0).validate(plan)
            for scale in (0.0, 0.5, None):
                with self.subTest(catalog=catalog.__name__, scale=scale):
                    with self.assertRaisesRegex(ValueError, "another circuit"):
                        catalog(scale).validate(plan)

    def test_identity_rejects_changed_arguments_and_sample_flags(self) -> None:
        def catalog(condition: Condition, scale: float) -> prep.Catalog:
            return prep.Catalog.for_bench(
                use(ExampleBench(condition), ExampleBench.value.call(scale))
            )

        first = catalog(self.condition, 1.0)
        plan = prep.plan_stage(first, None, prep.Results(), self.root / "requests", 1)
        for other in (
            catalog(self.condition, 2.0),
            catalog(replace(self.condition, mismatch=True), 1.0),
        ):
            with self.assertRaises(ValueError):
                other.validate(plan)

    def test_incomplete_duplicate_and_corrupt_results_are_rejected(self) -> None:
        catalog = prep.Catalog(
            ExampleSpec(_block(), self.pdk, NoParameters()), estimated=()
        )
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        missing = preparation_pb2.Preparation()
        missing.CopyFrom(plan)
        del missing.invocations[-1]
        with self.assertRaisesRegex(ValueError, "coverage"):
            catalog.validate(missing)
        plan.invocations.append(plan.invocations[0])
        with self.assertRaisesRegex(ValueError, "coverage"):
            catalog.validate(plan)
        with self.assertRaisesRegex(ValueError, "missing simulation result"):
            prep.Results().read("missing", False)
        directory = self.root / "corrupt"
        directory.mkdir()
        (directory / "wrong.binpb").write_bytes(
            session_pb2.SessionResult(request_digest="another").SerializeToString()
        )
        with self.assertRaisesRegex(ValueError, "identity mismatch"):
            prep.Results([directory]).read("wrong", False)

    def test_adaptive_transitions_run_once_and_reuse_prior_requests(self) -> None:
        bench = AdaptiveBench(self.condition)
        catalog = prep.Catalog.for_bench(
            use(bench, getattr(AdaptiveBench, "adaptive").call())
        )
        first = prep.plan_stage(catalog, None, prep.Results(), self.root / "first", 3)
        directory = self._complete(self.root / "first", "results")
        first.seen_requests.extend(
            path.stem for path in (self.root / "first").iterdir()
        )
        results = prep.Results([directory])
        with patch.object(
            AdaptiveBench.adaptive, "advance", wraps=AdaptiveBench.adaptive.advance
        ) as advance:
            second = prep.plan_stage(catalog, first, results, self.root / "second", 3)
            self.assertEqual(list((self.root / "second").iterdir()), [])
            done = prep.plan_stage(catalog, second, results, self.root / "third", 3)
            again = prep.plan_stage(catalog, done, results, self.root / "fourth", 3)
            self.assertEqual(advance.call_count, 2)
        catalog.bind(("bench", 0), again, results)
        self.assertEqual(value_in(bench.adaptive(), "V"), 1.0)

    def test_stage_capacity_and_workflow_budget_are_enforced(self) -> None:
        bench = AdaptiveBench(self.condition, finish=4)
        catalog = prep.Catalog.for_bench(
            use(bench, getattr(AdaptiveBench, "adaptive").call())
        )
        with self.assertRaisesRegex(ValueError, "BUILD allocates"):
            prep.plan_stage(catalog, None, prep.Results(), self.root / "bad", 1)
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "first", 3)
        results = prep.Results([self._complete(self.root / "first", "results")])
        plan.seen_requests.extend(path.stem for path in (self.root / "first").iterdir())
        for stage in range(2):
            plan = prep.plan_stage(
                catalog, plan, results, self.root / f"next{stage}", 3
            )
        with self.assertRaisesRegex(ValueError, "stage budget"):
            prep.plan_stage(catalog, plan, results, self.root / "last", 3)

    def test_concurrent_local_preparation_runs_once(self) -> None:
        catalog = prep.Catalog(
            ExampleSpec(_block(), self.pdk, NoParameters()), estimated=()
        )
        plan = prep.plan_stage(catalog, None, prep.Results(), self.root / "requests", 1)
        results = prep.Results([self._complete(self.root / "requests", "results")])
        run = SpecRun(
            ExampleSpec(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
            estimated=(),
            stressed=(),
        )
        self.addCleanup(run.close)
        with patch(
            "ledare.spec.runner.preparation_lib.local", return_value=(plan, results)
        ) as local:
            with ThreadPoolExecutor(max_workers=8) as workers:
                list(workers.map(lambda _: run._prepare(), range(40)))
            self.assertEqual(local.call_count, 1)
            self.assertIs(run.prepared, plan)

    def test_failed_local_preparation_is_reported_and_not_retried(self) -> None:
        run = SpecRun(
            ExampleSpec(_block(), self.pdk, NoParameters()),
            spec_report_pb2.SpecReport(),
            estimated=(),
            stressed=(),
        )
        self.addCleanup(run.close)
        with patch(
            "ledare.spec.runner.preparation_lib.local",
            side_effect=RuntimeError("solver failed"),
        ) as local:
            self.assertTrue(reading.failures(run.run_test("test_first")))
            self.assertTrue(reading.failures(run.run_test("test_second")))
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
                    lambda number: results.read(str(number % 20), False).request_digest,
                    range(1000),
                )
            )
        self.assertEqual(read, [str(number % 20) for number in range(1000)])

    def test_empty_result_trees_can_be_absent_from_the_runfiles_manifest(self) -> None:
        with patch("ledare.spec.preparation.runfiles.Create") as create:
            create.return_value.Rlocation.side_effect = [None, str(self.root), None]
            results = prep.Results.from_runfiles(["stage0", "stage1"], ["stage2"])
        self.assertEqual(results.directories, (self.root,))
        self.assertEqual(results.mismatch_directories, ())
        with self.assertRaisesRegex(ValueError, "missing simulation result"):
            results.read("required", False)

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
                        raw=b"" if output.text else _raw(1),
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
                        "ledare.spec.preparation._ngspice",
                        return_value=("ngspice", {}),
                    ),
                    patch(
                        "ledare.spec.preparation.kernel.execute", side_effect=execute
                    ) as solve,
                ):
                    plan, results = prep.local(catalog, self.root / name, **options)
                self.assertEqual(solve.call_args.kwargs["timeout"], expected)
                catalog.bind(("bench", 0), plan, results)
                self.assertEqual(value_in(bench.value(), "V"), 1)
        with self.assertRaisesRegex(ValueError, "positive integer"):
            prep.local(catalog, self.root / "invalid", timeout=0)

    def test_local_preparation_simulates_each_session_with_its_models(self) -> None:
        roots: dict[str, Path] = {}

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            roots[kernel.digest(request)] = root
            return session_pb2.SessionResult(
                request_digest=kernel.digest(request),
                waveforms=[
                    session_pb2.Waveform(
                        name=output.name,
                        raw=b"" if output.text else _raw(1),
                    )
                    for output in request.outputs
                ],
            )

        catalog = prep.Catalog(
            ExampleSpec(_block(), self.pdk, NoParameters()),
            ["test_first", "test_population"],
            estimated=(),
        )
        with (
            patch("ledare.spec.preparation._ngspice", return_value=("ngspice", {})),
            patch("ledare.spec.preparation.kernel.execute", side_effect=execute),
        ):
            plan, results = prep.local(catalog, self.root / "local")
        for invocation in plan.invocations:
            for session in invocation.sessions:
                self.assertEqual(
                    roots[session.digest],
                    Path("/mismatch_models" if session.mismatch_models else "/models"),
                )
        self.assertEqual(len(plan.seen_mismatch_requests), 12)
        self.assertEqual(len(plan.seen_requests), 1)
        self.assertEqual(
            catalog.read(("test_first", 0), plan, results), {"value": _volts(1)}
        )
        self.assertEqual(
            catalog.read(("test_population", 0), plan, results),
            {"values": Samples((_volts(1.0),) * 12)},
        )

    def test_local_preparation_over_stages_simulates_once_with_each_models(
        self,
    ) -> None:
        """Over stages, `local` simulates a request that an earlier stage
        simulated with the same models no more, and one that it simulated
        with the other models again."""
        calls: list[tuple[str, Path]] = []

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: object, timeout: int
        ) -> session_pb2.SessionResult:
            calls.append((kernel.digest(request), root))
            return session_pb2.SessionResult(
                request_digest=kernel.digest(request),
                waveforms=[
                    session_pb2.Waveform(
                        name=output.name,
                        raw=b"" if output.text else _raw(1),
                    )
                    for output in request.outputs
                ],
            )

        for bench, method, roots in (
            (AdaptiveBench(self.condition, finish=2), "adaptive", ["/models"]),
            (SameDeckBench(self.condition), "twice", ["/models", "/mismatch_models"]),
        ):
            with self.subTest(method=method):
                calls.clear()
                catalog = prep.Catalog.for_bench(
                    use(bench, getattr(type(bench), method).call())
                )
                with (
                    patch(
                        "ledare.spec.preparation._ngspice",
                        return_value=("ngspice", {}),
                    ),
                    patch(
                        "ledare.spec.preparation.kernel.execute",
                        side_effect=execute,
                    ),
                ):
                    plan, results = prep.local(catalog, self.root / method)
                self.assertEqual(len({digest for digest, _ in calls}), 1)
                self.assertEqual([str(root) for _, root in calls], roots)
                catalog.bind(("bench", 0), plan, results)


if __name__ == "__main__":
    unittest.main()
