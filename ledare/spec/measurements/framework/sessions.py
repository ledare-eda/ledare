# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call's planned simulations simulated in process: written into one file
of simulations, compiled and solved by the PDK's two programs (`kernel.
execute`), each session held to what its read-backs found of what its
netlist states, and decoded by the runner's reader through the compile
program's index, each analysis naming its plot. The one way that a block's
bench test or characterization script (through data_run's `answered_alone`
and `measured`) and Ledare's tests (measured.py, the testing facade)
simulate a call's plan without a pool; a sweep's variant builds its pool and
its checks through Bazel (`ledare_sweep`), as a block's spec check does.

The results are read in this process (`simulated`), the vectors that they
name held in memory and the sessions' files removed once they are decoded;
or by a type's program (`kept`), the sessions' files kept where it reads
them (`decode.Kept`)."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ledare.pdk import pdk as pdk_lib
from ledare.sim import kernel, readback
from ledare.spec import preparation_pb2
from ledare.spec.measurements import _plots, protocol_pb2
from ledare.spec.measurements.framework import _decode
from ledare.spec.measurements.framework.decode import Kept, _owned
from ledare.spec.measurements.measurement_type import Results
from ledare.spec.measurements.protocol import ProtocolError, results_of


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


def batch(planned: Sequence[protocol_pb2.PlannedSimulation]) -> bytes:
    """`planned`'s simulations as one file of simulations, a
    `StageSimulations`' bytes: each fixture and each choice of an estimate
    once, equal by their bytes, and each simulation's positions renumbered
    into them, in `planned`'s order."""
    try:
        return _decode.batch(
            [
                simulation.simulation.SerializeToString(deterministic=True)
                for simulation in planned
            ]
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None


def simulated(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    pdk: pdk_lib.Pdk,
    invocation: str,
    *,
    solve: kernel.Solve = kernel.solve,
    timeout: int,
) -> Simulated:
    """The decoded results of `planned`'s simulations, one call's or
    several, in their order, each naming its plots, and the vectors that
    they name, held in memory: written into one file (`batch`), compiled by
    `pdk`'s compile program and each session solved by `solve` on its set's
    models within `timeout` seconds (`kernel.execute`), into a directory of
    the framework's own, which is removed once they are decoded and their
    vectors read; each held, as the pool holds a session before a
    measurement reads it, to what its session's read-backs found of what its
    netlist states, of every seed that the session simulated, naming the
    call `invocation`; and decoded by the runner's reader, by the labels
    that its bindings give its fixture's names and its probes. Merging them
    may give other sessions than a pool's stage, but each simulation the
    same member key, labels and plots' values. Raises kernel.SimulationError
    where a simulation doesn't compile or a session fails,
    readback.ReadbackError where a session's read-backs found what its
    netlist states otherwise, or read nothing back, and ProtocolError where
    a result doesn't decode."""
    results, held = _simulated(
        planned, pdk, invocation, solve=solve, timeout=timeout, into=None
    )
    return Simulated(tuple(results), _plots.MemoryPlots(held))


def kept(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    pdk: pdk_lib.Pdk,
    invocation: str,
    *,
    solve: kernel.Solve = kernel.solve,
    timeout: int,
    into: Kept,
) -> list[protocol_pb2.SimulationResult]:
    """The decoded results of `planned`'s simulations, as `simulated` makes
    them, each simulated and held to its read-back as it is there, each
    naming its plots among `into`'s directories, in a directory of its own
    that no other simulation shares, which keeps the session's files for a
    type's program to read (`Kept.keep`)."""
    results, _ = _simulated(
        planned, pdk, invocation, solve=solve, timeout=timeout, into=into
    )
    return results


def _simulated(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    pdk: pdk_lib.Pdk,
    invocation: str,
    *,
    solve: kernel.Solve,
    timeout: int,
    into: Kept | None,
) -> tuple[
    list[protocol_pb2.SimulationResult],
    list[tuple[str, str, str, int, list[tuple[int, bytes, bytes]]]],
]:
    """`planned`'s results (`simulated`), and the vectors that they name
    where `into` is none; the sessions kept in `into` where it is one."""
    ngspice, environment = kernel.ngspice()
    simulations = batch(planned)
    # A directory of the framework's own, which nothing but the two
    # programs write, and which stays as it is until it is decoded.
    with _owned() as directory:
        compiled = kernel.execute(
            simulations,
            pdk,
            ngspice,
            environment,
            timeout=timeout,
            directory=directory.path,
            solve=solve,
        )
        try:
            results, held, refusal = _decode.simulation_results(
                compiled.index,
                compiled.simulations,
                list(compiled.results),
                invocation,
                in_place=True,
                hold=into is None,
            )
        except ValueError as error:
            raise ProtocolError(str(error)) from None
        if refusal is not None:
            raise readback.ReadbackError(refusal)
        found = [protocol_pb2.SimulationResult.FromString(raw) for raw in results]
        if into is not None:
            # Each plot named by its session's own directory among `into`'s.
            renamed = into.keep(list(compiled.results))
            for result in found:
                for analysis in result.analyses:
                    place = analysis.plot
                    place.session = renamed[place.set, place.session]
    return found, held
