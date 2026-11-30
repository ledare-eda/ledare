# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Validate the ledger's evidence, without judging a user's completeness."""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from third_party.drc import decks_pb2, magic_rules
from third_party.drc import rules_pb2 as pb


def _require(condition: object, why: str) -> None:
    if not condition:
        raise ValueError(why)


def _relative(path: str) -> bool:
    return bool(path) and not Path(path).is_absolute() and ".." not in Path(path).parts


def _validate_strings(message: Message, path: str) -> None:
    for field, value in message.ListFields():
        for index, item in enumerate(value if field.is_repeated else (value,)):
            location = f"{path}.{field.name}"
            if field.is_repeated:
                location += f"[{index}]"
            if field.type == FieldDescriptor.TYPE_MESSAGE:
                _validate_strings(item, location)
            elif field.type == FieldDescriptor.TYPE_STRING:
                _require(
                    item == item.strip(),
                    f"{location}: leading or trailing whitespace",
                )


def _feature_names(needs: pb.Needs) -> list[str]:
    return [
        *(layer.name for layer in needs.layers),
        *needs.areas,
        *needs.device_classes,
        *(layer.name for group in needs.any_of for layer in group.layers),
        *(name for group in needs.any_of for name in group.areas),
        *(name for group in needs.any_of for name in group.device_classes),
    ]


def _cites_name(words: str, name: str) -> bool:
    return bool(
        re.search(rf"(?<![\w.]){re.escape(name)}(?![\w.])", words, re.IGNORECASE)
    )


def _all_of_names(needs: pb.Needs) -> list[str]:
    return [
        *(layer.name for layer in needs.layers),
        *needs.areas,
        *needs.device_classes,
    ]


def _feature_spelling(name: str) -> str:
    # Manuals use both areaid.sc and areaid:sc; tagged markup is removed
    # before matching. These aliases name the same PDK feature in source
    # prose and in the ledger.
    parts = re.split(r"[.:]", name.casefold())
    spelling = r"[.:]".join(map(re.escape, parts))
    aliases = {
        "nwell": ("nwll",),
        "areaid.lw": ("lowvtid",),
        "diff": ("hdiff", "ndiff", "pdiff"),
        "tap": ("htap", "ntap", "ptap"),
    }
    other = aliases.get(name.casefold(), ())
    return "(?:" + "|".join((spelling, *map(re.escape, other))) + ")"


def _feature_pattern(name: str) -> str:
    return r"(?<![\w])" + _feature_spelling(name) + r"(?![\w])"


def _normal_words(words: str) -> str:
    return re.sub(r":drc_tag:`([^`]+)`", r"\1", words).casefold()


_GUIDELINE_WORDS = re.compile(r"guideline|recomm?e?n?d|is better than|prefer", re.I)


def validate_kind(rule: pb.RuleEntry) -> None:
    """Check manual recommendations against the entry's classification."""
    label = rule.key
    signalled = bool(
        _GUIDELINE_WORDS.search(rule.words)
        or any(_GUIDELINE_WORDS.search(flag) for flag in rule.flags)
        or "RR" in rule.flags
        or "NC" in rule.flags
        or "RC" in rule.flags
        or "**" in rule.flags
        or rule.id.startswith("G.")
    )
    if rule.kind == pb.guideline:
        _require(rule.purposes, f"{label}: guideline needs a purpose")
        _require(
            len(set(rule.purposes)) == len(rule.purposes)
            and all(
                purpose in range(pb.manufacturing_yield, pb.other_purpose + 1)
                for purpose in rule.purposes
            ),
            f"{label}: invalid or duplicate purpose",
        )
        _require(rule.purpose_words, f"{label}: guideline needs purpose words")
        _require(
            len(rule.purpose_attributions) == len(rule.purposes)
            and {item.purpose for item in rule.purpose_attributions}
            == set(rule.purposes),
            f"{label}: guideline needs one attribution per purpose",
        )
        for item in rule.purpose_attributions:
            _require(
                item.source in (pb.stated, pb.package_reading),
                f"{label}: purpose needs a source",
            )
            _require(
                (item.source == pb.package_reading) == bool(item.reason),
                f"{label}: package purpose needs a reason; stated purpose has no package reason",
            )
            _require(
                (item.source == pb.stated) == bool(item.manual_words)
                and (
                    not item.manual_words
                    or (
                        item.manual_words in rule.words
                        and item.manual_words in rule.purpose_words
                    )
                ),
                f"{label}: stated purpose needs an exact manual phrase",
            )
        _require(
            not rule.kind_override_because,
            f"{label}: guideline has a rule-kind override",
        )
    else:
        _require(rule.kind == pb.rule, f"{label}: invalid kind")
        _require(
            not rule.purposes
            and not rule.purpose_words
            and not rule.purpose_attributions,
            f"{label}: rule has guideline purpose",
        )
        _require(
            not signalled or len(rule.kind_override_because.split()) >= 6,
            f"{label}: guideline wording needs guideline kind or a reasoned override",
        )
        _require(
            signalled or not rule.kind_override_because,
            f"{label}: unneeded kind override",
        )


