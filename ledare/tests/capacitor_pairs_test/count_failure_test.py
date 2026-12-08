# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies that a failing mirrored-fill comparison generator degrades cleanly
and deterministically through the report, check, and view binaries on
`one_frame`, while setup/missing-tool and input faults stay fatal.

This test exercises the binaries and report readers directly via rewritten
argument files (it does not drive the Bazel build graph). For both PDKs
(`gf180mcuD`, `sky130A`), it runs `fill_mirrored_program` twice with an
exiting-1 stub generator on `one_frame`'s drawn and filled GDS, verifies
byte-for-byte identical degraded `FillMirrored` and `SignoffReport` outputs
with the fixed reason string and stub stderr diagnostics, checks that missing
tools and corrupt inputs stay fatal, and runs:
  - the sign-off judge (`//ledare/signoff/judge`, covering DRC, every sign-off
    hazard, and every pool check) against the degraded `SignoffReport`
  - Ledare's invariant layout check targets (`lvs`, `matching`, `symmetry`) via
    `reading`, verifying none read `signoff_report` or `fill_mirrored`
  - `signoff_table`, `signoff_data`, and `signoff_view`, verifying the degraded
    `Note` line with the fixed reason, the `Note` legend, and unchanged Rules
    pass/fail tallies.
"""

from __future__ import annotations

import argparse
import os
import re
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.fill import fill_mirrored_pb2
from ledare.signoff import report_pb2

_PDKS = ("gf180mcuD", "sky130A")
_EXPECTED_MIDDLE_COUNTS = {"gf180mcuD": 0, "sky130A": 36}
_EXPECTED_REASONS = {
    "gf180mcuD": "KLayout exited unsuccessfully",
    "sky130A": "Magic exited unsuccessfully",
}
_OTHER_CHECKS = (
    "lvs",
    "matching",
    "symmetry",
)

_ARGS: argparse.Namespace


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    if files is None:
        raise RuntimeError("runfiles unavailable")
    found = files.Rlocation(rlocation)
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(found)


def _run_checked(
    cmd: list[str], *, what: str, outputs_dir: Path | None = None
) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    if outputs_dir is not None:
        outputs_dir.mkdir(parents=True, exist_ok=True)
        env["TEST_UNDECLARED_OUTPUTS_DIR"] = str(outputs_dir)
    result = subprocess.run(
        cmd,
        check=False,
        capture_output=True,
        text=True,
        env=env,
    )
    if result.returncode != 0:
        raise AssertionError(
            f"{what} failed (exit {result.returncode}):\n"
            f"cmd: {cmd}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )
    return result


def _parse_kv(items: list[str]) -> dict[str, str]:
    out: dict[str, str] = {}
    for item in items:
        key, sep, value = item.partition("=")
        if not sep:
            raise ValueError(f"expected key=value, got {item!r}")
        out[key] = value
    return out


def _headings(markdown: str) -> list[str]:
    return [line for line in markdown.splitlines() if line.startswith("## ")]


class CountFailureTest(unittest.TestCase):
    """End-to-end checks on `one_frame` when the comparison generator fails."""

    def test_degraded_count_never_blocks_drc_or_other_checks(self) -> None:
        fill_mirrored_bin = _located(_ARGS.fill_mirrored_program)
        signoff_report_bin = _located(_ARGS.signoff_report_program)
        judge_bin = _located(_ARGS.judge)
        reading_bin = _located(_ARGS.reading)
        signoff_table_bin = _located(_ARGS.signoff_table)
        signoff_data_bin = _located(_ARGS.signoff_data)
        signoff_view_bin = _located(_ARGS.signoff_view)

        gds_by_pdk: dict[str, tuple[Path, Path]] = {}
        for pdk in _PDKS:
            raw_paths = getattr(_ARGS, f"gds_{pdk}")
            drawn_list = [_located(p) for p in raw_paths if p.endswith("_drawn.gds")]
            filled_list = [
                _located(p) for p in raw_paths if not p.endswith("_drawn.gds")
            ]
            self.assertEqual(len(drawn_list), 1, raw_paths)
            self.assertEqual(len(filled_list), 1, raw_paths)
            gds_by_pdk[pdk] = (drawn_list[0], filled_list[0])
        cells_by_pdk = _parse_kv(_ARGS.cells)
        circuit_by_pdk = _parse_kv(_ARGS.circuit)
        removed_by_pdk = _parse_kv(_ARGS.fill_removed)
        fill_configs_by_pdk = _parse_kv(_ARGS.fill_config)
        configs_by_pdk = _parse_kv(_ARGS.config)
        manifests_by_pdk = _parse_kv(_ARGS.pdk_manifest)
        signoff_args_by_pdk = _parse_kv(_ARGS.signoff_args)
        other_args = _parse_kv(_ARGS.other_args)
        table_args_path = _located(_ARGS.table_args)

        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            fail_tool = work / "fail_tool.sh"
            fail_tool.write_text(
                "#!/bin/sh\necho 'injected generator failure' >&2\nexit 1\n",
                encoding="utf-8",
            )
            fail_tool.chmod(fail_tool.stat().st_mode | stat.S_IXUSR)

            degraded_signoff_by_pdk: dict[str, Path] = {}

            for pdk in _PDKS:
                drawn, filled = gds_by_pdk[pdk]
                cells = _located(cells_by_pdk[pdk])
                circuit = _located(circuit_by_pdk[pdk])
                removed = _located(removed_by_pdk[pdk])
                fill_config = _located(fill_configs_by_pdk[pdk])
                config = _located(configs_by_pdk[pdk])
                manifest = _located(manifests_by_pdk[pdk])

                # 1. Comparison generator failure: fill_mirrored_program exits 0,
                #    prints stub diagnostics to stderr before cleanup, and writes
                #    byte-for-byte identical FillMirrored outputs across runs.
                mirrored_out = work / f"{pdk}_fill_mirrored_1.binpb"
                mirrored_out_2 = work / f"{pdk}_fill_mirrored_2.binpb"
                first_run = _run_checked(
                    [
                        str(fill_mirrored_bin),
                        f"--drawn={drawn}",
                        f"--filled={filled}",
                        f"--cells={cells}",
                        f"--circuit={circuit}",
                        f"--pdk-manifest={manifest}",
                        f"--config={fill_config}",
                        f"--klayout={fail_tool}",
                        f"--magic={fail_tool}",
                        f"--mirrored={mirrored_out}",
                    ],
                    what=f"fill_mirrored_program run 1 ({pdk})",
                )
                second_run = _run_checked(
                    [
                        str(fill_mirrored_bin),
                        f"--drawn={drawn}",
                        f"--filled={filled}",
                        f"--cells={cells}",
                        f"--circuit={circuit}",
                        f"--pdk-manifest={manifest}",
                        f"--config={fill_config}",
                        f"--klayout={fail_tool}",
                        f"--magic={fail_tool}",
                        f"--mirrored={mirrored_out_2}",
                    ],
                    what=f"fill_mirrored_program run 2 ({pdk})",
                )
                self.assertIn("injected generator failure", first_run.stderr, pdk)
                self.assertIn("injected generator failure", second_run.stderr, pdk)
                mirrored_bytes = mirrored_out.read_bytes()
                self.assertEqual(
                    mirrored_bytes,
                    mirrored_out_2.read_bytes(),
                    f"degraded FillMirrored must be deterministic ({pdk})",
                )
                mirrored = fill_mirrored_pb2.FillMirrored()
                mirrored.ParseFromString(mirrored_bytes)
                self.assertTrue(mirrored.across_middle, pdk)
                self.assertEqual(mirrored.comparison_error, _EXPECTED_REASONS[pdk], pdk)
                total_middle = sum(layer.across_middle for layer in mirrored.layers)
                self.assertEqual(total_middle, _EXPECTED_MIDDLE_COUNTS[pdk], pdk)
                self.assertTrue(
                    all(layer.across_axis == 0 for layer in mirrored.layers), pdk
                )

                # Setup/missing-tool faults stay fatal errors (not downgraded).
                missing_tool = work / "no_such_tool"
                missing = subprocess.run(
                    [
                        str(fill_mirrored_bin),
                        f"--drawn={drawn}",
                        f"--filled={filled}",
                        f"--cells={cells}",
                        f"--circuit={circuit}",
                        f"--pdk-manifest={manifest}",
                        f"--config={fill_config}",
                        f"--klayout={missing_tool}",
                        f"--magic={missing_tool}",
                        f"--mirrored={work / f'{pdk}_missing.binpb'}",
                    ],
                    check=False,
                    capture_output=True,
                    text=True,
                    env=os.environ.copy(),
                )
                self.assertNotEqual(
                    missing.returncode,
                    0,
                    f"missing generator binary must stay fatal ({pdk})",
                )

                # Input faults (corrupt GDS) stay fatal errors.
                corrupt_gds = work / f"{pdk}_corrupt.gds"
                corrupt_gds.write_bytes(b"not a gds")
                bad = subprocess.run(
                    [
                        str(fill_mirrored_bin),
                        f"--drawn={corrupt_gds}",
                        f"--filled={filled}",
                        f"--cells={cells}",
                        f"--circuit={circuit}",
                        f"--pdk-manifest={manifest}",
                        f"--config={fill_config}",
                        f"--klayout={fail_tool}",
                        f"--magic={fail_tool}",
                        f"--mirrored={work / f'{pdk}_bad.binpb'}",
                    ],
                    check=False,
                    capture_output=True,
                    text=True,
                    env=os.environ.copy(),
                )
                self.assertNotEqual(
                    bad.returncode, 0, f"corrupt drawn.gds must stay fatal ({pdk})"
                )

                # 2. SignoffReport succeeds, carries the fixed degraded reason,
                #    and is byte-for-byte identical across the two runs.
                signoff_out = work / f"{pdk}_signoff_report_1.binpb"
                signoff_out_2 = work / f"{pdk}_signoff_report_2.binpb"
                for mirrored_in, report_dest, label in (
                    (mirrored_out, signoff_out, "run 1"),
                    (mirrored_out_2, signoff_out_2, "run 2"),
                ):
                    _run_checked(
                        [
                            str(signoff_report_bin),
                            "report",
                            f"--cells={cells}",
                            f"--circuit={circuit}",
                            f"--pdk-manifest={manifest}",
                            f"--config={config}",
                            f"--fill_removed={removed}",
                            f"--fill_mirrored={mirrored_in}",
                            f"--report={report_dest}",
                        ],
                        what=f"signoff report {label} ({pdk})",
                    )
                signoff_bytes = signoff_out.read_bytes()
                self.assertEqual(
                    signoff_bytes,
                    signoff_out_2.read_bytes(),
                    f"degraded SignoffReport must be deterministic ({pdk})",
                )
                report = report_pb2.SignoffReport()
                report.ParseFromString(signoff_bytes)
                self.assertEqual(len(report.mirrored_fill), 1, pdk)
                self.assertEqual(
                    report.mirrored_fill[0].comparison_error,
                    _EXPECTED_REASONS[pdk],
                    pdk,
                )
                self.assertEqual(
                    sum(
                        layer.across_middle for layer in report.mirrored_fill[0].layers
                    ),
                    _EXPECTED_MIDDLE_COUNTS[pdk],
                    pdk,
                )
                degraded_signoff_by_pdk[pdk] = signoff_out

                # 3. Sign-off judge (DRC, all sign-off hazards, and all pool
                #    checks) runs and passes with the degraded SignoffReport.
                signoff_lines = (
                    _located(signoff_args_by_pdk[pdk])
                    .read_text(encoding="utf-8")
                    .splitlines()
                )
                orig_suffix = f"one_frame_{pdk}_signoff_report.binpb"
                replaced_signoff: list[str] = []
                current_entry: str | None = None
                replaced_drc_secondary = 0
                replaced_pool_secondary = 0
                replaced_signoff_reports = 0
                for line in signoff_lines:
                    if line.startswith("--entry="):
                        current_entry = line.removeprefix("--entry=")
                        replaced_signoff.append(line)
                    elif line.startswith("--signoff-report=") and line.endswith(
                        orig_suffix
                    ):
                        replaced_signoff.append(f"--signoff-report={signoff_out}")
                        if current_entry == "drc":
                            replaced_drc_secondary += 1
                        else:
                            replaced_pool_secondary += 1
                    elif line.startswith("--report=") and line.endswith(orig_suffix):
                        replaced_signoff.append(f"--report={signoff_out}")
                        replaced_signoff_reports += 1
                    else:
                        replaced_signoff.append(line)
                self.assertEqual(replaced_drc_secondary, 1, pdk)
                self.assertGreater(replaced_pool_secondary, 0, pdk)
                self.assertGreater(replaced_signoff_reports, 0, pdk)
                signoff_args_file = work / f"{pdk}_signoff.args"
                signoff_args_file.write_text(
                    "\n".join(replaced_signoff) + "\n", encoding="utf-8"
                )
                _run_checked(
                    [str(judge_bin), f"@{signoff_args_file}"],
                    what=f"signoff judge ({pdk})",
                    outputs_dir=work / "outputs" / pdk / "signoff",
                )

                # 4. Ledare's invariant check targets run and pass independently.
                for check in _OTHER_CHECKS:
                    args_rloc = other_args[f"{pdk}:{check}"]
                    args_text = _located(args_rloc).read_text(encoding="utf-8")
                    self.assertNotIn("fill_mirrored", args_text, f"{pdk}:{check}")
                    self.assertNotIn("signoff_report", args_text, f"{pdk}:{check}")
                    _run_checked(
                        [str(reading_bin), f"@{args_rloc}"],
                        what=f"{check} check ({pdk})",
                        outputs_dir=work / "outputs" / pdk / check,
                    )

            # 6. Sign-off table, data, and HTML view render the degraded Note
            #    line without altering Rules pass/fail tallies.
            table_target = (
                "--target=//ledare/tests/capacitor_pairs_test:one_frame_signoff_table"
            )
            baseline_md = _run_checked(
                [str(signoff_table_bin), table_target, f"@{_ARGS.table_args}"],
                what="baseline signoff_table",
            ).stdout

            orig_table_lines = table_args_path.read_text(encoding="utf-8").splitlines()
            degraded_table_lines: list[str] = []
            current_pdk: str | None = None
            swapped = 0
            for line in orig_table_lines:
                if line.startswith("--process="):
                    current_pdk = line.removeprefix("--process=")
                if current_pdk in degraded_signoff_by_pdk and line.startswith(
                    "--report=signoff|"
                ):
                    degraded_table_lines.append(
                        f"--report=signoff|{degraded_signoff_by_pdk[current_pdk]}"
                    )
                    swapped += 1
                else:
                    degraded_table_lines.append(line)
            self.assertEqual(swapped, len(_PDKS))

            degraded_md = _run_checked(
                [str(signoff_table_bin), table_target, *degraded_table_lines],
                what="degraded signoff_table",
            ).stdout
            self.assertEqual(_headings(degraded_md), _headings(baseline_md))
            self.assertIn(
                "A line marked **Note** records an ungraded observation", degraded_md
            )
            for pdk, expected_n in _EXPECTED_MIDDLE_COUNTS.items():
                expected_phrase = (
                    f"| Fill mirrored across the middle: Note | "
                    f"the top cell's own fill mirrored across the middle: "
                    f"{expected_n} squares; the count with the fill mirrored across "
                    f"its axis alone couldn't be made: {_EXPECTED_REASONS[pdk]} |"
                )
                self.assertIn(expected_phrase, degraded_md, pdk)

            degraded_table_args = work / "table.args"
            degraded_table_args.write_text(
                "\n".join(degraded_table_lines) + "\n", encoding="utf-8"
            )
            for pdk in _PDKS:
                data_out = work / f"{pdk}_signoff_data.binpb"
                _run_checked(
                    [
                        str(signoff_data_bin),
                        table_target,
                        f"@{degraded_table_args}",
                        f"--only-process={pdk}",
                        f"--data={data_out}",
                    ],
                    what=f"degraded signoff_data ({pdk})",
                )
                html_out = work / f"{pdk}_signoff_view.html"
                _run_checked(
                    [
                        str(signoff_view_bin),
                        f"--table={data_out}",
                        f"--pdk={pdk}",
                        f"--output={html_out}",
                    ],
                    what=f"degraded signoff_view ({pdk})",
                )
                html = html_out.read_text(encoding="utf-8")
                self.assertIn("an ungraded observation", html, pdk)
                self.assertIn(_EXPECTED_REASONS[pdk], html, pdk)
                self.assertRegex(
                    html,
                    re.compile(
                        r"the count with the fill mirrored across its axis alone couldn&#x27;t be made:"
                        r"|the count with the fill mirrored across its axis alone couldn't be made:"
                    ),
                    pdk,
                )


def _parse_args() -> tuple[argparse.Namespace, list[str]]:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--fill-mirrored-program", required=True)
    parser.add_argument("--signoff-report-program", required=True)
    parser.add_argument("--judge", required=True)
    parser.add_argument("--reading", required=True)
    parser.add_argument("--signoff-table", required=True)
    parser.add_argument("--signoff-data", required=True)
    parser.add_argument("--signoff-view", required=True)
    parser.add_argument("--table-args", required=True)
    parser.add_argument("--gds-gf180mcuD", nargs="+", required=True)
    parser.add_argument("--gds-sky130A", nargs="+", required=True)
    parser.add_argument("--cells", action="append", default=[])
    parser.add_argument("--circuit", action="append", default=[])
    parser.add_argument("--fill-removed", action="append", default=[])
    parser.add_argument("--fill-config", action="append", default=[])
    parser.add_argument("--config", action="append", default=[])
    parser.add_argument("--pdk-manifest", action="append", default=[])
    parser.add_argument("--signoff-args", action="append", default=[])
    parser.add_argument("--other-args", action="append", default=[])
    return parser.parse_known_args()


if __name__ == "__main__":
    _ARGS, _rest = _parse_args()
    unittest.main(argv=[__file__, *_rest])
