# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Validate Ledare's answers to a package rule ledger."""

from __future__ import annotations

import hashlib
import re
from collections.abc import Sequence
from pathlib import Path

from ledare.layout import _core
from ledare.pdk import list_pb2, pdk_pb2
from ledare.pdk import rules_pb2 as ledare
from third_party.drc import rules_pb2 as drc

# Ledare's own checks that belong to no PDK's list of `ledare_check` targets:
# the four invariant checks blocks may list in exceptions (`drops`, `matching`,
# `postlayout`, `symmetry`), plus the three checks no block lists
# (`Layout.finish`, `lvs`, and `extraction`, which
# `ledare/layout/extraction_rules_test.py` holds to a rule).
_LEDARE_CHECK_KEYS: frozenset[str] = frozenset(
    {
        "Layout.finish",
        "drops",
        "extraction",
        "lvs",
        "matching",
        "postlayout",
        "symmetry",
    }
)


def inventory_ids(
    proposal: str, heading: str, groups: Sequence[ledare.InventoryGroup]
) -> set[str]:
    """Expand the rule cells of the published inventory under `heading`, a
    level-3 heading's title, to the next heading of that level or above
    outside fenced code, each of `groups` to its IDs and another to itself."""
    lines = proposal.splitlines()
    starts = [n for n, line in enumerate(lines) if line == "### " + heading]
    _require(
        len(starts) == 1,
        f"pdk_rules.md has {len(starts)} headings '### {heading}', not one",
    )
    section: list[str] = []
    fenced = False
    for line in lines[starts[0] + 1 :]:
        if line.startswith("```"):
            fenced = not fenced
        if not fenced and line.startswith(("# ", "## ", "### ")):
            break
        section.append(line)
    _require(not fenced, f"pdk_rules.md's ### {heading} ends in fenced code")
    named = {group.label_sha256: tuple(group.ids) for group in groups}
    _require(len(named) == len(groups), f"{heading}: a group's fingerprint repeats")
    result: set[str] = set()
    labels: set[str] = set()
    for line in section:
        if not line.startswith("| "):
            continue
        label = line.split("|", 2)[1].strip()
        if label in ("Rule", "Rules", "---") or set(label) == {"-"}:
            continue
        label_sha256 = hashlib.sha256(label.encode("utf-8")).hexdigest()
        labels.add(label_sha256)
        result.update(named.get(label_sha256, (label,)))
    _require(
        set(named) <= labels,
        f"groups name no cell of ### {heading}: "
        f"{sorted(ids for key, ids in named.items() if key not in labels)}",
    )
    return result


def check_keys(pdk_list: list_pb2.PdkList) -> set[str]:
    """Return the implemented check keys from `pdk_list` plus Ledare's own
    invariant checks (`_LEDARE_CHECK_KEYS`). Unimplemented and spec-held
    entries in `pdk_list` are excluded so a rules index cannot cite an
    unimplemented check as answering a rule."""
    return {
        entry.key for entry in pdk_list.checks if entry.WhichOneof("kind") == "tool"
    } | set(_LEDARE_CHECK_KEYS)


def _unimplemented_keys(pdk_list: list_pb2.PdkList) -> set[str]:
    return {
        entry.key
        for entry in pdk_list.checks
        if entry.WhichOneof("kind") == "unimplemented"
    }


def _require_check_key(
    key: str, label: str, checks: set[str], unimplemented: set[str]
) -> None:
    if key in unimplemented:
        raise ValueError(f"{label}: check key {key} is unimplemented in this PDK")
    _require(key in checks, f"{label}: unknown check key {key}")


def drawable_mos_classes(descriptor: pdk_pb2.Pdk) -> set[str]:
    """MOSFET classes that rows draw on `descriptor`, read from the single
    predicate shared with the rows' refusal (`tech::draws_mos_class_entry`)."""
    return set(_core.drawable_mos_classes(descriptor.SerializeToString()))


