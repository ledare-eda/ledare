# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows that `cut`'s drawer places in a test's process
(diagram_drawer.py's `placed_rows`, the rows' extension), drawn through the
block's own reference at each variant's parameters, its child drawn first,
are the build's own: each scope's byte for byte the rows that the build's
rows step wrote of it (`cut_<pdk>_stick`), its subcell's of level 1
(`<def>/rows.binpb` of `cut_<pdk>_stick_level_1_work`) and the block's own
(`cut_<pdk>_stick_rows.binpb`), on both PDKs (drawers/rows_parity.py,
`held_to_build`). stick_block_test's drawer_rows_build_test holds a block of
no subcells so.

    drawer_rows_build_test <rlocation of cut_drawn_golden's arguments>
        --pdk=<pdk> <rlocations of cut_<pdk>_stick> ...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import child_cells, references
from ledare.layout.drawers import diagram_drawer, rows_parity
from ledare.pdk import testing as pdk_testing

_ARGUMENTS: list[str] = []


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _located(rlocation: str) -> Path | None:
    """The file or directory at `rlocation` in the runfiles, None where it
    has no entry there."""
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    return Path(located) if located is not None and Path(located).exists() else None


class DrawerRowsBuildTest(unittest.TestCase):
    def test_each_scopes_rows_are_the_builds(self) -> None:
        lines = _runfile(_ARGUMENTS[0]).read_text().splitlines()
        (reference,) = [a.removeprefix("--layout=") for a in lines if "--layout=" in a]
        layout = references.resolve(reference, _runfile)
        assert isinstance(layout, diagram_drawer.DiagramLayout), layout
        child_layout_args = [
            a.removeprefix("--child-layout=") for a in lines if "--child-layout=" in a
        ]
        child_target_args = [
            a.removeprefix("--child-target=") for a in lines if "--child-target=" in a
        ]
        child_contract_args = [
            a.removeprefix("--child-contract=")
            for a in lines
            if "--child-contract=" in a
        ]
        given_files: dict[str, list[str]] = {}
        for argument in _ARGUMENTS[1:]:
            if argument.startswith("--pdk="):
                given_files[argument.removeprefix("--pdk=")] = []
            else:
                list(given_files.values())[-1].append(argument)
        self.assertEqual(sorted(given_files), ["gf180mcuD", "sky130A"])
        for pdk_name, rlocations in given_files.items():
            with self.subTest(pdk=pdk_name):
                (given,) = [
                    a.removeprefix(f"--parameters-file={pdk_name}=")
                    for a in lines
                    if a.startswith(f"--parameters-file={pdk_name}=")
                ]
                params = parameters.read_file(
                    _runfile(given), layout.schematic.parameters_type, given
                )
                pdk = pdk_testing.load(pdk_name)
                declared = child_cells.child_layouts(
                    child_layout_args,
                    references.resolver(_runfile),
                    targets=child_target_args,
                    contracts=child_contract_args,
                    pdk=pdk_name,
                    locate=_runfile,
                )
                children = child_cells.drawn(
                    layout.schematic(params, pdk), pdk, declared
                )
                # Each that Bazel put in the runfiles: no entry of an empty
                # level's directory, as of a block without subcells.
                built = [p for p in map(_located, rlocations) if p is not None]
                scopes = rows_parity.held_to_build(
                    self, lambda: layout.drawn(params, pdk, children), built
                )
                self.assertEqual(scopes[0], "<block>")
                self.assertTrue([s for s in scopes if s.startswith("level_1/")], scopes)


if __name__ == "__main__":
    _ARGUMENTS.extend(sys.argv[1:])
    unittest.main(argv=sys.argv[:1])
