# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end Step 2 sign-off inheritance tests across judge, signoff_tree,
signoff_table, and signoff_view for redundant_cuts, well_bias, and
matched_cuts."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

_ARGS: argparse.Namespace | None = None


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _run_judge(args_rloc: str) -> tuple[int, str, str, ET.Element]:
    assert _ARGS is not None
    judge = _runfile(_ARGS.judge)
    _runfile(args_rloc)
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as workdir:
        xml_path = Path(workdir) / "result.xml"
        outputs_dir = Path(workdir) / "outputs"
        outputs_dir.mkdir()
        proc = subprocess.run(
            [str(judge), "@" + args_rloc],
            env={
                **os.environ,
                "XML_OUTPUT_FILE": str(xml_path),
                "TEST_UNDECLARED_OUTPUTS_DIR": str(outputs_dir),
                "TESTBRIDGE_TEST_ONLY": "",
            },
            capture_output=True,
            text=True,
            check=False,
        )
        root = ET.parse(xml_path).getroot()
        return proc.returncode, proc.stdout, proc.stderr, root


def _read_view_json(view_rloc: str) -> tuple[str, dict[str, Any]]:
    html = _runfile(view_rloc).read_text(encoding="utf-8")
    marker = '<script type="application/json">'
    start = html.index(marker) + len(marker)
    end = html.index("</script>", start)
    return html, json.loads(html[start:end])


def _find_row(page: dict[str, Any], check_name: str) -> dict[str, Any]:
    for part in page["parts"]:
        for row in part["rows"]:
            if row["check"] == check_name:
                return row
    raise AssertionError(f"row {check_name!r} not found in page {page['badge']}")


