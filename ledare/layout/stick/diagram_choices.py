"""What a stick diagram's lowering chose, in the diagram's names
(choices.proto's `DiagramChoices`; proposals/done/stick_blocks.md, 6e): each of
the lowering's records of its open choices as it reports them
(lowering.proto's `Choices`), with each name in it at its place in the
diagram, as the expansion's provenance and index place the graph's names,
the rows' objects and the frames, and, of a room and of a gap, the
statement that would state it (stick_format.md, "Stating a choice"):

- a room by its choice's name, its group's first via's, which stands for
  the vias that choose with it, each of them at its join, with the `cuts`
  of the room's way, and each join with it written on it;
- an order by its two items, and a side by its via and its item, or the
  existing geometry that it names, with no statement, as Stick states
  neither ("Decided", 9);
- a gap between bands by their definitions, with the `exact_gap` of their
  labels at its nm;
- a gap between frames by their definitions, with the `exact_gap` of
  their labels, `<label>` in the stead of a frame's that has none, which
  the designer writes once they label the frame there.

It reads the expansion and the text of the file that the drawing read, its
derived source, and nothing else, as the drawing program does, which
writes it beside the cell (draw/choices.rs, `reported`), as text
(`text_of`)."""

from __future__ import annotations

import re

from google.protobuf import text_format

from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.stick import choices_pb2
from ledare.layout.stick.expansion import expansion_pb2

# What a side names the shapes drawn before the routing that no object
# holds, which the diagram places nowhere (statements.proto's `Sided`).
EXISTING = "existing geometry"

# What a frame's gap's statement writes in the stead of a frame's label
# where the frame has none, for the designer to write.
LABEL = "<label>"

# The `cuts` that states each way of a room's (stick_format.md, "Stating a
# choice").
_CUTS = {
    lowering_pb2.CutChoice.X: "two_x",
    lowering_pb2.CutChoice.Y: "two_y",
    lowering_pb2.CutChoice.ONE_CUT: "one",
}

# A join's text that `cuts` is written on: a call of a join that makes a
# via, after its label where it has one, or a column's label alone. A label
# is a Python identifier, as Stick's front end parses the text as Python's
# (ruff_python_parser), Unicode letters among them: a word that starts with
# no digit, which `str.isidentifier` then holds to Python's rule. The
# patterns are of text, not bytes, so that `\w` is Unicode's.
_CALL = re.compile(
    r"(?:(?P<label>[^\W\d]\w*) := )?(?P<word>contacts|gate|via)"
    r"\((?P<arguments>.*)\)",
    re.DOTALL,
)


