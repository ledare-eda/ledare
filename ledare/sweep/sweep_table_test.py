# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The table program of a sweep of Bazel targets (sweep_table.py), of
reports of its own: its record holds each report, and each check that
failed to build in its report's field for why, or in `check_errors` for a
report without one, DRC's and the layout's, so that the table shows `error`
in that column alone and lists the words under it, the variant's other
columns standing; the variant's own failure is its error; and the block's
figures for its devices' transients are read from its extraction's file."""

from __future__ import annotations

import shutil
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import exceptions_pb2
from ledare.signoff import reports_pb2
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import spec_report_pb2
from ledare.sweep import sweep, sweep_pb2, sweep_table

_POOL = [sweep.PoolCheck("voltages", "ledare.signoff.voltages.voltages_program", False)]


class SweepTableTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.directory)

    def write(self, name: str, data: bytes) -> Path:
        path = self.directory / name
        path.write_bytes(data)
        return path

    def reports(self, variant: str) -> list[tuple[str, str, Path]]:
        """A variant's spec report before layout, its DRC and its LVS."""
        spec = spec_report_pb2.SpecReport(block="//p:s_" + variant, pdk="gf180mcuD")
        spec.expectations.add(test="test_delay", label="delay", passed=True)
        return [
            (
                variant,
                "schematic",
                self.write(
                    f"{variant}_report_0.txtpb",
                    text_format.MessageToString(spec).encode(),
                ),
            ),
            (
                variant,
                "drc",
                self.write(
                    f"{variant}_drc.binpb",
                    reports_pb2.DrcReport(
                        cell="c", pdk="gf180mcuD"
                    ).SerializeToString(),
                ),
            ),
            (
                variant,
                "lvs",
                self.write(
                    f"{variant}_lvs.binpb",
                    lvs_report_pb2.LvsReport(
                        cell="c",
                        pdk="gf180mcuD",
                        netlists_match=True,
                        properties_match=True,
                    ).SerializeToString(),
                ),
            ),
        ]

    def test_each_failure_in_its_own_column(self) -> None:
        reports = [
            *self.reports("ok"),
            *[found for found in self.reports("drc") if found[1] != "drc"],
            *[found for found in self.reports("lvs") if found[1] != "lvs"],
            *self.reports("sized"),
            *self.reports("volts"),
        ]
        record = sweep_table.assemble(
            "//b:block",
            "gf180mcuD",
            ["ok", "drc", "lvs", "sized", "volts", "lost"],
            reports,
            {
                ("drc", "drc"): "//p:drc's DrcCheck failed:\nmagic stopped",
                ("lvs", "lvs"): "//p:lvs's Lvs failed:\nnetgen stopped",
                ("sized", "layout"): "//p:layout's Layout failed:\ndraw stopped",
                ("volts", "voltages"): "//p:volts's Voltages failed:\nreadings lost",
                ("volts", "signoff"): "//p:signoff's Signoff failed:\nmeasure stopped",
                ("ok", "extracted"): "//p:stage's Simulate failed:\nngspice stopped",
            },
            {"lost": "the analysis of //p:s_lost failed: an own target"},
        )
        variants = {variant.name: variant for variant in record.variants}
        self.assertEqual(list(variants), ["ok", "drc", "lvs", "sized", "volts", "lost"])
        self.assertEqual(record.block, "//b:block")

        # DRC's report has no field for why: the record's `check_errors`,
        # and no DRC report.
        drc = variants["drc"]
        self.assertEqual(
            dict(drc.check_errors), {"drc": "//p:drc's DrcCheck failed:\nmagic stopped"}
        )
        self.assertFalse(drc.HasField("drc"))
        self.assertTrue(drc.lvs.netlists_match)

        # LVS's report holds it in its `result`, which fails its column.
        lvs = variants["lvs"]
        self.assertEqual(lvs.lvs.result, "//p:lvs's Lvs failed:\nnetgen stopped")
        self.assertEqual(lvs.lvs.pdk, "gf180mcuD")
        self.assertFalse(lvs.lvs.netlists_match)
        self.assertEqual(dict(lvs.check_errors), {})

        # The layout's, which gives the size, is a check error too.
        self.assertEqual(
            dict(variants["sized"].check_errors),
            {"layout": "//p:layout's Layout failed:\ndraw stopped"},
        )

        # A pool check's report and the sign-off report hold theirs.
        volts = variants["volts"]
        self.assertEqual(
            volts.voltages.error, "//p:volts's Voltages failed:\nreadings lost"
        )
        self.assertEqual(
            [error.reason for error in volts.signoff.errors],
            ["//p:signoff's Signoff failed:\nmeasure stopped"],
        )

        # A spec report's is a test error of none of its tests.
        (error,) = variants["ok"].extracted.errors
        self.assertEqual(error.test, sweep.UNBUILT)
        self.assertEqual(error.message, "//p:stage's Simulate failed:\nngspice stopped")
        self.assertEqual(
            variants["lost"].error, "the analysis of //p:s_lost failed: an own target"
        )

        table = sweep.table(record, _POOL, {})
        rows = {line.split()[0]: line.split() for line in table.splitlines()[1:7]}
        # variant, size, DRC, LVS, sym, match, em, signoff, volts, delay
        self.assertEqual(rows["ok"][1:9], ["-", "0", "ok", "-", "-", "-", "-", "-"])
        # Its spec check after layout failed to build: its half of each
        # measurement's cell.
        self.assertEqual(rows["ok"][9:], ["0", "/", "error"])
        self.assertEqual(rows["drc"][1:4], ["-", "error", "ok"])
        self.assertEqual(rows["lvs"][1:4], ["-", "0", "FAIL"])
        self.assertEqual(rows["sized"][1:4], ["error", "0", "ok"])
        self.assertEqual(rows["volts"][7:9], ["error", "error"])
        self.assertEqual(rows["lost"][1:3], ["error:", "the"])
        self.assertIn("  ok, post-layout: (its build): ngspice stopped", table)
        self.assertIn(
            "Check errors:\n  drc, DRC: magic stopped\n  sized, size µm: draw stopped",
            table,
        )

    def test_a_spec_check_that_failed_to_build(self) -> None:
        """A spec report that failed to build shows `error` in each of its
        measurements' cells, beside a variant that measured them; and where
        no variant's spec check built, which leaves no measurement's column,
        a `spec` column says so, before layout and after it."""
        record = sweep_table.assemble(
            "//b:block",
            "gf180mcuD",
            ["measured", "unbuilt"],
            [
                *self.reports("measured"),
                *[
                    found
                    for found in self.reports("unbuilt")
                    if found[1] != "schematic"
                ],
            ],
            {("unbuilt", "schematic"): "//p:stage's Simulate failed:\nngspice stopped"},
            {},
        )
        table = sweep.table(record, _POOL, {})
        header, measured, unbuilt = table.splitlines()[:3]
        self.assertEqual(header.split()[-1], "delay")
        self.assertNotIn("spec", header.split())
        self.assertEqual(measured.split()[-1], "0")
        self.assertEqual(unbuilt.split()[-1], "error")

        record = sweep_table.assemble(
            "//b:block",
            "gf180mcuD",
            ["unbuilt"],
            [found for found in self.reports("unbuilt") if found[1] != "schematic"],
            {
                (
                    "unbuilt",
                    "schematic",
                ): "//p:stage's Simulate failed:\nngspice stopped",
                (
                    "unbuilt",
                    "extracted",
                ): "//p:after's Simulate failed:\nngspice stopped",
            },
            {},
        )
        header, row = sweep.table(record, _POOL, {}).splitlines()[:2]
        self.assertEqual(header.split()[-1], "spec")
        self.assertEqual(row.split()[-3:], ["error", "/", "error"])

    def test_a_record_without_check_errors_lists_none(self) -> None:
        record = sweep_table.assemble(
            "//b:block", "gf180mcuD", ["ok"], self.reports("ok"), {}, {}
        )
        self.assertNotIn("Check errors:", sweep.table(record, _POOL, {}))

    def test_the_blocks_figures_for_its_transients(self) -> None:
        path = self.write(
            "transient_figures.binpb",
            exceptions_pb2.TransientFigures(
                figures=[
                    exceptions_pb2.ExtractedTransientFigure(
                        device_class="core", peak=1.2, duty=0.1, why="a logic block's"
                    )
                ]
            ).SerializeToString(),
        )
        figures = sweep_table.figures_of(path)
        self.assertEqual(list(figures), ["core"])
        self.assertEqual(
            (figures["core"].peak, figures["core"].duty, figures["core"].why),
            (1.2, 0.1, "a logic block's"),
        )
        self.assertEqual(sweep_table.figures_of(None), {})

    def test_its_action(self) -> None:
        """What `<name>_all`'s action runs: its record and its table of the
        reports that it is given, in the sweep's order of its variants."""
        table = self.directory / "all.txt"
        record = self.directory / "all.txtpb"
        arguments = [
            "--block=//b:block",
            "--pdk=gf180mcuD",
            "--variant=second",
            "--variant=first",
            f"--table={table}",
            f"--record={record}",
        ] + [
            f"--report={variant}|{check}|{path}"
            for variant, check, path in [
                *self.reports("first"),
                *self.reports("second"),
            ]
        ]
        self.assertEqual(sweep_table.main(arguments), 0)
        written = text_format.Parse(record.read_text(), sweep_pb2.SweepReport())
        self.assertEqual(
            [variant.name for variant in written.variants], ["second", "first"]
        )
        self.assertEqual(written.variants[0].schematic.block, "//p:s_second")
        self.assertTrue(table.read_text().startswith("variant  size µm  DRC  LVS"))

    def test_a_sweep_without_layout(self) -> None:
        """Of a sweep that draws no layout (`--no-layout`): no column of a
        layout's checks, `signoff` and `volts` beside the measurements, each
        of which is the schematic's alone; a check of the circuit that failed
        to build in its own column, as of a sweep that draws one."""
        table = self.directory / "none.txt"
        reports = [found for found in self.reports("base") if found[1] == "schematic"]
        reports.append(
            (
                "base",
                "signoff",
                self.write("base_signoff.binpb", b""),
            )
        )
        arguments = [
            "--block=//b:block",
            "--pdk=gf180mcuD",
            "--no-layout",
            "--pool-check=voltages|ledare.signoff.voltages.voltages_program|",
            "--variant=base",
            "--variant=failed",
            f"--table={table}",
        ] + [f"--report={variant}|{check}|{path}" for variant, check, path in reports]
        self.assertEqual(sweep_table.main(arguments), 0)
        header, row = table.read_text().splitlines()[:2]
        self.assertEqual(header.split(), ["variant", "signoff", "volts", "delay"])
        self.assertEqual(row.split(), ["base", "-", "-", "0"])
        self.assertIn(
            "conditions: schematic, as no layout is drawn;", table.read_text()
        )

        record = sweep_table.assemble(
            "//b:block",
            "gf180mcuD",
            ["base"],
            reports,
            {("base", "voltages"): "//p:volts's Voltages failed:\nreadings lost"},
            {},
        )
        header, row = sweep.table(record, _POOL, {}, layout=False).splitlines()[:2]
        self.assertEqual(row.split(), ["base", "-", "error", "0"])


if __name__ == "__main__":
    unittest.main()
