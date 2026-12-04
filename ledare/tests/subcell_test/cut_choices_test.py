# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block with subcells chose, in its diagram's names, as its build
writes it on gf180mcuD (proposals/done/stick_blocks.md, 6e): each drawing's own,
the block's own layout's and each subcell's at every level, which
`name_<pdk>_choices` gathers.

The test holds that

- the target gathers the block's file, `name_<pdk>_choices.txtpb`, and one
  directory of each level's, `name_<pdk>_stick_level_<k>_choices`, each
  holding a file of each def of that level, `<def>/choices.txtpb`, the
  defs that the front end wrote there, so that no two actions declare one
  output;
- each def's names are placed in its derived source, under its def's
  name, as its steps name them, and the block's in its own layout's
  derived source, `layout`, every name at a whole piece of the text that
  writes a label of the name's, at the line and the column where it starts,
  found from the text alone (ledare/layout/stick/choices_testing.py);
  `ringed`'s two gaps' bands, at the deepest level, each at its definition
  there, `m := row(...)` over its lines; a drawing whose lowering leaves
  nothing open, as `held`'s, writes its file empty;
- the block drawn in the test's process, as a tool draws it level by
  level (`DiagramLayout`, `drawn_by_program`), gives the same choices,
  each subcell's, the deepest level first, then the block's
  (`Drawn.choices`), each written as the build writes it
  (`diagram_choices.text_of`) the build's file byte for byte.

    cut_choices_test --arguments=<rlocation of the block's drawn golden's
        arguments> --choices <rlocations of name_gf180mcuD_choices>
        --stick <rlocations of name_gf180mcuD_stick>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import child_cells, references
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram, diagram_choices
from ledare.layout.stick.choices_pb2 import DiagramChoices
from ledare.layout.stick.choices_testing import ChoicesChecks, definition, places
from ledare.pdk import testing as pdk_testing

ARGUMENTS = argparse.Namespace()

_PDK = "gf180mcuD"


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    assert found is not None and Path(found).exists(), rlocation
    return Path(found)


def _one(rlocations: list[str], suffix: str) -> Path:
    """The one of `rlocations` that ends with `suffix`."""
    (found,) = [r for r in rlocations if r.endswith(suffix)]
    return _located(found)


def _read(path: Path) -> tuple[DiagramChoices, bytes]:
    """The choices in the file at `path`, and its bytes, as written: read
    as bytes, so that no newline is translated before the comparison."""
    data = path.read_bytes()
    return text_format.Parse(data.decode("utf-8"), DiagramChoices()), data


class ChoicesTest(ChoicesChecks):
    def test_each_drawing_writes_its_own_at_its_sources_lines(self) -> None:
        choices: list[str] = ARGUMENTS.choices
        stick: list[str] = ARGUMENTS.stick
        prefix = choices[0].rpartition("/")[2].partition(f"_{_PDK}_")[0]
        block_file = f"{prefix}_{_PDK}_choices.txtpb"
        levels = sorted(
            int(r.rpartition("_level_")[2].removesuffix("_choices"))
            for r in choices
            if not r.endswith(block_file)
        )
        self.assertEqual(len(choices), 1 + len(levels))
        self.assertEqual(levels, list(range(1, len(levels) + 1)))
        subcells = _one(stick, "_stick_subcells")
        built: list[DiagramChoices] = []
        written: list[bytes] = []
        ringed: list[int] = []
        for level in reversed(levels):
            directory = _one(choices, f"_stick_level_{level}_choices")
            defs = sorted(p.name for p in directory.iterdir())
            self.assertEqual(
                defs, sorted(p.name for p in (subcells / f"level_{level}").iterdir())
            )
            for name in defs:
                with self.subTest(level=level, subcell=name):
                    self.assertEqual(
                        sorted(p.name for p in (directory / name).iterdir()),
                        ["choices.txtpb"],
                    )
                    found, text = _read(directory / name / "choices.txtpb")
                    self.assertEqual((found.subcell, found.source), (name, name))
                    source = subcells / f"level_{level}" / name / "source.stk"
                    self.assert_placed(found, source.read_text())
                    if name == "ringed":
                        ringed.append(level)
                        self.assert_ringed(found, source.read_text())
                    built.append(found)
                    written.append(text)
        own, text = _read(_one(choices, block_file))
        self.assertEqual((own.subcell, own.source), ("", "layout"))
        self.assert_placed(
            own, diagram.derived_source(_one(stick, "_stick_source")).read_text()
        )
        built.append(own)
        written.append(text)
        # `ringed` at the deepest level, whose lowering chose its gaps, as
        # `held`'s and the block's own leave nothing open.
        self.assertEqual(ringed, levels[-1:])
        self.assertTrue(any(list(places(f)) for f in built), built)

        # The same, of the block drawn in the test's process level by level.
        lines = _located(ARGUMENTS.arguments).read_text().splitlines()
        (reference,) = [a.removeprefix("--layout=") for a in lines if "--layout=" in a]
        (given,) = [
            a.removeprefix(f"--parameters-file={_PDK}=")
            for a in lines
            if a.startswith(f"--parameters-file={_PDK}=")
        ]
        layout = references.resolve(reference, _located)
        assert isinstance(layout, diagram_drawer.DiagramLayout), layout
        pdk = pdk_testing.load(_PDK)
        params = parameters.read_binary(
            _located(given), layout.schematic.parameters_type, given
        )
        declared = child_cells.child_layouts(
            [
                a.removeprefix("--child-layout=")
                for a in lines
                if "--child-layout=" in a
            ],
            references.resolver(_located),
        )
        children = child_cells.drawn(layout.schematic(params, pdk), pdk, declared)
        drawn = layout.drawn(params, pdk, children)
        self.assertEqual(list(drawn.choices), built)
        self.assertEqual(
            [diagram_choices.text_of(c).encode("utf-8") for c in drawn.choices], written
        )

    def assert_ringed(self, found: DiagramChoices, text: str) -> None:
        """`ringed`'s two gaps, above and below its row, each band at its
        definition in its derived source, `text`: its ring's rails and its
        row, `m := row(...)`, over its lines."""
        self.assertEqual(
            [(g.taken.upper, g.taken.lower) for g in found.gaps],
            [("ring_top", "m"), ("m", "ring_bottom")],
        )
        for gap in found.gaps:
            self.assert_at(
                gap.upper, definition(text, gap.taken.upper), gap.taken.upper
            )
            self.assert_at(
                gap.lower, definition(text, gap.taken.lower), gap.taken.lower
            )
        rows = definition(text, "m")
        self.assertGreater(text.encode()[rows.start : rows.end].count(b"\n"), 0)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--arguments", required=True)
    parser.add_argument("--choices", nargs="+", required=True)
    parser.add_argument("--stick", nargs="+", required=True)
    parser.parse_known_args(namespace=ARGUMENTS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
