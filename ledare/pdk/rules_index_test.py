# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Coverage of Ledare's drawable PDK rules by its checks and exceptions."""

from __future__ import annotations

import hashlib
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.pdk import list_pb2, pdk_pb2, rules_index
from ledare.pdk import rules_pb2 as ledare
from third_party.drc import rules_pb2 as drc


def _runfile(name: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(name) if files is not None else None
    if found is None:
        raise FileNotFoundError(name)
    return Path(found)


def _inputs() -> tuple[
    ledare.RulesIndex,
    drc.RuleLedger,
    pdk_pb2.Pdk,
    ledare.RulesSteps,
    list_pb2.PdkList,
    Path,
]:
    (
        pdk,
        index_path,
        ledger_path,
        descriptor_path,
        steps_path,
        list_path,
        proposal_path,
    ) = sys.argv[1:8]
    proposal_file = _runfile(proposal_path)
    index = text_format.Parse(_runfile(index_path).read_text(), ledare.RulesIndex())
    ledger = text_format.Parse(_runfile(ledger_path).read_text(), drc.RuleLedger())
    descriptor = pdk_pb2.Pdk.FromString(_runfile(descriptor_path).read_bytes())
    steps = text_format.Parse(_runfile(steps_path).read_text(), ledare.RulesSteps())
    pdk_list = list_pb2.PdkList.FromString(_runfile(list_path).read_bytes())
    if index.pdk != pdk:
        raise ValueError("wrong PDK index")
    return (
        index,
        ledger,
        descriptor,
        steps,
        pdk_list,
        proposal_file.parents[3],
    )


class IndexTest(unittest.TestCase):
    """The package's ``needs_annotations`` cases remain unheld here.

    Ledare gives the package no annotations, so even a deck output does
    not discharge such a case. Each applicable partial or none rule's
    case needs a Ledare answer, by its exact ledger key and case name.
    """

    def test_coverage(self) -> None:
        rules_index.validate(*_inputs())

    def test_layout_coverage_table_padding(self) -> None:
        parts = ledare.FourParts()
        for name in ("intent", "technique", "check", "outcome"):
            getattr(parts, name).answer = "Has"
        parts.technique.answer = 'Has: layout_coverage.md, "A technique"'
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            layout = root / "docs/layout_coverage.md"
            layout.parent.mkdir(parents=True)
            for row in (
                "| A technique | r.1 |\n",
                "| A technique       | r.1          |\n",
                "|A technique|r.1|\n",
            ):
                with self.subTest(row=row):
                    layout.write_text(row)
                    rules_index._parts(parts, "r.1", None, set(), {}, {}, root)
            for row in (
                "| A technique extra | r.1 |\n",
                "| A technique       | another rule |\n",
            ):
                with self.subTest(row=row):
                    layout.write_text(row)
                    with self.assertRaisesRegex(ValueError, "does not link back"):
                        rules_index._parts(parts, "r.1", None, set(), {}, {}, root)

    def test_sky130_rf_and_uhv_absences_reopen_on_descriptor_growth(self) -> None:
        """A new RF class, or a diode class in a deep n-well, must reopen
        D3's absent-class answers; the N+ and P+ diodes that G15 drew
        aren't ulvt-.1's UHV deep n-well diode."""
        index, _, descriptor, _, _, _ = _inputs()
        if index.pdk != "sky130A":
            self.skipTest("SKY130 device-class absence only")
        classes = rules_index.drawable_classes(descriptor, index.library_prefix)
        self.assertFalse(
            any(name.startswith("sky130_fd_pr__rf_") for name in classes),
            "Re-answer difftap.13, poly.16 and diff.13 for the new RF class",
        )
        self.assertFalse(
            any("diode" in name.lower() and "dn" in name.lower() for name in classes),
            "Re-answer ulvt-.1 for the new deep n-well diode class",
        )

    def test_xnwpts_areaid_zr_absence_reopens(self) -> None:
        if sys.argv[1] != "sky130A":
            self.skipTest("SKY130 areaid.zr case only")
        index, ledger, descriptor, steps, listing, root = _inputs()
        key = "docs/rules/assumptions.rst:line 105"
        source = next(rule for rule in ledger.rules if rule.key == key)
        case = next(
            item for item in source.cases if item.name == "implant_exempt_scope"
        )
        self.assertEqual(case.needs.layers[0].name, "areaid.zr")
        row = next(
            row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.key == key
            and row.ledger_case.name == case.name
        )
        self.assertEqual(row.whole.WhichOneof("answer"), "absent")
        layer = descriptor.layout.layers.add()
        layer.name = "areaid.zr"
        layer.gds.layer = 81
        layer.gds.datatype = 18
        with self.assertRaisesRegex(ValueError, "absent layer is drawable"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_ppts_uhvi_absence_reopens(self) -> None:
        if sys.argv[1] != "sky130A":
            self.skipTest("SKY130 PPTS case only")
        index, ledger, descriptor, steps, listing, root = _inputs()
        key = "docs/rules/assumptions.rst:punchthrough line 92"
        source = next(rule for rule in ledger.rules if rule.key == key)
        self.assertEqual(source.coverage, drc.partial)
        own = next(deck for deck in source.decks if deck.deck == "own")
        self.assertEqual(own.coverage, drc.partial)
        case = next(item for item in source.cases if item.name == "uhvi_exemption")
        self.assertEqual(case.needs.layers[0].name, "uhvi")
        row = next(
            row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.key == key
            and row.ledger_case.name == case.name
        )
        self.assertEqual(row.whole.WhichOneof("answer"), "absent")
        layer = descriptor.layout.layers.add()
        layer.name = "uhvi"
        layer.gds.layer = 74
        layer.gds.datatype = 22
        with self.assertRaisesRegex(ValueError, "absent layer is drawable"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_a_layer_of_the_blocks_own_fill_is_drawable(self) -> None:
        """An absence of a layer that a block's own fill draws, its squares'
        or a mark's, as no layer of the layout's names it, fails."""
        index, ledger, descriptor, steps, listing, root = _inputs()
        absent = next(
            row.ledger_case.whole.absent
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.whole.WhichOneof("answer") == "absent"
            and row.ledger_case.whole.absent.layers
        )
        missing = absent.layers[0]
        fill = descriptor.verification.fill.layers.add()
        fill.gds.layer = missing.gds_layer
        fill.gds.datatype = missing.gds_datatype
        with self.assertRaisesRegex(ValueError, "absent layer is drawable"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)
        index, ledger, descriptor, steps, listing, root = _inputs()
        rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_missing_case_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        position = next(
            i
            for i, row in enumerate(index.rules)
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.WhichOneof("answer") == "has_check"
        )
        del index.rules[position]
        with self.assertRaisesRegex(ValueError, "no Ledare answer"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_missing_guidance_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        required = "LU.7" if index.pdk == "gf180mcuD" else "x.4"
        position = next(
            i
            for i, row in enumerate(index.rules)
            if row.id == required and row.WhichOneof("answer") != "ledger_case"
        )
        del index.rules[position]
        with self.assertRaisesRegex(
            ValueError, "missing (guidance rows|guideline sources)"
        ):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_every_guideline_source_is_indexed(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        guideline = (
            next(
                rule
                for rule in ledger.rules
                if rule.kind == drc.guideline and not rule.id
            )
            if index.pdk == "sky130A"
            else next(
                rule
                for rule in ledger.rules
                if rule.kind == drc.guideline and rule.id == "Note.1"
            )
        )
        position = next(
            i
            for i, row in enumerate(index.rules)
            if row.source == guideline.key and row.WhichOneof("answer") != "ledger_case"
        )
        del index.rules[position]
        with self.assertRaisesRegex(ValueError, "missing guideline sources"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_guideline_kind_and_purpose_changes_require_review(self) -> None:
        for field in ("kind", "purpose"):
            with self.subTest(field=field):
                index, ledger, descriptor, steps, listing, root = _inputs()
                sources = {
                    rule.key: rule for rule in ledger.rules if rule.purpose_attributions
                }
                row = next(
                    row
                    for row in index.rules
                    if row.source in sources
                    and row.WhichOneof("answer") != "ledger_case"
                )
                source = sources[row.source]
                if field == "kind":
                    source.kind = drc.rule
                else:
                    source.purpose_attributions[0].reason = "changed attribution"
                with self.assertRaisesRegex(ValueError, "source evidence changed"):
                    rules_index.validate(
                        index, ledger, descriptor, steps, listing, root
                    )

    def test_guideline_deck_claim_needs_coded_source(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "parts"
            and "guideline deck" in row.parts.check.answer.lower()
        )
        row.parts.check.ClearField("refs")
        with self.assertRaisesRegex(ValueError, "guideline-deck claim lacks"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_new_flagged_rule_needs_guidance(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        guidance = {
            row.id for row in index.rules if row.WhichOneof("answer") != "ledger_case"
        }
        names = {layer.name.lower() for layer in descriptor.layout.layers}
        pairs = {
            (layer.gds.layer, layer.gds.datatype) for layer in descriptor.layout.layers
        }
        classes = rules_index.drawable_classes(descriptor, index.library_prefix)
        rule = next(
            rule
            for rule in ledger.rules
            if rule.id
            and rule.id not in guidance
            and rule.cases
            and rules_index._applies(rule.needs, names, pairs, classes)
        )
        rule.cases[0].reason = drc.UncheckedCase.flagged
        with self.assertRaisesRegex(ValueError, "missing guidance rows"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_inventory_is_the_index_files_heading(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        proposal = (root / "docs/proposals/done/pdk_rules.md").read_text()
        self.assertTrue(
            rules_index.inventory_ids(proposal, index.inventory, index.groups)
        )
        index.inventory = "No such inventory"
        with self.assertRaisesRegex(ValueError, "0 headings '### No such inventory'"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)
        section = (
            "### A\n| Rule | Answer |\n| r.1 | x |\n#### B\n| r.2, r.3 | x |\n"
            "```\n### Not a heading in fenced code\n```\n| r.4 | x |\n"
        )
        groups = [
            ledare.InventoryGroup(
                label_sha256=hashlib.sha256(b"r.2, r.3").hexdigest(), ids=["r.2", "r.3"]
            )
        ]
        self.assertEqual(
            rules_index.inventory_ids(section + "### C\n| r.5 | x |\n", "A", groups),
            {"r.1", "r.2", "r.3", "r.4"},
        )
        groups.append(
            ledare.InventoryGroup(
                label_sha256=hashlib.sha256(b"gone").hexdigest(), ids=["r.6"]
            )
        )
        with self.assertRaisesRegex(ValueError, "groups name no cell of ### A"):
            rules_index.inventory_ids(section, "A", groups)
        with self.assertRaisesRegex(ValueError, "ends in fenced code"):
            rules_index.inventory_ids("### A\n```\n| r.1 | x |\n", "A", [])

    def test_the_library_prefix_names_the_classes_again(self) -> None:
        index, _, descriptor, _, _, _ = _inputs()
        bare = rules_index.drawable_classes(descriptor, "")
        prefixed = rules_index.drawable_classes(descriptor, "library__")
        self.assertEqual(prefixed, bare | {"library__" + name for name in bare})

    def test_drawable_classes_uses_mos_classes_predicate(self) -> None:
        _, _, descriptor, _, _, _ = _inputs()
        bare = rules_index.drawable_classes(descriptor, "")
        core = next(dc for dc in descriptor.device_classes if dc.name == "core")
        thick = next(dc for dc in descriptor.device_classes if dc.name == "thick_oxide")
        self.assertIn("core", bare)
        self.assertIn(core.nmos.cell, bare)
        self.assertIn(core.pmos.cell, bare)
        # A MOSFET class is drawable where the descriptor gives it an entry
        # (gf180mcuD's thick_oxide, under Dualgate) and not otherwise
        # (sky130A's).
        entries = {entry.device_class for entry in descriptor.layout.mos_classes}
        for device_class in descriptor.device_classes:
            for name in (
                device_class.name,
                device_class.nmos.cell,
                device_class.pmos.cell,
            ):
                self.assertEqual(name in bare, device_class.name in entries, name)

        # Taking thick_oxide's entry away, or giving it one, changes that.
        if "thick_oxide" in entries:
            kept = [
                e
                for e in descriptor.layout.mos_classes
                if e.device_class != "thick_oxide"
            ]
            del descriptor.layout.mos_classes[:]
            descriptor.layout.mos_classes.extend(kept)
        else:
            entry = descriptor.layout.mos_classes.add()
            entry.device_class = "thick_oxide"
            entry.markers.append("dualgate")
        varied = rules_index.drawable_classes(descriptor, "")
        drawn = "thick_oxide" not in entries
        self.assertEqual("thick_oxide" in varied, drawn)
        self.assertEqual(thick.nmos.cell in varied, drawn)
        self.assertEqual(thick.pmos.cell in varied, drawn)

        # Renaming the unmarked class away from "core" draws that class, not "core".
        descriptor.layout.mos_classes.clear()
        core.name = "thin"
        descriptor.layout.mos_classes.add(device_class="thin")
        renamed = rules_index.drawable_classes(descriptor, "")
        self.assertIn("thin", renamed)
        self.assertIn(core.nmos.cell, renamed)
        self.assertNotIn("core", renamed)

        # No mos_classes entry draws no MOSFET class (passives stay drawable).
        descriptor.layout.mos_classes.clear()
        none_mos = rules_index.drawable_classes(descriptor, "")
        self.assertNotIn("thin", none_mos)
        self.assertNotIn(core.nmos.cell, none_mos)
        if descriptor.resistor_classes:
            self.assertIn(descriptor.resistor_classes[0].name, none_mos)

    def test_flagged_rows_name_another_guidance_row(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        names = {layer.name.lower() for layer in descriptor.layout.layers}
        pairs = {
            (layer.gds.layer, layer.gds.datatype) for layer in descriptor.layout.layers
        }
        classes = rules_index.drawable_classes(descriptor, index.library_prefix)
        named = {item.ledger_id for item in index.flagged_rows}

        def entry(applies: bool, besides: str = "") -> drc.RuleEntry:
            return next(
                rule
                for rule in ledger.rules
                if rule.id
                and rule.id not in (*named, besides)
                and rule.cases
                and rules_index._applies(rule.needs, names, pairs, classes) == applies
            )

        def fails(why: str) -> None:
            with self.assertRaisesRegex(ValueError, why):
                rules_index.validate(index, ledger, descriptor, steps, listing, root)

        rule = entry(True)
        rule.cases[0].reason = drc.UncheckedCase.flagged
        index.flagged_rows.add(ledger_id=rule.id, row="unanswered")
        fails(r"missing guidance rows: \['unanswered'\]")
        index.flagged_rows.add(ledger_id=rule.id, row="unanswered")
        fails("duplicate flagged row")
        del index.flagged_rows[-1]
        index.flagged_rows[-1].row = rule.id
        fails("a flagged row names another row")
        index.flagged_rows[-1].row = "unanswered"
        # A row for an entry that doesn't apply, or isn't flagged, is dead.
        dead = entry(False, rule.id)
        dead.cases[0].reason = drc.UncheckedCase.flagged
        index.flagged_rows.add(ledger_id=dead.id, row="unanswered")
        fails("so its flagged row is dead")
        index.flagged_rows[-1].ledger_id = "no.such.rule"
        fails("so its flagged row is dead")

    def test_stale_package_answer_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        case = next(
            row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
        )
        next(rule for rule in ledger.rules if rule.key == case.key).coverage = drc.full
        with self.assertRaisesRegex(ValueError, "package now holds this in full"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_stale_guidance_check_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        sources = {rule.key for rule in ledger.rules}
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "parts" and row.source in sources
        )
        row.parts.check.answer = "Not yet: package check"
        row.parts.check.ClearField("later_steps")
        next(
            rule for rule in ledger.rules if rule.key == row.source
        ).coverage = drc.full
        with self.assertRaisesRegex(ValueError, "answer is stale"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_drawable_absence_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.whole.WhichOneof("answer") == "absent"
            and row.ledger_case.whole.absent.layers
        )
        missing = row.ledger_case.whole.absent.layers[0]
        present = descriptor.layout.layers.add()
        present.name = missing.name
        present.gds.layer = missing.gds_layer
        present.gds.datatype = missing.gds_datatype
        with self.assertRaisesRegex(ValueError, "absent layer is drawable"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

        index, ledger, descriptor, steps, listing, root = _inputs()
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.whole.WhichOneof("answer") == "absent"
            and row.ledger_case.whole.absent.classes
        )
        added = row.ledger_case.whole.absent.classes[0]
        descriptor.device_classes.add(name=added)
        descriptor.layout.mos_classes.add(device_class=added)
        with self.assertRaisesRegex(ValueError, "absent class is drawable"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_case_need_is_required_for_absence(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        key = (
            "13_Nwell31.csv:5:NW.2a" if index.pdk == "gf180mcuD" else "errors.csv:nsd.8"
        )
        source = next(rule for rule in ledger.rules if rule.key == key)
        case = next(item for item in source.cases if item.HasField("needs"))
        row = next(
            row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.key == key
            and row.ledger_case.name == case.name
        )
        self.assertEqual(row.whole.WhichOneof("answer"), "absent")
        rules_index.validate(index, ledger, descriptor, steps, listing, root)
        missing = row.whole.absent
        if missing.layers:
            layer = missing.layers[0]
            drawable = descriptor.layout.layers.add()
            drawable.name = layer.name
            drawable.gds.layer = layer.gds_layer
            drawable.gds.datatype = layer.gds_datatype
            expected = "absent layer is drawable"
        else:
            added = missing.classes[0]
            descriptor.device_classes.add(name=added)
            descriptor.layout.mos_classes.add(device_class=added)
            expected = "absent class is drawable"
        with self.assertRaisesRegex(ValueError, expected):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

        index, ledger, descriptor, steps, listing, root = _inputs()
        source = next(rule for rule in ledger.rules if rule.key == key)
        case = next(item for item in source.cases if item.HasField("needs"))
        case.ClearField("needs")
        with self.assertRaisesRegex(ValueError, "absent .* is not a need"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_case_choice_absence_needs_every_option(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        if index.pdk != "gf180mcuD":
            self.skipTest("GF180MCU case choice only")
        row = next(
            row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.key == "14_COMP33_1.csv:14:DF.4d"
        )
        del row.whole.absent.layers[-1]
        with self.assertRaisesRegex(ValueError, "do not explain inapplicability"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_unrelated_absence_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        if index.pdk == "gf180mcuD":
            key = "33_ANALOG_DEVICE1_80.csv:9:PRES.8"
            layer = ("Metal1_Slot", 34, 3)
        else:
            key = "p018-x_dotdash.csv:12"
            layer = ("hvi", 75, 20)
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case" and row.ledger_case.key == key
        )
        missing = row.ledger_case.whole.absent
        missing.reason = "Claimed unrelated absence"
        item = missing.layers.add()
        item.name, item.gds_layer, item.gds_datatype = layer
        with self.assertRaisesRegex(ValueError, "absent layer is not a need"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_partial_choice_absence_fails(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        entries = {rule.key: rule for rule in ledger.rules}
        candidate = next(
            (
                row.ledger_case
                for row in index.rules
                if row.WhichOneof("answer") == "ledger_case"
                and row.ledger_case.whole.WhichOneof("answer") == "absent"
                and entries[row.ledger_case.key].needs.any_of
                and not entries[row.ledger_case.key].needs.layers
                and not entries[row.ledger_case.key].needs.device_classes
                and len(row.ledger_case.whole.absent.classes) > 1
            ),
            None,
        )
        if candidate is None:
            self.skipTest("no descriptor-absent class choice in this PDK")
        assert candidate is not None
        del candidate.whole.absent.classes[-1]
        with self.assertRaisesRegex(ValueError, "do not explain inapplicability"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_needs_all_of_groups_and_exemptions(self) -> None:
        needs = drc.Needs()
        needs.layers.add(name="poly", layer=66, datatype=20)
        first = needs.any_of.add()
        first.layers.add(name="li", layer=67, datatype=20)
        first.layers.add(name="met1", layer=68, datatype=20)
        second = needs.any_of.add()
        second.device_classes.extend(("core", "thick_oxide"))
        pairs = {(66, 20), (68, 20)}
        self.assertTrue(rules_index._applies(needs, set(), pairs, {"core"}))
        self.assertFalse(rules_index._applies(needs, set(), {(66, 20)}, {"core"}))
        self.assertFalse(rules_index._applies(needs, set(), pairs, set()))
        self.assertFalse(rules_index._applies(needs, set(), {(68, 20)}, {"core"}))

        index, ledger, descriptor, steps, listing, root = _inputs()
        rule = next(rule for rule in ledger.rules if rule.exemptions)
        rule.exemptions.append("unavailable exception marker")
        rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_built_step_needs_commit(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        step = next(step for step in steps.steps if step.built_parts)
        step.built_parts[0].commit = "abc123"
        with self.assertRaisesRegex(
            ValueError, "built part needs work and a full commit SHA"
        ):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_partial_answer_names_its_rest(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "parts"
            and not row.parts.outcome.refs
            and not row.parts.outcome.later_steps
        )
        outcome = row.parts.outcome
        outcome.answer = "Has in part: the extraction"
        with self.assertRaisesRegex(ValueError, "answered in part names no step"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)
        for answer, later in (
            ("Has in part: the extraction. The rest: G4", "G4"),
            ("Has in part: the extraction. The rest: No, nothing models it", ""),
            ("Has in part: the extraction. The rest is the chip's", ""),
        ):
            outcome.answer = answer
            outcome.ClearField("later_steps")
            if later:
                outcome.later_steps.append(later)
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

        # A cited ledger entry names the rest when it has open cases, each
        # answered by a row of its own; one that the package holds in full
        # has none, and names nothing.
        outcome.answer = "Has in part: the extraction"
        outcome.ClearField("later_steps")
        open_entry = next(
            rule
            for rule in ledger.rules
            if rule.coverage not in (drc.full, drc.not_applicable) and rule.cases
        )
        outcome.refs.add(ledger_key=open_entry.key)
        rules_index.validate(index, ledger, descriptor, steps, listing, root)
        outcome.ClearField("refs")
        full_entry = next(rule for rule in ledger.rules if rule.coverage == drc.full)
        outcome.refs.add(ledger_key=full_entry.key)
        with self.assertRaisesRegex(ValueError, "answered in part names no step"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_unresolved_check_and_step_fail(self) -> None:
        index, ledger, descriptor, steps, pdk_list, root = _inputs()
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.WhichOneof("answer") == "has_check"
        )
        row.ledger_case.has_check = "not_a_check"
        with self.assertRaisesRegex(ValueError, "unknown check key"):
            rules_index.validate(index, ledger, descriptor, steps, pdk_list, root)
        index, ledger, descriptor, steps, pdk_list, root = _inputs()
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.WhichOneof("answer") == "whole"
        )
        row.ledger_case.not_yet = "G999"
        with self.assertRaisesRegex(ValueError, "unknown step"):
            rules_index.validate(index, ledger, descriptor, steps, pdk_list, root)

    def test_unimplemented_check_and_wrong_list_pdk_fail(self) -> None:
        index, ledger, descriptor, steps, pdk_list, root = _inputs()
        unimplemented = next(
            entry.key
            for entry in pdk_list.checks
            if entry.WhichOneof("kind") == "unimplemented"
        )
        case_row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
            and row.ledger_case.WhichOneof("answer") == "has_check"
        )
        case_row.ledger_case.has_check = unimplemented
        with self.assertRaisesRegex(ValueError, "unimplemented in this PDK"):
            rules_index.validate(index, ledger, descriptor, steps, pdk_list, root)

        index, ledger, descriptor, steps, pdk_list, root = _inputs()
        parts_row = next(
            row for row in index.rules if row.WhichOneof("answer") == "parts"
        )
        parts_row.parts.check.refs.add(check=unimplemented)
        with self.assertRaisesRegex(ValueError, "unimplemented in this PDK"):
            rules_index.validate(index, ledger, descriptor, steps, pdk_list, root)

        index, ledger, descriptor, steps, pdk_list, root = _inputs()
        pdk_list.name = "other_pdk"
        with self.assertRaisesRegex(ValueError, "PDK list PDK differ"):
            rules_index.validate(index, ledger, descriptor, steps, pdk_list, root)

    def test_unchecked_step_name_needs_structured_answer(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        cases = [
            row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
        ]
        case = next((c for c in cases if c.WhichOneof("answer") == "not_yet"), None)
        if case is None:
            # An index whose cases name no step, as both PDKs' once their
            # later steps answered them: a case made to wait for one that
            # isn't built, a step of the test's own where every step is.
            case = cases[0]
            unbuilt = [s.id for s in steps.steps if not s.check_built]
            if not unbuilt:
                steps.steps.add(id="G99", work="A step of the test's.", owner="ledare")
                unbuilt = ["G99"]
            case.not_yet = unbuilt[0]
        step = case.not_yet
        case.whole.unchecked = f"Pending {step}: geometry remains untested."
        with self.assertRaisesRegex(ValueError, f"unchecked answer names step {step}"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)
        case.not_yet = step
        rules_index.validate(index, ledger, descriptor, steps, listing, root)

    def test_unresolved_source_and_part_fail(self) -> None:
        index, ledger, descriptor, steps, listing, root = _inputs()
        entries = {rule.key: rule for rule in ledger.rules}
        row = next(
            row
            for row in index.rules
            if row.WhichOneof("answer") == "parts" and row.source in entries
        )
        entries[row.source].words = "changed source words"
        with self.assertRaisesRegex(ValueError, "source evidence changed"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)
        index, ledger, descriptor, steps, listing, root = _inputs()
        row = next(row for row in index.rules if row.source.startswith("docs/"))
        row.source_sha256 = hashlib.sha256(b"changed text").hexdigest()
        with self.assertRaisesRegex(ValueError, "source evidence changed at docs/"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)
        index, ledger, descriptor, steps, listing, root = _inputs()
        row = next(row for row in index.rules if row.WhichOneof("answer") == "parts")
        row.parts.ClearField("outcome")
        with self.assertRaisesRegex(ValueError, "missing outcome part"):
            rules_index.validate(index, ledger, descriptor, steps, listing, root)


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0]])