def drawable_classes(descriptor: pdk_pb2.Pdk, library_prefix: str) -> set[str]:
    """Class roles and PDK cells for classes Ledare can lay out, each also
    with the device library's prefix, `library_prefix`, where it has one
    (`RulesIndex.library_prefix`)."""
    mos_drawable = drawable_mos_classes(descriptor)
    mosfets = [item for item in descriptor.device_classes if item.name in mos_drawable]
    classes = {
        item.name
        for item in (
            *mosfets,
            *descriptor.resistor_classes,
            *descriptor.capacitor_classes,
            *descriptor.diode_classes,
        )
    }
    for item in mosfets:
        classes.update((item.nmos.cell, item.pmos.cell))
    classes.update(
        item.cell
        for item in (
            *descriptor.resistor_classes,
            *descriptor.capacitor_classes,
            *descriptor.diode_classes,
        )
    )
    if library_prefix:
        classes.update(library_prefix + name for name in tuple(classes))
    return classes


def _require(condition: object, message: str) -> None:
    if not condition:
        raise ValueError(message)


def _absent(
    absent: ledare.Absent,
    label: str,
    names: set[str],
    pairs: set[tuple[int, int]],
    classes: set[str],
    needs: drc.Needs | None,
    case_needs: drc.Needs | None = None,
) -> None:
    _require(absent.reason, f"{label}: absent needs a reason")
    _require(absent.layers or absent.classes, f"{label}: absent names no feature")
    sources = tuple(item for item in (needs, case_needs) if item is not None)
    required_layers = tuple(layer for item in sources for layer in item.layers)
    choice_groups = tuple(group for item in sources for group in item.any_of)
    choice_layers = tuple(layer for group in choice_groups for layer in group.layers)
    required_classes = {name for item in sources for name in item.device_classes}
    choice_classes = {name for group in choice_groups for name in group.device_classes}
    for layer in absent.layers:
        _require(layer.name, f"{label}: unnamed absent layer")
        if needs is not None:
            _require(
                any(
                    item.name.lower() == layer.name.lower()
                    and (item.layer, item.datatype)
                    == (layer.gds_layer, layer.gds_datatype)
                    for item in (*required_layers, *choice_layers)
                ),
                f"{label}: absent layer is not a need: {layer.name}",
            )
        _require(
            layer.name.lower() not in names
            and (layer.gds_layer, layer.gds_datatype) not in pairs,
            f"{label}: absent layer is drawable: {layer.name} "
            f"({layer.gds_layer}/{layer.gds_datatype})",
        )
    for name in absent.classes:
        if needs is not None:
            _require(
                name in required_classes or name in choice_classes,
                f"{label}: absent class is not a need: {name}",
            )
        _require(
            name and name not in classes, f"{label}: absent class is drawable: {name}"
        )
    if needs is not None:
        named_layers = {
            (layer.name.lower(), layer.gds_layer, layer.gds_datatype)
            for layer in absent.layers
        }
        named_classes = set(absent.classes)
        direct = any(
            (layer.name.lower(), layer.layer, layer.datatype) in named_layers
            for layer in required_layers
        ) or bool(named_classes & required_classes)
        complete_choice = any(
            all(
                (layer.name.lower(), layer.layer, layer.datatype) in named_layers
                for layer in group.layers
            )
            and all(name in named_classes for name in group.device_classes)
            and not group.areas
            for group in choice_groups
        )
        _require(
            direct or complete_choice,
            f"{label}: absent features do not explain inapplicability",
        )


def _applies(
    needs: drc.Needs,
    names: set[str],
    pairs: set[tuple[int, int]],
    classes: set[str],
) -> bool:
    """Use the descriptor's drawable features for strict ledger needs."""
    if any((layer.layer, layer.datatype) not in pairs for layer in needs.layers):
        return False
    if any(name not in classes for name in needs.device_classes):
        return False
    if any(
        ("areaid.ce" if area == "coreid" else area.lower()) not in names
        for area in needs.areas
        if area.startswith(("areaid.", "coreid"))
    ):
        return False
    return all(
        any((layer.layer, layer.datatype) in pairs for layer in group.layers)
        or any(name in classes for name in group.device_classes)
        or any(area.lower() in names for area in group.areas)
        for group in needs.any_of
    )


