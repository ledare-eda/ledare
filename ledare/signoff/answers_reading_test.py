"""Tests of the answers' binding, `_answers_reading`, through
answers_reading.py: the crate's constants and deck names as pdk.proto
names them, the marks of `as_taken` made in the Python's order where a
division raises, every str crossing as its code points, and arguments read
as exact types before any of Python's hooks runs
(proposals/layout_in_rust.md, step 16i-7c)."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import (
    _answers_reading,
    answers_reading,
    report_pb2,
    verification_pb2,
)


class CopyTest(unittest.TestCase):
    def test_the_constants(self) -> None:
        self.assertEqual(answers_reading.DRC, "drc")
        self.assertEqual(answers_reading.COUNTED, {"u_shaped_diffusion": "U"})

    def test_a_deck_s_name_is_pdk_proto_s(self) -> None:
        """A deck's words name its kind as `DeckRules.Deck.Name` does, and
        refuse one that it doesn't name with its words."""
        answers = signoff_pb2.Signoff()
        rule = verification_pb2.DrcRule(name="M1.1", violations=1)
        for kind in pdk_pb2.DeckRules.Deck.values():
            deck = verification_pb2.DrcDeck(kind=kind, deck="d")
            self.assertEqual(
                answers_reading.drc_finding(answers, deck, rule).deck,
                f"{pdk_pb2.DeckRules.Deck.Name(kind).lower()} d",
            )
        deck = verification_pb2.DrcDeck(deck="d")
        deck.kind = 7  # ty: ignore[invalid-assignment]
        with self.assertRaises(ValueError) as raised:
            answers_reading.drc_finding(answers, deck, rule)
        with self.assertRaises(ValueError) as named:
            pdk_pb2.DeckRules.Deck.Name(7)
        self.assertEqual(str(raised.exception), str(named.exception))


class AsTakenTest(unittest.TestCase):
    def test_a_division_by_nought_after_the_findings_before_it(self) -> None:
        """A figure of nought raises ZeroDivisionError as the Python did:
        after the findings before it were held, their limits and ratios
        kept, and its own limit set, and with none dropped."""
        report = report_pb2.SignoffReport(pdk="p")
        report.findings.add(
            hazard="h", item="a", value=2.0, limit=1.0, ratio=2.0, estimate="f"
        )
        report.findings.add(
            hazard="h", item="b", value=3.0, limit=1.0, ratio=3.0, estimate="e"
        )
        report.findings.add(hazard="h", item="c", estimate="d")
        report.estimated.add(estimate="e", held=1)
        report.estimated.add(estimate="f", held=1)
        taken = listing.Taken(
            {"d": "why"}, {"e": "own", "f": "own"}, {"e": {"": 0.0}, "f": {"": 4.0}}
        )
        with self.assertRaises(ZeroDivisionError):
            answers_reading.as_taken(report, taken)
        self.assertEqual(
            [(f.item, f.limit, f.ratio) for f in report.findings],
            [("a", 4.0, 0.5), ("b", 0.0, 3.0), ("c", 0.0, 0.0)],
        )

    def test_the_findings_kept_and_held(self) -> None:
        report = report_pb2.SignoffReport(pdk="p")
        report.findings.add(hazard="h", item="a", value=2.0, limit=1.0, estimate="e")
        report.findings.add(hazard="h", item="b", estimate="d")
        report.estimated.add(estimate="e", held=1)
        report.estimated.add(estimate="d", held=1)
        taken = listing.Taken({"d": "why"}, {"e": "own"}, {"e": {"": 4.0}})
        self.assertEqual(answers_reading.as_taken(report, taken), [])
        self.assertEqual(
            [(f.item, f.limit, f.ratio) for f in report.findings], [("a", 4.0, 0.5)]
        )


class CrossingTest(unittest.TestCase):
    def test_a_lone_surrogate_crosses(self) -> None:
        report = report_pb2.SignoffReport(pdk="p")
        known = {"h\udc80": {"i\udc80": listing.Entry("w\udc80")}}
        self.assertEqual(
            answers_reading.signoff_problems(report, known),
            [
                "known_violations lists h\udc80's i\udc80 on p, which doesn't fall short, "
                "or is nothing that the check measures: remove it"
            ],
        )


class TypesTest(unittest.TestCase):
    def test_arguments_of_other_types_are_refused(self) -> None:
        """What is listed is a dict of dicts, an entry's `at_most` a float,
        the rules checked and the hazards declined a set, a tuple or a list
        of strs; the binding reads exact types; and no hook runs."""
        called: list[str] = []

        class Listed(dict):
            def items(self):  # noqa: ANN202 - a dict's own.
                called.append("items")
                return super().items()

        report = report_pb2.SignoffReport()
        drc = verification_pb2.DrcReport()
        answers = signoff_pb2.Signoff()
        refused = [
            lambda: answers_reading.signoff_problems(report, Listed()),
            lambda: answers_reading.signoff_problems(report, {"h": Listed()}),
            lambda: answers_reading.signoff_problems(
                report, {"h": {"i": listing.Entry("w", 1)}}
            ),
            lambda: answers_reading.drc_problems(drc, answers, {}, iter(["x"])),  # ty: ignore[invalid-argument-type]
            lambda: answers_reading.drc_problems(drc, answers, {}, "M1.1"),
            lambda: answers_reading.signoff_summary(report, {}, answers, ("x", b"y")),  # ty: ignore[invalid-argument-type]
            lambda: _answers_reading.falls_short(bytearray()),
            lambda: _answers_reading.drc_finding(b"", True, b"d", b""),
            lambda: _answers_reading.signoff_problems(b"", [[b"h", []]]),
            lambda: _answers_reading.as_taken(b"", [], [], [(b"e", [(b"", 1)])]),
        ]
        for call in refused:
            with self.assertRaises(TypeError):
                call()
        self.assertEqual(called, [])


