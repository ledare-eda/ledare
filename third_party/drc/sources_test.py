# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Compare both source inventories with their checked-in ledger readings."""

from __future__ import annotations

import re
import subprocess
import sys
import unittest
from collections import defaultdict
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from third_party.drc import gf_sources, sky_sources, source_rows, sweep_pb2
from third_party.drc import rules_pb2 as rules_pb

PDK = sys.argv.pop(1)
MARKER = sys.argv.pop(1)
LEDGER = sys.argv.pop(1)
SWEEP = sys.argv.pop(1)

_SWEEP = re.compile(r"guideline|recommend|avoid|should", re.IGNORECASE)
_PDK_TECH_SOURCE = "sky130A/libs.tech/magic/sky130A-drc.tech"


def _root() -> Path:
    marker = _locate(MARKER)
    return marker.parents[1] if PDK == "sky130A" else marker.parents[3]


def _locate(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"runfile not found: {path}")
    return Path(found).absolute()


def _entry_lines(entry: rules_pb.RuleEntry) -> range:
    match = re.search(r"\blines? (\d+)(?:-(\d+))?\b", entry.source.place)
    if match:
        first = int(match[1])
        last = int(match[2]) if match[2] else first
        return range(first, last + 1)
    match = re.search(r":(\d+):prose(?:_[123])?$", entry.key)
    return range(int(match[1]), int(match[1]) + 1) if match else range(0)


def _entry_line(entry: rules_pb.RuleEntry) -> int | None:
    return next(iter(_entry_lines(entry)), None)


def _record_numbers(entry: rules_pb.RuleEntry) -> list[int]:
    if entry.source.place.startswith("CSV records "):
        return [int(number) for number in re.findall(r"\b(\d+) \(", entry.source.place)]
    match = re.search(r"\bCSV record (\d+)\b", entry.source.place)
    return [int(match[1])] if match else []


def _record_number(entry: rules_pb.RuleEntry) -> int | None:
    numbers = _record_numbers(entry)
    return numbers[0] if numbers else None


def _line_answered(
    file: str,
    line: int,
    entries: list[rules_pb.RuleEntry],
    all_ids: set[str],
    records: dict[str, list[source_rows.CsvRecord]],
    repeated_combined_records: set[int],
) -> bool:
    if file.endswith(".csv"):
        record = source_rows.record_at(records[file], line)
        if record is None:
            return False
        if file == "docs/rules/errors.csv" and len(record.cells) > 1:
            return record.cells[1].strip() in all_ids
        # Derived at test time by comparing each combined CSV description
        # with the split CSVs; a changed description loses this answer.
        if (
            file == "docs/rules/periphery/periphery.csv"
            and record.number in repeated_combined_records
        ):
            return True
        return any(record.number in _record_numbers(entry) for entry in entries)
    return any(line in _entry_lines(entry) for entry in entries)


