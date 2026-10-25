"""Tests that the OTA's parameters set its matched groups' levels."""

from __future__ import annotations

import unittest

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare import built
from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.pdk import pdk as pdk_lib

# The OTA's parameters on gf180mcuD, which BUILD passes.
_PARAMETER_FILES = built.parameter_files()

_Level = circuit_pb2.MatchGroup.Level


def _params() -> OtaParameters:
    return _PARAMETER_FILES.read("gf180mcuD", OtaParameters)


def _levels(p: OtaParameters) -> dict[tuple[str, ...], _Level]:
    """The levels of the OTA's matched groups, by their members."""
    block = ota(p, pdk_lib.load("gf180mcuD"))
    [module] = [m for m in block.package.modules if m.name == block.name]
    return {
        tuple(sorted(c.match.members)): circuit_pb2.MatchGroup.Level.Value(
            circuit_intents.geometric_grade(c.match.geometry).upper()
        )
        for c in module.netlist.intents
        if c.HasField("match")
    }


class LevelsTest(unittest.TestCase):
    def test_each_field_sets_its_own_group(self) -> None:
        """`input_matching` sets the pair's level and `load_matching` the
        load's, and the tail mirror is minimal whatever they are: every
        variant's parameter files set the two alike, so only levels that
        differ tell them apart."""
        p = _params()
        p.input_matching = circuit_pb2.MatchGroup.PRECISE
        p.load_matching = circuit_pb2.MatchGroup.MINIMAL
        self.assertEqual(
            _levels(p),
            {
                ("M1", "M2"): circuit_pb2.MatchGroup.PRECISE,
                ("M3", "M4"): circuit_pb2.MatchGroup.MINIMAL,
                ("M5", "M6"): circuit_pb2.MatchGroup.MINIMAL,
            },
        )
        p.input_matching = circuit_pb2.MatchGroup.MINIMAL
        p.load_matching = circuit_pb2.MatchGroup.PRECISE
        self.assertEqual(
            _levels(p),
            {
                ("M1", "M2"): circuit_pb2.MatchGroup.MINIMAL,
                ("M3", "M4"): circuit_pb2.MatchGroup.PRECISE,
                ("M5", "M6"): circuit_pb2.MatchGroup.MINIMAL,
            },
        )


if __name__ == "__main__":
    unittest.main()
