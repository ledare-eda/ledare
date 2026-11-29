# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Build test for a spec view whose spec declares no measurement types."""

from __future__ import annotations

import json
import os
import re
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import Runfiles


def _rlocation(env_var: str) -> Path:
    rf = Runfiles.Create()
    assert rf is not None
    loc = rf.Rlocation(os.environ[env_var])
    assert loc is not None, f"missing runfile for {env_var}"
    return Path(loc)


def _page_data(html: str) -> dict[str, Any]:
    found = re.findall(r'<script type="application/json">(.*?)</script>', html, re.S)
    assert found, "no embedded JSON in spec view"
    return json.loads(found[-1])


class SpecViewNoTypesTest(unittest.TestCase):
    def test_default_fragment_and_saved_curves_build_without_types(self) -> None:
        page = _rlocation("SPEC_VIEW_HTML").read_text(encoding="utf-8")
        fragment = _rlocation("SPEC_VIEW_FRAGMENT").read_text(encoding="utf-8")
        saved_curves = _rlocation("SPEC_VIEW_SAVED_CURVES").read_text(encoding="utf-8")

        self.assertTrue(page.lstrip().startswith("<!DOCTYPE html>"))
        self.assertFalse(fragment.lstrip().startswith("<!DOCTYPE"))
        self.assertIn('class="ledare-view bench-view"', fragment)
        self.assertTrue(saved_curves.lstrip().startswith("<!DOCTYPE html>"))

        for label, html in (
            ("default", page),
            ("fragment", fragment),
            ("saved_curves", saved_curves),
        ):
            data = _page_data(html)
            self.assertEqual(data["block"], "aliased_leaf", label)
            self.assertIn("s", data["results"], label)
            stage = data["results"]["s"]
            lines = [(line["t"], line["l"]) for line in stage["lines"]]
            self.assertEqual(lines, [("transistor", "multiplier")], label)
            self.assertNotIn("fg", stage, label)


if __name__ == "__main__":
    unittest.main()