class InheritanceTest(unittest.TestCase):
    def test_scenario_1_two_placements_stated_unstated_and_stale(self) -> None:
        assert _ARGS is not None
        rc, out, err, _ = _run_judge(_ARGS.two_child_stated_args)
        self.assertEqual(rc, 0, f"stdout:\n{out}\nstderr:\n{err}")
        self.assertIn(
            "redundant_cuts: takes `//ledare/tests/inheritance_test:leaf_cut` (X1, X2)",
            out,
        )
        rc, out, err, _ = _run_judge(_ARGS.two_child_stated_tree_args)
        self.assertEqual(rc, 0, f"stdout:\n{out}\nstderr:\n{err}")

        # Copy restating child's d1: via1 fails as StaleListing naming leaf_cut.
        rc, out, err, _ = _run_judge(_ARGS.two_child_restates_args)
        self.assertNotEqual(rc, 0, f"expected stale failure:\n{out}")
        self.assertIn(
            "which is `//ledare/tests/inheritance_test:leaf_cut`'s, as its own sign-off finds it; remove it",
            out,
        )

        # Copy with an unstated single via3 on d2 fails listed or not.
        for label, rloc in (
            ("unlisted", _ARGS.two_child_unstated_args),
            ("listed", _ARGS.two_child_unstated_listed_args),
        ):
            rc, out, err, root = _run_judge(rloc)
            self.assertNotEqual(rc, 0, f"{label} unstated via must fail:\n{out}")
            rc_case = next(
                tc
                for tc in root.iter("testcase")
                if tc.attrib["name"] == "redundant_cuts"
            )
            self.assertIsNotNone(
                rc_case.find("failure"),
                f"{label} unstated via must fail redundant_cuts:\n{out}",
            )

    def test_scenario_2_mixed_item_and_parent_adds_second_cut(self) -> None:
        assert _ARGS is not None
        rc, out, err, _ = _run_judge(_ARGS.mixed_parent_args)
        self.assertEqual(rc, 0, f"stdout:\n{out}\nstderr:\n{err}")
        self.assertIn(
            "redundant_cuts: takes `//ledare/tests/inheritance_test:leaf_cut` (X1)",
            out,
        )
        rc, out, err, _ = _run_judge(_ARGS.mixed_parent_tree_args)
        self.assertEqual(rc, 0, f"stdout:\n{out}\nstderr:\n{err}")

        # Over-pinning mixed d: contact to 2 instead of parent's residual 1 fails.
        rc, out, err, _ = _run_judge(_ARGS.mixed_parent_overpinned_args)
        self.assertNotEqual(rc, 0, f"over-pinned mixed item must fail:\n{out}")
        self.assertIn("d: contact has 1 stated single cuts, not the 2", out)

        # Parent adding a second via2 cut to X1's d: via2 removes that single cut
        # while keeping leaf_cut's other single cuts inherited.
        rc, out, err, _ = _run_judge(_ARGS.parent_adds_second_cut_args)
        self.assertEqual(rc, 0, f"stdout:\n{out}\nstderr:\n{err}")
        self.assertIn(
            "redundant_cuts: takes `//ledare/tests/inheritance_test:leaf_cut` (X1, X2)",
            out,
        )

    def test_scenario_4_unlisted_child_passes_parent_fails_tree(self) -> None:
        assert _ARGS is not None
        rc, out, err, _ = _run_judge(_ARGS.leaf_unlisted_args)
        self.assertNotEqual(rc, 0, f"leaf_unlisted must fail:\n{out}")

        rc, out, err, _ = _run_judge(_ARGS.parent_of_unlisted_args)
        self.assertEqual(rc, 0, f"parent of unlisted child must pass:\n{out}\n{err}")

        rc, out, err, root = _run_judge(_ARGS.parent_of_unlisted_tree_args)
        self.assertNotEqual(rc, 0, f"tree with unlisted child must fail:\n{out}")
        suites = {ts.attrib["name"]: ts for ts in root.findall("testsuite")}
        self.assertIn(
            "//ledare/tests/inheritance_test:leaf_unlisted (gf180mcuD)", suites
        )
        self.assertNotEqual(
            suites["//ledare/tests/inheritance_test:leaf_unlisted (gf180mcuD)"].attrib[
                "failures"
            ],
            "0",
        )
        self.assertEqual(
            suites[
                "//ledare/tests/inheritance_test:parent_of_unlisted (gf180mcuD)"
            ].attrib["failures"],
            "0",
        )

    def test_scenario_6_well_bias_internal_vs_port_fed_and_declined_estimate(
        self,
    ) -> None:
        assert _ARGS is not None
        for name, args_rloc, tree_rloc in (
            ("gf180mcuD", _ARGS.wb_parent_gf180_args, _ARGS.wb_parent_gf180_tree_args),
            ("sky130A", _ARGS.wb_parent_sky130_args, _ARGS.wb_parent_sky130_tree_args),
        ):
            rc, out, err, _ = _run_judge(args_rloc)
            self.assertEqual(rc, 0, f"{name} stdout:\n{out}\nstderr:\n{err}")
            self.assertIn(
                "well_bias: takes `//ledare/tests/inheritance_test:wb_child` (X1)",
                out,
            )
            rc, out, err, _ = _run_judge(tree_rloc)
            self.assertEqual(rc, 0, f"{name} tree stdout:\n{out}\nstderr:\n{err}")

        # Restating wb_child's internal X1:MP_INT fails naming wb_child on both PDKs.
        for name, rloc in (
            ("gf180mcuD", _ARGS.wb_parent_restates_gf180_args),
            ("sky130A", _ARGS.wb_parent_restates_sky130_args),
        ):
            rc, out, err, _ = _run_judge(rloc)
            self.assertNotEqual(rc, 0, f"{name} restated well_bias must fail:\n{out}")
            self.assertIn(
                "which is `//ledare/tests/inheritance_test:wb_child`'s, as its own sign-off finds it; remove it",
                out,
            )

        # Port-fed X1:MP_PORT stays parent-owned and fails when unlisted.
        rc, out, err, _ = _run_judge(_ARGS.wb_parent_port_unlisted_gf180_args)
        self.assertNotEqual(rc, 0, f"unlisted port-fed well_bias must fail:\n{out}")
        self.assertIn("X1:MP_PORT", out)

        # On sky130A, child declining estimated_well_bias gives parent NO baseline.
        rc, out, err, _ = _run_judge(_ARGS.wb_parent_of_declined_sky130_args)
        self.assertNotEqual(
            rc, 0, f"sky130A declined estimate child must give no baseline:\n{out}"
        )
        self.assertIn("X1:MP_INT", out)
        self.assertNotIn("well_bias: takes `", out)

    def test_scenarios_3_and_5_matched_cuts_deck_and_three_levels(self) -> None:
        assert _ARGS is not None
        # Scenario 5a: deck and Ledare agree -> inherited cleanly, drc & matched_cuts pass.
        rc, out, err, _ = _run_judge(_ARGS.mc_middle_agree_args)
        self.assertEqual(rc, 0, f"agree stdout:\n{out}\nstderr:\n{err}")
        self.assertIn(
            "matched_cuts: takes `//ledare/tests/inheritance_test:mc_leaf` (X1)",
            out,
        )

        # Scenario 5b: deck and Ledare disagree -> drc fails even though mc_leaf's
        # matched_cuts finding is inherited.
        rc, out, err, root = _run_judge(_ARGS.mc_parent_disagree_args)
        self.assertNotEqual(rc, 0, f"disagree must fail:\n{out}")
        drc_case = next(
            tc for tc in root.iter("testcase") if tc.attrib["name"] == "drc"
        )
        failure = drc_case.find("failure")
        self.assertIsNotNone(failure, f"drc must fail on disagree:\n{out}")
        self.assertIn("disagree", out)

        # Scenario 3: 3 levels (mc_leaf -> mc_middle_unlisted -> mc_top_of_unlisted).
        rc, out, err, _ = _run_judge(_ARGS.mc_middle_unlisted_args)
        self.assertNotEqual(rc, 0, f"mc_middle_unlisted must fail:\n{out}")
        self.assertIn("X1:M1: via1", out)

        rc, out, err, _ = _run_judge(_ARGS.mc_top_of_unlisted_args)
        self.assertEqual(
            rc, 0, f"mc_top_of_unlisted own signoff must pass:\n{out}\n{err}"
        )
        self.assertIn(
            "matched_cuts: takes `//ledare/tests/inheritance_test:mc_middle_unlisted` (X2)",
            out,
        )

        rc, out, err, root = _run_judge(_ARGS.mc_top_of_unlisted_tree_args)
        self.assertNotEqual(rc, 0, f"mc_top_of_unlisted tree must fail:\n{out}")
        suites = {ts.attrib["name"]: ts for ts in root.findall("testsuite")}
        self.assertEqual(
            suites["//ledare/tests/inheritance_test:mc_leaf (gf180mcuD)"].attrib[
                "failures"
            ],
            "0",
        )
        self.assertNotEqual(
            suites[
                "//ledare/tests/inheritance_test:mc_middle_unlisted (gf180mcuD)"
            ].attrib["failures"],
            "0",
        )
        self.assertEqual(
            suites[
                "//ledare/tests/inheritance_test:mc_top_of_unlisted (gf180mcuD)"
            ].attrib["failures"],
            "0",
        )

        # With middle listing it, top and whole tree pass.
        rc, out, err, _ = _run_judge(_ARGS.mc_top_args)
        self.assertEqual(rc, 0, f"mc_top stdout:\n{out}\nstderr:\n{err}")
        rc, out, err, _ = _run_judge(_ARGS.mc_top_tree_args)
        self.assertEqual(rc, 0, f"mc_top tree stdout:\n{out}\nstderr:\n{err}")

    def test_scenario_8_view_and_table_consistency_inherited_and_mixed(self) -> None:
        assert _ARGS is not None
        # Mixed redundant_cuts line: both own accepted items and inherited items.
        html, page = _read_view_json(_ARGS.mixed_parent_view)
        self.assertIn("<dt>Inherited</dt>", html)
        rc_row = _find_row(page, "Redundant cuts")
        self.assertEqual(rc_row["rating"], "Not followed")
        labels = {it.get("accepted_label") for it in rc_row["items"]}
        self.assertIn("inherited", labels)
        self.assertTrue(len(labels) >= 2, f"expected own + inherited labels: {labels}")

        # Inherited-only redundant_cuts + own d1: via3 in two_child_stated.
        html, page = _read_view_json(_ARGS.two_child_stated_view)
        self.assertIn("<dt>Inherited</dt>", html)
        rc_row = _find_row(page, "Redundant cuts")
        self.assertEqual(rc_row["rating"], "Not followed")
        self.assertTrue(
            any(it.get("accepted_label") == "inherited" for it in rc_row["items"])
        )

        # well_bias on both gf180mcuD and sky130A (guideline -> Not followed).
        for view_rloc, expected_rating in (
            (_ARGS.wb_parent_gf180_view, "Not followed"),
            (_ARGS.wb_parent_sky130_view, "Not followed"),
        ):
            html, page = _read_view_json(view_rloc)
            self.assertIn("<dt>Inherited</dt>", html)
            wb_row = _find_row(page, "Well bias")
            self.assertEqual(wb_row["rating"], expected_rating)
            labels = {it.get("accepted_label") for it in wb_row["items"]}
            self.assertIn("inherited", labels)

        # 3-level matched_cuts inherited-only in mc_top.
        html, page = _read_view_json(_ARGS.mc_top_view)
        self.assertIn("<dt>Inherited</dt>", html)
        mc_row = _find_row(page, "Matched cuts")
        self.assertEqual(mc_row["rating"], "Not followed")
        self.assertTrue(
            all(it.get("accepted_label") == "inherited" for it in mc_row["items"])
        )


