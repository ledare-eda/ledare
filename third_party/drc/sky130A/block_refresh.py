# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Measure SKY130 block guidelines and compare mandatory own markers to main."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from collections import Counter
from collections.abc import Iterable
from pathlib import Path

import gdstk

from third_party.drc import report_pb2, runner
from third_party.drc.resources import Resources
from third_party.drc.sky130A import pdk_resources


def _markers(rules: Iterable[report_pb2.Rule]) -> Counter[tuple[str, str]]:
    found: Counter[tuple[str, str]] = Counter()
    for rule in rules:
        for violation in rule.violations:
            for place in violation.places:
                found[rule.name, place.value] += 1
    return found


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("gds_root", type=Path)
    parser.add_argument("baseline_package_root", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    # Bazel runfiles can mirror a built GDS below the same search root.
    files: list[Path] = []
    for directory, subdirs, names in os.walk(args.gds_root):
        subdirs[:] = [name for name in subdirs if not name.endswith(".runfiles")]
        files.extend(
            Path(directory) / name for name in names if name.endswith("_sky130A.gds")
        )
    files.sort()
    if not files:
        raise ValueError(f"no SKY130 block GDS below {args.gds_root}")
    config = pdk_resources.configuration()
    current = pdk_resources.resources()
    baseline = Resources(
        current.pdk_root,
        current.magic,
        current.klayout,
        args.baseline_package_root,
        current.output_kinds,
    )
    own = next(d for d in config.decks if d.id == "own")
    totals: Counter[str] = Counter()
    rows: list[tuple[str, Counter[str], int, int]] = []
    with tempfile.TemporaryDirectory(prefix="sky-block-guidelines-") as temporary:
        for index, path in enumerate(files):
            tops = gdstk.read_gds(str(path)).top_level()
            if len(tops) != 1:
                raise ValueError(f"{path}: expected one top cell")
            cell = tops[0].name
            work = Path(temporary) / str(index)
            report = runner.check(config, path, cell, work / "new", current)
            old_own = runner._klayout(
                baseline, own.klayout_drc, path, cell, work / "baseline"
            )
            new_own = next(d for d in report.decks if d.configuration.id == "own")
            prior = _markers(old_own)
            now = _markers(new_own.rules)
            prior = Counter(
                {key: value for key, value in prior.items() if key[0] != "m2.3c"}
            )
            if now != prior:
                raise ValueError(f"{path.name}: mandatory own markers changed")
            guide = next(d for d in report.decks if d.configuration.id == "guidelines")
            guide_counts = Counter({r.name: len(r.violations) for r in guide.rules})
            totals.update(guide_counts)
            pdk_count = sum(
                d.violations
                for d in report.decks
                if d.configuration.id not in ("own", "guidelines")
            )
            name = path.stem.removesuffix("_sky130A")
            rows.append((name, guide_counts, pdk_count, new_own.violations))
            print(f"checked {index + 1}/{len(files)}: {name}", flush=True)
    output = (
        args.output
        or Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", Path.cwd()))
        / "third_party/drc/sky130A/block_findings.md"
    )
    lines = [
        "<!--\n"
        "SPDX-FileCopyrightText: Lumiary AB\n"
        "SPDX-License-Identifier: Apache-2.0\n"
        "-->\n\n",
        "# SKY130 block-layout guideline findings\n\n",
        f"The separate guideline deck ran on {len(rows)} supplied block GDS files. ",
        "The mandatory own and PDK decks were also run. ",
        "Guideline markers are advice; a blank cell means zero.\n\n",
        "| Guideline output | Markers across blocks |\n|---|---:|\n",
    ]
    for name, count in sorted(totals.items()):
        lines.append(f"| {name} | {count} |\n")
    lines.append(
        "\n| Layout | Guideline markers by output | PDK markers | Own rule markers |\n"
    )
    lines.append("|---|---|---:|---:|\n")
    for name, counts, pdk, own_count in rows:
        markers = ", ".join(
            f"{rule}: {count}" for rule, count in sorted(counts.items()) if count
        )
        lines.append(f"| {name} | {markers} | {pdk} | {own_count} |\n")
    output.write_text("".join(lines))
    print(f"wrote {output}: {dict(sorted(totals.items()))}")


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