def needs_issues(rule: pb.RuleEntry) -> list[tuple[str, str]]:
    """Return conservative contradictions between a rule's needs and words."""
    issues: list[tuple[str, str]] = []
    names = _feature_names(rule.needs)
    words = _normal_words(rule.words)
    for name in names:
        pattern = _feature_pattern(name)
        if any(
            re.fullmatch(pattern, _normal_words(context))
            or re.search(
                r"\b(?:in|inside|outside|within)\s+" + pattern,
                _normal_words(context),
            )
            for context in rule.exemptions
        ):
            issues.append(("need_is_exemption", name))
        excluded = (
            r"\b(?:outside|excluding|except|exempt(?:ed)?|not)\s+"
            r"(?:(?:the|an?|in|inside|have|of|nwell)\s+){0,2}" + pattern
        )
        outside_second = r"\boutside\s+(?:the\s+)?[\w.:]+\s+(?:and|or|/)\s+" + pattern
        camel_not = r"not" + _feature_spelling(name) + r"(?![\w])"
        negative = [excluded, camel_not]
        second = re.search(outside_second, words)
        if second and not re.search(
            r"\bbetween\b", words[max(0, second.start() - 50) : second.start()]
        ):
            negative.append(outside_second)
        if "Topological_Truth_Table" in rule.key:
            negative.append(pattern + r"\s*=\s*0(?![\d.])")
        excluded_words = words
        found = False
        for expression in negative:
            if re.search(expression, excluded_words):
                found = True
                excluded_words = re.sub(expression, "", excluded_words)
        if found and not re.search(pattern, excluded_words):
            issues.append(("excluded_need", name))
    all_of = list(dict.fromkeys(_all_of_names(rule.needs)))
    used = {name.casefold() for name in all_of}
    for group in rule.needs.any_of:
        options = [
            *(layer.name for layer in group.layers),
            *group.areas,
            *group.device_classes,
        ]
        if len(options) == 1:
            issues.append(("singleton_option", options[0]))
        if len(options) != len(set(name.casefold() for name in options)):
            issues.append(("duplicate_option", ", ".join(options)))
        overlap = used & {name.casefold() for name in options}
        if overlap:
            issues.append(("duplicate_across_groups", ", ".join(sorted(overlap))))
        used.update(name.casefold() for name in options)
    separators = (
        ()
        if "Topological_Truth_Table" in rule.key
        else re.finditer(r"\bor\b|/|,", words)
    )
    for join in separators:
        # The feature names must be adjacent to the separator. A slash in a
        # unit or a comma between independent clauses is not enough.
        before = words[max(0, join.start() - 70) : join.start()]
        after = words[join.end() : join.end() + 70]
        left = [
            (match.end(), name)
            for name in all_of
            for match in re.finditer(_feature_pattern(name), before)
        ]
        right = [
            name
            for name in all_of
            if re.match(r"\s*\(?\s*" + _feature_pattern(name), after)
        ]
        if left and right:
            end, first = max(left)
            between = before[end:]
            if first != right[0] and re.fullmatch(r"[\s()\[\].:+-]*", between):
                issues.append(("all_of_alternative", f"{first}, {right[0]}"))
    families: dict[str, list[str]] = {}
    for name in all_of:
        family = re.fullmatch(r"(met|metal|via|cmm|cviam)(\d+)(.*)", name.casefold())
        if family:
            families.setdefault(family[1] + family[3], []).append(name)
    for members in families.values():
        if len(members) >= 3:
            issues.append(("all_of_alternative", ", ".join(members)))
        elif len(members) == 2:
            first, second = members
            for match in re.finditer(
                r"(?<!\w)(met|metal|via|cmm|cviam)(\d+)\s*[–-]\s*(\d+)",
                words,
            ):
                lo, hi = sorted((int(match[2]), int(match[3])))
                numbers = [re.search(r"\d+", name) for name in (first, second)]
                if all(
                    number is not None and lo <= int(number[0]) <= hi
                    for number in numbers
                ):
                    issues.append(("all_of_alternative", f"{first}, {second}"))
                    break
    if len(rule.needs.device_classes) > 1:
        issues.append(("all_of_alternative", ", ".join(rule.needs.device_classes)))
    # These source families state one of several device/geometry variants.
    # Their shorthand does not repeat the concrete layer alternatives.
    if {"nplus", "pplus"} <= {
        name.casefold() for name in all_of
    } and "lvesd" in rule.key.casefold():
        issues.append(("all_of_alternative", "Nplus, Pplus"))
    ubm = [name for name in all_of if name.casefold().startswith("ubm")]
    if len(ubm) >= 3:
        issues.append(("all_of_alternative", ", ".join(ubm)))
    if {"nwell", "dnwell"} <= {name.casefold() for name in all_of} and re.search(
        r"\(1\).*?\(2\)", words
    ):
        issues.append(("all_of_alternative", "Nwell, DNWELL"))
    if {"nwell", "lvpwell"} <= {name.casefold() for name in all_of} and re.search(
        r"for outside dnwell.*for inside dnwell", words
    ):
        issues.append(("all_of_alternative", "Nwell, LVPWELL"))
    return issues


