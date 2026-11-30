# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The card reader (cards.c) on every model file of the pinned PDKs, each as
a deck that includes it reads it, of its own cards (--file): every line of
each card that isn't a comment is the file's line of its number, from its
first character after blanks and tabs, case aside, up to an end-of-line
comment, so that the lines that keep_lines.patch keeps and their numbers
are the files' own; and no card holds a line of another file."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from third_party.ngspice import cards_pb2

_READER = "ngspice/cards"
# Each PDK's root marker, and its variant, whose model files are those that
# Ledare copies: its ngspice setup and its libraries' SPICE files.
_PDKS = {"sky130/PDK_ROOT": "sky130A", "gf180mcu/PDK_ROOT": "gf180mcuD"}


class PdkFilesTest(unittest.TestCase):
    def test_every_line_is_its_files(self) -> None:
        files = runfiles.Create()
        assert files is not None
        reader = files.Rlocation(_READER)
        assert reader is not None
        for marker, variant in _PDKS.items():
            located = files.Rlocation(marker)
            assert located is not None
            root = Path(located).parent / variant
            paths = sorted(
                path
                for pattern in ("libs.tech/ngspice/**/*", "libs.ref/*/spice/**/*")
                for path in root.glob(pattern)
                if path.is_file()
            )
            counts = {"files": 0, "cards": 0, "lines": 0, "continued": 0}
            for path in paths:
                with self.subTest(file=str(path.relative_to(root))):
                    cards = _read(reader, path)
                    lines = path.read_bytes().split(b"\n")
                    counts["files"] += 1
                    for card in cards:
                        if card.text.startswith(b"*"):
                            continue
                        counts["cards"] += 1
                        counts["continued"] += len(card.lines) > 1
                        for line in card.lines:
                            counts["lines"] += 1
                            self.assertEqual(line.file, str(path).encode(), card.text)
                            whole = lines[line.number - 1].lstrip(b" \t")
                            self.assertTrue(
                                whole.removeprefix(b"\xef\xbb\xbf")
                                .lower()
                                .startswith(line.text.lower()),
                                (line.number, line.text, whole),
                            )
            print(variant, counts)
            self.assertGreater(counts["continued"], 0)


def _read(reader: str, path: Path) -> list[cards_pb2.Card]:
    """The cards of `path` that hold a line of it, as a deck that includes
    it reads them."""
    with tempfile.TemporaryDirectory() as directory:
        deck = Path(directory) / "deck.spice"
        deck.write_text(f'* t\n.include "{path}"\n')
        output = Path(directory) / "cards.binpb"
        subprocess.run(
            [reader, "--ngbehavior=hsa", f"--file={path}", deck, output],
            cwd=directory,
            check=True,
            capture_output=True,
        )
        return list(cards_pb2.Cards.FromString(output.read_bytes()).cards)


if __name__ == "__main__":
    unittest.main()
