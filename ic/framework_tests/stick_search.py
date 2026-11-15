"""Runs the search for a better track order (//ic/ledare/layout/stick/search's
`stick_search`) on a block of the seven, in every declared variant of the
block that its diagram is of, with the variants' files and the draw program
(stick_draw_report.py), which the search's crate, depending on no block,
takes as arguments (proposals/stick_blocks.md, step 6b; stick_format.md,
"Searching for a better track order").

    bazel run //ic/framework_tests:stick_search -- --block=strongarm \\
        --output=DIR [--for=PDK] [--allow-loss=PERCENT] [--singles=none] \\
        [--apply] [--diagram=PATH] [--jobs=N]

The diagram is the block's checked-in one where left out, which `--apply`
then writes the proposal into, where every variant confirmed it. Relative
paths are of the directory that it runs from. It writes into DIR the
search's outputs, and its report as text (report.txtpb) beside the binary
one that the search writes; it removes nothing, as the search replaces an
earlier search's outputs itself. Its exit status is the search's."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.framework_tests import stick_draw_report, stick_layouts
from ic.ledare.layout.stick.search import search_report_pb2


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--block", required=True, choices=sorted(stick_draw_report.PDKS)
    )
    parser.add_argument("--diagram", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--for", dest="counted")
    parser.add_argument("--allow-loss")
    parser.add_argument("--singles", choices=["neighbours", "none"])
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--jobs", type=int)
    args = parser.parse_args(argv)
    block = args.block
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    diagram = args.diagram or workspace / f"ic/framework_tests/stick/{block}.stk"
    diagram = diagram if diagram.is_absolute() else here / diagram
    output = args.output if args.output.is_absolute() else here / args.output
    files = runfiles.Create()
    assert files is not None

    def find(path: str) -> str:
        found = files.Rlocation(f"_main/{path}")
        if found is None or not Path(found).exists():
            raise FileNotFoundError(f"{path} isn't in the runfiles")
        return found

    variants = [
        (name, pdk)
        for name in stick_draw_report.VARIANTS[block]
        for pdk in stick_draw_report.PDKS[block]
        if (block, pdk) not in stick_draw_report.UNDRAWN
    ]
    name, pdk = variants[0]
    descriptor = stick_layouts.parameters(
        stick_layouts.Variant(block, name, pdk, "", "", "", "", "", "")
    ).DESCRIPTOR
    assert descriptor is not None
    command = [
        find("ic/ledare/layout/stick/search/stick_search"),
        f"--block={block}",
        f"--diagram={diagram}",
        f"--draw={find('ic/framework_tests/stick_draw_report')}",
        f"--descriptors={find(f'ic/framework_tests/{block}_parameters_descriptors.binpb')}",
        f"--message={descriptor.full_name}",
        f"--pdks={','.join(stick_draw_report.PDKS[block])}",
        f"--pdk-descriptors={find('ic/ledare/layout/stick/frontend/pdk_descriptors.binpb')}",
        *[
            "--variant="
            + ":".join(
                [
                    name,
                    pdk,
                    find(f"ic/blocks/{block}/{name}_{pdk}_parameters.binpb"),
                    find(f"ic/blocks/{block}/{name}_{pdk}_schematic_circuit.binpb"),
                    find(f"ic/blocks/{block}/{name}_{pdk}_net_images.binpb"),
                    find(f"ic/ledare/pdk/{pdk}.binpb"),
                ]
            )
            for name, pdk in variants
        ],
        f"--output={output}",
        *([] if args.counted is None else [f"--for={args.counted}"]),
        *([] if args.allow_loss is None else [f"--allow-loss={args.allow_loss}"]),
        *([] if args.singles is None else [f"--singles={args.singles}"]),
        *(["--apply"] if args.apply else []),
        *([] if args.jobs is None else [f"--jobs={args.jobs}"]),
    ]
    status = subprocess.run(command, check=False).returncode
    binary = output / "report.binpb"
    if binary.exists():
        report = search_report_pb2.SearchReport.FromString(binary.read_bytes())
        (output / "report.txtpb").write_text(
            "# proto-file: ic/ledare/layout/stick/search/search_report.proto\n"
            "# proto-message: ledare.stick.search.SearchReport\n"
            + text_format.MessageToString(report)
        )
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
