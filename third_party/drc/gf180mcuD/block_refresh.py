# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Measure GF block GDS with the separate guideline and rule decks."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

import gdstk

from third_party.drc import runner
from third_party.drc.resources import Resources, configuration


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("gds_root", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    # Bazel runfiles can mirror a built GDS below the same search root.
    files: list[Path] = []
    for directory, subdirs, names in os.walk(args.gds_root):
        subdirs[:] = [name for name in subdirs if not name.endswith(".runfiles")]
        files.extend(
            Path(directory) / name for name in names if name.endswith("_gf180mcuD.gds")
        )
    files.sort()
    if not files:
        raise ValueError(f"no GF block GDS found below {args.gds_root}")
    config = configuration("gf180mcuD")
    resources = Resources.for_pdk(config.pdk)
    rows: list[tuple[str, Counter[str], int, int]] = []
    totals: Counter[str] = Counter()
    with tempfile.TemporaryDirectory(prefix="gf-block-guidelines-") as temporary:
        for index, path in enumerate(files):
            tops = gdstk.read_gds(str(path)).top_level()
            if len(tops) != 1:
                raise ValueError(f"{path} has {len(tops)} top cells")
            result = runner.check(
                config,
                path,
                tops[0].name,
                Path(temporary) / str(index),
                resources,
            )
            guide_counts: Counter[str] = Counter()
            pdk_count = own_count = 0
            for deck in result.decks:
                if deck.configuration.id == "guidelines":
                    guide_counts.update(
                        {rule.name: len(rule.violations) for rule in deck.rules}
                    )
                elif deck.configuration.id == "own":
                    own_count = deck.violations
                else:
                    pdk_count += deck.violations
            if own_count:
                raise ValueError(
                    f"{path.name}: rule-gap deck found {own_count} markers"
                )
            name = path.stem.removesuffix("_gf180mcuD")
            rows.append((name, guide_counts, pdk_count, own_count))
            totals.update(guide_counts)
            print(f"checked {index + 1}/{len(files)}: {name}", flush=True)
    output = (
        args.output
        or Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", Path.cwd()))
        / "third_party/drc/gf180mcuD/block_findings.md"
    )
    words = [
        "<!--\n"
        "SPDX-FileCopyrightText: Lumiary AB\n"
        "SPDX-License-Identifier: Apache-2.0\n"
        "-->\n\n",
        "# GF180MCU block-layout findings\n\n",
        f"The separate guideline deck was run on {len(rows)} supplied GF block GDS files. ",
        "These markers are advice; they do not decide a user's sign-off. ",
        "The package's rule-gap deck still reports zero on every layout. ",
        "The pinned PDK rule deck was run unchanged. A blank guideline cell means zero.\n\n",
        "| Guideline output | Markers across blocks |\n|---|---:|\n",
    ]
    for name, count in sorted(totals.items()):
        words.append(f"| {name} | {count} |\n")
    words.append(
        "\n| Layout | Guideline markers by output | PDK rule markers | Own rule markers |\n"
    )
    words.append("|---|---|---:|---:|\n")
    for name, counts, pdk_count, own_count in rows:
        markers = ", ".join(
            f"{rule}: {count}" for rule, count in sorted(counts.items()) if count
        )
        words.append(f"| {name} | {markers} | {pdk_count} | {own_count} |\n")
    output.write_text("".join(words))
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
