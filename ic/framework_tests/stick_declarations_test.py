"""That each stick diagram's rows' declarations, as the expansion writes
them in a declared variant of its block (//ic/ledare/layout/stick/expansion,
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
that one that goes is dropped here."""

from __future__ import annotations

import argparse
import importlib
import re
import sys
import unittest
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass
from typing import Any
from unittest import mock

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.layout.rows import declarations_pb2, native
from ic.ledare.pdk import pdk as pdk_lib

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


def contacts(row: str, side: str) -> Callable[[Declarations], bool]:
    """The change that states ``side`` as the side of the contacts of the
    row of a capacitor named ``row``."""

    def change(found: Declarations) -> bool:
        changed = False
        for frame in found.frames:
            for declared in frame.rows:
                if declared.WhichOneof("row") != "capacitors":
                    continue
                capacitor = declared.capacitors
                if capacitor.name.str == row and capacitor.contacts.str != side:
                    capacitor.contacts.str = side
                    changed = True
        return changed

    return change


# The differences that stay, by block, each with its reason.
EXPECTED: dict[str, tuple[Difference, ...]] = {
    "buck_stage": (
        Difference(
            "its rings' names",
            "A diagram names no ring: a rail's `ring` names the ring's top rail, "
            "by whose label the expansion names the ring, where Python's "
            "`ring(...)` names it (`guard`, `second`). A ring's name is the rows' "
            "placement's word for it alone, which no check reads but its own.",
            renamed_rings({"ringtop": "guard", "outer_top": "second"}),
        ),
    ),
    "miller_ota": (
        Difference(
            "the side of its capacitor's contacts",
            "A diagram can't state the side of a capacitor's contacts, which "
            "Python's row of a capacitor requires (proposals/done/stick.md, "
            '"Open questions", "What today\'s rows declare that the format '
            "doesn't\"): a keyword, or the rows' placement choosing the side, is "
            "to be settled before the Miller OTA draws from its diagram.",
            contacts("cc", "left"),
        ),
    ),
}

# The variants whose layout declares no rows, as it draws its devices
# otherwise, each with its reason: the test holds that it makes no request
# of the rows' placement, so that one that starts to is compared.
UNPLACED: dict[tuple[str, str], str] = {
    (block, name): (
        "The authored construction draws its units with `layout.resistors`, "
        "not through the rows' placement (voltage_divider_authored_layout.py), "
        "so its Python declares no rows to compare its diagram's with."
    )
    for block, name in (
        ("voltage_divider", "voltage_divider_authored"),
        ("voltage_divider", "voltage_divider_units2_2_authored"),
    )
}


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


# Each block's layout generator, module:attribute of ic.blocks.
_GENERATORS = {
    "buck_stage": "buck_stage.buck_stage_layout:buck_stage_layout",
    "current_dac": "current_dac.current_dac_layout:current_dac_layout",
    "folded_cascode": "folded_cascode.folded_cascode_layout:folded_cascode_layout",
    "miller_ota": "miller_ota.miller_ota_layout:miller_ota_layout",
    "mirror_bank": "mirror_bank.mirror_bank_layout:mirror_bank_layout",
    "strongarm": "strongarm.strongarm_layout:strongarm_layout",
    "voltage_divider": "voltage_divider.voltage_divider_layout:voltage_divider_layout",
}


class _Stop(Exception):
    """Stops a layout at its rows' placement's request."""


def pythons(variant: Variant) -> Declarations | None:
    """The declarations of the request that ``variant``'s layout makes of
    the rows' placement, its first; None where it makes none."""
    module, _, attribute = f"ic.blocks.{_GENERATORS[variant.block]}".partition(":")
    found = getattr(importlib.import_module(module), attribute)
    assert isinstance(found, LayoutGenerator)
    generator: LayoutGenerator[Message] = found
    params = importlib.import_module(
        f"ic.blocks.{variant.block}.{variant.name}_parameters"
    ).parameters(variant.pdk)
    made: list[Declarations] = []
    request = native.request

    def stopped(*args: Any, **kwargs: Any) -> Any:
        made.append(request(*args, **kwargs).declarations)
        raise _Stop

    with mock.patch.object(native, "request", stopped):
        try:
            generator.draw(params, pdk_lib.load(variant.pdk))
        except _Stop:
            pass
    return made[0] if made else None


