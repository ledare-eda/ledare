# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The stage edit's check of an execution log (stage_edit_check.py), on logs
of its own: one of an edit that reran stage 1's compile and kept its solves,
and one of each way that it may not have."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path
from typing import Any

from ledare.sim.sessions.stage_edit_test import stage_edit_check

_ROUNDS = "//p:pool_plan_"
_A, _B = "a" * 64, "b" * 64
_STAGES = {_A: 0, _B: 1}


def _compile(stage: int, hit: bool) -> dict[str, Any]:
    return {
        "mnemonic": "LedareCompile",
        "targetLabel": f"{_ROUNDS}{stage}",
        "cacheHit": hit,
    }


def _solve(session: str, hit: bool) -> dict[str, Any]:
    return {
        "mnemonic": "LedareSimulate",
        "targetLabel": "//ledare/sim/sessions:solve",
        "inputs": [
            {"path": f"bazel-out/cfg/bin/s/solve/ordinary_requests/{session}.binpb"}
        ],
        "cacheHit": hit,
    }


_EDITED = [_compile(0, False), _solve(_A, False), _compile(1, False), _solve(_B, True)]


class StageEditCheckTest(unittest.TestCase):
    def test_a_log_of_objects_one_after_another_reads(self) -> None:
        text = "\n".join(json.dumps(spawn, indent=2) for spawn in _EDITED)
        self.assertEqual(stage_edit_check.spawns(text), _EDITED)

    def test_an_edit_that_reran_the_compile_and_kept_the_solves_passes(self) -> None:
        self.assertEqual(stage_edit_check.problems(_EDITED, _ROUNDS, _STAGES), [])

    def test_each_way_it_may_not_have_fails(self) -> None:
        for name, log, words in (
            (
                "stage 1's compile a hit",
                [*_EDITED[:2], _compile(1, True), _EDITED[3]],
                "stage 1's compile",
            ),
            (
                "stage 1's compile absent",
                [*_EDITED[:2], _EDITED[3]],
                "stage 1's compile",
            ),
            (
                "stage 1's solve ran",
                [*_EDITED[:3], _solve(_B, False)],
                "stage 1's sessions",
            ),
            ("no stage 1 solve", _EDITED[:3], "stage 1's sessions"),
            (
                "stage 0 kept",
                [_compile(0, False), _solve(_A, True), *_EDITED[2:]],
                "no session of stage 0",
            ),
        ):
            with self.subTest(case=name):
                found = stage_edit_check.problems(log, _ROUNDS, _STAGES)
                self.assertTrue(any(words in each for each in found), found)

    def test_a_session_of_both_stages_is_found(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for stage, sessions in ((0, (_A,)), (1, (_A, _B))):
                directory = Path(temporary, str(stage))
                directory.mkdir()
                for session in sessions:
                    (directory / f"{session}.binpb").write_bytes(b"")
            found, shared = stage_edit_check.stages_of(
                [f"{stage}={Path(temporary, str(stage))}" for stage in (0, 1)]
            )
        self.assertEqual((found, shared), ({_A: 0, _B: 1}, [_A]))


if __name__ == "__main__":
    unittest.main()
