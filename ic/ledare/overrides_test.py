"""A variant's parameters: a base's, with the fields that a textproto
snippet sets replaced, checked against the parameters' message."""

from __future__ import annotations

import unittest

from ic.ledare import overrides, parameters, units
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.sweep.sweep_pb2 import Sweep

_BASE = parameters.parse("w { um: 2 } l { um: 0.15 } fingers: 2", MosfetSize)


class OverriddenTest(unittest.TestCase):
    def test_a_set_field_replaces_the_bases(self) -> None:
        size = parameters.overridden(_BASE, "fingers: 4")
        self.assertEqual(size.fingers, 4)
        self.assertEqual(units.length_nm(size.w), 2000)

    def test_a_message_is_merged_field_by_field(self) -> None:
        # Within l, nm replaces um, as they are a oneof.
        size = parameters.overridden(_BASE, "l { nm: 300 }")
        self.assertEqual(units.length_nm(size.l), 300)
        self.assertEqual(size.fingers, 2)

    def test_a_repeated_field_that_it_sets_replaces_the_bases(self) -> None:
        # A message with repeated fields: a sweep's variants and tests.
        base = parameters.parse(
            'variants { name: "a" } variants { name: "b" } tests: "t"', Sweep
        )
        changed = parameters.overridden(base, 'variants { name: "c" }')
        self.assertEqual([v.name for v in changed.variants], ["c"])
        # One that it doesn't set keeps the base's values.
        self.assertEqual(list(changed.tests), ["t"])
        self.assertEqual(parameters.overridden(base, "").variants, base.variants)
        # Within the snippet, values accumulate.
        both = parameters.overridden(
            base, 'variants { name: "c" } variants { name: "d" }'
        )
        self.assertEqual([v.name for v in both.variants], ["c", "d"])

    def test_a_field_set_twice_takes_the_later_value(self) -> None:
        self.assertEqual(
            parameters.overridden(_BASE, "fingers: 4 fingers: 6").fingers, 6
        )

    def test_the_base_is_left_alone(self) -> None:
        parameters.overridden(_BASE, "fingers: 4")
        self.assertEqual(_BASE.fingers, 2)

    def test_an_unknown_field_names_the_source(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "^variant: .*width"):
            parameters.overridden(_BASE, "width { um: 2 }", "variant")

    def test_a_snippet_can_set_a_required_field_the_base_lacks(self) -> None:
        # Unchecked base: the result is what is checked.
        base = MosfetSize()
        base.w.um = 1
        size = parameters.overridden(base, "l { um: 0.5 }")
        self.assertEqual(units.length_nm(size.l), 500)
        with self.assertRaisesRegex(parameters.ParameterError, "not set: l"):
            parameters.overridden(base, "fingers: 2")


class WriteTest(unittest.TestCase):
    def test_the_file_says_where_it_came_from_and_parses_back(self) -> None:
        text = overrides.write(_BASE, "fingers: 4\n", "parameters/x.textproto", "//a:b")
        self.assertTrue(
            text.startswith(
                "# proto-file: ic/ledare/parameters.proto\n"
                "# proto-message: ledare.MosfetSize\n"
            )
        )
        self.assertIn("#   fingers: 4\n", text)
        self.assertIn("parameters/x.textproto", text)
        size = parameters.parse(text, MosfetSize)
        self.assertEqual(size.fingers, 4)


if __name__ == "__main__":
    unittest.main()
