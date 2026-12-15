# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The check that Ledare's Rust decodes every protobuf input through
`//ledare:build_decode_rust`, which the `rust_decode` aspect runs on each
Rust target's sources (rust_decode.bzl; decisions/pdks_and_tools.md,
"Ledare's Rust decodes every protobuf input ...").

    rust_decode --out=<file> <file.rs> ...

reads each file's code, the part of it that a test doesn't alone compile, and
refuses what reads a message with buffa's own limits, which refuse a message
of more than 32 MiB of elements, and a layout of some 200,000 shapes makes
one:

- a message type's own `decode_from_slice`, `Type::decode_from_slice(bytes)`,
  which `build_decode::decode::<Type>(bytes)` replaces, and
  `build_decode::options().decode_from_slice::<Type>(bytes)` where a reader
  sets an option of its own;
- `DecodeOptions::new()` and `DecodeOptions::default()`, which
  `build_decode::options()` replaces;
- `DescriptorPool::decode(..)` and `DynamicMessage::decode(..)`, which
  `decode_with_options(.., &build_decode::options())` replace.

`buffa::UnknownFields::decode_from_slice`, a reader of raw wire fields that
takes no options, is the one that the rule allows, and `build_decode.rs` is
the one file that names `DecodeOptions`. Neither the code that only a test
compiles (an item after `#[cfg(test)]`) nor a file of tests, or one that
only tests use (a name or a directory of `test`, `tests`, `testing`, or one
that ends `_test`, `_tests`, `_testing`: `a_tests.rs`, `testing.rs`,
`reading_tests/files.rs`), is read: the rule is the programs'
(the decision). Writes `--out` where nothing is refused; else prints each
place and fails.
"""

from __future__ import annotations

import argparse
import re
import sys
from collections.abc import Iterator, Sequence
from pathlib import Path

# What the refused forms are, each with the form that replaces it.
_REFUSED = (
    (
        re.compile(r"(?!UnknownFields\b)(\b\w+|>)\s*::\s*decode_from_slice\b"),
        "reads with buffa's own limits: `build_decode::decode::<{0}>(bytes)`",
    ),
    (
        re.compile(r"\bDecodeOptions\s*::\s*(?:new|default)\b"),
        "builds buffa's own options: `build_decode::options()`",
    ),
    (
        re.compile(r"\b(DescriptorPool|DynamicMessage)\s*::\s*decode\s*\("),
        "reads with buffa's own limits: `{0}::decode_with_options(.., &build_decode::options())`",
    ),
)

# The start of a raw string, `r"` or `r#"`, whose hashes close it too.
_RAW = re.compile(r'r(#*)"')

# The file that holds the options.
_OPTIONS_FILE = "ledare/build_decode.rs"


_TEST_NAMES = ("test", "tests", "testing")


def is_test_file(path: str) -> bool:
    """Whether the file holds tests, or what only tests use, alone.

    Its own name, or that of a directory that it is in, is `test`, `tests` or
    `testing`, or ends with `_test`, `_tests` or `_testing`.
    """
    parts = Path(path).with_suffix("").parts
    return any(
        part in _TEST_NAMES or part.endswith(tuple(f"_{name}" for name in _TEST_NAMES))
        for part in parts
    )


def blanked(source: str) -> str:
    """`source` with each comment, string and character literal blanked.

    Every character but a newline of one becomes a space, so that offsets and
    lines stay where they were, and what is left is code alone.
    """
    out = list(source)
    n = len(source)
    i = 0

    def blank(start: int, end: int) -> None:
        for k in range(start, min(end, n)):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        two = source[i : i + 2]
        c = source[i]
        if two == "//":
            end = source.find("\n", i)
            end = n if end < 0 else end
            blank(i, end)
            i = end
        elif two == "/*":
            depth, j = 1, i + 2
            while j < n and depth:
                if source.startswith("/*", j):
                    depth += 1
                    j += 2
                elif source.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif (
            c == "r"
            and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == "_"))
            and (raw := _RAW.match(source, i))
        ):
            close = '"' + raw.group(1)
            end = source.find(close, raw.end())
            end = n if end < 0 else end + len(close)
            blank(i, end)
            i = end
        elif c == '"':
            j = i + 1
            while j < n and source[j] != '"':
                j += 2 if source[j] == "\\" else 1
            blank(i, j + 1)
            i = j + 1
        elif c == "'":
            if source[i + 1 : i + 2] == "\\":
                j = source.find("'", i + 3)
                j = n - 1 if j < 0 else j
                blank(i, j + 1)
                i = j + 1
            elif source[i + 2 : i + 3] == "'":
                blank(i, i + 3)
                i += 3
            else:
                i += 1  # A lifetime.
        else:
            i += 1
    return "".join(out)


def without_test_items(code: str) -> str:
    """`code` with each item that `#[cfg(test)]` marks blanked.

    The item is the attribute and any that follow it, then what runs to the
    `;` or to the `}` that closes the first `{` after them.
    """
    out = list(code)
    for found in re.finditer(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]", code):
        i = found.end()
        # Past the attributes that follow.
        while True:
            more = re.compile(r"\s*#\s*\[").match(code, i)
            if more is None:
                break
            depth, j = 0, more.end() - 1
            while j < len(code):
                depth += {"[": 1, "]": -1}.get(code[j], 0)
                j += 1
                if depth == 0:
                    break
            i = j
        end = len(code)
        depth = 0
        for j in range(i, len(code)):
            c = code[j]
            if c == ";" and depth == 0:
                end = j + 1
                break
            if c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    end = j + 1
                    break
        for k in range(found.start(), end):
            if out[k] != "\n":
                out[k] = " "
    return "".join(out)


def refusals(path: str, source: str) -> Iterator[str]:
    """Each place in `source`, the file `path`'s, that decodes with buffa's own limits."""
    if is_test_file(path):
        return
    code = without_test_items(blanked(source))
    options_file = path.endswith(_OPTIONS_FILE)
    for pattern, replacement in _REFUSED:
        if options_file and "DecodeOptions" in pattern.pattern:
            continue
        for found in pattern.finditer(code):
            line = code.count("\n", 0, found.start()) + 1
            yield f"{path}:{line}: {found.group(0)!r} {replacement.format(*found.groups())}"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("sources", nargs="*", type=Path)
    args = parser.parse_args(argv)
    problems = [
        problem
        for path in args.sources
        for problem in refusals(str(path), path.read_text(encoding="utf-8"))
    ]
    if problems:
        print("\n".join(problems), file=sys.stderr)
        print(
            "Ledare's Rust decodes every protobuf input through "
            "//ledare:build_decode_rust (decisions/pdks_and_tools.md).",
            file=sys.stderr,
        )
        return 1
    args.out.write_text("", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
