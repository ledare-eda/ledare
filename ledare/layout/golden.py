"""Golden hashes of what layout code draws (golden.proto).

A golden test draws its entries, puts each in its canonical form (a
`Drawing`: the cells, each with every field of its geometry, those whose
order means nothing sorted, what was drawn of each device, the bounding
box, the rows' description and the orders that the layout's pictures'
draw completed), hashes what it draws, its description and those orders
apart, and compares the hashes and a few facts with its golden file. An
entry that can't be drawn records its error instead, word for word, so
that errors are pinned too. `main`
runs a test: it reports each entry that changed and how, and writes the
golden file it would have written into the test's outputs; or, run with
`--update` through `bazel run`, it writes the golden file into the source
tree. See "Changing what layout code draws" in docs/layout.md.

    <test> --golden=<rlocation> --source=<path in the workspace>
           --target=<label> [--update [--written=<file>]] [--dump=<dir>]

`--golden` is missing if the file doesn't exist yet; `--written` appends
the path in the workspace of the golden file that `--update` wrote, a line,
to a file (golden_update's, which formats those files); `--dump` writes each
drawn entry's Drawing as a textproto into a directory, with a shape per
line, to diff two of them.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import sys
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from itertools import islice
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.cell import Cell, Pin, Shape
from ledare.layout.geometry import Rect

# Updates every golden file at once.
UPDATE_ALL = "bazel run //ledare/layout:golden_update"


@dataclass(frozen=True)
class Shard:
    """A Bazel shard's round-robin share of an ordered entry list."""

    count: int = 1
    index: int = 0

    def __post_init__(self) -> None:
        if self.count <= 0 or not 0 <= self.index < self.count:
            raise ValueError("invalid test shard coordinates")

    @classmethod
    def from_env(cls) -> Shard:
        """Read Bazel's coordinates and acknowledge support for sharding."""
        shard = cls(
            count=int(os.environ.get("TEST_TOTAL_SHARDS", "1")),
            index=int(os.environ.get("TEST_SHARD_INDEX", "0")),
        )
        status_file = os.environ.get("TEST_SHARD_STATUS_FILE")
        if status_file:
            Path(status_file).touch()
        return shard

    def select[T](self, entries: Iterable[T]) -> Iterator[T]:
        """Select entries before evaluating any expensive layout callbacks."""
        return islice(entries, self.index, None, self.count)


@dataclass(frozen=True)
class Entry:
    """What a test drew for one entry, by name: a Drawing, or the error
    that kept it from being drawn."""

    name: str
    drawing: golden_pb2.Drawing | None = None
    error: str = ""


def drawn(name: str, drawing: golden_pb2.Drawing) -> Entry:
    return Entry(name, drawing=drawing)


# A source location in an error's text, `strongarm_layout.py:128:`.
_SOURCE_LINE = re.compile(r"(\b[\w.-]+\.py):\d+\b")

# A diagnostic of a schematic's front end, a drawn schematic's (`.schi`) or
# a script's (`.schi.star`), as `file_format::render` writes it: the file's path,
# line and column, the message, which may hold lines of its own (a `why` of
# paragraphs, a `fail` of several lines), then the line of the file and
# carets under what it names. Each `called here` of a script's function is
# one too. The message is its fewest lines that a line of the file and a
# line of carets follow, none of them the place of a diagnostic.
_RENDERED = re.compile(
    r"(\b[\w.-]+\.(?:schi|star)):\d+:\d+:"
    r"([^\n]*(?:\n(?![\w./-]+\.(?:schi|star):\d+:\d+:)[^\n]*)*?)"
    r"\n[^\n]*\n *\^+(?=\n|$)"
)
# A place in such a file that no line and carets follow, its line and
# column, or its line alone, as a script's row's source
# (`x.stk.star:35`), which the rows' errors name.
_PLACE = re.compile(r"(\b[\w.-]+\.(?:schi|star)):\d+(?::\d+)?\b")


