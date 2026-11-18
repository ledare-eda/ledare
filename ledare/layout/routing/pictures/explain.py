"""Print what each element of a block's routing picture expands to: the
picture with a ruler, each overlay's lines under the lines they draw on and
where it covers them, then each element by line and column, the rows'
contacts with their x and the elements that take them, the left-to-right
claims that the contacts contradict, each column or point whose x no
contact fixes, with the nearest that the orders keep left and right of it,
each column beside rows that have none of its layers and within others'
brackets, each symmetry declaration with its number of pairs and of points
on its axis, the symmetry check's
report, each statement of a technique and whether it holds, and the orders
generated; then, where the target has parameters for more than one PDK,
what the picture means differently on each.

Usage (see picture_explain in ledare/ledare.bzl, which writes the
arguments to a file, `@<rlocation>`, from a block's parameters library):
    explain --layout=module:generator --parameters-file=<pdk>=<path> ...
            [--child=<pdk>=<field>|<target>|<module:function>|<path> ...]
            [--child-cells=<pdk>=<field>|<path> ...] [--pdk=<pdk>]

The layout generator is run with each PDK's parameters until its picture is
expanded; nothing is lowered, so a picture that doesn't fit yet can still be
explained. A parent is given its children's cells on each PDK, those that
their layout actions drew (ledare/layout/child_cells.py). ``--pdk`` chooses
the PDK explained in full, the first by default.
"""

from __future__ import annotations

import argparse
import importlib
import re
import sys
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare.layout import child_cells
from ledare.layout.child_cells import ChildCells
from ledare.layout.layout import LayoutError, LayoutGenerator
from ledare.layout.routing.pictures import contacts
from ledare.layout.routing.pictures.expansion import (
    Expansion,
    Explained,
    explaining,
)
from ledare.pdk import pdk as pdk_lib

# A note's positions, "(x 0.71)" or "(x 0.71 and 2.13)", which differ
# between PDKs whatever the picture means.
_POSITION = re.compile(r" \(x [^)]*\)")
# What the relations that hold whatever the sizes absorb (pictures.md, "One
# picture on several PDKs"): a bundle's or a collector's number of contacts,
# and which contact a first or last one is.
_BUNDLE = re.compile(
    r"'s (?:one (\S+ (?:sd|gate)) contact|\d+ (\S+ (?:sd|gate)) contacts)\b"
)
_CONTACT = re.compile(r"\bcontact (\d+) of (\d+)\b")


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--layout", required=True)
    parser.add_argument(
        "--parameters-file", action="append", required=True, dest="parameters_files"
    )
    parser.add_argument("--child", action="append", default=[], dest="children")
    parser.add_argument(
        "--child-cells", action="append", default=[], dest="child_cells"
    )
    parser.add_argument("--pdk")
    args = arguments.parse(parser, argv)
    files = dict(entry.split("=", 1) for entry in args.parameters_files)
    children = _by_process(args.children)
    cells = _by_process(args.child_cells)
    name = args.pdk or next(iter(files))
    if name not in files:
        print(f"no parameters for {name}; known: {', '.join(files)}", file=sys.stderr)
        return 2
    module, _, attribute = args.layout.partition(":")
    imported = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, LayoutGenerator):
        print(f"{args.layout} is not a layout generator", file=sys.stderr)
        return 2
    generator: LayoutGenerator[Message] = imported
    explained = {
        pdk: _expand(
            generator,
            pdk,
            path,
            child_cells.read(children.get(pdk, []), cells.get(pdk, []), _located),
        )
        for pdk, path in files.items()
    }
    shown = explained[name]
    if isinstance(shown, Expansion):
        sys.stdout.write(shown.explain(name))
    else:
        print(f"{args.layout} on {name}: {shown}", file=sys.stderr)
    if len(explained) > 1:
        sys.stdout.write(between(explained))
    return 0 if isinstance(shown, Expansion) else 1


def _by_process(entries: Sequence[str]) -> dict[str, list[str]]:
    """`entries`, each "<pdk>=<value>", as values by process."""
    found: dict[str, list[str]] = {}
    for entry in entries:
        pdk, _, value = entry.partition("=")
        found.setdefault(pdk, []).append(value)
    return found


def _located(file: str) -> Path:
    """`file`, a runfile's path, or else a path as it is."""
    found = runfiles.Create()
    path = found.Rlocation(file) if found is not None else None
    return Path(path or file)


