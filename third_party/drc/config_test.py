# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Validation of deck configurations and invalid configuration errors."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from third_party.drc import decks_pb2
from third_party.drc.resources import load_configuration, rule_decks, validate


def _sample_config() -> decks_pb2.Decks:
    config = decks_pb2.Decks(pdk="sample_pdk")
    klayout = config.decks.add(id="klayout_drc")
    klayout.klayout_drc.deck = "sample_pdk/libs.tech/klayout/drc/main.drc"
    klayout.klayout_drc.variables.add(name="variant", value="A")
    own = config.decks.add(id="own")
    own.klayout_drc.package_deck = "sample_pdk/own.drc"
    guidelines = config.decks.add(id="guidelines")
    guidelines.klayout_drc.package_deck = "sample_pdk/guidelines.drc"
    return config


class ValidationTest(unittest.TestCase):
    def test_valid_and_load_configuration(self) -> None:
        config = _sample_config()
        validate(config)
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "decks.binpb"
            path.write_bytes(config.SerializeToString(deterministic=True))
            loaded = load_configuration(path)
        self.assertEqual(loaded, config)
        self.assertEqual(
            [d.id for d in rule_decks(loaded).decks], ["klayout_drc", "own"]
        )

    def test_invalid_configurations(self) -> None:
        mutations = [
            lambda c: c.decks.add().CopyFrom(c.decks[0]),
            lambda c: setattr(c.decks[0], "id", "../elsewhere"),
            lambda c: c.decks[0].klayout_drc.variables.add(name="threads", value="9"),
            lambda c: c.decks[0].klayout_drc.variables.add(name="variant", value="B"),
            lambda c: setattr(c.decks[0].klayout_drc, "deck", "sample_pdk/../bad"),
            lambda c: setattr(c.decks[0].klayout_drc, "deck", "other_pdk/main.drc"),
            lambda c: c.decks[0].ClearField("klayout_drc"),
            lambda c: setattr(c, "pdk", ""),
            lambda c: setattr(c, "pdk", "../escape"),
            lambda c: setattr(c, "pdk", "a/b"),
        ]
        for mutation in mutations:
            config = _sample_config()
            mutation(config)
            with self.assertRaises(ValueError):
                validate(config)
        with self.assertRaises(ValueError):
            validate(decks_pb2.Decks(pdk="sample_pdk"))


if __name__ == "__main__":
    unittest.main()
