# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Record and physical-line locations in published CSV and RST data."""

from __future__ import annotations

import csv
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class CsvRecord:
    number: int
    first_line: int
    last_line: int
    cells: tuple[str, ...]


def csv_records(path: Path) -> list[CsvRecord]:
    records: list[CsvRecord] = []
    with path.open(newline="", encoding="utf-8") as stream:
        reader = csv.reader(stream)
        previous_line = 0
        for number, cells in enumerate(reader, 1):
            records.append(
                CsvRecord(number, previous_line + 1, reader.line_num, tuple(cells))
            )
            previous_line = reader.line_num
    return records


def record_at(records: list[CsvRecord], line: int) -> CsvRecord | None:
    return next((r for r in records if r.first_line <= line <= r.last_line), None)
