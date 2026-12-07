# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds that no non-test `.bzl` file of `ledare/` outside `ledare/toolbox`
names a label of the toolbox (proposals/done/pdk_packages.md, "The dependency
test"; decisions/pdks_and_tools.md, "Ledare's non-test code names no PDK or
PDK package, ...").

The `pdk_names` aspect refuses a framework target that reaches the toolbox,
but a framework rule's private attribute is an edge of the targets that the
rule makes, which are in the blocks' packages, where the aspect exempts them:
so this test reads the rules' files themselves. It reads literals alone: a
label that a rule computes, joining strings, escapes it, as an alias does the
aspect, which sees the alias's resolved destination. A docstring, a `doc`
keyword argument and a comment may name the toolbox."""

from __future__ import annotations

import os
import unittest

from ledare.lint import pdk_names
from ledare.lint.bzl_sources import framework_bzl_files, locate

# What a label of the toolbox contains, of the main repository and of
# Ledare's as another module names it (`@ledare//ledare/toolbox/...`).
_TOOLBOX = "//ledare/toolbox"


def toolbox_labels(source: str) -> list[int]:
    """The lines of Starlark `source` with a string literal that names a
    label of the toolbox, outside docstrings and `doc` arguments."""
    return sorted(
        {
            line
            for line, _ in pdk_names.named(source, (_TOOLBOX,), allow_doc_kwargs=True)
        }
    )


class ToolboxBzlLabelsTest(unittest.TestCase):
    def test_no_framework_bzl_names_a_toolbox_label(self) -> None:
        checked: list[str] = []
        violations: list[str] = []
        for relative, path in framework_bzl_files():
            if relative.startswith("ledare/toolbox/"):
                continue
            checked.append(relative)
            for line in toolbox_labels(path.read_text(encoding="utf-8")):
                violations.append(f"{relative}:{line}: names a label of the toolbox")
        self.assertGreater(len(checked), 20, f"unexpectedly few .bzl files: {checked}")
        for required in (
            "ledare/ledare.bzl",
            "ledare/pdk.bzl",
            "ledare/pdk_checks.bzl",
            "ledare/signoff_reports.bzl",
            "ledare/spec/simulation.bzl",
        ):
            self.assertIn(required, checked)
        self.assertEqual(violations, [], "\n".join(violations))

    def test_a_private_default_of_the_toolbox_is_refused(self) -> None:
        source = locate(os.environ["TOOLBOX_LABEL_FIXTURE"]).read_text(encoding="utf-8")
        lines = source.splitlines()
        expected = [
            number
            for number, text in enumerate(lines, start=1)
            if text.startswith("load(")
            or text.strip().startswith("default = ")
            or "Label(" in text
        ]
        self.assertEqual(len(expected), 3, expected)
        self.assertEqual(toolbox_labels(source), expected)


if __name__ == "__main__":
    unittest.main()
