"""Tests of the catalogue's binding, `_catalogue`, through catalogue.py:
the crate's decks named as pdk.proto names them, a field that Python's
protobuf keeps as unknown none to the crate, a lone surrogate's rule, and
arguments read as exact types before any of Python's hooks runs
(proposals/layout_in_rust.md, step 16i-7b)."""

from __future__ import annotations

import unittest

from drc import decks_pb2
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import _catalogue, catalogue


class CopyTest(unittest.TestCase):
    def test_the_decks_are_pdk_proto_s(self) -> None:
        """Each deck's package ID by its kind, and the decks of a hazard
        alone and without named rules, as pdk.proto names the kinds."""
        deck = pdk_pb2.DeckRules
        self.assertEqual(
            catalogue.DECKS,
            {
                deck.MAGIC_DRC: "magic_drc",
                deck.KLAYOUT_DRC: "klayout_drc",
                deck.MAGIC_ANTENNA: "magic_antenna",
                deck.OWN: "own",
            },
        )
        self.assertEqual(catalogue.WHOLE, {deck.MAGIC_ANTENNA})
        self.assertEqual(catalogue.UNNAMED, {deck.MAGIC_DRC})


class CrossingTest(unittest.TestCase):
    def test_unknown_fields_are_none(self) -> None:
        """Figures that hold only a field that Python's protobuf keeps as
        unknown are empty to the crate, as `ListFields` lists none of it."""
        answers = signoff_pb2.Signoff()
        answers.tap_distance.limits.MergeFromString(b"\xf8\x3f\x01")
        answers.tap_distance.source = "the manual"
        self.assertIn(
            "tap_distance: empty figures",
            catalogue.unanswered(decks_pb2.Decks(), answers),
        )

    def test_a_rule_crosses_as_its_code_points(self) -> None:
        answer = pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["é"])
        self.assertTrue(catalogue.claims(answer, pdk_pb2.DeckRules.KLAYOUT_DRC, "é"))
        self.assertFalse(
            catalogue.claims(answer, pdk_pb2.DeckRules.KLAYOUT_DRC, "\udcc3\udca9")
        )
        self.assertFalse(
            catalogue.claims(answer, 2**40, "é")  # ty: ignore[invalid-argument-type]
        )

    def test_decked_gives_the_catalogue_s_own_messages(self) -> None:
        answers = signoff_pb2.Signoff()
        answers.antenna.deck.deck = pdk_pb2.DeckRules.MAGIC_ANTENNA
        (deck,) = catalogue.decked(answers).values()
        deck.rules.append("x")
        self.assertEqual(list(answers.antenna.deck.rules), ["x"])


class TypesTest(unittest.TestCase):
    def test_arguments_of_other_types_are_refused(self) -> None:
        """A subclass of bytes, a list of ints for bytes, and a bool or a
        float for a deck's kind are refused, and no hook runs."""

        class Text(bytes):
            def __bytes__(self) -> bytes:
                raise AssertionError("a hook ran")

        answer = pdk_pb2.DeckRules().SerializeToString()
        for call in (
            lambda: _catalogue.decked(Text(b"")),
            lambda: _catalogue.decked([0]),
            lambda: _catalogue.claims(answer, True, b"x"),
            lambda: _catalogue.claims(answer, 2.0, b"x"),
            lambda: _catalogue.claims(answer, 2, "x"),
            lambda: _catalogue.unanswered(bytearray(), b""),
        ):
            with self.assertRaises(TypeError):
                call()


