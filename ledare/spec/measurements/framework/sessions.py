# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call's planned simulations simulated in process, each alone, unmerged:
its session run by the kernel on the models that it takes, held to what
ngspice read back of Ledare's estimate of each finger's stress, and decoded
by the runner's decoder. The one way that a block's bench test or
characterization script (through data_run's `answered_alone` and
`measured`) and Ledare's tests (measured.py) simulate a call's plan without
a pool; a sweep's variant builds its pool and its checks through Bazel
(`ledare_sweep`), as a block's spec check does."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Protocol

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.sim import kernel, session_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.decode import _owned, simulation_result


class Execute(Protocol):
    """How a session is simulated into the directory that its caller gives:
    `kernel.execute`, or `session_cache.execute`, which shares a session's
    result within a test's run, as Ledare's tests of Monte Carlo samples and
    of the PDKs' conformance share theirs."""

    def __call__(
        self,
        request: session_pb2.SessionRequest,
        model_root: Path,
        ngspice: str,
        environment: Mapping[str, str],
        *,
        timeout: int | None,
        directory: Path,
    ) -> session_pb2.SessionResult: ...


def simulated(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk,
    decoded_on: pdk_lib.Pdk | None,
    invocation: str,
    *,
    execute: Execute,
    timeout: int,
) -> list[protocol_pb2.SimulationResult]:
    """The decoded results of `planned`'s simulations, one call's, in their
    order: each simulated alone by `execute` within `timeout` seconds, on
    `pdk`'s models or on the copy of them that deals mismatch where its
    session's plan says so (`PreparedSession.mismatch_models`), into a
    directory of its own, which is removed once it is decoded; held, as the
    pool holds a session before a measurement reads it, to what ngspice read
    back of Ledare's estimate of each finger's stress, of every seed that the
    session simulated, as its outputs name them (`preparation.
    check_read_back`), naming the call `invocation`; and decoded of `fixture`
    on `decoded_on`, a PDK's descriptor and its simulator's configuration,
    by the runner's decoder. Raises kernel.SimulationError
    where a session fails, and readback.ReadbackError where ngspice simulated
    a finger otherwise than its netlist states, or read nothing back of
    it."""
    ngspice, environment = kernel.ngspice()
    stressed = [
        simulation.stressed for simulation in planned if simulation.HasField("stressed")
    ]
    results = []
    for simulation in planned:
        # A directory of the framework's own, which nothing but the kernel
        # writes, and which stays as it is until its session is decoded.
        with _owned() as directory:
            result = execute(
                simulation.request,
                pdk_lib.mismatch_root(pdk)
                if simulation.session.mismatch_models
                else pdk_lib.models_root(pdk),
                ngspice,
                environment,
                timeout=timeout,
                directory=directory.path,
            )
            # Its text outputs, which its read-backs are.
            preparation.check_read_back(
                simulation.session,
                stressed,
                {wave.name: wave.raw for wave in result.waveforms},
                lambda: stress_estimates.coefficients(pdk),
                invocation,
                seeds=preparation.seeds(
                    [output.name for output in simulation.request.outputs]
                ),
            )
            results.append(
                simulation_result(
                    simulation.session,
                    directory,
                    fixture,
                    decoded_on,
                    simulation.probes,
                )
            )
    return results