def reported(
    choices: lowering_pb2.Choices,
    expanded: expansion_pb2.Expanded,
    source: str,
    text: bytes,
    subcell: str = "",
) -> choices_pb2.DiagramChoices:
    """`choices`, a lowering's of `expanded`, in the diagram's names, each
    name at its place in `text`, the file named `source` that `expanded`
    was expanded from: its records each as it is, in the lowering's order;
    of `subcell`, by its def's name, where it is a subcell's own."""
    traced = {o.name: o for o in expanded.provenance}
    # Each row's band, at its definition, which every object of the row's
    # is traced to (`Origin.row`).
    bands: dict[str, expansion_pb2.Origin] = {}
    for o in expanded.provenance:
        if o.row and o.row not in bands:
            bands[o.row] = o
    frames = {f.name: f for f in expanded.frames if f.name}

    def at(name: str, start: int, end: int, what: str) -> choices_pb2.Place:
        line, column = _line_column(text, start)
        return choices_pb2.Place(
            name=name, line=line, column=column, start=start, end=end, what=what
        )

    def place(name: str) -> choices_pb2.Place:
        origin = traced.get(name)
        if origin is None:
            return choices_pb2.Place(name=name)
        return at(name, origin.start, origin.end, origin.what)

    def band(name: str) -> choices_pb2.Place:
        origin = bands.get(name)
        if origin is None:
            return choices_pb2.Place(name=name)
        return at(name, origin.start, origin.end, f"the band `{name}`")

    def labelled(name: str) -> bool:
        """Whether the band of the row `name` is labelled so, as its
        definition starts with its label: a band without one has a name of
        the rows' own, which no statement takes."""
        origin = bands.get(name)
        written = text[origin.start : origin.end].decode() if origin else ""
        return re.match(re.escape(name) + r"\s*:=", written) is not None

    def frame(name: str) -> tuple[choices_pb2.Place, str]:
        found = frames.get(name)
        if found is None:
            return choices_pb2.Place(name=name), LABEL
        if found.label:
            what = f"the frame `{found.label}`"
        else:
            what = (
                "a frame without a label, which the rows' declarations name by "
                f"its top labelled band's label, `{name}`: label it here "
                f"(`{LABEL} := frame(...)`) to state its gap"
            )
        return at(name, found.start, found.end, what), found.label or LABEL

    found = choices_pb2.DiagramChoices(subcell=subcell, source=source)
    for room in choices.rooms:
        cuts = f'cuts = "{_CUTS[room.way]}"'
        found.rooms.add(
            taken=room,
            choice=place(room.choice),
            cuts=cuts,
            vias=[
                choices_pb2.RoomJoin(
                    via=place(v.via), join=_join(text, traced.get(v.via), cuts)
                )
                for v in room.vias
            ],
        )
    for order in choices.orders:
        found.orders.add(
            taken=order,
            first=place(order.order.first),
            second=place(order.order.second),
        )
    for side in choices.sides:
        other = (
            choices_pb2.Place(
                name=EXISTING,
                what="the shapes drawn before the routing that no object holds",
            )
            if side.other == EXISTING
            else place(side.other)
        )
        found.sides.add(taken=side, via=place(side.via), other=other)
    for gap in choices.gaps:
        statement = (
            f"exact_gap({gap.upper}, {gap.lower}, {gap.nm})"
            if labelled(gap.upper) and labelled(gap.lower)
            else ""
        )
        found.gaps.add(
            taken=gap, upper=band(gap.upper), lower=band(gap.lower), statement=statement
        )
    for gap in choices.frame_gaps:
        (left, left_label), (right, right_label) = frame(gap.left), frame(gap.right)
        found.frame_gaps.add(
            taken=gap,
            left=left,
            right=right,
            statement=f"exact_gap({left_label}, {right_label}, {gap.nm})",
        )
    return found


def _join(text: bytes, origin: expansion_pb2.Origin | None, cuts: str) -> str:
    """The join that makes a via, at `origin` in `text`, with `cuts`
    written on it, on one line: a `contacts`, `gate` or `via` call with
    the keyword after its arguments, or a column's label, as a wire's or a
    rail's list joins the column, in a `via` of its own; "" where it is
    neither, or writes a `cuts` already, as a formula may for some
    variants."""
    if origin is None:
        return ""
    written = one_line(text[origin.start : origin.end].decode())
    if written.isidentifier():
        return f"via({written}, {cuts})"
    call = _CALL.fullmatch(written)
    if call is None or re.search(r"\bcuts\s*=", call["arguments"]):
        return ""
    label = call["label"]
    if label is not None and not label.isidentifier():
        return ""
    labelled = f"{label} := " if label is not None else ""
    return f"{labelled}{call['word']}({call['arguments']}, {cuts})"


def one_line(text: str) -> str:
    """A call's text, `text`, on one line, as a message quotes it: each run
    of whitespace one space, none after an opening bracket or before a
    closing one, and a trailing comma before it dropped, as the formatter
    adds one where it wraps the call."""
    one = re.sub(r"\s+", " ", text)
    one = re.sub(r"([(\[{]) ", r"\1", one)
    return re.sub(r",? ([)\]}])", r"\1", one)


def _line_column(text: bytes, offset: int) -> tuple[int, int]:
    """The line and the column, each from 1, the column in characters, of
    the byte `offset` in `text`, as a diagnostic names a place."""
    offset = min(offset, len(text))
    start = text.rfind(b"\n", 0, offset) + 1
    return text.count(b"\n", 0, offset) + 1, len(text[start:offset].decode()) + 1


def text_of(found: choices_pb2.DiagramChoices) -> str:
    """`found` as its file holds it, with the header that names its
    message."""
    return (
        "# proto-file: ledare/layout/stick/choices.proto\n"
        "# proto-message: ledare.stick.DiagramChoices\n"
        + text_format.MessageToString(found)
    )
