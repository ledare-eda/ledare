"""The circuit parity test's own pieces: how an operation's exception ends
it, how a declared intent's expansion ends, the scrambled package, and
where two answers first differ."""

from __future__ import annotations

import unittest

from google.protobuf import text_format

from ledare.circuit import circuit_pb2
from ledare.circuit.parity import parity, parity_pb2
from ledare.pdk.pdk import PdkError
from ledare.schematic.procedural import declarations_pb2

_PACKAGE = """
top: "cell"
modules { name: "child" kind: MANUFACTURABLE }
modules {
  name: "cell"
  kind: MANUFACTURABLE
  ports { name: "a" }
  ports { name: "b" }
  netlist {
    nets: "a"
    nets: "b"
    nets: "c"
    instances {
      name: "X1"
      module: "child"
      connections { port: "p" net: "a" }
      connections { port: "q" net: "b" }
    }
    devices { name: "M1" }
    devices { name: "M2" }
    intents {
      match {
        members: "M1"
        members: "M2"
        members: "M3"
        geometry: UNIT_DEVICES
        geometry: PROXIMITY
        electrical: WIRING_DROP_MATCH
      }
    }
    intents { match { members: "M1" members: "M2" } }
    intents { symmetry { a: "M1" b: "M2" } }
    intents { mirrored { a: "M3" b: "M4" } }
    intents {
      mirror_parasitics {
        capacitance: true
        nets: "a"
        nets: "b"
        exclude_capacitances { a: "a" b: "b" }
        exclude_capacitances { a: "c" b: "d" }
      }
    }
  }
}
"""

_SCRAMBLED = """
top: "cell"
modules {
  name: "cell"
  kind: MANUFACTURABLE
  ports { name: "a" }
  ports { name: "b" }
  netlist {
    nets: "c"
    nets: "b"
    nets: "a"
    instances {
      name: "X1"
      module: "child"
      connections { port: "q" net: "b" }
      connections { port: "p" net: "a" }
    }
    devices { name: "M2" }
    devices { name: "M1" }
    intents {
      mirror_parasitics {
        capacitance: true
        nets: "b"
        nets: "a"
        exclude_capacitances { a: "d" b: "c" }
        exclude_capacitances { a: "b" b: "a" }
      }
    }
    intents { mirrored { a: "M4" b: "M3" } }
    intents { symmetry { a: "M2" b: "M1" } }
    intents { match { members: "M2" members: "M1" } }
    intents {
      match {
        members: "M3"
        members: "M2"
        members: "M1"
        electrical: WIRING_DROP_MATCH
      }
    }
    intents {
      match { members: "M3" members: "M2" members: "M1" geometry: PROXIMITY }
    }
    intents {
      match { members: "M3" members: "M2" members: "M1" geometry: UNIT_DEVICES }
    }
  }
}
modules { name: "child" kind: MANUFACTURABLE }
"""


def _package(text: str) -> circuit_pb2.Package:
    return text_format.Parse(text, circuit_pb2.Package())


class EndedTest(unittest.TestCase):
    def test_each_class_of_error_has_its_ending(self) -> None:
        def raising(error: Exception) -> parity._Ended[int]:
            def call() -> int:
                raise error

            return parity._ended("operation", call)

        self.assertEqual(parity._ended("operation", lambda: 3).value, 3)
        pdk = raising(PdkError("too small"))
        self.assertEqual(
            (pdk.ending, pdk.error), (parity_pb2.ERROR, "PdkError: too small")
        )
        self.assertEqual(raising(KeyError("d")).ending, parity_pb2.MISSING)
        self.assertEqual(raising(ValueError("no kind")).ending, parity_pb2.UNSUPPORTED)
        with self.assertRaisesRegex(
            parity._Raised, "operation raised ZeroDivisionError: by 0"
        ):
            raising(ZeroDivisionError("by 0"))


def _expanded(text: str) -> parity_pb2.Expanded:
    return parity._expanded(
        "operation", text_format.Parse(text, declarations_pb2.DeclaredIntent())
    )


