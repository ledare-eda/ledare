"""The configured decks and switches, and invalid configuration errors."""

from __future__ import annotations

import unittest

from ic.drc import decks_pb2
from ic.drc.resources import configuration, validate


class ConfigurationTest(unittest.TestCase):
    def test_sky130(self) -> None:
        config = configuration("sky130A")
        self.assertEqual(
            [d.id for d in config.decks],
            ["klayout_drc", "magic_antenna", "own", "guidelines"],
        )
        klayout, antenna, own, guidelines = config.decks
        self.assertEqual(own.klayout_drc.package_deck, "sky130A/own.drc")
        self.assertEqual(guidelines.klayout_drc.package_deck, "sky130A/guidelines.drc")
        self.assertEqual(
            antenna.magic_antenna.setup.magicrc,
            "sky130A/libs.tech/magic/sky130A.magicrc",
        )
        self.assertEqual(antenna.magic_antenna.style, "ngspice()")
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
        config = configuration("gf180mcuD")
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

    def test_invalid_configurations(self) -> None:
        mutations = [
            lambda c: c.decks.add().CopyFrom(c.decks[0]),
            lambda c: setattr(c.decks[0], "id", "../elsewhere"),
            lambda c: c.decks[0].klayout_drc.variables.add(name="threads", value="9"),
            lambda c: c.decks[0].klayout_drc.variables.add(name="variant", value="C"),
            lambda c: setattr(c.decks[0].klayout_drc, "deck", "gf180mcuD/../bad"),
            lambda c: c.decks[0].ClearField("klayout_drc"),
        ]
        for mutation in mutations:
            config = configuration("gf180mcuD")
            mutation(config)
            with self.assertRaises(ValueError):
                validate(config)
        with self.assertRaises(ValueError):
            validate(decks_pb2.Decks(pdk="sky130A"))
        with self.assertRaises(ValueError):
            configuration("unsupported")


if __name__ == "__main__":
    unittest.main()
