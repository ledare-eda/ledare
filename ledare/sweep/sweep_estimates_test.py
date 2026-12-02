# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a sweep's variants take of Ledare's estimates (sweep_estimates.py):
the block's, each estimate that the sweep declines or overrides in place of
the block's, sorted by name, its reason naming the sweep; and a sweep's
exceptions file that states anything else, refused."""

from __future__ import annotations

import shutil
import tempfile
import unittest
from pathlib import Path

from ledare import exceptions_pb2
from ledare.sweep import sweep_estimates

_SWEEP = "@@//scratch/sweeps:pair"


class SweepEstimatesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.directory)

    def test_taken(self) -> None:
        block = exceptions_pb2.TakenEstimates(
            declined=["a_declined", "c_declined"],
            overridden=[
                exceptions_pb2.TakenEstimate(estimate="b_overridden", value=2.0),
                exceptions_pb2.TakenEstimate(estimate="d_overridden", value=4.0),
            ],
        )
        # The sweep overrides what the block declines, and declines what it
        # overrides; the block's others stand.
        swept = exceptions_pb2.TakenEstimates(
            declined=["d_overridden"],
            overridden=[exceptions_pb2.TakenEstimate(estimate="a_declined", value=1.5)],
        )
        merged = sweep_estimates.taken(block, swept)
        self.assertEqual(list(merged.declined), ["c_declined", "d_overridden"])
        self.assertEqual(
            [(found.estimate, found.value) for found in merged.overridden],
            [("a_declined", 1.5), ("b_overridden", 2.0)],
        )

        # Neither takes anything: the empty message, as an extraction of
        # no file writes it.
        empty = sweep_estimates.taken(
            exceptions_pb2.TakenEstimates(), exceptions_pb2.TakenEstimates()
        )
        self.assertEqual(empty.SerializeToString(deterministic=True), b"")

    def test_reasons(self) -> None:
        block = exceptions_pb2.EstimateReasons(
            declined=[
                exceptions_pb2.ExtractedEstimateDecline(estimate="x", why="block's x")
            ],
            overridden=[
                exceptions_pb2.ExtractedEstimateOverride(
                    estimate="y",
                    why="block's y",
                    figures=[
                        exceptions_pb2.ExtractedEstimateFigure(
                            name="core: pmos", value=2.0
                        )
                    ],
                ),
            ],
        )
        swept = exceptions_pb2.EstimateReasons(
            declined=[
                exceptions_pb2.ExtractedEstimateDecline(
                    estimate="y", why="what it moves"
                )
            ],
        )
        merged = sweep_estimates.reasons(block, swept, _SWEEP)
        self.assertEqual(
            [(found.estimate, found.why) for found in merged.declined],
            [("x", "block's x"), ("y", f"the sweep {_SWEEP}: what it moves")],
        )
        self.assertEqual(list(merged.overridden), [])

    def test_main(self) -> None:
        exceptions = self.directory / "pair_exceptions.txtpb"
        exceptions.write_text(
            'target: "pair"\n'
            'estimate_decline { estimate: "estimated_diffusion_stress" why: "what it moves" }\n'
        )
        block = self.directory / "block.binpb"
        block.write_bytes(
            exceptions_pb2.TakenEstimates(
                declined=["estimated_resistor_mismatch"]
            ).SerializeToString()
        )
        swept = self.directory / "swept.binpb"
        swept.write_bytes(
            exceptions_pb2.TakenEstimates(
                declined=["estimated_diffusion_stress"]
            ).SerializeToString()
        )
        reasons = self.directory / "reasons.binpb"
        reasons.write_bytes(
            exceptions_pb2.EstimateReasons(
                declined=[
                    exceptions_pb2.ExtractedEstimateDecline(
                        estimate="estimated_diffusion_stress", why="what it moves"
                    )
                ]
            ).SerializeToString()
        )
        out = self.directory / "out.binpb"
        out_reasons = self.directory / "out_reasons.binpb"
        self.assertEqual(
            sweep_estimates.main(
                [
                    f"--sweep={_SWEEP}",
                    f"--exceptions={exceptions}",
                    f"--estimates=stress|{block}|{swept}|{out}",
                    f"--reasons=spec||{reasons}|{out_reasons}",
                ]
            ),
            0,
        )
        self.assertEqual(
            list(exceptions_pb2.TakenEstimates.FromString(out.read_bytes()).declined),
            ["estimated_diffusion_stress", "estimated_resistor_mismatch"],
        )
        self.assertEqual(
            [
                found.why
                for found in exceptions_pb2.EstimateReasons.FromString(
                    out_reasons.read_bytes()
                ).declined
            ],
            [f"the sweep {_SWEEP}: what it moves"],
        )

    def test_file_problem(self) -> None:
        exceptions = self.directory / "pair_exceptions.txtpb"
        exceptions.write_text(
            'target: "pair"\n'
            'estimate_decline { estimate: "estimated_diffusion_stress" why: "what it moves" }\n'
        )
        self.assertIsNone(sweep_estimates.file_problem(exceptions, _SWEEP))

        # A shortfall's listing, which no sweep's variant takes.
        exceptions.write_text(
            'target: "pair"\nknown_violation { check: "drc" why: "..." }\n'
        )
        problem = sweep_estimates.file_problem(exceptions, _SWEEP)
        self.assertIsNotNone(problem)
        self.assertIn(f"{_SWEEP}: its exceptions file", str(problem))
        self.assertIn("has known_violation, but a sweep's states", str(problem))


if __name__ == "__main__":
    unittest.main()
