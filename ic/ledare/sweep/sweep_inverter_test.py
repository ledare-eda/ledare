"""Sweeps the inverter on GF180MCU, through layout and post-layout simulation.

Usage: sweep_inverter_test.py <params rlocation> <magic rlocation>
       <netgen rlocation> <klayout strmrun rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.spec import spec_report_pb2
from ic.ledare.sweep import sweep, sweep_pb2

PARAMS = ""
MAGIC = ""
NETGEN = ""
KLAYOUT = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _check_or_die(block: sweep.Block, plan: bytes, variant: bytes, _: Path) -> bytes:
    """Stands in for checking a variant: the worker process dies checking
    variant "dies", as if killed for lack of memory."""
    name = sweep_pb2.Variant.FromString(variant).name
    if name == "dies":
        os._exit(1)
    return sweep_pb2.VariantReport(name=name).SerializeToString()


class SweepInverterTest(unittest.TestCase):
    def test_sweep(self) -> None:
        block = sweep.Block(
            label="//ic/blocks/inverter:inverter",
            generator="ic.blocks.inverter.inverter:inverter",
            spec="ic.blocks.inverter.inverter_spec:InverterSpec",
            layout="ic.blocks.inverter.inverter_layout:inverter_layout",
            params={"gf180mcuD": _runfile(PARAMS)},
            magic=_runfile(MAGIC),
            netgen=_runfile(NETGEN),
            klayout=_runfile(KLAYOUT),
        )
        plan = text_format.Parse(
            """
            pdk: "gf180mcuD"
            tests: "test_delay"
            variants { name: "wide" params: "wn { um: 2 }" }
            variants { name: "bad" params: "wn { um: 0.001 }" }
            """,
            sweep_pb2.Sweep(),
        )
        output = Path(tempfile.mkdtemp())
        report = sweep.run(block, plan, output, jobs=2)

        wide, bad = report.variants
        self.assertEqual((wide.name, wide.error), ("wide", ""))
        self.assertIn("wn {\n  um: 2", wide.params)
        self.assertEqual(wide.drc.violations, 0)
        self.assertTrue(wide.lvs.netlists_match and wide.lvs.properties_match)
        self.assertEqual(wide.extracted.netlist, spec_report_pb2.SpecReport.EXTRACTED)
        self.assertEqual(wide.extracted.lvs, wide.lvs)
        # Only the named test ran, before and after layout.
        for spec_report in (wide.schematic, wide.extracted):
            self.assertEqual(
                [(e.test, e.label, e.passed) for e in spec_report.expectations],
                [("test_delay", "delay_10ff", True)],
            )
        # Wiring makes the extracted inverter slower.
        self.assertGreater(
            wide.extracted.expectations[0].worst.value,
            wide.schematic.expectations[0].worst.value,
        )
        for name in ("params.textproto", "layout.gds", "extracted.spice", "log.txt"):
            self.assertTrue((output / "wide" / name).exists(), name)
        # A variant that can't be built is reported, not raised.
        self.assertIn("Error", bad.error)
        self.assertIn("bad", sweep.table(report))

    def test_dead_workers_are_retried_then_reported(self) -> None:
        block = sweep.Block(
            label="//ic/blocks/inverter:inverter",
            generator="ic.blocks.inverter.inverter:inverter",
            spec="ic.blocks.inverter.inverter_spec:InverterSpec",
            layout=None,
            params={"gf180mcuD": _runfile(PARAMS)},
            magic=None,
            netgen=None,
            klayout=None,
        )
        # One at a time, the variants after the dying one must not be blamed.
        for names, jobs in ((("a", "dies", "b", "c"), 2), (("dies", "a", "b"), 1)):
            plan = sweep_pb2.Sweep(
                pdk="gf180mcuD", variants=[{"name": name} for name in names]
            )
            with mock.patch.object(sweep, "_check_serialized", _check_or_die):
                report = sweep.run(block, plan, Path(tempfile.mkdtemp()), jobs=jobs)
            errors = {variant.name: variant.error for variant in report.variants}
            self.assertEqual([v.name for v in report.variants], list(names))
            self.assertEqual({errors[n] for n in names if n != "dies"}, {""})
            self.assertIn("even checked alone", errors["dies"])

    def test_unknown_tests_are_errors(self) -> None:
        block = sweep.Block(
            label="//ic/blocks/inverter:inverter",
            generator="ic.blocks.inverter.inverter:inverter",
            spec="ic.blocks.inverter.inverter_spec:InverterSpec",
            layout=None,
            params={"gf180mcuD": _runfile(PARAMS)},
            magic=None,
            netgen=None,
            klayout=None,
        )
        plan = sweep_pb2.Sweep(
            pdk="gf180mcuD", tests=["test_nothing"], variants=[{"name": "a"}]
        )
        with self.assertRaisesRegex(sweep.SweepError, "no test test_nothing"):
            sweep.run(block, plan, Path(tempfile.mkdtemp()), jobs=1)


if __name__ == "__main__":
    PARAMS, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
