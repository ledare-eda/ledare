# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the block drawn from its stick diagram chose, in the diagram's
names, as its build writes it (`drawn_<pdk>_choices`; proposals/
stick_blocks.md, 6e), on both PDKs:

- every name in it placed at a whole piece of drawn.stk, the source that
  the build's drawing read, which writes a label of the name's, at the
  line and the column where it starts, found from the text alone
  (choices_testing.py); the gate strap's via at its `gate(...)` join, the
  gate column's at its label in the wire's list, and the gap's bands at
  their definitions, the ground rail's over five lines;
- `drawn_<pdk>_choices` gives the block's file and its level 1 directory,
  which a block without subcells writes nothing into: absent from the
  runfiles, as Bazel makes no entry of an empty directory there;
- each of its records the lowering's own, field for field, as the block
  drawn in the test's process by the drawing program, as a tool draws it
  (`DiagramLayout.drawn`), reports them in what its lowering drew
  (`--drawn`, `DrawnLayout.lowered`), and the process's choices
  (`DrawnLayout.choices`, `--choices`) the build's;
- its rooms' `cuts`, each written on its vias' joins, and its gaps'
  `exact_gap`s, written among its statements, in a copy of the diagram,
  draw the same cell, so drawn, whose choices then say each stated: each
  room stated (`RoomTaken.stated`) at the same way, and each gap stated
  exact at the same nm.

    drawn_choices_test <rlocation of drawn_drawn_golden's arguments>
        --pdk=<pdk> <rlocations of drawn_<pdk>_choices> ...
"""

from __future__ import annotations

import dataclasses
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import references
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.derived_gaps import unlike
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.messages import choices_message
from ledare.layout.stick.choices_pb2 import DiagramChoices
from ledare.layout.stick.choices_testing import (
    ChoicesChecks,
    definition,
    occurrence,
    places,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path

_ARGUMENTS: list[str] = []

# What a cell holds that the statements written back record and not what
# it draws: the libraries are the same but for it where `unlike` finds no
# shape, pin or placement that differs.
_SAME = "no shape, pin or placement differs, other data does"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def written_back(text: str, found: DiagramChoices) -> str:
    """`text`, the diagram whose choices `found` gives, with each room's
    `cuts` written on its vias' joins, each join once, and each gap's
    `exact_gap` first among the layout's statements."""
    data = text.encode()
    joins: dict[tuple[int, int], str] = {}
    for room in found.rooms:
        for join in room.vias:
            assert join.join, f"{join.via.name}'s join takes no `cuts`"
            at = (join.via.start, join.via.end)
            assert joins.setdefault(at, join.join) == join.join, at
    for (start, end), join in sorted(joins.items(), reverse=True):
        data = data[:start] + join.encode() + data[end:]
    statements = b"    statements = [\n"
    assert data.count(statements) == 1
    gaps = "".join(f"        {g.statement},\n" for g in found.gaps)
    return data.replace(statements, statements + gaps.encode()).decode()


