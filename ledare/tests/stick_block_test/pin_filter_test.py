# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end drawing tests for `only`/`without` pin filters on Stick
`contacts(...)` joins, reusing `tapping`'s two-cell row (`X1 X2` over
`:drawn_tapped`):

- splitting `contacts(stages, without = [port("X2.d")])` and
  `contacts(stages, only = [port("X2.d")], cuts = "one")` draws 2 `via3` cuts on
  `X1.d` and 1 stated single cut on `X2.d` alone (`single_cuts` records only
  `t_d.d/stages.X2.d.via`);
- `no_end_pads(at = [label])` on a filtered join releases only that pin's via
  and draws cleanly;
- on a mirrored row (`cells("X1 | X2", mirrored = [part("X1")])` with `mirror_x()`),
  stating `cuts = "one"` on only one side via `only = ["X2.d"]` passes the
  Stick front end and expansion and is refused by the lowering because the two
  mirrored vias disagree.

Usage: pin_filter_test.py <tapping_drawer_arguments> <placing_drawer_arguments>
"""

from __future__ import annotations

import dataclasses
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import child_cells, references
from ledare.layout.drawers import diagram_drawer
from ledare.pdk import testing as pdk_testing

TAPPING_ARGUMENTS = ""
PLACING_ARGUMENTS = ""


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _values(arguments: str, flag: str) -> list[str]:
    """The values of `flag` in the arguments' file."""
    return [
        line.removeprefix(flag + "=")
        for line in _runfile(arguments).read_text().splitlines()
        if line.startswith(flag + "=")
    ]


def _load_block(
    arguments: str,
) -> tuple[
    diagram_drawer.DiagramLayout,
    Any,
    Any,
    child_cells.ChildCells,
]:
    (reference,) = _values(arguments, "--layout")
    layout = references.resolve(reference, _runfile)
    assert isinstance(layout, diagram_drawer.DiagramLayout)
    ((rlocation,),) = [
        [found.removeprefix("gf180mcuD=")]
        for found in _values(arguments, "--parameters-file")
        if found.startswith("gf180mcuD=")
    ]
    pdk = pdk_testing.load("gf180mcuD")
    params = parameters.read_file(
        _runfile(rlocation), layout.schematic.parameters_type, rlocation
    )
    child_layouts = child_cells.child_layouts(
        _values(arguments, "--child-layout"),
        references.resolver(_runfile),
        targets=_values(arguments, "--child-target"),
        contracts=_values(arguments, "--child-contract"),
        pdk="gf180mcuD",
        locate=_runfile,
    )
    children = child_cells.drawn(layout.schematic(params, pdk), pdk, child_layouts)
    return layout, params, pdk, children


def _draw_text(
    layout: diagram_drawer.DiagramLayout,
    params: Any,
    pdk: Any,
    children: child_cells.ChildCells,
    text: str,
) -> diagram_drawer.DrawnLayout:
    with tempfile.TemporaryDirectory() as directory:
        copy = Path(directory) / "pin_filter.stk"
        copy.write_text(text)
        modified = dataclasses.replace(
            layout, diagram=dataclasses.replace(layout.diagram, path=copy)
        )
        return modified.drawn(params, pdk, children)


