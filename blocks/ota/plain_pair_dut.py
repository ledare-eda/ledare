# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The low-offset OTA as a plain pair, for the gradient test's spec check of
it (ota_gradient_test.py): the block under test that
`//ledare/spec/dut:block_under_test` writes of the block, its fingers where the
low-offset cell's layout action drew them, but each of the pair's and the
load's given to the member on its side of the axis, M1 and M3 left of it, M2
and M4 right, as `M1 | M2` under `M3 | M4` would draw them. The figures under a
gradient depend only on where each member's fingers are, so the plain pair is
that cell's fingers dealt so. It takes `block_under_test`'s arguments."""

from __future__ import annotations

import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.quantity.quantity import value_in
from ledare.spec.dut import dut_pb2, program

# Each member's side of the axis: the pair's and the load's fingers left of
# it go to the first, those right of it to the second.
SIDES = {
    "M1": ("M1", "M2"),
    "M2": ("M1", "M2"),
    "M3": ("M3", "M4"),
    "M4": ("M3", "M4"),
}


def plain(found: dut_pb2.BlockUnderTest) -> dut_pb2.BlockUnderTest:
    """`found` with each finger of the pair and the load given to the member
    on its side of the axis, from the centre of the block's cell."""
    changed = dut_pb2.BlockUnderTest()
    changed.CopyFrom(found)
    dealt = 0
    for annotated in changed.dut.annotated:
        for place in annotated.places.places:
            if place.device in SIDES:
                place.device = SIDES[place.device][value_in(place.x, "m") > 0]
                dealt += 1
    if not dealt:
        raise ValueError("the block under test places no finger of M1 to M4")
    return changed


def main(argv: Sequence[str]) -> int:
    code = program.run(argv)
    if code:
        return code
    (out,) = [arg.removeprefix("--out=") for arg in argv if arg.startswith("--out=")]
    path = Path(out)
    found = dut_pb2.BlockUnderTest.FromString(path.read_bytes())
    path.write_bytes(plain(found).SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
