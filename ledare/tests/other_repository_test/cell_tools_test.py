# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the block macros give the tools of a block of another module's
repository, `@ledare_other_repository_fixture//cell:cell`, as a query
writes its targets (`:cell_tools`): its import guard forbids its diagram by
its label, whose file's short path is its repository's, and its stick edit
is given its repository, which the edit refuses (ledare/layout/stick/
edit.py)."""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The fixture's repository's canonical name, as the module's
# `use_repo_rule` names it.
_REPOSITORY = "+other_repository_fixture+ledare_other_repository_fixture"

_QUERY: str = ""


def _attribute(rule: str, name: str) -> list[str]:
    """The strings of the list `name` of `rule` in the query's output."""
    found = re.search(
        r'^\s+name = "%s",\n(.*?)^\)' % re.escape(rule), _QUERY, re.M | re.S
    )
    if found is None:
        raise AssertionError(f"no rule {rule} in the query's output")
    value = re.search(r"^\s+%s = \[(.*?)\],$" % re.escape(name), found.group(1), re.M)
    if value is None:
        raise AssertionError(f"{rule} has no {name}")
    return re.findall(r'"([^"]*)"', value.group(1))


class CellToolsTest(unittest.TestCase):
    def test_the_import_guard_forbids_the_diagram_by_its_label(self) -> None:
        forbidden = _attribute("cell_check_imports_test", "forbidden_targets")
        self.assertIn(f"@@{_REPOSITORY}//cell:cell.stk", forbidden)

    def test_the_stick_edit_is_given_the_repository(self) -> None:
        args = _attribute("cell_stick_edit", "args")
        self.assertEqual(
            args[:2], ["--source=cell/cell.stk", f"--repository={_REPOSITORY}"]
        )


if __name__ == "__main__":
    files = runfiles.Create()
    located = files.Rlocation(sys.argv[1]) if files is not None else None
    if located is None:
        raise SystemExit(f"{sys.argv[1]} is not in the runfiles")
    _QUERY = Path(located).read_text()
    unittest.main(argv=sys.argv[:1])
