# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intent queries select partners without choosing physical construction:
`MatchedNets`, which the inspection reads. A script's query is the
procedural layouts' host's `matched_nets`
(ledare/layout/procedural/fixtures/matched_nets*.stk.star)."""

import unittest
from copy import deepcopy

from ledare import units
from ledare.layout.errors import LayoutError
from ledare.layout.routing.assistance import MatchedNets
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import Block, Netlist, ground, inp, out


def schematic(pdk: Pdk) -> Block:
    """A symmetric pair, the gates ina and inb, the drains outa and outb,
    whose parasitics are mirrored, as ledare/tests/assisted_pair draws."""
    n = Netlist()
    device = pdk.device_class("core").nmos(w=units.um(4), l=units.um(1), fingers=2)
    n.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    n.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    n.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    return n.build(
        "assisted_pair",
        [inp("ina"), inp("inb"), out("outa"), out("outb"), ground("vss")],
    )


class AssistanceTest(unittest.TestCase):
    def test_queries_are_validated(self) -> None:
        block = schematic(pdk_testing.load("gf180mcuD"))
        for net, mate in (("ina", "inb"), ("inb", "ina")):
            query = MatchedNets(block, net)
            self.assertEqual((query.a, query.b), (net, mate))
            self.assertTrue(query.capacitance and query.resistance)
        for net in ("vss", "missing"):
            with self.assertRaisesRegex(
                LayoutError, "no distinct schematic counterpart"
            ):
                MatchedNets(block, net)
        for kind in ("symmetry", "mirror_parasitics"):
            changed = deepcopy(block)
            keep = [c for c in changed.module.netlist.intents if not c.HasField(kind)]
            del changed.module.netlist.intents[:]
            changed.module.netlist.intents.extend(keep)
            with self.assertRaises(LayoutError):
                MatchedNets(changed, "ina")
        partial = deepcopy(block)
        partial.module.netlist.intents.add().mirrored.a = "M1"
        with self.assertRaisesRegex(LayoutError, "partial mirrored-device"):
            MatchedNets(partial, "ina")
        hierarchical = deepcopy(block)
        hierarchical.module.netlist.instances.add(name="child")
        with self.assertRaisesRegex(LayoutError, "hierarchy.*child"):
            MatchedNets(hierarchical, "ina")

    def test_malformed_symmetry_is_a_layout_error(self) -> None:
        for malformed in ("self", "duplicate"):
            with self.subTest(malformed=malformed):
                block = schematic(pdk_testing.load("gf180mcuD"))
                pair = block.module.netlist.intents.add().symmetry
                pair.a = "M1"
                pair.b = "M1" if malformed == "self" else "M2"
                with self.assertRaisesRegex(
                    LayoutError, "ina: invalid schematic symmetry"
                ):
                    MatchedNets(block, "ina")

    def test_intent_scopes_and_additive_exclusions(self) -> None:
        for resistance in (False, True):
            block = schematic(pdk_testing.load("gf180mcuD"))
            scope = next(
                c.mirror_parasitics
                for c in block.module.netlist.intents
                if c.HasField("mirror_parasitics")
            )
            scope.nets.append("inb")  # Either side directly selects the pair.
            scope.capacitance = not resistance
            scope.resistance = resistance
            pair = MatchedNets(block, "ina")
            self.assertEqual(
                (pair.capacitance, pair.resistance), (not resistance, resistance)
            )
            scope.nets[:] = ["outa"]
            with self.assertRaisesRegex(LayoutError, "no parasitic symmetry intent"):
                MatchedNets(block, "ina")
        # Remove every nontrivial C comparison involving this pair. A second
        # declaration can add one back; exclusions do not subtract globally.
        scope.nets[:] = ["ina"]
        scope.capacitance, scope.resistance = True, False
        for other in ("vss", "outa", "outb"):
            scope.exclude_capacitances.add(a="ina", b=other)
        with self.assertRaisesRegex(LayoutError, "no parasitic symmetry intent"):
            MatchedNets(block, "ina")
        block.module.netlist.intents.add().mirror_parasitics.capacitance = True
        self.assertTrue(MatchedNets(block, "ina").capacitance)


if __name__ == "__main__":
    unittest.main()
