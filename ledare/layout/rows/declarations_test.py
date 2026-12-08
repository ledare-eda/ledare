# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the rows' declarations: `row` and `tap`, what they refuse at once,
their sources and their reprs; and how a DeclarationError renders native
placement's problems."""

from __future__ import annotations

import dataclasses
import inspect
import pickle
import threading
import unittest
from typing import Any, cast

from ledare.layout.rows import placement_pb2, testing
from ledare.layout.rows.declarations import (
    DeclarationError,
    Problem,
    RowsError,
    Taps,
    Transistors,
    ring,
    row,
    tap,
)
from ledare.layout.rows.native import Resistors, declared, frame

# What is wrong with a mark that isn't between two names, by the mark.
_MISPLACED = (
    '"{}" stands between two devices\' names, as in "M1 ~ M2": a mark at a '
    "row's end, or beside its axis, where the nets decide, joins nothing"
)


def _quoted(text: str) -> str:
    """`text`, which holds no quote, as a declaration's string literal: in
    double quotes, escaped as Python's repr escapes it."""
    return f'"{repr(text)[1:-1]}"'


def _here(offset: int = 0) -> str:
    """This file's name and the line of the call, `offset` lines on: the
    source of a declaration made there."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return f"declarations_test.py:{frame.f_back.f_lineno + offset}"


class ItemsTest(unittest.TestCase):
    """`tap` and `row`, which native rows are declared with."""

    maxDiff = None

    def test_tap_and_row_make_declarations(self) -> None:
        self.assertEqual(tap("vdd", name="top"), Taps("vdd", name="top"))
        self.assertEqual(
            row("M1 M2 | M1 M2", sd="up"),
            Transistors(("M1", "M2"), ("M1", "M2"), sd="up"),
        )
        self.assertEqual(row("M5", sd="down"), Transistors(("M5",), sd="down"))
        self.assertEqual(
            row("M3       | M4", sd="down"), Transistors(("M3",), ("M4",), sd="down")
        )
        made, here = row("M1 | M2", sd="up"), _here()
        self.assertEqual(made.source, here)
        made, here = tap("vss"), _here()
        self.assertEqual(made.source, here)

    def test_row_puts_dummies_at_its_ends(self) -> None:
        """None by default; and dummies that aren't a whole number from 0
        are an error at once, after the line of the call of `row`."""
        self.assertEqual(row("M5", sd="up").dummies, 0)
        self.assertEqual(
            row("M4 M4 | M4 M4", sd="down", dummies=1),
            Transistors(("M4", "M4"), ("M4", "M4"), sd="down", dummies=1),
        )
        self.assertEqual(
            row("M1 | M2", sd="up", dummies=2),
            Transistors(("M1",), ("M2",), sd="up", dummies=2),
        )
        for wrong, shown in ((-1, "-1"), (2.0, "2.0"), (False, "False")):
            with self.subTest(shown):
                with self.assertRaises(DeclarationError) as raised:
                    row("M1 | M2", sd="up", dummies=cast(Any, wrong))
                given = "" if wrong is False else f", dummies={shown}"
                self.assertEqual(
                    str(raised.exception),
                    f'{_here(-4)}: row("M1 | M2", sd="up"{given}): dummies is '
                    f"{shown}; a row's dummies are a whole number from 0, the dummy "
                    "fingers at each of its ends",
                )

    def test_tap_rail_width_is_part_of_its_declaration(self) -> None:
        made, here = tap("vdd", name="top", rail_width=900), _here()
        self.assertEqual(made.source, here)
        self.assertEqual(made.rail_width, 900)
        self.assertEqual(made, Taps("vdd", name="top", rail_width=900))
        self.assertEqual(repr(made), 'tap("vdd", name="top", rail_width=900)')
        self.assertIsNone(tap("vss").rail_width)
        self.assertEqual(repr(tap("vss", rail_width=None)), 'tap("vss")')
        self.assertNotEqual(made, dataclasses.replace(made, rail_width=None))
        self.assertEqual(pickle.loads(pickle.dumps(made)), made)
        for wrong in (0, -1, 2.0, False, True):
            with self.subTest(width=wrong):
                with self.assertRaises(DeclarationError) as raised:
                    tap("vss", rail_width=cast(Any, wrong))
                self.assertRegex(
                    str(raised.exception), r"declarations_test\.py:\d+: tap\("
                )
                self.assertIn(
                    "positive whole number of nanometres", str(raised.exception)
                )
                with self.assertRaises(DeclarationError):
                    Taps("vss", rail_width=cast(Any, wrong))

    def test_tap_contact_rows_are_part_of_its_declaration(self) -> None:
        made = tap("vdd", name="top", contact_rows=2)
        self.assertEqual(made.contact_rows, 2)
        self.assertEqual(made, Taps("vdd", name="top", contact_rows=2))
        self.assertEqual(repr(made), 'tap("vdd", name="top", contact_rows=2)')
        # One row is the default, which repr leaves out.
        self.assertEqual(tap("vss").contact_rows, 1)
        self.assertEqual(tap("vss", contact_rows=1), tap("vss"))
        self.assertEqual(repr(tap("vss", contact_rows=1)), 'tap("vss")')
        self.assertNotEqual(made, dataclasses.replace(made, contact_rows=1))
        self.assertEqual(pickle.loads(pickle.dumps(made)), made)
        for wrong in (0, -1, 2.0, False, True):
            with self.subTest(rows=wrong):
                with self.assertRaises(DeclarationError) as raised:
                    tap("vss", contact_rows=cast(Any, wrong))
                self.assertRegex(
                    str(raised.exception), r"declarations_test\.py:\d+: tap\("
                )
                self.assertIn("a whole number from 1", str(raised.exception))
                with self.assertRaises(DeclarationError):
                    Taps("vss", contact_rows=cast(Any, wrong))

    def test_tap_width_is_part_of_its_declaration(self) -> None:
        made = tap("vdd", name="guard", width=2000)
        self.assertEqual(made.width, 2000)
        self.assertEqual(repr(made), 'tap("vdd", name="guard", width=2000)')
        self.assertIsNone(tap("vss").width)
        for wrong in (0, -1, 2.0, False):
            with self.subTest(width=wrong):
                with self.assertRaises(DeclarationError) as raised:
                    tap("vss", width=cast(Any, wrong))
                self.assertIn("a tap's width is a positive", str(raised.exception))
        with self.assertRaises(DeclarationError) as raised:
            tap("vss", width=2000, contact_rows=2)
        self.assertIn("not both", str(raised.exception))

    def test_strings_that_arent_rows_are_errors(self) -> None:
        """At once, after the line of the call of `row`."""
        cases = {
            "M1 | M2 | M3": 'it has 2 axes; a row has at most one "|"',
            "M1|M2": '"M1|M2" isn\'t a device\'s name; "|", the axis, stands '
            'apart from the names, as in "M1 | M2"',
            "M1 M2 | M3": "it names 2 devices left of the axis and 1 right of it; a "
            "mirrored row names as many on each side, each the mirror image of the "
            "one at the mirrored place",
            "M1 | M2 M3": "it names 1 device left of the axis and 2 right of it; a "
            "mirrored row names as many on each side, each the mirror image of the "
            "one at the mirrored place",
            "": "it names no devices; a row names one or more",
            " | ": "it names no devices; a row names one or more",
            "tap vss": 'a row string names devices; write a tap row as tap("vss")',
            "tap": "a row string names devices; write a tap row as tap(net)",
            "M1 | M2  # the pair": "a row string names devices; write a comment "
            "after it, as Python's",
            "MP\nMN": "a row string is one row; declare each row with a row(...) "
            "of its own, from the top down",
            # Marks stand apart from the names, between two of a half.
            "MD3~M3": '"MD3~M3" isn\'t a device\'s name; "~", a mark, stands '
            'apart from the names, as in "M1 ~ M2"',
            "M7 /M5": '"/M5" isn\'t a device\'s name; "/", a mark, stands apart '
            'from the names, as in "M1 / M2"',
            "~ M1 M2": _MISPLACED.format("~"),
            "M1 M2 /": _MISPLACED.format("/"),
            "M1 ~ ~ M2": _MISPLACED.format("~"),
            "M1 ~ / M2": _MISPLACED.format("/"),
            "M1 ~ | M2": _MISPLACED.format("~"),
            "M1 | / M2": _MISPLACED.format("/"),
            "MD3 ~ M3 | M4 MD4": "its right half's marks aren't the mirror images "
            'of its left half\'s: a mirrored row is written "MD3 ~ M3 | M4 ~ MD4", '
            "each mark at the mirrored place, as the halves are drawn as mirror "
            "images",
            "A ~ B / C | C ~ B / A": "its right half's marks aren't the mirror "
            "images of its left half's: a mirrored row is written "
            '"MD3 ~ M3 | M4 ~ MD4", each mark at the mirrored place, as the halves '
            "are drawn as mirror images",
        }
        for text, message in cases.items():
            with self.subTest(text):
                with self.assertRaises(DeclarationError) as raised:
                    row(text, sd="up")
                self.assertEqual(
                    str(raised.exception),
                    f'{_here(-3)}: row({_quoted(text)}, sd="up"): {message}',
                )

    def test_marks_between_neighbours(self) -> None:
        """A mark between two names of a half, which a mirrored row's right
        half has at the mirrored places; none where no mark is."""
        made = row("MD3 ~ M3 | M4 ~ MD4", sd="down")
        self.assertEqual((made.left, made.right), (("MD3", "M3"), ("M4", "MD4")))
        self.assertEqual(made.marks, ("~",))
        made = row("A ~ B C / D", sd="up")
        self.assertEqual(made.left, ("A", "B", "C", "D"))
        self.assertEqual(made.marks, ("~", "", "/"))
        made = row("A / B ~ C | C' ~ B' / A'", sd="up")
        self.assertEqual(made.marks, ("/", "~"))
        self.assertEqual(row("M1 M2 | M2 M1", sd="up").marks, ())
        self.assertEqual(
            testing.parse_row("A ~ B | B ~ A"), (("A", "B"), ("B", "A"), ("~",))
        )
        with self.assertRaisesRegex(RowsError, '^"A ~": "~" stands between'):
            testing.parse_row("A ~")

    def test_a_turning_that_isnt_one_is_an_error(self) -> None:
        """At once, after the line of the call of `row`: one that is none of
        the choices, and none, as nothing chooses a row's turning."""
        for wrong, call, shown in (
            ("Up", 'row("M1 | M2", sd="Up")', '"Up"'),
            (None, 'row("M1 | M2")', "None"),
        ):
            with self.subTest(sd=wrong):
                with self.assertRaises(DeclarationError) as raised:
                    row("M1 | M2", sd=cast(Any, wrong))
                self.assertEqual(
                    str(raised.exception),
                    f"{_here(-3)}: {call}: sd is {shown}; a row's "
                    'sources and drains are "up" or "down"',
                )

    def test_declarations_print_as_the_code_that_makes_them(self) -> None:
        cases: list[tuple[object, str]] = [
            (tap("vdd"), 'tap("vdd")'),
            (tap("vss", name="ground"), 'tap("vss", name="ground")'),
            (row("M1 | M2", sd="up"), 'row("M1 | M2", sd="up")'),
            (
                row("M4 M4", sd="down", dummies=1, name="mirror"),
                'row("M4 M4", sd="down", dummies=1, name="mirror")',
            ),
            (row("M5", sd="up"), 'row("M5", sd="up")'),
            (
                row("MD3 ~ M3 | M4 ~ MD4", sd="down"),
                'row("MD3 ~ M3 | M4 ~ MD4", sd="down")',
            ),
            (row("A ~ B C / D", sd="up"), 'row("A ~ B C / D", sd="up")'),
            # What a row string can't write, by the constructor.
            (
                Transistors(("M1", "M2"), (), sd="up"),
                'Transistors(("M1", "M2"), (), sd="up")',
            ),
            (
                Transistors(("M|1",), sd="up", dummies=-1),
                'Transistors(("M|1",), sd="up", dummies=-1)',
            ),
            (
                Transistors(("A", "B"), sd="up", marks=("=",)),
                'Transistors(("A", "B"), sd="up", marks=("=",))',
            ),
        ]
        for made, code in cases:
            with self.subTest(code):
                self.assertEqual(repr(made), code)

    def test_a_value_that_holds_itself_is_a_recursion_error(self) -> None:
        """A row's field that holds itself, or is nested deeper than
        Python's recursion goes, is a RecursionError of its `repr`, where the
        extension's read of it once overflowed the stack and ended the
        process (commit 03c406a0d)."""
        holding: list[object] = []
        holding.append(holding)
        deep: list[object] = []
        for _ in range(2000):
            deep = [deep]
        for sd, words in (
            (holding, "holds itself"),
            ((holding,), "holds itself"),
            (deep, "nested deeper than 1000 levels"),
        ):
            made = row("M1", sd="up")
            object.__setattr__(made, "sd", sd)
            with self.subTest(words):
                with self.assertRaisesRegex(RecursionError, words):
                    repr(made)

    def test_a_deep_value_is_read_on_a_small_stack(self) -> None:
        """The extension reads a row's field, and writes it, by stacks of
        its own, not by recursion: on a thread of a 128 KiB stack, a field
        nested 1,001 or 100,000 deep is the RecursionError of its depth, and
        one 1,000 deep, the deepest that it takes, is written whole, where a
        walk once per level would end the process."""
        deepest: object = "up"
        for _ in range(1000):
            deepest = [deepest]
        past: object = [deepest]
        deeper: object = "up"
        for _ in range(100_000):
            deeper = [deeper]
        outcomes: list[str] = []

        def run() -> None:
            for sd in (deepest, past, deeper):
                made = row("M1", sd="up")
                object.__setattr__(made, "sd", sd)
                try:
                    outcomes.append(repr(made))
                except RecursionError as error:
                    outcomes.append(f"RecursionError: {error}")

        size = threading.stack_size(128 * 1024)
        try:
            worker = threading.Thread(target=run)
            worker.start()
            worker.join()
        finally:
            threading.stack_size(size)
        too_deep = (
            "RecursionError: a declaration's value is nested deeper than 1000 levels"
        )
        self.assertEqual(
            outcomes,
            [
                'Transistors(("M1",), sd=' + "[" * 1000 + "'up'" + "]" * 1000 + ")",
                too_deep,
                too_deep,
            ],
        )


