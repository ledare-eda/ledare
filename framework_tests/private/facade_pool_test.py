# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The testing facade against a real adaptive pool (proposals/pdk_packages.md,
"Step 6's gate", the testing facade's case): the simulations of the
StrongARM's sky130A spec pool's search, its `systematic_offset` test's
`decision_threshold` brackets, which advance over the pool's stages, each of
two of its invocations simulated in this process through the facade by the
PDK's two programs, which the Rust driver runs (ledare/sim/driver.rs), give
the member key, the labels of what they read and the decoded values that the
pool's own results give, read through each stage's index by the runner's
reader (`_decode.simulation_results`): each alone (`measured.alone`,
`testing.simulate`) and a stage's together, as a stage of the pool
(`testing.simulate`, `measured.simulated`). The sessions that hold them may
differ, as members merge otherwise alone than in the pool's stage; what each
simulation reads may not."""

from __future__ import annotations

import os
import unittest
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block
from ledare.sim import index_pb2, session_testing, simulations_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import _decode, measured, sessions
from ledare.spec.measurements.framework.decode import kept_results
from ledare.spec.measurements.testing import testing as facade

_PDK = "sky130A"

# A vector that a simulation reads: its label, its plot's column's name,
# and its values, its real and its imaginary parts' bytes, the latter empty
# of a real plot's.
_Read = tuple[str, bytes, bytes]


@dataclass(frozen=True)
class _Stages:
    """The pool's stages, as its readers are given them (`pool_stages`)."""

    compiled: list[Path]
    simulations: list[Path]
    results: list[tuple[str, int, Path]]

    def directory(self, set_name: str, stage: int) -> Path:
        """The results of the set `set_name` of the stage `stage`."""
        (found,) = [
            path for name, at, path in self.results if (name, at) == (set_name, stage)
        ]
        return found


def _stages() -> _Stages:
    found = runfiles.Create()
    assert found is not None

    def located(path: str) -> Path:
        where = found.Rlocation(ledare_runfiles.own_path(path))
        assert where is not None, path
        return Path(where)

    listed = Path(found.Rlocation(os.environ["POOL_STAGES"]) or "")
    compiled: list[Path] = []
    simulations: list[Path] = []
    results: list[tuple[str, int, Path]] = []
    for line in listed.read_text().splitlines():
        kind, _, rest = line.partition(" ")
        if kind == "compiled":
            compiled.append(located(rest))
        elif kind == "simulations":
            simulations.append(located(rest))
        else:
            set_name, stage, path = rest.split(" ")
            results.append((set_name, int(stage), located(path)))
    return _Stages(compiled, simulations, results)


def _alone(
    stage: simulations_pb2.StageSimulations, position: int
) -> protocol_pb2.PlannedSimulation:
    """The stage's simulation at `position` as a file of simulations of it
    alone, its fixture and its choices of estimates, as a type's call's
    plan is compiled (`compile_responses`)."""
    simulation = stage.simulations[position]
    alone = simulations_pb2.StageSimulations(
        fixtures=[stage.fixtures[simulation.fixture]],
        estimates=[stage.estimates[at] for at in simulation.estimates],
    )
    found = alone.simulations.add()
    found.CopyFrom(simulation)
    found.fixture = 0
    found.position = 0
    del found.estimates[:]
    found.estimates.extend(range(len(simulation.estimates)))
    return protocol_pb2.PlannedSimulation(simulation=alone)


def _series(analysis: protocol_pb2.AnalysisResult) -> list[int]:
    """The vectors that `analysis` reads, in order: its sweep, its nets',
    its sources', its probes' and its noise spectra's."""
    found = [analysis.sweep]
    found += [named.values for named in analysis.voltages]
    found += [named.values for named in analysis.currents]
    found += [probe.values for probe in analysis.probes]
    for spectrum in ("output_noise", "input_noise"):
        if analysis.HasField(spectrum):
            found.append(getattr(analysis, spectrum))
    return [series.vector for series in found]


def _parts(values: np.ndarray) -> tuple[bytes, bytes]:
    """A vector's values as its real and its imaginary parts' bytes, as the
    measurement API's plots give them."""
    if np.iscomplexobj(values):
        return (
            np.ascontiguousarray(values.real, dtype=np.float64).tobytes(),
            np.ascontiguousarray(values.imag, dtype=np.float64).tobytes(),
        )
    return np.ascontiguousarray(values, dtype=np.float64).tobytes(), b""


