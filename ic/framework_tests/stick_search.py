"""Runs the search for a better track order (//ic/ledare/layout/stick/search's
`stick_search`) on one declared variant of a block of the seven, with the
variant's files and the draw program (stick_draw_report.py), which the
search's crate, depending on no block, takes as arguments
(proposals/stick_blocks.md, step 6b).

    bazel run //ic/framework_tests:stick_search -- --block=strongarm \\
        --pdk=gf180mcuD --output=DIR [--variant=V] [--diagram=PATH] [--jobs=N]

The diagram is the block's checked-in one where left out. Relative paths
are of the directory that it runs from. The search writes into DIR alone and
edits no diagram."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.framework_tests import stick_draw_report, stick_layouts


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--block", required=True, choices=sorted(stick_draw_report.PDKS)
    )
    parser.add_argument("--variant")
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--diagram", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--jobs", type=int)
    args = parser.parse_args(argv)
    if args.pdk not in stick_draw_report.PDKS[args.block]:
        print(f"{args.block} isn't drawn on {args.pdk}", file=sys.stderr)
        return 2
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    diagram = args.diagram or workspace / f"ic/framework_tests/stick/{args.block}.stk"
    diagram = diagram if diagram.is_absolute() else here / diagram
    output = args.output if args.output.is_absolute() else here / args.output
    files = runfiles.Create()
    assert files is not None

    def find(path: str) -> str:
        found = files.Rlocation(f"_main/{path}")
        if found is None or not Path(found).exists():
            raise FileNotFoundError(f"{path} isn't in the runfiles")
        return found

    block, pdk = args.block, args.pdk
    name = args.variant or block
    descriptor = stick_layouts.parameters(
        stick_layouts.Variant(block, name, pdk, "", "", "", "", "", "")
    ).DESCRIPTOR
    assert descriptor is not None
    command = [
        find("ic/ledare/layout/stick/search/stick_search"),
        f"--block={block}",
        f"--variant={name}",
        f"--pdk={pdk}",
        f"--diagram={diagram}",
        f"--draw={find('ic/framework_tests/stick_draw_report')}",
        f"--descriptors={find(f'ic/framework_tests/{block}_parameters_descriptors.binpb')}",
        f"--message={descriptor.full_name}",
        f"--pdks={','.join(stick_draw_report.PDKS[block])}",
        f"--pdk-descriptors={find('ic/ledare/layout/stick/frontend/pdk_descriptors.binpb')}",
        "--files="
        + ":".join(
            [
                find(f"ic/blocks/{block}/{name}_{pdk}_parameters.binpb"),
                find(f"ic/blocks/{block}/{name}_{pdk}_schematic_circuit.binpb"),
                find(f"ic/blocks/{block}/{name}_{pdk}_net_images.binpb"),
                find(f"ic/ledare/pdk/{pdk}.binpb"),
            ]
        ),
        f"--output={output}",
        *([] if args.jobs is None else [f"--jobs={args.jobs}"]),
    ]
    return subprocess.run(command, check=False).returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
