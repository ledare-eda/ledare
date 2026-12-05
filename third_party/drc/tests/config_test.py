# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The configured decks and switches of both PDK subpackages."""

from __future__ import annotations

import sys
import unittest

from third_party.drc.resources import load_configuration, locate

SKY130_CONFIG = sys.argv.pop(1)
GF180_CONFIG = sys.argv.pop(1)


class PdkConfigurationTest(unittest.TestCase):
    def test_sky130(self) -> None:
        config = load_configuration(locate(SKY130_CONFIG))
        self.assertEqual(config.pdk, "sky130A")
        self.assertEqual(
            [d.id for d in config.decks],
            ["klayout_drc", "own", "guidelines"],
        )
        klayout, own, guidelines = config.decks
        self.assertEqual(own.klayout_drc.package_deck, "sky130A/own.drc")
        self.assertEqual(guidelines.klayout_drc.package_deck, "sky130A/guidelines.drc")
        self.assertEqual(
            klayout.klayout_drc.deck, "sky130A/libs.tech/klayout/drc/sky130A_mr.drc"
        )
        self.assertEqual(
            [(v.name, v.value) for v in klayout.klayout_drc.variables],
            [
                ("feol", "true"),
                ("beol", "true"),
                ("offgrid", "true"),
                ("seal", "false"),
                ("thr", "1"),
            ],
        )

    def test_gf180(self) -> None:
        config = load_configuration(locate(GF180_CONFIG))
        self.assertEqual(config.pdk, "gf180mcuD")
        self.assertEqual(
            [d.id for d in config.decks], ["klayout_drc", "own", "guidelines"]
        )
        deck, own, guidelines = config.decks
        self.assertEqual(own.klayout_drc.package_deck, "gf180mcuD/own.drc")
        self.assertEqual(
            guidelines.klayout_drc.package_deck, "gf180mcuD/guidelines.drc"
        )
        self.assertEqual(
            deck.klayout_drc.deck, "gf180mcuD/libs.tech/klayout/tech/drc/gf180mcu.drc"
        )
        self.assertEqual(
            [(v.name, v.value) for v in deck.klayout_drc.variables],
            [("variant", "D"), ("decks", "all,-density")],
        )


if __name__ == "__main__":
    unittest.main()