def validate_entries(
    data: pb.RuleLedger, config: decks_pb2.Decks, unread: pb.NotYetRead
) -> None:
    """Require the fields each verdict needs and the explicit unread list."""
    _validate_strings(data, "ledger")
    _validate_strings(unread, "unread")
    _require(data.pdk == config.pdk, "ledger PDK differs from configuration")
    _require(data.manual and data.revision and data.scope, "missing manual provenance")
    configured = {deck.id for deck in config.decks}
    _require(len(unread.keys) == len(set(unread.keys)), "duplicate unread key")
    keys: set[str] = set()
    pending: set[str] = set()
    titles: dict[tuple[str, str], tuple[str, str]] = {}
    for rule in data.rules:
        label = rule.key
        validate_kind(rule)
        _require(label and label not in keys, f"duplicate or empty entry key: {label}")
        keys.add(label)
        _require(
            _relative(rule.source.file)
            and rule.source.place
            and rule.section
            and rule.words,
            f"{label}: missing source, section or words",
        )
        _require(
            rule.coverage in range(pb.coverage_unspecified, pb.not_applicable + 1),
            f"{label}: invalid coverage",
        )
        if not rule.coverage:
            pending.add(label)
            _require(
                not rule.decks and not rule.cases and not rule.HasField("reading"),
                f"{label}: unread entry has a verdict",
            )
            continue
        _require(
            rule.reading.confidence
            in (pb.Reading.high, pb.Reading.medium, pb.Reading.low),
            f"{label}: missing reading confidence",
        )
        features = bool(
            rule.needs.layers
            or rule.needs.areas
            or rule.needs.device_classes
            or rule.needs.any_of
        )
        no_features = bool(rule.needs.none_required_because.strip())
        _require(
            features != no_features,
            f"{label}: needs must name features or explain that none are required",
        )
        _require(
            all(name.strip() for name in rule.needs.areas)
            and all(name.strip() for name in rule.needs.device_classes),
            f"{label}: empty feature name",
        )
        for group in rule.needs.any_of:
            _require(
                bool(group.layers or group.areas or group.device_classes),
                f"{label}: empty any-of group",
            )
            _require(
                all(group.areas) and all(group.device_classes),
                f"{label}: empty any-of feature name",
            )
        for layer in (
            *rule.needs.layers,
            *(l for g in rule.needs.any_of for l in g.layers),
        ):
            _require(
                layer.name.strip()
                and layer.HasField("layer")
                and layer.HasField("datatype"),
                f"{label}: layer needs a PDK name and GDS pair",
            )
        if rule.needs_validation_override:
            _require(
                len(rule.needs_validation_override.split()) >= 6,
                f"{label}: needs validation override needs a reason",
            )
        issues = needs_issues(rule)
        for kind, detail in issues:
            if (
                kind
                in ("duplicate_option", "duplicate_across_groups", "singleton_option")
                or not rule.needs_validation_override
            ):
                _require(False, f"{label}: {kind}: {detail}")
        if rule.needs_validation_override:
            _require(
                bool(issues),
                f"{label}: unneeded needs validation override",
            )
        # Only an explicit exemption clause is safe to interpret
        # mechanically. Other relationships remain for the source reader.
        exempt_clause = rule.words.lower().split("the following are exempt", 1)
        if len(exempt_clause) == 2:
            clause = exempt_clause[1]
            for layer in (
                *rule.needs.layers,
                *(layer for group in rule.needs.any_of for layer in group.layers),
            ):
                _require(
                    not re.search(rf"\b{re.escape(layer.name.lower())}\b", clause),
                    f"{label}: exemption layer is listed as a need: {layer.name}",
                )
            for name in (
                *rule.needs.device_classes,
                *(name for group in rule.needs.any_of for name in group.device_classes),
            ):
                _require(
                    not re.search(rf"\b{re.escape(name.lower())}\b", clause),
                    f"{label}: exemption class is listed as a need: {name}",
                )
        _require(
            {deck.deck for deck in rule.decks} == configured
            and len(rule.decks) == len(configured),
            f"{label}: every configured deck needs a reading",
        )
        for deck in rule.decks:
            _require(
                deck.coverage in (pb.full, pb.partial, pb.none, pb.not_applicable),
                f"{label}/{deck.deck}: missing deck verdict",
            )
            if deck.coverage in (pb.full, pb.partial):
                _require(deck.outputs, f"{label}/{deck.deck}: missing outputs")
            # The report carries a guideline output's title and published ID
            # to its readers.
            guidelines = deck.deck == "guidelines"
            if guidelines and deck.outputs:
                _require(deck.title, f"{label}/{deck.deck}: outputs need a title")
            elif not guidelines:
                _require(
                    not deck.title,
                    f"{label}/{deck.deck}: only the guideline deck titles",
                )
            for output in deck.outputs:
                where = f"{label}/{deck.deck}: {output.name}"
                if guidelines:
                    _require(output.guideline, f"{where} needs its guideline ID")
                    _require(
                        output.name == output.guideline
                        or output.name.startswith(output.guideline + "_"),
                        f"{where} doesn't start with its guideline ID "
                        f"{output.guideline}",
                    )
                else:
                    _require(
                        not output.guideline,
                        f"{where}: only the guideline deck's outputs have an ID",
                    )
                named = titles.setdefault(
                    (deck.deck, output.name), (deck.title, output.guideline)
                )
                _require(
                    named[0] == deck.title,
                    f"{where} has another title in another entry: {named[0]!r}",
                )
                _require(
                    named[1] == output.guideline,
                    f"{where} has another guideline ID in another entry: {named[1]!r}",
                )
        if rule.coverage in (pb.full, pb.partial):
            _require(
                any(deck.outputs for deck in rule.decks), f"{label}: missing outputs"
            )
        if rule.coverage in (pb.partial, pb.none):
            _require(rule.cases, f"{label}: missing cases")
        else:
            _require(not rule.cases, f"{label}: full/inapplicable entry has cases")
        if rule.coverage == pb.not_applicable:
            _require(
                rule.not_applicable_because, f"{label}: missing variant explanation"
            )
        names: set[str] = set()
        for case in rule.cases:
            _require(
                re.fullmatch(r"[a-z][a-z0-9_]*", case.name) and case.name not in names,
                f"{label}: duplicate or invalid case name",
            )
            names.add(case.name)
            _require(
                case.reason
                in range(
                    pb.UncheckedCase.not_geometric,
                    pb.UncheckedCase.explicit_exemption + 1,
                )
                and case.words,
                f"{label}/{case.name}: missing reason or words",
            )
            if case.reason == pb.UncheckedCase.published_layout_rule:
                _require(
                    any(
                        output.name in case.words
                        for deck in rule.decks
                        for output in deck.outputs
                    ),
                    f"{label}/{case.name}: published layout rule needs a cited output",
                )
            if case.reason == pb.UncheckedCase.explicit_exemption:
                _require(
                    bool(re.search(r"\bexempt(?:s|ed|ion)?\b", case.words, re.I))
                    and any(
                        _cites_name(case.words, output.name)
                        for deck in rule.decks
                        for output in deck.outputs
                    )
                    and any(
                        _cites_name(case.words, name)
                        for name in _feature_names(case.needs)
                    ),
                    f"{label}/{case.name}: exemption needs a cited output and scope",
                )
            if case.HasField("needs"):
                needed = case.needs
                _require(
                    bool(
                        needed.layers
                        or needed.areas
                        or needed.device_classes
                        or needed.any_of
                    )
                    and not needed.none_required_because,
                    f"{label}/{case.name}: case needs must name features",
                )
                _require(
                    all(needed.areas)
                    and all(needed.device_classes)
                    and all(
                        (group.layers or group.areas or group.device_classes)
                        and all(group.areas)
                        and all(group.device_classes)
                        for group in needed.any_of
                    ),
                    f"{label}/{case.name}: empty case need",
                )
                for layer in (
                    *needed.layers,
                    *(layer for group in needed.any_of for layer in group.layers),
                ):
                    _require(
                        layer.name
                        and layer.HasField("layer")
                        and layer.HasField("datatype"),
                        f"{label}/{case.name}: case layer needs a name and GDS pair",
                    )
    _require(set(unread.keys) <= keys, "unread list has no entry")
    _require(pending == set(unread.keys), "unread list and unset coverage differ")


