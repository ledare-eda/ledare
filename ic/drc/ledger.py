"""Validate the ledger's evidence, without judging a user's completeness."""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from ic.drc import decks_pb2, magic_rules
from ic.drc import rules_pb2 as pb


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
    for rule in data.rules:
        label = rule.key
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
            rule.needs.layers or rule.needs.areas or rule.needs.device_classes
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
                in range(pb.UncheckedCase.not_geometric, pb.UncheckedCase.not_coded + 1)
                and case.words,
                f"{label}/{case.name}: missing reason or words",
            )
        for layer in rule.needs.layers:
            _require(
                layer.name.strip()
                and layer.HasField("layer")
                and layer.HasField("datatype"),
                f"{label}: layer needs a PDK name and GDS pair",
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