def _expand(
    generator: LayoutGenerator[Message],
    pdk: str,
    file: str,
    children: ChildCells | None = None,
) -> Expansion | str:
    """The picture's expansion on ``pdk``, given ``children``, the cells
    of the blocks that it places, or why there is none."""
    params = parameters.parse(
        _located(file).read_text(), generator.schematic.parameters_type, file
    )
    with explaining():
        try:
            generator.draw(params, pdk_lib.load(pdk), children)
        except Explained as explained:
            return explained.expansion
        except LayoutError as error:
            return str(error)
    return "drew no picture"


def between(explained: Mapping[str, Expansion | str]) -> str:
    """Where the picture means something different on each PDK: each
    element whose notes differ apart from positions, the words that differ
    in braces, marked where only counts that a relation absorbs differ;
    then each PDK's contradicted claims, each spacing's distances where the
    PDKs' rules make them differ, and each PDK whose picture didn't
    expand."""
    heading = f"Between PDKs ({', '.join(explained)})"
    expansions = {p: e for p, e in explained.items() if isinstance(e, Expansion)}
    notes: dict[tuple[int, int], dict[str, list[str]]] = {}
    for pdk, expansion in expansions.items():
        stripped = ((cell, _POSITION.sub("", note)) for cell, note in expansion.notes)
        for cell, note in sorted(stripped):
            notes.setdefault(cell, {}).setdefault(pdk, []).append(note)
    out: list[str] = []
    for cell, by in sorted(notes.items()):
        at = contacts.at(cell)
        lists = [by.get(pdk, []) for pdk in expansions]
        if all(texts == lists[0] for texts in lists):
            continue
        if any(len(texts) != len(lists[0]) for texts in lists):
            for pdk in expansions:
                out += [f"  {at}  {pdk}: {text}" for text in by.get(pdk, [])]
            continue
        for i in range(len(lists[0])):
            texts = {pdk: by[pdk][i] for pdk in expansions}
            if len(set(texts.values())) == 1:
                continue
            mark = "  (only counts differ)" if _absorbed(texts.values()) else ""
            out.append(f"  {at}  {_merged(texts)}{mark}")
    for pdk, expansion in expansions.items():
        out += [f"  {text}" for text in expansion.contradictions(pdk)]
    # A spacing's distances, which each PDK's rules give, where they differ,
    # and a statement that the layout makes on some PDKs only, as a width
    # that a PDK's parameters give.
    stated = {str(v.statement) for e in expansions.values() for v in e.techniques}
    for text in sorted(stated):
        verdicts = {
            pdk: next((v for v in e.techniques if str(v.statement) == text), None)
            for pdk, e in expansions.items()
        }
        if len({v.distances if v else None for v in verdicts.values()}) > 1:
            out.append(
                f"  {text}: "
                + "; ".join(
                    (v.distance_text() or f"stated ({pdk})")
                    if v
                    else f"not stated ({pdk})"
                    for pdk, v in verdicts.items()
                )
            )
    for pdk, error in explained.items():
        if isinstance(error, str):
            out.append(f"  {pdk}: {error}")
    if not out:
        return f"{heading}: the same, apart from positions\n"
    return "\n".join([f"{heading}, apart from positions:", *out]) + "\n"


def _absorbed(texts: Collection[str]) -> bool:
    """Whether notes differ only in what a relation absorbs: a bundle's
    number of contacts, and which a first or last contact is."""
    shapes = {
        _CONTACT.sub("contact #", _BUNDLE.sub(r"'s # \1\2 contacts", text))
        for text in texts
    }
    if len(shapes) != 1:
        return False
    numbers = [[(int(k), int(n)) for k, n in _CONTACT.findall(text)] for text in texts]
    return all(
        all(k == 1 for k, _ in found) or all(k == n for k, n in found)
        for found in zip(*numbers)
    )


def _merged(texts: Mapping[str, str]) -> str:
    """One note as each PDK has it: the words that they share, and in braces
    each PDK's words that differ."""
    split = {pdk: text.split(" ") for pdk, text in texts.items()}
    shortest = min(len(words) for words in split.values())
    head = 0
    while head < shortest and len({words[head] for words in split.values()}) == 1:
        head += 1
    tail = 0
    while (
        tail < shortest - head
        and len({words[-1 - tail] for words in split.values()}) == 1
    ):
        tail += 1
    groups: dict[str, list[str]] = {}
    for pdk, words in split.items():
        groups.setdefault(" ".join(words[head : len(words) - tail]), []).append(pdk)
    differ = " | ".join(f"{', '.join(pdks)}: {text}" for text, pdks in groups.items())
    sample = next(iter(split.values()))
    return " ".join([*sample[:head], "{" + differ + "}", *sample[len(sample) - tail :]])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