def _parse_args(argv: list[str]) -> tuple[argparse.Namespace, list[str]]:
    parser = argparse.ArgumentParser()
    for flag in (
        "--judge",
        "--two-child-stated-args",
        "--two-child-stated-tree-args",
        "--two-child-restates-args",
        "--two-child-unstated-args",
        "--two-child-unstated-listed-args",
        "--parent-adds-second-cut-args",
        "--mixed-parent-args",
        "--mixed-parent-tree-args",
        "--mixed-parent-overpinned-args",
        "--leaf-unlisted-args",
        "--parent-of-unlisted-args",
        "--parent-of-unlisted-tree-args",
        "--wb-parent-gf180-args",
        "--wb-parent-gf180-tree-args",
        "--wb-parent-sky130-args",
        "--wb-parent-sky130-tree-args",
        "--wb-parent-restates-gf180-args",
        "--wb-parent-restates-sky130-args",
        "--wb-parent-port-unlisted-gf180-args",
        "--wb-parent-of-declined-sky130-args",
        "--mc-middle-agree-args",
        "--mc-parent-disagree-args",
        "--mc-middle-unlisted-args",
        "--mc-top-of-unlisted-args",
        "--mc-top-of-unlisted-tree-args",
        "--mc-top-args",
        "--mc-top-tree-args",
        "--two-child-stated-view",
        "--mixed-parent-view",
        "--wb-parent-gf180-view",
        "--wb-parent-sky130-view",
        "--mc-top-view",
    ):
        parser.add_argument(flag, required=True)
    return parser.parse_known_args(argv)


if __name__ == "__main__":
    _ARGS, rest = _parse_args(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
