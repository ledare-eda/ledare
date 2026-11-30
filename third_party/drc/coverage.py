# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Write per-PDK coverage documents from the source-reading ledgers."""

from __future__ import annotations

import argparse
import os
import textwrap
from collections import Counter
from pathlib import Path

from third_party.drc import rules_pb2 as pb
from third_party.drc.resources import locate

PDKS = ("sky130A", "gf180mcuD")
_SOURCE_NOTICES = {
    "sky130A": (
        "SPDX-FileCopyrightText: 2020 SkyWater PDK Authors\n"
        "SPDX-FileCopyrightText: 2020 R. Timothy Edwards\n"
        "SPDX-FileCopyrightText: 2020 laurentc2\n"
        "SPDX-License-Identifier: Apache-2.0 AND GPL-3.0-only\n\n"
        "Quotes the SKY130 manual from\n"
        "google/skywater-pdk@7198cf647113f56041e02abf3eb623692820c5e1.\n"
        "Quotes Magic technology messages from\n"
        "RTimothyEdwards/open_pdks@e7a6777d157a9d94c7ac757457b9e4309e9e9000.\n"
        "Quotes GPLv3 code and messages from checks/tech-files/sky130A_mr.drc at\n"
        "fossi-foundation/mpw_precheck@86b7362dacd931bf1fd957c84501bfbe7955fa7c.\n"
        "That deck includes code from\n"
        "laurentc2/SKY130_for_KLayout@b981bcdd6256d581a49f1e81bd3898d8674894c6.\n"
        "The pin's deck header names no holder for later changes.\n"
    ),
    "gf180mcuD": (
        "SPDX-FileCopyrightText: 2022 GlobalFoundries PDK Authors\n"
        "SPDX-FileCopyrightText: 2023 GlobalFoundries PDK Authors\n"
        "SPDX-License-Identifier: Apache-2.0\n\n"
        "Quotes the GF180MCU manual from\n"
        "google/gf180mcu-pdk@de3240d7529a6970437ac3344820aaae7839f215.\n"
        "Quotes deck wording and predicates from the GF verification deck at\n"
        "fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pv@"
        "6290c6342fdbf2849179bda6d345c72ed15b285b.\n"
    ),
}
COVERAGES = (pb.full, pb.partial, pb.none, pb.not_applicable)
REASONS = tuple(
    range(pb.UncheckedCase.not_geometric, pb.UncheckedCase.explicit_exemption + 1)
)


def ledger(pdk: str) -> pb.RuleLedger:
    return pb.RuleLedger.FromString(
        locate(f"_main/third_party/drc/{pdk}/rules.binpb").read_bytes()
    )


def unread(pdk: str) -> pb.NotYetRead:
    return pb.NotYetRead.FromString(
        locate(f"_main/third_party/drc/{pdk}/not_yet_read.binpb").read_bytes()
    )


def _paragraph(words: str, prefix: str = "") -> str:
    return (
        textwrap.fill(
            " ".join(words.split()),
            width=74,
            initial_indent=prefix,
            subsequent_indent=prefix,
            break_long_words=False,
            break_on_hyphens=False,
        )
        + "\n\n"
    )


def _needs(needs: pb.Needs) -> list[str]:
    """State needs' features: those all required, then each any-of group."""
    lines: list[str] = []
    if needs.layers:
        lines.append(
            "All required layers: "
            + ", ".join(
                f"{layer.name} ({layer.layer}/{layer.datatype})"
                for layer in needs.layers
            )
            + "."
        )
    if needs.areas:
        lines.append("All required areas: " + ", ".join(needs.areas) + ".")
    if needs.device_classes:
        lines.append(
            "All required device classes: " + ", ".join(needs.device_classes) + "."
        )
    if len(needs.any_of) > 1:
        lines.append("All of these groups must hold, each with at least one option:")
    for index, group in enumerate(needs.any_of, start=1):
        options = [
            *(
                f"{layer.name} ({layer.layer}/{layer.datatype})"
                for layer in group.layers
            ),
            *group.areas,
            *group.device_classes,
        ]
        heading = (
            f"Group {index}, at least one of: "
            if len(needs.any_of) > 1
            else "At least one of: "
        )
        lines.append(heading + ", ".join(options) + ".")
    return lines


