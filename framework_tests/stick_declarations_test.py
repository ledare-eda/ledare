"""That each stick diagram's rows' declarations, as the expansion writes
them in a declared variant of its block (//ledare/layout/stick/expansion,
stick_declarations), are what the block's Python declares there, the
declarations of the request that its layout makes of the rows' placement
(proposals/stick_blocks.md, step 1), but for the differences that
`EXPECTED` pins with their reasons, and in the variants that `UNPLACED`
names, whose layouts declare no rows.

Its arguments, `--declarations=block:variant:pdk:path`, give each
variant's declarations from its diagram, by their rlocation paths. Each
layout is drawn from its parameters library's parameters, as the layout
action draws it, and stopped at its rows' placement's request
(`native.request`), before anything is placed.

The two declarations are compared whole, as their messages' bytes, so that
every field is compared and a submessage set is not one unset. Two forms
that say the same are first written as one (`normal`): a source, which
stays out of equality as the rows' declarations keep it ("A row's
declaration records the line of code that made it"), and which the test
holds to be the diagram's place and Python's line; and gaps that are every
one `auto`, at least 0 nm, one between each two neighbours, which are none
stated, as `place_rows` and `place_frames` take omitted gaps. A difference
that stays is a change of the diagram's declarations into Python's
(`Difference`), which must change something in a variant of its block, so
that one that goes is dropped here. The capture and the normal form are the
rows' package's (rows/declared.py), whose own test holds what the normal
form takes as one."""

from __future__ import annotations

import argparse
import importlib
import re
import sys
import unittest
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.layout.layout import LayoutGenerator
from ledare.layout.rows import declarations_pb2
from ledare.layout.rows.declared import Stopped, captured, normal, same
from ledare.pdk import pdk as pdk_lib

Declarations = declarations_pb2.Declarations


@dataclass(frozen=True)
class Difference:
    """A difference between a diagram's declarations and its block's
    Python's that stays: what it is, why, and the change that makes the
    diagram's normal declarations Python's, which says whether it changed
    anything."""

    what: str
    why: str
    change: Callable[[Declarations], bool]


def _taps(found: Declarations) -> Iterator[declarations_pb2.Taps]:
    """Each row of taps of ``found``."""
    for frame in found.frames:
        for row in frame.rows:
            if row.WhichOneof("row") == "taps":
                yield row.taps


def renamed_rings(names: Mapping[str, str]) -> Callable[[Declarations], bool]:
    """The change that renames the rings that ``names`` maps, where the
    taps state them, as their own ring and as the ring that it surrounds."""

    def change(found: Declarations) -> bool:
        changed = False
        for taps in _taps(found):
            for field in ("ring", "around"):
                name = getattr(taps, field)
                if name in names:
                    setattr(taps, field, names[name])
                    changed = True
        return changed

    return change


# The differences that stay, by block, each with its reason. The buck
# stage, whose rings a diagram names by their top rails, and the power
# switch, whose diagram ties its substrate with a tap row, left with their
# ports (proposals/stick_blocks.md, "A port, steps 4 and 5").
EXPECTED: dict[str, tuple[Difference, ...]] = {
    "ota_low_offset": (
        Difference(
            "its rings' names",
            "A diagram names no ring: a rail's `ring` names the ring's top rail, "
            "by whose label the expansion names the ring, where Python's "
            "`ring(...)` names it (`load_ring`, `pair_ring`), on sky130A, the "
            "PDK that rings the quads. A ring's name is the rows' placement's "
            "word for it alone, which no check reads but its own.",
            renamed_rings({"vdd": "load_ring", "vss2": "pair_ring"}),
        ),
    ),
}

# The variants whose layout declares no rows, as it draws its devices
# otherwise, each with its reason: the test holds that it makes no request
# of the rows' placement, so that one that starts to is compared. None
# since the voltage divider's construction in code placed its units on a
# row of resistors, as its pictures did (proposals/done/procedural_layouts.md,
# step 5a).
UNPLACED: dict[tuple[str, str], str] = {}


