"""DRC/LVS evidence for the composition primitives, on each supported PDK."""

import os
import sys
import tempfile
import unittest
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from pathlib import Path

from ic.ledare.layout import composition_cases, connection_cases
from ic.ledare.layout import rows_check_test as checks
from ic.ledare.layout.layout import DrawnComposition, Layout
from ic.ledare.pdk import pdk as pdk_lib


class CompositionCheckTest(unittest.TestCase):
    def test_layouts(self) -> None:
        pdk = pdk_lib.load(checks.PDK)
        cases: dict[str, Callable[[], tuple[Layout, DrawnComposition]]] = {
            "attached_feedback": partial(connection_cases.attachments, pdk),
            "attached_left": partial(connection_cases.attachments, pdk, left=True),
            "attached_larger": partial(
                connection_cases.attachments, pdk, cap_size=18000
            ),
            "connected_stages": partial(connection_cases.stages, pdk),
            "shielded_connections": partial(
                connection_cases.stages, pdk, shielded=True
            ),
            "connected_fanout": partial(connection_cases.stages, pdk, fanout=True),
            "connected_nested": partial(connection_cases.stages, pdk, nested=True),
            "balanced_exit": partial(connection_cases.balanced, pdk),
            "authored_lanes": partial(connection_cases.opposing, pdk, authored=True),
            "unequal_bottom": partial(composition_cases.unequal, pdk),
            "unequal_top": partial(composition_cases.unequal, pdk, align="top"),
            "shielded_bottom": partial(composition_cases.unequal, pdk, shielded=True),
            "shielded_top": partial(
                composition_cases.unequal, pdk, align="top", shielded=True
            ),
            "shielded_nested": partial(
                composition_cases.unequal, pdk, nested=True, shielded=True
            ),
            "nested": partial(composition_cases.unequal, pdk, nested=True),
            "split_pair": partial(composition_cases.split_pair, pdk),
            "crossings_and_dummies": partial(
                composition_cases.split_pair, pdk, crossed=True
            ),
        }
        with (
            tempfile.TemporaryDirectory() as directory,
            ThreadPoolExecutor(max_workers=4) as pool,
        ):
            work = Path(directory)
            outputs = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR", directory))

            def check(
                name: str, make: Callable[[], tuple[Layout, DrawnComposition]]
            ) -> checks._Result:
                def build() -> checks._Case:
                    layout, _ = make()
                    return checks._Case(
                        layout.schematic,
                        layout.finish(),
                        compared=False,
                        extracted=True,
                    )

                return checks._check(pdk, name, build, work / name, outputs)

            futures = {
                name: pool.submit(check, name, make) for name, make in cases.items()
            }
            for name, future in futures.items():
                with self.subTest(name=name):
                    result = future.result()
                    self.assertFalse(result.error, result.error)
                    assert result.drc is not None and result.lvs is not None
                    self.assertEqual(result.drc.violations, 0, str(result.drc))
                    self.assertTrue(
                        result.lvs.netlists_match and result.lvs.properties_match,
                        str(result.lvs),
                    )
                    self.assertFalse(result.unnamed, result.unnamed)


if __name__ == "__main__":
    checks.PDK, checks.MAGIC, checks.NETGEN, checks.STRMRUN = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