def _entry(rule: pb.RuleEntry, reason: int | None = None) -> str:
    title = rule.id or rule.source.place
    out = _paragraph(f"### {title}")
    out += _paragraph(f"Entry: {rule.key}.")
    out += _paragraph(rule.words, "> ")
    if rule.kind == pb.guideline:
        out += _paragraph("Purpose words: " + rule.purpose_words)
        for attribution in rule.purpose_attributions:
            out += _paragraph(
                "Purpose "
                + pb.GuidelinePurpose.Name(attribution.purpose)
                + ": "
                + pb.PurposeSource.Name(attribution.source)
                + (
                    "; manual phrase: " + attribution.manual_words
                    if attribution.manual_words
                    else ""
                )
                + (
                    "; package reason: " + attribution.reason
                    if attribution.reason
                    else ""
                )
            )
    # The manual's common table directory is given once in the introduction.
    out += _paragraph(f"Source: {Path(rule.source.file).name}, {rule.source.place}.")
    if rule.figure or rule.unit:
        out += _paragraph(
            f"Published figure: {rule.figure or '(not given)'} {rule.unit}."
        )
    if rule.flags:
        out += _paragraph("Published flags: " + ", ".join(rule.flags) + ".")
    if rule.coverage == pb.coverage_unspecified:
        return out
    out += _paragraph(
        "Evidence: source reading, "
        + pb.Reading.Confidence.Name(rule.reading.confidence)
        + " confidence; "
        + ("followed up." if rule.reading.followed_up else "not followed up.")
        + (
            " Rule fixtures are referenced below."
            if rule.fixtures
            else " No rule fixtures confirm this verdict."
        )
    )
    if rule.reading.confidence_because:
        out += _paragraph("Confidence: " + rule.reading.confidence_because)
    if rule.fixtures:
        out += _paragraph("Fixture references: " + ", ".join(rule.fixtures) + ".")
    for deck in rule.decks:
        out += _paragraph(
            f"Deck {deck.deck}: {pb.Coverage.Name(deck.coverage)}"
            + (f', titled "{deck.title}"' if deck.title else "")
            + "."
            + (" Its limits: " + deck.missing if deck.missing else "")
        )
        for output in deck.outputs:
            out += _paragraph(
                f"- Output: {output.name}"
                + (f", of {output.guideline}" if output.guideline else "")
                + f". Source: {output.file}:{output.line}."
            )
        for note in deck.notes:
            out += _paragraph("Reading detail: " + note)
    if rule.not_applicable_because:
        out += _paragraph("Variant: " + rule.not_applicable_because)
    for case in rule.cases:
        if reason is None or case.reason == reason:
            out += _paragraph(
                f"Case {case.name} ({pb.UncheckedCase.Reason.Name(case.reason)}): "
                + case.words
            )
            if case.HasField("needs"):
                out += _paragraph(
                    f"Case {case.name} needs, beyond the entry's needs below:"
                )
                for line in _needs(case.needs):
                    out += _paragraph("- " + line)
                if case.needs.scope:
                    out += _paragraph("- Scope: " + case.needs.scope)
    for line in _needs(rule.needs):
        out += _paragraph(line)
    if rule.exemptions:
        out += _paragraph("Exemption contexts: " + ", ".join(rule.exemptions) + ".")
    if rule.needs.scope:
        out += _paragraph("Scope: " + rule.needs.scope)
    if rule.needs.none_required_because:
        out += _paragraph(
            "No feature prerequisite: " + rule.needs.none_required_because
        )
    if rule.interpretation:
        out += _paragraph("Interpretation: " + rule.interpretation)
    if rule.upstream_bugs:
        out += _paragraph("Upstream findings: " + ", ".join(rule.upstream_bugs) + ".")
    return out