def _cells(
    found: Declarations,
) -> Iterator[declarations_pb2.Transistors | declarations_pb2.Taps]:
    """Each row of transistors and of taps of ``found``."""
    for frame in found.frames:
        for row in frame.rows:
            kind = row.WhichOneof("row")
            if kind == "transistors":
                yield row.transistors
            elif kind == "taps":
                yield row.taps


def normal(
    found: Declarations, source: re.Pattern[str] | None = None
) -> tuple[Declarations, list[str]]:
    """``found`` in its normal form: without its rows' sources, and without
    its gaps, a frame's or the frames', where they are one between each two
    neighbours and every one `auto`; and the rows whose source isn't of the
    form ``source``, by their names, where it is given."""
    copy = Declarations()
    copy.CopyFrom(found)
    others = []
    for row in _cells(copy):
        if source is not None and not source.fullmatch(row.source):
            others.append(f"{row.name}: {row.source!r}")
        row.ClearField("source")
    for frame in copy.frames:
        _auto(frame.gaps, len(frame.rows))
    _auto(copy.gaps, len(copy.frames))
    return copy, others


def _auto(gaps: Any, between: int) -> None:
    """``gaps``, of ``between`` neighbours, cleared where they are one
    between each two and every one `auto`, as if none were stated."""
    if len(gaps) == between - 1 and all(
        g.WhichOneof("gap") == "at_least" and g.at_least == 0 for g in gaps
    ):
        del gaps[:]


def same(a: Declarations, b: Declarations) -> bool:
    """Whether two declarations in their normal form are one, every field
    and every submessage's presence."""
    return a.SerializeToString(deterministic=True) == b.SerializeToString(
        deterministic=True
    )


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


def _declarations(text: str) -> Declarations:
    return text_format.Parse(text, Declarations())


# Two rows of one frame, with `gaps` between them.
_TWO_ROWS = """
frames {
  rows { taps { name: "top" net: "vss" } }
  rows { taps { name: "bottom" net: "vss" } }
  %s
}
"""


class NormalTest(unittest.TestCase):
    """What the comparison takes as one, and what not."""

    def test_gaps_every_one_auto_are_none_stated(self) -> None:
        stated, _ = normal(_declarations(_TWO_ROWS % "gaps { at_least: 0 }"))
        omitted, _ = normal(_declarations(_TWO_ROWS % ""))
        self.assertTrue(same(stated, omitted))

    def test_gaps_more_than_one_between_each_two_neighbours_are_kept(self) -> None:
        twice = "gaps { at_least: 0 } gaps { at_least: 0 }"
        stated, _ = normal(_declarations(_TWO_ROWS % twice))
        omitted, _ = normal(_declarations(_TWO_ROWS % ""))
        self.assertFalse(same(stated, omitted))

    def test_a_frame_that_is_no_frame_is_another(self) -> None:
        frame, _ = normal(_declarations(_TWO_ROWS % ""))
        other, _ = normal(_declarations(_TWO_ROWS % "other: true"))
        self.assertFalse(same(frame, other))

    def test_a_value_set_is_not_one_unset(self) -> None:
        unset, _ = normal(_declarations(_TWO_ROWS % ""))
        set_, _ = normal(_declarations(_TWO_ROWS % ""))
        set_.frames[0].rows[0].taps.width.SetInParent()
        self.assertFalse(same(unset, set_))

    def test_sources_are_left_out(self) -> None:
        python, others = normal(
            _declarations(
                _TWO_ROWS.replace('"top"', '"top" source: "x_layout.py:3"') % ""
            ),
            re.compile(r"\w+\.py:\d+"),
        )
        diagram, _ = normal(_declarations(_TWO_ROWS % ""))
        self.assertEqual(others, ["bottom: ''"])
        self.assertTrue(same(python, diagram))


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
