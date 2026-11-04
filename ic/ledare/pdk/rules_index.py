"""Validate Ledare's answers to a package rule ledger."""

from __future__ import annotations

import re
from pathlib import Path

from ic.drc import rules_pb2 as drc
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk import rules_pb2 as ledare

# Combined IDs in the proposal's inventory. Its other first-column cells
# name one row each; this small syntax map keeps the source table authoritative.
_GROUPS: dict[str, tuple[str, ...]] = {
    '10.6.2, "Matched pair layout guidelines"': ("10.6.2",),
    '11.0, "SCRIBE LINE & GUARD RING GUIDELINES (Except Guard Ring design rule check)"': (
        "11.0",
    ),
    '13.0, "RELIABILITY GUIDELINES (Except Latchup rules)"': ("13.0",),
    "CUP.4, CUP.7a-b": ("CUP.4", "CUP.7a-b"),
    "GR.9, GR.10": ("GR.9", "GR.10"),
    "LVESD.2, HVNESD.2, HVPESD.2": ("LVESD.2", "HVNESD.2", "HVPESD.2"),
    "DCF.2a, DCF.3, DCF.7a, DCF.7b, DCF.7c, DCF.7d, DCF.9, DCF.10": (
        "DCF.2a",
        "DCF.3",
        "DCF.7a",
        "DCF.7b",
        "DCF.7c",
        "DCF.7d",
        "DCF.9",
        "DCF.10",
    ),
    "DPF.2a, DPF.3, DPF.7, DPF.10": ("DPF.2a", "DPF.3", "DPF.7", "DPF.10"),
    "DM.2a, DM.9, DM.10": ("DM.2a", "DM.9", "DM.10"),
    "DMF.3a, DMF.3b": ("DMF.3a", "DMF.3b"),
    "DCF.8b, DCF.11b": ("DCF.8b", "DCF.11b"),
    "6.0 items 1 to 3": ("6.0 item 1", "6.0 item 2", "6.0 item 3"),
    "9.0, 9.1, 9.2, 9.3, 9.4": ("9.0", "9.1", "9.2", "9.3", "9.4"),
    "O.PL.5a, O.PL.5b, O.SB.5a, O.SB.12": ("O.PL.5a", "O.PL.5b", "O.SB.5a", "O.SB.12"),
    "MDN.10, MDN.13, MDN.16, MDP.13, MDP.14": (
        "MDN.10",
        "MDN.13",
        "MDN.16",
        "MDP.13",
        "MDP.14",
    ),
    "Y.DF.4d, Y.PL.6": ("Y.DF.4d", "Y.PL.6"),
    "LU.1, LU.2": ("LU.1", "LU.2"),
    "IO.0, IO.1, IO.2, IO.3, IO.4": ("IO.0", "IO.1", "IO.2", "IO.3", "IO.4"),
    "14.3.4 items 1 and 2": ("14.3.4 item 1", "14.3.4 item 2"),
    "14.4, 14.5": ("14.4", "14.5"),
    "14.6.2 items 1 to 3": ("14.6.2 item 1", "14.6.2 item 2", "14.6.2 item 3"),
    "denmos.9a, denmos.9b, depmos.9a, depmos.9b": (
        "denmos.9a",
        "denmos.9b",
        "depmos.9a",
        "depmos.9b",
    ),
    "vhvi.vhv.1, vhvi.vhv.2, vhvi.vhv.3, vhvi.vhv.4, vhvi.vhv.6": (
        "vhvi.vhv.1",
        "vhvi.vhv.2",
        "vhvi.vhv.3",
        "vhvi.vhv.4",
        "vhvi.vhv.6",
    ),
    'm1.X.1, m2.X.1, m3.X.1, m4.X.1 (rendered "m1.-" to "m4.-")': (
        "m1.X.1",
        "m2.X.1",
        "m3.X.1",
        "m4.X.1",
    ),
    "m1.pd.1, m2.pd.1, m3.pd.1, m4.pd.1": ("m1.pd.1", "m2.pd.1", "m3.pd.1", "m4.pd.1"),
    "m1.pd.2a to m4.pd.2b (8 rows, A)": tuple(
        f"m{i}.pd.2{s}" for i in range(1, 5) for s in ("a", "b")
    ),
    "POLYRCD, POLYRSPC": ("POLYRCD", "POLYRSPC"),
    "areaid.sf, areaid.sl (81:7), areaid.sr": ("areaid.sf", "areaid.sl", "areaid.sr"),
}

