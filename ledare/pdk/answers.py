# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes a PDK's answers that a set of checks' programs reads, filled from
Ledare's estimates as those programs filled them in their processes before,
with the fill's record: the program of an action of each PDK and set of
readers (answers.bzl), whose file each of them reads in place of filling
the answers (decisions/pdks_and_tools.md, "A check's figure that the PDK
leaves out is filled from Ledare's estimate ...").

    answers --descriptor=<pdk.binpb> --signoff=<signoff.binpb>
        [--estimate=<estimate_read.binpb> ...] --out=<path>
    answers --descriptor=<pdk.binpb> [--estimate=<estimate_read.binpb> ...]
        [--planned=<estimate_read.binpb> ...]
        [--declined-estimate=<estimate> ...]
        [--estimate-override=<estimate>|<value> ...] --out=<path>

Given the PDK's sign-off file, its whole catalogue (`signoff.whole`)
filled from the estimates of a check's figures (`--estimate`, each a
`PdkEstimate`), as a SignoffAnswers; otherwise its descriptor's answers
(`DescriptorSignoff`) filled first from those that the pool's planning
reads (`--planned`), as the block takes them, then from the others
(planned_estimates.py, `take`), each an `EstimatePart`, as a
DescriptorAnswers. The estimates are each the part of one that a program
reads (`<pdk>_<name>_read.binpb`), in the order that the action names
them, which is their names'. The files are named by their paths, as
Bazel's actions do, and the output is deterministic.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import TypeVar

from google.protobuf.message import Message

from ledare.pdk import (
    check_estimates,
    descriptor_answers,
    estimate_part_pb2,
    estimates,
    estimates_pb2,
    pdk_pb2,
    planned_estimates,
    signoff_answers,
    signoff_pb2,
)
from ledare.pdk import signoff as signoff_lib

_Estimate = TypeVar("_Estimate", bound=Message)


def catalogue(
    descriptor: pdk_pb2.Pdk,
    answers: signoff_pb2.Signoff,
    estimated: Sequence[estimates_pb2.PdkEstimate],
) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """The PDK's whole catalogue, its descriptor's answers with `answers`,
    its sign-off file's, filled from `estimated`."""
    return check_estimates.filled(signoff_lib.whole(descriptor, answers), estimated)


def parts(pdk: str, paths: Sequence[str], message: type[_Estimate]) -> list[_Estimate]:
    """The estimates of `pdk` at `paths`, each the part of one that a
    program reads, `<pdk>_<name>_read.binpb`, read as a `message`, as a
    program's loader reads them (`estimates.parsed`)."""
    return [
        estimates.parsed(
            pdk,
            Path(path).name.removeprefix(f"{pdk}_").removesuffix("_read.binpb"),
            Path(path).read_bytes(),
            message,
        )
        for path in paths
    ]


def written(args: argparse.Namespace) -> bytes:
    """The file that the arguments ask for."""
    descriptor = pdk_pb2.Pdk.FromString(Path(args.descriptor).read_bytes())
    if args.signoff:
        if args.planned or args.declined_estimate or args.estimate_override:
            raise ValueError(
                "the catalogue's readers read no estimate that the pool's "
                "planning reads: --planned, --declined-estimate and "
                "--estimate-override are the descriptor's answers'"
            )
        filled = catalogue(
            descriptor,
            signoff_pb2.Signoff.FromString(Path(args.signoff).read_bytes()),
            parts(descriptor.name, args.estimate, estimates_pb2.PdkEstimate),
        )
        return signoff_answers.record(filled).SerializeToString(deterministic=True)

    part = estimate_part_pb2.EstimatePart
    taken = planned_estimates.take(
        descriptor,
        parts(descriptor.name, args.planned, part),
        parts(descriptor.name, args.estimate, part),
        args.declined_estimate,
        planned_estimates.overrides(args.estimate_override),
    )
    return descriptor_answers.record(taken).SerializeToString(deterministic=True)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Writes a PDK's answers filled from Ledare's estimates."
    )
    parser.add_argument("--descriptor", required=True)
    parser.add_argument("--signoff")
    parser.add_argument("--estimate", action="append", default=[])
    parser.add_argument("--planned", action="append", default=[])
    parser.add_argument("--declined-estimate", action="append", default=[])
    parser.add_argument("--estimate-override", action="append", default=[])
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    Path(args.out).write_bytes(written(args))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
