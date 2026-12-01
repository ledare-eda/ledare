# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Runs the search for a better track order (//ledare/layout/stick/search's
`stick_search`) on a block with a diagram here, in every declared variant of the
block that its diagram is of, with the variants' files and the draw program
(stick_draw_report.py), which the search's crate, depending on no block,
takes as arguments (proposals/done/stick_blocks.md, step 6b;
docs/internal/layout.md, "Searching for a better track order").

    bazel run //framework_tests/private:stick_search -- --block=strongarm \\
        --output=DIR [--for=PDK] [--allow-loss=PERCENT] [--singles=none] \\
        [--apply] [--diagram=PATH] [--jobs=N] \\
        [--limits=WORK,CONFLICTS,BUDGET] [--workers=N]

The diagram is the block's checked-in one where left out
(`default_diagram`): its own, in its package, for a block that draws from
it, else its example in framework_tests/private/stick/; which `--apply` then writes
the proposal into, where every variant confirmed it. Relative paths are of
the directory that it runs from. It writes into DIR the search's outputs,
and its report as text (report.txtpb) beside the binary one that the search
writes; it removes nothing, as the search replaces an earlier search's
outputs itself. It writes the text report only of a run that wrote its
outputs, which the search's exit status, 0 or 1, says, never of an earlier
run's binary report, and replaces its name rather than write through it, so
that a link there to the diagram, or to anything, is never written through.
`--limits` gives the lowering's limits to the search's freed draws alone,
every strict draw at the build's (the search's own `--limits`, which checks
them). Its exit status is the search's."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from framework_tests.private import stick_draw_report, stick_layouts
from ledare.layout.stick.search import search_report_pb2
from ledare.runfiles import own_path


def default_diagram(workspace: Path, block: str) -> Path:
    """The checked-in diagram of `block` in the source tree at `workspace`:
    `blocks/<package>/<block>.stk`, which a block that draws from its own
    diagram names as its `layout`, in the package that declares it
    (`stick_layouts.PACKAGES`: the low-offset OTA's is the OTA's), where it
    exists, else the example of a block not yet ported to its diagram,
    `framework_tests/private/stick/<block>.stk` (proposals/done/stick_blocks.md, "A port,
    steps 4 and 5"). A port moves the one to the other, so a ported block
    needs no entry here."""
    package = stick_layouts.PACKAGES.get(block, block)
    own = workspace / "blocks" / package / f"{block}.stk"
    return (
        own
        if own.exists()
        else workspace / "framework_tests/private/stick" / f"{block}.stk"
    )


def variant_inputs(block: str, name: str, pdk: str) -> list[str]:
    """The runfiles paths of what the search reads of the variant `name` of
    `block` on `pdk`, as `stick_search`'s `--variant` takes them: its
    parameters, its schematic's circuit and its nets' images, in the package
    that declares the variant (`stick_layouts.package`), and the PDK's
    rules."""
    variant = stick_layouts.Variant(block, name, pdk, "", "", "", "", "", "")
    package = stick_layouts.package(variant)
    return [
        f"blocks/{package}/{name}_{pdk}_parameters.binpb",
        f"blocks/{package}/{name}_{pdk}_schematic_circuit.binpb",
        f"blocks/{package}/{name}_{pdk}_net_images.binpb",
        f"ledare/pdk/{pdk}.binpb",
    ]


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
    parser.add_argument("--limits")
    parser.add_argument("--workers")
    args = parser.parse_args(argv)
    block = args.block
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    diagram = args.diagram or default_diagram(workspace, block)
    diagram = diagram if diagram.is_absolute() else here / diagram
    output = args.output if args.output.is_absolute() else here / args.output
    files = runfiles.Create()
    assert files is not None

    def find(path: str) -> str:
        found = files.Rlocation(own_path(f"{path}"))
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
        find("ledare/layout/stick/search/stick_search"),
        f"--block={block}",
        f"--diagram={diagram}",
        f"--draw={find('framework_tests/private/stick_draw_report')}",
        f"--descriptors={find(f'framework_tests/private/{block}_parameters_descriptors.binpb')}",
        f"--message={descriptor.full_name}",
        f"--pdks={','.join(stick_draw_report.PDKS[block])}",
        f"--pdk-descriptors={find('ledare/layout/stick/frontend/pdk_descriptors.binpb')}",
        *[
            "--variant="
            + ":".join([name, pdk, *map(find, variant_inputs(block, name, pdk))])
            for name, pdk in variants
        ],
        f"--output={output}",
        *([] if args.counted is None else [f"--for={args.counted}"]),
        *([] if args.allow_loss is None else [f"--allow-loss={args.allow_loss}"]),
        *([] if args.singles is None else [f"--singles={args.singles}"]),
        *(["--apply"] if args.apply else []),
        *([] if args.jobs is None else [f"--jobs={args.jobs}"]),
        *([] if args.limits is None else [f"--limits={args.limits}"]),
        *([] if args.workers is None else [f"--workers={args.workers}"]),
    ]
    status = subprocess.run(command, check=False).returncode
    # The search exits 0 or 1 only where it wrote its outputs, its binary
    # report among them; else what `--output` holds is an earlier run's, or
    # anything, which the text report isn't made of.
    if status in (0, 1):
        report = search_report_pb2.SearchReport.FromString(
            (output / "report.binpb").read_bytes()
        )
        stick_draw_report.write_replacing(
            output / "report.txtpb",
            (
                "# proto-file: ledare/layout/stick/search/search_report.proto\n"
                "# proto-message: ledare.stick.search.SearchReport\n"
                + text_format.MessageToString(report)
            ).encode(),
        )
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
