# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where the electromigration check takes a block's currents: what its
measuring and its test's verdict (report.py) both name, in a module of its
own, so that the test, and the other tests of a layout's checks, which
share its program (ledare/signoff/reading.py), load none of what
measures, nor numpy (decisions/verification.md, "No action's program
contains a test's judging code")."""

from __future__ import annotations

from typing import NamedTuple


class At(NamedTuple):
    """A DC state or an activity, by the name of the spec's method that
    builds it, at a condition, as `Condition.describe` says it: where the
    check takes a block's currents."""

    state: str
    condition: str

    def describe(self) -> str:
        return f"{self.state} at {self.condition}" if self.condition else self.state
