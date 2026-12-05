# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check SPDX notices and Bazel's effective metadata for the main repository."""

import argparse
import json
import re
import subprocess
import sys
from collections.abc import Mapping
from dataclasses import dataclass
from functools import cache
from pathlib import Path
from typing import Any

UNASSIGNED = "//LICENSES:unassigned"
NO_SOURCE = "//LICENSES:no_source"
_VERBATIM_LICENSES = "//third_party/licenses:verbatim_license_texts"
LICENSE_RULES = {"_license", "_license_kind"}

_ANNOTATION = re.compile(
    r"^\s*(?:<!--|//|/\*|\*|#|;|--)?\s*"
    r"SPDX-(FileCopyrightText|License-Identifier):\s*(.*?)\s*(?:-->|\*/)?\s*$"
)
_PATCH_START = re.compile(r"^(?:diff --git |--- |Index: )", re.MULTILINE)
_TOKEN = re.compile(r"[A-Za-z0-9.-]+|[()+]")
_HEADER_COMMENT = re.compile(r"\s*(?:<!--|//|/\*|\*|#|;|--)")
_COPYRIGHT = re.compile(r"^Copyright\b\s*(?:\([Cc]\)\s*)?", re.IGNORECASE)
_RIGHTS = re.compile(r"[,;. ]+all rights reserved\.?$", re.IGNORECASE)

# These attributes carry source files, generated inputs or forwarded targets.
_SOURCE_ATTRS = frozenset(
    (
        "src",
        "srcs",
        "hdrs",
        "textual_hdrs",
        "crate_root",
        "compile_data",
        "template",
        "templates",
        "proto",
        "protos",
        "input",
        "inputs",
        "data",
    )
)
_SOURCE_ATTRS_BY_RULE = {
    "alias": {"actual"},
    "directory_path": {"directory"},
    "drc_config": {
        "decks",
        "output_kinds",
        "own_decks",
        "package_root",
        "pdk_files",
        "pdk_root",
    },
    "js_binary": {"entry_point"},
    "klayout_binary": {"$launcher", "ruby_stdlib", "strmrun"},
    "native_binary": {"binary"},
    "native_test": {"test"},
    "ngspice_binary": {"$launcher", "code_models", "ngspice", "spinit"},
    "py_binary": {"main"},
    "py_proto_library": {"deps"},
    "py_test": {"main"},
    "rust_test": {"crate"},
}
_DEPENDENCY_ATTRS = {
    "$config_dependencies",
    "compatible_with",
    "deps",
    "exec_compatible_with",
    "exec_tools",
    "package_metadata",
    "restricted_to",
    "target_compatible_with",
    "toolchains",
    "tools",
    "visibility",
}
_DEPENDENCY_ATTRS_BY_RULE = {
    "_buffa_rust_source": {"$codegen"},
    # DRC inspects the GDS with the configured decks to produce a report.
    "_drc_check": {"$check", "config", "gds"},
    "binary_proto": {"$binary_proto_compiler"},
    "config_setting": {"constraint_values", "flag_values"},
    "genquery": {"scope"},
    "markdown_links": {"$checker"},
    "native_clippy": {"crate"},
    "pdk_files_test": {"target_under_test"},
    "proto_lang_toolchain": {"runtime"},
    "test_suite": {"tests"},
    "textproto_headers": {"$checker"},
    "toolchain": {"toolchain", "target_settings"},
    "top_test": {"target_under_test"},
}
# These executables are invoked as tools from runfiles.
_DATA_TOOLS = {
    "//third_party/drc:check",
    "//third_party/klayout:strmrun",
    "//third_party/ngspice:ngspice",
}
_LABEL_TYPES = {
    "LABEL",
    "LABEL_LIST",
    "LABEL_DICT_UNARY",
    "LABEL_KEYED_STRING_DICT",
    "LABEL_LIST_DICT",
}


@dataclass(frozen=True)
class Notice:
    # Each alternative is a set of conjunctive terms. Retain OR and WITH
    # through parsing, even when rules_license cannot express them.
    alternatives: frozenset[frozenset[str]]
    owners: frozenset[str]


def first_party_license(path: str, defaults: Mapping[str, str]) -> str | None:
    top, _, _ = path.partition("/")
    if top == "third_party":
        return None
    return defaults.get(top, defaults.get(""))


def normalize_owner(value: str) -> str:
    return " ".join(_RIGHTS.sub("", _COPYRIGHT.sub("", value)).rstrip(".").split())


