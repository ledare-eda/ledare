# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Refresh optional SKY130 guideline markers in a pinned library findings file."""

from __future__ import annotations

import argparse
import hashlib
import os
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

import klayout.db as kdb
from google.protobuf import text_format

from third_party.drc import runner
from third_party.drc.resources import Resources, configuration, locate
from third_party.drc.sky130A import library_findings_pb2


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library")
    parser.add_argument("gds", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    output = (
        args.output
        or Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", Path.cwd()))
        / f"third_party/drc/sky130A/{args.library}_findings.txtpb"
    )
    old = text_format.Parse(
        locate(
            f"_main/third_party/drc/sky130A/{args.library}_findings.txtpb"
        ).read_text(),
        library_findings_pb2.LibraryFindings(),
    )
    if hashlib.sha256(args.gds.read_bytes()).hexdigest() != old.gds_sha256:
        raise ValueError("library GDS hash differs from pinned finding source")
    layout = kdb.Layout()
    layout.read(str(args.gds))
    tops = sorted(cell.name for cell in layout.top_cells())
    if len(tops) != old.top_cells:
        raise ValueError("library top-cell inventory differs")
    own = [f for f in old.findings if (f.deck or "own") == "own"]
    old.ClearField("findings")
    old.findings.extend(own)
    resources = Resources.for_pdk("sky130A")
    deck = next(d for d in configuration("sky130A").decks if d.id == "guidelines")
    counts: Counter[str] = Counter()
    with tempfile.TemporaryDirectory(prefix="sky-guideline-library-") as temporary:
        for index, cell in enumerate(tops):
            rules = runner._klayout(
                resources,
                deck.klayout_drc,
                args.gds,
                cell,
                Path(temporary) / str(index),
            )
            for rule in rules:
                markers = sorted(
                    place.value
                    for violation in rule.violations
                    for place in violation.places
                )
                if markers:
                    finding = old.findings.add(
                        cell=cell,
                        rule=rule.name,
                        deck="guidelines",
                        explanation=rule.description,
                    )
                    finding.markers.extend(markers)
                    counts[rule.name] += len(markers)
            if index % 50 == 0:
                print(f"checked {index + 1}/{len(tops)} tops", flush=True)
    output.write_text(
        "# SPDX-FileCopyrightText: Lumiary AB\n"
        "# SPDX-License-Identifier: Apache-2.0\n\n"
        "# proto-file: third_party/drc/sky130A/library_findings.proto\n"
        "# proto-message: drc.sky130.LibraryFindings\n\n"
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