@dataclass(frozen=True)
class Variant:
    """A block's variant on a PDK, and its diagram's declarations' file."""

    block: str
    name: str
    pdk: str
    path: str

    @property
    def label(self) -> str:
        return f"{self.name} on {self.pdk}"


# Each block's layout generator, module:attribute of blocks: the blocks
# whose layout is still Python's, which the BUILD file gives the variants
# of. A block that draws from its own diagram has no Python to hold its
# declarations to, and leaves this test (proposals/stick_blocks.md, "A
# port, steps 4 and 5").
_GENERATORS = {
    "folded_cascode": "folded_cascode.folded_cascode_layout:folded_cascode_layout",
    "ota_low_offset": "ota.ota_low_offset_layout:ota_low_offset_layout",
    "strongarm": "strongarm.strongarm_layout:strongarm_layout",
}

# The package of each block that another package than its own name's
# declares, as the BUILD file's `_STICK_BLOCK_PACKAGES` gives it.
_PACKAGES = {"ota_low_offset": "ota"}


def pythons(variant: Variant) -> Declarations | None:
    """The declarations of the request that ``variant``'s layout makes of
    the rows' placement, its first; None where it makes none."""
    module, _, attribute = f"blocks.{_GENERATORS[variant.block]}".partition(":")
    found = getattr(importlib.import_module(module), attribute)
    assert isinstance(found, LayoutGenerator)
    generator: LayoutGenerator[Message] = found
    params = importlib.import_module(
        f"blocks.{_PACKAGES.get(variant.block, variant.block)}.{variant.name}_parameters"
    ).parameters(variant.pdk)
    with captured(stop=True) as made:
        try:
            generator.draw(params, pdk_lib.load(variant.pdk))
        except Stopped:
            pass
    return made[0] if made else None


_VARIANTS: list[Variant] = []


class StickDeclarationsTest(unittest.TestCase):
    def test_a_diagrams_declarations_are_its_blocks_pythons(self) -> None:
        files = runfiles.Create()
        assert files is not None
        changed: dict[str, set[str]] = {block: set() for block in EXPECTED}
        for variant in _VARIANTS:
            with self.subTest(variant.label):
                path = files.Rlocation(variant.path)
                assert path is not None, variant.path
                with open(path, "rb") as f:
                    diagram = Declarations.FromString(f.read())
                python = pythons(variant)
                if (variant.block, variant.name) in UNPLACED:
                    self.assertIsNone(
                        python, "a layout that UNPLACED says places no rows"
                    )
                    continue
                assert python is not None, f"{variant.label}: its layout places no rows"
                python, python_others = normal(python, re.compile(r"\w+\.py:\d+"))
                diagram, diagram_others = normal(
                    diagram, re.compile(re.escape(f"{variant.block}.stk") + r":\d+")
                )
                self.assertEqual(python_others, [], "sources that are no Python lines")
                self.assertEqual(
                    diagram_others, [], "sources that are no diagram places"
                )
                for difference in EXPECTED.get(variant.block, ()):
                    if difference.change(diagram):
                        changed[variant.block].add(difference.what)
                if not same(python, diagram):
                    self.assertMultiLineEqual(
                        text_format.MessageToString(python),
                        text_format.MessageToString(diagram),
                        "Python's declarations, then the diagram's, with the "
                        "differences that EXPECTED pins undone",
                    )
                    self.fail("the declarations differ but in their text")
        for block, differences in EXPECTED.items():
            with self.subTest(block):
                self.assertEqual(
                    sorted(d.what for d in differences if d.what not in changed[block]),
                    [],
                    "differences that EXPECTED pins and no variant shows",
                )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--declarations", action="append", default=[])
    args, rest = parser.parse_known_args()
    for given in args.declarations:
        block, name, pdk, path = given.split(":", 3)
        _VARIANTS.append(Variant(block, name, pdk, path))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
