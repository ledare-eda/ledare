# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Require figures from a hazard's answer without loading the sign-off
catalogue or its judging code. Drawing code can read the descriptor's
answers through this library without importing signoff.proto.

The judgment, and its words, are Rust's (figures.rs), which the rules' Rust
makes of the descriptor's answers too (proposals/done/rows_in_rust.md, step 5):
this module reads the answer, whose type is its caller's, and calls it
through ledare.layout._core."""

from __future__ import annotations

from typing import TypeVar

from google.protobuf.message import Message

from ledare.layout import _core

_Answer = TypeVar("_Answer", bound=Message)


def required(
    answer: _Answer,
    hazard: str,
    *,
    pdk: str,
    error: type[ValueError] = ValueError,
) -> _Answer:
    """Require a nonempty `limits` answer to `hazard`, naming the PDK and
    hazard in `error` otherwise. Return the answer with its original type,
    so a caller reads its typed `.limits`. Unset messages, decks and
    unchecked answers are not figures; callers that support those handle
    them before requiring figures. This validates the answer's form, not
    its particular rules, which its reader validates."""
    kind = answer.WhichOneof("answer")
    empty = kind == "limits" and not getattr(answer, "limits").ListFields()
    problem = _core.figures_problem(pdk, hazard, kind, empty)
    if problem is not None:
        raise error(problem)
    return answer
