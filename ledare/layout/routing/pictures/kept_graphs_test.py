"""The graphs that ledare/layout's stated_techniques_test keeps as text
(kept_graphs.py) are their pictures' expansions still, and draw the cells
that their pictures draw: each kept graph equal to its picture's expansion
on every PDK, and its finished cell's library, lowered as the test lowers
it, byte for byte its picture's, drawn by `draw`, or, of a graph whose
cell doesn't finish, the cell's message; and for the shielded
graph's spacings, which the test adds to it as a diagram's expansion holds
them, at 2 and 20 times the least spacing, the same of the picture expanded
with the spacing stated, the factor of 20 refused by the lowering on both.
So a regeneration that changes what a test doesn't assert fails here. A
test of the pictures', which 7h deletes with them and kept_graphs.py."""

from __future__ import annotations

import os
import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.layout import Layout
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Graph, Spacing
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.pictures import Stated, draw, expand, parse, spacing
from ledare.layout.routing.pictures.kept_graphs import KEPT, Kept, written


def _kept(name: str) -> Path:
    """The kept graph's file ``name`` in ledare/layout/testdata."""
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(f"_main/ledare/layout/testdata/{name}")
    assert found is not None and os.path.exists(found), name
    return Path(found)


def _expanded(kept: Kept, pdk: str, stated: Sequence[Stated]) -> Graph:
    """``kept``'s picture expanded on its rows on ``pdk`` with ``stated``."""
    _, native = kept.placed(pdk)
    return expand(
        parse(kept.picture),
        native,
        name="kept",
        symmetry=kept.symmetry,
        techniques=stated,
    ).graph


def _pictures_cell(kept: Kept, pdk: str, stated: Sequence[Stated]) -> bytes:
    """``kept``'s picture drawn by `draw` with ``stated`` and finished: its
    cell's library."""
    layout, native = kept.placed(pdk)
    expansion = expand(
        parse(kept.picture),
        native,
        name="kept",
        symmetry=kept.symmetry,
        techniques=stated,
    )
    draw(layout, expansion, native)
    return _library(layout, pdk, kept.finishes)


def _kept_cell(kept: Kept, pdk: str, stated: Sequence[Stated], graph: Graph) -> bytes:
    """``graph`` lowered on ``kept``'s rows on ``pdk`` with ``stated``
    stated, as stated_techniques_test lowers it, and finished: its cell's
    library."""
    layout, native = kept.placed(pdk)
    layout.state(*stated)
    apply_lowering(layout, graph, native.pins, objects_of(native))
    return _library(layout, pdk, kept.finishes)


def _library(layout: Layout, pdk: str, finishes: bool = True) -> bytes:
    """The finished cell's library, or where it doesn't finish, the cell's
    message as it stands."""
    if not finishes:
        return layout.cell.proto().SerializeToString(deterministic=True)
    return layout.finish().library(pdk).SerializeToString(deterministic=True)


def _spaced(times: int) -> Spacing:
    """The routing IR's spacing of ina from vss that stated_techniques_test
    adds to the shielded graph."""
    stated = f'spacing("ina", "vss", times={times})'
    return Spacing(stated, ("ina",), ("vss",), times, label=stated)


def _file(kept: Kept, pdk: str) -> str:
    """The file that holds ``kept``'s graph on ``pdk``."""
    names = written(kept)
    return f"{kept.name}.txtpb" if len(names) == 1 else f"{kept.name}_{pdk}.txtpb"


class KeptGraphsTest(unittest.TestCase):
    def test_each_kept_graph_is_its_pictures_expansion(self) -> None:
        for kept in KEPT:
            for pdk in kept.pdks:
                with self.subTest(kept=kept.name, pdk=pdk):
                    self.assertEqual(
                        graph_texts.read(_kept(_file(kept, pdk))),
                        _expanded(kept, pdk, kept.stated),
                    )

    def test_each_kept_graph_draws_its_pictures_cell(self) -> None:
        for kept in KEPT:
            for pdk in kept.pdks:
                with self.subTest(kept=kept.name, pdk=pdk):
                    graph = graph_texts.read(_kept(_file(kept, pdk)))
                    self.assertEqual(
                        _kept_cell(kept, pdk, kept.stated, graph),
                        _pictures_cell(kept, pdk, kept.stated),
                    )

    def test_the_shielded_graph_with_a_spacing_is_its_pictures(self) -> None:
        (kept,) = (k for k in KEPT if k.name == "shielded")
        for pdk in kept.pdks:
            for times in (2, 20):
                with self.subTest(pdk=pdk, times=times):
                    stated = (spacing("ina", "vss", times=times),)
                    graph = replace(
                        graph_texts.read(_kept(_file(kept, pdk))),
                        spacings=(_spaced(times),),
                    )
                    self.assertEqual(graph, _expanded(kept, pdk, stated))
                    if times == 20:
                        # Too far apart to fit, on both.
                        with self.assertRaises(ConstraintError):
                            _kept_cell(kept, pdk, stated, graph)
                        with self.assertRaises(ConstraintError):
                            _pictures_cell(kept, pdk, stated)
                        continue
                    self.assertEqual(
                        _kept_cell(kept, pdk, stated, graph),
                        _pictures_cell(kept, pdk, stated),
                    )


if __name__ == "__main__":
    unittest.main()
