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
from ledare.layout.routing.pictures import (
    Stated,
    Symmetry,
    expand,
    mirror_x,
    parse,
    shield,
)
from ledare.layout.routing.pictures import clear as clear_rows
from ledare.layout.routing.pictures import edges_test as edges
from ledare.layout.routing.pictures import same_metal_test as same_metal
from ledare.layout.routing.pictures import statements_test as statements
from ledare.layout.routing.pictures import supplies_test as supplies
from ledare.layout.routing.pictures import unrelated_conductors_test as unrelated

_PDKS = ("gf180mcuD", "sky130A")


@dataclass(frozen=True)
class Kept:
    """A graph to keep: its file's name without the PDK, what its header
    says above the sketch, the picture, the rows that it expands on, the
    statements that it expands with, its PDKs, its symmetry declarations,
    and whether its cell finishes, which one that leaves a port unpinned
    doesn't."""

    name: str
    about: str
    picture: str
    placed: Callable[[str], tuple[Layout, NativeRows]]
    stated: Sequence[Stated]
    pdks: Sequence[str] = _PDKS
    symmetry: Sequence[Symmetry] = ()
    finishes: bool = True


# The supplies' pictures' declaration, the pair's inputs and outputs and
# their columns mirror images.
_SUPPLIES_MIRROR = (mirror_x(ina="inb", outa="outb", A="B"),)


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
    Kept(
        name="supplies_rails",
        about=(
            "abutting_pins_test's pair, M1 | M2, above its ground tap: the tap's "
            "rail drawn on to the cell's left and right edges, vss's pin, the "
            "inputs' pins columns up to the top edge and the outputs' down to "
            "the bottom, mirror images, which the picture below declares "
            '(`mirror_x(ina="inb", outa="outb", A="B")`).'
        ),
        picture=supplies.RAILS,
        placed=lambda pdk: supplies._placed(pdk),
        stated=(),
        symmetry=_SUPPLIES_MIRROR,
    ),
    Kept(
        name="supplies_rails_plain",
        about=(
            "abutting_pins_test's pair as supplies_rails.txtpb's, the same picture "
            "expanded with no declaration of its symmetry."
        ),
        picture=supplies.RAILS,
        placed=lambda pdk: supplies._placed(pdk),
        stated=(),
    ),
    Kept(
        name="supplies_rails_unarrowed",
        about=(
            "abutting_pins_test's pair as supplies_rails.txtpb's, but the rail "
            "not drawn on to the edges, with no declaration of its symmetry: a "
            "cell that abuts no neighbour."
        ),
        picture=supplies.RAILS.replace("←[", " [").replace("]→", "] "),
        placed=lambda pdk: supplies._placed(pdk),
        stated=(),
    ),
    Kept(
        name="supplies_strap",
        about=(
            "abutting_pins_test's pair with vss's strap on the axis, from the "
            "pair's middle source, which its track below the pair collects, up to "
            "the top edge and down through a landing on the ground rail to the "
            "bottom: one pin from edge to edge (`@vss↕`)."
        ),
        picture=supplies.STRAP,
        placed=lambda pdk: supplies._placed(pdk),
        stated=(),
        symmetry=_SUPPLIES_MIRROR,
    ),
    Kept(
        name="supplies_strap_unexported",
        about=(
            "abutting_pins_test's pair as supplies_strap.txtpb's, but vss's port "
            "not marked whole: it exports the strap's segment beside it, at the "
            "top edge, and its segment at the bottom edge is no pin."
        ),
        picture=supplies.STRAP.replace("@vss↕", "@vss "),
        placed=lambda pdk: supplies._placed(pdk),
        stated=(),
        symmetry=_SUPPLIES_MIRROR,
    ),
    Kept(
        name="supplies_jogged",
        about=(
            "abutting_pins_test's pair as supplies_rails.txtpb's, but the inputs "
            "leave their gates' vias on m2 for columns of their own, C and D, "
            "whose x nothing but the orders bounds, mirror images too."
        ),
        picture=supplies.JOGGED,
        placed=lambda pdk: supplies._placed(pdk),
        stated=(),
        symmetry=(mirror_x(ina="inb", outa="outb", A="B", C="D"),),
    ),
    Kept(
        name="edges_sides",
        about=(
            "abutting_pins_test's pair as supplies_rails.txtpb's: the inputs leave "
            "their gates' vias on m2 for the left and the right edges, their pins "
            "there; the outputs have none, and the rail ends at the tap's ends."
        ),
        picture=edges.SIDES,
        placed=lambda pdk: edges._placed(pdk, {}, edges.SIDES),
        stated=(),
        finishes=False,
    ),
    Kept(
        name="matched_free",
        about=(
            "matched_pair_case.py's matched pair M1 M2, diodes of two fingers "
            "each, above a tap of vss and M3, a diode of one finger, below it: "
            "x rises from M3's drain, accessed up, beside it on the column T, "
            "over the pair, to the top edge, nothing but the access's order "
            "placing T, its x the solve's. Expanded with no statement, which "
            "the lowering's tests of the same metal and of unrelated "
            "conductors add."
        ),
        picture=same_metal.FREE,
        placed=lambda pdk: same_metal._placed(pdk),
        stated=(),
    ),
    Kept(
        name="matched_fixed",
        about=(
            "matched_pair_case.py's pair as matched_free.txtpb's, but T rises "
            "from M3's drain where it stands, its x the access's, over a gate "
            "of the pair."
        ),
        picture=same_metal.FIXED,
        placed=lambda pdk: same_metal._placed(pdk),
        stated=(),
    ),
)


def text(kept: Kept, pdk: str) -> str:
    """`kept`'s expansion on `pdk`, as graph.proto's text."""
    _, native = kept.placed(pdk)
    expansion = expand(
        parse(kept.picture),
        native,
        name="kept",
        symmetry=kept.symmetry,
        techniques=kept.stated,
    )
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
