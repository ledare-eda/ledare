"""derived_gaps.py's `discovered` lists what each lowering found in its
discovery problem on both of the paths that `lowerings` records, so that a
test that compares two drawings' discoveries compares what they found and
not an empty list with an empty one (proposals/stick_blocks.md, 7d):

- a stick diagram of Ledare's own, //ledare/tests/stick_block_test:drawn's
  drawn.stk, which copies no block, drawn in the test's process as a tool
  draws it (ledare/layout/stick/diagram.py, `DiagramLayout`), whose
  lowering runs through `lowered.apply_lowering` and `lowered.lower`;
- a picture fixture, the widths' `square_small` (fixture_goldens.py),
  whose `draw` lowers through `expansion.lower`, and whose arrays the
  rule holds on gf180mcuD.

On each, on both PDKs, it lists each lowering's discovery once and in the
order lowered, as `lowered.lower_with`, which both paths call once for each
lowering, returns them; what it lists holds orders' candidates, and on the
picture the vias that the arrays' rule holds; and the drawing again with
its gaps pinned where its lowerings stood them, and with each at least its
value, lists the same, as derived_gaps_test.py compares them.

    discovered_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare.layout.layout import Layout
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.pictures import fixture_goldens
from ledare.layout.routing.pictures.derived_gaps import (
    candidates_found,
    chosen,
    discovered,
    pinned_gaps,
    stated,
    vias_held,
)
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters
from ledare.units import nm

_BLOCK = "//ledare/tests/stick_block_test:drawn"

# The block's parameters, its parameters files' (parameters/<pdk>.txtpb).
_PARAMETERS = {
    "gf180mcuD": DrawnParameters(w=nm(560)),
    "sky130A": DrawnParameters(w=nm(420)),
}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments."""

    diagram: Path
    descriptors: Path
    programs: diagram.Programs


def _diagram(pdk: str) -> Layout:
    """The block drawn afresh from its diagram on ``pdk``."""
    layout = diagram.DiagramLayout(
        drawn,
        diagram.Diagram(
            _Files.diagram, _Files.descriptors, tuple(fixture_goldens.PDKS), _BLOCK
        ),
        _Files.programs,
    )
    return layout.draw(_PARAMETERS[pdk], pdk_lib.load(pdk))


def _picture(pdk: str) -> Layout:
    """The widths' `square_small` fixture drawn on ``pdk``."""
    (fixture,) = [
        f for f in fixture_goldens.fixtures("widths") if f.name == "square_small"
    ]
    return fixture.drawn(pdk)


@contextmanager
def _lowered() -> Iterator[list[DrawnGraph]]:
    """What each lowering within it drew, read where both paths meet, once
    for each lowering (`lowered.lower_with`), independently of
    `lowerings`."""
    found: list[DrawnGraph] = []
    lower_with = lowered.lower_with

    def lowering(*args: Any, **kwargs: Any) -> DrawnGraph:
        drawn = lower_with(*args, **kwargs)
        found.append(drawn)
        return drawn

    with mock.patch.object(lowered, "lower_with", lowering):
        yield found


def _listed(drawn: list[DrawnGraph]) -> list[tuple[str, object]]:
    """What `discovered` is to list of ``drawn``: each pass's vias that
    the arrays' rule holds, and its orders' candidates, lowering by
    lowering, pass by pass."""
    said: list[tuple[str, object]] = []
    for d in drawn:
        for f in d.discovery.passes:
            if f.clusters is not None:
                said.append(("arrays", f.clusters))
            if f.candidates is not None:
                said.append(("orders", f.candidates))
    return said


class DiscoveredTest(unittest.TestCase):
    def check(self, draw: Callable[[str], Layout], *, arrays: bool) -> None:
        """``draw``'s discovery on each PDK listed, each lowering's once and
        in order, not empty, with its orders' candidates, and with
        ``arrays`` the vias that the arrays' rule holds on some PDK; and
        the same with its gaps pinned, and with each at least its value."""
        held = 0
        for pdk in fixture_goldens.PDKS:
            with self.subTest(pdk=pdk):
                with _lowered() as each, discovered() as found:
                    derived = draw(pdk)
                self.assertGreater(len(each), 0)
                self.assertEqual(found, _listed(each))
                self.assertGreater(candidates_found(found), 0)
                held += vias_held(found)
                native = derived.native_rows
                assert native is not None
                gaps = pinned_gaps(chosen(derived), native)
                for least in (False, True):
                    with stated(gaps, least=least) as changed, discovered() as again:
                        draw(pdk)
                    self.assertEqual(len(changed), 1, changed)
                    self.assertEqual(again, found)
        if arrays:
            self.assertGreater(held, 0)

    def test_a_stick_diagrams_discovery_is_listed(self) -> None:
        self.check(_diagram, arrays=False)

    def test_a_pictures_discovery_is_listed(self) -> None:
        self.check(_picture, arrays=True)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--diagram",
        "--descriptors",
        "--stick-declarations",
        "--stick-expand",
        "--pdk-descriptors",
    ):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
    )
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