class SourceTest(unittest.TestCase):
    def test_a_declaration_gets_the_line_that_makes_it(self) -> None:
        made, here = Transistors(("M1",), sd="up"), _here()
        self.assertEqual(made.source, here)

    def test_a_helper_names_its_own_line(self) -> None:
        def taps(net: str) -> Taps:
            return Taps(net)

        line = _here(-2)
        self.assertEqual(taps("vdd").source, line)

    def test_sources_take_no_part_in_equality(self) -> None:
        a, b = Taps("vdd", source="a.py:1"), Taps("vdd", source="b.py:2")
        self.assertEqual(a, b)
        self.assertEqual(hash(a), hash(b))
        self.assertEqual(dataclasses.replace(a).source, "a.py:1")
        self.assertIsNone(Taps("vdd", source=None).source)


def _problems(
    problems: list[Problem], frame: str = "", index: int = 0
) -> placement_pb2.Problems:
    """``problems`` as a placement's result names them."""
    return placement_pb2.Problems(
        problems=[
            placement_pb2.Problem(path=p.path, wrong=p.wrong, valid=p.valid)
            for p in problems
        ],
        frame=frame,
        index=index,
    )


class ErrorTest(unittest.TestCase):
    """The rows' problems as `DeclarationError` says them, in the rows'
    crate's words (rows/messages_tests.rs holds every case of them)."""

    maxDiff = None

    def test_native_problems_name_their_rows(self) -> None:
        """Each problem of a row after its source and its declaration,
        numbered among the rows as place_rows takes them, a passive row
        among them; a problem of them all after place_rows(...); any other
        path as it is; then the rows."""
        top = Taps("vdd", name="top", source="a.py:1")
        pair = Transistors(("M1",), ("M2",), sd="up", name="pair", source="a.py:2")
        loads = Resistors(("R1", "R2"), None, "loads", "down", source="a.py:3")
        ground = Taps("vss", name="ground", source="a.py:4")
        rows = [top, pair, loads, ground]
        problems = [
            Problem("rows[1]", "wrong", "valid"),
            Problem("", "nothing", ""),
            Problem("rows[2].sd", "deep", ""),
        ]
        error = DeclarationError.invalid_native(
            _problems(problems), declared(rows=rows).declarations
        )
        self.assertEqual(
            str(error),
            "\n".join(
                [
                    'a.py:2: row("M1 | M2", sd="up", name="pair"): wrong; valid',
                    "place_rows(...): nothing",
                    "rows[3].sd: deep",
                    "",
                    "Rows:",
                    '    tap("vdd", name="top"),  # rows[0]',
                    '    row("M1 | M2", sd="up", name="pair"),  # rows[1]',
                    "    resistors('R1 R2', name='loads', tap='down'),  # rows[2]",
                    '    tap("vss", name="ground"),  # rows[3]',
                ]
            ),
        )
        self.assertEqual(
            [p.path for p in error.problems], ["rows[1]", "", "rows[3].sd"]
        )

    def test_a_frames_problems_are_within_it(self) -> None:
        pair = Transistors(("M1",), ("M2",), sd="up", name="pair", source="a.py:2")
        other = Transistors(("M3",), None, sd="up", name="other", source="a.py:9")
        problems = [Problem("rows[0]", "wrong", ""), Problem("", "all", "")]
        frames = [frame("left", other), frame("core", pair)]
        error = DeclarationError.invalid_native(
            _problems(problems, "core", 1),
            declared(frames=frames, align="top").declarations,
        )
        self.assertEqual(
            str(error),
            "\n".join(
                [
                    'a.py:2: row("M1 | M2", sd="up", name="pair"): wrong',
                    "frame('core', ...): all",
                    "",
                    "Rows of frame('core', ...):",
                    '    row("M1 | M2", sd="up", name="pair"),  # frames[1].rows[0]',
                ]
            ),
        )
        self.assertEqual(
            [p.path for p in error.problems], ["frames[1].rows[0]", "frames[1]"]
        )

    def test_declaration_errors_are_rows_errors(self) -> None:
        self.assertTrue(issubclass(DeclarationError, RowsError))
        self.assertTrue(issubclass(RowsError, ValueError))
        rows = [Taps("vss")]
        error = DeclarationError.invalid_native(
            _problems([Problem("rows[0]", "w", "v")]),
            declared(rows=rows).declarations,
        )
        copied = pickle.loads(pickle.dumps(error))
        self.assertEqual(str(copied), str(error))
        self.assertEqual(copied.problems, error.problems)
        self.assertEqual(DeclarationError("declaration").problems, ())