def _read(
    result: protocol_pb2.SimulationResult, directory: "_Directory"
) -> list[list[_Read]]:
    """What `result` reads, of each analysis, each vector its label and its
    values, of its plots' files where `directory` finds them."""
    found = []
    for analysis in result.analyses:
        place = analysis.plot
        plot = session_testing.plot(directory(place.set, place.session) / place.file)
        found.append(
            [
                (plot.variables[at], *_parts(plot.in_order[at]))
                for at in _series(analysis)
            ]
        )
    return found


class _Directory:
    """Where a session's directory is, by its set and its name."""

    def __call__(self, set_name: str, session: str) -> Path:
        raise NotImplementedError


class _Pooled(_Directory):
    def __init__(self, stages: _Stages, index: index_pb2.Compiled) -> None:
        self.stages = stages
        self.by_session = {
            (member.set, member.session): member.stage for member in index.members
        }

    def __call__(self, set_name: str, session: str) -> Path:
        stage = self.by_session[set_name, session]
        return self.stages.directory(set_name, stage) / session


class _Kept(_Directory):
    def __call__(self, set_name: str, session: str) -> Path:
        return kept_results().directory(set_name) / session


class FacadePoolTest(unittest.TestCase):
    def test_the_facade_reads_what_the_pool_read(self) -> None:
        stages = _stages()
        pdk = pdk_testing.load(_PDK)
        chosen = _searched(stages)
        searched = 0
        for number, (compiled, simulations) in enumerate(
            zip(stages.compiled, stages.simulations, strict=True)
        ):
            index = index_pb2.Compiled.FromString(compiled.read_bytes())
            stage = simulations_pb2.StageSimulations.FromString(
                simulations.read_bytes()
            )
            positions = [
                position
                for position, simulation in enumerate(stage.simulations)
                if simulation.invocation in chosen
            ]
            if not positions:
                continue
            raw, _, refusal = _decode.simulation_results(
                compiled,
                simulations,
                [(name, path) for name, _, path in stages.results],
                "pool",
                earlier=list(
                    zip(stages.compiled[:number], stages.simulations[:number])
                ),
            )
            self.assertIsNone(refusal)
            pooled = [protocol_pb2.SimulationResult.FromString(found) for found in raw]
            planned = [_alone(stage, position) for position in positions]
            fixture = stage.fixtures[stage.simulations[positions[0]].fixture]
            testbench = Block(fixture.testbench)
            together = facade.simulate(planned, testbench, pdk=_PDK, timeout=600)
            in_memory = measured.simulated(planned, fixture, pdk, timeout=600)
            for at, position in enumerate(positions):
                with self.subTest(stage=number, position=position):
                    located = index.simulations[position]
                    member = index.members[located.member]
                    expected = _read(pooled[position], _Pooled(stages, index))
                    self.assertTrue(expected and all(expected), expected)
                    alone = measured.alone(planned[at], pdk)
                    self.assertEqual(alone.member.key, member.key)
                    (by_itself,) = facade.simulate(
                        [planned[at]], testbench, pdk=_PDK, timeout=600
                    )
                    self.assertEqual(_read(by_itself, _Kept()), expected)
                    self.assertEqual(_read(together[at], _Kept()), expected)
                    self.assertEqual(
                        _held(in_memory, at),
                        [[values for _, *values in read] for read in expected],
                    )
                    searched += 1
        self.assertGreater(searched, 0)
        print(f"facade_pool: {searched} simulations of {sorted(chosen)} held equal")


def _held(simulated: sessions.Simulated, at: int) -> list[list[list[bytes]]]:
    """The values that the in-memory reading of the simulation at `at`
    holds, of each analysis, each vector's parts' bytes."""
    found = []
    for analysis in simulated.results[at].analyses:
        place = analysis.plot
        plot = simulated.plots.plot(place.set, place.session, place.file, place.points)
        found.append([list(plot.vector(vector)) for vector in _series(analysis)])
    return found


def _searched(stages: _Stages) -> set[str]:
    """Two invocations of the pool's search, the first and the last by
    name of those that plan a stage after the first, each of whose
    simulations of every stage the test holds: its 120 simulations all,
    each simulated three ways, would take this test past its timeout."""
    later = sorted(
        {
            simulation.invocation
            for path in stages.simulations[1:]
            for simulation in simulations_pb2.StageSimulations.FromString(
                path.read_bytes()
            ).simulations
        }
    )
    return {later[0], later[-1]}


if __name__ == "__main__":
    unittest.main()
