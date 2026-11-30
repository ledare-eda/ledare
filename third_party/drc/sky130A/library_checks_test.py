# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The shared scan cannot allowlist the specialized primitive-rule regressions."""

from __future__ import annotations

import unittest

from third_party.drc import report_pb2
from third_party.drc.sky130A import library_checks as checks


def rules() -> list[report_pb2.Rule]:
    return [report_pb2.Rule(name=name) for name in sorted(checks.PR_OUTPUTS)]


def finding(items: list[report_pb2.Rule], name: str, marker: str) -> None:
    next(rule for rule in items if rule.name == name).violations.add().places.add(
        cell="child", value=marker
    )


class LibraryChecksTest(unittest.TestCase):
    def test_shards_cover_every_top_exactly_once(self) -> None:
        for size in (266, 442):
            tops = [f"top_{i:03}" for i in range(size)]
            shards = [checks.shard_tops(tops, 8, i) for i in range(8)]
            self.assertEqual(sorted(top for shard in shards for top in shard), tops)
            sizes = [len(shard) for shard in shards]
            self.assertTrue(all(sizes))
            self.assertLessEqual(max(sizes) - min(sizes), 1)
        for count, index in ((0, 0), (-1, 0), (8, -1), (8, 8)):
            with self.subTest(count=count, index=index), self.assertRaises(ValueError):
                checks.shard_tops(tops, count, index)

    def test_the_expected_top_and_own_deck_cannot_vanish(self) -> None:
        checks.check_primitive_inventory(["another_top", checks.PR_NPN], ["own"])
        with self.assertRaisesRegex(AssertionError, "poly guard needs"):
            checks.check_primitive_inventory(["another_top"], ["own"])
        with self.assertRaisesRegex(AssertionError, "need the own deck"):
            checks.check_primitive_inventory([checks.PR_NPN], ["guidelines"])

    def test_clean_top_and_the_exact_npns_polygon(self) -> None:
        checks.check_primitive_rules("another_top", rules())
        items = rules()
        finding(items, "poly.11", checks.PR_POLY_MARKER)
        checks.check_primitive_rules(checks.PR_NPN, items)
        with self.assertRaisesRegex(AssertionError, "findings"):
            checks.check_primitive_rules("another_top", items)

    def test_each_output_rejects_an_unexpected_finding(self) -> None:
        for name in checks.PR_OUTPUTS:
            with self.subTest(rule=name):
                items = rules()
                finding(items, name, "box: (0,0;1,1)")
                with self.assertRaisesRegex(AssertionError, "findings"):
                    checks.check_primitive_rules("another_top", items)

    def test_an_expected_marker_cannot_vanish_change_or_be_duplicated(self) -> None:
        for markers in ((), ("polygon: changed",), (checks.PR_POLY_MARKER,) * 2):
            with self.subTest(markers=markers):
                items = rules()
                for marker in markers:
                    finding(items, "poly.11", marker)
                with self.assertRaisesRegex(AssertionError, "findings"):
                    checks.check_primitive_rules(checks.PR_NPN, items)

    def test_missing_outputs_fail_even_on_a_clean_top(self) -> None:
        for name in checks.PR_OUTPUTS:
            with self.subTest(rule=name):
                with self.assertRaisesRegex(AssertionError, "missing"):
                    checks.check_primitive_rules(
                        "another_top", [item for item in rules() if item.name != name]
                    )

    def test_other_rules_remain_the_general_scans_responsibility(self) -> None:
        items = rules()
        items.append(report_pb2.Rule(name="another_rule"))
        finding(items, "another_rule", "box: (0,0;1,1)")
        checks.check_primitive_rules("another_top", items)


if __name__ == "__main__":
    unittest.main()