class SourcesTest(unittest.TestCase):
    def test_published_sources(self) -> None:
        """Each published row, source file and normative line has an answer."""
        root = _root()
        data = text_format.Parse(
            _locate(LEDGER).read_text(encoding="utf-8"), rules_pb.RuleLedger()
        )
        sweep = text_format.Parse(
            _locate(SWEEP).read_text(encoding="utf-8"), sweep_pb2.SourceSweep()
        )
        self.assertEqual(data.pdk, PDK)
        files = (
            sky_sources.source_files(root)
            if PDK == "sky130A"
            else gf_sources.source_files(root)
        )
        cited: dict[str, list[rules_pb.RuleEntry]] = defaultdict(list)
        for entry in data.rules:
            cited[entry.source.file].append(entry)
        tech_sources = {_PDK_TECH_SOURCE} if PDK == "sky130A" else set()
        self.assertFalse(
            set(cited) - files - tech_sources,
            "ledger cites absent published source files: "
            f"{sorted(set(cited) - files - tech_sources)}",
        )

        unread = {item.file: item.why for item in sweep.read_without_rules}
        self.assertEqual(len(unread), len(sweep.read_without_rules))
        self.assertTrue(all(why and why == why.strip() for why in unread.values()))
        self.assertEqual(
            set(unread),
            files - set(cited),
            "source files without a ledger citation need a read-without-rules answer",
        )

        records = {
            file: source_rows.csv_records(root / file)
            for file in files
            if file.endswith(".csv")
        }
        lines = {
            file: (root / file).read_text(encoding="utf-8").splitlines()
            for file in files
            if file.endswith(".rst")
        }
        for entry in data.rules:
            file = entry.source.file
            if file in tech_sources:
                # The retirement map checks these PDK-tech declarations;
                # they are outside the separately pinned manual archive.
                continue
            if file.endswith(".csv"):
                numbers = _record_numbers(entry)
                self.assertTrue(numbers, f"{entry.key}: source has no CSV record")
                for number in numbers:
                    self.assertGreater(number, 0, entry.key)
                    self.assertLessEqual(number, len(records[file]), entry.key)
                    self.assertTrue(records[file][number - 1].cells, entry.key)
                    if file == "docs/rules/errors.csv":
                        self.assertEqual(
                            records[file][number - 1].cells[1].strip(),
                            entry.id,
                            entry.key,
                        )
            else:
                number = _entry_line(entry)
                if number is not None:
                    self.assertGreater(number, 0, entry.key)
                    self.assertLessEqual(number, len(lines[file]), entry.key)

        keys = {entry.key for entry in data.rules}
        repeated_combined_records: set[int] = set()
        if PDK == "sky130A":
            periphery = sky_sources.periphery_rules(root)
            extras = sky_sources.additional_error_names(root, periphery)
            combined_file = "docs/rules/periphery/periphery.csv"
            self.assertEqual(len(periphery), 601)
            self.assertEqual(len(extras), 266)
            missing = {rule.key for rule in periphery + extras} - keys
            self.assertFalse(missing, f"unanswered SKY130 rule keys: {sorted(missing)}")
            self.assertEqual(
                {
                    entry.key
                    for entry in data.rules
                    if entry.source.file.startswith("docs/rules/periphery/")
                    and entry.source.file != combined_file
                },
                {rule.key for rule in periphery},
                "SKY130 periphery ledger has a key without a published row",
            )
            self.assertEqual(
                {
                    entry.key
                    for entry in data.rules
                    if entry.source.file == "docs/rules/errors.csv"
                },
                {rule.key for rule in extras},
                "SKY130 errors ledger has a key without an additional published name",
            )
            for rule in periphery:
                entry = next(item for item in data.rules if item.key == rule.key)
                self.assertEqual(entry.source.file, rule.file)
                self.assertEqual(_record_number(entry), rule.record.number)
                self.assertEqual(entry.id, re.sub(r"(?<=/)\s+", "", rule.identifier))
            skipped: dict[str, set[int]] = defaultdict(set)
            for note in sweep.no_rule_records:
                self.assertTrue(note.why and note.why == note.why.strip())
                self.assertIn(note.file, files)
                self.assertTrue(note.file.endswith(".csv"))
                self.assertTrue(
                    not note.file.startswith("docs/rules/periphery/")
                    or note.file == combined_file
                )
                self.assertNotEqual(note.file, "docs/rules/errors.csv")
                for number in note.records:
                    self.assertNotIn(number, skipped[note.file])
                    skipped[note.file].add(number)
            supplemental = {
                file
                for file in cited
                if file.endswith(".csv")
                and not file.startswith("docs/rules/periphery/")
                and file != "docs/rules/errors.csv"
            }
            # The combined periphery.csv has section labels and renderings
            # of split rows; compare its differing descriptions separately.
            supplemental.discard(combined_file)
            self.assertEqual(set(skipped) - {combined_file}, supplemental)
            for file in sorted(supplemental):
                keyed = {
                    number for entry in cited[file] for number in _record_numbers(entry)
                }
                nonempty = {
                    record.number
                    for record in records[file]
                    if any(cell.strip() for cell in record.cells)
                }
                self.assertEqual(
                    keyed | skipped[file],
                    nonempty,
                    f"{file}: every supplemental CSV record needs a rule or no-rule answer",
                )
                self.assertFalse(
                    keyed & skipped[file], f"{file}: conflicting record answers"
                )
                published_keys = {
                    sky_sources.supplemental_csv_key(file, record)
                    for record in records[file]
                    if record.number in keyed
                }
                self.assertEqual(
                    {entry.key for entry in cited[file]},
                    published_keys,
                    f"{file}: supplemental CSV keys differ from source records",
                )
            distinct_records, repeated_combined_records = (
                sky_sources.combined_periphery_comparison(root, periphery)
            )
            differences = {record.number for record in distinct_records}
            self.assertEqual(len(differences), 90)
            direct = {
                number
                for entry in cited[combined_file]
                for number in _record_numbers(entry)
            }
            for entry in cited[combined_file]:
                number = _record_number(entry)
                self.assertIsNotNone(number, entry.key)
                assert number is not None
                self.assertEqual(
                    entry.key,
                    sky_sources.supplemental_csv_key(
                        combined_file, records[combined_file][number - 1]
                    ),
                )
            self.assertEqual(
                differences,
                direct | skipped[combined_file],
                "each combined-rendering difference needs a ledger or sweep answer",
            )
            self.assertFalse(direct & skipped[combined_file])
            self.assertFalse(repeated_combined_records & direct)
            self.assertFalse(repeated_combined_records & skipped[combined_file])
        else:
            table_rows = gf_sources.table_rules(root)
            published_keys = {key for rule in table_rows for key in rule.keys}
            ledger_keys = {
                entry.key for entry in data.rules if entry.source.file.endswith(".csv")
            }
            self.assertEqual(
                ledger_keys,
                published_keys,
                "GF180MCU table rule keys differ from the pinned CSV records",
            )
            # Every keyed CSV reading also resolves to a record of the
            # corresponding published table. Split cases may share a record.
            for entry in data.rules:
                if entry.source.file.endswith(".csv"):
                    record = _record_number(entry)
                    self.assertIsNotNone(record, entry.key)
                    self.assertTrue(
                        entry.key.startswith(
                            f"{Path(entry.source.file).name}:{record}:"
                        ),
                        entry.key,
                    )
                    assert record is not None
                    published = records[entry.source.file][record - 1].cells[0]
                    published = published.split("\n", 1)[0]
                    published = re.sub(r"\s+|\\\*|\*", "", published)
                    published = re.sub(r"\(1\)$", "", published)
                    if entry.id and "." in published and published[0].isalpha():
                        self.assertEqual(entry.id, published, entry.key)
                    if entry.id and entry.id != "Guideline":
                        suffix = entry.key.rsplit(":", 1)[1]
                        self.assertTrue(suffix.startswith(entry.id), entry.key)
                elif entry.source.file.endswith(".rst"):
                    number = _entry_line(entry)
                    self.assertIsNotNone(number, entry.key)
                    self.assertRegex(
                        entry.key,
                        rf"^{re.escape(Path(entry.source.file).name)}:{number}:prose(?:_[123])?$",
                    )

        ids = {entry.id for entry in data.rules if entry.id}
        answers = {
            (answer.file, answer.line): answer.why for answer in sweep.no_rule_lines
        }
        self.assertEqual(len(answers), len(sweep.no_rule_lines))
        self.assertTrue(all(why and why == why.strip() for why in answers.values()))
        hits = set(
            sky_sources.prose_rule_lines(root)
            if PDK == "sky130A"
            else gf_sources.prose_rule_lines(root)
        )
        for file in sorted(files):
            for number, line in enumerate(
                (root / file).read_text(encoding="utf-8").splitlines(), 1
            ):
                if _SWEEP.search(line):
                    hits.add((file, number))
        self.assertFalse(set(answers) - hits, "stale no-rule sweep answers")
        missing_lines = [
            (file, number)
            for file, number in sorted(hits)
            if (file, number) not in answers
            and not _line_answered(
                file, number, cited[file], ids, records, repeated_combined_records
            )
        ]
        self.assertFalse(
            missing_lines,
            f"source lines needing ledger entries or no-rule answers: {missing_lines}",
        )


if __name__ == "__main__":
    if not sys.flags.isolated:
        # The PDK archives are untrusted data: parse them in isolated Python.
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call(
                [sys.executable, "-I", "-c", code, PDK, MARKER, LEDGER, SWEEP]
            )
        )
    unittest.main()
