# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Parse GF180MCU's design-manual table records and normative RST lines."""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

from third_party.drc.source_rows import CsvRecord, csv_records


@dataclass(frozen=True)
class PublishedRule:
    file: str
    record: CsvRecord
    identifier: str
    keys: tuple[str, ...]


_MANUAL = "docs/physical_verification/design_manual"
_ID = re.compile(r"^(?:\\\*\s*)?[A-Za-z][A-Za-z0-9_.]*(?:\.[A-Za-z0-9_().-]+)+")
_PROSE = re.compile(
    r"\b(?:must|shall|should|recommended?|avoid|forbidden|prohibited|"
    r"required|cannot|not allowed|minimum|maximum|at least|at most|only|"
    r"min|max|better|do not)\b",
    re.IGNORECASE,
)
_NUMBERED_ADVICE = re.compile(
    r"^\s*(?:\(\d+\)|\d+\.)\s+.*\b(?:use|follow|allow|need|better)\b",
    re.IGNORECASE,
)
_DESIGN_GUIDELINE = re.compile(r"^\s*\*\*(?:DMF|DFM)\.\d", re.IGNORECASE)


def source_files(root: Path) -> set[str]:
    manual = root / _MANUAL
    files = list((manual / "tables_clear").glob("*.csv"))
    files += list(manual.glob("drm_*.rst"))
    return {str(path.relative_to(root)) for path in files}


def _is_rule_record(path: Path, record: CsvRecord) -> bool:
    if not record.cells or not any(cell.strip() for cell in record.cells):
        return False
    first = record.cells[0].strip()
    if first.lower().startswith(("layer", "rule no.", "guideline no.", "sr.no")):
        return False
    name = path.name
    if name.startswith("08_Topological_"):
        return record.number >= 6 and (
            not re.match(r"^\(\d+\)", first)
            or any(cell.strip() in {"0", "1", "X"} for cell in record.cells[1:])
        )
    if name.startswith("49_scribeline_guardring"):
        return record.number >= 2
    if name.startswith("54_Electro-migration"):
        return first.startswith("•")
    if name.startswith("03_met_levels8_2"):
        return first == "5LM"
    if name.startswith("28_ANTENNA3"):
        return record.number == 2
    if name.startswith("70_not_coded_rules"):
        return True
    if name.startswith("68_ESD8_Metal_Slotting"):
        return record.number >= 2
    if name.startswith("30_CUP") and 10 <= record.number <= 14:
        return True
    if name.startswith(("34_MIM1", "35_MIM2")) and first == "Guideline":
        return True
    if name.startswith("39_Dummy_layers") and first == "" and record.number == 5:
        return True
    if name.startswith(("55_Latch-up", "56_IO_Latch-up", "68_ESD8_Metal_Slotting")):
        return (
            bool(_ID.match(first))
            or any(
                re.search(r"\d|shall|should", cell, re.IGNORECASE)
                for cell in record.cells[1:]
            )
            and not first.startswith("FOR ")
        )
    # Other tables publish rule numbers in their first column. Reference,
    # process, performance and device-list tables do not publish DRC rules.
    if name.startswith(
        (
            "01_",
            "02_",
            "03_",
            "04_",
            "05_",
            "06_",
            "07_",
            "09_",
            "43_LDNMOS_112_1",
            "44_LDPMOS_117_1",
            "48_SRAM2",
            "60_",
            "61_",
            "62_",
            "63_",
            "64_",
            "65_",
            "66_",
            "67_",
            "69_",
        )
    ):
        return False
    return bool(_ID.match(first.replace(" ", ""))) or first in {
        "GRID",
        "OFFGRID",
        "ACUTE",
    }


def _normal_id(value: str) -> str:
    """Remove CSV footnote marks and spacing that are not part of an ID."""
    value = value.split("\n", 1)[0].replace("\\*", "").replace("*", "")
    value = re.sub(r"\s+", "", value)
    return re.sub(r"\(1\)$", "", value)


def _suffixes(path: Path, record: CsvRecord, previous_id: str) -> tuple[str, ...]:
    name = path.name
    if name.startswith(
        (
            "03_met_levels8_2",
            "08_Topological_",
            "28_ANTENNA3",
            "49_scribeline_guardring",
            "54_Electro-migration",
        )
    ):
        return ("prose",)
    current = _normal_id(record.cells[0])
    if not current:
        if name.startswith("39_Dummy_layers"):
            return (previous_id + "d",)
        if name.startswith("68_ESD8_Metal_Slotting") and 14 <= record.number <= 19:
            # The table omits the MSLOT.9 cell between MSLOT.8 and MSLOT.10.
            return ("MSLOT.9",)
        return (previous_id,)
    if name.startswith("35_MIM2") and current == "Guideline":
        return ("G.MIMTM",)
    if current in {"CO.6", "Vn.3", "Vn.4"}:
        branches = ("I", "II", "III") if current == "CO.6" else ("i", "ii", "iii")
        return (current,) + tuple(f"{current}.{part}" for part in branches)
    if current in {
        "NP.3b",
        "NP.3c",
        "NP.5c",
        "NP.5d",
        "PP.3b",
        "PP.3c",
        "PP.5c",
        "PP.5d",
    }:
        return (f"{current}.I", f"{current}.II")
    if current in {"PRES.9", "LRES.9", "HRES.12", "MIMTM.10"}:
        return (current + "a", current + "b")
    if current == "DE.3":
        return ("DE.3c",)
    return (current,)


def table_rules(root: Path) -> list[PublishedRule]:
    rules: list[PublishedRule] = []
    for path in sorted((root / _MANUAL / "tables_clear").glob("*.csv")):
        source = str(path.relative_to(root))
        previous_id = ""
        for record in csv_records(path):
            if _is_rule_record(path, record):
                suffixes = _suffixes(path, record, previous_id)
                keys = tuple(
                    f"{path.name}:{record.number}:{suffix}" for suffix in suffixes
                )
                rules.append(
                    PublishedRule(source, record, record.cells[0].strip(), keys)
                )
                if record.cells[0].strip() and suffixes != ("prose",):
                    previous_id = _normal_id(record.cells[0])
    return rules


def prose_rule_lines(root: Path) -> list[tuple[str, int]]:
    lines: list[tuple[str, int]] = []
    for source in sorted(source_files(root)):
        if not source.endswith(".rst"):
            continue
        for number, line in enumerate(
            (root / source).read_text(encoding="utf-8").splitlines(), 1
        ):
            if (
                _PROSE.search(line)
                or _NUMBERED_ADVICE.search(line)
                or _DESIGN_GUIDELINE.search(line)
            ):
                lines.append((source, number))
    return lines
