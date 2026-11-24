"""Tests the lowering at a tool's limits (tool_limits.py): the program
given them as its flags, each number as Python writes it, a drawing that
names them and is equal to a build's where the solves take a sliver of
either, and a failure that names them and the limit that it met. That no
build reaches the module is framework_tests' tool_limits_visibility_test's;
that the room of a failure is asked by the lowering's runner, room_of_test's."""

from __future__ import annotations

import subprocess
import unittest
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import replace
from typing import Any
from unittest import mock

from ledare.layout.routing import lowered, segment_cases, tool_limits
from ledare.layout.routing.lowering.failures import Limit, OpenChoices
from ledare.layout.routing.lowering.metric import OutOfBudget
from ledare.layout.routing.lowering.results import Limits
from ledare.pdk import pdk as pdks

# A build's limits, 10 units and 100,000 conflicts a solve and 110 units a
# metric (decisions/routing.md, "Budget the metric solve's work in
# CP-SAT's deterministic time and its conflicts, ...").
_BUILDS = Limits(10.0, 100_000, 110.0)

# A tool's, none a build's, so that a build's in their place shows.
_RAISED = Limits(20.0, 200_000, 220.0)


@contextmanager
def _flags() -> Iterator[list[list[str]]]:
    """The program's arguments before its paths, ``-`` and ``-``, of each
    request that it is run on within it, in turn."""
    run = subprocess.run
    given: list[list[str]] = []

    def recorded(argv: list[str], **options: Any) -> subprocess.CompletedProcess[bytes]:
        given.append(list(argv[1:-2]))
        return run(argv, **options)

    with mock.patch.object(tool_limits.subprocess, "run", recorded):
        yield given


class ToolLimitsTest(unittest.TestCase):
    def test_the_limits_are_the_programs_flags_and_named_by_its_drawing(
        self,
    ) -> None:
        # The transition (segment_cases), whose one request draws, as it has
        # no native rows: given raised limits, the program is given each as
        # its flag, the number as Python writes it, which the program reads
        # back as it; the drawing names them, and is equal to a build's
        # drawing, which names a build's, as the transition's solves take a
        # sliver of either: the limits are of the solve, not of what it drew.
        pdk = pdks.load("gf180mcuD")
        built = segment_cases.build(pdk, "transition").drawn
        fixture = segment_cases.prepare(pdk, "transition")
        with _flags() as given:
            drawn = tool_limits.apply_lowering(
                fixture.layout,
                segment_cases.program("transition"),
                fixture.pins,
                fixture.objects,
                limits=_RAISED,
            )
        self.assertEqual(
            given, [["--work-limit=20.0", "--conflict-limit=200000", "--budget=220.0"]]
        )
        self.assertEqual((drawn.limits, built.limits), (_RAISED, _BUILDS))
        self.assertEqual(drawn, built)
        self.assertEqual(drawn, replace(built, limits=_RAISED))

        # With workers > 1, `--workers` is handed to the program and named by
        # the drawing, which still equals a build's.
        parallel = replace(_RAISED, workers=4)
        fixture_parallel = segment_cases.prepare(pdk, "transition")
        with _flags() as given_parallel:
            drawn_parallel = tool_limits.apply_lowering(
                fixture_parallel.layout,
                segment_cases.program("transition"),
                fixture_parallel.pins,
                fixture_parallel.objects,
                limits=parallel,
            )
        self.assertEqual(
            given_parallel,
            [
                [
                    "--work-limit=20.0",
                    "--conflict-limit=200000",
                    "--budget=220.0",
                    "--workers=4",
                ]
            ],
        )
        self.assertEqual(drawn_parallel.limits, parallel)
        self.assertEqual(drawn_parallel, built)

    def test_a_failure_names_the_limits_that_it_met(self) -> None:
        # Three vias, two of them mirror images (segment_cases.three_vias),
        # whose solves are the metric's, the single-cut pass's first: at a
        # budget of 1e-9 units, a nanosecond of CP-SAT's reckoning of its
        # work, less than loading a model takes, that first solve runs out of
        # it, which the error says, of the single-cut pass, naming the budget
        # at its value, the shortest decimal that reads back as it, and the
        # one solve that spent it, and that the pass, which completes no order
        # of the completion's with more than one relation and chooses no
        # via's cuts, left open only what the specimen's rows leave it: their
        # gaps, which a pass frees, pinned as they are, the gap below R1, to
        # the row of taps that raises it, and the gap between R0's frame and
        # R1's, and the sides on which the two frames' shapes stand apart;
        # and the error names the limits that its result named.
        fixture, graph = segment_cases.three_vias(pdks.load("gf180mcuD"), mirrored=True)
        tiny = Limits(10.0, 100_000, 1e-9)
        with self.assertRaises(OutOfBudget) as raised:
            tool_limits.apply_lowering(
                fixture.layout, graph, fixture.pins, fixture.objects, limits=tiny
            )
        error = raised.exception
        self.assertEqual(
            (error.pass_, error.what, error.limit),
            ("single_cut", "", Limit("budget", 1e-9)),
        )
        self.assertEqual([(s.call, s.calls) for s in error.spent], [("solve", 1)])
        self.assertEqual(
            error.open_, OpenChoices(row_gaps=1, frame_gaps=1, frame_sides=29)
        )
        self.assertTrue(
            str(error).endswith(
                "; the pass left open 1 gap between rows, 1 gap between frames "
                "and 29 frame clearance choices: state a gap in nm"
            ),
            str(error),
        )
        self.assertTrue(
            str(error).startswith(
                "the single-cut pass's metric solve exceeded its budget of "
                "0.000000001 of CP-SAT's deterministic units: its 1 solve spent "
            ),
            str(error),
        )
        self.assertEqual(lowered.limits_of(error), tiny)


if __name__ == "__main__":
    unittest.main()