_FLAGGED_GUIDANCE = {
    ("gf180mcuD", "CO.6"): "CO.6iii",
    ("gf180mcuD", "Vn.3"): "Vn.3iii",
    ("gf180mcuD", "Vn.4"): "Vn.4iii",
    ("gf180mcuD", "Guideline"): "G.MIMTM",
}


def inventory_ids(proposal: str, pdk: str) -> set[str]:
    """Expand the published inventory's rule cells, including its groups."""
    start = "### GF180MCU" if pdk == "gf180mcuD" else "### SKY130"
    end = "### SKY130" if pdk == "gf180mcuD" else "### What the inventory comes to"
    section = proposal.split(start, 1)[1].split(end, 1)[0]
    result: set[str] = set()
    for line in section.splitlines():
        if not line.startswith("| "):
            continue
        label = line.split("|", 2)[1].strip()
        if label in ("Rule", "Rules", "---") or set(label) == {"-"}:
            continue
        result.update(_GROUPS.get(label, (label,)))
    return result


def check_keys(listing: str) -> set[str]:
    """Read the keys of CHECKS, not a second handwritten catalogue."""
    body = listing.split("\nCHECKS = {\n", 1)[1].split("\n}\n", 1)[0]
    return set(re.findall(r'^    "([a-z_]+)": struct\(', body, re.M)) | {
        "Layout.finish"
    }


def drawable_classes(descriptor: pdk_pb2.Pdk) -> set[str]:
    """Class roles and PDK cells for classes Ledare can lay out."""
    classes = {
        item.name
        for item in (
            *descriptor.device_classes,
            *descriptor.resistor_classes,
            *descriptor.capacitor_classes,
        )
    }
    for item in descriptor.device_classes:
        classes.update((item.nmos.cell, item.pmos.cell))
    classes.update(
        item.cell
        for item in (*descriptor.resistor_classes, *descriptor.capacitor_classes)
    )
    if descriptor.family == "gf180mcu":
        classes.update("gf180mcu_fd_pr__" + name for name in tuple(classes))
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
    entries: dict[str, drc.RuleEntry],
    root: Path,
) -> None:
    kind = reference.WhichOneof("target")
    _require(kind is not None, f"{label}: empty reference")
    if kind == "check":
        _require(
            reference.check in checks, f"{label}: unknown CHECKS key {reference.check}"
        )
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
) -> None:
    for name in ("intent", "technique", "check", "outcome"):
        _require(parts.HasField(name), f"{label}: missing {name} part")
        part = getattr(parts, name)
        _require(part.answer, f"{label}: empty {name} part")
        for reference in part.refs:
            _reference(reference, f"{label}/{name}", checks, entries, root)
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
    layout = root / "ic/ledare/docs/layout_coverage.md"
    for title in re.findall(r'layout_coverage\.md, "([^"]+)"', parts.technique.answer):
        _require(layout.is_file(), f"{label}: layout coverage is missing")
        row = next(
            (
                line
                for line in layout.read_text().splitlines()
                if line.startswith(f"| {title} |")
            ),
            "",
        )
        _require(
            row and label in row, f"{label}: {title} does not link back to the rule"
        )


