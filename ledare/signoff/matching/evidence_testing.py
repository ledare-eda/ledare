# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a target's matching report and its matching evidence, two
projections of one measurement (report.rs's `Measurement`, evidence.rs),
say alike, for tests: the cell, the outcome and each group and rule that
both give, the report naming a group's members by its path and the
evidence by its module's names (matching_evidence.proto)."""

from __future__ import annotations

import re
import struct

from ledare.signoff.matching import matching_evidence_pb2, matching_report_pb2
from ledare.signoff.matching.matching_rules import group_name

# A digest of the evidence's provenance: SHA-256 in lowercase hex.
DIGEST = re.compile(r"[0-9a-f]{64}")

# The rules whose details name a cell's nets or drawings beside the
# group's members, which the report labels by the path of the placed cell
# whose names an inherited rule's detail uses (reuse.rs's `shown`).
NAMING = ("no_unrelated_conductors", "compact_placement", "equal_wiring")


def _names_others(measured: matching_evidence_pb2.MatchingRuleEvidence) -> bool:
    """Whether `measured`'s detail names the cell's nets or drawings
    (reuse.rs's `names_others`): no unrelated conductors' where it found
    any, by its value; the compactness's where it counted other devices, by
    its part `others`; and the same wiring's always."""
    if measured.rule == "no_unrelated_conductors":
        return measured.value != 0.0
    if measured.rule == "compact_placement":
        return any(
            part.name == "others" and part.int_value != 0 for part in measured.parts
        )
    return measured.rule in NAMING


def _bits(value: float) -> bytes:
    """A float's bits, so that NaN equals NaN and -0.0 doesn't equal 0.0."""
    return struct.pack("<d", value)


def differences(
    report: matching_report_pb2.MatchingReport,
    evidence: matching_evidence_pb2.MatchingEvidence,
) -> list[str]:
    """Where `evidence` says otherwise than `report` of what both give,
    each in words; none where they are of one measurement. Every rule's
    parts have names, each once; every group's `frame`, the cell whose axes
    its rules are measured along, is empty or holds the group; a rule whose
    `namespace` isn't empty is a placed block's own, of the cell at that
    path, which holds its group; and its report's detail is the evidence's
    labelled by that path where the rule names that cell's nets or
    drawings, and by the frame where the frame is turned a quarter in the
    report's cell and the rule names its axes, which the report alone
    knows (reuse.rs's `shown`)."""
    found: list[str] = []

    def differ(where: str, reported: object, given: object) -> None:
        if reported != given:
            found.append(
                f"{where}: {reported!r} in the report, {given!r} in the evidence"
            )

    differ("cell", report.cell, evidence.cell)
    differ("pdk", report.pdk, evidence.pdk)
    differ("error", report.error, evidence.error)
    outcome = (
        matching_evidence_pb2.MatchingEvidence.FAILED
        if report.error
        else matching_evidence_pb2.MatchingEvidence.MEASURED
    )
    differ("outcome", outcome, evidence.outcome)
    differ("groups", len(report.groups), len(evidence.groups))
    for reported, group in zip(report.groups, evidence.groups):
        name = group_name(group.path, list(group.members))
        differ(f"{name}'s name", reported.name, name)
        differ(f"{name}'s module", reported.module, group.module)
        differ(f"{name}'s level", reported.level, group.level)
        differ(f"{name}'s unchecked", reported.unchecked, group.unchecked)
        differ(
            f"{name}'s members",
            list(reported.members),
            [f"{group.path}/{m}" if group.path else m for m in group.members],
        )
        frame = group.frame
        if frame and not (group.path == frame or group.path.startswith(f"{frame}/")):
            found.append(f"{name}'s frame {frame!r} doesn't hold it")
        differ(f"{name}'s rules", len(reported.rules), len(group.rules))
        for rule, measured in zip(reported.rules, group.rules):
            where = f"{name}: {rule.rule}"
            for field in (
                "rule",
                "unit",
                "passed",
                "estimate",
                "inapplicable",
            ):
                differ(
                    f"{where}'s {field}", getattr(rule, field), getattr(measured, field)
                )
            for field in ("value", "limit"):
                differ(
                    f"{where}'s {field}",
                    _bits(getattr(rule, field)),
                    _bits(getattr(measured, field)),
                )
            differ(
                f"{where}'s crossings",
                [(c.drawing, _bits(c.percent)) for c in rule.crossings],
                [(c.drawing, _bits(c.percent)) for c in measured.crossings],
            )
            namespace = measured.namespace
            if namespace and not (
                group.path == namespace or group.path.startswith(f"{namespace}/")
            ):
                found.append(f"{where}'s namespace {namespace!r} doesn't hold it")
            shown = measured.detail
            if namespace and _names_others(measured):
                shown = f"{shown} (names of {namespace})"
            if frame and rule.detail == f"{shown} (axes of {frame})":
                shown = rule.detail
            differ(f"{where}'s detail", rule.detail, shown)
            names = [part.name for part in measured.parts]
            if "" in names or len(set(names)) != len(names):
                found.append(f"{where}'s parts aren't named each once: {names}")
            if any(not part.HasField("amount") for part in measured.parts):
                found.append(f"{where} has a part without an amount")
    return found
