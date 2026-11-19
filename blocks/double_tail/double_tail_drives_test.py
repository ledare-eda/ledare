"""The double tail's regeneration search as a measurement type would plan
it.

Each stage of `_regeneration_offset` simulates the bench's one fixture,
`testbench`, with the sources at its DAC's bottom plates, VINP and VINN,
driven to the stage's differences, a cycle each, and a transient of as
many cycles, saving the latches' nodes: so a type plans every stage from
the fixture that it is given, each driving VINP and VINN as the stage
needs (ledare/spec/measurements/measurement_type.py, `Drive`), and the
advance between them changes those drives alone. Every such simulation
lowers to the request that the bench's stage makes, to the byte, on both
PDKs, and the fixture stays as it was.
"""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from blocks.double_tail import double_tail_parameters, double_tail_spec
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_bench import (
    _EDGE_FRACTION,
    _SPAN,
    _STEP,
    DoubleTailBench,
    _regeneration_differences,
)
from blocks.double_tail.double_tail_spec import DoubleTailSpec
from ledare.pdk import pdk as pdk_lib
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements.measurement_type import (
    Drive,
    Fixture,
    Simulation,
    drive,
)
from ledare.spec.measurements.protocol import planned


def _bench(pdk_name: str) -> tuple[DoubleTailBench, Condition, float]:
    """The spec's bench of the parameter files' schematic at the nominal
    condition, and the common mode of its offset's tests."""
    pdk = pdk_lib.load(pdk_name)
    params = double_tail_parameters.parameters(pdk_name)
    spec = DoubleTailSpec(
        double_tail(params, pdk),
        pdk,
        params,
        requirements=double_tail_parameters.requirements(pdk_name),
    )
    (condition,) = nominal.resolve(pdk)
    common_mode = double_tail_spec._OFFSET_COMMON_MODE * condition.vdd
    return spec._bench(condition), condition, common_mode


def _inputs(
    period: float, differences: Sequence[float], common_mode: float
) -> tuple[Drive, Drive]:
    """VINP and VINN driven at `differences` about `common_mode`, a cycle
    of `period` each, changed while clk is low, as a type's plan drives
    them: what the fixture draws for its differences."""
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
    def test_the_regeneration_offset(self) -> None:
        """Its first stage about zero, and two centrings, each about what
        the stage before found."""
        for pdk_name in ("gf180mcuD", "sky130A"):
            bench, condition, common_mode = _bench(pdk_name)
            fixture = Fixture(bench.testbench([0.0], common_mode))
            before = fixture.testbench.package.SerializeToString(deterministic=True)
            decks = []
            for middle, step, refinements in (
                (0.0, _SPAN, 0),
                (1.3e-3, _STEP, 1),
                (1.25e-3, _STEP, 2),
            ):
                (today,) = bench._regeneration_step(
                    common_mode, middle, step, refinements
                ).simulations
                differences = _regeneration_differences(middle, step)
                simulation = Simulation(
                    analyses=tuple(today.analyses),
                    probes=tuple(today.probes),
                    drives=_inputs(bench.period, differences, common_mode),
                )
                with self.subTest(pdk=pdk_name, stage=refinements + 1):
                    request = planned(fixture, condition, simulation).request
                    self.assertEqual(request, today.lowered().request)
                    decks.append(request.deck)
            self.assertEqual(len(set(decks)), 3)
            after = fixture.testbench.package.SerializeToString(deterministic=True)
            self.assertEqual(after, before)


if __name__ == "__main__":
    unittest.main()
