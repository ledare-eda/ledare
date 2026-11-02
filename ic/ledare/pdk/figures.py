"""Require figures from a hazard's answer without loading the sign-off
catalogue or its judging code. Drawing code can read the descriptor's
answers through this library without importing signoff.proto."""

from __future__ import annotations

from typing import TypeVar

from google.protobuf.message import Message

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
    name = f"{pdk}'s {hazard.replace('_', ' ')} (signoff.{hazard})"
    if kind != "limits":
        how = {
            None: "is unanswered",
            "deck": "is answered by a deck",
            "unchecked": "is answered as unchecked",
        }.get(kind, f"is answered by {kind}")
        raise error(f"{name} {how}; this reader requires figures")
    if not getattr(answer, "limits").ListFields():
        raise error(f"{name} has empty figures; this reader requires figures")
    return answer
