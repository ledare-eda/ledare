# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Records the cases that mirrored_test.py held `_placement`'s eleven
copies to, each case's inputs and the Python's answer, in one text, as the
anchors in devices_tests.rs's and native_tests.rs's `mirrored_cases` are
written (proposals/cpython_shaped_helpers.md, step 5).

It ran at a150faf0e, the last of main's revisions with the Python of the
copies, where mirrored_test.py is the same as when its records were first
taken: it imports that revision's mirrored_test.py, and so runs only
there. To run it again, in a checkout of a150faf0e, copy it to
ledare/layout/, add to ledare/layout/BUILD.bazel

    py_binary(
        name = "record_mirrored_cases",
        testonly = True,
        srcs = ["record_mirrored_cases.py"],
        deps = [":mirrored_cases"],
    )

with `load("@rules_python//python:py_binary.bzl", "py_binary")` among its
loads, and `bazel run //ledare/layout:record_mirrored_cases > cases.txt`.
Each line
is a copy's path, the case's inputs and the Python's answer, apart by tabs,
in Ledare's literals: 54,837 lines, as many as the test's visits of the
eleven."""

from __future__ import annotations

import sys
from typing import Any

from ledare.layout import mirrored_test
from ledare.layout.cell import Shape
from ledare.layout.devices import mos, passives
from ledare.layout.geometry import Rect
from ledare.layout.rows.declarations import Transistors
from ledare.layout.rows.native import (
    CapacitorUnits,
    Instances,
    NativeContact,
    NativeRing,
    Resistors,
    TapDistance,
)

PATHS = (
    "devices::mos::Row::extent",
    "devices::passives::Drawing::bbox",
    "rows::native::Contact::obstacle",
    "rows::native::TapDistance::moved",
    "rows::native::TapDistance::describe",
    "rows::native::Ring::moved",
    "rows::declarations::Transistors::names",
    "rows::declarations::Resistors::names",
    "rows::declarations::Instances::names",
    "rows::declarations::CapacitorUnits::names",
    "rows::declarations::Taps::on",
)

# The characters that a backslash escapes by a letter of their own.
_ESCAPED = {"\\": "\\\\", "'": "\\'", "\n": "\\n", "\r": "\\r", "\t": "\\t"}


def _quoted(text: str) -> str:
    """`text` as Ledare's literal (decisions/layout_library.md, "Ledare
    writes floats and names as literals of its own, ...")."""
    return (
        "'"
        + "".join(
            _ESCAPED.get(c)
            or (f"\\x{ord(c):02x}" if ord(c) < 0x20 or c == "\x7f" else c)
            for c in text
        )
        + "'"
    )


def _written(value: Any) -> str:
    """`value`, an input or an answer, as the records write it."""
    if value is None or isinstance(value, bool):
        return repr(value)
    if isinstance(value, int):
        return str(value)
    if isinstance(value, float):
        return repr(value)
    if isinstance(value, str):
        return _quoted(value)
    if isinstance(value, tuple):
        items = [_written(i) for i in value]
        return f"({items[0]},)" if len(items) == 1 else "(" + ", ".join(items) + ")"
    if isinstance(value, list):
        return "[" + ", ".join(_written(i) for i in value) + "]"
    if isinstance(value, Rect):
        return f"Rect({value.x0}, {value.y0}, {value.x1}, {value.y1})"
    if isinstance(value, Shape):
        return (
            f"Shape({_quoted(value.layer)}, {_written(value.rect)}, "
            f"{_quoted(value.net)})"
        )
    if isinstance(value, mos.Row):
        return (
            f"Row({_written(value.active)}, {_quoted(value.kind)}, "
            f"{_written(value.butts)})"
        )
    if isinstance(value, passives.Drawing):
        return f"Drawing({_written([s.rect for s in value.shapes])})"
    if isinstance(value, NativeContact):
        return f"Contact({_quoted(value.name)})"
    if isinstance(value, TapDistance):
        f = value.furthest
        return (
            f"TapDistance({_written(f.distance)}, {_written(f.x)}, "
            f"{_written(f.y)}, {_written(f.tolerance)}, {value.limit}, "
            f"{_written(value.taps)})"
        )
    if isinstance(value, NativeRing):
        return f"Ring({_written(value.columns)})"
    if isinstance(value, Transistors):
        return f"Transistors({_written(value.left)}, {_written(value.right)})"
    if isinstance(value, Resistors):
        return (
            f"Resistors({_written(value.left)}, {_written(value.right)}, "
            f"{_written(value.flipped)})"
        )
    if isinstance(value, Instances):
        return (
            f"Instances({_written(value.left)}, {_written(value.right)}, "
            f"{_written(value.mirrored)}, {_written(value.turned)})"
        )
    if isinstance(value, CapacitorUnits):
        return f"CapacitorUnits({_written(value.places)})"
    raise TypeError(type(value))


def main() -> None:
    """Writes every case of `PATHS` to stdout: each copy's check, given its
    generated inputs, hands the Python's answer to `_equal`, which keeps
    it here rather than comparing it with the Rust's."""
    answers: list[Any] = []

    def kept(found: Any, expected: Any) -> None:
        answers.append(expected)

    vars(mirrored_test)["_equal"] = kept
    for path in PATHS:
        _, generate, check = mirrored_test.CASES[path]
        count = 0
        for inputs in generate():
            answers.clear()
            check(*inputs, ())
            (answer,) = answers
            sys.stdout.write(f"{path}\t{_written(tuple(inputs))}\t{_written(answer)}\n")
            count += 1
        assert count == mirrored_test.VISITS[path], path


if __name__ == "__main__":
    main()
