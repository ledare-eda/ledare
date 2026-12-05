# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The BUILD-time guideline map agrees with the PDK's tools' configurations
and the descriptor, and with the ledger's kinds, and the guideline IDs that
Ledare's checks judge are the ledger's."""

from __future__ import annotations

import os
import unittest
from pathlib import Path
from types import SimpleNamespace

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.pdk import estimates_pb2, list_pb2, pdk_pb2, signoff_pb2, signoff_tool_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.quantity import quantity
from ledare.runfiles import own_path
from ledare.signoff.drc import judge_config_pb2
from ledare.signoff.hot_carriers import hot_carriers_config_pb2
from ledare.signoff.matching import matching_config_pb2
from ledare.signoff.poly_currents import poly_currents_config_pb2
from third_party.drc import rules_pb2 as drc


def _read(name: str) -> str:
    return _read_bytes(name).decode()


def _read_bytes(name: str) -> bytes:
    files = runfiles.Create()
    path = files.Rlocation(own_path(f"{name}")) if files is not None else None
    if path is None:
        raise FileNotFoundError(name)
    return Path(path).read_bytes()


def _parsed[M: Message](name: str, message: M) -> M:
    """The compiled binary proto `name` as `message`, its quantities checked
    as `pdk_files_test` checks the compiled binaries."""
    message.ParseFromString(_read_bytes(name))
    quantity.check(message, name)
    return message


def _purpose_basis(attribution: drc.PurposeAttribution) -> tuple[int, int, str]:
    """The classification and its rationale. The ledger holds the manual excerpt."""
    return attribution.purpose, attribution.source, attribution.reason


def _exists(name: str) -> bool:
    files = runfiles.Create()
    path = files.Rlocation(own_path(name)) if files is not None else None
    return path is not None and Path(path).exists()


def _answers(pdk: str) -> tuple[SimpleNamespace, pdk_pb2.Pdk]:
    """What `pdk`'s tools' configurations answer of each hazard, as the PDK
    gives them, with an estimate that fills one whole or a guideline's mark
    filled over them, as the table reads them: the sign-off tool's own, the
    hot carriers', the poly checks', the preferred resistor currents' and the
    diode bias's; the matching figures; the guidelines that Ledare's checks
    judge, of the DRC tool's judge configuration; and the guidelines that the
    block's spec holds, of the PDK's list."""
    descriptor = _parsed(f"pdks/{pdk}/{pdk}.binpb", pdk_pb2.Pdk())
    tool = _parsed(
        f"pdks/{pdk}/signoff_tool_config_own.binpb",
        signoff_tool_pb2.SignoffToolConfig(),
    )
    described = signoff_tool_pb2.SignoffToolConfig.DESCRIPTOR
    assert described is not None
    answers = SimpleNamespace(
        **{
            field.name: getattr(tool, field.name)
            for field in described.fields
            if field.message_type is not None
            and "answer" in field.message_type.oneofs_by_name
        }
    )
    answers.hot_carriers = _parsed(
        f"pdks/{pdk}/{pdk}_hot_carriers_config.binpb",
        hot_carriers_config_pb2.HotCarriersConfig(),
    ).own
    answers.narrow_poly = _parsed(
        f"pdks/{pdk}/{pdk}_narrow_poly_config.binpb",
        poly_currents_config_pb2.PolyCurrentsConfig(),
    ).own
    preferred = f"pdks/{pdk}/{pdk}_preferred_resistor_currents_config.binpb"
    answers.preferred_resistor_currents = (
        _parsed(preferred, signoff_pb2.ResistorCurrents())
        if _exists(preferred)
        else signoff_pb2.ResistorCurrents()
    )
    answers.diode_bias = _parsed(
        f"pdks/{pdk}/{pdk}_diode_bias.binpb", signoff_pb2.DiodeBias()
    )
    answers.matching = _parsed(
        f"pdks/{pdk}/matching_config.binpb", matching_config_pb2.MatchingConfig()
    ).matching
    answers.package_guidelines = _parsed(
        f"pdks/{pdk}/drc_tool_judge.binpb", judge_config_pb2.DrcJudgeConfig()
    ).package_guidelines
    listed = _parsed(f"pdks/{pdk}/{pdk}_list.binpb", list_pb2.PdkList())
    answers.spec_held_guidelines = [
        SimpleNamespace(
            title=entry.title,
            source=entry.spec_held.source,
            ledger_key=entry.spec_held.ledger_key,
            holds=entry.spec_held.holds,
            purposes=[
                signoff_lib.purpose_attribution(item)
                for item in entry.spec_held.purposes
            ],
        )
        for entry in listed.checks
        if entry.WhichOneof("kind") == "spec_held"
    ]
    estimates = _parsed(f"pdks/{pdk}/{pdk}_estimates.binpb", estimates_pb2.Estimates())
    for estimate in estimates.estimates:
        if estimate.HasField("signoff"):
            for field, value in estimate.signoff.ListFields():
                if field.name in (
                    "well_bias",
                    "tap_contacts",
                    "contact_coverage",
                    "mos_capacitor_area",
                    "speed_critical_fanout",
                ):
                    getattr(answers, field.name).CopyFrom(value)
                elif field.name in ("hot_carriers", "narrow_poly") and getattr(
                    answers, field.name
                ).HasField("unchecked"):
                    # An estimate that fills the whole answer, its mark of
                    # a guideline with it; one of a figure alone leaves the
                    # PDK's.
                    getattr(answers, field.name).CopyFrom(value)
    return answers, descriptor


def _mapped(kind: str = "check") -> dict[str, list[str]]:
    files = runfiles.Create()
    rlocation = os.environ["PDK_GUIDELINES"]
    path = files.Rlocation(rlocation) if files is not None else None
    if path is None:
        raise FileNotFoundError(rlocation)
    result: dict[str, list[str]] = {}
    for line in Path(path).read_text().splitlines():
        parts = line.split("|")
        if parts[0] == "pdk" and len(parts) == 2:
            result.setdefault(parts[1], [])
        elif parts[0] == kind and len(parts) == 3:
            result.setdefault(parts[1], []).append(parts[2])
    return result


class GuidelineBasisTest(unittest.TestCase):
    def test_build_map_matches_every_answer_flag(self) -> None:
        for pdk, mapped in _mapped().items():
            with self.subTest(pdk=pdk):
                answers, descriptor = _answers(pdk)
                flagged = {
                    name
                    for name in (
                        "well_bias",
                        "tap_contacts",
                        "preferred_resistor_currents",
                        "contact_coverage",
                        "redundant_cuts",
                        "mos_capacitor_area",
                        "narrow_poly",
                        "speed_critical_fanout",
                        "hot_carriers",
                        "butted_taps",
                        "diode_bias",
                        "guard_rings",
                        "routing_over_resistors",
                        "source_tap_distance",
                        "u_shaped_diffusion",
                    )
                    if getattr(answers, name).guideline
                }
                if descriptor.signoff.matched_cuts.guideline:
                    flagged.add("matched_cuts")
                self.assertEqual(set(mapped), flagged)

    def test_build_map_of_matching_guidelines_is_the_sign_off_files(self) -> None:
        mapped = _mapped("matching")
        self.assertEqual(set(mapped), {"gf180mcuD", "sky130A"})
        for pdk, rules in mapped.items():
            with self.subTest(pdk=pdk):
                answers, _ = _answers(pdk)
                self.assertEqual(
                    sorted(rules),
                    sorted(rule.name for rule in answers.matching.guideline_rules),
                )

    def test_cited_entries_have_the_same_kind_as_the_answer(self) -> None:
        # Every own guideline whose source names ledger IDs, or, of a prose
        # line that has none, its key, and the diode bias, a rule, whose
        # entries are rules. The preferred resistor-current note has no ID
        # and is located by its words.
        citations = {
            "gf180mcuD": {
                "well_bias": ("LU.9", "LU.10"),
                "tap_contacts": ("LU.7",),
                # DMF.4 and DFM.10, which Ledare's estimate answers.
                "contact_coverage": (
                    "drm_05_2.rst:32:prose",
                    "drm_05_2.rst:74:prose",
                ),
                "redundant_cuts": ("Note.1",),
                "matched_cuts": ("CO.6iii", "Vn.3iii", "Vn.4iii"),
                # DFM.10 by its prose key, as it has no ID of the ledger's.
                "matching": (
                    "MP.9",
                    "MP.13",
                    "drm_05_2.rst:74:prose",
                    "G.MIM",
                    "G.MIMTM",
                ),
                # A rule: ANT.16, not 5.4 item 2, the guideline that repeats
                # it.
                "diode_bias": ("ANT.16",),
            },
            "sky130A": {
                "contact_coverage": ("licon.12", "li.2.-"),
                "redundant_cuts": ("x.18",),
                "diode_bias": ("docs/rules/antenna.rst:EGAR condition line 54",),
                # Not TCONOVLP, the matched cuts', which Ledare reads as a
                # guideline and the ledger as a rule (sky130A.txtpb).
            },
        }
        for pdk, references in citations.items():
            answers, descriptor = _answers(pdk)
            ledger = text_format.Parse(
                _read(f"third_party/drc/{pdk}/rules.txtpb"), drc.RuleLedger()
            )
            for check, ids in references.items():
                flagged = (
                    bool(answers.matching.sizes.guideline)
                    if check == "matching"
                    else bool(descriptor.signoff.matched_cuts.guideline)
                    if check == "matched_cuts"
                    else bool(getattr(answers, check).guideline)
                )
                for rule_id in ids:
                    entries = [
                        rule for rule in ledger.rules if rule_id in (rule.id, rule.key)
                    ]
                    self.assertTrue(entries, (pdk, rule_id))
                    for entry in entries:
                        with self.subTest(pdk=pdk, check=check, key=entry.key):
                            self.assertEqual(entry.kind == drc.guideline, flagged)
                            if check == "contact_coverage":
                                self.assertIn(
                                    _purpose_basis(entry.purpose_attributions[0]),
                                    [
                                        _purpose_basis(item)
                                        for item in answers.contact_coverage.purposes
                                    ],
                                )

    def test_spec_held_guidelines_are_the_ledgers(self) -> None:
        """Each guideline that only a spec's limit holds, an entry of the
        PDK's list held by the block's spec, is a guideline of the PDK's
        ledger, by its key, with the ledger's purposes, which its line names,
        and what of a spec holds it."""
        for pdk in ("gf180mcuD", "sky130A"):
            answers, _ = _answers(pdk)
            ledger = text_format.Parse(
                _read(f"third_party/drc/{pdk}/rules.txtpb"), drc.RuleLedger()
            )
            entries = {rule.key: rule for rule in ledger.rules}
            for guideline in answers.spec_held_guidelines:
                with self.subTest(pdk=pdk, guideline=guideline.title):
                    entry = entries[guideline.ledger_key]
                    self.assertEqual(entry.kind, drc.guideline)
                    # The list's entry states its purposes by kind, stated
                    # and read, not in the ledger's order.
                    self.assertEqual(
                        sorted(_purpose_basis(item) for item in guideline.purposes),
                        sorted(
                            _purpose_basis(item) for item in entry.purpose_attributions
                        ),
                    )
                    self.assertTrue(guideline.title and guideline.source)
                    # Of a kind that a spec states (`Holds`), not unset.
                    self.assertTrue(guideline.holds)

    def test_each_spec_held_purpose_is_the_ledgers_of_its_meaning(self) -> None:
        """Each purpose and source of the list's spec-held entries is the
        ledger's of the same meaning, as the table's lines map them, though
        their names differ: the list's other purpose is the ledger's
        `other_purpose`, and an unspecified purpose or source the ledger's
        unspecified one; a value that neither names is unspecified."""
        for name in list_pb2.SpecHeldPurposeKind.keys():
            with self.subTest(purpose=name):
                found = signoff_lib.purpose_attribution(
                    list_pb2.SpecHeldPurpose(
                        purpose=list_pb2.SpecHeldPurposeKind.Value(name)
                    )
                )
                expected = {
                    "SPEC_HELD_PURPOSE_UNSPECIFIED": "purpose_unspecified",
                    "SPEC_HELD_PURPOSE_OTHER": "other_purpose",
                }.get(name, name.removeprefix("SPEC_HELD_PURPOSE_").lower())
                self.assertEqual(drc.GuidelinePurpose.Name(found.purpose), expected)
        for name in list_pb2.SpecHeldPurposeSource.keys():
            with self.subTest(source=name):
                found = signoff_lib.purpose_attribution(
                    list_pb2.SpecHeldPurpose(
                        source=list_pb2.SpecHeldPurposeSource.Value(name)
                    )
                )
                expected = {
                    "SPEC_HELD_PURPOSE_SOURCE_UNSPECIFIED": "purpose_source_unspecified",
                }.get(name, name.removeprefix("SPEC_HELD_PURPOSE_SOURCE_").lower())
                self.assertEqual(drc.PurposeSource.Name(found.source), expected)
        other = signoff_lib.purpose_attribution(
            list_pb2.SpecHeldPurpose(
                purpose=list_pb2.SPEC_HELD_PURPOSE_OTHER,
                source=list_pb2.SPEC_HELD_PURPOSE_SOURCE_PACKAGE_READING,
                reason="a test's",
            )
        )
        self.assertEqual(other.purpose, drc.other_purpose)
        self.assertEqual(other.source, drc.package_reading)
        self.assertEqual(other.reason, "a test's")
        # Purpose 99, which neither enum names (field 1, varint).
        unknown = list_pb2.SpecHeldPurpose.FromString(bytes([0x08, 99]))
        self.assertEqual(
            signoff_lib.purpose_attribution(unknown).purpose, drc.purpose_unspecified
        )

    def test_judged_guidelines_are_the_ledgers(self) -> None:
        """Each ID of `package_guidelines` is one that the DRC package's
        guideline deck reports, and the matched cuts' name a guideline for
        each cut and conductor whose enclosure the descriptor holds, but
        those whose rule no deck codes, sky130A's TCONOVLP of an mcon's li,
        whose ledger entry has no output in the guideline deck."""
        # By PDK, the cuts and conductors whose figure no deck codes, each
        # with its ledger entry's key.
        uncoded = {
            "sky130A": {
                ("mcon", "li"): "docs/rules/assumptions/04-physical.csv:CSV record 45"
            },
        }
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                answers, descriptor = _answers(pdk)
                ledger = text_format.Parse(
                    _read(f"third_party/drc/{pdk}/rules.txtpb"), drc.RuleLedger()
                )
                reported = {
                    output.guideline
                    for rule in ledger.rules
                    for deck in rule.decks
                    if deck.deck == "guidelines"
                    for output in deck.outputs
                }
                judged = answers.package_guidelines
                pairs = [(item.cut, item.layer) for item in judged.matched_cuts]
                self.assertEqual(len(pairs), len(set(pairs)))
                ids = [item.guideline for item in judged.matched_cuts]
                ids += judged.redundant_cuts
                self.assertTrue(ids)
                self.assertLessEqual(set(ids), reported)
                held = {
                    (enclosure.cut, enclosure.layer)
                    for enclosure in descriptor.signoff.matched_cuts.limits.enclosures
                }
                left = uncoded.get(pdk, {})
                self.assertEqual(held - set(pairs), set(left))
                for key in left.values():
                    (entry,) = [rule for rule in ledger.rules if rule.key == key]
                    self.assertEqual(
                        [
                            output.name
                            for deck in entry.decks
                            if deck.deck == "guidelines"
                            for output in deck.outputs
                        ],
                        [],
                    )


if __name__ == "__main__":
    unittest.main()
