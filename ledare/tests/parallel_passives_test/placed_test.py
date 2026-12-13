# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That `parallel_caps`'s post-layout block under test gives each card of its
capacitors in parallel the device whose top plate holds it on each PDK
(`Pool.placed`; ledare/spec/dut/places/places.rs's `place_cards`;
proposals/done/names_and_terminals.md, step 6): X1/C0 and X2/C0 share a key, as
do X1/C1 and X2/C1, and their places give each device one card of its key, its
own plate's."""

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.spec.dut import dut_pb2

_ARGS: argparse.Namespace


def _block() -> dut_pb2.BlockUnderTest:
    """`parallel_caps`'s post-layout block under test on the test's PDK."""
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(
        "_main/ledare/tests/parallel_passives_test/"
        f"parallel_caps_{_ARGS.pdk}_postlayout_simulations/block_under_test.binpb"
    )
    assert path is not None
    return dut_pb2.BlockUnderTest.FromString(Path(path).read_bytes())


class PlacedTest(unittest.TestCase):
    def test_each_device_of_a_shared_key_has_its_card_by_its_place(self) -> None:
        (annotated,) = _block().dut.annotated
        pools = {tuple(pool.devices): pool for pool in annotated.pools}
        self.assertEqual(
            sorted(pools),
            [("X1/C0", "X2/C0"), ("X1/C1", "X2/C1")],
        )
        for devices, pool in pools.items():
            with self.subTest(devices=devices):
                self.assertEqual(len(pool.cards), 2)
                self.assertEqual(len(pool.placed), 2)
                self.assertEqual(sorted(pool.placed), sorted(devices))


def main() -> None:
    global _ARGS
    parser = argparse.ArgumentParser()
    parser.add_argument("--pdk", required=True)
    _ARGS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
