# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The bench view (ledare/view/spec) built for real blocks, a variant and a
bench of another kind: the one view without results, its page's data
holding every test, expectation, fixture and measurement that its summary
names, each test's facts, each expectation's limit, each measurement's
account and a view of every fixture, the schematic view's, under an id of
the page's root's; no section of the bench and spec browser that it
replaced; and the summary states the limits that the files fix.

Each argument is `<name>=<page>` or `<name>_summary=<summary>`, a runfile.
"""

import json
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import Runfiles


def _read(rlocation: str) -> str:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    resolved = runfiles.Rlocation(rlocation)
    assert resolved is not None, f"missing runfile {rlocation}"
    return Path(resolved).read_text(encoding="utf-8")


class BenchViewBlocksTest(unittest.TestCase):
    _paths: dict[str, str] = {}

    def _page(self, name: str) -> tuple[str, str]:
        return _read(self._paths[name]), _read(self._paths[name + "_summary"])

    def test_every_thing_that_the_summary_names_is_in_the_one_view(self) -> None:
        for name in ("ota", "ota_fast", "strongarm", "current_mirror"):
            page, summary = self._page(name)
            # One view: its results pane, no section, list or bar.
            self.assertIn('<div class="results"', page, name)
            self.assertNotIn("data-key=", page, name)
            self.assertNotIn('class="bar"', page, name)
            self.assertEqual(page.count("Alpine has already been initialized"), 1, name)
            root = re.search(r'<div id="([^"]+)" class="ledare-view bench-view"', page)
            assert root is not None, f"{name}: no root"
            # The page's data, its last JSON, after its fixtures' views'.
            data = json.loads(
                re.findall(
                    r'<script type="application/json">(.*?)</script>', page, re.S
                )[-1]
            )
            self.assertEqual(data["results"], {}, name)
            tests = re.findall(r"^  (\w+) at ", summary, re.MULTILINE)
            self.assertTrue(tests, f"{name}: no test in its summary")
            for test in tests:
                facts = data["tests"][test]
                self.assertTrue(facts["cs"], f"{name}: {test}'s conditions")
                for label, expectation in facts["e"].items():
                    self.assertTrue(
                        expectation["lim"] or expectation["k"] == "is_true",
                        f"{name}: {test}/{label}'s limit",
                    )
            measurements = re.findall(r"^  (\w+): \w+ on ", summary, re.MULTILINE)
            self.assertTrue(measurements, f"{name}: no measurement in its summary")
            for measurement in measurements:
                self.assertIn(measurement, data["measurements"], name)
                self.assertIn(
                    f'<div class="mcard card" data-card="{measurement}">', page, name
                )
            fixtures = re.findall(r"^  (\w+) \(ground ", summary, re.MULTILINE)
            for fixture in fixtures:
                found = data["fixtures"][fixture]
                self.assertTrue(found["el"], f"{name}: {fixture}'s elements")
                view = found.get("v")
                self.assertIsNotNone(view, f"{name}: no view of {fixture}")
                self.assertIn(
                    f'<div id="{view}" class="ledare-view schematic-view"',
                    page,
                    f"{name}: no view of {fixture}",
                )
            # The root's id, and its fixtures' views' under it.
            for found_id in re.findall(r' id="([^"]+)"', page):
                self.assertTrue(
                    found_id == root.group(1)
                    or found_id.startswith(root.group(1) + "-fixture-"),
                    f"{name}: {found_id}",
                )

    def test_the_limits_that_the_files_fix_have_their_values(self) -> None:
        _, ota = self._page("ota")
        self.assertIn(
            "dc_gain: amplitude_db(dc_gain.dc_gain) at least r().min_dc_gain = ", ota
        )
        self.assertIn("CL capacitor: value r().load = 1 pF", ota)
        self.assertIn("read by no test of this spec", ota)
        _, fast = self._page("ota_fast")
        self.assertIn("Bench view: ota_fast on sky130A", fast)
        _, strongarm = self._page("strongarm")
        self.assertIn(
            "correct_decisions: worst(cycles.cycles.decided) holds true", strongarm
        )
        self.assertIn("reads the gradients that every spec assumes", strongarm)
        _, mirror = self._page("current_mirror")
        self.assertIn("× iin 5 uA, 20 uA", mirror)

    def test_fragment_output_group_is_composable_without_alpine(self) -> None:
        fragment = _read(self._paths["ota_fragment"])
        self.assertFalse(fragment.lstrip().startswith("<!DOCTYPE"))
        self.assertNotIn("Alpine has already been initialized", fragment)
        self.assertIn('class="ledare-view bench-view"', fragment)
        self.assertIn('<div class="results"', fragment)

    def test_port_group_bindings_render_for_cdac_and_mirror_bank(self) -> None:
        cdac_page, cdac_summary = self._page("cdac")
        self.assertIn(
            '<span class="k">port group </span><code class="chip">bottom_plates</code><span class="note"> (6)</span>',
            cdac_page,
        )
        self.assertIn(
            "<li><code>b0</code> → <code>DUT.b0</code> → <code>VB0.p</code>",
            cdac_page,
        )
        self.assertIn("[port group bottom_plates (6), terminal p]", cdac_summary)
        self.assertIn("      b0 -> DUT.b0 -> VB0.p on b0\n", cdac_summary)
        self.assertIn("      bd -> DUT.bd -> VBD.p on bd\n", cdac_summary)

        mb_page, mb_summary = self._page("mirror_bank")
        self.assertIn(
            '<span class="k">port group </span><code class="chip">outputs</code><span class="note"> (4)</span>',
            mb_page,
        )
        self.assertIn(
            "<li><code>outa</code> → <code>DUT.outa</code> → <code>AA.n</code>",
            mb_page,
        )
        self.assertIn("[port group outputs (4), terminal n]", mb_summary)
        self.assertIn("      outa -> DUT.outa -> AA.n on outa\n", mb_summary)
        self.assertIn("      outd -> DUT.outd -> AD.n on outd\n", mb_summary)

        # Ungrouped block omits `.pg-bind` markup from measurement cards.
        ota_page, _ = self._page("ota")
        self.assertNotIn('<details class="pg-bind">', ota_page)


if __name__ == "__main__":
    remaining = [sys.argv[0]]
    for argument in sys.argv[1:]:
        if "=" in argument and not argument.startswith("-"):
            key, _, value = argument.partition("=")
            BenchViewBlocksTest._paths[key] = value
        else:
            remaining.append(argument)
    unittest.main(argv=remaining)
