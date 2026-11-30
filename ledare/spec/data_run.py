# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spec of data's tests, run in process on a block under test, as a spec
check's actions run them (ledare/spec/simulation.bzl), for a sweep's
variant (ledare/sweep/sweep.py; decisions/specs.md, "A sweep runs a spec
of data's tests through the runner's crate in process, ..."): the runner's
steps through its crate's extension, `ledare.spec._runner`, each the
function that a command of `spec_runner` calls; each type's calls answered
by `program.respond`, which its program's `serve` calls, a fresh instance of
its class for each round's calls, as its program answers each file of calls
with an instance of its own (decisions/specs.md, "A measurement type holds no
state between calls, ..."), and each planning or advance round's plans
compiled through the Rust deck compiler's `compile_bytes`; each round's
plan merged by the pool's merge tool, as `preparation.local` merges a
Python pool's; and each session simulated through the run's session cache
(`session_cache.execute`), so that a sweep's variants share their results,
a Python spec's among them. So a variant's report is the report that the
spec check of its block, parameters and layout writes.

A round whose previous plan has every invocation complete is copied, as the
pool's planning tool copies it, without the runner's gathering; and a
round's results are its merged sessions', each simulated, as the pool's
solver actions simulate them, under its request's name.
"""

from __future__ import annotations

import importlib
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf.message import Message

from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.quantity.quantity import value_in
from ledare.sim import session_cache, session_pb2
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import _ngspice
from ledare.spec import _runner, data_spec_pb2, preparation, spec_report_pb2
from ledare.spec.conditions import nominal
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import description_pb2, program, protocol_pb2
from ledare.spec.measurements.framework.compile_rust import compile_bytes
from ledare.spec.measurements.framework.decode import (
    bound_probes,
    fixture_view,
    simulation_result,
)
from ledare.spec.measurements.measurement_type import MeasurementType
from ledare.spec.measurements.protocol import pack, unpack
from ledare.spec.preparation_pb2 import WorkflowState

# A type's class, which makes an instance of it without arguments, as its
# program makes one.
Made = Callable[[], MeasurementType[Any, Any]]

M = TypeVar("M", bound=Message)


def measurement_types(found: data_spec_pb2.DataSpec) -> dict[str, Made]:
    """Each type of the spec of data `found`, by its name, its class: the
    attribute of its module that its description's `type` names. Raises
    ValueError for a type of no module, of a module without the class, and
    of a class whose description isn't the one that `found` holds, which a
    stale file or another class of the name would give."""
    made: dict[str, Made] = {}
    for kind in found.types:
        if not kind.module:
            raise ValueError(
                f"{found.spec_path}: the spec of data names no module of its type "
                f"{kind.name}, which a sweep answers its calls through: its "
                "spec_data's types give each one"
            )
        described = description_pb2.Description.FromString(kind.description)
        made_class = getattr(importlib.import_module(kind.module), described.type, None)
        if not isinstance(made_class, type):
            raise ValueError(
                f"{kind.module} has no class {described.type}, which the type "
                f"{kind.name} of {found.spec_path}'s spec of data is"
            )
        if program.describe(made_class()) != described:
            raise ValueError(
                f"{kind.module}.{described.type} isn't the type {kind.name} that "
                f"{found.spec_path}'s spec of data describes"
            )
        made[kind.name] = made_class
    return made


@dataclass(frozen=True)
class LayoutReads:
    """What a spec's tests read of a block's layout: its size, an
    expectation's `layout().area` or `layout().width`; its fingers' places,
    which a population
    of the gradients' cases shifts; an extracted block's units, by which
    a Monte Carlo sample deals its mismatch, which `places.attach` finds
    with its places; and its wiring's coupling into a sensitive net, an
    expectation's `layout().coupling["ibias"]`, of the block under test,
    extracted or not."""

    area: bool
    gradients: bool
    samples: bool
    coupling: bool

    def places(self, extracted: bool) -> bool:
        """Whether a block under test, `extracted` from its layout or not,
        carries its places: where a test shifts its fingers, or deals an
        extracted block's mismatch by its units."""
        return self.gradients or (extracted and self.samples)


def layout_reads(found: data_spec_pb2.DataSpec, tests: Sequence[str]) -> LayoutReads:
    """What the tests of the spec of data `found` that `tests` names,
    `test_<name>`, or all, read of the block's layout, so that a sweep draws
    a variant's layout for its block under test only where they read it,
    as a Python spec's run draws it only where a test asks."""
    return LayoutReads(*_runner.layout_reads(found.spec_path, found.spec, list(tests)))


def test_names(found: data_spec_pb2.DataSpec) -> list[str]:
    """The tests of the spec of data `found`, as its report names them,
    `test_<name>`, in their order."""
    return _runner.test_names(found.spec_path, found.spec)


def answered(types: Mapping[str, Made], calls: Mapping[str, bytes]) -> list[bytes]:
    """Each type's responses to its calls of `calls`, as bytes, in the
    types' names' order, each type's by a fresh instance of its class, as
    its program answers a file of calls: none of a type that has none,
    which a pool's answering tool answers without starting its program."""
    return [
        program.respond(
            types[name](), protocol_pb2.Requests.FromString(calls[name])
        ).SerializeToString(deterministic=True)
        for name in sorted(calls)
        if calls[name]
    ]


@dataclass(frozen=True)
class PlannedCalls:
    """One type's first-round calls (`requests`, sent to the type's program)
    and compile inputs (`compile_inputs`, holding the PDK, full fixtures and
    per-call conditions for the deck compiler and decoder)."""

    requests: protocol_pb2.Requests
    compile_inputs: protocol_pb2.CompileInputs


def _plan_and_compile(
    types: Mapping[str, Made],
    calls: Mapping[str, bytes],
    compile_inputs: Mapping[str, bytes],
    *,
    subset: bool = False,
) -> tuple[list[bytes], list[bytes]]:
    """Each type's plan responses (`program.respond`) and compiled responses
    (`compile_bytes`) to its planning or advance calls, in the types' names'
    order; none of a type that has no calls."""
    plans_out: list[bytes] = []
    compiled_out: list[bytes] = []
    for name in sorted(calls):
        if not calls[name]:
            continue
        requests_bytes = calls[name]
        plans_bytes = program.respond(
            types[name](), protocol_pb2.Requests.FromString(requests_bytes)
        ).SerializeToString(deterministic=True)
        plans_out.append(plans_bytes)
        compiled_out.append(
            compile_bytes(compile_inputs[name], plans_bytes, subset=subset)
        )
    return plans_out, compiled_out


def compiled(
    types: Mapping[str, Made],
    calls: Mapping[str, bytes],
    compile_inputs: Mapping[str, bytes],
    *,
    subset: bool = False,
) -> list[bytes]:
    """Each type's compiled responses to its planning or advance calls of
    `calls`, as bytes, in the types' names' order: answered by a fresh
    instance of its class (`program.respond`) and compiled by the deck
    compiler (`compile_bytes`); none of a type that has no calls."""
    _, compiled_out = _plan_and_compile(types, calls, compile_inputs, subset=subset)
    return compiled_out


def _runner_of(
    found: data_spec_pb2.DataSpec,
    block: dut_pb2.BlockUnderTest,
    tests: Sequence[str],
) -> _runner.Runner:
    """The runner of the spec of data `found`'s tests that `tests` names,
    `test_<name>`, or all, on `block`."""
    return _runner.Runner(
        found.bench_path,
        found.bench,
        found.spec_path,
        found.spec,
        found.descriptors,
        [(kind.name, kind.description) for kind in found.types],
        found.parameters_type,
        found.requirements_type,
        block.SerializeToString(deterministic=True),
        list(tests),
    )


def calls(
    found: data_spec_pb2.DataSpec,
    block: dut_pb2.BlockUnderTest,
    tests: Sequence[str],
) -> dict[str, PlannedCalls]:
    """Each type's calls and compile inputs of the first round of the spec of
    data `found`'s tests that `tests` names, `test_<name>`, or all, on `block`,
    by the type's name, of each type that they call, as the runner makes them:
    a request of each instance that the tests measure at each of their
    conditions, its parameters resolved there, and the fixtures and conditions
    in its `CompileInputs`. A script or a test picks one by its condition,
    changes its parameters if it will, and runs it (`answered_alone`). Raises
    ValueError as `run` does."""
    raw_calls, raw_inputs = _runner_of(found, block, tests).plan()
    planned: dict[str, PlannedCalls] = {}
    for name, given in raw_calls.items():
        requests = protocol_pb2.Requests.FromString(given)
        if requests.requests:
            planned[name] = PlannedCalls(
                requests=requests,
                compile_inputs=protocol_pb2.CompileInputs.FromString(raw_inputs[name]),
            )
    return planned


def answered_alone(
    made: Made,
    planned_calls: PlannedCalls,
    pdk: pdk_lib.Pdk,
    *,
    timeout: int = 3600,
) -> dict[str, protocol_pb2.Response]:
    """The response to each request of `planned_calls`, one type's calls
    (`calls`), on `pdk`, by its id: its result, extracted by a fresh
    instance of `made` from its plan's simulations, which another planned,
    and of a search, from its last stage's, each stage after its plan's
    planned by an advance of the stage before, from its results and its
    state, by a fresh instance too, at the plan's condition, until an
    advance ends it, as the runner advances it; each simulation simulated
    alone, unmerged, through the run's session cache with the models that
    its session takes (`PreparedSession.mismatch_models`), and held, as the
    pool holds it, to what ngspice read back of Ledare's estimate of each
    finger's stress, by the PDK's coefficients of it
    (`preparation.check_read_back`); or the error that its plan, an advance
    or its extraction gives. So a script or a test runs a bench's instance
    as a spec's test calls it, or with its parameters changed, without the
    spec's expectations or a pool's merging. Raises
    kernel.SimulationError where a session fails, and
    readback.ReadbackError where ngspice simulated a finger otherwise than
    its netlist states, or read nothing back of it."""
    requests = planned_calls.requests
    compile_inputs = planned_calls.compile_inputs
    inputs_bytes = compile_inputs.SerializeToString(deterministic=True)

    def _compile(
        batch: protocol_pb2.Requests, *, subset: bool = False
    ) -> protocol_pb2.Responses:
        plans = program.respond(made(), batch)
        return protocol_pb2.Responses.FromString(
            compile_bytes(
                inputs_bytes,
                plans.SerializeToString(deterministic=True),
                subset=subset,
            )
        )

    planned = _compile(requests).responses
    answered = {response.id: response for response in planned}
    ngspice, environment = _ngspice()
    by_id = {request.id: request for request in requests.requests}

    def simulated(
        request: protocol_pb2.Request,
        response: protocol_pb2.Response,
    ) -> list[protocol_pb2.SimulationResult]:
        """The decoded results of `response`'s planned simulations, in their
        order."""
        stressed = [
            simulation.stressed
            for simulation in response.planned.simulations
            if simulation.HasField("stressed")
        ]
        fixture = compile_inputs.fixtures[request.fixture]
        descriptor = compile_inputs.pdk if compile_inputs.HasField("pdk") else None
        results = []
        for simulation in response.planned.simulations:
            result = session_cache.execute(
                simulation.request,
                pdk_lib.mismatch_root(pdk)
                if simulation.session.mismatch_models
                else pdk_lib.models_root(pdk),
                ngspice,
                environment,
                timeout=timeout,
            )
            # As the pool holds a session before a measurement reads it.
            preparation.check_read_back(
                simulation.session,
                stressed,
                {wave.name: wave.raw for wave in result.waveforms},
                lambda: stress_estimates.coefficients(pdk),
                response.id,
            )
            results.append(
                simulation_result(
                    simulation.session,
                    result,
                    fixture,
                    descriptor,
                    simulation.probes,
                )
            )
        return results

    def called(request: protocol_pb2.Request) -> protocol_pb2.Response:
        """The compiled response to an advance `request`, alone, by a fresh
        instance."""
        advance_requests = protocol_pb2.Requests(
            views=requests.views,
            requests=[request],
        )
        (response,) = _compile(advance_requests, subset=True).responses
        return response

    extractions = []
    for response in planned:
        if response.WhichOneof("outcome") != "planned":
            continue
        request = by_id[response.id]
        results = simulated(request, response)
        stage = 1
        state: WorkflowState | None = None
        # A search's stages, each advanced from the one before.
        while response.planned.HasField("state"):
            response = called(
                protocol_pb2.Request(
                    id=request.id,
                    parameters=request.parameters,
                    fixture=request.fixture,
                    advance=protocol_pb2.Advance(
                        state=response.planned.state,
                        results=results,
                        stage=stage,
                    ),
                )
            )
            if response.WhichOneof("outcome") == "planned":
                results = simulated(request, response)
                stage += 1
            elif response.WhichOneof("outcome") == "done":
                state = response.done
        if response.WhichOneof("outcome") == "error":
            answered[request.id] = response
            continue
        extractions.append(
            protocol_pb2.Request(
                id=request.id,
                parameters=request.parameters,
                fixture=request.fixture,
                extract=protocol_pb2.Extract(state=state, results=results),
            )
        )
    if extractions:
        extracted = program.respond(
            made(),
            protocol_pb2.Requests(
                views=requests.views,
                requests=extractions,
            ),
        ).responses
        answered.update({response.id: response for response in extracted})
    return answered


def call(
    found: data_spec_pb2.DataSpec,
    block: dut_pb2.BlockUnderTest,
    test: str,
    pdk: pdk_lib.Pdk,
    *,
    supply_scale: float = 1.0,
    sample: int = 0,
    swept: Mapping[str, float] | None = None,
) -> PlannedCalls:
    """The call of the instance that the spec of data `found`'s test `test`,
    `test_<name>`, measures on `block` (`calls`), at `pdk`'s nominal corner
    and temperature, `supply_scale` and the test's own axes `swept`, each in
    1, and of its Monte Carlo sample `sample`, 0 for none: its request alone,
    with its fixture and compile inputs, which `answered_alone` or `measured`
    runs. Raises ValueError where the test calls none there, or several."""
    (typical,) = nominal.resolve(pdk)
    wanted = dict(swept or {})
    given: list[
        tuple[PlannedCalls, protocol_pb2.Request, protocol_pb2.CompileCall]
    ] = []
    for planned_type in calls(found, block, [test]).values():
        compile_by_id = {c.id: c for c in planned_type.compile_inputs.calls}
        for request in planned_type.requests.requests:
            compile_call = compile_by_id[request.id]
            if _at(
                compile_call.condition,
                typical.corner,
                typical.passive_corner,
                typical.temperature_c,
                supply_scale,
                sample,
                wanted,
            ):
                given.append((planned_type, request, compile_call))
    if len(given) != 1:
        raise ValueError(
            f"{test} calls {len(given)} instances at the nominal corner and "
            f"temperature, the supply's scale {supply_scale:g}, sample {sample} "
            f"and {wanted}, not one"
        )
    ((planned_type, request, compile_call),) = given
    return PlannedCalls(
        requests=protocol_pb2.Requests(
            requests=[request],
            views={
                request.fixture: planned_type.requests.views[request.fixture],
            }
            if request.fixture in planned_type.requests.views
            else {},
        ),
        compile_inputs=protocol_pb2.CompileInputs(
            pdk=planned_type.compile_inputs.pdk
            if planned_type.compile_inputs.HasField("pdk")
            else None,
            fixtures={
                request.fixture: planned_type.compile_inputs.fixtures[request.fixture]
            },
            calls=[compile_call],
        ),
    )


def _at(
    condition: compile_pb2.Condition,
    corner: str,
    passive_corner: str,
    temperature_c: float,
    supply_scale: float,
    sample: int,
    swept: Mapping[str, float],
) -> bool:
    """Whether `condition` is at `corner`, the passives' `passive_corner`,
    `temperature_c`, `supply_scale` and no gradient, of Monte Carlo sample
    `sample`, and at the block's own axes `swept`, each in 1."""
    return (
        condition.corner == corner
        and condition.passive_corner == passive_corner
        and not condition.HasField("gradient")
        and value_in(condition.temperature, "degC") == temperature_c
        and value_in(condition.supply_scale, "1") == supply_scale
        and condition.sample == sample
        and {found.name: value_in(found.quantity, "1") for found in condition.swept}
        == swept
    )


def parameters_of(planned_calls: PlannedCalls, kind: type[M]) -> M:
    """The parameters, of type `kind`, of `planned_calls`, one call (`call`)."""
    (request,) = planned_calls.requests.requests
    return unpack(request.parameters, kind)


def with_parameters(planned_calls: PlannedCalls, parameters: Message) -> PlannedCalls:
    """`planned_calls`, one call (`call`), with its parameters `parameters`,
    rebuilding its fixture's view for `parameters`' bound probes."""
    changed = protocol_pb2.Requests()
    changed.CopyFrom(planned_calls.requests)
    (request,) = changed.requests
    request.parameters.CopyFrom(pack(parameters))
    compile_inputs = planned_calls.compile_inputs
    if request.fixture in compile_inputs.fixtures:
        pdk = compile_inputs.pdk if compile_inputs.HasField("pdk") else None
        changed.views[request.fixture].CopyFrom(
            fixture_view(
                compile_inputs.fixtures[request.fixture],
                pdk,
                bound_probes(parameters),
            )
        )
    return PlannedCalls(requests=changed, compile_inputs=compile_inputs)


def measured(
    made: Made,
    planned_calls: PlannedCalls,
    pdk: pdk_lib.Pdk,
    kind: type[M],
    *,
    timeout: int = 3600,
) -> M:
    """The result, of type `kind`, of `planned_calls`, one call (`call`) of
    the type whose class is `made`, on `pdk`, run alone, a search through its
    advances, each session at most `timeout` seconds (`answered_alone`);
    raises ValueError with the error that its type gives instead."""
    (response,) = answered_alone(made, planned_calls, pdk, timeout=timeout).values()
    if response.WhichOneof("outcome") != "result":
        raise ValueError(f"{response.id}: {response.error}")
    return unpack(response.result, kind)


def _simulated(
    sessions: Path,
    out: Path,
    root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    timeout: int,
) -> None:
    """Each session of a merged round in `sessions` simulated with the
    models in `root`, its result in `out` under its request's name, as a
    pool's solver actions write them; through the run's session cache, in
    the order of this process's (`session_cache.spread`), as many at once
    as LEDARE_WORKERS allows."""
    out.mkdir()
    names = sorted(path.name for path in sessions.iterdir())

    def simulate(name: str) -> None:
        request = session_pb2.SessionRequest.FromString((sessions / name).read_bytes())
        result = session_cache.execute(
            request, root, ngspice, environment, timeout=timeout
        )
        (out / name).write_bytes(result.SerializeToString(deterministic=True))

    map_conditions(simulate, session_cache.spread(names))


def run(
    found: data_spec_pb2.DataSpec,
    types: Mapping[str, Made],
    block: dut_pb2.BlockUnderTest,
    pdk: pdk_lib.Pdk,
    tests: Sequence[str],
    directory: Path,
    *,
    timeout: int = 3600,
) -> spec_report_pb2.SpecReport:
    """The report of the spec of data `found`'s tests that `tests` names,
    `test_<name>`, or all, on `block`, the block under test on `pdk` (the
    `BlockUnderTest` that `dut.block_under_test` builds), its types
    `types`, by their names (`measurement_types`), its rounds' files
    written in `directory`, which exists; each session at most `timeout`
    seconds. Raises ValueError where the files don't check against the
    block, a call can't be made or a round can't be gathered, as a check's
    actions fail; and kernel.SimulationError where a session fails."""
    runner = _runner_of(found, block, tests)
    stages = runner.stages()
    first, first_inputs = runner.plan()
    calls: Mapping[str, bytes] = first
    ngspice, environment = _ngspice()
    roots = {False: pdk_lib.models_root(pdk), True: pdk_lib.mismatch_root(pdk)}
    results: dict[bool, list[str]] = {False: [], True: []}
    stage_plans: list[tuple[int, bytes]] = []
    previous: bytes | None = None
    for stage in range(stages + 1):
        if previous is not None:
            # A search's advances of its last stage.
            calls = runner.advance(
                previous,
                first,
                first_inputs,
                results[False],
                results[True],
                [(s, b) for s, b in stage_plans if s == stage],
            )
        round_plans, round_compiled = _plan_and_compile(
            types, calls, first_inputs, subset=stage > 0
        )
        if stage < stages:
            stage_plans.extend((stage + 1, b) for b in round_plans)
        plan, requests = runner.gather(
            first, first_inputs, round_compiled, previous, stage == stages
        )
        manifest = directory / f"stage_{stage}_plan.binpb"
        manifest.write_bytes(plan)
        request_dir = directory / f"stage_{stage}_plan_requests"
        request_dir.mkdir()
        for digest, request in requests.items():
            (request_dir / f"{digest}.binpb").write_bytes(request)
        sessions = {
            False: directory / f"requests_{stage}",
            True: directory / f"mismatch_requests_{stage}",
        }
        previous = preparation.merge(
            manifest, request_dir, sessions[False], sessions[True]
        ).SerializeToString(deterministic=True)
        if stage == stages:
            break
        for dealt, name in ((False, "results"), (True, "mismatch_results")):
            out = directory / f"{name}_{stage}"
            _simulated(
                sessions[dealt], out, roots[dealt], ngspice, environment, timeout
            )
            results[dealt].append(str(out))
    assert previous is not None
    extractions, refused = runner.extract(
        previous, first, first_inputs, results[False], results[True], stage_plans
    )
    return spec_report_pb2.SpecReport.FromString(
        runner.report(
            previous,
            results[False],
            results[True],
            [*answered(types, extractions), refused],
        )
    )
