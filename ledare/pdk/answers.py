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
        [--taken-estimates=<path>] --out=<path>
    answers --descriptor=<pdk.binpb> --signoff-tool=<signoff_tool.binpb>
        [--estimate=<estimate_read.binpb> ...] --out=<path>

Given the PDK's sign-off file, its whole catalogue (`signoff.whole`)
filled from the estimates of a check's figures (`--estimate`, each a
`PdkEstimate`), as a SignoffAnswers; given the sign-off tool's own
configuration (`--signoff-tool`, a `SignoffToolConfig`, signoff_tool.proto),
it filled from them alike, with the fill's records in its `fills`, which the
toolbox's sign-off program reads in place of the catalogue filled
(proposals/pdk_packages.md, "Step 2's toolbox split", 2.17); otherwise its
descriptor's answers
(`DescriptorSignoff`) filled first from those that the pool's planning
reads (`--planned`), as the block takes them, which its extraction's file
of them gives (`--taken-estimates`, a `TakenEstimates`: the names that it
declines and its own figures, without reasons; none, or an empty file,
where it takes none, which writes the PDK's own file's bytes), then from the
others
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

from ledare import taken_estimates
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
    signoff_tool_pb2,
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


def signoff_tool(
    config: signoff_tool_pb2.SignoffToolConfig,
    estimated: Sequence[estimates_pb2.PdkEstimate],
) -> signoff_tool_pb2.SignoffToolConfig:
    """The sign-off tool's configuration `config`, a PDK's own file, with
    each figure of its hazards that it leaves out filled from `estimated`,
    as the catalogue's are (`check_estimates.filled`, which fills a hazard
    by its field's name, the catalogue's), and the fill's records in its
    `fills`, in the fill's order. Raises ValueError where `config` holds
    records of its own: they are the fill's."""
    if config.fills:
        raise ValueError(
            "the sign-off tool's configuration holds fills of its own: its "
            "`fills` are the estimates' records, which only the fill writes"
        )
    filled = check_estimates.filled(config, estimated)
    found = signoff_tool_pb2.SignoffToolConfig()
    found.CopyFrom(filled.answers)
    found.fills.extend(fill.record for fill in filled.fills)
    return found


def written(args: argparse.Namespace) -> bytes:
    """The file that the arguments ask for."""
    descriptor = pdk_pb2.Pdk.FromString(Path(args.descriptor).read_bytes())
    if args.signoff_tool:
        if args.signoff or args.planned or args.taken_estimates:
            raise ValueError(
                "the sign-off tool's configuration is filled from the estimates "
                "of its own hazards alone: --signoff, --planned and "
                "--taken-estimates are the catalogue's and the descriptor's "
                "answers'"
            )
        config = signoff_tool_pb2.SignoffToolConfig.FromString(
            Path(args.signoff_tool).read_bytes()
        )
        found = signoff_tool(
            config, parts(descriptor.name, args.estimate, estimates_pb2.PdkEstimate)
        )
        return found.SerializeToString(deterministic=True)
    if args.signoff:
        if args.planned or args.taken_estimates:
            raise ValueError(
                "the catalogue's readers read no estimate that the pool's "
                "planning reads: --planned and --taken-estimates are the "
                "descriptor's answers'"
            )
        filled = catalogue(
            descriptor,
            signoff_pb2.Signoff.FromString(Path(args.signoff).read_bytes()),
            parts(descriptor.name, args.estimate, estimates_pb2.PdkEstimate),
        )
        return signoff_answers.record(filled).SerializeToString(deterministic=True)

    part = estimate_part_pb2.EstimatePart
    declined, overrides = taken_estimates.read(
        [args.taken_estimates] if args.taken_estimates else []
    )
    taken = planned_estimates.take(
        descriptor,
        parts(descriptor.name, args.planned, part),
        parts(descriptor.name, args.estimate, part),
        declined,
        overrides,
    )
    return descriptor_answers.record(taken).SerializeToString(deterministic=True)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Writes a PDK's answers filled from the PDK package's estimates."
    )
    parser.add_argument("--descriptor", required=True)
    parser.add_argument("--signoff")
    parser.add_argument("--signoff-tool")
    parser.add_argument("--estimate", action="append", default=[])
    parser.add_argument("--planned", action="append", default=[])
    parser.add_argument("--taken-estimates")
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    Path(args.out).write_bytes(written(args))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