class PinFilterDrawTest(unittest.TestCase):
    layout: diagram_drawer.DiagramLayout
    params: Any
    pdk: Any
    children: child_cells.ChildCells
    placing_layout: diagram_drawer.DiagramLayout
    placing_params: Any
    placing_pdk: Any
    placing_children: child_cells.ChildCells

    @classmethod
    def setUpClass(cls) -> None:
        cls.layout, cls.params, cls.pdk, cls.children = _load_block(TAPPING_ARGUMENTS)
        (
            cls.placing_layout,
            cls.placing_params,
            cls.placing_pdk,
            cls.placing_children,
        ) = _load_block(PLACING_ARGUMENTS)

    def test_split_only_without_states_single_cut_on_one_pin_alone(self) -> None:
        text = """# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

layout(
    interface = interface(
        exports = [
            expose(
                port("s"),
                sites = {
                    "left": edge_part(w_s, "left"),
                    "mid": between_joins(
                        w_s,
                        contact_set(stages, net("s"), only = [port("X1.s")]),
                        contact_set(stages, net("s"), only = [port("X2.s")]),
                    ),
                    "right": edge_part(w_s, "right"),
                },
            ),
            expose(port("d"), w_d),
            expose(port("g"), w_g),
        ],
        requires_from_parent = [
            connect(port("s"), any_of = ["left", "mid", "right"]),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_s := track(
                            w_s := wire(
                                net("s"),
                                contacts(stages, continues = True),
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                        t_d := track(
                            w_d := wire(
                                net("d"),
                                contacts(stages, without = [port("X2.d")]),
                                contacts(stages, only = [port("X2.d")], cuts = "one"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        t_g := track(
                            w_g := wire(
                                net("g"),
                                contacts(stages),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        single_cuts([net("g")]),
    ],
)
"""
        drawn = _draw_text(self.layout, self.params, self.pdk, self.children, text)
        # Only X2.d's via on net `d` is recorded as a stated single cut; X1.d
        # keeps whatever the lowering fits (2 cuts).
        d_stated = [
            at for sc in drawn.cell.single_cuts if "d" in sc.nets for at in sc.at
        ]
        self.assertEqual(d_stated, ["w_d/stages.X2.d.via"])

        x1, x2 = sorted(drawn.cell.instances, key=lambda inst: inst.bbox.x0)
        via3_d = [
            s.rect for s in drawn.cell.shapes if s.layer == "via3" and s.net == "d"
        ]
        x1_cuts = [r for r in via3_d if x1.bbox.x0 <= r.x0 and r.x1 <= x1.bbox.x1]
        x2_cuts = [r for r in via3_d if x2.bbox.x0 <= r.x0 and r.x1 <= x2.bbox.x1]
        self.assertEqual(len(x1_cuts), 2, f"X1.d should keep 2 cuts: {x1_cuts}")
        self.assertEqual(len(x2_cuts), 1, f"X2.d should have 1 cut: {x2_cuts}")

        # `drawn.choices` keeps the existing `without` filter when reporting
        # the unsplit `X1.d` room's join suggestion.
        (choices,) = drawn.choices
        x1_joins = [
            rj.join
            for room in choices.rooms
            for rj in room.vias
            if rj.via.name == "w_d/stages.X1.d.via"
        ]
        self.assertEqual(len(x1_joins), 1, choices)
        self.assertTrue(
            x1_joins[0].startswith(
                'contacts(stages, without = [port("X2.d")], cuts = "two_'
            ),
            x1_joins[0],
        )

    def test_no_end_pads_on_filtered_join_releases_one_pin_alone(self) -> None:
        text = """# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

layout(
    interface = interface(
        exports = [
            expose(
                port("s"),
                sites = {
                    "left": edge_part(w_s, "left"),
                    "mid": between_joins(
                        w_s,
                        contact_set(stages, net("s"), only = [port("X1.s")]),
                        contact_set(stages, net("s"), only = [port("X2.s")]),
                    ),
                    "right": edge_part(w_s, "right"),
                },
            ),
            expose(port("d"), w_d),
            expose(port("g"), w_g),
        ],
        requires_from_parent = [
            connect(port("s"), any_of = ["left", "mid", "right"]),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_s := track(
                            w_s := wire(
                                net("s"),
                                contacts(stages, continues = True),
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                        t_d := track(
                            w_d := wire(
                                net("d"),
                                contacts(stages, without = [port("X2.d")]),
                                x2_d := contacts(stages, only = [port("X2.d")], cuts = "one"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        t_g := track(
                            w_g := wire(
                                net("g"),
                                contacts(stages),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        single_cuts([net("g")]),
        no_end_pads(at = [x2_d], why = "release only X2.d's via"),
    ],
)
"""
        drawn = _draw_text(self.layout, self.params, self.pdk, self.children, text)
        self.assertEqual(len(drawn.cell.instances), 2)

    def test_mirrored_row_asymmetric_cuts_via_only_is_refused_by_lowering(self) -> None:
        text = """# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

layout(
    interface = interface(
        exports = [
            expose(port("s"), sites = {"col": s_col, "left": edge_part(w_s, "left")}),
            expose(port("d"), sites = {"col": d_col, "top": w_ud}),
            expose(port("g"), g_col),
        ],
        requires_from_parent = [
            connect(port("s"), any_of = ["col", "left"]),
            connect(port("d"), any_of = ["col", "top"]),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                s_col := column(net("s")),
                d_col := column(net("d"), to = "bottom"),
                g_col := column(net("g")),
            ],
            rows = [
                upper := cells(
                    "X1 | X2",
                    mirrored = [part("X1")],
                    turned = [part("X1"), part("X2")],
                    above = [t_ug := track(wire(net("g"), contacts(upper), g_col, layer = "m4"))],
                    below = [
                        t_ud := track(
                            w_ud := wire(
                                net("d"),
                                contacts(left(upper), only = [port("X1.d")]),
                                contacts(right(upper), only = [port("X2.d")], cuts = "one"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        t_us := track(wire(net("s"), contacts(upper), s_col)),
                    ],
                ),
                t_s := track(w_s := wire(net("s"), s_col, to = "left")),
                lower := cells(
                    "X3 | X4",
                    mirrored = [part("X3")],
                    above = [
                        t_ls := track(wire(net("s"), contacts(lower), s_col)),
                        t_ld := track(wire(net("d"), contacts(lower), d_col, layer = "m4")),
                    ],
                    below = [t_lg := track(wire(net("g"), contacts(lower), g_col, layer = "m4"))],
                ),
            ],
            symmetry = [
                mirror_x(within = [upper, t_ud]),
            ],
        ),
    ],
    statements = [
        single_cuts([net("g")]),
    ],
)
"""
        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            _draw_text(
                self.placing_layout,
                self.placing_params,
                self.placing_pdk,
                self.placing_children,
                text,
            )
        message = str(refused.exception)
        self.assertIn("X2.d", message)
        self.assertIn("X1.d", message)
        self.assertIn("mirror images take their cuts alike", message)


if __name__ == "__main__":
    TAPPING_ARGUMENTS = sys.argv.pop(1)
    PLACING_ARGUMENTS = sys.argv.pop(1)
    unittest.main()
