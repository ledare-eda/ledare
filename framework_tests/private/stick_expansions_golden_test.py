# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A golden of the stick diagrams' expansions, in each declared
variant of their blocks that they pass in, without lowering: the rows
placed from the diagram's declarations and `stick_expand` run on them, as
the harness runs it (stick_layouts.py, `draw` with `lower=False`), each
variant's file, golden/stick_expansions/<variant>_<pdk>.stkexp, holding the
`Expanded` as text, as the expansion's fixtures' golden holds it
(`expanded_text::describe`), or its diagnostics. So a change to a
variant's graph shows in review even while its lowering fails, and costs
seconds where the check tests' lowerings cost minutes
(stick_layouts_check_test.py).

With `--update`, run by `bazel run`, it writes the files into the source
tree, and removes those of no variant, and with `--written=<file>` too
appends the path in the workspace of each file it wrote to that file, a
line each, as golden.rs's `run` does;
`bazel run //ledare/layout:golden_update` finds it by its tag,
`layout_golden`, as it finds the other goldens. Its arguments are
`--stick_expand` and `--pdk-descriptors`, an optional `--spdx-header`, a
`--diagram=` for each block
and a `--variant=` for each variant (`stick_layouts.Diagram`,
`stick_layouts.Variant`), and a `--file=` for each golden file that
exists, by their rlocation paths."""

from __future__ import annotations

import argparse
import difflib
import os
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from framework_tests.private import stick_layouts

# The golden files' directory in the source tree.
SOURCE = "framework_tests/private/golden/stick_expansions"
TARGET = "//framework_tests/private:stick_expansions_golden"


def _runfile(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(rlocation)
    assert found is not None, rlocation
    return found


def update(
    workspace: Path, old: Mapping[str, str], new: Mapping[str, str], written: str
) -> None:
    """Writes the files `new` into `workspace`'s golden directory, removes
    those of `old` that aren't in it, says which changed, and appends the
    path of each file written to the file `written` names, if any."""
    directory = workspace / SOURCE
    directory.mkdir(parents=True, exist_ok=True)
    for name in sorted(set(old) - set(new)):
        (directory / name).unlink()
    for name, text in new.items():
        (directory / name).write_text(text)
    if written:
        with Path(written).open("a") as paths:
            paths.writelines(f"{SOURCE}/{name}\n" for name in new)
    changed = sorted(n for n in new if old.get(n) != new[n])
    gone = sorted(set(old) - set(new))
    print(f"Wrote {len(new)} files in {SOURCE}: {len(changed)} changed")
    for name in changed + gone:
        print(f"  {name}{' (removed)' if name in gone else ''}")


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stick_expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--spdx-header", default="")
    parser.add_argument("--diagram", action="append", default=[])
    parser.add_argument("--variant", action="append", default=[])
    parser.add_argument("--file", action="append", default=[])
    parser.add_argument("--update", action="store_true")
    parser.add_argument("--written", default="")
    args = parser.parse_args(argv)
    header = (
        Path(_runfile(args.spdx_header)).read_text(encoding="utf-8")
        if args.spdx_header
        else ""
    )
    programs = stick_layouts.Programs(
        _runfile(args.stick_expand), _runfile(args.pdk_descriptors)
    )
    diagrams = {
        d.block: d.located(_runfile)
        for d in map(stick_layouts.Diagram.parse, args.diagram)
    }
    old = {
        Path(rlocation).name: Path(_runfile(rlocation)).read_text()
        for rlocation in args.file
    }
    new: dict[str, str] = {}
    for given in args.variant:
        variant = stick_layouts.Variant.parse(given).located(_runfile)
        outcome = stick_layouts.draw(
            variant, diagrams[variant.block], programs, lower=False
        )
        new[f"{variant.name}_{variant.pdk}.stkexp"] = header + outcome.expansion
    if args.update:
        workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
        if not workspace:
            print("--update writes into the source tree: run it with bazel run")
            return 2
        update(Path(workspace), old, new, args.written)
        return 0
    wrong = 0
    for name in sorted(set(old) | set(new)):
        if name not in new:
            print(f"{SOURCE}/{name} is no variant's")
            wrong += 1
        elif name not in old:
            print(f"{SOURCE}/{name} doesn't exist yet")
            wrong += 1
        elif old[name] != new[name]:
            print(f"{SOURCE}/{name} differs from the expansion:")
            sys.stdout.writelines(
                difflib.unified_diff(
                    old[name].splitlines(keepends=True),
                    new[name].splitlines(keepends=True),
                    "golden",
                    "expanded",
                )
            )
            wrong += 1
    if wrong:
        print(
            f"If the change is intended, write them with\n  bazel run {TARGET} -- --update"
        )
        return 1
    print(f"{len(new)} expansions, as in {SOURCE}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
