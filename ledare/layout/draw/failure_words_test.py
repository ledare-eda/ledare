"""failure_words (draw/failure_words.rs) against the Python: each of the
lowering's failures, of every class, as `str(messages.error_of_message(m))`
writes it, and as diagram.py's `located` writes it in a diagram's names, on
seeded failures that the Python makes and `messages.failure_of` encodes,
located in a made diagram and its expansion; and python_text's `\\w` against
Python's over every character."""

from __future__ import annotations

import random
import re
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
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
    Unfilled,
    Unseparated,
)
from ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Conflict,
    ConstraintError,
    Fault,
    Row,
    Unanchored,
    UnspecifiedGeometry,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import Lack, Ruled, RuledOut, Unproven
from ledare.layout.routing.orders import SpatialOrder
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
    return found


def _outcome(written: Callable[[], str]) -> tuple[str, str]:
    """What `written` gives, `("said", text)`, or the exact class of what it
    raised and its words, as the crate's `located` gives them."""
    try:
        return ("said", written())
    except (ValueError, IndexError) as error:
        return (type(error).__name__, str(error))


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
            rng.choice(
                ["", "top_plate", "bottom_plate", "spacing", "array", "reserved"]
            ),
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
            "XC1" if by == "reserved" else "",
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
                self.assertEqual(found, expected, expected)
                if not bad:
                    said = expected[1]
                if expected[0] != "said":
                    met[expected[0]] = met.get(expected[0], 0) + 1
            kind = type(python).__name__
            if said != str(python):
                kind += " located"
            met[kind] = met.get(kind, 0) + 1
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

    def test_word_characters_are_pythons(self) -> None:
        word = re.compile(r"\w")
        wrong = [
            c
            for c in range(0x110000)
            if not 0xD800 <= c < 0xE000
            and bool(word.match(chr(c))) != rust.is_word(chr(c))
        ]
        self.assertEqual(wrong, [])

    def test_identifiers_are_pythons(self) -> None:
        # Over every character, as a first character and after one, its
        # `str.isidentifier` by the interpreter's Unicode, which unicode-ident's
        # newer tables and python_text's table of where they part give.
        def ranges(found: list[int]) -> list[tuple[str, str]]:
            spans: list[tuple[int, int]] = []
            for c in found:
                if spans and spans[-1][1] == c - 1:
                    spans[-1] = (spans[-1][0], c)
                else:
                    spans.append((c, c))
            return [(f"{a:#X}", f"{b:#X}") for a, b in spans]

        every = [c for c in range(0x110000) if not 0xD800 <= c < 0xE000]
        first = [
            c for c in every if chr(c).isidentifier() != rust.is_identifier(chr(c))
        ]
        after = [
            c
            for c in every
            if ("a" + chr(c)).isidentifier() != rust.is_identifier("a" + chr(c))
        ]
        self.assertEqual((ranges(first), ranges(after)), ([], []))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