def validate(
    index: ledare.RulesIndex,
    ledger: drc.RuleLedger,
    descriptor: pdk_pb2.Pdk,
    steps_file: ledare.RulesSteps,
    listing: str,
    root: Path,
) -> None:
    """Require every unheld case to have Ledare's answer.

    A ``needs_annotations`` case remains unheld by the package: Ledare
    supplies no annotations to its decks. Package coverage is credited
    only for ``full`` entries; a partial entry's cases still need rows.
    """
    _require(
        index.pdk == ledger.pdk == descriptor.name,
        "index, ledger and descriptor PDK differ",
    )
    entries = {rule.key: rule for rule in ledger.rules}
    _require(len(entries) == len(ledger.rules), "duplicate ledger source key")
    steps = {step.id: step for step in steps_file.steps}
    _require(len(steps) == len(steps_file.steps), "duplicate step")
    step_ids = set(steps)
    for step in steps_file.steps:
        _require(step.id and step.work and step.owner, "incomplete step")
        for part in step.built_parts:
            _require(
                bool(part.work) and bool(re.fullmatch(r"!\d+", part.mr)),
                f"{step.id}: built part lacks work or MR",
            )
    checks = check_keys(listing)
    pairs = {
        (layer.gds.layer, layer.gds.datatype) for layer in descriptor.layout.layers
    }
    names = {layer.name.lower() for layer in descriptor.layout.layers}
    classes = drawable_classes(descriptor)
    cases: set[tuple[str, str]] = set()
    guidance: set[str] = set()
    guidance_sources: set[str] = set()
    for row in index.rules:
        kind = row.WhichOneof("answer")
        _require(kind is not None, f"{row.id}: row has no answer")
        if kind == "ledger_case":
            case = row.ledger_case
            label = f"{case.key}/{case.name}"
            _require(case.key in entries, f"{label}: unknown ledger rule")
            rule = entries[case.key]
            _require(
                rule.coverage not in (drc.full, drc.not_applicable),
                f"{label}: package now holds this in full",
            )
            source_case = next(
                (item for item in rule.cases if item.name == case.name), None
            )
            _require(source_case is not None, f"{label}: unknown case")
            _require((case.key, case.name) not in cases, f"{label}: duplicate answer")
            cases.add((case.key, case.name))
            answer = case.WhichOneof("answer")
            _require(answer is not None, f"{label}: unanswered case")
            if answer == "has_check":
                _require(
                    case.has_check in checks,
                    f"{label}: unknown CHECKS key {case.has_check}",
                )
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
        _require(row.source and row.words, f"{label}: missing source or words")
        _require(row.source_quote, f"{label}: missing source quote")
        source = entries.get(row.source)
        if source is not None:
            _require(
                row.source not in guidance_sources,
                f"{label}: duplicate guidance source {row.source}",
            )
            guidance_sources.add(row.source)
        if source is None:
            path, separator, line = row.source.rpartition(":")
            _require(
                separator and line.isdigit(), f"{label}: unknown source {row.source}"
            )
            file = root / path
            _require(file.is_file(), f"{label}: missing source file {path}")
            _require(
                int(line) <= len(file.read_text().splitlines()),
                f"{label}: source line moved",
            )
            _require(
                row.source_quote in file.read_text().splitlines()[int(line) - 1],
                f"{label}: source quote changed",
            )
        elif source.id:
            _require(source.id == label, f"{label}: source ID is {source.id}")
            _require(
                row.source_quote == source.words,
                f"{label}: ledger source words changed",
            )
        else:
            _require(
                row.source_quote == source.words,
                f"{label}: ledger source words changed",
            )
        if kind == "parts":
            _parts(row.parts, label, source, checks, steps, entries, root)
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
        if source is None or source.kind != drc.guideline:
            _require(not row.purposes, f"{label}: purposes without guideline kind")
        else:
            _require(
                list(row.purposes) == list(source.purpose_attributions),
                f"{label}: guideline purposes differ from ledger",
            )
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
        (root / "ic/ledare/docs/proposals/pdk_rules.md").read_text(), index.pdk
    )
    for rule in ledger.rules:
        if any(case.reason == drc.UncheckedCase.flagged for case in rule.cases):
            applies = _applies(rule.needs, names, pairs, classes)
            if applies and rule.id:
                expected.add(_FLAGGED_GUIDANCE.get((index.pdk, rule.id), rule.id))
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
