# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""failure_words (draw/failure_words.rs) against the Python: each of the
lowering's failures, of every class, as `str(messages.error_of_message(m))`
writes it, and as diagram.py's `located` writes it in a diagram's names, on
seeded failures that the Python makes and `messages.failure_of` encodes,
located in a made diagram and its expansion; and a conflict with its room, of
every kind that its words say, by the diagram's gap statements among them."""

from __future__ import annotations

import random
import sys
import tempfile
import unittest
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import cast

from google.protobuf.message import DecodeError

from ledare.layout.cell import CellError
from ledare.layout.draw import _failure_words_testing as rust
from ledare.layout.errors import LayoutError, ProgramError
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
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import TechError

# The diagram's text, its lines of ASCII and not, by which the places'
# lines and columns are found.
TEXT = (
    "rows:\n"
    "  tail: nmos M1 M2  # é tail\n"
    "frame first:\n"
    "  t_tail ---- X1 ---- end.C27.load+2\n"
    "  col tail_col: v1 v2\n"
    "def sub():\n"
    "  call sub()\n"
    # Gap statements, which a room's words quote: a call on one line, one
    # wrapped over three, with a string's brackets and an escaped quote,
    # a triple-quoted string, one that no bracket closes, one whose bracket
    # is on the next line, a line of no call, of a comma, and of spaces.
    "exact_gap(tail, load, 200)\n"
    "  exact_gap(\n"
    "      mid, load,\n"
    '      gap="a)b",\n'
    "  )\n"
    "least_gap(tail, mid, 'x\\'(', 40),\n"
    'exact_gap(mid, tail, """(""", 10)  # é\n'
    "exact_gap(load, open, [\n"
    "exact_gap\n"
    "(later)\n"
    "  no_call_here,\n"
    ",\n"
    "   \n"
    'exact_gap(left, right, "\n'
).encode()


# The same text with lines of bytes of no UTF-8 after it, which places in
# them refuse as Python's decoding refused them: X9 and X8, which labelled
# orders name, so that only their places' positions read them, and X7.
BAD = TEXT + b"  \xff X9\n  \xfe\xfe X8\n  \xc3 X7\n"


def _at(text: str, source: bytes = TEXT) -> tuple[int, int]:
    start = source.find(text.encode())
    assert start >= 0, text
    return start, start + len(text.encode())


# The names that the expansion places, each by the text that it stands at.
PLACED = {
    "M1": "M1",
    "M2": "M2",
    "X1": "X1",
    "t_tail": "t_tail",
    "end.C27.load+2": "end.C27.load+2",
    "v1": "v1",
    "v2": "v2",
    "seg.a": "----",
    "c1": "sub()",
    "o.labelled": "first",
    # A name of nothing, which Python's regular expression matches at
    # every place that the words around allow.
    "": "rows",
}

# Names that nothing places, which keep their words, but in `BAD`.
UNPLACED = ["nowhere", "X1x", "q", "X9", "X8", "X7"]


# What the made expansion says of its two joins that take a via each.
APART = "X1 and M1 stand apart."


def expanded(bad: bool = False) -> expansion_pb2.Expanded:
    """The made expansion; with `bad`, of `BAD`, its last three lines'
    names placed too."""
    found = expansion_pb2.Expanded()
    if bad:
        for name in ["X9", "X8", "X7"]:
            start, end = _at(name, BAD)
            found.provenance.add(name=name, start=start, end=end, what=f"the {name}")
        found.graph.orders.add(name="X9", label="l9", items=["X1", "v1"])
        found.graph.orders.add(name="X8", label="l8", items=["X1", "v1"])
    for name, text in PLACED.items():
        start, end = _at(text)
        origin = found.provenance.add(
            name=name, start=start, end=end, what=f"the {name}"
        )
        if name in ("M1", "M2"):
            origin.row = "tail"
        if name == "c1":
            call_start, call_end = _at("call sub()")
            origin.callers.add(start=call_start, end=call_end)
    frame_start, frame_end = _at("frame first:")
    frame = found.frames.add(
        name="first", label="first", start=frame_start, end=frame_end
    )
    track = frame.tracks.add(label="t_tail")
    track.wires.add(name="w", stops=["X1", "end.C27.load+2"])
    frame.columns.add(label="tail_col", nodes=["v1", "v2", "X1"])
    unlabelled = found.frames.add(name="second", start=0, end=4)
    unlabelled.tracks.add(label="i3").wires.add(name="w2", stops=["t_tail"])
    found.graph.segments.add(name="seg.a", start="X1", end="v1")
    found.graph.segments.add(name="seg.b", start="t_tail", end="nowhere")
    found.graph.correspondences.add(name="c1")
    found.graph.orders.add(name="o.labelled", label="l", items=["X1", "v1"])
    # Two rows' joins that take a via each, the upper's via and escape X1
    # and v1, the lower's M1 and M2, apart on m1 and via1: the words said
    # after a lack of a separation between one of each there.
    found.apart.add(
        upper=["X1", "v1"],
        lower=["M1", "M2"],
        layers=["m1", "via1"],
        words=APART,
    )
    return found


