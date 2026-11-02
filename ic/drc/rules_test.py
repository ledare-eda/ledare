"""Validate readings against configured decks, not a user's completeness.

Checking every ID against the manuals comes later: those manuals need
pinned Bazel repositories outside this package. The explicit unread list
currently covers 272 SKY130 table records; other sources are not inventoried.
Runtime categories prove name resolution, not geometric rule coverage.
"""

from __future__ import annotations

import datetime
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from google.protobuf import text_format

from ic.drc import coverage, ledger, runner, upstream_bugs_pb2
from ic.drc import rules_pb2 as pb
from ic.drc.resources import Resources, configuration, locate

PDK = sys.argv.pop(1)


class RulesTest(unittest.TestCase):
    @unittest.skipUnless(PDK == "gf180mcuD", "GF geometry helper input purposes")
    def test_grid_and_angle_checks_skip_dummy_and_slot_purposes(self) -> None:
        config, resources = configuration(PDK), Resources.for_pdk(PDK)
        pairs = ((34, 4), (36, 4), (42, 3), (46, 3), (81, 3))
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for purpose in ("drawn", "omitted"):
                library = gdstk.Library(precision=1e-9)
                cell = library.new_cell("purposes")
                for index, (layer, datatype) in enumerate(pairs):
                    # The same off-grid, non-45-degree edges on each purpose.
                    polygon = gdstk.Polygon(
                        [(0.001, 0), (4.001, 0), (5.001, 2), (1.001, 2)],
                        layer=layer,
                        datatype=0 if purpose == "drawn" else datatype,
                    )
                    cell.add(polygon.translate(0, 10 * index))
                gds = directory / f"{purpose}.gds"
                library.write_gds(str(gds), timestamp=datetime.datetime(2000, 1, 1))
                report = runner.check(
                    config, gds, "purposes", directory / purpose, resources
                )
                fired = {
                    rule.name
                    for deck in report.decks
                    for rule in deck.rules
                    if rule.violations and rule.name.endswith(("_OFFGRID", "_ACUTE"))
                }
                with self.subTest(purpose=purpose):
                    self.assertEqual(
                        fired,
                        {
                            f"metal{metal}_{check}"
                            for metal in range(1, 6)
                            for check in ("OFFGRID", "ACUTE")
                        }
                        if purpose == "drawn"
                        else set(),
                    )

    @unittest.skipUnless(PDK == "sky130A", "SKY grid purpose omissions")
    def test_grid_check_misses_capm_purpose(self) -> None:
        config, resources = configuration(PDK), Resources.for_pdk(PDK)
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for name, layer, datatype in (("met1", 68, 20), ("capm", 89, 44)):
                library = gdstk.Library(precision=1e-9)
                cell = library.new_cell("grid")
                cell.add(
                    gdstk.rectangle(
                        (0.001, 0), (4.001, 4), layer=layer, datatype=datatype
                    )
                )
                gds = directory / f"{name}.gds"
                library.write_gds(str(gds), timestamp=datetime.datetime(2000, 1, 1))
                report = runner.check(config, gds, "grid", directory / name, resources)
                fired = {
                    rule.name
                    for deck in report.decks
                    for rule in deck.rules
                    if rule.violations and rule.name.endswith("_OFFGRID")
                }
                with self.subTest(purpose=name):
                    self.assertEqual(fired, {"m1_OFFGRID"} if name == "met1" else set())

    @unittest.skipUnless(PDK == "sky130A", "SKY corner angle semantics")
    def test_nwell_angle_checks_corners_not_edge_directions(self) -> None:
        config, resources = configuration(PDK), Resources.for_pdk(PDK)
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for name, points in (
                ("acute", [(0, 0), (4, 0), (0, 1)]),
                # Orthogonal edges at atan(1/2), rather than a multiple of 45.
                ("rotated", [(0, 0), (2, 1), (1, 3), (-1, 2)]),
            ):
                library = gdstk.Library(precision=1e-9)
                cell = library.new_cell("angles")
                cell.add(gdstk.Polygon(points, layer=64, datatype=20))
                gds = directory / f"{name}.gds"
                library.write_gds(str(gds), timestamp=datetime.datetime(2000, 1, 1))
                report = runner.check(
                    config, gds, "angles", directory / name, resources
                )
                violations = sum(
                    len(rule.violations)
                    for deck in report.decks
                    for rule in deck.rules
                    if rule.name == "nwell_angle"
                )
                with self.subTest(shape=name):
                    self.assertEqual(bool(violations), name == "acute")
                    if name == "rotated":
                        self.assertFalse(
                            any(
                                rule.violations and "angle" in rule.description.lower()
                                for deck in report.decks
                                if deck.configuration.id == "magic_drc"
                                for rule in deck.rules
                            )
                        )

    def test_feature_requirements(self) -> None:
        data = coverage.ledger(PDK)
        # The manual lists drawing, label, pin and mask purposes under the
        # same name. An import must not replace drawing pairs with later rows.
        expected = (
            {
                "licon.9": {"licon1": (66, 44), "poly": (66, 20), "psdm": (94, 20)},
                "m1.1": {"met1": (68, 20)},
                "via.2": {"via": (68, 44)},
                "m3.-": {"cmm3:waffle_drop": (107, 24)},
            }
            if PDK == "sky130A"
            else {
                "NW.3": {"DNWELL": (12, 0)},
                "PL.9": {"Dualgate": (55, 0)},
                "LRES.1": {"Poly2": (30, 0), "Nplus": (32, 0), "RES_MK": (110, 5)},
            }
        )
        for rule_id, layers in expected.items():
            with self.subTest(rule=rule_id):
                rule = next(rule for rule in data.rules if rule.id == rule_id)
                actual = {
                    layer.name: (layer.layer, layer.datatype)
                    for layer in rule.needs.layers
                }
                self.assertLessEqual(layers.items(), actual.items())
        resistor = next(
            rule
            for rule in data.rules
            if rule.id == ("rpm.1c" if PDK == "sky130A" else "LRES.1")
        )
        self.assertIn(
            "sky130_fd_pr__res_high_po_0p69"
            if PDK == "sky130A"
            else "gf180mcu_fd_pr__npolyf_u",
            resistor.needs.device_classes,
        )
        if PDK == "sky130A":
            self.assertEqual(
                list(resistor.needs.device_classes),
                ["sky130_fd_pr__res_high_po_0p69"],
            )
        else:
            # COMP/Nwell resistors and LRES do not require the HRES marker.
            for rule_id in ("DF.1b", "NW.1b", "LRES.1"):
                rule = next(rule for rule in data.rules if rule.id == rule_id)
                self.assertNotIn(
                    "Resistor", {layer.name for layer in rule.needs.layers}
                )
            top = next(rule for rule in data.rules if rule.id == "MT.1")
            self.assertNotIn("MetalTop", {layer.name for layer in top.needs.layers})

    def test_entries_and_unread_list(self) -> None:
        data = coverage.ledger(PDK)
        ledger.validate_entries(data, configuration(PDK), coverage.unread(PDK))
        self.assertEqual(len(data.rules), 601 if PDK == "sky130A" else 216)
        self.assertEqual(len(coverage.unread(PDK).keys), 272 if PDK == "sky130A" else 0)
        self.assertEqual(
            sum(rule.reading.followed_up for rule in data.rules),
            159 if PDK == "sky130A" else 151,
        )
        bugs = text_format.Parse(
            locate("_main/ic/drc/upstream_bugs.txtpb").read_text(),
            upstream_bugs_pb2.UpstreamBugs(),
        )
        known = {bug.id for bug in bugs.bugs if bug.pdk == PDK}
        for rule in data.rules:
            with self.subTest(entry=rule.key):
                self.assertLessEqual(set(rule.upstream_bugs), known)
                for fixture in rule.fixtures:
                    self.assertTrue(locate("_main/ic/drc/" + fixture).is_file())

    def test_deck_hashes_configuration_and_outputs(self) -> None:
        data, config = coverage.ledger(PDK), configuration(PDK)
        resources = Resources.for_pdk(PDK)
        pinned = ledger.validate_pins(data, config, resources.pdk_root)
        categories: dict[str, set[str]] = {deck.id: set() for deck in config.decks}
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            # GF emits DBU only on a wrong database unit, so run that case too.
            for index, precision in enumerate(
                (1e-9, 2e-9) if PDK == "gf180mcuD" else (1e-9,)
            ):
                library = gdstk.Library(precision=precision)
                cell = library.new_cell("inventory")
                layer, datatype = (68, 20) if PDK == "sky130A" else (34, 0)
                cell.add(
                    gdstk.rectangle((0, 0), (2, 2), layer=layer, datatype=datatype)
                )
                gds = directory / f"{index}.gds"
                library.write_gds(str(gds), timestamp=datetime.datetime(2000, 1, 1))
                report = runner.check(
                    config, gds, "inventory", directory / str(index), resources
                )
                for deck in report.decks:
                    categories[deck.configuration.id].update(
                        rule.name or rule.description for rule in deck.rules
                    )
        ledger.validate_outputs(data, config, resources.pdk_root, pinned, categories)

        changed = pb.RuleLedger()
        changed.CopyFrom(data)
        changed.decks[0].files[0].sha256 = "0" * 64
        with self.assertRaisesRegex(ValueError, "SHA-256 differs"):
            ledger.validate_pins(changed, config, resources.pdk_root)
        changed.CopyFrom(data)
        changed.decks[0].configuration.id = "renamed"
        with self.assertRaisesRegex(ValueError, "configuration differs"):
            ledger.validate_pins(changed, config, resources.pdk_root)
        for deck_id in categories:
            changed.CopyFrom(data)
            candidate = next(
                (
                    deck
                    for rule in changed.rules
                    for deck in rule.decks
                    if deck.deck == deck_id and deck.outputs
                ),
                None,
            )
            if candidate is not None:
                candidate.outputs[0].name = "nonexistent_rule_output"
                with self.assertRaisesRegex(
                    ValueError, "absent category|inactive message"
                ):
                    ledger.validate_outputs(
                        changed, config, resources.pdk_root, pinned, categories
                    )

    def test_missing_fields_and_invalid_unread_list_fail(self) -> None:
        original, config, pending = (
            coverage.ledger(PDK),
            configuration(PDK),
            coverage.unread(PDK),
        )
        for status in (pb.full, pb.partial):
            data = pb.RuleLedger()
            data.CopyFrom(original)
            rule = next(rule for rule in data.rules if rule.coverage == status)
            for deck in rule.decks:
                deck.ClearField("outputs")
            with self.assertRaisesRegex(ValueError, "missing outputs"):
                ledger.validate_entries(data, config, pending)
        for status in (pb.partial, pb.none):
            for field in ("cases", "reason", "words"):
                data = pb.RuleLedger()
                data.CopyFrom(original)
                rule = next(rule for rule in data.rules if rule.coverage == status)
                if field == "cases":
                    rule.ClearField("cases")
                else:
                    rule.cases[0].ClearField(field)
                with self.assertRaisesRegex(ValueError, "missing cases|missing reason"):
                    ledger.validate_entries(data, config, pending)
        data = pb.RuleLedger()
        data.CopyFrom(original)
        for rule in data.rules:
            rule.ClearField("needs")
        with self.assertRaisesRegex(ValueError, "needs must name features"):
            ledger.validate_entries(data, config, pending)
        data.CopyFrom(original)
        rule = next(rule for rule in data.rules if rule.coverage)
        rule.needs.Clear()
        rule.needs.scope = "Scope text alone is not a feature inventory."
        with self.assertRaisesRegex(ValueError, "needs must name features"):
            ledger.validate_entries(data, config, pending)
        rule.needs.none_required_because = (
            "This rule has no particular feature prerequisite."
        )
        ledger.validate_entries(data, config, pending)
        rule.needs.layers.add(name="test", layer=1, datatype=0)
        with self.assertRaisesRegex(ValueError, "needs must name features"):
            ledger.validate_entries(data, config, pending)
        rule.needs.ClearField("layers")
        rule.needs.none_required_because = "   "
        with self.assertRaisesRegex(ValueError, "needs must name features"):
            ledger.validate_entries(data, config, pending)
        rule.needs.Clear()
        rule.needs.areas.append(" ")
        with self.assertRaisesRegex(ValueError, "empty feature name"):
            ledger.validate_entries(data, config, pending)
        rule.needs.Clear()
        rule.needs.device_classes.append("")
        with self.assertRaisesRegex(ValueError, "empty feature name"):
            ledger.validate_entries(data, config, pending)
        missing = pb.NotYetRead(keys=[*pending.keys, "entry_that_does_not_exist"])
        with self.assertRaisesRegex(ValueError, "unread list has no entry"):
            ledger.validate_entries(original, config, missing)
        if pending.keys:
            data = pb.RuleLedger()
            data.CopyFrom(original)
            rule = next(rule for rule in data.rules if rule.key == pending.keys[0])
            rule.CopyFrom(next(rule for rule in original.rules if rule.coverage))
            rule.key = pending.keys[0]
            with self.assertRaisesRegex(
                ValueError, "unread list and unset coverage differ"
            ):
                ledger.validate_entries(data, config, pending)

    def test_coverage_document(self) -> None:
        self.assertEqual(
            coverage.render(coverage.ledger(PDK)),
            locate(f"_main/ic/drc/{PDK}/coverage.md").read_text(),
            "regenerate with bazel run //ic/drc:coverage",
        )


if __name__ == "__main__":
    unittest.main()