class ExactTest(unittest.TestCase):
    """A message of another type, which would cross as its bytes, is
    refused; so are a str's subclass, whose `encode` would run, and a
    `Taken` or an entry that isn't exactly one; and a refusal names the
    type without its metaclass's hooks."""

    def test_messages_of_other_types_are_refused(self) -> None:
        drc = verification_pb2.DrcReport()
        signoff = report_pb2.SignoffReport()
        answers = signoff_pb2.Signoff()
        for call in (
            lambda: answers_reading.signoff_problems(drc, {}),  # ty: ignore[invalid-argument-type]
            lambda: answers_reading.drc_problems(signoff, answers, {}),  # ty: ignore[invalid-argument-type]
            lambda: answers_reading.drc_findings(drc, drc),  # ty: ignore[invalid-argument-type]
            lambda: answers_reading.describe_finding(signoff),  # ty: ignore[invalid-argument-type]
            lambda: answers_reading.signoff_summary(signoff, {}, drc),  # ty: ignore[invalid-argument-type]
            lambda: answers_reading.drc_finding(
                answers,
                verification_pb2.DrcRule(),  # ty: ignore[invalid-argument-type]
                verification_pb2.DrcRule(),
            ),
        ):
            with self.assertRaises(TypeError):
                call()

    def test_strs_and_what_is_taken_exactly(self) -> None:
        called: list[str] = []

        class Text(str):
            def encode(self, *args, **kwargs) -> bytes:  # noqa: ANN002, ANN003
                called.append("encode")
                return b"x"

        report = report_pb2.SignoffReport()
        for known in (
            {Text("h"): {"i": listing.Entry("w")}},
            {"h": {"i": listing.Entry(Text("w"))}},
            {"h": {"i": ("w", None)}},
        ):
            with self.assertRaises(TypeError):
                answers_reading.signoff_problems(report, known)  # ty: ignore[invalid-argument-type]

        class Taken(listing.Taken):
            pass

        with self.assertRaises(TypeError):
            answers_reading.as_taken(report, Taken({}, {}, {}))
        self.assertEqual(called, [])

    def test_a_refusal_s_words_run_no_metaclass_hook(self) -> None:
        class Meta(type):
            def __getattribute__(cls, name: str) -> object:
                raise RuntimeError(f"{name} read")

        class Names(list, metaclass=Meta):
            pass

        drc = verification_pb2.DrcReport()
        with self.assertRaisesRegex(TypeError, "not Names"):
            answers_reading.drc_problems(drc, signoff_pb2.Signoff(), {}, Names())


class HooksTest(unittest.TestCase):
    """What !1352's review found: a refusal that runs a hook, of a
    metaclass's `__eq__` or `__getattribute__`, or of a type's name that is
    a str's subclass; and the binding's bytes and order."""

    def test_no_hook_runs_in_a_refusal(self) -> None:
        class Meta(type):
            def __eq__(cls, other: object) -> bool:
                raise RuntimeError("__eq__ ran")

            def __getattribute__(cls, name: str) -> object:
                if name in ("__eq__", "__ne__", "__name__"):
                    raise RuntimeError(f"{name} read")
                return super().__getattribute__(name)

            __hash__ = type.__hash__

        class Rules(list, metaclass=Meta):
            pass

        class Name(str):
            def __format__(self, spec: str) -> str:
                raise RuntimeError("__format__ ran")

        class Pin:
            pass

        Pin.__name__ = Name("Pin")
        drc = verification_pb2.DrcReport()
        answers = signoff_pb2.Signoff()
        report = report_pb2.SignoffReport()
        for call in (
            lambda: answers_reading.drc_problems(drc, answers, {}, Rules()),
            lambda: answers_reading.signoff_problems(
                report,
                {"h": {"i": listing.Entry("w", Pin())}},  # ty: ignore[invalid-argument-type]
            ),
            lambda: answers_reading.signoff_problems(report, {"h": Pin()}),  # ty: ignore[invalid-argument-type]
            lambda: listing.a_float(Rules(), "a figure"),
        ):
            with self.assertRaises(TypeError):
                call()

    def test_the_binding_s_bytes_and_order(self) -> None:
        """A unit's bytes that no str encodes are trimmed as no spaces, and
        refused as no str's, not a panic; a deck's name of a lone surrogate
        keeps its code points; and every argument's type is read before a
        message is decoded."""
        found = report_pb2.SignoffReport().estimated.add(estimate="e", held=1)
        with self.assertRaises(UnicodeDecodeError):
            _answers_reading.estimated(
                found.SerializeToString(),
                [],
                [(b"e", b"own")],
                [(b"e", [(b"", 1.5)])],
                b"\xff",
            )
        rule = verification_pb2.DrcRule(name="M1.1", violations=1).SerializeToString()
        catalogue = signoff_pb2.Signoff().SerializeToString()
        found, refused = _answers_reading.drc_finding(
            catalogue, 2, b"\xed\xa0\x80", rule
        )
        assert found is not None
        self.assertEqual((found[2], refused), ("klayout_drc \ud800", None))
        with self.assertRaises(TypeError):
            _answers_reading.drc_findings(b"\xff\xff", "a catalogue")
        with self.assertRaises(TypeError):
            _answers_reading.signoff_summary(b"\xff\xff", [], b"", "x")


if __name__ == "__main__":
    unittest.main()
