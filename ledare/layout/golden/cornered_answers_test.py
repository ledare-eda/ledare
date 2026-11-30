# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That testdata/cornered.txtpb holds what KLayout gives on each of its cases
(cornered_answers.py's `klayout_cornered`), which the crate `cornered` is
held to, KLayout's answer on each but those of `EXACT`, the exact answer
(model/cornered_tests.rs): where a KLayout upgrade changes an answer, this
fails, and `bazel run //ledare/layout/golden:cornered_update` writes the file
again."""

import unittest
from pathlib import Path

import klayout.db as kdb
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import cornered_pb2
from ledare.layout.golden import cornered_answers
from ledare.runfiles import own_path


def _file() -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(own_path(f"{cornered_answers.PATH}"))
    assert path is not None
    return Path(path).read_text()


class CorneredAnswersTest(unittest.TestCase):
    def test_klayout_gives_each_recorded_answer(self) -> None:
        cases = text_format.Parse(_file(), cornered_pb2.CorneredCases())
        self.assertTrue(cases.cases)
        for case in cases.cases:
            with self.subTest(case=case.name):
                rects = [(r.x0, r.y0, r.x1, r.y1) for r in case.rects]
                self.assertEqual(
                    cornered_answers.answer(rects, case.width, case.space),
                    cornered_answers.recorded(case),
                )

    def test_the_file_is_the_cases_written(self) -> None:
        # The cases as cornered_answers.py has them, in the file's format.
        self.assertEqual(_file(), cornered_answers.text(cornered_answers.answers()))

    def test_the_combs_are_at_and_past_a_hundred_edges(self) -> None:
        # The box scanner's threshold: it hands over the pairs of a polygon
        # of 100 edges in its order, and sweeps those of one past it, which
        # changes KLayout's answer and not the crate's.
        cases = {name: rects for name, rects, _, _ in cornered_answers.CASES}
        for name, edges in (("a_hundred_edges", 100), ("past_a_hundred_edges", 104)):
            with self.subTest(case=name):
                region = kdb.Region()
                for box in cases[name]:
                    region.insert(kdb.Box(*box))
                (polygon,) = region.merged().each()
                self.assertEqual(polygon.num_points(), edges)


if __name__ == "__main__":
    unittest.main()
