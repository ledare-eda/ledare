# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Refresh exact GF standard-cell own and guideline findings from pinned GDS."""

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

from third_party.drc import runner
from third_party.drc.gf180mcuD import library_findings_pb2 as findings_pb2
from third_party.drc.gf180mcuD import pdk_resources
from third_party.drc.resources import locate_package


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roots", nargs=2, type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    output = (
        args.output
        or Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", Path.cwd()))
        / "third_party/drc/gf180mcuD/stdcell_findings.txtpb"
    )
    old = text_format.Parse(
        locate_package("gf180mcuD/stdcell_findings.txtpb").read_text(),
        findings_pb2.LibraryFindings(),
    )
    files = {path.name: path for root in args.roots for path in root.rglob("*.gds")}
    if set(files) != {cell.file for cell in old.cells}:
        raise ValueError("standard-cell GDS inventory differs from the pinned findings")
    config = pdk_resources.configuration()
    decks = [deck for deck in config.decks if deck.id in ("own", "guidelines")]
    resources = pdk_resources.resources()
    counts: Counter[str] = Counter()
    with tempfile.TemporaryDirectory(prefix="gf-stdcell-drc-") as temporary:
        for index, cell in enumerate(old.cells):
            path = files[cell.file]
            if hashlib.sha256(path.read_bytes()).hexdigest() != cell.gds_sha256:
                raise ValueError(f"GDS hash differs: {cell.file}")
            cell.ClearField("findings")
            for deck in decks:
                rules = runner._klayout(
                    resources,
                    deck.klayout_drc,
                    path,
                    cell.top_cell,
                    Path(temporary) / str(index) / deck.id,
                )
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
                            deck=deck.id,
                        )
                        finding.markers.extend(markers)
                        counts[f"{deck.id}:{rule.name}"] += len(markers)
            if index % 50 == 0:
                print(f"checked {index + 1}/{len(old.cells)} cells", flush=True)
    output.write_text(
        "# SPDX-FileCopyrightText: Lumiary AB\n"
        "# SPDX-License-Identifier: Apache-2.0\n\n"
        "# proto-file: third_party/drc/gf180mcuD/library_findings.proto\n"
        "# proto-message: drc.gf180mcu.LibraryFindings\n\n"
        + text_format.MessageToString(old)
    )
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
