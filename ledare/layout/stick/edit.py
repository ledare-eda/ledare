"""A track edit on a block's stick diagram, checked against the block's own
declaration: the main of a block's `<block>_stick_edit`, which
`ledare_block` makes for a block drawn from its diagram (`layout =
"<block>.stk"`).

    bazel run //blocks/<block>:<block>_stick_edit -- [--in-place] EDIT...

where EDIT is `stick_edit`'s (stick_format.md, "Editing tracks"):
`move TRACK --above=OTHER`, `merge UPPER LOWER --order=upper,lower,...` or
`split TRACK NEW --below --wires=N,...`. It runs `stick_edit` with the
block's schema and its own parameters on each of its PDKs, the files that
the block's targets built (`name_<pdk>_parameters_binary`,
`name_<pdk>_schematic_circuit`), on the diagram in the source tree, which
makes the edit with `stick_frontend::edit`: a merge's wires as the block
stands them, and `resolve` of the result on each PDK. A variant's own
parameters are checked by its own build, which draws it from the edited
diagram. It prints the edited text, or with `--in-place` writes it into
the diagram, or prints why the edit is refused and exits 1.

Its own arguments, which the macro gives it before the user's, each file
by its path in the runfiles:

    --source=<path>            the diagram, from the workspace's root
    --stick-edit=<rlocation>   the program
    --descriptors=<rlocation>  the protos of the block's code
    --pdks=<pdk>,...           the block's PDKs, which type its formulas
    --pdk-descriptors=<rlocation>
    --parameters-text=<rlocation>
                               the block's built parameters on a PDK, whose
                               header names their message
    --variant=<name>:<pdk>:<parameters>:<circuit>:<images>:<descriptor> ...
                               the block on each PDK, its files'
                               rlocations
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.stick import diagram


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    for flag in (
        "--source",
        "--stick-edit",
        "--descriptors",
        "--pdks",
        "--pdk-descriptors",
        "--parameters-text",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--variant", action="append", default=[])
    args, edit = parser.parse_known_args(argv)
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if workspace is None:
        print(
            "stick_edit edits the diagram in the source tree: run it with `bazel run`",
            file=sys.stderr,
        )
        return 2
    text = _runfile(args.parameters_text)
    variants = []
    for given in args.variant:
        name, pdk, *files = given.split(":")
        variants.append(
            "--variant=" + ":".join([name, pdk, *(str(_runfile(f)) for f in files)])
        )
    ran = subprocess.run(
        [
            str(_runfile(args.stick_edit)),
            f"--descriptors={_runfile(args.descriptors)}",
            f"--message={diagram.message_of(text.read_text(), str(text))}",
            f"--pdks={args.pdks}",
            f"--pdk-descriptors={_runfile(args.pdk_descriptors)}",
            *variants,
            *(word for word in edit if word == "--in-place"),
            str(Path(workspace) / args.source),
            *(word for word in edit if word != "--in-place"),
        ],
        check=False,
    )
    return ran.returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
