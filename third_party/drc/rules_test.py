# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Validate readings against configured decks, not a user's completeness.

Checking every ID against the manuals comes later: those manuals need
pinned Bazel repositories outside this package. The explicit unread list
has no pending SKY130 periphery-table records; other sources are indexed separately.
Runtime categories prove name resolution, not geometric rule coverage.
"""

from __future__ import annotations

import ast
import datetime
import hashlib
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

import gdstk

from third_party.drc import decks_pb2, ledger, runner, upstream_bugs_pb2
from third_party.drc import rules_pb2 as pb
from third_party.drc.resources import (
    Resources,
    load_configuration,
    locate,
    locate_package,
)
from third_party.drc.tests import coverage

PDK = sys.argv.pop(1)
CONFIG = sys.argv.pop(1)
OUTPUT_KINDS = sys.argv.pop(1)
PDK_ROOT = sys.argv.pop(1)
OWN = sys.argv.pop(1)


def _configuration() -> decks_pb2.Decks:
    return load_configuration(locate(CONFIG))


def _resources() -> Resources:
    return Resources.pinned(
        locate(PDK_ROOT).parent,
        package_root=locate(OWN).parent.parent,
        output_kinds=locate(OUTPUT_KINDS),
    )


class RulesTest(unittest.TestCase):
    def test_source_rule_reasons_require_evidence(self) -> None:
        data = coverage.ledger(PDK)
        config = _configuration()
        unread = coverage.unread(PDK)
        rule = next(
            rule
            for rule in data.rules
            if rule.cases and any(deck.outputs for deck in rule.decks)
        )
        case = rule.cases[0]
        case.reason = pb.UncheckedCase.published_layout_rule
        case.words = "A rule exists elsewhere."
        with self.assertRaisesRegex(ValueError, "needs a cited output"):
            ledger.validate_entries(data, config, unread)
        case.reason = pb.UncheckedCase.explicit_exemption
        with self.assertRaisesRegex(
            ValueError, "exemption needs a cited output and scope"
        ):
            ledger.validate_entries(data, config, unread)
        case.words = "This shape is exempt in some circumstances."
        with self.assertRaisesRegex(
            ValueError, "exemption needs a cited output and scope"
        ):
            ledger.validate_entries(data, config, unread)
        output = next(output.name for deck in rule.decks for output in deck.outputs)
        case.words = f"{output} exempts some geometry."
        with self.assertRaisesRegex(
            ValueError, "exemption needs a cited output and scope"
        ):
            ledger.validate_entries(data, config, unread)
        case.words = "UHVI is exempt."
        with self.assertRaisesRegex(
            ValueError, "exemption needs a cited output and scope"
        ):
            ledger.validate_entries(data, config, unread)

    def test_case_needs_have_drawable_feature_identity(self) -> None:
        data = coverage.ledger(PDK)
        config = _configuration()
        unread = coverage.unread(PDK)
        case = next(
            case for rule in data.rules for case in rule.cases if case.HasField("needs")
        )
        case.needs.Clear()
        with self.assertRaisesRegex(ValueError, "case needs must name features"):
            ledger.validate_entries(data, config, unread)
        case.needs.layers.add(name="unmapped")
        with self.assertRaisesRegex(ValueError, "case layer needs a name and GDS pair"):
            ledger.validate_entries(data, config, unread)

        case.needs.Clear()
        case.needs.none_required_because = "No drawable feature"
        with self.assertRaisesRegex(ValueError, "case needs must name features"):
            ledger.validate_entries(data, config, unread)

        case.needs.Clear()
        case.needs.any_of.add()
        with self.assertRaisesRegex(ValueError, "empty case need"):
            ledger.validate_entries(data, config, unread)

    def test_needs_issues_clean(self) -> None:
        data = coverage.ledger(PDK)
        issues = [
            (rule.key, kind, detail)
            for rule in data.rules
            for kind, detail in ledger.needs_issues(rule)
            if not rule.needs_validation_override
            or kind
            in ("duplicate_option", "duplicate_across_groups", "singleton_option")
        ]
        self.assertFalse(
            issues,
            f"{dict(Counter(kind for _, kind, _ in issues))}\n"
            + "\n".join(f"{key}: {kind}: {detail}" for key, kind, detail in issues),
        )

    def test_needs_matches_manual_layer_alias(self) -> None:
        rule = pb.RuleEntry(words="Outside NWLL")
        rule.needs.layers.add(name="Nwell", layer=21, datatype=0)
        self.assertIn(("excluded_need", "Nwell"), ledger.needs_issues(rule))

    def test_needs_exclusion_wording(self) -> None:
        for words in (
            "exempt Nwell",
            "NOT Nwell",
            "should NOT have Nwell",
            "outside Nwell and DNWELL",
        ):
            rule = pb.RuleEntry(words=words)
            rule.needs.layers.add(name="Nwell", layer=21, datatype=0)
            self.assertIn(("excluded_need", "Nwell"), ledger.needs_issues(rule))
            if "DNWELL" in words:
                rule.needs.layers.add(name="DNWELL", layer=12, datatype=0)
                self.assertIn(("excluded_need", "DNWELL"), ledger.needs_issues(rule))
        rule = pb.RuleEntry(words="pwbmNotLOWVTID must be enclosed")
        rule.needs.areas.append("areaid.lw")
        self.assertIn(("excluded_need", "areaid.lw"), ledger.needs_issues(rule))

    def test_needs_alternative_wording(self) -> None:
        for words in (
            "Nplus/Pplus",
            "Nplus, Pplus",
            "Nplus or Pplus",
        ):
            rule = pb.RuleEntry(words=words)
            rule.needs.layers.add(name="Nplus", layer=32, datatype=0)
            rule.needs.layers.add(name="Pplus", layer=31, datatype=0)
            self.assertTrue(
                any(
                    kind == "all_of_alternative"
                    for kind, _ in ledger.needs_issues(rule)
                ),
                words,
            )
        for words, names in (
            ("Metal1–5", ("Metal1", "Metal2", "Metal3")),
            ("met1-3", ("met1", "met2", "met3")),
            ("Via1–4", ("Via1", "Via2", "Via3")),
            ("Hdiff/Htap", ("diff", "tap")),
        ):
            rule = pb.RuleEntry(words=words)
            for name in names:
                rule.needs.layers.add(name=name, layer=1, datatype=0)
            self.assertTrue(
                any(
                    kind == "all_of_alternative"
                    for kind, _ in ledger.needs_issues(rule)
                ),
                words,
            )

    def test_flattening_each_any_of_group_is_detected(self) -> None:
        data = coverage.ledger(PDK)
        caught = total = 0
        for rule in data.rules:
            for index in range(len(rule.needs.any_of)):
                total += 1
                changed = pb.RuleEntry()
                changed.CopyFrom(rule)
                changed.ClearField("needs_validation_override")
                group = changed.needs.any_of[index]
                changed.needs.layers.extend(group.layers)
                changed.needs.areas.extend(group.areas)
                changed.needs.device_classes.extend(group.device_classes)
                del changed.needs.any_of[index]
                caught += bool(ledger.needs_issues(changed))
        self.assertGreater(total, 0)
        self.assertGreaterEqual(caught / total, 0.8, f"{caught}/{total} {PDK}")

    @unittest.skipUnless(PDK == "gf180mcuD", "GF geometry helper input purposes")
    def test_grid_and_angle_checks_skip_dummy_and_slot_purposes(self) -> None:
        config, resources = _configuration(), _resources()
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
                    deck.configuration.id: {
                        rule.name
                        for rule in deck.rules
                        if rule.violations
                        and rule.name.endswith(("_OFFGRID", "_ACUTE"))
                    }
                    for deck in report.decks
                }
                with self.subTest(purpose=purpose):
                    self.assertEqual(
                        fired["klayout_drc"],
                        {
                            f"metal{metal}_{check}"
                            for metal in range(1, 6)
                            for check in ("OFFGRID", "ACUTE")
                        }
                        if purpose == "drawn"
                        else set(),
                    )
                    self.assertEqual(
                        fired["own"],
                        set()
                        if purpose == "drawn"
                        else {
                            *(
                                f"Metal{metal}_Dummy_{check}"
                                for metal in (1, 2)
                                for check in ("OFFGRID", "ACUTE")
                            ),
                            *(f"Metal{metal}_Slot_OFFGRID" for metal in (3, 4, 5)),
                        },
                    )

    @unittest.skipUnless(PDK == "sky130A", "SKY grid purpose omissions")
    def test_grid_check_misses_capm_purpose(self) -> None:
        config, resources = _configuration(), _resources()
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
        config, resources = _configuration(), _resources()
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
                "rdl.1": {"rdl": (74, 20)},
                "mf.1": {"met4.fuse": (71, 17)},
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
        ledger.validate_entries(data, _configuration(), coverage.unread(PDK))
        self.assertEqual(
            sum(
                rule.source.file.startswith("docs/rules/periphery/")
                and rule.source.file != "docs/rules/periphery/periphery.csv"
                for rule in data.rules
            )
            if PDK == "sky130A"
            else len(data.rules),
            601 if PDK == "sky130A" else 1175,
        )
        self.assertEqual(len(coverage.unread(PDK).keys), 0)
        self.assertEqual(
            sum(rule.reading.followed_up for rule in data.rules),
            len(data.rules),
        )
        bugs = upstream_bugs_pb2.UpstreamBugs.FromString(
            locate_package("upstream_bugs.binpb").read_bytes(),
        )
        known = {bug.id for bug in bugs.bugs if bug.pdk == PDK}
        fixture_tests: dict[str, set[str]] = {}
        for rule in data.rules:
            with self.subTest(entry=rule.key):
                self.assertLessEqual(set(rule.upstream_bugs), known)
                for fixture in rule.fixtures:
                    path, separator, test_name = fixture.partition("::")
                    source = locate_package(path)
                    self.assertTrue(source.is_file())
                    if separator:
                        self.assertTrue(test_name.startswith("test_"), fixture)
                        if path not in fixture_tests:
                            tree = ast.parse(source.read_text())
                            fixture_tests[path] = {
                                node.name
                                for node in ast.walk(tree)
                                if isinstance(node, ast.FunctionDef)
                            }
                        self.assertIn(test_name, fixture_tests[path], fixture)

    @unittest.skipUnless(PDK == "sky130A", "SKY named deck fixtures")
    def test_named_fixture_outputs_match_ledger(self) -> None:
        """A named fixture must assert an output claimed by its ledger row."""
        trees: dict[str, ast.Module] = {}
        for rule in coverage.ledger(PDK).rules:
            outputs = {output.name for deck in rule.decks for output in deck.outputs}
            for fixture in rule.fixtures:
                path, separator, test_name = fixture.partition("::")
                if not separator:
                    continue
                if path not in trees:
                    source = locate_package(path)
                    trees[path] = ast.parse(source.read_text())
                methods = (
                    node
                    for node in ast.walk(trees[path])
                    if isinstance(node, ast.FunctionDef) and node.name == test_name
                )
                method = next(methods)
                # Exclude the docstring: only executable test code counts.
                body = method.body[1:] if ast.get_docstring(method) else method.body
                asserted = {
                    node.value
                    for statement in body
                    for node in ast.walk(statement)
                    if isinstance(node, ast.Constant) and isinstance(node.value, str)
                }
                with self.subTest(entry=rule.key, fixture=fixture):
                    self.assertTrue(
                        outputs & asserted,
                        f"{fixture} has no asserted output in {rule.key}: {sorted(outputs)}",
                    )

    def test_guideline_kind_validation(self) -> None:
        """Both ledgers classify soft words and name guideline purposes."""
        data = coverage.ledger(PDK)
        guidelines = [rule for rule in data.rules if rule.kind == pb.guideline]
        self.assertEqual(len(guidelines), 155 if PDK == "gf180mcuD" else 41)
        self.assertTrue(
            all(
                rule.purposes and rule.purpose_words and rule.purpose_attributions
                for rule in guidelines
            )
        )
        sample = pb.RuleEntry()
        sample.CopyFrom(guidelines[0])
        sample.ClearField("purposes")
        with self.assertRaisesRegex(ValueError, "guideline needs a purpose"):
            ledger.validate_kind(sample)
        sample.CopyFrom(guidelines[0])
        sample.kind = pb.rule
        with self.assertRaisesRegex(ValueError, "rule has guideline purpose"):
            ledger.validate_kind(sample)
        sample.CopyFrom(
            next(rule for rule in guidelines if "guideline" in rule.words.lower())
        )
        sample.kind = pb.rule
        sample.ClearField("purposes")
        sample.ClearField("purpose_words")
        sample.ClearField("purpose_attributions")
        with self.assertRaisesRegex(ValueError, "guideline wording"):
            ledger.validate_kind(sample)
        flagged = pb.RuleEntry(id="G.EXAMPLE", flags=["**"])
        with self.assertRaisesRegex(ValueError, "guideline wording"):
            ledger.validate_kind(flagged)
        nc = pb.RuleEntry(id="NC.EXAMPLE", flags=["NC"])
        with self.assertRaisesRegex(ValueError, "guideline wording"):
            ledger.validate_kind(nc)
        nc.kind_override_because = (
            "A separate manual statement expressly requires this whole entry."
        )
        ledger.validate_kind(nc)
        if PDK == "sky130A":
            nc_entries = [rule for rule in data.rules if "NC" in rule.flags]
            self.assertEqual(len(nc_entries), 21)
            self.assertTrue(all(rule.kind == pb.guideline for rule in nc_entries))
            for id in ("x.7", "m1.11"):
                with self.subTest(id=id):
                    sample.CopyFrom(next(rule for rule in nc_entries if rule.id == id))
                    if id == "m1.11":
                        self.assertEqual(set(sample.flags), {"CU", "NC"})
                    sample.kind = pb.rule
                    sample.ClearField("purposes")
                    sample.ClearField("purpose_words")
                    sample.ClearField("purpose_attributions")
                    with self.assertRaisesRegex(ValueError, "guideline wording"):
                        ledger.validate_kind(sample)

    @unittest.skipUnless(PDK == "gf180mcuD", "Pinned GF manual reading")
    def test_gf_manual_table_inventory(self) -> None:
        # Inventory read from google/gf180mcu-pdk de3240d7, manual a897aa30.
        # Count published IDs separately from split/continuation source rows.
        # This guards the completed reading; fetching the manual as a pinned
        # Bazel input remains a separate task, so this is not a live CSV parser.
        expected = {
            "03_met_levels8_2.csv": (0, 1),
            "08_Topological_Truth_Table15.csv": (0, 85),
            "10_Design_Geometry_Rules27.csv": (3, 3),
            "11_DNWELL28.csv": (5, 5),
            "12_LVPWELL29_1.csv": (7, 7),
            "12_LVPWELL29_2.csv": (2, 2),
            "13_Nwell31.csv": (9, 9),
            "14_COMP33_1.csv": (25, 25),
            "14_COMP33_2.csv": (4, 4),
            "15_Dualgate40_1.csv": (4, 4),
            "15_Dualgate40_2.csv": (5, 5),
            "16_Poly2_42.csv": (15, 15),
            "17_Nplus_44.csv": (21, 25),
            "18_Pplus_48.csv": (21, 25),
            "19_SAB_52.csv": (19, 19),
            "20_ESD_Implant_54.csv": (14, 14),
            "21_Contact_56.csv": (13, 16),
            "22_Metaln_58.csv": (5, 5),
            "23_Vian_59.csv": (6, 12),
            "24_MetalTop_61.csv": (5, 5),
            "25_Thick_MetalTop_62.csv": (9, 9),
            "26_Mcell_64.csv": (4, 4),
            "27_ANTENNA1_66.csv": (15, 15),
            "28_ANTENNA2_67.csv": (1, 1),
            "28_ANTENNA3_69.csv": (0, 1),
            "29_BondPad1_70.csv": (1, 1),
            "29_BondPad2_70.csv": (20, 20),
            "30_CUP_73.csv": (11, 16),
            "31_Top_Metal_76.csv": (14, 14),
            "32_Probe_pad_79.csv": (5, 5),
            "33_ANALOG_DEVICE1_80.csv": (9, 10),
            "33_ANALOG_DEVICE2_82.csv": (9, 10),
            "33_ANALOG_DEVICE3_84.csv": (12, 13),
            "34_MIM1_86.csv": (14, 14),
            "35_MIM2_88.csv": (14, 15),
            "36_Native_Vt_NMOS_90.csv": (12, 12),
            "37_Matched_pair_layout_guidelines_97.csv": (14, 14),
            "38_DRC_BJT_103.csv": (3, 3),
            "39_Dummy_layers_104.csv": (4, 5),
            "40_LVS_BJT_105.csv": (1, 1),
            "41_OTP_MK_Mark_106.csv": (20, 20),
            "42_MCU_eFuse_110.csv": (27, 27),
            "43_LDNMOS_112_2.csv": (38, 38),
            "44_LDPMOS_117_2.csv": (40, 40),
            "45_YMTP_MK_Mark_121.csv": (11, 11),
            "46_schottky_diode_122.csv": (16, 16),
            "47_NEO_EE_MK_124.csv": (25, 25),
            "48_SRAM1_126.csv": (8, 8),
            "48_SRAM3_128.csv": (6, 6),
            "49_scribeline_guardring1_131.csv": (0, 42),
            "49_scribeline_guardring2_133.csv": (0, 47),
            "50_GUARD_RING_MK_134.csv": (11, 11),
            "51_Dummy_COMP_136.csv": (25, 25),
            "52_Dummy_Poly2_141.csv": (23, 23),
            "53_Dummy_Metal_145.csv": (12, 12),
            "54_Electro-migration1_150.csv": (0, 10),
            "54_Electro-migration2_151.csv": (0, 6),
            "55_Latch-up_152.csv": (9, 22),
            "56_IO_Latch-up1_156.csv": (3, 6),
            "56_IO_Latch-up2_158.csv": (2, 4),
            "57_LV_SAB_MOSFET_163.csv": (25, 25),
            "58_HV_SAB_MOSFET_168.csv": (24, 24),
            "59_HV2_SAB_MOSFET_170.csv": (24, 24),
            "68_ESD8_Metal_Slotting_183.csv": (9, 19),
            "70_not_coded_rules_187.csv": (54, 54),
        }
        data = coverage.ledger(PDK)
        counts = Counter(
            Path(rule.source.file).name
            for rule in data.rules
            if rule.source.file.endswith(".csv")
        )
        actual = {
            file: (
                len(
                    {
                        rule.id
                        for rule in data.rules
                        if Path(rule.source.file).name == file and rule.id
                    }
                ),
                count,
            )
            for file, count in counts.items()
        }
        self.assertEqual(actual, expected)
        prose = [rule for rule in data.rules if rule.source.file.endswith(".rst")]
        self.assertEqual(len(prose), 161)
        self.assertTrue(all(not rule.id for rule in prose))
        self.assertFalse(coverage.unread(PDK).keys)
        self.assertTrue(all(rule.reading.followed_up for rule in data.rules))
        self.assertFalse(
            any(
                case.name == "mv_scope_unconfirmed"
                for rule in data.rules
                for case in rule.cases
            )
        )
        for rule_id in ("DCF.8b", "DCF.11b"):
            rule = next(rule for rule in data.rules if rule.id == rule_id)
            self.assertEqual(rule.coverage, pb.full)
            self.assertIn("For DRC", rule.flags)
            self.assertFalse(rule.cases)
            self.assertEqual(
                {output.name for deck in rule.decks for output in deck.outputs},
                {rule_id},
            )
        self.assertIn("ESD.PL", {rule.id for rule in data.rules})
        self.assertIn("O.PL.ORT", {rule.id for rule in data.rules})
        appendix = [
            rule
            for rule in data.rules
            if rule.source.file.endswith("70_not_coded_rules_187.csv")
        ]
        self.assertEqual(len(appendix), 54)
        slot_rows = {
            int(rule.source.place.removeprefix("CSV record ")): rule
            for rule in data.rules
            if rule.source.file.endswith("68_ESD8_Metal_Slotting_183.csv")
            and rule.source.place in {f"CSV record {n}" for n in range(13, 20)}
        }
        self.assertEqual(set(slot_rows), set(range(13, 20)))
        self.assertEqual(slot_rows[13].id, "MSLOT.8")
        self.assertNotIn("gf180-slotting-keepouts", slot_rows[13].upstream_bugs)
        for record in range(14, 20):
            rule = slot_rows[record]
            self.assertEqual(
                rule.key, f"68_ESD8_Metal_Slotting_183.csv:{record}:MSLOT.9"
            )
            self.assertFalse(rule.id)
            self.assertIn("gf180-slotting-keepouts", rule.upstream_bugs)
            self.assertEqual(
                {output.name for output in rule.decks[0].outputs},
                {f"MSLOT{level}.9" for level in range(1, 6)},
            )
        by_key = {rule.key: rule for rule in data.rules}
        for key, reason in {
            "37_Matched_pair_layout_guidelines_97.csv:14:MP.12": pb.UncheckedCase.needs_annotations,
            "drm_08.rst:15:prose": pb.UncheckedCase.flagged,
            "14_COMP33_1.csv:4:DF.1b": pb.UncheckedCase.not_coded,
            "70_not_coded_rules_187.csv:4:DF.1b": pb.UncheckedCase.not_coded,
            "drm_14_3_2.rst:6:prose": pb.UncheckedCase.not_coded,
        }.items():
            self.assertEqual(by_key[key].cases[0].reason, reason)
        self.assertEqual(
            sum(
                any(
                    case.reason == pb.UncheckedCase.needs_annotations
                    for case in rule.cases
                )
                for rule in data.rules
            ),
            64,
        )

    @unittest.skipUnless(PDK == "sky130A", "SKY source inventory")
    def test_additional_source_inventory(self) -> None:
        """Check the ledger's own names; this cannot detect manual drift.

        Comparison with the pinned errors.csv and prose files comes later,
        when their sources are pinned as Bazel repositories.
        """
        data = coverage.ledger(PDK)
        splits = [
            rule for rule in data.rules if rule.source.file == "docs/rules/errors.csv"
        ]
        names = sorted(rule.id for rule in splits)
        # Snapshot of names transcribed from revision 7198cf64, before spelling
        # normalization. This test does not load that manual revision.
        self.assertEqual(len(names), 266)
        self.assertEqual(
            hashlib.sha256("\n".join(names).encode()).hexdigest(),
            "e53beae5afa0904031beac4ef2fca52c7a0b8ec88ec41ea20f154fdd9509f5df",
        )
        self.assertEqual(sum(not rule.id for rule in data.rules), 487)
        keys = {rule.key for rule in data.rules}
        for rule in splits:
            if rule.interpretation.startswith("Form of ledger entry "):
                target = rule.interpretation.removeprefix("Form of ledger entry ")
                self.assertIn(target.split(" (", 1)[0], keys)
            self.assertTrue(rule.source.place.startswith("CSV records "))
        by_id = {rule.id: rule for rule in data.rules if rule.id}
        for rule_id, output in (("nsm.1", "nsm.2"), ("nsm.2", "nsm.1")):
            self.assertEqual(
                [o.name for d in by_id[rule_id].decks for o in d.outputs], [output]
            )
        for rule_id in ("metblk.1", "metblk.7", "chipint.1", "chipint.2"):
            self.assertEqual(by_id[rule_id].coverage, pb.none)
            self.assertEqual(by_id[rule_id].cases[0].reason, pb.UncheckedCase.not_coded)
        aspect = next(rule for rule in data.rules if "MiM_AR" in rule.words)
        self.assertEqual(aspect.coverage, pb.partial)
        self.assertEqual(aspect.cases[0].reason, pb.UncheckedCase.not_coded)
        poly_spacing = next(rule for rule in data.rules if "POLYRSPC" in rule.words)
        self.assertEqual(poly_spacing.coverage, pb.full)
        self.assertNotIn("magic_retired", {case.name for case in poly_spacing.cases})
        for rule in data.rules:
            if rule.source.file.startswith("docs/rules/antenna/table-"):
                if any(
                    f"/table-I{name}-" in rule.source.file
                    for name in ("a", "b", "c", "e")
                ):
                    self.assertEqual(rule.coverage, pb.not_applicable)
                    self.assertFalse(rule.cases)
                    continue
                # Magic's different heights and Via1 parameters are not
                # additional antenna rules; Table Ig has full coverage.
                self.assertEqual(rule.coverage, pb.full)
                self.assertFalse(rule.cases)

    def test_deck_hashes_configuration_and_outputs(self) -> None:
        data, config = coverage.ledger(PDK), _configuration()
        resources = _resources()
        assert resources.pdk_root is not None
        pinned = ledger.validate_pins(
            data, config, resources.pdk_root, resources.package_root
        )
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
        ledger.validate_outputs(
            data, config, resources.pdk_root, pinned, categories, resources.package_root
        )

        changed = pb.RuleLedger()
        changed.CopyFrom(data)
        changed.decks[0].files[0].sha256 = "0" * 64
        with self.assertRaisesRegex(ValueError, "SHA-256 differs"):
            ledger.validate_pins(
                changed, config, resources.pdk_root, resources.package_root
            )
        if PDK == "sky130A":
            changed.CopyFrom(data)
            own = next(d for d in changed.decks if d.configuration.id == "own")
            own.files[-1].sha256 = "0" * 64
            with self.assertRaisesRegex(ValueError, "SHA-256 differs"):
                ledger.validate_pins(
                    changed, config, resources.pdk_root, resources.package_root
                )
            changed.CopyFrom(data)
            own = next(d for d in changed.decks if d.configuration.id == "own")
            del own.files[-1]
            with self.assertRaisesRegex(ValueError, "unpinned deck dependency"):
                ledger.validate_pins(
                    changed, config, resources.pdk_root, resources.package_root
                )
        changed.CopyFrom(data)
        changed.decks[0].configuration.id = "renamed"
        with self.assertRaisesRegex(ValueError, "configuration differs"):
            ledger.validate_pins(
                changed, config, resources.pdk_root, resources.package_root
            )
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
                    ValueError, "absent category|inactive message|absent output"
                ):
                    ledger.validate_outputs(
                        changed,
                        config,
                        resources.pdk_root,
                        pinned,
                        categories,
                        resources.package_root,
                    )

    def test_missing_fields_and_invalid_unread_list_fail(self) -> None:
        original, config, pending = (
            coverage.ledger(PDK),
            _configuration(),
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
        with self.assertRaisesRegex(ValueError, "leading or trailing whitespace"):
            ledger.validate_entries(data, config, pending)
        rule.needs.Clear()
        rule.needs.areas.append(" ")
        with self.assertRaisesRegex(ValueError, "leading or trailing whitespace"):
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

    def test_needs_reject_exemption_and_empty_choice(self) -> None:
        original, config, pending = (
            coverage.ledger(PDK),
            _configuration(),
            coverage.unread(PDK),
        )
        data = pb.RuleLedger()
        data.CopyFrom(original)
        rule = next(rule for rule in data.rules if rule.needs.any_of)
        rule.needs.any_of.add()
        with self.assertRaisesRegex(ValueError, "empty any-of group"):
            ledger.validate_entries(data, config, pending)
        data.CopyFrom(original)
        rule = next(rule for rule in data.rules if rule.needs.layers)
        rule.words += f" The following are exempt: {rule.needs.layers[0].name}"
        with self.assertRaisesRegex(ValueError, "exemption layer"):
            ledger.validate_entries(data, config, pending)

    def test_needs_reject_contradictory_mutations(self) -> None:
        original, config, pending = (
            coverage.ledger(PDK),
            _configuration(),
            coverage.unread(PDK),
        )
        data = pb.RuleLedger()
        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if rule.needs.layers and not rule.needs_validation_override
        )
        rule.exemptions.append(rule.needs.layers[0].name)
        with self.assertRaisesRegex(ValueError, "need_is_exemption"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if rule.id == ("dnwell.3" if PDK == "sky130A" else "DF.4c")
        )
        rule.ClearField("exemptions")
        if PDK == "sky130A":
            rule.needs.layers.add(name="uhvi", layer=74, datatype=22)
        else:
            rule.needs.layers.add(name="DNWELL", layer=12, datatype=0)
        with self.assertRaisesRegex(ValueError, "excluded_need"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if rule.id == ("x.22" if PDK == "sky130A" else "SB.15a")
        )
        for layer in rule.needs.any_of[0].layers:
            rule.needs.layers.add().CopyFrom(layer)
        rule.needs.ClearField("any_of")
        with self.assertRaisesRegex(ValueError, "all_of_alternative"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if rule.needs.any_of and rule.needs.any_of[0].layers
        )
        group = rule.needs.any_of[0]
        group.layers.add().CopyFrom(group.layers[0])
        with self.assertRaisesRegex(ValueError, "duplicate_option"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if rule.needs.any_of and rule.needs.any_of[0].layers
        )
        rule.needs.layers.add().CopyFrom(rule.needs.any_of[0].layers[0])
        with self.assertRaisesRegex(ValueError, "duplicate_across_groups"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if len(rule.needs.any_of) > 1 and rule.needs.any_of[0].layers
        )
        rule.needs.any_of[1].layers.add().CopyFrom(rule.needs.any_of[0].layers[0])
        with self.assertRaisesRegex(ValueError, "duplicate_across_groups"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            if rule.needs.any_of and len(rule.needs.any_of[0].layers) > 1
        )
        del rule.needs.any_of[0].layers[1:]
        rule.needs.any_of[0].ClearField("areas")
        rule.needs.any_of[0].ClearField("device_classes")
        with self.assertRaisesRegex(ValueError, "singleton_option"):
            ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        rule = next(rule for rule in data.rules if not rule.needs_validation_override)
        rule.needs_validation_override = (
            "This override has a reason but no current contradiction."
        )
        with self.assertRaisesRegex(ValueError, "unneeded needs validation override"):
            ledger.validate_entries(data, config, pending)

    def test_padded_strings_fail(self) -> None:
        original, config, pending = (
            coverage.ledger(PDK),
            _configuration(),
            coverage.unread(PDK),
        )
        for whitespace in (" ", "\t", "\n", "\u00a0"):
            for trailing in (False, True):
                padded = "value" + whitespace if trailing else whitespace + "value"
                for location in (
                    "manual",
                    "rules[0].interpretation",
                    "rules[0].source.place",
                    "rules[0].needs.areas[0]",
                    "decks[0].files[0].path",
                ):
                    with self.subTest(
                        whitespace=repr(whitespace), trailing=trailing, field=location
                    ):
                        data = pb.RuleLedger()
                        data.CopyFrom(original)
                        if location == "manual":
                            data.manual = padded
                        elif location.endswith("interpretation"):
                            data.rules[0].interpretation = padded
                        elif location.endswith("source.place"):
                            data.rules[0].source.place = padded
                        elif location.endswith("areas[0]"):
                            data.rules[0].needs.ClearField("areas")
                            data.rules[0].needs.areas.append(padded)
                        else:
                            data.decks[0].files[0].path = padded
                        with self.assertRaisesRegex(
                            ValueError, "leading or trailing whitespace"
                        ) as raised:
                            ledger.validate_entries(data, config, pending)
                        self.assertIn(location, str(raised.exception))

    def test_coverage_renders_case_needs(self) -> None:
        data = coverage.ledger(PDK)
        rule = next(
            rule
            for rule in data.rules
            if any(case.HasField("needs") for case in rule.cases)
        )
        small = pb.RuleLedger()
        small.CopyFrom(data)
        del small.rules[:]
        small.rules.add().CopyFrom(rule)
        case = next(case for case in small.rules[0].cases if case.HasField("needs"))

        def rendered() -> str:
            return " ".join(coverage.render(small).split())

        self.assertIn(f"Case {case.name} needs, beyond the entry's needs", rendered())
        case.ClearField("needs")
        case.needs.device_classes.append("case_class")
        case.needs.any_of.add().layers.add(name="case_layer", layer=1, datatype=2)
        case.needs.scope = "The case's scope."
        self.assertIn(
            "- All required device classes: case_class. "
            "- At least one of: case_layer (1/2). - Scope: The case's scope.",
            rendered(),
        )
        case.ClearField("needs")
        self.assertNotIn("case_class", rendered())
        self.assertNotIn(f"Case {case.name} needs", rendered())

    def test_guideline_outputs_have_one_title_and_id(self) -> None:
        """The guideline deck's readings title their outputs, and each output
        names its published guideline ID; no other deck's has either."""
        original, config, pending = (
            coverage.ledger(PDK),
            _configuration(),
            coverage.unread(PDK),
        )
        data = pb.RuleLedger()

        def readings() -> list[pb.DeckCoverage]:
            return [
                deck
                for rule in data.rules
                for deck in rule.decks
                if deck.deck == "guidelines" and deck.outputs
            ]

        def fails(why: str) -> None:
            with self.assertRaisesRegex(ValueError, why):
                ledger.validate_entries(data, config, pending)

        data.CopyFrom(original)
        self.assertTrue(readings())
        self.assertTrue(all(deck.title for deck in readings()))
        self.assertTrue(
            all(output.guideline for deck in readings() for output in deck.outputs)
        )
        readings()[0].ClearField("title")
        fails("outputs need a title")
        data.CopyFrom(original)
        readings()[0].outputs[0].ClearField("guideline")
        fails("needs its guideline ID")
        data.CopyFrom(original)
        readings()[0].outputs[0].guideline = "elsewhere"
        fails("doesn't start with its guideline ID elsewhere")
        data.CopyFrom(original)
        other = next(
            deck
            for rule in data.rules
            for deck in rule.decks
            if deck.outputs and deck.deck != "guidelines"
        )
        other.title = "A rule deck's title"
        fails("only the guideline deck titles")
        other.ClearField("title")
        other.outputs[0].guideline = other.outputs[0].name
        fails("only the guideline deck's outputs have an ID")
        data.CopyFrom(original)
        first = readings()[0]
        second = next(deck for deck in readings() if deck.title != first.title)
        second.outputs.add().CopyFrom(first.outputs[0])
        fails("has another title in another entry")
        # An entry that cites a layer's output as its own guideline.
        data.CopyFrom(original)
        rule = next(
            rule
            for rule in data.rules
            for deck in rule.decks
            if deck.deck == "guidelines"
            and any(output.name != output.guideline for output in deck.outputs)
        )
        copy = data.rules.add()
        copy.CopyFrom(rule)
        copy.key += ":copy"
        output = next(
            output
            for deck in copy.decks
            for output in deck.outputs
            if output.name != output.guideline
        )
        output.guideline = output.name
        fails("has another guideline ID in another entry")

        small = pb.RuleLedger()
        small.CopyFrom(original)
        del small.rules[:]
        rule = next(
            rule for rule in original.rules if any(deck.title for deck in rule.decks)
        )
        small.rules.add().CopyFrom(rule)
        deck = next(deck for deck in rule.decks if deck.title)
        rendered = " ".join(coverage.render(small).split())
        self.assertIn(
            f'Deck guidelines: {pb.Coverage.Name(deck.coverage)}, titled "{deck.title}".',
            rendered,
        )
        output = deck.outputs[0]
        self.assertIn(
            f"- Output: {output.name}, of {output.guideline}. Source:", rendered
        )

    def test_coverage_document(self) -> None:
        self.assertEqual(
            coverage.render(coverage.ledger(PDK)),
            locate_package(f"{PDK}/coverage.md").read_text(),
            "regenerate with bazel run //third_party/drc/tests:coverage",
        )


if __name__ == "__main__":
    unittest.main()
