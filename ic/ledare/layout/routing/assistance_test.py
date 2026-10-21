"""Intent queries select partners without choosing physical construction."""

import unittest
from copy import deepcopy
from dataclasses import replace

from ic.ledare.layout.layout import Layout, LayoutError, row, tap
from ic.ledare.layout.routing import Design, MatchedNets
from ic.ledare.layout.routing.assistance_case import build, schematic
from ic.ledare.pdk import pdk as pdks


class AssistanceTest(unittest.TestCase):
    def test_assistance_preserves_complete_geometry_and_retained_program(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            for reverse in (False, True):
                with self.subTest(pdk=name, reverse=reverse):
                    explicit = build(pdks.load(name), assisted=False, reverse=reverse)
                    assisted = build(pdks.load(name), reverse=reverse)
                    self.assertEqual(
                        explicit.cell.fingerprint(), assisted.cell.fingerprint()
                    )
                    self.assertEqual(explicit.routing.graph(), assisted.routing.graph())
                    self.assertEqual(explicit.drawn, assisted.drawn)

    def test_queries_are_validated_in_both_construction_forms(self) -> None:
        block = schematic(pdks.load("gf180mcuD"))
        for net, mate in (("ina", "inb"), ("inb", "ina")):
            for query in (
                MatchedNets(block, net),
                MatchedNets.from_schematic(block, net),
            ):
                self.assertEqual((query.a, query.b), (net, mate))
                self.assertTrue(query.capacitance and query.resistance)
        for net in ("vss", "missing"):
            with self.assertRaisesRegex(
                LayoutError, "no distinct schematic counterpart"
            ):
                MatchedNets(block, net)
        for kind in ("symmetry", "mirror_parasitics"):
            changed = deepcopy(block)
            keep = [
                c for c in changed.module.netlist.constraints if not c.HasField(kind)
            ]
            del changed.module.netlist.constraints[:]
            changed.module.netlist.constraints.extend(keep)
            with self.assertRaises(LayoutError):
                MatchedNets(changed, "ina")
        partial = deepcopy(block)
        partial.module.netlist.constraints.add().mirrored.a = "M1"
        with self.assertRaisesRegex(LayoutError, "partial mirrored-device"):
            MatchedNets(partial, "ina")
        hierarchical = deepcopy(block)
        hierarchical.module.netlist.instances.add(name="child")
        with self.assertRaisesRegex(LayoutError, "hierarchy.*child"):
            MatchedNets(hierarchical, "ina")

    def test_malformed_symmetry_is_a_layout_error(self) -> None:
        for malformed in ("self", "duplicate"):
            for constructor in (MatchedNets, MatchedNets.from_schematic):
                with self.subTest(malformed=malformed, constructor=constructor):
                    block = schematic(pdks.load("gf180mcuD"))
                    pair = block.module.netlist.constraints.add().symmetry
                    pair.a = "M1"
                    pair.b = "M1" if malformed == "self" else "M2"
                    with self.assertRaisesRegex(
                        LayoutError, "ina: invalid schematic symmetry"
                    ):
                        constructor(block, "ina")

    def test_intent_scopes_and_additive_exclusions(self) -> None:
        for resistance in (False, True):
            block = schematic(pdks.load("gf180mcuD"))
            scope = next(
                c.mirror_parasitics
                for c in block.module.netlist.constraints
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
        block.module.netlist.constraints.add().mirror_parasitics.capacitance = True
        self.assertTrue(MatchedNets(block, "ina").capacitance)

    def test_selection_is_bound_to_schematic_and_row_identity(self) -> None:
        pdk = pdks.load("gf180mcuD")
        block = schematic(pdk)
        query = MatchedNets(block, "ina")
        layout = Layout(block, pdk)
        devices = row("M1 | M2", name="devices", sd="down")
        d = Design("query")
        with self.assertRaisesRegex(LayoutError, "no native row placement"):
            query.terminals(d, "inputs", layout, row=devices, kind="gate")
        native = layout.place_rows(devices, tap("vss", name="ground"), gaps=[2000])
        self.assertIs(layout.native_rows, native)
        with self.assertRaisesRegex(LayoutError, "does not belong"):
            query.terminals(d, "inputs", layout, row=replace(devices), kind="gate")
        other = Layout(deepcopy(block), pdk)
        with self.assertRaisesRegex(LayoutError, "foreign or changed schematic"):
            query.terminals(d, "inputs", other, row=devices, kind="gate")
        block.module.netlist.constraints.add().sensitive.net = "ina"
        with self.assertRaisesRegex(LayoutError, "foreign or changed schematic"):
            query.terminals(d, "inputs", layout, row=devices, kind="gate")
        self.assertFalse(d.finish().definitions)

    def test_failed_selection_does_not_modify_builder(self) -> None:
        pdk = pdks.load("gf180mcuD")
        block = schematic(pdk, fingers=4)
        layout = Layout(block, pdk)
        devices = row("M1 | M2", name="devices", sd="down")
        native = layout.place_rows(devices, tap("vss", name="ground"), gaps=[2000])
        d = Design("query")
        for net, kind, found in (("outa", "sd", 2), ("outa", "gate", 0)):
            with self.assertRaisesRegex(
                LayoutError, f"needs one contact, found {found}"
            ):
                MatchedNets(block, net).terminals(
                    d, "outputs", layout, row=devices, kind=kind
                )
            self.assertFalse(d.finish().definitions)
        # The second source conflicts after the first source has been validated.
        source = native.row(devices).sources("inb", kind="gate")[0]
        d.junction(source, layer="m1")
        before = d.finish()
        with self.assertRaisesRegex(LayoutError, "conflicting native source"):
            MatchedNets(block, "ina").terminals(
                d, "inputs", layout, row=devices, kind="gate"
            )
        self.assertEqual(d.finish(), before)
        fresh = Design("duplicate_name")
        fresh.junction("inputs", layer="m1")
        before = fresh.finish()
        with self.assertRaisesRegex(LayoutError, "duplicate or invalid name"):
            MatchedNets(block, "ina").terminals(
                fresh, "inputs", layout, row=devices, kind="gate"
            )
        self.assertEqual(fresh.finish(), before)


if __name__ == "__main__":
    unittest.main()
