# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end tests of `lower_proxy --rename=reversed` through the real `draw`
and `lower` programs across all 10 stick check families on a PDK.

Draws one representative case from each stick check family twice through the
real `draw` binary — once plainly and once with `lower_stand_in.proxy(...,
rename="reversed")` intercepting `lower` — and asserts that:
- `lower_proxy` actually intercepted and reversed routing names,
- the finished cells have identical fingerprints,
- every draw-consumed field of `Drawn` (`points`, `runs`, `vias_found`,
  `orders_found`, `named_cuts`, `single_vias`, `to_edges`, `kept`, `pins`,
  `meeting`, `shapes` geometry and unmapped node/segment owners, `end_rooms`
  geometry, `choices.{orders, gaps, frame_gaps}`, canonicalized
  `choices.sides`, `choices.rooms` memberships/ways/modes/stated/free-group
  partition, and `cuts_kept`) matches the plain run, and
- every remaining diagnostic trace / synthetic owner field (`decided_points`,
  `access_bounds`, `orders`, `discovery`, synthetic `$`-prefixed
  `shapes[*].owner` fill labels, and `end_rooms[*].owner`) is cleared.

Usage: renaming_proxy_test.py <pdk> --diagram=<rlocation> ...
    --descriptors=<rlocation> --stick-declarations=<rlocation>
    --stick-expand=<rlocation> --stick-check=<rlocation>
    --pdk-descriptors=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from collections import Counter
from dataclasses import replace
from pathlib import Path

from ledare.layout.choices import SideTaken
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2
from ledare.layout.stick.cases import fixture_goldens

PDK = ""

# One representative case per stick check family, each supported on both
# `gf180mcuD` and `sky130A`.
_FAMILY_CASES: tuple[tuple[str, str], ...] = (
    ("capacitors", "over"),
    ("crossings", "two_quads"),
    ("diodes", "both"),
    ("dummies", "two"),
    ("dummy_switches", "switch"),
    ("frames", "mirrored gaps=auto"),
    ("landings", "track"),
    ("resistors", "pair"),
    ("rings", "nmos_side"),
    ("widths", "square"),
)

_RELATION_ORDER: dict[str, int] = {
    "left of": 1,
    "right of": 2,
    "below": 3,
    "above": 4,
}


def _side_key(side: SideTaken) -> tuple[str, str, str, int, int, int]:
    return (
        side.via,
        side.layer,
        side.other,
        0 if side.shape is None else 1,
        -1 if side.shape is None else side.shape,
        _RELATION_ORDER.get(side.relation, 0),
    )


def _node_name(node: graph_pb2.Node) -> str:
    which = node.WhichOneof("kind")
    assert which is not None
    return str(getattr(node, which).name)


def _draw_with_renaming_proxy(
    fixture: fixture_goldens.Fixture, pdk_name: str
) -> tuple[diagram_drawer.DrawnLayout, list[lowering_pb2.LoweringRequest]]:
    generator = fixture.layout()
    assert generator.programs.draw is not None
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        files = work / "runfiles"
        record_dir = work / "recorded"
        lower_stand_in.proxy(files, record_dir, rename="reversed")
        wrapped_draw = lower_stand_in.wrap_draw(
            work / "draw_with_stand_in",
            draw_bin=generator.programs.draw,
            files=files,
        )
        wrapped = replace(
            generator, programs=replace(generator.programs, draw=wrapped_draw)
        )
        drawn = wrapped.drawn(fixture.on(pdk_name), fixture.pdk(pdk_name))
        requests = lower_stand_in.recorded_requests(record_dir)
    return drawn, requests