class ChoicesTest(ChoicesChecks):
    def test_the_choices_are_placed_the_lowerings_own_and_state_the_cell(
        self,
    ) -> None:
        lines = _runfile(_ARGUMENTS[0]).read_text().splitlines()
        (reference,) = [a.removeprefix("--layout=") for a in lines if "--layout=" in a]
        layout = references.resolve(reference, _runfile)
        assert isinstance(layout, diagram_drawer.DiagramLayout), layout
        text = layout.diagram.path.read_text()
        given_files: dict[str, list[str]] = {}
        for argument in _ARGUMENTS[1:]:
            if argument.startswith("--pdk="):
                given_files[argument.removeprefix("--pdk=")] = []
            else:
                list(given_files.values())[-1].append(argument)
        self.assertEqual(sorted(given_files), ["gf180mcuD", "sky130A"])
        for pdk_name, rlocations in given_files.items():
            prefix = own_path(f"ledare/tests/stick_block_test/drawn_{pdk_name}_")
            rlocation, level = (
                prefix + "choices.txtpb",
                prefix + "stick_level_1_choices",
            )
            with self.subTest(pdk=pdk_name):
                self.assertEqual(sorted(rlocations), [rlocation, level])
                (given,) = [
                    a.removeprefix(f"--parameters-file={pdk_name}=")
                    for a in lines
                    if a.startswith(f"--parameters-file={pdk_name}=")
                ]
                params = parameters.read_binary(
                    _runfile(given),
                    layout.schematic.parameters_type,
                    given,
                )
                built = text_format.Parse(
                    _runfile(rlocation).read_text(), DiagramChoices()
                )
                # Each level's directory that the block declares, a block
                # without subcells its level 1's too, as it declares its
                # `cells` and `drawings`: none of its drawings writes there,
                # so the runfiles have no entry of it, which a def's file
                # would make (cut_choices_test finds level 1's).
                files = runfiles.Create()
                found = files.Rlocation(level) if files is not None else None
                self.assertFalse(
                    found is not None
                    and Path(found).exists()
                    and any(Path(found).iterdir()),
                    found,
                )
                self._check(layout, text, params, pdk_testing.load(pdk_name), built)

    def _check(
        self,
        layout: diagram_drawer.DiagramLayout,
        text: str,
        params: Message,
        pdk: pdk_lib.Pdk,
        built: DiagramChoices,
    ) -> None:
        # Placed, every name, at drawn.stk's text; and its rooms, orders
        # and gap, which a single transistor's routing opens.
        self.assertEqual((built.subcell, built.source), ("", "drawn.stk"))
        self.assertTrue(built.rooms and built.orders and built.gaps, built)
        self.assert_placed(built, text)
        # Each of these items wherever a record names it, a room's via, an
        # order's item or a gap's band: the gate strap's via at its
        # `gate(...)` join, the gate column's at its label in the wire's
        # list, the drain contact's via at its `contacts(...)`, the ground
        # rail's piece and its band at its definition, over its lines, and
        # the row's band at its own.
        ground = definition(text, "ground")
        pinned = {
            "t_g.g/m1.g.gate.0.via": occurrence(text, 48, 'gate(m1, "g")'),
            "g_col@t_g": occurrence(text, 48, "g_col"),
            "t_d.d/m1.d.sd.1.via": occurrence(text, 46, 'contacts(m1, "d")'),
            "ground/right_end-s_col": ground,
            "ground": ground,
            "m1": definition(text, "m1"),
        }
        named = [p for p in places(built) if p.name in pinned]
        self.assertEqual({p.name for p in named}, set(pinned))
        self.assertTrue(
            any(p.name in pinned for o in built.orders for p in (o.first, o.second))
        )
        for place in named:
            self.assert_at(place, pinned[place.name])
        (gap,) = built.gaps
        self.assertEqual((gap.upper.name, gap.lower.name), ("ground", "m1"))
        # The ground rail's definition, `ground := rail(...)`, over lines.
        self.assertEqual(text.encode()[gap.upper.start : gap.upper.end].count(b"\n"), 6)
        # The lowering's own records, as the drawing program, drawing the
        # block in the process as a tool does, reports them in what its
        # lowering drew (`--drawn`), and its choices the build's.
        drawn = layout.drawn(params, pdk)
        self.assertEqual(list(drawn.choices), [built])
        reported = choices_message(drawn.lowered.choices)
        self.assertEqual([r.taken for r in built.rooms], list(reported.rooms))
        self.assertEqual([o.taken for o in built.orders], list(reported.orders))
        self.assertEqual([s.taken for s in built.sides], list(reported.sides))
        self.assertEqual([g.taken for g in built.gaps], list(reported.gaps))
        self.assertEqual([g.taken for g in built.frame_gaps], list(reported.frame_gaps))
        # Written back, the same cell, each room and gap stated as chosen.
        with tempfile.TemporaryDirectory() as directory:
            copy = Path(directory) / "drawn.stk"
            copy.write_text(written_back(text, built))
            stated = dataclasses.replace(
                layout, diagram=dataclasses.replace(layout.diagram, path=copy)
            ).drawn(params, pdk)
        a, b = drawn.library, stated.library
        if a != b:
            self.assertEqual(unlike(a, b), _SAME)
        (again,) = stated.choices
        self.assertEqual(
            [(r.taken.choice, r.taken.way) for r in again.rooms],
            [(r.taken.choice, r.taken.way) for r in built.rooms],
        )
        for room in again.rooms:
            self.assertTrue(room.taken.stated, room.taken)
            self.assertEqual(room.taken.mode, lowering_pb2.RoomTaken.STATED)
        self.assertEqual(
            [(g.taken.upper, g.taken.lower, g.taken.stated.nm) for g in again.gaps],
            [(g.taken.upper, g.taken.lower, g.taken.nm) for g in built.gaps],
        )


if __name__ == "__main__":
    _ARGUMENTS.extend(sys.argv[1:])
    unittest.main(argv=sys.argv[:1])