def failed(name: str, error: Exception) -> Entry:
    """An entry that can't be drawn, with the error's type and text. A
    source location in the text keeps its file but not its line, so that
    editing a block's source above it doesn't change the golden: a Python
    file's line, and a schematic file's or a script's line and column, with
    the line of the file and the carets that its front end prints under
    them, or its line alone, as a script's row's source; its messages,
    every line of each, and the values in them stay."""
    text = _SOURCE_LINE.sub(r"\1", f"{type(error).__name__}: {error}")
    text = _PLACE.sub(r"\1", _RENDERED.sub(r"\1:\2", text))
    return Entry(name, error=text)


def cell_drawing(
    cell: Cell,
    devices: Mapping[str, int],
    description: str,
    completed: Iterable[str] = (),
) -> golden_pb2.Drawing:
    """The canonical form of a finished layout: `cell` and the cells below
    it, what was drawn of each device of `cell`, its rows' description, and
    the orders that its pictures' draw `completed` (Layout.completed). A
    ValueError for a cell that places a subcell's cell (`Cell.subcell`),
    which its `finish` holds placed and no file holds; a subcell's own
    drawing's cell, a cut, is drawn as any cell is."""
    placed = sorted(
        f"{path}/{i.name}" if path else i.name
        for path, c in cell.walk()
        for i in c.instances
        if i.cell.subcell
    )
    if placed:
        raise ValueError(
            f"{cell.name}: it places the subcell {', '.join(placed)}, which its "
            "`finish` holds placed through its checks and then flattens, so no "
            'golden drawing holds it placed (stick_format.md, "Subcells")'
        )
    cells = cell.cells()
    return golden_pb2.Drawing(
        cells=canonical_cells(cells[name].proto() for name in cells),
        devices=_devices(devices),
        bbox=cell.bbox.proto(),
        description=description,
        completed=sorted(completed),
    )


def canonical_cells(cells: Iterable[cell_pb2.Cell]) -> list[cell_pb2.Cell]:
    """`cells` as a Drawing has them: sorted by name, each in its canonical
    form."""
    return [_canonical(c) for c in sorted(cells, key=lambda c: c.name)]


def shapes_drawing(
    shapes: Iterable[Shape],
    pins: Iterable[Pin],
    devices: Mapping[str, int],
    bbox: Rect,
    description: str,
    dummies: Sequence[circuit_pb2.Mosfet] = (),
) -> golden_pb2.Drawing:
    """The canonical form of rows drawn on their own, as one cell without a
    name, with the `dummies` that they report named in turn as
    `Layout.finish` names them in a cell, `dummy1`, `dummy2`, ...; rows
    without dummies give the bytes that they gave before rows reported
    them."""
    geometry = cell_pb2.Geometry(
        shapes=[
            cell_pb2.Shape(layer=s.layer, net=s.net, rect=s.rect.proto())
            for s in shapes
        ],
        pins=[
            cell_pb2.Pin(net=p.net, layer=p.layer, rect=p.rect.proto()) for p in pins
        ],
        dummies=[
            circuit_pb2.Device(name=f"dummy{k}", mosfet=m)
            for k, m in enumerate(dummies, 1)
        ],
    )
    return golden_pb2.Drawing(
        cells=[_canonical(cell_pb2.Cell(geometry=geometry))],
        devices=_devices(devices),
        bbox=bbox.proto(),
        description=description,
    )


