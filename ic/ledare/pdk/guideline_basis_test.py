"""The BUILD-time guideline map agrees with descriptors and ledger kinds."""

from __future__ import annotations

import ast
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.drc import rules_pb2 as drc
from ic.ledare.pdk import estimates_pb2, pdk_pb2, signoff_pb2


def _read(name: str) -> str:
    files = runfiles.Create()
    path = files.Rlocation(f"_main/{name}") if files is not None else None
    if path is None:
        raise FileNotFoundError(name)
    return Path(path).read_text()


def _answers(pdk: str) -> tuple[signoff_pb2.Signoff, pdk_pb2.Pdk]:
    answers = text_format.Parse(
        _read(f"ic/ledare/pdk/{pdk}_signoff.txtpb"), signoff_pb2.Signoff()
    )
    descriptor = text_format.Parse(_read(f"ic/ledare/pdk/{pdk}.txtpb"), pdk_pb2.Pdk())
    estimates = text_format.Parse(
        _read(f"ic/ledare/pdk/{pdk}_estimates.txtpb"), estimates_pb2.Estimates()
    )
    for estimate in estimates.estimates:
        if estimate.HasField("signoff"):
            for field, value in estimate.signoff.ListFields():
                if field.name in ("well_bias", "tap_contacts", "contact_coverage"):
                    getattr(answers, field.name).CopyFrom(value)
    return answers, descriptor


def _mapped() -> dict[str, list[str]]:
    listing = _read("ic/ledare/listing.bzl")
    literal = listing.split("GUIDELINE_CHECKS = {", 1)[1].split("\n}", 1)[0]
    result = ast.literal_eval("{" + literal + "\n}")
    if not isinstance(result, dict):
        raise TypeError("GUIDELINE_CHECKS must be a dictionary")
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
                    )
                    if getattr(answers, name).guideline
                }
                if descriptor.signoff.matched_cuts.guideline:
                    flagged.add("matched_cuts")
                self.assertEqual(set(mapped), flagged)

    def test_cited_entries_have_the_same_kind_as_the_answer(self) -> None:
        # Every own guideline whose source names ledger IDs, or, of a prose
        # line that has none, its key. The preferred resistor-current note
        # has no ID and is located by its words.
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
                "matching": ("MP.9", "G.MIM", "G.MIMTM"),
            },
            "sky130A": {
                "contact_coverage": ("licon.12", "li.2.-"),
                "redundant_cuts": ("x.18",),
            },
        }
        for pdk, references in citations.items():
            answers, descriptor = _answers(pdk)
            ledger = text_format.Parse(
                _read(f"ic/drc/{pdk}/rules.txtpb"), drc.RuleLedger()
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
                                    entry.purpose_attributions[0],
                                    answers.contact_coverage.purposes,
                                )


if __name__ == "__main__":
    unittest.main()