def _outcome(written: Callable[[], str]) -> tuple[str, str]:
    """What `written` gives, `("said", text)`, or the exact class of what it
    raised and its words, as the crate's `located` gives them."""
    try:
        return ("said", written())
    except (ValueError, IndexError) as error:
        return (type(error).__name__, str(error))


# The rows and the frames that a seeded room's gaps name, and a name of
# none.
ROWS = ["tail", "load", "mid", "M1", "nowhere"]
FRAMES = ["first", "second", "third"]


class _Seeded:
    """Failures of every class, made of `rng`'s choices."""

    def __init__(self, rng: random.Random) -> None:
        self.rng = rng

    def name(self) -> str:
        names = [*PLACED, *UNPLACED, "$row.tail", "$frame.first", "$frame.second"]
        return self.rng.choice(names)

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
                heuristic_rooms=rng.randrange(0, 2),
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
        """A room of every kind that a conflict's words say: undetermined,
        of no gaps, of gaps that it widens or doesn't, pinned or free, of
        frames side by side or not, with a conflict whatever the gaps."""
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
            # Mostly two rows that a frame declares one above the other.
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

    def declarations(self, name: str) -> Declarations:
        """Rows' declarations whose gaps state some of the gaps that a
        seeded room names, each at a source of the file `name`'s lines or
        not, or none."""
        rng = self.rng
        lines = BAD.count(b"\n") + 1
        found = Declarations()
        # Of `place_rows`, its frame unnamed, or of `place_frames`.
        names = [""] if rng.random() < 0.5 else FRAMES[: rng.randrange(1, 4)]
        for frame_name in names:
            frame = found.frames.add(name=frame_name)
            for row in [*ROWS[:3], *rng.sample(ROWS, rng.randrange(0, 3))]:
                kind = rng.choice([0, 0, 1, 1, 2, 2, 3, 4])
                declared = frame.rows.add()
                if kind == 0:
                    declared.transistors.name = row
                elif kind == 1:
                    declared.taps.name = row
                elif kind == 2:
                    declared.resistors.name.str = row
                elif kind == 3:
                    declared.instances.name.int = 3
                else:
                    declared.other.str = row
            for _ in range(len(frame.rows) + rng.choice([-1, -1, 0])):
                frame.gaps.add(nm=10).source = self.source(name, lines)
        for _ in range(len(found.frames) - 1 + rng.choice([-1, 0, 0])):
            found.gaps.add(at_least=10).source = self.source(name, lines)
        return found

    def source(self, name: str, lines: int) -> str:
        """Where a gap's statement stands, as a declaration names it: a
        line of `name`, of another file, past its lines, or of a non-number;
        or nowhere."""
        rng = self.rng
        line = rng.randrange(1, lines + 1)
        return rng.choice(
            [
                "",
                f"{name}:{line}",
                f"{name}:{line}",
                f"{name}:{line}",
                f"{name}:{line}",
                f"other.stk:{line}",
                f"{name}:0",
                f"{name}:{lines + 1}",
                f"{name}:x",
                f"{name}:" + "0" * 30 + "1",
                f"{name}",
            ]
        )


