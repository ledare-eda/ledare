"""Writes the graphs that Ledare's tests in ledare/layout keep as text from
pictures of this package's tests (stick_blocks.md, 7e): each picture's
expansion, as graph.proto's text, into ledare/layout/testdata/, a file for
each PDK where the two differ, with a header that sketches the picture and
names this program. `//ledare/layout` lowers them without depending on the
pictures (graph_texts.py).

    bazel run //ledare/layout/routing/pictures:kept_graphs

writes them all into the workspace's tree, and prints the command that
formats them, `bazel run //:format -- <files>`, as golden_update ends by
formatting what it writes. kept_graphs_test holds each file to its
picture's expansion and cell. 7h deletes both with the pictures,
after which each file is an author's graph, kept as it stands."""

from __future__ import annotations

import os
import sys
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.graph_messages import message_of
from ledare.layout.routing.pictures import Stated, expand, parse, shield
from ledare.layout.routing.pictures import clear as clear_rows
from ledare.layout.routing.pictures import statements_test as statements
from ledare.layout.routing.pictures import unrelated_conductors_test as unrelated

_PDKS = ("gf180mcuD", "sky130A")


@dataclass(frozen=True)
class Kept:
    """A graph to keep: its file's name without the PDK, what its header
    says above the sketch, the picture, the rows that it expands on, the
    statements that it expands with, and its PDKs."""

    name: str
    about: str
    picture: str
    placed: Callable[[str], tuple[Layout, NativeRows]]
    stated: Sequence[Stated]
    pdks: Sequence[str] = _PDKS


KEPT = (
    Kept(
        name="shielded",
        about=(
            "stated_techniques_test's pair, M1, below a tap of vss and above the "
            "other row, M2: ina's gate rises on its column A, between vss's columns "
            "S and T, which land on the top tap's rail and join under A; V takes "
            "them down beside the rows to both rows' sources, and is vss's pin. "
            "Nothing but the pair's own nets is drawn within its brackets. The "
            "test states ina shielded by vss and the pair kept clear, which the "
            "picture expanded with, below, and lowers it on the rows that "
            "`_placed` places."
        ),
        picture=statements.SHIELDED,
        placed=lambda pdk: statements._placed(pdk),
        stated=(shield("ina", by="vss"), clear_rows("pair")),
    ),
    Kept(
        name="shielded_strapped",
        about=(
            "stated_techniques_test's pair and other row as shielded.txtpb's, "
            "but S and T joined above A rather than landed on the top tap's "
            "rail, and the pair's sources strapped up to that rail, vss's pin "
            "after the straps: the shield reaches the rail through the sources' "
            "collector and its contacts. The test states ina shielded by vss, "
            "which the picture expanded with, below, and lowers it on the rows "
            "that `_placed` places."
        ),
        picture=statements.STRAPPED,
        placed=lambda pdk: statements._placed(pdk),
        stated=(shield("ina", by="vss"),),
    ),
    Kept(
        name="unrelated_fixed",
        about=(
            "stated_techniques_test's matched pair M1 M2, diodes of two fingers "
            "each, above a tap of vss and M3, a diode of one finger, below it: "
            "x's column T rises from M3's drain where it stands, over a gate of "
            "the pair, to the top edge. The test states the pair's waiver of "
            "the keep-off of unrelated conductors, which the picture expanded "
            "with, below, and lowers it on the rows that `_unrelated` places."
        ),
        picture=unrelated.FIXED,
        placed=lambda pdk: unrelated._placed(pdk),
        stated=(unrelated.allow_unrelated_conductors("M1", "M2", why=unrelated.WHY),),
        pdks=("gf180mcuD",),
    ),
)


def text(kept: Kept, pdk: str) -> str:
    """`kept`'s expansion on `pdk`, as graph.proto's text."""
    _, native = kept.placed(pdk)
    expansion = expand(parse(kept.picture), native, name="kept", techniques=kept.stated)
    return text_format.MessageToString(message_of(expansion.graph))


def header(kept: Kept, pdks: Sequence[str]) -> str:
    """The file's header: its proto, what it is, the picture's sketch, and
    how to write it again."""
    on = "on every PDK" if tuple(pdks) == _PDKS else "on " + ", ".join(pdks)
    lines = [
        "proto-file: ledare/layout/routing/graph.proto",
        "proto-message: ledare.routing.Graph",
        "",
    ]
    words = f"{kept.about} The picture's expansion, {on}.".split()
    line = ""
    for word in words:
        if line and len(line) + 1 + len(word) > 76:
            lines.append(line)
            line = word
        else:
            line = f"{line} {word}" if line else word
    lines.append(line)
    lines += [
        "",
        "Written by `bazel run //ledare/layout/routing/pictures:kept_graphs`",
        "(kept_graphs.py) and formatted by `bazel run //:format -- <this file>`;",
        "don't edit it by hand. 7h deletes that program with the pictures, after",
        "which this file is an author's graph.",
        "",
    ]
    lines += [f"  {row}".rstrip() for row in kept.picture.strip("\n").split("\n")]
    return "".join(f"# {line}".rstrip() + "\n" for line in lines) + "\n"


def written(kept: Kept) -> dict[str, str]:
    """Each file of `kept`'s, by its name: one for every PDK where its
    graphs are alike, else one a PDK."""
    texts = {pdk: text(kept, pdk) for pdk in kept.pdks}
    if len(set(texts.values())) == 1:
        (only,) = set(texts.values())
        return {f"{kept.name}.txtpb": header(kept, kept.pdks) + only}
    return {
        f"{kept.name}_{pdk}.txtpb": header(kept, (pdk,)) + body
        for pdk, body in texts.items()
    }


def main(argv: Sequence[str]) -> int:
    root = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY") or ".")
    directory = root / "ledare" / "layout" / "testdata"
    paths = []
    for kept in KEPT:
        for name, content in written(kept).items():
            (directory / name).write_text(content)
            paths.append(f"ledare/layout/testdata/{name}")
    print("Wrote them; format them with:")
    print("  bazel run //:format -- " + " ".join(paths))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