def _whole(
    whole: ledare.WholeAnswer,
    label: str,
    names: set[str],
    pairs: set[tuple[int, int]],
    classes: set[str],
    steps: set[str],
    needs: drc.Needs | None = None,
    case_needs: drc.Needs | None = None,
) -> None:
    kind = whole.WhichOneof("answer")
    _require(kind is not None, f"{label}: whole row has no answer")
    if kind == "absent":
        _absent(whole.absent, label, names, pairs, classes, needs, case_needs)
    else:
        _require(bool(getattr(whole, kind)), f"{label}: empty {kind} answer")
    if kind == "unchecked":
        # A whole answer cannot also record not_yet or later_steps.
        named = sorted(set(re.findall(r"\b[GD]\d+\b", whole.unchecked)) & steps)
        _require(
            not named,
            f"{label}: unchecked answer names step {', '.join(named)}; "
            "use not_yet or later_steps",
        )


def _reference(
    reference: ledare.Reference,
    label: str,
    checks: set[str],
    unimplemented: set[str],
    entries: dict[str, drc.RuleEntry],
    root: Path,
) -> None:
    kind = reference.WhichOneof("target")
    _require(kind is not None, f"{label}: empty reference")
    if kind == "check":
        _require_check_key(reference.check, label, checks, unimplemented)
    elif kind == "ledger_key":
        _require(
            reference.ledger_key in entries,
            f"{label}: unknown ledger key {reference.ledger_key}",
        )
    elif kind == "file":
        _require(
            (root / reference.file).is_file(), f"{label}: missing file {reference.file}"
        )
    elif kind == "heading":
        path = root / reference.heading.file
        _require(path.is_file(), f"{label}: missing file {reference.heading.file}")
        heading = reference.heading.title
        _require(
            bool(heading)
            and any(
                line.lstrip("# ").strip() == heading
                for line in path.read_text().splitlines()
            ),
            f"{label}: missing heading {heading}",
        )


def _rest_named(part: ledare.Part, entries: dict[str, drc.RuleEntry]) -> bool:
    """Whether a part held in part says where the rest of it is answered.

    The rest is a later step, which the proposals' waiting counts include;
    the ledger's open cases that a cited entry has, each answered by a row
    of its own; the chip's; or "No", with why it can't be done.
    """
    if part.later_steps:
        return True
    if re.search(r"\bNo(?=[:,]|$)", part.answer) or "the chip's" in part.answer:
        return True
    return any(
        ref.WhichOneof("target") == "ledger_key"
        and ref.ledger_key in entries
        and entries[ref.ledger_key].coverage not in (drc.full, drc.not_applicable)
        and bool(entries[ref.ledger_key].cases)
        for ref in part.refs
    )


def _parts(
    parts: ledare.FourParts,
    label: str,
    source: drc.RuleEntry | None,
    checks: set[str],
    steps: dict[str, ledare.RuleStep],
    entries: dict[str, drc.RuleEntry],
    root: Path,
    unimplemented: set[str] | None = None,
) -> None:
    unimplemented_keys = set() if unimplemented is None else unimplemented
    for name in ("intent", "technique", "check", "outcome"):
        _require(parts.HasField(name), f"{label}: missing {name} part")
        part = getattr(parts, name)
        _require(part.answer, f"{label}: empty {name} part")
        for reference in part.refs:
            _reference(
                reference, f"{label}/{name}", checks, unimplemented_keys, entries, root
            )
        for step in part.later_steps:
            _require(step in steps, f"{label}/{name}: unknown step {step}")
            if name == "check" and re.match(
                rf"^(?:G\d+|Not yet).*\b{re.escape(step)}\b", part.answer
            ):
                _require(
                    not steps[step].check_built,
                    f"{label}/check: {step} is built; the answer is stale",
                )
        _require(
            not re.search(
                r"(?:No|Not possible): .*PDK (?:gives|has) no figure", part.answer, re.I
            ),
            f"{label}/{name}: a missing PDK figure is not impossibility",
        )
        if re.search(r"\bHas in part\b", part.answer):
            _require(
                _rest_named(part, entries),
                f"{label}/{name}: a part answered in part names no step, "
                "ledger cases, the chip or reason for its rest",
            )
    if source is not None and source.coverage == drc.full:
        check = parts.check
        _require(
            not check.answer.startswith(("G", "Not yet")),
            f"{label}/check: package holds the source in full; answer is stale",
        )
    layout = root / "docs/layout_coverage.md"
    for title in re.findall(r'layout_coverage\.md, "([^"]+)"', parts.technique.answer):
        _require(layout.is_file(), f"{label}: layout coverage is missing")
        row = next(
            (
                line
                for line in layout.read_text().splitlines()
                if line.startswith("|") and line.split("|", 2)[1].strip() == title
            ),
            "",
        )
        _require(
            row and label in row, f"{label}: {title} does not link back to the rule"
        )