def _rect(rect: cell_pb2.Rect) -> tuple[int, int, int, int]:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _serialized(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


# The repeated fields of a Geometry whose order means nothing, each with the
# key that the canonical form sorts it by: the generator's order (cell.proto)
# is the order in which it was drawn, which a refactor may change without
# changing what is drawn. A record or a block's statement is sorted by its
# bytes. The repeated fields inside them keep their order, which may mean
# something (a transistor row's groups, left to right), and so does a
# repeated field of Geometry that isn't named here, such as one added later:
# it is hashed as made, so that a change of its order shows rather than
# hides. Name a field here once its order is known to mean nothing.
# `abutting` isn't, though its order means nothing: cell.py writes it in one
# canonical order (top, bottom, left, right), and it holds no messages.
_SORTED: dict[str, Callable[[Any], Any]] = {
    "shapes": lambda s: (s.layer, s.net, *_rect(s.rect), s.relaxed_strip, s.scope),
    "placements": lambda p: p.name,
    "pins": lambda p: (p.net, p.layer, *_rect(p.rect)),
    "dummies": lambda d: d.name,
    "single_cuts": _serialized,
    "named_cuts": _serialized,
    "least_widths": _serialized,
    "no_end_pads": _serialized,
    "g13_lines": _serialized,
    "end_pad_outcomes": _serialized,
    "g13_outcomes": _serialized,
    "guard_rings": _serialized,
    "no_matched_enclosures": _serialized,
    "least_rows": _serialized,
    "open_layers": _serialized,
    "tap_rows": _serialized,
    "transistor_rows": _serialized,
    "allow_unrelated_conductors": _serialized,
    "gaps_alike": _serialized,
    "subcells": lambda s: s.path,
}

# The repeated fields of a flattened subcell's scope (`Geometry.subcells`)
# whose order means nothing, sorted by their bytes, as the cell's own
# records are.
_SCOPE_SORTED = (
    "transistor_rows",
    "tap_rows",
    "guard_rings",
    "least_rows",
    "gaps_alike",
    "single_cuts",
    "no_end_pads",
    "least_widths",
    "named_cuts",
    "allow_unrelated_conductors",
)


def _canonical(cell: cell_pb2.Cell) -> cell_pb2.Cell:
    """`cell` whole, with every field that it sets, its repeated fields
    whose order means nothing sorted (`_SORTED`), and its shapes without
    what drew them (`source`)."""
    canonical = cell_pb2.Cell()
    canonical.CopyFrom(cell)
    body = canonical.WhichOneof("body")
    if body == "external_gds":
        canonical.external_gds.pins.sort(key=_SORTED["pins"])
        return canonical
    if body != "geometry":
        return canonical
    geometry = canonical.geometry
    for name, key in _SORTED.items():
        getattr(geometry, name).sort(key=key)
    for scope in geometry.subcells:
        for name in _SCOPE_SORTED:
            getattr(scope, name).sort(key=_serialized)
    # What drew a shape (`source`) is checking metadata, which the checks
    # read to attribute what they find, and nothing that GDS has. Whether it
    # is a strip that G13's relaxation added (`relaxed_strip`) is kept: GDS
    # writes its net's metal on its layer merged into polygons where one is
    # (gds.py), so that it changes what is written.
    for shape in geometry.shapes:
        shape.ClearField("source")
    return canonical


def _devices(devices: Mapping[str, int]) -> list[golden_pb2.DeviceDrawn]:
    return [
        golden_pb2.DeviceDrawn(device=device, count=devices[device])
        for device in sorted(devices)
    ]


def _sha256(content: bytes) -> str:
    return hashlib.sha256(content).hexdigest()


def _component_hashes(drawn: golden_pb2.Drawing) -> tuple[str, str, str]:
    """Hashes of pins, geometry and remaining drawing data. The projections
    retain the canonical cell order and hierarchy; placement transforms
    affect both pins and geometry. External GDS is opaque geometry, while
    its declared pins are hashed just as generated cells' pins are.

    These supplement, and never replace or alter, the complete hash.
    """
    pins = golden_pb2.Drawing(cells=drawn.cells)
    shapes = golden_pb2.Drawing(cells=drawn.cells)
    other = golden_pb2.Drawing()
    other.CopyFrom(drawn)
    for pin_cell, shape_cell, other_cell in zip(
        pins.cells, shapes.cells, other.cells, strict=True
    ):
        if pin_cell.HasField("geometry"):
            # Construct only the selected fields, leaving new geometry
            # fields in `other` automatically rather than losing coverage.
            pin_cell.geometry.CopyFrom(
                cell_pb2.Geometry(
                    pins=pin_cell.geometry.pins,
                    placements=pin_cell.geometry.placements,
                )
            )
            shape_cell.geometry.CopyFrom(
                cell_pb2.Geometry(
                    shapes=shape_cell.geometry.shapes,
                    placements=shape_cell.geometry.placements,
                )
            )
            for field in ("pins", "shapes", "placements"):
                other_cell.geometry.ClearField(field)
        elif pin_cell.HasField("external_gds"):
            pin_cell.external_gds.CopyFrom(
                cell_pb2.ExternalGds(pins=pin_cell.external_gds.pins)
            )
            shape_cell.external_gds.ClearField("pins")
            for field in ("pins", "gds", "cell"):
                other_cell.external_gds.ClearField(field)
    return (
        _sha256(pins.SerializeToString(deterministic=True)),
        _sha256(shapes.SerializeToString(deterministic=True)),
        _sha256(other.SerializeToString(deterministic=True)),
    )


def golden(entry: Entry) -> golden_pb2.Golden:
    """`entry` as its golden file has it: the hashes of what its Drawing
    draws, of its description and of the orders that draw completed, and
    facts about what it draws; or its error."""
    if entry.drawing is None:
        return golden_pb2.Golden(name=entry.name, error=entry.error)
    drawing = entry.drawing
    drawn = golden_pb2.Drawing()
    drawn.CopyFrom(drawing)
    drawn.ClearField("description")
    drawn.ClearField("completed")
    pins_hash, shapes_hash, other_hash = _component_hashes(drawn)
    description = drawing.description
    completed = "".join(f"{order}\n" for order in drawing.completed)
    geometries = [c.geometry for c in drawing.cells if c.HasField("geometry")]
    pins = sum(len(c.external_gds.pins) for c in drawing.cells)
    box = drawing.bbox
    facts = golden_pb2.Golden(
        name=entry.name,
        drawn=golden_pb2.Drawn(
            sha256=_sha256(drawn.SerializeToString(deterministic=True)),
            pins_sha256=pins_hash,
            shapes_sha256=shapes_hash,
            other_sha256=other_hash,
            shapes=sum(len(g.shapes) for g in geometries),
            pins=pins + sum(len(g.pins) for g in geometries),
            cells=len(drawing.cells),
            bbox=golden_pb2.BoxUm(
                x0=box.x0 / 1000, y0=box.y0 / 1000, x1=box.x1 / 1000, y1=box.y1 / 1000
            ),
            description_sha256=_sha256(description.encode()) if description else "",
            completed_sha256=_sha256(completed.encode()) if completed else "",
        ),
    )
    if drawing.completed:
        facts.drawn.completed = len(drawing.completed)
    return facts


def text(entries: Sequence[golden_pb2.Golden], target: str) -> str:
    """A golden file of `entries`, one per line, from test `target`."""
    header = [
        "# proto-file: ledare/layout/golden.proto",
        "# proto-message: ledare.GoldenFile",
        "#",
        "# Golden hashes of what layout code draws, an entry per line: the",
        "# SHA-256 of the whole drawing and its pins, shapes and other data,",
        "# facts about it,",
        "# and the SHA-256 of its rows' description; or why it can't be",
        "# drawn. Written by",
        f"#   {target}",
        "# After a change to what layout code draws, update every golden",
        "# file with",
        f"#   {UPDATE_ALL}",
        '# See "Changing what layout code draws" in docs/layout.md.',
    ]
    lines = [
        f"entries {{ {text_format.MessageToString(e, as_one_line=True)} }}"
        for e in entries
    ]
    # A blank line between the header and the entries; none after a header
    # without entries, whose file would otherwise end in a blank line, which
    # the textproto check refuses.
    return "\n".join(header + ([""] + lines if lines else [])) + "\n"


def parse(content: str) -> list[golden_pb2.Golden]:
    file = golden_pb2.GoldenFile()
    text_format.Parse(content, file)
    return list(file.entries)


# The most characters of an error that a line about it shows.
_LIMIT = 160


def _shortened(text: str) -> str:
    return text if len(text) <= _LIMIT else text[: _LIMIT - 3] + "..."


def _shown(error: str) -> str:
    """`error` on one line, its line breaks as "\\n", shortened. Its first
    line alone wouldn't do: `Layout.finish` gives only the cell's name there,
    and what is wrong (a short, an open) on the lines below."""
    return _shortened(error.replace("\n", "\\n"))


def _errors(old: str, new: str) -> str:
    """How error `new` differs from `old`: both as `_shown` shows them; or,
    if those are alike (the errors differ further on), both from a little
    before where they first differ."""
    a, b = _shown(old), _shown(new)
    if a != b:
        return f"another error: {b} (was: {a})"
    alike = len(os.path.commonprefix([old, new]))
    start = max(alike - 40, 0)

    def rest(error: str) -> str:
        cut = "..." if start else ""
        return cut + _shown(error[start:])

    return (
        f"another error, alike in its first {alike} characters: "
        f"{rest(new)} (was: {rest(old)})"
    )


def _box(box: golden_pb2.BoxUm) -> str:
    return f"({box.x0:g}, {box.y0:g}) to ({box.x1:g}, {box.y1:g}) um"


def _summary(entry: golden_pb2.Golden) -> str:
    if entry.HasField("drawn"):
        return f"{entry.drawn.shapes} shapes, {_box(entry.drawn.bbox)}"
    return f"fails: {_shown(entry.error)}"


def _components_change(a: golden_pb2.Drawn, b: golden_pb2.Drawn) -> str:
    fields = ("pins_sha256", "shapes_sha256", "other_sha256")
    old = [getattr(a, field) for field in fields]
    new = [getattr(b, field) for field in fields]
    if old == new:
        return ""
    if not all(old) or not all(new):
        drawing = "the drawing differs; " if a.sha256 != b.sha256 else ""
        return drawing + "component hashes missing or added: update the golden file"
    if a.sha256 == b.sha256:
        return "component hashes differ, the whole drawing doesn't"
    changed = [
        name
        for name, before, after in zip(
            ("pins", "shapes/geometry", "other drawing data"), old, new, strict=True
        )
        if before != after
    ]
    only = "only " if len(changed) == 1 else ""
    return only + " and ".join(changed) + " differ"


def _change(old: golden_pb2.Golden, new: golden_pb2.Golden) -> str:
    """How `new` differs from `old`, for people: which facts about what it
    draws changed, or that it draws something else with the same facts, and
    whether its description, or the orders that its pictures' draw
    completed, changed."""
    if old.HasField("drawn") and new.HasField("drawn"):
        a, b = old.drawn, new.drawn
        changes = [
            f"{fact} {getattr(a, fact)} -> {getattr(b, fact)}"
            for fact in ("shapes", "pins", "cells")
            if getattr(a, fact) != getattr(b, fact)
        ]
        if a.bbox != b.bbox:
            changes.append(f"bbox {_box(a.bbox)} -> {_box(b.bbox)}")
        drawing = a.sha256 != b.sha256
        components = _components_change(a, b)
        if components:
            changes.append(components)
        elif drawing and not changes:
            changes.append("the drawing differs, its facts don't")
        described = a.description_sha256 != b.description_sha256
        completed = a.completed_sha256 != b.completed_sha256
        counts = (
            f" ({a.completed} -> {b.completed})"
            if completed and a.completed != b.completed
            else ""
        )
        if drawing:
            if described:
                changes.append("the description differs too")
            if completed:
                changes.append(f"the orders that draw completed differ too{counts}")
        elif described or completed:
            apart = " and ".join(
                what
                for what, differs in (
                    ("the description", described),
                    ("the orders that draw completed", completed),
                )
                if differs
            )
            verb = "differ" if completed else "differs"
            changes.append(f"only {apart} {verb}{counts}, not the drawing")
        return "; ".join(changes)
    if old.HasField("drawn"):
        return f"drawn before ({_summary(old)}), now {_summary(new)}"
    if new.HasField("drawn"):
        return f"failed before ({_shown(old.error)}), now drawn: {_summary(new)}"
    return _errors(old.error, new.error)


def differences(
    old: Sequence[golden_pb2.Golden], new: Sequence[golden_pb2.Golden]
) -> list[str]:
    """Each entry that differs between `old` and `new`, and how."""
    names = [e.name for e in old]
    found = [
        f"{name}: more than once in the golden file"
        for name in sorted({n for n in names if names.count(n) > 1})
    ]
    before = {e.name: e for e in old}
    after = {e.name for e in new}
    for entry in new:
        known = before.get(entry.name)
        if known is None:
            found.append(f"{entry.name}: new, {_summary(entry)}")
        elif known != entry:
            found.append(f"{entry.name}: {_change(known, entry)}")
    found += [f"{e.name}: no longer drawn" for e in old if e.name not in after]
    if not found and list(old) != list(new):
        found.append("the entries are in another order")
    return found


def changed(old: Sequence[golden_pb2.Golden], new: Sequence[golden_pb2.Golden]) -> int:
    """How many of the entries `new` are new or differ from `old`'s; not
    counting those that `old` has and `new` doesn't, or their order."""
    before = {e.name: e for e in old}
    return sum(before.get(e.name) != e for e in new)


def tally(old: Sequence[golden_pb2.Golden], new: Sequence[golden_pb2.Golden]) -> str:
    """How many of the entries `new` are new or differ from `old`'s, of how
    many, which stopped drawing, and how many were removed, if any."""
    gone = len({e.name for e in old} - {e.name for e in new})
    counted = f"{changed(old, new)} of {_entries(len(new))} new or changed"
    drawn = {e.name for e in old if e.HasField("drawn")}
    stopped = [e.name for e in new if e.name in drawn and e.HasField("error")]
    if stopped:
        counted += f", {len(stopped)} stopped drawing ({', '.join(stopped)})"
    return counted + (f", {gone} no longer drawn" if gone else "")


def parser() -> argparse.ArgumentParser:
    """The arguments every golden test takes; a test adds its own."""
    p = argparse.ArgumentParser()
    p.add_argument("--golden", default="", help="the golden file's rlocation")
    p.add_argument("--source", required=True, help="its path in the workspace")
    p.add_argument("--target", required=True, help="the test's label")
    p.add_argument(
        "--update",
        action="store_true",
        help="write the golden file into the source tree (with bazel run)",
    )
    p.add_argument(
        "--written",
        default="",
        help="a file to append the path of the golden file --update wrote to",
    )
    p.add_argument("--dump", default="", help="a directory for the Drawings")
    return p


def _read(rlocation: str) -> list[golden_pb2.Golden] | None:
    if not rlocation:
        return None
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return parse(Path(located).read_text())


def _user_path(path: str) -> Path:
    """`path`, relative to where `bazel run` was invoked."""
    return Path(os.environ.get("BUILD_WORKING_DIRECTORY", ".")) / path


def _dump(entries: Sequence[Entry], directory: Path) -> None:
    """Writes each drawn entry's Drawing to `directory`, as a textproto
    named after the entry. Two entries whose names give one file name are
    an error."""
    files: dict[str, Entry] = {}
    for entry in entries:
        if entry.drawing is None:
            continue
        file = re.sub(r"[^\w.+-]", "_", entry.name) + ".txtpb"
        known = files.setdefault(file, entry)
        if known is not entry:
            raise ValueError(f"{known.name!r} and {entry.name!r} would both be {file}")
    directory.mkdir(parents=True, exist_ok=True)
    for file, entry in files.items():
        drawing = entry.drawing
        assert drawing is not None
        (directory / file).write_text(dumped(drawing))
    print(f"Wrote the Drawings of {_entries(len(files))} to {directory}")


def _flat(message: Message) -> bool:
    """Whether `message` has no repeated messages in it, at any depth."""
    return not any(
        field.message_type is not None and (field.is_repeated or not _flat(value))
        for field, value in message.ListFields()
    )


def _one_line(message: Message, indent: int, as_one_line: bool) -> str | None:
    """A message without repeated messages in it on one line, for
    `text_format`'s `message_formatter`; None, for it to print the others as
    it would."""
    if not _flat(message):
        return None
    return text_format.MessageToString(message, as_one_line=True)


def dumped(drawing: golden_pb2.Drawing) -> str:
    """`drawing` as a textproto with each shape, pin, placement, device and
    rectangle on a line of its own, so that a diff of two shows each one that
    changed whole: its layer and net, or its name, with its numbers."""
    return text_format.MessageToString(drawing, message_formatter=_one_line)


def _entries(count: int) -> str:
    return f"{count} entr{'y' if count == 1 else 'ies'}"


def _test_outputs(target: str, shard: Shard) -> str:
    """Where Bazel keeps the outputs of test `target`, in the workspace."""
    package, _, name = target.removeprefix("//").partition(":")
    directory = f"bazel-testlogs/{package}/{name}"
    if shard.count > 1:
        directory += f"/shard_{shard.index + 1}_of_{shard.count}"
    return directory + "/test.outputs"


def run(
    args: argparse.Namespace, made: Iterable[Entry], *, shard: Shard = Shard()
) -> int:
    """Compares the entries `made` with the golden file, or writes it with
    `--update`; returns the exit status. If they differ, the golden file
    that `--update` would write goes into the test's outputs. A golden file
    that can't be parsed fails the test, and `--update` writes it anew.
    With `shard`, `made` contains only that shard's entries; their positions
    in the complete sequence select the corresponding golden entries too.
    Sharded tests write partial golden files; updates must be unsharded."""
    if args.update and shard.count > 1:
        print(
            "--update needs every entry: run it unsharded, with bazel run "
            "--test_sharding_strategy=disabled"
        )
        return 2
    entries = list(made)
    names = [e.name for e in entries]
    repeated = sorted({n for n in names if names.count(n) > 1})
    if repeated:
        raise ValueError(f"entries named more than once: {', '.join(repeated)}")
    if args.dump:
        _dump(entries, _user_path(args.dump))
    new = [golden(e) for e in entries]
    try:
        old = _read(args.golden)
        unreadable = ""
    except text_format.ParseError as error:
        # A golden file that can't be parsed, such as one with the conflict
        # markers that a merge of two changes to what is drawn leaves, fails
        # the test, and --update writes it anew.
        old, unreadable = None, f"{args.source} can't be parsed: {error}"
    if old is not None:
        old = list(shard.select(old))
    found = differences(old or [], new)
    count = tally(old or [], new)
    content = text(new, args.target)
    if args.update:
        workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
        if not workspace:
            print("--update writes into the source tree: run it with bazel run")
            return 2
        destination = Path(workspace, args.source)
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(content)
        if args.written:
            with Path(args.written).open("a") as written:
                written.write(f"{args.source}\n")
        if unreadable:
            print(unreadable)
            print(f"Wrote {args.source} anew: {_entries(len(new))}")
            return 0
        if old is None:
            print(f"Wrote {args.source}: {_entries(len(new))}")
            return 0
        print(f"Wrote {args.source}: {count}")
        for line in found:
            print(f"  {line}")
        return 0
    if old is not None and not found:
        print(f"{_entries(len(new))}, as in {args.source}")
        return 0
    # `bazel run` refuses a sharded test unless it runs unsharded.
    unsharded = " --test_sharding_strategy=disabled" if shard.count > 1 else ""
    command = f"bazel run{unsharded} {args.target}"
    source = Path(args.source)
    file = source.name
    if shard.count > 1:
        file = f"{source.stem}.shard_{shard.index + 1}_of_{shard.count}{source.suffix}"
    outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    if outputs:
        Path(outputs, file).write_text(content)
    if unreadable:
        print(unreadable)
        print("If a merge left conflicts in it, write it anew with")
    elif old is None:
        print(f"{args.source} doesn't exist yet: create it with")
    else:
        print(f"{args.source} differs from what was drawn ({count}):")
        for line in found:
            print(f"  {line}")
        print("To see which shapes changed, write each entry's Drawing to a")
        print("directory before and after the change, and diff them:")
        print(f"  {command} -- --dump=<directory>")
        if outputs:
            if shard.count > 1:
                print("This shard's partial golden file, with every error in")
            else:
                print("The golden file this test would write, with every error in")
            print(f"full, is {_test_outputs(args.target, shard)}/{file}")
        print("If the change is intended, update every golden file with")
    print(f"  {UPDATE_ALL}")
    print(f"or this one with\n  {command} -- --update")
    return 1


def main(made: Iterable[Entry], argv: Sequence[str] | None = None) -> None:
    """Runs a golden test of the entries `made` with the arguments in
    `argv` (by default, the command line's)."""
    args = parser().parse_args(sys.argv[1:] if argv is None else argv)
    sys.exit(run(args, made))