class ReviewTest(unittest.TestCase):
    """What !1351's review found: an argument read before its type, the
    hazards as Python's descriptor reflects them, and base's order of
    reading."""

    def test_a_rule_that_isn_t_an_exact_str_is_refused(self) -> None:
        """A str's subclass is refused before any of its hooks runs, so that
        its `encode` can't hand over another rule; and a deck's kind that
        isn't an exact int, a bool among them, is refused too."""
        called: list[str] = []

        class Rule(str):
            def encode(self, *args, **kwargs) -> bytes:  # noqa: ANN002, ANN003
                called.append("encode")
                return b"A"

        answer = pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["A"])
        for kind, rule in ((pdk_pb2.DeckRules.KLAYOUT_DRC, Rule("B")), (True, "A")):
            with self.assertRaises(TypeError):
                catalogue.claims(answer, kind, rule)  # ty: ignore[invalid-argument-type]
        self.assertEqual(called, [])

    def test_the_hazards_are_python_s_reflection(self) -> None:
        """Every hazard of the catalogue, in its order, as Python's
        descriptor reflects them: a field whose message has an `answer`."""
        descriptor = signoff_pb2.Signoff.DESCRIPTOR
        assert descriptor is not None
        reflected = [
            field.name
            for field in descriptor.fields
            if field.message_type is not None
            and "answer" in field.message_type.oneofs_by_name
        ]
        self.assertEqual(
            catalogue.unanswered(decks_pb2.Decks(), signoff_pb2.Signoff()),
            [f"{name}: unanswered" for name in reflected],
        )

    def test_the_catalogue_is_read_first(self) -> None:
        """As the Python read the catalogue before the configuration, an
        error of both is the catalogue's."""
        with self.assertRaisesRegex(TypeError, "a catalogue .* not NoneType"):
            catalogue.unanswered(object(), None)  # ty: ignore[invalid-argument-type]

    def test_messages_of_other_types_are_refused(self) -> None:
        """A message of another type is refused before it is read, where it
        would cross as its bytes and be read as the other's: two Decks gave
        29 unanswered hazards, where base's `HasField` raised; and a
        configuration that isn't a Decks is refused even where no deck is
        looked up (the re-check of !1351)."""
        decks, answers = decks_pb2.Decks(), signoff_pb2.Signoff()
        answer = pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["A"])
        for config, catalogued in (
            (object(), decks),
            (decks, decks),
            (None, answers),
            (answers, answers),
        ):
            with self.assertRaises(TypeError):
                catalogue.unanswered(config, catalogued)  # ty: ignore[invalid-argument-type]
        with self.assertRaises(TypeError):
            catalogue.decked(decks)  # ty: ignore[invalid-argument-type]
        with self.assertRaises(TypeError):
            catalogue.claims(decks, pdk_pb2.DeckRules.KLAYOUT_DRC, "A")  # ty: ignore[invalid-argument-type]
        self.assertTrue(catalogue.claims(answer, pdk_pb2.DeckRules.KLAYOUT_DRC, "A"))

    def test_a_refusal_s_words_run_no_metaclass_hook(self) -> None:
        """A refused value's type is named without its metaclass's hooks,
        so that the refusal is the TypeError, not the hook's error."""

        class Meta(type):
            def __getattribute__(cls, name: str) -> object:
                raise RuntimeError(f"{name} read")

        class Rule(str, metaclass=Meta):
            pass

        class Kind(int, metaclass=Meta):
            pass

        answer = pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["A"])
        for kind, rule in ((pdk_pb2.DeckRules.KLAYOUT_DRC, Rule("A")), (Kind(1), "A")):
            with self.assertRaisesRegex(TypeError, "not (Rule|Kind)"):
                catalogue.claims(answer, kind, rule)  # ty: ignore[invalid-argument-type]

        class Name(str):
            def __format__(self, spec: str) -> str:
                raise RuntimeError("__format__ ran")

        class Odd:
            pass

        Odd.__name__ = Name("Odd")
        with self.assertRaisesRegex(TypeError, "not Odd"):
            catalogue.claims(answer, pdk_pb2.DeckRules.KLAYOUT_DRC, Odd())  # ty: ignore[invalid-argument-type]

    def test_every_type_before_any_decoding(self) -> None:
        """The binding refuses an argument of another type before it
        decodes one that doesn't decode."""
        with self.assertRaises(TypeError):
            _catalogue.claims(b"\xff", True, b"x")
        with self.assertRaises(TypeError):
            _catalogue.unanswered(b"\xff", "x")


if __name__ == "__main__":
    unittest.main()