class RingDeclarationTest(unittest.TestCase):
    def test_a_ring_states_its_two_taps(self) -> None:
        rows = ring(
            tap("vss", name="top", contact_rows=2),
            row("MN", name="n", sd="up"),
            tap("vss", name="bottom"),
            name="guard",
        )
        self.assertEqual(len(rows), 3)
        top, middle, bottom = rows
        assert isinstance(top, Taps) and isinstance(bottom, Taps)
        self.assertEqual((top.ring, bottom.ring), ("guard", "guard"))
        self.assertEqual(top.contact_rows, 2)
        self.assertEqual(
            repr(top), 'tap("vss", name="top", contact_rows=2, ring="guard")'
        )
        self.assertNotIsInstance(middle, Taps)

    def test_a_ring_that_isnt_one_is_refused(self) -> None:
        top, bottom = tap("vss", name="top"), tap("vss", name="bottom")
        n = row("MN", name="n", sd="up")
        for rows, wrong in (
            ((top, bottom), "a ring is its top tap"),
            ((n, top, bottom), "first and last rows are its taps"),
            ((top, n, tap("vdd", name="b")), "its top tap is on vss"),
            ((top, top, bottom), "one row of transistors or more"),
            (
                (*ring(top, n, bottom, name="inner"), n, bottom),
                "another ring's already",
            ),
        ):
            with self.subTest(wrong), self.assertRaises(DeclarationError) as raised:
                ring(*rows, name="guard")
            self.assertIn(wrong, str(raised.exception))
            self.assertIn("declarations_test.py:", str(raised.exception))
        with self.assertRaises(DeclarationError) as raised:
            ring(top, n, bottom, name="a ring")
        self.assertIn("a ring's name is letters", str(raised.exception))

    def test_a_ring_around_a_ring_states_what_it_surrounds(self) -> None:
        inner = ring(
            tap("vss", name="top"),
            row("MN", name="n", sd="up"),
            tap("vss", name="bottom"),
            name="guard",
        )
        rows = ring(
            tap("vdd", name="otop"), *inner, tap("vdd", name="obot"), name="outer"
        )
        self.assertEqual(len(rows), 5)
        first, last = rows[0], rows[-1]
        assert isinstance(first, Taps) and isinstance(last, Taps)
        self.assertEqual((first.ring, first.around), ("outer", "guard"))
        self.assertEqual((last.ring, last.around), ("outer", "guard"))
        self.assertEqual(rows[1:4], inner)
        self.assertEqual(
            repr(first), 'tap("vdd", name="otop", ring="outer", around="guard")'
        )
        other = tap("vdd", name="other")
        for given, wrong in (
            ((*inner, row("MN", name="m", sd="up")), "one ring and nothing else"),
            ((tap("vss", name="a"), *inner), "one ring and nothing else"),
            (rows, "surrounds a ring already"),
        ):
            with self.subTest(wrong), self.assertRaises(DeclarationError) as raised:
                ring(other, *given, tap("vdd", name="b"), name="third")
            self.assertIn(wrong, str(raised.exception))
        with self.assertRaises(DeclarationError) as raised:
            ring(tap("vss", name="a"), *inner, tap("vss", name="b"), name="same")
        self.assertIn("its own net", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