def exempt_file(path: str, verbatim_texts: set[str]) -> bool:
    file = Path(path)
    return path in verbatim_texts or (
        file.is_relative_to("third_party/rust")
        and file.name in {"Cargo.lock", "Cargo.Bazel.lock"}
    )


def spdx_expression(
    expression: str, license_ids: set[str], exception_ids: set[str]
) -> frozenset[frozenset[str]]:
    """Parse SPDX's AND/OR precedence and retain WITH as a single term."""
    matches = list(_TOKEN.finditer(expression))
    if "".join(match[0] for match in matches) != re.sub(r"\s+", "", expression):
        raise ValueError(f"invalid SPDX expression {expression!r}")
    operators = {"and": "AND", "or": "OR", "with": "WITH"}
    tokens = [operators.get(match[0], match[0]) for match in matches]
    canonical_ids = {identifier.lower(): identifier for identifier in license_ids}

    position = 0

    def take(expected: str | None = None) -> str:
        nonlocal position
        if position == len(tokens) or (
            expected is not None and tokens[position] != expected
        ):
            raise ValueError(f"invalid SPDX expression {expression!r}")
        position += 1
        return tokens[position - 1]

    def consume(token: str) -> bool:
        if position < len(tokens) and tokens[position] == token:
            if token in {"AND", "OR", "WITH"}:
                separated_before = position > 0 and (
                    matches[position - 1].end() < matches[position].start()
                    or (token != "WITH" and tokens[position - 1] == ")")
                )
                separated_after = position + 1 < len(tokens) and (
                    matches[position].end() < matches[position + 1].start()
                    or (token != "WITH" and tokens[position + 1] == "(")
                )
                if not (separated_before and separated_after):
                    raise ValueError(
                        f"invalid spacing around {token} in {expression!r}"
                    )
            take()
            return True
        return False

    def atom() -> set[frozenset[str]]:
        if consume("("):
            result = disjunction()
            take(")")
            return result
        raw = take()
        identifier = canonical_ids.get(raw.lower())
        if identifier is None:
            raise ValueError(f"unknown SPDX identifier {raw!r}")
        if not identifier.startswith("LicenseRef-"):
            if consume("+"):
                if matches[position - 2].end() != matches[position - 1].start():
                    raise ValueError(f"invalid spacing before '+' in {expression!r}")
                identifier += "+"
        if consume("WITH"):
            raw_exception = take()
            exception = next(
                (
                    name
                    for name in exception_ids
                    if name.lower() == raw_exception.lower()
                ),
                None,
            )
            if exception is None:
                raise ValueError(f"unknown SPDX exception {raw_exception!r}")
            identifier += " WITH " + exception
        return {frozenset({identifier})}

    def conjunction() -> set[frozenset[str]]:
        result = atom()
        while consume("AND"):
            rhs = atom()
            if len(result) * len(rhs) > 1024:
                raise ValueError("too many alternatives in SPDX expression")
            result = {lhs | alternative for lhs in result for alternative in rhs}
        return result

    def disjunction() -> set[frozenset[str]]:
        result = conjunction()
        while consume("OR"):
            result.update(conjunction())
        return result

    alternatives = disjunction()
    if position != len(tokens):
        raise ValueError(f"invalid SPDX expression {expression!r}")
    return frozenset(alternatives)


def read_notice(
    path: str, text: str, license_ids: set[str], exception_ids: set[str]
) -> Notice:
    patch = path.endswith(".patch")
    if patch:
        # Notices quoted in the patch body belong to the upstream files.
        text = _PATCH_START.split(text, maxsplit=1)[0]
    fields: dict[str, list[str]] = {"FileCopyrightText": [], "License-Identifier": []}
    block_comment = False
    for line in text.splitlines():
        line = line.lstrip()
        if line.startswith(("<!--", "/*")):
            block_comment = True
        if line and not (patch or block_comment or _HEADER_COMMENT.match(line)):
            break
        match = _ANNOTATION.fullmatch(line)
        if match:
            fields[match[1]].append(match[2])
        if line.endswith(("-->", "*/")):
            block_comment = False
    owners = frozenset(normalize_owner(owner) for owner in fields["FileCopyrightText"])
    if not owners or "" in owners:
        raise ValueError("missing or empty SPDX-FileCopyrightText")
    identifiers = fields["License-Identifier"]
    if len(identifiers) != 1:
        raise ValueError("expected one SPDX-License-Identifier")
    return Notice(spdx_expression(identifiers[0], license_ids, exception_ids), owners)


