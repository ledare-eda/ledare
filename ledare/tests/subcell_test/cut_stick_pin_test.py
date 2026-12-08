# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The main of the subcells' fixture's `cut_stick_pin` (ledare/layout/
stick/pin/pin.py), with the arguments that `ledare_block` gives it, on a
copy of its diagram where a workspace would hold it: a diagram with a note,
subcells and a child, whose drawings' places are of derived sources. It
pins the gap that the subcell `ringed`'s own lowering chose in `ringed`,
leaves the one that its `least_gap` states, pins the gap between the
block's two rows of cells in its own layout, draws the same cell, and a
run again writes the same text; and its child's drawing holds to the run's
deadline."""

from __future__ import annotations

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare.layout.stick.pin import pin
from ledare.layout.stick.pin.timing_out import timing_out

_SOURCE = "ledare/tests/subcell_test/cut.stk"

ARGUMENTS: list[str] = []
DIAGRAM = ""


def _diagram() -> str:
    files = runfiles.Create()
    located = files.Rlocation(DIAGRAM) if files is not None else None
    assert located is not None
    return Path(located).read_text()


def _pinned(text: str, *words: str) -> tuple[int, str, str]:
    """The exit status, the run's output, and the diagram's copy's text
    after a run on `text` with the user's `words`."""
    with tempfile.TemporaryDirectory() as workspace:
        copy = Path(workspace, _SOURCE)
        copy.parent.mkdir(parents=True)
        copy.write_text(text)
        said = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}),
            contextlib.redirect_stdout(said),
            contextlib.redirect_stderr(said),
        ):
            code = pin.main([*ARGUMENTS, "--pdk=gf180mcuD", *words])
        return code, said.getvalue(), copy.read_text()


class PinTest(unittest.TestCase):
    def test_a_childs_drawing_past_the_deadline_is_stopped(self) -> None:
        # The block's child, drawn first at the build's limits, holds to the
        # run's deadline as the block's own drawings do: its first process,
        # Stick's front end, times out at it.
        text = _diagram()
        with timing_out(
            lambda argv: Path(argv[0]).name == "stick_declarations"
        ) as given:
            code, said, after = _pinned(text, "--deadline=900")
        self.assertEqual(given, [900.0])
        self.assertEqual(code, 1, said)
        self.assertIn("A child's drawing was stopped, so nothing is pinned", said)
        self.assertIn("was stopped at its deadline, 900 s of wall-clock time", said)
        self.assertEqual(after, text)

    def test_each_scope_is_pinned_by_its_own_lowering(self) -> None:
        code, said, pinned = _pinned(_diagram())
        self.assertEqual(code, 0, said)
        self.assertIn("The pinned diagram draws the same cell.", said)
        ringed = pinned[pinned.index("def ringed():") : pinned.index("def held():")]
        own = pinned[pinned.index("\nlayout(") :]
        self.assertRegex(ringed, r"exact_gap\(m, ring_bottom, \d+, when = pinned\)")
        self.assertNotRegex(ringed, r"exact_gap\(ring_top, m, ")
        self.assertRegex(own, r"exact_gap\(a, b, \d+, when = pinned\)")
        self.assertIn(
            "the gap between ring_top and m (in ringed): the diagram's `least_gap` "
            "of them states it",
            said,
        )
        code, said, again = _pinned(pinned)
        self.assertEqual(code, 0, said)
        self.assertEqual(again, pinned)


if __name__ == "__main__":
    DIAGRAM = sys.argv[1]
    ARGUMENTS = sys.argv[2:]
    unittest.main(argv=[sys.argv[0]])
