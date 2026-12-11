# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type's planned responses compiled in process by the PDK's compile
program, as the testing facade, `data_run.py` and `measured.py` compile a
call (proposals/done/pdk_packages.md, "In-process callers"): each planned
simulation written as a file of simulations of it alone, with its fixture
and its choices of estimates (`PlannedSimulation.simulation`), and each
call's simulations compiled together, as its own stage, so that a
simulation that doesn't compile, the compile program's exit 1, is that
call's `Response.error`, in the compile program's words, and fails no other
call. Simulating them (sessions.py) compiles them again, merged with what
else is simulated."""

from __future__ import annotations

import tempfile
from pathlib import Path

from ledare.pdk import pdk as pdk_lib
from ledare.sim import kernel, simulations_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import _decode
from ledare.spec.measurements.protocol import ProtocolError


def _planned(
    compile_inputs: protocol_pb2.CompileInputs,
    response: protocol_pb2.Response,
    simulator: kernel.Simulator,
) -> protocol_pb2.Response:
    """`response`, a call's plan of a stage, compiled: each of its plans as
    a `PlannedSimulation` of it alone, with its name, or its `error`, in
    the compile program's words, where the call's simulations don't
    compile."""
    planned = response.planned
    if planned.simulations:
        raise ProtocolError(
            f"response {response.id} already holds compiled simulations"
        )
    if not planned.plans:
        return protocol_pb2.Response(
            id=response.id, error="a stage must plan simulations"
        )
    try:
        alone = _decode.alone(
            compile_inputs.SerializeToString(deterministic=True),
            response.id,
            [plan.SerializeToString(deterministic=True) for plan in planned.plans],
            list(planned.names),
        )
        batch = _decode.batch(list(alone))
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    with tempfile.TemporaryDirectory(prefix="ledare-compile-") as temporary:
        try:
            kernel.compile_batch(batch, simulator, Path(temporary))
        except kernel.SimulationError as error:
            return protocol_pb2.Response(id=response.id, error=str(error))
    compiled = protocol_pb2.Planned(
        simulations=[
            protocol_pb2.PlannedSimulation(
                simulation=simulations_pb2.StageSimulations.FromString(found),
                probes=plan.probes,
            )
            for found, plan in zip(alone, planned.plans, strict=True)
        ]
    )
    if planned.HasField("state"):
        compiled.state.CopyFrom(planned.state)
    return protocol_pb2.Response(id=response.id, planned=compiled)


def compile_responses(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    pdk: pdk_lib.Pdk,
) -> protocol_pb2.Responses:
    """Compiles every planned response in `plans`, a type's, of its calls'
    fixtures and conditions in `compile_inputs`, with `pdk`'s compile
    program (`_planned`), passing `done` and `error` through and giving any
    other outcome its error. Raises ProtocolError where a response names a
    call that `compile_inputs` doesn't give, ValueError where the compile
    program refuses its command line, and OSError where its I/O fails."""
    simulator = kernel.simulator(pdk)
    compiled = protocol_pb2.Responses()
    for response in plans.responses:
        outcome = response.WhichOneof("outcome")
        if outcome in ("done", "error"):
            compiled.responses.append(response)
        elif outcome == "planned":
            compiled.responses.append(_planned(compile_inputs, response, simulator))
        else:
            compiled.responses.append(
                protocol_pb2.Response(
                    id=response.id,
                    error=f'response "{response.id}" has outcome "{outcome or "none"}", '
                    "expected planned, done or error",
                )
            )
    return compiled
