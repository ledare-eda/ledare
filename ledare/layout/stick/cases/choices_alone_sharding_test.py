# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The discovered bucket methods partition individual choices, not just tests.

Run the actual case classes and their bucket bodies with synthetic chosen()
results, replacing only class setup and the expensive constrained redraw. The
real suite separately pins its 15 cases' active inventory in each baseline,
as the pictures' choices_alone_sharding_test.py holds theirs: on Stick, 880
choices, where the pictures' 459, as a frame's tracks are strict and leave
its other orders open.
"""

from __future__ import annotations

import contextlib
import io
import os
import runpy
import tempfile
import unittest
from collections import Counter
from collections.abc import Iterator, Sequence
from pathlib import Path
from unittest import mock

from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.pins import Pins
from ledare.layout.statements import Ordered, SingleCuts, Stated, TwoCuts
from ledare.layout.stick.cases import choices_alone_test as cases
from ledare.layout.stick.cases import fixture_goldens
from third_party.python import sharded_unittest

Choice = tuple[str, tuple[str, ...], int | None]

# The frames' bottom on sky130A, whose inventory has every kind, its rooms,
# its open orders and its gaps.
BOTTOM = (27, 248, 9)


def _classes() -> list[type[unittest.TestCase]]:
    return [
        value
        for name, value in vars(cases).items()
        if name.startswith("ChoicesAlone_")
        and isinstance(value, type)
        and issubclass(value, unittest.TestCase)
    ]


def _pins(groups: int, orders: int, several: bool) -> Pins:
    return Pins(
        rooms=tuple(
            SingleCuts(("net",), "a whole group", ("one.a", "one.b"))
            if i == 0 and several
            else TwoCuts((f"room.{i}",), "x")
            for i in range(groups)
        ),
        orders=tuple(
            Ordered(f"first.{i}", f"second.{i}", "below") for i in range(orders)
        ),
    )


@contextlib.contextmanager
def _recorded(
    classes: Sequence[type[unittest.TestCase]],
    *,
    orders: int | None = None,
) -> Iterator[tuple[list[Choice], Counter[str], list[Choice]]]:
    """Fake only baselines and redraws; keep every bucket body and assertion.

    Gaps are deliberately sparse and split between rows and frames, so using
    a gap's bucket position as its placement index would fail this test.
    """
    drawn: list[Choice] = []
    setups: Counter[str] = Counter()
    expected: list[Choice] = []

    def setup(cls: type[unittest.TestCase]) -> None:
        setups[cls.__name__] += 1

    def draw(
        self: unittest.TestCase,
        what: str,
        statements: Sequence[Stated] = (),
        only: int | None = None,
    ) -> diagram_drawer.DrawnLayout:
        if not (
            (len(statements) == 1 and only is None)
            or (not statements and only is not None)
        ):
            raise AssertionError(f"{what}: expected exactly one statement or gap")
        drawn.append((type(self).__name__, tuple(map(str, statements)), only))
        return mock.Mock(spec=diagram_drawer.DrawnLayout)

    with contextlib.ExitStack() as patches:
        for cls in classes:
            groups, order_count, gaps = getattr(cls, "counts")
            if orders is not None:
                order_count = orders
            pins = _pins(groups, order_count, getattr(cls, "several_at_one"))
            row_free = (False, True) * max(gaps - 2, 0)
            frame_free = (True, False) * min(gaps, 2)
            free = tuple(i for i, f in enumerate((*row_free, *frame_free)) if f)
            native = mock.Mock(free=row_free, frames_free=frame_free)
            for name, value in {
                "setUpClass": classmethod(setup),
                "assert_drawn_alike": draw,
                "pins": pins,
                "derived": mock.Mock(spec=diagram_drawer.DrawnLayout, rows=native),
                "counts": (groups, order_count, gaps),
            }.items():
                patches.enter_context(mock.patch.object(cls, name, value, create=True))
            expected.extend(
                (cls.__name__, (str(pin),), None) for pin in (*pins.rooms, *pins.orders)
            )
            expected.extend((cls.__name__, (), i) for i in free)
        yield drawn, setups, expected


class ChoiceBucketsTest(unittest.TestCase):
    def test_shards_cover_every_individual_choice_once(self) -> None:
        classes = _classes()
        self.assertEqual(len(classes), 15)
        for count in (1, 4, 6, 8):
            with (
                self.subTest(shards=count),
                _recorded(classes) as (drawn, setups, expected),
            ):
                previous: set[Choice] = set()
                for index in range(count):
                    drawn.clear()
                    setups.clear()
                    result = unittest.TestResult()
                    suite = unittest.defaultTestLoader.loadTestsFromModule(cases)
                    sharded_unittest.shard_tests(
                        suite, shard_count=count, shard_index=index, by_test=True
                    ).run(result)
                    self.assertTrue(
                        result.wasSuccessful(), (result.errors, result.failures)
                    )
                    self.assertEqual(
                        setups, Counter({cls.__name__: 1 for cls in classes})
                    )
                    self.assertEqual(
                        len(drawn), len(set(drawn)), "duplicate choice within shard"
                    )
                    self.assertFalse(
                        previous.intersection(drawn), "choice shared by shards"
                    )
                    previous.update(drawn)
                self.assertEqual(len(expected), 880)
                self.assertEqual(previous, set(expected))

    def test_buckets_follow_the_reported_length_and_original_gap_indices(self) -> None:
        cls = next(cls for cls in _classes() if getattr(cls, "counts") == BOTTOM)
        for count in (0, 1, 23, 24, 25, 99, 103):
            with (
                self.subTest(orders=count),
                _recorded([cls], orders=count) as (drawn, _, expected),
            ):
                result = unittest.TestResult()
                unittest.defaultTestLoader.loadTestsFromTestCase(cls).run(result)
                self.assertTrue(
                    result.wasSuccessful(), (result.errors, result.failures)
                )
                self.assertEqual(Counter(drawn), Counter(expected))

    def test_entry_point_deals_bucket_methods_to_shards(self) -> None:
        # Its arguments, the cases' files, are read before the shards.
        with (
            mock.patch.object(sharded_unittest, "main") as main,
            mock.patch.object(fixture_goldens, "configured", return_value=[]),
        ):
            assert cases.__file__ is not None
            runpy.run_path(cases.__file__, run_name="__main__")
        main.assert_called_once_with(by_test=True, argv=[mock.ANY])

    def test_inventory_rejects_a_missing_choice(self) -> None:
        cls = next(cls for cls in _classes() if getattr(cls, "counts") == BOTTOM)
        with _recorded([cls], orders=30), mock.patch.object(cls, "counts", BOTTOM):
            result = unittest.TestResult()
            cls("test_choice_inventory").run(result)
        self.assertEqual(len(result.failures), 1)
        self.assertIn("active choices (groups, orders, gaps)", result.failures[0][1])

    def test_named_buckets_unknown_selections_and_status_handshake(self) -> None:
        classes = _classes()
        cls = next(cls for cls in classes if getattr(cls, "counts") == BOTTOM)
        name = f"{cls.__name__}.test_each_orders_bucket_00"
        for selection, index, status, draws in (
            (name, 0, 0, len(range(0, BOTTOM[1], cases.CHOICE_BUCKETS))),
            (name, 1, 0, 0),
            (name + "_unknown", 0, 1, 0),
        ):
            with (
                self.subTest(selection=selection, shard=index),
                _recorded(classes) as (drawn, _, _),
                tempfile.TemporaryDirectory() as directory,
                mock.patch.dict(
                    os.environ,
                    {
                        "TEST_TOTAL_SHARDS": "4",
                        "TEST_SHARD_INDEX": str(index),
                        "TEST_SHARD_STATUS_FILE": str(Path(directory) / "status"),
                    },
                ),
                contextlib.redirect_stderr(io.StringIO()),
            ):
                with self.assertRaises(SystemExit) as stopped:
                    sharded_unittest.main(
                        module=cases, argv=["test", selection], by_test=True
                    )
                self.assertEqual(stopped.exception.code, status)
                self.assertEqual(len(drawn), draws)
                self.assertTrue((Path(directory) / "status").exists())


if __name__ == "__main__":
    unittest.main()
