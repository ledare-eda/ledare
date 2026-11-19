"""The StrongARM's searches as a measurement type would plan them.

Each stage of `_decision_threshold` and of `_regeneration_offset` simulates
the bench's one fixture, `clocked_testbench`, with its inputs' sources,
VINP and VINN, driven to the stage's differences, a cycle each, and a
transient of as many cycles: so a type plans every stage from the fixture
that it is given, each simulation driving VINP and VINN as the stage needs
(ledare/spec/measurements/measurement_type.py, `Drive`), the threshold's
last stage two simulations, each of its own scan. Every such simulation
lowers to the request that the bench's stage makes, to the byte, on both
PDKs, and the fixture, from which every stage plans, stays as it was.
"""

from __future__ import annotations

import unittest
from collections.abc import Sequence

import numpy as np

from blocks.strongarm import strongarm_parameters, strongarm_spec
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import (
    _EDGE_FRACTION,
    _SPAN,
    _STEP,
    StrongArmBench,
    _edge_scans,
    _fine_scan,
    offset_bracket,
)
from blocks.strongarm.strongarm_spec import StrongArmSpec
from ledare.pdk import pdk as pdk_lib
from ledare.spec import bench as bench_lib
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements.measurement_type import (
    Drive,
    Fixture,
    Simulation,
    drive,
)
from ledare.spec.measurements.protocol import planned


def _bench(pdk_name: str) -> tuple[StrongArmBench, Condition, float]:
    """The spec's bench of the parameter files' schematic at the nominal
    condition, and the common mode of its offset's tests."""
    pdk = pdk_lib.load(pdk_name)
    params = strongarm_parameters.parameters(pdk_name)
    spec = StrongArmSpec(
        strongarm(params, pdk),
        pdk,
        params,
        requirements=strongarm_parameters.requirements(pdk_name),
    )
    (condition,) = nominal.resolve(pdk)
    common_mode = strongarm_spec._OFFSET_COMMON_MODE * condition.vdd
    return spec._bench(condition), condition, common_mode


def _inputs(
    period: float, differences: Sequence[float], common_mode: float
) -> tuple[Drive, Drive]:
    """VINP and VINN driven at `differences` about `common_mode`, a cycle
    of `period` each, changed while the clock is low, as a type's plan
    drives them: what the fixture draws for its differences."""
    edge = period * _EDGE_FRACTION
    times = [0.0]
    positive = [common_mode + differences[0] / 2]
    negative = [common_mode - differences[0] / 2]
    for k in range(1, len(differences)):
        change = k * period + period / 4
        times += [change, change + edge]
        positive += [positive[-1], common_mode + differences[k] / 2]
        negative += [negative[-1], common_mode - differences[k] / 2]
    return (
        drive("VINP", positive[0], transient=list(zip(times, positive))),
        drive("VINN", negative[0], transient=list(zip(times, negative))),
    )


class StagesTest(unittest.TestCase):
    def _check(
        self,
        stages: Sequence[Sequence[tuple[Sequence[float], bench_lib.Simulation]]],
        bench: StrongArmBench,
        condition: Condition,
        common_mode: float,
    ) -> None:
        """Each stage's simulations, each its differences and the bench's
        simulation of them, planned from one fixture by drives, are the
        bench's requests."""
        fixture = Fixture(bench.clocked_testbench([0.0], common_mode))
        before = fixture.testbench.package.SerializeToString(deterministic=True)
        for stage, simulations in enumerate(stages, 1):
            found = []
            for differences, today in simulations:
                simulation = Simulation(
                    analyses=tuple(today.analyses),
                    probes=tuple(today.probes),
                    drives=_inputs(bench.period, differences, common_mode),
                )
                with self.subTest(stage=stage, cycles=len(differences)):
                    request = planned(fixture, condition, simulation).request
                    self.assertEqual(request, today.lowered().request)
                    found.append(request)
            self.assertEqual(len({r.deck for r in found}), len(found))
        after = fixture.testbench.package.SerializeToString(deterministic=True)
        self.assertEqual(after, before)

    def test_the_decision_threshold(self) -> None:
        """The coarse scan, the fine scan about a bracket that it found,
        and the two scans about the ends of one that that found."""
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                bench, condition, common_mode = _bench(pdk_name)
                coarse = [float(v) for v in np.linspace(-10e-3, 10e-3, 41)]
                fine = _fine_scan(offset_bracket(-1.5e-3, -1.0e-3))
                lower, upper = _edge_scans(offset_bracket(-1.225e-3, -1.2e-3))
                stages = [
                    [[coarse[-1], *coarse]],
                    [[fine[-1], *fine]],
                    [[lower[-1], *lower], [upper[-1], *upper]],
                ]
                self._check(
                    [
                        [(d, bench._clocked(d, common_mode)) for d in stage]
                        for stage in stages
                    ],
                    bench,
                    condition,
                    common_mode,
                )

    def test_the_regeneration_offset(self) -> None:
        """Its first stage about zero, and a centring about what it found."""
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                bench, condition, common_mode = _bench(pdk_name)
                stages = []
                for middle, step, refinements in ((0.0, _SPAN, 0), (1.3e-3, _STEP, 1)):
                    (today,) = bench._regeneration_step(
                        common_mode, middle, step, refinements
                    ).simulations
                    differences = [middle + step, middle - step, middle, middle + step]
                    stages.append([(differences, today)])
                self._check(stages, bench, condition, common_mode)


if __name__ == "__main__":
    unittest.main()
