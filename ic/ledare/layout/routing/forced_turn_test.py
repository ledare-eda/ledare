"""Select recovery from a freed pad-window conflict, independently of a
block: two mirrored vias and an upright via, with their cut axes stated."""

import unittest

from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.lowering import _forced_turn
from ic.ledare.layout.routing.metric import Conflict, ConstraintError

_GRAPH = core.Graph(
    (
        core.Via("left", "m1", "m2"),
        core.Via("right", "m1", "m2"),
        core.Via("upright", "m1", "m2"),
        core.Junction("unrelated", "m2"),
    ),
    (),
)
_NODES = {n.name: n for n in _GRAPH.nodes}
_PLAN = {
    "left": {"via1": "x"},
    "right": {"via1": "x"},
    "upright": {"via1": "y"},
}
_GROUPS = {"left": "pair", "right": "pair", "upright": "upright"}


def _window(*objects: str, axes: tuple[str, str] = ("x", "x")) -> Conflict:
    """A pad whose two bounds miss by 5 nm; each bound names its objects.
    The mixed-axis case instead contradicts a diagonal bound."""
    constraints = Constraints(5)
    low, high = ("point." + axis for axis in axes)
    constraints.add("$zero", low, 100, "pad's lower bound", objects)
    constraints.add(high, "$zero", -95, "pad's upper bound", objects)
    if low != high:
        constraints.equal(low, high, "diagonal bound", objects)
    try:
        constraints.solve()
    except ConstraintError as error:
        assert error.conflict is not None
        return error.conflict
    raise AssertionError("the pad's bounds held")


class ForcedTurnTest(unittest.TestCase):
    def test_only_the_group_whose_pad_can_shrink_is_turned(self) -> None:
        # Both mirrored pads belong to one group; the upright via is also
        # named, but turning it would grow its pad along this conflict's x.
        for pad in ("left", "right"):
            with self.subTest(pad=pad):
                self.assertEqual(
                    _forced_turn(
                        _window(pad, "upright"), _GRAPH, _NODES, _PLAN, _GROUPS
                    ),
                    {"pair"},
                )
        self.assertEqual(
            _forced_turn(
                _window("left", "upright", axes=("y", "y")),
                _GRAPH,
                _NODES,
                _PLAN,
                _GROUPS,
            ),
            {"upright"},
        )

    def test_other_conflicts_force_no_turn(self) -> None:
        for conflict in (
            _window("unrelated"),
            _window("upright"),
            _window("left", axes=("x", "y")),
            _window("left", axes=("y", "y")),
        ):
            with self.subTest(conflict=conflict.describe()):
                self.assertEqual(
                    _forced_turn(conflict, _GRAPH, _NODES, _PLAN, _GROUPS), set()
                )
        both = {**_PLAN, "upright": {"via1": "x"}}
        self.assertEqual(
            _forced_turn(_window("left", "upright"), _GRAPH, _NODES, both, _GROUPS),
            set(),
        )


if __name__ == "__main__":
    unittest.main()
