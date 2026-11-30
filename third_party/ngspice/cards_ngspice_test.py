# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Holds the card reader's cards (cards.c) to what ngspice simulates, of the
nine forms of an include in a library's section (include_forms.py): where
the reader's cards of the library hold the included file's `.option
scale=2` in the section, ngspice, loading the section, must simulate its
transistor at twice its width, and where they don't, at its width. ngspice
reads each of the nine forms as an include, so the cards of each must hold
it."""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from third_party.ngspice import cards_pb2
from third_party.ngspice.include_forms import INCLUDES, SCALED, library

_NGSPICE = "_main/third_party/ngspice/ngspice"
_READER = "ngspice/cards"


class IncludeFormsNgspiceTest(unittest.TestCase):
    def test_the_cards_hold_what_ngspice_includes(self) -> None:
        files = runfiles.Create()
        assert files is not None
        ngspice, reader = files.Rlocation(_NGSPICE), files.Rlocation(_READER)
        assert ngspice is not None and reader is not None
        for label, lines in INCLUDES.items():
            with self.subTest(form=label), tempfile.TemporaryDirectory() as name:
                directory = Path(name)
                (directory / "lib.spice").write_text(library(lines))
                (directory / "scaled.spice").write_text(SCALED)
                (directory / ".spiceinit").write_text("set ngbehavior=hsa\n")
                (directory / "read.spice").write_text(
                    f'* t\n.include "{directory / "lib.spice"}"\n'
                )
                subprocess.run(
                    [reader, "--ngbehavior=hsa", "read.spice", "cards.binpb"],
                    cwd=directory,
                    check=True,
                    capture_output=True,
                )
                cards = cards_pb2.Cards.FromString(
                    (directory / "cards.binpb").read_bytes()
                ).cards
                texts = [card.text for card in cards]
                section = texts[texts.index(b".lib sec") : texts.index(b".endl sec")]
                (directory / "deck.spice").write_text(
                    f'* includes\n.lib "{directory / "lib.spice"}" sec\n'
                    "X0 d g 0 0 nf w=1e-6 l=1e-6\nVD d 0 1\nVG g 0 1\n"
                    ".control\nset numdgt=12\nop\nprint @m.x0.m0[w]\n.endc\n.end\n"
                )
                ran = subprocess.run(
                    [ngspice, "-b", "deck.spice"],
                    cwd=directory,
                    capture_output=True,
                    text=True,
                    timeout=60,
                    env={**os.environ, **files.EnvVars()},
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                found = re.search(
                    r"^@m\.x0\.m0\[w\] = (\S+)$", ran.stdout, re.MULTILINE
                )
                assert found is not None, ran.stdout + ran.stderr
                width = float(found.group(1))
                self.assertEqual(width, 2e-6 if b".option scale=2" in section else 1e-6)
                self.assertIn(b".option scale=2", section)


if __name__ == "__main__":
    unittest.main()
