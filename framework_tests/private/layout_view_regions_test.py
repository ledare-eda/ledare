# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layout view's regions and its Logical placement on every block's view.

The region that the view draws where a free item may stand is the box of its
nearest limits as the lowering orders against them, so the item, as the
lowering placed it, stands within it, and so does it as Logical stands it,
whose placement holds the orders, a row's contacts in their order, and stands
a mirror pair mirrored about its axis, or reports the inputs that can't hold
together (docs/internal/decisions/layout_library.md, "The layout view draws where a free
item may stand ..." and "The Logical placement across is solved exactly ...").
A frame's rows stand in Logical in the order in which they are placed, and each
order up and down holds there, between two frames too, with no two wires of
different nets on each other ("Logical holds every order up and down ...").
"""

import json
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import Runfiles

# Coordinates are whole nanometres; a centre may fall on a half.
_SLACK_NM = 0.5


def _resolve(rlocation: str) -> str:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    resolved = runfiles.Rlocation(rlocation)
    assert resolved is not None, f"missing runfile {rlocation}"
    return resolved


def _scene(rlocation: str) -> dict[str, object]:
    html = Path(_resolve(rlocation)).read_text(encoding="utf-8")
    match = re.search(
        r'<script type="application/json">(.*?)</script>', html, re.DOTALL
    )
    assert match is not None, f"no scene in {rlocation}"
    parsed: dict[str, object] = json.loads(match.group(1))
    return parsed


class LayoutViewRegionsTest(unittest.TestCase):
    views: list[str] = []
    summaries: list[str] = []

    def _within(self, box_key: str, region_key: str) -> int:
        regions = 0
        for view in self.views:
            entities = _scene(view)["entities"]
            assert isinstance(entities, list)
            for ent in entities:
                box = ent[box_key]
                cx = (box[0] + box[2]) / 2
                cy = (box[1] + box[3]) / 2
                for ov in ent["overlays"]:
                    if ov["k"] != "range":
                        continue
                    regions += 1
                    p = ov[region_key]
                    with self.subTest(view=Path(view).name, item=ent["name"]):
                        if ov["axes"] in ("x", "xy"):
                            self.assertTrue(
                                p[0] - _SLACK_NM <= cx <= p[2] + _SLACK_NM,
                                f"x {cx} outside {p}",
                            )
                        if ov["axes"] in ("y", "xy"):
                            self.assertTrue(
                                p[1] - _SLACK_NM <= cy <= p[3] + _SLACK_NM,
                                f"y {cy} outside {p}",
                            )
        return regions

    def test_every_free_item_stands_within_its_region_in_logical(self) -> None:
        self.assertGreater(self._within("lBox", "l"), 1000)

    def test_a_pair_that_the_lowering_mirrors_is_mirrored_in_logical(self) -> None:
        # A pair is mirrored across where the lowering placed its two items
        # mirrored about the placed axis, apart; Logical stands them mirrored
        # about its own.
        pairs = 0
        for view in self.views:
            data = _scene(view)
            axes = data["axes"]
            assert isinstance(axes, list)
            if not axes:
                continue
            l_axis = (axes[0]["l"][0] + axes[0]["l"][2]) / 2
            p_axis = (axes[0]["p"][0] + axes[0]["p"][2]) / 2
            entities = data["entities"]
            assert isinstance(entities, list)
            for i, ent in enumerate(entities):
                if ent["kind"] not in ("column", "via", "end", "edge"):
                    continue
                for j in ent["mates"]:
                    mate = entities[j]
                    if j < i or mate["kind"] != ent["kind"]:
                        continue
                    p1 = (ent["pBox"][0] + ent["pBox"][2]) / 2 - p_axis
                    p2 = (mate["pBox"][0] + mate["pBox"][2]) / 2 - p_axis
                    if abs(p1 + p2) > 5 or abs(p1 - p2) < 5:
                        continue
                    pairs += 1
                    l1 = (ent["lBox"][0] + ent["lBox"][2]) / 2 - l_axis
                    l2 = (mate["lBox"][0] + mate["lBox"][2]) / 2 - l_axis
                    with self.subTest(
                        view=Path(view).name, pair=(ent["name"], mate["name"])
                    ):
                        self.assertAlmostEqual(l1, -l2, delta=_SLACK_NM)
                        # Two places, never both on the axis.
                        self.assertGreater(abs(l1), _SLACK_NM)
                # A place that is its own mirror image stands on the axis.
                if any("anchored on the symmetry axis" in h for h in ent["heldBy"]):
                    cx = (ent["lBox"][0] + ent["lBox"][2]) / 2 - l_axis
                    with self.subTest(view=Path(view).name, on_axis=ent["name"]):
                        self.assertAlmostEqual(cx, 0.0, delta=_SLACK_NM)
        self.assertGreater(pairs, 500)

    def test_no_view_reports_a_conflict_of_its_orders(self) -> None:
        # The orders of every block hold together: the placement reports none
        # (a report names orders of the inputs that contradict, never one of
        # the solver's own).
        self.assertGreater(len(self.summaries), 50)
        for summary in self.summaries:
            text = Path(_resolve(summary)).read_text(encoding="utf-8")
            with self.subTest(view=Path(summary).name):
                self.assertNotIn("Order Conflicts", text)

    def test_rows_stand_in_logical_in_the_order_in_which_they_are_placed(self) -> None:
        # Two rows of one frame, which stand one over the other, as two rows of
        # frames side by side don't.
        pairs = 0
        for view in self.views:
            scene = _scene(view)
            entities, headers = scene["entities"], scene["rowHeaders"]
            assert isinstance(entities, list)
            assert isinstance(headers, list)
            rows = sorted(
                (entities[h["entity"]] for h in headers), key=lambda r: -r["pBox"][3]
            )
            for i, upper in enumerate(rows):
                up, ul = upper["pBox"], upper["lBox"]
                for lower in rows[i + 1 :]:
                    lp, ll = lower["pBox"], lower["lBox"]
                    if up[0] >= lp[2] or lp[0] >= up[2] or up[1] < lp[3]:
                        continue
                    pairs += 1
                    with self.subTest(
                        view=Path(view).name, upper=upper["name"], lower=lower["name"]
                    ):
                        self.assertGreaterEqual(ul[1], ll[3])
        self.assertGreater(pairs, 500)

    def test_no_order_up_and_down_is_broken_in_logical(self) -> None:
        # The graph's orders and its columns' pieces, counted by the view.
        between = 0
        for summary in self.summaries:
            text = Path(_resolve(summary)).read_text(encoding="utf-8")
            match = re.search(
                r"Orders up and down in Logical: \d+, (\d+) not held; "
                r"between frames (\d+), (\d+) not held",
                text,
            )
            assert match is not None, summary
            between += int(match.group(2))
            with self.subTest(view=Path(summary).name):
                self.assertEqual(int(match.group(1)), 0, "not held")
                self.assertEqual(int(match.group(3)), 0, "not held between frames")
        self.assertGreater(between, 100)

    def test_a_columns_joins_keep_their_order_in_logical(self) -> None:
        # The same from the page's own places: a column's vias and ends stand in
        # Logical in the order in which the lowering placed them, which the
        # column's pieces give, whatever frames they join.
        def middle(box: list[float]) -> tuple[float, float]:
            return (box[0] + box[2]) / 2, (box[1] + box[3]) / 2

        pairs = 0
        for view in self.views:
            entities = _scene(view)["entities"]
            assert isinstance(entities, list)
            joins = [e for e in entities if e["kind"] in ("via", "end", "edge")]
            for col in entities:
                if col["kind"] != "column":
                    continue
                lx, _ = middle(col["lBox"])
                px, _ = middle(col["pBox"])
                _, p0, _, p1 = col["pBox"]
                on = [
                    j
                    for j in joins
                    if j["net"] == col["net"]
                    and abs(middle(j["lBox"])[0] - lx) < _SLACK_NM
                    and abs(middle(j["pBox"])[0] - px) <= _SLACK_NM
                    and p0 - _SLACK_NM <= middle(j["pBox"])[1] <= p1 + _SLACK_NM
                ]
                on.sort(key=lambda j: -middle(j["pBox"])[1])
                for upper, lower in zip(on, on[1:]):
                    apart = middle(upper["pBox"])[1] - middle(lower["pBox"])[1]
                    if apart <= _SLACK_NM:
                        continue
                    pairs += 1
                    with self.subTest(
                        view=Path(view).name, upper=upper["name"], lower=lower["name"]
                    ):
                        self.assertGreater(
                            middle(upper["lBox"])[1], middle(lower["lBox"])[1]
                        )
        self.assertGreater(pairs, 1000)

    def test_no_two_nets_wires_lie_on_each_other_in_logical(self) -> None:
        # Each wire across as Logical draws it: a morph rectangle (layer, Logical
        # box, placed box, net, device, entity) that no device has, wider than
        # high, a tap row's rail among them. Two on one track, as a mirror pair's
        # halves, share its height by what the track is, and a row's own drawing
        # places the wires within it.
        wires = 0
        for view in self.views:
            scene = _scene(view)
            morph, entities, nets = scene["morph"], scene["entities"], scene["nets"]
            assert isinstance(morph, list)
            assert isinstance(entities, list)
            assert isinstance(nets, list)
            rows = [e["lBox"] for e in entities if "row" in e["kind"]]
            runs = [
                (m[1:5], m[9], m[11])
                for m in morph
                if m[9] is not None
                and m[10] is None
                and m[3] - m[1] > m[4] - m[2] + 1
                and (m[11] is None or entities[m[11]]["kind"] in ("track", "tap rail"))
            ]
            wires += len(runs)
            for i, (a, net, track) in enumerate(runs):
                for b, other, second in runs[i + 1 :]:
                    if net == other or (track is not None and track == second):
                        continue
                    if min(a[2], b[2]) - max(a[0], b[0]) <= _SLACK_NM:
                        continue
                    middles = [(a[1] + a[3]) / 2, (b[1] + b[3]) / 2]
                    if track is None and second is None:
                        if any(
                            r[1] <= min(middles) and max(middles) <= r[3] for r in rows
                        ):
                            continue
                    with self.subTest(
                        view=Path(view).name,
                        nets=(nets[net]["name"], nets[other]["name"]),
                    ):
                        self.assertGreaterEqual(
                            max(a[1], b[1]), min(a[3], b[3]), f"{a} and {b}"
                        )
        self.assertGreater(wires, 2000)

    def test_a_rows_contacts_keep_their_order_and_their_rows_mapping(self) -> None:
        # Each transistor row's adjacent contacts at distinct places stand in
        # the order in which they stand, and each at the Logical x that its
        # row's mapping gives where it stands.
        pairs = 0
        for summary in self.summaries:
            text = Path(_resolve(summary)).read_text(encoding="utf-8")
            match = re.search(
                r"Row contacts in Logical: (\d+) adjacent pair\(s\), (\d+) reversed, "
                r"(\d+) off their row's mapping",
                text,
            )
            assert match is not None, summary
            pairs += int(match.group(1))
            with self.subTest(view=Path(summary).name):
                self.assertEqual(int(match.group(2)), 0, "reversed")
                self.assertEqual(int(match.group(3)), 0, "off the row's mapping")
        self.assertGreater(pairs, 2000)

    def test_a_rows_contacts_and_gates_keep_their_order_in_the_drawing(self) -> None:
        # The same from the scene's own coordinates: in each transistor row,
        # the contacts' drawn rectangles (on m1) that stand apart as placed
        # stand in that order in Logical, and each gate, drawn by the row's
        # mapping, between the two contacts that flank it as placed.
        pairs = gates = 0
        for view in self.views:
            data = _scene(view)
            layers = data["layers"]
            entities = data["entities"]
            morph = data["morph"]
            assert isinstance(layers, list)
            assert isinstance(entities, list)
            assert isinstance(morph, list)
            for i, ent in enumerate(entities):
                if ent["kind"] != "transistor row":
                    continue
                # A morph rectangle: layer, Logical box, placed box, net,
                # device, entity, group.
                own = [m for m in morph if m[11] == i]
                contacts = sorted(
                    ((m[5] + m[7]) / 2, (m[1] + m[3]) / 2, m)
                    for m in own
                    if layers[m[0]][2].startswith("m1")
                )
                for a, b in zip(contacts, contacts[1:]):
                    # Rectangles that overlap as placed are one strap.
                    if b[2][5] < a[2][7]:
                        continue
                    pairs += 1
                    with self.subTest(view=Path(view).name, row=ent["name"], at=b[0]):
                        self.assertGreater(b[1], a[1] + _SLACK_NM)
                for m in own:
                    if "poly" not in layers[m[0]][2]:
                        continue
                    px = (m[5] + m[7]) / 2
                    lx = (m[1] + m[3]) / 2
                    left = [c for c in contacts if c[2][7] <= px]
                    right = [c for c in contacts if c[2][5] >= px]
                    if not left or not right:
                        continue
                    gates += 1
                    with self.subTest(view=Path(view).name, row=ent["name"], gate=px):
                        self.assertGreaterEqual(lx, max(left)[1] - _SLACK_NM)
                        self.assertLessEqual(lx, min(right)[1] + _SLACK_NM)
        self.assertGreater(pairs, 1500)
        self.assertGreater(gates, 1000)

    def test_a_transistor_rows_shapes_stand_in_it(self) -> None:
        # Its diffusion and its gates, as placed, stand within the row's own box
        # and not another frame's row at the same height.
        shapes = 0
        for view in self.views:
            data = _scene(view)
            layers, entities, morph = data["layers"], data["entities"], data["morph"]
            assert isinstance(layers, list)
            assert isinstance(entities, list)
            assert isinstance(morph, list)
            for m in morph:
                if m[11] is None or not layers[m[0]][2].startswith(("diff", "poly")):
                    continue
                row = entities[m[11]]
                if row["kind"] != "transistor row":
                    continue
                shapes += 1
                box = row["pBox"]
                with self.subTest(view=Path(view).name, row=row["name"], at=m[5:9]):
                    self.assertGreaterEqual(m[5], box[0] - _SLACK_NM)
                    self.assertGreaterEqual(m[6], box[1] - _SLACK_NM)
                    self.assertLessEqual(m[7], box[2] + _SLACK_NM)
                    self.assertLessEqual(m[8], box[3] + _SLACK_NM)
        self.assertGreater(shapes, 3000)

    def test_every_free_item_stands_within_its_region_as_placed(self) -> None:
        self.assertGreater(len(self.views), 50)
        self.assertGreater(self._within("pBox", "p"), 1000)


if __name__ == "__main__":
    LayoutViewRegionsTest.views = [a for a in sys.argv[1:] if a.endswith("_view.html")]
    LayoutViewRegionsTest.summaries = [
        a for a in sys.argv[1:] if a.endswith("_view_summary.txt")
    ]
    unittest.main(argv=sys.argv[:1])
