# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spec of data's tests' calls, made and answered in process on a block
under test, for the blocks' bench tests and characterization scripts,
which the lead keeps in process (proposals/done/bazel_sweeps.md, the lead's
decision 3): the runner's first round through its crate's extension,
`ledare.spec._runner`, the function that `spec_runner plan` calls, which
makes each type's calls of the tests that a test or a script names
(`calls`), or of one test at one condition (`call`); and a call answered
alone (`answered_alone`, `measured`), its plan and each advance by a fresh
instance of its type's class, as its program answers each file of calls
with an instance of its own (decisions/specs.md, "A measurement type holds
no state between calls, ..."), compiled by the PDK's compile program
(`compile_responses`), and each stage's simulations compiled and solved by
its two programs in process (`sessions.simulated`). A spec check's report is
its pool's targets' (ledare/spec/simulation.bzl), which a sweep's variant's
are too (`ledare_sweep`).
"""

from __future__ import annotations

import importlib
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, TypeVar

from google.protobuf.message import Message

from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.sim.compile import compile_pb2
from ledare.spec import _runner, data_spec_pb2
from ledare.spec.conditions import nominal
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import _plots, description_pb2, program, protocol_pb2
from ledare.spec.measurements.framework import sessions
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import bound_probes, fixture_view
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
                f"{kind.name}, which its calls are answered through: its "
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
    `test_<name>`, or all, read of the block's layout, so that a caller
    draws a layout for its block under test only where they read it."""
    return LayoutReads(*_runner.layout_reads(found.spec_path, found.spec, list(tests)))


def test_names(found: data_spec_pb2.DataSpec) -> list[str]:
    """The tests of the spec of data `found`, as its report names them,
    `test_<name>`, in their order."""
    return _runner.test_names(found.spec_path, found.spec)


@dataclass(frozen=True)
class PlannedCalls:
    """One type's first-round calls (`requests`, sent to the type's program)
    and compile inputs (`compile_inputs`, holding the full fixtures, the
    per-call conditions and the block's choices of the simulator's
    estimates, of which its plans' simulations are written)."""

    requests: protocol_pb2.Requests
    compile_inputs: protocol_pb2.CompileInputs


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
    ValueError where the files don't check against the block, or a test of
    `tests` isn't the spec's, naming its tests."""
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


def _answered_alone(
    made: Made,
    planned_calls: PlannedCalls,
    pdk: pdk_lib.Pdk,
    *,
    timeout: int = 3600,
) -> tuple[dict[str, protocol_pb2.Response], set[str]]:
    """Answers `planned_calls` in process and returns `(answered, formatted)`,
    where `formatted` holds the ids whose `Response.error` already carries the
    runner's planning/advancing error context."""
    requests = planned_calls.requests
    compile_inputs = planned_calls.compile_inputs
    conditions = {
        call.id: call.condition.SerializeToString(deterministic=True)
        for call in compile_inputs.calls
        if call.HasField("condition")
    }
    formatted: set[str] = set()

    def _format_error(
        response: protocol_pb2.Response, advance_stage: int | None
    ) -> protocol_pb2.Response:
        formatted.add(response.id)
        return protocol_pb2.Response(
            id=response.id,
            error=_runner.format_call_error(
                response.id,
                conditions.get(response.id),
                advance_stage,
                response.error,
            ),
        )

    def _compile(
        batch: protocol_pb2.Requests, plots: _plots.MemoryPlots | None = None
    ) -> protocol_pb2.Responses:
        return compile_responses(
            compile_inputs, program.respond(made(), batch, plots), pdk=pdk
        )

    planned = [
        _format_error(response, None)
        if response.WhichOneof("outcome") == "error"
        else response
        for response in _compile(requests).responses
    ]
    answered = {response.id: response for response in planned}
    by_id = {request.id: request for request in requests.requests}

    def simulated(
        request: protocol_pb2.Request,
        response: protocol_pb2.Response,
    ) -> sessions.Simulated:
        """The decoded results of `response`'s planned simulations, of
        `request`, in their order, compiled and solved as one stage, and the
        vectors that they name."""
        return sessions.simulated(
            response.planned.simulations,
            pdk,
            response.id,
            timeout=timeout,
        )

    def called(
        request: protocol_pb2.Request, plots: _plots.MemoryPlots
    ) -> protocol_pb2.Response:
        """The compiled response to an advance `request`, alone, by a fresh
        instance, its results read of `plots`."""
        advance_requests = protocol_pb2.Requests(
            views=requests.views,
            requests=[request],
        )
        (response,) = _compile(advance_requests, plots).responses
        return response

    extractions = []
    # Of each call to extract, the vectors that its last stage's results name.
    held: list[_plots.MemoryPlots] = []
    for response in planned:
        if response.WhichOneof("outcome") != "planned":
            continue
        request = by_id[response.id]
        found = simulated(request, response)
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
                        results=found.results,
                        stage=stage,
                    ),
                ),
                found.plots,
            )
            if response.WhichOneof("outcome") == "planned":
                found = simulated(request, response)
                stage += 1
            elif response.WhichOneof("outcome") == "done":
                state = response.done
        if response.WhichOneof("outcome") == "error":
            answered[request.id] = _format_error(response, stage)
            continue
        extractions.append(
            protocol_pb2.Request(
                id=request.id,
                parameters=request.parameters,
                fixture=request.fixture,
                extract=protocol_pb2.Extract(state=state, results=found.results),
            )
        )
        held.append(found.plots)
    if extractions:
        extracted = program.respond(
            made(),
            protocol_pb2.Requests(
                views=requests.views,
                requests=extractions,
            ),
            _plots.MemoryPlots.joined(held),
        ).responses
        answered.update({response.id: response for response in extracted})
    return answered, formatted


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
    advance ends it, as the runner advances it; each stage's simulations
    compiled and solved by the PDK's two programs with the models of the
    sets that its sessions take, and held, as the pool holds them, to what
    their sessions' read-backs found of what their netlists state, of every
    seed that a session simulated (`sessions.simulated`); or the error that
    its plan, an advance or its extraction gives. Each stage's results name
    their plots, as a spec check's do, and its advance or extraction reads
    the vectors that they name of memory (`_plots.MemoryPlots`), held of the
    sessions' files before they were removed: a stage's until its advance,
    and each call's last stage's until the extractions. So a script or a
    test runs a bench's instance as a spec's test calls it, or with its
    parameters changed, without the spec's expectations or a pool's other
    calls. Raises kernel.SimulationError where a simulation doesn't compile
    or a session fails, and readback.ReadbackError where a session's
    read-backs found what its netlist states otherwise, or read nothing
    back."""
    answered, _ = _answered_alone(made, planned_calls, pdk, timeout=timeout)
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
            fixtures={
                request.fixture: planned_type.compile_inputs.fixtures[request.fixture]
            },
            calls=[compile_call],
            estimates=planned_type.compile_inputs.estimates,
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
        changed.views[request.fixture].CopyFrom(
            fixture_view(
                compile_inputs.fixtures[request.fixture],
                probes=bound_probes(parameters),
            )
        )
    return PlannedCalls(
        requests=changed,
        compile_inputs=compile_inputs,
    )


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
    answered, formatted = _answered_alone(made, planned_calls, pdk, timeout=timeout)
    (response,) = answered.values()
    if response.WhichOneof("outcome") != "result":
        if response.id in formatted:
            raise ValueError(response.error)
        raise ValueError(f"{response.id}: {response.error}")
    return unpack(response.result, kind)
