# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call's planned simulations simulated in process, each alone, unmerged:
its session run by the kernel on the models that it takes, held to what
ngspice read back of Ledare's estimate of each finger's stress, and decoded
by the runner's decoder, each analysis naming its plot. The one way that a
block's bench test or characterization script (through data_run's
`answered_alone` and `measured`) and Ledare's tests (measured.py) simulate a
call's plan without a pool; a sweep's variant builds its pool and its checks
through Bazel (`ledare_sweep`), as a block's spec check does.

The results are read in this process (`simulated`), the vectors that they
name held in memory and the session's files removed once they are decoded;
or by a type's program (`kept`), the session's files kept where it reads
them (`decode.Kept`)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.sim import kernel, session_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation, preparation_pb2
from ledare.spec.measurements import _plots, protocol_pb2
from ledare.spec.measurements.framework.decode import Kept, _owned, held, named
from ledare.spec.measurements.measurement_type import Results
from ledare.spec.measurements.protocol import results_of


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


@dataclass(frozen=True)
class Simulated:
    """A call's stage's decoded results, in its plan's order, each analysis
    naming its plot, and the vectors that they name, held in memory, which
    `results_of` and `program.respond` read them through in this process."""

    results: tuple[protocol_pb2.SimulationResult, ...]
    plots: _plots.MemoryPlots

    def read(self, state: preparation_pb2.WorkflowState | None = None) -> Results:
        """Its results as a type reads them, of a search's stage with its
        state `state`."""
        return results_of(self.results, state, self.plots)


def simulated(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk,
    invocation: str,
    *,
    execute: Execute,
    timeout: int,
) -> Simulated:
    """The decoded results of `planned`'s simulations, one call's, in their
    order, each naming its plots, and the vectors that they name, held in
    memory: each simulated alone by `execute` within `timeout` seconds, on
    `pdk`'s models or on the copy of them that deals mismatch where its
    session's plan says so (`PreparedSession.mismatch_models`), into a
    directory of its own, named by its request's digest, which is removed
    once it is decoded and its vectors read; held, as the pool holds a
    session before a measurement reads it, to what ngspice read back of
    Ledare's estimate of each finger's stress, of every seed that the
    session simulated, as its outputs name them (`preparation.
    check_read_back`), naming the call `invocation`; and decoded of
    `fixture` by the runner's decoder. Raises kernel.SimulationError where a
    session fails, and readback.ReadbackError where ngspice simulated a
    finger otherwise than its netlist states, or read nothing back of it."""
    ngspice, environment = kernel.ngspice()
    stressed = _stressed(planned)
    results = []
    plots = []
    for simulation in planned:
        # A directory of the framework's own, which nothing but the kernel
        # writes, and which stays as it is until its session is decoded.
        with _owned(simulation.session) as directory:
            _execute(
                simulation,
                stressed,
                pdk,
                invocation,
                execute=execute,
                timeout=timeout,
                ngspice=ngspice,
                environment=environment,
                directory=directory.path,
            )
            found = held(simulation.session, directory, fixture, simulation.probes)
        results.append(found.result)
        plots.append(found.plots)
    return Simulated(tuple(results), _plots.MemoryPlots.joined(plots))


def kept(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk,
    invocation: str,
    *,
    execute: Execute,
    timeout: int,
    into: Kept,
) -> list[protocol_pb2.SimulationResult]:
    """The decoded results of `planned`'s simulations, as `simulated` makes
    them, each naming its plots among `into`'s directories, which keep the
    sessions' files for a type's program to read: a session of a request
    whose results `into` holds already is the one there, simulated and held
    to its read-back as it was placed (`Kept.session`)."""
    ngspice, environment = kernel.ngspice()
    stressed = _stressed(planned)
    results = []
    for simulation in planned:

        def write(
            directory: Path, simulation: protocol_pb2.PlannedSimulation = simulation
        ) -> None:
            _execute(
                simulation,
                stressed,
                pdk,
                invocation,
                execute=execute,
                timeout=timeout,
                ngspice=ngspice,
                environment=environment,
                directory=directory,
            )

        place = into.session(simulation.session, write)
        results.append(named(simulation.session, place, fixture, simulation.probes))
    return results


def _stressed(
    planned: Sequence[protocol_pb2.PlannedSimulation],
) -> list[preparation_pb2.StressedSession]:
    """What `planned`'s sessions record of each finger's stress, which each
    session's read-back is held to."""
    return [
        simulation.stressed for simulation in planned if simulation.HasField("stressed")
    ]


def _execute(
    simulation: protocol_pb2.PlannedSimulation,
    stressed: Sequence[preparation_pb2.StressedSession],
    pdk: pdk_lib.Pdk,
    invocation: str,
    *,
    execute: Execute,
    timeout: int,
    ngspice: str,
    environment: Mapping[str, str],
    directory: Path,
) -> None:
    """`simulation` simulated by `execute` into `directory`, on the models
    that its session takes, and held to what ngspice read back of each
    finger's stress (`simulated`)."""
    result = execute(
        simulation.request,
        pdk_lib.mismatch_root(pdk)
        if simulation.session.mismatch_models
        else pdk_lib.models_root(pdk),
        ngspice,
        environment,
        timeout=timeout,
        directory=directory,
    )
    # Its text outputs, which its read-backs are.
    preparation.check_read_back(
        simulation.session,
        stressed,
        {wave.name: wave.raw for wave in result.waveforms},
        lambda: stress_estimates.coefficients(pdk),
        invocation,
        seeds=preparation.seeds([output.name for output in simulation.request.outputs]),
    )