def _deck_root(deck: decks_pb2.Deck, pdk_root: Path, package_root: Path | None) -> Path:
    if deck.HasField("klayout_drc") and deck.klayout_drc.HasField("package_deck"):
        _require(package_root is not None, "own deck needs a package root")
        assert package_root is not None
        return package_root
    return pdk_root


def validate_pins(
    data: pb.RuleLedger,
    config: decks_pb2.Decks,
    root: Path,
    package_root: Path | None = None,
) -> dict[str, set[str]]:
    """Return pinned source paths per deck, rejecting config and file drift."""
    _require(
        [deck.configuration for deck in data.decks] == list(config.decks),
        "deck configuration differs from the one read",
    )
    pinned: dict[str, set[str]] = {}
    for deck in data.decks:
        source_root = _deck_root(deck.configuration, root, package_root)
        paths: set[str] = set()
        for file in deck.files:
            _require(
                _relative(file.path)
                and file.path.startswith(data.pdk + "/")
                and file.path not in paths,
                "invalid or duplicate pinned path",
            )
            paths.add(file.path)
            _require(
                hashlib.sha256((source_root / file.path).read_bytes()).hexdigest()
                == file.sha256,
                f"deck SHA-256 differs: {file.path}",
            )
        _require(paths, "deck has no pinned files")
        kind = deck.configuration.WhichOneof("runner")
        if kind == "klayout_drc":
            klayout = deck.configuration.klayout_drc
            main = klayout.package_deck or klayout.deck
            # Own sections and PDK Ruby helpers affect outputs and meaning.
            pattern = "*.drc" if klayout.HasField("package_deck") else "*.rb"
            dependencies = {
                str(path.relative_to(source_root))
                for path in (source_root / main).parent.rglob(pattern)
            }
            _require(dependencies <= paths, "unpinned deck dependency")
        else:
            setup = (
                deck.configuration.magic_drc.setup
                if kind == "magic_drc"
                else deck.configuration.magic_antenna.setup
            )
            main = setup.tech
        _require(main in paths, "main deck file is not pinned")
        pinned[deck.configuration.id] = paths
    return pinned


