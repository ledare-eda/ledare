# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The words of what a stick diagram's lowering chose (choices.proto's
`DiagramChoices`; proposals/done/stick_blocks.md, 6e), which the drawing
program reports beside the cell (draw/choices.rs, `reported`): what a side
names the shapes drawn before the routing that no object holds
(`EXISTING`), what a frame's gap's statement writes in the stead of a
frame's label where it has none (`LABEL`), a call's text on one line, as a
message quotes it (`one_line`), and the report as its file holds it
(`text_of`)."""

from __future__ import annotations

import re

from google.protobuf import text_format

from ledare.layout.stick import choices_pb2

# What a side names the shapes drawn before the routing that no object
# holds, which the diagram places nowhere (statements.proto's `Sided`).
EXISTING = "existing geometry"

# What a frame's gap's statement writes in the stead of a frame's label
# where the frame has none, for the designer to write.
LABEL = "<label>"


def one_line(text: str) -> str:
    """A call's text, `text`, on one line, as a message quotes it: each run
    of whitespace one space, none after an opening bracket or before a
    closing one, and a trailing comma before it dropped, as the formatter
    adds one where it wraps the call."""
    one = re.sub(r"\s+", " ", text)
    one = re.sub(r"([(\[{]) ", r"\1", one)
    return re.sub(r",? ([)\]}])", r"\1", one)


def text_of(found: choices_pb2.DiagramChoices) -> str:
    """`found` as its file holds it, with the header that names its
    message."""
    return (
        "# proto-file: ledare/layout/stick/choices.proto\n"
        "# proto-message: ledare.stick.DiagramChoices\n"
        + text_format.MessageToString(found)
    )
