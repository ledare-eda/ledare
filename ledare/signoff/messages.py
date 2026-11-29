# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""How sign-off's checks hand their messages to their crates, which read
them as their bytes (proposals/done/layout_in_rust.md, step 15a): a message of
the kind that the check reads, serialized; of anything else, the error that
the check's first read of it raised before the crate, so that a check
refuses what it refused, then a TypeError of what passes that read, as a
check reads its messages through protobuf alone."""

from __future__ import annotations

from google.protobuf.message import Message


def serialized(message: Message, kind: type[Message], first: str) -> bytes:
    """`message`, exactly a `kind`, as its bytes. Of an object of another
    type, a look-alike whose `__class__` claims `kind` among them, the error
    of reading its attribute `first`, which the check read first, or else a
    TypeError."""
    if type(message) is not kind:
        getattr(message, first)
        raise TypeError(f"a {type(message).__name__} isn't a {kind.__name__}")
    return message.SerializeToString()
