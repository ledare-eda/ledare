"""The layout view's regions on every block's view.

The region that the view draws where a free item may stand is the box of its
nearest limits as the lowering orders against them, so the item, as the
lowering placed it, stands within it (docs/decisions/layout_library.md, "The
layout view draws where a free item may stand ...").
"""

import json
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import Runfiles

# Coordinates are whole nanometres; a centre may fall on a half.
_SLACK_NM = 0.5


def _scene(rlocation: str) -> dict[str, object]:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    resolved = runfiles.Rlocation(rlocation)
    assert resolved is not None, f"missing runfile {rlocation}"
    html = Path(resolved).read_text(encoding="utf-8")
    match = re.search(
        r'<script type="application/json">(.*?)</script>', html, re.DOTALL
    )
    assert match is not None, f"no scene in {rlocation}"
    parsed: dict[str, object] = json.loads(match.group(1))
    return parsed


class LayoutViewRegionsTest(unittest.TestCase):
    views: list[str] = []

    def test_every_free_item_stands_within_its_region_as_placed(self) -> None:
        self.assertGreater(len(self.views), 50)
        regions = 0
        for view in self.views:
            entities = _scene(view)["entities"]
            assert isinstance(entities, list)
            for ent in entities:
                box = ent["pBox"]
                cx = (box[0] + box[2]) / 2
                cy = (box[1] + box[3]) / 2
                for ov in ent["overlays"]:
                    if ov["k"] != "range":
                        continue
                    regions += 1
                    p = ov["p"]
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
        self.assertGreater(regions, 1000)


if __name__ == "__main__":
    LayoutViewRegionsTest.views = [a for a in sys.argv[1:] if a.endswith("_view.html")]
    unittest.main(argv=sys.argv[:1])
