"""Refresh exact GF standard-cell guideline findings from pinned GDS revisions."""

from __future__ import annotations

import argparse
import hashlib
import os
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

from google.protobuf import text_format

from ic.drc import runner
from ic.drc.gf180mcuD import library_findings_pb2 as findings_pb2
from ic.drc.resources import Resources, configuration, locate


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roots", nargs=2, type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    output = (
        args.output
        or Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", Path.cwd()))
        / "ic/drc/gf180mcuD/stdcell_findings.txtpb"
    )
    old = text_format.Parse(
        locate("_main/ic/drc/gf180mcuD/stdcell_findings.txtpb").read_text(),
        findings_pb2.LibraryFindings(),
    )
    files = {path.name: path for root in args.roots for path in root.rglob("*.gds")}
    if set(files) != {cell.file for cell in old.cells}:
        raise ValueError("standard-cell GDS inventory differs from the pinned findings")
    config = configuration("gf180mcuD")
    deck = next(deck for deck in config.decks if deck.id == "guidelines")
    resources = Resources.for_pdk(config.pdk)
    counts: Counter[str] = Counter()
    with tempfile.TemporaryDirectory(prefix="gf-stdcell-guidelines-") as temporary:
        for index, cell in enumerate(old.cells):
            path = files[cell.file]
            if hashlib.sha256(path.read_bytes()).hexdigest() != cell.gds_sha256:
                raise ValueError(f"GDS hash differs: {cell.file}")
            rule_findings = [
                finding
                for finding in cell.findings
                if (finding.deck or "own") == "own"
                and finding.rule
                not in (
                    "PL.3b_LV",
                    "PL.3b_MV",
                    "SH.3",
                    "SH.4",
                    "SH.6",
                    "SH.7",
                    "SH.8",
                    "SH.9",
                    "DMF.5",
                )
            ]
            rules = runner._klayout(
                resources,
                deck.klayout_drc,
                path,
                cell.top_cell,
                Path(temporary) / str(index),
            )
            cell.ClearField("findings")
            cell.findings.extend(rule_findings)
            for rule in rules:
                markers = sorted(
                    place.value
                    for violation in rule.violations
                    for place in violation.places
                )
                if markers:
                    finding = cell.findings.add(
                        rule=rule.name,
                        explanation=rule.description,
                        deck="guidelines",
                    )
                    finding.markers.extend(markers)
                    counts[rule.name] += len(markers)
            if index % 50 == 0:
                print(f"checked {index + 1}/{len(old.cells)} cells", flush=True)
    output.write_text(text_format.MessageToString(old))
    print(f"wrote {output}: {dict(sorted(counts.items()))}")


if __name__ == "__main__":
    if not sys.flags.isolated:
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, *sys.argv[1:]])
        )
    main()
