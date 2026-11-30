# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Parse SkyWater's periphery rows and exact error names from its source."""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

from third_party.drc.source_rows import CsvRecord, csv_records


@dataclass(frozen=True)
class PublishedRule:
    key: str
    file: str
    record: CsvRecord
    identifier: str


def source_files(root: Path) -> set[str]:
    files = list((root / "docs/rules").rglob("*.csv"))
    files += list((root / "docs/rules").rglob("*.rst"))
    files += list((root / "docs/contents").rglob("*.rst"))
    files += [root / "docs/known_issues.rst", root / "docs/verification.rst"]
    return {str(path.relative_to(root)) for path in files}


def periphery_rules(root: Path) -> list[PublishedRule]:
    rules: list[PublishedRule] = []
    for path in sorted((root / "docs/rules/periphery").glob("p*.csv")):
        if path.name == "periphery.csv":
            continue  # Generated combined rendering of the split source tables.
        source = str(path.relative_to(root))
        for record in csv_records(path)[1:]:
            if not record.cells or not record.cells[0].strip():
                continue
            identifier = record.cells[0].strip().strip("()")
            rules.append(
                PublishedRule(
                    f"{path.name}:{record.number}", source, record, identifier
                )
            )
    return rules


def additional_error_names(
    root: Path, periphery: list[PublishedRule]
) -> list[PublishedRule]:
    """Return errors.csv names with no periphery-table ID of the same spelling."""
    ids = {rule.identifier for rule in periphery}
    path = root / "docs/rules/errors.csv"
    source = str(path.relative_to(root))
    rules: dict[str, PublishedRule] = {}
    for record in csv_records(path)[1:]:
        if len(record.cells) < 2:
            continue
        name = record.cells[1].strip()
        if name and name not in ids:
            rules.setdefault(
                name, PublishedRule(f"errors.csv:{name}", source, record, name)
            )
    return list(rules.values())


def supplemental_csv_key(file: str, record: CsvRecord) -> str:
    """Key a rule-bearing assumptions, antenna, RCX, layer or WLCSP row."""
    key = f"{file}:CSV record {record.number}"
    if file.startswith("docs/rules/rcx/"):
        key += f" {record.cells[0].strip()}"
    return key


def _description(text: str) -> str:
    """Ignore split-table cell bars and escaped line breaks in descriptions."""
    return (
        re.sub(r"\s+", " ", text.replace("\\n", " ").replace("|", " "))
        .strip()
        .casefold()
        .strip(" -.;")
    )


def combined_periphery_comparison(
    root: Path, periphery: list[PublishedRule]
) -> tuple[list[CsvRecord], set[int]]:
    """Separate distinct combined rows from rule rows in the split CSVs."""
    split = [
        _description(rule.record.cells[1])
        for rule in periphery
        if len(rule.record.cells) > 1 and _description(rule.record.cells[1])
    ]
    combined = csv_records(root / "docs/rules/periphery/periphery.csv")
    distinct: list[CsvRecord] = []
    repeated: set[int] = set()
    for record in combined:
        if len(record.cells) < 2 or not (description := _description(record.cells[1])):
            continue
        if any(description in item for item in split):
            repeated.add(record.number)
        else:
            distinct.append(record)
    return distinct, repeated


_PROSE = re.compile(
    r"\b(?:must|shall|should|recommended?|avoid|forbidden|prohibited|"
    r"required|cannot|not allowed|minimum|maximum|at least|at most|only)\b",
    re.IGNORECASE,
)
_DEVICE_ITEM = re.compile(
    r"^\s*[-*]\s+(?::math:|:model:|\d|Currents up to)", re.IGNORECASE
)
_SHORT_LIMIT = re.compile(r"\b(?:min|max)\b", re.IGNORECASE)


def prose_rule_lines(root: Path) -> list[tuple[str, int]]:
    """Find normative prose candidates; explicit sweep answers classify nonrules."""
    lines: list[tuple[str, int]] = []
    for source in sorted(source_files(root)):
        if not source.endswith(".rst"):
            continue
        for number, line in enumerate(
            (root / source).read_text(encoding="utf-8").splitlines(), 1
        ):
            if (
                _PROSE.search(line)
                or (
                    source.startswith("docs/rules/device-details/")
                    and source.endswith("/index.rst")
                    and _DEVICE_ITEM.search(line)
                )
                or (
                    source == "docs/rules/assumptions.rst" and _SHORT_LIMIT.search(line)
                )
            ):
                lines.append((source, number))
    return lines
