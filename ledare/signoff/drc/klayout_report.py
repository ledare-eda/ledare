# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rules that a KLayout DRC deck checked, read from its report: what
the sign-off checks' conformance test and the DRC check's test read of it,
in a module of its own, so that the tests, which read the reports alone,
load none of what runs the tools, nor gdstk and numpy
(decisions/verification.md, "No action's program contains a test's judging
code"). DRC's tests, by the answers program (signoff/answers_tests), and the
sign-off table read them in Rust (klayout_report.rs)."""

from __future__ import annotations

import xml.etree.ElementTree as ElementTree
from pathlib import Path


def _report_categories(
    categories: ElementTree.Element | None, path: str = ""
) -> dict[str, str]:
    """The descriptions of a KLayout report's categories, by path ("a.b")."""
    found: dict[str, str] = {}
    for category in [] if categories is None else categories.findall("category"):
        name = path + (category.findtext("name") or "")
        found[name] = " ".join((category.findtext("description") or name).split())
        found |= _report_categories(category.find("categories"), name + ".")
    return found


def read_klayout_categories(report: Path) -> list[str]:
    """Every rule that the deck of a KLayout DRC report checked, violated or
    not, by its category's name,
    sorted: KLayout makes a category for each."""
    root = ElementTree.parse(report).getroot()
    return sorted(_report_categories(root.find("categories")))
