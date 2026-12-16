# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""failure_words (draw/failure_words.rs) against Python's plain failure texts:
each lowering failure of every class, as `str(messages.error_of_message(m))`
writes it, and each room's `Room.describe`, on seeded failures and rooms."""

from __future__ import annotations

import random
import unittest
from dataclasses import replace
from typing import cast

from google.protobuf.message import DecodeError

from ledare.layout.cell import CellError
from ledare.layout.draw import _failure_words_testing as rust
from ledare.layout.errors import LayoutError
from ledare.layout.routing.lowering import lowering_pb2, messages
from ledare.layout.routing.lowering.failures import (
    KINDS,
    By,
    Corner,
    Limit,
    Met,
    OpenChoices,
    OpenPair,
    OrderKinds,
    Pass,
    Spent,
    Undetermined,
    Unfilled,
    Unseparated,
)
from ledare.layout.routing.lowering.metric import (
    AlternativeConflict,
    BoxDependent,
    Conflict,
    ConstraintError,
    Fault,
    FrameGap,
    Room,
    Row,
    RowGap,
    SiteConflict,
    Unanchored,
    UnspecifiedGeometry,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import Lack, Ruled, RuledOut, Unproven
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.tech import TechError

NAMES = [
    "M1",
    "M2",
    "X1",
    "t_tail",
    "end.C27.load+2",
    "v1",
    "v2",
    "seg.a",
    "c1",
    "o.labelled",
    "",
    "nowhere",
    "X1x",
    "q",
    "$row.tail",
    "$frame.first",
    "$frame.second",
]

ROWS = ["tail", "load", "mid", "M1", "nowhere"]
FRAMES = ["first", "second", "third"]


class _Seeded:
    """Failures and rooms of every class, made of `rng`'s choices."""

    def __init__(self, rng: random.Random) -> None:
        self.rng = rng

    def name(self) -> str:
        return self.rng.choice(NAMES)

    def reason(self, names: list[str]) -> str:
        words = [
            "keeps",
            "left of",
            "at='{n}'",
            "{n}'s pin",
            "{n}.y",
            "({n})",
            '"{n}"',
            "{n}",
            "{n}x",
            "!",
            "",
        ]
        return " ".join(
            self.rng.choice(words).format(n=self.rng.choice(names) if names else "")
            for _ in range(self.rng.randrange(1, 5))
        )

    def row(self) -> Row:
        rng = self.rng
        variables = [f"{self.name()}.{rng.choice('xy')}" for _ in range(3)]
        variables += ["$choice.c.0", "$choice.c.1", "$binary.b"]
        terms = tuple(
            (rng.choice(variables), rng.choice([-2, -1, 1, 1, 3]))
            for _ in range(rng.randrange(1, 3))
        )
        lower = rng.randrange(-50, 50)
        upper = rng.choice([None, lower, lower + rng.randrange(1, 40)])
        names = tuple(sorted({self.name() for _ in range(rng.randrange(0, 3))}))
        return Row(
            terms,
            lower,
            upper,
            self.reason(list(names)),
            names,
            rng.choice(["", "", "", "cuts"]),
            rng.choice(["", self.name()]),
        )

    def conflict(self) -> Conflict:
        rng = self.rng
        rows = tuple(self.row() for _ in range(rng.randrange(1, 5)))
        factors = rng.choice(
            [None, tuple(rng.choice([-3, -1, 1, 2, 10**30]) for _ in rows)]
        )
        return Conflict(
            rows,
            rng.choice([5, 10]),
            factors,
            rng.randrange(len(rows), 60),
            stopped=rng.choice(["", "", "the budget ran out"]),
            off_grid=rng.random() < 0.15,
            chooses=rng.random() < 0.15,
        )

    def order(self) -> SpatialOrder:
        rng = self.rng
        return SpatialOrder(
            rng.choice(["left_to_right", "bottom_to_top", "top_to_bottom"]),
            (self.name(), self.name()),
            layers=rng.choice([(), ("m1",), ("m1", "m2")]),
        )

    def failure(self) -> Exception:
        rng = self.rng
        kind = rng.randrange(9)
        if kind == 0:
            notes = tuple(
                rng.choice(["a note", "two\nlines"]) for _ in range(rng.randrange(3))
            )
            return ConstraintError(
                None,
                self.conflict(),
                lead=rng.choice(["conflict", "rows", "frames"]),
                notes=notes,
            )
        if kind == 1:
            return ConstraintError(
                rng.choice(
                    [
                        "unheld",
                        "reflection_grid",
                        "own_image",
                        "off_grid",
                        "not_where",
                        "run_cycle",
                    ]
                ),
                reason=self.reason([self.name()]),
            )
        if kind == 2:
            return Unanchored(
                [
                    f"{self.name()}.{rng.choice('xy')}"
                    for _ in range(rng.randrange(1, 4))
                ]
                + rng.choice([[], ["$row.tail"], ["$centre.c1.x"]])
            )
        if kind == 3:
            return BoxDependent(
                [
                    f"{self.name()}.{rng.choice('xy')}"
                    for _ in range(rng.randrange(1, 4))
                ]
            )
        if kind == 4:
            return self.unproven()
        if kind in (5, 6):
            return self.work_limit()
        return rng.choice(
            [
                LayoutError("a refusal"),
                UnspecifiedGeometry("unspecified"),
                Fault("a fault"),
                CellError("a cell's error"),
                TechError("a tech error"),
            ]
        )

    def lacking(self) -> Corner | Unfilled | Unseparated:
        rng = self.rng
        first, second = self.name(), self.name()
        which = rng.randrange(3)
        if which == 0:
            kind = rng.choice(["width", "space"])
            return Corner(first, second, "m1", "vdd", rng.randrange(1, 300), kind, 140)
        if which == 1:
            across = rng.choice([None, 80])
            return Unfilled(
                first, "a", second, "b", "m2", 60, 140, rng.random() < 0.5, across, 140
            )
        by = cast(
            By,
            rng.choice(["", "top_plate", "bottom_plate", "spacing", "array"]),
        )
        return Unseparated(
            first,
            "m1",
            "a",
            second,
            rng.choice(["m1", "m2"]),
            "b",
            by,
            rng.randrange(0, 400),
            rng.choice(["", "spacing(...)"]),
            rng.random() < 0.3,
        )

    def unproven(self) -> Unproven:
        rng = self.rng
        lacking = self.lacking()
        lacks = [
            Lack(
                self.name(),
                "m1",
                self.name(),
                "m2",
                rng.choice(["", self.name()]),
                rng.choice(["", self.name()]),
                unseparated=rng.random() < 0.5,
            )
            for _ in range(rng.randrange(1, 4))
        ]
        ruled_out = None
        if rng.random() < 0.5:
            relations = tuple(
                Ruled(self.order(), self.conflict()) for _ in range(rng.randrange(1, 3))
            )
            ruled_out = RuledOut((lacking.first, lacking.second), relations)
        return Unproven(lacking, lacks, rng.randrange(0, 3), ruled_out)

    def work_limit(self) -> WorkLimit:
        rng = self.rng
        met = cast(Met, rng.choice(["work", "conflicts", "budget"]))
        values = {
            "work": rng.choice([10.0, 1e-9, 110.5]),
            "conflicts": 1000,
            "budget": 1.25e3,
        }
        spent = [
            Spent(call, rng.randrange(0, 4), rng.choice([0.0, 1.23456, 9999.5]))
            for call in ("solve", "minimum", "anchored", "narrow")
            if rng.random() < 0.6
        ]
        open_ = None
        if rng.random() < 0.7:
            pairs = tuple(
                OpenPair(
                    () if rng.random() < 0.03 else (self.name(), self.name()),
                    rng.randrange(1, 4),
                )
                for _ in range(rng.randrange(0, 5))
            )
            kinds: dict[tuple[str, str], OrderKinds] = {}
            for _ in range(rng.randrange(0, 5)):
                first, second = sorted(
                    (rng.choice(KINDS), rng.choice(KINDS)), key=KINDS.index
                )
                kinds[first, second] = OrderKinds(first, second, rng.randrange(1, 9), 3)
            open_ = OpenChoices(
                rooms=tuple(self.name() for _ in range(rng.randrange(0, 3))),
                order_kinds=tuple(kinds.values()),
                pairs=pairs,
                row_gaps=rng.randrange(0, 3),
                frame_gaps=rng.randrange(0, 2),
                pad_sides=rng.randrange(0, 2),
                frame_sides=rng.randrange(0, 2),
                same_metal=rng.randrange(0, 2),
                latch_up_steps=rng.randrange(0, 2),
            )
        what = "" if met == "budget" else rng.choice(["level 2", "the query"])
        pass_ = cast(Pass, rng.choice(["single_cut", "decide", "draw", "room"]))
        return WorkLimit.of(pass_, what, Limit(met, values[met]), spent, open_)

    def room(self) -> Room:
        rng = self.rng
        framed = rng.random() < 0.4
        undetermined = None
        if rng.random() < 0.1:
            undetermined = Undetermined(
                rng.choice(
                    [None, tuple(self.name() for _ in range(rng.randrange(0, 3)))]
                )
            )

        def gap() -> tuple[int, int, bool]:
            placed = rng.randrange(0, 400)
            return placed, placed + rng.choice([0, 0, 10, 250]), rng.random() < 0.4

        def rows() -> tuple[str, str]:
            if rng.random() < 0.7:
                k = rng.randrange(2)
                return ROWS[k], ROWS[k + 1]
            return rng.choice(ROWS), rng.choice(ROWS)

        gaps = None
        if rng.random() < 0.8:
            gaps = tuple(
                RowGap(
                    *rows(),
                    *gap(),
                    frame=rng.choice(FRAMES) if framed else "",
                )
                for _ in range(rng.randrange(0, 5))
            )
        frames = ()
        if framed:
            frames = tuple(
                FrameGap(rng.choice(FRAMES), rng.choice(FRAMES), *gap())
                for _ in range(rng.randrange(0, 3))
            )
        conflict = rng.choice([None, self.conflict()])
        return Room(
            gaps,
            rng.choice(["", "", "More room for the taps"]),
            conflict,
            frames,
            framed,
            undetermined,
        )


class FailureWordsTest(unittest.TestCase):
    """Plain failure and room texts match Python's own."""

    def test_every_failure_is_written_alike(self) -> None:
        seeded = _Seeded(random.Random(6))
        met: dict[str, int] = {}
        for _ in range(3000):
            try:
                error = seeded.failure()
                message = messages.failure_of(error)
            except (LayoutError, TypeError):
                continue
            data = message.SerializeToString()
            try:
                python = messages.error_of_message(message)
            except ValueError as refused:
                with self.assertRaises(ValueError) as found:
                    rust.text(data)
                self.assertEqual(str(found.exception), str(refused))
                met["refused"] = met.get("refused", 0) + 1
                continue
            self.assertEqual(rust.text(data), str(python), str(python))
            kind = type(python).__name__
            met[kind] = met.get(kind, 0) + 1
        for kind in [
            "ConstraintError",
            "Unanchored",
            "BoxDependent",
            "Unproven",
            "WorkLimit",
            "OutOfBudget",
            "LayoutError",
            "UnspecifiedGeometry",
            "Fault",
            "CellError",
            "TechError",
        ]:
            self.assertGreater(met.get(kind, 0), 5, (kind, met))

    def test_a_conflict_of_sites_is_written_alike(self) -> None:
        seeded = _Seeded(random.Random(11))
        met = 0
        for _ in range(80):
            joint = seeded.conflict()
            branch = seeded.conflict()
            for sites in (
                SiteConflict(
                    "s",
                    ("s", "t"),
                    (
                        AlternativeConflict("aligned", "its windows don't overlap"),
                        AlternativeConflict("two_vias", conflict=branch),
                    ),
                ),
                SiteConflict("", ("s", "t", "u")),
            ):
                try:
                    message = messages.failure_of(
                        ConstraintError(None, replace(joint, sites=sites))
                    )
                except (LayoutError, TypeError):
                    continue
                data = message.SerializeToString()
                try:
                    python = messages.error_of_message(message)
                except ValueError as refused:
                    with self.assertRaises(ValueError) as found:
                        rust.text(data)
                    self.assertEqual(str(found.exception), str(refused))
                    continue
                self.assertEqual(rust.text(data), str(python), str(python))
                met += 1
        self.assertGreater(met, 40)

    def test_every_room_is_described_alike(self) -> None:
        seeded = _Seeded(random.Random(62))
        met = 0
        for _ in range(500):
            room = seeded.room()
            try:
                message = messages.message_of(room)
                decoded = messages.room_of_message(message)
            except (LayoutError, ValueError):
                continue
            self.assertEqual(
                rust.room_describe(message.SerializeToString()),
                decoded.describe(),
            )
            met += 1
        self.assertGreater(met, 200)

    def test_a_message_that_the_decoding_refuses_is_refused_alike(self) -> None:
        limited = messages.failure_of(
            WorkLimit.of(
                "draw",
                "level 1",
                Limit("work", 10.0),
                [],
                OpenChoices(order_kinds=(OrderKinds("pin", "via", 2, 3),)),
            )
        )
        twice = lowering_pb2.Failure()
        twice.CopyFrom(limited)
        twice.work_limit.open.order_kinds.add().CopyFrom(
            twice.work_limit.open.order_kinds[0]
        )
        unknown = lowering_pb2.Failure()
        unknown.CopyFrom(limited)
        unknown.work_limit.open.order_kinds[0].first = "nothing"
        no_limit = lowering_pb2.Failure()
        no_limit.CopyFrom(limited)
        no_limit.work_limit.ClearField("work")
        row = Row((("a.x", 1),), 0, None, "r")
        conflict = messages.failure_of(
            ConstraintError(None, Conflict((row,), 5, (1,), 1))
        )
        factor = lowering_pb2.Failure()
        factor.CopyFrom(conflict)
        factor.conflict.conflict.factors.factors[0] = "x"
        anchored = messages.failure_of(Unanchored(["a.x"]))
        anchored.unanchored.points[0].point = "b"
        cases = {
            "an order kinds' pair given twice": twice,
            "an order kind of no kind": unknown,
            "a work limit of no limit": no_limit,
            "a factor of no number": factor,
            "an unanchored point of another name": anchored,
            "a refusal of no kind": lowering_pb2.Failure(
                refused=lowering_pb2.Refused(text="t")
            ),
            "no failure": lowering_pb2.Failure(),
        }
        for name, message in cases.items():
            with self.subTest(name):
                with self.assertRaises(ValueError) as python:
                    messages.error_of_message(message)
                with self.assertRaises(ValueError) as found:
                    rust.text(message.SerializeToString())
                self.assertEqual(str(found.exception), str(python.exception))
        for data in [
            limited.SerializeToString()[:-1],
            b"\x32\x05\x08\x01\x12\x01\xff",
        ]:
            with self.subTest(data=data):
                with self.assertRaises(DecodeError):
                    lowering_pb2.Failure.FromString(data)
                with self.assertRaises(ValueError):
                    rust.text(data)


if __name__ == "__main__":
    unittest.main()