def validate_outputs(
    data: pb.RuleLedger,
    config: decks_pb2.Decks,
    root: Path,
    pinned: dict[str, set[str]],
    categories: dict[str, set[str]],
    package_root: Path | None = None,
) -> None:
    """Resolve exact runtime categories and active raw Magic messages."""
    configured = {deck.id: deck for deck in config.decks}
    active: dict[str, set[str]] = {}
    for deck in config.decks:
        if deck.HasField("magic_drc"):
            active[deck.id] = {
                line.partition('"')[2].split('"', 1)[0]
                for line in magic_rules.section(
                    root / deck.magic_drc.setup.tech, "drc", deck.magic_drc.style
                )
                if '"' in line
            }
    for rule in data.rules:
        for deck in rule.decks:
            for output in deck.outputs:
                label = f"{rule.key}/{deck.deck}/{output.name}"
                _require(output.file in pinned[deck.deck], f"{label}: unpinned source")
                source_root = _deck_root(configured[deck.deck], root, package_root)
                lines = (source_root / output.file).read_text().splitlines()
                end = output.end_line or output.line
                _require(
                    0 < output.line <= end <= len(lines),
                    f"{label}: invalid source line",
                )
                source = "\n".join(lines[output.line - 1 : end])
                if deck.deck in active:
                    _require(
                        output.name in active[deck.deck], f"{label}: inactive message"
                    )
                    _require(
                        source.partition('"')[2].split('"', 1)[0] == output.name,
                        f"{label}: message differs at source line",
                    )
                elif configured[deck.deck].HasField("klayout_drc"):
                    _require(
                        output.name in categories[deck.deck],
                        f"{label}: absent category",
                    )
                    declaration = re.search(
                        r"\.output\(\s*(['\"])(.*?)\1", source, re.DOTALL
                    )
                    _require(
                        declaration is not None, f"{label}: no output at source line"
                    )
                    assert declaration is not None
                    template = re.escape(declaration[2])
                    template = re.sub(r"\\\#\\\{.*?\\\}", r"[A-Za-z0-9_]+", template)
                    _require(
                        re.fullmatch(template, output.name),
                        f"{label}: category differs at source line",
                    )
                else:
                    _require(
                        output.name in categories[deck.deck], f"{label}: absent output"
                    )
