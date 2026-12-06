# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Required hazard figures reject absent, non-figure and empty answers."""

from __future__ import annotations

import unittest

from ledare.pdk import figures, pdk_pb2, signoff_pb2


class FiguresTest(unittest.TestCase):
    def test_rejects_each_nonfigure_answer_and_empty_figures(self) -> None:
        for kind, why in (
            (None, "unanswered"),
            ("deck", "answered by a deck"),
            ("unchecked", "answered as unchecked"),
            ("limits", "empty figures"),
        ):
            with self.subTest(kind=kind):
                answer = pdk_pb2.DescriptorSignoff().tap_distance
                if kind is not None:
                    getattr(answer, kind).SetInParent()
                with self.assertRaisesRegex(
                    ValueError, rf"toy.*tap distance.*signoff.tap_distance.*{why}"
                ):
                    figures.required(answer, "tap_distance", pdk="toy")

    def test_returns_the_typed_answer_without_changing_it(self) -> None:
        answer = pdk_pb2.DescriptorSignoff().tap_distance
        answer.limits.rules.add(device_class="core").steps.add(distance_nm=6000)
        before = answer.SerializeToString(deterministic=True)
        found = figures.required(answer, "tap_distance", pdk="toy")
        self.assertIs(found, answer)
        self.assertEqual(found.limits.rules[0].steps[0].distance_nm, 6000)
        self.assertEqual(answer.SerializeToString(deterministic=True), before)

    def test_also_reads_an_answer_owned_by_the_signoff_file(self) -> None:
        answer = signoff_pb2.HazardAnswers().high_voltage_wells
        answer.limits.well = "nwell"
        self.assertIs(figures.required(answer, "high_voltage_wells", pdk="toy"), answer)

    def test_uses_the_callers_error_type(self) -> None:
        class RuleError(ValueError):
            pass

        with self.assertRaises(RuleError):
            figures.required(
                pdk_pb2.DescriptorSignoff().tap_distance,
                "tap_distance",
                pdk="toy",
                error=RuleError,
            )


if __name__ == "__main__":
    unittest.main()