@dataclass
class Rule:
    kind: str
    attributes: dict[str, Any]
    outputs: tuple[str, ...]

    def label_attributes(self) -> tuple[str, ...]:
        return tuple(
            name
            for name, value in self.attributes.items()
            if value.get("selectorList", value).get("type") in _LABEL_TYPES
        )

    def labels(self, attribute: str) -> tuple[str, ...]:
        value = self.attributes.get(attribute, {})
        kind = value.get("selectorList", value).get("type")
        if value.get("type") == "SELECTOR_LIST":
            entries = (
                entry
                for selector in value["selectorList"]["elements"]
                for entry in selector["entries"]
            )
        else:
            entries = iter((value,))
        if kind == "LABEL_KEYED_STRING_DICT":
            return tuple(
                pair["key"]
                for entry in entries
                for pair in entry.get("labelKeyedStringDictValue", ())
            )
        if kind == "LABEL_DICT_UNARY":
            return tuple(
                pair["value"]
                for entry in entries
                for pair in entry.get("labelDictUnaryValue", ())
            )
        if kind == "LABEL_LIST_DICT":
            return tuple(
                label
                for entry in entries
                for pair in entry.get("stringListDictValue", ())
                for label in pair["value"]
            )
        return tuple(
            label
            for entry in entries
            for label in entry.get("stringListValue", (entry.get("stringValue", ""),))
            if label
        )

    def metadata(self) -> tuple[str, ...]:
        self.require_unconditional("package_metadata")
        return self.labels("package_metadata")

    def require_unconditional(self, *attributes: str) -> None:
        for attribute in attributes:
            if self.attributes.get(attribute, {}).get("type") == "SELECTOR_LIST":
                raise ValueError(f"{attribute} must have one unconditional value")

    def string(self, attribute: str) -> str:
        return self.attributes.get(attribute, {}).get("stringValue", "")


def load_rules(queries: list[Path]) -> dict[str, Rule]:
    rules = {}
    for path in queries:
        with path.open() as query:
            for line in query:
                target = json.loads(line)
                if target["type"] == "PACKAGE_GROUP":
                    continue
                raw = target["rule"]
                rules[raw["name"]] = Rule(
                    raw["ruleClass"],
                    {
                        attr["name"]: attr
                        for attr in raw["attribute"]
                        if attr["name"]
                        in {"copyright_notice", "package_metadata", "tags"}
                        or attr.get("selectorList", attr)["type"] in _LABEL_TYPES
                    },
                    tuple(raw.get("ruleOutput", ())),
                )
    return rules


def label_path(label: str) -> str:
    if not label.startswith("//"):
        return ""
    package, _, name = label[2:].partition(":")
    return f"{package}/{name}" if package else name


def declaration(
    label: str,
    rules: dict[str, Rule],
    license_ids: set[str],
    paths: set[str] | None = None,
) -> tuple[frozenset[str], frozenset[str]]:
    rule = rules.get(label)
    if rule is None or rule.kind != "_license":
        raise ValueError(f"{label} is not a repository rules_license license")
    rule.require_unconditional("copyright_notice", "license_kinds", "license_text")
    terms = set()
    texts = rule.labels("license_text")
    if len(texts) != 1:
        raise ValueError(f"{label} must name its license text")
    text = texts[0]
    if paths is not None and text.startswith("//") and label_path(text) not in paths:
        if text not in rules and not any(
            text in rule.outputs for rule in rules.values()
        ):
            raise ValueError(f"{label} points to a missing license text {text}")
    for kind in rule.labels("license_kinds"):
        package, _, term = kind.partition(":")
        if package == "@@rules_license+//licenses/spdx" and term in license_ids:
            terms.add(term)
        elif (
            rules.get(kind) is not None
            and rules[kind].kind == "_license_kind"
            and term.startswith("LicenseRef-")
            and rules[kind].labels("canonical_text") == texts
        ):
            terms.add(term)
        else:
            raise ValueError(f"{label} uses unknown SPDX license kind {kind}")
    notice = rule.string("copyright_notice")
    owners = (
        frozenset(
            normalize_owner(part)
            for part in re.split(r"\n|(?<=\.) (?=Copyright )", notice)
        )
        if notice
        else frozenset()
    )
    if not terms or "" in owners:
        raise ValueError(f"{label} must declare a license kind and any known holders")
    return frozenset(terms), owners