def render(data: pb.RuleLedger) -> str:
    """Render only ledger data; decide nothing about a caller's coverage."""
    guidelines = [rule for rule in data.rules if rule.kind == pb.guideline]
    rules = [rule for rule in data.rules if rule.kind != pb.guideline]
    counts = Counter(rule.coverage for rule in rules)
    out = (
        "<!--\n"
        "SPDX-FileCopyrightText: Lumiary AB\n"
        f"{_SOURCE_NOTICES[data.pdk]}"
        "Generated from this package's rule ledger.\n"
        "-->\n\n"
        f"# {data.pdk} rule coverage\n\n"
    )
    out += "| Coverage | Entries |\n|---|---:|\n"
    for coverage in COVERAGES:
        out += f"| {pb.Coverage.Name(coverage)} | {counts[coverage]} |\n"
    out += f"| Not yet read | {counts[pb.coverage_unspecified]} |\n\n"
    out += _paragraph(f"Inventory: {len(data.rules)} entries. {data.scope}")
    if guidelines:
        out += _paragraph(
            f"Of these, {len(rules)} are rules and {len(guidelines)} are guidelines. "
            "Guidelines have their own section below. Whether one gates a "
            "particular sign-off is the user's choice."
        )
    out += _paragraph(f"Manual: {data.manual}, {data.revision}.")
    directories = sorted({str(Path(rule.source.file).parent) for rule in data.rules})
    for directory in directories:
        out += _paragraph(f"Table directory in the manual: {directory}/.")
    out += _paragraph(
        "Coverage describes the configured decks together. Full means the "
        "reading found every case checked at the published figure or stricter; "
        "partial means some case or figure is missed; none means no check was "
        "identified. Not applicable is reserved for rules no GDS of this "
        "variant can break. A layer or device absent from one layout does "
        "not make its rules inapplicable to the variant."
    )
    out += _paragraph(
        "These verdicts come from reading sources. Resolving an output name "
        "does not prove that its code detects a violation or checks a whole "
        "rule. Entries with fixtures name them; those fixtures are tested "
        "separately. Followed up "
        "distinguishes readings investigated further; scopes left unconfirmed "
        "during review await follow-up. It is not fixture evidence. "
        "Needs list features that must all be present and groups from which "
        "at least one feature must be present; exemption contexts are separate. Users answer exceptions "
        "by rule in their own data and decide their own completeness."
    )
    out += _paragraph(
        "Counts below count entries with a case of each reason. An entry "
        "with several reasons appears under each, so these totals need not "
        "sum to the coverage counts. Repeated published IDs retain separate "
        "source-place keys. The manuals' full inventory is not checked yet."
    )
    out += "| Reason | Partial | None |\n|---|---:|---:|\n"
    for reason in REASONS:
        values = [
            sum(
                rule.coverage == coverage
                and any(case.reason == reason for case in rule.cases)
                for rule in rules
            )
            for coverage in (pb.partial, pb.none)
        ]
        out += (
            f"| {pb.UncheckedCase.Reason.Name(reason)} | {values[0]} | {values[1]} |\n"
        )
    out += "\n"
    for coverage in COVERAGES:
        out += f"## {pb.Coverage.Name(coverage)}\n\n"
        selected = [rule for rule in rules if rule.coverage == coverage]
        if not selected:
            out += "No entries.\n\n"
        if coverage in (pb.partial, pb.none):
            for reason in REASONS:
                group = [
                    r for r in selected if any(c.reason == reason for c in r.cases)
                ]
                if group:
                    out += f"### {pb.UncheckedCase.Reason.Name(reason)}\n\n"
                    for rule in group:
                        out += _entry(rule, reason).replace("### ", "#### ", 1)
        else:
            for rule in selected:
                out += _entry(rule)
    if guidelines:
        out += "## Guidelines\n\n"
        out += _paragraph(
            "These findings are advice rather than failures. A guideline can "
            "serve several purposes and therefore appear in several groups. "
            "Each entry states its coverage and the deck outputs that check it."
        )
        for purpose in range(pb.manufacturing_yield, pb.other_purpose + 1):
            group = [r for r in guidelines if purpose in r.purposes]
            out += f"### {pb.GuidelinePurpose.Name(purpose)} ({len(group)})\n\n"
            if not group:
                out += "No entries.\n\n"
            for rule in group:
                out += _entry(rule).replace("### ", "#### ", 1)
    out += "## Not yet read\n\n"
    selected = [rule for rule in data.rules if not rule.coverage]
    if not selected:
        out += _paragraph(
            "No unread entries are inventoried here. This does not claim "
            "that every table or prose rule has been read."
        )
    for section in sorted({rule.section for rule in selected}):
        out += f"### {section}\n\n"
        for rule in selected:
            if rule.section == section:
                out += _entry(rule).replace("### ", "#### ", 1)
    return out.rstrip() + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pdk", choices=PDKS)
    default_output_dir = "third_party/drc"
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
        / default_output_dir,
        help=f"directory containing the PDK subdirectories (default: {default_output_dir})",
    )
    args = parser.parse_args()
    for pdk in (args.pdk,) if args.pdk else PDKS:
        target = args.output_dir / pdk / "coverage.md"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(render(ledger(pdk)))


if __name__ == "__main__":
    main()
