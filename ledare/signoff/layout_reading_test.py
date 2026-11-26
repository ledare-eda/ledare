"""Tests of the symmetry verdict's binding, `_layout_reading`, through
reading.py: a group's name read within Python's limit of an int's digits as
it is set, as mirror_rules.py reads it; arguments read as exact types before
any of Python's hooks runs; and the marks made on the caller's message in
the Python's order, which a why that the message refuses stops where the
Python's stopped (proposals/layout_in_rust.md, step 16i-6)."""

from __future__ import annotations

import sys
import unittest
from collections.abc import Callable

from ledare import listing
from ledare.signoff import _layout_reading, reading, verification_pb2
from ledare.signoff.symmetry import mirror_rules


def _outcome(call: Callable[[], object]) -> tuple[str, object]:
    """What `call` returns, or the words of the ValueError that it raises."""
    try:
        return ("ok", call())
    except ValueError as e:
        return ("ValueError", str(e))


def _python_group_name(name: str) -> str:
    """reading.py's `group_name` as it was in Python, by mirror_rules.py's
    order of members."""
    path, colon, members = name.rpartition(":")
    return path + colon + mirror_rules.group_name(members.split("/"))


class LimitTest(unittest.TestCase):
    def test_a_group_s_name_within_python_s_limit(self) -> None:
        """A member's number is read within the limit that Python is set to
        at the call: its least, 640, none, 0, and its default; in a name,
        in a listing and in a listed rule's group."""
        default = sys.get_int_max_str_digits()
        names = [f"X1:M{'1' * n}/M2" for n in (640, 641, 4300, 4301, 5000)]
        try:
            for limit in (640, 0, default):
                sys.set_int_max_str_digits(limit)
                for name in names:
                    self.assertEqual(
                        _outcome(lambda: reading.group_name(name)),
                        _outcome(lambda: _python_group_name(name)),
                        (limit, len(name)),
                    )
                    self.assertEqual(
                        _outcome(
                            lambda: reading.symmetry_listing_of(
                                {}, {name: listing.Entry("why")}, ""
                            )
                        )[0],
                        _outcome(lambda: _python_group_name(name))[0],
                        (limit, len(name)),
                    )
                    self.assertEqual(
                        _outcome(
                            lambda: reading.rule_problems(
                                verification_pb2.SymmetryReport(),
                                {(name, "same coupling"): "why"},
                            )
                        )[0],
                        _outcome(lambda: _python_group_name(name))[0],
                        (limit, len(name)),
                    )
        finally:
            sys.set_int_max_str_digits(default)


class TypesTest(unittest.TestCase):
    def test_arguments_are_exact_types_read_before_any_hook(self) -> None:
        """A subclass of a list, a tuple or bytes, a list of ints for bytes,
        and an int for a bool are refused with a TypeError, and none of
        their hooks runs."""
        called: list[str] = []

        class Listed(list):
            def __iter__(self):  # noqa: ANN204 - a list's own.
                called.append("__iter__")
                return super().__iter__()

            def __len__(self) -> int:
                called.append("__len__")
                return super().__len__()

        class Pair(tuple):
            def __getitem__(self, at):  # noqa: ANN001, ANN204 - a tuple's own.
                called.append("__getitem__")
                return super().__getitem__(at)

        class Text(bytes):
            def __bytes__(self) -> bytes:
                called.append("__bytes__")
                return b"x"

        report = verification_pb2.SymmetryReport().SerializeToString()
        refused: list[Callable[[], object]] = [
            lambda: _layout_reading.group_name([True]),
            lambda: _layout_reading.group_name(Text(b"M1/M2")),
            lambda: _layout_reading.group_name("M1/M2"),
            lambda: _layout_reading.listing_of(Listed([(b"a", b"b")]), []),
            lambda: _layout_reading.listing_of([Pair((b"a", b"b"))], []),
            lambda: _layout_reading.listing_of([[b"a", b"b"]], []),
            lambda: _layout_reading.listing_of([(b"a", b"b", b"c")], []),
            lambda: _layout_reading.parasitic_problems(Text(report), []),
            lambda: _layout_reading.rule_problems(report, [((b"M1/M2", b"r"), [119])]),
            lambda: _layout_reading.drops_problems(report, [], Text(b"")),
            lambda: _layout_reading.drops_opt_out_problem(report, [0]),
            lambda: _layout_reading.describe(b"", 1),
            lambda: _layout_reading.describe(b"", None),
            lambda: _layout_reading.summary(bytearray(report)),
            lambda: _layout_reading.lvs_lines(Text(b"")),
        ]
        for call in refused:
            with self.assertRaises(TypeError):
                call()
        self.assertEqual(called, [])


class PassiveTest(unittest.TestCase):
    def test_passive_by_its_truth(self) -> None:
        """`_describe` reads `passive` by its truth, as the Python did: 1 as
        True, 0 as False."""
        comparison = verification_pb2.MemberComparison(
            net="x", member="R1", other="R2", unit="\u03a9"
        )
        self.assertEqual(
            reading._describe(comparison, 1),  # ty: ignore[invalid-argument-type]
            reading._describe(comparison, True),
        )
        self.assertEqual(
            reading._describe(comparison, 0),  # ty: ignore[invalid-argument-type]
            reading._describe(comparison, False),
        )
        self.assertNotEqual(
            reading._describe(comparison, True), reading._describe(comparison, False)
        )


class ReplayTest(unittest.TestCase):
    def test_the_marks_are_made_in_order(self) -> None:
        """The marks are made on the caller's message in the Python's order:
        where a why is one that the message refuses, a lone surrogate, the
        marks before it are made and those after it aren't, as the Python
        left them."""
        report = verification_pb2.SymmetryReport(pdk="sky130A")
        for name in ("a", "b", "c"):
            report.mismatches.add(quantity=name, mirror=f"{name}'", unit="ohm")
        listed = {"a": "first", "b": "\ud800", "c": "last"}
        with self.assertRaises(UnicodeEncodeError):
            reading.parasitic_problems(report, listed)
        self.assertEqual([m.known for m in report.mismatches], ["first", "", ""])


if __name__ == "__main__":
    unittest.main()
