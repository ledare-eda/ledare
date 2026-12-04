# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDK names' check of a Python target's own source files, which the
`pdk_names` aspect runs on each of Ledare's (pdk_names.bzl): it fails
where a string of one names a PDK, by the PDK's name or its family's, as
the PDKs' descriptors give them (decisions/pdks_and_tools.md, "Ledare's
Python names no PDK, ..."). A docstring, or another string that stands
alone as a statement, may name one, as a comment may: it says what code
does rather than doing it.

    pdk_names --descriptor=<pdk>.binpb ... --out=<file> <source> ...

writes `--out` where no source names one, and else prints each place.
"""

from __future__ import annotations

import argparse
import ast
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.pdk import pdk_pb2

WHERE = (
    "Ledare's code names a PDK or a PDK package. Give what differs between "
    "PDKs to their packages, or to the DRC package's ledger; a test, a "
    "testonly target or a block's code may name one "
    '(decisions/pdks_and_tools.md, "Ledare\'s Python names no PDK, ...").'
)


def names(descriptors: Sequence[Path]) -> list[str]:
    """Each PDK's name and its family's, "gf180mcu" of gf180mcuD, from its
    compiled descriptor, so that a test of the family's name fails too."""
    found: set[str] = set()
    for path in descriptors:
        descriptor = pdk_pb2.Pdk.FromString(path.read_bytes())
        if not descriptor.name or not descriptor.family:
            raise ValueError(f"{path}: the descriptor names no PDK or family")
        found.update((descriptor.name, descriptor.family))
    if not found:
        raise ValueError("no PDK's descriptor was given")
    return sorted(found)


def named(
    source: str,
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
    allow_doc_kwargs: bool = False,
) -> list[tuple[int, str]]:
    """Each line of `source` with a string that names one of `pdks` or one of
    `packages` (as `//<pkg>` or `<pkg>/`), and the matched token, skipping
    strings that stand alone as statements (docstrings) and, when
    `allow_doc_kwargs` is set, `doc = "..."` keyword arguments of Starlark
    rules, attributes, providers and macros."""
    tree = ast.parse(source)
    skipped: set[ast.AST] = {
        node.value
        for node in ast.walk(tree)
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant)
    }
    if allow_doc_kwargs:
        skipped.update(
            kw.value
            for node in ast.walk(tree)
            if isinstance(node, ast.Call)
            for kw in node.keywords
            if kw.arg == "doc" and isinstance(kw.value, ast.Constant)
        )
    package_terms: list[str] = []
    for pkg in packages:
        cleaned = pkg.strip("/")
        if cleaned:
            package_terms.append(f"//{cleaned}")
            package_terms.append(f"{cleaned}/")
    terms = (*pdks, *package_terms)
    return sorted(
        {
            (node.lineno, term)
            for node in ast.walk(tree)
            if isinstance(node, ast.Constant)
            and isinstance(node.value, str)
            and node not in skipped
            for term in terms
            if term in node.value
        }
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--descriptor",
        action="append",
        default=[],
        type=Path,
        help="a PDK's compiled descriptor, <pdk>.binpb, one for each PDK",
    )
    parser.add_argument(
        "--package",
        action="append",
        default=[],
        help="a PDK package prefix (such as a top-level package tree) to forbid",
    )
    parser.add_argument("--out", required=True, type=Path, help="written on a pass")
    parser.add_argument("sources", nargs="+", type=Path, help="the Python to read")
    args = parser.parse_args(argv)
    pdks = names(args.descriptor)
    found = [
        f"{source}:{line}: names {pdk}"
        for source in args.sources
        for line, pdk in named(source.read_text(), pdks, packages=args.package)
    ]
    if found:
        print("\n".join(found), file=sys.stderr)
        print(WHERE, file=sys.stderr)
        return 1
    args.out.write_text("")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
