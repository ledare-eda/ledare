# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The identities of the blocks' generators, as their rules wrote them
(`generator_identity_action` in ledare/schematic/procedural/script.bzl):
stage.schi's, one set of bytes for :stage, for :second_stage, a block of its
own that shares the file, and for the variant :stage_long; and :chain's, its
own record and its child's, the stage's, by its index, which the pool's
readings compare by their bytes."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.block_pb2 import GeneratorIdentity, SchematicGenerator

# Each `<block>=<its identity's path in the runfiles>`.
_IDENTITIES: list[str] = []

_PACKAGE = "//ledare/tests/schi_block_test"

_STAGE = GeneratorIdentity.Generator(
    package=_PACKAGE,
    script="ledare/tests/schi_block_test/stage.schi",
    parameters_message="ledare.tests.schi_block_test.StageParameters",
)


def _identities() -> dict[str, bytes]:
    """Each identity file's bytes by its block."""
    files = runfiles.Create()
    found = {}
    for given in _IDENTITIES:
        block, path = given.split("=", 1)
        located = files.Rlocation(path) if files is not None else None
        assert located is not None, path
        found[block] = Path(located).read_bytes()
    return found


def _bytes(*generators: GeneratorIdentity.Generator) -> bytes:
    return GeneratorIdentity(generators=generators).SerializeToString(
        deterministic=True
    )


class GeneratorIdentitiesTest(unittest.TestCase):
    def test_blocks_and_a_variant_of_one_file_have_one_identity(self) -> None:
        found = _identities()
        for block in ("stage", "second_stage", "stage_long"):
            with self.subTest(block=block):
                self.assertEqual(_bytes(_STAGE), found[block])

    def test_a_parents_identity_holds_its_childs_by_index(self) -> None:
        chain = GeneratorIdentity.Generator(
            package=_PACKAGE,
            script="ledare/tests/schi_block_test/chain.schi",
            parameters_message="ledare.tests.schi_block_test.ChainParameters",
            children=[SchematicGenerator.Child(field="stage", generator=1)],
        )
        self.assertEqual(_bytes(chain, _STAGE), _identities()["chain"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--identity", action="append", default=[])
    known, rest = parser.parse_known_args()
    _IDENTITIES.extend(known.identity)
    unittest.main(argv=[sys.argv[0], *rest])
