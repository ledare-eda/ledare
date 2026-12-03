# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The figures for its transients that a variant inherits from its block
(`inherit_estimates`), where the block shares its exceptions file with
another target, each with a figure of its own by `target:` (BUILD.bazel):
the file that the variant's LedareBlockInfo names
(`figured_inherited_block_info_test`) holds its block's figure, 1.2
of the core devices' figure for 4 % of a period, and not the other
reader's, 1.1 for 5 %."""

from __future__ import annotations

import unittest
from pathlib import Path

from ledare import exceptions_pb2

_EXTRACTIONS = Path("ledare/tests/estimates_test")


def _figures(target: str) -> list[tuple[str, float, float]]:
    path = (
        _EXTRACTIONS
        / f"{target}_exceptions_extract"
        / "gf180mcuD"
        / "transient_figures.binpb"
    )
    found = exceptions_pb2.TransientFigures.FromString(path.read_bytes())
    return [(figure.device_class, figure.peak, figure.duty) for figure in found.figures]


class InheritedFiguresTest(unittest.TestCase):
    def test_the_blocks_own(self) -> None:
        self.assertEqual(_figures("figured_other"), [("core", 1.2, 0.04)])
        self.assertEqual(_figures("figured"), [("core", 1.1, 0.05)])


if __name__ == "__main__":
    unittest.main()