def custom_license_ids(
    rules: dict[str, Rule], paths: set[str], errors: list[str]
) -> set[str]:
    texts_by_id: dict[str, tuple[str, str]] = {}
    for label, rule in rules.items():
        term = label.rpartition(":")[2]
        if rule.kind != "_license_kind" or not term.startswith("LicenseRef-"):
            continue
        try:
            rule.require_unconditional("canonical_text")
            texts = rule.labels("canonical_text")
            if len(texts) != 1 or label_path(texts[0]) not in paths:
                raise ValueError("missing checked-in canonical license text")
            existing = texts_by_id.setdefault(term.lower(), (term, texts[0]))
            if existing[1] != texts[0]:
                raise ValueError(
                    f"conflicting canonical license texts {existing[1]} and {texts[0]}"
                )
        except ValueError as err:
            errors.append(f"{label}: {err}")
    return {term for term, _ in texts_by_id.values()}


class SourceNotices:
    """Find local source contributions without traversing ordinary dependencies."""

    def __init__(
        self,
        rules: dict[str, Rule],
        notices: Mapping[str, Notice | None],
        paths: set[str] | None = None,
        defaults: Mapping[str, str] | None = None,
        first_party_notices: Mapping[str, Notice] | None = None,
    ) -> None:
        self.rules = rules
        self.notices = notices
        self.paths = paths
        self.defaults = defaults or {}
        self.first_party_notices = first_party_notices or {}
        self.producers = {
            output: label for label, rule in rules.items() for output in rule.outputs
        }

    def file(self, label: str) -> Notice | None:
        path = label_path(label)
        if path in self.notices:
            return self.notices[path]
        if (
            self.paths
            and path in self.paths
            and (license_label := first_party_license(path, self.defaults))
        ):
            return self.first_party_notices.get(license_label)
        return None

    @cache
    def contributed(self, label: str) -> dict[str, Notice]:
        rule = self.rules[label]
        source_attrs = _SOURCE_ATTRS | _SOURCE_ATTRS_BY_RULE.get(rule.kind, set())
        dependencies = _DEPENDENCY_ATTRS | _DEPENDENCY_ATTRS_BY_RULE.get(
            rule.kind, set()
        )
        sources = {}
        for attr in rule.label_attributes():
            if attr in dependencies and attr not in source_attrs:
                continue
            for input_label in rule.labels(attr):
                if not input_label.startswith("//"):
                    continue
                if attr not in source_attrs:
                    raise ValueError(
                        f"{label} ({rule.kind}): classify local label attribute "
                        f"{attr!r} in the license source policy ({input_label})"
                    )
                if attr == "data" and input_label in _DATA_TOOLS:
                    continue
                producer = self.producers.get(input_label, input_label)
                if producer in self.rules:
                    sources.update(self.contributed(producer))
                elif (notice := self.file(input_label)) is not None:
                    sources[input_label] = notice
        return sources


def _is_external_alias(label: str, rules: Mapping[str, Rule]) -> bool:
    seen: set[str] = set()
    pending = [label]
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        rule = rules.get(current)
        if rule is None or rule.kind != "alias":
            continue
        for target in rule.labels("actual"):
            if target.startswith("@"):
                return True
            if target in rules:
                pending.append(target)
    return False