class ExpandedTest(unittest.TestCase):
    def test_an_intent_is_expanded_with_its_source(self) -> None:
        preset = _expanded('minimal_match { members: "M1" members: "M2" }')
        self.assertEqual(preset.ending, parity_pb2.VALUE)
        self.assertEqual(
            [sourced.source for sourced in preset.intents], ["minimal_match"] * 5
        )
        group = _expanded('group { kind: "common_centroid" members: "M1" }')
        (sourced,) = group.intents
        self.assertEqual(sourced.source, "CommonCentroid")
        self.assertEqual(
            circuit_pb2.Intent.FromString(sourced.intent),
            circuit_pb2.Intent(
                match=circuit_pb2.MatchGroup(
                    members=["M1"], geometry=[circuit_pb2.MatchGroup.COMMON_CENTROID]
                )
            ),
        )

    def test_the_scripts_error_is_an_error_and_the_callers_unsupported(self) -> None:
        for text in (
            'minimal_match { without: "common_centroid" }',
            'precise_match { electrical { names: "same_well" } }',
            'group { kind: "CommonCentroid" }',
            "dummy_switch { numerator: -1 denominator: 2 }",
            # Python's protobuf refuses a term past 64 bits.
            "dummy_switch { numerator: -9223372036854775808 denominator: -1 }",
        ):
            with self.subTest(text):
                self.assertEqual(_expanded(text).ending, parity_pb2.ERROR)
        # A ratio over 0, a ZeroDivisionError, and an intent of no word, a
        # ValueError of the finish's.
        for text in ("dummy_switch { numerator: 1 }", ""):
            with self.subTest(text):
                self.assertEqual(_expanded(text).ending, parity_pb2.UNSUPPORTED)


class ScrambledTest(unittest.TestCase):
    def test_the_orders_that_the_canonical_form_discards_are_reversed(self) -> None:
        self.assertEqual(parity.scrambled(_package(_PACKAGE)), _package(_SCRAMBLED))

    def test_the_package_is_left_as_it_is(self) -> None:
        package = _package(_PACKAGE)
        parity.scrambled(package)
        self.assertEqual(package, _package(_PACKAGE))


class DifferencesTest(unittest.TestCase):
    def test_the_same_answers_have_none(self) -> None:
        answers = parity_pb2.Answers(encoded=b"\x12\x01x")
        self.assertEqual(parity.differences(answers, answers), [])

    def test_an_encoding_differs_at_the_path_of_its_field(self) -> None:
        package = _package(_PACKAGE)
        python = package.SerializeToString(deterministic=True)
        package.modules[1].netlist.devices[1].name = "M3"
        rust = package.SerializeToString(deterministic=True)
        (found,) = parity.differences(
            parity_pb2.Answers(encoded=python), parity_pb2.Answers(encoded=rust)
        )
        self.assertIn(
            "Package.modules (field 1, at index 1 on the wire)"
            ".netlist (field 4, at index 4 on the wire)"
            ".devices (field 3, at index 5 on the wire)"
            ".name (field 1, at index 0 on the wire): python 0a024d32 rust 0a024d33",
            found,
        )

    def test_an_answer_differs_with_both_sides(self) -> None:
        python = parity_pb2.Answers(
            made=[parity_pb2.Made(name="M1", ending=parity_pb2.VALUE)]
        )
        rust = parity_pb2.Answers()
        (found,) = parity.differences(python, rust)
        self.assertEqual(
            found,
            'made[0]:\n  python: name: "M1" ending: VALUE\n  rust:   (none)',
        )

    def test_an_expanded_intent_differs_decoded_with_its_bytes(self) -> None:
        intent = circuit_pb2.Intent(sensitive=circuit_pb2.Sensitive(net="a"))
        python = parity_pb2.Answers(
            expanded=[
                parity_pb2.Expanded(
                    ending=parity_pb2.VALUE,
                    intents=[
                        parity_pb2.Sourced(
                            source="Sensitive", intent=intent.SerializeToString()
                        )
                    ],
                )
            ]
        )
        rust = parity_pb2.Answers(
            expanded=[parity_pb2.Expanded(ending=parity_pb2.ERROR)]
        )
        (found,) = parity.differences(python, rust)
        self.assertEqual(
            found,
            "expanded[0]:\n"
            "  python: ending: VALUE intents { source: 'Sensitive' intent: "
            '{ sensitive { net: "a" } } (2a030a0161) }\n'
            "  rust:   ending: ERROR",
        )


if __name__ == "__main__":
    unittest.main()
