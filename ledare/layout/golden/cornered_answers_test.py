# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That testdata/cornered.txtpb holds what KLayout gives on each of its cases
(cornered_answers.py's `klayout_cornered`), which the crate `cornered` is
held to: where a KLayout upgrade changes an answer, this fails, and
`bazel run //ledare/layout/golden:cornered_update` writes the file again; and
that `finish`'s corners, connectivity.py's `cornered`, which calls the
crate through ledare.layout._core, give KLayout's answers on them, and
another on each case of `EXACT`, the exact answer, which cornered_tests.rs
holds."""

import unittest
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace
from typing import cast

import klayout.db as kdb
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import cornered_pb2
from ledare.layout.connectivity import cornered
from ledare.layout.geometry import Rect
from ledare.layout.golden import cornered_answers


def _file() -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/{cornered_answers.PATH}")
    assert path is not None
    return Path(path).read_text()


class _Int(int):
    """An int whose every Python-level conversion raises, which KLayout's
    reading of an int never calls."""

    def __and__(self, other: object) -> int:
        raise RuntimeError("and called")

    def __index__(self) -> int:
        raise RuntimeError("index called")

    def __int__(self) -> int:
        raise RuntimeError("int called")

    def __format__(self, spec: str) -> str:
        raise RuntimeError("format called")

    def __lt__(self, other: object) -> bool:
        raise RuntimeError("lt called")


class _Float(float):
    """A float whose every Python-level conversion raises, which KLayout's
    reading of a float never calls."""

    def __float__(self) -> float:
        raise RuntimeError("float called")

    def __format__(self, spec: str) -> str:
        raise RuntimeError("format called")

    def __lt__(self, other: object) -> bool:
        raise RuntimeError("lt called")


def _answer(compute: Callable[[], object]) -> tuple[object, str | None]:
    """An answer, or the class and words of the exception raised."""
    try:
        return compute(), None
    except Exception as error:
        return None, f"{type(error).__name__}: {error}"


def _sides(x0: int, y0: int, x1: int, y1: int) -> Rect:
    """An object with a rectangle's sides, which `cornered` reads by them,
    of sides that no `Rect` holds."""
    return cast(Rect, SimpleNamespace(x0=x0, y0=y0, x1=x1, y1=y1))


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

    def test_finish_finds_what_klayout_finds(self) -> None:
        names = {name for name, _, _, _ in cornered_answers.CASES}
        self.assertLessEqual(cornered_answers.EXACT, names)
        for name, rects, width, space in cornered_answers.CASES:
            with self.subTest(case=name):
                boxes = [Rect(*r) for r in rects]
                found = cornered(boxes, width, space)
                klayout = cornered_answers.klayout_cornered(boxes, width, space)
                if name in cornered_answers.EXACT:
                    self.assertNotEqual(found, klayout)
                else:
                    self.assertEqual(found, klayout)

    def test_finish_refuses_where_klayout_did(self) -> None:
        # Each side as KLayout's `Box` takes it, in 32 bits, the first out of
        # range in their order, and then the width and the space, unsigned
        # in 32 bits: the same class and words, or the same answer.
        low, high = -(2**31), 2**31 - 1
        square = Rect(0, 0, 10, 10)
        for rects, width, space in (
            ([Rect(high + 1, 0, high + 11, 10)], 5, 5),
            ([Rect(0, 0, high + 1, 10)], 5, 5),
            ([Rect(0, low - 1, 10, 10)], 5, 5),
            ([Rect(0, 0, 10, high + 1)], -1, 5),
            ([square, Rect(2**63 - 11, 0, 2**63 - 1, 10)], 5, 5),
            ([Rect(high - 10, low, high, low + 10)], 5, 5),
            ([square], -1, 5),
            ([square], 5, -1),
            ([], -1, -1),
            ([square], low, 5),
            ([square], 2**32 - 1, 5),
            ([square], 5, 2**32),
            # The sides before the distances, whatever their size.
            ([Rect(high + 1, 0, high + 11, 10)], 2**63, 5),
            # A side past 64 bits, which KLayout doesn't convert, of an
            # object with sides, as no `Rect` holds one.
            ([_sides(2**64 - 5, 0, 2**64 + 15, 10)], 5, 5),
            ([Rect(0, 0, 10, 10), _sides(0, -(2**70), 10, 0)], 5, 5),
        ):
            with self.subTest(rects=rects, width=width, space=space):
                self.assertEqual(
                    _answer(lambda: cornered(rects, width, space)),
                    _answer(
                        lambda: cornered_answers.klayout_cornered(rects, width, space)
                    ),
                )

    def test_finish_reads_a_distance_as_klayout_did(self) -> None:
        # KLayout's distance is an unsigned 32-bit int, which it takes of an
        # int modulo 2^64, of a float truncated, and of None as 0: the same
        # answer, or the same class and words, at a gap of 5 nm.
        gap = [Rect(0, 0, 10, 10), Rect(13, 14, 20, 20)]
        for distance in (
            5, 6, 2**63, 2**64, 2**64 + 6, -(2**63) - 1, -(2**64), True, None,
            5.5, 6.5, -0.5, 1e10, float(2**64), 1e30, float("inf"), float("nan"), "6",
        ):  # fmt: skip
            with self.subTest(distance=distance):
                for width, space in ((0, distance), (distance, 0)):
                    given = cast(int, width), cast(int, space)
                    self.assertEqual(
                        _answer(lambda: cornered(gap, *given)),
                        _answer(lambda: cornered_answers.klayout_cornered(gap, *given)),
                    )

    def test_finish_calls_no_override_that_klayout_didnt(self) -> None:
        # KLayout reads an int's and a float's own value, calling none of a
        # subclass's methods: the same answer, or the same class and words.
        gap = [Rect(0, 0, 10, 10), Rect(13, 14, 20, 20)]
        for distance in (_Int(6), _Int(5), _Int(-1), _Float(6.5), _Float(-0.5)):
            for width, space in ((0, distance), (distance, 0)):
                with self.subTest(distance=type(distance).__name__, width=width):
                    given = cast(int, width), cast(int, space)
                    self.assertEqual(
                        _answer(lambda: cornered(gap, *given)),
                        _answer(lambda: cornered_answers.klayout_cornered(gap, *given)),
                    )
        for side in (_Int(3), _Int(2**31), _Float(3.5), _Float(-1e30)):
            with self.subTest(side=type(side).__name__):
                rects = [cast(Rect, SimpleNamespace(x0=side, y0=0, x1=20, y1=10))]
                self.assertEqual(
                    _answer(lambda: cornered(rects, 5, 5)),
                    _answer(lambda: cornered_answers.klayout_cornered(rects, 5, 5)),
                )

    def test_finish_reads_a_side_as_klayout_did(self) -> None:
        # KLayout's coordinate is a signed 32-bit int, which it takes of an
        # int or a bool by its value, of a float truncated and of None as 0,
        # refusing any other value, in its order: left, bottom, right, top.
        # Not a side truncated near 2^31, whose check KLayout doesn't return
        # from, as decisions/routing.md says of its 32 bits.
        for x0 in (
            0.5, 1.5, -0.5, -1.5, 2147483648.0, -2147483649.0, 1e10, 1e30,
            float(2**63), float(-(2**63)), float("inf"), float("-inf"), float("nan"), None, True, "5",
            2**64 + 5,
        ):  # fmt: skip
            with self.subTest(x0=x0):
                rects = [
                    Rect(13, 14, 20, 20),
                    cast(Rect, SimpleNamespace(x0=x0, y0=0, x1=10, y1=10)),
                ]
                self.assertEqual(
                    _answer(lambda: cornered(rects, 5, 6)),
                    _answer(lambda: cornered_answers.klayout_cornered(rects, 5, 6)),
                )
        # The issue's case, a Rect of a float side, is no `Rect` now: it
        # refuses one where it is made, and KLayout's truncation is read of an
        # object with sides above.
        with self.assertRaises(TypeError):
            Rect(cast(int, 0.5), 0, 10, 10)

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