class FailureWordsTest(unittest.TestCase):
    """Each failure's text, plain and located, alike."""

    def setUp(self) -> None:
        work = Path(tempfile.mkdtemp())
        self.path = work / "block.stk"
        self.path.write_bytes(TEXT)
        self.expanded = expanded()
        self.bad = work / "bad.stk"
        self.bad.write_bytes(BAD)
        self.bad_expanded = expanded(bad=True)

    def test_every_failure_is_written_alike(self) -> None:
        seeded = _Seeded(random.Random(6))
        met: dict[str, int] = {}
        for _ in range(3000):
            try:
                error = seeded.failure()
                message = messages.failure_of(error)
            except (LayoutError, TypeError):
                # A conflict whose text can't be written (`Unwritable`), or
                # one that the message refuses.
                continue
            data = message.SerializeToString()
            try:
                python = messages.error_of_message(message)
            except ValueError as refused:
                # Refused alike, in the decoding's words.
                with self.assertRaises(ValueError) as found:
                    rust.text(data)
                self.assertEqual(str(found.exception), str(refused))
                met["refused"] = met.get("refused", 0) + 1
                continue
            self.assertEqual(rust.text(data), str(python), str(python))
            said = str(python)
            for script, subcell, bad in [
                (False, "", False),
                (True, "", False),
                (False, "sub", False),
                (False, "", True),
            ]:
                path = self.bad if bad else self.path
                drawn = diagram.Diagram(
                    path,
                    Path("d"),
                    ("sky130A",),
                    "//b:b",
                    script=script,
                    subcell=subcell,
                )
                made = self.bad_expanded if bad else self.expanded
                expected = _outcome(lambda: str(diagram.located(python, drawn, made)))
                found = tuple(
                    rust.located(
                        data,
                        made.SerializeToString(),
                        BAD if bad else TEXT,
                        drawn.name,
                        drawn.writer,
                    )
                )
                if expected[0] == "UnicodeDecodeError":
                    # Rust reports UTF-8 decode failures in `Utf8Error` wording.
                    self.assertEqual(found[0], "UnicodeDecodeError", found)
                    self.assertIn("utf-8", found[1], found)
                else:
                    self.assertEqual(found, expected, expected)
                if not bad:
                    said = expected[1]
                if expected[0] != "said":
                    met[expected[0]] = met.get(expected[0], 0) + 1
            kind = type(python).__name__
            if said != str(python):
                kind += " located"
            met[kind] = met.get(kind, 0) + 1
            if APART in said:
                met["apart"] = met.get("apart", 0) + 1
        # Every class, and each of those that `located` names, located.
        for kind in [
            "ConstraintError",
            "ConstraintError located",
            "Unanchored located",
            "BoxDependent located",
            "Unproven located",
            "WorkLimit located",
            "OutOfBudget located",
            "LayoutError",
            "UnspecifiedGeometry",
            "Fault",
            "CellError",
            "TechError",
            # A place's bytes of no UTF-8, and an open pair of no items.
            "UnicodeDecodeError",
            "IndexError",
        ]:
            self.assertGreater(met.get(kind, 0), 5, (kind, met))
        # An unproven separation between two joins that take a via each,
        # which says what the expansion said of them: rarer, as only a
        # separation between one shape of each join counts, the first pair's
        # or a listed one's, which the cases of
        # `test_two_joins_apart_are_said_of_a_separation_between_them` hold.
        self.assertGreater(met.get("apart", 0), 0, met)

    def test_a_conflict_of_sites_is_written_alike(self) -> None:
        # A conflict with why each alternative of its site fails, or with
        # the sites that it joins, said after its rows, plain and located,
        # each alternative's conflict located as the conflict's rows are.
        seeded = _Seeded(random.Random(11))
        drawn = diagram.Diagram(self.path, Path("d"), ("sky130A",), "//b:b")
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
                expected = _outcome(
                    lambda p=python: str(diagram.located(p, drawn, self.expanded))
                )
                located = tuple(
                    rust.located(
                        data,
                        self.expanded.SerializeToString(),
                        TEXT,
                        drawn.name,
                        drawn.writer,
                    )
                )
                self.assertEqual(located, expected, expected)
                met += 1
        self.assertGreater(met, 40)

    def test_two_joins_apart_are_said_of_a_separation_between_them(self) -> None:
        # Said, alike, after a separation that the proof lacks between one
        # of the upper join's via and escape and one of the lower's, both on
        # a layer below the wire's, the first pair's or one listed after it
        # that the proof marks a separation, once however many lack one;
        # never of two shapes of one join, of a corner or an unfilled gap
        # between the two, first or listed, nor on the wire's own layer.
        def separation(
            first: str, second: str, layers: tuple[str, str] = ("m1", "m1")
        ) -> Unseparated:
            return Unseparated(
                first, layers[0], "a", second, layers[1], "a", "", 0, "", True
            )

        other = separation("X1x", "q")
        cases: list[tuple[str, Corner | Unfilled | Unseparated, list[Lack], bool]] = [
            ("upper's via, lower's", separation("X1", "M1"), [], True),
            ("lower's escape, upper's", separation("M2", "v1"), [], True),
            ("on via1", separation("X1", "M2", ("via1", "via1")), [], True),
            ("one join's via and escape", separation("X1", "v1"), [], False),
            ("the other join's", separation("M1", "M2"), [], False),
            ("on the wire's layer", separation("X1", "M1", ("m2", "m2")), [], False),
            (
                "one on the wire's layer",
                separation("X1", "M1", ("m1", "m2")),
                [],
                False,
            ),
            ("a corner", Corner("X1", "M1", "m1", "a", 100, "width", 140), [], False),
            (
                "an unfilled gap",
                Unfilled("X1", "a", "M1", "a", "m1", 60, 140, False, None, 140),
                [],
                False,
            ),
            (
                "a separation listed after the first",
                other,
                [
                    Lack("X1x", "m1", "q", "m1", unseparated=True),
                    Lack("X1", "m1", "M1", "m1", unseparated=True),
                ],
                True,
            ),
            (
                "two separations of the pair, the first and one listed",
                separation("X1", "M1"),
                [
                    Lack("X1", "m1", "M1", "m1", unseparated=True),
                    Lack("v1", "via1", "M2", "via1", unseparated=True),
                ],
                True,
            ),
            (
                "a corner or a fill listed after the first",
                other,
                [
                    Lack("X1x", "m1", "q", "m1", unseparated=True),
                    Lack("X1", "m1", "M1", "m1"),
                ],
                False,
            ),
            (
                "a separation of one join listed after the first",
                other,
                [Lack("X1", "m1", "v1", "m1", unseparated=True)],
                False,
            ),
            (
                "a separation on the wire's layer listed after the first",
                other,
                [Lack("X1", "m2", "M1", "m2", unseparated=True)],
                False,
            ),
        ]
        drawn = diagram.Diagram(self.path, Path("d"), ("sky130A",), "//b:b")
        for name, lacking, lacks, says in cases:
            with self.subTest(name):
                error = Unproven(lacking, lacks, len(lacks), None)
                data = messages.failure_of(error).SerializeToString()
                python = messages.error_of_message(messages.failure_of(error))
                expected = _outcome(
                    lambda python=python: str(
                        diagram.located(python, drawn, self.expanded)
                    )
                )
                found = tuple(
                    rust.located(
                        data,
                        self.expanded.SerializeToString(),
                        TEXT,
                        drawn.name,
                        drawn.writer,
                    )
                )
                self.assertEqual(found, expected)
                self.assertEqual(expected[0], "said", expected)
                self.assertEqual(expected[1].count(APART), int(says), expected[1])

    def test_a_conflicts_room_is_written_alike(self) -> None:
        # A conflict, as lowered.py's `_failed` raises it, its room a
        # function that its message calls, located as diagram.py's
        # `located` locates it, with the rows' declarations or none: the
        # room found, none, unfound, or a work limit met finding it; alike,
        # and asking for it alike, which a refusal in locating its conflict
        # forestalls.
        seeded = _Seeded(random.Random(62))
        met: dict[str, int] = {}
        for _ in range(3000):
            rng = seeded.rng
            try:
                conflict = seeded.conflict()
                plain = messages.failure_of(ConstraintError.of(conflict))
            except LayoutError:
                continue
            kind = rng.choice(["found", "found", "found", "none", "unfound", "limit"])
            room: Room | None = None
            unfound: Exception = ProgramError("the room's request gave a Drawn")
            limit = seeded.work_limit()
            found = b""
            if kind == "found":
                room = seeded.room()
                try:
                    found = messages.message_of(room).SerializeToString()
                    room = messages.room_of_message(messages.message_of(room))
                except (LayoutError, ValueError):
                    continue
            elif kind == "unfound":
                unfound = rng.choice(
                    [
                        unfound,
                        LayoutError("lower: a refusal"),
                        OSError("the lowering's I/O"),
                    ]
                )
                found = f"{type(unfound).__name__}: {unfound}".encode()
            elif kind == "limit":
                try:
                    found = messages.failure_of(limit).SerializeToString()
                except TypeError:
                    continue
            for script, subcell, bad in [
                (False, "", False),
                (True, "", False),
                (False, "sub", False),
                (False, "", True),
            ]:
                path = self.bad if bad else self.path
                drawn = diagram.Diagram(
                    path,
                    Path("d"),
                    ("sky130A",),
                    "//b:b",
                    script=script,
                    subcell=subcell,
                )
                made = self.bad_expanded if bad else self.expanded
                declared = rng.choice([None, *[seeded.declarations(drawn.name)] * 3])
                asked: list[bool] = []

                def find(
                    kind: str = kind,
                    room: Room | None = room,
                    unfound: Exception = unfound,
                    limit: WorkLimit = limit,
                    asked: list[bool] = asked,
                ) -> Room | None:
                    asked.append(True)
                    if kind == "unfound":
                        raise unfound
                    if kind == "limit":
                        raise limit
                    return room

                error = ConstraintError.of(conflict, find)
                expected = (
                    *_outcome(
                        lambda: str(diagram.located(error, drawn, made, declared))
                    ),
                    bool(asked),
                )
                result = rust.located_with_room(
                    plain.SerializeToString(),
                    made.SerializeToString(),
                    BAD if bad else TEXT,
                    drawn.name,
                    drawn.writer,
                    kind,
                    found,
                    None if declared is None else declared.SerializeToString(),
                )
                if expected[0] == "UnicodeDecodeError":
                    # Rust reports UTF-8 decode failures in `Utf8Error` wording.
                    self.assertEqual(
                        (result[0], result[2]),
                        ("UnicodeDecodeError", expected[2]),
                        result,
                    )
                    self.assertIn("utf-8", result[1], result)
                elif ": UnicodeDecodeError: " in expected[1]:
                    exp_head, _ = expected[1].split(": UnicodeDecodeError: ", 1)
                    self.assertIn(": UnicodeDecodeError: ", result[1], result)
                    res_head, res_tail = result[1].split(": UnicodeDecodeError: ", 1)
                    self.assertEqual(
                        (result[0], res_head, result[2]),
                        (expected[0], exp_head, expected[2]),
                        result,
                    )
                    self.assertIn("utf-8", res_tail, result)
                else:
                    self.assertEqual(tuple(result), expected, expected)
                said = expected[1]
                if expected[0] != "said":
                    met[expected[0]] = met.get(expected[0], 0) + 1
                elif kind == "found" and room is not None:
                    if "which the diagram pins nearer" in said:
                        met["stated"] = met.get("stated", 0) + 1
                    if "which the script pins nearer" in said:
                        met["stated by a script"] = met.get("stated by a script", 0) + 1
                    if "\n" + drawn.name + ":" in said and "nm at the least" in said:
                        met["quoted"] = met.get("quoted", 0) + 1
                    for words in [
                        "could not be determined",
                        "frames' gaps",
                        "rows' gaps",
                        "whatever the gaps between the rows and the frames",
                        "whatever the gaps, every",
                        "wouldn't let them all hold.",
                        "The lowering widens the others itself",
                    ]:
                        if words in said:
                            met[words] = met.get(words, 0) + 1
                else:
                    met[kind] = met.get(kind, 0) + 1
                if not asked:
                    met["not asked"] = met.get("not asked", 0) + 1
        for kind in [
            "stated",
            "stated by a script",
            "quoted",
            "could not be determined",
            "frames' gaps",
            "rows' gaps",
            "whatever the gaps between the rows and the frames",
            "whatever the gaps, every",
            "wouldn't let them all hold.",
            "The lowering widens the others itself",
            "none",
            "unfound",
            "limit",
            "not asked",
            # A place's or a statement's bytes of no UTF-8.
            "UnicodeDecodeError",
        ]:
            self.assertGreater(met.get(kind, 0), 5, (kind, met))

    def test_a_message_that_the_decoding_refuses_is_refused_alike(self) -> None:
        # Each refused by both decodings, in messages.py's words.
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
        # Bytes that don't decode, refused by protobuf and buffa each in its
        # own words, a departure of buffa's that only a corrupted file holds
        # (decisions/pdks_and_tools.md, buffa's entry): truncated, and of a
        # string of no UTF-8.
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
    unittest.main(argv=sys.argv[:1])