def ledger_key_sha256(key: str) -> str:
    """Cite a ledger key containing published text without repeating it."""
    return "sha256:" + hashlib.sha256(key.encode("utf-8")).hexdigest()


def _source_sha256(source: drc.RuleEntry | None, reference: str, root: Path) -> str:
    """Fingerprint the ledger's words and classification, or the cited line."""
    if source is not None:
        evidence = drc.RuleEntry(
            words=source.words,
            kind=source.kind,
            purpose_attributions=source.purpose_attributions,
        ).SerializeToString(deterministic=True)
    else:
        path, separator, line = reference.rpartition(":")
        _require(separator and line.isdigit(), f"unknown source {reference}")
        file = root / path
        _require(file.is_file(), f"missing source file {path}")
        lines = file.read_text(encoding="utf-8").splitlines()
        _require(0 < int(line) <= len(lines), f"source line moved: {reference}")
        evidence = lines[int(line) - 1].strip().encode("utf-8")
    return hashlib.sha256(evidence).hexdigest()


def validate(
    index: ledare.RulesIndex,
    ledger: drc.RuleLedger,
    descriptor: pdk_pb2.Pdk,
    steps_file: ledare.RulesSteps,
    pdk_list: list_pb2.PdkList,
    root: Path,
) -> None:
    """Require every unheld case to have Ledare's answer.

    A ``needs_annotations`` case remains unheld by the package: Ledare
    supplies no annotations to its decks. Package coverage is credited
    only for ``full`` entries; a partial entry's cases still need rows.
    """
    _require(
        index.pdk == ledger.pdk == descriptor.name == pdk_list.name,
        "index, ledger, descriptor and PDK list PDK differ",
    )
    entries = {rule.key: rule for rule in ledger.rules}
    _require(len(entries) == len(ledger.rules), "duplicate ledger source key")
    case_entries = entries | {
        ledger_key_sha256(key): entry for key, entry in entries.items()
    }
    steps = {step.id: step for step in steps_file.steps}
    _require(len(steps) == len(steps_file.steps), "duplicate step")
    step_ids = set(steps)
    for step in steps_file.steps:
        _require(step.id and step.work and step.owner, "incomplete step")
        for part in step.built_parts:
            _require(
                bool(part.work) and bool(re.fullmatch(r"[0-9a-f]{40}", part.commit)),
                f"{step.id}: built part needs work and a full commit SHA",
            )
    checks = check_keys(pdk_list)
    unimplemented = _unimplemented_keys(pdk_list)
    # What a block's GDS can hold: the layers that its layout draws, and
    # those that its own fill draws, the generator's squares and the marks
    # over its box (`Verification.fill`).
    fill = descriptor.verification.fill
    pairs = {
        (layer.gds.layer, layer.gds.datatype) for layer in descriptor.layout.layers
    } | {(item.gds.layer, item.gds.datatype) for item in (*fill.layers, *fill.marks)}
    names = {layer.name.lower() for layer in descriptor.layout.layers} | {
        mark.name.lower() for mark in fill.marks
    }
    classes = drawable_classes(descriptor, index.library_prefix)
    cases: set[tuple[str, str]] = set()
    guidance: set[str] = set()
    guidance_sources: set[str] = set()
    for row in index.rules:
        kind = row.WhichOneof("answer")
        _require(kind is not None, f"{row.id}: row has no answer")
        if kind == "ledger_case":
            case = row.ledger_case
            label = f"{case.key}/{case.name}"
            _require(case.key in case_entries, f"{label}: unknown ledger rule")
            rule = case_entries[case.key]
            _require(
                rule.coverage not in (drc.full, drc.not_applicable),
                f"{label}: package now holds this in full",
            )
            source_case = next(
                (item for item in rule.cases if item.name == case.name), None
            )
            _require(source_case is not None, f"{label}: unknown case")
            identity = (rule.key, case.name)
            _require(identity not in cases, f"{label}: duplicate answer")
            cases.add(identity)
            answer = case.WhichOneof("answer")
            _require(answer is not None, f"{label}: unanswered case")
            if answer == "has_check":
                _require_check_key(case.has_check, label, checks, unimplemented)
            elif answer == "not_yet":
                _require(case.not_yet in steps, f"{label}: unknown step {case.not_yet}")
                _require(
                    not steps[case.not_yet].check_built,
                    f"{label}: built check {case.not_yet} is stale",
                )
            else:
                _whole(
                    case.whole,
                    label,
                    names,
                    pairs,
                    classes,
                    step_ids,
                    rule.needs,
                    source_case.needs if source_case is not None else None,
                )
            continue
        label = row.id
        _require(label, "empty guidance ID")
        guidance.add(label)
        _require(row.source, f"{label}: missing source")
        source = entries.get(row.source)
        if source is not None:
            _require(
                row.source not in guidance_sources,
                f"{label}: duplicate guidance source {row.source}",
            )
            guidance_sources.add(row.source)
        if source is not None and source.id:
            _require(source.id == label, f"{label}: source ID is {source.id}")
        source_sha256 = _source_sha256(source, row.source, root)
        _require(
            row.source_sha256 == source_sha256,
            f"{label}: source evidence changed at {row.source}; "
            f"current fingerprint is {source_sha256}",
        )
        if kind == "parts":
            _parts(
                row.parts, label, source, checks, steps, entries, root, unimplemented
            )
            if "guideline deck" in row.parts.check.answer.lower():
                _require(
                    any(
                        ref.WhichOneof("target") == "ledger_key"
                        and entries[ref.ledger_key].kind == drc.guideline
                        and any(
                            deck.deck == "guidelines"
                            and deck.coverage in (drc.full, drc.partial)
                            for deck in entries[ref.ledger_key].decks
                        )
                        for ref in row.parts.check.refs
                    ),
                    f"{label}: guideline-deck claim lacks a coded guideline reference",
                )
        else:
            _whole(
                row.whole,
                label,
                names,
                pairs,
                classes,
                step_ids,
                source.needs if source is not None else None,
            )
        if source is not None and source.kind == drc.guideline:
            deck = next((d for d in source.decks if d.deck == "guidelines"), None)
            if deck is not None and deck.coverage in (drc.full, drc.partial):
                check_answer = (
                    row.parts.check.answer if kind == "parts" else str(row.whole)
                )
                _require(
                    "guideline deck" in check_answer.lower(),
                    f"{label}: coded guideline lacks guideline-deck answer",
                )
                if kind == "parts":
                    _require(
                        any(
                            ref.ledger_key == source.key for ref in row.parts.check.refs
                        ),
                        f"{label}: coded guideline lacks ledger reference",
                    )
    expected = inventory_ids(
        (root / "docs/proposals/done/pdk_rules.md").read_text(),
        index.inventory,
        index.groups,
    )
    # The IDs of the flagged entries that apply, each of which needs a row.
    flagged = {
        rule.id
        for rule in ledger.rules
        if rule.id
        and any(case.reason == drc.UncheckedCase.flagged for case in rule.cases)
        and _applies(rule.needs, names, pairs, classes)
    }
    rows: dict[str, str] = {}
    for item in index.flagged_rows:
        _require(
            item.ledger_id in flagged,
            f"{item.ledger_id}: no flagged ledger entry of this ID applies, "
            "so its flagged row is dead",
        )
        _require(
            item.row and item.row != item.ledger_id,
            f"{item.ledger_id}: a flagged row names another row",
        )
        _require(item.ledger_id not in rows, f"{item.ledger_id}: duplicate flagged row")
        rows[item.ledger_id] = item.row
    expected.update(rows.get(rule_id, rule_id) for rule_id in flagged)
    _require(
        expected <= guidance, f"missing guidance rows: {sorted(expected - guidance)}"
    )
    guideline_keys = {rule.key for rule in ledger.rules if rule.kind == drc.guideline}
    _require(
        guideline_keys <= guidance_sources,
        f"missing guideline sources: {sorted(guideline_keys - guidance_sources)}",
    )
    for rule in ledger.rules:
        if rule.coverage in (drc.full, drc.not_applicable):
            continue
        applies = _applies(rule.needs, names, pairs, classes)
        if applies:
            for case in rule.cases:
                _require(
                    (rule.key, case.name) in cases,
                    f"{rule.key}/{case.name}: no Ledare answer",
                )
