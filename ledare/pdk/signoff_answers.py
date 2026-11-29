# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's catalogue filled from Ledare's estimates that a set of checks'
programs reads, as a file (signoff_answers.proto): what the answers
action writes of a fill (`record`, answers.py) and what each of those
programs reads in place of filling it (`read`), the same `Filled`, its
fills in their order (decisions/pdks_and_tools.md, "A check's figure that
the PDK leaves out is filled from Ledare's estimate ...")."""

from __future__ import annotations

from pathlib import Path

from ledare.pdk import check_estimates, signoff_answers_pb2, signoff_pb2


def record(
    filled: check_estimates.Filled[signoff_pb2.Signoff],
) -> signoff_answers_pb2.SignoffAnswers:
    """`filled` as its file keeps it."""
    return signoff_answers_pb2.SignoffAnswers(
        answers=filled.answers, fills=[fill.record for fill in filled.fills]
    )


def of(
    answers: signoff_answers_pb2.SignoffAnswers,
) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """The fill that `answers` keeps."""
    return check_estimates.Filled(
        answers.answers,
        tuple(check_estimates.Fill.of(found) for found in answers.fills),
    )


def read(path: Path) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """The fill that the file at `path` keeps, as the answers action wrote
    it."""
    return of(signoff_answers_pb2.SignoffAnswers.FromString(path.read_bytes()))
