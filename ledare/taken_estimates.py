# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a target takes of Ledare's estimates of one kind on one process, as
its extraction writes it (`TakenEstimates` in ledare/exceptions.proto,
`name_exceptions_extract` in ledare/ledare.bzl): the names that it declines
and its own figures, without reasons, which the programs that simulate or
compile answers read in place of arguments of each, so that an edit of a
reason or of what a program doesn't read leaves their inputs the same
(proposals/done/symbolic_block_macros.md, "Exceptions")."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from pathlib import Path

from ledare import exceptions_pb2


def read(paths: Iterable[str | Path]) -> tuple[frozenset[str], dict[str, float]]:
    """The names that the files at `paths` decline and the figures that
    they give, each a `TakenEstimates`, as one: ValueError of a name that
    they take more than once, declined or overridden."""
    declined: set[str] = set()
    overrides: dict[str, float] = {}
    for path in paths:
        found = exceptions_pb2.TakenEstimates.FromString(Path(path).read_bytes())
        for name in found.declined:
            if name in declined or name in overrides:
                raise ValueError(f"{path} takes {name} more than once")
            declined.add(name)
        for override in found.overridden:
            if override.estimate in declined or override.estimate in overrides:
                raise ValueError(f"{path} takes {override.estimate} more than once")
            overrides[override.estimate] = override.value
    return frozenset(declined), overrides


def message(
    declined: Iterable[str], overrides: Mapping[str, float]
) -> exceptions_pb2.TakenEstimates:
    """The `TakenEstimates` of `declined` and `overrides`, each sorted by
    name, as an extraction writes it."""
    return exceptions_pb2.TakenEstimates(
        declined=sorted(declined),
        overridden=[
            exceptions_pb2.TakenEstimate(estimate=name, value=value)
            for name, value in sorted(overrides.items())
        ],
    )