class RenamingProxyEndToEndTest(unittest.TestCase):
    def _assert_draw_contract_matches(
        self,
        plain: diagram_drawer.DrawnLayout,
        renamed: diagram_drawer.DrawnLayout,
        requests: list[lowering_pb2.LoweringRequest],
    ) -> None:
        # Interception actually ran and reversed routing names.
        self.assertGreater(len(requests), 0)
        first_nodes = [
            _node_name(node)
            for req in requests
            if req.WhichOneof("request") == "first"
            for node in req.first.graph.nodes
        ]
        self.assertGreater(len(first_nodes), 0)
        self.assertTrue(
            all(name.startswith("n") and name[1:].isdigit() for name in first_nodes),
            f"expected reversed aliases in forwarded First request, got {first_nodes[:8]}",
        )

        # Finished cells have identical fingerprints.
        self.assertEqual(renamed.cell.fingerprint(), plain.cell.fingerprint())
        self.assertEqual(len(renamed.choices), len(plain.choices))

        p = plain.lowered
        r = renamed.lowered

        # Diagnostic trace & synthetic owner fields are cleared.
        self.assertEqual(r.decided_points, ())
        self.assertEqual(r.access_bounds, ())
        self.assertEqual(r.orders, ())
        self.assertEqual(r.discovery.groups, ())
        self.assertEqual(r.discovery.passes, ())
        self.assertTrue(all(not owner.startswith("$") for owner, _ in r.shapes))
        self.assertTrue(all(owner == "" for owner, _ in r.end_rooms))

        # Geometry, unmapped node/segment owners, and pass-throughs match.
        self.assertEqual(r.points, p.points)
        self.assertEqual(r.runs, p.runs)
        self.assertEqual(
            Counter(
                ("" if owner.startswith("$") else owner, shape)
                for owner, shape in r.shapes
            ),
            Counter(
                ("" if owner.startswith("$") else owner, shape)
                for owner, shape in p.shapes
            ),
        )
        self.assertEqual(
            Counter(shape for _, shape in r.end_rooms),
            Counter(shape for _, shape in p.end_rooms),
        )
        self.assertEqual(r.pins, p.pins)
        self.assertEqual(r.meeting, p.meeting)
        self.assertEqual(r.kept, p.kept)
        self.assertEqual(r.constraints, p.constraints)
        self.assertEqual(r.objective, p.objective)
        self.assertEqual(r.decided, p.decided)

        # Draw-consumed direct-equality fields match.
        self.assertEqual(r.vias_found, p.vias_found)
        self.assertEqual(r.orders_found, p.orders_found)
        self.assertEqual(r.named_cuts, p.named_cuts)
        self.assertEqual(r.single_vias, p.single_vias)
        self.assertEqual(r.to_edges, p.to_edges)

        # Choices match (`sides` canonicalized; `rooms` and `cuts_kept` hold
        # identical memberships, ways, modes, `stated` flags, and free-group
        # partition under bijective room/free keys).
        pc, rc = p.choices, r.choices
        self.assertEqual(rc.orders, pc.orders)
        self.assertEqual(rc.gaps, pc.gaps)
        self.assertEqual(rc.frame_gaps, pc.frame_gaps)
        self.assertEqual(list(rc.sides), sorted(rc.sides, key=_side_key))
        self.assertEqual(list(rc.sides), sorted(pc.sides, key=_side_key))

        self.assertEqual(len(rc.rooms), len(pc.rooms))
        plain_room_vias: dict[str, tuple[str, ...]] = {}
        renamed_room_vias: dict[str, tuple[str, ...]] = {}
        plain_free_groups: dict[str, set[str]] = {}
        renamed_free_groups: dict[str, set[str]] = {}
        for pr, rr in zip(pc.rooms, rc.rooms, strict=True):
            self.assertEqual(rr.vias, pr.vias)
            self.assertEqual(rr.way, pr.way)
            self.assertEqual(rr.mode, pr.mode)
            self.assertEqual(rr.stated, pr.stated)
            self.assertEqual(bool(rr.free), bool(pr.free))
            vias = tuple(v.via for v in rr.vias)
            self.assertIn(rr.choice, vias)
            plain_room_vias[pr.choice] = vias
            renamed_room_vias[rr.choice] = vias
            if pr.free:
                plain_free_groups.setdefault(pr.free, set()).update(vias)
                renamed_free_groups.setdefault(rr.free, set()).update(vias)
        for free_key, members in renamed_free_groups.items():
            self.assertIn(free_key, members)
        self.assertEqual(
            {frozenset(m) for m in renamed_free_groups.values()},
            {frozenset(m) for m in plain_free_groups.values()},
        )
        self.assertEqual(
            [(renamed_room_vias[choice], why) for choice, why in r.cuts_kept],
            [(plain_room_vias[choice], why) for choice, why in p.cuts_kept],
        )

    def test_every_stick_check_family_draws_the_same_through_renaming_proxy(
        self,
    ) -> None:
        total_rooms = 0
        total_orders = 0
        total_sides = 0
        total_gaps = 0
        total_frame_gaps = 0
        for family, name in _FAMILY_CASES:
            with self.subTest(family=family, case=name, pdk=PDK):
                fixture = fixture_goldens.case(family, name)
                plain = fixture.drawn(PDK)
                renamed, requests = _draw_with_renaming_proxy(fixture, PDK)
                self._assert_draw_contract_matches(plain, renamed, requests)
                rc = renamed.lowered.choices
                total_rooms += len(rc.rooms)
                total_orders += len(rc.orders)
                total_sides += len(rc.sides)
                total_gaps += len(rc.gaps)
                total_frame_gaps += len(rc.frame_gaps)
        self.assertGreater(total_rooms, 0)
        self.assertGreater(total_orders, 0)
        self.assertGreater(total_sides, 0)
        self.assertGreater(total_gaps, 0)
        self.assertGreater(total_frame_gaps, 0)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK = rest[0]
    unittest.main(argv=[sys.argv[0], *rest[1:]])
