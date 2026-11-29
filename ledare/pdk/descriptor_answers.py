# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's descriptor's answers filled from Ledare's estimates that a set of
checks' programs reads, as a block takes those that the pool's planning
reads, as a file (descriptor_answers.proto): what the answers action
writes of them (`record`, answers.py) and what each of those programs reads
in place of filling them (`read`), the same `Taken`, its fills in their
order. It imports nothing of signoff.proto, as its readers load no sign-off
file (decisions/pdks_and_tools.md, "A check's figure that the PDK leaves
out is filled from Ledare's estimate ...")."""

from __future__ import annotations

from pathlib import Path

from ledare.pdk import check_estimates, descriptor_answers_pb2, planned_estimates
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity


def record(taken: planned_estimates.Taken) -> descriptor_answers_pb2.DescriptorAnswers:
    """`taken` as its file keeps it, its planned estimates in the order of
    their names."""
    found = descriptor_answers_pb2.DescriptorAnswers(
        answers=taken.filled.answers,
        fills=[fill.record for fill in taken.filled.fills],
    )
    for name in sorted({*taken.deratings, *taken.declined}):
        column = found.planned.add(estimate=name, declined=name in taken.declined)
        if name in taken.deratings:
            column.derating.CopyFrom(Quantity(value=taken.deratings[name], unit="1"))
        column.uncovered.extend(
            Quantity(value=celsius, unit="degC")
            for celsius in taken.declined.get(name, ())
        )
    return found


def of(answers: descriptor_answers_pb2.DescriptorAnswers) -> planned_estimates.Taken:
    """What `answers` keeps."""
    return planned_estimates.Taken(
        check_estimates.Filled(
            answers.answers,
            tuple(check_estimates.Fill.of(found) for found in answers.fills),
        ),
        {
            column.estimate: quantity.value_in(column.derating, "1")
            for column in answers.planned
            if not column.declined
        },
        {
            column.estimate: tuple(
                quantity.value_in(celsius, "degC") for celsius in column.uncovered
            )
            for column in answers.planned
            if column.declined
        },
    )


def read(path: Path) -> planned_estimates.Taken:
    """What the file at `path` keeps, as the answers action wrote it."""
    return of(descriptor_answers_pb2.DescriptorAnswers.FromString(path.read_bytes()))
