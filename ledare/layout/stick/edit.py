# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
the diagram, or prints why the edit is refused and exits 1. It edits the
diagram in the workspace that `bazel run` runs in, so it refuses, exit 2,
before it reads or writes anything, a block of another module's
repository, whose sources aren't there.

Its own arguments, which the macro gives it before the user's, each file
by its path in the runfiles:

    --source=<path>            the diagram, from the workspace's root
    --repository=<name>        of a block of another module, its
                               repository's canonical name, which the
                               edit refuses
    --stick-edit=<rlocation>   the program
    --descriptors=<rlocation>  the protos of the block's code
    --message=<full.Name>      the block's parameters message full name
    --pdks=<pdk>,...           the block's PDKs, which type its formulas
    --pdk-descriptors=<rlocation>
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
from typing import Any

from python.runfiles import runfiles


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class Repository(argparse.Action):
    """`--repository`, of another module's block: given once, as the macro
    gives it, and not empty, so that a later one, as a user's argument,
    can't name none and let the tool read and write the workspace's file:
    a block's `<block>_stick_edit`'s and its `<block>_stick_pin`'s
    (ledare/layout/stick/pin/pin.py)."""

    def __call__(
        self,
        parser: argparse.ArgumentParser,
        namespace: argparse.Namespace,
        values: str | Sequence[Any] | None,
        option_string: str | None = None,
    ) -> None:
        if getattr(namespace, self.dest):
            parser.error("--repository is given twice")
        if not values:
            parser.error(
                "--repository is empty: it names the repository of another "
                "module's block, whose diagram the tool refuses"
            )
        setattr(namespace, self.dest, values)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    for flag in (
        "--source",
        "--stick-edit",
        "--descriptors",
        "--message",
        "--pdks",
        "--pdk-descriptors",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--pdk-descriptors-file", default="")
    parser.add_argument("--variant", action="append", default=[])
    parser.add_argument("--repository", action=Repository, default="")
    args, edit = parser.parse_known_args(argv)
    if args.repository:
        print(
            f"stick_edit edits {args.source} in the workspace that `bazel run` runs "
            f"in, but this block is of another module, @@{args.repository}, whose "
            "sources aren't there: edit its diagram in that module's own workspace",
            file=sys.stderr,
        )
        return 2
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if workspace is None:
        print(
            "stick_edit edits the diagram in the source tree: run it with `bazel run`",
            file=sys.stderr,
        )
        return 2
    pdk_descriptors_by_name: dict[str, str] = {}
    if args.pdk_descriptors_file:
        for line in _runfile(args.pdk_descriptors_file).read_text().splitlines():
            pdk_name, sep, rloc = line.removeprefix("--pdk-descriptor=").partition("=")
            if not sep or not pdk_name or not rloc:
                parser.error(f"invalid --pdk-descriptors-file entry {line!r}")
            pdk_descriptors_by_name[pdk_name] = rloc
    variants = []
    for given in args.variant:
        name, pdk, *files = given.split(":")
        if len(files) == 3:
            if pdk not in pdk_descriptors_by_name:
                parser.error(f"no PDK descriptor in --pdk-descriptors-file for {pdk!r}")
            files.append(pdk_descriptors_by_name[pdk])
        variants.append(
            "--variant=" + ":".join([name, pdk, *(str(_runfile(f)) for f in files)])
        )
    ran = subprocess.run(
        [
            str(_runfile(args.stick_edit)),
            f"--descriptors={_runfile(args.descriptors)}",
            f"--message={args.message}",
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
