"""Second-cut choices where two mirrored tracks lift at opposite ends.
The crossing's pads overlap the tracks' end pads, so deciding either
end's pad orientation alone can give the two nets unequal metal."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.lowering.via_choices import (
    _crossing_groups,
    coupled_groups,
)


def _tracks() -> core.Graph:
    """Two mirrored m3 tracks, each end lifted from m2; m4 lifts at the
    lower right and upper left, whose coordinates aren't mirror images.
    An unrelated via belongs to neither track."""
    ends = ("low", "high")
    nodes: list[core.Node] = [core.Via("unrelated", "m2", "m3")]
    segments: list[core.Segment] = []
    for side in ("left", "right"):
        for end in ends:
            name = f"{side}_{end}"
            nodes.extend(
                (
                    core.Junction(name, "m3"),
                    core.Via(name + "_lift", "m2", "m3", at=name),
                    core.Pin(name + "_feed", name + "_feed"),
                )
            )
            segments.append(
                core.Segment(
                    name + "_wire",
                    "m2",
                    name + "_lift",
                    name + "_feed",
                    ("left" if side == "left" else "right") if end == "low" else "up",
                )
            )
        segments.append(
            core.Segment(side + "_track", "m3", side + "_low", side + "_high", "up")
        )
    nodes.extend(
        (
            core.Via("cross_a", "m3", "m4", at="right_low"),
            core.Via("cross_b", "m3", "m4", at="left_high"),
        )
    )
    return core.Graph(
        tuple(nodes),
        tuple(segments),
        correspondences=(
            core.Correspondence(
                "tracks",
                tuple(
                    (f"left_{end}" + suffix, f"right_{end}" + suffix)
                    for end in ends
                    for suffix in ("", "_lift", "_feed")
                ),
                ("left_low_feed", "right_low_feed"),
                "mirror_x",
            ),
        ),
    )


def _groups(graph: core.Graph) -> dict[str, str]:
    """The two mirrored lifts at each height, and the unpaired vias."""
    return {
        n.name: n.name.removeprefix("left_").removeprefix("right_")
        for n in graph.nodes
        if isinstance(n, core.Via)
    }


class CrossingCutsTest(unittest.TestCase):
    def test_crossing_and_both_ends_take_their_cuts_together(self) -> None:
        graph = _tracks()
        nodes = {n.name: n for n in graph.nodes}
        groups = coupled_groups(graph, nodes, _groups(graph))
        self.assertEqual(groups["cross_a"], groups["cross_b"])
        lifts = [v for v in groups if v.endswith("_lift")]
        self.assertEqual(len({groups[v] for v in lifts}), 1)
        self.assertNotEqual(groups["cross_a"], groups[lifts[0]])
        self.assertEqual(groups["unrelated"], "unrelated")

    def test_pairing_vias_or_their_junctions_gives_the_same_choices(self) -> None:
        graph = _tracks()
        nodes = {n.name: n for n in graph.nodes}
        groups = _groups(graph)
        expected = coupled_groups(graph, nodes, groups)
        for vias in (False, True):
            with self.subTest(vias=vias):
                pairs = tuple(
                    (a, b)
                    for a, b in graph.correspondences[0].pairs
                    if isinstance(nodes[a], core.Via) == vias
                )
                aliased = replace(
                    graph,
                    correspondences=(replace(graph.correspondences[0], pairs=pairs),),
                )
                self.assertEqual(coupled_groups(aliased, nodes, groups), expected)

    def test_the_two_heights_take_one_choice_of_cuts(self) -> None:
        # The lifts at both heights of the mirrored tracks, which mirror
        # images alone split by height, are one group: one choice of the
        # solve's (`via_choices.cut_choices`), which takes one way for all.
        graph = _tracks()
        nodes = {n.name: n for n in graph.nodes}
        lifts = [
            n.name
            for n in graph.nodes
            if isinstance(n, core.Via) and n.name.endswith("_lift")
        ]
        separate = {v: g for v, g in _groups(graph).items() if v in lifts}
        self.assertGreater(len({separate[v] for v in lifts}), 1)
        coupled = coupled_groups(graph, nodes, separate)
        self.assertEqual(len({coupled[v] for v in lifts}), 1)

    def test_mirrored_crossing_pads_dont_couple_the_two_heights(self) -> None:
        graph = _tracks()
        graph = replace(
            graph,
            nodes=(
                *graph.nodes,
                core.Via("cross_c", "m3", "m4", at="left_low"),
                core.Via("cross_d", "m3", "m4", at="right_high"),
            ),
        )
        nodes = {n.name: n for n in graph.nodes}
        self.assertEqual(_crossing_groups(graph, nodes), [])
        self.assertEqual(coupled_groups(graph, nodes, _groups(graph)), _groups(graph))

    def test_other_unpaired_vias_dont_couple_the_two_heights(self) -> None:
        graph = _tracks()
        for remove in ("cross_b", "left_track"):
            with self.subTest(remove=remove):
                incomplete = replace(
                    graph,
                    nodes=tuple(n for n in graph.nodes if n.name != remove),
                    segments=tuple(s for s in graph.segments if s.name != remove),
                )
                nodes = {n.name: n for n in incomplete.nodes}
                self.assertEqual(_crossing_groups(incomplete, nodes), [])


if __name__ == "__main__":
    unittest.main()