def check_rule(
    label: str, rules: dict[str, Rule], sources: SourceNotices, license_ids: set[str]
) -> None:
    rule = rules[label]
    metadata = rule.metadata()
    if rule.kind in LICENSE_RULES or label in {UNASSIGNED, NO_SOURCE}:
        if metadata:
            raise ValueError(
                "license declarations and markers must clear their metadata"
            )
        if rule.kind == "_license":
            declaration(label, rules, license_ids, sources.paths)
        return
    expected = first_party_license(label_path(label), sources.defaults)
    if expected:
        if (
            rule.kind == "alias"
            and label_path(label).startswith("pdks/")
            and _is_external_alias(label, rules)
        ):
            if metadata != (NO_SOURCE,):
                raise ValueError(
                    "external alias in pdks/ must not claim first-party license "
                    f'metadata: expected package_metadata = ["{NO_SOURCE}"], '
                    f"found {list(metadata)}"
                )
            return
        if metadata != (expected,):
            raise ValueError(
                f'expected package_metadata = ["{expected}"], found {list(metadata)}'
            )
        return
    if not metadata or UNASSIGNED in metadata or len(metadata) != len(set(metadata)):
        raise ValueError(f"missing or ambiguous package_metadata: {list(metadata)}")
    files = sources.contributed(label)
    if not files:
        if metadata != (NO_SOURCE,):
            raise ValueError(f"no contributed source: use {NO_SOURCE}")
        return
    if any(len(notice.alternatives) != 1 for notice in files.values()):
        raise ValueError(
            "disjunctive source license requires review of its Bazel representation"
        )

    licenses = [
        declaration(item, rules, license_ids, sources.paths) for item in metadata
    ]
    declared_terms = set().union(*(terms for terms, _ in licenses))
    declared_owners = set().union(*(owners for _, owners in licenses))

    expected_terms = set()
    expected_owners = set()
    # A single-term notice establishes which term covers its holders. A mixed
    # file notice lists terms and holders independently.
    allowed_pairs = set()
    required_pairs = set()
    for notice in files.values():
        terms = next(iter(notice.alternatives))
        expected_terms.update(terms)
        expected_owners.update(notice.owners)
        pairs = {(term, owner) for term in terms for owner in notice.owners}
        allowed_pairs.update(pairs)
        if len(terms) == 1:
            required_pairs.update(pairs)
    declared_pairs = {
        (term, owner)
        for terms, owners in licenses
        for term in terms
        for owner in owners
    }
    if (
        declared_terms != expected_terms
        or declared_owners != expected_owners
        or declared_pairs - allowed_pairs
        or required_pairs - declared_pairs
    ):
        examples = ", ".join(sorted(files)[:5])
        more = f" and {len(files) - 5} more source files" if len(files) > 5 else ""
        raise ValueError(
            f"metadata disagrees with {examples}{more}\n"
            f"  notices: {sorted(expected_terms)}, holders {sorted(expected_owners)}\n"
            f"  Bazel: {sorted(declared_terms)}, holders {sorted(declared_owners)}\n"
            f"  missing holder/license pairs: {sorted(required_pairs - declared_pairs)}\n"
            f"  unsupported holder/license pairs: {sorted(declared_pairs - allowed_pairs)}"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, fromfile_prefix_chars="@")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--build-checker", required=True)
    parser.add_argument("--source-root", required=True, type=Path)
    parser.add_argument("--license-ids", required=True, type=Path)
    parser.add_argument("--exception-ids", required=True, type=Path)
    parser.add_argument("--source", required=True, action="append", type=Path)
    parser.add_argument("--query", required=True, action="append", type=Path)
    parser.add_argument("--first-party", required=True, action="append")
    parser.add_argument("--copyright-holder", required=True)
    parser.add_argument("--path", required=True, action="append")
    args = parser.parse_args()
    license_ids = {
        entry["licenseId"]
        for entry in json.loads(args.license_ids.read_text())["licenses"]
    }
    exception_ids = {
        entry["licenseExceptionId"]
        for entry in json.loads(args.exception_ids.read_text())["exceptions"]
    }
    paths = set(args.path)
    rules = load_rules(args.query)
    errors = []
    notice_ids = license_ids | custom_license_ids(rules, paths, errors)

    defaults = {}
    first_party_notices = {}
    for entry in args.first_party:
        directory, _, term = entry.partition("=")
        label = "//LICENSES:" + term.lower().replace("-", "_").replace(".", "_")
        defaults[directory] = label
        try:
            terms, owners = declaration(label, rules, license_ids, paths)
        except ValueError as err:
            errors.append(str(err))
            continue
        if terms != {term} or owners != {args.copyright_holder}:
            errors.append(
                f"{label}: expected {term} and {args.copyright_holder} from the SPDX policy"
            )
        first_party_notices[label] = Notice(frozenset({terms}), owners)

    verbatim_texts = {
        label_path(label) for label in rules[_VERBATIM_LICENSES].labels("srcs")
    }
    notices: dict[str, Notice | None] = {}
    builds = []
    for source in args.source:
        path = str(source.relative_to(args.source_root)).removesuffix(".source")
        if Path(path).name in {"BUILD", "BUILD.bazel"}:
            builds.extend([str(source), first_party_license(path, defaults) or "-"])
        if not path.startswith("third_party/") or exempt_file(path, verbatim_texts):
            continue
        try:
            notices[path] = read_notice(
                path, source.read_text(encoding="utf-8"), notice_ids, exception_ids
            )
        except ValueError as err:
            notices[path] = None
            errors.append(f"{path}: {err}")

    result = subprocess.run([args.build_checker, *builds], check=False)
    sources = SourceNotices(rules, notices, paths, defaults, first_party_notices)
    for label in sorted(rules):
        try:
            check_rule(label, rules, sources, license_ids)
        except ValueError as err:
            errors.append(f"{label}: {err}")
    for error in errors:
        print(error, file=sys.stderr)
    if errors or result.returncode:
        return 1
    args.out.write_text(
        f"Checked {len(rules)} rules and {len(notices)} third-party notices.\n"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
